//! 仕上げレイヤーの計算。下に重なった絵から、上に重ねる色を1画素ずつ作る。
//!
//! 結果は「重ねる色」と「濃さ」なので、合成モード・不透明度・マスクは、ふつうのレイヤーと同じに働く。
//! 下の絵の透明な所には何も描かない。切り抜いた絵の形は変わらない。

use std::sync::Arc;

use gd_core::{
    Curves, Fill, Finish, FinishKind,
    kurbo::{Affine, Rect},
};
use rayon::prelude::*;

use crate::{
    leaf::Tone,
    paint::{Painter, between, unit},
    process,
    scene::Area,
    soften::melt,
};

type Px = [f32; 4];

/// すぐに掛けられる状態にした仕上げ。
pub(crate) struct Ready {
    f: Finish,
    /// 画面の大きさ
    w: f32,
    h: f32,
    tone: Option<Tone>,
    /// 明るさごとの色
    steps: Vec<Px>,
    color: Px,
    /// 下の絵をぼかした物
    glow: Option<Arc<Glow>>,
}

/// 下の絵を縮めてからぼかした物。アルファを掛けた色で持つ。
pub(crate) struct Glow {
    /// 縮小の段
    level: u32,
    w: usize,
    h: usize,
    px: Vec<Px>,
    /// 絵の全体から調べた、境目の明るさや色
    pub hint: Vec<[f32; 3]>,
    /// 前の結果との違い。前の物の番地と、変わった範囲
    since: Option<(usize, [i32; 4])>,
}

pub(crate) fn luma(c: &[f32]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}
fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// 位置で決まる、0〜1のでたらめな数。
fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}
/// なめらかにつながる、でたらめな波。
fn wave(v: f32, seed: i32) -> f32 {
    let i = v.floor();
    let t = v - i;
    let t = t * t * (3.0 - 2.0 * t);
    hash(i as i32, seed) * (1.0 - t) + hash(i as i32 + 1, seed) * t
}

impl Ready {
    pub fn new(f: &Finish, w: u32, h: u32, glow: Option<Arc<Glow>>) -> Self {
        let f = f.tidy();
        let tone = match f.kind {
            FinishKind::Tint => Tone::of(&f.adjust, &Curves::default()),
            FinishKind::Curve => Tone::of(&Default::default(), &f.curves),
            _ => None,
        };
        let steps = if matches!(f.kind, FinishKind::Tint | FinishKind::Map) {
            let s: Vec<(f32, Px)> = match &f.fill {
                Fill::Gradient { .. } => f.fill.stops().into_iter().map(|(t, c)| (t, unit(c))).collect(),
                o => vec![(0.0, o.first().map_or([1.0; 4], unit))],
            };
            (0..256).map(|i| between(&s, i as f32 / 255.0)).collect()
        } else {
            vec![]
        };
        let color = f.fill.first().map_or([1.0; 4], unit);
        Ready { w: w.max(1) as f32, h: h.max(1) as f32, tone, steps, color, glow, f }
    }

    /// 前の状態`o`との違い。Noneなら同じ、中身があればその範囲だけ。
    pub fn change(&self, o: &Ready) -> Result<(), Option<[i32; 4]>> {
        if self.f != o.f || (self.w, self.h) != (o.w, o.h) {
            return Err(None);
        }
        match (&self.glow, &o.glow) {
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => Ok(()),
            (Some(a), Some(b)) if !a.hint.is_empty() && a.hint == b.hint => Ok(()),
            (Some(a), Some(b)) => Err(a.since.filter(|s| s.0 == Arc::as_ptr(b) as usize).map(|s| s.1)),
            _ => Ok(()),
        }
    }
    /// 結果を出すのに要る、周りの画素の幅。
    pub fn reach(&self) -> f32 {
        match self.f.kind {
            FinishKind::Shift if self.f.way == 1 => self.f.moves.iter().map(|m| m[0].hypot(m[1]) as f32).fold(0.0, f32::max),
            FinishKind::Shift => self.f.size as f32,
            k if k.is_plate() => process::reach(&self.f, self.w, self.h),
            _ => 0.0,
        }
    }
    /// 置き換える絵を作る物か。
    pub fn is_plate(&self) -> bool {
        self.f.kind.is_plate()
    }
    pub fn is_delicate(&self) -> bool {
        process::is_delicate(&self.f)
    }
    pub fn power(&self) -> f32 {
        self.f.power as f32
    }
    /// 範囲`a`に重なった絵から、置き換える絵を作る。画面の外と、`a.spare`の幅の縁は、元のまま残す。
    pub fn plate(&self, a: Area, under: &[Px]) -> Vec<Px> {
        let k = (1u32 << a.level) as f32;
        let end = |v: f32| (v / k).ceil() as i32;
        let (x0, y0) = (a.x.max(0), a.y.max(0));
        let (x1, y1) = ((a.x + a.w as i32).min(end(self.w)), (a.y + a.h as i32).min(end(self.h)));
        let mut out = under.to_vec();
        if x0 >= x1 || y0 >= y1 {
            return out;
        }
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let (dx, dy) = ((x0 - a.x) as usize, (y0 - a.y) as usize);
        let part = (0..h).flat_map(|y| under[(y + dy) * a.w + dx..][..w].iter().copied()).collect();
        let s = a.spare;
        let inner = [s.saturating_sub(dx).min(w), s.saturating_sub(dy).min(h), (a.w.saturating_sub(s + dx)).min(w), (a.h.saturating_sub(s + dy)).min(h)];
        let inner = [inner[0], inner[1], inner[2].max(inner[0]), inner[3].max(inner[1])];
        let made = process::process(&self.f, process::Window { x: x0, y: y0, w, h, k, full: [self.w, self.h], inner }, part, self.glow.as_deref());
        for (y, row) in made.chunks_exact(w).enumerate() {
            out[(y + dy) * a.w + dx..][..w].copy_from_slice(row);
        }
        out
    }

    /// 範囲`a`に重なった絵`under`（アルファを掛けた色）から、`row`行目に重ねる色を作る。
    pub fn row(&self, a: Area, under: &[Px], row: usize, out: &mut [Px]) {
        let k = (1u32 << a.level) as f32;
        let here = &under[row * a.w..][..a.w];
        let y = (a.y as f32 + row as f32 + 0.5) * k;
        let x = |i: usize| (a.x as f32 + i as f32 + 0.5) * k;
        let power = self.f.power as f32;
        let (w, h) = (self.w, self.h);
        let at = [self.f.at[0] as f32 * w, self.f.at[1] as f32 * h];
        let bare = |p: &Px| -> [f32; 3] { if p[3] > 0.0 { std::array::from_fn(|i| (p[i] / p[3]).min(1.0)) } else { [0.0; 3] } };
        let step = |v: f32| self.steps[(v.clamp(0.0, 1.0) * 255.0 + 0.5) as usize];
        out.fill([0.0; 4]);
        // 透明な所は計算しない
        let mut each = |f: &mut dyn FnMut(usize, &Px) -> Px| {
            for (i, (o, p)) in out.iter_mut().zip(here).enumerate() {
                if p[3] > 0.0 {
                    *o = f(i, p);
                }
            }
        };
        match self.f.kind {
            FinishKind::Tint => each(&mut |_, p| {
                let mut c = bare(p);
                if let Some(t) = &self.tone {
                    c = t.apply(c);
                }
                let t = step(luma(&c));
                [c[0] * t[0], c[1] * t[1], c[2] * t[2], power]
            }),
            FinishKind::Map => each(&mut |_, p| {
                let t = step(luma(&bare(p)));
                [t[0], t[1], t[2], t[3] * power]
            }),
            FinishKind::Lut => {
                if let Some(l) = &self.f.lut {
                    each(&mut |_, p| {
                        let [r, g, b] = l.apply(bare(p));
                        [r, g, b, power]
                    })
                }
            }
            FinishKind::Wash => {
                let to = Affine::translate((a.x as f64 * k as f64, (a.y as f64 + row as f64) * k as f64)) * Affine::scale(k as f64);
                let fill = if let Fill::Pattern { b, .. } = self.f.fill { Fill::Solid(b) } else { self.f.fill };
                let paint = Painter::new(&fill, Rect::new(0.0, 0.0, w as f64, h as f64), to, None);
                each(&mut |i, _| {
                    let c = paint.at(i, 0);
                    [c[0], c[1], c[2], c[3] * power]
                });
            }
            FinishKind::Bloom => {
                let Some(g) = &self.glow else { return };
                each(&mut |i, _| {
                    let c = g.at(x(i), y);
                    let m = c[0].max(c[1]).max(c[2]);
                    if m <= 0.0 { [0.0; 4] } else { [c[0] / m, c[1] / m, c[2] / m, (m * 1.5).min(1.0) * power] }
                });
            }
            FinishKind::Soft => {
                let Some(g) = &self.glow else { return };
                each(&mut |i, _| {
                    let c = bare(&g.at(x(i), y));
                    [c[0], c[1], c[2], power]
                });
            }
            FinishKind::Trace => {
                let Some(g) = &self.glow else { return };
                let (dark, vivid) = (1.0 - self.f.from as f32, 1.0 + self.f.vary as f32 * 2.0);
                each(&mut |i, _| {
                    let p = g.at(x(i), y);
                    let c = bare(&p).map(|v| v * dark);
                    let l = luma(&c);
                    let c = c.map(|v| (l + (v - l) * vivid).clamp(0.0, 1.0));
                    [c[0], c[1], c[2], (p[3] * 2.0).min(1.0) * power]
                });
            }
            FinishKind::Levels => {
                let (low, high, mid) = (self.f.from as f32, self.f.vary as f32, 1.0 / self.f.size as f32);
                each(&mut |_, p| {
                    let c = bare(p).map(|v| ((v - low) / (high - low).max(0.004)).clamp(0.0, 1.0).powf(mid));
                    [c[0], c[1], c[2], power]
                });
            }
            FinishKind::Curve => each(&mut |_, p| {
                let c = bare(p);
                let c = self.tone.as_ref().map_or(c, |t| t.apply(c));
                [c[0], c[1], c[2], power]
            }),
            FinishKind::Mono => {
                let m = self.f.mix.map(|v| v as f32);
                each(&mut |_, p| {
                    let c = bare(p);
                    let v = (c[0] * m[0] + c[1] * m[1] + c[2] * m[2]).clamp(0.0, 1.0);
                    [v, v, v, power]
                });
            }
            FinishKind::Invert => each(&mut |_, p| {
                let c = bare(p);
                let c = if self.f.way == 0 { c.map(|v| 1.0 - v) } else { process::relight(c, luma(&c), 1.0 - luma(&c)) };
                [c[0], c[1], c[2], power]
            }),
            FinishKind::Shift => {
                let (s, c) = (self.f.angle.to_radians().sin() as f32, self.f.angle.to_radians().cos() as f32);
                let (size, radial) = (self.f.size as f32, self.f.vary as f32);
                let far = (w / 2.0).hypot(h / 2.0);
                // 画面の外と、用意した範囲の外は読まない
                let lim = |lo: i32, n: usize, end: f32| {
                    // 範囲が丸ごと画面の外にあることもある
                    let fit = |v: f32| (v - lo as f32).clamp(0.0, n as f32 - 1.0);
                    (fit(0.0), fit((end / k).ceil() - 1.0))
                };
                let (lx, ly) = (lim(a.x, a.w, w), lim(a.y, a.h, h));
                let read = |fx: f32, fy: f32, ch: usize, own: f32| {
                    let (fx, fy) = (fx.clamp(lx.0.min(lx.1), lx.1.max(lx.0)), fy.clamp(ly.0.min(ly.1), ly.1.max(ly.0)));
                    let (x0, y0) = (fx as usize, fy as usize);
                    let (x1, y1) = ((x0 + 1).min(a.w - 1), (y0 + 1).min(a.h - 1));
                    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
                    let get = |ch: usize| {
                        let v = |x: usize, y: usize| under[y * a.w + x][ch];
                        (v(x0, y0) * (1.0 - tx) + v(x1, y0) * tx) * (1.0 - ty) + (v(x0, y1) * (1.0 - tx) + v(x1, y1) * tx) * ty
                    };
                    let al = get(3);
                    if al > 0.003 { (get(ch) / al).min(1.0) } else { own }
                };
                each(&mut |i, p| {
                    let even = [size * c, size * s];
                    let out = [(x(i) - w / 2.0) / far * size, (y - h / 2.0) / far * size];
                    let d = [even[0] + (out[0] - even[0]) * radial, even[1] + (out[1] - even[1]) * radial].map(|v| v / k);
                    let own = bare(p);
                    let (fx, fy) = (i as f32, row as f32);
                    if self.f.way == 1 {
                        let c: [f32; 3] = std::array::from_fn(|j| {
                            let [mx, my] = self.f.moves[j].map(|v| v as f32 / k);
                            if (mx, my) == (0.0, 0.0) { own[j] } else { read(fx - mx, fy - my, j, own[j]) }
                        });
                        return [c[0], c[1], c[2], power];
                    }
                    [read(fx - d[0], fy - d[1], 0, own[0]), own[1], read(fx + d[0], fy + d[1], 2, own[2]), power]
                });
            }
            FinishKind::Grain => {
                let s = (self.f.size as f32).max(0.5);
                // 縮めて見ると、粒は平均されて薄くなる
                let gain = (s / k).min(1.0);
                each(&mut |i, _| {
                    let (u, v) = (x(i) / s, y / s);
                    let (u0, v0) = (u.floor(), v.floor());
                    let n = if s <= 1.0 {
                        hash(u0 as i32, v0 as i32)
                    } else {
                        let (tx, ty) = (u - u0, v - v0);
                        let g = |dx: i32, dy: i32| hash(u0 as i32 + dx, v0 as i32 + dy);
                        let m = (g(0, 0) * (1.0 - tx) + g(1, 0) * tx) * (1.0 - ty) + (g(0, 1) * (1.0 - tx) + g(1, 1) * tx) * ty;
                        ((m - 0.5) * 1.4 + 0.5).clamp(0.0, 1.0)
                    };
                    let v = 0.5 + (n - 0.5) * gain;
                    [v, v, v, power]
                });
            }
            FinishKind::Edge => {
                let (from, soft) = (self.f.size as f32, (self.f.from as f32).max(0.01));
                let c = self.color;
                each(&mut |i, _| {
                    let q = ((x(i) - at[0]) / (w / 2.0)).hypot((y - at[1]) / (h / 2.0));
                    [c[0], c[1], c[2], c[3] * smooth(from, from + soft, q) * power]
                });
            }
            FinishKind::Rays => {
                let turn = self.f.angle.to_radians() as f32;
                let half = (self.f.from as f32 * std::f32::consts::FRAC_PI_2).max(0.01);
                let long = w.hypot(h) * (self.f.size as f32).max(0.01) * 0.7;
                let (vary, c) = (self.f.vary as f32, self.color);
                each(&mut |i, _| {
                    let (dx, dy) = (x(i) - at[0], y - at[1]);
                    // 真下を0とした、左回りの角度
                    let mut t = (-dx).atan2(dy) - turn;
                    t -= (t / std::f32::consts::TAU).round() * std::f32::consts::TAU;
                    let side = 1.0 - (t / half).powi(2);
                    if side <= 0.0 {
                        return [0.0; 4];
                    }
                    let beam = wave(t * 7.0, 1) * 0.5 + wave(t * 17.0, 2) * 0.35 + wave(t * 41.0, 3) * 0.15;
                    let beam = 1.0 - vary + vary * smooth(0.25, 0.8, beam) * 1.3;
                    let v = side.powf(1.5) * beam * (-dx.hypot(dy) / long).exp() * 1.7;
                    [c[0], c[1], c[2], c[3] * (v * power).min(1.0)]
                });
            }
            FinishKind::Flare => {
                let s = w.min(h) * (self.f.size as f32).max(0.01);
                let c = self.color;
                let axis = [w / 2.0 - at[0], h / 2.0 - at[1]];
                each(&mut |i, _| {
                    let (dx, dy) = (x(i) - at[0], y - at[1]);
                    let r = dx.hypot(dy) / s;
                    let mut sum = [0f32; 3];
                    let mut add = |c: [f32; 3], v: f32| (0..3).for_each(|j| sum[j] += c[j] * v);
                    // 真ん中の光と、周りのもや
                    add([1.0; 3], (-r * r * 90.0).exp());
                    add([c[0], c[1], c[2]], 0.55 * (-r * 4.5).exp());
                    // 横に伸びる筋と、斜めの筋
                    add([c[0], c[1], c[2]], 0.55 * (-(dy / s).abs() * 90.0).exp() * (-(dx / s).abs() * 1.6).exp());
                    let (u, v) = ((dx + dy) / s * 0.7071, (dx - dy) / s * 0.7071);
                    add([c[0], c[1], c[2]], 0.3 * ((-u.abs() * 110.0).exp() * (-v.abs() * 6.0).exp() + (-v.abs() * 110.0).exp() * (-u.abs() * 6.0).exp()));
                    // にじの輪
                    let ring = |at: f32| (-((r - at) * 34.0).powi(2)).exp() * 0.16;
                    add([1.0, 0.25, 0.2], ring(0.56));
                    add([0.3, 1.0, 0.4], ring(0.53));
                    add([0.3, 0.45, 1.0], ring(0.50));
                    // 画面の真ん中を通って、反対側へ並ぶ玉
                    for (t, size, v, tint) in GHOSTS {
                        let d = (dx - axis[0] * t).hypot(dy - axis[1] * t) / s;
                        if d < size {
                            let rim = 0.55 + 0.45 * smooth(size * 0.6, size, d);
                            add(tint, v * 1.7 * rim * smooth(0.0, 0.12, 1.0 - d / size));
                        }
                    }
                    let m = sum[0].max(sum[1]).max(sum[2]);
                    if m <= 0.0 { [0.0; 4] } else { [sum[0] / m, sum[1] / m, sum[2] / m, (m * power).min(1.0)] }
                });
            }
            // 置き換える絵を作る物は、`plate`で計算する
            _ => {}
        }
    }
}

/// レンズの中で跳ね返った光。`(光から中心への何倍の所か, 大きさ, 濃さ, 色)`
const GHOSTS: [(f32, f32, f32, [f32; 3]); 7] = [
    (0.45, 0.05, 0.22, [1.0, 0.8, 0.5]),
    (0.72, 0.09, 0.12, [0.6, 1.0, 0.7]),
    (1.18, 0.04, 0.24, [0.6, 0.8, 1.0]),
    (1.42, 0.13, 0.10, [1.0, 0.6, 0.5]),
    (1.66, 0.07, 0.16, [0.7, 0.7, 1.0]),
    (1.95, 0.22, 0.09, [0.6, 0.9, 1.0]),
    (2.30, 0.10, 0.12, [1.0, 0.8, 0.6]),
];

/// `Glow`を作るための値と、作り直しを減らすための控え。
#[derive(Clone)]
pub(crate) struct Source {
    pub level: u32,
    pub w: usize,
    pub h: usize,
    /// 縮めた下の絵。アルファを掛けた色
    pub px: Arc<Vec<Px>>,
}

impl Source {
    /// ぼかしの強さに合わせた、縮小の段。細かい所は残らないので、縮めてから計算する。
    pub fn level_for(f: &Finish, w: u32, h: u32) -> u32 {
        if process::wants_hint(f) {
            return (w.max(h) / 1024).max(1).ilog2();
        }
        // 線になじませる色は、近くの塗りを混ぜすぎないよう細かく取る
        let sigma = f.tidy().size / 2.0;
        (sigma / 3.0).max(1e-3).log2().floor().clamp(1.0, 8.0) as u32
    }
    /// 光を取り出して、ぼかす。`since`は、前の結果と、下の絵の変わった範囲。
    pub fn glow(&self, f: &Finish, since: Option<(&Arc<Glow>, [i32; 4])>) -> Glow {
        let f = f.tidy();
        let mut px: Vec<Px> = self.px.to_vec();
        // 一番外の画素には、画面の外の色が少し混ざっている。ぼかすと枠のように見えるので、内側の色に置き換える
        let (w, h) = (self.w, self.h);
        if w > 4 && h > 4 {
            px.copy_within(w..2 * w, 0);
            px.copy_within((h - 2) * w..(h - 1) * w, (h - 1) * w);
            px.chunks_exact_mut(w).for_each(|r| (r[0], r[w - 1]) = (r[1], r[w - 2]));
        }
        if f.kind == FinishKind::Bloom {
            let (from, c) = (f.from as f32, f.fill.first().map_or([1.0; 4], unit));
            px.par_iter_mut().for_each(|p| {
                let v = if p[3] > 0.0 { luma(&p[..3]) / p[3] } else { 0.0 };
                let k = smooth(from * 0.92, from * 0.92 + 0.22, v);
                *p = [p[0] * c[0] * k, p[1] * c[1] * k, p[2] * c[2] * k, p[3]];
            });
        }
        if process::wants_hint(&f) {
            return Glow { level: self.level, w, h, hint: process::hint(&f, &px), px: vec![], since: None };
        }
        let unit = (1u32 << self.level) as f64;
        let sigma = f.size / 2.0 / unit;
        melt(&mut px, self.w, self.h, sigma);
        let pad = ((sigma * 3.0 + 2.0) * unit).ceil() as i32;
        let since = since.map(|(g, [a, b, c, d])| (Arc::as_ptr(g) as usize, [a - pad, b - pad, c + pad, d + pad]));
        Glow { level: self.level, w: self.w, h: self.h, px, hint: vec![], since }
    }
}

impl Glow {
    /// 画面の位置の色。外側は、端の色が続いているとみなす。
    pub fn at(&self, x: f32, y: f32) -> Px {
        let k = (1u32 << self.level) as f32;
        let fit = |v: f32, n: usize| (v / k - 0.5).clamp(0.0, n as f32 - 1.0);
        let (fx, fy) = (fit(x, self.w), fit(y, self.h));
        let (x0, y0) = (fx as usize, fy as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let g = |x: usize, y: usize| &self.px[y * self.w + x];
        let (a, b, c, d) = (g(x0, y0), g(x1, y0), g(x0, y1), g(x1, y1));
        std::array::from_fn(|i| (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (c[i] * (1.0 - tx) + d[i] * tx) * ty)
    }
}
