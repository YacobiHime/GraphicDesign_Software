//! ロゴの飾りの画素。面ごとの色と、かすれ・傷で消える所。

use gd_core::{
    Corner, Face, Facets, Rough, RoughKind, Shade,
    kurbo::{Affine, BezPath, Point, Shape as _, Vec2},
};
use rayon::prelude::*;

use crate::{
    effects,
    paint::unit,
    process::{hash, noise},
};

/// 塗り分ける相手。`clip`の中だけを塗る。
pub struct Patch {
    pub clip: BezPath,
    pub faces: Vec<Face>,
}

/// 面ごとの色を、塗りの上に重ねる板にする。色は、濃さを掛けた物。`m`は、面の座標から画素の座標へ。
pub fn skin(list: &[Patch], f: &Facets, m: Affine, w: u32, h: u32) -> Vec<[f32; 4]> {
    let mut out = vec![[0f32; 4]; w as usize * h as usize];
    let scale = m.determinant().abs().sqrt();
    let done: Vec<_> = list.par_iter().filter_map(|p| patch(p, f, m, scale, w, h)).collect();
    for (x0, y0, pw, cells) in done {
        for (i, s) in cells.into_iter().enumerate().filter(|s| s.1[3] > 0.0) {
            let o = &mut out[(y0 + i / pw) * w as usize + x0 + i % pw];
            (0..4).for_each(|j| o[j] = s[j] + o[j] * (1.0 - s[3]));
        }
    }
    out
}

type Cells = (usize, usize, usize, Vec<[f32; 4]>);
fn patch(p: &Patch, f: &Facets, m: Affine, scale: f64, w: u32, h: u32) -> Option<Cells> {
    let clip = m * p.clip.clone();
    let b = clip.bounding_box().inflate(1.0, 1.0).expand();
    let (x0, y0) = (b.x0.max(0.0), b.y0.max(0.0));
    let (pw, ph) = ((b.x1.min(w as f64) - x0) as i64, (b.y1.min(h as f64) - y0) as i64);
    if pw <= 0 || ph <= 0 {
        return None;
    }
    let (pw, ph) = (pw as u32, ph as u32);
    let at = Affine::translate((-x0, -y0));
    let mut out = vec![[0f32; 4]; pw as usize * ph as usize];
    let mut lay = |cover: &[u8], color: &dyn Fn(usize) -> [f32; 4]| {
        for (i, (o, v)) in out.iter_mut().zip(cover).enumerate().filter(|o| *o.1.1 > 0) {
            let c = color(i);
            let a = c[3] * *v as f32 / 255.0;
            (0..3).for_each(|j| o[j] = c[j] * a + o[j] * (1.0 - a));
            o[3] = a + o[3] * (1.0 - a);
        }
    };
    for face in &p.faces {
        let path = at * m * face.path.clone();
        let c = unit(face.color);
        match face.shade {
            Shade::Lift(width) if f.shade > 0.0 => {
                for (g, a) in f.lift(width * scale) {
                    let ring = effects::coverage(&effects::outline(&path, g, Corner::Round), pw, ph);
                    lay(&ring, &|_| [0.0, 0.0, 0.0, a as f32]);
                }
                lay(&effects::coverage(&path, pw, ph), &|_| c);
            }
            Shade::Crease(line) if f.shade > 0.0 => {
                let (a, b) = (at * m * line[0], at * m * line[1]);
                let (d, long) = (b - a, (b - a).hypot2().max(1e-9));
                let dark = f.shade.clamp(0.0, 1.0) as f32 * 0.6;
                lay(&effects::coverage(&path, pw, ph), &|i| {
                    let q = Point::new((i % pw as usize) as f64 + 0.5, (i / pw as usize) as f64 + 0.5);
                    let t = ((q - a).dot(d) / long).clamp(0.0, 1.0) as f32;
                    let k = 1.0 - dark * (1.0 - t);
                    [c[0] * k, c[1] * k, c[2] * k, c[3]]
                });
            }
            _ => lay(&effects::coverage(&path, pw, ph), &|_| c),
        }
    }
    // 隣の文字へはみ出さないように、自分の形で抜く。縁は、下の塗りの色が混ざらないよう濃いめにする
    let own = effects::coverage(&(at * clip), pw, ph);
    out.iter_mut().zip(own).for_each(|(o, v)| *o = o.map(|c| c * (v as f32 / 64.0).min(1.0)));
    Some((x0 as usize, y0 as usize, pw as usize, out))
}

/// かすれと傷で残る割合。1で元のまま。`to`は、画素から、物に付いて動く座標へ。
pub fn wear(r: &Rough, to: Affine, w: u32, h: u32) -> Vec<f32> {
    let size = r.size.max(1.0) as f32;
    let power = r.power.clamp(0.0, 1.0) as f32;
    let s = r.seed as i32 * 7919;
    let (sin, cos) = (r.angle.to_radians().sin() as f32, r.angle.to_radians().cos() as f32);
    let soft = |v: f32, a: f32, b: f32| {
        let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let print = |x: f32, y: f32| {
        // 広いむら、中くらいのかけ、細かい粒
        let patch = noise(x / size / 4.0, y / size / 4.0, s) * 0.65 + noise(x / size / 1.6, y / size / 1.6, s + 1) * 0.35;
        let mid = noise(x / size * 2.2, y / size * 2.2, s + 2);
        let grain = noise(x / (size * 0.16).max(1.1), y / (size * 0.16).max(1.1), s + 3);
        let v = grain * 0.6 + mid * 0.4;
        let t = power * (0.12 + 0.95 * soft(patch, 0.3, 0.75));
        soft(v, t - 0.05, t + 0.05)
    };
    let scratch = |x: f32, y: f32| {
        let mut keep = 1f32;
        for k in 0..3 {
            // 束ごとに、少しずつ向きを変える
            let turn = [0.0f32, 0.16, -0.11][k as usize];
            let (sn, cs) = (sin + turn * cos, cos - turn * sin);
            let (u, v) = (x * cs + y * sn, y * cs - x * sn);
            let row = size * [1.3, 2.1, 0.7][k as usize];
            let v = v + (noise(u / size / 5.0, 0.0, s + 20 + k) - 0.5) * size * 0.5;
            let j = (v / row).floor();
            let center = (j + 0.2 + 0.6 * hash(j as i32, k, s + 30)) * row;
            let long = size * (4.0 + 9.0 * hash(j as i32, k, s + 31));
            let run = noise(u / long + hash(j as i32, k, s + 32) * 97.0, j, s + 40 + k);
            // 傷は、両端へ向けて細くなる
            let deep = ((run - (1.0 - power * 0.72)) / 0.22).clamp(0.0, 1.0);
            if deep > 0.0 {
                let rag = 0.55 + 0.9 * noise(u / size * 3.0, j, s + 50);
                let half = size * 0.14 * deep * rag * (0.5 + hash(j as i32, k, s + 33));
                keep = keep.min(((v - center).abs() - half + 0.5).clamp(0.0, 1.0).max(1.0 - half * 2.0));
            }
        }
        keep
    };
    let mut out = vec![1f32; w as usize * h as usize];
    out.par_chunks_mut(w as usize).enumerate().for_each(|(y, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            let p = to * Point::new(x as f64 + 0.5, y as f64 + 0.5);
            let (x, y) = (p.x as f32, p.y as f32);
            *o = if r.kind == RoughKind::Scratch { scratch(x, y) } else { print(x, y) };
        }
    });
    out
}

/// 画素の座標を、置いた向きに付いて動く座標へ直す。長さは画素のまま。
pub fn anchored(to_local: Affine) -> Affine {
    let c = to_local.as_coeffs();
    let (sx, sy) = (Vec2::new(c[0], c[1]).hypot(), Vec2::new(c[2], c[3]).hypot());
    let k = 1.0 / (sx * sy).sqrt().max(1e-9);
    Affine::scale(k) * to_local
}
