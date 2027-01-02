//! 作品・画面・レイヤー。

use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use kurbo::{Affine, BezPath, Cap, Join, PathEl, Point, Rect, Shape as _, StrokeOpts, Vec2};
use serde::{Deserialize, Serialize};

use crate::{Bend, BlendMode, Bones, Cells, Cg, Color, Dash, Effects, Fill, Finish, Made, Mark, Motion, Nine, Part, Role, Tile};

pub type Id = u64;

/// 置いた絵の画素。中身は書き換えず、更新の時は新しい`Asset`に差し替える。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// 元のキャンバスでの左上の位置。PSDのレイヤーは絵のある範囲だけを持つため
    #[serde(default)]
    pub origin: [i32; 2],
    #[serde(default)]
    pub source: Option<Source>,
    /// 一部を透明にした絵なら、そのやり方と元の画素
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<crate::Cutout>,
    /// 変形した絵なら、その仕方と元の絵。元の画素は、中の絵が持つ
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warp: Option<crate::Warped>,
    /// アルファを掛けていないRGBA8
    #[serde(skip)]
    pub pixels: Arc<Vec<u8>>,
}

impl PartialEq for Asset {
    fn eq(&self, o: &Self) -> bool {
        // 変形の仕方が変われば、画素も新しくなる
        Arc::ptr_eq(&self.pixels, &o.pixels) && self.origin == o.origin && self.name == o.name && self.source == o.source && self.cut == o.cut
    }
}

/// 元のファイル。上書き保存されたら読み直す。
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Source {
    pub path: PathBuf,
    /// PSDの中のレイヤー。Noneなら1枚の絵として置いたもの
    #[serde(default)]
    pub layer: Option<String>,
}

impl Asset {
    pub fn rect(&self) -> Rect {
        let [x, y] = self.origin.map(f64::from);
        Rect::new(x, y, x + self.width as f64, y + self.height as f64)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub next_id: Id,
    pub screens: Vec<Screen>,
    #[serde(default)]
    pub assets: BTreeMap<Id, Arc<Asset>>,
}

/// 書き出す枠。Illustratorのアートボードにあたる。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub id: Id,
    pub name: String,
    /// 作業台の上での左上の位置
    pub pos: [i32; 2],
    pub width: u32,
    pub height: u32,
    /// Noneは透明
    pub background: Option<Color>,
    /// 印刷する物なら、その細かさと塗り足し
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub print: Option<Print>,
    /// 動く立ち絵にするなら、その設定
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<Motion>,
    /// 動くイベントCGにするなら、その設定
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cg: Option<Cg>,
    /// 位置を揃えるための線
    #[serde(default, skip_serializing_if = "Guides::is_empty")]
    pub guides: Guides,
    /// 継ぎ目なくくり返す模様の、1ます分。端からはみ出した物は、反対の端から続く
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wrap: bool,
    /// UI素材の部品なら、その種類
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piece: Option<crate::work::PieceKind>,
    /// 配る所の決まりに合わせて作る、スタンプの1枚
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stamp: bool,
    /// 先頭が一番下
    pub layers: Vec<Layer>,
}

/// ガイド線。画面の左上からの位置で持つ。書き出す絵には入らない。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Guides {
    /// 縦の線
    pub x: Vec<f64>,
    /// 横の線
    pub y: Vec<f64>,
}
impl Guides {
    pub const NONE: Guides = Guides { x: vec![], y: vec![] };
    pub fn is_empty(&self) -> bool {
        self.x.is_empty() && self.y.is_empty()
    }
}

/// 印刷のための情報。画面の大きさは、いつも画素で持つ。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Print {
    /// 1インチ（25.4mm）あたりの画素の数
    pub dpi: f64,
    /// 塗り足し（mm）。紙を切る時のずれに備えて、仕上がりの外側に足す幅。画面の大きさに含む
    pub bleed: f64,
    /// 本の表紙を、裏表紙と続けて作る時の、背の幅（mm）。画面の真ん中にある
    #[serde(default, skip_serializing_if = "no_spine")]
    pub spine: f64,
}
fn no_spine(v: &f64) -> bool {
    *v == 0.0
}
impl Print {
    pub fn px(&self, mm: f64) -> f64 {
        mm / 25.4 * self.dpi
    }
    pub fn mm(&self, px: f64) -> f64 {
        px * 25.4 / self.dpi
    }
}

impl Screen {
    /// 塗り足しを除いた、紙を切った後の四角。塗り足しがなければNone。
    pub fn trim(&self) -> Option<Rect> {
        let p = self.print.filter(|p| p.bleed > 0.0)?;
        let r = self.rect().inset(-p.px(p.bleed));
        (r.x1 > r.x0 && r.y1 > r.y0).then_some(r)
    }
    /// 背の範囲。続きの表紙でなければNone。
    pub fn spine(&self) -> Option<Rect> {
        let p = self.print.filter(|p| p.spine > 0.0)?;
        let (r, half) = (self.rect(), p.px(p.spine) / 2.0);
        Some(Rect::new(r.center().x - half, r.y0, r.center().x + half, r.y1))
    }
    pub fn rect(&self) -> Rect {
        let [x, y] = self.pos.map(f64::from);
        Rect::new(x, y, x + self.width as f64, y + self.height as f64)
    }
    pub fn origin(&self) -> Vec2 {
        Vec2::new(self.pos[0] as f64, self.pos[1] as f64)
    }
}

/// 位置・回転・拡大。局所座標から画面座標へ移す。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Xf {
    pub x: f64,
    pub y: f64,
    /// 度。時計回り
    #[serde(default)]
    pub rot: f64,
    #[serde(default = "one")]
    pub sx: f64,
    #[serde(default = "one")]
    pub sy: f64,
}
fn one() -> f64 {
    1.0
}

impl Default for Xf {
    fn default() -> Self {
        Xf { x: 0.0, y: 0.0, rot: 0.0, sx: 1.0, sy: 1.0 }
    }
}

impl Xf {
    pub fn at(x: f64, y: f64) -> Self {
        Xf { x, y, ..Default::default() }
    }
    pub fn affine(&self) -> Affine {
        Affine::translate((self.x, self.y)) * Affine::rotate(self.rot.to_radians()) * Affine::scale_non_uniform(self.sx, self.sy)
    }
    /// 局所座標の点`local`が画面座標の`target`に来るように動かす。
    pub fn pin(&mut self, local: Point, target: Point) {
        let d = target - self.affine() * local;
        self.x += d.x;
        self.y += d.y;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// 文字。局所座標の原点は、横書きなら1行目の上端、縦書きなら1列目の右端。
/// そろえの基準が原点に来るので、書き換えても基準の側が動かない。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub text: String,
    pub font: String,
    pub weight: u16,
    pub size: f64,
    pub fill: Fill,
    #[serde(default)]
    pub align: Align,
    #[serde(default)]
    pub vertical: bool,
    /// 文字の大きさに対する行の高さ
    pub line_height: f64,
    /// 文字の大きさに対する字間
    #[serde(default)]
    pub spacing: f64,
    /// 前から順に並ぶ。重ならない
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ruby: Vec<Ruby>,
    /// 一部の文字だけの見た目。前から順に並び、重ならない
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
    #[serde(default, skip_serializing_if = "Bend::is_flat")]
    pub bend: Bend,
    /// 線で組む文字にする時の、組み方
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bones: Option<Bones>,
}

impl Default for Text {
    fn default() -> Self {
        Text {
            text: String::new(),
            font: String::new(),
            weight: 400,
            size: 40.0,
            fill: Fill::Solid(Color::BLACK),
            align: Align::Start,
            vertical: false,
            line_height: 1.25,
            spacing: 0.0,
            ruby: vec![],
            marks: vec![],
            bend: Bend::default(),
            bones: None,
        }
    }
}

/// ふりがな。`start`から`end`は、本文でのバイトの位置。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ruby {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

impl Text {
    /// 本文を`old`から書き換えた後に呼び、ルビと一部だけの見た目を、元の文字に付いて行かせる。
    pub fn follow(&mut self, old: &str) {
        let new = &self.text;
        if (self.ruby.is_empty() && self.marks.is_empty()) || old == new {
            return;
        }
        let head = old.char_indices().zip(new.chars()).find(|((_, a), b)| a != b).map_or(old.len().min(new.len()), |((i, _), _)| i);
        let tail = old[head..].chars().rev().zip(new[head..].chars().rev()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
        // 書き換わった範囲。前の本文では`head..was`、今は`head..now`
        let (was, now) = (old.len() - tail, new.len() - tail);
        let fix = |start: &mut usize, end: &mut usize| {
            if *end <= head {
                return true;
            }
            if *start < head && *end <= was {
                *end = head;
            } else {
                if *start >= head {
                    *start = (*start).max(was) - was + now;
                }
                *end = (*end).max(was) - was + now;
            }
            *start < *end
        };
        self.ruby.retain_mut(|r| fix(&mut r.start, &mut r.end));
        // 選んで打ち直した文字は、元の見た目を受け継ぐ
        let heir = Some(self.mark_at(head)).filter(|m| was > head && m.start <= head && m.end >= was);
        self.marks.retain_mut(|m| fix(&mut m.start, &mut m.end));
        if let Some(h) = heir.filter(|_| now > head) {
            self.set_mark(head..now, |m| *m = h);
        }
    }
    pub fn ruby_of(&self, start: usize, end: usize) -> Option<&str> {
        self.ruby.iter().find(|r| (r.start, r.end) == (start, end)).map(|r| r.text.as_str())
    }
    /// ルビを付ける。空なら外す。重なる物は置き換える。
    pub fn set_ruby(&mut self, start: usize, end: usize, text: &str) {
        self.ruby.retain(|r| r.end <= start || r.start >= end);
        if !text.is_empty() && start < end {
            let i = self.ruby.iter().take_while(|r| r.start < start).count();
            self.ruby.insert(i, Ruby { start, end, text: text.to_owned() });
        }
    }
    /// 続いた漢字の範囲。ルビを付ける候補にする。
    pub fn kanji(&self) -> Vec<std::ops::Range<usize>> {
        let is = |c: char| matches!(c, '々' | '〆' | '〇' | 'ヶ' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}');
        let mut out: Vec<std::ops::Range<usize>> = vec![];
        for (i, c) in self.text.char_indices().filter(|(_, c)| is(*c)) {
            match out.last_mut() {
                Some(r) if r.end == i => r.end += c.len_utf8(),
                _ => out.push(i..i + c.len_utf8()),
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeKind {
    Rect,
    Ellipse,
    Triangle,
    Star,
    /// ペンで描いた線。形は`nodes`が持つ
    Path,
    /// 数字から作る形。作り方は`made`が持つ
    Made,
}

/// ペンで描いた線の点。位置は図形の箱に対する割合（0〜1）なので、箱の大きさを変えると一緒に伸びる。
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub at: [f64; 2],
    /// 曲がり方を決めるつまみ。`at`からの差で、[0, 0]なら真っすぐ
    #[serde(default)]
    pub before: [f64; 2],
    #[serde(default)]
    pub after: [f64; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub kind: ShapeKind,
    pub w: f64,
    pub h: f64,
    /// 四角の角の丸み
    #[serde(default)]
    pub radius: f64,
    pub fill: Fill,
    /// 線の太さ。Noneなら中を塗る
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<Node>,
    /// 最後の点と最初の点をつなぐ
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// 穴や、離れた部分。どれも閉じた線で、位置は`nodes`と同じ持ち方
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<Vec<Node>>,
    /// 線だけの時の、点線
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<Dash>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<Made>,
}

impl Default for Shape {
    fn default() -> Self {
        Shape { kind: ShapeKind::Rect, w: 1.0, h: 1.0, radius: 0.0, fill: Fill::None, line: None, nodes: vec![], closed: false, more: vec![], dash: None, made: None }
    }
}

impl Shape {
    /// 塗る所の輪郭。線だけの時は、線の太さを付けた形になる。
    pub fn outline(&self) -> BezPath {
        let path = self.path();
        let Some(w) = self.line else { return path };
        if let Some(d) = self.dash {
            return d.outline(&path, w.max(0.1));
        }
        let join = if self.kind == ShapeKind::Path || self.radius > 0.0 { Join::Round } else { Join::Miter };
        let style = kurbo::Stroke::new(w.max(0.1)).with_join(join).with_miter_limit(4.0).with_caps(Cap::Round);
        kurbo::stroke(path.iter(), &style, &StrokeOpts::default(), 0.02)
    }
    /// 大きさを`k`倍にする。
    pub fn scale(&mut self, k: f64) {
        (self.w, self.h, self.radius) = (self.w * k, self.h * k, self.radius * k);
        self.line.iter_mut().for_each(|w| *w *= k);
        self.made.iter_mut().for_each(|m| m.scale(k));
        self.fill.scale(k);
    }
    /// 線の太さを含めた箱
    pub fn rect(&self) -> Rect {
        let r = Rect::new(0.0, 0.0, self.w, self.h);
        self.line.map_or(r, |w| r.inflate(w / 2.0, w / 2.0))
    }

    /// 局所座標の点から、箱に合った線を作る。返す点は、箱の左上の位置。
    pub fn set_nodes(&mut self, nodes: &[Node], closed: bool) -> Point {
        let mut parts = self.parts();
        parts.resize(parts.len().max(1), vec![]);
        parts[0] = nodes.to_vec();
        self.set_parts(&parts, closed)
    }
    /// 離れた部分や穴も含めて、線をまとめて置き換える。2つ目からは、いつも閉じた線になる。
    pub fn set_parts(&mut self, parts: &[Vec<Node>], closed: bool) -> Point {
        let (nodes, more) = parts.split_first().map_or((&[][..], &[][..]), |(a, b)| (&a[..], b));
        (self.kind, self.closed) = (ShapeKind::Path, closed);
        let b = more.iter().map(|m| nodes_path(m, true).bounding_box()).fold(nodes_path(nodes, closed).bounding_box(), |a, b| a.union(b));
        let b = if nodes.is_empty() { Rect::ZERO } else { b };
        // 真横や真縦の線でも、割合で表せるだけの大きさを残す
        (self.w, self.h) = (b.width().max(1.0), b.height().max(1.0));
        let fit = |n: &Node| Node { at: [n.at[0] - b.x0, n.at[1] - b.y0], ..*n }.scaled(1.0 / self.w, 1.0 / self.h);
        self.nodes = nodes.iter().map(fit).collect();
        self.more = more.iter().map(|m| m.iter().map(fit).collect()).collect();
        b.origin()
    }
    /// 線の並びから作る。穴のある形や、離れた部分のある形も作れる。
    pub fn from_path(p: &BezPath) -> Shape {
        let mut parts: Vec<(Vec<Node>, bool)> = vec![];
        for e in p.elements() {
            let last = parts.last_mut();
            match (*e, last) {
                (PathEl::MoveTo(a), _) => parts.push((vec![Node::corner(a)], false)),
                (PathEl::ClosePath, Some(l)) => {
                    // 始まりと同じ場所へ戻っている時は、点を1つにする
                    let (first, end) = (l.0[0], l.0[l.0.len() - 1]);
                    if l.0.len() > 1 && (first.point() - end.point()).hypot() < 1e-6 {
                        l.0.pop();
                        l.0[0].before = end.before;
                    }
                    l.1 = true;
                }
                (e, Some(l)) => {
                    let from = l.0.last_mut().expect("最初の点がある");
                    let (c0, c1, to) = match e {
                        PathEl::QuadTo(q, b) => (from.point().lerp(q, 2.0 / 3.0), b.lerp(q, 2.0 / 3.0), b),
                        PathEl::CurveTo(c0, c1, b) => (c0, c1, b),
                        PathEl::LineTo(b) | PathEl::MoveTo(b) => (from.point(), b, b),
                        PathEl::ClosePath => continue,
                    };
                    let (a, b) = (c0 - from.point(), c1 - to);
                    from.after = [a.x, a.y];
                    l.0.push(Node { before: [b.x, b.y], ..Node::corner(to) });
                }
                _ => {}
            }
        }
        parts.retain(|p| p.0.len() > 1);
        let mut s = Shape::default();
        if !parts.is_empty() {
            let (nodes, closed) = parts.remove(0);
            let all: Vec<Vec<Node>> = [nodes].into_iter().chain(parts.into_iter().map(|p| p.0)).collect();
            s.set_parts(&all, closed || all.len() > 1);
        }
        s
    }
    /// 局所座標での点。
    pub fn nodes(&self) -> Vec<Node> {
        self.nodes.iter().map(|n| n.scaled(self.w, self.h)).collect()
    }
    /// 局所座標での、線ごとの点。先頭が`nodes`で、続きが穴や離れた部分。
    pub fn parts(&self) -> Vec<Vec<Node>> {
        let real = |m: &Vec<Node>| m.iter().map(|n| n.scaled(self.w, self.h)).collect();
        if self.nodes.is_empty() { vec![] } else { [&self.nodes].into_iter().chain(&self.more).map(real).collect() }
    }

    pub fn path(&self) -> BezPath {
        let (w, h) = (self.w, self.h);
        let poly = |pts: Vec<Point>| {
            let mut p = BezPath::new();
            for (i, q) in pts.into_iter().enumerate() {
                if i == 0 { p.move_to(q) } else { p.line_to(q) }
            }
            p.close_path();
            p
        };
        match self.kind {
            ShapeKind::Rect if self.radius <= 0.0 => Rect::new(0.0, 0.0, w, h).to_path(0.01),
            ShapeKind::Rect => Rect::new(0.0, 0.0, w, h).to_rounded_rect(self.radius.min(w / 2.0).min(h / 2.0)).to_path(0.01),
            ShapeKind::Ellipse => crate::join::closed(&kurbo::Ellipse::new((w / 2.0, h / 2.0), (w / 2.0, h / 2.0), 0.0).to_path(0.01)),
            ShapeKind::Path => {
                let mut p = nodes_path(&self.nodes(), self.closed);
                for m in &self.more {
                    let m: Vec<Node> = m.iter().map(|n| n.scaled(w, h)).collect();
                    p.extend(nodes_path(&m, true).elements().iter().copied());
                }
                p
            }
            ShapeKind::Made => self.made.map(|m| m.path(w, h)).unwrap_or_default(),
            ShapeKind::Triangle => poly(vec![Point::new(w / 2.0, 0.0), Point::new(w, h), Point::new(0.0, h)]),
            ShapeKind::Star => {
                // 正五角の星を、箱いっぱいに広げる
                let raw: Vec<Point> = (0..10)
                    .map(|i| {
                        let (r, a) = (if i % 2 == 0 { 1.0 } else { 0.46 }, (i as f64 * 36.0 - 90.0).to_radians());
                        Point::new(r * a.cos(), r * a.sin())
                    })
                    .collect();
                let b = raw.iter().fold(Rect::from_points(raw[0], raw[0]), |b, &p| b.union_pt(p));
                poly(raw.iter().map(|p| Point::new((p.x - b.x0) / b.width() * w, (p.y - b.y0) / b.height() * h)).collect())
            }
        }
    }
}

impl Node {
    pub fn corner(p: Point) -> Self {
        Node { at: [p.x, p.y], ..Default::default() }
    }
    fn scaled(&self, w: f64, h: f64) -> Self {
        let k = |v: [f64; 2]| [v[0] * w, v[1] * h];
        Node { at: k(self.at), before: k(self.before), after: k(self.after) }
    }
    pub fn point(&self) -> Point {
        Point::new(self.at[0], self.at[1])
    }
    pub fn before(&self) -> Point {
        self.point() + Vec2::new(self.before[0], self.before[1])
    }
    pub fn after(&self) -> Point {
        self.point() + Vec2::new(self.after[0], self.after[1])
    }
}

/// 点をつないだ線。つまみのない所は真っすぐになる。
pub fn nodes_path(nodes: &[Node], closed: bool) -> BezPath {
    let mut p = BezPath::new();
    let Some(first) = nodes.first() else { return p };
    p.move_to(first.point());
    let last = if closed && nodes.len() > 1 { Some(first) } else { None };
    for (a, b) in nodes.iter().zip(nodes[1..].iter().chain(last)) {
        if a.after == [0.0; 2] && b.before == [0.0; 2] { p.line_to(b.point()) } else { p.curve_to(a.after(), b.before(), b.point()) }
    }
    if nodes.len() == 1 {
        p.line_to(first.point());
    }
    if last.is_some() {
        p.close_path();
    }
    p
}

/// 一部を隠す覆い。元の絵はそのまま残る。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mask {
    /// 隠す濃さ。0で見え、255で隠れる。画素は別のファイルに保存する
    #[serde(skip)]
    pub hide: Arc<Cells<1>>,
    /// マスクの画素から、レイヤーの土台の座標へ
    pub at: Affine,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    /// 先頭が一番下
    pub children: Vec<Layer>,
    #[serde(default = "yes")]
    pub open: bool,
    /// レイヤーを分けて置いたPSD
    #[serde(default)]
    pub psd: Option<PathBuf>,
    /// PSDの中のフォルダとしての名前。更新の時の照合に使う
    #[serde(default)]
    pub psd_key: Option<String>,
    /// 部品なら、その設定
    #[serde(default)]
    pub part: Option<Part>,
    /// 中身を1つだけ見せる（差分）
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub one: bool,
    /// 中身を作り直せる飾りなら、その作り方
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub craft: Option<Box<crate::Craft>>,
}
impl Folder {
    pub fn new(children: Vec<Layer>) -> Self {
        Folder { children, open: true, psd: None, psd_key: None, part: None, one: false, craft: None }
    }
}
fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Content {
    Image {
        asset: Id,
        /// 角を保って伸ばした時の大きさ
        #[serde(default)]
        nine: Option<Nine>,
    },
    Text(Text),
    Shape(Shape),
    /// ブラシで描いた絵。局所座標の1が1画素
    Paint {
        #[serde(skip)]
        px: Arc<Cells<4>>,
    },
    /// 下にある絵の全体に掛ける仕上げ。自分の形はない
    Finish(Finish),
    Folder(Folder),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: Id,
    /// 空なら、中身から自動で名前を付ける
    #[serde(default)]
    pub name: String,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "one")]
    pub opacity: f64,
    #[serde(default)]
    pub blend: BlendMode,
    /// Photoshopの「塗り」。sai2のPSDでは不透明度にまとめる
    #[serde(default = "one")]
    pub fill: f64,
    /// Photoshopの「透明シェイプレイヤー」がオンの計算をする
    #[serde(default)]
    pub ps_alpha: bool,
    #[serde(default)]
    pub clip: bool,
    #[serde(default)]
    pub xf: Xf,
    #[serde(default)]
    pub effects: Effects,
    /// 素材として書き出す時のファイル名（拡張子なし）。Noneなら書き出さない
    #[serde(default)]
    pub export: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<Mask>,
    /// 連動する部品の中で、対になる物どうしが持つ同じ番号
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<Id>,
    /// 差分のフォルダの中で、切り替えに入れずにいつも見せる
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep: bool,
    /// 動く立ち絵での役割
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// 拡大しても、画素の角をぼかさない（ドット絵）
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub crisp: bool,
    pub content: Content,
}

/// レイヤーの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub screen: Id,
    pub parent: Option<Id>,
    pub index: usize,
}

impl Layer {
    pub fn new(id: Id, content: Content) -> Self {
        let blend = if matches!(content, Content::Folder(_)) { BlendMode::PassThrough } else { BlendMode::Normal };
        Layer {
            id,
            name: String::new(),
            visible: true,
            locked: false,
            opacity: 1.0,
            blend,
            fill: 1.0,
            ps_alpha: false,
            clip: false,
            xf: Xf::default(),
            effects: Effects::default(),
            export: None,
            mask: None,
            twin: None,
            keep: false,
            role: None,
            crisp: false,
            content,
        }
    }

    pub fn children(&self) -> &[Layer] {
        match &self.content {
            Content::Folder(f) => &f.children,
            _ => &[],
        }
    }
    pub fn children_mut(&mut self) -> Option<&mut Vec<Layer>> {
        match &mut self.content {
            Content::Folder(f) => Some(&mut f.children),
            _ => None,
        }
    }
    pub fn is_folder(&self) -> bool {
        matches!(self.content, Content::Folder(_))
    }
    /// 自分の位置がなく、マスクを画面の座標で持つ物か。
    pub fn floats(&self) -> bool {
        matches!(self.content, Content::Folder(_) | Content::Finish(_))
    }
    pub fn finish(&self) -> Option<&Finish> {
        if let Content::Finish(f) = &self.content { Some(f) } else { None }
    }

    pub fn fill_mut(&mut self) -> Option<&mut Fill> {
        match &mut self.content {
            Content::Text(t) => Some(&mut t.fill),
            Content::Shape(s) => Some(&mut s.fill),
            Content::Finish(f) if f.kind.has_color() => Some(&mut f.fill),
            _ => None,
        }
    }
    pub fn fill_ref(&self) -> Option<&Fill> {
        match &self.content {
            Content::Text(t) => Some(&t.fill),
            Content::Shape(s) => Some(&s.fill),
            Content::Finish(f) if f.kind.has_color() => Some(&f.fill),
            _ => None,
        }
    }

    /// 使っている絵の番号。柄に使っている物も含む。
    pub fn asset(&self) -> Option<Id> {
        if let Content::Image { asset, .. } = self.content { Some(asset) } else { self.fill_ref()?.asset() }
    }
    pub fn asset_mut(&mut self) -> Option<&mut Id> {
        match &mut self.content {
            Content::Image { asset, .. } => Some(asset),
            Content::Text(Text { fill, .. }) | Content::Shape(Shape { fill, .. }) => match fill {
                Fill::Pattern { tile: Tile::Image(id), .. } => Some(id),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn paint(&self) -> Option<&Arc<Cells<4>>> {
        if let Content::Paint { px } = &self.content { Some(px) } else { None }
    }

    /// マスクの土台の座標から、画面座標へ。文字や図形の大きさを変えると、マスクも一緒に伸びる。
    fn mask_base(&self, xf: &Xf) -> Affine {
        let size = match &self.content {
            Content::Folder(_) | Content::Finish(_) => return Affine::IDENTITY,
            Content::Text(t) => (t.size, t.size),
            Content::Shape(s) => (s.w, s.h),
            _ => (1.0, 1.0),
        };
        xf.affine() * Affine::scale_non_uniform(size.0.max(1e-6), size.1.max(1e-6))
    }
    /// 今の場所と大きさでの、マスクの土台の座標から、画面座標へ。
    pub fn mask_ground(&self) -> Affine {
        self.mask_base(&self.xf)
    }
    /// マスクの画素から、画面座標へ。
    pub fn mask_affine(&self) -> Option<Affine> {
        self.mask_affine_at(&self.xf)
    }
    /// レイヤーを`xf`に置いた時の、マスクの画素から画面座標へ。
    pub fn mask_affine_at(&self, xf: &Xf) -> Option<Affine> {
        self.mask.as_ref().map(|m| self.mask_base(xf) * m.at)
    }
    /// 新しいマスク。拡大して見せているレイヤーでも、粗くならない細かさにする。
    pub fn new_mask(&self) -> Mask {
        let m = if self.floats() {
            Affine::IDENTITY
        } else {
            let k = (self.xf.sx * self.xf.sy).abs().sqrt().max(1.0);
            self.xf.affine() * Affine::scale(1.0 / k)
        };
        Mask { hide: Arc::default(), at: self.mask_base(&self.xf).inverse() * m }
    }
    /// 形や大きさを変えても、マスクは画面の上の同じ場所に残す。
    pub fn keep_mask(&mut self, f: impl FnOnce(&mut Layer)) {
        let was = self.mask_affine();
        f(self);
        let base = self.mask_base(&self.xf);
        if let (Some(m), Some(mask)) = (was, &mut self.mask) {
            mask.at = base.inverse() * m;
        }
    }
    /// フォルダと仕上げには自分の位置がないので、マスクだけを動かす。
    pub(crate) fn move_mask(&mut self, m: Affine) {
        if self.floats()
            && let Some(mask) = &mut self.mask
        {
            mask.at = m * mask.at;
        }
    }

    /// 自分と中身を順に訪ねる。
    pub fn visit(&self, f: &mut impl FnMut(&Layer)) {
        f(self);
        self.children().iter().for_each(|c| c.visit(f));
    }
    pub fn visit_mut(&mut self, f: &mut impl FnMut(&mut Layer)) {
        f(self);
        if let Some(c) = self.children_mut() {
            c.iter_mut().for_each(|c| c.visit_mut(f));
        }
    }

    /// 中身ごと動かす。
    pub fn translate(&mut self, d: Vec2) {
        self.visit_mut(&mut |l| {
            if !l.is_folder() {
                l.xf.x += d.x;
                l.xf.y += d.y;
            }
            if let Content::Folder(Folder { craft: Some(c), .. }) = &mut l.content {
                (c.at.x, c.at.y) = (c.at.x + d.x, c.at.y + d.y);
            }
            l.move_mask(Affine::translate(d));
        });
    }
}

fn find(list: &[Layer], id: Id) -> Option<&Layer> {
    list.iter().find_map(|l| if l.id == id { Some(l) } else { find(l.children(), id) })
}
fn find_mut(list: &mut [Layer], id: Id) -> Option<&mut Layer> {
    for l in list {
        if l.id == id {
            return Some(l);
        }
        if let Some(c) = l.children_mut()
            && let Some(r) = find_mut(c, id)
        {
            return Some(r);
        }
    }
    None
}
fn place_in(list: &[Layer], id: Id, screen: Id, parent: Option<Id>) -> Option<Place> {
    list.iter().enumerate().find_map(|(index, l)| if l.id == id { Some(Place { screen, parent, index }) } else { place_in(l.children(), id, screen, Some(l.id)) })
}

impl Document {
    pub fn new(name: &str, width: u32, height: u32, background: Option<Color>) -> Self {
        let screen = Screen {
            id: 1,
            name: name.into(),
            pos: [0, 0],
            width,
            height,
            background,
            print: None,
            motion: None,
            cg: None,
            guides: Default::default(),
            wrap: false,
            piece: None,
            stamp: false,
            layers: vec![],
        };
        Document { next_id: 2, screens: vec![screen], assets: BTreeMap::new() }
    }

    pub fn new_id(&mut self) -> Id {
        self.next_id += 1;
        self.next_id - 1
    }

    pub fn screen(&self, id: Id) -> Option<&Screen> {
        self.screens.iter().find(|s| s.id == id)
    }
    pub fn screen_mut(&mut self, id: Id) -> Option<&mut Screen> {
        self.screens.iter_mut().find(|s| s.id == id)
    }
    pub fn layer(&self, id: Id) -> Option<&Layer> {
        self.screens.iter().find_map(|s| find(&s.layers, id))
    }
    pub fn layer_mut(&mut self, id: Id) -> Option<&mut Layer> {
        self.screens.iter_mut().find_map(|s| find_mut(&mut s.layers, id))
    }
    pub fn place(&self, id: Id) -> Option<Place> {
        self.screens.iter().find_map(|s| place_in(&s.layers, id, s.id, None))
    }
    /// 外側のフォルダから順に並べた、`id`を含むフォルダ
    pub fn ancestors(&self, id: Id) -> Vec<Id> {
        let mut out = vec![];
        let mut cur = self.place(id).and_then(|p| p.parent);
        while let Some(p) = cur {
            out.insert(0, p);
            cur = self.place(p).and_then(|p| p.parent);
        }
        out
    }

    pub fn list_mut(&mut self, screen: Id, parent: Option<Id>) -> Option<&mut Vec<Layer>> {
        match parent {
            None => self.screen_mut(screen).map(|s| &mut s.layers),
            Some(p) => self.layer_mut(p)?.children_mut(),
        }
    }
    pub fn remove(&mut self, id: Id) -> Option<Layer> {
        let p = self.place(id)?;
        Some(self.list_mut(p.screen, p.parent)?.remove(p.index))
    }
    pub fn insert(&mut self, at: Place, layer: Layer) -> bool {
        let Some(list) = self.list_mut(at.screen, at.parent) else { return false };
        list.insert(at.index.min(list.len()), layer);
        true
    }

    /// `id`を`target`のすぐ上（`above`）か下、またはフォルダの中へ移す。自分の中へは移せない。
    pub fn move_layer(&mut self, id: Id, target: Id, to: MoveTo) -> bool {
        if id == target || self.ancestors(target).contains(&id) || self.place(target).is_none() {
            return false;
        }
        if to == MoveTo::Inside && !self.layer(target).is_some_and(Layer::is_folder) {
            return false;
        }
        let from = self.place(id).map(|p| p.screen);
        let Some(mut layer) = self.remove(id) else { return false };
        let at = self.place(target).expect("移す先は消えていない");
        // 別の画面へ移す時は、作業台の上での見た目の位置を保つ
        if let (Some(a), Some(b)) = (from.and_then(|s| self.screen(s)), self.screen(at.screen)) {
            layer.translate(a.origin() - b.origin());
        }
        let place = match to {
            MoveTo::Above => Place { index: at.index + 1, ..at },
            MoveTo::Below => at,
            MoveTo::Inside => Place { parent: Some(target), index: usize::MAX, ..at },
        };
        self.insert(place, layer)
    }

    /// 番号を振り直した写しを作る。
    pub fn duplicate(&mut self, layer: &Layer) -> Layer {
        let mut c = layer.clone();
        let mut names = vec![];
        c.visit_mut(&mut |l| {
            l.id = self.next_id;
            self.next_id += 1;
            // 同じ名前のままだと、書き出した時に片方が消える
            if let Some(name) = &mut l.export {
                *name = self.keep_or_free_name(name, &names);
                names.push(name.clone());
            }
        });
        c
    }

    /// 選んだものをフォルダにまとめ、フォルダの番号を返す。
    pub fn group(&mut self, ids: &[Id]) -> Option<Id> {
        let ids = self.top_level(ids);
        let top = self.place(*ids.last()?)?;
        // まとめる物のうち、同じ場所で下にある分だけ位置が詰まる
        let shift = ids.iter().filter(|&&i| self.place(i).is_some_and(|p| p.screen == top.screen && p.parent == top.parent && p.index < top.index)).count();
        let children: Vec<Layer> = ids.iter().filter_map(|&i| self.remove(i)).collect();
        let id = self.new_id();
        let folder = Layer::new(id, Content::Folder(Folder::new(children)));
        self.insert(Place { index: top.index - shift, ..top }, folder);
        Some(id)
    }

    /// フォルダを外し、中身の番号を返す。
    pub fn ungroup(&mut self, id: Id) -> Option<Vec<Id>> {
        let at = self.place(id)?;
        if !self.layer(id)?.is_folder() {
            return None;
        }
        let Content::Folder(f) = self.remove(id)?.content else { return None };
        let ids = f.children.iter().map(|l| l.id).collect();
        self.list_mut(at.screen, at.parent)?.splice(at.index..at.index, f.children);
        Some(ids)
    }

    /// 選んだもののうち、ほかの選んだフォルダに含まれるものを除き、下から順に並べる。
    pub fn top_level(&self, ids: &[Id]) -> Vec<Id> {
        let mut out = vec![];
        fn walk(list: &[Layer], ids: &[Id], out: &mut Vec<Id>) {
            for l in list {
                if ids.contains(&l.id) { out.push(l.id) } else { walk(l.children(), ids, out) }
            }
        }
        self.screens.iter().for_each(|s| walk(&s.layers, ids, &mut out));
        out
    }

    /// 使われていない絵を捨てる（保存の時に使う）。
    pub fn used_assets(&self) -> BTreeMap<Id, Arc<Asset>> {
        let mut used = BTreeMap::new();
        for s in &self.screens {
            for l in &s.layers {
                l.visit(&mut |l| {
                    if let Some(asset) = l.asset()
                        && let Some(a) = self.assets.get(&asset)
                    {
                        used.insert(asset, a.clone());
                    }
                });
            }
        }
        used
    }

    /// `old`と共有していない画素の量（バイト）。元に戻すための控えの大きさを見積もる。
    pub fn bytes_apart(&self, old: &Document) -> usize {
        type Pixels<'a> = (Option<&'a Cells<4>>, Option<&'a Cells<1>>);
        fn collect(d: &Document) -> BTreeMap<Id, Pixels<'_>> {
            fn walk<'a>(list: &'a [Layer], out: &mut BTreeMap<Id, Pixels<'a>>) {
                for l in list {
                    if l.paint().is_some() || l.mask.is_some() {
                        out.insert(l.id, (l.paint().map(|p| &**p), l.mask.as_ref().map(|m| &*m.hide)));
                    }
                    walk(l.children(), out);
                }
            }
            let mut out = BTreeMap::new();
            d.screens.iter().for_each(|s| walk(&s.layers, &mut out));
            out
        }
        let before = collect(old);
        let drawn: usize = collect(self)
            .into_iter()
            .map(|(id, (p, m))| {
                let (bp, bm) = before.get(&id).copied().unwrap_or_default();
                p.map_or(0, |p| p.bytes_apart(bp)) + m.map_or(0, |m| m.bytes_apart(bm))
            })
            .sum();
        let placed: usize = self.assets.iter().filter(|(id, a)| old.assets.get(id).is_none_or(|o| !Arc::ptr_eq(&o.pixels, &a.pixels))).map(|(_, a)| a.pixels.len()).sum();
        // 透明にする前の画素。初めて透明にした時は、前の絵と共有している
        let raw = |(id, a): (&Id, &Arc<Asset>)| {
            let flat = a.flat();
            let was = old.assets.get(id).map(|o| [&o.pixels, &o.flat().pixels, o.raw()]);
            let new = |p: &Arc<Vec<u8>>| if was.is_some_and(|w| w.iter().any(|o| Arc::ptr_eq(o, p))) { 0 } else { p.len() };
            let warp = a.warp.as_ref().map_or(0, |_| new(&flat.pixels));
            Some(warp + flat.cut.as_ref().map_or(0, |c| new(&c.raw)))
        };
        let placed = placed + self.assets.iter().filter_map(raw).sum::<usize>();
        drawn + placed
    }

    /// 画面に出す名前。
    pub fn layer_name(&self, l: &Layer) -> String {
        if !l.name.is_empty() {
            return l.name.clone();
        }
        match &l.content {
            Content::Image { asset, .. } => self.assets.get(asset).map_or("絵".into(), |a| a.name.clone()),
            Content::Text(t) => {
                let s: String = t.text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(20).collect();
                if s.is_empty() { "文字".into() } else { s }
            }
            Content::Shape(s) => match s.kind {
                ShapeKind::Rect if s.radius > 0.0 => "角丸",
                ShapeKind::Rect => "四角",
                ShapeKind::Ellipse => "円",
                ShapeKind::Triangle => "三角",
                ShapeKind::Star => "星",
                ShapeKind::Path if s.closed => "ペンで描いた形",
                ShapeKind::Path => "ペンで描いた線",
                ShapeKind::Made => s.made.map_or("図形", |m| m.kind.name()),
            }
            .into(),
            Content::Paint { .. } => "描いた絵".into(),
            Content::Finish(f) => f.kind.name().into(),
            Content::Folder(f) => match &f.part {
                None => "フォルダ".into(),
                Some(p) => {
                    let kind = if p.states.is_some() { "ボタン" } else { "部品" };
                    // 中の文字で呼び分ける
                    let mut label = None;
                    l.visit(&mut |l| {
                        if let Content::Text(t) = &l.content {
                            label.get_or_insert_with(|| t.text.split_whitespace().collect::<String>());
                        }
                    });
                    match label.filter(|s| !s.is_empty()) {
                        Some(s) => format!("{kind}「{}」", s.chars().take(10).collect::<String>()),
                        None => kind.into(),
                    }
                }
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveTo {
    Above,
    Below,
    Inside,
}
