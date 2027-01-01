//! ブラシと消しゴム。

use std::sync::Arc;

use eframe::egui::{Context, Event, Painter, PointerButton, Pos2, Stroke as Pen, TouchPhase};
use gd_core::{
    brush::{self, Tip, Trace},
    kurbo::{Affine, Point, Rect},
    *,
};

use super::{Drag, Kind, dots::Dots};
use crate::{
    App,
    commands::Cmd,
    state::{BRUSH_MAX, BrushSet, Tool},
    warp::{RUB_MAX, Way},
};

/// 画面の外側で、描いた物を残しておく幅
const MARGIN: f64 = 512.0;

/// 描いている途中の一筆。
pub(super) struct Stroke {
    id: Id,
    trace: Trace,
    on: On,
    /// Shiftを押しながら押して、前の終わりから真っすぐつないだか
    straight: bool,
    started: bool,
    /// ドット絵なら、色を置くますと、描く先の画素への変形
    dots: Option<(Dots, Affine)>,
    last: Option<Tip>,
    /// 始める前に選んでいた物
    sel: Vec<Id>,
}

enum On {
    Paint { before: Arc<Cells<4>>, now: Cells<4> },
    Mask { before: Arc<Cells<1>>, now: Cells<1>, back: bool },
}

impl Stroke {
    pub(super) fn label(&self, erase: bool) -> &'static str {
        match self.on {
            On::Mask { back: true, .. } => "隠した所を戻す",
            _ if erase => "消す",
            _ => "描く",
        }
    }
    pub(super) fn sel(self) -> Vec<Id> {
        self.sel
    }
}

impl App {
    /// 今の道具の、大きさなどの設定。
    pub fn brush(&self) -> BrushSet {
        match self.tool {
            Tool::Warp => self.set.warp.brush,
            Tool::Eraser => self.set.rub.as_ref().filter(|_| self.set.use_rub).map_or(self.set.eraser, |p| p.set),
            _ if self.set.use_picked && self.set.picked.is_some() => self.set.picked.as_ref().map_or(self.set.brush, |p| p.set),
            _ if self.set.use_air => self.set.air,
            _ => self.set.brush,
        }
    }
    pub fn brush_mut(&mut self) -> &mut BrushSet {
        let s = &mut self.set;
        if self.tool == Tool::Warp {
            return &mut s.warp.brush;
        }
        match (self.tool, &mut s.rub, &mut s.picked) {
            (Tool::Eraser, Some(p), _) if s.use_rub => &mut p.set,
            (Tool::Eraser, ..) => &mut s.eraser,
            (_, _, Some(p)) if s.use_picked => &mut p.set,
            _ if s.use_air => &mut s.air,
            _ => &mut s.brush,
        }
    }

    /// 丸いペン先で、なぞる道具か。
    pub(super) fn has_ring(&self) -> bool {
        matches!(self.tool, Tool::Brush | Tool::Eraser) || (self.tool == Tool::Warp && self.set.warp.way == Way::Rub)
    }
    pub(super) fn brush_limit(&self) -> f64 {
        if self.tool == Tool::Warp { RUB_MAX } else { BRUSH_MAX }
    }

    pub(super) fn down_brush(&mut self, pos: Pos2, d: Point, shift: bool) {
        let t = &self.tabs[self.cur];
        let (before, sel) = (t.doc.clone(), t.sel.clone());
        let target = if self.tool == Tool::Eraser { self.erase_target(d) } else { self.paint_target(d) };
        let Some(id) = target else { return };
        let b = self.brush();
        let nib = self.nib(&b);
        self.strokes += 1;
        let seed = self.strokes;
        let t = &mut self.tabs[self.cur];
        let origin = Affine::translate(t.origin(id));
        let screen = t.doc.place(id).and_then(|p| t.doc.screen(p.screen)).map_or(Rect::ZERO, |s| Rect::new(0.0, 0.0, s.width as f64, s.height as f64));
        let Some(area) = t.doc.layer(id).cloned().map(|l| t.renderer.bounds(&t.doc, &l).map_or(screen, |b| b.union(screen))) else { return };
        let Some(l) = t.doc.layer_mut(id) else { return };
        let (on, m) = match &l.content {
            Content::Paint { px } => (On::Paint { before: px.clone(), now: (**px).clone() }, l.xf.affine()),
            _ => {
                if l.mask.is_none() {
                    if self.back {
                        return self.say("消した所はありません".into());
                    }
                    l.mask = Some(l.new_mask());
                }
                let (Some(mask), Some(m)) = (&l.mask, l.mask_affine()) else { return };
                (On::Mask { before: mask.hide.clone(), now: (*mask.hide).clone(), back: self.back }, m)
            }
        };
        let crisp = l.crisp && l.paint().is_some();
        let limit = m.inverse().transform_rect_bbox(area.inflate(MARGIN, MARGIN));
        let limit = [limit.x0, limit.y0, limit.x1, limit.y1].map(|v| v.clamp(-60000.0, 60000.0) as i32);
        let mut trace = Trace::new(origin * m, b.soft / 100.0, b.steady / 100.0, limit).on_paper(b.grain / 100.0, b.size);
        if let Some((stamp, mask)) = nib {
            trace = trace.stamped(stamp, mask, seed);
        }
        // Shiftを押しながら押すと、前に描き終えた所から真っすぐつなぐ
        let from = self.last_tip.filter(|l| shift && (l.0, l.1) == (t.uid, id)).map(|l| l.2);
        from.into_iter().for_each(|f| trace.line(f));
        let dots = crisp.then(|| {
            let to = (origin * m).inverse();
            let mut dots = Dots::default();
            dots.start(from.map(|f| crate::pieces::cell(to * f.at)));
            (dots, to)
        });
        let stroke = Stroke { id, trace, on, straight: from.is_some(), started: false, dots, last: None, sel };
        self.drag = Some(Drag { before, start: d, from: pos, moved: false, kind: Kind::Brush(Box::new(stroke)) });
    }

    /// 描く先のレイヤー。選んでいる物が描いた絵でなければ、すぐ上に新しく作る。
    fn paint_target(&mut self, d: Point) -> Option<Id> {
        let t = &mut self.tabs[self.cur];
        let near = |s: &&Screen| s.rect().inflate(MARGIN, MARGIN).contains(d);
        let under = t.shown().rev().find(|s| s.rect().contains(d)).or(t.doc.screen(t.screen).filter(near)).or(t.shown().rev().find(near));
        let Some(screen) = under.map(|s| s.id) else {
            self.say("画面の中に描いてください".into());
            return None;
        };
        if let Some(l) = t.one().filter(|l| l.paint().is_some())
            && t.doc.place(l.id).is_some_and(|p| p.screen == screen)
        {
            let (id, visible) = (l.id, l.visible);
            return self.may_draw(id, visible).then_some(id);
        }
        if t.screen != screen {
            t.select(vec![]);
            t.screen = screen;
        }
        let mut at = t.anchor();
        if at.parent.is_some_and(|p| t.is_locked(p) || t.is_hidden(p)) {
            at = Place { screen, parent: None, index: usize::MAX };
        }
        let id = t.doc.new_id();
        let crisp = t.doc.screen(screen).is_some_and(|s| s.piece == Some(work::PieceKind::Dots));
        t.doc.insert(at, Layer { crisp, ..Layer::new(id, Content::Paint { px: Arc::default() }) });
        t.select(vec![id]);
        Some(id)
    }

    /// 消す相手。何も選んでいなければ、押した所にある物を選ぶ。
    fn erase_target(&mut self, d: Point) -> Option<Id> {
        let t = &mut self.tabs[self.cur];
        let id = match t.sel[..] {
            [id] => id,
            [] => match t.hit(d).map(|i| t.unit(i)) {
                Some(id) => {
                    t.select(vec![id]);
                    id
                }
                None => {
                    self.say("消したいものの上でドラッグしてください".into());
                    return None;
                }
            },
            _ => {
                self.say("消すものを1つだけ選んでください".into());
                return None;
            }
        };
        let visible = t.doc.layer(id)?.visible;
        self.may_draw(id, visible).then_some(id)
    }

    fn may_draw(&mut self, id: Id, visible: bool) -> bool {
        let t = &self.tabs[self.cur];
        if t.is_locked(id) {
            self.say_with("固定されているので変えられません".into(), "固定を外す", Cmd::Lock);
        } else if !visible {
            self.say_with("隠しているレイヤーには描けません".into(), "表示する", Cmd::Visible);
        } else if t.is_hidden(id) {
            self.say("隠しているフォルダの中には描けません".into());
        } else {
            return true;
        }
        false
    }

    /// この描画までに届いた、ペン先の位置と筆圧。`started`でなければ、押した所から数える。
    fn samples(&mut self, ctx: &Context, was_started: bool) -> Vec<(Pos2, Option<f32>)> {
        let mut started = was_started;
        let mut ended = false;
        let mut out = vec![];
        let mut last = None;
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    _ if ended => {}
                    // ペンの入力は、同じ位置のマウスの動きより先に届く
                    Event::Touch { force, phase, .. } => self.force = force.filter(|_| !matches!(phase, TouchPhase::End | TouchPhase::Cancel)),
                    Event::PointerButton { button: PointerButton::Primary, pressed: true, pos, .. } => {
                        started = true;
                        out.push((*pos, self.force));
                    }
                    Event::PointerButton { button: PointerButton::Primary, pressed: false, .. } => ended = started,
                    Event::PointerMoved(pos) => {
                        last = Some(*pos);
                        if started {
                            out.push((*pos, self.force));
                        }
                    }
                    _ => {}
                }
            }
            if i.events.contains(&Event::PointerGone) {
                self.force = None;
            }
        });
        if !started {
            out.extend(last.or(ctx.pointer_latest_pos()).map(|p| (p, self.force)));
        }
        if matches!(self.tablet, Some(Ok(_))) {
            // 描き始めは、浮かせていた間の0を除く
            let got: Vec<f32> = self.pressures.iter().copied().filter(|&p| was_started || p > 0.0).collect();
            let list = gd_pen::spread(&got, out.len(), self.pressure);
            out.iter_mut().zip(list).for_each(|(o, p)| o.1 = o.1.or(p));
        }
        out
    }

    /// 届いた分だけ描き進める。
    pub(super) fn draw_on(&mut self, ctx: &Context) {
        if self.drag.as_ref().is_some_and(|g| matches!(&g.kind, Kind::Warp(w) if w.rubs())) {
            let Some(mut g) = self.drag.take() else { return };
            if let Kind::Warp(w) = &mut g.kind {
                let list = self.samples(ctx, std::mem::replace(&mut g.moved, true));
                self.rub_on(&g.before, w, list, ctx.input(|i| i.stable_dt) as f64);
                // 止めている間も進むように、描き続ける
                ctx.request_repaint();
            }
            self.drag = Some(g);
            return;
        }
        let Some(started) = self.drag.as_ref().and_then(|g| if let Kind::Brush(s) = &g.kind { Some(s.started) } else { None }) else { return };
        let list = self.samples(ctx, started);
        let (b, view) = (self.brush(), self.tabs[self.cur].view);
        let size = self.set.dot_size.clamp(1, 64) as i32;
        let Some(Drag { kind: Kind::Brush(s), moved, .. }) = &mut self.drag else { return };
        *moved = true;
        for (pos, force) in list {
            if s.straight && s.started {
                continue;
            }
            s.started = true;
            let p = force.map_or(1.0, |f| f.clamp(0.0, 1.0) as f64);
            let tip = Tip { at: view.to_doc(pos), size: b.size * if b.by_size { p } else { 1.0 }, flow: if b.by_flow { p } else { 1.0 } };
            if let Some((dots, to)) = &mut s.dots {
                dots.line_to(*to * tip.at, size);
            } else if s.straight {
                s.trace.line(tip)
            } else {
                s.trace.push(tip)
            }
            s.last = Some(tip);
        }
        self.lay_ink();
    }
    pub(super) fn end_stroke(&mut self) {
        if let Some(Drag { kind: Kind::Brush(s), .. }) = &mut self.drag {
            s.trace.finish();
            if let Some(l) = s.last {
                self.last_tip = Some((self.tabs[self.cur].uid, s.id, l));
            }
        }
        self.lay_ink();
    }

    /// 塗った分を、作品に入れる。
    fn lay_ink(&mut self) {
        let (b, color) = (self.brush(), self.color);
        let erase = self.tool == Tool::Eraser;
        let Some(Drag { kind: Kind::Brush(s), .. }) = &mut self.drag else { return };
        let Some(l) = self.tabs[self.cur].doc.layer_mut(s.id) else { return };
        let k = (b.opacity / 100.0) as f32;
        match (&mut s.on, &mut l.content, &mut l.mask) {
            (On::Paint { before, now }, Content::Paint { px }, _) => {
                if let Some((dots, _)) = &s.dots {
                    dots.apply(now, (!erase).then_some(color));
                } else if erase {
                    s.trace.apply(before, now, brush::erase(k))
                } else {
                    s.trace.apply(before, now, brush::paint(color, k))
                }
                *px = Arc::new(now.clone());
            }
            (On::Mask { before, now, back }, _, Some(m)) => {
                if *back {
                    s.trace.apply(before, now, brush::show(k))
                } else {
                    s.trace.apply(before, now, brush::hide(k))
                }
                m.hide = Arc::new(now.clone());
            }
            _ => {}
        }
    }

    /// 描き終えた後の片付け。何も描かれなかったら、なかったことにする。
    pub(super) fn settle_stroke(&mut self, s: Stroke, before: &Document) {
        let t = &mut self.tabs[self.cur];
        let blank = t.doc.layer(s.id).is_some_and(|l| l.paint().is_some_and(|p| p.is_empty())) && before.layer(s.id).is_none();
        if blank {
            t.doc = before.clone();
            t.tidy();
            return t.select(s.sel);
        }
        if let Some(l) = t.doc.layer_mut(s.id)
            && l.mask.as_ref().is_some_and(|m| m.hide.is_empty() && m.hide.base() == 0)
        {
            l.mask = None;
            self.back = false;
        }
    }

    /// 横に引いて、ブラシの大きさを変える。
    pub(super) fn drag_size(&mut self, from: f64, dx: f64) {
        let v = &self.tabs[self.cur].view;
        let size = from + dx * v.ppp / v.zoom;
        self.brush_mut().size = size.round().clamp(1.0, self.brush_limit());
    }

    /// ペン先の大きさを示す丸。
    pub(super) fn brush_ring(&self, q: &Painter) {
        if !self.has_ring() {
            return;
        }
        let at = match &self.drag {
            Some(Drag { kind: Kind::BrushSize { .. }, from, .. }) => Some(*from),
            Some(Drag { kind: Kind::Brush(_) | Kind::Warp(_), .. }) | None => self.cursor_at,
            _ => None,
        };
        let Some(at) = at else { return };
        if self.dot_ring(q, at) {
            return;
        }
        let v = &self.tabs[self.cur].view;
        let r = (self.brush().size * v.zoom / v.ppp / 2.0) as f32;
        if r >= 3.0 {
            q.circle_stroke(at, r + 0.8, Pen::new(1.0, eframe::egui::Color32::from_black_alpha(170)));
            q.circle_stroke(at, r, Pen::new(1.0, eframe::egui::Color32::from_white_alpha(230)));
        }
    }
}
