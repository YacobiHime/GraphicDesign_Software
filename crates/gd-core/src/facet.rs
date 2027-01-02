//! ロゴの飾り。面で塗り分ける、内側に線を入れる、縁を荒らす・かすれさせる。
//! どれも、元の文字や図形は変えない。

use kurbo::{BezPath, ParamCurve as _, PathSeg, Point, Shape as _, Vec2};
use serde::{Deserialize, Serialize};

use crate::Color;

/// 面の割り方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FacetKind {
    /// 文字ごとに、斜めの線で割る
    #[default]
    Slash,
    /// 折り紙のように、角から折り目を入れる
    Fold,
    /// 平行な帯
    Stripe,
    /// 1文字ずつ色を変える
    Letter,
    /// 線の1本ずつを、紙のテープのように重ねる
    Strip,
}
impl FacetKind {
    pub const ALL: [FacetKind; 5] = [FacetKind::Slash, FacetKind::Fold, FacetKind::Stripe, FacetKind::Letter, FacetKind::Strip];
    pub fn name(self) -> &'static str {
        match self {
            FacetKind::Slash => "斜めに割る",
            FacetKind::Fold => "折り紙",
            FacetKind::Stripe => "帯",
            FacetKind::Letter => "1文字ずつ",
            FacetKind::Strip => "テープを重ねる",
        }
    }
    /// 割る向きを選べるか。
    pub fn has_angle(self) -> bool {
        matches!(self, FacetKind::Slash | FacetKind::Stripe)
    }
    /// 割る数を選べるか。
    pub fn has_count(self) -> bool {
        matches!(self, FacetKind::Slash | FacetKind::Stripe | FacetKind::Fold)
    }
}

/// 面ごとの塗り分け。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facets {
    pub kind: FacetKind,
    pub colors: Vec<Color>,
    /// 割る線の数
    pub count: u8,
    /// 割る線の傾き（度）。0で縦の線
    pub angle: f64,
    /// 折り目や重なりの陰の濃さ。0〜1
    pub shade: f64,
    /// 1文字ずつではなく、全体を1枚として割る
    pub whole: bool,
    pub seed: u32,
}
impl Default for Facets {
    fn default() -> Self {
        Facets { kind: FacetKind::Slash, colors: [0xf25c54, 0xf7b267, 0x2a9d8f].map(Color::hex).to_vec(), count: 1, angle: 24.0, shade: 0.3, whole: false, seed: 1 }
    }
}

/// 塗り分ける相手の1つ。文字なら1文字。
pub struct Chunk<'a> {
    pub path: &'a BezPath,
    /// 字を組む線の1本ずつ。なければ空
    pub parts: &'a [BezPath],
}

/// 面の陰。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shade {
    None,
    /// 1つ目の点の所で一番濃く、2つ目の点で消える
    Crease([Point; 2]),
    /// 面のまわりに落ちる影の幅
    Lift(f64),
}
/// 塗る面。並んだ順に重ねる。
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub path: BezPath,
    pub color: Color,
    pub shade: Shade,
}

/// 種から決まる、いつも同じ並びの数。0以上1未満。
struct Dice(u64);
impl Dice {
    fn new(seed: u32, n: u64) -> Dice {
        Dice((seed as u64 ^ 0x9e37_79b9).wrapping_mul(0xbf58_476d_1ce4_e5b9) ^ n.wrapping_mul(0x94d0_49bb_1331_11eb))
    }
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.roll()
    }
}

/// 多角形のうち、点`p`から`n`の向きの側だけを残す。
fn side(poly: &[Point], p: Point, n: Vec2) -> Vec<Point> {
    let at = |q: Point| (q - p).dot(n);
    let mut out = vec![];
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        let (da, db) = (at(a), at(b));
        if da >= 0.0 {
            out.push(a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            out.push(a.lerp(b, da / (da - db)));
        }
    }
    out
}
fn area(p: &[Point]) -> f64 {
    (0..p.len()).map(|i| p[i].to_vec2().cross(p[(i + 1) % p.len()].to_vec2())).sum::<f64>().abs() / 2.0
}
fn path(p: &[Point]) -> BezPath {
    let mut out = BezPath::new();
    for (i, &q) in p.iter().enumerate() {
        if i == 0 { out.move_to(q) } else { out.line_to(q) }
    }
    out.close_path();
    out
}

impl Facets {
    /// 文字ごとの、塗る面の並び。
    pub fn faces(&self, list: &[Chunk]) -> Vec<Vec<Face>> {
        let n = self.colors.len();
        if n == 0 {
            return list.iter().map(|_| vec![]).collect();
        }
        // 前の文字の最後の色の、次の色から始める
        let mut next = 0;
        list.iter().enumerate().map(|(i, c)| self.one(c, i, &mut next)).collect()
    }
    fn one(&self, c: &Chunk, i: usize, next: &mut usize) -> Vec<Face> {
        let n = self.colors.len();
        let b = c.path.bounding_box();
        let b = b.inflate(b.width().max(b.height()) * 0.02 + 0.01, b.width().max(b.height()) * 0.02 + 0.01);
        let unit = b.width().min(b.height()).max(b.width().max(b.height()) * 0.4);
        let mut dice = Dice::new(self.seed, i as u64);
        let mut color = || {
            *next += 1;
            self.colors[(*next - 1) % n]
        };
        let corners = [b.origin(), Point::new(b.x1, b.y0), Point::new(b.x1, b.y1), Point::new(b.x0, b.y1)];
        let count = self.count.clamp(1, 12) as usize;
        match self.kind {
            FacetKind::Letter => vec![Face { path: c.path.clone(), color: color(), shade: Shade::Lift(unit * 0.05) }],
            FacetKind::Strip => {
                let whole = std::slice::from_ref(c.path);
                let parts = if c.parts.is_empty() { whole } else { c.parts };
                parts.iter().map(|p| Face { path: p.clone(), color: color(), shade: Shade::Lift(unit * 0.035) }).collect()
            }
            FacetKind::Slash | FacetKind::Stripe => {
                let own = self.kind == FacetKind::Slash;
                let mut out = vec![Face { path: path(&corners), color: color(), shade: Shade::None }];
                // 斜めに割る時は、文字ごとに傾きを逆にして、ずらす
                let tilt = if own && !self.whole { self.angle * if i % 2 == 0 { 1.0 } else { -1.0 } + dice.range(-7.0, 7.0) } else { self.angle };
                let (s, co) = tilt.to_radians().sin_cos();
                let across = Vec2::new(co, s);
                let half = (b.width() * co.abs() + b.height() * s.abs()) / 2.0;
                for k in 1..=count {
                    let wobble = if own { dice.range(-0.28, 0.28) } else { 0.0 };
                    let p = b.center() + across * half * ((k as f64 + wobble) / (count + 1) as f64 * 2.0 - 1.0);
                    let poly = side(&corners, p, across);
                    if poly.len() > 2 {
                        out.push(Face { path: path(&poly), color: color(), shade: Shade::Crease([p, p + across * unit * 0.22]) });
                    }
                }
                out
            }
            FacetKind::Fold => {
                let mut cells: Vec<(Vec<Point>, usize)> = vec![(corners.to_vec(), *next % n)];
                let mut out = vec![Face { path: path(&corners), color: self.colors[*next % n], shade: Shade::None }];
                let wide = if self.whole { (b.width().max(b.height()) / unit).clamp(1.0, 12.0) } else { 1.0 };
                for _ in 0..(count as f64 * wide).round() as usize {
                    // 一番広い面を、角から向かいの辺へ折る
                    let Some(k) = (0..cells.len()).max_by(|&x, &y| area(&cells[x].0).total_cmp(&area(&cells[y].0))) else { break };
                    let (poly, was) = cells[k].clone();
                    let m = poly.len();
                    let from = (dice.roll() * m as f64) as usize % m;
                    // 角に隣り合わない辺のうちの1つ
                    let e = (from + 1 + (dice.roll() * (m - 2) as f64) as usize) % m;
                    let (p, q) = (poly[from], poly[e].lerp(poly[(e + 1) % m], dice.range(0.3, 0.7)));
                    let cut = q - p;
                    if cut.hypot() < 1e-6 {
                        break;
                    }
                    let normal = Vec2::new(-cut.y, cut.x) / cut.hypot() * if dice.roll() < 0.5 { 1.0 } else { -1.0 };
                    let (a, rest) = (side(&poly, p, normal), side(&poly, p, -normal));
                    if a.len() < 3 || rest.len() < 3 {
                        continue;
                    }
                    // 隣の面と違う色にする
                    let c = if n > 1 { (was + 1 + (dice.roll() * (n - 1) as f64) as usize) % n } else { 0 };
                    out.push(Face { path: path(&a), color: self.colors[c], shade: Shade::Crease([p, p + normal * unit * 0.3]) });
                    cells[k] = (rest, was);
                    cells.push((a, c));
                }
                *next += 1;
                out
            }
        }
    }
    /// 影の重ね方。面を外へ太らせる幅と、濃さ
    pub fn lift(&self, width: f64) -> [(f64, f64); 4] {
        [1.0, 0.7, 0.42, 0.2].map(|k| (width * k, self.shade.clamp(0.0, 1.0) * 0.2))
    }
}

/// 形の内側に、縁に沿って引く線。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Inline {
    pub color: Color,
    /// 1〜3本
    pub count: u8,
    pub width: f64,
    /// 縁から、また線から次の線までの間
    pub gap: f64,
}
impl Default for Inline {
    fn default() -> Self {
        Inline { color: Color::WHITE, count: 1, width: 1.5, gap: 2.5 }
    }
}
impl Inline {
    /// 縁から`d`だけ内側の所の、線の濃さ。
    pub fn at(&self, d: f64) -> f64 {
        let w = self.width.max(0.1);
        (0..self.count.clamp(1, 3)).map(|k| (0.5 + w / 2.0 - (d - (self.gap + w) * (k as f64 + 1.0) + w / 2.0).abs()).clamp(0.0, w.min(1.0))).fold(0.0, f64::max)
    }
    /// 一番内側の線までの深さ
    pub fn depth(&self) -> f64 {
        (self.gap + self.width.max(0.1)) * self.count.clamp(1, 3) as f64
    }
}

/// 縁の荒らし方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoughKind {
    /// はさみで切った紙
    #[default]
    Cut,
    /// 印刷のかすれ
    Print,
    /// ひっかき傷
    Scratch,
}
impl RoughKind {
    pub const ALL: [RoughKind; 3] = [RoughKind::Cut, RoughKind::Print, RoughKind::Scratch];
    pub fn name(self) -> &'static str {
        match self {
            RoughKind::Cut => "手で切った紙",
            RoughKind::Print => "印刷のかすれ",
            RoughKind::Scratch => "ひっかき傷",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rough {
    pub kind: RoughKind,
    /// 0〜1
    pub power: f64,
    /// 目の大きさ（画素）
    pub size: f64,
    /// 傷の向き（度）。0で横
    pub angle: f64,
    pub seed: u32,
}
impl Default for Rough {
    fn default() -> Self {
        Rough { kind: RoughKind::Cut, power: 0.5, size: 12.0, angle: -35.0, seed: 1 }
    }
}
impl Rough {
    /// 濃さを削る荒らし方か。輪郭を切り直す物は、線のまま作れる
    pub fn wears(&self) -> bool {
        self.kind != RoughKind::Cut
    }
    /// 輪郭を、はさみで少しずつ切ったような直線の並びにする。`scale`は、輪郭の1が何画素になるか。
    pub fn cut(&self, shape: &BezPath, scale: f64) -> BezPath {
        if self.wears() {
            return shape.clone();
        }
        let step = self.size.max(1.0) / scale.abs().max(1e-6);
        let mut out = BezPath::new();
        for sub in subpaths(shape) {
            let b = sub.bounding_box();
            let Some(first) = sub.segments().next() else { continue };
            // 同じ輪郭は、どの並びに入っていても同じ切り方になる
            let key = |v: f64| (v * 1024.0 / (b.width() + b.height()).max(1e-6)).round() as i64 as u64;
            let start = first.start() - b.origin();
            let mut dice = Dice::new(self.seed, key(start.x).wrapping_mul(31) ^ key(start.y).wrapping_mul(131) ^ key(b.width()).wrapping_mul(1031));
            // 小さな形は、つぶれないように細かく切る
            let own = step.min((b.width() + b.height()) * 0.16).max(1e-6);
            let push = own * self.power.clamp(0.0, 1.0) * 0.3;
            let (mut pts, mut left): (Vec<Point>, f64) = (vec![], 0.0);
            let mut last: Option<Vec2> = None;
            for s in sub.segments() {
                let chop = match s {
                    PathSeg::Line(_) => 1,
                    _ => ((s.start().distance(s.end()) / own * 6.0).ceil() as usize).clamp(6, 64),
                };
                // 角は、必ず切る
                let dir = s.eval(0.02) - s.start();
                let turn = last.map_or(0.0, |l| l.cross(dir).atan2(l.dot(dir)).abs());
                last = Some(s.end() - s.eval(0.98));
                if turn > 0.5 {
                    pts.push(s.start());
                    left = own * dice.range(0.6, 1.5);
                }
                for i in 0..chop {
                    let (a, c) = (s.eval(i as f64 / chop as f64), s.eval((i + 1) as f64 / chop as f64));
                    let len = a.distance(c);
                    let mut at = left;
                    while at < len {
                        pts.push(a.lerp(c, at / len));
                        at += own * dice.range(0.6, 1.5);
                    }
                    left = at - len;
                }
            }
            if pts.len() < 3 {
                out.extend(sub.elements().iter().copied());
                continue;
            }
            let pts: Vec<Point> = pts.into_iter().map(|p| p + Vec2::new(dice.range(-push, push), dice.range(-push, push))).collect();
            out.extend(path(&pts).elements().iter().copied());
        }
        out
    }
}
fn subpaths(p: &BezPath) -> Vec<BezPath> {
    let mut out: Vec<BezPath> = vec![];
    for e in p.elements() {
        if matches!(e, kurbo::PathEl::MoveTo(_)) {
            out.push(BezPath::new());
        }
        if let Some(l) = out.last_mut() {
            l.push(*e);
        }
    }
    out
}
