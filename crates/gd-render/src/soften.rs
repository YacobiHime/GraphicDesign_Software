//! 絵の全体をぼかす。

use rayon::prelude::*;

use crate::raster::Raster;

/// 一度に縦へぼかす列の幅
const BAND: usize = 64;

/// 強さ`radius`でぼかし、左上の位置のずれと一緒に返す。
/// `picture`なら、端まで不透明な絵（写真や背景）の端を透かさず、大きさを変えずにぼかす。
pub fn soften(r: &Raster, radius: f64, picture: bool) -> (Raster, [i32; 2]) {
    let sigma = radius.max(0.0) / 2.0;
    let area = r.area();
    let (w, h) = (r.width() as usize, r.height() as usize);
    if sigma < 0.05 || w == 0 || h == 0 {
        return (Raster::new(w as u32, h as u32, r.pixels().into_owned()), [area[0], area[1]]);
    }
    // 強くぼかす時は細かい所が残らないので、縮めた絵で計算して時間を節約する
    let k = (sigma / 3.0).log2().floor().clamp(0.0, 8.0) as u32;
    let unit = 1usize << k;
    let solid = picture && is_solid(&r.pixels(), w, h);
    let pad = if solid { 0 } else { (sigma * 3.0 / unit as f64).ceil() as usize + 1 };
    let (sw, sh) = (w.div_ceil(unit) + pad * 2, h.div_ceil(unit) + pad * 2);
    r.ready(k);
    let s = sigma / unit as f64;
    let box_r = (((4.0 * s * s + 1.0).sqrt() - 1.0) / 2.0) as f32;

    // 横。メモリーを抑えるため、途中の結果は16ビットで持つ
    let (ax, ay) = (area[0] as f32 / unit as f32, area[1] as f32 / unit as f32);
    let mut wide = vec![[0u16; 4]; sw * sh];
    wide.par_chunks_mut(sw).enumerate().for_each_init(
        || (vec![[0f32; 4]; sw], vec![[0f32; 4]; sw]),
        |(a, b), (y, out)| {
            r.row(k, ax - pad as f32, ay + y as f32 - pad as f32, a);
            for p in a.iter_mut() {
                let alpha = if solid && p[3] > 0.0 { 1.0 } else { p[3] };
                (0..3).for_each(|i| p[i] *= alpha);
                p[3] = alpha;
            }
            thrice(a, b, box_r, solid);
            out.iter_mut().zip(a.iter()).for_each(|(o, p)| *o = p.map(|v| (v * 65535.0 + 0.5) as u16));
        },
    );
    // 縦。列をまとめて取り出してからぼかす
    let bands: Vec<Vec<[f32; 4]>> = (0..sw.div_ceil(BAND))
        .into_par_iter()
        .map(|n| {
            let x0 = n * BAND;
            let bw = BAND.min(sw - x0);
            let mut out = vec![[0f32; 4]; bw * sh];
            let (mut a, mut b) = (vec![[0f32; 4]; sh], vec![[0f32; 4]; sh]);
            for x in 0..bw {
                a.iter_mut().enumerate().for_each(|(y, a)| *a = wide[y * sw + x0 + x].map(|v| v as f32 / 65535.0));
                thrice(&mut a, &mut b, box_r, solid);
                a.iter().enumerate().for_each(|(y, a)| out[y * bw + x] = *a);
            }
            out
        })
        .collect();
    drop(wide);
    let get = |x: usize, y: usize| {
        let (n, x) = (x / BAND, x % BAND);
        let bw = BAND.min(sw - n * BAND);
        bands[n][y * bw + x]
    };

    let grow = pad * unit;
    let (fw, fh) = (w + grow * 2, h + grow * 2);
    let source = solid.then(|| r.pixels());
    let mut px = vec![0u8; fw * fh * 4];
    px.par_chunks_mut(fw * 4).enumerate().for_each(|(y, row)| {
        let at = |v: usize, n: usize| {
            let f = ((v as f32 + 0.5) / unit as f32 - 0.5).clamp(0.0, n as f32 - 1.0);
            (f as usize, (f as usize + 1).min(n - 1), f - f.floor())
        };
        let (y0, y1, fy) = at(y, sh);
        for (x, o) in row.chunks_exact_mut(4).enumerate() {
            let c = if k == 0 {
                get(x, y)
            } else {
                let (x0, x1, fx) = at(x, sw);
                let (a, b, c, d) = (get(x0, y0), get(x1, y0), get(x0, y1), get(x1, y1));
                std::array::from_fn(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
            };
            if c[3] > 0.0 {
                (0..3).for_each(|i| o[i] = (c[i] / c[3] * 255.0 + 0.5).min(255.0) as u8);
                o[3] = source.as_ref().map_or((c[3] * 255.0 + 0.5).min(255.0) as u8, |s| s[(y * w + x) * 4 + 3]);
            }
        }
    });
    (Raster::new(fw as u32, fh as u32, px), [area[0] - grow as i32, area[1] - grow as i32])
}

/// 縁の1画素を除いて、透けた所がないか。
fn is_solid(px: &[u8], w: usize, h: usize) -> bool {
    w > 2 && h > 2 && (1..h - 1).into_par_iter().all(|y| px[(y * w + 1) * 4..(y * w + w - 1) * 4].chunks_exact(4).all(|p| p[3] >= 250))
}

/// 箱型のぼかしを3回重ねて、なめらかな山の形に近づける。
fn thrice(a: &mut Vec<[f32; 4]>, b: &mut Vec<[f32; 4]>, r: f32, clamp: bool) {
    for _ in 0..3 {
        once(a, b, r, clamp);
        std::mem::swap(a, b);
    }
}
fn once(src: &[[f32; 4]], dst: &mut [[f32; 4]], r: f32, clamp: bool) {
    let n = src.len() as i64;
    let whole = r.floor() as i64;
    let (frac, k) = (r - r.floor(), 1.0 / (2.0 * r + 1.0));
    let at = |i: i64| if clamp { src[i.clamp(0, n - 1) as usize] } else { src.get(i as usize).copied().unwrap_or([0.0; 4]) };
    let mut sum = [0f64; 4];
    (-whole..=whole).for_each(|i| sum.iter_mut().zip(at(i)).for_each(|(s, v)| *s += v as f64));
    for i in 0..n {
        let (a, b) = (at(i - whole - 1), at(i + whole + 1));
        dst[i as usize] = std::array::from_fn(|j| ((sum[j] as f32 + frac * (a[j] + b[j])) * k).max(0.0));
        let gone = at(i - whole);
        (0..4).for_each(|j| sum[j] += b[j] as f64 - gone[j] as f64);
    }
}

/// アルファを掛けた色を、大きさを変えずにぼかす。外側は、端の色が続いているとみなす。
pub(crate) fn melt(px: &mut Vec<[f32; 4]>, w: usize, h: usize, sigma: f64) {
    if sigma < 0.05 || w == 0 || h == 0 {
        return;
    }
    let r = (((4.0 * sigma * sigma + 1.0).sqrt() - 1.0) / 2.0) as f32;
    let pass = |src: &mut Vec<[f32; 4]>, w: usize, h: usize| {
        src.par_chunks_mut(w).for_each_init(
            || (vec![], vec![]),
            |(a, b), row| {
                a.clear();
                a.extend_from_slice(row);
                b.resize(w, [0.0; 4]);
                thrice(a, b, r, true);
                row.copy_from_slice(a);
            },
        );
        // 縦横を入れ替えて、次は縦をぼかす
        let mut out = vec![[0f32; 4]; w * h];
        out.par_chunks_mut(h).enumerate().for_each(|(x, col)| col.iter_mut().enumerate().for_each(|(y, o)| *o = src[y * w + x]));
        *src = out;
    };
    pass(px, w, h);
    pass(px, h, w);
}
