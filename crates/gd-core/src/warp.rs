//! 絵の自由な変形。元の画素を残し、どこへ動かすかだけを持つので、何度直しても画質が落ちない。

use std::{ops::Range, sync::Arc};

use kurbo::{Affine, BezPath, Point, Rect, Shape as _, Vec2};
use rayon::prelude::*;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

use crate::{Asset, Cells, letter::bend_path};

/// 1枚の画素の、1辺の上限
const MAX: f64 = 16384.0;
/// 画素を描く時に、格子をさらに分ける細かさ（元の絵の画素）
const FINE: f64 = 8.0;

/// 変形の場。格子の点ごとに、どれだけ動かすかを持つ。間はなめらかにつなぐ。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Field {
    /// 左上の点の場所
    from: [f64; 2],
    step: [f64; 2],
    cols: usize,
    rows: usize,
    #[serde(serialize_with = "pack", deserialize_with = "unpack")]
    d: Vec<[f32; 2]>,
}

/// 変形した絵の、変形の仕方と元の絵。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Warped {
    pub field: Arc<Field>,
    /// 変形する前の絵
    pub flat: Arc<Asset>,
}

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// 64分の1画素の細かさの整数を、短い文字の並びにする。
fn pack<S: Serializer>(d: &[[f32; 2]], s: S) -> Result<S::Ok, S::Error> {
    let mut out = String::new();
    let mut last = [0i64; 2];
    for v in d {
        for i in 0..2 {
            let now = (v[i] as f64 * 64.0).round() as i64;
            // 隣とほぼ同じなので、差だけを書く
            let diff = now - std::mem::replace(&mut last[i], now);
            let mut n = ((diff << 1) ^ (diff >> 63)) as u64;
            loop {
                let more = n > 31;
                out.push(DIGITS[(n & 31) as usize | if more { 32 } else { 0 }] as char);
                n >>= 5;
                if !more {
                    break;
                }
            }
        }
    }
    s.serialize_str(&out)
}
fn unpack<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<[f32; 2]>, D::Error> {
    let s = String::deserialize(d)?;
    let (mut out, mut last, mut one) = (vec![], [0i64; 2], vec![]);
    let (mut n, mut shift) = (0u64, 0);
    for c in s.bytes() {
        let v = DIGITS.iter().position(|&x| x == c).ok_or_else(|| D::Error::custom("変形の値が壊れています"))? as u64;
        if shift > 55 {
            return Err(D::Error::custom("変形の値が大きすぎます"));
        }
        n |= (v & 31) << shift;
        shift += 5;
        if v & 32 == 0 {
            let i = one.len();
            last[i] += (n >> 1) as i64 ^ -((n & 1) as i64);
            one.push(last[i] as f32 / 64.0);
            (n, shift) = (0, 0);
            if let [x, y] = one[..] {
                out.push([x, y]);
                one.clear();
            }
        }
    }
    Ok(out)
}

fn cubic(t: f64) -> [f64; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [(-t3 + 2.0 * t2 - t) / 2.0, (3.0 * t3 - 5.0 * t2 + 2.0) / 2.0, (-3.0 * t3 + 4.0 * t2 + t) / 2.0, (t3 - t2) / 2.0]
}

impl Field {
    /// `area`を覆う、まだ何も動かしていない場。`m`は画面への変形で、どのレイヤーの格子も画面の上で揃うようにする。
    /// `long`は、一緒に変形する物の全体の長さ（画面の画素）。
    pub fn still(area: Rect, m: Affine, long: f64) -> Field {
        let pitch = (long.max(1.0) / 128.0).log2().ceil().exp2();
        let c = m.as_coeffs();
        let straight = c[1] == 0.0 && c[2] == 0.0;
        let axis = |lo: f64, hi: f64, k: f64, shift: f64| {
            let step = pitch / k.abs().max(1e-6);
            // 細すぎる格子にしない
            let step = step.max((hi - lo) / 512.0).max(1e-3);
            let phase = if straight && k != 0.0 { -shift / k } else { 0.0 };
            let first = ((lo - phase) / step).floor() - 2.0;
            let last = ((hi - phase) / step).ceil() + 2.0;
            (phase + first * step, step, (last - first) as usize + 1)
        };
        let (kx, ky) = if straight { (c[0], c[3]) } else { (c[0].hypot(c[1]), c[2].hypot(c[3])) };
        let (x, sx, cols) = axis(area.x0, area.x1, kx, c[4]);
        let (y, sy, rows) = axis(area.y0, area.y1, ky, c[5]);
        Field { from: [x, y], step: [sx, sy], cols, rows, d: vec![[0.0; 2]; cols * rows] }
    }
    /// 値がそろっているか。読み込んだ物を使う前に確かめる。
    pub fn is_whole(&self) -> bool {
        self.cols >= 2 && self.rows >= 2 && self.d.len() == self.cols * self.rows && self.step.iter().all(|s| *s > 0.0) && self.from.iter().chain(&self.step).all(|v| v.is_finite())
    }
    /// どこも動かしていないか。
    pub fn is_still(&self) -> bool {
        self.d.iter().all(|d| d[0].abs() < 0.01 && d[1].abs() < 0.01)
    }
    fn node(&self, i: usize) -> Point {
        Point::new(self.from[0] + (i % self.cols) as f64 * self.step[0], self.from[1] + (i / self.cols) as f64 * self.step[1])
    }
    fn covers(&self, r: Rect) -> bool {
        let to = self.node(self.d.len() - 1);
        self.from[0] + self.step[0] <= r.x0 && self.from[1] + self.step[1] <= r.y0 && to.x - self.step[0] >= r.x1 && to.y - self.step[1] >= r.y1
    }

    /// 元の点`p`の、動いた後の場所。
    pub fn at(&self, p: Point) -> Point {
        let axis = |v: f64, from: f64, step: f64, n: usize| {
            let g = ((v - from) / step).clamp(0.0, (n - 1) as f64);
            let i = (g as usize).min(n - 2);
            (i, cubic(g - i as f64))
        };
        let (i, wx) = axis(p.x, self.from[0], self.step[0], self.cols);
        let (j, wy) = axis(p.y, self.from[1], self.step[1], self.rows);
        let (mut x, mut y) = (0.0, 0.0);
        for (b, wy) in wy.iter().enumerate() {
            let row = (j + b).saturating_sub(1).min(self.rows - 1) * self.cols;
            for (a, wx) in wx.iter().enumerate() {
                let d = self.d[row + (i + a).saturating_sub(1).min(self.cols - 1)];
                x += d[0] as f64 * wx * wy;
                y += d[1] as f64 * wx * wy;
            }
        }
        p + Vec2::new(x, y)
    }
    /// 動いた後の点`q`の、元の場所。
    pub fn back(&self, q: Point) -> Point {
        let mut p = q;
        let mut best = (f64::MAX, q);
        for i in 0..60 {
            let miss = q - self.at(p);
            if miss.hypot() < best.0 {
                best = (miss.hypot(), p);
            }
            if best.0 < 0.01 {
                break;
            }
            p += miss * if i < 20 { 1.0 } else { 0.5 };
        }
        best.1
    }

    /// それぞれの点の、動いた後の場所を、さらに動かす。`f`には、元の場所と今の場所を渡す。
    pub fn then(&self, f: impl Fn(Point, Point) -> Point + Sync) -> Field {
        let mut out = self.clone();
        out.d.par_iter_mut().enumerate().with_min_len(1024).for_each(|(i, d)| {
            let p = self.node(i);
            let q = f(p, p + Vec2::new(d[0] as f64, d[1] as f64)) - p;
            *d = [q.x, q.y].map(|v| v.clamp(-1e5, 1e5) as f32);
        });
        out
    }
    /// 格子の間隔（`m`で移した先での長さ）。
    pub fn pitch(&self, m: Affine) -> f64 {
        let c = m.as_coeffs();
        (self.step[0] * c[0].hypot(c[1])).max(self.step[1] * c[2].hypot(c[3]))
    }
    /// 覚えておくのに使う大きさ。
    pub fn bytes(&self) -> usize {
        self.d.len() * size_of::<[f32; 2]>()
    }
    /// 同じ動きを、`area`を覆う、十分に細かい格子で持ち直した物。もう十分ならそのまま。
    pub fn fitted(&self, area: Rect, m: Affine, long: f64) -> Field {
        let new = Field::still(area, m, long);
        if self.covers(area) && self.step[0] <= new.step[0] * 1.01 && self.step[1] <= new.step[1] * 1.01 { self.clone() } else { new.then(|p, _| self.at(p)) }
    }
    /// 絵の大きさが変わった時に、同じ割合で伸ばした物。
    pub fn scaled(&self, x: f64, y: f64) -> Field {
        let k = [x, y];
        let mut out = self.clone();
        (0..2).for_each(|i| (out.from[i], out.step[i]) = (self.from[i] * k[i], self.step[i] * k[i]));
        out.d.iter_mut().for_each(|d| *d = [d[0] * x as f32, d[1] * y as f32]);
        out
    }

    /// 線を変形する。
    pub fn path(&self, p: &BezPath) -> BezPath {
        let b = p.bounding_box();
        let size = (b.width() + b.height()).max(1e-6);
        bend_path(p, size * 2e-4, size * 1e-5, &|p| self.at(p))
    }

    /// `old`と違う点の範囲（列、行）。格子が違えば全部。
    fn apart(&self, old: &Field) -> Option<(Range<usize>, Range<usize>)> {
        if (self.from, self.step, self.cols, self.rows) != (old.from, old.step, old.cols, old.rows) {
            return Some((0..self.cols, 0..self.rows));
        }
        let (mut x, mut y) = (usize::MAX..0, usize::MAX..0);
        for (j, (a, b)) in self.d.chunks(self.cols).zip(old.d.chunks(self.cols)).enumerate() {
            if let Some(i) = a.iter().zip(b).position(|(a, b)| a != b) {
                let last = a.iter().zip(b).rposition(|(a, b)| a != b).unwrap_or(i);
                x = x.start.min(i)..x.end.max(last + 1);
                y = y.start.min(j)..j + 1;
            }
        }
        (x.start < x.end).then_some((x, y))
    }
}

/// 変形する前の画素。外側は`base`が続いているとみなす。
struct Source<'a, const N: usize> {
    px: &'a [u8],
    /// 左上の場所
    at: [i32; 2],
    w: usize,
    h: usize,
    base: u8,
}

impl<const N: usize> Source<'_, N> {
    fn rect(&self) -> Rect {
        Rect::new(self.at[0] as f64, self.at[1] as f64, self.at[0] as f64 + self.w as f64, self.at[1] as f64 + self.h as f64)
    }
    /// 左上の画素の真ん中を0とした場所の色を、`sum`に足す。色はアルファで重みを付ける。
    #[inline]
    fn add(&self, u: f32, v: f32, sum: &mut [f32; N]) {
        let (x, y) = (u.floor(), v.floor());
        let (fx, fy) = (u - x, v - y);
        let (x, y) = (x as i64, y as i64);
        for (dx, dy, k) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
            if k == 0.0 {
                continue;
            }
            let (x, y) = (x + dx, y + dy);
            if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
                sum[N - 1] += self.base as f32 * k;
                continue;
            }
            let p = &self.px[(y as usize * self.w + x as usize) * N..][..N];
            if N == 4 {
                let a = p[3] as f32 * k;
                (0..3).for_each(|i| sum[i] += p[i] as f32 * a);
                sum[3] += a;
            } else {
                sum[N - 1] += p[N - 1] as f32 * k;
            }
        }
    }
}

/// 細かく分けた格子。角の点は、動いた後の場所を持つ。
struct Mesh {
    /// 元の絵での、列と行の場所
    xs: Vec<f64>,
    ys: Vec<f64>,
    to: Vec<Point>,
}

impl Mesh {
    fn new(f: &Field, r: Rect) -> Mesh {
        let lines = |lo: f64, hi: f64, from: f64, step: f64| {
            // 格子の線を必ず通るように分ける
            let n = (step / FINE).ceil().clamp(1.0, 8.0);
            let s = step / n;
            let (a, b) = (((lo - 1.0 - from) / s).floor() as i64, ((hi + 1.0 - from) / s).ceil() as i64);
            let mut v: Vec<f64> = (a..=b).map(|i| from + i as f64 * s).collect();
            // 絵のすぐ外側までで止める
            (v[0], v[(b - a) as usize]) = (lo - 1.0, hi + 1.0);
            v
        };
        let (xs, ys) = (lines(r.x0, r.x1, f.from[0], f.step[0]), lines(r.y0, r.y1, f.from[1], f.step[1]));
        let to = ys.par_iter().flat_map_iter(|&y| xs.iter().map(move |&x| f.at(Point::new(x, y)))).collect();
        Mesh { xs, ys, to }
    }
    fn reach(&self, xs: Range<usize>, ys: Range<usize>) -> Option<Rect> {
        ys.flat_map(|j| self.to[j * self.xs.len() + xs.start..j * self.xs.len() + xs.end].iter()).map(|p| Rect::from_points(*p, *p)).reduce(|a, b| a.union(b))
    }
    /// 全体の範囲。
    fn whole(&self) -> [i32; 4] {
        let r = self.reach(0..self.xs.len(), 0..self.ys.len()).unwrap_or(Rect::ZERO).expand();
        let (x, y) = (r.x0.clamp(-1e7, 1e7), r.y0.clamp(-1e7, 1e7));
        [x, y, x + r.width().clamp(1.0, MAX), y + r.height().clamp(1.0, MAX)].map(|v| v as i32)
    }
    /// 場の点の範囲が変わった時に、描き直す範囲。
    fn touched(&self, f: &Field, (x, y): &(Range<usize>, Range<usize>)) -> Option<Rect> {
        let part = |v: &[f64], r: &Range<usize>, from: f64, step: f64| {
            let (lo, hi) = (from + (r.start as f64 - 2.0) * step, from + (r.end as f64 + 1.0) * step);
            let (a, b) = (v.partition_point(|&v| v < lo).saturating_sub(1), (v.partition_point(|&v| v <= hi) + 1).min(v.len()));
            a..b
        };
        let (x, y) = (part(&self.xs, x, f.from[0], f.step[0]), part(&self.ys, y, f.from[1], f.step[1]));
        if x.len() < 2 || y.len() < 2 { None } else { self.reach(x, y) }
    }

    /// `out`の範囲の画素を作る。`only`の外は、`px`に入っている物を残す。
    fn draw<const N: usize>(&self, src: &Source<N>, out: [i32; 4], only: [i32; 4], px: &mut [u8]) {
        const BAND: usize = 24;
        let w = (out[2] - out[0]) as usize;
        let only = [only[0].max(out[0]), only[1].max(out[1]), only[2].min(out[2]), only[3].min(out[3])];
        if only[0] >= only[2] || only[1] >= only[3] {
            return;
        }
        // 帯ごとに、掛かる四角を分けておく
        let (nx, ny) = (self.xs.len(), self.ys.len());
        let bands = (px.len() / N / w).div_ceil(BAND);
        let mut list: Vec<Vec<u32>> = vec![vec![]; bands];
        for j in 0..ny - 1 {
            for i in 0..nx - 1 {
                let c = [self.to[j * nx + i], self.to[j * nx + i + 1], self.to[(j + 1) * nx + i], self.to[(j + 1) * nx + i + 1]];
                let (lo, hi) = c.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
                if hi < only[1] as f64 || lo > only[3] as f64 {
                    continue;
                }
                let band = |y: f64| ((y - out[1] as f64) / BAND as f64).clamp(0.0, (bands - 1) as f64) as usize;
                (band(lo)..=band(hi)).for_each(|b| list[b].push((j * nx + i) as u32));
            }
        }
        px.par_chunks_mut(w * N * BAND).zip(&list).enumerate().for_each(|(b, (px, list))| {
            let top = out[1] + (b * BAND) as i32;
            let area = [only[0], only[1].max(top), only[2], only[3].min(top + (px.len() / N / w) as i32)];
            if area[1] >= area[3] {
                return;
            }
            for y in area[1]..area[3] {
                let row = &mut px[(y - top) as usize * w * N..][(area[0] - out[0]) as usize * N..(area[2] - out[0]) as usize * N];
                if N == 4 { row.fill(0) } else { row.fill(src.base) }
            }
            for &q in list {
                let (i, j) = (q as usize % nx, q as usize / nx);
                let c = |a: usize, b: usize| (self.to[(j + b) * nx + i + a], Point::new(self.xs[i + a], self.ys[j + b]));
                let (a, b, d, e) = (c(0, 0), c(1, 0), c(0, 1), c(1, 1));
                triangle(src, [a, b, e], area, [out[0], top], w, px);
                triangle(src, [a, e, d], area, [out[0], top], w, px);
            }
        });
    }
}

/// 3つの角（動いた後の場所、元の場所）の中を描く。
fn triangle<const N: usize>(src: &Source<N>, t: [(Point, Point); 3], area: [i32; 4], from: [i32; 2], w: usize, px: &mut [u8]) {
    let (a, b) = (t[1].0 - t[0].0, t[2].0 - t[0].0);
    let det = a.cross(b);
    if det.abs() < 1e-9 || !det.is_finite() {
        return;
    }
    let (p, q) = (t[1].1 - t[0].1, t[2].1 - t[0].1);
    // 1画素進んだ時の、元の絵での動き
    let dx = (p * b.y - q * a.y) / det;
    let dy = (q * a.x - p * b.x) / det;
    // 縮む所では、細かく分けて平均する
    let n = (dx.hypot().max(dy.hypot()) - 0.25).ceil().clamp(1.0, 6.0) as usize;
    let (lo, hi) = t.iter().fold((f64::MAX, f64::MIN), |(l, h), c| (l.min(c.0.y), h.max(c.0.y)));
    let first = ((lo - 0.5).ceil().max(area[1] as f64)) as i32;
    let last = ((hi - 0.5).ceil().min(area[3] as f64)) as i32;
    let taps: Vec<(f32, f32)> = (0..n * n)
        .map(|i| {
            let s = |v: usize| (v as f64 + 0.5) / n as f64 - 0.5;
            let d = dx * s(i % n) + dy * s(i / n);
            (d.x as f32, d.y as f32)
        })
        .collect();
    for y in first..last {
        let yc = y as f64 + 0.5;
        let (mut l, mut r) = (f64::MAX, f64::MIN);
        for (i, k) in [(0, 1), (1, 2), (2, 0)] {
            // 隣の三角と同じ境目になるよう、いつも同じ向きで計算する
            let (mut a, mut b) = (t[i].0, t[k].0);
            if (b.y, b.x) < (a.y, a.x) {
                std::mem::swap(&mut a, &mut b);
            }
            if a.y <= yc && yc < b.y {
                let x = a.x + (yc - a.y) * (b.x - a.x) / (b.y - a.y);
                (l, r) = (l.min(x), r.max(x));
            }
        }
        let x0 = (l - 0.5).ceil().max(area[0] as f64);
        let x1 = (r - 0.5).ceil().min(area[2] as f64);
        if !(x0 < x1) {
            continue;
        }
        let (x0, x1) = (x0 as i32, x1 as i32);
        let start = t[0].1 + dx * (x0 as f64 + 0.5 - t[0].0.x) + dy * (yc - t[0].0.y);
        let (u, v) = (start.x - src.at[0] as f64 - 0.5, start.y - src.at[1] as f64 - 0.5);
        // 動いていない所では、元の画素とぴったり同じになるようにする
        let near = |v: f64| if (v - v.round()).abs() < 1e-3 { v.round() } else { v };
        let (u, v) = (near(u), near(v));
        let row = &mut px[((y - from[1]) as usize * w + (x0 - from[0]) as usize) * N..][..(x1 - x0) as usize * N];
        for (i, o) in row.chunks_exact_mut(N).enumerate() {
            let (u, v) = ((u + dx.x * i as f64) as f32, (v + dx.y * i as f64) as f32);
            let mut sum = [0.0f32; N];
            taps.iter().for_each(|(a, b)| src.add(u + a, v + b, &mut sum));
            let all = sum[N - 1];
            if N == 4 && all > 0.0 {
                (0..3).for_each(|i| o[i] = (sum[i] / all + 0.5) as u8);
            }
            o[N - 1] = (all / taps.len() as f32 + 0.5) as u8;
        }
    }
}

impl Asset {
    /// 変形する前の絵。
    pub fn flat(&self) -> &Asset {
        self.warp.as_ref().map_or(self, |w| &w.flat)
    }
    pub fn field(&self) -> Option<&Arc<Field>> {
        self.warp.as_ref().map(|w| &w.field)
    }
    /// 元の絵を`field`で変形した物。前の変形は置き換える。何も動かさなければ、元の絵に戻る。
    pub fn bent(&self, field: Option<Arc<Field>>) -> Asset {
        self.bent_from(field, None)
    }
    /// `old`は、同じ元の絵を変形した前の結果。変わった所だけを描き直せる。
    pub fn bent_from(&self, field: Option<Arc<Field>>, old: Option<&Asset>) -> Asset {
        let flat = self.warp.as_ref().map_or_else(|| Arc::new(self.clone()), |w| w.flat.clone());
        let Some(field) = field.filter(|f| f.is_whole() && !f.is_still() && flat.width > 0 && flat.height > 0) else { return (*flat).clone() };
        let src = Source::<4> { px: &flat.pixels, at: flat.origin, w: flat.width as usize, h: flat.height as usize, base: 0 };
        let mesh = Mesh::new(&field, src.rect());
        let out = mesh.whole();
        let (w, h) = ((out[2] - out[0]) as usize, (out[3] - out[1]) as usize);
        let mut px = vec![0u8; w * h * 4];
        let old = old.and_then(|o| Some((o, o.warp.as_ref()?))).filter(|(_, o)| Arc::ptr_eq(&o.flat.pixels, &flat.pixels) && o.flat.origin == flat.origin);
        let mut only = Some(out);
        if let Some((o, was)) = old {
            only = None;
            if let Some(part) = field.apart(&was.field) {
                let before = Mesh::new(&was.field, src.rect());
                let r = mesh.touched(&field, &part).into_iter().chain(before.touched(&field, &part)).reduce(|a, b| a.union(b));
                only = r.map(|r| r.inflate(1.0, 1.0).expand()).map(|r| [r.x0, r.y0, r.x1, r.y1].map(|v| v.clamp(-1e8, 1e8) as i32));
            }
            // 重なる所は、前の結果を写す
            let (ox, oy) = (o.origin[0], o.origin[1]);
            let (x0, x1) = (out[0].max(ox), out[2].min(ox + o.width as i32));
            if x0 < x1 {
                let n = (x1 - x0) as usize * 4;
                px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
                    let y = y as i32 + out[1] - oy;
                    if (0..o.height as i32).contains(&y) {
                        let from = (y as usize * o.width as usize + (x0 - ox) as usize) * 4;
                        row[(x0 - out[0]) as usize * 4..][..n].copy_from_slice(&o.pixels[from..from + n]);
                    }
                });
            }
        }
        if let Some(only) = only {
            mesh.draw(&src, out, only, &mut px);
        }
        Asset {
            name: self.name.clone(),
            width: w as u32,
            height: h as u32,
            origin: [out[0], out[1]],
            source: self.source.clone(),
            cut: None,
            pixels: Arc::new(px),
            warp: Some(Warped { field, flat }),
        }
    }
}

impl<const N: usize> Cells<N> {
    /// 描いた絵やマスクを変形した物。
    pub fn bent(&self, field: &Field) -> Cells<N> {
        let Some(ink) = self.ink() else { return self.clone() };
        let px = self.flat(ink);
        let src = Source::<N> { px: &px, at: [ink[0], ink[1]], w: (ink[2] - ink[0]) as usize, h: (ink[3] - ink[1]) as usize, base: self.base() };
        let mesh = Mesh::new(field, src.rect());
        let out = mesh.whole();
        let (w, h) = ((out[2] - out[0]) as u32, (out[3] - out[1]) as u32);
        let mut to = vec![self.base(); w as usize * h as usize * N];
        mesh.draw(&src, out, out, &mut to);
        Cells::from_flat(self.base(), out[0], out[1], w, h, &to)
    }
}

// ---- 動かし方

/// 四角から、別の四角への写し方。遠近も付く。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad([f64; 8]);

impl Quad {
    /// 左上から時計回りの角`from`を、`to`へ移す。つぶれた形などで作れなければNone。
    pub fn new(from: [Point; 4], to: [Point; 4]) -> Option<Quad> {
        let (a, b) = (Self::square(from)?, Self::square(to)?);
        // 真ん中の正方形を通して、2つをつなぐ
        let m = |k: [f64; 8]| [[k[0], k[1], k[2]], [k[3], k[4], k[5]], [k[6], k[7], 1.0]];
        let (a, b) = (m(a), m(b));
        let c = |r: usize, s: usize| {
            let (r1, r2, s1, s2) = ((r + 1) % 3, (r + 2) % 3, (s + 1) % 3, (s + 2) % 3);
            a[r1][s1] * a[r2][s2] - a[r1][s2] * a[r2][s1]
        };
        let inv: [[f64; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| c(j, i)));
        let n: [[f64; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| b[i][k] * inv[k][j]).sum()));
        let k = n[2][2];
        let out = [n[0][0], n[0][1], n[0][2], n[1][0], n[1][1], n[1][2], n[2][0], n[2][1]].map(|v| v / k);
        out.iter().all(|v| v.is_finite()).then_some(Quad(out))
    }
    /// 1辺が1の正方形からの写し方。
    fn square(q: [Point; 4]) -> Option<[f64; 8]> {
        let (d1, d2, s) = (q[1] - q[2], q[3] - q[2], (q[0] - q[1]) + (q[2] - q[3]));
        let det = d1.cross(d2);
        if det.abs() < 1e-9 {
            return None;
        }
        let (g, h) = (s.cross(d2) / det, d1.cross(s) / det);
        let (x, y) = (q[1] - q[0] + q[1].to_vec2() * g, q[3] - q[0] + q[3].to_vec2() * h);
        Some([x.x, y.x, q[0].x, x.y, y.y, q[0].y, g, h])
    }
    pub fn at(&self, p: Point) -> Point {
        let k = &self.0;
        let w = (k[6] * p.x + k[7] * p.y + 1.0).max(1e-3);
        Point::new((k[0] * p.x + k[1] * p.y + k[2]) / w, (k[3] * p.x + k[4] * p.y + k[5]) / w)
    }
    /// 無理なく写せる形か。へこんだ形、裏返った形、遠近が強すぎる形は使わない。
    pub fn is_fair(from: [Point; 4], to: [Point; 4]) -> bool {
        let turn = |q: &[Point; 4]| -> Vec<f64> { (0..4).map(|i| (q[(i + 1) % 4] - q[i]).cross(q[(i + 2) % 4] - q[(i + 1) % 4])).collect() };
        let (a, b) = (turn(&from), turn(&to));
        let size = a.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let sane = a.iter().zip(&b).all(|(a, b)| a * b > 0.0 && b.abs() > size * 1e-4);
        sane && Quad::new(from, to).is_some_and(|q| {
            let w: Vec<f64> = from.iter().map(|p| q.0[6] * p.x + q.0[7] * p.y + 1.0).collect();
            let (lo, hi) = w.iter().fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
            lo > 0.0 && hi / lo < 12.0
        })
    }
}

/// 網目の曲げ方。つまみの点を、なめらかにつなぐ。
#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    /// 1つの辺の、つまみの数
    pub n: usize,
    /// 左上から右へ、上から下へ並ぶ
    pub pts: Vec<Point>,
}

impl Net {
    /// 角が`q`（左上から時計回り）の、まだ曲げていない網目。
    pub fn new(n: usize, q: [Point; 4]) -> Net {
        let n = n.max(2);
        let t = |i: usize| i as f64 / (n - 1) as f64;
        Net { n, pts: (0..n * n).map(|i| q[0].lerp(q[1], t(i % n)).lerp(q[3].lerp(q[2], t(i % n)), t(i / n))).collect() }
    }
    /// 端の外は、端の傾きのまま続いているとみなす。
    fn point(&self, i: i64, j: i64) -> Vec2 {
        let last = self.n as i64 - 1;
        if i < 0 {
            return self.point(0, j) * 2.0 - self.point(1, j);
        } else if i > last {
            return self.point(last, j) * 2.0 - self.point(last - 1, j);
        } else if j < 0 {
            return self.point(i, 0) * 2.0 - self.point(i, 1);
        } else if j > last {
            return self.point(i, last) * 2.0 - self.point(i, last - 1);
        }
        self.pts[j as usize * self.n + i as usize].to_vec2()
    }
    /// 横`u`、縦`v`（0〜1）の所。
    pub fn at(&self, u: f64, v: f64) -> Point {
        let last = (self.n - 1) as f64;
        let axis = |t: f64| {
            let g = t * last;
            // 外側は、端の傾きでまっすぐに伸ばす
            let i = g.floor().clamp(0.0, last - 1.0);
            (i as i64, g - i)
        };
        let ((i, fx), (j, fy)) = (axis(u), axis(v));
        let weights = |f: f64| {
            if (0.0..=1.0).contains(&f) {
                return cubic(f);
            }
            let (base, slope, d) = if f < 0.0 { ([0.0, 1.0, 0.0, 0.0], [-0.5, 0.0, 0.5, 0.0], f) } else { ([0.0, 0.0, 1.0, 0.0], [0.0, -0.5, 0.0, 0.5], f - 1.0) };
            std::array::from_fn(|k| base[k] + slope[k] * d)
        };
        let (wx, wy) = (weights(fx), weights(fy));
        let mut out = Vec2::ZERO;
        for (b, wy) in wy.iter().enumerate() {
            for (a, wx) in wx.iter().enumerate() {
                out += self.point(i + a as i64 - 1, j + b as i64 - 1) * (wx * wy);
            }
        }
        out.to_point()
    }
}

/// なぞって直す時の、直し方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rub {
    /// 引いた向きへ押す
    #[default]
    Push,
    /// ふくらませる
    Grow,
    /// 縮める
    Shrink,
    /// 元の形に近づける
    Undo,
}

/// 1回分のなぞり。画面の座標。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub rub: Rub,
    pub at: Point,
    /// 前の場所からの動き
    pub by: Vec2,
    /// 半径
    pub r: f64,
    /// 強さ（0〜1）
    pub power: f64,
}

impl Touch {
    /// 今`q`にある点の、動いた後の場所。`home`は、何も変形していない時の場所。
    pub fn at(&self, home: Point, q: Point) -> Point {
        let d = q - self.at;
        let t = d.hypot2() / (self.r * self.r).max(1e-9);
        if t >= 1.0 {
            return q;
        }
        let w = (1.0 - t) * (1.0 - t) * self.power;
        match self.rub {
            Rub::Push => q + self.by * w,
            Rub::Grow => q + d * (0.12 * w),
            Rub::Shrink => q - d * (0.12 * w),
            Rub::Undo => q.lerp(home, (0.3 * w).min(1.0)),
        }
    }
    /// 長く動いた時に、絵が折れないよう、短い動きに分ける。
    pub fn split(self) -> impl Iterator<Item = Touch> {
        let n = (self.by.hypot() / (self.r * 0.2).max(0.5)).ceil().clamp(1.0, 400.0);
        let (from, by) = (self.at - self.by, self.by / n);
        (1..=n as usize).map(move |i| Touch { at: from + by * i as f64, by, ..self })
    }
}
