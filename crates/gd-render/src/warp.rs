//! ます目に分けた画素の変形。前の結果があれば、描き足した所のますだけを作り直す。

use std::sync::Arc;

use gd_core::{
    CELL, Cells, cells_in,
    kurbo::{Affine, Point, Rect},
};
use rayon::prelude::*;

use crate::raster::Pyramid;

/// 四角を変形し、`grow`だけ広げた、整数の範囲。
pub fn reach(m: Affine, [x0, y0, x1, y1]: [i32; 4], grow: f64) -> [i32; 4] {
    let r = m.transform_rect_bbox(Rect::new(x0 as f64, y0 as f64, x1 as f64, y1 as f64)).inflate(grow, grow).expand();
    [r.x0, r.y0, r.x1, r.y1].map(|v| v.clamp(-1e8, 1e8) as i32)
}
pub fn meet(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

/// `src`を`m`で変形する。`clip`の外は作らない。`old`は、同じ`m`と`clip`で作った前の結果。
pub fn warp<const N: usize>(src: &Pyramid<N>, m: Affine, clip: [i32; 4], old: Option<(&Pyramid<N>, &Cells<N>)>) -> Cells<N> {
    let base = src.full().base();
    let c = m.as_coeffs();
    let shrink = 1.0 / c[0].hypot(c[1]).max(c[2].hypot(c[3])).max(1e-6);
    // 縮める時は、近い大きさの縮小版から取り、さらに画素を4つに割って平均する
    let k = shrink.log2().floor().clamp(0.0, 11.0) as u32;
    let unit = (1u32 << k) as f64;
    let (mut out, todo) = match old.filter(|(o, _)| o.full().base() == base) {
        Some((o, cells)) => {
            let blur = 2 << k;
            let dirty = src.full().diff(o.full()).map(|d| meet(reach(m, [d[0] - blur, d[1] - blur, d[2] + blur, d[3] + blur], 1.0), clip));
            (cells.clone(), dirty)
        }
        None => (Cells::new(base), src.full().ink().map(|i| meet(reach(m, i, unit), clip))),
    };
    let Some(todo) = todo else { return out };
    src.ready(k);
    let (level, inv) = (src.level(k), m.inverse());
    let straight = c[1] == 0.0 && c[2] == 0.0;
    let taps: &[(f64, f64)] = if shrink > 1.0 || !straight { &[(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] } else { &[(0.5, 0.5)] };
    let done: Vec<_> = cells_in(todo)
        .collect::<Vec<_>>()
        .into_par_iter()
        .map(|(cy, cx)| {
            let (ox, oy) = (cx * CELL, cy * CELL);
            let from = reach(Affine::scale(1.0 / unit) * inv, [ox, oy, ox + CELL, oy + CELL], 2.0);
            let mut px = vec![base; (CELL * CELL) as usize * N];
            if !cells_in(from).any(|at| level.cell(at).is_some()) {
                return ((cy, cx), px);
            }
            let (w, patch) = ((from[2] - from[0]) as usize, level.flat(from));
            for (i, o) in px.chunks_exact_mut(N).enumerate() {
                let (x, y) = ((ox + i as i32 % CELL) as f64, (oy + i as i32 / CELL) as f64);
                let mut sum = [0.0f32; N];
                for &(dx, dy) in taps {
                    let p = inv * Point::new(x + dx, y + dy);
                    let (px, py) = ((p.x / unit - 0.5 - from[0] as f64) as f32, (p.y / unit - 0.5 - from[1] as f64) as f32);
                    let (fx, fy) = (px - px.floor(), py - py.floor());
                    let at = (py as usize * w + px as usize) * N;
                    for (i, k) in [(at, (1.0 - fx) * (1.0 - fy)), (at + N, fx * (1.0 - fy)), (at + w * N, (1.0 - fx) * fy), (at + (w + 1) * N, fx * fy)] {
                        let p = &patch[i..i + N];
                        // 透明な画素の色が混ざらないよう、アルファで重みを付ける
                        let a = if N == 4 { p[3] as f32 / 255.0 * k } else { k };
                        (0..N - 1).for_each(|j| sum[j] += p[j] as f32 * a);
                        sum[N - 1] += p[N - 1] as f32 * k;
                    }
                }
                let last = sum[N - 1] / taps.len() as f32;
                let all = if N == 4 { sum[3] / 255.0 } else { taps.len() as f32 };
                if all > 0.0 {
                    (0..N - 1).for_each(|j| o[j] = (sum[j] / all + 0.5) as u8);
                }
                o[N - 1] = (last + 0.5) as u8;
            }
            ((cy, cx), px)
        })
        .collect();
    done.into_iter().for_each(|(at, px)| out.put(at, Arc::new(px)));
    out
}
