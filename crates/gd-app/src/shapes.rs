//! 図形の合体・型抜きと、文字や図形を点で直せる形にする操作。

use eframe::egui::Ui;
use gd_core::{
    kurbo::{BezPath, Point, Rect, Shape as _},
    *,
};

use crate::{
    App,
    commands::Cmd,
    state::{Tab, Tool},
    widgets::*,
};

const JOINS: [(Join, &str, &str); 4] = [
    (Join::Add, "join-add", "合体して1つの図形にする"),
    (Join::Cut, "join-cut", "上の図形の形で、下の図形をくり抜く"),
    (Join::Overlap, "join-overlap", "重なった所だけ残す"),
    (Join::Exclude, "join-exclude", "重なった所を抜く"),
];

/// 線の形で表せる物か。部品は、写しや状態とのつながりが切れてしまうので含めない。
fn has_lines(l: &Layer) -> bool {
    match &l.content {
        Content::Text(t) => !t.text.trim().is_empty(),
        Content::Shape(_) => true,
        Content::Folder(f) => f.part.is_none() && l.children().iter().any(|c| c.visible) && l.children().iter().filter(|c| c.visible).all(has_lines),
        _ => false,
    }
}
/// フォルダの中で、一番上に見えている文字か図形。
fn top_leaf(l: &Layer) -> Option<&Layer> {
    if l.is_folder() { l.children().iter().rev().filter(|c| c.visible && !c.clip).find_map(top_leaf) } else { Some(l) }
}

impl Tab {
    pub fn can_join(&self) -> bool {
        let ids = self.doc.top_level(&self.sel);
        ids.len() > 1 && ids.iter().all(|&i| self.doc.layer(i).is_some_and(has_lines))
    }
    pub fn can_be_shape(&self, each: bool) -> bool {
        self.sel.iter().filter_map(|&i| self.doc.layer(i)).any(|l| match &l.content {
            Content::Text(t) => !t.text.trim().is_empty(),
            Content::Shape(s) => !each && s.kind != ShapeKind::Path,
            _ => false,
        })
    }
    /// 塗りと、塗りの基準にしている箱。
    fn paint_box(&mut self, l: &Layer) -> Option<(Fill, Rect)> {
        match &l.content {
            Content::Text(t) => Some((t.fill, self.renderer.layout(l.id, t).bounds)),
            Content::Shape(s) => Some((s.fill, s.rect())),
            _ => None,
        }
    }
}

/// レイヤーの中身を、`path`（レイヤーの座標）の形の図形にする。塗りは、元の箱での見え方を保つ。
pub(crate) fn become_shape(l: &mut Layer, path: &BezPath, fill: Fill, from: Rect) {
    let to = path.bounding_box();
    l.keep_mask(|l| {
        let m = l.xf.affine();
        l.content = Content::Shape(Shape { fill: fill.moved(from, to), ..Shape::from_path(path) });
        l.xf.pin(Point::ZERO, m * to.origin());
    });
}

impl App {
    pub fn run_shapes(&mut self, c: Cmd) {
        match c {
            Cmd::Join(j) => self.join(j),
            Cmd::ToShape(true) => self.to_letters(),
            _ => self.to_shape(),
        }
    }

    fn join(&mut self, how: Join) {
        let t = &mut self.tabs[self.cur];
        let ids = t.doc.top_level(&t.sel);
        if ids.iter().any(|&i| t.is_locked(i)) {
            return self.say("固定されている物が入っています。固定を外してから、もう一度選んでください".into());
        }
        let list: Vec<Layer> = ids.iter().filter_map(|&i| t.doc.layer(i).cloned()).collect();
        // 型抜きは下の物が、ほかは上の物が残って、形だけが変わる
        let keep = if how == Join::Cut { 0 } else { list.len() - 1 };
        let mine = &list[keep];
        let at = t.origin(mine.id);
        let lines: Option<Vec<BezPath>> = list.iter().map(|l| Some(gd_core::kurbo::Affine::translate(t.origin(l.id) - at) * t.renderer.outline(l)?)).collect();
        let Some(done) = lines.and_then(|l| how.of(&l)) else {
            return self.say("この形どうしは、うまく合わせられませんでした。少しずらすと、できることがあります".into());
        };
        if done.elements().is_empty() {
            let s = if how == Join::Cut {
                "全部くり抜かれて、何も残りません。上に重ねる図形を小さくしてください"
            } else {
                "重なっている所がないので、何も残りません"
            };
            return self.say(s.into());
        }
        let Some((fill, from)) = top_leaf(mine).cloned().and_then(|l| {
            let (fill, b) = t.paint_box(&l)?;
            // フォルダの中の物は、フォルダの座標（画面の座標）に直しておく
            Some((fill, if mine.is_folder() { l.xf.affine().transform_rect_bbox(b) } else { b }))
        }) else {
            return;
        };
        let looks = if mine.is_folder() && mine.effects == Effects::default() { top_leaf(mine).map(|l| l.effects.clone()) } else { None };
        let (id, name) = (mine.id, t.doc.layer_name(mine));
        let path = if mine.is_folder() { done } else { mine.xf.affine().inverse() * done };
        let masked = list.iter().any(|l| l.id != id && l.mask.is_some());
        let label = JOINS.iter().find(|j| j.0 == how).map_or("", |j| j.2);
        t.edit(label, None, |d| {
            list.iter().filter(|l| l.id != id).for_each(|l| drop(d.remove(l.id)));
            let Some(l) = d.layer_mut(id) else { return };
            become_shape(l, &path, fill, from);
            looks.into_iter().for_each(|e| l.effects = e);
            if matches!(mine.content, Content::Text(_)) {
                l.name = name;
            }
        });
        t.select(vec![id]);
        let s = match how {
            _ if masked => "1つの図形にしました。消しゴムなどで消した部分は、消す前の形で合わせています",
            Join::Add => "1つの図形にしました",
            Join::Cut => "上の図形の形で、くり抜きました",
            Join::Overlap => "重なった所だけを残しました",
            Join::Exclude => "重なった所を抜きました",
        };
        self.say_with(s.into(), "点で直す", Cmd::Tool(Tool::Pen));
    }

    /// 文字も図形も、それぞれ1つの、点で直せる図形にする。
    fn to_shape(&mut self) {
        let t = &mut self.tabs[self.cur];
        let mut todo: Vec<(Id, BezPath, Fill, Rect, Option<(f64, bool)>, String, Option<Dash>)> = vec![];
        for id in t.sel.clone() {
            let Some(l) = t.doc.layer(id).cloned() else { continue };
            let Some((fill, from)) = t.paint_box(&l) else { continue };
            match &l.content {
                Content::Text(x) => todo.push((id, t.renderer.layout(id, x).outline.clone(), fill, from, None, t.doc.layer_name(&l), None)),
                Content::Shape(s) if s.kind != ShapeKind::Path => {
                    todo.push((id, s.path(), fill, Rect::new(0.0, 0.0, s.w, s.h), s.line.map(|w| (w, s.closed)), l.name.clone(), s.dash))
                }
                _ => {}
            }
        }
        todo.retain(|t| !t.1.elements().is_empty());
        let text = todo.iter().any(|w| t.doc.layer(w.0).is_some_and(|l| matches!(l.content, Content::Text(_))));
        t.edit(if text { "文字を図形に変える" } else { "点で直せる形にする" }, None, |d| {
            for (id, path, fill, from, line, name, dash) in &todo {
                let Some(l) = d.layer_mut(*id) else { continue };
                become_shape(l, path, *fill, *from);
                l.name.clone_from(name);
                if let Content::Shape(s) = &mut l.content {
                    (s.line, s.dash) = (line.map(|l| l.0), *dash);
                }
            }
        });
        t.node = None;
        if t.sel.len() == 1 {
            self.set_tool(Tool::Pen);
            let s = if text {
                "文字を図形に変えました。点をドラッグすると、字の形を直せます"
            } else {
                "点をドラッグすると、形を直せます。線の途中を押すと、点を足せます"
            };
            return self.say_with(s.into(), "元に戻す", Cmd::Undo);
        }
        self.say_with("点で直せる形にしました。1つ選んでペンを使うと、点を直せます".into(), "元に戻す", Cmd::Undo);
    }

    /// 文字を1文字ずつの図形に分けて、フォルダにまとめる。縁取りや影は、重なり方が変わらないよう、フォルダに付ける。
    fn to_letters(&mut self) {
        let t = &mut self.tabs[self.cur];
        let texts: Vec<Layer> = t.sel.iter().filter_map(|&i| t.doc.layer(i)).filter(|l| matches!(l.content, Content::Text(_))).cloned().collect();
        let work: Vec<_> = texts.into_iter().filter_map(|l| if let Content::Text(x) = l.content.clone() { Some((t.renderer.layout(l.id, &x), l, x)) } else { None }).collect();
        t.edit("文字を1文字ずつに分ける", None, |d| {
            for (layout, l, x) in &work {
                let name = d.layer_name(l);
                let mut letters = vec![];
                for p in layout.pieces.iter().filter(|p| !p.path.elements().is_empty()) {
                    let mut new = Layer { xf: l.xf, name: x.text[p.range.clone()].to_owned(), ..Layer::new(d.new_id(), Content::Shape(Shape::default())) };
                    become_shape(&mut new, &p.path, p.color.map_or(x.fill, Fill::Solid), layout.bounds);
                    letters.push(new);
                }
                let Some(to) = d.layer_mut(l.id).filter(|_| !letters.is_empty()) else { continue };
                to.keep_mask(|to| to.content = Content::Folder(Folder::new(letters)));
                (to.name, to.xf) = (name, Xf::default());
                // 中身を1枚に重ねてから、縁取りや影を付ける
                if to.blend == BlendMode::PassThrough {
                    to.blend = BlendMode::Normal;
                }
            }
        });
        self.say_with("1文字ずつの図形に分けました。字をクリックすると、動かしたり、ペンで形を直したりできます".into(), "元に戻す", Cmd::Undo);
    }

    /// 図形や文字を2つ以上選んでいる時の、合わせ方のボタン。
    pub fn join_props(&mut self, ui: &mut Ui, run: &mut Option<Cmd>) {
        if !self.enabled(Cmd::Join(Join::Add)) {
            return;
        }
        section(ui, "形を合わせる", None, |ui| {
            for row in JOINS.chunks(2) {
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
                    for (j, icon, help) in row {
                        let name = match j {
                            Join::Add => "合体",
                            Join::Cut => "型抜き",
                            Join::Overlap => "重なりを残す",
                            Join::Exclude => "重なりを抜く",
                        };
                        if tip(icon_wide(ui, icon, name, w), Tip { name, help, ..Default::default() }).clicked() {
                            *run = Some(Cmd::Join(*j));
                        }
                    }
                });
            }
            note(ui, "型抜きは、上の図形の形で下の図形に穴を開けます。文字も、そのまま使えます。");
        });
    }
}
