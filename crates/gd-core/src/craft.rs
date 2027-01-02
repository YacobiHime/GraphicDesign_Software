//! 中身を作り直せる飾り。散らした図形、塗りと線をずらした組、貼り紙。
//!
//! 作り方はフォルダが持ち、中身はふつうの図形と文字になる。1つずつ動かすことも、数字を変えて作り直すこともできる。

use kurbo::{Affine, BezPath, Point, Vec2};
use serde::{Deserialize, Serialize};

use crate::{
    Bevel, BlendMode, Color, Content, Dash, Document, Fill, Folder, Id, Layer, Mood, Shadow, Shape, ShapeKind, Text, Tile, Xf,
    made::{Dice, mottle},
    stock::{figure_named, is_thin},
};

/// 図形の見せ方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Way {
    #[default]
    Solid,
    Line,
    /// 塗りと線を、少しずらして重ねる
    Duo,
    Stripes,
    Dots,
    Soft,
}
impl Way {
    pub const ALL: [Way; 6] = [Way::Solid, Way::Line, Way::Duo, Way::Stripes, Way::Dots, Way::Soft];
    pub fn name(self) -> &'static str {
        ["塗り", "線だけ", "ずらす", "しま", "水玉", "ぼけ"][self as usize]
    }
}

/// 散らす所。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Flow {
    #[default]
    All,
    /// 左下と右上の隅に寄せる
    Corners,
    /// 真ん中を空ける
    Around,
    /// 左下から右上へ流す
    Stream,
    /// 下ほど多い
    Bottom,
    /// 人物の外側に沿わせる
    Near,
    /// 右の端に寄せる
    Side,
}
impl Flow {
    pub const ALL: [Flow; 7] = [Flow::All, Flow::Corners, Flow::Around, Flow::Stream, Flow::Bottom, Flow::Near, Flow::Side];
    pub fn name(self) -> &'static str {
        ["全体", "2つの隅", "周り", "斜めに流す", "下に多く", "人物の周り", "片側"][self as usize]
    }
    /// 場所（0〜1）での、置きやすさ。
    fn weight(self, x: f64, y: f64, space: &Space) -> f64 {
        match self {
            Flow::All => 1.0,
            Flow::Corners => (1.0 - x.hypot(1.0 - y) * 1.15).max((1.0 - (1.0 - x).hypot(y) * 1.15).max(0.0)),
            Flow::Around => ((((x - 0.5) * 2.0).abs().powi(4) + ((y - 0.5) * 2.0).abs().powi(4)).powf(0.25) - 0.66).clamp(0.0, 0.34) * 3.0,
            Flow::Stream => 1.0 - ((x + y - 1.0).abs() * 2.2).min(1.0),
            Flow::Bottom => y * y,
            Flow::Near => {
                // 人物の形のすぐ外が、一番多い
                let d = far_from(space.person.unwrap_or([0.5, 0.58, 0.30, 0.46]), x, y);
                if d < 1.0 { (1.0 - (1.0 - d) * 2.6).max(0.0) } else { (1.0 - (d - 1.0) * 0.85).max(0.0) }
            }
            Flow::Side => ((x - 0.52) * 2.2).clamp(0.0, 1.0) * (0.75 + 0.25 * ((y - 0.5) * 2.0).abs()),
        }
    }
}

/// 置く時に気を付ける場所。箱の幅と高さを1とした、楕円の[真ん中のx, y, 横の半径, 縦の半径]
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Space {
    /// 顔。ここには何も重ねない
    pub face: Option<[f64; 4]>,
    /// 人物
    pub person: Option<[f64; 4]>,
}
/// 楕円の真ん中からの遠さ。縁で1。
fn far_from([cx, cy, rx, ry]: [f64; 4], x: f64, y: f64) -> f64 {
    ((x - cx) / rx.max(1e-6)).hypot((y - cy) / ry.max(1e-6))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scatter {
    /// 散らす図形の名前。見本帳の図形
    pub figures: Vec<String>,
    pub ways: Vec<Way>,
    pub count: u32,
    /// 一番大きい物の大きさ
    pub size: f64,
    /// 大きさのばらつき。0〜1
    pub vary: f64,
    /// 向きのばらつき。0〜1
    pub turn: f64,
    /// 薄い物や、ぼけた物を混ぜる割合。0〜1
    pub depth: f64,
    pub flow: Flow,
    /// 全部をそろえて傾ける角度（度）
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lean: f64,
}
fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// 塗りと線をずらした組。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Duo {
    /// 元の形。大きい方の辺を100にした物
    pub shape: Box<Shape>,
    /// ずらす向き（度）。0で上、90で右
    pub angle: f64,
    /// ずらす幅。大きさに対する割合
    pub gap: f64,
    /// 線の太さ。大きさに対する割合
    pub line: f64,
    #[serde(default)]
    pub dash: bool,
    /// 線の方を下にする
    #[serde(default)]
    pub under: bool,
}

/// 紙の留め方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pin {
    None,
    #[default]
    Pin,
    Tape,
    /// 両端をテープで留める
    Tapes,
}
impl Pin {
    pub const ALL: [Pin; 4] = [Pin::None, Pin::Pin, Pin::Tape, Pin::Tapes];
    pub fn name(self) -> &'static str {
        ["なし", "画びょう", "テープ", "両端テープ"][self as usize]
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rule {
    None,
    #[default]
    Lines,
    Grid,
}
impl Rule {
    pub const ALL: [Rule; 3] = [Rule::None, Rule::Lines, Rule::Grid];
    pub fn name(self) -> &'static str {
        ["なし", "罫線", "方眼"][self as usize]
    }
}

/// 貼り紙。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub pin: Pin,
    pub rule: Rule,
    /// めくれた角の大きさ。0〜1
    pub curl: f64,
    /// 罫線の間隔。短い辺に対する割合
    pub pitch: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Make {
    Scatter(Scatter),
    Duo(Duo),
    Note(Note),
    Mood(Mood),
}

/// 作り直せる飾りの、作り方。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Craft {
    pub make: Make,
    pub seed: u32,
    /// 置いた場所。中の物は、ここから(0, 0)〜(w, h)の箱に作る
    pub at: Xf,
    pub w: f64,
    pub h: f64,
    /// 使う色。1つ目が主な色
    pub colors: Vec<Color>,
}

pub(crate) fn clear(c: Color, k: f64) -> Color {
    Color([c.0[0], c.0[1], c.0[2], (c.0[3] as f64 * k).round() as u8])
}
pub(crate) fn mixed(a: Color, b: Color, t: f64) -> Color {
    Color(std::array::from_fn(|i| (a.0[i] as f64 + (b.0[i] as f64 - a.0[i] as f64) * t).round() as u8))
}
pub(crate) fn piece(name: &str, s: Shape, x: f64, y: f64) -> Layer {
    Layer { name: name.into(), xf: Xf::at(x, y), ..Layer::new(0, Content::Shape(s)) }
}

/// 図形を、見せ方`way`で描く物。`shape`の大きさのまま作り、左上を(0, 0)に置く。
pub fn dressed(name: &str, shape: &Shape, way: Way, a: Color, b: Color) -> Vec<Layer> {
    let big = shape.w.max(shape.h);
    let mut s = shape.clone();
    s.fill = Fill::Solid(a);
    let pattern = |tile, size: f64, angle| Fill::Pattern { tile, a: if b == a { clear(b, 0.0) } else { b }, b: a, size: big * size, angle };
    let mut soft = 0.0;
    let thin = is_thin(name);
    match way {
        Way::Duo if thin => {
            // 細い形は、色を変えた同じ形を後ろにずらす
            let back = Shape { fill: Fill::Solid(b), ..s.clone() };
            let d = big * 0.035;
            return vec![piece(&format!("{name} 後ろ"), back, d, d * 0.8), piece(name, s, 0.0, 0.0)];
        }
        Way::Line | Way::Stripes | Way::Dots if thin => {}
        Way::Solid => {}
        // 元から線の形には、線を足さない
        Way::Line if s.line.is_none() => s.line = Some(big * 0.045),
        Way::Line => {}
        Way::Stripes => s.fill = pattern(Tile::Stripes, 0.11, 45.0),
        Way::Dots => s.fill = pattern(Tile::Dots, 0.17, 0.0),
        Way::Soft => soft = big * 0.06,
        Way::Duo => {
            let duo = Duo { shape: Box::new(shape.clone()), angle: 125.0, gap: 0.07, line: 0.028, dash: false, under: false };
            return duo.layers(name, shape.w, shape.h, a, b);
        }
    }
    let mut l = piece(name, s, 0.0, 0.0);
    l.effects.blur = soft;
    vec![l]
}

impl Duo {
    fn layers(&self, name: &str, w: f64, h: f64, a: Color, b: Color) -> Vec<Layer> {
        let big = w.max(h);
        let mut s = (*self.shape).clone();
        s.scale(big / s.w.max(s.h).max(1e-9));
        (s.w, s.h) = (w, h);
        let mut solid = s.clone();
        solid.fill = Fill::Solid(a);
        let mut line = s;
        // 元から線の形は、線の太さを変えない
        line.line = Some(line.line.unwrap_or(self.line.clamp(0.002, 0.5) * big));
        line.fill = Fill::Solid(b);
        line.dash = self.dash.then_some(Dash::SHORT);
        let t = self.angle.to_radians();
        let d = Vec2::new(t.sin(), -t.cos()) * (self.gap * big / 2.0);
        let (p, q) = (piece(&format!("{name} 塗り"), solid, -d.x, -d.y), piece(&format!("{name} 線"), line, d.x, d.y));
        if self.under { vec![q, p] } else { vec![p, q] }
    }
}

impl Scatter {
    pub(crate) fn layers(&self, w: f64, h: f64, seed: u32, colors: &[Color], space: &Space) -> Vec<Layer> {
        let mut d = Dice::new(seed);
        let shapes: Vec<(&str, Shape)> = self.figures.iter().filter_map(|n| figure_named(n)).map(|f| (f.name, f.shape())).collect();
        let n = self.count.clamp(1, 400) as usize;
        let (vary, turn, depth) = (self.vary.clamp(0.0, 1.0), self.turn.clamp(0.0, 1.0), self.depth.clamp(0.0, 1.0));
        if shapes.is_empty() || colors.is_empty() || !(w > 0.0 && h > 0.0) {
            return vec![];
        }
        // 大きい物は少なく、小さい物は多く
        let mut sizes: Vec<f64> = (0..n)
            .map(|i| {
                let t = (i as f64 + d.roll()) / n as f64;
                self.size.max(1.0) * (1.0 - vary + vary * (0.10 + 0.90 * (1.0 - t).powf(1.0 + 2.6 * vary)))
            })
            .collect();
        sizes.sort_by(|a, b| b.total_cmp(a));
        // 同じ広さに並べた時の、間の長さ
        let spread = (w * h / n as f64).sqrt().max(1e-6);
        let pull = if self.flow == Flow::All { 1.3 } else { 3.0 };
        let mut put: Vec<(f64, f64, f64)> = vec![];
        let mut out = vec![];
        for (i, size) in sizes.into_iter().enumerate() {
            // いくつか場所を試して、空いていて、寄せたい所に近い場所を選ぶ
            let mut best: Option<(f64, f64, f64)> = None;
            for _ in 0..28 {
                let edge = if self.flow == Flow::All { 0.0 } else { 0.04 };
                let (x, y) = (d.range(-edge, 1.0 + edge), d.range(-edge, 1.0 + edge));
                // 全体に散らす時は、反対の端とも離す。くり返す模様にしても、つなぎ目で重ならない
                let gap = |d: f64, len: f64| if self.flow == Flow::All { d.abs().min((len - d.abs()).abs()) } else { d };
                let room = put.iter().map(|p| gap(p.0 - x * w, w).hypot(gap(p.1 - y * h, h)) - (p.2 + size) * 0.5).fold(f64::INFINITY, f64::min);
                // まとまった所と、空いた所を作る
                let lump = mottle(x * 3.1 + 9.0, y * 3.1 + 9.0, seed);
                // 顔には、端も掛からないようにする
                if let Some([cx, cy, rx, ry]) = space.face
                    && far_from([cx, cy, rx + size * 0.5 / w, ry + size * 0.5 / h], x, y) < 1.0
                {
                    continue;
                }
                let like = self.flow.weight(x, y, space) * (0.55 + 0.9 * lump);
                let free = (room / spread).clamp(-1.0, 1.5);
                // 大きい物どうしは、重ねない
                let score = like * pull + if free < 0.0 { free * 3.0 } else { free * 1.1 };
                if like > 0.08 && best.is_none_or(|b| score > b.0) {
                    best = Some((score, x * w, y * h));
                }
            }
            let Some((score, x, y)) = best else { continue };
            if score < -0.9 {
                continue;
            }
            put.push((x, y, size));
            let (name, shape) = &shapes[d.pick(shapes.len())];
            let way = if self.ways.is_empty() { Way::Solid } else { self.ways[d.pick(self.ways.len())] };
            // 小さい物は、柄や線がつぶれるので塗りにする
            let way = if size < self.size * 0.22 && !matches!(way, Way::Line | Way::Soft) { Way::Solid } else { way };
            // 1つ目の色を多めに使う
            let a = colors[if d.roll() < 0.34 { 0 } else { d.pick(colors.len()) }];
            let b = colors[(colors.iter().position(|c| *c == a).unwrap_or(0) + 1) % colors.len()];
            let mut s = shape.clone();
            s.scale(size / s.w.max(s.h).max(1e-9));
            let c = Point::new(s.w / 2.0, s.h / 2.0);
            let deg = self.lean + (d.roll() * 2.0 - 1.0) * 180.0 * turn;
            // 大きくて薄い物は奥、小さくてはっきりした物は手前
            let far = depth * d.roll();
            let fade = if i * 5 < n { 1.0 - depth * 0.62 } else { 1.0 - far * 0.5 };
            let blur = if depth > 0.0 && way != Way::Soft && d.roll() < depth * 0.22 { size * 0.05 } else { 0.0 };
            for mut l in dressed(name, &s, way, a, b) {
                let at = Affine::translate((x, y)) * Affine::rotate(deg.to_radians()) * Affine::translate(-c.to_vec2()) * Point::new(l.xf.x, l.xf.y);
                (l.xf.x, l.xf.y, l.xf.rot) = (at.x, at.y, deg);
                l.opacity = (fade * 100.0).round() / 100.0;
                l.effects.blur = l.effects.blur.max(blur);
                out.push(l);
            }
        }
        out
    }
}

impl Note {
    fn layers(&self, w: f64, h: f64, seed: u32, colors: &[Color]) -> Vec<Layer> {
        let c = |i: usize, or: u32| colors.get(i).copied().unwrap_or(Color::hex(or));
        let (paper, ink, accent) = (c(0, 0xfffaf0), c(1, 0xb9cbe0), c(2, 0xe2465f));
        let m = w.min(h);
        let mut d = Dice::new(seed);
        let fold = self.curl.clamp(0.0, 1.0) * m * 0.34;
        let mut out = vec![];
        let path = |v: &[(f64, f64)]| {
            let mut p = BezPath::new();
            v.iter().enumerate().for_each(|(i, &q)| if i == 0 { p.move_to(q) } else { p.line_to(q) });
            p.close_path();
            p
        };
        let shape = |p: &BezPath, fill: Fill| {
            let s = Shape::from_path(p);
            let o = kurbo::Shape::bounding_box(p).origin();
            (Shape { fill, ..s }, o)
        };
        // 紙。右下の角が持ち上がる
        let mut p = BezPath::new();
        p.move_to((0.0, 0.0));
        p.line_to((w, 0.0));
        p.line_to((w, h - fold));
        if fold > 0.0 {
            p.line_to((w - fold, h));
        }
        p.line_to((0.0, h));
        p.close_path();
        let (s, o) = shape(&p, Fill::Gradient { a: mixed(paper, Color::WHITE, 0.25), b: mixed(paper, Color::BLACK, 0.045), angle: -28.0, mid: Default::default(), round: false });
        let mut l = piece("紙", s, o.x, o.y);
        l.effects.shadow = Some(Shadow { color: Color::hex(0x1b1420), opacity: 0.34, dx: m * 0.012, dy: m * 0.03, blur: m * 0.07 });
        out.push(l);
        if self.rule != Rule::None {
            let step = (self.pitch.clamp(0.02, 0.5) * m).max(2.0);
            let t = (m * 0.005).max(1.0);
            let mut all = BezPath::new();
            let mut bar = |x0: f64, y0: f64, x1: f64, y1: f64| all.extend(path(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)]).elements().iter().copied());
            let grid = self.rule == Rule::Grid;
            let (side, top) = if grid { (0.0, 0.0) } else { (m * 0.07, step * 1.6) };
            // めくれた角には、線を出さない
            let end = |v: f64, long: f64, wide: f64| (wide - side).min(wide - fold + (long - v)).max(0.0);
            let mut y = top.max(step);
            while y < h - t * 2.0 - if grid { 0.0 } else { step * 0.5 } {
                bar(side, y, end(y, h, w), y + t);
                y += step;
            }
            let mut x = step;
            while grid && x < w - t * 2.0 {
                bar(x, 0.0, x + t, end(x, w, h));
                x += step;
            }
            if !all.elements().is_empty() {
                let (s, o) = shape(&all, Fill::Solid(ink));
                let mut l = piece("罫線", s, o.x, o.y);
                l.opacity = 0.75;
                out.push(l);
            }
        }
        if fold > 0.0 {
            // 裏側の三角。折り目の近くが暗い
            let mut p = BezPath::new();
            p.move_to((w, h - fold));
            p.curve_to((w - fold * 0.30, h - fold * 0.94), (w - fold * 0.72, h - fold * 0.98), (w - fold * 0.93, h - fold * 0.90));
            p.curve_to((w - fold * 0.86, h - fold * 0.62), (w - fold * 0.90, h - fold * 0.30), (w - fold, h));
            p.close_path();
            let back = Fill::Gradient {
                a: mixed(paper, Color::WHITE, 0.55),
                b: mixed(paper, Color::BLACK, 0.26),
                angle: -45.0,
                mid: crate::Stops::new(&[(0.55, mixed(paper, Color::WHITE, 0.2))]),
                round: false,
            };
            let (s, o) = shape(&p, back);
            let mut l = piece("めくれた角", s, o.x, o.y);
            l.effects.shadow = Some(Shadow { color: Color::hex(0x1b1420), opacity: 0.30, dx: -m * 0.006, dy: -m * 0.006, blur: m * 0.035 });
            out.push(l);
        }
        let tape = |cx: f64, cy: f64, deg: f64, d: &mut Dice| {
            let (tw, th) = (m * 0.34, m * 0.105);
            // 両端は、ちぎったギザギザ
            let n = 7;
            let mut v: Vec<(f64, f64)> = vec![];
            (0..=n).for_each(|i| v.push((if i % 2 == 0 { 0.0 } else { th * d.range(0.08, 0.2) }, th * i as f64 / n as f64)));
            (0..=n).rev().for_each(|i| v.push((tw - if i % 2 == 0 { 0.0 } else { th * d.range(0.08, 0.2) }, th * i as f64 / n as f64)));
            let soft = mixed(accent, Color::WHITE, 0.35);
            let (s, _) =
                shape(&path(&v), Fill::Pattern { tile: Tile::Diagonal, a: clear(mixed(soft, Color::WHITE, 0.4), 0.86), b: clear(soft, 0.80), size: th * 0.62, angle: 0.0 });
            let mut l = piece("テープ", s, 0.0, 0.0);
            l.xf.rot = deg;
            l.xf.pin(Point::new(tw / 2.0, th / 2.0), Point::new(cx, cy));
            l.effects.shadow = Some(Shadow { color: Color::hex(0x1b1420), opacity: 0.16, dx: 0.0, dy: m * 0.006, blur: m * 0.012 });
            l
        };
        match self.pin {
            Pin::None => {}
            Pin::Tape => out.push(tape(w / 2.0, 0.0, d.range(-5.0, 5.0), &mut d)),
            Pin::Tapes => {
                out.push(tape(m * 0.06, m * 0.06, -45.0 + d.range(-4.0, 4.0), &mut d));
                out.push(tape(w - m * 0.06, m * 0.06, 45.0 + d.range(-4.0, 4.0), &mut d));
            }
            Pin::Pin => {
                let round = |r: f64, fill| Shape { kind: ShapeKind::Ellipse, w: r * 2.0, h: r * 2.0, fill, ..Default::default() };
                let (r, x, y) = (m * 0.042, w / 2.0, m * 0.075);
                let mut base = piece(
                    "画びょう",
                    round(r, Fill::Gradient { a: mixed(accent, Color::WHITE, 0.25), b: mixed(accent, Color::BLACK, 0.34), angle: -35.0, mid: Default::default(), round: false }),
                    x - r,
                    y - r,
                );
                base.effects.shadow = Some(Shadow { color: Color::hex(0x1b1420), opacity: 0.45, dx: r * 0.5, dy: r * 0.85, blur: r * 0.9 });
                base.effects.bevel = Some(Bevel { size: r * 0.4, angle: -35.0, soft: 0.8, power: 0.5, ..Default::default() });
                let k = r * 0.56;
                let mut top = piece("画びょうの頭", round(k, Fill::grad(mixed(accent, Color::WHITE, 0.42), accent)), x - k - r * 0.1, y - k - r * 0.14);
                top.effects.shadow = Some(Shadow { color: Color::hex(0x1b1420), opacity: 0.4, dx: r * 0.14, dy: r * 0.24, blur: r * 0.3 });
                let g = r * 0.17;
                let light = piece("画びょうの光", round(g, Fill::Solid(clear(Color::WHITE, 0.9))), x - r * 0.42, y - r * 0.50);
                out.extend([base, top, light]);
            }
        }
        out
    }
    /// 初めに入れておく文字。
    fn words(w: f64, h: f64, font: &str) -> Layer {
        let size = (w.min(h) * 0.12).round().max(4.0);
        let text = Text {
            text: "おしらせ".into(),
            font: font.into(),
            weight: 700,
            size,
            fill: Fill::Solid(Color::hex(0x3a3540)),
            align: crate::Align::Center,
            line_height: 1.5,
            ..Default::default()
        };
        Layer { xf: Xf::at(w / 2.0, h * 0.5 - size * 0.7), ..Layer::new(0, Content::Text(text)) }
    }
}

impl Make {
    pub fn name(&self) -> &'static str {
        match self {
            Make::Scatter(_) => "散らした飾り",
            Make::Duo(_) => "ずらした組",
            Make::Note(_) => "貼り紙",
            Make::Mood(_) => "雰囲気のセット",
        }
    }
}

impl Craft {
    pub(crate) fn transform(&mut self, c: Point, k: f64, deg: f64) {
        let d = Affine::rotate(deg.to_radians()) * ((Point::new(self.at.x, self.at.y) - c) * k).to_point();
        (self.at.x, self.at.y, self.at.rot) = (c.x + d.x, c.y + d.y, self.at.rot + deg);
        (self.w, self.h) = (self.w * k, self.h * k);
        if let Make::Scatter(s) = &mut self.make {
            s.size *= k;
        }
    }
    /// `k`倍にした物。置いた場所は左上に戻す。
    pub fn resized(&self, k: f64) -> Craft {
        let mut c = Craft { at: Xf::default(), ..self.clone() };
        c.transform(Point::ZERO, k, 0.0);
        c
    }
    /// 中身を作る。番号はまだない。
    pub fn layers(&self) -> Vec<Layer> {
        let c = |i: usize, or: u32| self.colors.get(i).or(self.colors.first()).copied().unwrap_or(Color::hex(or));
        let mut out = match &self.make {
            Make::Scatter(s) => s.layers(self.w, self.h, self.seed, &self.colors, &Space::default()),
            Make::Duo(d) => d.layers("形", self.w, self.h, c(0, 0x3f7be8), c(1, 0x1f2a44)),
            Make::Note(n) => n.layers(self.w, self.h, self.seed, &self.colors),
            Make::Mood(m) => m.layers(self.w, self.h, self.seed, &self.colors),
        };
        for l in &mut out {
            self.place(l);
        }
        out
    }
    /// 箱の中の物を、置いた場所へ移す。
    fn place(&self, l: &mut Layer) {
        l.transform(Point::ZERO, 1.0, self.at.rot);
        l.translate(Vec2::new(self.at.x, self.at.y));
    }
    /// 箱の四隅（画面座標）
    pub fn corners(&self) -> [Point; 4] {
        [(0.0, 0.0), (self.w, 0.0), (self.w, self.h), (0.0, self.h)].map(|p| self.at.affine() * Point::from(p))
    }
    /// 飾りを、フォルダにする。
    pub fn folder(self, doc: &mut Document, name: &str, font: &str) -> Layer {
        let mut children = self.layers();
        if let Make::Note(_) = self.make {
            let mut t = Note::words(self.w, self.h, font);
            self.place(&mut t);
            children.push(t);
        }
        children.iter_mut().for_each(|l| l.id = doc.new_id());
        let f = Folder { craft: Some(Box::new(self)), open: false, ..Folder::new(children) };
        Layer { name: name.into(), blend: BlendMode::PassThrough, ..Layer::new(doc.new_id(), Content::Folder(f)) }
    }
}

impl Layer {
    pub fn craft(&self) -> Option<&Craft> {
        if let Content::Folder(f) = &self.content { f.craft.as_deref() } else { None }
    }
}

impl Document {
    /// 作り方を変えて、中身を作り直す。足した文字や絵は残る。
    pub fn remake(&mut self, id: Id, set: impl FnOnce(&mut Craft)) {
        let Some(Layer { content: Content::Folder(f), .. }) = self.layer(id) else { return };
        let Some(mut c) = f.craft.clone() else { return };
        set(&mut c);
        let mut made = c.layers();
        // 作った物は図形だけ。それ以外は、後から足した物
        let (old, kept): (Vec<Layer>, Vec<Layer>) = f.children.iter().cloned().partition(|l| matches!(l.content, Content::Shape(_)));
        // 番号を使い回すと、変わらない物を描き直さずに済む
        let mut ids = old.iter().map(|l| l.id);
        made.iter_mut().for_each(|l| l.id = ids.next().unwrap_or_else(|| self.new_id()));
        made.extend(kept);
        if let Some(Layer { content: Content::Folder(f), .. }) = self.layer_mut(id) {
            (f.children, f.craft) = (made, Some(c));
        }
    }
}

/// 最初から入っている、作り直せる飾りの見本。`(名前, まとまり, 作り方)`。幅と高さは、1000の箱に合わせた物
pub fn craft_stock() -> Vec<(&'static str, &'static str, Craft)> {
    let c = |v: &[u32]| v.iter().map(|&v| Color::hex(v)).collect::<Vec<_>>();
    let scatter = |names: &[&str], ways: &[Way], count, size, [vary, turn, depth]: [f64; 3], flow| {
        Make::Scatter(Scatter { figures: names.iter().map(|s| s.to_string()).collect(), ways: ways.to_vec(), count, size, vary, turn, depth, flow, lean: 0.0 })
    };
    let box_of = |make, seed, w, h, colors| Craft { make, seed, at: Xf::default(), w, h, colors };
    use Way::*;
    let wide = |make, seed, colors: &[u32]| box_of(make, seed, 1000.0, 1000.0, c(colors));
    let note = |pin, rule, curl, pitch| Make::Note(Note { pin, rule, curl, pitch });
    vec![
        (
            "きらめき",
            "散らす",
            wide(scatter(&["きらめき", "細いきらめき", "八つのきらめき"], &[Solid], 34, 120.0, [0.95, 0.0, 0.2], Flow::Around), 4, &[0xffd45e, 0xffffff, 0xfff0b8]),
        ),
        (
            "破片",
            "散らす",
            wide(
                scatter(&["とがった破片", "細い破片", "割れた破片"], &[Solid, Solid, Line, Duo], 44, 170.0, [1.0, 1.0, 0.5], Flow::Stream),
                7,
                &[0x22c5d6, 0xffffff, 0x2f5bd8, 0xf26ab0],
            ),
        ),
        (
            "星と丸",
            "散らす",
            wide(
                scatter(&["丸い星", "三重の輪", "泡", "丸い星"], &[Solid, Duo, Dots, Line], 40, 150.0, [0.95, 0.14, 0.2], Flow::Corners),
                3,
                &[0xffc933, 0xf26a8d, 0x5aa9ff, 0xffffff],
            ),
        ),
        (
            "三角と線",
            "散らす",
            wide(
                scatter(&["丸い三角", "ギザギザ線", "波線", "斜めの三本線", "点のます目"], &[Solid, Duo, Line, Stripes], 32, 170.0, [0.85, 1.0, 0.15], Flow::All),
                11,
                &[0xff6f61, 0x2f4858, 0xffc857, 0x3fb8af],
            ),
        ),
        (
            "六角形",
            "散らす",
            wide(scatter(&["丸い六角", "蜂の巣", "六角形"], &[Solid, Line, Stripes], 34, 210.0, [0.95, 0.0, 0.8], Flow::Corners), 5, &[0x38bdf8, 0x818cf8, 0xe0f2fe]),
        ),
        ("水滴と泡", "散らす", wide(scatter(&["しずく", "泡", "泡"], &[Solid], 46, 130.0, [1.0, 0.06, 0.5], Flow::Bottom), 2, &[0x7dd3fc, 0xffffff, 0x38bdf8])),
        ("桜ふぶき", "散らす", wide(scatter(&["桜", "花びら", "花びら", "花びら"], &[Solid], 52, 120.0, [0.9, 1.0, 0.7], Flow::Stream), 9, &[0xf9a8c4, 0xfbcfe0, 0xf58fb2])),
        ("梅ともみじ", "散らす", wide(scatter(&["梅", "もみじ", "いちょう"], &[Solid], 30, 170.0, [0.85, 1.0, 0.25], Flow::Corners), 6, &[0xc73e3a, 0xe9a23b, 0xd9694a])),
        ("雪", "散らす", wide(scatter(&["雪の結晶", "泡", "雪の結晶"], &[Solid, Solid, Soft], 46, 110.0, [1.0, 1.0, 0.8], Flow::All), 8, &[0xffffff, 0xdcecff])),
        (
            "電子的",
            "散らす",
            wide(scatter(&["回路", "照準", "目盛りの輪", "点のます目", "バツ"], &[Solid], 26, 230.0, [0.9, 0.0, 0.6], Flow::Corners), 12, &[0x22d3ee, 0xa5f3fc, 0xf472b6]),
        ),
        ("ハート", "散らす", wide(scatter(&["ハート"], &[Solid, Duo, Line, Dots], 34, 150.0, [0.95, 0.14, 0.2], Flow::Around), 10, &[0xf26a8d, 0xffb3c7, 0xffffff])),
        ("メモ（画びょう）", "貼り紙", box_of(note(Pin::Pin, Rule::Lines, 0.55, 0.12), 1, 620.0, 560.0, c(&[0xfffaf0, 0xb9cbe0, 0xe2465f]))),
        ("付せん", "貼り紙", box_of(note(Pin::None, Rule::None, 0.8, 0.12), 2, 480.0, 480.0, c(&[0xffe27a, 0xd9b84a, 0xe2465f]))),
        ("テープ留め", "貼り紙", box_of(note(Pin::Tape, Rule::None, 0.0, 0.12), 3, 700.0, 460.0, c(&[0xffffff, 0xd6d2cc, 0x7cc6c3]))),
        ("方眼ノート", "貼り紙", box_of(note(Pin::Tapes, Rule::Grid, 0.45, 0.075), 4, 640.0, 560.0, c(&[0xfdfdf8, 0xbcd6ea, 0xf0a35e]))),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(d: &Document, id: Id) -> usize {
        d.layer(id).unwrap().children().len()
    }

    #[test]
    fn crafts_are_remade_and_follow_moves() {
        for (name, _, c) in craft_stock() {
            let mut d = Document::new("", 1000, 1000, None);
            let l = c.folder(&mut d, name, "x");
            let id = l.id;
            d.screens[0].layers.push(l);
            assert!(count(&d, id) > 1, "{name}");
            // 動かして回してから作り直しても、同じ場所にできる
            let l = d.layer_mut(id).unwrap();
            l.translate(Vec2::new(70.0, -20.0));
            l.transform(Point::new(300.0, 200.0), 1.7, 25.0);
            let moved = d.layer(id).unwrap().clone();
            d.remake(id, |_| {});
            let again = d.layer(id).unwrap();
            assert_eq!(moved.children().len(), again.children().len());
            for (a, b) in moved.children().iter().zip(again.children()) {
                assert!((a.xf.x - b.xf.x).abs() < 1e-6 && (a.xf.y - b.xf.y).abs() < 1e-6, "{name} {:?} {:?}", a.xf, b.xf);
                assert!((a.xf.rot - b.xf.rot).rem_euclid(360.0).min((b.xf.rot - a.xf.rot).rem_euclid(360.0)) < 1e-6);
                assert_eq!(a.id, b.id);
                let (Content::Shape(s), Content::Shape(t)) = (&a.content, &b.content) else { continue };
                assert!((s.w - t.w).abs() < 1e-6 && (s.h - t.h).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn words_on_a_note_stay() {
        let mut d = Document::new("", 1000, 1000, None);
        let (name, _, c) = craft_stock().into_iter().find(|s| s.1 == "貼り紙").unwrap();
        let l = c.folder(&mut d, name, "x");
        let id = l.id;
        d.screens[0].layers.push(l);
        let text = d.layer(id).unwrap().children().last().unwrap().clone();
        d.remake(id, |c| {
            if let Make::Note(n) = &mut c.make {
                (n.pin, n.rule) = (Pin::None, Rule::None);
            }
        });
        assert_eq!(d.layer(id).unwrap().children().last(), Some(&text));
    }
}
