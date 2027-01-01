//! ゲームの素材をまとめて書き出す窓。

use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, ColorImage, Rect, RichText, ScrollArea, Sense, TextureOptions, Ui, pos2, vec2};
use gd_core::*;

use crate::{
    App, Ask,
    dialogs::{ExportState, Pic},
    jobs::Msg,
    state::Settings,
    theme::{bold, checker, font, pal},
    widgets::*,
};

impl Settings {
    pub fn remember_game_dir(&mut self, work: &Path, dir: PathBuf) {
        self.game_dirs.retain(|(p, _)| p != work);
        self.game_dirs.insert(0, (work.to_owned(), dir));
        self.game_dirs.truncate(30);
    }
}

const WARN: Color32 = Color32::from_rgb(230, 150, 60);

impl App {
    /// 素材の書き出し先。決めていなければ、作品の隣に専用のフォルダを作る。
    pub fn game_dir(&self) -> PathBuf {
        let Some(t) = self.tab() else { return PathBuf::new() };
        let saved = || t.path.as_ref().and_then(|p| self.set.game_dirs.iter().find(|(q, _)| q == p)).map(|(_, d)| d.clone());
        if let Some(d) = t.game_dir.clone().or_else(saved) {
            return d;
        }
        let near = t.path.clone().or_else(|| gd_io::sources(&t.doc).into_iter().next()).and_then(|p| p.parent().map(Path::to_owned));
        self.work_outputs().or(near).or_else(crate::dialogs::pictures_dir).unwrap_or_default().join(gd_export::safe_name(&format!("{}_素材", t.name), "素材"))
    }
    pub fn set_game_dir(&mut self, dir: PathBuf) {
        let Some(t) = self.tabs.get_mut(self.cur) else { return };
        t.game_dir = Some(dir.clone());
        if let Some(p) = &t.path {
            self.set.remember_game_dir(p, dir);
        }
    }

    pub fn game_items(&self, off: &[Id]) -> Vec<gd_export::Item> {
        let Some(t) = self.tab() else { return vec![] };
        let mut v = gd_export::items(&t.doc, &self.game_dir(), &self.set.game, &gd_io::sources(&t.doc));
        v.retain(|i| !off.contains(&i.id));
        v
    }

    /// 書き出す窓で選んでいない素材。部品1つだけの時は、ほかの部品の分も入る。
    fn left_out(&self, e: &ExportState) -> Vec<Id> {
        let others = self.game_items(&[]).into_iter().filter(|i| e.only.is_some_and(|s| i.screen != s)).map(|i| i.id);
        e.off.iter().copied().chain(others).collect()
    }

    pub fn export_game(&mut self, off: &[Id]) {
        let (items, dir, opt, fonts) = (self.game_items(off), self.game_dir(), self.set.game.clone(), self.fonts.clone());
        let Some(t) = self.tab() else { return };
        let (doc, name) = (t.doc.clone(), t.name.clone());
        self.say("書き出しています…".into());
        self.jobs.spawn(move || {
            let done = gd_export::write(&doc, &name, &items, &dir, &opt, &fonts);
            let empty = done.as_ref().map(|d| d.empty.clone()).unwrap_or_default();
            let notes = done.as_ref().map(|d| d.notes.clone()).unwrap_or_default();
            Msg::Exported { dir, result: done.map(|d| d.images), empty, notes }
        });
    }

    /// 上の切り替え。まるごとと素材のどちらを書き出すか。
    pub fn export_kind(ui: &mut Ui, e: &mut ExportState, variants: bool) {
        let list = [("画面をまるごと", ""), ("ゲームの素材", ""), ("差分の組み合わせ", "")];
        let list = &list[..if variants || e.vary { 3 } else { 2 }];
        if let Some(n) = seg(ui, list, if e.vary { 2 } else { e.game as usize }, None) {
            (e.game, e.vary) = (n == 1, n == 2);
        }
        ui.add_space(8.0);
    }

    pub fn game_dialog(&mut self, ctx: &egui::Context, e: &mut ExportState) -> bool {
        let mut go = false;
        let close = dialog(ctx, "書き出し", vec2(900.0, 640.0), |ui| {
            egui::Frame::new().inner_margin(16).show(ui, |ui| {
                App::export_kind(ui, e, self.has_variants());
                let mut all = self.game_items(&[]);
                all.retain(|i| e.only.is_none_or(|s| i.screen == s));
                if all.is_empty() {
                    ui.add_space(20.0);
                    ui.label(RichText::new("素材がまだありません").font(bold(15.0)));
                    note(ui, "ボタンや枠を選んで、右の「書き出し」にある「ゲームの素材にする」に印を付けると、ここに並びます。");
                    let mut parts = vec![];
                    let t = &self.tabs[self.cur];
                    t.doc.screens.iter().for_each(|s| s.layers.iter().for_each(|l| l.visit(&mut |l| parts.extend(l.part().map(|_| l.id)))));
                    if !parts.is_empty() && primary(ui, &format!("部品{}個を、すべて素材にする", parts.len())).clicked() {
                        self.tabs[self.cur].edit("素材にする", None, |d| {
                            for i in parts {
                                let name = d.layer(i).cloned().map(|l| d.suggest_export_name(&l)).unwrap_or_default();
                                d.set_export_name(i, &name);
                            }
                        });
                    }
                    ui.add_space(20.0);
                    return;
                }
                let h = (ctx.content_rect().height() - 190.0).clamp(240.0, 500.0);
                let wide = (ui.available_width() - 250.0).min(590.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(wide);
                        ScrollArea::vertical().max_height(h).auto_shrink([false, true]).show(ui, |ui| self.game_list(ui, e, &all));
                        ui.add_space(4.0);
                        note(ui, "大きさは、縁取りや影のはみ出しも含みます。素材の中に別の素材がある時は、それを抜いた絵になります。");
                    });
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ScrollArea::vertical().id_salt("game options").max_height(h - 36.0).auto_shrink([false, true]).show(ui, |ui| self.game_options(ui, e));
                        ui.add_space(4.0);
                        go = self.game_go(ui, e);
                    });
                });
            });
        });
        if go {
            self.export_game(&self.left_out(e));
        }
        !(go || close)
    }

    fn game_list(&mut self, ui: &mut Ui, e: &mut ExportState, all: &[gd_export::Item]) {
        let c = pal(ui);
        let cols = [30.0, 122.0, 372.0, 462.0, 512.0];
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
        for (x, s) in cols[1..].iter().zip(["ファイル名", "大きさ", "状態", "伸縮"]) {
            ui.painter().text(head.left_center() + vec2(*x, 0.0), egui::Align2::LEFT_CENTER, s, font(12.0), c.sub);
        }
        // 見本は、1回の描画に1つずつ作る。窓がすぐに開くように
        let mut budget = 1;
        for it in all {
            let id = it.id;
            let t = &self.tabs[self.cur];
            // くり返す模様は、画面がそのまま1つの素材になる
            let l = t.doc.layer(id).cloned();
            let Some(title) = l.as_ref().map(|l| t.doc.layer_name(l)).or(t.doc.screen(id).map(|_| "くり返す模様の1ます".into())) else { continue };
            if let std::collections::hash_map::Entry::Vacant(e) = e.pics.entry(id) {
                if budget > 0 {
                    budget -= 1;
                    let pic = gd_export::render(&t.doc, id, &it.states, &self.fonts).map(|(p, n)| {
                        let r = gd_render::Raster::new(p.width, p.height, p.pixels);
                        let k = ui.ctx().pixels_per_point();
                        let (w, h) = ((78.0 * k) as u32, (46.0 * k) as u32);
                        let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &r.thumbnail(w, h));
                        Pic { tex: ui.ctx().load_texture("material", img, TextureOptions::LINEAR), size: [p.width, p.height], nine: n.is_some() }
                    });
                    e.insert(pic);
                }
                ui.ctx().request_repaint();
            }
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
            ui.painter().hline(r.x_range(), r.top(), egui::Stroke::new(1.0, c.line));
            let mut on = !e.off.contains(&id);
            // 行の中に置く物で、次の行の位置が変わらないようにする
            let mut row = ui.new_child(egui::UiBuilder::new().id_salt(("row", id)).max_rect(r));
            let b = row.put(Rect::from_center_size(pos2(r.left() + 13.0, r.center().y), vec2(24.0, 24.0)), egui::Checkbox::without_text(&mut on));
            b.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, format!("素材 {}", it.name)));
            if b.changed() {
                if on { e.off.retain(|i| *i != id) } else { e.off.push(id) }
            }
            let ink = if on { c.ink } else { c.sub };
            let pic = Rect::from_min_size(pos2(r.left() + cols[0], r.top() + 5.0), vec2(78.0, 46.0));
            checker(ui.painter(), pic, 7.0);
            let at = |n: usize, dy: f32| pos2(r.left() + cols[n], r.center().y + dy);
            let put = |n: usize, s: String, color| {
                ui.painter().text(at(n, 0.0), egui::Align2::LEFT_CENTER, s, font(13.0), color);
            };
            match e.pics.get(&id) {
                Some(Some(p)) => {
                    ui.painter().image(p.tex.id(), pic, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    put(2, format!("{}×{}", p.size[0], p.size[1]), ink);
                    put(4, if p.nine { "○".into() } else { "–".into() }, ink);
                }
                Some(None) => put(2, "中身が空".into(), WARN),
                None => put(2, "…".into(), c.sub),
            }
            put(3, if it.states.len() > 1 { format!("{}つ", it.states.len()) } else { "–".into() }, ink);
            let name = Rect::from_min_size(at(1, -23.0), vec2(230.0, 25.0));
            let mut new = None;
            row.scope_builder(egui::UiBuilder::new().max_rect(name), |ui| new = text_field(ui, ("material", id), &it.name, 230.0, ""));
            if let Some(v) = new.filter(|v| !v.trim().is_empty()) {
                let v = gd_export::safe_name(&v, &it.name);
                self.tabs[self.cur].edit("素材のファイル名", None, |d| match d.screen_mut(id) {
                    Some(s) => s.name = v,
                    None => drop(d.set_export_name(id, &v)),
                });
            }
            let mut sub = title;
            if l.as_ref().and_then(Layer::part).is_some_and(|p| p.no_text) {
                sub += "　文字なし";
            }
            if l.is_some() && self.tabs[self.cur].is_hidden(id) {
                sub += "　隠してある物";
            }
            if let Some(l) = l.filter(|l| !matches!(l.blend, BlendMode::Normal | BlendMode::PassThrough)) {
                sub = format!("合成モード「{}」は画像に入りません", l.blend.name());
            }
            let q = ui.painter().with_clip_rect(Rect::from_min_size(at(1, 4.0), vec2(240.0, 20.0)).intersect(ui.clip_rect()));
            q.text(at(1, 5.0) + vec2(2.0, 0.0), egui::Align2::LEFT_TOP, sub, font(12.0), c.sub);
        }
    }

    fn game_options(&mut self, ui: &mut Ui, e: &mut ExportState) {
        ui.label(RichText::new("倍率").font(bold(13.0)));
        let g = &mut self.set.game;
        for (k, name) in [(1, "1倍"), (2, "2倍（@2x）"), (3, "3倍（@3x）")] {
            let on = g.scales.contains(&k);
            // 1つも選んでいない状態にはしない
            if check(ui, name, on) && !(on && g.scales.len() == 1) {
                if on {
                    g.scales.retain(|s| *s != k)
                } else {
                    g.scales.push(k)
                }
                g.scales.sort_unstable();
            }
        }
        note(ui, "2倍と3倍は、文字と図形を大きく描き直します。");
        ui.add_space(6.0);
        ui.label(RichText::new("まとめ方").font(bold(13.0)));
        if check(ui, "ボタンの状態ごとに分ける", g.states) {
            g.states = !g.states;
            // 押した時に沈む分だけ、大きさが変わる
            e.pics.clear();
        }
        if check(ui, "1枚の画像に詰める（アトラス）", g.atlas) {
            g.atlas = !g.atlas;
            // 詰めた画像は、位置が書いてないと使えない
            g.json |= g.atlas;
        }
        if check(ui, "SVGも付ける", g.svg) {
            g.svg = !g.svg;
        }
        ui.add_enabled_ui(!g.atlas, |ui| {
            if check(ui, "CSSを付ける（Webゲーム用）", g.css && !g.atlas) {
                g.css = !g.css;
            }
            if check(ui, "layout.jsonを付ける", g.json) {
                g.json = !g.json;
            }
        });
        if g.css {
            note(
                ui,
                if g.atlas {
                    "1枚に詰めた画像には、CSSは付きません。"
                } else {
                    "ui.cssをページで読み込むと、<button class=\"btn\">の形で使えます。重ねた時や押した時の見た目も入ります。使い方は、一緒に出る見本のページで見られます。"
                },
            );
        }
        note(ui, "SVGは、拡大してもぼやけない形式です。layout.jsonは、素材の位置・大きさ・伸ばせる範囲を、ゲームで読めるように書いたファイルです。");
        ui.add_space(6.0);
        ui.label(RichText::new("保存先").font(bold(13.0)));
        let dir = self.game_dir();
        ui.horizontal(|ui| {
            if button(ui, "変更…").clicked() {
                self.ask = Some(Ask::GameDir);
            }
            elided(ui, dir.display().to_string());
        });
    }

    /// 書き出すボタン。押したら`true`。
    fn game_go(&mut self, ui: &mut Ui, e: &ExportState) -> bool {
        let dir = self.game_dir();
        let list = self.game_items(&self.left_out(e));
        let files = gd_export::files(&list, &self.tabs[self.cur].name, &self.set.game);
        let n = files.iter().filter(|f| f.ends_with(".png") || f.ends_with(".svg")).count();
        let over = files.iter().any(|f| dir.join(f).exists());
        if over {
            ui.label(RichText::new("前に書き出したファイルを上書きします").small().color(WARN));
        }
        let mut go = false;
        ui.add_enabled_ui(n > 0, |ui| {
            let text = if self.set.game.atlas && !self.set.game.svg { "1枚にまとめて書き出す".to_owned() } else { format!("{n}枚を書き出す") };
            go = primary(ui, &text).clicked();
        });
        go
    }
}
