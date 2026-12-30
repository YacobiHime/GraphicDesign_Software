//! 縁取り・影・光彩に使う、1色分の濃さ（マスク）の計算。

use gd_core::{
    Corner, Stroke,
    kurbo::{self, BezPath, Cap, Join, PathEl, StrokeOpts},
};
use rayon::prelude::*;
use zeno::{Command, Fill, Mask, Origin, Point};

/// 輪郭の内側を塗った濃さ。
pub fn coverage(path: &BezPath, w: u32, h: u32) -> Vec<u8> {
    let p = |p: kurbo::Point| Point::new(p.x as f32, p.y as f32);
    let cmds: Vec<Command> = path
        .elements()
        .iter()
        .map(|e| match *e {
            PathEl::MoveTo(a) => Command::MoveTo(p(a)),
            PathEl::LineTo(a) => Command::LineTo(p(a)),
            PathEl::QuadTo(a, b) => Command::QuadTo(p(a), p(b)),
            PathEl::CurveTo(a, b, c) => Command::CurveTo(p(a), p(b), p(c)),
            PathEl::ClosePath => Command::Close,
        })
        .collect();
    let mut out = vec![0; w as usize * h as usize];
    if !cmds.is_empty() {
        Mask::new(&cmds[..]).style(Fill::NonZero).origin(Origin::TopLeft).size(w, h).render_into(&mut out, None);
    }
    out
}

/// 輪郭を外へ`grow`だけ太らせた線。中身の塗りは含まない。
pub fn outline(path: &BezPath, grow: f64, corner: Corner) -> BezPath {
    let join = if corner == Corner::Round { Join::Round } else { Join::Miter };
    let style = kurbo::Stroke::new(grow * 2.0).with_join(join).with_miter_limit(4.0).with_caps(Cap::Round);
    kurbo::stroke(path.iter(), &style, &StrokeOpts::default(), 0.05)
}

/// 縁取りごとの、内側から数えた幅の合計。
pub fn steps(strokes: &[Stroke]) -> Vec<f64> {
    strokes
        .iter()
        .scan(0.0, |sum, s| {
            *sum += s.width.max(0.0);
            Some(*sum)
        })
        .collect()
}

/// それぞれの画素から、一番近い絵までの距離。`limit`より遠い所は大きな値になる。
pub fn distance(cov: &[u8], w: usize, h: usize, limit: f64) -> Vec<f32> {
    const FAR: f32 = 1e12;
    // 縦方向の距離を先に求め、その後で横方向に合わせる（Felzenszwalbの方法）
    let mut col = vec![FAR; w * h];
    let reach = limit.ceil() as usize + 1;
    let mut last = vec![usize::MAX; w];
    for y in 0..h {
        for x in 0..w {
            if cov[y * w + x] >= 128 {
                last[x] = y;
                col[y * w + x] = 0.0;
            } else if last[x] != usize::MAX && y - last[x] <= reach {
                col[y * w + x] = ((y - last[x]) as f32).powi(2);
            }
        }
    }
    last.fill(usize::MAX);
    for y in (0..h).rev() {
        for x in 0..w {
            if cov[y * w + x] >= 128 {
                last[x] = y;
            } else if last[x] != usize::MAX && last[x] - y <= reach {
                let d = ((last[x] - y) as f32).powi(2);
                col[y * w + x] = col[y * w + x].min(d);
            }
        }
    }
    let mut out = vec![0.0; w * h];
    out.par_chunks_mut(w).zip(col.par_chunks(w)).for_each_init(
        || (vec![0usize; w], vec![0f32; w + 1]),
        |(v, z), (o, f)| {
            let meet = |p: usize, q: usize| ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2 * (q - p)) as f32;
            let mut k = 0;
            v[0] = 0;
            z[0] = f32::NEG_INFINITY;
            z[1] = f32::INFINITY;
            for q in 1..w {
                if f[q] >= FAR {
                    continue;
                }
                if f[v[k]] >= FAR {
                    v[k] = q;
                    continue;
                }
                let mut s = meet(v[k], q);
                while s <= z[k] {
                    k -= 1;
                    s = meet(v[k], q);
                }
                k += 1;
                v[k] = q;
                z[k] = s;
                z[k + 1] = f32::INFINITY;
            }
            let mut j = 0;
            for (x, o) in o.iter_mut().enumerate() {
                while z[j + 1] < x as f32 {
                    j += 1;
                }
                let d = x as f32 - v[j] as f32;
                *o = (d * d + f[v[j]]).sqrt();
            }
        },
    );
    out
}

/// 距離から、`grow`だけ太らせた濃さを作る。
pub fn grown(cov: &[u8], dist: &[f32], grow: f64) -> Vec<u8> {
    // 距離は画素の中心どうしで測っているので、絵の縁までの半画素を足す
    let g = grow as f32 + 1.0;
    cov.par_iter().zip(dist).map(|(&c, &d)| c.max(((g - d).clamp(0.0, 1.0) * 255.0 + 0.5) as u8)).collect()
}

/// ぼかし。箱型のぼかしを3回重ねて、なめらかな山の形に近づける。
pub fn blur(cov: &[u8], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    let mut a: Vec<f32> = cov.par_iter().map(|&c| c as f32 / 255.0).collect();
    if sigma < 0.05 {
        return a;
    }
    // 幅の端数も効かせて、ぼかしの強さを連続に変えられるようにする
    let r = ((4.0 * sigma * sigma + 1.0).sqrt() - 1.0) / 2.0;
    let mut b = vec![0.0; w * h];
    let pass = |src: &[f32], dst: &mut [f32], w: usize| {
        dst.par_chunks_mut(w).zip(src.par_chunks(w)).for_each_init(
            || vec![0.0; w],
            |tmp, (d, s)| {
                d.copy_from_slice(s);
                for _ in 0..3 {
                    tmp.copy_from_slice(d);
                    box_row(tmp, d, r);
                }
            },
        );
    };
    pass(&a, &mut b, w);
    transpose(&b, &mut a, w, h);
    pass(&a, &mut b, h);
    transpose(&b, &mut a, h, w);
    a
}

fn box_row(src: &[f32], dst: &mut [f32], r: f64) {
    let n = src.len() as i64;
    let whole = r.floor() as i64;
    let frac = (r - r.floor()) as f32;
    let k = 1.0 / (2.0 * r as f32 + 1.0);
    let at = |i: i64| if i < 0 || i >= n { 0.0 } else { src[i as usize] as f64 };
    let mut sum: f64 = (0..=whole).map(at).sum();
    for i in 0..n {
        let edge = at(i - whole - 1) + at(i + whole + 1);
        dst[i as usize] = (sum as f32 + frac * edge as f32) * k;
        sum += at(i + whole + 1) - at(i - whole);
    }
}
fn transpose(src: &[f32], dst: &mut [f32], w: usize, h: usize) {
    dst.par_chunks_mut(h).enumerate().for_each(|(x, col)| {
        for (y, o) in col.iter_mut().enumerate() {
            *o = src[y * w + x];
        }
    });
}
