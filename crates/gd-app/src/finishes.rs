//! 絵の効果。見本帳から掛ける、強さや色を直す、光の場所を動かす、線の色をなじませる。

use std::{collections::HashMap, sync::Arc};

use eframe::egui::{self, Color32, ColorImage, Painter, Pos2, Rect, Stroke as Pen, TextureHandle, TextureOptions, Ui, pos2};
use gd_core::{
    kurbo::{BezPath, Point, Shape as _},
    *,
};
use gd_render::Renderer;

use crate::{
    App,
    commands::Cmd,
    fills::fill_box,
    library::Page,
    state::{Target, Tool},
    theme::{icon, pal},
    widgets::*,
};

/// 今の絵で試した、効果の見本。
#[derive(Default)]
pub struct Tries {
    /// 元にした作品と画面と、隠した効果
    of: Option<(u64, Id, Document, Vec<Id>)>,
    base: Option<Base>,
    map: HashMap<u64, (TextureHandle, u32)>,
    turn: u32,
    /// この描画で、あと何枚作ってよいか
    left: usize,
}
#[derive(Clone)]
struct Base {
    w: u32,
    h: u32,
    px: Arc<Vec<u8>>,
    /// 見本での長さが、短い辺を1000pxとした時の何倍か
    k: f64,
}

/// 印の大きさ
const SPOT: f32 = 9.0;

impl App {
    /// 選んでいる効果。1枚か、効果だけをまとめたフォルダ。
    fn finish_unit(&self) -> Option<&Layer> {
        let l = self.tab()?.one()?;
        (l.finish().is_some() || is_set(l)).then_some(l)
    }

    /// 効果を掛ける。`swap`で、効果を選んでいれば、それと入れ替える。
    fn lay_finish(&mut self, name: &str, coats: &[Coat], swap: bool) {
        let old = self.finish_unit().filter(|_| swap).cloned();
        let t = &mut self.tabs[self.cur];
        let at = match old.as_ref().and_then(|l| t.doc.place(l.id)) {
            Some(p) => p,
            None => t.anchor(),
        };
        let Some(k) = t.doc.screen(at.screen).map(|s| s.width.min(s.height) as f64 / 1000.0) else { return };
        let mut new = 0;
        t.edit(&format!("効果「{name}」"), None, |d| {
            let mut list: Vec<Layer> = coats
                .iter()
                .map(|c| {
                    let mut f = c.finish.clone();
                    f.scale(k);
                    let mut l = Layer::new(d.new_id(), Content::Finish(f));
                    (l.name, l.blend, l.opacity) = (c.name.clone(), c.blend, c.opacity);
                    l
                })
                .collect();
            let mut l = if list.len() == 1 {
                list.remove(0)
            } else {
                let mut f = Layer::new(d.new_id(), Content::Folder(Folder { open: false, ..Folder::new(list) }));
                f.blend = BlendMode::PassThrough;
                f
            };
            l.name = name.into();
            if let Some(o) = old {
                // 掛ける相手と、消しゴムで外した所は、そのまま使う
                (l.clip, l.mask) = (o.clip, o.mask);
                d.remove(o.id);
            }
            new = l.id;
            d.insert(at, l);
        });
        t.select(vec![new]);
        t.history.seal();
        // 中だけで重ねるフォルダの中なら、そこにしか掛からない
        let only = t.doc.ancestors(new).into_iter().filter_map(|i| t.doc.layer(i)).find(|l| l.part().is_some() || l.blend != BlendMode::PassThrough).map(|l| t.doc.layer_name(l));
        match only {
            Some(n) => self.say(format!("「{name}」を掛けました。「{n}」の中だけに掛かります")),
            None => self.say(format!("「{name}」を、下にある絵の全体に掛けました。元の絵は変わりません")),
        }
    }
    pub fn put_finish(&mut self, name: &str, coats: &[Coat]) {
        self.lay_finish(name, coats, !self.pile);
    }
    pub fn add_finish(&mut self, kind: FinishKind) {
        self.lay_finish(kind.name(), &[coat_of(kind)], false);
    }

    /// 見本帳に残す形にした、選んでいる効果。
    pub fn kept_finish(&self) -> Option<Vec<Coat>> {
        let l = self.finish_unit()?;
        let t = self.tab()?;
        let s = t.doc.screen(t.doc.place(l.id)?.screen)?;
        let k = 1000.0 / s.width.min(s.height).max(1) as f64;
        let coat = |l: &Layer, by: f64| {
            let mut finish = l.finish()?.clone();
            finish.scale(k);
            Some(Coat { name: t.doc.layer_name(l), finish, blend: l.blend, opacity: l.opacity * by })
        };
        let list: Vec<Coat> =
            if l.is_folder() { l.children().iter().filter(|c| c.visible).filter_map(|c| coat(c, l.opacity)).collect() } else { coat(l, 1.0).into_iter().collect() };
        (!list.is_empty()).then_some(list)
    }

    /// 線の色を、下の塗りになじませる。線のすぐ上に、線だけに掛かる効果を足す。
    pub fn line_tone(&mut self) {
        if self.has_plain_back() {
            return self.say_with("紙の色が残っている絵です。先に、線だけを残してください".into(), "線だけを残す", Cmd::LineOnly);
        }
        let t = &mut self.tabs[self.cur];
        let Some((id, mut at)) = t.one().and_then(|l| Some((l.id, t.doc.place(l.id)?))) else { return };
        let list = match at.parent {
            Some(p) => t.doc.layer(p).map(Layer::children),
            None => t.doc.screen(at.screen).map(|s| &s.layers[..]),
        }
        .unwrap_or_default();
        // もう付いていれば、それを選ぶ
        if let Some(l) = list[at.index + 1..].iter().take_while(|l| l.clip).find(|l| l.finish().is_some_and(|f| f.kind == FinishKind::Trace)) {
            let l = l.id;
            t.select(vec![l]);
            return self.say("もう、下の塗りになじませてあります。右の「プロパティ」で直せます".into());
        }
        if at.parent.is_none() && !list[..at.index].iter().any(|l| l.visible) {
            return self.say("線の下に、塗りのレイヤーがありません。線と塗りが分かれている絵で使えます".into());
        }
        let Some(k) = t.doc.screen(at.screen).map(|s| s.width.min(s.height) as f64 / 1000.0) else { return };
        let mut f = Finish::new(FinishKind::Trace);
        f.scale(k.max(0.5));
        at.index += 1;
        let mut new = 0;
        t.edit("線の色をなじませる", None, |d| {
            // 線がほかの物で切り抜かれている時は、同じ下地に掛かってしまうので、線とまとめる
            let clipped = d.layer(id).is_some_and(|l| l.clip);
            new = d.new_id();
            let mut l = Layer::new(new, Content::Finish(f));
            l.clip = true;
            if clipped && let Some(mut line) = d.remove(id) {
                let name = d.layer_name(&line);
                line.clip = false;
                let folder = d.new_id();
                let mut g = Layer::new(folder, Content::Folder(Folder::new(vec![line, l])));
                (g.name, g.clip, g.blend) = (name, true, BlendMode::PassThrough);
                d.insert(Place { index: at.index - 1, ..at }, g);
            } else {
                d.insert(at, l);
            }
        });
        t.select(vec![new]);
        self.say("線の色を、下の塗りになじませました。塗りを直すと、線の色も変わります".into());
    }

    // ---- 見本帳

    pub fn finish_note(&self, ui: &mut Ui) {
        let s = match self.finish_unit() {
            Some(l) if !self.pile => format!("押すと、「{}」と入れ替わります。", self.tabs[self.cur].doc.layer_name(l).chars().take(10).collect::<String>()),
            _ => match self.tabs[self.cur].one() {
                Some(l) => format!("押すと、「{}」と、その下の絵に掛かります。", self.tabs[self.cur].doc.layer_name(l).chars().take(10).collect::<String>()),
                None => "押すと、絵の全体に掛かります。元の絵は変わりません。".into(),
            },
        };
        note(ui, &s);
    }
    /// 続けて押した時に、入れ替えるか、重ねるか。
    pub fn finish_mode(&mut self, ui: &mut Ui) {
        if self.finish_unit().is_some() && seg(ui, &[("入れ替える", "今の効果と入れ替える"), ("重ねる", "今の効果の上に重ねる")], self.pile as usize, None).is_some()
        {
            self.pile = !self.pile;
        }
    }

    /// 見本を試す絵を用意する。引いている間は作り直さない。
    pub fn start_tries(&mut self, ui: &Ui, pile: bool) {
        self.thumbs.tries.left = 3;
        if ui.input(|i| i.pointer.any_down()) && self.thumbs.tries.base.is_some() {
            return;
        }
        let hide: Vec<Id> = self.finish_unit().filter(|_| !pile).map(|l| l.id).into_iter().collect();
        let t = &mut self.tabs[self.cur];
        t.refresh();
        let tries = &mut self.thumbs.tries;
        if tries.of.as_ref().is_some_and(|(uid, s, d, h)| *uid == t.uid && *s == t.screen && *h == hide && *d == t.doc) {
            return;
        }
        let Some((s, scene)) = t.doc.screen(t.screen).zip(t.scene(t.screen)) else { return };
        let mut any = false;
        s.layers.iter().filter(|l| l.visible).for_each(|l| l.visit(&mut |l| any |= !l.floats() && l.visible));
        let base = if any {
            let (w, h, px, unit) = scene.preview(&hide, 300);
            Base { w, h, px: Arc::new(px), k: s.width.min(s.height) as f64 / 1000.0 / unit as f64 }
        } else {
            landscape()
        };
        // 見本の絵が同じなら、作り直さない
        if tries.base.as_ref().is_none_or(|b| (b.w, b.h) != (base.w, base.h) || b.px != base.px) {
            tries.base = Some(base);
            tries.turn += 1;
        }
        tries.of = Some((t.uid, t.screen, t.doc.clone(), hide));
    }
    /// 今の絵で試した見本を描く。1回の描画に数枚ずつ作る。
    pub fn finish_sample(&mut self, ui: &Ui, id: u64, coats: &[Coat], r: Rect) {
        let fonts = self.fonts.clone();
        let tries = &mut self.thumbs.tries;
        let Some(b) = tries.base.clone() else { return };
        if tries.map.get(&id).is_none_or(|m| m.1 != tries.turn) {
            if tries.left > 0 {
                tries.left -= 1;
                let img = attempt(&b, coats, fonts);
                match tries.map.get_mut(&id) {
                    Some((t, turn)) => {
                        t.set(img, TextureOptions::LINEAR);
                        *turn = tries.turn;
                    }
                    None => drop(tries.map.insert(id, (ui.ctx().load_texture("finish", img, TextureOptions::LINEAR), tries.turn))),
                }
            }
            ui.ctx().request_repaint();
        }
        let Some((t, _)) = tries.map.get(&id) else { return };
        // 見本の枠に合わせて、真ん中を切り出す
        let k = (b.w as f32 / r.width()).min(b.h as f32 / r.height());
        let (u, v) = (r.width() * k / b.w as f32 / 2.0, r.height() * k / b.h as f32 / 2.0);
        ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.5 - u, 0.5 - v), pos2(0.5 + u, 0.5 + v)), Color32::WHITE);
    }

    /// 今の絵に`k`を掛けた見本。
    pub fn try_process(&mut self, ui: &mut Ui, k: FinishKind) {
        // メニューからは、今の見た目の上に重ねる
        self.start_tries(ui, true);
        let Some(b) = &self.thumbs.tries.base else { return };
        let s = (230.0 / b.w as f32).min(230.0 / b.h as f32);
        let (r, _) = ui.allocate_exact_size(egui::vec2(b.w as f32, b.h as f32) * s, egui::Sense::hover());
        checker(ui.painter(), r, 8.0);
        // 見本帳の番号と重ならないようにする
        self.finish_sample(ui, (1 << 60) + k as u64, &[coat_of(k)], r);
        ui.set_max_width(r.width().max(200.0));
        note(ui, crate::lessons::about(k).0);
    }

    // ---- 設定の欄

    pub fn finish_thumb(&self, ui: &Ui, r: Rect, f: &Finish, ink: Color32) {
        ui.painter().rect_filled(r, 0.0, pal(ui).field);
        let mut top = r;
        if f.kind.has_color() {
            top.max.y -= 8.0;
            fill_box(ui, r.with_min_y(top.max.y), &f.fill);
        }
        icon(ui.painter(), "finish", top.center(), 18.0, ink);
    }

    pub fn finish_bar(&mut self, ui: &mut Ui, f: &Finish, run: &mut Option<Cmd>) {
        ui.label(egui::RichText::new(f.kind.name()).color(pal(ui).sub));
        if f.kind.has_color() && chip(ui, &f.fill, self.tabs[self.cur].target == Target::Fill, "効果").clicked() {
            self.tabs[self.cur].target = Target::Fill;
        }
        if let Some(v) = Bar::new("効果の強さ", 0.0..=100.0, "%").width(170.0).show(ui, f.power * 100.0) {
            self.set_finish("効果の強さ", "power", |f| f.power = (v / 100.0).clamp(0.0, 1.0));
        }
        if button(ui, "ほかの効果…").clicked() {
            *run = Some(Cmd::Book(Page::Finish));
        }
    }
    fn set_finish(&mut self, label: &str, key: &str, f: impl Fn(&mut Finish)) {
        self.tabs[self.cur].edit_sel(label, Some(key), |l| {
            if let Content::Finish(x) = &mut l.content {
                f(x)
            }
        });
    }

    pub fn finish_props(&mut self, ui: &mut Ui, l: &Layer, f: &Finish, run: &mut Option<Cmd>) {
        use FinishKind::*;
        type Set = fn(&mut Finish, f64);
        type Row = (&'static str, f64, f64, f64, &'static str, Set);
        let pro = self.set.pro;
        let k = f.kind;
        let book = section(ui, k.name(), Some("ほかの効果"), |ui| {
            let power: Row = ("強さ", f.power * 100.0, 0.0, 100.0, "%", |f, v| f.power = v / 100.0);
            let long = |name: &'static str, start: f64| -> Row { (name, f.size, 0.0, (f.size * 2.0).max(start).round(), "px", |f, v| f.size = v) };
            let mut rows: Vec<Row> = vec![power];
            match k {
                Tint => {
                    let a = f.adjust;
                    rows.push(("明るさ", a.brightness * 100.0, 40.0, 160.0, "%", |f, v| f.adjust.brightness = v / 100.0));
                    rows.push(("コントラスト", a.contrast * 100.0, 40.0, 160.0, "%", |f, v| f.adjust.contrast = v / 100.0));
                    rows.push(("あざやかさ", a.saturation * 100.0, 0.0, 200.0, "%", |f, v| f.adjust.saturation = v / 100.0));
                    if pro {
                        rows.push(("色相", a.hue, -180.0, 180.0, "°", |f, v| f.adjust.hue = v));
                    }
                }
                Map | Wash | Lut => {}
                Bloom => {
                    rows.push(long("光の広がり", 60.0));
                    rows.push(("光らせる明るさ", f.from * 100.0, 0.0, 100.0, "%以上", |f, v| f.from = v / 100.0));
                }
                Soft => rows.push(long("にじみの広がり", 60.0)),
                Shift => {
                    rows[0] = long("ずれの幅", 12.0);
                    rows.push(("ずれの向き", f.angle, -180.0, 180.0, "°", |f, v| f.angle = v));
                    if f.vary >= 0.5 {
                        rows.pop();
                    }
                    if f.way == 1 {
                        rows = vec![power];
                        let m = f.moves;
                        let r = (m.iter().flatten().fold(0.0f64, |a, v| a.max(v.abs())) * 2.0).max(30.0).round();
                        rows.push(("赤の横", m[0][0], -r, r, "px", |f, v| f.moves[0][0] = v));
                        rows.push(("赤の縦", m[0][1], -r, r, "px", |f, v| f.moves[0][1] = v));
                        rows.push(("緑の横", m[1][0], -r, r, "px", |f, v| f.moves[1][0] = v));
                        rows.push(("緑の縦", m[1][1], -r, r, "px", |f, v| f.moves[1][1] = v));
                        rows.push(("青の横", m[2][0], -r, r, "px", |f, v| f.moves[2][0] = v));
                        rows.push(("青の縦", m[2][1], -r, r, "px", |f, v| f.moves[2][1] = v));
                    }
                }
                Levels => {
                    rows.push(("黒にする明るさ", f.from * 100.0, 0.0, 100.0, "%", |f, v| f.from = v / 100.0));
                    rows.push(("真ん中の明るさ", f.size, 0.2, 4.0, "倍", |f, v| f.size = v));
                    rows.push(("白にする明るさ", f.vary * 100.0, 0.0, 100.0, "%", |f, v| f.vary = v / 100.0));
                }
                Curve | Invert => {}
                Mono => {
                    rows.push(("赤い所の明るさ", f.mix[0] * 100.0, -100.0, 200.0, "%", |f, v| f.mix[0] = v / 100.0));
                    rows.push(("緑の所の明るさ", f.mix[1] * 100.0, -100.0, 200.0, "%", |f, v| f.mix[1] = v / 100.0));
                    rows.push(("青い所の明るさ", f.mix[2] * 100.0, -100.0, 200.0, "%", |f, v| f.mix[2] = v / 100.0));
                }
                Thresh => {
                    if f.way == 0 {
                        rows.push(("境目の明るさ", f.from * 100.0, 0.0, 100.0, "%", |f, v| f.from = v / 100.0));
                    } else {
                        rows.push(("黒を増やす", f.from * 200.0 - 100.0, -100.0, 100.0, "%", |f, v| f.from = v / 200.0 + 0.5));
                    }
                    if f.way == 2 {
                        rows.push(long("むらの大きさ", 120.0));
                    }
                    rows.push(("境目のなめらかさ", f.soft * 100.0, 0.0, 100.0, "%", |f, v| f.soft = v / 100.0));
                }
                Post => {
                    rows.push(("段の数", f.size, 2.0, 16.0, "段", |f, v| f.size = v.round()));
                    rows.push(("粒で混ぜる", f.vary * 100.0, 0.0, 100.0, "%", |f, v| f.vary = v / 100.0));
                    rows.push(("境目のなめらかさ", f.soft * 100.0, 0.0, 100.0, "%", |f, v| f.soft = v / 100.0));
                }
                Dots => {
                    rows.push(("点の間", f.size, 2.0, (f.size * 2.0).max(40.0).round(), "px", |f, v| f.size = v));
                    rows.push(("並びの向き", f.angle, -90.0, 90.0, "°", |f, v| f.angle = v));
                }
                Mosaic => rows.push(("ますの大きさ", f.size, 2.0, (f.size * 2.0).max(80.0).round(), "px", |f, v| f.size = v)),
                Lines => {
                    rows.push(("線の太さ", f.size, 1.0, (f.size * 2.0).clamp(10.0, 40.0), "px", |f, v| f.size = v));
                    rows.push(("薄い線を拾う", 100.0 - f.from * 100.0, 0.0, 100.0, "%", |f, v| f.from = 1.0 - v / 100.0));
                    rows.push(("黒い所を残す", f.vary * 100.0, 0.0, 100.0, "%", |f, v| f.vary = v / 100.0));
                    rows.push(("線のやわらかさ", f.soft * 100.0, 0.0, 100.0, "%", |f, v| f.soft = v / 100.0));
                }
                Weight => rows.push(("変える太さ", f.size, 0.0, (f.size * 2.0).clamp(8.0, 40.0), "px", |f, v| f.size = v)),
                Clean => {
                    rows.push(("消すごみの大きさ", f.size, 1.0, (f.size * 2.0).clamp(24.0, 80.0), "pxまで", |f, v| f.size = v));
                    rows.push(("薄いごみも消す", 100.0 - f.from * 100.0, 0.0, 100.0, "%", |f, v| f.from = 1.0 - v / 100.0));
                }
                Blur => rows.push(long("ぼかしの広さ", 60.0)),
                Streak => {
                    rows.push(long("流れる長さ", 120.0));
                    rows.push(("流れる向き", f.angle, -180.0, 180.0, "°", |f, v| f.angle = v));
                }
                Burst => {
                    rows.push(("ぼかしの広さ", f.size * 100.0, 0.0, 100.0, "%", |f, v| f.size = v / 100.0));
                    rows.push(("中心に残す広さ", f.from * 100.0, 0.0, 100.0, "%", |f, v| f.from = v / 100.0));
                }
                Sharp => {
                    rows.push(("くっきりさせる量", f.vary * 100.0, 0.0, 100.0, "%", |f, v| f.vary = v / 100.0));
                    rows.push(("効かせる幅", f.size, 0.5, (f.size * 2.0).clamp(12.0, 60.0), "px", |f, v| f.size = v));
                    rows.push(("ざらつきを強めない", f.from * 100.0, 0.0, 100.0, "%", |f, v| f.from = v / 100.0));
                }
                Smooth => {
                    rows.push(("ならす広さ", f.size, 1.0, (f.size * 2.0).clamp(20.0, 60.0), "px", |f, v| f.size = v));
                    rows.push(("輪郭を残す", f.from * 100.0, 0.0, 100.0, "%", |f, v| f.from = v / 100.0));
                }
                Paper => rows.push(("目の粗さ", f.size, 1.0, (f.size * 2.0).max(16.0), "px", |f, v| f.size = v)),
                Water => {
                    rows.push(("掛かる広さ", f.from * 100.0, 0.0, 100.0, "%", |f, v| f.from = v / 100.0));
                    rows.push(("にじみの大きさ", f.size, 40.0, (f.size * 2.0).max(600.0).round(), "px", |f, v| f.size = v));
                    rows.push(("縁の濃さ", f.vary * 100.0, 0.0, 100.0, "%", |f, v| f.vary = v / 100.0));
                    rows.push(("ざらつき", f.soft * 100.0, 0.0, 100.0, "%", |f, v| f.soft = v / 100.0));
                }
                Scan => {
                    rows.push(("線の間", f.size, 1.0, (f.size * 2.0).max(20.0), "px", |f, v| f.size = v));
                    rows.push(("線の濃さ", f.vary * 100.0, 0.0, 100.0, "%", |f, v| f.vary = v / 100.0));
                }
                Glitch => {
                    rows.push(long("ずれの幅", 120.0));
                    rows.push(("乱れる広さ", f.from * 100.0, 0.0, 100.0, "%", |f, v| f.from = v / 100.0));
                    rows.push(("色の変わり方", f.vary * 100.0, 0.0, 100.0, "%", |f, v| f.vary = v / 100.0));
                    rows.push(("四角い崩れ", f.soft * 100.0, 0.0, 100.0, "%", |f, v| f.soft = v / 100.0));
                }
                Grain => rows.push(("粒の大きさ", f.size, 0.5, (f.size * 2.0).max(6.0), "px", |f, v| f.size = v)),
                Edge => {
                    rows.push(("残す広さ", f.size * 100.0, 0.0, 150.0, "%", |f, v| f.size = v / 100.0));
                    rows.push(("ぼかし", f.from * 100.0, 1.0, 100.0, "%", |f, v| f.from = v / 100.0));
                }
                Rays => {
                    rows.push(("光の向き", f.angle, -180.0, 180.0, "°", |f, v| f.angle = v));
                    rows.push(("光の開き", f.from * 180.0, 4.0, 180.0, "°", |f, v| f.from = v / 180.0));
                    rows.push(("光の長さ", f.size * 100.0, 10.0, 300.0, "%", |f, v| f.size = v / 100.0));
                    rows.push(("筋のむら", f.vary * 100.0, 0.0, 100.0, "%", |f, v| f.vary = v / 100.0));
                }
                Flare => rows.push(("光の大きさ", f.size * 100.0, 5.0, 150.0, "%", |f, v| f.size = v / 100.0)),
                Trace => {
                    rows.push(("暗くする", f.from * 100.0, 0.0, 100.0, "%", |f, v| f.from = v / 100.0));
                    rows.push(("あざやかさ", f.vary * 100.0, 0.0, 100.0, "%", |f, v| f.vary = v / 100.0));
                    rows.push(long("色を取る広さ", 30.0));
                }
            }
            let ways: Vec<(&str, &str)> = k.ways().iter().map(|w| (*w, "")).collect();
            if k != Shift
                && !ways.is_empty()
                && let Some(n) = seg(ui, &ways, f.way as usize, None)
            {
                self.set_finish("やり方", "", |f| f.way = n as u32);
            }
            if k == Curve
                && let Some((name, key, new)) = self.curve_box(ui, &f.curves)
            {
                self.set_finish(&name, key.unwrap_or_default(), |f| f.curves.clone_from(&new));
            }
            if k == Dots && check(ui, "印刷の4色で刷る", f.vary >= 0.5) {
                let to = if f.vary >= 0.5 { 0.0 } else { 1.0 };
                self.set_finish("網点の色", "", |f| f.vary = to);
            }
            self.finish_colors(ui, l, f, run);
            for (name, now, lo, hi, unit, set) in rows {
                if let Some(v) = Bar::new(name, lo..=hi, unit).step(if hi <= 12.0 { 0.25 } else { 1.0 }).show(ui, now) {
                    self.set_finish(k.name(), name, |f| {
                        set(f, v);
                        *f = f.tidy();
                    });
                }
            }
            let ways = [("端ほど強く", "画面の端ほど強くずらす"), ("全体を同じだけ", "全体を同じ向きにずらす"), ("色ごとに", "赤・緑・青を別々にずらす")];
            let now = if f.way == 1 { 2 } else { (f.vary < 0.5) as usize };
            if k == Shift
                && let Some(n) = seg(ui, &ways, now, None)
            {
                self.set_finish("ずらし方", "", |f| {
                    if n < 2 {
                        (f.way, f.vary) = (0, if n == 0 { 1.0 } else { 0.0 });
                    } else {
                        f.way = 1;
                        // 初めは、今の見た目に近い所から始める
                        if f.moves == [[0.0; 2]; 3] {
                            let (s, c) = f.angle.to_radians().sin_cos();
                            let v = [f.size * c, f.size * s].map(|v| (v * 10.0).round() / 10.0);
                            f.moves = [v, [0.0; 2], v.map(|v| -v)];
                        }
                    }
                });
            }
            if k.has_seed() && wide(ui, "並びを変える").clicked() {
                self.set_finish("並びを変える", "", |f| f.seed = f.seed.wrapping_add(1) % 1000);
            }
            if k == Wash {
                let ways = [BlendMode::Screen, BlendMode::Multiply, BlendMode::Normal];
                let now = ways.iter().position(|&b| b == l.blend).unwrap_or(9);
                let list = [("光にする", "下の絵を明るくしながら重ねる"), ("影にする", "下の絵を暗くしながら重ねる"), ("そのまま", "選んだ色を、そのまま重ねる")];
                if let Some(i) = seg(ui, &list, now, None) {
                    self.tabs[self.cur].edit_sel("色の重ね方", None, |l| l.blend = ways[i]);
                }
            }
            match k {
                Thresh => note(
                    ui,
                    match f.way {
                        0 => "境目より暗い所を黒、明るい所を白にします。",
                        1 => "絵全体の明るさから、境目を決めています。",
                        _ => "周りの明るさと比べるので、紙の影やむらがあっても、線だけが残ります。",
                    },
                ),
                Lines => note(ui, "色の付いた絵や写真から、輪郭を取り出します。白い紙に描いた線画には「絵の線だけを残す」の方が、きれいに残ります。"),
                Clean => note(ui, "周りからはっきり浮いた、小さな点だけを消します。線はそのまま残ります。"),
                Water | Glitch => note(ui, "顔など、掛けたくない所は、このまま消しゴムでなぞると外せます。"),
                Burst => note(ui, "キャンバスの丸い印を引くと、中心を動かせます。"),
                Edge | Flare | Rays => note(ui, "キャンバスの丸い印を引くと、場所を動かせます。"),
                Trace => note(ui, "下の塗りの色を取って、線を染めます。塗りを直すと、線の色も変わります。"),
                Map => note(ui, "左が暗い所、右が明るい所の色です。"),
                Lut => note(ui, "読み込んだ表のとおりに、色を置き換えています。"),
                _ => {}
            }
        });
        if book {
            *run = Some(Cmd::Book(Page::Finish));
        }
        self.stack_box(ui, Some(l.id));
        section(ui, "掛ける所", None, |ui| {
            if k == Trace {
                return note(ui, "すぐ下の線だけに掛かっています。");
            }
            let t = &self.tabs[self.cur];
            let below = t.doc.place(l.id).and_then(|p| {
                let list = p.parent.map_or_else(|| t.doc.screen(p.screen).map(|s| &s.layers[..]), |i| t.doc.layer(i).map(Layer::children))?;
                list[..p.index].iter().rev().find(|b| !b.clip && b.finish().is_none()).map(|b| t.doc.layer_name(b))
            });
            if let Some(n) = &below
                && check(ui, &format!("「{}」だけに掛ける", n.chars().take(12).collect::<String>()), l.clip)
            {
                *run = Some(Cmd::Clip);
            }
            note(ui, "このレイヤーより下の絵に掛かります。一部だけ外したい時は、このレイヤーを選んだまま、消しゴムで消してください。");
            if self.enabled(Cmd::Restore) && wide(ui, "消した部分を元に戻す").clicked() {
                *run = Some(Cmd::Restore);
            }
        });
    }

    /// 効果の色。
    fn finish_colors(&mut self, ui: &mut Ui, l: &Layer, f: &Finish, run: &mut Option<Cmd>) {
        let plain = f.kind == FinishKind::Water && f.way == 0 || f.kind == FinishKind::Dots && f.vary >= 0.5;
        if !f.kind.has_color() || plain {
            return;
        }
        let sub = pal(ui).sub;
        let mut pick = None;
        let now = self.tabs[self.cur].target;
        match (f.kind, &f.fill) {
            (FinishKind::Map | FinishKind::Water, _) => self.ramp_box(ui, &f.fill),
            (k, Fill::Gradient { a, b, .. }) if k.has_two() => {
                let tint = k == FinishKind::Tint;
                ui.horizontal(|ui| {
                    for (target, c, name) in [(Target::Fill, a, if tint { "影" } else { "黒い所" }), (Target::Fill2, b, if tint { "光" } else { "白い所" })] {
                        if chip(ui, &Fill::Solid(*c), now == target, name).clicked() {
                            pick = Some(target);
                        }
                        ui.label(
                            egui::RichText::new(match name {
                                "影" => "暗い所",
                                "光" => "明るい所",
                                n => n,
                            })
                            .color(sub),
                        );
                    }
                });
                let clear = b.0[3] == 0;
                if !tint && check(ui, "白い所を透明にする", clear) {
                    self.set_finish("白い所を透明にする", "", |f| {
                        if let Fill::Gradient { b, .. } = &mut f.fill {
                            b.0[3] = if clear { 255 } else { 0 };
                        }
                    });
                }
            }
            (FinishKind::Wash, _) => match f.fade() {
                Some((c, reach, angle)) => {
                    ui.horizontal(|ui| {
                        if chip(ui, &Fill::Solid(c), now == Target::Fill, "重ねる").clicked() {
                            pick = Some(Target::Fill);
                        }
                        ui.label(egui::RichText::new("色").color(sub));
                    });
                    if let Some(v) = Bar::new("届く所", 5.0..=98.0, "%").show(ui, reach * 100.0) {
                        self.set_finish("色を重ねる", "reach", |f| f.set_fade(c, v / 100.0, angle));
                    }
                    if let Some(v) = Bar::new("向き", -180.0..=180.0, "°").show(ui, angle) {
                        self.set_finish("色を重ねる", "angle", |f| f.set_fade(c, reach, v));
                    }
                }
                None => {
                    self.ramp_box(ui, &f.fill);
                    if let Fill::Gradient { angle, .. } = f.fill
                        && let Some(v) = Bar::new("向き", -180.0..=180.0, "°").show(ui, angle)
                    {
                        self.set_finish("色を重ねる", "angle", |f| {
                            if let Fill::Gradient { angle, .. } = &mut f.fill {
                                *angle = v
                            }
                        });
                    }
                }
            },
            _ => {
                ui.horizontal(|ui| {
                    if chip(ui, &f.fill, now == Target::Fill, if f.kind == FinishKind::Edge { "端" } else { "光" }).clicked() {
                        pick = Some(Target::Fill);
                    }
                    ui.label(egui::RichText::new("色").color(sub));
                });
            }
        }
        if matches!(f.kind, FinishKind::Map | FinishKind::Wash | FinishKind::Water) && quiet(ui, "グラデーションの見本から選ぶ").clicked() {
            *run = Some(Cmd::Book(Page::Ramp));
        }
        if let Some(t) = pick.filter(|t| t.get(l).is_some()) {
            self.tabs[self.cur].target = t;
        }
    }

    /// 効果だけをまとめたフォルダの欄。
    pub fn set_props(&mut self, ui: &mut Ui, l: &Layer, run: &mut Option<Cmd>) {
        if !is_set(l) {
            return;
        }
        let book = section(ui, "ひと組の効果", Some("ほかの効果"), |ui| {
            if let Some(v) = Bar::new("全体の強さ", 0.0..=100.0, "%").show(ui, l.opacity * 100.0) {
                self.tabs[self.cur].edit_sel("効果の強さ", Some("opacity"), |l| l.opacity = (v / 100.0).clamp(0.0, 1.0));
            }
            let mut next = None;
            for c in l.children().iter().rev() {
                ui.horizontal(|ui| {
                    let mut on = c.visible;
                    let name = self.tabs[self.cur].doc.layer_name(c);
                    if ui.checkbox(&mut on, &name).changed() {
                        self.tabs[self.cur].edit(if on { "表示する" } else { "隠す" }, None, |d| d.layer_mut(c.id).into_iter().for_each(|l| l.visible = on));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if quiet(ui, "直す").on_hover_text(format!("「{name}」の強さや色を直す")).clicked() {
                            next = Some(c.id);
                        }
                    });
                });
            }
            if let Some(i) = next {
                self.tabs[self.cur].set_open(l.id, true);
                self.tabs[self.cur].select(vec![i]);
            }
        });
        if book {
            *run = Some(Cmd::Book(Page::Finish));
        }
    }

    // ---- 光の場所

    /// 印の、作業台での場所。`(番号, 中心, 向きの印)`
    fn spot_place(&self) -> Option<(Id, Point, Option<Point>)> {
        let t = self.tab()?;
        let l = t.one().filter(|l| l.visible && self.tool == Tool::Select && t.typing.is_none())?;
        let f = l.finish().filter(|f| f.kind.has_spot())?;
        if t.is_locked(l.id) || t.is_hidden(l.id) {
            return None;
        }
        let s = t.doc.screen(t.doc.place(l.id)?.screen)?;
        let (w, h) = (s.width as f64, s.height as f64);
        let c = Point::new(f.at[0] * w, f.at[1] * h) + s.origin();
        let a = f.angle.to_radians();
        let way = (f.kind == FinishKind::Rays).then(|| c + kurbo::Vec2::new(-a.sin(), a.cos()) * h.hypot(w) * 0.45);
        Some((l.id, c, way))
    }
    /// 画面での印。見えない所にある時は、キャンバスの端に出す。
    fn spot_marks(&self) -> Option<(Id, [(Pos2, Point); 2], bool)> {
        let (id, c, way) = self.spot_place()?;
        let v = self.tab()?.view;
        let area = self.work.shrink(18.0);
        let put = |p: Point| (if area.is_positive() { area.clamp(v.to_screen(p)) } else { v.to_screen(p) }, p);
        Some((id, [put(c), put(way.unwrap_or(c))], way.is_some()))
    }
    /// 押した所の印。`(番号, 向きの印か, 本当の場所)`
    pub fn spot_at(&self, pos: Pos2) -> Option<(Id, bool, Point)> {
        let (id, [c, w], way) = self.spot_marks()?;
        if c.0.distance(pos) < SPOT + 4.0 {
            return Some((id, false, c.1));
        }
        (way && w.0.distance(pos) < SPOT + 4.0).then_some((id, true, w.1))
    }
    pub fn spot_overlay(&self, q: &Painter) {
        let Some((_, [c, w], way)) = self.spot_marks() else { return };
        let (dark, acc) = (Color32::from_black_alpha(150), Color32::from_rgb(255, 196, 64));
        if way {
            q.line_segment([c.0, w.0], Pen::new(3.5, dark));
            q.line_segment([c.0, w.0], Pen::new(1.6, acc));
            q.circle(w.0, SPOT - 2.0, Color32::WHITE, Pen::new(2.0, acc));
        }
        q.circle(c.0, SPOT, acc, Pen::new(2.0, Color32::WHITE));
        q.circle_stroke(c.0, SPOT + 1.5, Pen::new(1.2, dark));
        icon(q, "sun", c.0, 14.0, Color32::from_rgb(70, 44, 0));
    }
}

/// 初めの設定で掛ける1枚
fn coat_of(kind: FinishKind) -> Coat {
    Coat { name: kind.name().into(), finish: Finish::new(kind), blend: kind.blend(), opacity: 1.0 }
}

/// 効果だけをまとめたフォルダか。
pub fn is_set(l: &Layer) -> bool {
    l.is_folder() && l.part().is_none() && !l.children().is_empty() && l.children().iter().all(|c| c.finish().is_some())
}

/// 光の中心か向きを、作業台の点`p`に合わせる。
pub fn move_spot(d: &mut Document, id: Id, way: bool, p: Point, shift: bool) {
    let Some(s) = d.place(id).and_then(|p| d.screen(p.screen)) else { return };
    let (w, h, p) = (s.width as f64, s.height as f64, p - s.origin());
    let Some(Content::Finish(f)) = d.layer_mut(id).map(|l| &mut l.content) else { return };
    if way {
        let v = p - Point::new(f.at[0] * w, f.at[1] * h);
        let a = (-v.x).atan2(v.y).to_degrees();
        f.angle = if shift { (a / 15.0).round() * 15.0 } else { a.round() };
    } else {
        f.at = [(p.x / w).clamp(-1.5, 2.5), (p.y / h).clamp(-1.5, 2.5)];
    }
}

/// 小さな絵に効果を掛ける。
fn attempt(b: &Base, coats: &[Coat], fonts: Arc<gd_text::Fonts>) -> ColorImage {
    let mut d = Document::new("", b.w, b.h, None);
    let a = d.new_id();
    d.assets.insert(a, Arc::new(Asset { name: String::new(), width: b.w, height: b.h, cut: None, warp: None, origin: [0, 0], source: None, pixels: b.px.clone() }));
    let mut list = vec![Layer::new(d.new_id(), Content::Image { asset: a, nine: None })];
    for c in coats {
        let mut f = c.finish.clone();
        f.scale(b.k);
        let mut l = Layer::new(d.new_id(), Content::Finish(f));
        (l.blend, l.opacity) = (c.blend, c.opacity);
        // 線の効果は、線画だけに掛かる物
        l.clip = c.finish.kind == FinishKind::Trace;
        list.push(l);
    }
    d.screens[0].layers = list;
    let s = Renderer::new(fonts).scenes(&d).remove(0);
    ColorImage::from_rgba_unmultiplied([b.w as usize, b.h as usize], &s.flatten())
}

/// 何も描いていない時に、見本を試す絵。
fn landscape() -> Base {
    let (w, h) = (300u32, 180u32);
    let c = Color::hex;
    let mut d = Document::new("", w, h, None);
    let list: [(&str, Fill); 8] = [
        ("M0 0H300V180H0Z", Fill::ramp(&[c(0x3f86d6), c(0x8cc4f0), c(0xe4f3fb)])),
        ("M24 60C18 42 48 36 57 45C63 24 96 24 102 43C120 39 132 54 123 63Z", Fill::Solid(c(0xffffff))),
        ("M0 118C48 84 90 100 126 110C168 82 228 82 270 108C284 96 292 98 300 104V180H0Z", Fill::grad(c(0x6f9fc0), c(0x9cc3cf))),
        ("M0 136C30 120 78 124 108 132C156 120 210 124 258 134C280 124 292 126 300 130V180H0Z", Fill::grad(c(0x3e7d58), c(0x5c9e63))),
        ("M186 108H246V156H186Z", Fill::Solid(c(0xf0dfc4))),
        ("M177 110L216 78L255 110Z", Fill::Solid(c(0xb5523f))),
        ("M197 122H212V138H197ZM222 122H237V138H222Z", Fill::Solid(c(0xfff3b0))),
        ("M0 154C90 142 210 144 300 154V180H0Z", Fill::grad(c(0x86bf66), c(0x4f8f4c))),
    ];
    for (path, fill) in list {
        let Ok(p) = BezPath::from_svg(path) else { continue };
        let o = p.bounding_box().origin();
        let mut l = Layer::new(d.new_id(), Content::Shape(Shape { fill, ..Shape::from_path(&p) }));
        l.xf = Xf::at(o.x, o.y);
        d.screens[0].layers.push(l);
    }
    let px = Renderer::new(Arc::new(gd_text::Fonts::from_files::<&str>(&[]))).scenes(&d).remove(0).flatten();
    Base { w, h, px: Arc::new(px), k: h as f64 / 1000.0 }
}
