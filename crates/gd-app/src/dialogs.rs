//! ホームと、上に重ねて出す窓。

use std::{collections::HashMap, path::PathBuf};

use eframe::egui::{self, Align2, Color32, ColorImage, Key, Rect, RichText, ScrollArea, Sense, Stroke as Pen, StrokeKind, TextureOptions, Ui, pos2, vec2};
use gd_core::*;
use gd_export::Format;

use crate::{
    App, Ask, Preview,
    commands::{self, COMMANDS, Cmd},
    jobs::{How, Output, file_name},
    theme::{bold, checker, font, icon, pal},
    widgets::*,
};

pub enum Dialog {
    New(NewDoc),
    Export(ExportState),
    Find {
        query: String,
        at: usize,
    },
    Keys,
    Settings,
    Inspect(Inspect),
    Message {
        title: String,
        text: String,
    },
    /// 保存していない作品を閉じる
    CloseTab(u64),
    Quit,
}

pub struct Preset {
    cat: &'static str,
    name: &'static str,
    w: u32,
    h: u32,
    note: &'static str,
    clear: bool,
}
const fn p(cat: &'static str, name: &'static str, w: u32, h: u32, note: &'static str, clear: bool) -> Preset {
    Preset { cat, name, w, h, note, clear }
}
const CATS: [&str; 3] = ["ゲームUI", "イラスト", "アイコン"];
#[rustfmt::skip]
pub const PRESETS: &[Preset] = &[
    p("ゲームUI", "ゲーム画面（フルHD）", 1920, 1080, "PC・家庭用ゲーム機向け", false),
    p("ゲームUI", "ゲーム画面（HD）", 1280, 720, "軽めのPCゲーム向け", false),
    p("ゲームUI", "スマホ縦画面", 1080, 1920, "縦持ちのゲーム向け", false),
    p("ゲームUI", "UI素材シート", 1024, 1024, "ボタンや枠だけを作る", true),
    p("イラスト", "SNS投稿 横長", 1600, 900, "16:9", false),
    p("イラスト", "正方形", 2048, 2048, "SNSの投稿やジャケット", false),
    p("イラスト", "サムネイル", 1280, 720, "動画の表紙", false),
    p("アイコン", "アプリアイコン", 1024, 1024, "小さくしても見える形に", true),
    p("アイコン", "アイテムアイコン", 256, 256, "背景は透明", true),
];

pub struct NewDoc {
    i: usize,
    name: String,
    w: u32,
    h: u32,
    clear: bool,
}
impl Default for NewDoc {
    fn default() -> Self {
        NewDoc::of(0)
    }
}
impl NewDoc {
    pub fn of(i: usize) -> Self {
        let q = &PRESETS[i];
        NewDoc { i, name: String::new(), w: q.w, h: q.h, clear: q.clear }
    }
    pub fn category(cat: &str) -> Self {
        NewDoc::of(PRESETS.iter().position(|p| p.cat == cat).unwrap_or(0))
    }
}

#[derive(Default)]
pub struct ExportState {
    /// 書き出さない画面
    pub skip: Vec<Id>,
    pub custom: bool,
    /// ゲームの素材を書き出すか、画面をまるごと書き出すか
    pub game: bool,
    /// 書き出さない素材
    pub off: Vec<Id>,
    /// 素材の見本。中身が空ならNone
    pub pics: HashMap<Id, Option<Pic>>,
}
pub struct Pic {
    pub tex: egui::TextureHandle,
    pub size: [u32; 2],
    pub nine: bool,
}
impl ExportState {
    /// 素材の印が付いた物があれば、素材の方を開く。
    pub fn new(a: &App) -> Self {
        ExportState { game: a.tab().is_some_and(|t| !t.doc.marked().is_empty()), ..Default::default() }
    }
    pub fn game() -> Self {
        ExportState { game: true, ..Default::default() }
    }
}

#[derive(Default)]
pub struct Inspect {
    pub force: Option<f32>,
    /// WinTabで届いた回数
    pub packets: usize,
    pub max: f32,
    pub steps: std::collections::BTreeSet<u32>,
    pub touches: usize,
    pub trail: Vec<(egui::Pos2, f32)>,
    pub busy: bool,
    pub lines: Vec<String>,
}

/// 大きな押しボタン。
fn card(ui: &mut Ui, size: egui::Vec2, on: bool, name: &str, draw: impl FnOnce(&mut Ui, Rect)) -> egui::Response {
    let q = pal(ui);
    let (r, res) = ui.allocate_exact_size(size, Sense::click());
    ui.painter().rect(r, 7.0, if on { q.accbg } else { q.field }, Pen::new(1.0, if on || res.hovered() { q.acc } else { q.soft }), StrokeKind::Inside);
    res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    draw(ui, r);
    res
}
fn text_in(ui: &Ui, r: Rect, s: &str, f: egui::FontId, c: Color32) -> f32 {
    let mut job = egui::text::LayoutJob::simple(s.into(), f.clone(), c, r.width());
    job.sections.iter_mut().for_each(|x| x.format.line_height = Some((f.size * 1.42).round()));
    let g = ui.painter().layout_job(job);
    let h = g.size().y;
    ui.painter().with_clip_rect(r.intersect(ui.clip_rect())).galley(r.min, g, c);
    h
}

impl App {
    pub fn home_page(&mut self, ui: &mut Ui) {
        let mut run = None;
        let mut open: Option<PathBuf> = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let side = ((ui.available_width() - 980.0) / 2.0).max(28.0);
            egui::Frame::new().inner_margin(egui::Margin { left: side as i8, right: side as i8, top: 26, bottom: 26 }).show(ui, |ui| {
                // 左右の余白は大きくなりうるので、i8に収まらない分は字下げで足す
                let extra = (side - 127.0).max(0.0);
                ui.horizontal(|ui| {
                    ui.add_space(extra);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - extra).min(980.0));
                        self.home_body(ui, &mut run, &mut open);
                    });
                });
            });
        });
        if let Some(p) = open {
            self.read_files(vec![p], How::Open);
        }
        run.into_iter().for_each(|c| self.run(c, ui.ctx()));
    }

    fn home_body(&mut self, ui: &mut Ui, run: &mut Option<Cmd>, open: &mut Option<PathBuf>) {
        let q = pal(ui);
        if !self.lost.is_empty() {
            egui::Frame::new().fill(q.head).corner_radius(8).inner_margin(14).stroke(Pen::new(1.0, q.acc)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("保存していない作品が残っています").font(bold(14.0)));
                note(ui, "前回、保存する前に終わった作品です。自動の控えから開けます。");
                let mut pick = None;
                for l in &self.lost {
                    ui.horizontal(|ui| {
                        if button(ui, "開く").clicked() {
                            pick = Some(l.clone());
                        }
                        ui.label(&l.name);
                    });
                }
                if let Some(l) = pick {
                    self.read_files(vec![l.file], How::Restore(l.name));
                }
                if quiet(ui, "控えをすべて消す").clicked() {
                    self.forget_lost();
                }
            });
            ui.add_space(14.0);
        }
        ui.label(RichText::new("何から始めますか").font(bold(20.0)));
        ui.add_space(8.0);
        let starts = [
            ("image", "sai2の絵に文字や加工を入れる", "PSDやPNGの絵を開いて、すぐに文字を置けます", 0),
            ("board", "ゲームの画面やUIを作る", "大きさを選んで、タイトル画面やボタンを作ります", 1),
            ("star", "アイコンやロゴを作る", "背景が透明な画像を作ります", 2),
            ("check", "練習用の作品で試す", "触って覚えられる見本です。壊しても大丈夫です", 3),
        ];
        let w = (ui.available_width() - 36.0) / 4.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (i, name, text, n) in starts {
                let res = card(ui, vec2(w, 138.0), false, name, |ui, r| {
                    icon(ui.painter(), i, r.min + vec2(28.0, 30.0), 30.0, q.acc);
                    let body = Rect::from_min_max(r.min + vec2(14.0, 54.0), r.max - vec2(12.0, 8.0));
                    let h = text_in(ui, body, name, bold(14.0), q.ink);
                    text_in(ui, body.with_min_y(body.top() + h + 5.0), text, font(12.0), q.sub);
                });
                if res.clicked() {
                    match n {
                        0 => self.ask = Some(Ask::Open),
                        1 => self.dialog = Some(Dialog::New(NewDoc::category("ゲームUI"))),
                        2 => self.dialog = Some(Dialog::New(NewDoc::category("アイコン"))),
                        _ => *run = Some(Cmd::Practice),
                    }
                }
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if primary(ui, "新規作成…").clicked() {
                *run = Some(Cmd::New);
            }
            if button(ui, "開く…").clicked() {
                *run = Some(Cmd::Open);
            }
            if button(ui, "キー操作の一覧").clicked() {
                *run = Some(Cmd::Keys);
            }
            if button(ui, "動作確認…").clicked() {
                *run = Some(Cmd::Inspect);
            }
            if !self.tabs.is_empty() && button(ui, "編集中の作品に戻る").clicked() {
                self.home = false;
            }
        });
        ui.add_space(22.0);
        ui.label(RichText::new("最近の作品").font(bold(15.0)));
        ui.add_space(6.0);
        let list: Vec<PathBuf> = self.set.recent.clone();
        if list.is_empty() {
            note(ui, "まだありません。PSDやPNGの絵を、このウィンドウへドラッグしても始められます。");
        }
        let mut gone = None;
        for row in list.chunks(4) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for path in row {
                    let name = file_name(path);
                    self.preview(path);
                    let tex = self.preview_texture(ui, path);
                    let missing = matches!(self.previews.get(path), Some(Preview::Ready(None)));
                    let res = card(ui, vec2(w, 172.0), false, &name, |ui, r| {
                        let pic = Rect::from_min_max(r.min + vec2(8.0, 8.0), pos2(r.right() - 8.0, r.top() + 132.0));
                        match tex {
                            Some((id, size)) => {
                                let k = (pic.width() / size.x).min(pic.height() / size.y).min(1.0);
                                let at = Rect::from_center_size(pic.center(), size * k);
                                checker(ui.painter(), at, 8.0);
                                ui.painter().image(id, at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                            }
                            None => drop(ui.painter().text(pic.center(), Align2::CENTER_CENTER, if missing { "見つかりません" } else { "…" }, font(12.0), q.sub)),
                        }
                        text_in(ui, Rect::from_min_max(pos2(r.left() + 10.0, pic.bottom() + 9.0), r.max - vec2(8.0, 4.0)), &name, font(13.0), q.ink);
                    });
                    let res = res.on_hover_text(path.display().to_string());
                    if res.clicked() {
                        *open = Some(path.clone());
                    }
                    res.context_menu(|ui| {
                        if ui.button("一覧から外す").clicked() {
                            gone = Some(path.clone());
                            ui.close();
                        }
                    });
                }
            });
            ui.add_space(7.0);
        }
        if let Some(p) = gone {
            self.set.recent.retain(|r| *r != p);
        }
    }

    fn preview_texture(&mut self, ui: &Ui, p: &std::path::Path) -> Option<(egui::TextureId, egui::Vec2)> {
        let key = format!("recent {}", p.display());
        let Some(Preview::Ready(Some(pic))) = self.previews.get(p) else {
            self.thumbs.named.remove(&key);
            return None;
        };
        let t = self.thumbs.named.entry(key).or_insert_with(|| {
            let img = ColorImage::from_rgba_unmultiplied([pic.width as usize, pic.height as usize], &pic.pixels);
            ui.ctx().load_texture("recent", img, TextureOptions::LINEAR)
        });
        Some((t.id(), t.resolution_vec2()))
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let mut keep = true;
        match &mut d {
            Dialog::New(n) => keep = self.new_dialog(ctx, n),
            Dialog::Export(e) => keep = self.export_dialog(ctx, e),
            Dialog::Find { query, at } => keep = self.find_dialog(ctx, query, at),
            Dialog::Keys => keep = !dialog(ctx, "キー操作の一覧", vec2(720.0, 640.0), keys),
            Dialog::Settings => keep = self.settings_dialog(ctx),
            Dialog::Inspect(i) => keep = self.inspect_dialog(ctx, i),
            Dialog::Message { title, text } => {
                let mut ok = false;
                let close = dialog(ctx, title, vec2(460.0, 400.0), |ui| {
                    foot(ui, |ui| {
                        ui.label(&*text);
                        ui.add_space(8.0);
                        ok = primary(ui, "閉じる").clicked();
                    });
                });
                keep = !(close || ok);
            }
            Dialog::CloseTab(uid) => {
                let Some(i) = self.tabs.iter().position(|t| t.uid == *uid) else { return };
                let name = self.tabs[i].name.clone();
                match ask_save(ctx, &format!("「{name}」を保存しますか？"), "保存して閉じる", "保存しないで閉じる") {
                    Some(0) => {
                        self.closing = Some(*uid);
                        self.save(i, None);
                        keep = false;
                    }
                    Some(1) => {
                        self.drop_tab(i);
                        keep = false;
                    }
                    Some(_) => keep = false,
                    None => {}
                }
            }
            Dialog::Quit => {
                let names: Vec<String> = self.tabs.iter().filter(|t| self.unsaved(t)).map(|t| format!("「{}」", t.name)).collect();
                match ask_save(ctx, &format!("{}を保存しますか？", names.join("")), "保存して終わる", "保存しないで終わる") {
                    Some(0) => {
                        self.quitting = true;
                        keep = false;
                    }
                    Some(1) => {
                        self.discard = true;
                        self.quitting = true;
                        keep = false;
                    }
                    Some(_) => keep = false,
                    None => {}
                }
            }
        }
        // 中で別の窓を開いた時は、そちらを残す
        if keep && self.dialog.is_none() {
            self.dialog = Some(d);
        }
    }

    fn new_dialog(&mut self, ctx: &egui::Context, n: &mut NewDoc) -> bool {
        let mut make = false;
        let close = dialog(ctx, "何を作りますか", vec2(840.0, 560.0), |ui| {
            egui::Frame::new().inner_margin(16).show(ui, |ui| {
                let cat = CATS.iter().position(|c| *c == PRESETS[n.i].cat).unwrap_or(0);
                if let Some(c) = seg(ui, &CATS.map(|c| (c, "")), cat, None) {
                    *n = NewDoc { name: std::mem::take(&mut n.name), ..NewDoc::category(CATS[c]) };
                }
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(520.0);
                        let list: Vec<usize> = (0..PRESETS.len()).filter(|&i| PRESETS[i].cat == PRESETS[n.i].cat).collect();
                        for row in list.chunks(2) {
                            ui.horizontal(|ui| {
                                for &i in row {
                                    let q = &PRESETS[i];
                                    let on = i == n.i;
                                    let res = card(ui, vec2(254.0, 116.0), on, q.name, |ui, r| {
                                        let c = pal(ui);
                                        let ink = if on { c.accink } else { c.ink };
                                        let k = 62.0 / q.w.max(q.h) as f32;
                                        let pic = Rect::from_center_size(pos2(r.left() + 46.0, r.center().y), vec2(q.w as f32 * k, q.h as f32 * k));
                                        ui.painter().rect_filled(pic, 0.0, Color32::WHITE);
                                        if q.clear {
                                            checker(ui.painter(), pic, 6.0);
                                        }
                                        let t = Rect::from_min_max(pos2(r.left() + 88.0, r.top() + 22.0), r.max - vec2(8.0, 6.0));
                                        let h = text_in(ui, t, q.name, bold(13.0), ink);
                                        let h2 = text_in(ui, t.with_min_y(t.top() + h + 4.0), &format!("{} × {}", q.w, q.h), font(12.0), ink);
                                        text_in(ui, t.with_min_y(t.top() + h + h2 + 6.0), q.note, font(12.0), if on { ink } else { c.sub });
                                    });
                                    if res.clicked() {
                                        *n = NewDoc { name: std::mem::take(&mut n.name), ..NewDoc::of(i) };
                                    }
                                    make |= twice(&res);
                                }
                            });
                        }
                    });
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.set_width(236.0);
                        ui.label("作品の名前");
                        ui.add(egui::TextEdit::singleline(&mut n.name).align(Align2::LEFT_CENTER).hint_text("新しい作品").desired_width(f32::INFINITY));
                        ui.add_space(6.0);
                        ui.label("大きさ（px）");
                        ui.horizontal(|ui| {
                            if let Some(v) = number(ui, "幅", n.w as f64, 1.0..=16384.0) {
                                n.w = v as u32;
                            }
                        });
                        ui.horizontal(|ui| {
                            if let Some(v) = number(ui, "高さ", n.h as f64, 1.0..=16384.0) {
                                n.h = v as u32;
                            }
                        });
                        ui.add_space(6.0);
                        ui.checkbox(&mut n.clear, "背景を透明にする");
                        ui.add_space(16.0);
                        make |= primary(ui, "この大きさで作る").clicked();
                        ui.add_space(8.0);
                        note(ui, "絵の大きさに合わせたい時は、「開く」から絵を選んでください。大きさは後からでも変えられます。");
                    });
                });
            });
        });
        if make {
            let name = if n.name.trim().is_empty() { "新しい作品" } else { n.name.trim() };
            self.open_doc(name, Document::new("画面 1", n.w, n.h, (!n.clear).then_some(Color::WHITE)));
            self.say("作成しました。「文字」か「図形」を選ぶか、絵をここへドラッグしてください".into());
        }
        !(make || close)
    }

    /// 書き出す1枚ごとの、名前と大きさ。
    pub fn outputs(&self, skip: &[Id]) -> Vec<(Id, PathBuf, (u32, u32))> {
        let Some(t) = self.tab() else { return vec![] };
        let x = &self.set.export;
        let dir = x
            .dir
            .clone()
            .or_else(|| t.path.as_ref().and_then(|p| p.parent()).map(PathBuf::from))
            .or_else(|| gd_io::sources(&t.doc).first().and_then(|p| p.parent()).map(PathBuf::from))
            .or_else(pictures_dir)
            .unwrap_or_default();
        let ext = x.format.extension();
        let clean = |s: &str| gd_export::safe_name(s, "画像");
        let sources = gd_io::sources(&t.doc);
        let mut used: Vec<PathBuf> = vec![];
        // Windowsでは、大文字と小文字だけが違う名前は同じファイルになる
        let same = |a: &std::path::Path, b: &std::path::Path| a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy());
        t.doc
            .screens
            .iter()
            .filter(|s| !skip.contains(&s.id))
            .map(|s| {
                let base = if t.doc.screens.len() == 1 { clean(&t.name) } else { clean(&format!("{}_{}", t.name, s.name)) };
                let mut path = dir.join(format!("{base}.{ext}"));
                let mut n = 1;
                // 元の絵そのものを上書きしないよう、名前を変える
                while sources.iter().any(|q| same(q, &path)) || used.iter().any(|q| same(q, &path)) {
                    let more = if n == 1 { "_書き出し".to_owned() } else { format!("_書き出し{n}") };
                    path = dir.join(format!("{base}{more}.{ext}"));
                    n += 1;
                }
                used.push(path.clone());
                let k = x.long_side.filter(|_| x.format.resizes()).map_or(1.0, |v| v as f64 / s.width.max(s.height) as f64);
                let size = |v: u32| ((v as f64 * k).round() as u32).clamp(1, 16384);
                (s.id, path, (size(s.width), size(s.height)))
            })
            .collect()
    }

    pub fn export_now(&mut self, skip: &[Id]) {
        let list = self.outputs(skip);
        let format = self.set.export.format;
        let t = &mut self.tabs[self.cur];
        t.refresh();
        let at = |id: Id| t.doc.screens.iter().position(|s| s.id == id);
        let list = list.into_iter().filter_map(|(id, path, size)| Some(Output { path, screen: at(id)?, scene: t.scene(id)?.clone(), size })).collect();
        self.export(list, format);
    }

    fn export_dialog(&mut self, ctx: &egui::Context, e: &mut ExportState) -> bool {
        if self.tabs.is_empty() {
            return false;
        }
        if e.game {
            return self.game_dialog(ctx, e);
        }
        let mut go = false;
        let close = dialog(ctx, "書き出し", vec2(620.0, 600.0), |ui| {
            foot(ui, |ui| {
                App::export_kind(ui, e);
                let list = self.outputs(&[]);
                if list.len() > 1 {
                    ui.label(RichText::new("書き出す画面").font(bold(13.0)));
                }
                ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    for (id, path, (w, h)) in &list {
                        ui.horizontal(|ui| {
                            if list.len() > 1 {
                                let mut on = !e.skip.contains(id);
                                let r = ui.checkbox(&mut on, "");
                                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, file_name(path)));
                                if r.changed() {
                                    if on { e.skip.retain(|i| i != id) } else { e.skip.push(*id) }
                                }
                            }
                            ui.label(file_name(path));
                            ui.label(RichText::new(format!("{w} × {h}")).color(pal(ui).sub));
                            if path.exists() {
                                ui.label(RichText::new("同じ名前のファイルに上書き").small().color(Color32::from_rgb(230, 150, 60)));
                            }
                        });
                    }
                });
                ui.add_space(6.0);
                let x = &mut self.set.export;
                egui::Grid::new("export").num_columns(2).spacing([14.0, 9.0]).show(ui, |ui| {
                    ui.label("形式");
                    ui.vertical(|ui| {
                        if let Some(n) = seg(ui, &[("PNG", ""), ("JPEG", ""), ("PSD", ""), ("SVG", "")], x.format as usize, None) {
                            x.format = Format::ALL[n];
                        }
                        note(
                            ui,
                            match x.format {
                                Format::Png => "きれいなまま残ります。透明も使えます。ゲームの素材はこちら。",
                                Format::Jpeg => "ファイルが小さくなります。透明な所は白になります。",
                                Format::Psd => "レイヤーを分けたまま、sai2やPhotoshopで開けます。文字と図形は、絵に変わります。",
                                Format::Svg => "拡大してもぼやけません。Illustratorやホームページで使えます。文字と図形は線のまま、絵は画像のまま入ります。",
                            },
                        );
                    });
                    ui.end_row();
                    ui.label("大きさ");
                    ui.add_enabled_ui(x.format.resizes(), |ui| ui.horizontal(|ui| {
                        if !x.format.resizes() {
                            ui.label("元のまま");
                            return;
                        }
                        let sizes = [None, Some(2048), Some(1200)];
                        let now = if e.custom { 3 } else { sizes.iter().position(|s| *s == x.long_side).unwrap_or(3) };
                        if let Some(n) = seg(ui, &[("元のまま", ""), ("長い辺 2048", ""), ("長い辺 1200", ""), ("自由", "")], now, None) {
                            e.custom = n == 3;
                            if n < 3 {
                                x.long_side = sizes[n];
                            } else {
                                x.long_side = x.long_side.or(Some(1600));
                            }
                        }
                        if now == 3
                            && let Some(v) = text_field(ui, "long", &x.long_side.unwrap_or(1600).to_string(), 60.0, "").and_then(|s| parse_number(&s))
                        {
                            x.long_side = Some(v.clamp(1.0, 16384.0) as u32);
                        }
                    }));
                    ui.end_row();
                    ui.label("保存先");
                    ui.horizontal(|ui| {
                        let dir = list.first().and_then(|l| l.1.parent()).map(|d| d.display().to_string()).unwrap_or_default();
                        if button(ui, "変更…").clicked() {
                            self.ask = Some(Ask::ExportDir);
                        }
                        elided(ui, dir);
                    });
                    ui.end_row();
                });
                ui.add_space(10.0);
                let n = list.len() - list.iter().filter(|l| e.skip.contains(&l.0)).count();
                let over = list.iter().any(|l| !e.skip.contains(&l.0) && l.1.exists());
                ui.add_enabled_ui(n > 0, |ui| go = primary(ui, &format!("{}{n}枚を書き出す", if over { "上書きして" } else { "" })).clicked());
            });
        });
        if go {
            self.export_now(&e.skip);
        }
        !(go || close)
    }

    fn find_dialog(&mut self, ctx: &egui::Context, query: &mut String, at: &mut usize) -> bool {
        let mut run = None;
        let close = dialog(ctx, "機能を探す", vec2(520.0, 560.0), |ui| {
            foot(ui, |ui| {
                let id = egui::Id::unique("find query");
                let e = ui.add(egui::TextEdit::singleline(query).align(Align2::LEFT_CENTER).id(id).hint_text("例：フチ、アートボード、切り抜き").desired_width(f32::INFINITY));
                if !e.has_focus() && !e.lost_focus() {
                    e.request_focus();
                }
                if e.changed() {
                    *at = 0;
                }
                let q = commands::fold(query);
                let list: Vec<_> = COMMANDS.iter().filter(|i| q.is_empty() || commands::fold(&format!("{} {}", i.name, i.words)).contains(&q)).collect();
                ui.input(|i| {
                    if i.key_pressed(Key::ArrowDown) {
                        *at += 1;
                    }
                    if i.key_pressed(Key::ArrowUp) {
                        *at = at.saturating_sub(1);
                    }
                });
                *at = (*at).min(list.len().saturating_sub(1));
                if e.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    run = list.get(*at).map(|i| i.cmd);
                }
                if list.is_empty() {
                    note(ui, "見つかりませんでした。別の言葉で試してください。");
                }
                ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for (n, i) in list.iter().enumerate() {
                        let c = pal(ui);
                        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 31.0), Sense::click());
                        let on = n == *at;
                        ui.painter().rect_filled(
                            r,
                            4.0,
                            if on {
                                c.accbg
                            } else if res.hovered() {
                                c.hover
                            } else {
                                Color32::TRANSPARENT
                            },
                        );
                        let dim = if self.enabled(i.cmd) { 1.0 } else { 0.6 };
                        ui.painter().text(r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, i.name, font(13.0), if on { c.accink } else { c.ink }.gamma_multiply(dim));
                        ui.painter().text(r.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, i.key, font(12.0), if on { c.accink } else { c.sub });
                        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, i.name));
                        if on && ui.input(|i| i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowUp)) {
                            res.scroll_to_me(None);
                        }
                        if res.clicked() {
                            run = Some(i.cmd);
                        }
                    }
                });
            });
        });
        if let Some(c) = run {
            self.run(c, ctx);
            return false;
        }
        !close
    }

    fn settings_dialog(&mut self, ctx: &egui::Context) -> bool {
        let mut ok = false;
        let close = dialog(ctx, "設定", vec2(560.0, 560.0), |ui| {
            foot(ui, |ui| {
                egui::Grid::new("settings").num_columns(2).spacing([18.0, 13.0]).show(ui, |ui| {
                    let s = &mut self.set;
                    ui.label("配色");
                    if seg(ui, &[("暗い", ""), ("明るい", "")], !s.dark as usize, None).is_some() {
                        s.dark = !s.dark;
                    }
                    ui.end_row();
                    ui.label("パネルの配置");
                    if seg(ui, &[("レイヤーは右（Photoshop風）", ""), ("レイヤーは左（sai2風）", "")], s.layers_left as usize, None).is_some() {
                        s.layers_left = !s.layers_left;
                        // 絵がパネルの下に隠れないよう、置き直す
                        self.tabs.iter_mut().for_each(|t| t.view.fit = Some(None));
                    }
                    ui.end_row();
                    ui.label("プロパティ");
                    if seg(ui, &[("かんたん", ""), ("くわしい", "")], s.pro as usize, None).is_some() {
                        s.pro = !s.pro;
                    }
                    ui.end_row();
                    ui.label("道具の名前");
                    ui.checkbox(&mut s.labels, "アイコンの下に名前を出す");
                    ui.end_row();
                    ui.label("ペンの筆圧");
                    ui.vertical(|ui| {
                        if seg(ui, &[("自動（Windows Ink）", ""), ("WinTab", "")], s.wintab as usize, None).is_some() {
                            s.wintab = !s.wintab;
                            self.tablet = None;
                        }
                        note(ui, "太さが変わらない時だけ、WinTabにしてください。「ヘルプ」の「動作確認」で、届いているか確かめられます。");
                    });
                    ui.end_row();
                    ui.label("自動の控え");
                    ui.vertical(|ui| {
                        let list = [1, 3, 5, 10];
                        if let Some(n) = seg(ui, &[("1分", ""), ("3分", ""), ("5分", ""), ("10分", "")], list.iter().position(|m| *m == s.backup_minutes).unwrap_or(1), None) {
                            s.backup_minutes = list[n];
                        }
                        note(ui, "突然終わった時のための控えです。元の作品ファイルには触りません。");
                    });
                    ui.end_row();
                    ui.label("sai2の場所");
                    ui.vertical(|ui| {
                        ui.set_max_width(380.0);
                        elided(ui, s.sai.as_ref().map_or("まだ決まっていません（使う時に自動で探します）".into(), |p| p.display().to_string()));
                        if button(ui, "sai2.exeを選ぶ…").clicked() {
                            self.ask = Some(Ask::Sai { then: None });
                        }
                    });
                    ui.end_row();
                });
                ui.add_space(10.0);
                ok = primary(ui, "閉じる").clicked();
            });
        });
        !(close || ok)
    }

    /// 使う人のPCでしか確かめられないことを、その場で見られる画面。
    fn inspect_dialog(&mut self, ctx: &egui::Context, i: &mut Inspect) -> bool {
        let mut look = false;
        let close = dialog(ctx, "動作確認", vec2(660.0, 640.0), |ui| {
            foot(ui, |ui| {
                ui.label(RichText::new("1. 筆圧").font(bold(14.0)));
                note(ui, "下の枠の中を、ペンで強さを変えながらなぞってください。線の太さが変われば、筆圧が届いています。");
                let c = pal(ui);
                let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0), Sense::drag());
                ui.painter().rect(r, 4.0, c.field, Pen::new(1.0, c.line), StrokeKind::Inside);
                let events = ui.input(|i| i.events.clone());
                for e in &events {
                    if let egui::Event::Touch { force, pos, .. } = e {
                        i.touches += 1;
                        i.force = *force;
                        if let Some(f) = force {
                            i.max = i.max.max(*f);
                            i.steps.insert((f * 8192.0) as u32);
                            if r.contains(*pos) {
                                i.trail.push((*pos, *f));
                            }
                        }
                    }
                }
                let tablet = matches!(self.tablet, Some(Ok(_)));
                for &f in self.pressures.iter().filter(|_| tablet) {
                    i.packets += 1;
                    i.max = i.max.max(f);
                    i.steps.insert((f * 8192.0) as u32);
                }
                if i.touches == 0
                    && let Some(p) = res.interact_pointer_pos()
                {
                    i.trail.push((p, if tablet { self.pressure } else { 0.2 }));
                }
                let n = i.trail.len();
                i.trail.drain(..n.saturating_sub(600));
                for (p, f) in &i.trail {
                    ui.painter().with_clip_rect(r).circle_filled(*p, 1.0 + f * 12.0, c.acc);
                }
                ui.label(match (i.touches, i.force) {
                    (0, _) if i.packets > 0 => {
                        format!("WinTabで届いています：今 {:.0}%　最大 {:.0}%　段階 {}　入力 {}回", self.pressure * 100.0, i.max * 100.0, i.steps.len(), i.packets)
                    }
                    (0, _) => "まだペンの入力は届いていません（マウスでは筆圧は出ません）".into(),
                    (n, None) => format!("ペンの入力は{n}回届きましたが、筆圧の値がありません"),
                    (n, Some(f)) => format!("届いています：今 {:.0}%　最大 {:.0}%　段階 {}　入力 {n}回", f * 100.0, i.max * 100.0, i.steps.len()),
                });
                ui.add_space(12.0);
                ui.label(RichText::new("2. sai2のPSD").font(bold(14.0)));
                note(ui, "sai2で保存したPSDを選ぶと、レイヤーを重ね直した結果が、sai2の完成画像と同じになるかを調べます。");
                ui.horizontal(|ui| {
                    look = button(ui, "PSDを選ぶ…").clicked();
                    if i.busy {
                        ui.spinner();
                    }
                });
                for l in &i.lines {
                    ui.label(l);
                }
                ui.add_space(12.0);
                if button(ui, "結果をコピー").clicked() {
                    let pen = format!("筆圧：Windows Ink {}回　WinTab {}回　最大 {:.3}　段階 {}", i.touches, i.packets, i.max, i.steps.len());
                    let s = format!("版 {}\n画面の拡大率 {}\n{pen}\n{}", env!("CARGO_PKG_VERSION"), ctx.pixels_per_point(), i.lines.join("\n"));
                    ctx.copy_text(s);
                    self.say("コピーしました。そのまま貼り付けて送れます".into());
                }
            });
        });
        if look {
            self.ask = Some(Ask::Inspect);
        }
        !close
    }
}

fn foot(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new().inner_margin(egui::Margin { left: 18, right: 18, top: 12, bottom: 16 }).show(ui, add);
}

/// 0:保存する 1:保存しない 2:やめる
fn ask_save(ctx: &egui::Context, text: &str, yes: &str, no: &str) -> Option<usize> {
    let mut hit = None;
    let close = dialog(ctx, "保存していない変更があります", vec2(470.0, 300.0), |ui| {
        foot(ui, |ui| {
            ui.label(text);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                for (n, r) in [primary(ui, yes), button(ui, no), button(ui, "やめる")].into_iter().enumerate() {
                    if r.clicked() {
                        hit = Some(n);
                    }
                }
            });
        });
    });
    hit.or(close.then_some(2))
}

fn keys(ui: &mut Ui) {
    #[rustfmt::skip]
    let groups: [(&str, &[(&str, &str)]); 4] = [
        ("表示（sai2と同じ）", &[("表示を動かす", "スペース＋ドラッグ"), ("表示を回す", "Alt＋スペース＋ドラッグ"), ("拡大・縮小", "ホイール"), ("拡大（クリック）", "Ctrl＋スペース＋クリック"), ("横に動かす", "Shift＋ホイール")]),
        ("マウスとペン", &[("どの道具でも動かす", "Ctrl＋ドラッグ"), ("選んで動かす", "Ctrl＋Shift＋ドラッグ"), ("複製しながら動かす", "Alt＋ドラッグ"), ("まっすぐ動かす", "Shift＋ドラッグ"), ("ぴったり合わせない", "動かしている間にCtrl"), ("一緒に選ぶ", "Shift＋クリック"), ("色を取る（描く道具）", "右クリック／Alt＋クリック"), ("1pxずつ動かす", "矢印キー（Shiftで10px）")]),
        ("描く道具", &[("ブラシ・消しゴムの大きさ", "[ と ]／Ctrl＋Alt＋ドラッグ"), ("濃さ", "数字キー（5で50%、0で100%）"), ("真っすぐつなぐ", "Shift＋クリック"), ("ブラシ", "Nでも選べる（sai2と同じ）"), ("囲んだ所を消す", "範囲選択の間にDelete"), ("ペン：描き終わる", "Enter／最後の点をもう一度クリック"), ("ペン：1つ戻す", "Backspace"), ("ペン：角と曲線の切り替え", "点をAlt＋クリック")]),
        ("文字を打っている時", &[("終わる", "Esc／Ctrl+Enter"), ("改行", "Enter"), ("全部を選ぶ", "Ctrl+A")]),
    ];
    foot(ui, |ui| {
        ScrollArea::vertical().max_height(520.0).auto_shrink([false, true]).show(ui, |ui| {
            let line = |ui: &mut Ui, a: &str, b: &str| {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 23.0), Sense::hover());
                ui.painter().text(r.left_center(), Align2::LEFT_CENTER, a, font(13.0), pal(ui).ink);
                ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, b, font(12.5), pal(ui).sub);
            };
            ui.spacing_mut().item_spacing.x = 26.0;
            ui.set_max_width(ui.available_width() - 12.0);
            ui.columns(2, |c| {
                for (t, list) in groups {
                    c[0].label(RichText::new(t).font(bold(13.5)));
                    list.iter().for_each(|(a, b)| line(&mut c[0], a, b));
                    c[0].add_space(12.0);
                }
                c[1].label(RichText::new("キー").font(bold(13.5)));
                COMMANDS.iter().filter(|i| !i.key.is_empty()).for_each(|i| line(&mut c[1], i.name, i.key));
            });
        });
    });
}

pub fn pictures_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)?;
    let p = home.join("Pictures");
    Some(if p.is_dir() { p } else { home })
}
