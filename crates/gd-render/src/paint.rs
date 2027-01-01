//! 塗りの色を、画素の位置から求める。

use gd_core::{
    Asset, Color, Fill, Tile,
    kurbo::{Affine, BezPath, Point, Rect},
};

use rayon::prelude::*;

use crate::{effects, raster::Raster};

/// 柄の1ますを作る時の、1辺の画素の上限
const CELL_MAX: f64 = 2048.0;

pub enum Painter {
    Flat([f32; 4]),
    Ramp { stops: Vec<(f32, [f32; 4])>, to: Ramp, m: Affine },
    Weave(Weave),
}

/// 位置から、色の並びの中の場所を求める方法。
pub enum Ramp {
    /// 中心、向き、端から端までの長さ
    Line(Point, Point, f64),
    /// 中心と、横・縦の半径
    Round(Point, f64, f64),
}

pub fn unit(c: Color) -> [f32; 4] {
    c.0.map(|v| v as f32 / 255.0)
}

impl Painter {
    /// `b`は物の箱、`to_local`は画素の位置から物の座標への変形。`tile`は柄に使う絵。
    pub fn new(fill: &Fill, b: Rect, to_local: Affine, tile: Option<(&Asset, &Raster)>) -> Self {
        match *fill {
            Fill::None => Painter::Flat([0.0; 4]),
            Fill::Solid(c) => Painter::Flat(unit(c)),
            Fill::Gradient { angle, round, .. } => {
                let stops = fill.stops().into_iter().map(|(t, c)| (t, unit(c))).collect();
                let to = if round {
                    Ramp::Round(b.center(), (b.width() / 2.0).max(1e-6), (b.height() / 2.0).max(1e-6))
                } else {
                    // 角度0は上から下。箱の端から端までで、ちょうど色が変わり切る長さにする
                    let (s, c) = angle.to_radians().sin_cos();
                    Ramp::Line(b.center(), Point::new(-s, c), (b.width() * s.abs() + b.height() * c.abs()).max(1e-6))
                };
                Painter::Ramp { stops, to, m: to_local }
            }
            Fill::Pattern { tile: kind, a, b, size, angle } => match Weave::new(kind, unit(a), unit(b), size, angle, to_local, tile) {
                Some(w) => Painter::Weave(w),
                None => Painter::Flat(unit(b)),
            },
        }
    }

    pub fn at(&self, x: usize, y: usize) -> [f32; 4] {
        match self {
            Painter::Flat(c) => *c,
            Painter::Ramp { stops, to, m } => {
                let p = *m * Point::new(x as f64 + 0.5, y as f64 + 0.5);
                let t = match *to {
                    Ramp::Line(c, d, len) => ((p.x - c.x) * d.x + (p.y - c.y) * d.y) / len + 0.5,
                    Ramp::Round(c, rx, ry) => ((p.x - c.x) / rx).hypot((p.y - c.y) / ry),
                };
                between(stops, t.clamp(0.0, 1.0) as f32)
            }
            Painter::Weave(w) => w.at(x, y),
        }
    }
}

/// 色の並びの、場所`t`の色。
pub fn between(stops: &[(f32, [f32; 4])], t: f32) -> [f32; 4] {
    let i = stops.partition_point(|s| s.0 <= t);
    match (i.checked_sub(1).map(|i| stops[i]), stops.get(i)) {
        (Some((t0, a)), Some(&(t1, b))) => {
            let k = (t - t0) / (t1 - t0).max(1e-6);
            std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
        }
        (Some((_, a)), None) => a,
        (None, Some(&(_, b))) => b,
        (None, None) => [0.0; 4],
    }
}

/// 1ますの形を、上下左右の隣からはみ出してくる分も含めて、幅`w`で置いた線。
pub fn tile_path(tile: Tile, w: f64) -> BezPath {
    let (one, h) = (tile.shape(), tile.ratio());
    let mut all = BezPath::new();
    for (dx, dy) in (-1..=1).flat_map(|y| (-1..=1).map(move |x| (x as f64, y as f64 * h))) {
        all.extend((Affine::scale(w) * Affine::translate((dx, dy)) * one.clone()).elements().iter().copied());
    }
    all
}

/// 1ますの画素を、繰り返して読む。
pub struct Weave {
    w: usize,
    h: usize,
    /// アルファを掛けた色
    px: Vec<[f32; 4]>,
    /// 画素の位置から、1ますの画素の位置へ
    m: Affine,
    /// 1ますの画素の方が細かいので、4か所の平均を取る
    fine: bool,
}

impl Weave {
    fn new(tile: Tile, a: [f32; 4], b: [f32; 4], size: f64, angle: f64, to_local: Affine, image: Option<(&Asset, &Raster)>) -> Option<Self> {
        let ratio = match (tile, image) {
            (Tile::Image(_), Some((i, _))) if i.width > 0 && i.height > 0 => i.height as f64 / i.width as f64,
            (Tile::Image(_), _) => return None,
            _ => tile.ratio(),
        };
        // 物の座標での1が、何画素になるか
        let k = 1.0 / to_local.determinant().abs().sqrt().max(1e-9);
        let size = size.max(0.5);
        // 縁がぎざぎざにならないよう、倍の細かさで作って、読む時に平均する
        let fit = |v: f64| (v * k * 2.0).round().clamp(2.0, CELL_MAX) as usize;
        let (mut w, mut h) = (fit(size), fit(size * ratio));
        let px = if let (Tile::Image(_), Some((i, r))) = (tile, image) {
            (w, h) = (w.min(i.width as usize), h.min(i.height as usize));
            shrink(&r.pixels(), i.width as usize, i.height as usize, w, h)
        } else {
            let mix = |t: f32| {
                let (ka, kb) = (a[3] * t, b[3] * (1.0 - t));
                [a[0] * ka + b[0] * kb, a[1] * ka + b[1] * kb, a[2] * ka + b[2] * kb, ka + kb]
            };
            if tile.shade(0.0, 0.0).is_some() {
                let shade = |i: usize| tile.shade(((i % w) as f64 + 0.5) / w as f64, ((i / w) as f64 + 0.5) / h as f64).unwrap_or(0.0);
                (0..w * h).into_par_iter().map(|i| mix(shade(i))).collect()
            } else {
                let path = Affine::scale_non_uniform(1.0, h as f64 / (w as f64 * ratio)) * tile_path(tile, w as f64);
                effects::coverage(&path, w as u32, h as u32).into_iter().map(|v| mix(v as f32 / 255.0)).collect()
            }
        };
        let m = Affine::scale_non_uniform(w as f64 / size, h as f64 / (size * ratio)) * Affine::rotate(-angle.to_radians()) * to_local;
        Some(Weave { w, h, px, m, fine: w as f64 > size * k * 1.05 })
    }

    fn at(&self, x: usize, y: usize) -> [f32; 4] {
        let mut c = [0.0f32; 4];
        let spots: &[(f64, f64)] = if self.fine { &[(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] } else { &[(0.5, 0.5)] };
        for (dx, dy) in spots {
            let p = self.m * Point::new(x as f64 + dx, y as f64 + dy);
            let s = self.sample(p.x - 0.5, p.y - 0.5);
            (0..4).for_each(|i| c[i] += s[i] / spots.len() as f32);
        }
        if c[3] > 0.0 {
            (0..3).for_each(|i| c[i] /= c[3]);
        }
        c
    }
    fn sample(&self, x: f64, y: f64) -> [f32; 4] {
        // 計算の端数で、ますの境目がにじまないようにする
        let snap = |v: f64| if (v - v.round()).abs() < 1e-6 { v.round() } else { v };
        let (x, y) = (snap(x), snap(y));
        let (xi, yi) = (x.floor(), y.floor());
        let (fx, fy) = ((x - xi) as f32, (y - yi) as f32);
        let wrap = |v: f64, n: usize| (v as i64).rem_euclid(n as i64) as usize;
        let (x0, y0) = (wrap(xi, self.w), wrap(yi, self.h));
        let (x1, y1) = ((x0 + 1) % self.w, (y0 + 1) % self.h);
        let get = |x: usize, y: usize| self.px[y * self.w + x];
        let (p, q, r, s) = (get(x0, y0), get(x1, y0), get(x0, y1), get(x1, y1));
        std::array::from_fn(|i| (p[i] * (1.0 - fx) + q[i] * fx) * (1.0 - fy) + (r[i] * (1.0 - fx) + s[i] * fx) * fy)
    }
}

/// 面積で平均して縮める。結果はアルファを掛けた色。
fn shrink(px: &[u8], w: usize, h: usize, to_w: usize, to_h: usize) -> Vec<[f32; 4]> {
    let spans = |from: usize, to: usize| -> Vec<(usize, Vec<f32>)> {
        let k = from as f64 / to as f64;
        (0..to)
            .map(|i| {
                let (a, b) = (i as f64 * k, (i + 1) as f64 * k);
                let (i0, i1) = (a.floor() as usize, (b.ceil() as usize).min(from));
                (i0, (i0..i1).map(|j| (((j + 1) as f64).min(b) - (j as f64).max(a)).max(0.0) as f32 / k as f32).collect())
            })
            .collect()
    };
    let (xs, ys) = (spans(w, to_w), spans(h, to_h));
    let mut out = Vec::with_capacity(to_w * to_h);
    for (y0, ky) in &ys {
        for (x0, kx) in &xs {
            let mut c = [0.0f32; 4];
            for (dy, wy) in ky.iter().enumerate() {
                for (dx, wx) in kx.iter().enumerate() {
                    let p = &px[((y0 + dy) * w + x0 + dx) * 4..][..4];
                    let a = p[3] as f32 / 255.0 * wx * wy;
                    (0..3).for_each(|i| c[i] += p[i] as f32 / 255.0 * a);
                    c[3] += a;
                }
            }
            out.push(c);
        }
    }
    out
}

/// むらのある柄の1ますを、幅`n`の絵にする。SVGのように、線で表せない所で使う。
pub fn tile_picture(tile: Tile, a: Color, b: Color, n: u32) -> Option<(u32, u32, Vec<u8>)> {
    tile.shade(0.0, 0.0)?;
    let w = Weave::new(tile, unit(a), unit(b), n as f64, 0.0, Affine::IDENTITY, None)?;
    let (n, h) = (n as usize, (n as f64 * tile.ratio()).round() as usize);
    let px = (0..n * h).into_par_iter().flat_map_iter(|i| w.at(i % n, i / n).map(|v| (v * 255.0 + 0.5) as u8)).collect();
    Some((n as u32, h as u32, px))
}
