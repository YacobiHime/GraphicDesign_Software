//! 画像処理の計算。下の絵の一部か全体を受け取り、置き換える絵を作る。
//!
//! 大きな絵では、先に縮めた絵で計算して見せることがある。模様や粒の位置は、いつも元の画素の位置で決めるので、
//! 縮めた時も、一部だけを計算した時も、同じ並びになる。

use gd_core::{Fill, Finish, FinishKind};
use rayon::prelude::*;

use crate::{
    finish::{Glow, luma},
    paint::{between, unit},
    soften::melt,
};

type Px = [f32; 4];

/// 計算する範囲と、絵の全体の大きさ。
#[derive(Clone, Copy)]
pub(crate) struct Window {
    /// 範囲の左上と大きさ。縮めた絵の画素で数える
    pub x: i32,
    pub y: i32,
    pub w: usize,
    pub h: usize,
    /// 1画素が、元の何画素か
    pub k: f32,
    /// 元の絵の大きさ
    pub full: [f32; 2],
    /// 結果が要る所 [左, 上, 右, 下]。範囲の左上から数える
    pub inner: [usize; 4],
}

/// 大きなぼかしは、縮めた絵から先に作っておく。その境目の強さ
const WIDE: f64 = 24.0;

/// 下の絵の全体を、先に調べるか、ぼかしておく物か。
pub(crate) fn wants_under(f: &Finish) -> bool {
    f.kind.needs_blur() || wants_hint(f) || f.kind == FinishKind::Thresh && f.way == 2 || f.kind == FinishKind::Blur && f.size > WIDE
}
/// 下の絵の全体から、境目の明るさや、よく出る色を調べておく物か。
pub(crate) fn wants_hint(f: &Finish) -> bool {
    f.kind == FinishKind::Thresh && f.way == 1 || f.kind == FinishKind::Water && f.way == 0
}
pub(crate) fn hint(f: &Finish, px: &[Px]) -> Vec<[f32; 3]> {
    if f.kind == FinishKind::Water { palette(px, LAYERS) } else { vec![[otsu(px); 3]] }
}
/// 縮めて見る時に、1段細かい絵で計算しておく物か。縮めてから計算すると、細い線や点の見え方が変わる。
pub(crate) fn is_delicate(f: &Finish) -> bool {
    use FinishKind::*;
    matches!(f.kind, Thresh | Dots | Lines | Weight | Clean | Glitch)
}

/// 結果を出すのに要る、周りの幅（元の画素）。`w`と`h`は絵の大きさ。
pub(crate) fn reach(f: &Finish, w: f32, h: f32) -> f32 {
    use FinishKind::*;
    let s = f.size as f32;
    match f.kind {
        Clean => s * 5.0 + 6.0,
        Burst => {
            let c = [f.at[0] as f32 * w, f.at[1] as f32 * h];
            let far = [[0.0, 0.0], [w, 0.0], [0.0, h], [w, h]].iter().map(|p| (p[0] - c[0]).hypot(p[1] - c[1])).fold(0.0, f32::max);
            far * s * 0.36 + 6.0
        }
        Dots => s * 1.3 + 4.0,
        Mosaic => s + 2.0,
        Lines => s * 2.5 + 8.0,
        Weight => s + 3.0,
        Blur if f.size > WIDE => 0.0,
        Blur | Sharp => s * 1.6 + 4.0,
        // 2回ぼかす
        Smooth => s * 3.2 + 8.0,
        // 2回に分けるので、混ぜる画素も2回分見る
        Streak => s / 2.0 + 5.0,
        Glitch => s + 40.0,
        _ => 0.0,
    }
}

// ---- でたらめな数

pub(crate) fn hash(x: i32, y: i32, s: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ (s as u32).wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}
pub(crate) fn noise(x: f32, y: f32, s: i32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (ease(x - i), ease(y - j));
    let (i, j) = (i as i32, j as i32);
    let line = |j| hash(i, j, s) * (1.0 - u) + hash(i + 1, j, s) * u;
    line(j) * (1.0 - v) + line(j + 1) * v
}
/// 大きな波に、小さな波を`n`段重ねた物。
fn cloud(x: f32, y: f32, s: i32, n: i32) -> f32 {
    let (mut sum, mut k, mut t, mut all) = (0.0, 1.0, 0.5, 0.0);
    for o in 0..n {
        sum += noise(x * k, y * k, s + o) * t;
        all += t;
        k *= 2.07;
        t *= 0.55;
    }
    sum / all
}
fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ---- 色

fn bare(p: &Px) -> [f32; 3] {
    if p[3] > 0.0 { std::array::from_fn(|i| (p[i] / p[3]).min(1.0)) } else { [0.0; 3] }
}
/// 白い紙に置いた時の色。
fn on_paper(p: &Px) -> [f32; 3] {
    std::array::from_fn(|i| p[i] + 1.0 - p[3])
}
/// 白い紙に置いた時の明るさ。
fn key(p: &Px) -> f32 {
    luma(&p[..3]) + 1.0 - p[3]
}
fn full(c: [f32; 3], a: f32) -> Px {
    [c[0] * a, c[1] * a, c[2] * a, a]
}
fn lerp(a: &Px, b: &Px, t: f32) -> Px {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
/// 黒い所と白い所の色（アルファを掛けた色）。
fn two(f: &Finish) -> [Px; 2] {
    let c = match &f.fill {
        Fill::Gradient { a, b, .. } => [*a, *b],
        o => [o.first().unwrap_or(gd_core::Color::BLACK), gd_core::Color::WHITE],
    };
    c.map(|c| {
        let c = unit(c);
        full([c[0], c[1], c[2]], c[3])
    })
}
/// 結果が要る所だけを、1画素ずつ計算する。
fn map_all(px: &mut [Px], a: &Window, f: impl Fn(usize, usize, &Px) -> Px + Sync) {
    let [x0, y0, x1, y1] = a.inner;
    px.par_chunks_mut(a.w).enumerate().skip(y0).take(y1 - y0).for_each(|(y, row)| row[x0..x1].iter_mut().enumerate().for_each(|(x, p)| *p = f(x0 + x, y, p)));
}
/// 細かさ`s`の模様が、1画素`k`で見た時に残る割合。細かすぎる模様は、ならして消す。
fn visible(s: f32, k: f32) -> f32 {
    ((s / k - 0.9) / 1.6).clamp(0.0, 1.0)
}
fn blurred(px: &[Px], a: &Window, sigma: f32) -> Vec<Px> {
    let mut b = px.to_vec();
    melt(&mut b, a.w, a.h, (sigma / a.k) as f64);
    b
}

/// 処理を掛ける。`px`は範囲`a`の、アルファを掛けた色。
pub(crate) fn process(f: &Finish, a: Window, mut px: Vec<Px>, glow: Option<&Glow>) -> Vec<Px> {
    let Window { w, h, k, .. } = a;
    if w == 0 || h == 0 {
        return px;
    }
    let at = |x: usize, y: usize| ((a.x as f32 + x as f32 + 0.5) * k, (a.y as f32 + y as f32 + 0.5) * k);
    let (size, from, vary, soft, seed) = (f.size as f32, f.from as f32, f.vary as f32, f.soft as f32, f.seed as i32 * 101);
    let (sin, cos) = (f.angle.to_radians().sin() as f32, f.angle.to_radians().cos() as f32);
    match f.kind {
        FinishKind::Thresh => {
            let [ink, paper] = two(f);
            let level: Box<dyn Fn(usize, usize) -> f32 + Sync> = match f.way {
                0 => Box::new(move |_, _| from),
                1 => {
                    let t = (glow.and_then(|g| g.hint.first()).map_or(0.5, |h| h[0]) + (from - 0.5) * 0.8).clamp(0.0, 1.0);
                    Box::new(move |_, _| t)
                }
                _ => Box::new(move |x, y| {
                    let (gx, gy) = at(x, y);
                    glow.map_or(0.5, |g| key(&g.at(gx, gy))) * 0.88 + (from - 0.5) * 0.6
                }),
            };
            let wide = soft * 0.3 + 0.002;
            map_all(&mut px, &a, |x, y, p| {
                let t = level(x, y);
                let c = lerp(&ink, &paper, smooth(t - wide, t + wide, luma(&bare(p))));
                c.map(|v| v * p[3])
            });
        }
        FinishKind::Post => {
            let n = (size.round() - 1.0).max(1.0);
            const BAYER: [f32; 16] = [0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0];
            let step = |v: f32, d: f32| {
                let u = (v * n + d * vary).clamp(0.0, n);
                let (i, t) = (u.floor(), u - u.floor());
                let s = soft * 0.5;
                (i + if s > 0.0 { smooth(0.5 - s, 0.5 + s, t) } else { (t >= 0.5) as u8 as f32 }) / n
            };
            map_all(&mut px, &a, |x, y, p| {
                let (gx, gy) = at(x, y);
                let c = bare(p);
                // 縮めて見る時は、1画素に入る粒の平均にする
                let n = if vary > 0.0 { (k as i32).clamp(1, 4) } else { 1 };
                let (bx, by) = ((gx - k / 2.0).round() as i32, (gy - k / 2.0).round() as i32);
                let mut sum = [0f32; 3];
                for i in 0..n * n {
                    let d = (BAYER[(by + i / n).rem_euclid(4) as usize * 4 + (bx + i % n).rem_euclid(4) as usize] + 0.5) / 16.0 - 0.5;
                    let c = if f.way == 0 {
                        c.map(|v| step(v, d))
                    } else {
                        let l = luma(&c);
                        relight(c, l, step(l, d))
                    };
                    (0..3).for_each(|j| sum[j] += c[j]);
                }
                full(sum.map(|v| v / (n * n) as f32), p[3])
            });
        }
        FinishKind::Dots => dots(f, &a, &mut px),
        FinishKind::Mosaic => {
            let s = size.max(1.0);
            if s > k {
                let (bx, by) = (|x: usize| (at(x, 0).0 / s).floor() as i32, |y: usize| (at(0, y).1 / s).floor() as i32);
                let x0 = bx(0);
                let n = (bx(w - 1) - x0 + 1) as usize;
                let cols: Vec<usize> = (0..w).map(|x| (bx(x) - x0) as usize).collect();
                let mut y = 0;
                while y < h {
                    let row = by(y);
                    let end = (y..h).find(|&v| by(v) != row).unwrap_or(h);
                    let mut sum = vec![[0f32; 5]; n];
                    for line in px[y * w..end * w].chunks_exact(w) {
                        for (p, &c) in line.iter().zip(&cols) {
                            (0..4).for_each(|i| sum[c][i] += p[i]);
                            sum[c][4] += 1.0;
                        }
                    }
                    for line in px[y * w..end * w].chunks_exact_mut(w) {
                        line.iter_mut().zip(&cols).for_each(|(p, &c)| *p = std::array::from_fn(|i| sum[c][i] / sum[c][4]));
                    }
                    y = end;
                }
            }
        }
        FinishKind::Lines => {
            let [ink, paper] = two(f);
            let mut small: Vec<Px> = px.par_iter().map(|p| full(on_paper(p), 1.0)).collect();
            let black: Vec<f32> = small.par_iter().map(|p| luma(p)).collect();
            let near = (size * 0.35 / k).max(0.3);
            melt(&mut small, w, h, near as f64);
            let mut wide = small.clone();
            melt(&mut wide, w, h, (near * 1.25).max(0.6) as f64);
            let (low, high) = (0.02 + from * from * 0.9, 0.03 + from * from * 0.9 + soft * 0.35);
            map_all(&mut px, &a, |x, y, p| {
                let i = y * w + x;
                // 周りより暗い側にだけ、線が出る
                let e = (0..3).map(|c| wide[i][c] - small[i][c]).fold(0.0f32, f32::max) / 0.16;
                let solid = if vary > 0.0 { 1.0 - smooth(vary * 0.5 - 0.06, vary * 0.5 + 0.04, black[i]) } else { 0.0 };
                lerp(&paper, &ink, smooth(low, high, e).max(solid)).map(|v| v * p[3])
            });
        }
        FinishKind::Weight => {
            let n = size / k;
            let thin = f.way == 1;
            let whole = n.floor() as usize;
            for i in 0..whole {
                px = grow(&px, w, h, thin, i % 2 == 1);
            }
            let rest = n - whole as f32;
            if rest > 0.01 {
                let next = grow(&px, w, h, thin, whole % 2 == 1);
                px.par_iter_mut().zip(&next).for_each(|(p, q)| *p = lerp(p, q, rest));
            }
        }
        FinishKind::Clean => clean(f, &a, &mut px),
        FinishKind::Blur => match glow {
            Some(g) => map_all(&mut px, &a, |x, y, _| {
                let (gx, gy) = at(x, y);
                g.at(gx, gy)
            }),
            None => melt(&mut px, w, h, (size / 2.0 / k) as f64),
        },
        FinishKind::Streak => {
            // 細かい所と粗い所の2回に分けてぼかすと、少ない計算で同じ長さになる
            let n = ((size / k).ceil() as usize).clamp(1, 512);
            let wide = (n as f32).sqrt().ceil();
            let fine = (n as f32 / wide).ceil();
            // 1回目は、2回目が読む余白も掛けておく
            let all = Window { inner: [0, 0, w, h], ..a };
            for (n, long, a) in [(fine, size / k / wide, all), (wide, size / k, a)] {
                if n < 2.0 {
                    continue;
                }
                let src = px.clone();
                map_all(&mut px, &a, |x, y, _| {
                    let mut s = [0f32; 4];
                    for i in 0..n as usize {
                        let t = ((i as f32 + 0.5) / n - 0.5) * long;
                        add(&mut s, &pick(&src, w, h, x as f32 + cos * t, y as f32 + sin * t));
                    }
                    s.map(|v| v / n)
                });
            }
        }
        FinishKind::Burst => {
            let c = [f.at[0] as f32 * a.full[0], f.at[1] as f32 * a.full[1]];
            let far = a.full[0].hypot(a.full[1]) / 2.0;
            // 流れるぼかしと同じく、2回に分ける
            const WIDE_TAPS: usize = 8;
            for last in [false, true] {
                let src = px.clone();
                let a = if last { a } else { Window { inner: [0, 0, w, h], ..a } };
                map_all(&mut px, &a, |x, y, p| {
                    let (gx, gy) = at(x, y);
                    let d = [gx - c[0], gy - c[1]];
                    let r = d[0].hypot(d[1]);
                    let s = size * smooth(from, from + 0.35, r / far);
                    let long = r * s * if f.way == 0 { 0.5 } else { 0.7 };
                    let all = ((long / k).ceil() as usize).clamp(1, 256);
                    let (n, s) = if last { (all.min(WIDE_TAPS), s) } else { (all.div_ceil(WIDE_TAPS), s / WIDE_TAPS as f32) };
                    if n == 1 {
                        return *p;
                    }
                    let mut sum = [0f32; 4];
                    for i in 0..n {
                        let t = (i as f32 + 0.5) / n as f32 - 0.5;
                        let q = if f.way == 0 {
                            let z = 1.0 + t * s * 0.5;
                            [d[0] * z, d[1] * z]
                        } else {
                            let (si, co) = (t * s * 0.7).sin_cos();
                            [d[0] * co - d[1] * si, d[0] * si + d[1] * co]
                        };
                        add(&mut sum, &pick(&src, w, h, (q[0] + c[0]) / k - 0.5 - a.x as f32, (q[1] + c[1]) / k - 0.5 - a.y as f32));
                    }
                    sum.map(|v| v / n as f32)
                });
            }
        }
        FinishKind::Sharp => {
            let b = blurred(&px, &a, size / 2.0);
            let (amount, quiet) = (vary * 3.5, from * 0.12);
            map_all(&mut px, &a, |x, y, p| {
                if p[3] <= 0.0 {
                    return *p;
                }
                // 明るさだけをくっきりさせ、縁に色が付かないようにする
                let d = luma(p) - luma(&b[y * w + x]) * if b[y * w + x][3] > 0.0 { p[3] / b[y * w + x][3] } else { 1.0 };
                let d = d.signum() * (d.abs() - quiet).max(0.0) * amount;
                [(p[0] + d).clamp(0.0, p[3]), (p[1] + d).clamp(0.0, p[3]), (p[2] + d).clamp(0.0, p[3]), p[3]]
            });
        }
        FinishKind::Smooth => {
            // 周りの明るさの散らばりが小さい所だけをならす（ガイデッドフィルター）
            let s = (size / 2.0 / k) as f64;
            let eps = (0.01 + (1.0 - from) * 0.1).powi(2);
            let mut mean: Vec<Px> = px.par_iter().map(|p| [p[0], p[1], p[2], luma(p)]).collect();
            let mut cross: Vec<Px> = px
                .par_iter()
                .map(|p| {
                    let l = luma(p);
                    [p[0] * l, p[1] * l, p[2] * l, l * l]
                })
                .collect();
            melt(&mut mean, w, h, s);
            melt(&mut cross, w, h, s);
            let (mut slope, mut base): (Vec<Px>, Vec<Px>) = mean
                .par_iter()
                .zip(&cross)
                .map(|(m, c)| {
                    let v = (c[3] - m[3] * m[3]).max(0.0) + eps;
                    let s: [f32; 3] = std::array::from_fn(|i| (c[i] - m[i] * m[3]) / v);
                    // ぼかしの計算は負の数を扱わないので、かさ上げしておく
                    ([s[0] + 8.0, s[1] + 8.0, s[2] + 8.0, 0.0], [m[0] - s[0] * m[3] + 8.0, m[1] - s[1] * m[3] + 8.0, m[2] - s[2] * m[3] + 8.0, 0.0])
                })
                .unzip();
            melt(&mut slope, w, h, s);
            melt(&mut base, w, h, s);
            map_all(&mut px, &a, |x, y, p| {
                let (i, l) = (y * w + x, luma(p));
                let c: [f32; 3] = std::array::from_fn(|j| ((slope[i][j] - 8.0) * l + base[i][j] - 8.0).clamp(0.0, p[3]));
                [c[0], c[1], c[2], p[3]]
            });
        }
        FinishKind::Paper => {
            let s = size.max(0.5);
            let seen = visible(s, k) * 0.85 + 0.15;
            map_all(&mut px, &a, |x, y, p| {
                if p[3] <= 0.0 {
                    return *p;
                }
                let (gx, gy) = at(x, y);
                let v = match f.way {
                    0 => {
                        // 凸凹に、左上から光を当てる
                        let h = |x: f32, y: f32| cloud(x / s, y / s, seed + 5, 3);
                        (h(gx, gy) - h(gx + s * 0.35, gy + s * 0.35)) * 0.75 + (cloud(gx / (s * 9.0), gy / (s * 9.0), seed + 9, 2) - 0.5) * 0.06
                    }
                    1 => {
                        // 縦糸と横糸。1本ずつ、太さと濃さが違う
                        let t = std::f32::consts::PI / s;
                        let (wx, wy) = (gx + noise(gy / (s * 6.0), gx / (s * 30.0), seed + 1) * s * 0.5, gy + noise(gx / (s * 6.0), gy / (s * 30.0), seed + 2) * s * 0.5);
                        let over = ((gx / s).floor() as i32 + (gy / s).floor() as i32).rem_euclid(2) == 0;
                        let weave = if over { (wx * t).sin().abs() } else { (wy * t).sin().abs() };
                        (weave - 0.62) * 0.16 + (noise(gx / (s * 7.0), gy / (s * 0.6), seed + 8) + noise(gx / (s * 0.6), gy / (s * 7.0), seed + 9) - 1.0) * 0.13
                    }
                    _ => {
                        // 向きの違う長い繊維
                        let mut v = (cloud(gx / (s * 14.0), gy / (s * 14.0), seed + 3, 3) - 0.5) * 0.14;
                        for i in 0..4 {
                            let (si, co) = (i as f32 * 0.8 + 0.3 + (noise(gx / (s * 40.0), gy / (s * 40.0), seed + 20 + i) - 0.5) * 0.25).sin_cos();
                            let (u, t) = (gx * co + gy * si, gy * co - gx * si);
                            v += smooth(0.8, 0.92, noise(u / (s * 11.0), t / (s * 0.45), seed + 30 + i)) * 0.09;
                        }
                        v - 0.02
                    }
                };
                let c = bare(p).map(|c| (c + v * seen * (0.55 + 0.45 * c)).clamp(0.0, 1.0));
                full(c, p[3])
            });
        }
        FinishKind::Water => water(f, &a, &mut px, glow.map(|g| &g.hint[..])),
        FinishKind::Scan => {
            let s = size.max(1.0);
            map_all(&mut px, &a, |x, y, p| {
                let (gx, gy) = at(x, y);
                let seen = visible(s, k * 1.2);
                let wave = |v: f32| 0.5 - 0.5 * seen * (v * std::f32::consts::TAU / s).cos();
                let c = if f.way == 0 {
                    bare(p).map(|c| c * (1.0 - vary * (1.0 - wave(gy))))
                } else {
                    // 赤・緑・青の粒を並べ、暗くなった分だけ明るくする
                    let c = bare(p);
                    let line = 1.0 - vary * 0.6 * (1.0 - wave(gy));
                    std::array::from_fn(|i| {
                        let t = 0.5 + 0.5 * seen * ((gx / s - i as f32 / 3.0) * std::f32::consts::TAU).cos();
                        (c[i] * line * (1.0 + vary * 0.45) * (1.0 - vary * (1.0 - t))).min(1.0)
                    })
                };
                full(c, p[3])
            });
        }
        FinishKind::Glitch => glitch(f, &a, &mut px),
        _ => {}
    }
    px
}

/// 色合いを保って、明るさを`from`から`to`にする。
pub(crate) fn relight(c: [f32; 3], from: f32, to: f32) -> [f32; 3] {
    if to <= from { c.map(|v| v * to / from.max(1e-4)) } else { c.map(|v| v + (1.0 - v) * (to - from) / (1.0 - from).max(1e-4)) }.map(|v| v.clamp(0.0, 1.0))
}
fn add(s: &mut Px, p: &Px) {
    s.iter_mut().zip(p).for_each(|(s, p)| *s += p);
}
/// 間の位置の色。外側は、端の色が続いているとみなす。
fn pick(px: &[Px], w: usize, h: usize, x: f32, y: f32) -> Px {
    let (x, y) = (x.clamp(0.0, w as f32 - 1.0), y.clamp(0.0, h as f32 - 1.0));
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (x - x0 as f32, y - y0 as f32);
    let g = |x: usize, y: usize| &px[y * w + x];
    lerp(&lerp(g(x0, y0), g(x1, y0), tx), &lerp(g(x0, y1), g(x1, y1), tx), ty)
}

/// 明るさの山が2つに分かれる所（大津の方法）。
fn otsu(px: &[Px]) -> f32 {
    let n = px
        .par_chunks(1 << 16)
        .map(|c| {
            let mut n = [0u64; 256];
            c.iter().filter(|p| p[3] > 0.5).for_each(|p| n[(luma(&bare(p)) * 255.0 + 0.5).min(255.0) as usize] += 1);
            n
        })
        .reduce(
            || [0; 256],
            |mut a, b| {
                a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
                a
            },
        );
    let all: f64 = n.iter().map(|&v| v as f64).sum();
    let sum: f64 = n.iter().enumerate().map(|(i, &v)| i as f64 * v as f64).sum();
    let (mut count, mut part, mut best, mut first, mut last) = (0.0, 0.0, 0.0, 127, 128);
    for (i, &v) in n.iter().enumerate().take(255) {
        count += v as f64;
        part += i as f64 * v as f64;
        if count == 0.0 || count == all {
            continue;
        }
        let d = part / count - (sum - part) / (all - count);
        let score = count * (all - count) * d * d;
        // 山の間が空いている時は、その真ん中にする
        if score > best * (1.0 + 1e-9) {
            (best, first, last) = (score, i, i);
        } else if score >= best * (1.0 - 1e-9) {
            last = i;
        }
    }
    (first + last) as f32 / 2.0 / 255.0 + 0.5 / 255.0
}

/// 一番暗い（`thin`なら一番明るい）隣の画素を写す。十字と四角を交互に使うと、丸に近い形で広がる。
fn grow(px: &[Px], w: usize, h: usize, thin: bool, square: bool) -> Vec<Px> {
    let sign = if thin { -1.0 } else { 1.0 };
    let near: &[(i32, i32)] = if square { &[(0, -1), (-1, 0), (1, 0), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] } else { &[(0, -1), (-1, 0), (1, 0), (0, 1)] };
    let keys: Vec<f32> = px.par_iter().map(|p| key(p) * sign).collect();
    let mut out = px.to_vec();
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            let mut best = (keys[y * w + x], y * w + x);
            for &(dx, dy) in near {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                    let i = ny as usize * w + nx as usize;
                    if keys[i] < best.0 {
                        best = (keys[i], i);
                    }
                }
            }
            *o = px[best.1];
        }
    });
    out
}

/// 印刷のインク。青、赤、黄、黒と、その向き
const INKS: [([f32; 3], f32); 4] = [([0.0, 0.62, 0.90], 15.0), ([0.91, 0.06, 0.52], 75.0), ([1.0, 0.93, 0.04], 0.0), ([0.10, 0.09, 0.10], 45.0)];

fn dots(f: &Finish, a: &Window, px: &mut Vec<Px>) {
    let (w, k) = (a.w, a.k);
    let pitch = (f.size as f32).max(2.0);
    let shape = |u: f32, v: f32| -> f32 {
        let wave = |v: f32| (v * std::f32::consts::TAU).cos();
        match f.way {
            0 => (wave(u) + wave(v)) / 4.0 + 0.5,
            1 => wave(v) / 2.0 + 0.5,
            _ => {
                let t = |v: f32| (v - v.round()).abs() * 2.0;
                1.0 - t(u).max(t(v))
            }
        }
    };
    // 濃さと、塗られる広さを同じにするための表
    let mut all: Vec<f32> = (0..64 * 64).map(|i| shape(((i % 64) as f32 + 0.5) / 64.0, ((i / 64) as f32 + 0.5) / 64.0)).collect();
    all.sort_by(f32::total_cmp);
    let table: Vec<f32> = (0..=255).map(|i| 1.0 - all.partition_point(|&s| s < i as f32 / 255.0) as f32 / all.len() as f32).collect();
    let rank = |s: f32| {
        let t = s.clamp(0.0, 1.0) * 255.0;
        let i = (t as usize).min(254);
        table[i] + (table[i + 1] - table[i]) * (t - i as f32)
    };
    // 境目の1画素分
    let edge = (k * 2.6 / pitch).min(1.0);
    // `d`の濃さを、点の大きさで表した時の、この場所の塗り
    let cover = |x: f32, y: f32, deg: f32, d: f32| {
        let (s, c) = deg.to_radians().sin_cos();
        let (u, v) = ((x * c + y * s) / pitch, (y * c - x * s) / pitch);
        ((d * (1.0 + edge) - rank(shape(u, v))) / edge).clamp(0.0, 1.0)
    };
    let tone = blurred(px, a, pitch * 0.3);
    let [ink, paper] = two(f);
    let turn = f.angle as f32;
    let color = f.vary >= 0.5;
    map_all(px, a, |x, y, p| {
        if p[3] <= 0.0 {
            return *p;
        }
        let (gx, gy) = ((a.x as f32 + x as f32 + 0.5) * k, (a.y as f32 + y as f32 + 0.5) * k);
        let t = bare(&tone[y * w + x]);
        // 点が見えないほど縮めた時は、濃さだけを見せる
        let cover = |x, y, deg, d: f32| {
            let v = cover(x, y, deg, d);
            d + (v - d) * visible(pitch, k * 1.8)
        };
        if !color {
            return lerp(&paper, &ink, cover(gx, gy, turn, 1.0 - luma(&t))).map(|v| v * p[3]);
        }
        let c = t.map(|v| 1.0 - v);
        let black = c[0].min(c[1]).min(c[2]);
        let black = black * black;
        let need = [c[0], c[1], c[2]].map(|v| ((v - black) / (1.0 - black).max(1e-3)).clamp(0.0, 1.0));
        let mut out = [1.0f32; 3];
        for (i, (ink, deg)) in INKS.iter().enumerate() {
            let v = cover(gx, gy, deg + turn, if i == 3 { black } else { need[i] });
            (0..3).for_each(|j| out[j] *= 1.0 - v * (1.0 - ink[j]));
        }
        full(out, p[3])
    });
}

/// 小さな黒い点と、小さな白い抜けを、周りの色で埋める。
fn clean(f: &Finish, a: &Window, px: &mut [Px]) {
    let (w, h) = (a.w, a.h);
    let limit = (f.size as f32 / a.k).round() as u32;
    let keys: Vec<f32> = px.par_iter().map(key).collect();
    // 周りの明るさより、はっきり暗い所と明るい所を見分ける。紙の影やむらに左右されない
    let mut around: Vec<Px> = keys.par_iter().map(|&k| [k, 0.0, 0.0, 0.0]).collect();
    melt(&mut around, w, h, (f.size as f32 * 1.5 / a.k) as f64);
    let t = 0.03 + f.from as f32 * 0.3;
    let kind: Vec<i8> = keys
        .par_iter()
        .zip(&around)
        .map(|(k, m)| {
            if *k < m[0] - t {
                -1
            } else if *k > m[0] + t {
                1
            } else {
                0
            }
        })
        .collect();
    // つながった画素に、同じ番号を付ける
    let mut up: Vec<u32> = (0..(w * h) as u32).collect();
    fn root(up: &mut [u32], mut i: u32) -> u32 {
        while up[i as usize] != i {
            up[i as usize] = up[up[i as usize] as usize];
            i = up[i as usize];
        }
        i
    }
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            // 黒は斜めもつながり、白は縦横だけつながる。線に囲まれた所が、角から漏れない
            let ink = kind[i] < 0;
            let near = [(x > 0, 1), (y > 0, w), (ink && x > 0 && y > 0, w + 1), (ink && x + 1 < w && y > 0, w - 1)];
            for j in near.into_iter().filter(|n| n.0).map(|n| i - n.1) {
                if kind[i] == kind[j] {
                    let (p, q) = (root(&mut up, i as u32), root(&mut up, j as u32));
                    up[p.max(q) as usize] = p.min(q);
                }
            }
        }
    }
    // 番号ごとの、占める範囲 [左, 上, 右, 下]
    let mut span = vec![[u32::MAX, u32::MAX, 0, 0]; w * h];
    for i in 0..w * h {
        let r = root(&mut up, i as u32);
        up[i] = r;
        let (x, y) = ((i % w) as u32, (i / w) as u32);
        let s = &mut span[r as usize];
        *s = [s[0].min(x), s[1].min(y), s[2].max(x + 1), s[3].max(y + 1)];
    }
    let fits = |i: usize| {
        let s = span[up[i] as usize];
        s[2] - s[0] <= limit && s[3] - s[1] <= limit
    };
    let small = |i: usize| (kind[i] < 0 && f.way != 1 || kind[i] > 0 && f.way != 0) && fits(i);
    let near = |i: usize| {
        let (x, y) = (i % w, i / w);
        (-1i32..=1)
            .flat_map(move |dy| (-1i32..=1).map(move |dx| (x as i32 + dx, y as i32 + dy)))
            .filter(move |&(x, y)| x >= 0 && y >= 0 && x < w as i32 && y < h as i32)
            .map(move |(x, y)| y as usize * w + x as usize)
    };
    let mut todo: Vec<usize> = (0..w * h).filter(|&i| small(i)).collect();
    let mut hole = vec![false; w * h];
    todo.iter().for_each(|&i| hole[i] = true);
    // にじんだ縁の1画素も、一緒に埋める。ほかの線には触らない
    let rim: Vec<(usize, i8)> = todo.iter().flat_map(|&i| near(i).map(move |j| (j, i))).map(|(j, i)| (j, kind[i])).filter(|&(j, own)| kind[j] != own).collect();
    for (i, own) in rim {
        if !hole[i] && near(i).all(|j| hole[j] || kind[j] != own) {
            hole[i] = true;
            todo.push(i);
        }
    }
    while !todo.is_empty() {
        let mut done = vec![];
        todo.retain(|&i| {
            let (mut s, mut n) = ([0f32; 4], 0.0);
            near(i).filter(|&j| !hole[j]).for_each(|j| {
                add(&mut s, &px[j]);
                n += 1.0;
            });
            if n > 0.0 {
                done.push((i, s.map(|v| v / n)));
            }
            n == 0.0
        });
        if done.is_empty() {
            break;
        }
        for (i, c) in done {
            px[i] = c;
            hole[i] = false;
        }
    }
}

/// 絵によく出る、離れた色を`n`色選ぶ。
fn palette(px: &[Px], n: usize) -> Vec<[f32; 3]> {
    let mut bins = vec![[0f32; 4]; 512];
    for p in px.iter().step_by((px.len() / 60_000).max(1)).filter(|p| p[3] > 0.5) {
        let c = bare(p);
        let i = c.iter().fold(0, |i, v| i * 8 + (v * 7.99) as usize);
        let vivid = c.iter().fold(0f32, |m, v| m.max(*v)) - c.iter().fold(1f32, |m, v| m.min(*v));
        let k = 0.15 + vivid;
        (0..3).for_each(|j| bins[i][j] += c[j] * k);
        bins[i][3] += k;
    }
    let mut list: Vec<([f32; 3], f32)> = bins.iter().filter(|b| b[3] > 0.0).map(|b| ([b[0] / b[3], b[1] / b[3], b[2] / b[3]], b[3].sqrt())).collect();
    let mut out: Vec<[f32; 3]> = vec![];
    while out.len() < n && !list.is_empty() {
        let (i, _) = list
            .iter()
            .enumerate()
            .map(|(i, (c, k))| {
                let far = out.iter().map(|o| (0..3).map(|j| (o[j] - c[j]).powi(2)).sum::<f32>().sqrt()).fold(0.5f32, f32::min);
                (i, far * k)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, 0.0));
        out.push(list.swap_remove(i).0);
    }
    if out.is_empty() {
        out.push([0.6; 3]);
    }
    (0..n).map(|i| out[i % out.len()]).collect()
}

/// 水彩の、重ねる色の数
const LAYERS: usize = 5;

/// 乾いた絵の具だまり。縁に色がたまって細く濃くなり、内側へ水で薄まる。縁が溶けて消える所もある。
fn water(f: &Finish, a: &Window, px: &mut [Px], found: Option<&[[f32; 3]]>) {
    let colors: Vec<[f32; 3]> = if f.way == 0 {
        // 絵の色を、明るい物と濃い物に分けて使う
        let found = found.filter(|f| f.len() == LAYERS).map_or(vec![[0.6; 3]; LAYERS], <[_]>::to_vec);
        found.into_iter().enumerate().map(|(i, c)| if i % 2 == 0 { c.map(|v| v + (1.0 - v) * 0.25) } else { c.map(|v| v * 0.72) }).collect()
    } else {
        let s: Vec<(f32, Px)> = match &f.fill {
            Fill::Gradient { .. } => f.fill.stops().into_iter().map(|(t, c)| (t, unit(c))).collect(),
            o => vec![(0.0, o.first().map_or([0.5; 4], unit))],
        };
        (0..LAYERS).map(|i| between(&s, i as f32 / (LAYERS - 1) as f32)).map(|c| [c[0], c[1], c[2]]).collect()
    };
    let (size, rim, grain, seed) = ((f.size as f32).max(8.0), f.vary as f32, f.soft as f32, f.seed as i32 * 101);
    // 大きさ、広さ、濃さ
    let plan: [(f32, f32, f32); LAYERS] = [(1.1, 0.0, 0.75), (0.87, 0.06, 0.6), (0.7, 0.08, 0.85), (0.8, 0.12, 0.45), (0.5, 0.12, 0.55)];
    let level = 0.66 - f.from as f32 * 0.44;
    let (k, u) = (a.k, size / 300.0);
    map_all(px, a, |x, y, p| {
        if p[3] <= 0.0 {
            return *p;
        }
        let (gx, gy) = ((a.x as f32 + x as f32 + 0.5) * k, (a.y as f32 + y as f32 + 0.5) * k);
        let (fx, fy) = (gx / u, gy / u);
        let mut c = bare(p);
        // 大きく波打たせて、丸い塊に見えないようにする
        let (bx, by) = ((cloud(fx / 180.0, fy / 180.0, seed + 61, 2) - 0.5) * 190.0, (cloud(fx / 180.0, fy / 180.0, seed + 67, 2) - 0.5) * 190.0);
        let wobble = (cloud(fx / 26.0, fy / 26.0, seed + 7, 5) - 0.5) * 0.12;
        let wet = smooth(0.38, 0.62, cloud(fx / 120.0, fy / 120.0, seed + 11, 2));
        let mottle = cloud(fx / 40.0, fy / 40.0, seed + 3, 5);
        for (i, &(scale, less, deep)) in plan.iter().enumerate() {
            let s = size / u * scale;
            let d = cloud((fx + bx) / s, (fy + by) / s, seed + 40 + i as i32 * 17, 2) + if i % 2 == 0 { wobble } else { -wobble } - level - less;
            if d <= 0.0 {
                continue;
            }
            let edge = smooth(0.0, 0.006 + 0.10 * (1.0 - wet), d);
            let body = (edge * deep * (0.30 + 0.55 * (-d / 0.07).exp()) * (0.55 + 0.9 * mottle)).min(0.85);
            let line = (-d / 0.0045).exp() * 0.6 * rim * wet * wet;
            for q in 0..3 {
                c[q] += (colors[i][q] - c[q]) * body;
                c[q] *= 1.0 - line * (0.8 + 0.15 * q as f32);
            }
        }
        let g = (cloud(gx / 2.2, gy / 2.2, seed + 5, 2) - 0.5) * 0.3 * grain * visible(2.2, k);
        full(c.map(|v| (v + g).clamp(0.0, 1.0)), p[3])
    });
}

/// 信号の乱れ。細い横筋ごとに、色を別々の長さだけずらす。
fn glitch(f: &Finish, a: &Window, px: &mut Vec<Px>) {
    let src = px.clone();
    let (w, h, k) = (a.w, a.h, a.k);
    let seed = f.seed as i32 * 101;
    let unit = (a.full[0].min(a.full[1]) / 1000.0).max(0.2);
    let (shift, much, tint) = (f.size as f32, f.from as f32, f.vary as f32);
    let thick = (2.0 * unit).max(1.0);
    let read = |gx: f32, y: usize| &src[y * w + ((gx / k - a.x as f32) as i32).clamp(0, w as i32 - 1) as usize];
    map_all(px, a, |x, y, p| {
        if p[3] <= 0.0 {
            return *p;
        }
        let (gx, gy) = ((a.x as f32 + x as f32 + 0.5) * k, (a.y as f32 + y as f32 + 0.5) * k);
        let (nx, ny) = (gx / unit, gy / unit);
        let row = (gy / thick).floor() as i32;
        // 乱れる所は、横に長いまだらになる
        let zone = smooth(0.0, 0.14, cloud(nx / 260.0, ny / 55.0, seed + 77, 3) - 0.72 + much * 0.5);
        let mut c = bare(p);
        if zone <= 0.0 {
            return *p;
        }
        // 筋の長さは、行ごとに違う
        let long = (10.0 + hash(row, 1, seed + 90).powi(2) * 110.0) * unit;
        let part = ((gx + hash(row, 2, seed + 91) * long) / long).floor() as i32;
        let any = |i: i32| hash(row.wrapping_mul(7919).wrapping_add(part), i, seed + 92);
        if any(0) < zone * 0.85 {
            for q in 0..3 {
                let from = read(gx + (any(3 + q as i32) - 0.5) * 2.0 * shift, y);
                if from[3] > 0.5 {
                    c[q] = bare(from)[q] * 0.8 + c[q] * 0.2;
                }
                c[q] += (any(8 + q as i32) - 0.45) * 0.55 * tint;
            }
        }
        // 四角く崩れた帯
        let band = (ny / 22.0).floor() as i32;
        let cell = (5.0 + hash(band, 5, seed + 95) * 9.0) * unit;
        let (bx, by) = ((gx / cell).floor(), (gy / cell).floor());
        if hash(band, 6, seed + 96) < f.soft as f32 * 0.5 && cloud(nx / 120.0, band as f32 * 3.7, seed + 97, 2) > 0.5 && zone > 0.25 {
            let sy = (((by + 0.5) * cell / k - a.y as f32) as i32).clamp(0, h as i32 - 1) as usize;
            let from = read((bx + 0.5) * cell + shift * 0.6, sy);
            if from[3] > 0.5 {
                let light = hash(bx as i32, by as i32, seed + 3) * 0.4;
                c = bare(from).map(|v| v + (1.0 - v) * light);
            }
        }
        full(c.map(|v| v.clamp(0.0, 1.0)), p[3])
    });
}
