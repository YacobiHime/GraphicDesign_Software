//! ブラシの先端の形。最初からある物は、ここで絵にする。

use std::{
    collections::HashMap,
    f64::consts::TAU,
    sync::{Arc, Mutex, OnceLock},
};

use gd_core::{
    Shape, ShapeKind,
    brush::{Dice, Mask, Nib},
    kurbo::{Affine, BezPath, Rect, Shape as _, Stroke, StrokeOpts, stroke},
    stock,
};

use crate::effects::coverage;

const N: usize = 256;

/// 最初からある先端の形。丸と、読み込んだ絵は、ここでは作らない。
pub fn nib_mask(nib: Nib) -> Option<Arc<Mask>> {
    static MADE: OnceLock<Mutex<HashMap<Nib, Arc<Mask>>>> = OnceLock::new();
    if matches!(nib, Nib::Round | Nib::Image(_)) {
        return None;
    }
    let mut made = MADE.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
    Some(made.entry(nib).or_insert_with(|| Arc::new(Mask::new(N, N, draw(nib)))).clone())
}

fn draw(nib: Nib) -> Vec<u8> {
    let mut dice = Dice::new(41);
    match nib {
        Nib::Round | Nib::Image(_) => vec![],
        Nib::Flat => shape(&Rect::new(4.0, 94.0, 252.0, 162.0).to_rounded_rect(34.0).to_path(0.05)),
        Nib::Chalk => {
            // 粗い粒と細かい粒を重ね、縁に近いほど欠けるようにする
            let (big, small) = (noise(&mut dice, 16), noise(&mut dice, 5));
            each(|x, y, i| {
                let r = x.hypot(y);
                let grain = big[i] * 0.55 + small[i] * 0.75;
                (grain - 0.42 - 0.75 * (r / 0.98).powi(5)) * 4.0
            })
        }
        Nib::Bristle => {
            // 進む向きに合わせて使うので、毛は縦に並べる
            let hairs = (0..120).map(|_| {
                let (a, r) = (dice.roll() * TAU, dice.roll().sqrt());
                (a.cos() * r * 26.0, a.sin() * r * 120.0, 1.5 + dice.roll().powi(2) * 6.5, 0.35 + dice.roll() * 0.65)
            });
            dots(hairs.collect())
        }
        Nib::Splatter => {
            let drops = (0..170).map(|_| {
                let (a, r) = (dice.roll() * TAU, (dice.roll() + dice.roll() + dice.roll()) / 1.5 * dice.roll());
                let size = 1.5 + dice.roll().powi(3) * 15.0 * (1.2 - r * 0.6);
                (a.cos() * r * 62.0, a.sin() * r * 62.0, size.max(1.2), 0.6 + dice.roll() * 0.4)
            });
            dots(drops.filter(|d| d.0.hypot(d.1) + d.2 < 124.0).collect())
        }
        Nib::Star => shape(&fit(Shape { kind: ShapeKind::Star, w: 100.0, h: 100.0, ..Default::default() }.path())),
        Nib::Sparkle => shape(&figure("きらめき")),
        Nib::Heart => shape(&figure("ハート")),
        Nib::Petal => shape(&svg("M50 100C28 84 8 56 18 26C22 13 31 4 41 1L50 17L59 1C69 4 78 13 82 26C92 56 72 84 50 100Z")),
        Nib::Leaf => {
            let mut px = shape(&svg("M50 98C14 74 12 32 50 0C88 32 86 74 50 98Z"));
            let veins = fit_like(line("M50 100V22M50 80L28 60M50 80L72 60M50 60L30 40M50 60L70 40M50 42L38 28M50 42L62 28", 2.6));
            px.iter_mut().zip(shape(&veins)).for_each(|(p, v)| *p = (*p as f32 * (1.0 - v as f32 / 255.0 * 0.8)) as u8);
            px
        }
        Nib::Snow => {
            let arm = line("M50 50V3M50 20L38 9M50 20L62 9M50 35L36 23M50 35L64 23", 5.0);
            let mut all = BezPath::new();
            (0..6).for_each(|i| all.extend(Affine::rotate_about(i as f64 * TAU / 6.0, (50.0, 50.0)) * arm.clone()));
            shape(&fit_like(all))
        }
        Nib::Bubble => each(|x, y, _| {
            let r = x.hypot(y) / 0.97;
            if r > 1.0 {
                return (1.0 - r) * 124.0;
            }
            // 縁は濃く、中は薄く、左上に光を入れる
            let light = 1.0 - (x + 0.42).hypot(y + 0.42) / 0.2;
            0.12 + 0.88 * ((r - 0.8) / 0.17).clamp(0.0, 1.0).powi(2) + light.clamp(0.0, 1.0)
        }),
    }
}

/// 1画素ずつ決める。位置は中心から-1〜1、濃さは0〜1。
fn each(f: impl Fn(f64, f64, usize) -> f64) -> Vec<u8> {
    let half = N as f64 / 2.0;
    (0..N * N).map(|i| (f(((i % N) as f64 + 0.5 - half) / half, ((i / N) as f64 + 0.5 - half) / half, i).clamp(0.0, 1.0) * 255.0 + 0.5) as u8).collect()
}
/// `step`画素ごとに決めた濃さの間を、なめらかにつないだむら。
fn noise(dice: &mut Dice, step: usize) -> Vec<f64> {
    let n = N / step + 2;
    let grid: Vec<f64> = (0..n * n).map(|_| dice.roll()).collect();
    let ease = |t: f64| t * t * (3.0 - 2.0 * t);
    let one = |i: usize| {
        let (x, y) = ((i % N) as f64 / step as f64, (i / N) as f64 / step as f64);
        let (cx, cy, tx, ty) = (x as usize, y as usize, ease(x.fract()), ease(y.fract()));
        let row = |y: usize| grid[y * n + cx] * (1.0 - tx) + grid[y * n + cx + 1] * tx;
        row(cy) * (1.0 - ty) + row(cy + 1) * ty
    };
    (0..N * N).map(one).collect()
}
/// `(中心からの横, 縦, 半径, 濃さ)`の丸を重ねる。
fn dots(list: Vec<(f64, f64, f64, f64)>) -> Vec<u8> {
    let half = N as f64 / 2.0;
    let mut px = vec![0.0f64; N * N];
    for (x, y, r, k) in list {
        let (x, y) = (x + half, y + half);
        let range = |c: f64| ((c - r - 1.0).max(0.0) as usize)..((c + r + 2.0).min(N as f64) as usize);
        for (v, u) in range(y).flat_map(|v| range(x).map(move |u| (v, u))) {
            let a = (r + 0.5 - (u as f64 + 0.5 - x).hypot(v as f64 + 0.5 - y)).clamp(0.0, 1.0) * k;
            px[v * N + u] = px[v * N + u].max(a);
        }
    }
    px.into_iter().map(|v| (v * 255.0 + 0.5) as u8).collect()
}

fn shape(path: &BezPath) -> Vec<u8> {
    coverage(path, N as u32, N as u32)
}
/// 絵の中いっぱいに広げる。
fn fit(path: BezPath) -> BezPath {
    let b = path.bounding_box();
    let room = N as f64 - 8.0;
    let k = room / b.width().max(b.height());
    Affine::translate((N as f64 / 2.0, N as f64 / 2.0)) * Affine::scale(k) * Affine::translate(-b.center().to_vec2()) * path
}
/// 100四方で描いた物を、そのままの位置で広げる。
fn fit_like(path: BezPath) -> BezPath {
    Affine::translate((4.0, 4.0)) * Affine::scale((N as f64 - 8.0) / 100.0) * path
}
fn figure(name: &str) -> BezPath {
    stock::FIGURES.iter().find(|f| f.name == name).map(|f| fit(f.shape().path())).unwrap_or_default()
}
fn svg(d: &str) -> BezPath {
    fit(BezPath::from_svg(d).unwrap_or_default())
}
fn line(d: &str, w: f64) -> BezPath {
    stroke(BezPath::from_svg(d).unwrap_or_default().iter(), &Stroke::new(w), &StrokeOpts::default(), 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_nib_has_a_shape() {
        use Nib::*;
        for n in [Flat, Chalk, Bristle, Splatter, Star, Sparkle, Heart, Petal, Leaf, Snow, Bubble] {
            let m = nib_mask(n).unwrap();
            let (w, h, px) = m.full();
            let ink = px.iter().map(|&v| v as usize).sum::<usize>() * 100 / (w * h * 255);
            assert!((3..90).contains(&ink), "{n:?} {ink}%");
            // 端で切れていない
            let edge = (0..w).flat_map(|i| [i, (h - 1) * w + i, i * w, i * w + w - 1]).filter(|&i| px[i] > 40).count();
            assert_eq!(edge, 0, "{n:?}");
        }
        assert!(nib_mask(Round).is_none());
    }
}
