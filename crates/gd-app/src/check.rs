//! 書き出す前の点検と、別の大きさへの並べ直し。

use std::{collections::BTreeSet, sync::OnceLock};

use eframe::egui::{self, Align2, Area, Color32, Context, Frame, Margin, Order, Painter, RichText, ScrollArea, Sense, Stroke as Pen, StrokeKind, Ui, pos2, vec2};
use gd_core::{
    kurbo::{Point, Rect},
    *,
};
use gd_render::{Flaw, FlawKind};

use crate::{
    App, Cmd,
    dialogs::Dialog,
    templates::{TEMPLATES, paper, px},
    theme::{bold, icon, pal},
    widgets::*,
};

const WIDTH: f32 = 326.0;
const MARK: Color32 = Color32::from_rgb(236, 122, 20);

#[derive(Default)]
pub struct Check {
    /// 画面ごとの、気になる所
    pub list: Vec<(Id, Vec<Flaw>)>,
    of: Option<(u64, Document)>,
    /// 最後に押した所
    at: Option<(usize, usize)>,
}

/// ひな形に入っている、見本の文字。
fn samples() -> &'static BTreeSet<String> {
    static LIST: OnceLock<BTreeSet<String>> = OnceLock::new();
    LIST.get_or_init(|| {
        let mut out = BTreeSet::new();
        for d in TEMPLATES.iter().map(|t| t.build("")) {
            d.screens.iter().flat_map(|s| &s.layers).for_each(|l| {
                l.visit(&mut |l| {
                    if let Content::Text(t) = &l.content {
                        out.insert(t.text.clone());
                    }
                })
            });
        }
        // そのまま使う言葉は、除く
        for s in KEEP {
            out.remove(*s);
        }
        out
    })
}
/// ひな形の言葉のうち、そのまま使ってよい物。
const KEEP: &[&str] = &["お知らせ", "謹賀新年", "元旦", "vol.1", "お品書き", "新刊", "既刊", "グッズ", "設定", "終わる", "はじめから", "つづきから", "メニュー"];

/// ひな形の見本のまま残っている文字。
fn untouched(s: &Screen, out: &mut Vec<Flaw>, mut bounds: impl FnMut(&Layer) -> Option<Rect>) {
    let plain = |t: &str| t.chars().count() >= 3 && !t.chars().all(|c| c.is_ascii_digit() || c.is_ascii_punctuation());
    s.layers.iter().filter(|l| l.visible).for_each(|l| {
        l.visit(&mut |l| {
            if let Content::Text(t) = &l.content
                && l.visible
                && samples().contains(&t.text)
                && !KEEP.contains(&t.text.as_str())
                // 年賀状の年と干支は、作った日から決めてある
                && !t.text.contains("年　")
                && plain(&t.text)
                && let Some(at) = bounds(l)
            {
                let name: String = t.text.lines().next().unwrap_or("").chars().take(12).collect();
                out.push(Flaw { kind: FlawKind::Sample, id: Some(l.id), at, text: format!("「{name}」は、ひな形の見本の文字のままです"), by: None });
            }
        })
    });
}

fn title(k: FlawKind) -> &'static str {
    match k {
        FlawKind::Out => "はみ出し",
        FlawKind::Near => "端に近い",
        FlawKind::Short => "塗り足し",
        FlawKind::Coarse => "粗い絵",
        FlawKind::Small => "小さい文字",
        FlawKind::Empty => "空の枠",
        FlawKind::Clear => "背景",
        FlawKind::Stamp => "スタンプ",
        FlawKind::Sample => "見本の文字",
    }
}
/// 1回押すだけで直せる物の、ボタンの名前。
fn cure(f: &Flaw) -> Option<&'static str> {
    match f.kind {
        FlawKind::Out | FlawKind::Near if f.by.is_some() => Some("内側へ動かす"),
        FlawKind::Clear => Some("白にする"),
        _ => None,
    }
}

impl App {
    pub fn toggle_check(&mut self) {
        self.check = if self.check.is_some() { None } else { Some(Check::default()) };
    }
    /// 今の作品を調べる。
    pub fn find_flaws(&mut self) -> Vec<(Id, Vec<Flaw>)> {
        let Some(t) = self.tabs.get_mut(self.cur) else { return vec![] };
        let doc = t.doc.clone();
        doc.screens
            .iter()
            .map(|s| {
                let mut list = t.renderer.inspect(&doc, s.id);
                untouched(s, &mut list, |l| t.renderer.bounds(&doc, l));
                (s.id, list)
            })
            .collect()
    }

    pub fn check_view(&mut self, ctx: &Context) {
        let Some(mut c) = self.check.take() else { return };
        let t = &self.tabs[self.cur];
        // 引いている間は、調べ直さない
        if c.of.as_ref().is_none_or(|(u, d)| *u != t.uid || *d != t.doc) && (c.of.is_none() || !ctx.input(|i| i.pointer.any_down())) {
            c.of = Some((t.uid, t.doc.clone()));
            c.list = self.find_flaws();
            c.at = c.at.filter(|a| c.list.get(a.0).is_some_and(|l| a.1 < l.1.len()));
        }
        let mut open = true;
        let (mut go, mut fix) = (None, None);
        let top = self.work.left_top() + vec2(8.0, 8.0);
        let tall = (self.work.height() - 70.0).clamp(160.0, 520.0);
        Area::new(egui::Id::unique("check")).order(Order::Middle).default_pos(top).constrain_to(self.work).show(ctx, |ui| {
            let p = pal(ui);
            let shadow = ui.visuals().popup_shadow;
            Frame::new().fill(p.panel).stroke(Pen::new(1.0, p.soft)).corner_radius(8.0).shadow(shadow).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.set_width(WIDTH - 22.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("仕上がりの点検").font(bold(14.0)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| open = !icon_button(ui, "close", false, Tip::new("点検を閉じる")).clicked());
                });
                let n: usize = c.list.iter().map(|l| l.1.len()).sum();
                let t = &self.tabs[self.cur];
                if n == 0 {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                        icon(ui.painter(), "check", r.center(), 20.0, Color32::from_rgb(40, 160, 90));
                        ui.label("気になる所は、見つかりませんでした。");
                    });
                } else {
                    note(ui, &format!("気になる所が{n}つあります。押すと、その場所を選びます。わざとそうした物は、そのままで大丈夫です。"));
                }
                ScrollArea::vertical().max_height(tall - 120.0).show(ui, |ui| {
                    ui.set_width(ui.available_width() - 6.0);
                    let many = t.doc.screens.len() > 1;
                    for (i, (id, list)) in c.list.iter().enumerate().filter(|l| !l.1.1.is_empty()) {
                        if many {
                            ui.add_space(4.0);
                            ui.label(RichText::new(t.doc.screen(*id).map_or("", |s| &s.name)).font(bold(12.5)));
                        }
                        for (j, f) in list.iter().enumerate() {
                            let on = c.at == Some((i, j));
                            let mut cured = None;
                            let r = Frame::new().fill(if on { p.accbg } else { p.field }).corner_radius(6.0).inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                    icon(ui.painter(), "warn", r.center(), 15.0, MARK);
                                    ui.label(RichText::new(title(f.kind)).font(bold(12.5)));
                                    if let Some(name) = cure(f) {
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            cured = Some(button(ui, name).rect);
                                        });
                                    }
                                });
                                ui.add(egui::Label::new(RichText::new(&f.text).small()).wrap().selectable(false));
                            });
                            // 行の全体が押せるので、ボタンの上かどうかは場所で見分ける
                            let res = ui.interact(r.response.rect, ui.scope_id().with(("flaw", i, j)), Sense::click());
                            res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("気になる所 {}", f.text)));
                            if res.clicked() {
                                let on_cure = res.interact_pointer_pos().zip(cured).is_some_and(|(p, r)| r.contains(p));
                                if on_cure { fix = Some((*id, f.clone())) } else { go = Some((i, j)) }
                            }
                        }
                    }
                });
                let prints = t.doc.screens.iter().any(|s| s.print.is_some());
                if prints {
                    note(ui, "書き出す色はRGBです。印刷所が「RGB入稿」を受け付けているか、確かめてください。");
                }
                note(ui, "誤字、日付、あて先は、自分の目で確かめます。");
            });
        });
        if let Some((i, j)) = go {
            c.at = Some((i, j));
            let (screen, f) = (c.list[i].0, &c.list[i].1[j]);
            self.finish_typing();
            let t = &mut self.tabs[self.cur];
            t.inside = None;
            t.select(f.id.into_iter().collect());
            t.screen = screen;
        }
        if let Some((screen, f)) = fix {
            self.cure(screen, &f);
        }
        self.check = open.then_some(c);
    }
    fn cure(&mut self, screen: Id, f: &Flaw) {
        self.finish_typing();
        let t = &mut self.tabs[self.cur];
        match (f.kind, f.id, f.by) {
            (FlawKind::Clear, ..) => t.edit("背景を白にする", None, |d| d.screen_mut(screen).into_iter().for_each(|s| s.background = Some(Color::WHITE))),
            (_, Some(id), Some(by)) => t.edit("内側へ動かす", None, |d| d.layer_mut(id).into_iter().for_each(|l| l.translate(by))),
            _ => {}
        }
    }
    /// 絵の上に、気になる所の印を出す。
    pub fn check_marks(&self, q: &Painter) {
        let (Some(c), Some(t)) = (&self.check, self.tab()) else { return };
        for (i, (id, list)) in c.list.iter().enumerate() {
            let Some(s) = t.shown().find(|s| s.id == *id) else { continue };
            for (j, f) in list.iter().enumerate() {
                let b = (f.at + s.origin()).intersect(s.rect().inflate(40.0, 40.0));
                let pts = [(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)].map(|p| t.view.to_screen(Point::from(p)));
                let on = c.at == Some((i, j));
                q.add(egui::Shape::closed_line(pts.to_vec(), Pen::new(if on { 3.5 } else { 1.8 }, MARK)));
                let at = pts[0] + vec2(-2.0, -2.0);
                q.circle_filled(at, 9.0, MARK);
                q.text(at, Align2::CENTER_CENTER, "!", bold(12.0), Color32::WHITE);
            }
        }
    }
}

// ---- 別の大きさ

type Size = (&'static str, &'static str, fn() -> Screen);
#[rustfmt::skip]
const SIZES: &[Size] = &[
    ("正方形", "1080×1080　SNSの投稿", || px(1080, 1080)),
    ("縦長の投稿", "1080×1350　4:5", || px(1080, 1350)),
    ("スマホいっぱい", "1080×1920　ストーリー", || px(1080, 1920)),
    ("横長", "1920×1080　16:9", || px(1920, 1080)),
    ("動画の表紙", "1280×720　サムネイル", || px(1280, 720)),
    ("Xのヘッダー", "1500×500　3:1", || px(1500, 500)),
    ("はがき", "100×148mm　塗り足し3mm", || paper(100.0, 148.0, 350.0, 3.0)),
    ("A5", "148×210mm　塗り足し3mm", || paper(148.0, 210.0, 350.0, 3.0)),
    ("B5", "182×257mm　塗り足し3mm", || paper(182.0, 257.0, 350.0, 3.0)),
    ("A4", "210×297mm　塗り足し3mm", || paper(210.0, 297.0, 350.0, 3.0)),
];

#[derive(Default)]
pub struct Refit {
    pick: BTreeSet<usize>,
}

impl App {
    pub fn refit_dialog(&mut self, ctx: &Context, r: &mut Refit) -> bool {
        let Some(s) = self.tab().and_then(|t| t.doc.screen(t.screen)) else { return false };
        let (name, size) = (s.name.clone(), crate::start::size_text(s));
        let mut go = false;
        let close = dialog(ctx, "別の大きさに並べ直す", vec2(560.0, 470.0), |ui| {
            Frame::new().inner_margin(16).show(ui, |ui| {
                ui.label(RichText::new(format!("元の画面　{name}　{size}")).color(pal(ui).sub));
                note(ui, "作りたい大きさを選びます。いくつでも選べます。元の画面は変わらず、右に新しい画面が増えます。");
                ui.add_space(4.0);
                egui::Grid::new("refit").num_columns(2).spacing(vec2(8.0, 7.0)).show(ui, |ui| {
                    for (i, (name, text, _)) in SIZES.iter().enumerate() {
                        let on = r.pick.contains(&i);
                        if tile(ui, name, text, on) && !r.pick.remove(&i) {
                            r.pick.insert(i);
                        }
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
                ui.add_space(8.0);
                note(ui, "背景は広げ、文字と絵は大きさと場所を合わせます。形が大きく変わる時は、後から少し動かして整えます。");
                ui.add_space(6.0);
                let n = r.pick.len();
                go = ui.add_enabled_ui(n > 0, |ui| primary(ui, &if n > 1 { format!("{n}つの画面を作る") } else { "画面を作る".into() })).inner.clicked();
            });
        });
        if go {
            let list: Vec<usize> = r.pick.iter().copied().collect();
            self.make_sizes(&list);
        }
        !(go || close)
    }
    /// 今の画面を、選んだ大きさに並べ直した画面を足す。
    pub fn make_sizes(&mut self, list: &[usize]) {
        self.finish_typing();
        let t = &mut self.tabs[self.cur];
        let (from, mut doc) = (t.screen, t.doc.clone());
        let Some(base) = doc.screen(from).cloned() else { return };
        let mut made = vec![];
        for (name, _, size) in list.iter().filter_map(|&i| SIZES.get(i)) {
            let right = doc.screens.iter().map(|s| s.rect().x1).fold(0.0, f64::max);
            let name = (1..).map(|n| if n == 1 { name.to_string() } else { format!("{name} {n}") }).find(|n| doc.screens.iter().all(|s| s.name != *n)).unwrap_or_default();
            let to = Screen { name, pos: [right as i32 + 80, base.pos[1]], ..size() };
            made.extend(t.renderer.refit(&mut doc, from, to));
        }
        let Some(&first) = made.first() else { return };
        t.edit("別の大きさに並べ直す", None, |d| *d = doc);
        t.inside = None;
        t.select(vec![]);
        t.screen = first;
        t.view.fit = Some(None);
        self.say_with(format!("{}つの画面を作りました。切れている所がないか、点検で確かめます", made.len()), "点検する", Cmd::Check);
    }
    pub fn start_refit(&mut self) {
        self.dialog = Some(Dialog::Refit(Refit::default()));
    }
}

/// 選べる大きさの1つ。押したらtrue。
fn tile(ui: &mut Ui, name: &str, text: &str, on: bool) -> bool {
    let p = pal(ui);
    let (r, res) = ui.allocate_exact_size(vec2(256.0, 42.0), Sense::click());
    res.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, name));
    ui.painter().rect(r, 6.0, if on { p.accbg } else { p.field }, Pen::new(1.0, if on || res.hovered() { p.acc } else { p.soft }), StrokeKind::Inside);
    let (ink, sub) = if on { (p.accink, p.accink) } else { (p.ink, p.sub) };
    ui.painter().text(r.left_top() + vec2(12.0, 4.0), Align2::LEFT_TOP, name, bold(13.0), ink);
    ui.painter().text(r.left_bottom() + vec2(12.0, -4.0), Align2::LEFT_BOTTOM, text, crate::theme::font(11.5), sub);
    if on {
        icon(ui.painter(), "check", pos2(r.right() - 18.0, r.center().y), 18.0, p.accink);
    }
    res.clicked()
}
