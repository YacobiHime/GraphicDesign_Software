//! 囲んだ範囲での切り抜き。

use std::sync::Arc;

use gd_core::{
    Cells,
    kurbo::{Affine, BezPath, Shape as _},
};

use crate::{effects, warp::reach};

/// 囲んだ形の濃さと、その範囲。`path`は描く先の画素の座標。`soft`は縁のぼかし。
fn coverage(path: &BezPath, soft: f64, limit: [i32; 4]) -> Option<(Vec<f32>, [i32; 4])> {
    let b = path.bounding_box();
    let grow = soft * 1.6 + 1.0;
    let a = reach(Affine::IDENTITY, [b.x0.floor() as i32, b.y0.floor() as i32, b.x1.ceil() as i32, b.y1.ceil() as i32], grow);
    let a = crate::warp::meet(a, limit);
    let (w, h) = (a[2] - a[0], a[3] - a[1]);
    if w <= 0 || h <= 0 || w > 32768 || h > 32768 {
        return None;
    }
    let c = effects::coverage(&(Affine::translate((-a[0] as f64, -a[1] as f64)) * path.clone()), w as u32, h as u32);
    Some((effects::blur(&c, w as usize, h as usize, soft / 2.0), a))
}

/// マスクに、囲んだ範囲を加える。`keep`なら、囲んだ外側を隠す。
/// `limit`は、レイヤーの絵がある範囲。
pub fn hide_region(mask: &Cells<1>, path: &BezPath, soft: f64, keep: bool, limit: [i32; 4]) -> Arc<Cells<1>> {
    let found = coverage(path, soft, limit);
    let (cover, area) = found.unwrap_or((vec![], [0; 4]));
    let w = (area[2] - area[0]) as usize;
    let at = |x: i32, y: i32| (y - area[1]) as usize * w + (x - area[0]) as usize;
    let mut out;
    if keep {
        // 外側は、後から絵が大きくなっても隠れたままにする
        out = Cells::new(255);
        out.edit(area, |x, y, row| {
            mask.row(x, y, row);
            let c = &cover[at(x, y)..];
            row.iter_mut().zip(c).for_each(|(p, c)| *p = (*p).max(((1.0 - c) * 255.0 + 0.5) as u8));
        });
    } else {
        out = mask.clone();
        out.edit(area, |x, y, row| {
            let c = &cover[at(x, y)..];
            row.iter_mut().zip(c).for_each(|(p, c)| *p = (*p).max((c * 255.0 + 0.5) as u8));
        });
    }
    Arc::new(out)
}

/// ブラシで描いた絵から、囲んだ範囲（`keep`なら外側）を消す。
pub fn erase_region(paint: &Cells<4>, path: &BezPath, soft: f64, keep: bool) -> Arc<Cells<4>> {
    let ink = paint.ink().unwrap_or([0; 4]);
    let found = coverage(path, soft, ink);
    let mut out = paint.clone();
    let area = if keep { ink } else { found.as_ref().map_or([0; 4], |f| f.1) };
    let (cover, a) = found.unwrap_or((vec![], [0; 4]));
    out.edit(area, |x, y, row| {
        for (i, p) in row.chunks_exact_mut(4).enumerate() {
            let x = x + i as i32;
            let inside = x >= a[0] && x < a[2] && y >= a[1] && y < a[3];
            let c = if inside { cover[(y - a[1]) as usize * (a[2] - a[0]) as usize + (x - a[0]) as usize] } else { 0.0 };
            p[3] = (p[3] as f32 * if keep { c } else { 1.0 - c } + 0.5) as u8;
        }
    });
    Arc::new(out)
}
