//! 開いている作品と、画面の状態。

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui::{Pos2, Vec2, pos2};
use gd_core::{
    kurbo::{Affine, BezPath, Point, Rect},
    *,
};
use gd_export::Format;
use gd_render::{Raster, Renderer, Scene};
use gd_text::Fonts;
use serde::{Deserialize, Serialize};

use crate::{textedit::TextEditing, tiles::Tiles};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Region,
    Warp,
    Text,
    Shape,
    Pen,
    Brush,
    Eraser,
    Fill,
    Drop,
    Screen,
    Hand,
}

pub struct ToolInfo {
    pub tool: Tool,
    pub icon: &'static str,
    pub name: &'static str,
    pub help: &'static str,
    pub also: &'static str,
}

/// Noneは区切り線
#[rustfmt::skip]
pub const TOOLS: &[Option<ToolInfo>] = &[
    Some(ToolInfo { tool: Tool::Select, icon: "select", name: "選択", help: "クリックで選び、ドラッグで動かす。角をドラッグすると大きさが変わる。", also: "sai2の「移動」、Photoshopの「移動ツール」" }),
    Some(ToolInfo { tool: Tool::Region, icon: "region", name: "範囲選択", help: "ドラッグで囲む。囲んだ部分だけを残したり、消したりできる。", also: "sai2の「選択範囲」「投げ縄」、Photoshopの「選択ツール」「切り抜き」" }),
    Some(ToolInfo { tool: Tool::Warp, icon: "warp", name: "変形", help: "四隅や網目を引いて、絵の形を変える。なぞって少しずつ直すこともできる。", also: "sai2の「自由変形」、Photoshopの「自由な形に」「ワープ」「ゆがみ」" }),
    Some(ToolInfo { tool: Tool::Text, icon: "text", name: "文字", help: "クリックした場所に文字を置く。置いた文字は後から何度でも書き換えられる。", also: "sai2の「文字」" }),
    Some(ToolInfo { tool: Tool::Shape, icon: "shape", name: "図形", help: "ドラッグで四角や丸を描く。Shiftで正方形・正円。", also: "sai2の「図形」" }),
    Some(ToolInfo { tool: Tool::Pen, icon: "pen", name: "ペン", help: "クリックで点を置き、ドラッグで曲線にする。描いた後も、点を動かして直せる。", also: "sai2の「ペン入れレイヤー」、Illustrator・Photoshopの「ペンツール」" }),
    None,
    Some(ToolInfo { tool: Tool::Brush, icon: "brush", name: "ブラシ", help: "手で描く。描く場所がなければ、描画レイヤーが自動でできる。", also: "sai2の「ペン」「エアブラシ」" }),
    Some(ToolInfo { tool: Tool::Eraser, icon: "eraser", name: "消しゴム", help: "絵や文字の一部を消す。隠すだけなので、後から元に戻せる。", also: "sai2の「消しゴム」、Photoshopの「レイヤーマスク」" }),
    Some(ToolInfo { tool: Tool::Fill, icon: "fill", name: "塗り", help: "クリックした文字や図形を、今の色で塗る。", also: "sai2の「バケツ」" }),
    Some(ToolInfo { tool: Tool::Drop, icon: "drop", name: "スポイト", help: "クリックした場所の色を取る。文字や図形の道具なら、右クリックでも取れる。", also: "sai2の「スポイト」" }),
    None,
    Some(ToolInfo { tool: Tool::Screen, icon: "board", name: "画面", help: "何もない所をドラッグして、新しい画面（書き出す枠）を作る。", also: "Illustratorの「アートボード」" }),
    Some(ToolInfo { tool: Tool::Hand, icon: "hand", name: "表示移動", help: "ドラッグで表示位置を動かす。スペースキーを押している間だけでも使える。", also: "sai2の「スペース＋ドラッグ」" }),
];
pub fn tool_info(t: Tool) -> &'static ToolInfo {
    TOOLS.iter().flatten().find(|i| i.tool == t).expect("すべての道具が表にある")
}

#[rustfmt::skip]
pub const SHAPES: &[(&str, &str, ShapeKind, bool)] = &[
    (":rect", "四角", ShapeKind::Rect, false), (":round", "角丸", ShapeKind::Rect, true), (":ellipse", "円", ShapeKind::Ellipse, false),
    (":tri", "三角", ShapeKind::Triangle, false), (":star", "星", ShapeKind::Star, false),
];

/// カラーサークルで変える相手。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Fill,
    /// グラデーションや柄の、下の色
    Fill2,
    /// グラデーションの途中の色
    Mid(usize),
    Stroke(usize),
    Shadow,
    Glow,
    /// 内側の影
    Inner,
    /// 立体的な縁の、明るい所と暗い所
    Light,
    Shade,
    Rim,
    /// 内側の線
    Inline,
    /// 塗り分けた面の色
    Facet(usize),
    /// 文字の一部だけの色。本文での範囲
    Mark(usize, usize),
    /// 作り直せる飾りの色
    Craft(usize),
}

impl Target {
    pub fn get(self, l: &Layer) -> Option<Color> {
        match self {
            Target::Fill => l.fill_ref()?.first(),
            Target::Fill2 => match l.fill_ref()? {
                Fill::Gradient { b, .. } | Fill::Pattern { b, .. } => Some(*b),
                _ => None,
            },
            Target::Mid(i) => match l.fill_ref()? {
                Fill::Gradient { mid, .. } => mid.as_slice().get(i).map(|s| s.1),
                _ => None,
            },
            Target::Stroke(i) => l.effects.strokes.get(i).map(|s| s.color),
            Target::Shadow => l.effects.shadow.map(|s| s.color),
            Target::Glow => l.effects.glow.map(|g| g.color),
            Target::Inner => l.effects.inner.map(|s| s.color),
            Target::Rim => l.effects.rim.map(|r| r.color),
            Target::Inline => l.effects.inline.map(|i| i.color),
            Target::Facet(i) => l.effects.facets.as_ref()?.colors.get(i).copied(),
            Target::Light => l.effects.bevel.map(|b| b.light),
            Target::Shade => l.effects.bevel.map(|b| b.shade),
            Target::Mark(from, _) => match &l.content {
                Content::Text(t) => t.mark_at(from).color.or(t.fill.first()),
                _ => None,
            },
            Target::Craft(i) => l.craft()?.colors.get(i).copied(),
        }
    }
    pub fn set(self, l: &mut Layer, c: Color) {
        match self {
            Target::Fill if l.finish().is_some() => {
                if let Content::Finish(f) = &mut l.content {
                    f.recolor(c)
                }
            }
            Target::Fill => match l.fill_mut() {
                Some(Fill::Gradient { a, .. } | Fill::Pattern { a, .. }) => *a = c,
                Some(f) => *f = Fill::Solid(c),
                None => {}
            },
            Target::Fill2 => {
                if let Some(Fill::Gradient { b, .. } | Fill::Pattern { b, .. }) = l.fill_mut() {
                    *b = c;
                }
            }
            Target::Mid(i) => {
                if let Some(Fill::Gradient { mid, .. }) = l.fill_mut() {
                    let mut s = mid.as_slice().to_vec();
                    s.get_mut(i).into_iter().for_each(|s| s.1 = c);
                    *mid = gd_core::Stops::new(&s);
                }
            }
            Target::Stroke(i) => l.effects.strokes.get_mut(i).into_iter().for_each(|s| s.color = c),
            Target::Shadow => l.effects.shadow.iter_mut().for_each(|s| s.color = c),
            Target::Glow => l.effects.glow.iter_mut().for_each(|g| g.color = c),
            Target::Inner => l.effects.inner.iter_mut().for_each(|s| s.color = c),
            Target::Rim => l.effects.rim.iter_mut().for_each(|r| r.color = c),
            Target::Inline => l.effects.inline.iter_mut().for_each(|i| i.color = c),
            Target::Facet(i) => l.effects.facets.iter_mut().filter_map(|f| f.colors.get_mut(i)).for_each(|v| *v = c),
            Target::Light => l.effects.bevel.iter_mut().for_each(|b| b.light = c),
            Target::Shade => l.effects.bevel.iter_mut().for_each(|b| b.shade = c),
            Target::Mark(from, to) => {
                if let Content::Text(t) = &mut l.content {
                    t.set_mark(from..to, |m| m.color = Some(c));
                }
            }
            // 中身ごと作り直すので、`App::apply_color`で変える
            Target::Craft(_) => {}
        }
    }
    pub fn label(self, l: &Layer) -> String {
        match self {
            Target::Fill if l.finish().is_some_and(|f| f.kind == FinishKind::Tint) => "影の色".into(),
            Target::Fill2 if l.finish().is_some_and(|f| f.kind == FinishKind::Tint) => "光の色".into(),
            Target::Fill if l.finish().is_some_and(|f| f.kind == FinishKind::Map) => "暗い所の色".into(),
            Target::Fill2 if l.finish().is_some_and(|f| f.kind == FinishKind::Map) => "明るい所の色".into(),
            Target::Fill if l.finish().is_some_and(|f| f.kind.has_two()) => "黒い所の色".into(),
            Target::Fill2 if l.finish().is_some_and(|f| f.kind.has_two()) => "白い所の色".into(),
            Target::Fill if l.finish().is_some() => "効果の色".into(),
            Target::Fill if matches!(l.fill_ref(), Some(Fill::Gradient { .. })) => "塗り（上の色）".into(),
            Target::Fill if matches!(l.fill_ref(), Some(Fill::Pattern { .. })) => "塗り（柄の色）".into(),
            Target::Fill => "塗り".into(),
            Target::Fill2 => "塗り（下の色）".into(),
            Target::Mid(i) => format!("塗り（途中の色{}）", i + 1),
            Target::Stroke(i) => format!("縁取り {}", i + 1),
            Target::Shadow => "影".into(),
            Target::Glow => "光彩".into(),
            Target::Inner => "内側の影".into(),
            Target::Rim => "リムライト".into(),
            Target::Inline => "内側の線".into(),
            Target::Facet(i) => format!("面 {}", i + 1),
            Target::Light => "縁の明るい所".into(),
            Target::Shade => "縁の暗い所".into(),
            Target::Mark(..) => "選んだ文字".into(),
            Target::Craft(i) => l.craft().map(|c| crate::decor::color_name(&c.make, i)).unwrap_or_default(),
        }
    }
}

/// 作業台の見え方。
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// キャンバスの左上から見た、作業台の原点の位置
    pub x: f64,
    pub y: f64,
    /// 作品の1画素が、画面の何画素になるか
    pub zoom: f64,
    /// 度
    pub rot: f64,
    pub flip: bool,
    /// キャンバスの場所と大きさ、画面の細かさ
    pub origin: Pos2,
    pub size: Vec2,
    pub ppp: f64,
    /// 大きさが決まったら、この範囲を画面いっぱいに見せる
    pub fit: Option<Option<Id>>,
}

impl Default for View {
    fn default() -> Self {
        View { x: 0.0, y: 0.0, zoom: 1.0, rot: 0.0, flip: false, origin: Pos2::ZERO, size: Vec2::ZERO, ppp: 1.0, fit: Some(None) }
    }
}

impl View {
    pub fn affine(&self) -> Affine {
        let s = self.zoom / self.ppp;
        let mut t = (self.origin.x as f64 + self.x, self.origin.y as f64 + self.y);
        if self.rot == 0.0 {
            // 画素の境目を画面の画素に合わせ、等倍でぼやけないようにする
            t = ((t.0 * self.ppp).round() / self.ppp, (t.1 * self.ppp).round() / self.ppp);
        }
        Affine::translate(t) * Affine::rotate(self.rot.to_radians()) * Affine::scale_non_uniform(if self.flip { -s } else { s }, s)
    }
    pub fn to_doc(&self, p: Pos2) -> Point {
        self.affine().inverse() * Point::new(p.x as f64, p.y as f64)
    }
    pub fn to_screen(&self, p: Point) -> Pos2 {
        let q = self.affine() * p;
        pos2(q.x as f32, q.y as f32)
    }
    pub fn center(&self) -> Pos2 {
        self.origin + self.size / 2.0
    }
    /// `at`に見えている場所を動かさずに、見え方を変える。
    pub fn change(&mut self, at: Pos2, f: impl FnOnce(&mut View)) {
        let d = self.to_doc(at);
        f(self);
        self.zoom = self.zoom.clamp(0.02, 64.0);
        self.rot = (self.rot + 540.0).rem_euclid(360.0) - 180.0;
        let q = self.to_screen(d);
        self.x += (at.x - q.x) as f64;
        self.y += (at.y - q.y) as f64;
    }
    pub fn fit(&mut self, b: Rect) {
        let (w, h) = (self.size.x as f64, self.size.y as f64);
        (self.rot, self.flip) = (0.0, false);
        // 上に名前、下に「次にできること」を出す余裕を残す
        self.zoom = ((w - 56.0) / b.width()).min((h - 130.0) / b.height()).max(0.01) * self.ppp;
        // アイコンやドット絵の小さな画面は、窓の中で見やすい大きさまで広げる
        self.zoom = self.zoom.clamp(0.02, (640.0 / b.width().max(b.height())).max(4.0) * self.ppp.max(1.0));
        let s = self.zoom / self.ppp;
        self.x = w / 2.0 - b.center().x * s;
        self.y = h / 2.0 - b.center().y * s + 12.0;
    }
}

/// 「範囲選択」で囲んだ所。
#[derive(Clone)]
pub struct Region {
    /// 作業台の座標
    pub path: BezPath,
}

/// ペンで描きかけの線。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drawing {
    /// 1つ目の点だけを置いた所。作業台の座標で持ち、まだレイヤーにはしない
    First(Node),
    /// 続きを描いているレイヤー
    On(Id),
}

pub struct Tab {
    pub uid: u64,
    pub name: String,
    pub path: Option<PathBuf>,
    pub doc: Document,
    /// 開いた時の作品。したことを手順にする時に使う
    pub first: Document,
    pub history: History,
    pub sel: Vec<Id>,
    /// 何も選んでいない時の、作業中の画面
    pub screen: Id,
    /// 今の画面だけを見せる。UI素材の部品を、1つずつ作る時に使う
    pub solo: bool,
    /// くり返す模様の画面を、縦横に並べて見せる
    pub seam: bool,
    /// 表示を合わせた時の、画面と見せ方
    pub(crate) framed: Option<(Id, bool, bool)>,
    /// 中を編集している部品。選んだ物が入っている、一番内側の部品と同じになる
    pub inside: Option<Id>,
    /// 中を編集する間だけ、一覧で開いた部品
    opened: Vec<Id>,
    pub target: Target,
    /// 線を描き始めたか。最初の色を決めるのに使う
    pub drawn: bool,
    pub view: View,
    pub typing: Option<TextEditing>,
    pub region: Option<Region>,
    /// 処理や効果を掛ける前の絵を見せているか
    pub bare: bool,
    pub drawing: Option<Drawing>,
    /// ペンの線で選んでいる点
    pub node: Option<usize>,
    pub renderer: Renderer,
    /// 今見せている作品と、隠した所を薄く見せているレイヤー
    shown: Option<(Document, Option<Id>)>,
    pub scenes: Vec<(Id, Scene)>,
    /// 絵を描き直した回数
    pub(crate) drawn_times: u64,
    /// 小さな部品を拡大した時に見せる、細かい絵
    pub(crate) fine: Option<crate::fine::Fine>,
    pub tiles: Tiles,
    /// 最後に自動で控えた内容
    pub backed_up: Option<Document>,
    /// 前回の控えから戻した作品なら、その控え
    pub restored: Option<PathBuf>,
    /// この作品の、素材の書き出し先
    pub game_dir: Option<PathBuf>,
    /// この作品の、差分の書き出し先
    pub variant_dir: Option<PathBuf>,
    /// 作業の中の作品で、変えた書き出し先
    pub out_dir: Option<PathBuf>,
    /// 作業のフォルダ。作業の中の作品でなければNone
    pub work: Option<PathBuf>,
    /// レイヤーの一覧で、選んだ行が見えるように動かす
    pub reveal: bool,
}

/// 見せる画面。`solo`なら`screen`だけ。
pub fn shown(d: &Document, solo: bool, screen: Id) -> impl DoubleEndedIterator<Item = &Screen> + Clone {
    d.screens.iter().filter(move |s| !solo || s.id == screen)
}

impl Tab {
    pub fn new(uid: u64, name: &str, doc: Document, fonts: Arc<Fonts>) -> Self {
        Tab {
            uid,
            name: name.into(),
            path: None,
            screen: doc.screens[0].id,
            first: doc.clone(),
            doc,
            history: History::new(),
            sel: vec![],
            solo: false,
            seam: false,
            framed: None,
            inside: None,
            opened: vec![],
            target: Target::Fill,
            drawn: false,
            view: View::default(),
            typing: None,
            region: None,
            bare: false,
            drawing: None,
            node: None,
            renderer: Renderer::new(fonts),
            shown: None,
            scenes: vec![],
            drawn_times: 0,
            fine: None,
            tiles: Tiles::default(),
            backed_up: None,
            restored: None,
            game_dir: None,
            variant_dir: None,
            out_dir: None,
            work: None,
            reveal: false,
        }
    }

    /// 作品を変える。`key`が同じ間は、元に戻す時の1回にまとめる。
    pub fn edit(&mut self, label: &str, key: Option<&str>, f: impl FnOnce(&mut Document)) {
        self.bare = false;
        // 文字を打っている間の変更は、打ち終わった時に1回として記録する
        if self.typing.is_none() {
            self.history.record(&self.doc, label, key);
        }
        let before = (self.doc.has_links() || self.doc.has_slots() || self.doc.has_variants()).then(|| self.doc.clone());
        f(&mut self.doc);
        match before {
            Some(b) => self.sync(&b),
            None if self.doc.has_variants() => self.doc.settle_variants(&self.doc.clone()),
            None => {}
        }
        self.tidy();
    }
    /// `before`から変えた所を、連動する写しへ移す。`edit`を通さずに変えた時に呼ぶ。
    pub fn sync(&mut self, before: &Document) {
        let inside: Vec<Id> = self.inside.into_iter().chain(self.inside.into_iter().flat_map(|i| self.doc.ancestors(i))).collect();
        if self.doc.has_variants() {
            // 差分のフォルダでは、いつも1つだけを見せる
            self.doc.settle_variants(before);
        }
        self.doc.follow_edges(before);
        self.doc.sync(before, &inside);
    }
    /// `id`と連動している、ほかの部品。
    pub fn linked(&self, id: Id) -> Vec<Id> {
        let mut v = self.doc.linked_with(id);
        v.retain(|&i| i != id);
        v
    }
    /// 選んでいるものを1つずつ変える。
    pub fn edit_sel(&mut self, label: &str, key: Option<&str>, mut f: impl FnMut(&mut Layer)) {
        let ids = self.sel.clone();
        let key = key.map(|k| format!("{k}{ids:?}"));
        self.edit(label, key.as_deref(), |d| ids.iter().for_each(|&i| d.layer_mut(i).into_iter().for_each(&mut f)));
    }

    /// 文字の並べ方を変える。見た目の場所（左上の角）は動かさない。
    pub fn edit_text_in_place(&mut self, label: &str, f: impl Fn(&mut Text)) {
        let ids = self.sel.clone();
        let boxes: Vec<_> = ids.iter().map(|&i| self.doc.layer(i).cloned().and_then(|l| Some((self.renderer.local_box(&self.doc, &l)?, l.xf)))).collect();
        self.edit_sel(label, None, |l| {
            if let Content::Text(t) = &mut l.content {
                f(t);
            }
        });
        let before = self.doc.clone();
        for (i, old) in ids.into_iter().zip(boxes) {
            let (Some((b, xf)), Some(l)) = (old, self.doc.layer(i).cloned()) else { continue };
            if let Some(now) = self.renderer.local_box(&self.doc, &l)
                && let Some(l) = self.doc.layer_mut(i)
            {
                l.xf.pin(now.origin(), xf.affine() * b.origin());
            }
        }
        self.sync(&before);
    }

    /// なくなった物への参照を外す。
    pub fn tidy(&mut self) {
        let doc = &self.doc;
        self.sel.retain(|&i| doc.layer(i).is_some());
        if doc.screen(self.screen).is_none() {
            self.screen = doc.screens[0].id;
        }
        if self.inside.is_some_and(|i| !doc.is_part(i)) {
            self.inside = None;
        }
        // 「部品にする」をやり直した時など、選んでいた物が部品に入ることがある。その時は部品の方を選ぶ
        let mut sel = vec![];
        for u in self.sel.iter().map(|&i| self.unit(i)) {
            if !sel.contains(&u) {
                sel.push(u);
            }
        }
        if let Some(&last) = sel.last() {
            let around = self.doc.part_around(last);
            sel.retain(|&i| self.doc.part_around(i) == around);
            self.go_inside(around);
        }
        self.sel = sel;
        // 途中の色や縁取りを足したのを元に戻すと、変える相手がなくなる
        if self.one().is_some_and(|l| self.target.get(l).is_none() && l.fill_ref().is_some()) {
            self.target = Target::Fill;
        }
    }

    /// 今見せている画面。
    pub fn shown(&self) -> impl DoubleEndedIterator<Item = &Screen> + Clone {
        shown(&self.doc, self.solo, self.screen)
    }
    /// 作業台の座標の点にある、見えている画面。
    pub fn screen_at(&self, p: Point) -> Option<Id> {
        self.shown().rev().find(|s| s.rect().contains(p)).map(|s| s.id)
    }
    pub fn one(&self) -> Option<&Layer> {
        if let [id] = self.sel[..] { self.doc.layer(id) } else { None }
    }
    pub fn select(&mut self, ids: Vec<Id>) {
        if let Some(p) = ids.last().and_then(|&i| self.doc.place(i)) {
            self.screen = p.screen;
        }
        if let Some(&id) = ids.last() {
            self.go_inside(self.doc.part_around(id));
        }
        self.reveal = self.sel != ids;
        if self.reveal {
            self.node = None;
        }
        self.sel = ids;
        // 選び直したら、塗りから。前に選んだ物の縁取りや影を、変える相手のままにしない
        self.target = match self.one() {
            Some(l) if self.reveal || l.fill_ref().is_none() || self.target.get(l).is_none() => {
                if l.craft().is_some() {
                    Target::Craft(0)
                } else if l.fill_ref().is_some() || l.effects.strokes.is_empty() {
                    Target::Fill
                } else {
                    Target::Stroke(0)
                }
            }
            _ => self.target,
        };
    }

    /// 部品の中へ入る、または出る。選んでいる物は変えない。
    fn go_inside(&mut self, to: Option<Id>) {
        if self.inside == to {
            return;
        }
        self.inside = to;
        let mut path: Vec<Id> = to.into_iter().chain(to.into_iter().flat_map(|i| self.doc.ancestors(i))).collect();
        let doc = &mut self.doc;
        let mut open = |id: Id, v: bool| match doc.layer_mut(id).map(|l| &mut l.content) {
            Some(Content::Folder(f)) if f.open != v => {
                f.open = v;
                true
            }
            _ => false,
        };
        self.opened.retain(|&i| path.contains(&i) || !open(i, false));
        path.retain(|&i| open(i, true));
        self.opened.extend(path);
        // 状態の色が付いたままだと、中の色を直しにくい
        if let Some(p) = to.and_then(|i| self.doc.layer_mut(i)).and_then(Layer::part_mut) {
            p.state = State::Normal;
        }
    }
    /// フォルダを、レイヤーの一覧で開く・閉じる。
    pub fn set_open(&mut self, id: Id, v: bool) {
        if let Some(Content::Folder(f)) = self.doc.layer_mut(id).map(|l| &mut l.content) {
            f.open = v;
        }
    }
    pub fn enter(&mut self, part: Id) {
        if let Some(p) = self.doc.place(part).filter(|_| self.doc.is_part(part)) {
            self.screen = p.screen;
            self.sel.clear();
            self.go_inside(Some(part));
        }
    }
    /// 1つ外へ出て、今までいた部品を選ぶ。
    pub fn leave(&mut self) {
        if let Some(i) = self.inside {
            self.select(vec![i]);
        }
    }
    /// 押した葉のかわりに選ぶ物。部品の外から押せば部品、中にいれば中の物になる。
    pub fn unit(&self, id: Id) -> Id {
        let up = self.doc.ancestors(id);
        let here: Vec<Id> = self.inside.into_iter().chain(self.inside.into_iter().flat_map(|i| self.doc.ancestors(i))).collect();
        let from = up.iter().rposition(|a| here.contains(a)).map_or(0, |i| i + 1);
        up[from..].iter().copied().find(|&a| self.doc.is_part(a)).unwrap_or(id)
    }
    /// 囲んだ時やすべて選ぶ時に、1つとして数える物。部品は中身に分けない。
    pub fn units(&self) -> Vec<Id> {
        fn go(list: &[Layer], out: &mut Vec<Id>) {
            for l in list {
                if l.is_folder() && l.part().is_none() { go(l.children(), out) } else { out.push(l.id) }
            }
        }
        let mut out = vec![];
        match self.inside.and_then(|i| self.doc.layer(i)) {
            Some(l) => go(l.children(), &mut out),
            None => self.shown().for_each(|s| go(&s.layers, &mut out)),
        }
        out
    }
    /// 9スライスの角を保って、部品を画面座標の範囲`to`に伸ばす。
    pub fn stretch(&mut self, id: Id, to: Rect) {
        let Some(mut l) = self.doc.layer(id).cloned() else { return };
        let Some(from) = self.renderer.bounds(&self.doc, &l) else { return };
        let (r, doc) = (&mut self.renderer, &self.doc);
        l.stretch(from, to, &mut |l| r.bounds(doc, l));
        self.doc.layer_mut(id).into_iter().for_each(|old| *old = l.clone());
    }

    /// 自分か、入っているフォルダが固定・非表示か。
    pub fn is_locked(&self, id: Id) -> bool {
        std::iter::once(id).chain(self.doc.ancestors(id)).any(|i| self.doc.layer(i).is_some_and(|l| l.locked))
    }
    pub fn is_hidden(&self, id: Id) -> bool {
        std::iter::once(id).chain(self.doc.ancestors(id)).any(|i| self.doc.layer(i).is_some_and(|l| !l.visible))
    }

    /// 作業台の座標での外枠。
    pub fn bounds(&mut self, id: Id) -> Option<Rect> {
        let l = self.doc.layer(id)?;
        let o = self.doc.screen(self.doc.place(id)?.screen)?.origin();
        self.renderer.bounds(&self.doc, l).map(|b| b + o)
    }
    pub fn bounds_of(&mut self, ids: &[Id]) -> Option<Rect> {
        ids.iter().filter_map(|&i| self.bounds(i)).reduce(|a, b| a.union(b))
    }
    /// 作業台の座標での四隅（左上から時計回り）。傾いた物は傾いたまま。
    pub fn quad(&mut self, ids: &[Id]) -> Option<[Point; 4]> {
        let corners = |b: Rect| [Point::new(b.x0, b.y0), Point::new(b.x1, b.y0), Point::new(b.x1, b.y1), Point::new(b.x0, b.y1)];
        if let [id] = *ids
            && let Some(l) = self.doc.layer(id)
            && let Some(b) = self.renderer.local_box(&self.doc, l)
        {
            let m = Affine::translate(self.doc.screen(self.doc.place(id)?.screen)?.origin()) * l.xf.affine();
            return Some(corners(b).map(|p| m * p));
        }
        self.bounds_of(ids).map(corners)
    }

    /// 作業台の座標の点に見えている、一番上のレイヤー。
    pub fn hit(&mut self, p: Point) -> Option<Id> {
        // 細い線は、少し離れた所を押しても選べるようにする
        let slack = 4.0 * self.view.ppp / self.view.zoom;
        let touch = |r: &mut Renderer, d: &Document, l: &Layer, p: Point| {
            let thin = matches!(&l.content, Content::Shape(s) if s.line.is_some());
            r.hit(d, l, p)
                || (thin
                    && [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7), (-0.7, -0.7)]
                        .iter()
                        .any(|&(x, y)| r.hit(d, l, p + kurbo::Vec2::new(x, y) * slack)))
        };
        type Touch<'a> = &'a dyn Fn(&mut Renderer, &Document, &Layer, Point) -> bool;
        fn go(r: &mut Renderer, d: &Document, list: &[Layer], p: Point, touch: Touch) -> Option<Id> {
            for (i, l) in list.iter().enumerate().rev() {
                if !l.visible || l.locked || (l.is_folder() && r.hidden(l, p)) {
                    continue;
                }
                if l.is_folder() {
                    let [dx, dy] = gd_render::shift(l).map(f64::from);
                    if let Some(id) = go(r, d, l.children(), p - kurbo::Vec2::new(dx, dy), touch) {
                        return Some(id);
                    }
                    continue;
                }
                // クリッピングした物は、下地から外れた所には見えていない
                let base = l.clip.then(|| list[..i].iter().rev().find(|b| !b.clip)).flatten();
                if touch(r, d, l, p) && base.is_none_or(|b| b.is_folder() || r.hit(d, b, p)) {
                    return Some(l.id);
                }
            }
            None
        }
        let s = shown(&self.doc, self.solo, self.screen).rev().find(|s| s.rect().contains(p))?;
        go(&mut self.renderer, &self.doc, &s.layers, p - s.origin(), &touch)
    }

    /// 変わった所だけを描き直す準備をする。
    pub fn refresh(&mut self) {
        // 掛ける前の絵は、処理と効果を隠して描く
        let bare = self.bare.then(|| {
            let mut d = self.doc.clone();
            d.screens.iter_mut().flat_map(|s| &mut s.layers).for_each(|l| l.visit_mut(&mut |l| l.visible &= l.finish().is_none()));
            d
        });
        let doc = bare.as_ref().unwrap_or(&self.doc);
        if self.shown.as_ref().is_some_and(|(d, g)| d == doc && *g == self.renderer.ghost) {
            return;
        }
        let new: Vec<(Id, Scene)> = doc.screens.iter().map(|s| s.id).zip(self.renderer.scenes(doc)).collect();
        for (id, s) in &new {
            match self.scenes.iter().find(|(i, _)| i == id) {
                Some((_, old)) => self.tiles.invalidate(*id, s.changed(old)),
                None => self.tiles.invalidate(*id, Some([i32::MIN, i32::MIN, i32::MAX, i32::MAX])),
            }
        }
        self.scenes = new;
        self.drawn_times += 1;
        self.shown = Some((doc.clone(), self.renderer.ghost));
    }
    pub fn scene(&self, screen: Id) -> Option<&Scene> {
        self.scenes.iter().find(|(i, _)| *i == screen).map(|(_, s)| s)
    }
    /// 作業台の座標の点の色。
    pub fn color_at(&mut self, p: Point) -> Option<Color> {
        self.refresh();
        let s = self.shown().rev().find(|s| s.rect().contains(p))?;
        let q = p - s.origin();
        let [r, g, b, a] = self.scene(s.id)?.pixel(q.x.floor() as i32, q.y.floor() as i32);
        (a > 12).then_some(Color([r, g, b, 255]))
    }

    /// 新しい物を入れる場所。選んでいる物のすぐ上。
    pub fn anchor(&self) -> Place {
        match self.sel.last().and_then(|&i| self.doc.place(i)) {
            Some(p) if p.screen == self.screen => self.above(self.off_variant(p)),
            _ => {
                // 部品の中を編集している間は、その中に入れる
                let parent = self.inside.filter(|&i| self.sel.is_empty() && self.doc.place(i).is_some_and(|p| p.screen == self.screen));
                Place { screen: self.screen, parent, index: usize::MAX }
            }
        }
    }
    /// 差分の中に足すと、今の表情などが隠れてしまう。差分のフォルダの場所に直す。
    pub fn off_variant(&self, mut p: Place) -> Place {
        while let Some(up) = p.parent.filter(|&i| self.inside != Some(i) && self.doc.layer(i).is_some_and(Layer::is_variant)).and_then(|i| self.doc.place(i)) {
            p = up;
        }
        p
    }
    /// すぐ上の場所。クリッピングした物があれば、間に割り込まないよう、その上にする。
    pub fn above(&self, p: Place) -> Place {
        let list = match p.parent {
            Some(i) => self.doc.layer(i).map(Layer::children),
            None => self.doc.screen(p.screen).map(|s| &s.layers[..]),
        };
        let clipped = list.unwrap_or_default().iter().skip(p.index + 1).take_while(|l| l.clip).count();
        Place { index: p.index + 1 + clipped, ..p }
    }
    /// 作業台の座標での、レイヤーのある画面の原点。
    pub fn origin(&self, id: Id) -> kurbo::Vec2 {
        self.doc.place(id).and_then(|p| self.doc.screen(p.screen)).map_or(kurbo::Vec2::ZERO, Screen::origin)
    }
    /// 新しいレイヤーを足して選ぶ。
    pub fn add(&mut self, label: &str, content: Content, set: impl FnOnce(&mut Layer)) -> Id {
        let at = self.anchor();
        let id = self.doc.next_id;
        self.edit(label, None, |d| {
            let mut l = Layer::new(d.new_id(), content);
            set(&mut l);
            d.insert(at, l);
        });
        self.select(vec![id]);
        id
    }

    pub fn is_modified(&self) -> bool {
        self.history.is_modified()
    }
}

/// 色相・彩度・明度。灰色にしても色相を忘れないよう、色とは別に持つ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv {
    pub h: f64,
    pub s: f64,
    pub v: f64,
}
impl Hsv {
    pub fn color(self) -> Color {
        let f = |n: f64| {
            let k = (n + self.h / 60.0) % 6.0;
            ((self.v - self.v * self.s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
        };
        Color([f(5.0), f(3.0), f(1.0), 255])
    }
    pub fn update(&mut self, c: Color) {
        if self.color().0[..3] == c.0[..3] {
            return;
        }
        let [r, g, b] = [c.0[0], c.0[1], c.0[2]].map(|v| v as f64 / 255.0);
        let v = r.max(g).max(b);
        let d = v - r.min(g).min(b);
        if d > 0.0 {
            self.h = 60.0
                * if v == r {
                    ((g - b) / d).rem_euclid(6.0)
                } else if v == g {
                    (b - r) / d + 2.0
                } else {
                    (r - g) / d + 4.0
                };
        }
        if v > 0.0 {
            self.s = d / v;
        }
        self.v = v;
    }
}

/// ブラシ・消しゴムの設定。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrushSet {
    /// 作品の画素で数えた直径
    pub size: f64,
    /// 以下は0〜100
    pub opacity: f64,
    /// 縁のぼかし
    pub soft: f64,
    /// 手ブレを抑える強さ
    pub steady: f64,
    /// 筆圧で太さ・濃さを変える
    pub by_size: bool,
    pub by_flow: bool,
    /// 紙のざらつき
    pub grain: f64,
    /// 形のあるペン先。Noneは、ふつうの丸
    pub stamp: Option<gd_core::brush::Stamp>,
}
impl Default for BrushSet {
    fn default() -> Self {
        BrushSet { size: 14.0, opacity: 100.0, soft: 0.0, steady: 30.0, by_size: true, by_flow: false, grain: 0.0, stamp: None }
    }
}
impl BrushSet {
    /// 1段だけ大きさを変える。細い時は細かく、太い時は大きく動かす。
    pub fn step(&mut self, up: bool, most: f64) {
        let s = self.size.round();
        let unit = |s: f64| {
            if s < 10.0 {
                1.0
            } else if s < 40.0 {
                3.0
            } else {
                10.0
            }
        };
        self.size = if up { s + unit(s) } else { s - unit(s - 0.5) }.clamp(1.0, most);
    }
}
pub const BRUSH_MAX: f64 = 300.0;

/// 次に開いた時も覚えておく設定。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub dark: bool,
    pub labels: bool,
    /// レイヤーを左に置く（sai2に近い配置）
    pub layers_left: bool,
    /// プロパティとレイヤーの場所のうち、レイヤーの割合。Noneなら自動
    pub layers_part: Option<f32>,
    /// 「くわしい」
    pub pro: bool,
    pub sai: Option<PathBuf>,
    pub recent: Vec<PathBuf>,
    /// 作業のフォルダ。最後に触った物が先頭
    pub works: Vec<PathBuf>,
    /// 新しい作業を置く場所。Noneならピクチャの中
    pub work_dir: Option<PathBuf>,
    /// 全部の道具を出す作業
    pub all_tools: std::collections::BTreeSet<gd_core::work::Kind>,
    pub coach: crate::hub::Place,
    /// 案内を、手順だけの細い形にするか。いつも手前に出すか
    pub coach_slim: bool,
    pub coach_top: bool,
    pub coach_line_up: bool,
    pub font: Option<String>,
    pub export: ExportSettings,
    /// ゲームの素材の書き出し方
    pub game: gd_export::Options,
    /// 差分の書き出し方
    pub variants: gd_export::VariantOptions,
    /// 動く立ち絵の書き出し方
    pub motion: gd_export::MotionOptions,
    /// 動く立ち絵を、Webのゲーム用に書き出すか。その書き出し方
    pub for_web: bool,
    pub web: gd_export::WebOptions,
    /// 動くイベントCGの、Webのゲーム用と、動画の書き出し方
    pub cg_web: gd_export::WebOptions,
    pub clip: gd_export::ClipOptions,
    /// 作品ごとの、素材の書き出し先
    pub game_dirs: Vec<(PathBuf, PathBuf)>,
    pub backup_minutes: u32,
    pub brush: BrushSet,
    pub air: BrushSet,
    pub eraser: BrushSet,
    /// ドット絵の筆の大きさ。ますの数
    pub dot_size: u32,
    /// ブラシで「ふんわり」を選んでいるか
    pub use_air: bool,
    /// 見本帳から選んだブラシと、それを使っているか。`rub`は消しゴム
    pub picked: Option<crate::brushes::Picked>,
    pub use_picked: bool,
    pub rub: Option<crate::brushes::Picked>,
    pub use_rub: bool,
    /// ブラシごとに、選んだ時の設定と、変えた後の設定
    pub kept: std::collections::BTreeMap<String, (BrushSet, BrushSet)>,
    pub guides: GuideSet,
    /// まとめて加工の書き出し方
    pub batch: crate::batch::BatchSet,
    /// 変形の道具
    pub warp: crate::warp::WarpSet,
    /// 範囲選択の形（0:四角 1:丸 2:自由）と、縁のぼかし
    pub region_shape: usize,
    pub region_soft: f64,
    /// ペンの線の太さ。塗る形を描く時は使わない
    pub line_width: f64,
    pub line_fill: bool,
    /// 筆圧を、WinTabという古い方式で受け取る。Windows Inkを切っている人のため
    pub wintab: bool,
    pub keys: crate::keys::Keys,
    /// 窓を最大化して使っているか。次に開く時も同じにする
    pub maximized: bool,
    /// 新規作成で、前に使った物
    pub starts: Vec<crate::start::Recent>,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            dark: true,
            labels: true,
            layers_left: false,
            layers_part: None,
            pro: false,
            sai: None,
            recent: vec![],
            works: vec![],
            work_dir: None,
            all_tools: Default::default(),
            coach: Default::default(),
            coach_slim: false,
            coach_top: false,
            coach_line_up: true,
            font: None,
            export: ExportSettings::default(),
            game: Default::default(),
            game_dirs: vec![],
            variants: Default::default(),
            motion: Default::default(),
            for_web: true,
            web: Default::default(),
            cg_web: gd_export::WebOptions { percent: 75, ..Default::default() },
            clip: Default::default(),
            backup_minutes: 3,
            brush: BrushSet::default(),
            air: BrushSet { size: 80.0, opacity: 60.0, soft: 100.0, steady: 0.0, by_size: false, by_flow: true, ..Default::default() },
            eraser: BrushSet { size: 40.0, steady: 0.0, ..Default::default() },
            dot_size: 1,
            use_air: false,
            picked: None,
            use_picked: false,
            rub: None,
            use_rub: false,
            kept: Default::default(),
            guides: Default::default(),
            batch: Default::default(),
            warp: Default::default(),
            region_shape: 0,
            region_soft: 0.0,
            line_width: 6.0,
            line_fill: false,
            wintab: false,
            keys: Default::default(),
            maximized: true,
            starts: vec![],
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportSettings {
    pub format: Format,
    /// 長い方の辺。Noneは元の大きさ
    pub long_side: Option<u32>,
    pub dir: Option<PathBuf>,
}
impl Default for ExportSettings {
    fn default() -> Self {
        ExportSettings { format: Format::Png, long_side: None, dir: None }
    }
}

impl Settings {
    pub fn load(dir: &Path) -> Self {
        std::fs::read(dir.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self, dir: &Path) {
        let _ = std::fs::create_dir_all(dir);
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(dir.join("settings.json"), b);
        }
    }
    pub fn remember(&mut self, p: &Path) {
        self.recent.retain(|r| r != p);
        self.recent.insert(0, p.to_owned());
        self.recent.truncate(12);
    }
    pub fn remember_work(&mut self, p: &Path) {
        self.works.retain(|r| r != p);
        self.works.insert(0, p.to_owned());
    }
    pub fn work_base(&self) -> PathBuf {
        self.work_dir.clone().unwrap_or_else(|| crate::dialogs::pictures_dir().unwrap_or_default().join("グラフィックソフト"))
    }
}

/// 小さな見本の絵。中身が同じ間は作り直さない。
#[derive(Default)]
pub struct Thumbs {
    pub layers: HashMap<(u64, Id), (Arc<Raster>, eframe::egui::TextureHandle)>,
    pub named: HashMap<String, eframe::egui::TextureHandle>,
    pub parts: HashMap<(u64, Id), (Scene, eframe::egui::TextureHandle)>,
    /// 9スライスで伸ばした見本
    pub stretched: Option<(u64, Layer, Option<eframe::egui::TextureHandle>)>,
    /// 今の絵で試した、効果の見本
    pub tries: crate::finishes::Tries,
    pub moods: crate::moods::MoodTries,
}

/// ガイド線の引き方と、見せるかどうか。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuideSet {
    pub show: bool,
    pub margin: f64,
    pub columns: u32,
    /// 列と列の間
    pub gap: f64,
}
impl Default for GuideSet {
    fn default() -> Self {
        GuideSet { show: true, margin: 40.0, columns: 3, gap: 20.0 }
    }
}
