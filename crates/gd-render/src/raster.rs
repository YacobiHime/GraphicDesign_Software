//! 1レイヤー分の画素と、その縮小版。

use std::sync::{Arc, OnceLock};

use rayon::prelude::*;

struct Level {
    w: u32,
    h: u32,
    px: Arc<Vec<u8>>,
}

/// アルファを掛けていないRGBA8。`level(k)`は1/2^kの縮小版。
pub struct Raster {
    full: Level,
    small: OnceLock<Vec<Level>>,
}

impl Raster {
    pub fn new(w: u32, h: u32, px: Vec<u8>) -> Self {
        Self::shared(w, h, Arc::new(px))
    }
    pub fn shared(w: u32, h: u32, px: Arc<Vec<u8>>) -> Self {
        assert_eq!(px.len(), w as usize * h as usize * 4, "画素の数が大きさと合わない");
        Raster { full: Level { w, h, px }, small: OnceLock::new() }
    }
    pub fn width(&self) -> u32 {
        self.full.w
    }
    pub fn height(&self) -> u32 {
        self.full.h
    }
    pub fn pixels(&self) -> &[u8] {
        &self.full.px
    }

    pub fn alpha(&self, x: i64, y: i64) -> u8 {
        let l = &self.full;
        if x < 0 || y < 0 || x >= l.w as i64 || y >= l.h as i64 { 0 } else { l.px[(y as usize * l.w as usize + x as usize) * 4 + 3] }
    }

    fn level(&self, k: u32) -> &Level {
        if k == 0 {
            return &self.full;
        }
        // `get_or_init`は使わない。中で並列に計算すると、待っている間に引き受けた別の仕事が
        // 同じ縮小版の完成を待ち、互いに待ち続けて固まる。
        if self.small.get().is_none() {
            let mut v: Vec<Level> = vec![];
            loop {
                let from = v.last().unwrap_or(&self.full);
                if from.w <= 1 && from.h <= 1 {
                    break;
                }
                v.push(halve(from));
            }
            // 先に作り終えた物があれば、そちらを使う
            let _ = self.small.set(v);
        }
        self.small.get().and_then(|s| s.get(k as usize - 1).or(s.last())).unwrap_or(&self.full)
    }
    /// 縮小版を先に作っておく。並べて描く前に呼ぶと、同じ計算を何度もせずに済む。
    pub(crate) fn ready(&self, k: u32) {
        self.level(k);
    }

    /// 縮小版`k`で、横の位置`x`から並ぶ画素を読む。位置は縮小版の画素の単位で、端数があれば混ぜる。
    pub(crate) fn row(&self, k: u32, x: f32, y: f32, out: &mut [[f32; 4]]) {
        let l = self.level(k);
        let (xi, yi) = (x.floor(), y.floor());
        let (fx, fy) = (x - xi, y - yi);
        let (xi, yi) = (xi as i64, yi as i64);
        if fx == 0.0 && fy == 0.0 {
            out.fill([0.0; 4]);
            if yi < 0 || yi >= l.h as i64 {
                return;
            }
            let a = (-xi).clamp(0, out.len() as i64) as usize;
            let b = (l.w as i64 - xi).clamp(a as i64, out.len() as i64) as usize;
            let from = ((yi * l.w as i64 + xi + a as i64) * 4) as usize;
            for (o, p) in out[a..b].iter_mut().zip(l.px[from..].chunks_exact(4)) {
                *o = [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, p[3] as f32 / 255.0];
            }
            return;
        }
        for (i, o) in out.iter_mut().enumerate() {
            *o = l.mix(xi + i as i64, yi, fx, fy);
        }
    }

    /// 縮小版`k`の、任意の位置の画素（周りと混ぜる）。
    pub(crate) fn sample(&self, k: u32, x: f32, y: f32) -> [f32; 4] {
        let (xi, yi) = (x.floor(), y.floor());
        self.level(k).mix(xi as i64, yi as i64, x - xi, y - yi)
    }

    /// `w`×`h`に収まる見本。余白は透明。
    pub fn thumbnail(&self, w: u32, h: u32) -> Vec<u8> {
        let s = (self.full.w as f32 / w as f32).max(self.full.h as f32 / h as f32).max(1e-3);
        let k = s.log2().floor().max(0.0) as u32;
        let ks = s / (1 << k) as f32;
        let (ox, oy) = ((w as f32 - self.full.w as f32 / s) / 2.0, (h as f32 - self.full.h as f32 / s) / 2.0);
        (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let c = self.sample(k, (x as f32 + 0.5 - ox) * ks - 0.5, (y as f32 + 0.5 - oy) * ks - 0.5);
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
        let i = (y as usize * self.w as usize + x as usize) * 4;
        let p = &self.px[i..i + 4];
        [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, p[3] as f32 / 255.0]
    }
    /// 4つの画素を混ぜる。透明な画素の色が混ざらないよう、アルファで重みを付ける。
    fn mix(&self, x: i64, y: i64, fx: f32, fy: f32) -> [f32; 4] {
        let mut c = [0.0f32; 4];
        for (dx, dy, w) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
            if w > 0.0 {
                let p = self.get(x + dx, y + dy);
                let a = p[3] * w;
                c[0] += p[0] * a;
                c[1] += p[1] * a;
                c[2] += p[2] * a;
                c[3] += a;
            }
        }
        if c[3] > 0.0 {
            c[0] /= c[3];
            c[1] /= c[3];
            c[2] /= c[3];
        }
        c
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
