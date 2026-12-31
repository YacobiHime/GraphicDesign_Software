//! ブラシの一覧。最初からある物と、見本帳から選んで持ち替える操作。

use std::sync::Arc;

use eframe::egui::{self, Color32, ColorImage, Sense, Stroke as Pen, StrokeKind, Ui, pos2, vec2};
use gd_core::{
    Cells, Color, Content, Document, Layer,
    brush::{self, Mask, Nib, Stamp, Tip, Trace},
    kurbo::{Affine, Point, Rect},
};
use gd_render::{Renderer, nib_mask};
use serde::{Deserialize, Serialize};

use crate::{
    App,
    library::{Entry, Item, MINE, Page},
    state::{BRUSH_MAX, BrushSet, Tool},
    theme::{font, pal},
    widgets::{self, Bar, button, check, named, quiet, seg, tip},
};

/// 最初からあるブラシ。`(名前, まとまり, 設定)`
pub fn stock() -> Vec<(&'static str, &'static str, BrushSet)> {
    let pen = BrushSet::default();
    let s = Stamp::default();
    // 絵の具をのせる道具と、形を散らす道具
    let art = |size, nib, gap, flow| BrushSet { size, steady: 10.0, stamp: Some(Stamp { nib, gap, flow, ..s }), ..pen };
    let shapes = |size, nib, gap, scatter| BrushSet { size, steady: 0.0, by_size: false, stamp: Some(Stamp { nib, gap, scatter, spin: 1.0, vary: 0.5, ..s }), ..pen };
    let with = |b: BrushSet, f: &dyn Fn(&mut Stamp)| BrushSet {
        stamp: b.stamp.map(|mut s| {
            f(&mut s);
            s
        }),
        ..b
    };
    vec![
        ("ペン", "線", BrushSet { size: 8.0, steady: 50.0, ..pen }),
        ("鉛筆", "線", BrushSet { size: 7.0, opacity: 90.0, soft: 35.0, steady: 10.0, by_flow: true, grain: 85.0, ..pen }),
        ("筆ペン", "線", with(BrushSet { size: 26.0, steady: 40.0, ..art(26.0, Nib::Bristle, 0.03, 0.9) }, &|s| s.follow = true)),
        ("カリグラフィー", "線", with(BrushSet { steady: 40.0, by_size: false, ..art(24.0, Nib::Flat, 0.03, 1.0) }, &|s| s.angle = -40.0)),
        ("マーカー", "線", BrushSet { size: 34.0, opacity: 55.0, soft: 6.0, by_size: false, ..pen }),
        ("チョーク", "画材", with(BrushSet { grain: 55.0, ..art(30.0, Nib::Chalk, 0.12, 0.55) }, &|s| s.spin = 1.0)),
        ("木炭", "画材", with(BrushSet { by_flow: true, grain: 100.0, ..art(48.0, Nib::Chalk, 0.08, 0.45) }, &|s| (s.flat, s.angle, s.vary) = (0.45, -35.0, 0.2))),
        ("平筆", "画材", with(BrushSet { by_flow: true, by_size: false, ..art(56.0, Nib::Bristle, 0.02, 0.35) }, &|s| s.follow = true)),
        ("かすれ筆", "画材", with(BrushSet { grain: 90.0, by_size: false, ..art(64.0, Nib::Bristle, 0.03, 0.4) }, &|s| s.follow = true)),
        ("エアブラシ", "画材", BrushSet { size: 80.0, opacity: 60.0, soft: 100.0, steady: 0.0, by_size: false, by_flow: true, ..pen }),
        ("しぶき", "効果", with(shapes(90.0, Nib::Splatter, 0.45, 0.35), &|s| s.fade = 0.3)),
        ("粉雪", "効果", with(shapes(12.0, Nib::Round, 1.2, 3.0), &|s| (s.vary, s.fade, s.count) = (0.8, 0.5, 2))),
        ("光の粒", "効果", with(BrushSet { soft: 70.0, ..shapes(60.0, Nib::Round, 0.7, 1.0) }, &|s| (s.vary, s.fade) = (0.85, 0.8))),
        ("泡", "効果", with(shapes(50.0, Nib::Bubble, 0.8, 0.8), &|s| (s.vary, s.fade, s.spin) = (0.8, 0.3, 0.0))),
        ("星", "形", with(shapes(40.0, Nib::Star, 1.1, 0.6), &|s| s.vary = 0.6)),
        ("きらめき", "形", with(shapes(50.0, Nib::Sparkle, 1.0, 0.7), &|s| (s.spin, s.vary) = (0.0, 0.8))),
        ("ハート", "形", with(shapes(40.0, Nib::Heart, 1.1, 0.5), &|s| s.spin = 0.12)),
        ("花びら", "形", with(shapes(40.0, Nib::Petal, 1.1, 0.9), &|s| s.fade = 0.3)),
        ("木の葉", "形", with(shapes(46.0, Nib::Leaf, 0.7, 0.5), &|s| s.fade = 0.15)),
        ("雪の結晶", "形", with(shapes(46.0, Nib::Snow, 1.1, 0.6), &|s| s.fade = 0.3)),
    ]
}

/// 見本帳から選んだブラシ。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picked {
    pub name: String,
    pub set: BrushSet,
    /// 選んだ時の設定
    pub base: BrushSet,
}

impl crate::state::Settings {
    /// 手に持っているブラシや、覚えている設定が使っている、先端の絵。
    pub fn tips(&self) -> std::collections::BTreeSet<gd_core::Id> {
        let held = [&self.picked, &self.rub].into_iter().flatten().flat_map(|p| [p.set, p.base]);
        let kept = self.kept.values().flat_map(|k| [k.0, k.1]);
        held.chain(kept).filter_map(|b| if let Some(Stamp { nib: Nib::Image(id), .. }) = b.stamp { Some(id) } else { None }).collect()
    }
}

impl App {
    /// 形のあるペン先の、押し方と形。
    pub fn nib(&self, b: &BrushSet) -> Option<(Stamp, Arc<Mask>)> {
        let s = b.stamp?;
        let mask = match s.nib {
            Nib::Round => Arc::new(Mask::round(b.soft / 100.0)),
            Nib::Image(id) => {
                if let Some((_, m)) = self.nibs.borrow().iter().find(|(i, _)| *i == id) {
                    return Some((s, m.clone()));
                }
                let a = self.library.picture(self.dir.as_deref(), id)?;
                let px = a.pixels.chunks_exact(4).map(|p| p[3]).collect();
                let m = Arc::new(Mask::new(a.width as usize, a.height as usize, px));
                let mut nibs = self.nibs.borrow_mut();
                // 一覧を見て回っただけの物を、いつまでも持たない
                if nibs.len() >= 32 {
                    nibs.remove(0);
                }
                nibs.push((id, m.clone()));
                m
            }
            n => nib_mask(n)?,
        };
        Some((s, mask))
    }

    /// 見本帳のブラシに持ち替える。消しゴムを使っている時は、消しゴムの形にする。
    pub fn pick_brush(&mut self, name: &str, base: BrushSet) {
        let rub = self.tool == Tool::Eraser;
        let set = &mut self.set;
        let slot = if rub { &mut set.rub } else { &mut set.picked };
        // 前に使った時の大きさなどを覚えておく。sai2の道具と同じ
        if let Some(old) = slot.take() {
            if old.set == old.base {
                set.kept.remove(&old.name);
            } else {
                set.kept.insert(old.name, (old.base, old.set));
            }
        }
        let kept = set.kept.get(name).filter(|k| k.0 == base).map(|k| k.1);
        *slot = Some(Picked { name: name.into(), set: kept.unwrap_or(base), base });
        if rub {
            set.use_rub = true;
        } else {
            set.use_picked = true;
            self.set_tool(Tool::Brush);
        }
    }
    /// 今使っている、見本帳のブラシ。
    pub fn picked(&self) -> Option<&Picked> {
        match self.tool {
            Tool::Eraser => self.set.rub.as_ref().filter(|_| self.set.use_rub),
            _ => self.set.picked.as_ref().filter(|_| self.set.use_picked),
        }
    }

    /// 上のバーの、ブラシの選び方。
    pub fn brush_choice(&mut self, ui: &mut Ui) {
        let rub = self.tool == Tool::Eraser;
        let on = self.picked().is_some();
        let other = if rub { self.set.rub.clone() } else { self.set.picked.clone() };
        if !rub {
            let now = if on { usize::MAX } else { self.set.use_air as usize };
            if let Some(n) = seg(ui, &[("くっきり", "くっきりしたブラシ"), ("ふんわり", "ふんわりしたブラシ")], now, None) {
                (self.set.use_air, self.set.use_picked) = (n == 1, false);
            }
        } else if other.is_some() && seg(ui, &[("ふつう", "ふつうの消しゴム")], if on { usize::MAX } else { 0 }, None).is_some() {
            self.set.use_rub = false;
        }
        if let Some(b) = other {
            let p = pal(ui);
            let words = ui.painter().layout_no_wrap(b.name.clone(), font(13.0), if on { p.accink } else { p.ink });
            let (r, res) = ui.allocate_exact_size(vec2(words.size().x.min(120.0) + 58.0, 28.0), Sense::click());
            ui.painter().rect_filled(r, 5.0, if on { p.accbg } else { p.field });
            let line = egui::Rect::from_min_size(r.min + vec2(5.0, 3.0), vec2(42.0, 22.0));
            let tex = self.brush_line(ui, &b.set, line.size(), if on { p.accink } else { p.ink });
            ui.painter().image(tex, line, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            ui.painter().with_clip_rect(r.shrink(3.0).intersect(ui.clip_rect())).galley(pos2(line.right() + 5.0, r.center().y - words.size().y / 2.0), words, p.ink);
            if res.hovered() {
                ui.painter().rect_stroke(r, 5.0, Pen::new(1.0, p.acc), StrokeKind::Inside);
            }
            let label = format!("見本帳のブラシ {}", b.name);
            if tip(named(res, ui, on, &label), widgets::Tip::new(&label)).clicked() {
                if rub {
                    self.set.use_rub = true;
                } else {
                    self.set.use_picked = true;
                }
            }
        }
        if button(ui, "見本帳…").clicked() {
            self.toggle_book(Some(Page::Brush));
        }
    }

    /// 形のあるペン先の、くわしい設定。
    pub fn nib_props(&mut self, ui: &mut Ui) {
        let b = self.brush();
        if let Some(v) = Bar::new("紙のざらつき", 0.0..=100.0, "%").show(ui, b.grain) {
            self.brush_mut().grain = v.clamp(0.0, 100.0);
        }
        let pro = self.set.pro;
        if let Some(s) = &mut self.brush_mut().stamp {
            let mut bar = |name: &str, max: f64, v: &mut f64| {
                if let Some(n) = Bar::new(name, 0.0..=max, "%").show(ui, *v * 100.0) {
                    *v = (n / 100.0).max(0.0);
                }
            };
            bar("押す間隔", 300.0, &mut s.gap);
            bar("散らばり", 400.0, &mut s.scatter);
            if pro {
                bar("大きさのばらつき", 100.0, &mut s.vary);
                bar("向きのばらつき", 100.0, &mut s.spin);
                bar("濃さのばらつき", 100.0, &mut s.fade);
                bar("1回に押す濃さ", 100.0, &mut s.flow);
                if let Some(n) = Bar::new("向き", -180.0..=180.0, "°").show(ui, s.angle) {
                    s.angle = n;
                }
                if check(ui, "進む向きに合わせて回す", s.follow) {
                    s.follow = !s.follow;
                }
            }
            s.gap = s.gap.max(0.01);
        }
        if let Some(p) = self.picked().filter(|p| p.set != p.base)
            && quiet(ui, "選んだ時の設定に戻す").clicked()
        {
            *self.brush_mut() = p.base;
        }
    }

    /// 線の見本の絵。1つの設定につき、1回だけ描く。
    pub fn brush_line(&mut self, ui: &Ui, b: &BrushSet, size: eframe::egui::Vec2, ink: Color32) -> eframe::egui::TextureId {
        // 大きさや濃さを変えている間に作り直さないよう、先端の形だけで見分ける
        let look = BrushSet { size: 0.0, opacity: (b.opacity / 10.0).ceil() * 10.0, steady: 0.0, ..*b };
        let key = format!("brush {} {ink:?} {size:?} {:?}", serde_json::to_string(&look).unwrap_or_default(), self.stock_size(b));
        if let Some(t) = self.thumbs.named.get(&key) {
            return t.id();
        }
        let img = self.draw_line(b, [(size.x * 2.0) as u32, (size.y * 2.0) as u32], Color::rgb(ink.r(), ink.g(), ink.b()));
        let t = ui.ctx().load_texture("brush", img, eframe::egui::TextureOptions::LINEAR);
        let id = t.id();
        self.thumbs.named.insert(key, t);
        id
    }
    /// 見本の中での太さ。細い・ふつう・太いだけを見分ける
    fn stock_size(&self, b: &BrushSet) -> f64 {
        if b.size < 10.0 {
            0.16
        } else if b.size < 30.0 {
            0.34
        } else {
            0.5
        }
    }
    pub fn draw_line(&self, b: &BrushSet, [w, h]: [u32; 2], ink: Color) -> ColorImage {
        let (fw, fh) = (w as f64, h as f64);
        let nib = self.nib(b);
        // 散らばる物は、はみ出さない大きさにする
        let size = match &nib {
            Some((s, _)) if s.scatter > 0.0 => (fh * 0.95 / (1.0 + s.scatter * 1.1)).clamp(fh * 0.1, fh * 0.6),
            Some(_) => fh * self.stock_size(b).max(0.34) * 1.2,
            None => fh * self.stock_size(b),
        };
        let mut t = Trace::new(Affine::IDENTITY, b.soft / 100.0, 0.0, [0, 0, w as i32, h as i32]).on_paper(b.grain / 100.0, 1.0);
        if let Some((s, m)) = nib {
            t = t.stamped(s, m, 11);
        }
        let nib_spread = b.stamp.map_or(0.0, |s| s.scatter * 0.6);
        let swing = if b.stamp.is_some_and(|s| s.scatter > 0.0) { 0.1 } else { 0.2 };
        let edge = (size * (0.6 + nib_spread)).min(fw * 0.25);
        for i in 0..=48 {
            let k = i as f64 / 48.0;
            let force = (k * std::f64::consts::PI).sin().max(0.0).powf(0.6).max(0.12);
            let at = Point::new(edge + (fw - edge * 2.0) * k, fh / 2.0 - (k * std::f64::consts::TAU).sin() * fh * swing);
            t.push(Tip { at, size: size * if b.by_size { force } else { 1.0 }, flow: if b.by_flow { force } else { 1.0 } });
        }
        t.finish();
        let look_opacity = (b.opacity / 10.0).ceil() * 10.0;
        let blank = Cells::<4>::new(0);
        let mut out = blank.clone();
        t.apply(&blank, &mut out, brush::paint(ink, (look_opacity / 100.0) as f32));
        ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &out.flat([0, 0, w as i32, h as i32]))
    }

    /// 選んでいる物の形を、ブラシの先端にする。
    pub fn make_nib(&mut self) {
        let t = &mut self.tabs[self.cur];
        let Some(l) = t.one().cloned() else { return self.say("ブラシの先にしたい絵・図形・文字を、1つ選んでください".into()) };
        let name = t.doc.layer_name(&l);
        let Some((w, h, px)) = shape_of(&mut t.renderer, &t.doc, &l) else { return self.say("何も描かれていないので、ブラシの先にできません".into()) };
        let size = (w.max(h) as f64).clamp(8.0, BRUSH_MAX);
        let id = self.library.add_picture(&name, w, h, px);
        let stamp = Stamp { nib: Nib::Image(id), gap: 1.0, ..Default::default() };
        self.add_brush(&name, BrushSet { size, steady: 0.0, by_size: false, stamp: Some(stamp), ..Default::default() });
    }
    /// 見本帳に足して、持ち替える。
    pub fn add_brush(&mut self, name: &str, b: BrushSet) {
        let taken = |s: &str| self.library.entries.iter().any(|e| e.item.page() == Some(Page::Brush) && e.name == s);
        let name = std::iter::once(name.to_owned()).chain((2..).map(|n| format!("{name} {n}"))).find(|s| !taken(s)).unwrap_or_default();
        self.library.closed.remove(&format!("{:?} {MINE}", Page::Brush));
        let id = self.library.add(MINE, &name, Item::Brush(b));
        self.library.used(&Entry { id, name: name.clone(), group: MINE.into(), item: Item::Brush(b), from: None });
        if self.tool != Tool::Eraser {
            self.set_tool(Tool::Brush);
        }
        self.pick_brush(&name, b);
        self.say(format!("ブラシ「{name}」を見本帳に足して、持ち替えました。色は、今選んでいる色で描きます"));
    }
}

/// 1つのレイヤーの形を、先端に使う濃さの絵（黒のRGBA）にする。
fn shape_of(r: &mut Renderer, d: &Document, l: &Layer) -> Option<(u32, u32, Vec<u8>)> {
    const MOST: f64 = 512.0;
    let b = r.bounds(d, l)?;
    let mut one = Document { assets: d.assets.clone(), ..Document::new("", 16, 16, None) };
    one.screens[0].layers.push(Layer { clip: false, visible: true, opacity: 1.0, effects: Default::default(), ..l.clone() });
    let k = (MOST / b.width().max(b.height()).max(1.0)).min(1.0);
    if k < 1.0 {
        one.scale(k);
    }
    let area = Rect::new(b.x0 * k, b.y0 * k, b.x1 * k, b.y1 * k).expand();
    let area = [area.x0, area.y0, area.x1, area.y1].map(|v| v as i32);
    let (w, h) = ((area[2] - area[0]).max(1) as u32, (area[3] - area[1]).max(1) as u32);
    let px = Renderer::new(r.fonts.clone()).scenes(&one).first()?.cut([area[0], area[1], area[0] + w as i32, area[1] + h as i32]);
    // 透明な所のない絵は、黒い所ほど濃く描けるようにする。Photoshopのブラシの登録と同じ
    let full = matches!(l.content, Content::Image { .. }) && px.chunks_exact(4).all(|p| p[3] > 250);
    let ink = |p: &[u8]| if full { 255 - ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8) as u8 } else { p[3] };
    let out: Vec<u8> = px.chunks_exact(4).flat_map(|p| [0, 0, 0, ink(p)]).collect();
    out.chunks_exact(4).any(|p| p[3] > 8).then_some((w, h, out))
}
