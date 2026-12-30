//! 1レイヤー分の画素と、その縮小版。

use std::{
    borrow::Cow,
    collections::BTreeSet,
    sync::{Arc, OnceLock},
};

use gd_core::{CELL, Cells};
use rayon::prelude::*;

struct Level {
    w: u32,
    h: u32,
    px: Arc<Vec<u8>>,
}

enum Px {
    /// 続いた1枚の画素
    Flat { full: Level, small: OnceLock<Vec<Level>> },
    /// ます目に分けた画素。ブラシで描く間、変わったますだけを作り直せる
    Cells(Arc<Pyramid<4>>),
}

/// アルファを掛けていないRGBA8。`level(k)`は1/2^kの縮小版。
pub struct Raster {
    /// 画素のある範囲 [左, 上, 右, 下]
    area: [i32; 4],
    px: Px,
}

fn float(p: &[u8]) -> [f32; 4] {
    [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, p[3] as f32 / 255.0]
}

/// 4つの画素を混ぜる。透明な画素の色が混ざらないよう、アルファで重みを付ける。
fn blend4(p: [[f32; 4]; 4], fx: f32, fy: f32) -> [f32; 4] {
    let mut c = [0.0f32; 4];
    for (p, w) in p.iter().zip([(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy]) {
        let a = p[3] * w;
        (0..3).for_each(|i| c[i] += p[i] * a);
        c[3] += a;
    }
    if c[3] > 0.0 {
        (0..3).for_each(|i| c[i] /= c[3]);
    }
    c
}

impl Raster {
    pub fn new(w: u32, h: u32, px: Vec<u8>) -> Self {
        Self::shared(w, h, Arc::new(px))
    }
    pub fn shared(w: u32, h: u32, px: Arc<Vec<u8>>) -> Self {
        assert_eq!(px.len(), w as usize * h as usize * 4, "画素の数が大きさと合わない");
        Raster { area: [0, 0, w as i32, h as i32], px: Px::Flat { full: Level { w, h, px }, small: OnceLock::new() } }
    }
    pub(crate) fn cells(p: Arc<Pyramid<4>>) -> Self {
        Raster { area: p.full.ink().unwrap_or([0; 4]), px: Px::Cells(p) }
    }

    pub fn area(&self) -> [i32; 4] {
        self.area
    }
    pub fn width(&self) -> u32 {
        (self.area[2] - self.area[0]) as u32
    }
    pub fn height(&self) -> u32 {
        (self.area[3] - self.area[1]) as u32
    }
    /// `area`の範囲の、続いた画素。
    pub fn pixels(&self) -> Cow<'_, [u8]> {
        match &self.px {
            Px::Flat { full, .. } => Cow::Borrowed(&full.px),
            Px::Cells(p) => Cow::Owned(p.full.flat(self.area)),
        }
    }
    pub(crate) fn pyramid(&self) -> Option<&Pyramid<4>> {
        if let Px::Cells(p) = &self.px { Some(p) } else { None }
    }
    /// 前の画素と違う範囲。ます目に分けていなければ、分からない。
    pub(crate) fn diff(&self, old: &Raster) -> Option<Option<[i32; 4]>> {
        Some(self.pyramid()?.full.diff(&old.pyramid()?.full))
    }

    pub fn alpha(&self, x: i64, y: i64) -> u8 {
        let a = self.area.map(i64::from);
        if x < a[0] || y < a[1] || x >= a[2] || y >= a[3] {
            return 0;
        }
        match &self.px {
            Px::Flat { full, .. } => full.px[(y as usize * full.w as usize + x as usize) * 4 + 3],
            Px::Cells(p) => p.full.get(x as i32, y as i32)[3],
        }
    }

    fn level(&self, k: u32) -> Option<&Level> {
        let Px::Flat { full, small } = &self.px else { return None };
        if k == 0 {
            return Some(full);
        }
        // `get_or_init`は使わない。中で並列に計算すると、待っている間に引き受けた別の仕事が
        // 同じ縮小版の完成を待ち、互いに待ち続けて固まる。
        if small.get().is_none() {
            let mut v: Vec<Level> = vec![];
            loop {
                let from = v.last().unwrap_or(full);
                if from.w <= 1 && from.h <= 1 {
                    break;
                }
                v.push(halve(from));
            }
            // 先に作り終えた物があれば、そちらを使う
            let _ = small.set(v);
        }
        small.get().and_then(|s| s.get(k as usize - 1).or(s.last())).or(Some(full))
    }
    /// 縮小版を先に作っておく。並べて描く前に呼ぶと、同じ計算を何度もせずに済む。
    pub(crate) fn ready(&self, k: u32) {
        match &self.px {
            Px::Flat { .. } => drop(self.level(k)),
            Px::Cells(p) => p.ready(k),
        }
    }

    /// 縮小版`k`の、端数のない位置から並ぶ画素。
    fn ints(&self, k: u32, x: i64, y: i64, out: &mut [[f32; 4]]) {
        match &self.px {
            Px::Cells(p) => {
                let mut raw = vec![0u8; out.len() * 4];
                p.level(k).row(x as i32, y as i32, &mut raw);
                out.iter_mut().zip(raw.chunks_exact(4)).for_each(|(o, p)| *o = float(p));
            }
            Px::Flat { full, .. } => {
                let l = self.level(k).unwrap_or(full);
                out.fill([0.0; 4]);
                if y < 0 || y >= l.h as i64 {
                    return;
                }
                let a = (-x).clamp(0, out.len() as i64) as usize;
                let b = (l.w as i64 - x).clamp(a as i64, out.len() as i64) as usize;
                let from = ((y * l.w as i64 + x + a as i64) * 4) as usize;
                out[a..b].iter_mut().zip(l.px[from..].chunks_exact(4)).for_each(|(o, p)| *o = float(p));
            }
        }
    }
    /// 縮小版`k`で、横の位置`x`から並ぶ画素を読む。位置は縮小版の画素の単位で、端数があれば混ぜる。
    pub(crate) fn row(&self, k: u32, x: f32, y: f32, out: &mut [[f32; 4]]) {
        let (xi, yi) = (x.floor(), y.floor());
        let (fx, fy) = (x - xi, y - yi);
        let (xi, yi) = (xi as i64, yi as i64);
        if fx == 0.0 && fy == 0.0 {
            return self.ints(k, xi, yi, out);
        }
        let mut two = vec![[0.0; 4]; (out.len() + 1) * 2];
        let (a, b) = two.split_at_mut(out.len() + 1);
        self.ints(k, xi, yi, a);
        self.ints(k, xi, yi + 1, b);
        for (i, o) in out.iter_mut().enumerate() {
            *o = blend4([a[i], a[i + 1], b[i], b[i + 1]], fx, fy);
        }
    }

    /// 縮小版`k`の、任意の位置の画素（周りと混ぜる）。
    pub(crate) fn sample(&self, k: u32, x: f32, y: f32) -> [f32; 4] {
        let (xi, yi) = (x.floor(), y.floor());
        let (fx, fy) = (x - xi, y - yi);
        let (x, y) = (xi as i64, yi as i64);
        let at = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)];
        let p = match &self.px {
            Px::Cells(p) => {
                let l = p.level(k);
                at.map(|(x, y)| float(&l.get(x as i32, y as i32)))
            }
            Px::Flat { full, .. } => {
                let l = self.level(k).unwrap_or(full);
                at.map(|(x, y)| l.get(x, y))
            }
        };
        blend4(p, fx, fy)
    }

    /// `w`×`h`に収まる見本。余白は透明。
    pub fn thumbnail(&self, w: u32, h: u32) -> Vec<u8> {
        let (fw, fh) = (self.width() as f32, self.height() as f32);
        let s = (fw / w as f32).max(fh / h as f32).max(1e-3);
        let k = s.log2().floor().max(0.0) as u32;
        let unit = (1 << k) as f32;
        let ks = s / unit;
        let (ox, oy) = ((w as f32 - fw / s) / 2.0, (h as f32 - fh / s) / 2.0);
        let (ax, ay) = (self.area[0] as f32 / unit, self.area[1] as f32 / unit);
        (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let c = self.sample(k, ax + (x as f32 + 0.5 - ox) * ks - 0.5, ay + (y as f32 + 0.5 - oy) * ks - 0.5);
                c.map(|v| (v * 255.0 + 0.5) as u8)
            })
            .collect()
    }
}

impl Level {
    fn get(&self, x: i64, y: i64) -> [f32; 4] {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return [0.0; 4];
        }
        float(&self.px[(y as usize * self.w as usize + x as usize) * 4..][..4])
    }
}

fn halve(l: &Level) -> Level {
    let (w, h) = (l.w.div_ceil(2), l.h.div_ceil(2));
    let mut px = vec![0u8; w as usize * h as usize * 4];
    px.par_chunks_mut(w as usize * 4).enumerate().for_each(|(y, row)| {
        for (x, o) in row.chunks_exact_mut(4).enumerate() {
            let (mut c, mut a) = ([0u32; 3], 0u32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (sx, sy) = (x * 2 + dx, y * 2 + dy);
                if sx < l.w as usize && sy < l.h as usize {
                    let i = (sy * l.w as usize + sx) * 4;
                    let p = &l.px[i..i + 4];
                    let pa = p[3] as u32;
                    (0..3).for_each(|j| c[j] += p[j] as u32 * pa);
                    a += pa;
                }
            }
            if a > 0 {
                (0..3).for_each(|j| o[j] = ((c[j] + a / 2) / a) as u8);
                o[3] = ((a + 2) / 4) as u8;
            }
        }
    });
    Level { w, h, px: Arc::new(px) }
}

/// ます目に分けた画素と、その縮小版。前の状態があれば、変わったますの分だけを作り直す。
pub struct Pyramid<const N: usize> {
    full: Arc<Cells<N>>,
    small: OnceLock<Vec<Cells<N>>>,
}

/// 縮小の段の数。画面の表示で使う一番小さい段まで
const LEVELS: usize = 12;

impl<const N: usize> Pyramid<N> {
    pub fn new(full: Arc<Cells<N>>, old: Option<&Pyramid<N>>) -> Self {
        let small = OnceLock::new();
        if let Some(o) = old.filter(|o| o.full.base() == full.base())
            && let Some(s) = o.small.get()
        {
            let _ = small.set(build(&full, Some((&o.full, s))));
        }
        Pyramid { full, small }
    }
    pub fn full(&self) -> &Arc<Cells<N>> {
        &self.full
    }
    pub fn ready(&self, k: u32) {
        self.level(k);
    }
    pub fn level(&self, k: u32) -> &Cells<N> {
        if k == 0 {
            return &self.full;
        }
        if self.small.get().is_none() {
            let _ = self.small.set(build(&self.full, None));
        }
        &self.small.get().expect("直前に作った")[(k as usize).min(LEVELS) - 1]
    }
}

impl Pyramid<1> {
    /// 縮小版`k`の、位置`(x, y)`から並ぶ濃さ（0〜1）。端数があれば混ぜる。
    pub fn row(&self, k: u32, x: f32, y: f32, out: &mut [f32]) {
        let l = self.level(k);
        let (xi, yi) = (x.floor(), y.floor());
        let (fx, fy) = (x - xi, y - yi);
        let (xi, yi) = (xi as i32, yi as i32);
        let mut a = vec![0u8; out.len() + 1];
        l.row(xi, yi, &mut a);
        if fx == 0.0 && fy == 0.0 {
            out.iter_mut().zip(&a).for_each(|(o, &v)| *o = v as f32 / 255.0);
            return;
        }
        let mut b = vec![0u8; out.len() + 1];
        l.row(xi, yi + 1, &mut b);
        for (i, o) in out.iter_mut().enumerate() {
            let line = |r: &[u8]| r[i] as f32 * (1.0 - fx) + r[i + 1] as f32 * fx;
            *o = (line(&a) * (1.0 - fy) + line(&b) * fy) / 255.0;
        }
    }
}

fn build<const N: usize>(full: &Cells<N>, old: Option<(&Cells<N>, &Vec<Cells<N>>)>) -> Vec<Cells<N>> {
    let mut out: Vec<Cells<N>> = vec![];
    let up = |(y, x): (i32, i32)| (y.div_euclid(2), x.div_euclid(2));
    for k in 0..LEVELS {
        let from = out.last().unwrap_or(full);
        let (mut next, todo): (Cells<N>, BTreeSet<(i32, i32)>) = match old {
            Some((f, s)) => (s[k].clone(), from.changed(if k == 0 { f } else { &s[k - 1] }).into_iter().map(up).collect()),
            None => (Cells::new(full.base()), from.keys().map(up).collect()),
        };
        let todo: Vec<_> = todo.into_iter().collect();
        let one = |&at: &(i32, i32)| (at, Arc::new(halve_cell(from, at)));
        let made: Vec<_> = if todo.len() > 3 { todo.par_iter().map(one).collect() } else { todo.iter().map(one).collect() };
        made.into_iter().for_each(|(at, px)| next.put(at, px));
        out.push(next);
    }
    out
}

/// 4つのますを、半分に縮めて1つにする。
fn halve_cell<const N: usize>(from: &Cells<N>, (cy, cx): (i32, i32)) -> Vec<u8> {
    const S: usize = CELL as usize;
    let mut out = vec![from.base(); S * S * N];
    let half = S / 2;
    for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        let Some(src) = from.cell((cy * 2 + dy, cx * 2 + dx)) else { continue };
        for y in 0..half {
            let row = &mut out[((y + dy as usize * half) * S + dx as usize * half) * N..][..half * N];
            let (a, b) = (&src[y * 2 * S * N..][..S * N], &src[(y * 2 + 1) * S * N..][..S * N]);
            for ((o, a), b) in row.chunks_exact_mut(N).zip(a.chunks_exact(2 * N)).zip(b.chunks_exact(2 * N)) {
                let p = [&a[..N], &a[N..], &b[..N], &b[N..]];
                if N == 4 {
                    let all: u32 = p.iter().map(|p| p[3] as u32).sum();
                    if all > 0 {
                        (0..3).for_each(|j| o[j] = ((p.iter().map(|p| p[j] as u32 * p[3] as u32).sum::<u32>() + all / 2) / all) as u8);
                    }
                    o[3] = ((all + 2) / 4) as u8;
                } else {
                    (0..N).for_each(|j| o[j] = ((p.iter().map(|p| p[j] as u32).sum::<u32>() + 2) / 4) as u8);
                }
            }
        }
    }
    out
}
