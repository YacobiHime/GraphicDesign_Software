//! 置いた絵の、背景や紙を透明にする操作。

use std::sync::Arc;

use eframe::egui::{RichText, Ui};
use gd_core::{
    kurbo::{Affine, Point, Vec2},
    *,
};

use crate::{
    App,
    commands::Cmd,
    state::{Tab, Tool},
    theme::pal,
    widgets::{Bar, check, chip, note, section, seg, wide},
};

/// これより画素の多い絵は、バーを離してから計算する。引いている間に、画面が止まらないようにする
const BIG: usize = 4_000_000;

/// 離した時に反映する、透明にするやり方。
pub struct Waiting {
    uid: u64,
    id: Id,
    label: String,
    how: Cut,
}

impl Tab {
    fn asset_of(&self, id: Id) -> Option<(Id, &Arc<Asset>)> {
        let Content::Image { asset, .. } = self.doc.layer(id)?.content else { return None };
        Some((asset, self.doc.assets.get(&asset)?))
    }
}

impl App {
    /// 背景や紙を透明にする絵。枠を選んでいる時は、中の絵。
    pub fn cut_target(&self) -> Option<Id> {
        let t = self.tab().filter(|_| !self.home)?;
        let l = t.one()?;
        let l = if l.slot().is_some() { l.slot_picture()? } else { l };
        t.asset_of(l.id).filter(|(_, a)| a.width > 0 && a.height > 0).map(|_| l.id)
    }
    fn cut_asset(&self) -> Option<&Arc<Asset>> {
        self.tab()?.asset_of(self.cut_target()?).map(|a| a.1)
    }
    /// 今の、透明にするやり方。
    pub fn cut_now(&self) -> Option<Cut> {
        let id = self.cut_target()?;
        match &self.cut_wait {
            Some(w) if w.id == id && self.tab().is_some_and(|t| t.uid == w.uid) => Some(w.how.clone()),
            _ => Some(self.cut_asset()?.flat().cut.as_ref()?.how.clone()),
        }
    }
    /// 線だけを残した絵の、線の色。元の色のままならNone。
    pub fn line_color(&self) -> Option<Color> {
        if let Cut::Line { color, .. } = self.cut_now().filter(|_| self.colors_layer())? { color } else { None }
    }
    pub fn set_line_color(&mut self, c: Color) {
        if let Some(Cut::Line { faint, strong, even, .. }) = self.cut_now() {
            self.adjust_cut("線の色", "color", Cut::Line { faint, strong, even, color: Some(c) });
        }
    }

    /// 透明にするやり方を変える。Noneなら、元の絵に戻す。
    pub fn set_cut(&mut self, label: &str, key: Option<&str>, how: Option<Cut>) {
        let Some(id) = self.cut_target() else { return };
        self.cut_wait = None;
        let t = &mut self.tabs[self.cur];
        let Some((old, a)) = t.asset_of(id) else { return };
        let a = Arc::new(a.with_cut(how));
        let key = key.map(|k| format!("cut {k}{id}"));
        // 同じ絵を使っているほかのレイヤーを変えないように、別の絵として入れる
        t.edit(label, key.as_deref(), |d| {
            let new = d.new_id();
            d.assets.insert(new, a);
            if let Some(Content::Image { asset, .. }) = d.layer_mut(id).map(|l| &mut l.content) {
                *asset = new;
            }
        });
        // 使わなくなった前の絵は手放す。元に戻すための控えには残っている
        if !t.doc.used_assets().contains_key(&old) {
            t.doc.assets.remove(&old);
        }
    }
    /// バーなどで少しずつ変える時。
    fn adjust_cut(&mut self, label: &str, key: &str, how: Cut) {
        let (Some(id), Some(a)) = (self.cut_target(), self.cut_asset()) else { return };
        if a.width as usize * a.height as usize > BIG {
            self.cut_wait = Some(Waiting { uid: self.tabs[self.cur].uid, id, label: label.into(), how });
        } else {
            self.set_cut(label, Some(key), Some(how));
        }
    }
    /// 待たせていた分を反映する。
    pub fn settle_cut(&mut self) {
        if let Some(w) = self.cut_wait.take()
            && self.tab().is_some_and(|t| t.uid == w.uid)
            && self.cut_target() == Some(w.id)
        {
            self.set_cut(&w.label, None, Some(w.how));
        }
    }

    /// 背景を抜けばよさそうな絵か。
    pub fn has_plain_back(&mut self) -> bool {
        let Some(a) = self.cut_asset().filter(|a| a.flat().cut.is_none()).cloned() else { return false };
        let key = Arc::as_ptr(a.raw()) as usize;
        match self.plain {
            Some((k, v)) if k == key => v,
            _ => {
                let v = a.guess_back().plain;
                self.plain = Some((key, v));
                v
            }
        }
    }

    /// 画面に絵が1枚だけで、ほかの物を選んでいない時の、その絵。
    pub fn lone_picture(&self) -> Option<Id> {
        let t = self.tab().filter(|_| !self.home)?;
        if t.sel.iter().any(|&i| t.doc.layer(i).is_some_and(|l| l.finish().is_none())) {
            return None;
        }
        let mut list = vec![];
        t.doc.screen(t.screen)?.layers.iter().for_each(|l| {
            l.visit(&mut |l| {
                if matches!(l.content, Content::Image { .. }) {
                    list.push(l.id);
                }
            })
        });
        (list.len() == 1).then(|| list[0]).filter(|&i| !t.is_locked(i))
    }
    pub fn run_cut(&mut self, c: Cmd) {
        if matches!(c, Cmd::LineOnly | Cmd::ClearBack)
            && self.cut_target().is_none()
            && let Some(id) = self.lone_picture()
        {
            self.tabs[self.cur].select(vec![id]);
        }
        let Some(a) = self.cut_asset().cloned() else { return };
        match c {
            Cmd::LineOnly => {
                self.set_cut("線だけを残す", None, Some(a.guess_line()));
                self.spot = None;
                self.say("紙を透明にして、線だけを残しました。線の色や濃さは、右の「プロパティ」で変えられます".into());
            }
            Cmd::ClearBack => {
                let g = a.guess_back();
                if g.clear {
                    self.say_with("この絵のまわりは、もう透明です。残っている所は、クリックして消せます".into(), "クリックして消す", Cmd::CutSpot);
                    return;
                }
                self.set_cut("背景を透明にする", None, Some(g.how));
                let s = if g.plain {
                    "背景を透明にしました。絵に囲まれて残った所は、クリックして消せます"
                } else {
                    "背景が1色ではないので、残った所があるかもしれません。残った所は、クリックして消せます"
                };
                self.say_with(s.into(), "クリックして消す", Cmd::CutSpot);
            }
            Cmd::Uncut => {
                self.spot = None;
                self.set_cut("透明にする前の絵に戻す", None, None);
            }
            Cmd::CutSpot => {
                if self.spotting().is_some() {
                    return self.spot = None;
                }
                self.set_tool(Tool::Select);
                (self.spot, self.toast) = (self.cut_target().map(|i| (self.tabs[self.cur].uid, i)), None);
            }
            _ => {}
        }
    }

    /// クリックした所を透明にしている途中の絵。
    pub fn spotting(&self) -> Option<Id> {
        let (uid, id) = self.spot?;
        (self.tool == Tool::Select && self.tab()?.uid == uid && self.cut_target() == Some(id) && self.can_spot()).then_some(id)
    }
    /// クリックした所を消せる絵か。
    pub fn can_spot(&self) -> bool {
        // 角を保って伸ばした絵は、押した所と画素の場所が合わない
        let flat = self.cut_target().and_then(|i| self.tab()?.doc.layer(i)).is_some_and(|l| matches!(l.content, Content::Image { nine: None, .. }));
        // 線だけを残した絵には、もう背景がない。やり方を替えると、紙が戻ってしまう
        flat && self.cut_asset().is_some_and(|a| !matches!(a.flat().cut.as_ref().map(|c| &c.how), Some(Cut::Line { .. })))
    }
    /// クリックした所から続く、近い色の所を透明にする。
    pub fn cut_spot(&mut self, id: Id, d: Point) {
        let t = &self.tabs[self.cur];
        let (Some(l), Some((_, a))) = (t.doc.layer(id), t.asset_of(id)) else { return };
        // 変形した絵では、変形する前の場所に直す
        let p = (Affine::translate(t.origin(id)) * l.xf.affine()).inverse() * d;
        let p = a.field().map_or(p, |f| f.back(p));
        let a = a.flat();
        let p = p - Vec2::new(a.origin[0] as f64, a.origin[1] as f64);
        if !(p.x >= 0.0 && p.y >= 0.0 && p.x < a.width as f64 && p.y < a.height as f64) {
            return self.say("透明にしたい所を、絵の上でクリックしてください".into());
        }
        let (x, y) = (p.x as u32, p.y as u32);
        if a.pixels[(y as usize * a.width as usize + x as usize) * 4 + 3] == 0 {
            return self.say("そこは、もう透明です".into());
        }
        let at = a.spot(x, y);
        let how = match a.cut.as_ref().map(|c| c.how.clone()) {
            Some(Cut::Back { color, limit, all, mut spots }) => {
                spots.push(at);
                Cut::Back { color, limit, all, spots }
            }
            // まわりは残したまま、クリックした所だけを消す
            _ => {
                let Cut::Back { color: Color([r, g, b, _]), limit, .. } = a.guess_back().how else { return };
                Cut::Back { color: Color([r, g, b, 0]), limit, all: false, spots: vec![at] }
            }
        };
        self.set_cut("クリックした所を透明にする", None, Some(how));
    }

    pub fn cut_props(&mut self, ui: &mut Ui, run: &mut Option<Cmd>) {
        let Some(a) = self.cut_asset() else { return };
        let big = a.width as usize * a.height as usize > BIG;
        let Some(now) = self.cut_now() else {
            section(ui, "背景を消す", None, |ui| {
                for (c, name) in [(Cmd::ClearBack, "背景を透明にする"), (Cmd::LineOnly, "線だけを残す")] {
                    if wide(ui, name).clicked() {
                        *run = Some(c);
                    }
                }
                self.spot_button(ui, run);
                note(ui, "1色の背景や、線画の白い紙を透明にします。いつでも元の絵に戻せます。");
            });
            return;
        };
        let mut new = None;
        let title = if matches!(now, Cut::Line { .. }) { "線だけを残す" } else { "背景を透明にする" };
        let stop = section(ui, title, Some("元の絵に戻す"), |ui| match now.clone() {
            Cut::Line { faint, strong, color, even } => {
                if let Some(v) = Bar::new("うすい汚れを消す", 0.0..=60.0, "%").show(ui, faint) {
                    new = Some(("faint", Cut::Line { faint: v.clamp(0.0, 95.0), strong, color, even }));
                }
                if let Some(v) = Bar::new("線を濃くする", 0.0..=100.0, "%").show(ui, strong) {
                    new = Some(("strong", Cut::Line { faint, strong: v.clamp(0.0, 100.0), color, even }));
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("線の色").color(pal(ui).sub));
                    if seg(ui, &[("元の色", "描いた時の色のままにする"), ("1色にする", "線を1つの色にする")], color.is_some() as usize, None).is_some() {
                        let color = if color.is_some() { None } else { Some(Color::BLACK) };
                        new = Some(("one", Cut::Line { faint, strong, color, even }));
                    }
                    if let Some(c) = color {
                        chip(ui, &Fill::Solid(c), true, "線の色");
                    }
                });
                if color.is_some() {
                    note(ui, "上の「色」で色を選ぶと、線の色が変わります。");
                }
                if check(ui, "紙の影やむらを消す", even) {
                    new = Some(("even", Cut::Line { faint, strong, color, even: !even }));
                }
            }
            Cut::Back { color, limit, all, spots } => {
                if let Some(v) = Bar::new("消す色の幅", 0.0..=60.0, "%").show(ui, limit) {
                    new = Some(("limit", Cut::Back { color, limit: v.clamp(0.0, 100.0), all, spots: spots.clone() }));
                }
                if color.0[3] > 0 {
                    let names = [("外側だけ", "絵の外側から続いている所だけを消す"), ("囲まれた所も", "背景と同じ色の所を、全部消す")];
                    if seg(ui, &names, all as usize, None).is_some() {
                        new = Some(("all", Cut::Back { color, limit, all: !all, spots: spots.clone() }));
                    }
                }
                self.spot_button(ui, run);
                if !spots.is_empty() && wide(ui, "クリックで消した所を戻す").clicked() {
                    new = Some(("spots", Cut::Back { color, limit, all, spots: vec![] }));
                }
                note(ui, "絵の中まで消えた時は幅を狭く、背景が残った時は広くします。");
            }
        });
        if big {
            note(ui, "大きい絵なので、バーや色は、離した時に反映します。");
        }
        match new {
            Some((k @ ("faint" | "strong" | "limit"), how)) => self.adjust_cut(title, k, how),
            // まわりを残していた時に、クリックした所も戻すと、元の絵と同じになる
            Some(("spots", Cut::Back { color, .. })) if color.0[3] == 0 => *run = Some(Cmd::Uncut),
            Some((_, how)) => self.set_cut(title, None, Some(how)),
            None => {}
        }
        if stop {
            *run = Some(Cmd::Uncut);
        }
    }
    fn spot_button(&self, ui: &mut Ui, run: &mut Option<Cmd>) {
        if self.enabled(Cmd::CutSpot) && wide(ui, if self.spotting().is_some() { "クリックして消すのを終わる" } else { "クリックした所を消す" }).clicked() {
            *run = Some(Cmd::CutSpot);
        }
    }
}
