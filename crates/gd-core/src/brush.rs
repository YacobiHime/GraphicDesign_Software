//! ブラシの一筆。
//!
//! 丸いペン先は、通った所を、太さの変わる棒をつないだ形として塗る。点を並べて押す方法と違い、
//! 速く動かしても点々にならず、重なった所だけが濃くなることもない。
//! 形のあるペン先は、間を空けながら、はんこのように押していく。

use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

use kurbo::{Affine, Point, Rect, Vec2};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{CELL, Cells, Color, Id, cells_in};

const SIDE: usize = CELL as usize;

/// ペン先。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tip {
    /// 作業台の座標
    pub at: Point,
    /// 直径。作業台の画素で数える
    pub size: f64,
    /// 濃さ（0〜1）
    pub flow: f64,
}

impl Tip {
    fn lerp(&self, o: &Tip, t: f64) -> Tip {
        Tip { at: self.at.lerp(o.at, t), size: self.size + (o.size - self.size) * t, flow: self.flow + (o.flow - self.flow) * t }
    }
}

/// ペン先の形。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Nib {
    #[default]
    Round,
    Flat,
    Chalk,
    Bristle,
    Splatter,
    Star,
    Sparkle,
    Heart,
    Petal,
    Leaf,
    Snow,
    Bubble,
    /// 絵から作った形。番号は、見本帳の絵
    Image(Id),
}

/// 形のあるペン先の、押し方。割合はどれも、ペン先の大きさを1とする。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stamp {
    pub nib: Nib,
    /// 次に押すまでの間
    pub gap: f64,
    /// 通った所から外れる幅
    pub scatter: f64,
    /// 1か所に押す数
    pub count: u32,
    /// 向き（度）
    pub angle: f64,
    /// 向きのばらつき。1でどの向きにもなる
    pub spin: f64,
    /// 進む向きに合わせて回す
    pub follow: bool,
    /// 小さくなるばらつき
    pub vary: f64,
    /// 縦のつぶし。1でつぶさない
    pub flat: f64,
    /// 1回に押す濃さと、薄くなるばらつき
    pub flow: f64,
    pub fade: f64,
}
impl Default for Stamp {
    fn default() -> Self {
        Stamp { nib: Nib::Round, gap: 0.15, scatter: 0.0, count: 1, angle: 0.0, spin: 0.0, follow: false, vary: 0.0, flat: 1.0, flow: 1.0, fade: 0.0 }
    }
}

/// ペン先の形の、濃さの絵。小さく押しても粗くならないよう、半分ずつ縮めた物も持つ。
pub struct Mask(Vec<(usize, usize, Vec<u8>)>);
impl Mask {
    pub fn new(w: usize, h: usize, px: Vec<u8>) -> Self {
        assert!(w > 0 && h > 0 && px.len() == w * h);
        let mut all = vec![(w, h, px)];
        while let Some((w, h, px)) = all.last().filter(|(w, h, _)| *w > 1 || *h > 1) {
            let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
            let at = |x: usize, y: usize| px[y.min(h - 1) * w + x.min(w - 1)] as u32;
            let half = (0..nw * nh).map(|i| (i % nw * 2, i / nw * 2)).map(|(x, y)| ((at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1) + 2) / 4) as u8);
            let half = (nw, nh, half.collect());
            all.push(half);
        }
        Mask(all)
    }
    /// 丸。`soft`は縁のぼかし（0〜1）。
    pub fn round(soft: f64) -> Self {
        const N: usize = 256;
        let r = N as f64 / 2.0 - 1.0;
        let w = (r * soft.clamp(0.0, 1.0)).max(1.0);
        let one = |i: usize| {
            let far = r - (((i % N) as f64 + 0.5) - N as f64 / 2.0).hypot((i / N) as f64 + 0.5 - N as f64 / 2.0);
            let k = (far / w).clamp(0.0, 1.0);
            ((if w > 1.5 { k * k * (3.0 - 2.0 * k) } else { k }) * 255.0 + 0.5) as u8
        };
        Mask::new(N, N, (0..N * N).map(one).collect())
    }
    /// 一番大きい絵の、幅・高さ・濃さ
    pub fn full(&self) -> (usize, usize, &[u8]) {
        let (w, h, px) = &self.0[0];
        (*w, *h, px)
    }
}

/// ばらつきを決める数。同じ種からは、いつも同じ並びになる。
pub struct Dice(u64);
impl Dice {
    pub fn new(seed: u64) -> Self {
        Dice(seed)
    }
    pub fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// 1回分のはんこ。
struct Dab {
    /// 描く先の画素から、先端の絵の画素へ
    to_nib: Affine,
    area: [i32; 4],
    flow: f32,
}
struct Stamper {
    stamp: Stamp,
    mask: Arc<Mask>,
    dice: Dice,
    /// 次に押すまでの長さ。まだ押していなければ`None`
    left: Option<f64>,
    /// 進んでいる向き
    heading: Option<f64>,
    /// 向きが決まるのを待っている、最初の点
    waiting: Option<Tip>,
    dabs: Vec<Dab>,
}

/// 紙のざらつき。上下左右につながる、0〜1が同じ割合で出る絵。
const PAPER: usize = 256;
fn paper() -> &'static [f32] {
    static P: OnceLock<Vec<f32>> = OnceLock::new();
    P.get_or_init(|| {
        let mut dice = Dice(7);
        let mut sum = vec![0.0f32; PAPER * PAPER];
        for (step, k) in [(8, 0.5), (4, 0.9), (2, 1.0), (1, 0.5)] {
            let n = PAPER / step;
            let grid: Vec<f32> = (0..n * n).map(|_| dice.roll() as f32).collect();
            for (i, v) in sum.iter_mut().enumerate() {
                let (x, y) = ((i % PAPER) as f32 / step as f32, (i / PAPER) as f32 / step as f32);
                *v += k * wrapped(&grid, n, x, y);
            }
        }
        let mut order: Vec<usize> = (0..sum.len()).collect();
        order.sort_by(|&a, &b| sum[a].total_cmp(&sum[b]));
        let all = sum.len() as f32;
        order.into_iter().enumerate().for_each(|(n, i)| sum[i] = n as f32 / all);
        sum
    })
}
fn wrapped(px: &[f32], n: usize, x: f32, y: f32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (tx, ty) = (x - fx, y - fy);
    let at = |x: f32, y: f32| px[(y as i64).rem_euclid(n as i64) as usize * n + (x as i64).rem_euclid(n as i64) as usize];
    let row = |y: f32| at(fx, y) * (1.0 - tx) + at(fx + 1.0, y) * tx;
    row(fy) * (1.0 - ty) + row(fy + 1.0) * ty
}

pub struct Trace {
    /// 作業台の座標から、描く先の画素へ
    to_px: Affine,
    /// 描く先の1画素が動いた時の、作業台での動き
    step: [Vec2; 2],
    soft: f64,
    /// 手ブレを抑える強さ（0〜1）
    steady: f64,
    /// 描ける範囲
    limit: [i32; 4],
    stamper: Option<Box<Stamper>>,
    /// 紙のざらつきの強さ（0〜1）と、目の大きさ
    grain: (f32, f32),
    cover: BTreeMap<(i32, i32), Vec<u16>>,
    dirty: Vec<(i32, i32)>,
    /// 最後に来た点と、手ブレを抑えた点
    raw: Option<Tip>,
    prev: Option<Tip>,
    /// ここまで塗った
    done: Option<Tip>,
}

impl Trace {
    /// `to_canvas`は、描く先の画素から作業台の座標への変形。`limit`は描く先の画素での範囲。
    pub fn new(to_canvas: Affine, soft: f64, steady: f64, limit: [i32; 4]) -> Self {
        let c = to_canvas.as_coeffs();
        Trace {
            to_px: to_canvas.inverse(),
            step: [Vec2::new(c[0], c[1]), Vec2::new(c[2], c[3])],
            soft: soft.clamp(0.0, 1.0),
            steady: steady.clamp(0.0, 1.0),
            limit,
            stamper: None,
            grain: (0.0, 1.0),
            cover: BTreeMap::new(),
            dirty: vec![],
            raw: None,
            prev: None,
            done: None,
        }
    }

    /// 形のあるペン先にする。`seed`が同じなら、ばらつきも同じになる。
    pub fn stamped(mut self, stamp: Stamp, mask: Arc<Mask>, seed: u64) -> Self {
        self.stamper = Some(Box::new(Stamper { stamp, mask, dice: Dice(seed), left: None, heading: None, waiting: None, dabs: vec![] }));
        self
    }
    /// 紙のざらつきを付ける。`size`は、ペン先の大きさ。太いほど、目も粗くする。
    pub fn on_paper(mut self, grain: f64, size: f64) -> Self {
        self.grain = (grain.clamp(0.0, 1.0) as f32, (size / 40.0).clamp(1.0, 6.0) as f32);
        self
    }

    /// 次の点まで描く。点の間は、なめらかな曲線でつなぐ。
    pub fn push(&mut self, tip: Tip) {
        self.raw = Some(tip);
        let Some(prev) = self.prev else {
            self.segment(tip, tip);
            (self.prev, self.done) = (Some(tip), Some(tip));
            return;
        };
        let tip = prev.lerp(&tip, 1.0 - self.steady * 0.94);
        if tip == prev {
            return;
        }
        let from = self.done.unwrap_or(prev);
        let mid = prev.lerp(&tip, 0.5);
        self.bend(from, prev, mid);
        (self.prev, self.done) = (Some(tip), Some(mid));
    }
    /// 真っすぐつなぐ（Shiftを押しながら描いた時）。
    pub fn line(&mut self, tip: Tip) {
        let from = self.raw.unwrap_or(tip);
        self.segment(from, tip);
        (self.raw, self.prev, self.done) = (Some(tip), Some(tip), Some(tip));
    }
    /// 描き終わり。手ブレを抑えて遅れていた分を、最後の点まで伸ばす。
    pub fn finish(&mut self) {
        if let (Some(done), Some(prev), Some(raw)) = (self.done, self.prev, self.raw) {
            self.bend(done, prev, raw);
            self.done = Some(raw);
        }
        if let Some(tip) = self.stamper.as_mut().and_then(|s| s.waiting.take()) {
            self.press(tip);
        }
    }

    fn bend(&mut self, a: Tip, c: Tip, b: Tip) {
        let turn = ((c.at - a.at).hypot() + (b.at - c.at).hypot() - (b.at - a.at).hypot()).max(0.0);
        let n = (turn.sqrt() * 2.0).ceil().clamp(1.0, 24.0) as usize;
        let mut from = a;
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let to = a.lerp(&c, t).lerp(&c.lerp(&b, t), t);
            self.segment(from, to);
            from = to;
        }
    }

    /// 間を空けながら、`a`から`b`まで押していく。
    fn walk(&mut self, a: Tip, b: Tip) {
        let unit = self.unit();
        let Some(s) = &mut self.stamper else { return };
        let (gap, follow) = (s.stamp.gap.max(0.01), s.stamp.follow);
        let step = |t: Tip| (t.size * gap).max(unit * 0.5);
        let (way, len) = (b.at - a.at, (b.at - a.at).hypot());
        if len > 1e-6 {
            s.heading = Some(way.atan2());
        }
        let mut left = match s.left {
            Some(l) => l,
            None if follow && s.heading.is_none() => {
                s.waiting = Some(a);
                return;
            }
            None => {
                let first = s.waiting.take().unwrap_or(a);
                self.press(first);
                step(first)
            }
        };
        let mut pos = 0.0;
        while left <= len - pos && len > 1e-6 {
            pos += left;
            let tip = a.lerp(&b, pos / len);
            self.press(tip);
            left = step(tip);
        }
        if let Some(s) = &mut self.stamper {
            s.left = Some(left - (len - pos));
        }
    }
    /// 1か所に押す。塗るのは`lay`でまとめて行う。
    fn press(&mut self, tip: Tip) {
        let (to_px, limit) = (self.to_px, self.limit);
        let Some(s) = &mut self.stamper else { return };
        let p = s.stamp;
        s.left = s.left.or(Some(0.0));
        let (w, h, _) = s.mask.full();
        let (w, h) = (w as f64, h as f64);
        for _ in 0..p.count.clamp(1, 16) {
            let mut any = || s.dice.roll();
            let off = Vec2::new(any() - 0.5, any() - 0.5) * 2.0 * p.scatter * tip.size;
            let size = (tip.size * (1.0 - p.vary.clamp(0.0, 1.0) * any())).max(0.05);
            let turn = p.angle.to_radians() + (any() - 0.5) * std::f64::consts::TAU * p.spin + if p.follow { s.heading.unwrap_or(0.0) } else { 0.0 };
            let flow = tip.flow * p.flow * (1.0 - p.fade.clamp(0.0, 1.0) * any());
            let k = size / w.max(h);
            let m = to_px
                * Affine::translate(tip.at.to_vec2() + off)
                * Affine::rotate(turn)
                * Affine::scale_non_uniform(k, k * p.flat.clamp(0.02, 1.0))
                * Affine::translate((-w / 2.0, -h / 2.0));
            let b = m.transform_rect_bbox(Rect::new(0.0, 0.0, w, h)).inflate(1.0, 1.0);
            let area = [b.x0.floor(), b.y0.floor(), b.x1.ceil(), b.y1.ceil()].map(|v| v.clamp(-1e8, 1e8) as i32);
            let area = [area[0].max(limit[0]), area[1].max(limit[1]), area[2].min(limit[2]), area[3].min(limit[3])];
            if area[0] < area[2] && area[1] < area[3] && m.determinant().abs() > 1e-12 {
                s.dabs.push(Dab { to_nib: m.inverse(), area, flow: flow.clamp(0.0, 1.0) as f32 });
            }
        }
    }
    /// 押した分を、まとめて塗る。
    fn lay(&mut self) {
        let Some(s) = &mut self.stamper else { return };
        let dabs = std::mem::take(&mut s.dabs);
        let mut on: BTreeMap<(i32, i32), Vec<&Dab>> = BTreeMap::new();
        dabs.iter().for_each(|d| cells_in(d.area).for_each(|at| on.entry(at).or_default().push(d)));
        let mut work: Vec<_> = on.into_iter().map(|(at, list)| (at, list, self.cover.remove(&at).unwrap_or_else(|| vec![0; SIDE * SIDE]))).collect();
        work.par_iter_mut().for_each(|(at, list, px)| list.iter().for_each(|d| d.draw(&s.mask, *at, px)));
        for (at, _, px) in work {
            if !self.dirty.contains(&at) {
                self.dirty.push(at);
            }
            self.cover.insert(at, px);
        }
    }

    /// 太さの変わる棒を1本塗る。
    fn segment(&mut self, a: Tip, b: Tip) {
        if self.stamper.is_some() {
            return self.walk(a, b);
        }
        let reach = a.size.max(b.size) / 2.0 + self.unit();
        let c = self.to_px.as_coeffs();
        // 作業台での円は、描く先では傾いた楕円になる
        let (ex, ey) = (reach * c[0].hypot(c[2]), reach * c[1].hypot(c[3]));
        let (p, q) = (self.to_px * a.at, self.to_px * b.at);
        let area = [(p.x.min(q.x) - ex).floor(), (p.y.min(q.y) - ey).floor(), (p.x.max(q.x) + ex).ceil(), (p.y.max(q.y) + ey).ceil()].map(|v| v.clamp(-1e8, 1e8) as i32);
        let l = self.limit;
        let area = [area[0].max(l[0]), area[1].max(l[1]), area[2].min(l[2]), area[3].min(l[3])];
        let mut work: Vec<((i32, i32), Vec<u16>)> = cells_in(area).map(|at| (at, self.cover.remove(&at).unwrap_or_else(|| vec![0; SIDE * SIDE]))).collect();
        let shape = Bar { a, b, p, step: self.step, soft: self.soft, unit: self.unit() };
        let one = |(at, px): &mut ((i32, i32), Vec<u16>)| shape.draw(*at, area, px);
        if work.len() > 2 {
            work.par_iter_mut().for_each(one)
        } else {
            work.iter_mut().for_each(one)
        }
        for (at, px) in work {
            if !self.dirty.contains(&at) {
                self.dirty.push(at);
            }
            self.cover.insert(at, px);
        }
    }
    /// 縁のぎざぎざを抑える幅。描く先の画素が作業台より大きい時は、その1画素分
    fn unit(&self) -> f64 {
        self.step[0].cross(self.step[1]).abs().sqrt().max(1.0)
    }

    /// 前に呼んだ時から変わったますを、`before`に一筆を重ねた物へ作り直す。
    /// `ink`には、画素と塗る濃さ（0〜1）を渡す。
    pub fn apply<const N: usize>(&mut self, before: &Cells<N>, now: &mut Cells<N>, ink: impl Fn(&mut [u8], f32) + Sync) {
        self.lay();
        let dirty = std::mem::take(&mut self.dirty);
        let (grain, eye) = self.grain;
        let paper = if grain > 0.0 { paper() } else { &[] };
        // 薄く塗るほど、紙の高い所にだけ乗る
        let rough = |k: f32, (cy, cx): (i32, i32), i: usize| {
            let (x, y) = ((cx * CELL + (i % SIDE) as i32) as f32 / eye, (cy * CELL + (i / SIDE) as i32) as f32 / eye);
            k * (1.0 - grain + grain * ((k - wrapped(paper, PAPER, x, y)) / 0.35).clamp(0.0, 1.0))
        };
        let done: Vec<_> = dirty
            .into_par_iter()
            .filter_map(|at| {
                let cover = self.cover.get(&at).filter(|c| c.iter().any(|&v| v > 0))?;
                let mut px = before.cell(at).map_or_else(|| vec![before.base(); SIDE * SIDE * N], |c| c.to_vec());
                for (i, (p, &c)) in px.chunks_exact_mut(N).zip(cover).enumerate().filter(|(_, (_, c))| **c > 0) {
                    let k = c as f32 / 65535.0;
                    ink(p, if grain > 0.0 { rough(k, at, i) } else { k });
                }
                Some((at, Arc::new(px)))
            })
            .collect();
        done.into_iter().for_each(|(at, px)| now.put(at, px));
    }
}

impl Dab {
    fn draw(&self, mask: &Mask, (cy, cx): (i32, i32), px: &mut [u16]) {
        let (ox, oy) = (cx * CELL, cy * CELL);
        let a = self.area;
        let (x0, x1) = (a[0].max(ox), a[2].min(ox + CELL));
        // 描く先の1画素が、先端の絵の何画素分か。細かすぎる時は、縮めた絵を使う
        let dense = self.to_nib.determinant().abs().sqrt();
        let level = (dense.max(1.0).log2().round() as usize).min(mask.0.len() - 1);
        let (w, h, tip) = &mask.0[level];
        let (fw, fh, _) = mask.full();
        let m = Affine::scale_non_uniform(*w as f64 / fw as f64, *h as f64 / fh as f64) * self.to_nib;
        let c = m.as_coeffs();
        let (du, dv) = (c[0] as f32, c[1] as f32);
        let (w, h) = (*w as i32, *h as i32);
        let at = |x: i32, y: i32| if x < 0 || y < 0 || x >= w || y >= h { 0.0 } else { tip[(y * w + x) as usize] as f32 };
        for y in a[1].max(oy)..a[3].min(oy + CELL) {
            let p = m * Point::new(x0 as f64 + 0.5, y as f64 + 0.5);
            let (u0, v0) = (p.x as f32 - 0.5, p.y as f32 - 0.5);
            let row = &mut px[(y - oy) as usize * SIDE..][(x0 - ox) as usize..(x1 - ox) as usize];
            for (i, o) in row.iter_mut().enumerate() {
                let (u, v) = (u0 + du * i as f32, v0 + dv * i as f32);
                if u <= -1.0 || v <= -1.0 || u >= w as f32 || v >= h as f32 {
                    continue;
                }
                let (fu, fv) = (u.floor(), v.floor());
                let (tu, tv, x, y) = (u - fu, v - fv, fu as i32, fv as i32);
                let line = |y| at(x, y) * (1.0 - tu) + at(x + 1, y) * tu;
                let k = (line(y) * (1.0 - tv) + line(y + 1) * tv) / 255.0 * self.flow;
                let now = *o as f32;
                *o = (now + (65535.0 - now) * k + 0.5) as u16;
            }
        }
    }
}

struct Bar {
    a: Tip,
    b: Tip,
    /// `a`の、描く先での位置
    p: Point,
    step: [Vec2; 2],
    soft: f64,
    unit: f64,
}

impl Bar {
    fn draw(&self, (cy, cx): (i32, i32), area: [i32; 4], px: &mut [u16]) {
        let (ox, oy) = (cx * CELL, cy * CELL);
        let (x0, x1) = (area[0].max(ox), area[2].min(ox + CELL));
        let f = |v: Vec2| (v.x as f32, v.y as f32);
        let (sx, sy) = (f(self.step[0]), f(self.step[1]));
        let dir = f(self.b.at - self.a.at);
        let len2 = dir.0 * dir.0 + dir.1 * dir.1;
        let inv = if len2 > 1e-9 { 1.0 / len2 } else { 0.0 };
        let (r0, dr) = (self.a.size as f32 / 2.0, (self.b.size - self.a.size) as f32 / 2.0);
        let (f0, df) = (self.a.flow as f32, (self.b.flow - self.a.flow) as f32);
        let (unit, soft) = (self.unit as f32, self.soft as f32);
        for y in area[1].max(oy)..area[3].min(oy + CELL) {
            let (qx, qy) = ((x0 as f64 + 0.5 - self.p.x) as f32, (y as f64 + 0.5 - self.p.y) as f32);
            let row = &mut px[(y - oy) as usize * SIDE..][(x0 - ox) as usize..(x1 - ox) as usize];
            for (i, o) in row.iter_mut().enumerate() {
                let q = qx + i as f32;
                let v = (sx.0 * q + sy.0 * qy, sx.1 * q + sy.1 * qy);
                let t = ((v.0 * dir.0 + v.1 * dir.1) * inv).clamp(0.0, 1.0);
                let (dx, dy) = (v.0 - dir.0 * t, v.1 - dir.1 * t);
                let r = r0 + dr * t;
                let far = r + unit * 0.5 - (dx * dx + dy * dy).sqrt();
                if far <= 0.0 {
                    continue;
                }
                let w = (r * soft).max(unit);
                let k = (far / w).min(1.0);
                // ぼかした縁は、急に始まって急に終わる感じをなくす
                let k = if w > unit * 1.5 { k * k * (3.0 - 2.0 * k) } else { k };
                // 1画素より細い線は、薄くすることで細く見せる
                let a = k * (r * 2.0 / unit).min(1.0) * (f0 + df * t);
                *o = (*o).max((a.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16);
            }
        }
    }
}

fn byte(v: f32) -> u8 {
    (v + 0.5).clamp(0.0, 255.0) as u8
}
/// 色を塗る。
pub fn paint(c: Color, opacity: f32) -> impl Fn(&mut [u8], f32) + Sync {
    let [r, g, b, a] = c.0.map(f32::from);
    move |p, k| {
        let k = k * opacity * a / 255.0;
        let under = p[3] as f32 / 255.0 * (1.0 - k);
        let all = k + under;
        if all > 0.0 {
            for (p, c) in p.iter_mut().zip([r, g, b]) {
                *p = byte((c * k + *p as f32 * under) / all);
            }
        }
        p[3] = byte(all * 255.0);
    }
}
/// 描いた物を消す。
pub fn erase(opacity: f32) -> impl Fn(&mut [u8], f32) + Sync {
    move |p, k| p[3] = byte(p[3] as f32 * (1.0 - k * opacity))
}
/// マスクで隠す。
pub fn hide(opacity: f32) -> impl Fn(&mut [u8], f32) + Sync {
    move |p, k| p[0] = byte(p[0] as f32 + (255.0 - p[0] as f32) * k * opacity)
}
/// 隠した所を戻す。
pub fn show(opacity: f32) -> impl Fn(&mut [u8], f32) + Sync {
    move |p, k| p[0] = byte(p[0] as f32 * (1.0 - k * opacity))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [i32; 4] = [-4000, -4000, 4000, 4000];
    fn tip(x: f64, y: f64, size: f64) -> Tip {
        Tip { at: Point::new(x, y), size, flow: 1.0 }
    }
    fn draw(t: &mut Trace, before: &Cells<4>) -> Cells<4> {
        let mut now = before.clone();
        t.apply(before, &mut now, paint(Color::rgb(200, 30, 40), 1.0));
        now
    }

    #[test]
    fn a_stroke_is_solid_and_even() {
        let blank = Cells::<4>::new(0);
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL);
        [(100.0, 100.0), (180.0, 100.0), (420.0, 100.0)].into_iter().for_each(|(x, y)| t.push(tip(x, y, 20.0)));
        t.finish();
        let c = draw(&mut t, &blank);
        // 速く動かした所も途切れず、端から端まで同じ太さになる
        (100..420).for_each(|x| assert_eq!(c.get(x, 100), [200, 30, 40, 255], "x={x}"));
        assert_eq!((c.get(300, 92)[3], c.get(300, 88)[3]), (255, 0));
        assert_eq!(c.ink(), Some([90, 90, 430, 110]));
    }

    #[test]
    fn crossing_itself_does_not_get_darker() {
        let blank = Cells::<4>::new(0);
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL);
        for (x, y) in [(0.0, 50.0), (100.0, 50.0), (0.0, 50.0), (100.0, 50.0)] {
            t.push(Tip { flow: 0.5, ..tip(x, y, 10.0) });
        }
        t.finish();
        let c = draw(&mut t, &blank);
        assert_eq!(c.get(50, 50)[3], 128);
    }

    #[test]
    fn pressure_changes_width_smoothly() {
        let blank = Cells::<4>::new(0);
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL);
        t.push(tip(0.0, 0.0, 2.0));
        t.push(tip(200.0, 0.0, 40.0));
        t.finish();
        let c = draw(&mut t, &blank);
        let width = |x: i32| (-30..30).filter(|&y| c.get(x, y)[3] > 127).count();
        let w: Vec<usize> = [20, 60, 100, 140, 180].map(width).to_vec();
        assert!(w.windows(2).all(|w| w[0] < w[1]), "{w:?}");
    }

    #[test]
    fn a_scaled_layer_gets_the_same_size_on_screen() {
        // 2倍に見せているレイヤーでは、描く先の画素は半分になる
        let blank = Cells::<4>::new(0);
        let m = Affine::translate((100.0, 0.0)) * Affine::rotate(0.5) * Affine::scale(2.0);
        let mut t = Trace::new(m, 0.0, 0.0, ALL);
        t.push(tip(300.0, 200.0, 40.0));
        let c = draw(&mut t, &blank);
        let p = m.inverse() * Point::new(300.0, 200.0);
        let [x0, y0, x1, y1] = c.ink().unwrap();
        assert!(((x1 - x0) - 20).abs() <= 2 && ((y1 - y0) - 20).abs() <= 2);
        assert!((x0 as f64 + x1 as f64) / 2.0 - p.x < 1.0 && (y0 as f64 + y1 as f64) / 2.0 - p.y < 1.0);
    }

    #[test]
    fn erasing_and_hiding() {
        let full = Cells::<4>::from_flat(0, 0, 0, 100, 100, &[9, 8, 7, 255].repeat(100 * 100));
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL);
        t.push(tip(50.0, 50.0, 20.0));
        let mut now = full.clone();
        t.apply(&full, &mut now, erase(1.0));
        assert_eq!((now.get(50, 50)[3], now.get(20, 20)), (0, [9, 8, 7, 255]));

        let none = Cells::<1>::new(0);
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL);
        t.push(tip(50.0, 50.0, 20.0));
        let mut m = none.clone();
        t.apply(&none, &mut m, hide(1.0));
        assert_eq!((m.get(50, 50), m.get(20, 20)), ([255], [0]));
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL);
        t.push(tip(50.0, 50.0, 40.0));
        let mut back = m.clone();
        t.apply(&m, &mut back, show(1.0));
        assert!(back.is_empty(), "全部戻せば、マスクは空になる");
    }

    #[test]
    fn steadying_smooths_a_shaky_hand() {
        let wobble = |steady: f64| {
            let mut t = Trace::new(Affine::IDENTITY, 0.0, steady, ALL);
            (0..60).for_each(|i| t.push(tip(i as f64 * 5.0, if i % 6 < 3 { 0.0 } else { 9.0 }, 4.0)));
            t.finish();
            let c = draw(&mut t, &Cells::new(0));
            let top: Vec<i32> = (100..200).map(|x| (-20..30).find(|&y| c.get(x, y)[3] > 127).unwrap()).collect();
            top.iter().max().unwrap() - top.iter().min().unwrap()
        };
        let (off, on) = (wobble(0.0), wobble(0.8));
        assert!(on * 2 < off, "{off} {on}");
    }

    /// 横に引いた線を、形のあるペン先で描く。
    fn stamped(stamp: Stamp, mask: Mask, grain: f64) -> Cells<4> {
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL).stamped(stamp, Arc::new(mask), 5).on_paper(grain, 20.0);
        [0.0, 90.0, 300.0].into_iter().for_each(|x| t.push(tip(x, 0.0, 20.0)));
        t.finish();
        draw(&mut t, &Cells::new(0))
    }

    #[test]
    fn stamps_are_evenly_spaced() {
        // 40画素ごとに、直径20の丸が並ぶ。動かす速さには左右されない
        let c = stamped(Stamp { gap: 2.0, ..Default::default() }, Mask::round(0.0), 0.0);
        let row: Vec<bool> = (-15..=315).map(|x| c.get(x, 0)[3] > 127).collect();
        let starts: Vec<i32> = (1..row.len()).filter(|&i| row[i] && !row[i - 1]).map(|i| i as i32 - 15).collect();
        assert_eq!(starts.len(), 8, "{starts:?}");
        assert!(starts.iter().enumerate().all(|(i, x)| (x - (i as i32 * 40 - 10)).abs() <= 1), "{starts:?}");
        // 詰めて押せば、1本の線になる
        let c = stamped(Stamp { gap: 0.1, ..Default::default() }, Mask::round(0.0), 0.0);
        assert!((0..300).all(|x| c.get(x, 0) == [200, 30, 40, 255]));
        assert_eq!((c.get(150, 8)[3], c.get(150, 12)[3]), (255, 0));
    }

    #[test]
    fn stamps_scatter_turn_and_repeat_the_same_way() {
        let s = Stamp { gap: 1.0, scatter: 1.5, count: 3, spin: 1.0, vary: 0.8, ..Default::default() };
        let (a, b) = (stamped(s, Mask::round(0.0), 0.0), stamped(s, Mask::round(0.0), 0.0));
        (-50..350).flat_map(|x| (-50..50).map(move |y| (x, y))).for_each(|(x, y)| assert_eq!(a.get(x, y), b.get(x, y), "同じ種なら同じ絵になる"));
        let [_, y0, _, y1] = a.ink().unwrap();
        assert!(y0 < -20 && y1 > 20 && y0 >= -42 && y1 <= 42, "{y0} {y1}");
    }

    #[test]
    fn a_nib_follows_the_stroke() {
        // 横長の先端は、縦に引くと縦長に向く
        let bar = || Mask::new(40, 10, vec![255; 400]);
        let down = |follow: bool| {
            let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL).stamped(Stamp { gap: 9.0, follow, ..Default::default() }, Arc::new(bar()), 1);
            t.push(tip(0.0, 0.0, 40.0));
            t.push(tip(0.0, 60.0, 40.0));
            t.finish();
            draw(&mut t, &Cells::new(0)).ink().unwrap()
        };
        assert_eq!(down(false), [-20, -5, 20, 5]);
        assert_eq!(down(true), [-5, -20, 5, 20]);
        // 1点だけ押しても描ける
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL).stamped(Stamp { follow: true, ..Default::default() }, Arc::new(bar()), 1);
        t.push(tip(0.0, 0.0, 40.0));
        t.finish();
        assert_eq!(draw(&mut t, &Cells::new(0)).ink(), Some([-20, -5, 20, 5]));
    }

    #[test]
    fn weak_stamps_build_up_to_solid() {
        let c = stamped(Stamp { gap: 0.02, flow: 0.15, ..Default::default() }, Mask::round(0.0), 0.0);
        assert!(c.get(150, 0)[3] == 255, "{:?}", c.get(150, 0));
    }

    #[test]
    fn paper_shows_through() {
        let c = |grain| stamped(Stamp { gap: 0.1, ..Default::default() }, Mask::round(0.0), grain);
        let holes = |c: &Cells<4>| (0..300).flat_map(|x| (-7..7).map(move |y| (x, y))).filter(|&(x, y)| c.get(x, y)[3] < 128).count() * 100 / (300 * 14);
        assert_eq!(holes(&c(0.0)), 0);
        let h = holes(&c(1.0));
        assert!((8..35).contains(&h), "{h}%");
    }
}
