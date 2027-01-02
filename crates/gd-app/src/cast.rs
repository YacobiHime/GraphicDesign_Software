//! 動く立ち絵の「表情と場面」。ゲームから呼ぶ名前と、その時の動きと表情を決める。

use eframe::egui::{self, Align2, ComboBox, RichText, Sense, Ui, vec2};
use gd_core::*;

use crate::{
    App,
    motion::{Stage, own_mut, with_motion},
    theme::{bold, font, icon, pal},
    widgets::*,
};

/// 勝手に戻ってくる場面。消したり、名前を変えたりできない
const REST: &str = "待機";

/// 同じ名前にならないように、後ろに数字を付ける。
pub fn free_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..).map(|i| if i == 1 { base.to_owned() } else { format!("{base}{i}") }).find(|n| !taken(n)).unwrap_or_default()
}

/// 表情と場面の表を直す。変わった方だけを、手で決めた物として残す。
fn recast(d: &mut Document, screen: Id, f: impl FnOnce(&mut Vec<Feel>, &mut Vec<Cue>)) {
    let (mut a, mut b) = (d.feels(screen), d.cues(screen));
    let old = (a.clone(), b.clone());
    f(&mut a, &mut b);
    with_motion(d, screen, |m| {
        if a != old.0 {
            m.feels = Some(a);
        }
        if b != old.1 {
            m.cues = Some(b);
        }
    });
}
/// 自分の動きの名前を変える。その動きを使う場面も、付いてくる。
pub fn rename_take(d: &mut Document, screen: Id, i: usize, name: &str) {
    let Some(old) = d.screen(screen).and_then(|s| Some(s.motion.as_ref()?.takes.get(i)?.name.clone())) else { return };
    let used = d.script(screen).takes;
    let new = free_name(name, |n| n != old && used.iter().any(|t| t.name == n));
    recast(d, screen, |_, c| c.iter_mut().filter(|c| c.take == old).for_each(|c| c.take.clone_from(&new)));
    own_mut(d, screen, i, |t| t.name = new);
}
/// 自分の動きを消す。使っていた場面は、待機の動きにする。
pub fn drop_take(d: &mut Document, screen: Id, i: usize) {
    let Some(old) = d.screen(screen).and_then(|s| Some(s.motion.as_ref()?.takes.get(i)?.name.clone())) else { return };
    recast(d, screen, |_, c| c.iter_mut().filter(|c| c.take == old).for_each(|c| c.take = REST.into()));
    with_motion(d, screen, |m| drop(m.takes.remove(i)));
}

/// 選べるフォルダなのに、まだ差分になっていない物。
fn almost(d: &Document, screen: Id) -> Vec<(Id, String)> {
    let mut out = vec![];
    d.screen(screen).into_iter().flat_map(|s| &s.layers).for_each(|l| {
        l.visit(&mut |l| {
            if !l.is_variant() && l.can_vary() && ["表情", "差分", "衣装", "服装", "髪型"].iter().any(|w| l.name.contains(w)) {
                out.push((l.id, l.name.clone()));
            }
        })
    });
    out
}

/// 名前を1つ選ぶ欄。
fn choose(ui: &mut Ui, label: &str, now: &str, list: &[String]) -> Option<usize> {
    let mut hit = None;
    ui.horizontal(|ui| {
        ui.add_sized(vec2(76.0, 24.0), egui::Label::new(RichText::new(label).color(pal(ui).sub)).halign(egui::Align::Min));
        let w = ui.available_width() - 8.0;
        let c = ComboBox::from_id_salt(label).width(w).height(360.0).selected_text(now).truncate().show_ui(ui, |ui| {
            for (i, n) in list.iter().enumerate() {
                if ui.selectable_label(n == now, n).clicked() {
                    hit = Some(i);
                }
            }
        });
        c.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, label));
    });
    hit
}

fn row(ui: &mut Ui, on: bool, glyph: &str, name: &str, side: &str, label: String) -> bool {
    let p = pal(ui);
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &label));
    let bg = match () {
        _ if on => p.accbg,
        _ if res.hovered() => p.hover,
        _ => p.soft,
    };
    let (ink, sub) = if on { (p.accink, p.accink) } else { (p.ink, p.sub) };
    let q = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    q.rect_filled(r, 4.0, bg);
    icon(&q, glyph, r.left_center() + vec2(15.0, 0.0), 14.0, ink);
    let n = q.text(r.left_center() + vec2(29.0, 0.0), Align2::LEFT_CENTER, name, font(12.5), ink);
    let g = q.layout_no_wrap(side.into(), font(11.5), sub);
    // 長い名前の時は、右の説明を譲る
    let x = (r.right() - 9.0 - g.size().x).max(n.right() + 12.0);
    q.galley(egui::pos2(x, r.center().y - g.size().y / 2.0), g, sub);
    res.clicked()
}

impl App {
    pub(crate) fn cast_step(&mut self, ui: &mut Ui, s: &mut Stage) {
        note(ui, "ゲームから名前で呼ぶと、ここで決めた動きと表情に、なめらかに変わります。押すと、右の絵で試せます。");
        self.cue_list(ui, s);
        self.feel_list(ui, s);
        self.try_out(ui, s);
    }

    fn cue_list(&mut self, ui: &mut Ui, s: &mut Stage) {
        let id = s.screen;
        let doc = &self.tabs[self.cur].doc;
        let (cues, feels) = (doc.cues(id), doc.feels(id));
        let own = doc.screen(id).is_some_and(|s| s.motion.as_ref().is_some_and(|m| m.cues.is_some()));
        let mut takes: Vec<String> = self.ready_takes(id).into_iter().map(|t| t.1.name).collect();
        takes.extend(self.tabs[self.cur].doc.screen(id).iter().flat_map(|s| s.motion.iter().flat_map(|m| &m.takes)).map(|t| t.name.clone()));
        let back = section(ui, "場面", own.then_some("最初の表に戻す"), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (i, c) in cues.iter().enumerate() {
                let side = if c.feel.is_empty() { c.take.clone() } else { format!("{}・{}", c.take, c.feel) };
                if row(ui, s.cue == i, if c.stay { "refresh" } else { "play" }, &c.name, &side, format!("場面 {}", c.name)) {
                    (s.cue, s.call, s.playing, s.feel, s.follow) = (i, true, true, None, false);
                }
                if s.cue == i {
                    self.cue_edit(ui, s, i, c, &takes, &feels);
                }
            }
            if wide(ui, "場面を足す").clicked() {
                let name = free_name("新しい場面", |n| cues.iter().any(|c| c.name == n));
                self.tabs[self.cur].edit("場面を足す", None, |d| recast(d, id, |_, c| c.push(Cue { name, take: REST.into(), feel: String::new(), stay: true })));
                (s.cue, s.call, s.playing) = (cues.len(), true, true);
            }
        });
        if back {
            self.tabs[self.cur].edit("場面の表を戻す", None, |d| with_motion(d, id, |m| m.cues = None));
            (s.cue, s.call) = (0, true);
        }
    }

    fn cue_edit(&mut self, ui: &mut Ui, s: &mut Stage, i: usize, c: &Cue, takes: &[String], feels: &[Feel]) {
        let id = s.screen;
        let mut new = c.clone();
        let mut gone = false;
        egui::Frame::new().fill(pal(ui).head).corner_radius(4).inner_margin(9).show(ui, |ui| {
            ui.push_id(("cue", i), |ui| {
                if c.name == REST {
                    note(ui, "何もない時の場面です。1回だけの場面が終わると、ここに戻ります。");
                } else {
                    ui.horizontal(|ui| {
                        ui.add_sized(vec2(76.0, 24.0), egui::Label::new(RichText::new("名前").color(pal(ui).sub)).halign(egui::Align::Min));
                        let w = ui.available_width() - 8.0;
                        if let Some(n) = text_field(ui, ("cue name", i), &c.name, w, "場面の名前").filter(|n| !n.trim().is_empty()) {
                            new.name = n.trim().into();
                        }
                    });
                }
                if let Some(n) = choose(ui, "動き", &c.take, takes) {
                    new.take.clone_from(&takes[n]);
                }
                let mut names = vec!["変えない".to_owned()];
                names.extend(feels.iter().map(|f| f.name.clone()));
                if let Some(n) = choose(ui, "表情", if c.feel.is_empty() { &names[0] } else { &c.feel }, &names) {
                    new.feel = if n == 0 { String::new() } else { names[n].clone() };
                }
                if c.name != REST {
                    if check(ui, "次の場面を呼ぶまで続ける", c.stay) {
                        new.stay = !c.stay;
                    }
                    gone = wide(ui, "この場面を消す").clicked();
                }
            });
        });
        if gone {
            self.tabs[self.cur].edit("場面を消す", None, |d| recast(d, id, |_, c| drop(c.remove(i))));
            (s.cue, s.call) = (0, true);
        } else if new != *c {
            self.tabs[self.cur].edit("場面を変える", None, |d| {
                recast(d, id, |_, list| {
                    new.name = free_name(&new.name, |n| list.iter().enumerate().any(|(k, c)| k != i && c.name == n));
                    list[i] = new;
                })
            });
            (s.call, s.playing) = (true, true);
        }
    }

    fn feel_list(&mut self, ui: &mut Ui, s: &mut Stage) {
        let id = s.screen;
        let doc = &self.tabs[self.cur].doc;
        let (feels, faces) = (doc.feels(id), doc.switches(id).into_iter().filter(|s| s.face).collect::<Vec<_>>());
        let own = doc.screen(id).is_some_and(|s| s.motion.as_ref().is_some_and(|m| m.feels.is_some()));
        let near = almost(doc, id);
        let back = section(ui, "表情", own.then_some("自動で作り直す"), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (f, name) in near {
                note(ui, &format!("フォルダ「{}」に、切り替えられそうな絵があります。", plain_name(&name)));
                if wide(ui, &format!("「{}」を切り替える差分にする", plain_name(&name))).clicked() {
                    self.tabs[self.cur].edit("差分にする", None, |d| crate::variants::set_one(d, f, true));
                }
            }
            if faces.is_empty() {
                note(ui, "表情の絵がまだないので、眉と目と口の動きで作っています。sai2で表情ごとの絵を描くと、ここで選べるようになります。");
                if quiet(ui, "描き方を見る").clicked() {
                    self.open_paper(s);
                }
            }
            for (i, f) in feels.iter().enumerate() {
                let on = s.feel == Some(i);
                if row(ui, on, "play", &f.name, "", format!("表情 {}", f.name)) {
                    s.feel = if on { None } else { Some(i) };
                    s.playing = true;
                }
                if s.feel == Some(i) {
                    self.feel_edit(ui, s, i, f, &faces);
                }
            }
            if wide(ui, "表情を足す").clicked() {
                let name = free_name("新しい表情", |n| feels.iter().any(|f| f.name == n));
                self.tabs[self.cur].edit("表情を足す", None, |d| recast(d, id, |f, _| f.push(Feel { name, ..Default::default() })));
                (s.feel, s.playing) = (Some(feels.len()), true);
            }
        });
        if back {
            self.tabs[self.cur].edit("表情を作り直す", None, |d| with_motion(d, id, |m| m.feels = None));
            s.feel = None;
        }
    }

    fn feel_edit(&mut self, ui: &mut Ui, s: &mut Stage, i: usize, f: &Feel, faces: &[Switch]) {
        let id = s.screen;
        let mut new = f.clone();
        let (mut gone, mut slide) = (false, None);
        egui::Frame::new().fill(pal(ui).head).corner_radius(4).inner_margin(9).show(ui, |ui| {
            ui.push_id(("feel", i), |ui| {
                let w = ui.available_width() - 8.0;
                if let Some(n) = text_field(ui, ("feel name", i), &f.name, w, "表情の名前").filter(|n| !n.trim().is_empty()) {
                    new.name = n.trim().into();
                }
                for sw in faces {
                    let now = f.pick.iter().find(|p| p.0 == sw.id).and_then(|p| sw.options.iter().find(|o| Some(o.0) == p.1));
                    let mut names = vec!["変えない".to_owned()];
                    names.extend(sw.options.iter().map(|o| o.1.clone()));
                    if let Some(n) = choose(ui, &sw.name, now.map_or(&names[0], |o| &o.1), &names) {
                        new.pick.retain(|p| p.0 != sw.id);
                        if n > 0 {
                            new.pick.push((sw.id, Some(sw.options[n - 1].0)));
                        }
                    }
                }
                let bars: [(&str, f64, &mut f64); 3] = [("眉を上げる", -100.0, &mut new.brow), ("目を細める", 0.0, &mut new.squint), ("口を開く", 0.0, &mut new.mouth)];
                for (name, lo, v) in bars {
                    if let Some(n) = Bar::new(name, lo..=100.0, "%").step(5.0).show(ui, *v * 100.0) {
                        *v = n / 100.0;
                        slide = Some(format!("feel{i}{name}"));
                    }
                }
                gone = wide(ui, "この表情を消す").clicked();
            });
        });
        if gone {
            self.tabs[self.cur].edit("表情を消す", None, |d| {
                recast(d, id, |list, c| {
                    let old = list.remove(i).name;
                    c.iter_mut().filter(|c| c.feel == old).for_each(|c| c.feel.clear());
                })
            });
            s.feel = None;
        } else if new != *f {
            self.tabs[self.cur].edit("表情を変える", slide.as_deref(), |d| {
                recast(d, id, |list, c| {
                    new.name = free_name(&new.name, |n| list.iter().enumerate().any(|(k, f)| k != i && f.name == n));
                    c.iter_mut().filter(|c| c.feel == f.name).for_each(|c| c.feel.clone_from(&new.name));
                    list[i] = new;
                })
            });
            s.playing = true;
        }
    }

    /// ゲームの中での様子を試すつまみ。作品には残らない。
    fn try_out(&mut self, ui: &mut Ui, s: &mut Stage) {
        let other: Vec<Switch> = self.tabs[self.cur].doc.switches(s.screen).into_iter().filter(|s| !s.face).collect();
        section(ui, "ゲームの中での様子を試す", None, |ui| {
            if let Some(v) = Bar::new("形勢（苦しい〜良い）", -100.0..=100.0, "").step(5.0).show(ui, s.mood * 100.0) {
                s.mood = v / 100.0;
            }
            if check(ui, "せりふを話す", s.talk) {
                s.talk = !s.talk;
            }
            for sw in &other {
                let now = s.wear.iter().find(|w| w.0 == sw.id).map_or(sw.now, |w| w.1);
                let names: Vec<String> = sw.options.iter().map(|o| o.1.clone()).collect();
                let name = sw.options.iter().find(|o| Some(o.0) == now).map_or("なし", |o| &o.1);
                if let Some(n) = choose(ui, &sw.name, name, &names) {
                    s.wear.retain(|w| w.0 != sw.id);
                    s.wear.push((sw.id, Some(sw.options[n].0)));
                    s.playing = true;
                }
            }
            note(ui, "試すだけなので、作品には残りません。ゲームからは、同じことをmoodとtalkとwearで伝えます。");
        });
    }
}

/// 下の帯に出す、今の場面の名前。
pub(crate) fn now_playing(ui: &mut Ui, s: &Stage) {
    let Some(a) = &s.actor else { return };
    let name = a.now().and_then(|i| a.script.cues.get(i)).map_or("", |c| &c.name);
    let take = a.script.takes.get(a.take()).map_or("", |t| &t.name);
    ui.label(RichText::new(format!("動き：{take}")).color(pal(ui).sub));
    ui.label(RichText::new(format!("場面：{name}")).font(bold(12.5)));
}
