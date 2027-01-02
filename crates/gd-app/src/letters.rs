//! 文字の曲げ方と、1文字ずつの大きさ・位置・向き・色。どれも、文字のまま後から直せる。

use std::ops::Range;

use eframe::egui::{Align2, RichText, Sense, Shape as Draw, Stroke as Pen, StrokeKind, Ui, pos2, vec2};
use gd_core::{
    kurbo::{BezPath, Rect},
    *,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::{
    App,
    commands::Cmd,
    state::Target,
    theme::{font, pal},
    widgets::*,
};

const CURVES: [(Curve, &str); 8] = [
    (Curve::None, "まっすぐ"),
    (Curve::Arc, "弓なり"),
    (Curve::Arch, "山なり"),
    (Curve::Rise, "右上がり"),
    (Curve::Wave, "波"),
    (Curve::Bulge, "ふくらみ"),
    (Curve::Top, "上だけ丸く"),
    (Curve::Bottom, "下だけ丸く"),
];
/// 選んだ時の、始めの強さ
const START: f64 = 0.4;

fn percent(v: f64) -> f64 {
    (v * 100.0).round()
}

/// 曲げ方の見本。文字の並びの代わりに、4つに区切った帯を曲げて見せる。
fn curve_box(ui: &mut Ui, c: Curve, name: &str, on: bool, w: f32) -> bool {
    let p = pal(ui);
    let (r, res) = ui.allocate_exact_size(vec2(w, 50.0), Sense::click());
    let res = named(res, ui, on, &format!("曲げ方 {name}"));
    let ink = if on { p.accink } else { p.ink };
    let q = ui.painter();
    q.rect(r, 5.0, if on { p.accbg } else { p.field }, Pen::new(1.0, if res.hovered() { p.acc } else { p.field }), StrokeKind::Inside);
    let band = Rect::new(-19.0, -6.0, 19.0, 6.0);
    let mut lines = vec![BezPath::from_vec(kurbo_box(band))];
    for i in 1..4 {
        let x = band.x0 + band.width() * i as f64 / 4.0;
        let mut l = BezPath::new();
        l.move_to((x, band.y0));
        l.line_to((x, band.y1));
        lines.push(l);
    }
    let bend = Bend { curve: c, amount: 0.55, ..Default::default() }.over(band, false);
    let mid = bend.map_or(0.0, |b| b.rect(band).center().y);
    for l in lines {
        let l = bend.map_or(l.clone(), |b| b.path(&l, 0.05));
        let mut pts = vec![];
        gd_core::kurbo::flatten(&l, 0.1, |e| {
            if let Some(e) = e.end_point() {
                pts.push(pos2(r.center().x + e.x as f32, r.top() + 19.0 + (e.y - mid) as f32));
            }
        });
        q.add(Draw::line(pts, Pen::new(1.3, ink)));
    }
    q.text(r.center_bottom() - vec2(0.0, 2.0), Align2::CENTER_BOTTOM, name, font(11.0), ink);
    res.clicked()
}
fn kurbo_box(b: Rect) -> Vec<gd_core::kurbo::PathEl> {
    use gd_core::kurbo::PathEl::*;
    vec![MoveTo((b.x0, b.y0).into()), LineTo((b.x1, b.y0).into()), LineTo((b.x1, b.y1).into()), LineTo((b.x0, b.y1).into()), LineTo((b.x0, b.y0).into())]
}

impl App {
    fn change_text(&mut self, label: &str, key: Option<&str>, f: impl Fn(&mut Text)) {
        self.tabs[self.cur].edit_sel(label, key, |l| {
            if let Content::Text(t) = &mut l.content {
                f(t);
            }
        });
    }
    fn one_text(&self) -> Option<(Id, &Text)> {
        let l = self.tab()?.one()?;
        if let Content::Text(t) = &l.content { Some((l.id, t)) } else { None }
    }

    pub fn run_letters(&mut self, c: Cmd) {
        let Some((_, x)) = self.one_text() else { return };
        let flat = x.bend.is_flat();
        match c {
            Cmd::Bend => {
                (self.bend_open, self.hidden, self.fold[1], self.reveal) = (true, false, false, Some("曲げる"));
                if flat {
                    self.change_text("文字を曲げる", None, |t| (t.bend.curve, t.bend.amount) = (Curve::Arc, START));
                }
            }
            Cmd::Letters => {
                (self.hidden, self.fold[1], self.reveal) = (false, false, Some("1文字ずつ"));
                if self.tabs[self.cur].typing.is_none() {
                    self.start_typing();
                }
                self.pick_letter(None);
            }
            Cmd::Bounce => {
                self.change_text("文字の並びをでこぼこにする", None, |t| t.bounce(1.0));
                self.say_with("1文字ずつ、大きさと向きを変えました".into(), "揃え直す", Cmd::Level);
            }
            _ => self.change_text("文字の並びを揃え直す", None, |t| t.set_mark(0..t.text.len(), |m| *m = Mark { color: m.color, ..Default::default() })),
        }
    }
    /// 書き換え中の文字のうち、1文字を選ぶ。`next`がなければ最初の字、あれば次か前の字。
    fn pick_letter(&mut self, next: Option<bool>) {
        let t = &mut self.tabs[self.cur];
        let Some(ed) = &mut t.typing else { return };
        let Some(Content::Text(x)) = t.doc.layer(ed.id).map(|l| &l.content) else { return };
        let list: Vec<Range<usize>> = x.text.grapheme_indices(true).filter(|(_, g)| !g.trim().is_empty()).map(|(i, g)| i..i + g.len()).collect();
        let now = ed.range();
        let to = match next {
            None => list.first(),
            Some(true) => list.iter().find(|r| r.start >= now.end.max(now.start + 1)).or(list.first()),
            Some(false) => list.iter().rev().find(|r| r.end <= now.start).or(list.last()),
        };
        if let Some(r) = to {
            (ed.anchor, ed.caret) = (r.start, r.end);
        }
    }
    /// 書き換え中に選んでいる文字の範囲。変換中は本文が動いているので、打ち終わるまで待つ。
    fn picked_letters(&self) -> Option<Range<usize>> {
        self.tab()?.typing.as_ref().filter(|e| e.preedit.is_none()).map(|e| e.range()).filter(|r| !r.is_empty())
    }

    pub fn letter_props(&mut self, ui: &mut Ui, x: &Text, run: &mut Option<Cmd>) {
        let picked = self.picked_letters();
        // 色を変える相手は、選んだ文字に付いていく
        let t = &mut self.tabs[self.cur];
        if let Target::Mark(..) = t.target {
            t.target = picked.as_ref().map_or(Target::Fill, |r| Target::Mark(r.start, r.end));
        }
        let open = self.bend_open || !x.bend.is_flat();
        let each = picked.is_some() || !x.marks.is_empty();
        self.revealed(ui, "線で組む", |app, ui| {
            section(ui, "文字の形", None, |ui| {
                if !open && wide(ui, "曲げる・斜めにする").clicked() {
                    (app.bend_open, app.reveal) = (true, Some("曲げる"));
                }
                if !each && wide(ui, "1文字ずつ変える").clicked() {
                    *run = Some(Cmd::Letters);
                }
                app.bones_props(ui, x, run);
            });
        });
        if open {
            self.revealed(ui, "曲げる", |app, ui| app.bend_props(ui, x));
        }
        if each {
            self.revealed(ui, "1文字ずつ", |app, ui| app.mark_props(ui, x, picked, run));
        }
    }

    /// 欄を描く。命令から開いた時は、見える所まで送る。
    pub fn revealed(&mut self, ui: &mut Ui, name: &str, add: impl FnOnce(&mut Self, &mut Ui)) {
        let r = ui.scope(|ui| add(self, ui)).response.rect;
        if self.reveal == Some(name) {
            self.reveal = None;
            ui.scroll_to_rect(r, Some(eframe::egui::Align::Min));
        }
    }

    fn bend_props(&mut self, ui: &mut Ui, x: &Text) {
        let b = x.bend;
        let flat = b.is_flat();
        let shut = section(ui, "曲げる・斜めにする", Some(if flat { "閉じる" } else { "まっすぐに戻す" }), |ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            let w = (ui.available_width() - 15.0) / 4.0;
            for row in CURVES.chunks(4) {
                ui.horizontal(|ui| {
                    for &(c, name) in row {
                        if curve_box(ui, c, name, c == b.curve, w) && c != b.curve {
                            self.change_text("曲げ方", None, |t| {
                                t.bend.curve = c;
                                if t.bend.amount == 0.0 {
                                    t.bend.amount = START;
                                }
                            });
                        }
                    }
                });
            }
            type Set = fn(&mut Bend, f64);
            let bars: [(&str, f64, bool, Set); 4] = [
                ("曲げる強さ", b.amount, b.curve != Curve::None, |b, v| b.amount = v),
                ("斜め", b.slant, true, |b, v| b.slant = v),
                ("左右の遠近", b.side, true, |b, v| b.side = v),
                ("上下の遠近", b.depth, true, |b, v| b.depth = v),
            ];
            for (name, v, show, set) in bars {
                if show && let Some(v) = Bar::new(name, -100.0..=100.0, "%").show(ui, percent(v)) {
                    self.change_text(name, Some(name), |t| set(&mut t.bend, (v / 100.0).clamp(-1.0, 1.0)));
                }
            }
        });
        if shut {
            self.bend_open = false;
            if !flat {
                self.change_text("曲げるのをやめる", None, |t| t.bend = Bend::default());
            }
        }
    }

    fn mark_props(&mut self, ui: &mut Ui, x: &Text, picked: Option<Range<usize>>, run: &mut Option<Cmd>) {
        let bumpy = x.marks.iter().any(|m| !m.is_level());
        let reset = section(ui, "1文字ずつ", bumpy.then_some("揃え直す"), |ui| {
            let Some(r) = picked else {
                if wide(ui, "文字を選んで変える").clicked() {
                    *run = Some(Cmd::Letters);
                }
                return;
            };
            ui.horizontal(|ui| {
                if button(ui, "前の字").clicked() {
                    self.pick_letter(Some(false));
                }
                if button(ui, "次の字").clicked() {
                    self.pick_letter(Some(true));
                }
                let s: String = x.text.get(r.clone()).unwrap_or_default().chars().filter(|c| *c != '\n').collect();
                let short: String = s.chars().take(6).collect();
                elided(ui, RichText::new(format!("「{short}{}」", if short.len() < s.len() { "…" } else { "" })).font(font(14.0)));
            });
            let m = x.mark_at(r.start);
            ui.horizontal(|ui| {
                let t = &mut self.tabs[self.cur];
                let here = Target::Mark(r.start, r.end);
                if chip(ui, &m.color.map_or(x.fill, Fill::Solid), t.target == here, "選んだ文字").clicked() {
                    t.target = here;
                }
                if m.color.is_some() {
                    if quiet(ui, "ほかの字と同じ色にする").clicked() {
                        let r = r.clone();
                        self.change_text("文字の色を揃える", None, |t| t.set_mark(r.clone(), |m| m.color = None));
                    }
                } else {
                    ui.label(RichText::new("押すと、この字だけ色を変えられます").small().color(pal(ui).sub));
                }
            });
            type Set = fn(&mut Mark, f64);
            let bars: [(&str, f64, std::ops::RangeInclusive<f64>, &str, Set); 4] = [
                ("字の大きさ", percent(m.size), 30.0..=250.0, "%", |m, v| m.size = (v / 100.0).clamp(0.05, 10.0)),
                ("字の上下", -percent(m.dy), -60.0..=60.0, "%", |m, v| m.dy = -v / 100.0),
                ("字の左右", percent(m.dx), -60.0..=60.0, "%", |m, v| m.dx = v / 100.0),
                ("字の向き", m.rot, -90.0..=90.0, "°", |m, v| m.rot = v),
            ];
            for (name, v, range, unit, set) in bars {
                if let Some(v) = Bar::new(name, range, unit).show(ui, v) {
                    let r = r.clone();
                    self.change_text(name, Some(name), |t| t.set_mark(r.clone(), |m| set(m, v)));
                }
            }
        });
        if reset {
            *run = Some(Cmd::Level);
        }
    }
}
