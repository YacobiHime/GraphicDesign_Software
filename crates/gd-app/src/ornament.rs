//! ロゴの飾りの欄。線で組む文字、面の塗り分け、内側の線、縁の荒れ。

use eframe::egui::{self, Align2, Color32, ColorImage, Rect, Sense, Stroke as Pen, StrokeKind, TextureOptions, Ui, pos2, vec2};
use gd_core::{Align, Bones, Color, Content, Document, Effects, FacetKind, Facets, Fill, Inline, Layer, Rough, RoughKind, Text, Xf};
use gd_render::Renderer;

use crate::{
    App,
    commands::{Cmd, look_scale},
    state::{Tab, Target},
    theme::{font, pal},
    widgets::{Bar, Tip, button, check, chip, note, section, seg, sized_icon},
};

/// 塗り分けの色の組
const SETS: [(&str, &[u32]); 8] = [
    ("元気", &[0xf25c54, 0xf7b267, 0x2a9d8f]),
    ("はっきり", &[0x3a86ff, 0x8338ec, 0xff006e, 0xffbe0b]),
    ("やさしい", &[0xff9aa2, 0xffdac1, 0xb5ead7, 0xc7ceea]),
    ("和の色", &[0xb7282e, 0xe6b422, 0x223a70, 0x769164]),
    ("夜空", &[0x1b2a6b, 0x5b4fc4, 0x9fd8ff]),
    ("夕焼け", &[0x5f2a62, 0xc8475d, 0xf6a04d]),
    ("森", &[0x1f4d3a, 0x6a994e, 0xe9d8a6]),
    ("白黒", &[0x1d1d1f, 0x8d8f96, 0xf2f2f2]),
];
/// テープを重ねる時の、線の組み方
const TAPE: Bones = Bones { width: 0.13, round: false, ball: 0.0, gap: 0.0 };
/// 命令で付けた時の、線の組み方
const LINES: Bones = Bones { width: 0.055, round: true, ball: 0.0, gap: 0.0 };

/// 今の見た目に合う、飾りの始めの形。
fn inline_for(l: &Layer) -> Inline {
    let (k, b) = (look_scale(l), Inline::default());
    Inline { width: (b.width * k * 2.0).round().max(2.0) / 2.0, gap: (b.gap * k * 2.0).round().max(2.0) / 2.0, ..b }
}
fn rough_for(l: &Layer) -> Rough {
    let b = Rough::default();
    Rough { size: (b.size * look_scale(l)).round().max(2.0), ..b }
}

impl App {
    /// 飾りを付ける。付いていれば外す。
    pub fn run_ornament(&mut self, c: Cmd) {
        let t = &mut self.tabs[self.cur];
        let first = t.one().or_else(|| t.sel.first().and_then(|&i| t.doc.layer(i)));
        let Some(l) = first else { return };
        match c {
            Cmd::Facets => {
                let on = l.effects.facets.is_none();
                t.edit_sel("面の塗り分けを切り替え", None, |l| l.effects.facets = on.then(Facets::default));
                if !on && matches!(t.target, Target::Facet(_)) {
                    t.target = Target::Fill;
                }
            }
            Cmd::Inline => {
                let on = l.effects.inline.is_none();
                t.edit_sel("内側の線を切り替え", None, |l| l.effects.inline = on.then(|| inline_for(l)));
            }
            Cmd::Rough => {
                let on = l.effects.rough.is_none();
                t.edit_sel("縁の荒れを切り替え", None, |l| l.effects.rough = on.then(|| rough_for(l)));
            }
            _ => {
                let on = matches!(&l.content, Content::Text(x) if x.bones.is_none());
                t.edit_sel("線で組む文字を切り替え", None, |l| {
                    if let Content::Text(x) = &mut l.content {
                        x.bones = on.then_some(LINES);
                    }
                });
            }
        }
        // 付けた物の欄が見えるようにする
        self.hidden = false;
        self.reveal = Some(if c == Cmd::Bones { "線で組む" } else { "ロゴの飾り" });
    }

    /// 線の組み方。「文字の形」の中に出る。
    pub fn bones_props(&mut self, ui: &mut Ui, x: &Text, run: &mut Option<Cmd>) {
        if check(ui, "線で組む文字にする", x.bones.is_some()) {
            *run = Some(Cmd::Bones);
        }
        let Some(b) = x.bones else { return };
        let t = &mut self.tabs[self.cur];
        let mut set = |key: &str, f: &dyn Fn(&mut Bones)| {
            t.edit_sel("線の組み方", Some(key), |l| {
                if let Content::Text(x) = &mut l.content {
                    x.bones.iter_mut().for_each(f);
                }
            })
        };
        if let Some(v) = Bar::new("線の太さ", 1.0..=20.0, "%").step(0.5).show(ui, b.width * 100.0) {
            set("bones width", &|b| b.width = (v / 100.0).clamp(0.005, 0.4));
        }
        if let Some(v) = Bar::new("端の玉", 0.0..=5.0, "倍").step(0.1).show(ui, b.ball) {
            // 線より小さい玉は見えないので、0へ寄せる
            set("bones ball", &|b| b.ball = if v < 1.0 { 0.0 } else { v.min(12.0) });
        }
        if let Some(v) = Bar::new("線の切れ目", 0.0..=12.0, "%").step(0.5).show(ui, b.gap * 100.0) {
            set("bones gap", &|b| b.gap = (v / 100.0).clamp(0.0, 0.5));
        }
        if let Some(i) = seg(ui, &[("丸い端", ""), ("平らな端", "")], !b.round as usize, None) {
            set("bones round", &|b| b.round = i == 0);
        }
        note(ui, "細いゴシック体や丸ゴシック体が、きれいに組めます。太い書体の時は、細いゴシック体から線を取ります。");
    }

    pub fn ornament_props(&mut self, ui: &mut Ui, l: &Layer, run: &mut Option<Cmd>) {
        if !matches!(l.content, Content::Text(_) | Content::Shape(_)) {
            return;
        }
        self.revealed(ui, "ロゴの飾り", |app, ui| {
            section(ui, "ロゴの飾り", None, |ui| {
                if check(ui, "面で塗り分ける", l.effects.facets.is_some()) {
                    *run = Some(Cmd::Facets);
                }
                if let Some(f) = &l.effects.facets {
                    app.facet_props(ui, l, f);
                }
                if check(ui, "内側に線を引く", l.effects.inline.is_some()) {
                    *run = Some(Cmd::Inline);
                }
                if let Some(i) = l.effects.inline {
                    inline_props(ui, &mut app.tabs[app.cur], i);
                }
                if check(ui, "縁を荒らす・かすれさせる", l.effects.rough.is_some()) {
                    *run = Some(Cmd::Rough);
                }
                if let Some(r) = l.effects.rough {
                    app.rough_props(ui, r);
                }
            });
        });
    }

    fn facet_props(&mut self, ui: &mut Ui, l: &Layer, f: &Facets) {
        let text = matches!(l.content, Content::Text(_));
        let kinds: Vec<FacetKind> = FacetKind::ALL.into_iter().filter(|k| text || k.has_count()).collect();
        let samples: Vec<(&str, Effects, Option<Bones>)> = kinds
            .iter()
            .map(|&k| {
                (k.name(), Effects { facets: Some(Facets { kind: k, count: start_count(k), ..Default::default() }), ..Default::default() }, (k == FacetKind::Strip).then_some(TAPE))
            })
            .collect();
        let picked = self.ornament_picks(ui, "facet", &samples, kinds.iter().position(|k| *k == f.kind));
        let t = &mut self.tabs[self.cur];
        if let Some(k) = picked.map(|i| kinds[i]).filter(|k| *k != f.kind) {
            t.edit_sel("面の割り方", None, |l| {
                l.effects.facets.iter_mut().for_each(|f| (f.kind, f.count) = (k, start_count(k)));
                // テープは、線に分けた文字でないと重ならない
                if let (Content::Text(x), FacetKind::Strip) = (&mut l.content, k) {
                    x.bones.get_or_insert(TAPE);
                }
            });
            return;
        }
        let (mut add, mut drop, mut pick, mut all) = (false, false, None, None);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            for (i, c) in f.colors.iter().enumerate() {
                if chip(ui, &Fill::Solid(*c), self.tabs[self.cur].target == Target::Facet(i), &format!("面{}", i + 1)).clicked() {
                    pick = Some(i);
                }
            }
            add = f.colors.len() < 6 && sized_icon(ui, "plus", false, Tip::new("面の色を足す"), 26.0, 14.0).clicked();
            drop = f.colors.len() > 1 && sized_icon(ui, "close", false, Tip::new("選んだ面の色を外す"), 26.0, 14.0).clicked();
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            for (name, colors) in SETS {
                if set_box(ui, name, colors) {
                    all = Some(colors);
                }
            }
        });
        let t = &mut self.tabs[self.cur];
        if let Some(i) = pick {
            t.target = Target::Facet(i);
        }
        let now = if let Target::Facet(i) = t.target { i.min(f.colors.len() - 1) } else { f.colors.len() - 1 };
        if add || drop || all.is_some() {
            t.edit_sel("面の色", None, |l| {
                let Some(f) = &mut l.effects.facets else { return };
                if let Some(c) = all {
                    f.colors = c.iter().map(|c| Color::hex(*c)).collect();
                } else if add {
                    f.colors.push(f.colors.last().copied().unwrap_or(Color::WHITE));
                } else if now < f.colors.len() {
                    f.colors.remove(now);
                }
            });
            t.target = if add { Target::Facet(f.colors.len()) } else { Target::Facet(0) };
            return;
        }
        let mut set = |key: Option<&str>, g: &dyn Fn(&mut Facets)| t.edit_sel("面の塗り分け", key, |l| l.effects.facets.iter_mut().for_each(g));
        if f.kind.has_count()
            && let Some(v) = Bar::new("割る数", 1.0..=12.0, "").show(ui, f.count as f64)
        {
            set(Some("facet count"), &|f| f.count = v.round().clamp(1.0, 12.0) as u8);
        }
        if f.kind.has_angle()
            && let Some(v) = Bar::new("割る向き", -90.0..=90.0, "°").show(ui, f.angle)
        {
            set(Some("facet angle"), &|f| f.angle = v);
        }
        if let Some(v) = Bar::new("折り目の陰", 0.0..=100.0, "%").show(ui, f.shade * 100.0) {
            set(Some("facet shade"), &|f| f.shade = (v / 100.0).clamp(0.0, 1.0));
        }
        if text && f.kind.has_count() && check(ui, "文字をまたいで割る", f.whole) {
            set(None, &|f| f.whole = !f.whole);
        }
        if matches!(f.kind, FacetKind::Slash | FacetKind::Fold) && button(ui, "別の割り方にする").clicked() {
            set(None, &|f| f.seed = f.seed.wrapping_add(1));
        }
    }

    fn rough_props(&mut self, ui: &mut Ui, r: Rough) {
        let samples: Vec<(&str, Effects, Option<Bones>)> =
            RoughKind::ALL.iter().map(|&k| (k.name(), Effects { rough: Some(Rough { kind: k, size: 8.0, ..Default::default() }), ..Default::default() }, None)).collect();
        let picked = self.ornament_picks(ui, "rough", &samples, RoughKind::ALL.iter().position(|k| *k == r.kind));
        let t = &mut self.tabs[self.cur];
        let mut set = |key: Option<&str>, g: &dyn Fn(&mut Rough)| t.edit_sel("縁の荒れ", key, |l| l.effects.rough.iter_mut().for_each(g));
        if let Some(i) = picked {
            set(None, &|r| r.kind = RoughKind::ALL[i]);
        }
        if let Some(v) = Bar::new("荒れの強さ", 0.0..=100.0, "%").show(ui, r.power * 100.0) {
            set(Some("rough power"), &|r| r.power = (v / 100.0).clamp(0.0, 1.0));
        }
        if let Some(v) = Bar::new("目の大きさ", 2.0..=(r.size * 2.0).max(40.0).round(), "px").show(ui, r.size) {
            set(Some("rough size"), &|r| r.size = v.clamp(1.0, 500.0));
        }
        if r.kind == RoughKind::Scratch
            && let Some(v) = Bar::new("傷の向き", -90.0..=90.0, "°").show(ui, r.angle)
        {
            set(Some("rough angle"), &|r| r.angle = v);
        }
        if button(ui, "別の荒れ方にする").clicked() {
            set(None, &|r| r.seed = r.seed.wrapping_add(1));
        }
    }

    /// 絵の見本から1つを選ぶ。3つずつ並べる。
    fn ornament_picks(&mut self, ui: &mut Ui, key: &str, list: &[(&str, Effects, Option<Bones>)], now: Option<usize>) -> Option<usize> {
        let mut out = None;
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let w = (ui.available_width() - 12.0) / 3.0;
        for (r, row) in list.chunks(3).enumerate() {
            ui.horizontal(|ui| {
                for (c, (name, fx, bones)) in row.iter().enumerate() {
                    let i = r * 3 + c;
                    let p = pal(ui);
                    let (r, res) = ui.allocate_exact_size(vec2(w, 60.0), Sense::click());
                    let on = now == Some(i);
                    let edge = if on { Pen::new(2.0, p.acc) } else { Pen::new(1.0, if res.hovered() { p.acc } else { p.field }) };
                    ui.painter().rect(r, 5.0, p.field, edge, StrokeKind::Inside);
                    let tex = self.ornament_sample(ui, &format!("{key} {i}"), fx, *bones);
                    let at = Rect::from_center_size(r.center_top() + vec2(0.0, 22.0), vec2(72.0, 38.0));
                    ui.painter().image(tex, at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    ui.painter().text(r.center_bottom() - vec2(0.0, 2.0), Align2::CENTER_BOTTOM, *name, font(11.0), p.ink);
                    res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, *name));
                    if res.clicked() {
                        out = Some(i);
                    }
                }
            });
        }
        out
    }
    fn ornament_sample(&mut self, ui: &Ui, key: &str, fx: &Effects, bones: Option<Bones>) -> egui::TextureId {
        let ink = pal(ui).ink;
        let key = format!("ornament {key} {ink:?}");
        if let Some(t) = self.thumbs.named.get(&key) {
            return t.id();
        }
        let text = Text {
            text: "文字".into(),
            font: self.fonts.default_family().to_owned(),
            weight: 900,
            size: 54.0,
            fill: Fill::Solid(Color::rgb(ink.r(), ink.g(), ink.b())),
            align: Align::Center,
            line_height: 1.0,
            bones,
            ..Default::default()
        };
        let mut l = Layer::new(900, Content::Text(text));
        (l.xf, l.effects) = (Xf::at(72.0, 9.0), fx.clone());
        let mut d = Document::new("", 144, 76, None);
        d.screens[0].layers.push(l);
        let s = Renderer::new(self.fonts.clone()).scenes(&d).remove(0);
        let t = ui.ctx().load_texture("ornament", ColorImage::from_rgba_unmultiplied([144, 76], &s.flatten()), TextureOptions::LINEAR);
        let id = t.id();
        self.thumbs.named.insert(key, t);
        id
    }
}

fn start_count(k: FacetKind) -> u8 {
    match k {
        FacetKind::Fold => 4,
        FacetKind::Stripe => 7,
        _ => 1,
    }
}

fn inline_props(ui: &mut Ui, t: &mut Tab, i: Inline) {
    let mut set = |key: &str, g: &dyn Fn(&mut Inline)| t.edit_sel("内側の線", Some(key), |l| l.effects.inline.iter_mut().for_each(g));
    if let Some(n) = seg(ui, &[("1本", ""), ("2本", ""), ("3本", "")], i.count.clamp(1, 3) as usize - 1, None) {
        set("inline count", &|i| i.count = n as u8 + 1);
    }
    if let Some(v) = Bar::new("内側の線の太さ", 0.5..=(i.width * 2.0).max(12.0).round(), "px").step(0.5).show(ui, i.width) {
        set("inline width", &|i| i.width = v.clamp(0.1, 200.0));
    }
    if let Some(v) = Bar::new("縁からの間", 0.5..=(i.gap * 2.0).max(16.0).round(), "px").step(0.5).show(ui, i.gap) {
        set("inline gap", &|i| i.gap = v.clamp(0.0, 200.0));
    }
    ui.horizontal(|ui| {
        if chip(ui, &Fill::Solid(i.color), t.target == Target::Inline, "内側の線").clicked() {
            t.target = Target::Inline;
        }
    });
}

/// 色の組の見本。
fn set_box(ui: &mut Ui, name: &str, colors: &[u32]) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(46.0, 18.0), Sense::click());
    let w = r.width() / colors.len() as f32;
    for (i, c) in colors.iter().enumerate() {
        let [cr, g, b, _] = Color::hex(*c).0;
        ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(w * i as f32, 0.0), vec2(w, r.height())), 0.0, Color32::from_rgb(cr, g, b));
    }
    let p = pal(ui);
    ui.painter().rect_stroke(r, 2.0, Pen::new(1.0, if res.hovered() { p.acc } else { p.soft }), StrokeKind::Outside);
    let label = format!("色の組 {name}");
    res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    crate::widgets::tip(res, Tip { name: &label, help: "押すと、面の色をまとめて替えます", ..Default::default() }).clicked()
}

/// 見本帳の決まった組み方か。違えば、自分で決めた物なので、スタイルを替えても残す。
pub fn is_stock(b: &Bones) -> bool {
    *b == TAPE || gd_core::STYLES.iter().any(|s| s.bones.as_ref() == Some(b))
}
