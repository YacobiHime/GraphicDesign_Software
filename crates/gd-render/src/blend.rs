//! 合成モードの計算。値は0〜1、sRGBのまま扱う。

use gd_core::BlendMode;

type Rgb = [f32; 3];

/// 1行を重ねる時の条件。
#[derive(Clone, Copy)]
pub(crate) struct Mix {
    pub mode: BlendMode,
    pub opacity: f32,
    pub fill: f32,
    /// Photoshopの「透明シェイプレイヤー」オンの計算
    pub ps_alpha: bool,
    /// 下のアルファを変えない（クリッピング）
    pub atop: bool,
}

/// `dst`はアルファを掛けた色、`src`は掛けていない色。
pub(crate) fn row(m: Mix, dst: &mut [[f32; 4]], src: &[[f32; 4]]) {
    use BlendMode::*;
    // 1画素ごとに分岐しないよう、モードを決めてから回す
    match m.mode {
        Normal | PassThrough => normal(m, dst, src),
        Multiply => each(m, dst, src, |b, s| b * s),
        Screen => each(m, dst, src, |b, s| b + s - b * s),
        Overlay => each(m, dst, src, |b, s| hard(s, b)),
        HardLight => each(m, dst, src, hard),
        SoftLight => each(m, dst, src, |b, s| {
            if s <= 0.5 { b - (1.0 - 2.0 * s) * b * (1.0 - b) } else { b + (2.0 * s - 1.0) * (b.sqrt() - b) }
        }),
        PinLight => each(m, dst, src, |b, s| if s <= 0.5 { b.min(2.0 * s) } else { b.max(2.0 * s - 1.0) }),
        Darken => each(m, dst, src, f32::min),
        Lighten => each(m, dst, src, f32::max),
        Exclusion => each(m, dst, src, |b, s| b + s - 2.0 * b * s),
        Subtract => each(m, dst, src, |b, s| (b - s).max(0.0)),
        Divide => each(m, dst, src, |b, s| if s <= 0.0 { if b <= 0.0 { 0.0 } else { 1.0 } } else { (b / s).min(1.0) }),
        DarkerColor => whole(m, dst, src, |b, s| if lum(s) < lum(b) { s } else { b }),
        LighterColor => whole(m, dst, src, |b, s| if lum(s) > lum(b) { s } else { b }),
        Hue => whole(m, dst, src, |b, s| set_lum(set_sat(s, sat(b)), lum(b))),
        Saturation => whole(m, dst, src, |b, s| set_lum(set_sat(b, sat(s)), lum(b))),
        Color => whole(m, dst, src, |b, s| set_lum(s, lum(b))),
        Luminosity => whole(m, dst, src, |b, s| set_lum(b, lum(s))),
        LinearDodge => filled(m, dst, src, |b, s, f| (b + f * s).min(1.0)),
        LinearBurn => filled(m, dst, src, |b, s, f| (b - f * (1.0 - s)).max(0.0)),
        LinearLight => filled(m, dst, src, |b, s, f| (b + f * (2.0 * s - 1.0)).clamp(0.0, 1.0)),
        ColorDodge => filled(m, dst, src, |b, s, f| dodge(b, f * s)),
        ColorBurn => filled(m, dst, src, |b, s, f| burn(b, f * (1.0 - s))),
        VividLight => filled(m, dst, src, |b, s, f| if s <= 0.5 { burn(b, f * (1.0 - 2.0 * s)) } else { dodge(b, f * (2.0 * s - 1.0)) }),
        HardMix => filled(m, dst, src, |b, s, f| {
            if f >= 0.999 { if b + s >= 1.0 { 1.0 } else { 0.0 } } else { ((b + f * s - f) / (1.0 - f)).clamp(0.0, 1.0) }
        }),
        Difference => filled(m, dst, src, |b, s, f| (b - f * s).abs()),
    }
}

fn hard(b: f32, s: f32) -> f32 {
    if s <= 0.5 { 2.0 * b * s } else { 1.0 - 2.0 * (1.0 - b) * (1.0 - s) }
}
fn dodge(b: f32, s: f32) -> f32 {
    if b <= 0.0 {
        0.0
    } else if s >= 1.0 {
        1.0
    } else {
        (b / (1.0 - s)).min(1.0)
    }
}
fn burn(b: f32, inv: f32) -> f32 {
    if b >= 1.0 {
        1.0
    } else if inv >= 1.0 {
        0.0
    } else {
        (1.0 - (1.0 - b) / (1.0 - inv)).max(0.0)
    }
}

fn normal(m: Mix, dst: &mut [[f32; 4]], src: &[[f32; 4]]) {
    let k = m.opacity * m.fill;
    for (d, s) in dst.iter_mut().zip(src) {
        let a = s[3] * k;
        let own = if m.atop { a * d[3] } else { a };
        for i in 0..3 {
            d[i] = d[i] * (1.0 - a) + s[i] * own;
        }
        if !m.atop {
            d[3] += a * (1.0 - d[3]);
        }
    }
}

fn straight(d: &[f32; 4]) -> Rgb {
    if d[3] <= 0.0 { [0.0; 3] } else { [(d[0] / d[3]).min(1.0), (d[1] / d[3]).min(1.0), (d[2] / d[3]).min(1.0)] }
}

fn whole(m: Mix, dst: &mut [[f32; 4]], src: &[[f32; 4]], f: impl Fn(Rgb, Rgb) -> Rgb) {
    let k = m.opacity * m.fill;
    for (d, s) in dst.iter_mut().zip(src) {
        let a = s[3] * k;
        if a <= 0.0 {
            continue;
        }
        let sc = [s[0], s[1], s[2]];
        let mixed = f(straight(d), sc);
        put(d, sc, mixed, a, a, m.atop);
    }
}
fn each(m: Mix, dst: &mut [[f32; 4]], src: &[[f32; 4]], f: impl Fn(f32, f32) -> f32) {
    whole(m, dst, src, |b, s| [f(b[0], s[0]), f(b[1], s[1]), f(b[2], s[2])]);
}

/// 「塗り」で効き目を弱める8つのモード。
fn filled(m: Mix, dst: &mut [[f32; 4]], src: &[[f32; 4]], f: impl Fn(f32, f32, f32) -> f32) {
    for (d, s) in dst.iter_mut().zip(src) {
        // sai2の計算では、画素のアルファも不透明度も、混ぜる割合ではなく効き目の強さになる
        let (amount, a) = if m.ps_alpha { (m.fill, s[3] * m.opacity) } else { (s[3] * m.opacity * m.fill, 1.0) };
        let cover = if m.ps_alpha { a * m.fill } else { amount };
        if cover <= 0.0 {
            continue;
        }
        let b = straight(d);
        let sc = [s[0], s[1], s[2]];
        put(d, sc, [f(b[0], sc[0], amount), f(b[1], sc[1], amount), f(b[2], sc[2], amount)], a, cover, m.atop);
    }
}

/// 下に色がある所は`mixed`、ない所は元の色を置く。
fn put(d: &mut [f32; 4], src: Rgb, mixed: Rgb, a: f32, cover: f32, atop: bool) {
    let ab = d[3];
    let bare = if atop { 0.0 } else { (1.0 - ab) * cover };
    for i in 0..3 {
        d[i] = d[i] * (1.0 - a) + ab * a * mixed[i] + bare * src[i];
    }
    d[3] = ab + bare;
}

fn lum(c: Rgb) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}
fn sat(c: Rgb) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}
fn set_lum(c: Rgb, l: f32) -> Rgb {
    let d = l - lum(c);
    let mut c = c.map(|v| v + d);
    let (l, lo, hi) = (lum(c), c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    if lo < 0.0 {
        c = c.map(|v| l + (v - l) * l / (l - lo));
    }
    if hi > 1.0 {
        c = c.map(|v| l + (v - l) * (1.0 - l) / (hi - l));
    }
    c
}
fn set_sat(c: Rgb, s: f32) -> Rgb {
    let (lo, hi) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    if hi > lo { c.map(|v| (v - lo) * s / (hi - lo)) } else { [0.0; 3] }
}
