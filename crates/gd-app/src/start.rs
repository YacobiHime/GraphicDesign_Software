//! 新規作成。大きさだけを決める「白紙」と、中身の入った「ひな形」から選ぶ。

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align2, Color32, Rect, RichText, ScrollArea, Ui, pos2, vec2};
use gd_core::*;
use gd_io::EXTENSION;
use serde::{Deserialize, Serialize};

use crate::{
    App, Preview,
    dialogs::{Dialog, card, text_in},
    jobs::{How, stem},
    templates::{TEMPLATES, Template, paper},
    theme::{bold, checker, font, pal},
    widgets::*,
};

/// 上に並ぶ分類。先頭の2つは、その人が使った物と、保存した物。
pub const CATS: [&str; 8] = ["最近", "保存した物", "ゲーム", "SNS・Web", "印刷", "漫画・同人", "アイコン", "スライド"];

struct Preset {
    cat: &'static str,
    name: &'static str,
    note: &'static str,
    clear: bool,
    size: Size,
}
#[derive(Clone, Copy)]
enum Size {
    Px(u32, u32),
    /// 幅と高さ（mm）、1インチあたりの画素の数、塗り足し（mm）
    Mm(f64, f64, f64, f64),
}
use Size::*;
const fn p(cat: &'static str, name: &'static str, size: Size, note: &'static str, clear: bool) -> Preset {
    Preset { cat, name, note, clear, size }
}
#[rustfmt::skip]
const PRESETS: &[Preset] = &[
    p("ゲーム", "ゲーム画面（フルHD）", Px(1920, 1080), "PC・家庭用ゲーム機向け", false),
    p("ゲーム", "ゲーム画面（HD）", Px(1280, 720), "軽めのPCゲーム向け", false),
    p("ゲーム", "スマホ縦画面", Px(1080, 1920), "縦持ちのゲーム向け", false),
    p("ゲーム", "UI素材シート", Px(1024, 1024), "ボタンや枠だけを作る", true),
    p("SNS・Web", "正方形", Px(1080, 1080), "SNSの投稿", false),
    p("SNS・Web", "縦長の投稿", Px(1080, 1350), "4:5", false),
    p("SNS・Web", "横長の投稿", Px(1600, 900), "16:9", false),
    p("SNS・Web", "ストーリー", Px(1080, 1920), "9:16", false),
    p("SNS・Web", "Xのヘッダー", Px(1500, 500), "3:1", false),
    p("SNS・Web", "動画の表紙", Px(1280, 720), "サムネイル", false),
    p("SNS・Web", "Webの画面", Px(1920, 1080), "", false),
    p("SNS・Web", "大きな正方形", Px(2048, 2048), "ジャケットなど", false),
    p("印刷", "A4", Mm(210.0, 297.0, 300.0, 0.0), "ポスターやちらし", false),
    p("印刷", "A5", Mm(148.0, 210.0, 300.0, 0.0), "冊子やカード", false),
    p("印刷", "B5", Mm(182.0, 257.0, 300.0, 0.0), "冊子", false),
    p("印刷", "はがき", Mm(100.0, 148.0, 300.0, 0.0), "年賀状や案内", false),
    p("印刷", "名刺", Mm(91.0, 55.0, 350.0, 3.0), "塗り足し 3mm", false),
    p("漫画・同人", "漫画の原稿 B4", Mm(257.0, 364.0, 600.0, 0.0), "投稿・同人誌", false),
    p("漫画・同人", "同人誌の表紙 B5", Mm(182.0, 257.0, 350.0, 3.0), "塗り足し 3mm", false),
    p("漫画・同人", "同人誌の表紙 A5", Mm(148.0, 210.0, 350.0, 3.0), "塗り足し 3mm", false),
    p("アイコン", "アプリアイコン", Px(1024, 1024), "小さくしても見える形に", true),
    p("アイコン", "アイテムアイコン", Px(256, 256), "背景は透明", true),
    p("スライド", "横長 16:9", Px(1920, 1080), "今の画面に多い形", false),
    p("スライド", "4:3", Px(1440, 1080), "少し前の画面の形", false),
];

/// 前に使った大きさやひな形。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recent {
    pub name: String,
    pub w: u32,
    pub h: u32,
    pub clear: bool,
    #[serde(default)]
    pub print: Option<Print>,
    /// ひな形から作った時は、その名前か、ファイルの場所
    #[serde(default)]
    pub from: Option<PathBuf>,
}

#[derive(Clone, PartialEq)]
enum Pick {
    /// 大きさだけを決める。最後に選んだカードの番号
    Size(Option<usize>),
    Template(usize),
    Mine(PathBuf),
    Recent(usize),
}

pub struct NewDoc {
    cat: usize,
    name: String,
    pick: Pick,
    /// 今の単位での、塗り足しを除いた大きさ
    w: f64,
    h: f64,
    mm: bool,
    dpi: f64,
    bleed: f64,
    clear: bool,
    /// 単位を変える前の`(幅, 高さ, mmか)`と、変えた後の`(幅, 高さ)`。触らずに戻したら、元の値に戻す
    was: Option<((f64, f64, bool), (f64, f64))>,
    /// 自分のひな形を、本当に消すか
    sure: bool,
    mine: Vec<PathBuf>,
}

impl NewDoc {
    /// `cat`は分類の名前。空なら、前に使った物があればそれを出す。
    pub fn new(a: &App, cat: &str) -> Self {
        let cat = CATS.iter().position(|c| *c == cat).unwrap_or(if a.set.starts.is_empty() { 2 } else { 0 });
        let mut n = NewDoc {
            cat,
            name: String::new(),
            pick: Pick::Size(None),
            w: 1.0,
            h: 1.0,
            mm: false,
            dpi: 350.0,
            bleed: 0.0,
            clear: false,
            was: None,
            sure: false,
            mine: a.my_templates(),
        };
        n.go(cat, &a.set.starts);
        n
    }
    /// 分類を切り替えて、先頭の物を選んでおく。
    fn go(&mut self, cat: usize, recent: &[Recent]) {
        (self.cat, self.sure) = (cat, false);
        match cat {
            0 if !recent.is_empty() => self.recent(0, recent),
            1 if !self.mine.is_empty() => self.pick = Pick::Mine(self.mine[0].clone()),
            _ => {
                let i = PRESETS.iter().position(|p| p.cat == CATS[cat]).unwrap_or(0);
                self.preset(i);
            }
        }
    }
    fn preset(&mut self, i: usize) {
        let q = &PRESETS[i];
        (self.pick, self.clear) = (Pick::Size(Some(i)), q.clear);
        match q.size {
            Px(w, h) => (self.w, self.h, self.mm, self.bleed) = (w as f64, h as f64, false, 0.0),
            Mm(w, h, dpi, bleed) => (self.w, self.h, self.mm, self.dpi, self.bleed) = (w, h, true, dpi, bleed),
        }
    }
    fn recent(&mut self, i: usize, list: &[Recent]) {
        let r = &list[i];
        (self.pick, self.clear, self.mm) = (Pick::Recent(i), r.clear, r.print.is_some());
        (self.w, self.h) = match r.print {
            Some(p) => {
                (self.dpi, self.bleed) = (p.dpi, p.bleed);
                let mm = |v: u32| ((p.mm(v as f64) - p.bleed * 2.0) * 10.0).round() / 10.0;
                (mm(r.w), mm(r.h))
            }
            None => (r.w as f64, r.h as f64),
        };
    }
    fn unit(&mut self, mm: bool) {
        if mm == self.mm {
            return;
        }
        let from = (self.w, self.h, self.mm);
        if let Some((old, now)) = self.was.take()
            && now == (self.w, self.h)
            && old.2 == mm
        {
            return (self.w, self.h, self.mm) = old;
        }
        let p = Print { dpi: self.dpi, bleed: 0.0, spine: 0.0 };
        let to = |v: f64| if mm { (p.mm(v) * 10.0).round() / 10.0 } else { p.px(v).round() }.clamp(1.0, if mm { 1000.0 } else { 16384.0 });
        (self.w, self.h, self.mm) = (to(self.w), to(self.h), mm);
        self.was = Some((from, (self.w, self.h)));
    }
    fn screen(&self) -> Screen {
        let s = if self.mm {
            paper(self.w, self.h, self.dpi, self.bleed)
        } else {
            let mut s = paper(1.0, 1.0, 72.0, 0.0);
            (s.width, s.height, s.print) = (self.w as u32, self.h as u32, None);
            s
        };
        Screen { background: (!self.clear).then_some(Color::WHITE), ..s }
    }
    /// 今の内容に名前を付けるなら
    fn label(&self, recent: &[Recent]) -> String {
        match &self.pick {
            Pick::Size(Some(i)) => PRESETS[*i].name.into(),
            Pick::Size(None) => "自分で決めた大きさ".into(),
            Pick::Template(i) => TEMPLATES[*i].name.into(),
            Pick::Mine(p) => stem(p),
            Pick::Recent(i) => recent.get(*i).map_or(String::new(), |r| r.name.clone()),
        }
    }
}

/// 紙の形と大きさを見せるカード。
fn size_card(ui: &mut Ui, w: f32, on: bool, name: &str, s: &Screen, clear: bool, note: &str) -> egui::Response {
    card(ui, vec2(w, 84.0), on, &format!("白紙 {name}"), |ui, r| {
        let c = pal(ui);
        let (ink, sub) = if on { (c.accink, c.accink) } else { (c.ink, c.sub) };
        let k = 54.0 / s.width.max(s.height) as f32;
        let pic = Rect::from_center_size(pos2(r.left() + 38.0, r.center().y), vec2(s.width as f32 * k, s.height as f32 * k));
        ui.painter().rect_filled(pic, 0.0, Color32::WHITE);
        if clear {
            checker(ui.painter(), pic, 6.0);
        }
        let t = Rect::from_min_max(pos2(r.left() + 74.0, r.top() + 11.0), r.max - vec2(6.0, 4.0));
        let h = text_in(ui, t, name, bold(12.5), ink);
        let h2 = text_in(ui, t.with_min_y(t.top() + h + 2.0), &size_text(s), font(12.0), ink);
        text_in(ui, t.with_min_y(t.top() + h + h2 + 3.0), note, font(11.5), sub);
    })
}
/// 小数第1位までの数の欄。
fn length(ui: &mut Ui, label: &str, v: f64, range: std::ops::RangeInclusive<f64>) -> Option<f64> {
    ui.horizontal(|ui| {
        ui.add_sized([84.0, 26.0], egui::Label::new(RichText::new(label).color(pal(ui).sub)));
        text_field(ui, ("new", label), &trimmed(v), 70.0, "").and_then(|s| parse_number(&s)).map(|v| v.clamp(*range.start(), *range.end()))
    })
    .inner
}
fn trimmed(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").unwrap_or(&s).into()
}
/// 紙に印刷する物はmm、ほかは画素で書く。
pub fn size_text(s: &Screen) -> String {
    match s.print {
        Some(p) => {
            let mm = |v: u32| trimmed(p.mm(v as f64) - p.bleed * 2.0);
            format!("{} × {} mm", mm(s.width), mm(s.height))
        }
        None => format!("{} × {}", s.width, s.height),
    }
}
/// 並べる時の題。
fn heading(ui: &mut Ui, s: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(s).font(bold(13.0)));
}
/// 中身の入ったひな形の見本を置く場所の名前。ファイルとは重ならない形にする
fn key(t: &Template) -> PathBuf {
    PathBuf::from(format!("ひな形:{}", t.name))
}

impl App {
    fn template_dir(&self) -> Option<PathBuf> {
        Some(self.dir.as_ref()?.join("templates"))
    }
    /// 自分で保存したひな形。新しい順。
    pub fn my_templates(&self) -> Vec<PathBuf> {
        let Some(list) = self.template_dir().and_then(|d| std::fs::read_dir(d).ok()) else { return vec![] };
        let mut v: Vec<_> = list
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|e| e == EXTENSION))
            .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).ok(), p))
            .collect();
        v.sort_by(|a, b| b.cmp(a));
        v.into_iter().map(|p| p.1).collect()
    }

    /// 作品を、ひな形として残す。
    pub fn save_template(&mut self, uid: u64, name: &str) {
        let Some(dir) = self.template_dir() else { return self.say("ひな形の置き場所を作れませんでした".into()) };
        // 名前を決めている間に、別の作品が前に出ていることがある
        let Some(t) = self.tabs.iter_mut().find(|t| t.uid == uid) else { return };
        t.refresh();
        let (doc, scene) = (t.doc.clone(), t.scenes.first().map(|s| s.1.clone()));
        let path = dir.join(format!("{}.{EXTENSION}", gd_export::safe_name(name, "ひな形")));
        self.previews.remove(&path);
        self.jobs.write(move || {
            let result = std::fs::create_dir_all(&dir).map_err(|e| gd_io::Error(e.to_string())).and_then(|()| {
                let p = scene.as_ref().map(crate::jobs::small);
                gd_io::Saver::default().save(&doc, &path, p.as_ref().map(|(w, h, px)| (*w, *h, &px[..])))
            });
            crate::jobs::Msg::Template { path, result }
        });
    }
    pub fn template_dialog(&mut self, ctx: &egui::Context, uid: u64, name: &mut String) -> bool {
        let old = self.my_templates().iter().any(|p| stem(p) == gd_export::safe_name(name.trim(), "ひな形"));
        let mut save = false;
        let close = dialog(ctx, "ひな形として保存", vec2(460.0, 320.0), |ui| {
            egui::Frame::new().inner_margin(16).show(ui, |ui| {
                ui.label("ひな形の名前");
                let r = ui.add(egui::TextEdit::singleline(name).align(Align2::LEFT_CENTER).desired_width(f32::INFINITY));
                r.widget_info(|| egui::WidgetInfo::text_edit(true, "", &*name, "ひな形の名前"));
                note(ui, "今の作品を、レイヤーや部品もそのまま残します。次からは「新規作成」の「保存した物」に出て、何度でも使えます。");
                if old {
                    note(ui, "同じ名前のひな形があります。保存すると、置き換わります。");
                }
                ui.add_space(8.0);
                save = primary(ui, "ひな形を保存").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            });
        });
        if save && !name.trim().is_empty() {
            self.save_template(uid, name.trim());
        }
        !(close || save && !name.trim().is_empty())
    }

    /// 中身の入ったひな形の、小さな見本。裏で描く。
    fn template_preview(&mut self, t: &'static Template) -> PathBuf {
        let k = key(t);
        if !self.previews.contains_key(&k) {
            self.previews.insert(k.clone(), Preview::Loading);
            let (fonts, family, at) = (self.fonts.clone(), self.family(), k.clone());
            self.jobs.spawn(move || {
                let mut d = t.build(&family);
                d.screens.truncate(1);
                d.scale(440.0 / d.screens[0].width.max(d.screens[0].height) as f64);
                let s = gd_render::Renderer::new(fonts).scenes(&d).remove(0);
                crate::jobs::Msg::Preview(at, Some(gd_io::Picture { width: s.width, height: s.height, pixels: std::sync::Arc::new(s.flatten()) }))
            });
        }
        k
    }
    /// 新しく置く文字の書体
    pub fn family(&self) -> String {
        self.set.font.clone().filter(|f| self.fonts.family(f).is_some()).unwrap_or_else(|| self.fonts.default_family().into())
    }

    /// 見本の絵のカード。
    fn picture_card(&mut self, ui: &mut Ui, on: bool, kind: &str, name: &str, file: &Path) -> egui::Response {
        self.preview(file);
        let tex = self.preview_texture(ui, file);
        let gone = matches!(self.previews.get(file), Some(Preview::Ready(None)));
        card(ui, vec2(self.card, 166.0), on, &format!("{kind} {name}"), |ui, r| {
            let c = pal(ui);
            let pic = Rect::from_min_max(r.min + vec2(8.0, 8.0), pos2(r.right() - 8.0, r.bottom() - 28.0));
            match tex {
                Some((id, size)) => {
                    let k = (pic.width() / size.x).min(pic.height() / size.y);
                    let at = Rect::from_center_size(pic.center(), size * k);
                    checker(ui.painter(), at, 8.0);
                    ui.painter().image(id, at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                None => drop(ui.painter().text(pic.center(), Align2::CENTER_CENTER, if gone { "見本なし" } else { "…" }, font(12.0), c.sub)),
            }
            let t = Rect::from_min_max(pos2(r.left() + 8.0, pic.bottom() + 5.0), r.max - vec2(6.0, 2.0));
            text_in(ui, t, name, font(12.5), if on { c.accink } else { c.ink });
        })
    }

    pub fn new_dialog(&mut self, ctx: &egui::Context, n: &mut NewDoc) -> bool {
        let mut make = false;
        let recent = self.set.starts.clone();
        let close = dialog(ctx, "何を作りますか", vec2(1000.0, 690.0), |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 16, right: 16, top: 12, bottom: 12 }).show(ui, |ui| {
                if let Some(c) = seg(ui, &CATS.map(|c| (c, "")), n.cat, None) {
                    n.go(c, &recent);
                }
                ui.add_space(4.0);
                let h = (ui.ctx().content_rect().height() - 190.0).min(560.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        // 狭い窓では一覧の方を縮めて、右の数字が読めるようにする
                        ui.set_width((ui.available_width() - 232.0).min(694.0));
                        ScrollArea::vertical().id_salt(("new", n.cat)).auto_shrink(false).max_height(h).show(ui, |ui| make |= self.new_list(ui, n, &recent));
                    });
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ScrollArea::vertical().id_salt("new detail").auto_shrink(false).max_height(h).show(ui, |ui| make |= self.new_detail(ui, n, &recent));
                    });
                });
            });
        });
        if make {
            self.make_new(n);
        }
        !(make || close)
    }

    /// 選ぶ物の一覧。2回押すと、すぐに作る。
    fn new_list(&mut self, ui: &mut Ui, n: &mut NewDoc, recent: &[Recent]) -> bool {
        let mut make = false;
        ui.spacing_mut().item_spacing = vec2(10.0, 9.0);
        self.card = ((ui.available_width() - 26.0) / 3.0).clamp(150.0, 218.0);
        let cat = CATS[n.cat];
        if n.cat == 0 {
            if recent.is_empty() {
                note(ui, "まだありません。ほかの分類から選ぶと、次からここに出ます。");
            }
            for row in (0..recent.len()).collect::<Vec<_>>().chunks(3) {
                ui.horizontal(|ui| {
                    for &i in row {
                        let r = &recent[i];
                        let on = n.pick == Pick::Recent(i);
                        let made = r.from.as_ref().map(|f| TEMPLATES.iter().find(|t| f == Path::new(t.name)).map_or_else(|| f.clone(), |t| self.template_preview(t)));
                        let res = match made {
                            Some(f) => self.picture_card(ui, on, "最近", &r.name, &f),
                            None => {
                                let s = Screen { width: r.w, height: r.h, print: r.print, ..paper(1.0, 1.0, 72.0, 0.0) };
                                size_card(ui, self.card, on, &r.name, &s, r.clear, if r.clear { "背景は透明" } else { "" })
                            }
                        };
                        if res.clicked() {
                            n.recent(i, recent);
                        }
                        make |= twice(&res);
                    }
                });
            }
            return make;
        }
        if n.cat == 1 {
            if n.mine.is_empty() {
                note(ui, "まだありません。作品を開いて「ファイル」→「ひな形として保存…」を選ぶと、ここに出ます。");
            }
            for row in n.mine.clone().chunks(3) {
                ui.horizontal(|ui| {
                    for f in row {
                        let pick = Pick::Mine(f.clone());
                        let res = self.picture_card(ui, n.pick == pick, "ひな形", &stem(f), f);
                        if res.clicked() {
                            (n.pick, n.sure) = (pick, false);
                        }
                        make |= twice(&res);
                    }
                });
            }
            return make;
        }
        let made: Vec<usize> = (0..TEMPLATES.len()).filter(|&i| TEMPLATES[i].cat == cat).collect();
        heading(ui, "ひな形（文字や絵を入れ替えて使う）");
        for row in made.chunks(3) {
            ui.horizontal(|ui| {
                for &i in row {
                    let t = &TEMPLATES[i];
                    let file = self.template_preview(t);
                    let res = self.picture_card(ui, n.pick == Pick::Template(i), "ひな形", t.name, &file);
                    if res.clicked() {
                        n.pick = Pick::Template(i);
                    }
                    make |= twice(&res);
                }
            });
        }
        heading(ui, "白紙から");
        let list: Vec<usize> = (0..PRESETS.len()).filter(|&i| PRESETS[i].cat == cat).collect();
        for row in list.chunks(3) {
            ui.horizontal(|ui| {
                for &i in row {
                    let q = &PRESETS[i];
                    let s = match q.size {
                        Px(w, h) => Screen { width: w, height: h, print: None, ..paper(1.0, 1.0, 72.0, 0.0) },
                        Mm(w, h, dpi, bleed) => paper(w, h, dpi, bleed),
                    };
                    let res = size_card(ui, self.card, n.pick == Pick::Size(Some(i)), q.name, &s, q.clear, q.note);
                    if res.clicked() {
                        n.preset(i);
                    }
                    make |= twice(&res);
                }
            });
        }
        make
    }

    /// 選んだ物の細かい設定。
    fn new_detail(&mut self, ui: &mut Ui, n: &mut NewDoc, recent: &[Recent]) -> bool {
        let label = n.label(recent);
        ui.label(RichText::new(&label).font(bold(15.0)));
        ui.add_space(2.0);
        ui.label("作品の名前");
        ui.add(egui::TextEdit::singleline(&mut n.name).align(Align2::LEFT_CENTER).hint_text(&label).desired_width(f32::INFINITY));
        ui.add_space(4.0);
        let template = match &n.pick {
            Pick::Template(i) => Some(Path::new(TEMPLATES[*i].name)),
            Pick::Mine(p) => Some(&**p),
            Pick::Recent(i) => recent.get(*i).and_then(|r| r.from.as_deref()),
            _ => None,
        };
        if let Some(f) = template {
            if let Some(t) = TEMPLATES.iter().find(|t| f == Path::new(t.name)) {
                note(ui, t.note);
                let s = (t.size)();
                ui.label(size_text(&s));
                if s.print.is_some() {
                    note(ui, &format!("画素では {} × {}", s.width, s.height));
                }
            }
            ui.add_space(8.0);
            let make = primary(ui, "このひな形で作る").clicked();
            ui.add_space(6.0);
            note(ui, "文字は2回クリックで書き換え、「絵をここへドラッグ」の所には絵を落とします。");
            if let Pick::Mine(p) = n.pick.clone() {
                ui.add_space(14.0);
                if !n.sure {
                    n.sure = quiet(ui, "このひな形を消す").clicked();
                } else if button(ui, "本当に消す").clicked() {
                    let done = std::fs::remove_file(&p);
                    self.say(if done.is_ok() { format!("ひな形「{}」を消しました", stem(&p)) } else { "消せませんでした".into() });
                    self.set.starts.retain(|r| r.from.as_ref() != Some(&p));
                    n.mine = self.my_templates();
                    n.go(1, &[]);
                }
            }
            return make;
        }
        let (mut w, mut h) = (n.w, n.h);
        if let Some(i) = seg(ui, &[("px", "画面に出す物"), ("mm", "紙に印刷する物")], n.mm as usize, None) {
            n.unit(i == 1);
            (w, h) = (n.w, n.h);
        }
        let most = if n.mm { 1000.0 } else { 16384.0 };
        for (name, v) in [("幅", &mut w), ("高さ", &mut h)] {
            if let Some(x) = length(ui, name, *v, 1.0..=most) {
                *v = if n.mm { x } else { x.round() };
            }
        }
        if seg(ui, &[("縦長", ""), ("横長", "")], (w > h) as usize, None).is_some() {
            (w, h) = (h, w);
        }
        if (w, h) != (n.w, n.h) {
            // 向きを変えただけなら、選んだカードはそのまま
            if (w, h) != (n.h, n.w) {
                n.pick = Pick::Size(None);
            }
            (n.w, n.h) = (w, h);
        }
        if n.mm {
            if let Some(v) = length(ui, "細かさ(dpi)", n.dpi, 72.0..=1200.0) {
                n.dpi = v.round();
            }
            if let Some(v) = length(ui, "塗り足し(mm)", n.bleed, 0.0..=20.0) {
                n.bleed = v;
            }
            let s = n.screen();
            note(ui, &format!("画素では {} × {}", s.width, s.height));
            if s.width.max(s.height) >= 16384 {
                note(ui, "大きすぎるので、16384画素で切れます。細かさを下げてください。");
            }
        }
        ui.checkbox(&mut n.clear, "背景を透明にする");
        ui.add_space(10.0);
        let make = primary(ui, "この大きさで作る").clicked();
        ui.add_space(6.0);
        note(
            ui,
            if n.mm {
                "色はRGBで作ります。印刷所には、RGBで受け付けているかを確かめてください。塗り足しは、紙を切る時のずれに備えて外側に足す幅です。"
            } else {
                "絵の大きさに合わせたい時は、「開く」から絵を選んでください。大きさは後からでも変えられます。"
            },
        );
        make
    }

    fn make_new(&mut self, n: &NewDoc) {
        let recent = self.set.starts.clone();
        let label = n.label(&recent);
        let name = if n.name.trim().is_empty() { label.clone() } else { n.name.trim().to_owned() };
        let from = match &n.pick {
            Pick::Template(i) => Some(PathBuf::from(TEMPLATES[*i].name)),
            Pick::Mine(p) => Some(p.clone()),
            Pick::Recent(i) => recent.get(*i).and_then(|r| r.from.clone()),
            Pick::Size(_) => None,
        };
        let s = n.screen();
        let new = Recent { name: label, w: s.width, h: s.height, clear: n.clear, print: s.print, from: from.clone() };
        // 同じひな形か、同じ大きさの物は、1つにまとめる
        let same = |r: &Recent| if new.from.is_some() { r.from == new.from } else { r.from.is_none() && (r.w, r.h, r.print, r.clear) == (new.w, new.h, new.print, new.clear) };
        self.set.starts.retain(|r| !same(r));
        self.set.starts.insert(0, new);
        self.set.starts.truncate(12);
        let Some(f) = from else {
            let mut d = Document::new("画面 1", s.width, s.height, s.background);
            d.screens[0].print = s.print;
            self.open_doc(&name, d);
            return self.say("作成しました。「文字」か「図形」を選ぶか、絵をここへドラッグしてください".into());
        };
        match TEMPLATES.iter().find(|t| f == Path::new(t.name)) {
            Some(t) => {
                let d = t.build(&self.family());
                self.open_doc(&name, d);
                self.say("ひな形から作りました。文字は2回クリックで書き換えられます".into());
            }
            None => self.read_files(vec![f], How::Template(name)),
        }
    }

    pub fn open_new(&mut self, cat: &str) {
        self.dialog = Some(Dialog::New(NewDoc::new(self, cat)));
    }
}
