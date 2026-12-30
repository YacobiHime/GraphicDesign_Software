//! 1レイヤーを、効果まで含めた画素にする。

use std::sync::Arc;

use gd_core::{
    Adjust, Asset, Content, Effects, Fill, Slice, Xf,
    kurbo::{Affine, BezPath, Point, Rect, Shape as _},
};
use gd_text::Layout;
use rayon::prelude::*;

use crate::{effects, raster::Raster};

/// 1枚の画素の上限。これより大きい物は、はみ出した分を描かない
const MAX: f64 = 16384.0;

/// 画素と、その左上の位置を返す。
pub fn render(content: &Content, fx: &Effects, xf: &Xf, asset: Option<&Asset>, source: Option<Arc<Raster>>, layout: Option<&Layout>) -> (Arc<Raster>, [i32; 2]) {
    let empty = || (Arc::new(Raster::new(0, 0, vec![])), [0, 0]);
    let m = xf.affine();
    match content {
        Content::Image { nine, .. } => {
            let (Some(a), Some(src)) = (asset, source) else { return empty() };
            match nine {
                Some(n) if a.width > 0 && a.height > 0 => {
                    let grown = Arc::new(nine_patch(&src, &n.slice, n.width, n.height));
                    // 効果と変形は、ふつうの絵と同じ道を通す
                    let a = Asset { width: n.width, height: n.height, pixels: Arc::default(), name: String::new(), source: None, ..*a };
                    image(&a, grown, fx, xf, m)
                }
                _ => image(a, src, fx, xf, m),
            }
        }
        Content::Text(t) => {
            let Some(l) = layout else { return empty() };
            vector(&l.outline, l.bounds, &t.fill, fx, m).unwrap_or_else(empty)
        }
        Content::Shape(s) => vector(&s.path(), Rect::new(0.0, 0.0, s.w, s.h), &s.fill, fx, m).unwrap_or_else(empty),
        Content::Folder(_) => empty(),
    }
}

/// 影と光彩のために、絵の外側に要る余白 [左, 上, 右, 下]
fn margins(fx: &Effects) -> [f64; 4] {
    let mut m = [0.0f64; 4];
    if let Some(s) = fx.shadow {
        let b = s.blur.max(0.0) * 1.6 + 1.0;
        m = [b - s.dx, b - s.dy, b + s.dx, b + s.dy];
    }
    if let Some(g) = fx.glow {
        let b = g.blur.max(0.0) * 1.6 + 1.0;
        m = m.map(|v| v.max(b));
    }
    m.map(|v| v.max(0.0))
}

fn pixel_box(ink: Rect, fx: &Effects) -> Option<(i32, i32, u32, u32)> {
    let m = margins(fx);
    let r = Rect::new(ink.x0 - m[0], ink.y0 - m[1], ink.x1 + m[2], ink.y1 + m[3]).inflate(1.0, 1.0).expand();
    if !(r.width() >= 1.0 && r.height() >= 1.0 && r.x0.abs() < 1e8 && r.y0.abs() < 1e8) {
        return None;
    }
    Some((r.x0 as i32, r.y0 as i32, r.width().min(MAX) as u32, r.height().min(MAX) as u32))
}

fn vector(outline: &BezPath, local: Rect, fill: &Fill, fx: &Effects, m: Affine) -> Option<(Arc<Raster>, [i32; 2])> {
    if outline.elements().is_empty() {
        return None;
    }
    let path = m * outline.clone();
    let steps = effects::steps(&fx.strokes);
    let grown: Vec<BezPath> = steps.iter().zip(&fx.strokes).map(|(&g, s)| if g > 0.0 { effects::outline(&path, g, s.corner) } else { BezPath::new() }).collect();
    let ink = grown.iter().filter(|p| !p.elements().is_empty()).fold(path.bounding_box(), |b, p| b.union(p.bounding_box()));
    let (x, y, w, h) = pixel_box(ink, fx)?;
    let shift = Affine::translate((-x as f64, -y as f64));
    let body = effects::coverage(&(shift * path), w, h);
    let layers: Vec<Vec<u8>> = grown
        .into_par_iter()
        .map(|p| {
            let mut c = effects::coverage(&(shift * p), w, h);
            c.iter_mut().zip(&body).for_each(|(c, b)| *c = (*c).max(*b));
            c
        })
        .collect();
    let to_local = (shift * m).inverse();
    let paint = painter(fill, local, to_local);
    Some((Arc::new(compose(w, h, &body, layers, fx, matches!(fill, Fill::None), |i| paint(i % w as usize, i / w as usize))), [x, y]))
}

/// 塗りの色を、画素の位置から求める。
fn painter(fill: &Fill, b: Rect, to_local: Affine) -> impl Fn(usize, usize) -> [f32; 4] + Sync {
    let f = |c: gd_core::Color| c.0.map(|v| v as f32 / 255.0);
    let (a, z, angle) = match *fill {
        Fill::None => ([0.0; 4], [0.0; 4], 0.0),
        Fill::Solid(c) => (f(c), f(c), 0.0),
        Fill::Gradient { a, b, angle } => (f(a), f(b), angle),
    };
    let flat = a == z;
    // 角度0は上から下。箱の端から端までで、ちょうど色が変わり切る長さにする
    let (s, c) = angle.to_radians().sin_cos();
    let dir = Point::new(-s, c);
    let len = (b.width() * s.abs() + b.height() * c.abs()).max(1e-6);
    move |x, y| {
        if flat {
            return a;
        }
        let p = to_local * Point::new(x as f64 + 0.5, y as f64 + 0.5) - b.center();
        let t = ((p.x * dir.x + p.y * dir.y) / len + 0.5).clamp(0.0, 1.0) as f32;
        std::array::from_fn(|i| a[i] + (z[i] - a[i]) * t)
    }
}

/// 影・光彩・縁取り・中身を、下から順に重ねる。
fn compose(w: u32, h: u32, body: &[u8], strokes: Vec<Vec<u8>>, fx: &Effects, hollow: bool, color: impl Fn(usize) -> [f32; 4] + Sync) -> Raster {
    let (wu, hu) = (w as usize, h as usize);
    let shape = strokes.last().map_or(body, |v| v);
    // 塗りなしの時は、縁取りの内側を抜く
    let ring: Vec<u8>;
    let shape = if hollow {
        ring = shape.iter().zip(body).map(|(s, b)| s.saturating_sub(*b)).collect();
        &ring[..]
    } else {
        shape
    };
    let shadow = fx.shadow.map(|s| (effects::blur(shape, wu, hu, s.blur.max(0.0) / 2.0), s));
    let glow = fx.glow.map(|g| (effects::blur(shape, wu, hu, g.blur.max(0.0) / 2.0), g));
    let f = |c: gd_core::Color| c.0.map(|v| v as f32 / 255.0);
    let mut px = vec![0u8; wu * hu * 4];
    px.par_chunks_mut(wu * 4).enumerate().for_each(|(y, row)| {
        for (x, o) in row.chunks_exact_mut(4).enumerate() {
            let i = y * wu + x;
            let mut c = [0.0f32; 4];
            let mut over = |s: [f32; 4], a: f32| {
                let a = s[3] * a;
                if a > 0.0 {
                    (0..3).for_each(|j| c[j] = c[j] * (1.0 - a) + s[j] * a);
                    c[3] += a * (1.0 - c[3]);
                }
            };
            if let Some((v, s)) = &shadow {
                over(f(s.color), shifted(v, wu, hu, x as f64 - s.dx, y as f64 - s.dy) * s.opacity as f32);
            }
            if let Some((v, g)) = &glow {
                over(f(g.color), (v[i] * 2.0).min(1.0));
            }
            for (v, s) in strokes.iter().zip(&fx.strokes).rev() {
                let v = if hollow { v[i].saturating_sub(body[i]) } else { v[i] };
                over(f(s.color), v as f32 / 255.0);
            }
            if body[i] > 0 {
                over(color(i), body[i] as f32 / 255.0);
            }
            if c[3] > 0.0 {
                (0..3).for_each(|j| o[j] = (c[j] / c[3] * 255.0 + 0.5).min(255.0) as u8);
                o[3] = (c[3] * 255.0 + 0.5).min(255.0) as u8;
            }
        }
    });
    Raster::new(w, h, px)
}

fn shifted(v: &[f32], w: usize, h: usize, x: f64, y: f64) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = ((x - xi) as f32, (y - yi) as f32);
    let at = |x: f64, y: f64| if x < 0.0 || y < 0.0 || x >= w as f64 || y >= h as f64 { 0.0 } else { v[y as usize * w + x as usize] };
    if fx == 0.0 && fy == 0.0 {
        return at(xi, yi);
    }
    let top = at(xi, yi) * (1.0 - fx) + at(xi + 1.0, yi) * fx;
    let bottom = at(xi, yi + 1.0) * (1.0 - fx) + at(xi + 1.0, yi + 1.0) * fx;
    top * (1.0 - fy) + bottom * fy
}

fn image(a: &Asset, src: Arc<Raster>, fx: &Effects, xf: &Xf, m: Affine) -> (Arc<Raster>, [i32; 2]) {
    let plain = xf.rot == 0.0 && xf.sx == 1.0 && xf.sy == 1.0;
    let (moved, at) = if plain { (src, [a.origin[0] + xf.x as i32, a.origin[1] + xf.y as i32]) } else { resample(a, &src, xf, m) };
    let adjusted = if fx.adjust == Adjust::default() { moved } else { Arc::new(adjust(&moved, &fx.adjust)) };
    let grow = fx.stroke_width();
    if grow <= 0.0 && fx.shadow.is_none() && fx.glow.is_none() {
        return (adjusted, at);
    }
    let ink = Rect::new(0.0, 0.0, adjusted.width() as f64, adjusted.height() as f64).inflate(grow, grow);
    let Some((x, y, w, h)) = pixel_box(ink, fx) else { return (adjusted, at) };
    // 余白を付けた大きさに移してから、アルファをもとに縁取りを作る
    let mut body = vec![0u8; w as usize * h as usize];
    let (iw, ih) = (adjusted.width() as usize, adjusted.height() as usize);
    let (ox, oy) = (-x as usize, -y as usize);
    let px = adjusted.pixels();
    for r in 0..ih.min(h as usize - oy) {
        let to = &mut body[(r + oy) * w as usize + ox..][..iw.min(w as usize - ox)];
        to.iter_mut().enumerate().for_each(|(c, t)| *t = px[(r * iw + c) * 4 + 3]);
    }
    let strokes = if grow > 0.0 {
        let d = effects::distance(&body, w as usize, h as usize, grow + 1.0);
        effects::steps(&fx.strokes).iter().map(|&g| effects::grown(&body, &d, g)).collect()
    } else {
        vec![]
    };
    let color = |i: usize| {
        let (cx, cy) = (i % w as usize - ox, i / w as usize - oy);
        let p = &px[(cy * iw + cx) * 4..][..3];
        [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, 1.0]
    };
    (Arc::new(compose(w, h, &body, strokes, fx, false, color)), [at[0] + x, at[1] + y])
}

/// 拡大・縮小・回転した絵を作る。
fn resample(a: &Asset, src: &Raster, xf: &Xf, m: Affine) -> (Arc<Raster>, [i32; 2]) {
    let r = m.transform_rect_bbox(a.rect()).expand();
    let (w, h) = (r.width().clamp(1.0, MAX) as u32, r.height().clamp(1.0, MAX) as u32);
    let (x0, y0) = (r.x0, r.y0);
    // 縮める時は、近い大きさの縮小版から取り、さらに画素を4つに割って平均する
    let shrink = 1.0 / xf.sx.abs().max(xf.sy.abs()).max(1e-6);
    let k = shrink.log2().floor().max(0.0).min(12.0) as u32;
    let unit = (1u32 << k) as f64;
    let inv = m.inverse();
    let taps: &[(f64, f64)] = if shrink > 1.0 || xf.rot != 0.0 { &[(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] } else { &[(0.5, 0.5)] };
    let origin = a.origin.map(f64::from);
    let mut px = vec![0u8; w as usize * h as usize * 4];
    src.ready(k);
    px.par_chunks_mut(w as usize * 4).enumerate().for_each(|(y, row)| {
        for (x, o) in row.chunks_exact_mut(4).enumerate() {
            let mut c = [0.0f32; 4];
            for &(dx, dy) in taps {
                let p = inv * Point::new(x0 + x as f64 + dx, y0 + y as f64 + dy);
                let s = src.sample(k, ((p.x - origin[0]) / unit - 0.5) as f32, ((p.y - origin[1]) / unit - 0.5) as f32);
                (0..3).for_each(|i| c[i] += s[i] * s[3]);
                c[3] += s[3];
            }
            if c[3] > 0.0 {
                (0..3).for_each(|i| o[i] = (c[i] / c[3] * 255.0 + 0.5) as u8);
                o[3] = (c[3] / taps.len() as f32 * 255.0 + 0.5) as u8;
            }
        }
    });
    (Arc::new(Raster::new(w, h, px)), [x0 as i32, y0 as i32])
}

/// 角の形を保って、別の大きさにする（9スライス）。
pub fn nine_patch(src: &Raster, slice: &Slice, w: u32, h: u32) -> Raster {
    let (sw, sh) = (src.width() as f64, src.height() as f64);
    if src.width() == 0 || src.height() == 0 || w == 0 || h == 0 {
        return Raster::new(0, 0, vec![]);
    }
    let s = slice.fit(sw, sh);
    // 描く先の画素の中心が、元の絵のどこにあたるか。間の部分は、角の画素を混ぜないよう内側に留める
    let axis = |len: u32, from: f64, a: f64, b: f64| -> Vec<f32> {
        let to = len as f64;
        let k = if a + b > to { to / (a + b) } else { 1.0 };
        (0..len)
            .map(|i| {
                let v = i as f64 + 0.5;
                let q = if v <= a * k {
                    v / k
                } else if v >= to - b * k {
                    from - (to - v) / k
                } else {
                    let (lo, hi) = (a + 0.5, (from - b - 0.5).max(a + 0.5));
                    (a + (v - a) / (to - a - b) * (from - a - b)).clamp(lo, hi)
                };
                (q - 0.5) as f32
            })
            .collect()
    };
    let (xs, ys) = (axis(w, sw, s.left, s.right), axis(h, sh, s.top, s.bottom));
    let mut px = vec![0u8; w as usize * h as usize * 4];
    px.par_chunks_mut(w as usize * 4).zip(&ys).for_each(|(row, &y)| {
        for (o, &x) in row.chunks_exact_mut(4).zip(&xs) {
            let c = src.sample(0, x, y);
            (0..4).for_each(|i| o[i] = (c[i] * 255.0 + 0.5) as u8);
        }
    });
    Raster::new(w, h, px)
}

/// 色合いの調整を、続けて掛けられる形にしたもの。
#[derive(Clone, Copy, PartialEq)]
pub struct Tone {
    hue: [[f32; 3]; 3],
    brightness: f32,
    contrast: f32,
    saturation: f32,
}

const LUMA: [f32; 3] = [0.213, 0.715, 0.072];

impl Tone {
    pub fn new(a: &Adjust) -> Self {
        let (s, c) = (a.hue.to_radians().sin() as f32, a.hue.to_radians().cos() as f32);
        let l = LUMA;
        let hue = [
            [l[0] + c * 0.787 - s * 0.213, l[1] - c * 0.715 - s * 0.715, l[2] - c * 0.072 + s * 0.928],
            [l[0] - c * 0.213 + s * 0.143, l[1] + c * 0.285 + s * 0.140, l[2] - c * 0.072 - s * 0.283],
            [l[0] - c * 0.213 - s * 0.787, l[1] - c * 0.715 + s * 0.715, l[2] + c * 0.928 + s * 0.072],
        ];
        Tone { hue, brightness: a.brightness as f32, contrast: a.contrast as f32, saturation: a.saturation as f32 }
    }
    pub fn apply(&self, v: [f32; 3]) -> [f32; 3] {
        let g = LUMA[0] * v[0] + LUMA[1] * v[1] + LUMA[2] * v[2];
        std::array::from_fn(|i| {
            let h = self.hue[i][0] * v[0] + self.hue[i][1] * v[1] + self.hue[i][2] * v[2];
            (((g + (h - g) * self.saturation) * self.brightness - 0.5) * self.contrast + 0.5).clamp(0.0, 1.0)
        })
    }
}

fn adjust(r: &Raster, a: &Adjust) -> Raster {
    let tone = Tone::new(a);
    let mut px = r.pixels().to_vec();
    px.par_chunks_mut(4 * 4096).for_each(|row| {
        for p in row.chunks_exact_mut(4) {
            if p[3] == 0 {
                continue;
            }
            let v = tone.apply([p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]);
            (0..3).for_each(|i| p[i] = (v[i] * 255.0 + 0.5) as u8);
        }
    });
    Raster::new(r.width(), r.height(), px)
}
