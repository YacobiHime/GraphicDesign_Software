//! キャンバス。押す・引く・選ぶ、の動きと、枠やつまみの表示。

mod dots;
mod paint;
mod pen;
mod region;

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Event, EventFilter, IMEPurpose, Id as WId, ImeEvent, Key, Modifiers, Order, PointerButton, Pos2, Rect as SRect, Sense, Shape as Draw,
    Stroke as Pen, StrokeKind, Ui, output::IMEOutput, pos2, vec2,
};
use gd_core::{
    kurbo::{Affine, Point, Rect, Vec2},
    *,
};

use crate::{
    App,
    commands::{self, Cmd},
    state::{Drawing, Region, SHAPES, Tool},
    textedit::{Next, TextEditing, text_of},
    theme::{bold, font, pal},
    widgets::{Tip, icon_text, sized_icon, tip, twice},
};

pub fn canvas_id() -> WId {
    WId::unique("canvas")
}

pub struct Drag {
    /// 始める前の作品。動かすたびに、ここから作り直す
    before: Document,
    start: Point,
    from: Pos2,
    moved: bool,
    kind: Kind,
}

enum Kind {
    Pan {
        x: f64,
        y: f64,
    },
    Spin {
        rot: f64,
        angle: f64,
    },
    Move {
        ids: Vec<Id>,
        box0: Rect,
        others: Vec<Rect>,
        click: Option<Id>,
    },
    /// `at`はつまみの場所（0〜1）
    Resize {
        ids: Vec<Id>,
        at: (f64, f64),
        grab: Vec2,
    },
    Turn {
        ids: Vec<Id>,
        center: Point,
        angle: f64,
        rot: f64,
    },
    /// ガイド線
    Guide(crate::guides::Held),
    Band {
        keep: Vec<Id>,
        else_select: Option<Id>,
        area: Option<Rect>,
    },
    Shape {
        id: Option<Id>,
    },
    Screen {
        id: Option<Id>,
    },
    MoveScreen {
        id: Id,
        box0: Rect,
        others: Vec<Rect>,
    },
    /// 仕上げの、光や影の中心。`way`なら、光の向き
    Spot {
        id: Id,
        way: bool,
        grab: Vec2,
    },
    /// 9スライスの線。左・上・右・下の順
    Slice {
        id: Id,
        side: usize,
    },
    Caret,
    Brush(Box<paint::Stroke>),
    /// 変形の道具
    Warp(Box<crate::warp::Grab>),
    BrushSize {
        from: f64,
    },
    Region {
        old: Option<Region>,
        /// 囲みの中を押したので、囲みを動かす
        inside: bool,
        pts: Vec<Point>,
    },
    /// ペンで点を置く
    Pen {
        old: Option<Drawing>,
        node: usize,
        closing: bool,
    },
    /// ペンの線の点を動かす。`base`は、点を足した後の作品
    Node {
        grab: pen::Grab,
        base: Option<Document>,
    },
}

/// つまみの場所。角と辺を交互に、左上から時計回り。
const HANDLES: [(f64, f64); 8] = [(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (1.0, 0.5), (1.0, 1.0), (0.5, 1.0), (0.0, 1.0), (0.0, 0.5)];
/// 「画面いっぱい」とみなす割合
const FULL: f64 = 0.98;

pub fn lerp(q: &[Point; 4], u: f64, v: f64) -> Point {
    let top = q[0].lerp(q[1], u);
    top.lerp(q[3].lerp(q[2], u), v)
}
fn rect_from(a: Point, b: Point, square: bool) -> Rect {
    let mut d = b - a;
    if square {
        let m = d.x.abs().max(d.y.abs());
        d = Vec2::new(m.copysign(d.x), m.copysign(d.y));
    }
    Rect::from_points(a, a + d)
}
/// 縦横の割合が`w`：`h`の四角。
fn rect_like(a: Point, b: Point, w: f64, h: f64) -> Rect {
    let d = b - a;
    let k = (d.x.abs() / w).max(d.y.abs() / h);
    Rect::from_points(a, a + Vec2::new((w * k).copysign(d.x), (h * k).copysign(d.y)))
}
fn angle(c: Pos2, p: Pos2) -> f64 {
    ((p.y - c.y) as f64).atan2((p.x - c.x) as f64).to_degrees()
}

impl App {
    pub fn set_tool(&mut self, t: Tool) {
        self.finish_typing();
        self.tool = t;
        self.hover = None;
        self.leave_tools();
    }
    /// 使っていない道具の、途中の物を片付ける。
    fn leave_tools(&mut self) {
        let Some(t) = self.tabs.get_mut(self.cur) else { return };
        if self.tool != Tool::Region {
            t.region = None;
        }
        if self.tool != Tool::Pen {
            (t.drawing, t.node) = (None, None);
        }
        self.back &= self.tool == Tool::Eraser;
    }

    pub fn canvas(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let rect = ui.available_rect_before_wrap();
        ui.painter().rect_filled(rect, 0.0, p.canvas);
        let id = canvas_id();
        let res = ui.interact(rect, id, Sense::click_and_drag());
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, "キャンバス"));
        let ctx = ui.ctx().clone();
        {
            let t = &mut self.tabs[self.cur];
            // パネルを隠した時などに、絵が画面の上で動かないようにする
            let shift = t.view.origin - rect.min;
            if t.view.size != egui::Vec2::ZERO {
                (t.view.x, t.view.y) = (t.view.x + shift.x as f64, t.view.y + shift.y as f64);
            }
            (t.view.origin, t.view.size, t.view.ppp) = (rect.min, rect.size(), ctx.pixels_per_point() as f64);
            if let Some(what) = t.view.fit.take() {
                let b = what.and_then(|i| t.doc.screen(i).map(Screen::rect)).or_else(|| {
                    // 模様を並べている時は、まわりの分も入れる
                    let around = |s: &Screen| if t.seam && s.wrap && t.solo { s.rect().inflate(s.width as f64, s.height as f64) } else { s.rect() };
                    t.shown().map(around).reduce(|a, b| a.union(b))
                });
                b.into_iter().for_each(|b| t.view.fit(b));
            }
        }
        // ほかに文字を打つ場所がなければ、キー操作はキャンバスが受け取る
        let free = self.dialog.is_none() && !egui::Popup::is_any_open(&ctx);
        ctx.memory_mut(|m| {
            if free && (m.focused().is_none() || (res.is_pointer_button_down_on() && !m.has_focus(id))) {
                m.request_focus(id);
            }
            if m.has_focus(id) {
                m.set_focus_lock_filter(id, EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true });
            }
        });
        // 窓やメニューを閉じたキーが、続けてキャンバスにも効かないよう、前の描画の時の状態で決める
        let focused = self.keys_ready && ctx.memory(|m| m.has_focus(id)) && self.dialog.is_none();
        if focused {
            self.keys(&ctx);
            // 最後の作品を、キーで閉じることもある
            if self.tabs.is_empty() {
                return;
            }
        }
        self.pointer(ui, &res, focused);
        if self.tabs.is_empty() {
            return;
        }
        self.leave_tools();
        self.sync_warp();

        let back = self.tool == Tool::Eraser && self.back && self.dialog.is_none();
        let t = &mut self.tabs[self.cur];
        t.renderer.ghost = t.one().filter(|l| back && l.mask.is_some()).map(|l| l.id);
        t.refresh();
        t.sharpen(&self.fonts);
        let q = ui.painter_at(rect);
        {
            let t = &mut self.tabs[self.cur];
            t.tiles.begin();
            let mut fine = t.fine.take();
            fine.iter_mut().for_each(|f| f.tiles.begin());
            for s in crate::state::shown(&t.doc, t.solo, t.screen) {
                if let Some((_, scene)) = t.scenes.iter().find(|(i, _)| *i == s.id) {
                    let (tiles, scene, k) = match &mut fine {
                        Some(f) => {
                            let k = f.k();
                            (&mut f.tiles, &f.scene, k)
                        }
                        None => (&mut t.tiles, scene, 1),
                    };
                    if t.seam && s.wrap && (t.solo || t.doc.screens.len() == 1) {
                        let (w, h) = (s.width as f64, s.height as f64);
                        for (x, y) in (-1..2).flat_map(|y| (-1..2).map(move |x| (x, y))).filter(|a| *a != (0, 0)) {
                            tiles.draw(&ctx, &q, &t.view, s, kurbo::Vec2::new(x as f64 * w, y as f64 * h), scene, k);
                        }
                    }
                    tiles.draw(&ctx, &q, &t.view, s, kurbo::Vec2::ZERO, scene, k);
                }
            }
            t.tiles.end();
            fine.iter_mut().for_each(|f| f.tiles.end());
            t.fine = fine;
        }
        self.work = rect;
        self.dot_grid(&q);
        self.dim_outside(ui, &q);
        crate::slots::hints(&self.tabs[self.cur], &q);
        self.check_marks(&q);
        self.overlay(ui, &q);
        self.typing_overlay(ui, &q, focused);
        self.context_menu(&res);
        self.task_bar(ui, rect);
        self.region_bar(ui, rect);
        self.trail(ui, rect);
        self.coach(ui, rect);
    }

    // ---- キー

    fn keys(&mut self, ctx: &egui::Context) {
        let (events, time) = ctx.input(|i| (i.events.clone(), i.time));
        for e in &events {
            if self.tabs.is_empty() {
                return;
            }
            let t = &mut self.tabs[self.cur];
            if let Some(ed) = &mut t.typing {
                if let Event::Key { key, pressed: true, modifiers, .. } = e
                    && ed.preedit.is_none()
                    && (modifiers.command || key.name().len() > 1 && key.name().starts_with('F'))
                    && !matches!(key, Key::A | Key::Z | Key::Y | Key::Enter | Key::Home | Key::End | Key::Backspace | Key::Delete)
                    && !matches!(key, Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown)
                    && let Some(c) = self.set.keys.find(*key, *modifiers)
                {
                    self.run(c, ctx);
                    continue;
                }
                let fonts = self.fonts.clone();
                let Some(text) = text_of(&mut t.doc, ed.id) else { continue };
                let was = (ed.caret, ed.anchor, text.text.len());
                let old = if text.ruby.is_empty() && text.marks.is_empty() { None } else { Some(text.text.clone()) };
                // 変換中の文字は、確定する直前に1度消える。その間も、大きさや色を覚えておく
                let ends = matches!(e, Event::Ime(ImeEvent::Preedit { text, .. }) if text.is_empty());
                let look = ed.preedit.as_ref().filter(|_| ends).map(|r| text.mark_at(r.start)).filter(|m| m.end > 0);
                let from = ed.range().start;
                let next = ed.event(e, text, &fonts);
                old.into_iter().for_each(|o| text.follow(&o));
                if let (Event::Ime(ImeEvent::Commit(s)), Some(m)) = (e, ed.look)
                    && text.text.get(from..from + s.len()) == Some(s)
                {
                    text.set_mark(from..from + s.len(), |to| *to = m);
                }
                if matches!(e, Event::Ime(_) | Event::Text(_) | Event::Key { pressed: true, .. }) {
                    ed.look = look;
                }
                if was != (ed.caret, ed.anchor, text.text.len()) || matches!(e, Event::Ime(_)) {
                    ed.touched = time;
                }
                match next {
                    Next::Stay => {}
                    Next::Done => self.finish_typing(),
                    Next::Copy(s) => ctx.copy_text(s),
                }
                continue;
            }
            match e {
                Event::Copy => self.run(Cmd::Copy, ctx),
                Event::Cut => self.run(Cmd::Cut, ctx),
                Event::PasteImage(img) => {
                    let px = img.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
                    self.paste_image(img.resolution()[0] as u32, img.resolution()[1] as u32, px);
                }
                Event::Paste(s) => self.paste_text(s),
                Event::Key { key, pressed: true, modifiers, repeat, .. } => self.key(*key, *modifiers, *repeat, ctx),
                Event::Key { key: Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown, pressed: false, .. } => t.history.seal(),
                _ => {}
            }
        }
    }

    fn paste_text(&mut self, s: &str) {
        let s = s.trim_end_matches('\n').to_owned();
        if s.is_empty() {
            return;
        }
        let c = self.tabs[self.cur].view.center();
        let at = self.tabs[self.cur].view.to_doc(c);
        self.new_text(at, s);
        self.say("貼り付けた文字を置きました".into());
    }

    fn key(&mut self, key: Key, m: Modifiers, repeat: bool, ctx: &egui::Context) {
        let ctrl = m.command || m.ctrl;
        let step = match key {
            Key::ArrowLeft => Some((-1.0, 0.0)),
            Key::ArrowRight => Some((1.0, 0.0)),
            Key::ArrowUp => Some((0.0, -1.0)),
            Key::ArrowDown => Some((0.0, 1.0)),
            _ => None,
        };
        if let Some((x, y)) = step {
            let t = &mut self.tabs[self.cur];
            let ids = t.doc.top_level(&t.sel);
            if !ids.is_empty() && !ctrl && ids.iter().all(|&i| !t.is_locked(i)) {
                let k = if m.shift { 10.0 } else { 1.0 };
                t.edit("移動", Some(&format!("nudge{ids:?}")), |d| ids.iter().for_each(|&i| d.layer_mut(i).into_iter().for_each(|l| l.translate(Vec2::new(x * k, y * k)))));
            }
            return;
        }
        let drawing = self.tool == Tool::Pen && self.tabs[self.cur].drawing().is_some();
        if !ctrl && !m.alt && self.has_ring() {
            let number = [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
            match key {
                Key::OpenBracket => return self.step_brush(false),
                Key::CloseBracket => return self.step_brush(true),
                k => {
                    if let Some(n) = number.iter().position(|n| *n == k) {
                        return self.brush_mut().opacity = if n == 0 { 100.0 } else { n as f64 * 10.0 };
                    }
                }
            }
        }
        match key {
            Key::Escape => {
                if self.drag.is_some() {
                    self.cancel_drag();
                } else if self.spotting().is_some() {
                    self.spot = None;
                } else if self.tabs[self.cur].region.is_some() {
                    self.tabs[self.cur].region = None;
                } else if drawing {
                    self.tabs[self.cur].drawing = None;
                } else if self.tool != Tool::Select {
                    self.set_tool(Tool::Select);
                } else if self.tabs[self.cur].inside.is_some() {
                    self.tabs[self.cur].leave();
                } else {
                    self.tabs[self.cur].select(vec![]);
                }
                return;
            }
            Key::Enter if self.tool == Tool::Warp && self.drag.is_none() => return self.set_tool(Tool::Select),
            Key::Enter if drawing => return self.tabs[self.cur].drawing = None,
            Key::Backspace | Key::Delete if self.drag.is_some() => return,
            Key::Backspace | Key::Delete if drawing => {
                self.tabs[self.cur].step_back();
                return;
            }
            Key::Delete | Key::Backspace if self.tool == Tool::Pen && self.enabled(Cmd::DropNode) => return self.run(Cmd::DropNode, ctx),
            Key::Delete | Key::Backspace if self.enabled(Cmd::RegionCut) => return self.run(Cmd::RegionCut, ctx),
            Key::Enter if self.enabled(Cmd::EnterPart) => return self.run(Cmd::EnterPart, ctx),
            Key::Enter => return self.run(Cmd::EditText, ctx),
            _ => {}
        }
        if let Some(c) = self.set.keys.find(key, m)
            && (!repeat || matches!(c, Cmd::Undo | Cmd::Redo | Cmd::ZoomIn | Cmd::ZoomOut | Cmd::Forward | Cmd::Backward))
        {
            self.run(c, ctx);
        }
    }

    fn step_brush(&mut self, up: bool) {
        let most = self.brush_limit();
        self.brush_mut().step(up, most);
    }

    // ---- 押す・引く

    fn pointer(&mut self, ui: &Ui, res: &egui::Response, focused: bool) {
        let ctx = ui.ctx();
        let (pos, m, space, time) = ctx.input(|i| (i.pointer.interact_pos(), i.modifiers, i.key_down(Key::Space), i.time));
        let typing = self.tabs[self.cur].typing.is_some();
        let space = space && focused && !typing;
        // ペンは、離すと同時に位置も消える。1回の描画の間に押して離した時は、押した所を使う
        let tap = pos.is_none().then(|| {
            ctx.input(|i| i.events.iter().find_map(|e| if let Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, .. } = e { Some(*pos) } else { None }))
                .filter(|p| res.rect.contains(*p) && ctx.layer_id_at(*p) == Some(res.layer_id))
        });
        let tap = tap.flatten();
        let Some(pos) = pos.or(tap) else {
            (self.hover, self.cursor_at) = (None, None);
            if self.drag.is_some() {
                self.draw_on(ctx);
                self.drop_drag();
            }
            return;
        };
        let over = res.contains_pointer() || tap.is_some();
        self.cursor_at = ((over && !space) || self.drag.is_some()).then_some(pos);
        if over {
            // 拡大・縮小。Shiftを押している間は横に動かす
            let (scroll, zoom) = ctx.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
            let t = &mut self.tabs[self.cur];
            if zoom != 1.0 {
                t.view.change(pos, |v| v.zoom *= zoom as f64);
            } else if scroll.y != 0.0 && !m.shift {
                t.view.change(pos, |v| v.zoom *= (scroll.y as f64 * 0.0028).exp());
            }
            if scroll.x != 0.0 {
                t.view.x += scroll.x as f64;
            }
        }
        let pressed = |b| over && ctx.input(|i| i.pointer.button_pressed(b));
        let released = ctx.input(|i| i.pointer.any_released());
        let d = self.tabs[self.cur].view.to_doc(pos);

        if self.drag.is_none() {
            if pressed(PointerButton::Middle) || (pressed(PointerButton::Primary) && (space || self.tool == Tool::Hand)) {
                self.view_drag(pos, m, space);
            } else if pressed(PointerButton::Primary) {
                self.down(ui, pos, d, m, time);
            } else if pressed(PointerButton::Secondary) {
                if self.tool == Tool::Select {
                    self.finish_typing();
                    let t = &mut self.tabs[self.cur];
                    match t.hit(d).map(|i| t.unit(i)) {
                        Some(id) if !t.sel.contains(&id) && !t.doc.ancestors(id).iter().any(|a| t.sel.contains(a)) => t.select(vec![id]),
                        _ => {}
                    }
                } else {
                    self.pick_color(d);
                }
            }
        }
        if self.drag.is_some() {
            self.drag_to(pos, d, m);
            self.draw_on(ctx);
            if released || !ctx.input(|i| i.pointer.any_down()) {
                self.drop_drag();
            }
        }
        if over && twice(res) && self.tool == Tool::Select && self.spotting().is_none() && !m.shift && !space && self.tabs[self.cur].typing.is_none() {
            self.open_at(pos, d);
        }
        let t = &self.tabs[self.cur];
        let picks = match self.tool {
            Tool::Select => self.spotting().is_none(),
            Tool::Fill | Tool::Text => true,
            Tool::Warp => self.warping.is_none(),
            Tool::Eraser => t.sel.is_empty(),
            Tool::Region => t.sel.is_empty() && t.region.is_none(),
            _ => false,
        };
        self.hover = (over && self.drag.is_none() && !space && picks).then(|| self.tabs[self.cur].hit(d)).flatten();
        // 押すと部品ごと選ばれることを、枠で先に見せる
        if matches!(self.tool, Tool::Select | Tool::Eraser | Tool::Region | Tool::Warp) && !(m.command && m.shift) {
            self.hover = self.hover.map(|i| self.tabs[self.cur].unit(i));
        }
        if over || self.drag.is_some() {
            ctx.set_cursor_icon(self.cursor(pos, d, space));
        }
    }

    fn view_drag(&mut self, pos: Pos2, m: Modifiers, space: bool) {
        let v = &mut self.tabs[self.cur].view;
        if space && (m.command || m.ctrl) {
            return v.change(pos, |v| v.zoom *= if m.alt { 1.0 / 1.4 } else { 1.4 });
        }
        let kind = if space && m.alt { Kind::Spin { rot: v.rot, angle: angle(v.center(), pos) } } else { Kind::Pan { x: v.x, y: v.y } };
        self.begin(pos, Point::ZERO, kind);
    }

    fn begin(&mut self, from: Pos2, start: Point, kind: Kind) {
        self.drag = Some(Drag { before: self.tabs[self.cur].doc.clone(), start, from, moved: false, kind });
    }

    fn down(&mut self, ui: &Ui, pos: Pos2, d: Point, m: Modifiers, time: f64) {
        // 打っている文字の上なら、カーソルを動かす
        if let Some(byte) = self.caret_at(d) {
            let t = &mut self.tabs[self.cur];
            if let Some(ed) = &mut t.typing {
                if ed.preedit.is_some() {
                    ui.memory_mut(|m| m.interrupt_ime());
                    return;
                }
                ed.caret = byte;
                if !m.shift {
                    ed.anchor = byte;
                }
                ed.touched = time;
            }
            return self.begin(pos, d, Kind::Caret);
        }
        self.finish_typing();
        let ctrl = m.command || m.ctrl;
        let brush = self.has_ring();
        if m.alt && !ctrl && !matches!(self.tool, Tool::Warp | Tool::Select | Tool::Pen | Tool::Eraser | Tool::Region) {
            return self.pick_color(d);
        }
        // sai2と同じ、Ctrl+Alt+ドラッグでの大きさの変更
        if ctrl && m.alt && brush {
            let from = self.brush().size;
            return self.begin(pos, d, Kind::BrushSize { from });
        }
        // どの道具でも、Ctrlを押しながら引けば動かせる（sai2と同じ）
        if ctrl {
            let t = &mut self.tabs[self.cur];
            if m.shift
                && let Some(id) = t.hit(d)
            {
                t.select(vec![id]);
            }
            return self.start_move(pos, d, None);
        }
        if let Some(id) = self.spotting() {
            return self.cut_spot(id, d);
        }
        let t = &mut self.tabs[self.cur];
        match self.tool {
            Tool::Shape => {
                let under = t.color_at(d);
                self.first_color(under);
            }
            // 線は重ねて描くので、下の色ではなく、画面の色で決める。画面に色がなければ、最初の1回だけ決める
            Tool::Pen | Tool::Brush => {
                let back = t.shown().rev().find(|s| s.rect().contains(d)).and_then(|s| s.background);
                if back.is_some() || !std::mem::replace(&mut t.drawn, true) {
                    let under = back.or_else(|| t.color_at(d));
                    self.first_color(under);
                }
            }
            _ => {}
        }
        match self.tool {
            Tool::Select => self.down_select(pos, d, m),
            Tool::Text => {
                let hit = self.tabs[self.cur].hit(d);
                self.tool = Tool::Select;
                if let Some(id) = hit.filter(|&i| matches!(self.tabs[self.cur].doc.layer(i).map(|l| &l.content), Some(Content::Text(_)))) {
                    self.tabs[self.cur].select(vec![id]);
                    return self.start_typing();
                }
                self.new_text(d, String::new());
                self.start_typing_fresh();
            }
            Tool::Shape => self.begin(pos, d, Kind::Shape { id: None }),
            Tool::Region => self.down_region(pos, d),
            Tool::Pen => self.down_pen(pos, d, m.alt, m.shift),
            Tool::Brush | Tool::Eraser => self.down_brush(pos, d, m.shift),
            Tool::Warp => {
                if let Some(g) = self.down_warp(pos, d) {
                    self.begin(pos, d, Kind::Warp(Box::new(g)));
                }
            }
            Tool::Fill => self.fill_at(d),
            Tool::Drop => self.pick_color(d),
            Tool::Screen => {
                if let Some(g) = self.guide_at(pos, d, false) {
                    return self.begin(pos, d, Kind::Guide(g));
                }
                let t = &mut self.tabs[self.cur];
                let hit = t.shown().rev().find(|s| s.rect().contains(d)).map(|s| s.id);
                if let Some(id) = label_at(t, pos).or(hit) {
                    t.inside = None;
                    t.select(vec![]);
                    t.screen = id;
                    let Some(box0) = t.doc.screen(id).map(Screen::rect) else { return };
                    let others = t.shown().filter(|s| s.id != id).map(Screen::rect).collect();
                    self.begin(pos, d, Kind::MoveScreen { id, box0, others });
                } else {
                    self.begin(pos, d, Kind::Screen { id: None });
                }
            }
            Tool::Hand => {}
        }
    }

    fn down_select(&mut self, pos: Pos2, d: Point, m: Modifiers) {
        if let Some(h) = self.handle_at(pos) {
            let t = &mut self.tabs[self.cur];
            let ids = t.doc.top_level(&t.sel);
            let Some(q) = t.quad(&ids) else { return };
            let kind = match h {
                Some(at) => Kind::Resize { ids, at, grab: lerp(&q, at.0, at.1) - d },
                None => {
                    let c = lerp(&q, 0.5, 0.5);
                    let rot = t.one().map_or(0.0, |l| l.xf.rot);
                    Kind::Turn { ids, center: c, angle: angle(t.view.to_screen(c), pos), rot }
                }
            };
            return self.begin(pos, d, kind);
        }
        if let Some((id, way, at)) = self.spot_at(pos) {
            return self.begin(pos, d, Kind::Spot { id, way, grab: at - d });
        }
        if let Some((id, side)) = self.slice_at(pos) {
            return self.begin(pos, d, Kind::Slice { id, side });
        }
        if let Some(g) = self.guide_at(pos, d, true) {
            return self.begin(pos, d, Kind::Guide(g));
        }
        let t = &mut self.tabs[self.cur];
        if let Some(s) = label_at(t, pos) {
            t.inside = None;
            t.select(vec![]);
            t.screen = s;
            return;
        }
        let Some(id) = t.hit(d).map(|i| t.unit(i)) else {
            if !m.shift {
                t.select(vec![]);
                // 部品から離れた所を押したら、中の編集を終わる
                if let Some(i) = t.inside
                    && !t.bounds(i).is_some_and(|b| b.contains(d))
                {
                    t.leave();
                    t.select(vec![]);
                }
            }
            if let Some(s) = t.screen_at(d) {
                t.screen = s;
            }
            let keep = t.sel.clone();
            return self.begin(pos, d, Kind::Band { keep, else_select: None, area: None });
        };
        if m.shift {
            let mut s = t.sel.clone();
            if s.contains(&id) {
                s.retain(|&i| i != id)
            } else {
                s.push(id)
            }
            return t.select(s);
        }
        let in_folder = t.doc.ancestors(id).iter().any(|a| t.sel.contains(a));
        let was = t.sel.contains(&id) || in_folder;
        if !was {
            // 画面いっぱいの絵は、1回選んでからでないと動かない。背景をうっかり動かさないため
            let full = t
                .bounds(id)
                .zip(t.doc.place(id).and_then(|p| t.doc.screen(p.screen)))
                .is_some_and(|(b, s)| b.width() >= s.width as f64 * FULL && b.height() >= s.height as f64 * FULL);
            t.select(vec![id]);
            if full {
                return self.begin(pos, d, Kind::Band { keep: vec![], else_select: Some(id), area: None });
            }
        }
        // フォルダごと選んでいる時は、引けばフォルダが動き、押しただけなら中の物を選ぶ
        self.start_move(pos, d, (in_folder || self.tabs[self.cur].sel.len() > 1).then_some(id));
    }

    fn start_move(&mut self, pos: Pos2, d: Point, click: Option<Id>) {
        let t = &mut self.tabs[self.cur];
        let ids: Vec<Id> = t.doc.top_level(&t.sel);
        if ids.is_empty() || ids.iter().all(|&i| t.doc.layer(i).is_some_and(|l| l.finish().is_some())) {
            return;
        }
        if ids.iter().any(|&i| t.is_locked(i)) {
            return self.say_with("固定されているので動きません".into(), "固定を外す", Cmd::Lock);
        }
        let Some(box0) = t.bounds_of(&ids) else { return };
        let screen = t.doc.place(ids[0]).map_or(t.screen, |p| p.screen);
        // 揃える相手。画面と、同じ画面の他の物
        let mut others = vec![];
        if let Some(s) = t.doc.screen(screen) {
            others.push(s.rect());
            if self.set.guides.show {
                others.extend(crate::guides::rects(s));
            }
            let mut leaves = vec![];
            fn collect(list: &[Layer], skip: &[Id], out: &mut Vec<Id>) {
                for l in list.iter().filter(|l| l.visible && !skip.contains(&l.id)) {
                    if l.is_folder() && l.part().is_none() { collect(l.children(), skip, out) } else { out.push(l.id) }
                }
            }
            collect(&s.layers, &ids, &mut leaves);
            let full = s.width as f64 * FULL;
            others.extend(leaves.into_iter().take(200).filter_map(|i| t.bounds(i)).filter(|b| b.width() < full));
        }
        self.begin(pos, d, Kind::Move { ids, box0, others, click });
    }

    fn drag_to(&mut self, pos: Pos2, d: Point, m: Modifiers) {
        let (new_shape, name) = (self.shape_to_draw(), self.stamp_name());
        let Some(g) = &mut self.drag else { return };
        let t = &mut self.tabs[self.cur];
        if !g.moved && pos.distance(g.from) < 4.0 && !matches!(g.kind, Kind::Pan { .. } | Kind::Spin { .. } | Kind::Caret) {
            return;
        }
        if matches!(&g.kind, Kind::Brush(_)) || matches!(&g.kind, Kind::Warp(w) if w.rubs()) {
            return;
        }
        let first = !g.moved;
        g.moved = true;
        let ctrl = m.command || m.ctrl;
        if matches!(g.kind, Kind::BrushSize { .. } | Kind::Region { .. } | Kind::Pen { .. } | Kind::Node { .. } | Kind::Warp(_)) {
            // 道具ごとの処理は、引いている物を一度外してから渡す
            let Some(mut g) = self.drag.take() else { return };
            match &mut g.kind {
                Kind::BrushSize { from } => self.drag_size(*from, (pos.x - g.from.x) as f64),
                Kind::Warp(w) => self.drag_warp(&g.before, g.start, d, w, m),
                Kind::Region { old, inside, pts } => self.drag_region(g.start, d, m.shift, old.as_ref().filter(|_| *inside), pts),
                Kind::Pen { node, closing, .. } => self.drag_pen(g.start, d, *node, *closing, m.shift),
                Kind::Node { grab, base } => self.drag_node(base.as_ref().unwrap_or(&g.before), g.start, d, *grab, m.shift, m.alt),
                _ => {}
            }
            self.drag = Some(g);
            return;
        }
        let limit = 7.0 * t.view.ppp / t.view.zoom;
        let held = self.set.guides.show && !ctrl;
        match &mut g.kind {
            Kind::Guide(h) => crate::guides::drag(t, h, d),
            Kind::Spot { id, way, grab } => crate::finishes::move_spot(&mut t.doc, *id, *way, d + *grab, m.shift),
            Kind::Brush(_) | Kind::Warp(_) | Kind::BrushSize { .. } | Kind::Region { .. } | Kind::Pen { .. } | Kind::Node { .. } => {}
            Kind::Pan { x, y } => {
                let v = pos - g.from;
                (t.view.x, t.view.y) = (*x + v.x as f64, *y + v.y as f64);
            }
            Kind::Spin { rot, angle: a0 } => {
                let c = t.view.center();
                let to = (*rot + angle(c, pos) - *a0).round();
                t.view.change(c, |v| v.rot = if m.shift { (to / 15.0).round() * 15.0 } else { to });
            }
            Kind::Move { ids, box0, others, .. } => {
                if first && m.alt {
                    // Altを押しながら引くと、写しができる（Photoshop・Illustratorと同じ）
                    let mut made = vec![];
                    for &i in ids.iter() {
                        let (Some(l), Some(p)) = (g.before.layer(i).cloned(), g.before.place(i)) else { continue };
                        let n = t.doc.duplicate(&l);
                        made.push(n.id);
                        t.doc.insert(Place { index: p.index + 1, ..p }, n);
                    }
                    self.drag_base = Some(t.doc.clone());
                    *ids = made.clone();
                    t.sel = made;
                }
                let mut v = d - g.start;
                if m.shift {
                    if v.x.abs() > v.y.abs() { v.y = 0.0 } else { v.x = 0.0 }
                }
                self.guides.clear();
                if !ctrl {
                    v = snap(v, box0, others, 7.0 * t.view.ppp / t.view.zoom, &mut self.guides);
                }
                let v = Vec2::new(v.x.round(), v.y.round());
                t.doc = self.drag_base.as_ref().unwrap_or(&g.before).clone();
                ids.iter().for_each(|&i| t.doc.layer_mut(i).into_iter().for_each(|l| l.translate(v)));
                if t.inside.is_none() {
                    let base = self.drag_base.as_ref().unwrap_or(&g.before);
                    cross_screens(&mut t.doc, base, ids, (*box0 + v).center());
                }
            }
            Kind::MoveScreen { id, box0, others } => {
                let mut v = d - g.start;
                if m.shift {
                    if v.x.abs() > v.y.abs() { v.y = 0.0 } else { v.x = 0.0 }
                }
                self.guides.clear();
                if !ctrl {
                    v = snap(v, box0, others, 7.0 * t.view.ppp / t.view.zoom, &mut self.guides);
                }
                if let Some(s) = t.doc.screen_mut(*id) {
                    s.pos = [(box0.x0 + v.x).round() as i32, (box0.y0 + v.y).round() as i32];
                }
            }
            Kind::Slice { id, side } => {
                let (id, side) = (*id, *side);
                let Some(b) = t.bounds(id) else { return };
                let v = [d.x - b.x0, d.y - b.y0, b.x1 - d.x, b.y1 - d.y][side].round();
                let Some(s) = t.doc.layer_mut(id).and_then(Layer::part_mut).and_then(|p| p.slice.as_mut()) else { return };
                let (this, other, len) = match side {
                    0 => (&mut s.left, s.right, b.width()),
                    1 => (&mut s.top, s.bottom, b.height()),
                    2 => (&mut s.right, s.left, b.width()),
                    _ => (&mut s.bottom, s.top, b.height()),
                };
                *this = v.clamp(0.0, (len - other - 1.0).max(0.0));
            }
            Kind::Resize { ids, at, grab } => {
                let (ids, at, mut to) = (ids.clone(), *at, d + *grab);
                t.doc = g.before.clone();
                self.guides.clear();
                // 傾いた物は、つまみを線に付けても、端が線に沿わない
                if held && ids.iter().all(|&i| t.doc.layer(i).is_some_and(|l| l.xf.rot % 90.0 == 0.0)) {
                    to = crate::guides::pull(&t.doc, to, (at.0 != 0.5, at.1 != 0.5), limit, &mut self.guides);
                }
                resize(t, &ids, at, to, m.shift);
            }
            Kind::Turn { ids, center, angle: a0, rot } => {
                let c = t.view.to_screen(*center);
                let turned = (angle(c, pos) - *a0) * if t.view.flip { -1.0 } else { 1.0 };
                let to = *rot + turned;
                // まっすぐに近い角度では、ぴったり止まる
                let near = (to / 90.0).round() * 90.0;
                let to = if m.shift {
                    (to / 15.0).round() * 15.0
                } else if (to - near).abs() < 2.0 {
                    near
                } else {
                    to.round()
                };
                t.doc = g.before.clone();
                for &i in ids.iter() {
                    let o = t.doc.place(i).and_then(|p| t.doc.screen(p.screen)).map_or(Vec2::ZERO, Screen::origin);
                    t.doc.layer_mut(i).into_iter().for_each(|l| l.transform(*center - o, 1.0, to - *rot));
                }
            }
            Kind::Band { area, .. } => *area = Some(rect_from(g.start, d, false)),
            Kind::Shape { id } => {
                self.guides.clear();
                let (mut from, mut d) = (g.start, d);
                if held {
                    from = crate::guides::pull(&g.before, from, (true, true), limit, &mut vec![]);
                    d = crate::guides::pull(&g.before, d, (true, true), limit, &mut self.guides);
                }
                let r = rect_from(from, d, m.shift);
                let new = new_shape;
                let round = SHAPES.get(self.shape).is_some_and(|s| s.3);
                // 見本の図形は、Shiftで元の縦横の割合にする
                let r = if m.shift && self.shape >= SHAPES.len() { rect_like(from, d, new.w, new.h) } else { r };
                let (w, h) = (r.width().round().max(1.0), r.height().round().max(1.0));
                let i = *id.get_or_insert_with(|| {
                    if let Some(s) = t.screen_at(g.start) {
                        t.screen = s;
                    }
                    let at = t.anchor();
                    let i = t.doc.new_id();
                    let s = Shape { fill: Fill::Solid(self.color), ..new.clone() };
                    t.doc.insert(at, Layer { name: name.clone(), ..Layer::new(i, Content::Shape(s)) });
                    i
                });
                let o = t.doc.place(i).and_then(|p| t.doc.screen(p.screen)).map_or(Vec2::ZERO, Screen::origin);
                if let Some(l) = t.doc.layer_mut(i) {
                    l.xf = Xf::at((r.x0 - o.x).round(), (r.y0 - o.y).round());
                    if let Content::Shape(s) = &mut l.content {
                        (s.w, s.h) = (w, h);
                        s.radius = if round { (w.min(h) * 0.2).round() } else { new.radius * w.min(h) / new.w.min(new.h) };
                        s.line = new.line.map(|v| (v * w.max(h) / new.w.max(new.h)).max(0.5));
                    }
                }
            }
            Kind::Screen { id } => {
                let r = rect_from(g.start, d, m.shift);
                if r.width() < 8.0 || r.height() < 8.0 {
                    return;
                }
                let i = *id.get_or_insert_with(|| {
                    let i = t.doc.new_id();
                    let name = format!("画面 {}", t.doc.screens.len() + 1);
                    t.doc.screens.push(Screen {
                        id: i,
                        name,
                        pos: [0, 0],
                        width: 1,
                        height: 1,
                        background: Some(Color::WHITE),
                        print: None,
                        motion: None,
                        cg: None,
                        guides: Default::default(),
                        wrap: false,
                        piece: None,
                        stamp: false,
                        layers: vec![],
                    });
                    i
                });
                if let Some(s) = t.doc.screen_mut(i) {
                    s.pos = [r.x0.round() as i32, r.y0.round() as i32];
                    (s.width, s.height) = (r.width().round().clamp(1.0, 16384.0) as u32, r.height().round().clamp(1.0, 16384.0) as u32);
                }
            }
            Kind::Caret => {
                if let Some(b) = self.caret_near(d)
                    && let Some(ed) = &mut self.tabs[self.cur].typing
                {
                    ed.caret = b;
                }
            }
        }
    }

    fn drop_drag(&mut self) {
        self.guides.clear();
        self.drag_base = None;
        self.end_stroke();
        let Some(g) = self.drag.take() else { return };
        let (new_shape, name) = (self.shape_to_draw(), self.stamp_name());
        let erase = self.tool == Tool::Eraser;
        let t = &mut self.tabs[self.cur];
        let label = match &g.kind {
            Kind::Brush(s) => s.label(erase),
            Kind::Warp(w) => w.label(),
            Kind::Pen { closing: true, .. } => "線を閉じる",
            Kind::Pen { .. } => "ペンで描く",
            Kind::Node { base: Some(_), .. } => "点を追加",
            Kind::Node { .. } => "線の形を変更",
            Kind::Move { .. } => "移動",
            Kind::Guide(_) => "ガイド線を動かす",
            Kind::Resize { .. } => "大きさを変更",
            Kind::Turn { .. } => "回転",
            Kind::Shape { .. } => "図形を追加",
            Kind::Screen { .. } => "画面を追加",
            Kind::MoveScreen { .. } => "画面を移動",
            Kind::Slice { .. } => "伸ばす範囲を変更",
            Kind::Spot { way: true, .. } => "光の向き",
            Kind::Spot { .. } => "光の場所",
            _ => "",
        };
        match g.kind {
            Kind::Move { click: Some(id), .. } if !g.moved => t.select(vec![id]),
            Kind::Move { .. } => {
                if let Some(p) = t.sel.last().and_then(|&i| t.doc.place(i)) {
                    t.screen = p.screen;
                }
            }
            Kind::Band { keep, else_select, area } => {
                let Some(a) = area else { return };
                let mut ids = t.units();
                ids.retain(|&i| {
                    let full = t.doc.place(i).and_then(|p| t.doc.screen(p.screen)).map_or(0.0, |s| s.width as f64 * FULL);
                    !t.is_locked(i) && !t.is_hidden(i) && t.bounds(i).is_some_and(|b| b.width() < full && b.x0 < a.x1 && b.x1 > a.x0 && b.y0 < a.y1 && b.y1 > a.y0)
                });
                let mut all = keep;
                ids.into_iter().for_each(|i| {
                    if !all.contains(&i) {
                        all.push(i)
                    }
                });
                if all.is_empty() {
                    all.extend(else_select);
                }
                t.select(all);
            }
            Kind::Guide(h) => crate::guides::tidy(&mut t.doc, h.screen),
            Kind::Brush(s) => self.settle_stroke(*s, &g.before),
            Kind::Warp(w) => self.settle_warp(&g.before, &w, g.moved),
            Kind::Region { .. } => self.drop_region(g.moved, g.start),
            Kind::Shape { id } => {
                let new = new_shape;
                let id = id.unwrap_or_else(|| {
                    // 押しただけの時は、ちょうどよい大きさで置く
                    let round = SHAPES.get(self.shape).is_some_and(|s| s.3);
                    let s = t.shown().rev().find(|s| s.rect().contains(g.start)).or(t.doc.screen(t.screen)).cloned();
                    let Some(s) = s else { return 0 };
                    t.screen = s.id;
                    let h = (s.width.min(s.height) as f64 * 0.2).round().max(8.0);
                    let (w, h) = match self.shape < SHAPES.len() {
                        true if new.kind == ShapeKind::Rect => (h * 2.0, h),
                        true => (h, h),
                        // 見本の図形は、大きい方の辺を合わせる
                        false => (h * 1.5 * new.w / new.w.max(new.h), h * 1.5 * new.h / new.w.max(new.h)),
                    };
                    let k = w / new.w.max(1e-6);
                    let at = t.anchor();
                    let i = t.doc.new_id();
                    let radius = if round { (h * 0.2).round() } else { new.radius * k };
                    let shape = Shape { w, h, radius, line: new.line.map(|v| v * k), fill: Fill::Solid(self.color), ..new };
                    let mut l = Layer { name: name.clone(), ..Layer::new(i, Content::Shape(shape)) };
                    l.xf = Xf::at((g.start.x - s.origin().x - w / 2.0).round(), (g.start.y - s.origin().y - h / 2.0).round());
                    t.doc.insert(at, l);
                    i
                });
                t.select(vec![id]);
                self.tool = Tool::Select;
            }
            Kind::Screen { id: Some(id) } => {
                t.select(vec![]);
                t.screen = id;
                self.tool = Tool::Select;
            }
            _ => {}
        }
        let t = &mut self.tabs[self.cur];
        if !label.is_empty() && t.doc != g.before {
            t.sync(&g.before);
            t.history.record(&g.before, label, None);
            if label == "移動" {
                self.practiced(2);
            }
        }
        self.keep_warp();
    }

    fn cancel_drag(&mut self) {
        self.guides.clear();
        self.drag_base = None;
        if let Some(g) = self.drag.take() {
            let t = &mut self.tabs[self.cur];
            t.doc = g.before;
            t.tidy();
            match g.kind {
                Kind::Brush(s) => t.select(s.sel()),
                Kind::Warp(w) => self.cancel_warp(*w),
                Kind::BrushSize { from } => self.brush_mut().size = from,
                Kind::Region { old, .. } => t.region = old,
                Kind::Pen { old, .. } => t.drawing = old,
                _ => {}
            }
        }
    }

    /// 押した所のつまみ。Some(None)は回転。
    pub(crate) fn handle_at(&mut self, pos: Pos2) -> Option<Option<(f64, f64)>> {
        let hs = self.handles();
        hs.into_iter().find(|(_, p)| p.distance(pos) < 9.0).map(|(h, _)| h)
    }
    fn handles(&mut self) -> Vec<(Option<(f64, f64)>, Pos2)> {
        let t = &mut self.tabs[self.cur];
        if t.sel.is_empty() || t.typing.is_some() || self.tool != Tool::Select {
            return vec![];
        }
        let ids = t.doc.top_level(&t.sel);
        // 仕上げは画面の全体に掛かるので、大きさがない
        if ids.iter().any(|&i| t.is_locked(i) || t.is_hidden(i) || t.doc.layer(i).is_some_and(|l| l.finish().is_some())) {
            return vec![];
        }
        let Some(q) = t.quad(&ids) else { return vec![] };
        // 文字とまとまりは縦横の比を保つので、角だけを出す
        // 伸ばせる部品は、辺を引くと角を保って伸びる
        let sides = t.one().is_some_and(|l| matches!(l.content, Content::Image { .. } | Content::Shape(_) | Content::Paint { .. }) || l.part().is_some_and(|p| p.slice.is_some()));
        let v = t.view;
        let at = |u, w| v.to_screen(lerp(&q, u, w));
        let mut out: Vec<_> = vec![];
        let (top, mid) = (at(0.5, 0.0), at(0.5, 0.5));
        let up = if top.distance(mid) > 0.5 { (top - mid).normalized() } else { vec2(0.0, -1.0) };
        out.push((None, top + up * 26.0));
        // 細い線などは、辺のつまみで全体が隠れて動かせなくなるので、短い向きのつまみを出さない
        let (wide, tall) = (at(0.0, 0.0).distance(at(1.0, 0.0)) > 30.0, at(0.0, 0.0).distance(at(0.0, 1.0)) > 30.0);
        let fits = |i: usize| i.is_multiple_of(2) || (sides && if i % 4 == 1 { tall } else { wide });
        out.extend(HANDLES.iter().enumerate().filter(|(i, _)| fits(*i)).map(|(_, &(u, w))| (Some((u, w)), at(u, w))));
        out
    }

    fn cursor(&mut self, pos: Pos2, d: Point, space: bool) -> CursorIcon {
        match self.drag.as_ref().map(|g| &g.kind) {
            Some(Kind::Pan { .. } | Kind::Spin { .. } | Kind::Turn { .. }) => return CursorIcon::Grabbing,
            Some(Kind::Move { .. } | Kind::MoveScreen { .. }) => return CursorIcon::Move,
            Some(Kind::Guide(h)) => return h.cursor(),
            Some(Kind::Caret) => return CursorIcon::Text,
            Some(_) => return CursorIcon::Crosshair,
            None => {}
        }
        if space || self.tool == Tool::Hand {
            return CursorIcon::Grab;
        }
        if let Some(h) = self.guide_at(pos, d, false).filter(|_| self.tool == Tool::Screen) {
            return h.cursor();
        }
        if self.caret_at(d).is_some() {
            return CursorIcon::Text;
        }
        if self.spotting().is_some() {
            return CursorIcon::Crosshair;
        }
        match self.tool {
            Tool::Text => CursorIcon::Text,
            Tool::Warp => self.warp_cursor(pos, d),
            Tool::Select => {
                let hs = self.handles();
                if let Some((h, p)) = hs.iter().find(|(_, p)| p.distance(pos) < 9.0) {
                    if h.is_none() {
                        return CursorIcon::Grab;
                    }
                    // つまみの向きに合った矢印にする
                    let c = hs[1..].iter().fold(egui::Vec2::ZERO, |a, (_, p)| a + p.to_vec2()) / (hs.len() - 1) as f32;
                    let a = angle(c.to_pos2(), *p).rem_euclid(180.0);
                    return [CursorIcon::ResizeHorizontal, CursorIcon::ResizeNwSe, CursorIcon::ResizeVertical, CursorIcon::ResizeNeSw][((a + 22.5) / 45.0) as usize % 4];
                }
                if self.spot_at(pos).is_some() {
                    return CursorIcon::Grab;
                }
                if let Some((_, side)) = self.slice_at(pos) {
                    return if side % 2 == 0 { CursorIcon::ResizeColumn } else { CursorIcon::ResizeRow };
                }
                if let Some(h) = self.guide_at(pos, d, true) {
                    return h.cursor();
                }
                if self.hover.is_some() { CursorIcon::Move } else { CursorIcon::Default }
            }
            Tool::Screen if self.tabs[self.cur].shown().any(|s| s.rect().contains(d)) => CursorIcon::Move,
            Tool::Region if self.tabs[self.cur].region.as_ref().is_some_and(|r| kurbo::Shape::contains(&r.path, d)) => CursorIcon::Move,
            Tool::Pen if self.tabs[self.cur].drawing.is_none() && self.grab_at(pos).is_some() => CursorIcon::Move,
            _ => CursorIcon::Crosshair,
        }
    }

    // ---- 開く・塗る・色を取る

    fn open_at(&mut self, pos: Pos2, d: Point) {
        if self.handle_at(pos).is_some_and(|h| h.is_some()) {
            return;
        }
        let t = &mut self.tabs[self.cur];
        let Some(leaf) = t.hit(d) else { return };
        let mut id = t.unit(leaf);
        if t.doc.layer(id).is_some_and(|l| l.slot().is_some()) && !t.slot_is_full(id) {
            t.select(vec![id]);
            self.drag = None;
            return self.ask = Some(crate::Ask::Slot);
        }
        if t.doc.is_part(id) {
            t.enter(id);
            id = t.unit(leaf);
        }
        t.select(vec![id]);
        self.drag = None;
        // 絵の上では何もしない。うっかり2回押しただけで、sai2が開くと驚くため
        match t.doc.layer(id).map(|l| &l.content) {
            Some(Content::Text(_)) => self.start_typing(),
            Some(Content::Shape(s)) if s.kind == ShapeKind::Path => self.set_tool(Tool::Pen),
            _ => {}
        }
    }

    fn fill_at(&mut self, d: Point) {
        if self.fill_dots(d) {
            return;
        }
        let color = self.color;
        let t = &mut self.tabs[self.cur];
        match t.hit(d) {
            Some(id) if t.doc.layer(id).is_some_and(|l| l.fill_ref().is_some()) => {
                t.edit("塗り", None, |doc| {
                    if let Some(f) = doc.layer_mut(id).and_then(Layer::fill_mut) {
                        *f = Fill::Solid(color);
                    }
                });
                let id = t.unit(id);
                t.select(vec![id]);
            }
            Some(_) => self.say("絵は塗りつぶせません。文字か図形、または画面の背景をクリックしてください".into()),
            None => {
                if let Some(s) = t.screen_at(d) {
                    t.edit("画面の背景を塗る", None, |doc| doc.screen_mut(s).into_iter().for_each(|s| s.background = Some(color)));
                    t.screen = s;
                }
            }
        }
    }

    fn pick_color(&mut self, d: Point) {
        if let Some(c) = self.tabs[self.cur].color_at(d) {
            (self.color, self.color_own) = (c, true);
            self.hsv.update(c);
        }
    }

    /// 色を選ぶ前なら、`under`の上で見える色にする。白い画面に白で描いて、何も見えないのを防ぐ。
    pub fn first_color(&mut self, under: Option<Color>) {
        let (white, dark) = (Color::WHITE, Color::hex(crate::DARK));
        if self.color_own || ![(white, dark), (dark, white)].contains(&(self.color, self.color2)) {
            return;
        }
        // 透明な所は、明るい所と同じに扱う
        let [r, g, b, _] = under.unwrap_or(Color::WHITE).0.map(|v| v as u32);
        (self.color, self.color2) = if r * 3 + g * 6 + b > 1500 { (dark, white) } else { (white, dark) };
        self.hsv.update(self.color);
    }

    // ---- 文字を打つ

    /// 新しい文字の書体と太さ。
    pub fn new_font(&self) -> (String, u16) {
        let family = self.family();
        let weight = self.fonts.family(&family).and_then(|f| f.weights.iter().copied().min_by_key(|w| w.abs_diff(700))).unwrap_or(400);
        (family, weight)
    }
    /// 今の色と書体で、新しい文字を置く。
    fn new_text(&mut self, at: Point, text: String) {
        let (family, weight) = self.new_font();
        let under = self.tabs[self.cur].color_at(at);
        self.first_color(under);
        let color = self.color;
        let t = &mut self.tabs[self.cur];
        self.typing_before = Some(t.doc.clone());
        if let Some(s) = t.screen_at(at) {
            if t.sel.last().and_then(|&i| t.doc.place(i)).is_some_and(|p| p.screen != s) {
                t.sel.clear();
            }
            t.screen = s;
        }
        let Some(s) = t.doc.screen(t.screen) else { return };
        // 絵の大きさによらず、見た目が同じくらいの大きさで始める
        let size = (s.width.min(s.height) as f64 / 12.0).clamp(12.0, 400.0).round();
        let p = at - s.origin();
        let content =
            Text { text, font: family, weight, size, fill: Fill::Solid(color), align: Align::Start, vertical: false, line_height: 1.25, spacing: 0.0, ..Default::default() };
        t.add("文字を追加", Content::Text(content), |l| l.xf = Xf::at(p.x.round(), (p.y - size * 0.62).round()));
    }

    fn start_typing_fresh(&mut self) {
        let before = self.typing_before.take();
        let t = &mut self.tabs[self.cur];
        if let (Some(before), &[id]) = (before, &t.sel[..]) {
            // 置いた時の記録は、打ち終わった時にまとめて付け直す
            let mut now = t.doc.clone();
            t.history.cancel(&mut now);
            t.typing = Some(TextEditing::new(id, before, true, 0));
        }
    }

    pub fn start_typing(&mut self) {
        self.tool = Tool::Select;
        let t = &mut self.tabs[self.cur];
        let Some(l) = t.one() else { return };
        let Content::Text(text) = &l.content else { return };
        let (id, len) = (l.id, text.text.len());
        if t.is_locked(id) {
            return self.say_with("固定されているので書き換えられません".into(), "固定を外す", Cmd::Lock);
        }
        t.typing = Some(TextEditing::new(id, t.doc.clone(), false, len));
    }

    /// 打ち終わりにする。変わっていれば、1回の操作として記録する。
    pub fn finish_typing(&mut self) {
        self.typing_before = None;
        let Some(t) = self.tabs.get_mut(self.cur) else { return };
        let Some(ed) = t.typing.take() else { return };
        // 変換の途中で終えた時は、変換中の文字を捨てる
        if let Some(r) = ed.preedit.clone()
            && let Some(text) = text_of(&mut t.doc, ed.id)
        {
            let old = text.text.clone();
            text.text.replace_range(r, "");
            text.follow(&old);
        }
        let empty = text_of(&mut t.doc, ed.id).is_none_or(|x| x.text.trim().is_empty());
        if empty {
            t.doc = ed.before;
            t.tidy();
            if ed.leave {
                t.leave();
            }
            return;
        }
        if t.doc != ed.before {
            t.doc.sync_words(ed.id, ed.fresh);
            if t.doc.has_variants() {
                t.doc.settle_variants(&ed.before);
            }
            t.history.record(&ed.before, if ed.fresh { "文字を追加" } else { "文字を書き換え" }, None);
            if !ed.fresh {
                self.practiced(0);
            }
        }
        if ed.leave
            && let Some(t) = self.tabs.get_mut(self.cur)
        {
            t.leave();
        }
    }

    /// 打っている文字の、画面に対する変形。
    fn typing_affine(&self) -> Option<(Affine, &Layer)> {
        let t = self.tab()?;
        let id = t.typing.as_ref()?.id;
        let l = t.doc.layer(id)?;
        Some((Affine::translate(t.doc.screen(t.doc.place(id)?.screen)?.origin()) * l.xf.affine(), l))
    }
    fn caret_near(&mut self, d: Point) -> Option<usize> {
        let (m, l) = self.typing_affine()?;
        let (id, q, Content::Text(text)) = (l.id, m.inverse() * d, l.content.clone()) else { return None };
        Some(self.tabs[self.cur].renderer.layout(id, &text).hit(q))
    }
    fn caret_at(&mut self, d: Point) -> Option<usize> {
        let (m, l) = self.typing_affine()?;
        let (id, q, Content::Text(text)) = (l.id, m.inverse() * d, l.content.clone()) else { return None };
        let lay = self.tabs[self.cur].renderer.layout(id, &text);
        lay.bounds.inflate(text.size * 0.25, text.size * 0.25).contains(q).then(|| lay.hit(q))
    }

    fn typing_overlay(&mut self, ui: &Ui, q: &egui::Painter, focused: bool) {
        let Some((m, l)) = self.typing_affine() else { return };
        let (id, Content::Text(text)) = (l.id, l.content.clone()) else { return };
        let p = pal(ui);
        let t = &mut self.tabs[self.cur];
        let lay = t.renderer.layout(id, &text);
        let v = t.view;
        let m = v.affine() * m;
        let at = |x: f64, y: f64| {
            let q = m * Point::new(x, y);
            pos2(q.x as f32, q.y as f32)
        };
        let corners = |r: Rect| vec![at(r.x0, r.y0), at(r.x1, r.y0), at(r.x1, r.y1), at(r.x0, r.y1)];
        let Some(ed) = &t.typing else { return };
        let b = lay.bounds.inflate(text.size * 0.08, text.size * 0.04);
        q.add(Draw::closed_line(corners(b), Pen::new(1.5, p.acc)));
        if text.text.is_empty() {
            let c = lay.caret(0);
            q.text(
                at(c.p0.x + text.size * 0.12, (c.p0.y + c.p1.y) / 2.0),
                Align2::LEFT_CENTER,
                "文字を入力",
                font((text.size * v.zoom / v.ppp * 0.6).clamp(12.0, 60.0) as f32),
                Color32::from_gray(150),
            );
        }
        if let Some(r) = &ed.preedit {
            // 変換中の文字には下線（縦書きは右側の線）を引き、選んでいる文節は太くする
            let line = |r: std::ops::Range<usize>, w: f32| {
                for s in lay.selection(r) {
                    let [a, b] = if text.vertical { [s[0], s[1]] } else { [s[3], s[2]] }.map(|p| at(p.x, p.y));
                    q.line_segment([a, b], Pen::new(w + 2.0, Color32::from_black_alpha(140)));
                    q.line_segment([a, b], Pen::new(w, Color32::WHITE));
                }
            };
            line(r.clone(), 1.5);
            if let Some(c) = &ed.clause {
                line(c.clone(), 3.5);
            }
        } else if !ed.range().is_empty() {
            for s in lay.selection(ed.range()) {
                q.add(Draw::convex_polygon(s.map(|p| at(p.x, p.y)).to_vec(), p.acc.gamma_multiply(0.35), Pen::NONE));
            }
        }
        let c = lay.caret(ed.caret);
        let (a, b) = (at(c.p0.x, c.p0.y), at(c.p1.x, c.p1.y));
        let time = ui.input(|i| i.time) - ed.touched;
        if focused && time.rem_euclid(1.06) < 0.53 {
            q.line_segment([a, b], Pen::new(4.0, Color32::from_black_alpha(150)));
            q.line_segment([a, b], Pen::new(2.0, Color32::WHITE));
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(270));
        if focused && ui.memory(|m| m.owns_ime_events(canvas_id())) {
            // 変換候補を、打っている場所のすぐそばに出してもらう
            let area = SRect::from_points(&corners(lay.bounds));
            ui.output_mut(|o| o.ime = Some(IMEOutput { purpose: IMEPurpose::Normal, rect: area, cursor_rect: SRect::from_two_pos(a, b), should_interrupt_composition: false }));
        }
    }

    // ---- 枠・つまみ・案内

    fn overlay(&mut self, ui: &Ui, q: &egui::Painter) {
        let p = pal(ui);
        let typing = self.tabs[self.cur].typing.is_some();
        let hover = self.hover.filter(|h| !self.tabs[self.cur].sel.contains(h));
        let handles = self.handles();
        let t = &mut self.tabs[self.cur];
        let v = t.view;
        let line = |pts: &[Point; 4], pen: Pen| q.add(Draw::closed_line(pts.iter().map(|&p| v.to_screen(p)).collect(), pen));
        for s in crate::state::shown(&t.doc, t.solo, t.screen) {
            let on = s.id == t.screen && t.sel.is_empty();
            let r = s.rect();
            let c = [Point::new(r.x0, r.y0), Point::new(r.x1, r.y0), Point::new(r.x1, r.y1), Point::new(r.x0, r.y1)];
            if on {
                line(&c, Pen::new(1.5, p.acc));
            }
            // 塗り足しがある時は、紙を切る位置を見せる
            if let Some(r) = s.trim() {
                let c = [Point::new(r.x0, r.y0), Point::new(r.x1, r.y0), Point::new(r.x1, r.y1), Point::new(r.x0, r.y1)];
                line(&c, Pen::new(1.0, Color32::from_rgb(235, 80, 80)));
            }
            // 裏表紙と続きの表紙では、背の折り目も見せる
            if let Some(r) = s.spine() {
                for x in [r.x0, r.x1] {
                    let ends = [Point::new(x, r.y0), Point::new(x, r.y1)].map(|p| v.to_screen(p));
                    q.extend(Draw::dashed_line(&ends, Pen::new(1.0, Color32::from_rgb(70, 140, 240)), 7.0, 5.0));
                }
            }
            // 右隣の画面の名前に重ならない長さにする
            let scale = v.zoom / v.ppp;
            let near = crate::state::shown(&t.doc, t.solo, t.screen)
                .map(Screen::rect)
                .filter(|n| n.x0 > r.x0 && (n.y0 - r.y0).abs() * scale < 20.0)
                .map(|n| ((n.x0 - r.x0) * scale - 8.0) as f32)
                .fold(f32::INFINITY, f32::min);
            let (face, ink) = if on { (bold(13.0), p.acc) } else { (font(13.0), p.ink) };
            let full = q.layout_no_wrap(format!("{}　{}×{}", s.name, s.width, s.height), face.clone(), ink);
            let g = if full.size().x <= near {
                full
            } else {
                let mut job = egui::text::LayoutJob::single_section(s.name.clone(), egui::TextFormat::simple(face, ink));
                job.wrap = egui::text::TextWrapping::truncate_at_width(near.max(0.0));
                q.layout_job(job)
            };
            let at = v.to_screen(if v.flip { c[1] } else { c[0] });
            let turn = eframe::emath::Rot2::from_angle((v.rot as f32).to_radians());
            q.add(eframe::epaint::TextShape::new(at + turn * vec2(1.0, -g.size().y - 5.0), g, p.ink).with_angle((v.rot as f32).to_radians()));
        }
        if let Some(h) = hover
            && let Some(c) = t.quad(&[h])
        {
            line(&c, Pen::new(1.5, p.acc.gamma_multiply(0.75)));
        }
        // 一緒に変わる写しがどれか、点線で分かるようにする
        let twins: Vec<Id> =
            t.one().map(|l| l.id).into_iter().chain(t.inside.into_iter().flat_map(|i| t.doc.ancestors(i).into_iter().chain([i]))).flat_map(|i| t.linked(i)).collect();
        for id in twins {
            if let Some(mut c) = t.quad(&[id]).filter(|_| !t.is_hidden(id)).map(|c| c.map(|p| v.to_screen(p)).to_vec()) {
                c.push(c[0]);
                q.extend(Draw::dashed_line(&c, Pen::new(1.5, crate::parts::LINK), 5.0, 4.0));
            }
        }
        // 描く間は、枠がじゃまにならないようにする
        let warps = self.tool == Tool::Warp && (self.set.warp.way != crate::warp::Way::Rub || self.drag.is_some());
        let framed = !typing && !matches!(self.tool, Tool::Brush | Tool::Pen) && !warps;
        if framed {
            for id in t.sel.clone() {
                if let Some(c) = t.quad(&[id]) {
                    line(&c, Pen::new(1.6, p.acc));
                }
            }
            if t.sel.len() > 1 {
                let ids = t.sel.clone();
                if let Some(c) = t.quad(&ids) {
                    line(&c, Pen::new(1.0, p.acc));
                }
            }
        }
        if self.drag.as_ref().is_none_or(|g| matches!(g.kind, Kind::Resize { .. } | Kind::Turn { .. })) {
            let mid = t.quad(&t.sel.clone()).map(|c| v.to_screen(lerp(&c, 0.5, 0.0)));
            for (h, at) in &handles {
                match h {
                    None => {
                        if let Some(m) = mid {
                            q.line_segment([m, *at], Pen::new(1.5, p.acc));
                        }
                        q.circle(*at, 7.0, Color32::WHITE, Pen::new(1.6, p.acc));
                    }
                    Some(_) => drop(q.rect(SRect::from_center_size(*at, vec2(10.0, 10.0)), 0.0, Color32::WHITE, Pen::new(1.6, p.acc), StrokeKind::Middle)),
                }
            }
        }
        if self.drag.as_ref().is_none_or(|g| matches!(g.kind, Kind::Slice { .. } | Kind::Resize { .. })) {
            self.slice_overlay(q);
        }
        self.spot_overlay(q);
        self.draw_guides(q, if let Some(Drag { kind: Kind::Guide(h), .. }) = &self.drag { Some(h) } else { None });
        let v = self.tabs[self.cur].view;
        for [a, b] in &self.guides {
            q.line_segment([v.to_screen(*a), v.to_screen(*b)], Pen::new(1.3, Color32::from_rgb(255, 79, 163)));
        }
        if let Some(Drag { kind: Kind::Band { area: Some(a), .. }, .. }) = &self.drag {
            let c = [Point::new(a.x0, a.y0), Point::new(a.x1, a.y0), Point::new(a.x1, a.y1), Point::new(a.x0, a.y1)].map(|p| v.to_screen(p));
            q.add(Draw::convex_polygon(c.to_vec(), p.acc.gamma_multiply(0.14), Pen::new(1.0, p.acc)));
        }
        region::ants(q, &self.tabs[self.cur]);
        if self.tool == Tool::Pen {
            self.pen_overlay(q, p.acc);
        }
        if self.tool == Tool::Warp {
            self.warp_overlay(q, p.acc);
        }
        self.brush_ring(q);
    }

    fn context_menu(&mut self, res: &egui::Response) {
        if self.tool != Tool::Select {
            return;
        }
        let one = self.tabs[self.cur].one().cloned();
        let mut run = None;
        res.context_menu(|ui| {
            use Cmd::*;
            let list: &[Option<Cmd>] = if self.tabs[self.cur].sel.is_empty() {
                &[Some(Paste), Some(Place), None, Some(Fit)]
            } else if one.as_ref().is_some_and(|l| matches!(l.content, Content::Text(_))) {
                &[
                    Some(EditText),
                    Some(Vertical),
                    None,
                    Some(Duplicate),
                    Some(Copy),
                    Some(Paste),
                    None,
                    Some(Forward),
                    Some(Backward),
                    None,
                    Some(Group),
                    Some(Clip),
                    Some(Lock),
                    None,
                    Some(ExportSelected),
                    None,
                    Some(Delete),
                ]
            } else if one.as_ref().is_some_and(|l| l.slot().is_some()) {
                &[
                    Some(Place),
                    Some(SlotInside),
                    Some(SlotFit(true)),
                    Some(SlotFit(false)),
                    Some(Slot),
                    None,
                    Some(Duplicate),
                    Some(Copy),
                    Some(Paste),
                    None,
                    Some(Forward),
                    Some(Backward),
                    None,
                    Some(Lock),
                    Some(MarkExport),
                    Some(ExportSelected),
                    None,
                    Some(Delete),
                ]
            } else if one.as_ref().is_some_and(|l| l.part().is_some()) {
                &[
                    Some(EnterPart),
                    Some(LinkCopy),
                    Some(MakeButton),
                    Some(Slice),
                    Some(MarkExport),
                    Some(ExportSelected),
                    None,
                    Some(Duplicate),
                    Some(Copy),
                    Some(Paste),
                    None,
                    Some(Forward),
                    Some(Backward),
                    None,
                    Some(Lock),
                    Some(Ungroup),
                    None,
                    Some(Delete),
                ]
            } else if one.as_ref().is_some_and(|l| self.source_of(l).is_some()) {
                &[
                    Some(Sai),
                    Some(Reload),
                    Some(Split),
                    None,
                    Some(Duplicate),
                    Some(Copy),
                    Some(Paste),
                    None,
                    Some(Forward),
                    Some(Backward),
                    None,
                    Some(Group),
                    Some(Clip),
                    Some(Lock),
                    None,
                    Some(MakePart),
                    Some(MakeButton),
                    Some(MarkExport),
                    Some(ExportSelected),
                    None,
                    Some(Delete),
                ]
            } else {
                &[
                    Some(Duplicate),
                    Some(Copy),
                    Some(Paste),
                    None,
                    Some(Forward),
                    Some(Backward),
                    None,
                    Some(Group),
                    Some(Ungroup),
                    Some(Clip),
                    Some(Lock),
                    None,
                    Some(MakePart),
                    Some(MakeButton),
                    Some(MarkExport),
                    Some(ExportSelected),
                    None,
                    Some(Delete),
                ]
            };
            let first = self.enabled(LinkSame).then_some([Some(LinkSame), None]);
            let list: Vec<Option<Cmd>> = first.into_iter().flatten().chain(list.iter().copied()).collect();
            run = self.menu_items(ui, &list);
        });
        if let Some(c) = run {
            self.run(c, &res.ctx);
        }
    }

    /// 選んだ物の近くに、よく使う操作だけを出す。
    fn task_bar(&mut self, ui: &Ui, area: SRect) {
        let t = &mut self.tabs[self.cur];
        if self.drag.is_some() || t.typing.is_some() || self.tool != Tool::Select || t.sel.is_empty() || self.dialog.is_some() || ui.input(|i| i.modifiers.shift) {
            return;
        }
        let ids = t.sel.clone();
        let Some(c) = t.quad(&ids) else { return };
        let own = SRect::from_points(&c.map(|p| t.view.to_screen(p)));
        // 一番じゃまにならない場所を選ぶ
        let mut others = vec![];
        t.shown().for_each(|s| {
            s.layers.iter().for_each(|l| {
                l.visit(&mut |l| {
                    if !l.floats() && !l.is_folder() && l.visible && !ids.contains(&l.id) {
                        others.push((l.id, s.width as f64 * FULL))
                    }
                })
            });
        });
        let v = t.view;
        let mut boxes: Vec<SRect> = others
            .into_iter()
            .take(100)
            .filter_map(|(i, full)| t.bounds(i).filter(|b| b.width() < full))
            .map(|b| SRect::from_points(&[Point::new(b.x0, b.y0), Point::new(b.x1, b.y0), Point::new(b.x1, b.y1), Point::new(b.x0, b.y1)].map(|p| v.to_screen(p))))
            .collect();
        boxes.push(own);
        // 見本帳と下の案内に重ねない
        let mut area = area;
        if self.book.is_some() && self.book_area.left() - area.left() > 380.0 {
            area.max.x = area.max.x.min(self.book_area.left());
        }
        if self.toast.is_some() && self.toast_box.is_positive() {
            area.max.y = area.max.y.min(self.toast_box.top());
        }
        if self.coach_box.is_positive() {
            area.min.y = area.min.y.max(self.coach_box.bottom());
        }
        let id = WId::unique("task bar");
        let size = ui.ctx().memory(|m| m.area_rect(id)).map_or(vec2(360.0, 38.0), |r| r.size());
        let inside = area.shrink(8.0);
        let clamp = |lo: f32, v: f32, hi: f32| v.clamp(lo, hi.max(lo));
        let x = clamp(inside.left(), own.center().x - size.x / 2.0, inside.right() - size.x);
        let y = clamp(inside.top(), own.center().y - size.y / 2.0, inside.bottom() - size.y);
        let spots = [pos2(x, own.bottom() + 16.0), pos2(x, own.top() - size.y - 44.0), pos2(own.right() + 18.0, y), pos2(own.left() - size.x - 18.0, y)];
        let best = spots
            .iter()
            .enumerate()
            .filter(|(_, p)| inside.contains_rect(SRect::from_min_size(**p, size)))
            .map(|(i, p)| {
                let r = SRect::from_min_size(*p, size);
                let hit: f32 = boxes.iter().map(|b| b.intersect(r)).filter(|b| b.is_positive()).map(|b| b.area()).sum();
                (hit + i as f32 * 400.0, *p)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(pos2(x, inside.bottom() - size.y), |b| b.1);

        let (plain, spotting) = (self.has_plain_back(), self.spotting().is_some());
        let t = &self.tabs[self.cur];
        let one = t.one().cloned();
        let full = t.doc.screen(t.screen).is_some_and(|s| own.width() as f64 >= s.width as f64 * FULL * t.view.zoom / t.view.ppp);
        let mut run = None;
        egui::Area::new(id).order(Order::Middle).fixed_pos(best).constrain(false).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).inner_margin(4).corner_radius(8).show(ui, |ui| {
                ui.set_min_height(29.0);
                // 何を出すかを先に決め、1段に入りきらなければ2段にする
                let mut all: Vec<(Cmd, &str, &str, bool)> = vec![];
                let mut b = |c: Cmd, i: &'static str, text: &'static str, main: bool| all.push((c, i, text, main));
                match one.as_ref().map(|l| &l.content) {
                    _ if spotting => b(Cmd::CutSpot, "check", "クリックして消すのを終わる", true),
                    None => {
                        if self.enabled(Cmd::LinkSame) {
                            b(Cmd::LinkSame, "part", "見た目を揃えて連動", false);
                        }
                        b(Cmd::MakePart, "part", "部品にする", false);
                        b(Cmd::Align(commands::Edge::Center), "ac", "左右の中央を揃える", false);
                        if t.sel.len() > 2 {
                            b(Cmd::Spread(own.width() > own.height()), "am", "等間隔に並べる", false);
                        }
                        b(Cmd::Group, "folder", "フォルダにまとめる", true);
                    }
                    Some(Content::Text(x)) => {
                        b(Cmd::EditText, "edit", "文字を書き換える", true);
                        b(Cmd::AddStroke, "text", "縁取りを追加", false);
                        let (i, s) = if x.vertical { ("horz", "横書きに") } else { ("vert", "縦書きに") };
                        b(Cmd::Vertical, i, s, false);
                    }
                    Some(Content::Shape(s)) if s.kind == ShapeKind::Path => {
                        b(Cmd::Tool(Tool::Pen), "pen", "点を直す", true);
                        b(Cmd::Line, "shape", if s.line.is_some() { "中を塗る形にする" } else { "線だけにする" }, false);
                        b(Cmd::AddStroke, "shape", "縁取りを追加", false);
                    }
                    Some(Content::Paint { .. }) => {
                        b(Cmd::Tool(Tool::Brush), "brush", "続きを描く", true);
                        b(Cmd::Tool(Tool::Eraser), "eraser", "消す", false);
                        b(Cmd::AddStroke, "shape", "縁取りを追加", false);
                    }
                    Some(Content::Shape(s)) => {
                        b(Cmd::AddStroke, "shape", "縁取りを追加", true);
                        b(Cmd::Gradient, "fill", if matches!(s.fill, Fill::Gradient { .. }) { "1色に戻す" } else { "グラデーション" }, false);
                        b(Cmd::MakeButton, "part", "文字を入れてボタンにする", false);
                        b(Cmd::Slot, "image", "絵の枠にする", false);
                    }
                    Some(Content::Image { .. }) => {
                        if self.enabled(Cmd::Sai) {
                            b(Cmd::Sai, "image", "sai2で開く", true);
                        }
                        if plain {
                            b(Cmd::ClearBack, "image", "背景を透明に", false);
                        }
                        b(Cmd::Tool(Tool::Region), "crop", "一部を切り抜く", false);
                        b(Cmd::Tool(Tool::Warp), "warp", "変形", false);
                        b(Cmd::Tool(Tool::Brush), "brush", "上に描く", false);
                        if full {
                            b(Cmd::Tool(Tool::Text), "text", "文字を置く", false);
                        } else {
                            b(Cmd::MakeButton, "part", "ボタンにする", false);
                        }
                    }
                    Some(Content::Finish(_)) => {}
                    Some(Content::Folder(Folder { part: Some(p), .. })) if p.slot => {
                        let full = self.enabled(Cmd::SlotInside);
                        b(Cmd::SlotSwap, "image", if full { "絵を入れ替える…" } else { "絵を入れる…" }, !full);
                        if full {
                            b(Cmd::SlotInside, "edit", "中の絵を動かす", true);
                            b(Cmd::SlotFit(true), "fit", "枠いっぱいに", false);
                        }
                    }
                    Some(Content::Folder(Folder { part: Some(p), .. })) => {
                        b(Cmd::EnterPart, "edit", "中を編集", true);
                        if p.states.is_none() {
                            b(Cmd::MakeButton, "states", "ボタンの状態を作る", false);
                        }
                        if p.slice.is_none() {
                            b(Cmd::Slice, "stretch", "伸ばせるようにする", false);
                        }
                        if one.as_ref().is_some_and(|l| l.export.is_none()) {
                            b(Cmd::MarkExport, "exp", "素材にする", false);
                        }
                    }
                    Some(Content::Folder(f)) => {
                        if f.psd.is_some() {
                            b(Cmd::Sai, "image", "sai2で開く", true);
                        }
                        b(Cmd::Tool(Tool::Warp), "warp", "変形", false);
                        b(Cmd::MakePart, "part", "部品にする", false);
                        b(Cmd::Ungroup, "folder", "まとまりを解除", false);
                    }
                }
                let wide = |t: &str| ui.painter().layout_no_wrap(t.into(), font(13.0), Color32::WHITE).size().x + 45.0;
                let (mut rows, mut x) = (vec![vec![]], 84.0);
                for a in all {
                    let w = wide(a.2);
                    if x + w > inside.width() && !rows[rows.len() - 1].is_empty() {
                        rows.push(vec![]);
                        x = 84.0;
                    }
                    x += w;
                    let n = rows.len() - 1;
                    rows[n].push(a);
                }
                let last = rows.len() - 1;
                ui.spacing_mut().item_spacing = vec2(2.0, 3.0);
                for (n, row) in rows.into_iter().enumerate() {
                    ui.horizontal(|ui| {
                        for (c, i, text, main) in row {
                            if icon_text(ui, i, text, main).clicked() {
                                run = Some(c);
                            }
                        }
                        if n < last {
                            return;
                        }
                        ui.separator();
                        for (c, i, name) in [(Cmd::Duplicate, "copy", "複製"), (Cmd::Delete, "trash", "削除")] {
                            if sized_icon(ui, i, false, Tip { name, key: self.set.keys.show(c), ..Default::default() }, 29.0, 18.0).clicked() {
                                run = Some(c);
                            }
                        }
                    });
                }
            });
        });
        if let Some(c) = run {
            self.run(c, ui.ctx());
        }
    }

    /// 練習の案内。
    fn coach(&mut self, ui: &Ui, area: SRect) {
        const STEPS: [&str; crate::STEPS] = [
            "ロゴの文字をダブルクリックして、書き換えてみる（終わりはEsc）",
            "右の「スタイル」か、近くの「縁取りを追加」で飾ってみる",
            "選んだものをドラッグして、動かしてみる",
            "下のボタンをクリックして、右の「押した時」を押してみる",
            "右上の「書き出し」を押してみる",
        ];
        self.coach_box = SRect::NOTHING;
        let Some((uid, done)) = self.practice else { return };
        if self.tabs[self.cur].uid != uid || self.dialog.is_some() || self.tabs[self.cur].inside.is_some() {
            return;
        }
        let Some(n) = done.iter().position(|d| !d) else { return };
        let mut close = false;
        let r = egui::Area::new(WId::unique("coach")).order(Order::Middle).pivot(Align2::CENTER_TOP).fixed_pos(area.center_top() + vec2(0.0, 9.0)).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin { left: 12, right: 4, top: 3, bottom: 3 }).corner_radius(8).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("練習 {}/{}", n + 1, STEPS.len())).font(bold(13.0)).color(pal(ui).acc));
                    ui.label(STEPS[n]);
                    close = tip(sized_icon(ui, "close", false, Tip::new("練習を閉じる"), 26.0, 16.0), Tip::default()).clicked();
                });
            });
        });
        self.coach_box = r.response.rect;
        if close {
            self.practice = None;
        }
    }

    pub fn practiced(&mut self, n: usize) {
        if let Some((uid, done)) = &mut self.practice
            && self.tabs.get(self.cur).is_some_and(|t| t.uid == *uid)
        {
            done[n] = true;
            if done.iter().all(|d| *d) {
                self.practice = None;
                self.say("練習はこれで全部です。あとは自由に触ってみてください".into());
            }
        }
    }
}

/// 画面の名前を押したか。
fn label_at(t: &crate::state::Tab, pos: Pos2) -> Option<Id> {
    t.shown().find_map(|s| {
        let r = s.rect();
        let at = t.view.to_screen(if t.view.flip { Point::new(r.x1, r.y0) } else { Point::new(r.x0, r.y0) });
        let turn = eframe::emath::Rot2::from_angle((t.view.rot as f32).to_radians()).inverse();
        let q = turn * (pos - at);
        (q.y > -24.0 && q.y < -2.0 && q.x > 0.0 && q.x < 60.0 + s.name.chars().count() as f32 * 13.0 + 40.0).then_some(s.id)
    })
}

/// 近くの物の端や中央に、ぴたっと合わせる。
fn snap(v: Vec2, b: &Rect, others: &[Rect], limit: f64, guides: &mut Vec<[Point; 2]>) -> Vec2 {
    let mut best: [Option<(f64, f64, Rect)>; 2] = [None, None];
    for o in others {
        for f in [0.0, 0.5, 1.0] {
            for g in [0.0, 0.5, 1.0] {
                let x = o.x0 + o.width() * f;
                let y = o.y0 + o.height() * f;
                for (slot, d, at) in [(0, x - (b.x0 + v.x + b.width() * g), x), (1, y - (b.y0 + v.y + b.height() * g), y)] {
                    if d.abs() < limit && best[slot].is_none_or(|k| d.abs() < k.0.abs()) {
                        best[slot] = Some((d, at, *o));
                    }
                }
            }
        }
    }
    let v = Vec2::new(v.x + best[0].map_or(0.0, |k| k.0), v.y + best[1].map_or(0.0, |k| k.0));
    let now = *b + v;
    if let Some((_, x, o)) = best[0] {
        guides.push([Point::new(x, o.y0.min(now.y0)), Point::new(x, o.y1.max(now.y1))]);
    }
    if let Some((_, y, o)) = best[1] {
        guides.push([Point::new(o.x0.min(now.x0), y), Point::new(o.x1.max(now.x1), y)]);
    }
    v
}

/// 動かした物の真ん中がほかの画面に入ったら、その画面の物にする。重なる画面では、元の画面を優先する。
fn cross_screens(doc: &mut Document, before: &Document, ids: &[Id], at: Point) {
    let Some(from) = ids.first().and_then(|&i| before.place(i)).map(|p| p.screen) else { return };
    if doc.screen(from).is_none_or(|s| s.rect().contains(at)) {
        return;
    }
    let Some(to) = doc.screens.iter().rev().find(|s| s.rect().contains(at)).map(|s| (s.id, s.origin())) else { return };
    for &i in ids {
        let Some(o) = doc.place(i).and_then(|p| doc.screen(p.screen)).map(Screen::origin) else { continue };
        if let Some(mut l) = doc.remove(i) {
            l.translate(o - to.1);
            doc.insert(Place { screen: to.0, parent: None, index: usize::MAX }, l);
        }
    }
}

/// つまみを`to`まで引いた時の大きさにする。向かい側の角は動かない。
fn resize(t: &mut crate::state::Tab, ids: &[Id], at: (f64, f64), to: Point, shift: bool) {
    let anchor = (1.0 - at.0, 1.0 - at.1);
    if let [id] = *ids
        && let Some(l) = t.doc.layer(id).cloned()
        && let Some(b) = t.renderer.local_box(&t.doc, &l)
    {
        let o = t.doc.place(id).and_then(|p| t.doc.screen(p.screen)).map_or(Vec2::ZERO, Screen::origin);
        let q = l.xf.affine().inverse() * (to - o);
        let spot = |b: &Rect, (u, v): (f64, f64)| Point::new(b.x0 + b.width() * u, b.y0 + b.height() * v);
        let fixed = l.xf.affine() * spot(&b, anchor);
        let side = |f: f64, lo: f64, hi: f64, q: f64| if f == 0.5 { 1.0 } else { ((if f == 1.0 { q - lo } else { hi - q }) / (hi - lo).max(1e-6)).max(0.0) };
        let (mut kx, mut ky) = (side(at.0, b.x0, b.x1, q.x), side(at.1, b.y0, b.y1, q.y));
        let shape = matches!(l.content, Content::Shape(_));
        let corner = at.0 != 0.5 && at.1 != 0.5;
        if corner && (shape == shift) {
            kx = kx.max(ky);
            ky = kx;
        }
        // つぶれて見えなくならないよう、4画素で止める
        kx = kx.max(4.0 / (b.width() * l.xf.sx.abs()).max(1e-6)).max(0.001);
        ky = ky.max(4.0 / (b.height() * l.xf.sy.abs()).max(1e-6)).max(0.001);
        if corner && (shape == shift) {
            kx = kx.max(ky);
            ky = kx;
        }
        let Some(n) = t.doc.layer_mut(id) else { return };
        match &mut n.content {
            Content::Text(x) => {
                let size = (x.size * kx * 10.0).round() / 10.0;
                kx = size / x.size;
                ky = kx;
                x.size = size;
            }
            Content::Shape(s) => (s.w, s.h) = ((s.w * kx).round().max(1.0), (s.h * ky).round().max(1.0)),
            _ => (n.xf.sx, n.xf.sy) = (n.xf.sx * kx, n.xf.sy * ky),
        }
        if (kx - ky).abs() < 1e-9 && !shape {
            n.effects.scale(kx);
        }
        let n = n.clone();
        let Some(nb) = t.renderer.local_box(&t.doc, &n) else { return };
        t.doc.layer_mut(id).into_iter().for_each(|l| l.xf.pin(spot(&nb, anchor), fixed));
        return;
    }
    let Some(b) = t.bounds_of(ids) else { return };
    if let [id] = *ids
        && (at.0 == 0.5 || at.1 == 0.5)
        && let Some(s) = t.doc.layer(id).and_then(Layer::part).and_then(|p| p.slice)
    {
        // 角がつぶれない大きさで止める
        let o = t.doc.place(id).and_then(|p| t.doc.screen(p.screen)).map_or(Vec2::ZERO, Screen::origin);
        let (w, h) = ((s.left + s.right).max(4.0), (s.top + s.bottom).max(4.0));
        let mut n = b;
        match at {
            (0.0, _) => n.x0 = to.x.round().min(b.x1 - w),
            (1.0, _) => n.x1 = to.x.round().max(b.x0 + w),
            (_, 0.0) => n.y0 = to.y.round().min(b.y1 - h),
            _ => n.y1 = to.y.round().max(b.y0 + h),
        }
        return t.stretch(id, n - o);
    }
    // まとまりは、比を保って中身ごと変える
    let fixed = Point::new(b.x0 + b.width() * anchor.0, b.y0 + b.height() * anchor.1);
    let k = ((to.x - fixed.x) * (at.0 - anchor.0) / b.width().max(1e-6)).max((to.y - fixed.y) * (at.1 - anchor.1) / b.height().max(1e-6)).max(0.01);
    for &i in ids {
        let o = t.doc.place(i).and_then(|p| t.doc.screen(p.screen)).map_or(Vec2::ZERO, Screen::origin);
        t.doc.layer_mut(i).into_iter().for_each(|l| l.transform(fixed - o, k, 0.0));
    }
}
