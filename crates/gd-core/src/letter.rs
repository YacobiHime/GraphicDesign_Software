//! 文字を文字のまま変える。1文字ずつの大きさや向きと、全体の曲げ方。

use std::ops::Range;

use kurbo::{Affine, BezPath, CubicBez, ParamCurve, PathEl, PathSeg, Point, Rect, Vec2};
use serde::{Deserialize, Serialize};

use crate::{Color, Text};

/// 文字の一部だけの見た目。`start`から`end`は、本文でのバイトの位置。
/// 長さは文字の大きさに対する割合なので、全体の大きさを変えても形は変わらない。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub start: usize,
    pub end: usize,
    /// 1が元の大きさ
    pub size: f64,
    pub dx: f64,
    pub dy: f64,
    /// 1文字ごとに、その場で回す角度（度、時計回り）
    pub rot: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
}

impl Default for Mark {
    fn default() -> Self {
        Mark { start: 0, end: 0, size: 1.0, dx: 0.0, dy: 0.0, rot: 0.0, color: None }
    }
}

impl Mark {
    fn over(self, start: usize, end: usize) -> Self {
        Mark { start, end, ..self }
    }
    /// 大きさ・位置・向きが、ほかの文字と同じか。
    pub fn is_level(&self) -> bool {
        (self.size, self.dx, self.dy, self.rot) == (1.0, 0.0, 0.0, 0.0)
    }
    fn is_plain(&self) -> bool {
        *self == Mark::default().over(self.start, self.end)
    }
}

impl Text {
    /// `at`にある文字の見た目。
    pub fn mark_at(&self, at: usize) -> Mark {
        self.marks.iter().find(|m| m.start <= at && at < m.end).copied().unwrap_or_default()
    }
    /// 範囲の文字の見た目を変える。
    pub fn set_mark(&mut self, range: Range<usize>, f: impl Fn(&mut Mark)) {
        let r = range.start.min(self.text.len())..range.end.min(self.text.len());
        if r.is_empty() {
            return;
        }
        let mut cuts: Vec<usize> = self.marks.iter().flat_map(|m| [m.start, m.end]).chain([r.start, r.end]).collect();
        cuts.sort_unstable();
        cuts.dedup();
        let mut out: Vec<Mark> = vec![];
        for w in cuts.windows(2) {
            let mut m = self.mark_at(w[0]).over(w[0], w[1]);
            if r.start <= w[0] && w[1] <= r.end {
                f(&mut m);
                m = m.over(w[0], w[1]);
            }
            match out.last_mut() {
                _ if m.is_plain() => {}
                Some(l) if l.end == m.start && *l == m.over(l.start, l.end) => l.end = m.end,
                _ => out.push(m),
            }
        }
        self.marks = out;
    }
    /// 1文字ずつ、大きさ・高さ・向きを交互に変えて、弾んだ並びにする。
    pub fn bounce(&mut self, k: f64) {
        const STEPS: [(f64, f64, f64); 6] = [(1.12, -0.03, -6.0), (0.96, 0.05, 4.0), (1.06, -0.05, 5.0), (0.92, 0.03, -5.0), (1.1, 0.0, 3.0), (0.98, -0.04, -3.0)];
        let spots: Vec<(usize, usize)> = self.text.char_indices().filter(|(_, c)| !c.is_whitespace()).map(|(i, c)| (i, i + c.len_utf8())).collect();
        for (n, (a, b)) in spots.into_iter().enumerate() {
            let (size, dy, rot) = STEPS[n % STEPS.len()];
            self.set_mark(a..b, |m| (m.size, m.dx, m.dy, m.rot) = (1.0 + (size - 1.0) * k, 0.0, dy * k, rot * k));
        }
    }
}

/// 文字の並びの曲げ方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Curve {
    /// 曲げない
    #[default]
    None,
    /// 弓なり。字も一緒に傾く
    Arc,
    /// 山なり。字は立ったまま
    Arch,
    /// 上の端だけを丸くする
    Top,
    /// 下の端だけを丸くする
    Bottom,
    /// 真ん中をふくらませる
    Bulge,
    Wave,
    /// 右へ行くほど上がる
    Rise,
}

/// 文字全体の曲げ方。どれも-1〜1で、0ならそのまま。
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bend {
    pub curve: Curve,
    pub amount: f64,
    /// 右へ倒す（斜体）
    pub slant: f64,
    /// 左右の遠近。正なら右が手前
    pub side: f64,
    /// 上下の遠近。正なら上が奥
    pub depth: f64,
}

impl Bend {
    pub fn is_flat(&self) -> bool {
        (self.curve == Curve::None || self.amount == 0.0) && self.slant == 0.0 && self.side == 0.0 && self.depth == 0.0
    }
    /// 箱`b`に組んだ文字に掛けられる形にする。何も変わらないならNone。
    pub fn over(self, b: Rect, vertical: bool) -> Option<Bender> {
        (!self.is_flat() && b.width() > 0.0 && b.height() > 0.0).then_some(Bender { bend: self, b, vertical })
    }
}

/// 曲げる前の点を、曲げた後の場所へ移す。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bender {
    bend: Bend,
    /// 曲げる前の箱
    b: Rect,
    vertical: bool,
}

impl Bender {
    pub fn at(&self, p: Point) -> Point {
        let (b, k) = (self.b, self.bend);
        let c = b.center();
        let (w, h) = (b.width() / 2.0, b.height() / 2.0);
        let mut d = p - c;
        if k.side != 0.0 {
            // 大きくなる側は、字の幅も同じ割合で広げる
            let (s, t) = (d.x / w, 0.6 * k.side.clamp(-1.0, 1.0));
            d = Vec2::new(w * (s + t * (s * s - 1.0) / 2.0), d.y * (1.0 + t * s).max(0.05));
        }
        if k.depth != 0.0 {
            let (v, t) = (d.y / h, 0.7 * k.depth.clamp(-1.0, 1.0));
            d.x *= (if t > 0.0 { 1.0 - t * (1.0 - v) / 2.0 } else { 1.0 + t * (1.0 + v) / 2.0 }).max(0.05);
        }
        // 縦書きは、横に寝かせてから曲げる
        d = if self.vertical { self.curve(Vec2::new(d.y, -d.x), h, w) } else { self.curve(d, w, h) };
        if self.vertical {
            d = Vec2::new(-d.y, d.x);
        }
        d.x -= d.y * 0.5 * k.slant;
        c + d
    }
    /// 真ん中を原点とした、文字の並ぶ向き`x`と行の向き`y`での曲がり。`w`と`h`は箱の半分の長さ。
    fn curve(&self, d: Vec2, w: f64, h: f64) -> Vec2 {
        let a = self.bend.amount.clamp(-1.0, 1.0);
        let s = d.x / w;
        let hill = 1.0 - s * s;
        match self.bend.curve {
            _ if a == 0.0 => d,
            Curve::None => d,
            Curve::Arc => {
                // 100%で半円。字の下の端が、円の中心を越えないようにする
                let r = (2.0 * w / (a.abs() * std::f64::consts::PI)).max(h * 1.2) * a.signum();
                let (sin, cos) = (d.x / r).sin_cos();
                Vec2::new((r - d.y) * sin, r - (r - d.y) * cos)
            }
            Curve::Arch => Vec2::new(d.x, d.y - a * w * 0.5 * hill),
            Curve::Top => Vec2::new(d.x, d.y - a * h * (1.0 - d.y / h).clamp(0.0, 2.0) / 2.0 * if a > 0.0 { 1.6 * hill } else { 1.2 * hill }),
            Curve::Bottom => Vec2::new(d.x, d.y + a * h * (1.0 + d.y / h).clamp(0.0, 2.0) / 2.0 * if a > 0.0 { 1.6 * hill } else { 1.2 * hill }),
            Curve::Bulge => Vec2::new(d.x, d.y * (1.0 + if a > 0.0 { a } else { a * 0.7 } * hill)),
            Curve::Wave => Vec2::new(d.x, d.y - a * h * 0.6 * (s * std::f64::consts::PI).sin()),
            Curve::Rise => Vec2::new(d.x, d.y - a * d.x * 0.5),
        }
    }

    /// 線を曲げる。`fine`より外れない範囲で、点をなるべく増やさない。
    pub fn path(&self, p: &BezPath, fine: f64) -> BezPath {
        bend_path(p, fine, (self.b.width() + self.b.height()) * 1e-5, &|p| self.at(p))
    }
    /// 四角を曲げた後の、外枠。
    pub fn rect(&self, r: Rect) -> Rect {
        const N: usize = 24;
        let edge = (0..=N).flat_map(|i| {
            let t = i as f64 / N as f64;
            let (x, y) = (r.x0 + r.width() * t, r.y0 + r.height() * t);
            [Point::new(x, r.y0), Point::new(x, r.y1), Point::new(r.x0, y), Point::new(r.x1, y)]
        });
        edge.map(|p| self.at(p)).map(|p| Rect::from_points(p, p)).reduce(|a, b| a.union(b)).unwrap_or(r)
    }
}

/// 線の点を、`at`で移す。`e`は、傾きを調べる時の幅。
pub(crate) fn bend_path(p: &BezPath, fine: f64, e: f64, at: &dyn Fn(Point) -> Point) -> BezPath {
    Way { at, e }.path(p, fine)
}

struct Way<'a> {
    at: &'a dyn Fn(Point) -> Point,
    e: f64,
}

impl Way<'_> {
    /// 近くでの、伸び縮みと傾き。
    fn turn(&self, p: Point) -> Affine {
        let e = self.e;
        let x = ((self.at)(p + (e, 0.0)) - (self.at)(p - (e, 0.0))) / (2.0 * e);
        let y = ((self.at)(p + (0.0, e)) - (self.at)(p - (0.0, e))) / (2.0 * e);
        Affine::new([x.x, x.y, y.x, y.y, 0.0, 0.0])
    }

    fn path(&self, p: &BezPath, fine: f64) -> BezPath {
        let mut out = BezPath::new();
        let mut from = Point::ZERO;
        let mut start = Point::ZERO;
        for e in p.elements() {
            let to = match *e {
                PathEl::MoveTo(q) => {
                    out.move_to((self.at)(q));
                    start = q;
                    q
                }
                PathEl::LineTo(q) => {
                    self.line(from, q, fine, 0, &mut out);
                    q
                }
                PathEl::QuadTo(c, q) => {
                    self.cubic(PathSeg::Quad(kurbo::QuadBez::new(from, c, q)).to_cubic(), fine, 0, &mut out);
                    q
                }
                PathEl::CurveTo(c, d, q) => {
                    self.cubic(CubicBez::new(from, c, d, q), fine, 0, &mut out);
                    q
                }
                PathEl::ClosePath => {
                    if (from - start).hypot() > fine {
                        self.line(from, start, fine, 0, &mut out);
                    }
                    out.close_path();
                    start
                }
            };
            from = to;
        }
        out
    }
    fn line(&self, a: Point, b: Point, fine: f64, deep: u32, out: &mut BezPath) {
        let (p, q) = ((self.at)(a), (self.at)(b));
        if [0.25, 0.5, 0.75].iter().all(|&t| ((self.at)(a.lerp(b, t)) - p.lerp(q, t)).hypot() <= fine) {
            return out.line_to(q);
        }
        self.cubic(CubicBez::new(a, a.lerp(b, 1.0 / 3.0), a.lerp(b, 2.0 / 3.0), b), fine, deep, out);
    }
    fn cubic(&self, c: CubicBez, fine: f64, deep: u32, out: &mut BezPath) {
        let (p, q) = ((self.at)(c.p0), (self.at)(c.p3));
        let new = CubicBez::new(p, p + (self.turn(c.p0) * (c.p1 - c.p0).to_point()).to_vec2(), q + (self.turn(c.p3) * (c.p2 - c.p3).to_point()).to_vec2(), q);
        if deep >= 5 || [0.25, 0.5, 0.75].iter().all(|&t| ((self.at)(c.eval(t)) - new.eval(t)).hypot() <= fine) {
            return out.curve_to(new.p1, new.p2, new.p3);
        }
        self.cubic(c.subsegment(0.0..0.5), fine, deep + 1, out);
        self.cubic(c.subsegment(0.5..1.0), fine, deep + 1, out);
    }
}
