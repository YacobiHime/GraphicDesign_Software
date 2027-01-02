//! 絵を入れる枠の操作。

use eframe::egui::{self, Align2, Color32, Painter, Rect as SRect, Stroke as Pen, Ui, pos2, vec2};
use gd_core::{kurbo::Point, *};

use crate::{
    App,
    commands::Cmd,
    jobs::How,
    state::Tab,
    theme::{bold, icon},
    widgets::{check, note, section, wide},
};

/// 画面いっぱいとみなす割合。もう絵が入った背景の枠に、上から置く絵が入ってしまわないようにする
const FULL: f64 = 0.95;

impl Tab {
    /// 選んでいる枠。中の絵や形を選んでいる時も、その枠。
    pub fn slot_selected(&self) -> Option<Id> {
        let [id] = self.sel[..] else { return None };
        self.doc.ancestors(id).into_iter().chain([id]).rev().find(|&i| self.doc.layer(i).is_some_and(|l| l.slot().is_some()))
    }
    pub fn slot_is_full(&self, id: Id) -> bool {
        self.doc.layer(id).is_some_and(|l| l.slot_picture().is_some())
    }
    /// 枠の形の四隅。作業台の座標。
    fn slot_quad(&self, id: Id) -> Option<[Point; 4]> {
        let (l, s) = self.doc.layer(id)?.slot()?;
        let o = self.doc.place(id).and_then(|p| self.doc.screen(p.screen))?.origin();
        Some([(0.0, 0.0), (s.w, 0.0), (s.w, s.h), (0.0, s.h)].map(|p| l.xf.affine() * Point::from(p) + o))
    }
    /// `d`に絵を落とした時に、入れる枠。
    pub fn slot_at(&self, d: Point) -> Option<Id> {
        let s = self.shown().rev().find(|s| s.rect().contains(d))?;
        let inside = |id: Id| {
            let Some(q) = self.slot_quad(id) else { return false };
            let side = |i: usize| (q[(i + 1) % 4] - q[i]).cross(d - q[i]);
            (0..4).all(|i| side(i) >= 0.0) || (0..4).all(|i| side(i) <= 0.0)
        };
        let full = |id: Id| self.slot_quad(id).is_some_and(|q| (q[1] - q[0]).hypot() >= s.width as f64 * FULL && (q[3] - q[0]).hypot() >= s.height as f64 * FULL);
        self.doc.slots(s.id).into_iter().filter(|&i| !self.is_hidden(i) && inside(i)).find(|&i| !(self.slot_is_full(i) && full(i)))
    }
    /// 何も選んでいない時に埋めていく枠。今の画面の空の枠を、大きい順に、同じ大きさなら作った順に並べる。
    fn open_slots(&self) -> Vec<Id> {
        if !self.sel.is_empty() {
            return vec![];
        }
        let area = |id: Id| self.doc.layer(id).and_then(|l| Some(l.xf.affine().transform_rect_bbox(l.slot()?.1.rect()).area())).unwrap_or(0.0);
        let mut list: Vec<(Id, i64)> =
            self.doc.slots(self.screen).into_iter().rev().filter(|&i| !self.slot_is_full(i) && !self.is_hidden(i)).map(|i| (i, area(i).max(1.0).log(1.1).round() as i64)).collect();
        list.sort_by_key(|l| -l.1);
        list.into_iter().map(|l| l.0).collect()
    }
    /// 何枚も絵を入れる時の、入れる順番。`first`の後は、空いている枠を手前から。
    fn slots_from(&self, first: Id) -> Vec<Id> {
        let screen = self.doc.place(first).map_or(self.screen, |p| p.screen);
        let mut rest = self.doc.slots(screen);
        // 重なりの順で、`first`の次の枠から数える
        if let Some(i) = rest.iter().position(|&i| i == first) {
            rest.rotate_left(i);
        }
        rest.into_iter().filter(|&i| i == first || (!self.slot_is_full(i) && !self.is_hidden(i))).collect()
    }
}

impl App {
    /// 新しい絵を入れてよい、選んでいる枠。もう絵が入っていれば、`swap`の時だけ。
    /// 枠に絵を入れた後は枠を選んだままなので、続けて別の絵を置いた時に、前の絵が消えないようにする。
    pub fn slot_to_fill(&self, swap: bool) -> Option<Id> {
        let t = self.tab()?;
        t.slot_selected().filter(|&i| swap || !t.slot_is_full(i))
    }
    /// 選んだ絵を置く先。何も選んでいなければ、空いている枠を先に埋める。
    pub fn how_to_place(&self, swap: bool) -> How {
        match self.tab().and_then(|t| Some((t, self.slot_to_fill(swap)?))) {
            Some((t, id)) => How::Into { uid: t.uid, slots: t.slots_from(id) },
            None => match self.tab().map(|t| (t.uid, t.open_slots())) {
                Some((uid, slots)) if !slots.is_empty() => How::Into { uid, slots },
                _ => How::Place,
            },
        }
    }
    /// 絵のファイルを、`self.over`の場所に落とした時の置き先。
    pub fn how_to_drop(&self) -> How {
        let slot = self.over.and_then(|p| self.tab().filter(|_| !self.home).and_then(|t| Some((t, t.slot_at(t.view.to_doc(p))?))));
        match slot {
            Some((t, id)) => How::Into { uid: t.uid, slots: t.slots_from(id) },
            None => match (self.over.filter(|p| !self.home && self.work.contains(*p)), self.tab()) {
                (Some(p), Some(t)) => {
                    let d = t.view.to_doc(p);
                    How::At { uid: t.uid, at: [d.x, d.y] }
                }
                _ => How::Place,
            },
        }
    }

    /// 枠に絵を入れる。
    pub fn put_in_slot(&mut self, slot: Id, asset: Asset) {
        let t = &mut self.tabs[self.cur];
        let (again, mut put) = (t.slot_is_full(slot), 0);
        t.edit(if again { "枠の絵を入れ替え" } else { "枠に絵を入れる" }, None, |d| {
            let a = d.new_id();
            d.assets.insert(a, std::sync::Arc::new(asset));
            d.fill_slot(slot, a);
            put = a;
        });
        // 連動する写しにも同じ絵が入る。大きさは、それぞれの枠に合わせる
        let same = |t: &Tab, i: Id| i != slot && t.doc.layer(i).and_then(Layer::slot_picture).and_then(Layer::asset) == Some(put);
        let screens: Vec<Id> = t.doc.screens.iter().map(|s| s.id).collect();
        for i in screens.into_iter().flat_map(|s| t.doc.slots(s)).filter(|&i| same(t, i)).collect::<Vec<_>>() {
            t.doc.fit_slot(i, true);
        }
        if t.inside.is_some_and(|i| i != slot && !t.doc.ancestors(slot).contains(&i)) {
            t.inside = None;
        }
        t.select(vec![slot]);
        let s = if again { "枠の絵を入れ替えました。Ctrl+Zで戻せます" } else { "枠に絵を入れました。大きさや場所も直せます" };
        self.say_with(s.into(), "中の絵を動かす", Cmd::SlotInside);
    }

    pub fn run_slot(&mut self, c: Cmd) {
        let t = &mut self.tabs[self.cur];
        match c {
            Cmd::Slot => {
                let Some(id) = t.slot_selected().or(t.one().map(|l| l.id)) else { return };
                let on = t.doc.layer(id).is_some_and(|l| l.slot().is_none());
                let mut made = None;
                t.edit(if on { "絵を入れる枠にする" } else { "絵を入れる枠をやめる" }, None, |d| {
                    made = d.make_slot(id);
                    if let Some(l) = made.and_then(|i| d.layer_mut(i)).filter(|l| on && l.name.is_empty()) {
                        l.name = "絵の枠".into();
                    }
                });
                t.select(made.into_iter().collect());
                self.say(
                    if on {
                        "絵を入れる枠にしました。ここへ絵をドラッグすると、形に合わせて入ります"
                    } else {
                        "ただの部品に戻しました"
                    }
                    .into(),
                );
            }
            Cmd::SlotFit(cover) => {
                let Some(id) = t.slot_selected() else { return };
                t.edit(if cover { "枠いっぱいに広げる" } else { "絵の全体を枠に収める" }, None, |d| {
                    d.fit_slot(id, cover);
                });
            }
            Cmd::SlotInside => {
                let Some(id) = t.slot_selected() else { return };
                let Some(p) = t.doc.layer(id).and_then(Layer::slot_picture).map(|l| l.id) else { return };
                t.enter(id);
                t.select(vec![p]);
                self.set_tool(crate::state::Tool::Select);
                self.say("枠の中の絵だけを動かせます。角の四角で大きさも変えられます。Escで終わります".into());
                self.toast.iter_mut().for_each(|t| t.inside = Some(id));
            }
            _ => {}
        }
    }

    pub fn slot_props(&mut self, ui: &mut Ui, id: Id, run: &mut Option<Cmd>) {
        let full = self.tabs[self.cur].slot_is_full(id);
        let stop = section(ui, "絵の枠", Some("枠をやめる"), |ui| {
            if wide(ui, if full { "絵を入れ替える…" } else { "絵を入れる…" }).clicked() {
                *run = Some(Cmd::SlotSwap);
            }
            if full {
                for (c, name) in [(Cmd::SlotInside, "中の絵を動かす"), (Cmd::SlotFit(true), "枠いっぱいに広げる"), (Cmd::SlotFit(false), "絵の全体を枠に収める")]
                {
                    if wide(ui, name).clicked() {
                        *run = Some(c);
                    }
                }
            }
            let now = self.tabs[self.cur].doc.layer(id).and_then(Layer::part).cloned().unwrap_or_default();
            let t = &mut self.tabs[self.cur];
            let set = |t: &mut Tab, name: &str, f: &dyn Fn(&mut Part)| t.edit(name, None, |d| d.layer_mut(id).and_then(Layer::part_mut).into_iter().for_each(f));
            ui.add_space(3.0);
            ui.label("枠の外へ飛び出させる側");
            ui.horizontal(|ui| {
                for (i, name) in ["左", "上", "右", "下"].into_iter().enumerate() {
                    let b = ui.selectable_label(now.pop[i], name);
                    b.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, now.pop[i], format!("飛び出す側 {name}")));
                    if b.clicked() {
                        set(t, "枠から飛び出す側", &|p| p.pop[i] = !p.pop[i]);
                    }
                }
            });
            if now.pop.contains(&true) {
                note(ui, "絵を枠より大きくすると、選んだ側だけが枠の外まで見えます。");
            }
            if check(ui, "選んでいない時を白黒にする", now.states.is_some()) {
                set(t, "選んでいない時を白黒にする", &|p| {
                    p.states = if p.states.is_some() {
                        None
                    } else {
                        // 白黒のほかは、薄くしない。キャラクターを選ぶ画面などで使う
                        let off = Look { adjust: Adjust { saturation: 0.0, brightness: 0.85, ..Default::default() }, ..Default::default() };
                        Some(States { off, ..Default::default() })
                    };
                    p.state = State::Normal;
                });
            }
            note(ui, "PSDやPNGの絵を、枠の上へドラッグしても入ります。はみ出した所は、枠の形で切り抜きます。");
        });
        if stop {
            *run = Some(Cmd::Slot);
        }
    }
}

/// 空の枠に、案内を重ねる。書き出す絵には入らない。
pub fn hints(t: &Tab, q: &Painter) {
    let v = t.view;
    for s in t.shown() {
        for id in t.doc.slots(s.id) {
            if t.slot_is_full(id) || t.is_hidden(id) {
                continue;
            }
            let Some(c) = t.slot_quad(id) else { continue };
            let big = (c[1] - c[0]).hypot() >= s.width as f64 * 0.9 && (c[3] - c[0]).hypot() >= s.height as f64 * 0.5;
            let c = c.map(|p| v.to_screen(p));
            let mut mid = pos2(c.iter().map(|p| p.x).sum::<f32>() / 4.0, c.iter().map(|p| p.y).sum::<f32>() / 4.0);
            let (w, h) = ((c[1] - c[0]).length(), (c[3] - c[0]).length());
            // 背景の枠は、真ん中にほかの物が重なっていることが多いので、案内を上の端に寄せる
            if big {
                mid = c[0] + (c[1] - c[0]) * 0.5 + (c[3] - c[0]).normalized() * 24.0;
            }
            let name = t.doc.layer(id).map(|l| l.name.clone()).filter(|n| big && !n.is_empty() && n != "絵の枠");
            let words = q.layout_no_wrap(name.map_or("絵をここへドラッグ".into(), |n| format!("{n}をここへドラッグ")), bold(12.5), Color32::WHITE);
            let size = vec2(words.size().x + 46.0, 28.0);
            if w > size.x + 12.0 && h > size.y + 12.0 {
                let r = SRect::from_center_size(mid, size);
                q.rect_filled(r, 15.0, Color32::from_black_alpha(150));
                icon(q, "image", pos2(r.left() + 20.0, r.center().y), 16.0, Color32::WHITE);
                q.galley(pos2(r.left() + 33.0, r.center().y - words.size().y / 2.0), words, Color32::WHITE);
            } else if w > 30.0 && h > 30.0 {
                q.circle_filled(mid, 13.0, Color32::from_black_alpha(130));
                icon(q, "image", mid, 15.0, Color32::WHITE);
            }
        }
    }
}

/// 絵のファイルを重ねている間、入る枠を目立たせる。枠の上でなければfalse。
pub fn target(t: &Tab, q: &Painter, at: egui::Pos2) -> bool {
    let Some(c) = t.slot_at(t.view.to_doc(at)).and_then(|i| t.slot_quad(i)) else { return false };
    let c = c.map(|p| t.view.to_screen(p));
    q.add(egui::Shape::convex_polygon(c.to_vec(), Color32::from_white_alpha(60), Pen::new(4.0, crate::theme::PRIMARY)));
    let mid = pos2(c.iter().map(|p| p.x).sum::<f32>() / 4.0, c.iter().map(|p| p.y).sum::<f32>() / 4.0);
    q.text(mid, Align2::CENTER_CENTER, "ここで離すと、この枠に入ります", bold(16.0), Color32::WHITE);
    true
}
