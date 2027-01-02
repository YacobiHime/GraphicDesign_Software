//! 差分。表情や衣装の切り替えと、組み合わせをまとめて書き出す窓。

use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, Pos2, Rect, RichText, ScrollArea, Sense, Stroke as Pen, StrokeKind, Ui, pos2, vec2};
use gd_core::*;
use gd_export::VARIANT_MAX;

use crate::{
    App, Ask,
    commands::Cmd,
    dialogs::ExportState,
    jobs::Msg,
    theme::{bold, checker, font, icon, pal},
    widgets::*,
};

const WARN: Color32 = Color32::from_rgb(230, 150, 60);

impl App {
    pub fn has_variants(&self) -> bool {
        self.tab().is_some_and(|t| !t.doc.variants(t.screen).is_empty())
    }
    /// 切り替えの見本を並べる。押すと、それだけを見せる。
    fn option_grid(&mut self, ui: &mut Ui, v: &Variant) {
        let p = pal(ui);
        let cols = 4;
        let gap = 6.0;
        let w = ((ui.available_width() - gap * (cols - 1) as f32) / cols as f32).floor();
        let cells: Vec<Option<&(Id, String)>> = v.options.iter().map(Some).chain([None]).collect();
        let mut pick = None;
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for row in cells.chunks(cols) {
            ui.horizontal(|ui| {
                for c in row {
                    let id = c.map(|c| c.0);
                    let name = c.map_or("なし", |c| &c.1);
                    let (all, res) = ui.allocate_exact_size(vec2(w, 64.0), Sense::click());
                    let on = v.now == id;
                    res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, format!("{} {name}", v.name)));
                    if !ui.is_rect_visible(all) {
                        continue;
                    }
                    let r = all.with_max_y(all.top() + 46.0);
                    if let Some(id) = id {
                        checker(ui.painter(), r, 6.0);
                        if let Some(tex) = self.part_thumb(ui, id, r.size()) {
                            ui.painter().image(tex, r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
                        }
                    } else {
                        ui.painter().rect_filled(r, 0.0, p.field);
                        icon(ui.painter(), "eyeoff", r.center(), 18.0, p.sub);
                    }
                    let edge = if on { Pen::new(2.5, p.acc) } else { Pen::new(1.0, if res.hovered() { p.ink } else { p.line }) };
                    ui.painter().rect_stroke(r, 3.0, edge, StrokeKind::Inside);
                    let q = ui.painter().with_clip_rect(all.intersect(ui.clip_rect()));
                    let g = q.layout_no_wrap(name.to_owned(), font(11.5), if on { p.ink } else { p.sub });
                    let x = if g.size().x > w { all.left() } else { all.center().x - g.size().x / 2.0 };
                    q.galley(pos2(x, r.bottom() + 2.0), g, p.ink);
                    let cut = name.chars().count() > 5;
                    if res.clicked() {
                        pick = Some(id);
                    }
                    if cut {
                        res.on_hover_text(name);
                    }
                }
            });
        }
        if let Some(to) = pick {
            let f = v.folder;
            self.tabs[self.cur].edit("差分を切り替え", None, |d| d.show_option(f, to));
        }
    }

    /// 画面を選んでいる時の、差分の一覧。
    pub fn screen_variants(&mut self, ui: &mut Ui, run: &mut Option<Cmd>) {
        let t = &self.tabs[self.cur];
        let list = t.doc.variants(t.screen);
        if list.is_empty() {
            return;
        }
        let shown: Vec<&Variant> = list.iter().filter(|v| v.within.is_none_or(|o| list.iter().any(|p| p.now == Some(o)))).collect();
        section(ui, "差分", None, |ui| {
            for v in shown {
                ui.label(RichText::new(&v.name).font(bold(12.5)));
                self.option_grid(ui, v);
                ui.add_space(4.0);
            }
            if wide(ui, "差分をまとめて書き出す…").clicked() {
                *run = Some(Cmd::ExportVariants);
            }
        });
    }

    /// フォルダと、その中身を選んでいる時の欄。
    pub fn variant_props(&mut self, ui: &mut Ui, l: &Layer, run: &mut Option<Cmd>) {
        let t = &self.tabs[self.cur];
        if l.can_vary() && !crate::finishes::is_set(l) {
            let v = t.doc.variants(t.screen).into_iter().find(|v| v.folder == l.id);
            section(ui, "差分", None, |ui| {
                if check(ui, "中身を1つだけ見せる", l.is_variant()) {
                    *run = Some(Cmd::Variant);
                }
                match v {
                    Some(v) => {
                        self.option_grid(ui, &v);
                        note(ui, "増やすには、下の一覧でこのフォルダの中へドラッグするか、中の1枚を複製します。");
                        if wide(ui, "差分をまとめて書き出す…").clicked() {
                            *run = Some(Cmd::ExportVariants);
                        }
                    }
                    None => note(ui, "表情や衣装の切り替えに使います。"),
                }
            });
        }
        let t = &mut self.tabs[self.cur];
        let up = t.doc.place(l.id).and_then(|p| t.doc.layer(p.parent?)).filter(|p| p.is_variant() && !l.clip);
        if let Some(name) = up.map(|p| t.doc.layer_name(p)) {
            section(ui, "差分の中身", None, |ui| {
                if check(ui, "切り替えに入れず、いつも見せる", l.keep) {
                    let on = !l.keep;
                    t.edit_sel("いつも見せる", None, |l| (l.keep, l.visible) = (on, l.visible || on));
                }
                if !l.keep {
                    note(ui, &format!("「{}」の中で、どれか1つだけが見えます。左の丸を押すと切り替わります。", plain_name(&name)));
                }
            });
        }
    }

    /// 選んだフォルダを差分にする。何枚か選んでいれば、まとめて差分にする。
    pub fn make_variant(&mut self) {
        let t = &mut self.tabs[self.cur];
        let ids = t.doc.top_level(&t.sel);
        if let Some(l) = t.one().filter(|l| l.can_vary()) {
            let (id, on) = (l.id, !l.is_variant());
            t.edit(if on { "差分にする" } else { "差分をやめる" }, None, |d| set_one(d, id, on));
            let text = if on {
                "差分にしました。左の丸か、右の見本を押すと切り替わります"
            } else {
                "差分をやめました。それぞれの目のマークで、表示を変えられます"
            };
            return self.say(text.into());
        }
        if ids.len() < 2 {
            return self.say("切り替えたいレイヤーを、2つ以上選んでください".into());
        }
        let mut id = None;
        t.edit("差分にする", None, |d| {
            id = d.group(&ids);
            if let Some(i) = id {
                d.layer_mut(i).into_iter().for_each(|l| l.name = "差分".into());
                set_one(d, i, true);
            }
        });
        t.select(id.into_iter().collect());
        self.say("差分にしました。左の丸か、右の見本を押すと切り替わります".into());
    }

    /// 次か前の差分を見せる。
    pub fn step_variant(&mut self, back: bool) {
        let t = &mut self.tabs[self.cur];
        let list = t.doc.variants(t.screen);
        let near: Vec<Id> = t.sel.first().into_iter().flat_map(|&i| std::iter::once(i).chain(t.doc.ancestors(i))).collect();
        let Some(v) = near.iter().find_map(|i| list.iter().find(|v| v.folder == *i)).or(list.first()) else {
            return self.say("差分がありません。フォルダを選んで、右の「中身を1つだけ見せる」を押すと作れます".into());
        };
        let n = v.options.len();
        if n == 0 {
            return;
        }
        let at = v.options.iter().position(|o| Some(o.0) == v.now);
        let to = match (at, back) {
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
            (None, false) => 0,
            (None, true) => n - 1,
        };
        let (f, o, text) = (v.folder, v.options[to].0, format!("{}：{}", v.name, v.options[to].1));
        t.edit("差分を切り替え", Some(&format!("variant{f}")), |d| d.show_option(f, Some(o)));
        self.say(text);
    }

    // ---- まとめて書き出す

    /// 差分の書き出し先。決めていなければ、作品の隣に専用のフォルダを作る。
    pub fn variant_dir(&self) -> PathBuf {
        let Some(t) = self.tab() else { return PathBuf::new() };
        if let Some(d) = &t.variant_dir {
            return d.clone();
        }
        let near = t.path.clone().or_else(|| gd_io::sources(&t.doc).into_iter().next()).and_then(|p| p.parent().map(Path::to_owned));
        self.work_outputs().or(near).or_else(crate::dialogs::pictures_dir).unwrap_or_default().join(gd_export::safe_name(&format!("{}_差分", t.name), "差分"))
    }
    /// 画面が何枚もある時は、画面の名前も付ける。
    fn variant_base(&self) -> String {
        self.tab().map_or(String::new(), |t| match t.doc.screen(t.screen) {
            Some(s) if t.doc.screens.len() > 1 => format!("{}_{}", t.name, s.name),
            _ => t.name.clone(),
        })
    }
    pub fn export_variants(&mut self, mix: &Mix) {
        let (dir, base, opt, fonts) = (self.variant_dir(), self.variant_base(), self.set.variants.clone(), self.fonts.clone());
        let Some(t) = self.tab() else { return };
        let (doc, screen) = (t.doc.clone(), t.screen);
        let picks = doc.mixes(screen, mix, VARIANT_MAX);
        self.say(format!("{}枚を書き出しています…", picks.len()));
        self.jobs.spawn(move || {
            let result = gd_export::write_variants(&doc, screen, &base, &picks, &dir, &opt, &fonts);
            Msg::Exported { dir, result, empty: vec![], notes: vec![] }
        });
    }

    pub fn variant_dialog(&mut self, ctx: &egui::Context, e: &mut ExportState) -> bool {
        let mut go = false;
        let close = dialog(ctx, "書き出し", vec2(620.0, 640.0), |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 18, right: 18, top: 12, bottom: 16 }).show(ui, |ui| {
                App::export_kind(ui, e, true);
                let t = &self.tabs[self.cur];
                let list = t.doc.variants(t.screen);
                let clear = t.doc.screen(t.screen).is_some_and(|s| s.background.is_none());
                if list.is_empty() {
                    note(ui, "この画面には、差分がありません。画面を選び直すか、フォルダの「中身を1つだけ見せる」を付けてください。");
                    return;
                }
                note(ui, "チェックを付けた物の、全部の組み合わせを書き出します。全部外した差分は、今の見え方のままです。");
                ScrollArea::vertical().max_height(250.0).auto_shrink([false, true]).show(ui, |ui| {
                    for v in &list {
                        let title = match v.within.and_then(|o| list.iter().flat_map(|p| &p.options).find(|p| p.0 == o)) {
                            Some((_, o)) => format!("{}（「{o}」の時だけ）", v.name),
                            None => v.name.clone(),
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(title).font(bold(13.0)));
                            if quiet(ui, "全部").clicked() {
                                e.mix.off.retain(|i| v.options.iter().all(|o| o.0 != *i));
                            }
                            if quiet(ui, "外す").clicked() {
                                e.mix.off.extend(v.options.iter().map(|o| o.0));
                                e.mix.none.remove(&v.folder);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            for (id, name) in &v.options {
                                if check(ui, name, !e.mix.off.contains(id)) && !e.mix.off.remove(id) {
                                    e.mix.off.insert(*id);
                                }
                            }
                            if check(ui, "なし", e.mix.none.contains(&v.folder)) && !e.mix.none.remove(&v.folder) {
                                e.mix.none.insert(v.folder);
                            }
                        });
                        ui.add_space(4.0);
                    }
                });
                ui.separator();
                let x = &mut self.set.variants;
                ui.horizontal(|ui| {
                    ui.label("大きさ");
                    let sizes = [100, 50, 25];
                    let now = sizes.iter().position(|s| *s == x.percent).unwrap_or(9);
                    if let Some(n) = seg(ui, &[("元のまま", ""), ("半分", ""), ("4分の1", "")], now, None) {
                        x.percent = sizes[n];
                    }
                });
                if clear && check(ui, "まわりの透明な余白を切り取る", x.trim) {
                    x.trim = !x.trim;
                }
                if check(ui, "組み合わせの一覧（JSON）を付ける", x.json) {
                    x.json = !x.json;
                }
                note(ui, "どの絵も同じ大きさ・同じ位置なので、ゲームでは差し替えるだけで表情や衣装が変わります。");
                let dir = self.variant_dir();
                ui.horizontal(|ui| {
                    ui.label("保存先");
                    if button(ui, "変更…").clicked() {
                        self.ask = Some(Ask::VariantDir);
                    }
                    elided(ui, dir.display().to_string());
                });
                ui.add_space(6.0);
                let t = &self.tabs[self.cur];
                let n = t.doc.count_mix(t.screen, &e.mix);
                let many = n > VARIANT_MAX;
                let picks = if many { vec![] } else { t.doc.mixes(t.screen, &e.mix, VARIANT_MAX) };
                let files = gd_export::variant_files(&t.doc, &self.variant_base(), &picks);
                if many {
                    ui.label(RichText::new(format!("{n}枚になります。一度に書き出せるのは{VARIANT_MAX}枚までなので、使わない物を外してください")).small().color(WARN));
                } else if let [first, .., last] = &files[..] {
                    elided(ui, RichText::new(format!("{first}　〜　{last}")).small().color(pal(ui).sub));
                }
                let over = files.iter().take(200).any(|f| dir.join(f).exists());
                if over {
                    ui.label(RichText::new("前に書き出したファイルを上書きします").small().color(WARN));
                }
                ui.add_enabled_ui(!many && n > 0, |ui| go = primary(ui, &format!("{}{n}枚を書き出す", if over { "上書きして" } else { "" })).clicked());
            });
        });
        if go {
            let m = e.mix.clone();
            self.export_variants(&m);
        }
        !(go || close)
    }
}

/// フォルダを差分にする・やめる。
pub(crate) fn set_one(d: &mut Document, id: Id, on: bool) {
    let Some(l) = d.layer_mut(id) else { return };
    if let Content::Folder(f) = &mut l.content {
        f.one = on;
        // 仕上げは切り替える物ではないので、いつも見せる
        f.children.iter_mut().filter(|c| on && c.finish().is_some()).for_each(|c| c.keep = true);
    }
}
