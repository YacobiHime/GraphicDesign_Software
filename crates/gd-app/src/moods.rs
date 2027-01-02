//! 雰囲気のセット。人物の後ろと手前に置く飾りを、自分の絵に載せた見本から選ぶ。

use std::{collections::HashMap, sync::Arc};

use eframe::egui::{Color32, ColorImage, ComboBox, Rect as SRect, TextureHandle, TextureOptions, Ui, pos2, vec2};
use gd_core::{
    kurbo::{Affine, Point, Rect},
    *,
};
use gd_render::Renderer;

use crate::{
    App,
    library::Item,
    state::{Tab, Tool},
    widgets::*,
};

/// 雰囲気を置く時の選び方。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MoodWay {
    /// 0:絵から拾った色 1:セットの色 2:今の2色
    pub colors: usize,
    /// 0:両方 1:後ろだけ 2:手前だけ
    pub sides: usize,
    pub flow: Option<Flow>,
}

/// 飾りを前後に置く、中心の絵。
#[derive(Clone, Debug)]
struct Seat {
    /// 枠に入れた絵なら、その枠
    slot: Option<Id>,
    /// 画面に直に並んでいる物
    top: Id,
    /// 周りが透明で、後ろが見えるか
    clear: bool,
    /// 枠が画面の一部なら、その場所。画面を1とした左上と幅と高さ
    area: Option<[f64; 4]>,
}
/// 見本を作るための、今の絵。
#[derive(Clone)]
struct Base {
    w: u32,
    h: u32,
    under: Arc<Vec<u8>>,
    who: Option<Arc<Vec<u8>>>,
    seat: Option<Seat>,
    colors: Option<[Color; 6]>,
    space: Space,
}

#[derive(Default)]
pub struct MoodTries {
    of: Option<(u64, Id, Document, Vec<Id>)>,
    base: Option<Base>,
    way: Option<(MoodWay, Color, Color)>,
    map: HashMap<u64, (TextureHandle, u32)>,
    turn: u32,
    left: usize,
}

const NO_BACK: &str = "絵に背景があるので、手前の飾りだけを置きます。人物だけの、背景が透明な絵なら、後ろにも敷けます。";

/// 初めから入っているセット。大きさは、置く時に画面へ合わせる。
pub fn stock() -> Vec<(String, &'static str, Item)> {
    let half = |k: &MoodKit, front| Craft { make: Make::Mood(k.half(front)), seed: 1, at: Xf::default(), w: 1000.0, h: 1000.0, colors: k.colors.to_vec() };
    moods().iter().map(|k| (k.name.into(), k.group, Item::Mood([false, true].map(|f| half(k, f)).to_vec()))).collect()
}

fn mood(l: &Layer) -> Option<&Mood> {
    if let Make::Mood(m) = &l.craft()?.make { Some(m) } else { None }
}
/// 画面に置いた雰囲気のフォルダ。`(番号, 手前か)`
fn placed(s: &Screen) -> Vec<(Id, bool)> {
    let mut out = vec![];
    s.layers.iter().for_each(|l| l.visit(&mut |l| out.extend(mood(l).map(|m| (l.id, m.front)))));
    out
}
fn is_empty(c: &Craft) -> bool {
    matches!(&c.make, Make::Mood(m) if m.bits.is_empty())
}
/// フォルダ`id`の飾りの箱から、画面の座標への変換。
fn box_to_screen(d: &Document, id: Id) -> Option<Affine> {
    let up: Affine = d.ancestors(id).iter().filter_map(|&i| d.layer(i)).fold(Affine::IDENTITY, |m, l| m * l.xf.affine());
    let l = d.layer(id)?;
    Some(up * l.xf.affine() * l.craft()?.at.affine())
}
/// 画面を1とした楕円を、別の箱を1とした楕円に直す。`m`は箱から画面への変換。
fn into_box(e: [f64; 4], screen: [f64; 2], m: Affine, size: [f64; 2]) -> [f64; 4] {
    let back = m.inverse();
    let c = back * Point::new(e[0] * screen[0], e[1] * screen[1]);
    let k = back.as_coeffs();
    [c.x / size[0], c.y / size[1], e[2] * screen[0] * k[0].hypot(k[1]) / size[0], e[3] * screen[1] * k[2].hypot(k[3]) / size[1]]
}
fn space_in(s: &Space, screen: [f64; 2], m: Affine, size: [f64; 2]) -> Space {
    let f = |e: [f64; 4]| into_box(e, screen, m, size);
    Space { face: s.face.map(f), person: s.person.map(f) }
}

/// 飾りを、画面の一部に置く。`r`は、画面を1とした左上と幅と高さ。
fn frame(c: &mut Craft, r: [f64; 4], [w, h]: [f64; 2]) {
    let (at, size) = ([r[0] * w, r[1] * h], [r[2] * w, r[3] * h]);
    if let Make::Mood(m) = &mut c.make {
        m.space = space_in(&m.space, [w, h], Affine::translate((at[0], at[1])), size);
    }
    (c.at, c.w, c.h) = (Xf::at(at[0], at[1]), size[0], size[1]);
}

/// 絵の入った物か。飾りや効果は数えない。
fn has_picture(l: &Layer) -> bool {
    let mut any = false;
    l.visit(&mut |l| any |= matches!(l.content, Content::Image { .. }));
    any
}

/// 中心の絵と、その後ろの見た目を調べる。
fn look(t: &mut Tab, picked: &[Id]) -> Option<Base> {
    t.refresh();
    let s = t.doc.screen(t.screen)?;
    let scene = t.scene(t.screen)?;
    let (sw, sh) = (s.width as f64, s.height as f64);
    let list: Vec<(&Layer, Id)> = s
        .layers
        .iter()
        .filter(|l| l.visible && l.craft().is_none() && l.finish().is_none())
        .filter_map(|l| match l.slot() {
            Some(_) => Some((l, l.slot_picture()?.id)),
            None => has_picture(l).then_some((l, l.id)),
        })
        .collect();
    // 画面の中に収まっている枠の、場所と大きさ
    let area_of = |l: &Layer| {
        let (a, x) = l.slot()?;
        let r = (l.xf.affine() * a.xf.affine()).transform_rect_bbox(x.rect()).intersect(Rect::new(0.0, 0.0, sw, sh));
        (r.width() > 1.0 && r.height() > 1.0 && r.area() < sw * sh * 0.97).then(|| [r.x0 / sw, r.y0 / sh, r.width() / sw, r.height() / sh])
    };
    let mut best: Option<(f64, Seat, Vec<u8>, usize, Id)> = None;
    for (l, id) in list {
        let Some((w, h, px, _)) = scene.alone(id, 256) else { continue };
        let (w, h) = (w as usize, h as usize);
        let (mut ink, mut b) = (0.0, [w, h, 0, 0]);
        for (i, p) in px.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 12) {
            let (x, y) = (i % w, i / w);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            ink += p[3] as f64 / 255.0;
        }
        if ink <= 0.0 {
            continue;
        }
        let full = ((b[2] - b[0]) * (b[3] - b[1])) as f64;
        let clear = ink / full < 0.93;
        let share = ink / (w * h) as f64;
        // 透明付きで背の高い絵は、人物とみなす。ロゴのような横長の物は、後に回す
        let tall = (b[3] - b[1]) as f64 > h as f64 * 0.5;
        let mine = picked.iter().any(|p| *p == l.id || *p == id);
        let score = share * if clear && !tall { 0.3 } else { 1.0 } + if clear && tall && share > 0.1 { 1.0 } else { 0.0 } + if mine { 10.0 } else { 0.0 };
        if best.as_ref().is_none_or(|o| o.0 < score) {
            best = Some((score, Seat { slot: l.slot().map(|_| l.id), top: l.id, clear, area: area_of(l) }, px, w, id));
        }
    }
    let crafts: Vec<Id> = placed(s).into_iter().map(|p| p.0).collect();
    // 絵がまだない時は、一番大きな空の枠
    let empty = || {
        let area = |l: &Layer| l.slot().map_or(0.0, |(a, s)| (l.xf.affine() * a.xf.affine()).transform_rect_bbox(s.rect()).area());
        let l = s.layers.iter().filter(|l| l.visible && area(l) > sw * sh * 0.5).max_by(|a, b| area(a).total_cmp(&area(b)))?;
        Some(Seat { slot: Some(l.id), top: l.id, clear: true, area: area_of(l) })
    };
    let (seat, who, hidden, colors, space) = match best {
        Some((_, seat, px, w, id)) => {
            let space = if seat.clear { find_person(&px, w) } else { Space::default() };
            (Some(seat), Some(Arc::new(px)), Some(id), None, space)
        }
        None => (empty(), None, None, None::<[Color; 6]>, Space::default()),
    };
    let from = match &seat {
        Some(a) => s.layers.iter().position(|l| l.id == a.top)? + a.slot.is_some() as usize,
        None => lead(s),
    };
    let hide: Vec<Id> = s.layers[from..].iter().map(|l| l.id).chain(crafts).chain(hidden).collect();
    let (w, h, under, _) = scene.preview(&hide, 256);
    let colors = who.as_ref().and_then(|p| palette(p)).or(colors);
    Some(Base { w, h, under: Arc::new(under), who, seat, colors, space })
}
/// 画面の一番下にある、背景の枚数。
fn lead(s: &Screen) -> usize {
    let all = s.width as f64 * s.height as f64;
    s.layers.iter().take_while(|l| matches!(&l.content, Content::Shape(x) if l.xf.affine().transform_rect_bbox(x.rect()).area() >= all * 0.95)).count()
}

impl App {
    fn mood_base(&mut self) -> Option<Base> {
        let t = self.tabs.get_mut(self.cur)?;
        let tries = &mut self.thumbs.moods;
        if tries.of.as_ref().is_none_or(|(uid, s, d, sel)| *uid != t.uid || *s != t.screen || *sel != t.sel || *d != t.doc) {
            let new = look(t, &t.sel.clone());
            let same = match (&tries.base, &new) {
                (Some(a), Some(b)) => {
                    (a.w, a.h, &a.under, &a.who, a.space) == (b.w, b.h, &b.under, &b.who, b.space) && a.seat.as_ref().map(|s| s.clear) == b.seat.as_ref().map(|s| s.clear)
                }
                _ => false,
            };
            if !same {
                tries.turn += 1;
            }
            tries.base = new;
            tries.of = Some((t.uid, t.screen, t.doc.clone(), t.sel.clone()));
        }
        tries.base.clone()
    }
    fn mood_colors(&self, kit: &[Color], base: &Base) -> Vec<Color> {
        match self.mood.colors {
            0 => base.colors.map_or(kit.to_vec(), |c| c.to_vec()),
            1 => kit.to_vec(),
            _ => two_colors(self.color, self.color2).to_vec(),
        }
    }

    /// 雰囲気のページの上に出す、選び方。
    pub fn mood_ways(&mut self, ui: &mut Ui) {
        let w = Some(ui.available_width());
        if let Some(n) = seg(ui, &[("絵の色", "置いてある絵から色を拾う"), ("セットの色", "セットで決めた色を使う"), ("今の2色", "左下の2つの色を使う")], self.mood.colors, w)
        {
            self.mood.colors = n;
        }
        if let Some(n) = seg(ui, &[("後ろと手前", "人物をはさむ"), ("後ろだけ", "人物の後ろだけに置く"), ("手前だけ", "人物の手前だけに置く")], self.mood.sides, w)
        {
            self.mood.sides = n;
        }
        flow_box(ui, "mood flow", self.mood.flow).into_iter().for_each(|f| self.mood.flow = f);
        if !ui.input(|i| i.pointer.any_down()) || self.thumbs.moods.base.is_none() {
            self.mood_base();
        }
        let way = Some((self.mood, self.color, self.color2));
        let tries = &mut self.thumbs.moods;
        tries.left = 1;
        if tries.way != way && !ui.input(|i| i.pointer.any_down()) {
            tries.way = way;
            tries.turn += 1;
        }
        if tries.base.as_ref().is_some_and(|b| b.seat.as_ref().is_some_and(|s| !s.clear)) && self.mood.sides != 2 {
            note(ui, NO_BACK);
        }
    }

    /// 今の絵に載せた見本。1回の描画に1枚ずつ作る。
    pub fn mood_sample(&mut self, ui: &Ui, id: u64, list: &[Craft], r: SRect) {
        let Some(b) = self.thumbs.moods.base.clone() else { return };
        let turn = self.thumbs.moods.turn;
        if self.thumbs.moods.map.get(&id).is_none_or(|m| m.1 != turn) {
            if self.thumbs.moods.left > 0 {
                self.thumbs.moods.left -= 1;
                let img = self.try_mood(&b, list);
                let t = ui.ctx().load_texture("mood", img, TextureOptions::LINEAR);
                self.thumbs.moods.map.insert(id, (t, turn));
            }
            ui.ctx().request_repaint();
        }
        let Some((t, _)) = self.thumbs.moods.map.get(&id) else { return };
        // 顔が切れないよう、全体を収める
        let k = (r.width() / b.w as f32).min(r.height() / b.h as f32);
        let to = SRect::from_center_size(r.center(), vec2(b.w as f32, b.h as f32) * k);
        ui.painter().image(t.id(), to, SRect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    fn try_mood(&self, b: &Base, list: &[Craft]) -> ColorImage {
        let (w, h) = (b.w as f64, b.h as f64);
        let mut d = Document::new("", b.w, b.h, None);
        let image = |d: &mut Document, px: &Arc<Vec<u8>>| {
            let a = d.new_id();
            d.assets.insert(a, Arc::new(Asset { name: String::new(), width: b.w, height: b.h, cut: None, warp: None, origin: [0, 0], source: None, pixels: px.clone() }));
            Layer::new(d.new_id(), Content::Image { asset: a, nine: None })
        };
        let mut out = vec![image(&mut d, &b.under)];
        let clear = b.seat.as_ref().is_none_or(|s| s.clear);
        for front in [false, true] {
            if front {
                match &b.who {
                    Some(px) => out.push(image(&mut d, px)),
                    None => out.extend(crate::templates::stand_in(&mut d, w, h)),
                }
            }
            if (!front && !clear) || self.mood.sides == if front { 1 } else { 2 } {
                continue;
            }
            for c in list.iter().filter(|c| matches!(&c.make, Make::Mood(m) if m.front == front)) {
                let mut c = self.fitted(c, b, [w, h], b.space);
                if let Some(r) = b.seat.as_ref().and_then(|a| a.area).filter(|_| front) {
                    frame(&mut c, r, [w, h]);
                }
                out.push(c.folder(&mut d, "", ""));
            }
        }
        d.screens[0].layers = out;
        let s = Renderer::new(self.fonts.clone()).scenes(&d).remove(0);
        ColorImage::from_rgba_unmultiplied([b.w as usize, b.h as usize], &s.flatten())
    }
    /// 画面に合わせた飾り。
    fn fitted(&self, c: &Craft, b: &Base, [w, h]: [f64; 2], space: Space) -> Craft {
        let mut c = Craft { at: Xf::default(), w, h, colors: self.mood_colors(&c.colors, b), ..c.clone() };
        if let Make::Mood(m) = &mut c.make {
            (m.flow, m.space) = (self.mood.flow.or(m.flow), space);
        }
        c
    }

    /// 雰囲気を、今の画面に置く。前に置いた物とは入れ替わる。
    pub fn put_mood(&mut self, name: &str, list: &[Craft]) {
        let Some(b) = self.mood_base() else { return };
        let t = &self.tabs[self.cur];
        let Some(s) = t.doc.screen(t.screen).cloned() else { return };
        let size = [s.width as f64, s.height as f64];
        let clear = b.seat.as_ref().is_none_or(|a| a.clear);
        if !clear && self.mood.sides == 1 {
            return self.say("絵に背景があるので、後ろに置いても見えません。背景が透明な絵を使うか、「手前だけ」を選んでください".into());
        }
        let half = |front: bool| {
            let on = self.mood.sides != if front { 1 } else { 2 } && (front || clear);
            on.then(|| list.iter().find(|c| !is_empty(c) && matches!(&c.make, Make::Mood(m) if m.front == front)).map(|c| self.fitted(c, &b, size, b.space)))
        };
        let (back, front) = (half(false), half(true));
        if front.as_ref().is_none_or(Option::is_none) && back.as_ref().is_none_or(Option::is_none) {
            return self.say(format!("「{name}」には、手前に置く飾りがありません"));
        }
        let gone: Vec<Id> = placed(&s).into_iter().filter(|p| if p.1 { front.is_some() } else { back.is_some() }).map(|p| p.0).collect();
        let swapped = !gone.is_empty();
        let screen = s.id;
        let mut pick = None;
        let t = &mut self.tabs[self.cur];
        t.edit("雰囲気を付ける", None, |d| {
            gone.iter().for_each(|i| drop(d.remove(*i)));
            let index = |d: &Document, i: Id| d.place(i).map_or(0, |p| p.index);
            if let Some(Some(mut c)) = back {
                let place = match &b.seat {
                    Some(Seat { slot: Some(slot), .. }) => {
                        d.layer(*slot).and_then(|l| l.slot().map(|(a, x)| (l.xf.affine(), a.id, a.xf, [x.w, x.h]))).map(|(up, shape, xf, inner)| {
                            // 枠の中の、形と絵の間
                            let m = up * xf.affine();
                            if let Make::Mood(m2) = &mut c.make {
                                m2.space = space_in(&m2.space, size, m, inner);
                            }
                            (c.at, c.w, c.h) = (xf, inner[0], inner[1]);
                            (Place { screen, parent: Some(*slot), index: index(d, shape) + 1 }, true)
                        })
                    }
                    Some(a) => Some((Place { screen, parent: None, index: index(d, a.top) }, false)),
                    None => Some((Place { screen, parent: None, index: d.screen(screen).map_or(0, lead) }, false)),
                };
                if let Some((at, clip)) = place {
                    let mut l = c.folder(d, &format!("後ろの飾り（{name}）"), "");
                    if clip {
                        (l.clip, l.blend) = (true, BlendMode::Normal);
                    }
                    pick = Some(l.id);
                    d.insert(at, l);
                }
            }
            if let Some(Some(mut c)) = front {
                // 枠の中の人物なら、枠の外の文字に掛からないよう、枠の広さに置く
                if let Some(r) = b.seat.as_ref().and_then(|a| a.area) {
                    frame(&mut c, r, size);
                }
                let index = match (&b.seat, pick) {
                    (Some(a), _) => index(d, a.top) + 1,
                    (None, Some(p)) => index(d, p) + 1,
                    _ => d.screen(screen).map_or(0, lead),
                };
                let l = c.folder(d, &format!("手前の飾り（{name}）"), "");
                pick = Some(l.id);
                d.insert(Place { screen, parent: None, index }, l);
            }
        });
        t.inside = None;
        t.select(pick.into_iter().collect());
        self.set_tool(Tool::Select);
        let s = if swapped {
            format!("「{name}」に入れ替えました")
        } else {
            format!("「{name}」を置きました。量や並びは、右の「雰囲気のセット」で変えられます")
        };
        self.say(s);
    }

    /// 画面に置いた雰囲気を、見本帳に残す形にする。
    pub fn kept_mood(&self) -> Option<Item> {
        let t = self.tab()?;
        let s = t.doc.screen(t.screen)?;
        let list: Vec<Craft> = placed(s).into_iter().filter_map(|(i, _)| t.doc.layer(i)?.craft().cloned()).collect();
        (!list.is_empty()).then_some(Item::Mood(list))
    }

    /// 置いた後の設定。
    pub fn mood_props(&mut self, ui: &mut Ui, id: Id, m: &Mood) {
        let t = &mut self.tabs[self.cur];
        let put = |t: &mut Tab, key: &str, f: &dyn Fn(&mut Mood)| {
            let key = (!key.is_empty()).then(|| format!("mood {id} {key}"));
            t.edit("雰囲気を変える", key.as_deref(), |d| {
                d.remake(id, |c| {
                    if let Make::Mood(m) = &mut c.make {
                        f(m)
                    }
                })
            });
        };
        if let Some(v) = Bar::new("飾りの量", 0.0..=300.0, "%").show(ui, m.amount * 100.0) {
            put(t, "amount", &|m| m.amount = v / 100.0);
        }
        if let Some(v) = Bar::new("飾りの大きさ", 20.0..=300.0, "%").show(ui, m.size * 100.0) {
            put(t, "size", &|m| m.size = v / 100.0);
        }
        if let Some(f) = flow_box(ui, "mood set flow", m.flow) {
            put(t, "", &|m| m.flow = f);
        }
        if wide(ui, "囲んだ所を避ける").clicked() {
            self.avoid_region();
        }
        if m.space.face.is_some() && quiet(ui, "どこも避けない").clicked() {
            put(&mut self.tabs[self.cur], "", &|m| m.space.face = None);
        }
    }

    /// 範囲選択で囲んだ所に、飾りを重ねないようにする。
    fn avoid_region(&mut self) {
        let t = &mut self.tabs[self.cur];
        let Some(s) = t.doc.screen(t.screen).cloned() else { return };
        let Some(r) = &t.region else {
            self.set_tool(Tool::Region);
            return self.say("顔など、飾りを重ねたくない所を囲んでください。囲んだら、もう一度「囲んだ所を避ける」を押します".into());
        };
        let size = [s.width as f64, s.height as f64];
        let b: Rect = kurbo::Shape::bounding_box(&r.path) - s.origin();
        let e = [b.center().x / size[0], b.center().y / size[1], b.width() / 2.0 / size[0], b.height() / 2.0 / size[1]];
        let ids: Vec<Id> = placed(&s).into_iter().map(|p| p.0).collect();
        t.edit("囲んだ所を避ける", None, |d| {
            for id in ids {
                let Some(m) = box_to_screen(d, id) else { continue };
                d.remake(id, |c| {
                    let inner = [c.w, c.h];
                    if let Make::Mood(x) = &mut c.make {
                        x.space.face = Some(into_box(e, size, m, inner));
                    }
                });
            }
        });
        t.region = None;
        self.set_tool(Tool::Select);
        self.say("囲んだ所に、飾りが重ならないようにしました".into());
    }
}

/// 並べ方を選ぶ欄。変えた時だけ返す。
fn flow_box(ui: &mut Ui, id: &str, now: Option<Flow>) -> Option<Option<Flow>> {
    const LIST: [Option<Flow>; 7] = [None, Some(Flow::Corners), Some(Flow::Side), Some(Flow::Near), Some(Flow::Stream), Some(Flow::Around), Some(Flow::All)];
    let name = |f: Option<Flow>| f.map_or("おまかせ", Flow::name);
    let mut out = None;
    ComboBox::from_id_salt(id).width(ui.available_width()).height(260.0).selected_text(format!("並べ方：{}", name(now))).show_ui(ui, |ui| {
        for f in LIST {
            if ui.selectable_label(f == now, name(f)).clicked() && f != now {
                out = Some(f);
            }
        }
    });
    out
}
