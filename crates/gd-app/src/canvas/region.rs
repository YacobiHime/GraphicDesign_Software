//! 範囲を囲んで、切り抜く・消す・分ける。

use eframe::egui::{self, Color32, Order, Painter, Pos2, Rect as SRect, Shape as Draw, Stroke as Pen, Ui, vec2};
use gd_core::{
    kurbo::{Affine, BezPath, Ellipse, Point, Rect, Shape as _, Vec2},
    *,
};
use gd_render::{erase_region, hide_region};

use super::{Kind, rect_from};
use crate::{
    App,
    commands::Cmd,
    state::{Region, Tab, Tool, View},
    widgets::{Bar, icon_text},
};

pub(super) fn outline(pts: &[Point]) -> BezPath {
    let mut p = BezPath::new();
    for (i, q) in pts.iter().enumerate() {
        if i == 0 { p.move_to(*q) } else { p.line_to(*q) }
    }
    p.close_path();
    p
}

impl App {
    pub(super) fn down_region(&mut self, pos: Pos2, d: Point) {
        let old = self.tabs[self.cur].region.clone();
        // 囲んだ所の中から引けば、囲みだけを動かす
        let inside = old.as_ref().is_some_and(|r| r.path.contains(d));
        self.begin(pos, d, Kind::Region { old, inside, pts: vec![d] });
    }

    pub(super) fn drag_region(&mut self, start: Point, d: Point, square: bool, old: Option<&Region>, pts: &mut Vec<Point>) {
        let shape = self.set.region_shape;
        let t = &mut self.tabs[self.cur];
        let path = match old {
            Some(r) => Affine::translate((d - start).round()) * r.path.clone(),
            None if shape == 2 => {
                if pts.last().is_none_or(|p| p.distance(d) * t.view.zoom / t.view.ppp > 1.5) {
                    pts.push(d);
                }
                outline(pts)
            }
            None => {
                // 画素の境目に合わせ、縁がにじまないようにする
                let r = rect_from(start, d, square);
                let r = Rect::new(r.x0.round(), r.y0.round(), r.x1.round(), r.y1.round());
                if shape == 0 { r.to_path(0.1) } else { Ellipse::from_rect(r).to_path(0.05) }
            }
        };
        t.region = Some(Region { path });
    }

    /// 囲み終わり。何も選んでいなければ、囲んだ所にある物を選ぶ。
    pub(super) fn drop_region(&mut self, moved: bool, d: Point) {
        let t = &mut self.tabs[self.cur];
        if !moved {
            t.region = None;
            // 囲まずに押した時は、切り抜く相手を選ぶ
            let hit = t.hit(d).map(|i| t.unit(i));
            return t.select(hit.into_iter().collect());
        }
        let Some(r) = &t.region else { return };
        let b = r.path.bounding_box();
        if b.width() < 1.0 || b.height() < 1.0 {
            t.region = None;
            return;
        }
        if t.sel.is_empty() {
            let spots = (0..25).map(|i| ((i % 5) as f64 + 0.5, (i / 5) as f64 + 0.5)).map(|(x, y)| Point::new(b.x0 + b.width() * x / 5.0, b.y0 + b.height() * y / 5.0));
            let spots: Vec<Point> = [b.center()].into_iter().chain(spots).filter(|p| r.path.contains(*p)).collect();
            if let Some(id) = spots.into_iter().find_map(|p| t.hit(p)) {
                let id = t.unit(id);
                t.select(vec![id]);
            }
        }
    }

    /// 囲んだ範囲で、選んでいる物を切り抜く。
    pub fn run_region(&mut self, c: Cmd) {
        let soft = self.set.region_soft;
        let t = &mut self.tabs[self.cur];
        let Some(r) = t.region.clone() else { return };
        let ids = t.doc.top_level(&t.sel);
        if ids.iter().any(|&i| t.is_locked(i)) {
            return self.say_with("固定されているので変えられません".into(), "固定を外す", Cmd::Lock);
        }
        let area = r.path.bounding_box();
        // 相手から離れた所を囲んでいる時に、全部が消えないようにする
        if !t.bounds_of(&ids).is_some_and(|b| b.overlaps(area) && b.intersect(area).area() > 0.0) {
            return self.say("囲んだ所に、選んだものがありません".into());
        }
        let before = t.doc.clone();
        let mut made = vec![];
        for &id in &ids {
            let (Some(l), Some(p)) = (t.doc.layer(id).cloned(), t.doc.place(id)) else { continue };
            let o = t.origin(id);
            let limit = t.renderer.bounds(&t.doc, &l);
            let cut = |keep: bool, l: &Layer| trim(l, &r.path, o, soft, keep, limit);
            match c {
                Cmd::RegionKeep | Cmd::RegionCut => {
                    let n = cut(c == Cmd::RegionKeep, &l);
                    t.doc.layer_mut(id).into_iter().for_each(|l| *l = n.clone());
                }
                _ => {
                    let rest = cut(false, &l);
                    t.doc.layer_mut(id).into_iter().for_each(|l| *l = rest.clone());
                    let mut n = t.doc.duplicate(&cut(true, &l));
                    n.name = format!("{} の一部", t.doc.layer_name(&l));
                    made.push(n.id);
                    let at = t.above(t.off_variant(p));
                    t.doc.insert(at, n);
                }
            }
        }
        let gone = ids.iter().chain(&made).any(|&i| t.doc.layer(i).is_some_and(vanished));
        if gone && c != Cmd::RegionCut {
            t.doc = before;
            return self.say("囲んだ所には、何も描かれていません".into());
        }
        let (label, said) = match c {
            Cmd::RegionKeep => ("囲んだ部分だけ残す", "囲んだ部分だけを残しました"),
            Cmd::RegionCut => ("囲んだ部分を消す", "囲んだ部分を消しました"),
            _ => ("別のレイヤーに分ける", "囲んだ部分を、別のレイヤーに分けました"),
        };
        t.history.record(&before, label, None);
        t.region = None;
        t.tidy();
        if !made.is_empty() {
            t.select(made);
        }
        // 続けて動かせるようにする。消す時は、何か所も続けて囲めるようにする
        if c != Cmd::RegionCut {
            self.tool = Tool::Select;
        }
        self.say_with(said.into(), "元に戻す", Cmd::Undo);
    }

    /// 囲んだ部分だけにした作品と、その中の選んだ物。
    pub(crate) fn region_piece(&mut self) -> Option<(Document, Vec<Id>)> {
        let soft = self.set.region_soft;
        let t = &mut self.tabs[self.cur];
        let r = t.region.clone()?;
        let mut doc = t.doc.clone();
        let mut ids = t.doc.top_level(&t.sel);
        ids.retain(|&id| {
            let Some(l) = t.doc.layer(id).cloned() else { return false };
            let limit = t.renderer.bounds(&t.doc, &l);
            let n = trim(&l, &r.path, t.origin(id), soft, true, limit);
            let some = !vanished(&n) && t.bounds(id).is_some_and(|b| b.intersect(r.path.bounding_box()).area() > 0.0);
            doc.layer_mut(id).into_iter().for_each(|l| *l = n.clone());
            some
        });
        (!ids.is_empty()).then_some((doc, ids))
    }

    /// 囲んだ所のそばに、できることを出す。
    pub(super) fn region_bar(&mut self, ui: &Ui, area: SRect) {
        if self.drag.is_some() || self.dialog.is_some() {
            return;
        }
        let t = &self.tabs[self.cur];
        let Some(r) = &t.region else { return };
        let b = r.path.bounding_box();
        let own = SRect::from_points(&[Point::new(b.x0, b.y0), Point::new(b.x1, b.y0), Point::new(b.x1, b.y1), Point::new(b.x0, b.y1)].map(|p| t.view.to_screen(p)));
        let id = egui::Id::unique("region bar");
        let size = ui.ctx().memory(|m| m.area_rect(id)).map_or(vec2(620.0, 38.0), |r| r.size());
        let inside = area.shrink(8.0);
        let x = (own.center().x - size.x / 2.0).clamp(inside.left(), (inside.right() - size.x).max(inside.left()));
        let below = own.bottom() + 12.0;
        let y = if below + size.y < inside.bottom() { below } else { (own.top() - size.y - 12.0).max(inside.top()) };
        let some = !t.sel.is_empty();
        let mut run = None;
        egui::Area::new(id).order(Order::Middle).fixed_pos(egui::pos2(x, y)).constrain(false).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).inner_margin(4).corner_radius(8).show(ui, |ui| {
                ui.set_min_height(29.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if some {
                        for (c, i, name, main) in [
                            (Cmd::RegionKeep, "crop", "囲んだ部分だけ残す", true),
                            (Cmd::RegionCut, "eraser", "囲んだ部分を消す", false),
                            (Cmd::RegionSplit, "copy", "別のレイヤーに分ける", false),
                        ] {
                            if icon_text(ui, i, name, main).clicked() {
                                run = Some(c);
                            }
                        }
                        // 狭い時は出さない。上のバーにも同じ物がある
                        if inside.width() > 620.0
                            && let Some(v) = Bar::new("ふちのぼかし", 0.0..=60.0, "px").width(150.0).show(ui, self.set.region_soft)
                        {
                            self.set.region_soft = v.max(0.0);
                        }
                    } else {
                        ui.add_space(8.0);
                        ui.label("切り抜きたいものを、レイヤーの一覧で選んでください");
                        ui.add_space(8.0);
                    }
                    if icon_text(ui, "board", "画像を切り取る", false).clicked() {
                        run = Some(Cmd::Crop);
                    }
                });
            });
        });
        run.into_iter().for_each(|c| self.run(c, ui.ctx()));
    }
}

/// 残った所がないか。
fn vanished(l: &Layer) -> bool {
    l.paint().is_some_and(|p| p.is_empty()) || l.mask.as_ref().is_some_and(|m| m.hide.base() == 255 && m.hide.is_empty())
}

/// 1つのレイヤーを切り抜く。描いた絵は画素を消し、ほかの物は隠すだけにする。
fn trim(l: &Layer, path: &BezPath, origin: Vec2, soft: f64, keep: bool, bounds: Option<Rect>) -> Layer {
    let mut n = l.clone();
    let to = |m: Affine| (m.inverse() * Affine::translate(-origin) * path.clone(), soft / m.determinant().abs().sqrt().max(1e-6));
    if let Content::Paint { px } = &mut n.content {
        let (path, soft) = to(l.xf.affine());
        *px = erase_region(px, &path, soft, keep);
        return n;
    }
    let mask = n.mask.take().unwrap_or_else(|| n.new_mask());
    n.mask = Some(mask);
    let Some(m) = n.mask_affine() else { return n };
    let (path, soft) = to(m);
    // 文字のはみ出しや、中身に付いた縁取りの分も含める
    let b = bounds.unwrap_or(Rect::ZERO).inflate(256.0, 256.0);
    let b = m.inverse().transform_rect_bbox(b);
    let limit = [b.x0.floor(), b.y0.floor(), b.x1.ceil(), b.y1.ceil()].map(|v| v.clamp(-60000.0, 60000.0) as i32);
    if let Some(mask) = &mut n.mask {
        mask.hide = hide_region(&mask.hide, &path, soft, keep, limit);
    }
    n
}

/// 囲んだ所を、白黒の点線で示す。
pub(super) fn ants(q: &Painter, t: &Tab) {
    let Some(r) = &t.region else { return };
    let pts = flat(&t.view, &r.path);
    for (c, shift) in [(Color32::BLACK, 0.0), (Color32::WHITE, 5.0)] {
        q.extend(Draw::dashed_line_with_offset(&pts, Pen::new(1.4, c), &[5.0], &[5.0], shift));
    }
}
/// 画面に出すための折れ線。
pub(super) fn flat(v: &View, path: &BezPath) -> Vec<Pos2> {
    let mut out = vec![];
    let mut start = None;
    kurbo::flatten(v.affine() * path.clone(), 0.2, |e| match e {
        kurbo::PathEl::MoveTo(p) => {
            start = Some(p);
            out.push(p);
        }
        kurbo::PathEl::LineTo(p) => out.push(p),
        kurbo::PathEl::ClosePath => out.extend(start),
        _ => {}
    });
    out.into_iter().map(|p| egui::pos2(p.x as f32, p.y as f32)).collect()
}
