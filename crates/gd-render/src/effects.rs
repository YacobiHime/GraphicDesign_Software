//! 縁取り・影・光彩に使う、1色分の濃さ（マスク）の計算。

use gd_core::{
    Bevel, Corner, Stroke,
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

const FAR: f32 = 1e12;

/// 形の外の画素の中心から、形の縁までの距離。形の中は0。`limit`より遠い所は、大きな値のままになる。
///
/// 縁の位置は、画素の濃さから1画素より細かく求める。縦に切った縁の点と、横に切った縁の点の、
/// 近い方までの距離を取るので、少しだけ傾いた線もなめらかに太らせられる。
pub fn distance(cov: &[u8], w: usize, h: usize, limit: f64) -> Vec<f32> {
    let mut turned = vec![0u8; w * h];
    transpose(cov, &mut turned, w, h);
    let (mut a, b) = rayon::join(|| down(cov, w, h, limit), || down(&turned, h, w, limit));
    let mut back = vec![0f32; w * h];
    transpose(&b, &mut back, h, w);
    a.par_iter_mut().zip(back).for_each(|(a, b)| *a = a.min(b));
    a
}

/// 縦の列ごとに縁の場所を求めてから、横へ広げる（Felzenszwalbの方法）。
fn down(cov: &[u8], w: usize, h: usize, limit: f64) -> Vec<f32> {
    let reach = limit.max(0.0) as f32 + 1.0;
    let mut col = vec![FAR; w * h];
    let a = |x: usize, y: usize| cov[y * w + x] as f32 / 255.0;
    // 行`y`の画素は形の中、`y - 1`（`up`なら`y + 1`）は外。その間の縁の、`y`の中心からの隔たり
    let edge = |x: usize, y: usize, up: bool| {
        let at = |n: isize| {
            let y = y as isize + if up { -n } else { n };
            if y < 0 || y >= h as isize { None } else { Some(a(x, y as usize)) }
        };
        let (here, out) = (a(x, y), at(-1).unwrap_or(0.0));
        let (far, next) = (at(-2).filter(|v| *v < out).unwrap_or(0.0), at(1).unwrap_or(1.0));
        let d = if next < 0.5 {
            // 1画素ほどの細い線。どちら側へはみ出しているかで、濃さの足りない側を決める
            match (out > 0.02, next > 0.02) {
                (true, _) => 0.5 + out,
                (_, true) => here - 0.5,
                _ => here / 2.0,
            }
        } else if (next - here).abs() < 0.04 && here < 0.97 {
            // 縦の縁に沿って半分だけ塗られた列。その濃さを1と見る
            0.5 + (out + far) / here
        } else {
            // 傾いた線では、縁が3画素か4画素にまたがる
            here + out + far - if next > here { 1.0 - next } else { 0.0 } - 0.5
        };
        d.clamp(0.0, 1.0)
    };
    // 縁の場所。まだ見つかっていない列は、とても遠い
    let mut last = vec![-FAR; w];
    for y in 0..h {
        for x in 0..w {
            let v = &mut col[y * w + x];
            if cov[y * w + x] >= 128 {
                *v = 0.0;
                last[x] = if y + 1 < h && cov[(y + 1) * w + x] < 128 { y as f32 + edge(x, y, true) } else { y as f32 };
            } else if y as f32 - last[x] <= reach {
                *v = (y as f32 - last[x]).max(0.0).powi(2);
            }
        }
    }
    last.fill(FAR);
    for y in (0..h).rev() {
        for x in 0..w {
            let v = &mut col[y * w + x];
            if cov[y * w + x] >= 128 {
                last[x] = if y > 0 && cov[(y - 1) * w + x] < 128 { y as f32 - edge(x, y, false) } else { y as f32 };
            } else if last[x] - y as f32 <= reach {
                *v = v.min((last[x] - y as f32).max(0.0).powi(2));
            }
        }
    }
    let mut out = vec![0.0; w * h];
    out.par_chunks_mut(w).zip(col.par_chunks(w)).for_each_init(
        || (vec![0usize; w], vec![0f32; w + 1]),
        |(v, z), (o, f)| {
            let meet = |p: usize, q: usize| (f[q] - f[p]) / (2 * (q - p)) as f32 + (q + p) as f32 / 2.0;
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
    let g = grow as f32 + 0.5;
    cov.par_iter().zip(dist).map(|(&c, &d)| c.max(((g - d).clamp(0.0, 1.0) * 255.0 + 0.5) as u8)).collect()
}

/// ぼかし。箱型のぼかしを3回重ねて、なめらかな山の形に近づける。
pub fn blur(cov: &[u8], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    smooth(cov.par_iter().map(|&c| c as f32 / 255.0).collect(), w, h, sigma)
}
fn smooth(mut a: Vec<f32>, w: usize, h: usize, sigma: f64) -> Vec<f32> {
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

/// 縁を斜めに削った時の、面ごとの明るさ。1で光に正面から向き、-1で真裏を向く。
pub fn slope(cov: &[u8], w: usize, h: usize, b: &Bevel) -> Vec<f32> {
    let size = b.size.max(0.5);
    let out: Vec<u8> = cov.par_iter().map(|c| 255 - c).collect();
    // 縁から離れるほど高くなり、`size`で平らになる
    let high: Vec<f32> = distance(&out, w, h, size + 1.0).into_par_iter().map(|d| d.min(size as f32)).collect();
    let high = smooth(high, w, h, 0.6 + b.soft.clamp(0.0, 1.0) * size * 0.4);
    let (lx, ly) = (b.angle.to_radians().sin() as f32, -b.angle.to_radians().cos() as f32);
    let at = |x: usize, y: usize| high[y * w + x];
    let mut v = vec![0.0; w * h];
    v.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            let gx = at((x + 1).min(w - 1), y) - at(x.saturating_sub(1), y);
            let gy = at(x, (y + 1).min(h - 1)) - at(x, y.saturating_sub(1));
            *o = (-(gx * lx + gy * ly) / 2.0).clamp(-1.0, 1.0);
        }
    });
    v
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
fn transpose<T: Copy + Send + Sync>(src: &[T], dst: &mut [T], w: usize, h: usize) {
    dst.par_chunks_mut(h).enumerate().for_each(|(x, col)| {
        for (y, o) in col.iter_mut().enumerate() {
            *o = src[y * w + x];
        }
    });
}
