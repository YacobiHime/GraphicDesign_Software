//! 画像の形と大きさ：切り取る、画素数を変える、傾きを直す。重ねた処理の一覧もここに置く。

use std::sync::Arc;

use eframe::egui::{self, Ui, vec2};
use gd_core::{kurbo::Shape as _, *};

use crate::{App, commands::Cmd, dialogs::Dialog, state::Tool, theme::pal, widgets::*};

/// 画素数を変える時の、設定の途中。
pub struct Resample {
    screen: Id,
    from: [u32; 2],
    to: [u32; 2],
    /// ドット絵のように、画素の形を保つか
    sharp: bool,
}

/// 傾きを直している間の、始めの並び。
pub struct Tilt {
    uid: u64,
    screen: Id,
    base: Vec<Layer>,
    /// 直した後の並び。ほかの操作で変わっていたら、始めからやり直す
    made: Vec<Layer>,
    deg: f64,
    fill: bool,
}

/// 傾けた絵が、元の枠をすき間なく埋める倍率。
fn cover(w: f64, h: f64, deg: f64) -> f64 {
    let (s, c) = (deg.to_radians().sin().abs(), deg.to_radians().cos().abs());
    (c + s * h / w).max(c + s * w / h)
}

/// 置いた絵を、画素の形を保ったまま、見えている大きさの絵に作り直す。
fn bake(d: &mut Document, screen: Id) {
    let mut todo = vec![];
    if let Some(s) = d.screen(screen) {
        s.layers.iter().for_each(|l| {
            l.visit(&mut |l| {
                if let Content::Image { asset, nine: None } = l.content
                    && l.xf.rot == 0.0
                    && (l.xf.sx.abs(), l.xf.sy.abs()) != (1.0, 1.0)
                {
                    todo.push((l.id, asset, l.xf));
                }
            })
        });
    }
    for (id, asset, xf) in todo {
        let Some(a) = d.assets.get(&asset).cloned() else { continue };
        let len = |v: u32, k: f64| ((v as f64 * k.abs()).round() as u32).clamp(1, 16384);
        let (w, h) = (len(a.width, xf.sx), len(a.height, xf.sy));
        let at = |v: u32, n: u32, m: u32| (((v as f64 + 0.5) * m as f64 / n as f64) as u32).min(m - 1) as usize;
        let mut px = Vec::with_capacity(w as usize * h as usize * 4);
        for y in 0..h {
            let row = at(y, h, a.height) * a.width as usize;
            (0..w).for_each(|x| px.extend_from_slice(&a.pixels[(row + at(x, w, a.width)) * 4..][..4]));
        }
        let new = d.new_id();
        let n = Asset { name: a.name.clone(), width: w, height: h, origin: [0, 0], source: None, cut: None, warp: None, pixels: Arc::new(px) };
        d.assets.insert(new, Arc::new(n));
        if let Some(l) = d.layer_mut(id) {
            l.content = Content::Image { asset: new, nine: None };
            (l.xf.x, l.xf.y, l.xf.sx, l.xf.sy) = (l.xf.x.round(), l.xf.y.round(), xf.sx.signum(), xf.sy.signum());
        }
    }
}

/// 同じ並びにある物。
fn beside(d: &mut Document, id: Id) -> Option<(&mut Vec<Layer>, usize)> {
    let p = d.place(id)?;
    let list = match p.parent {
        Some(i) => d.layer_mut(i)?.children_mut()?,
        None => &mut d.screen_mut(p.screen)?.layers,
    };
    Some((list, p.index))
}

impl App {
    /// 囲んだ所だけを残して、画面を小さくする。
    pub fn crop_screen(&mut self) {
        let t = &mut self.tabs[self.cur];
        let Some(s) = t.doc.screen(t.screen).cloned() else { return };
        let Some(r) = &t.region else {
            self.tool = Tool::Region;
            return self.say("残したい所を囲んでください。囲んだら、もう一度「画像を切り取る」を押します".into());
        };
        let b = r.path.bounding_box().intersect(s.rect());
        let r = [b.x0 - s.rect().x0, b.y0 - s.rect().y0, b.x1 - s.rect().x0, b.y1 - s.rect().y0].map(|v| v.round() as i32);
        if r[2] - r[0] < 1 || r[3] - r[1] < 1 {
            return self.say("囲んだ所が、画面の外にあります".into());
        }
        t.edit("画像を切り取る", None, |d| d.screen_mut(s.id).into_iter().for_each(|s| s.crop(r)));
        t.region = None;
        t.view.fit = Some(None);
        self.tool = Tool::Select;
        self.say_with(format!("{}×{}に切り取りました", r[2] - r[0], r[3] - r[1]), "元に戻す", Cmd::Undo);
    }

    pub fn start_resample(&mut self) {
        let t = &self.tabs[self.cur];
        let Some(s) = t.doc.screen(t.screen) else { return };
        let size = [s.width, s.height];
        self.dialog = Some(Dialog::Resample(Resample { screen: s.id, from: size, to: size, sharp: false }));
    }
    pub fn resample_dialog(&mut self, ctx: &egui::Context, r: &mut Resample) -> bool {
        let mut done = false;
        let [w, h] = r.from.map(f64::from);
        let close = dialog(ctx, "画素数を変える", vec2(460.0, 420.0), |ui| {
            egui::Frame::new().inner_margin(16).show(ui, |ui| {
                ui.label(egui::RichText::new(format!("今の大きさ　{}×{}px", r.from[0], r.from[1])).color(pal(ui).sub));
                ui.horizontal(|ui| {
                    let (a, b) = (number(ui, "幅", r.to[0] as f64, 1.0..=16384.0), number(ui, "高さ", r.to[1] as f64, 1.0..=16384.0));
                    if let Some(k) = a.map(|v| v / w).or(b.map(|v| v / h)) {
                        r.to = [w, h].map(|v| (v * k).round().clamp(1.0, 16384.0) as u32);
                    }
                    note(ui, "縦と横の割合は変わりません");
                });
                ui.horizontal(|ui| {
                    for (name, k) in [("半分", 0.5), ("元の大きさ", 1.0), ("2倍", 2.0), ("3倍", 3.0), ("4倍", 4.0)] {
                        if w.max(h) * k <= 16384.0 && button(ui, name).clicked() {
                            r.to = [w, h].map(|v| (v * k).round().max(1.0) as u32);
                        }
                    }
                });
                ui.add_space(6.0);
                let ways = [("なめらか", "ふつうの絵や写真向き"), ("くっきり", "ドット絵向き。画素の形を保つ")];
                if let Some(n) = seg(ui, &ways, r.sharp as usize, None) {
                    r.sharp = n == 1;
                }
                note(
                    ui,
                    if r.sharp {
                        "ドット絵向きです。2倍や3倍など、ちょうどの倍にすると、ますの大きさが揃います。置いた絵は作り直すので、元のファイルの描き直しは付いてこなくなります。"
                    } else {
                        "ふつうの絵や写真向きです。大きくしても、細かい所は増えません。文字や図形は、大きくしても粗くなりません。"
                    },
                );
                ui.add_space(8.0);
                done = ui.add_enabled_ui(r.to != r.from, |ui| primary(ui, "この大きさにする")).inner.clicked();
            });
        });
        if done {
            self.resample(r);
        }
        !(close || done)
    }
    fn resample(&mut self, r: &Resample) {
        let t = &mut self.tabs[self.cur];
        let k = r.to[0] as f64 / r.from[0] as f64;
        t.edit("画素数を変える", None, |d| {
            let Some(s) = d.screen_mut(r.screen) else { return };
            s.scale(k);
            (s.width, s.height) = (r.to[0], r.to[1]);
            if r.sharp {
                bake(d, r.screen);
            }
        });
        t.region = None;
        t.view.fit = Some(None);
        self.say_with(format!("{}×{}にしました", r.to[0], r.to[1]), "元に戻す", Cmd::Undo);
    }

    /// 傾きを直す欄を出す。
    pub fn start_tilt(&mut self) {
        self.tool = Tool::Select;
        let t = &mut self.tabs[self.cur];
        t.select(vec![]);
        let Some(s) = t.doc.screen(t.screen) else { return };
        self.tilt = Some(Tilt { uid: t.uid, screen: s.id, base: s.layers.clone(), made: s.layers.clone(), deg: 0.0, fill: true });
        t.history.seal();
        self.say("右の「傾きを直す」で、角度を決めてください".into());
    }
    /// 傾きを直している間だけ出す欄。
    pub fn tilt_props(&mut self, ui: &mut Ui, s: &Screen) {
        // ほかの作品に移ったり、別の操作をしたりしたら、今の絵を始めの形にする
        if let Some(t) = &self.tilt
            && (t.uid != self.tabs[self.cur].uid || t.screen != s.id || t.made != s.layers)
        {
            self.tilt = None;
        }
        if let Some(t) = &self.tilt {
            let (mut deg, mut fill, mut end) = (t.deg, t.fill, false);
            section(ui, "傾きを直す", None, |ui| {
                if let Some(v) = Bar::new("傾き", -45.0..=45.0, "°").step(0.1).show(ui, deg) {
                    deg = v.clamp(-180.0, 180.0);
                }
                if check(ui, "端に余白が出ないように広げる", fill) {
                    fill = !fill;
                }
                end = wide(ui, "これで決める").clicked();
            });
            if (deg, fill) != (t.deg, t.fill) {
                self.turn(deg, fill);
            }
            if end {
                self.tabs[self.cur].history.seal();
                self.tilt = None;
            }
        }
    }
    /// 画面に何も選んでいない時の、形と大きさの欄。
    pub fn shape_props(&self, ui: &mut Ui, run: &mut Option<Cmd>) {
        section(ui, "形と大きさ", None, |ui| {
            for (c, name) in [(Cmd::Crop, "切り取る…"), (Cmd::Resample, "画素数を変える…"), (Cmd::Straighten, "傾きを直す…")] {
                if wide(ui, name).clicked() {
                    *run = Some(c);
                }
            }
        });
    }
    /// 始めの並びから、`deg`度だけ傾ける。
    pub fn turn(&mut self, deg: f64, fill: bool) {
        let Some(tilt) = &mut self.tilt else { return };
        let t = &mut self.tabs[self.cur];
        let id = tilt.screen;
        let base = &tilt.base;
        t.edit("傾きを直す", Some("tilt"), |d| {
            let Some(s) = d.screen_mut(id) else { return };
            s.layers.clone_from(base);
            let (w, h) = (s.width as f64, s.height as f64);
            let k = if fill { cover(w, h, deg) } else { 1.0 };
            s.layers.iter_mut().for_each(|l| l.transform(kurbo::Point::new(w / 2.0, h / 2.0), k, deg));
        });
        tilt.made = t.doc.screen(id).map(|s| s.layers.clone()).unwrap_or_default();
        (tilt.deg, tilt.fill) = (deg, fill);
    }

    /// 掛ける前の絵を見せる・戻す。
    pub fn compare(&mut self) {
        let t = &mut self.tabs[self.cur];
        t.bare = !t.bare;
        let s = if t.bare { "処理や効果を掛ける前の絵です。もう一度押すと戻ります" } else { "処理や効果を掛けた絵です" };
        self.say(s.into());
    }

    /// 重ねた処理の一覧。上にある物ほど、後から掛かる。
    pub fn stack_box(&mut self, ui: &mut Ui, now: Option<Id>) {
        let t = &self.tabs[self.cur];
        let list: Option<&[Layer]> = match now.and_then(|i| t.doc.place(i)?.parent) {
            Some(p) => t.doc.layer(p).map(Layer::children),
            None => t.doc.screen(t.screen).map(|s| &s.layers[..]),
        };
        let rows: Vec<(Id, String, bool)> = list
            .unwrap_or_default()
            .iter()
            .rev()
            .filter(|l| !l.clip && (l.finish().is_some() || crate::finishes::is_set(l)))
            .map(|l| (l.id, t.doc.layer_name(l), l.visible))
            .collect();
        if rows.is_empty() {
            return;
        }
        let bare = t.bare;
        enum Do {
            Show(bool),
            Pick,
            Swap(Id),
            Drop,
        }
        let mut act = None;
        let mut flip = false;
        section(ui, "重ねた処理", None, |ui| {
            flip = seg(ui, &[("掛けた後", "処理を掛けた後の絵"), ("掛ける前", "処理を掛ける前の絵")], bare as usize, Some(ui.available_width())).is_some();
            for (n, (id, name, on)) in rows.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let mut v = *on;
                    let r = ui.checkbox(&mut v, "");
                    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, format!("処理「{name}」を掛ける")));
                    if r.changed() {
                        act = Some((*id, Do::Show(v)));
                    }
                    let w = (ui.available_width() - 84.0).max(40.0);
                    let b = egui::Button::new((name.as_str(), egui::Atom::grow())).selected(now == Some(*id)).truncate().frame_when_inactive(false).min_size(vec2(w, 24.0));
                    if ui.add_sized([w, 24.0], b).clicked() {
                        act = Some((*id, Do::Pick));
                    }
                    for (i, what, to) in [("up", "後に掛ける", n.checked_sub(1)), ("down", "先に掛ける", Some(n + 1))] {
                        let to = to.and_then(|i| rows.get(i));
                        let b = ui.add_enabled_ui(to.is_some(), |ui| sized_icon(ui, i, false, Tip::new(&format!("「{name}」を{what}")), 24.0, 14.0)).inner;
                        if let Some(to) = to.filter(|_| b.clicked()) {
                            act = Some((*id, Do::Swap(to.0)));
                        }
                    }
                    if sized_icon(ui, "close", false, Tip::new(&format!("「{name}」を外す")), 24.0, 14.0).clicked() {
                        act = Some((*id, Do::Drop));
                    }
                });
            }
            note(ui, "下から順に掛かります。名前を押すと、強さなどを直せます。");
        });
        if flip {
            self.compare();
        }
        let Some((id, what)) = act else { return };
        let t = &mut self.tabs[self.cur];
        match what {
            Do::Show(v) => t.edit(if v { "表示する" } else { "隠す" }, None, |d| d.layer_mut(id).into_iter().for_each(|l| l.visible = v)),
            Do::Pick => t.select(vec![id]),
            Do::Swap(to) => t.edit("処理の順番", None, |d| {
                let Some(b) = d.place(to).map(|p| p.index) else { return };
                if let Some((list, a)) = beside(d, id) {
                    list.swap(a, b);
                }
            }),
            Do::Drop => {
                t.edit("処理を外す", None, |d| drop(d.remove(id)));
                t.sel.retain(|&i| i != id);
            }
        }
    }
}
