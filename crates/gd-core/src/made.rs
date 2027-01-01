//! 数字と番号から、その場で作る形。しぶき、筆の帯、だんだん消える網点。
//!
//! 点の並びではなく作り方を残すので、後から何度でも作り直せて、作品も重くならない。

use kurbo::{Affine, BezPath, Circle, Point, Shape as _, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MadeKind {
    /// しぶき
    Splash,
    /// 筆の帯
    Band,
    /// だんだん消える網点
    Fade,
}

impl MadeKind {
    pub const ALL: [MadeKind; 3] = [MadeKind::Splash, MadeKind::Band, MadeKind::Fade];
    pub fn name(self) -> &'static str {
        match self {
            MadeKind::Splash => "しぶき",
            MadeKind::Band => "筆の帯",
            MadeKind::Fade => "消えていく網点",
        }
    }
    /// 0〜1で決める、つまみの名前。
    pub fn knobs(self) -> [&'static str; 4] {
        match self {
            MadeKind::Splash => ["飛び散り", "筋の長さ", "垂れ", "しずく"],
            MadeKind::Band => ["かすれ", "端の荒れ", "曲がり", "ずれ"],
            MadeKind::Fade => ["点の濃さ", "消え始め", "消え方", ""],
        }
    }
    /// 形の選び方。なければ空。
    pub fn forms(self) -> &'static [&'static str] {
        match self {
            MadeKind::Fade => &["丸", "ひし形", "線"],
            _ => &[],
        }
    }
    /// 向きの選び方。なければ空。
    pub fn ways(self) -> &'static [&'static str] {
        match self {
            MadeKind::Fade => &["上へ", "右へ", "隅から", "外へ"],
            _ => &[],
        }
    }
}

/// 作り方。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Made {
    pub kind: MadeKind,
    /// 同じ番号なら、いつも同じ形になる
    pub seed: u32,
    /// 帯の本数
    #[serde(default)]
    pub count: u32,
    /// 網点の間隔
    #[serde(default)]
    pub pitch: f64,
    pub knobs: [f64; 4],
    #[serde(default)]
    pub form: u8,
    #[serde(default)]
    pub way: u8,
}

/// 番号から作る、でたらめな数の列。
#[derive(Clone)]
pub(crate) struct Dice(u64);
impl Dice {
    pub fn new(seed: u32) -> Dice {
        Dice((seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x51_7C_C1_B7_27_22_0A_95)
    }
    /// 0〜1
    pub fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.roll()
    }
    pub fn pick(&mut self, n: usize) -> usize {
        ((self.roll() * n as f64) as usize).min(n.saturating_sub(1))
    }
}

/// 位置で決まる、0〜1のなめらかなむら。
pub(crate) fn mottle(x: f64, y: f64, seed: u32) -> f64 {
    let at = |i: f64, j: f64| {
        let mut h = (i as i64 as u32).wrapping_mul(0x9E37_79B1) ^ (j as i64 as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
        h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
        (h ^ (h >> 15)) as f64 / u32::MAX as f64
    };
    let (i, j) = (x.floor(), y.floor());
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let (u, v) = (s(x - i), s(y - j));
    let row = |j: f64| at(i, j) * (1.0 - u) + at(i + 1.0, j) * u;
    row(j) * (1.0 - v) + row(j + 1.0) * v
}

/// 点を通る、なめらかに閉じた線。
fn smooth(points: &[Point]) -> BezPath {
    let n = points.len();
    let mut p = BezPath::new();
    if n < 3 {
        return p;
    }
    p.move_to(points[0]);
    for i in 0..n {
        let (a, b, c, d) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n], points[(i + 2) % n]);
        p.curve_to(b + (c - a) / 6.0, c - (d - b) / 6.0, c);
    }
    p.close_path();
    p
}

/// 回る向きをそろえて足す。重なった所が穴にならない。
fn add(to: &mut BezPath, p: BezPath) {
    let p = if p.area() < 0.0 { p.reverse_subpaths() } else { p };
    to.extend(p.elements().iter().copied());
}

impl Made {
    pub fn new(kind: MadeKind) -> Made {
        let knobs = match kind {
            MadeKind::Splash => [0.5, 0.5, 0.0, 0.5],
            MadeKind::Band => [0.45, 0.5, 0.15, 0.4],
            MadeKind::Fade => [0.9, 0.1, 0.5, 0.0],
        };
        Made { kind, seed: 1, count: 1, pitch: 24.0, knobs, form: 0, way: 0 }
    }
    pub(crate) fn scale(&mut self, k: f64) {
        self.pitch *= k;
    }
    /// 幅`w`、高さ`h`の箱に作った形。
    pub fn path(&self, w: f64, h: f64) -> BezPath {
        if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
            return BezPath::new();
        }
        let p = match self.kind {
            MadeKind::Fade => return self.fade(w, h),
            MadeKind::Splash => self.splash(),
            MadeKind::Band => self.band(w / h),
        };
        let b = p.bounding_box();
        if b.width() <= 0.0 || b.height() <= 0.0 {
            return BezPath::new();
        }
        Affine::scale_non_uniform(w / b.width(), h / b.height()) * Affine::translate(-b.origin().to_vec2()) * p
    }
    fn knob(&self, i: usize) -> f64 {
        let v = self.knobs[i];
        if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 }
    }

    /// 絵の具が当たって飛んだ形。真ん中のかたまりから筋が伸び、先に玉ができ、離れたしずくが続く。
    fn splash(&self) -> BezPath {
        let mut d = Dice::new(self.seed);
        let (wild, long, drip, drops) = (self.knob(0), self.knob(1), self.knob(2), self.knob(3));
        let mut out = BezPath::new();
        // 真ん中。大きなゆがみと、細かな出入り
        let turn = d.range(0.0, 100.0);
        let squash = d.range(0.78, 1.0);
        let edge = |a: f64| {
            let (s, c) = a.sin_cos();
            let big = mottle(turn + c * 1.1, s * 1.1, self.seed) - 0.5;
            let small = mottle(turn + c * 4.0, 40.0 + s * 4.0, self.seed) - 0.5;
            1.0 + big * 0.7 + small * (0.16 + wild * 0.3)
        };
        let lean = d.range(0.0, std::f64::consts::PI);
        let put = |a: f64, r: f64| {
            let (s, c) = a.sin_cos();
            Affine::rotate(lean) * Point::new(c * r, s * r * squash)
        };
        let n = 44;
        add(&mut out, smooth(&(0..n).map(|i| i as f64 / n as f64 * std::f64::consts::TAU).map(|a| put(a, edge(a))).collect::<Vec<_>>()));
        // 筋。太さも長さもばらばらで、向きには偏りがある
        let arms = (4.0 + wild * 22.0) as usize;
        let side = d.range(0.0, std::f64::consts::TAU);
        for i in 0..arms {
            let mut a = (i as f64 + d.range(-0.42, 0.42)) / arms as f64 * std::f64::consts::TAU;
            a += (side - a).sin() * 0.3;
            let pull = 0.55 + 0.45 * (a - side).cos().max(0.0);
            let far = (0.18 + long * 1.7 * d.roll().powf(1.7)) * pull + 0.08;
            let thick = d.range(0.05, 0.17) * (1.0 - 0.35 * (far / 2.0).min(1.0));
            let bend = d.range(-0.10, 0.10) * far;
            let r = edge(a);
            add(&mut out, arm(put(a, r * 0.80), put(a, r + far), thick * 2.6, thick * d.range(0.24, 0.5), thick * d.range(0.6, 1.1), bend));
            // 筋の先から、ちぎれたしずく
            if d.roll() < 0.25 + drops * 0.6 {
                let mut at = r + far + thick * 1.6;
                let mut size = thick * d.range(0.5, 0.9);
                for _ in 0..1 + d.pick(3) {
                    at += size * d.range(1.6, 4.0);
                    add(&mut out, bead(put(a + d.range(-0.05, 0.05), at), a + lean, size, d.range(1.0, 1.9)));
                    size *= d.range(0.45, 0.8);
                }
            }
        }
        // 遠くへ飛んだ、細かなしずく。近いほど多い
        for _ in 0..(drops * 46.0) as usize {
            let a = side + (d.roll() - 0.5) * std::f64::consts::TAU * if d.roll() < 0.6 { 0.55 } else { 1.0 };
            let r = 1.25 + d.roll().powf(1.8) * (0.9 + long * 1.5);
            let size = 0.016 + 0.075 * d.roll().powi(3);
            add(&mut out, bead(put(a, r), a + lean, size, d.range(1.0, 2.2)));
        }
        // 下へ垂れた筋
        for i in 0..(drip * 7.0).round() as usize {
            let x = -0.72 + 1.44 * (i as f64 + d.range(0.15, 0.85)) / (drip * 7.0).round();
            let thick = d.range(0.045, 0.11);
            let len = d.range(0.5, 1.0 + drip * 1.8);
            let top = Point::new(x, 0.25);
            add(&mut out, arm(top, Point::new(x, 0.9 + len), thick * 2.4, thick * 0.72, thick, 0.0));
        }
        out
    }

    /// かすれた太い筆の跡。毛の1本ずつを、墨の続く間だけ引く。
    fn band(&self, ratio: f64) -> BezPath {
        let mut out = BezPath::new();
        let (dry, rough, bend, apart) = (self.knob(0), self.knob(1), self.knob(2), self.knob(3));
        let n = self.count.clamp(1, 12);
        let mut d = Dice::new(self.seed);
        let long = ratio.clamp(0.5, 40.0) * 1.0;
        for s in 0..n {
            let seed = self.seed.wrapping_mul(131).wrapping_add(s);
            let high = 1.0 / n as f64;
            let mid = (s as f64 + 0.5) * high + d.range(-0.12, 0.12) * high;
            let half = high * 0.5 * d.range(0.82, 1.12);
            // 帯ごとに、左右へずらす
            let (x0, x1) = (d.range(0.0, 0.34) * apart * long, long * (1.0 - d.range(0.0, 0.34) * apart));
            let bow = bend * high * d.range(0.5, 1.2);
            let hairs = 54;
            let steps = ((x1 - x0) / (0.055 * high)).clamp(40.0, 150.0) as usize;
            for i in 0..hairs {
                let v = (i as f64 + 0.5) / hairs as f64 * 2.0 - 1.0;
                let edge = v.abs().powf(3.0);
                let ragged = |k: u32| (mottle(v * 3.5 + 20.0, 0.0, seed + k) * 0.7 + mottle(v * 15.0 + 50.0, 3.0, seed + k) * 0.3) * rough * high * 1.5;
                let (a, b) = (x0 + ragged(1) * 0.45 + edge * 0.10 * high, x1 - ragged(2) * 1.5 - edge * 0.16 * high);
                if b <= a {
                    continue;
                }
                let thick = half / hairs as f64 * 1.35;
                let here = |x: f64| {
                    let t = (x - x0) / (x1 - x0);
                    let y = mid + v * half + (t * std::f64::consts::PI).sin() * bow - bow * 0.5;
                    Point::new(x, y + (mottle(x / high * 1.3, v * 2.0, seed + 9) - 0.5) * 0.035 * high)
                };
                // 墨の量。進むほど減り、端の毛ほど早くなくなる
                let ink = |x: f64| {
                    let t = (x - x0) / (x1 - x0);
                    let streak = mottle(x / high * 0.55, v * 26.0 + 300.0, seed + 5);
                    let patch = mottle(x / high * 1.7, v * 4.0 + 80.0, seed + 6);
                    streak * 0.72 + patch * 0.28 - dry * (0.16 + 0.62 * t.powf(1.3) + 0.22 * edge)
                };
                let mut run: Vec<Point> = vec![];
                let mut close = |run: &mut Vec<Point>| {
                    if run.len() > 1 {
                        add(&mut out, hair(run, thick));
                    }
                    run.clear();
                };
                for k in 0..=steps {
                    let x = a + (b - a) * k as f64 / steps as f64;
                    if ink(x) > 0.06 { run.push(here(x)) } else { close(&mut run) }
                }
                close(&mut run);
            }
            // 毛からこぼれた、細かな点
            for _ in 0..(dry * 26.0) as usize {
                let x = d.range(x0 + (x1 - x0) * 0.35, x1 + 0.12 * high);
                let y = mid + d.range(-1.12, 1.12) * half;
                add(&mut out, bead(Point::new(x, y), 0.0, high * d.range(0.004, 0.014), d.range(1.0, 4.0)));
            }
        }
        out
    }

    /// 点の大きさが少しずつ変わり、端で消える網点。
    fn fade(&self, w: f64, h: f64) -> BezPath {
        let mut out = BezPath::new();
        // 多すぎる点は作らない
        const MOST: f64 = 16000.0;
        let pitch = self.pitch.max(2.0).max((w * h / MOST * 2.0).sqrt());
        let (dark, from, ease) = (self.knob(0), self.knob(1) * 0.9, self.knob(2));
        let big = match self.form {
            2 => pitch * (0.06 + 0.46 * dark),
            _ => pitch * (0.10 + 0.44 * dark),
        };
        let far = |x: f64, y: f64| match self.way {
            0 => 1.0 - y / h,
            1 => x / w,
            2 => (x / w + 1.0 - y / h) / 2.0 * 1.25,
            _ => ((x / w - 0.5) * 2.0).hypot((y / h - 0.5) * 2.0),
        };
        let size = |t: f64| {
            let t = ((t - from) / (1.0 - from)).clamp(0.0, 1.0);
            big * (1.0 - t.powf(0.6 + ease * 1.6))
        };
        let least = pitch * 0.035;
        if self.form == 2 {
            // 線は、向きに合わせて太さが変わる細長い形にする
            let flat = self.way == 0;
            let (along, across) = if flat { (w, h) } else { (h, w) };
            let n = (across / pitch).ceil() as usize;
            for i in 0..n {
                let v = (i as f64 + 0.5) * pitch;
                let spot = |u: f64| if flat { (u, h - v) } else { (v, u) };
                let steps = if self.way < 2 { 1 } else { 40 };
                let at = |k: usize| along * k as f64 / steps as f64;
                let r: Vec<f64> = (0..=steps).map(|k| spot(at(k))).map(|(x, y)| size(far(x, y))).collect();
                for k in 0..steps {
                    if r[k].max(r[k + 1]) < least || v > across {
                        continue;
                    }
                    let q = |u: f64, d: f64| if flat { (u, h - v + d) } else { (v + d, u) };
                    add(&mut out, ring(&[q(at(k), -r[k]), q(at(k + 1), -r[k + 1]), q(at(k + 1), r[k + 1]), q(at(k), r[k])]));
                }
            }
            return out;
        }
        // 45度に並べる
        let step = pitch * std::f64::consts::SQRT_2 / 2.0;
        let (nx, ny) = ((w / step).ceil() as i64, (h / step).ceil() as i64);
        for j in 0..=ny {
            for i in 0..=nx {
                if (i + j) % 2 != 0 {
                    continue;
                }
                let (x, y) = (i as f64 * step, h - j as f64 * step);
                let r = size(far(x.min(w), y.max(0.0))) * 1.36;
                if r < least {
                    continue;
                }
                let reach = r * 1.2;
                if x < reach || y < reach || x > w - reach || y > h - reach {
                    // 端の点は、箱の線で切りそろえる
                    let n = if self.form == 1 { 4 } else { 40 };
                    let k = if self.form == 1 { reach } else { r };
                    let all = (0..n).map(|i| (i as f64 / n as f64 * std::f64::consts::TAU).sin_cos()).map(|(s, c)| Point::new(x + c * k, y + s * k));
                    let cut = trimmed(all.collect(), w, h);
                    if cut.len() > 2 {
                        add(&mut out, ring(&cut.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>()));
                    }
                    continue;
                }
                add(
                    &mut out,
                    if self.form == 1 { ring(&[(x, y - r * 1.2), (x + r * 1.2, y), (x, y + r * 1.2), (x - r * 1.2, y)]) } else { Circle::new((x, y), r).to_path(r * 0.01) },
                );
            }
        }
        out
    }
}

fn ring(points: &[(f64, f64)]) -> BezPath {
    let mut p = BezPath::new();
    points.iter().enumerate().for_each(|(i, &q)| if i == 0 { p.move_to(q) } else { p.line_to(q) });
    p.close_path();
    p
}

/// 多角形を、箱の中だけにする。
fn trimmed(mut p: Vec<Point>, w: f64, h: f64) -> Vec<Point> {
    let sides: [&dyn Fn(Point) -> f64; 4] = [&|p| p.x, &|p| p.y, &|p| w - p.x, &|p| h - p.y];
    for d in sides {
        let n = p.len();
        p = (0..n)
            .flat_map(|i| {
                let (a, b) = (p[i], p[(i + 1) % n]);
                let (da, db) = (d(a), d(b));
                let cross = (da * db < 0.0).then(|| a.lerp(b, da / (da - db)));
                (da >= 0.0).then_some(a).into_iter().chain(cross)
            })
            .collect();
    }
    p
}

/// 毛1本の跡。両端は細くとがる。
fn hair(run: &[Point], thick: f64) -> BezPath {
    let n = run.len();
    let wide = |i: usize| {
        let end = i.min(n - 1 - i) as f64;
        thick * (0.15 + 0.85 * (end / 2.5).min(1.0))
    };
    let mut p = BezPath::new();
    (0..n).for_each(|i| {
        let q = run[i] - Vec2::new(0.0, wide(i));
        if i == 0 { p.move_to(q) } else { p.line_to(q) }
    });
    (0..n).rev().for_each(|i| p.line_to(run[i] + Vec2::new(0.0, wide(i))));
    p.close_path();
    p
}

/// 根元が広く、途中で細くなり、先が丸い筋。
fn arm(a: Point, b: Point, root: f64, neck: f64, tip: f64, bend: f64) -> BezPath {
    let v = b - a;
    let len = v.hypot().max(1e-9);
    let (u, n) = (v / len, Vec2::new(-v.y, v.x) / len);
    let at = |t: f64, s: f64| a + u * (len * t) + n * (s + bend * (t * std::f64::consts::PI * 0.5).sin());
    let t1 = 1.0 - (tip * 1.9 / len).min(0.5);
    let mut p = BezPath::new();
    p.move_to(at(0.0, root));
    p.curve_to(at(0.24, root * 0.5), at(0.34, neck), at(0.5f64.min(t1), neck));
    p.curve_to(at(t1, neck), at(t1, tip), at(1.0, tip));
    let k = 0.5523;
    let end = |t: f64, s: f64| at(1.0, s) + u * (tip * t);
    p.curve_to(end(k, tip), end(1.0, tip * k), end(1.0, 0.0));
    p.curve_to(end(1.0, -tip * k), end(k, -tip), at(1.0, -tip));
    p.curve_to(at(t1, -tip), at(t1, -neck), at(0.5f64.min(t1), -neck));
    p.curve_to(at(0.34, -neck), at(0.24, -root * 0.5), at(0.0, -root));
    p.close_path();
    p
}

/// 向き`a`に少し伸びたしずく。
fn bead(at: Point, a: f64, r: f64, long: f64) -> BezPath {
    Affine::translate(at.to_vec2()) * Affine::rotate(a) * Affine::scale_non_uniform(long, 1.0) * Circle::new(Point::ZERO, r).to_path(r * 0.01)
}

/// 点線。長さは、線の太さを1とした割合で持つので、太さを変えても見え方が変わらない。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dash {
    /// 0にすると、丸い点が並ぶ
    pub len: f64,
    pub gap: f64,
    /// 切れ目の端を丸くする
    #[serde(default)]
    pub round: bool,
}

impl Dash {
    pub const DOTS: Dash = Dash { len: 0.0, gap: 2.2, round: true };
    pub const SHORT: Dash = Dash { len: 2.5, gap: 1.8, round: false };
    pub const LONG: Dash = Dash { len: 6.0, gap: 2.5, round: false };

    /// 太さ`w`の点線の形。始まりと終わりがきれいにつながるよう、間隔を少しだけ変える。
    pub(crate) fn outline(&self, path: &BezPath, w: f64) -> BezPath {
        use kurbo::{Cap, Join, ParamCurveArclen as _, Stroke, StrokeOpts};
        let cap = if self.round { Cap::Round } else { Cap::Butt };
        let more = if self.round { 1.0 } else { 0.0 };
        let (len, gap) = (self.len.clamp(0.0, 100.0) * w, (self.gap.clamp(0.1, 100.0) + more) * w);
        let mut out = BezPath::new();
        for one in subpaths(path) {
            let all: f64 = one.segments().map(|s| s.arclen(0.01)).sum();
            let closed = matches!(one.elements().last(), Some(kurbo::PathEl::ClosePath));
            if all <= 0.0 {
                continue;
            }
            // 開いた線は、点で始まり点で終わる
            // 長さのない点は、線として残るだけの長さを持たせる
            let len = len.max(w * 0.001);
            let room = if closed { all } else { (all - len * 1.01).max(0.0) };
            let n = (room / (len + gap)).round().clamp(1.0, 20000.0);
            let k = room / n / (len + gap);
            let (on, off) = if closed { (len * k, gap * k) } else { (len, (room / n - len).max(0.01)) };
            let style = Stroke::new(w).with_join(Join::Round).with_caps(cap).with_dashes(0.0, [on, off]);
            out.extend(kurbo::stroke(one.iter(), &style, &StrokeOpts::default(), 0.02).elements().iter().copied());
        }
        out
    }
}

fn subpaths(p: &BezPath) -> Vec<BezPath> {
    let mut out: Vec<BezPath> = vec![];
    for e in p.elements() {
        if matches!(e, kurbo::PathEl::MoveTo(_)) || out.is_empty() {
            out.push(BezPath::new());
        }
        out.last_mut().expect("必ず1つはある").push(*e);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_fill_their_box_and_repeat() {
        for kind in MadeKind::ALL {
            for seed in 0..12 {
                let m = Made { seed, count: 3, ..Made::new(kind) };
                let p = m.path(600.0, 300.0);
                assert_eq!(p.elements().len(), m.path(600.0, 300.0).elements().len());
                let b = p.bounding_box();
                assert!(p.elements().len() > 40 && p.elements().iter().all(|e| e.end_point().is_none_or(|q| q.is_finite())), "{kind:?} {seed}");
                let slack = 0.01;
                assert!(b.x0 >= -slack && b.y0 >= -slack && b.x1 <= 600.0 + slack && b.y1 <= 300.0 + slack, "{kind:?} {b:?}");
                assert!(b.width() > 400.0 && b.height() > 200.0);
            }
            // 極端な値でも止まらない
            for v in [0.0, 1.0, f64::NAN, -3.0, 9.0] {
                let m = Made { knobs: [v; 4], count: 99, pitch: v, form: 2, way: 3, ..Made::new(kind) };
                m.path(4000.0, 3.0);
                m.path(0.0, 10.0);
            }
        }
    }

    #[test]
    fn dashes_join_up_on_closed_lines() {
        let p = Circle::new((100.0, 100.0), 80.0).to_path(0.001);
        let n = subpaths(&Dash::DOTS.outline(&p, 10.0)).len();
        assert_eq!(n, (std::f64::consts::TAU * 80.0 / 32.0f64).round() as usize);
        // 開いた線は、両端に点が来る
        let mut l = BezPath::new();
        l.move_to((0.0, 0.0));
        l.line_to((300.0, 0.0));
        let b = Dash::DOTS.outline(&l, 10.0).bounding_box();
        assert!((b.x0 + 5.0).abs() < 0.2 && (b.x1 - 305.0).abs() < 0.2, "{b:?}");
    }
}
