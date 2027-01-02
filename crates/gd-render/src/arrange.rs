//! 並べ終えた画面の点検と、別の大きさへの並べ直し。文字の大きさが要るので、描く側に置く。

use gd_core::{
    kurbo::{Affine, Point, Rect, Vec2},
    *,
};

use crate::Renderer;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlawKind {
    /// 画面や、紙を切る線から、文字がはみ出す
    Out,
    /// 切る線や背の折り目に、文字が近い
    Near,
    /// 塗り足しに絵が届いていない
    Short,
    /// 画素が足りない
    Coarse,
    /// 縮めた時に読めない文字
    Small,
    /// 絵の入っていない枠
    Empty,
    /// 印刷する紙の色が決まっていない
    Clear,
    /// スタンプの大きさや余白が、決まりに合わない
    Stamp,
    /// 見本の文字のまま
    Sample,
}

/// 直した方がよい所。
#[derive(Clone, Debug, PartialEq)]
pub struct Flaw {
    pub kind: FlawKind,
    pub id: Option<Id>,
    /// 場所。画面の左上を(0, 0)とする
    pub at: Rect,
    pub text: String,
    /// これだけ動かせば直る
    pub by: Option<Vec2>,
}

/// 文字を切る線から離す幅（mm）
const SAFE: f64 = 3.0;
/// スマホの画面の幅。SNSの絵は、この幅で見られると考える
const PHONE: f64 = 390.0;
/// スタンプの大きさの上限と、縁に空ける幅
const STAMP: [f64; 3] = [370.0, 320.0, 10.0];

fn touches(a: Rect, b: Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}
fn inside(a: Rect, b: Rect, by: f64) -> bool {
    a.x0 >= b.x0 - by && a.y0 >= b.y0 - by && a.x1 <= b.x1 + by && a.y1 <= b.y1 + by
}

impl Renderer {
    /// 書き出す前に、直した方がよい所を探す。
    pub fn inspect(&mut self, doc: &Document, screen: Id) -> Vec<Flaw> {
        let Some(s) = doc.screen(screen) else { return vec![] };
        let o = s.origin();
        let all = Rect::new(0.0, 0.0, s.width as f64, s.height as f64);
        let trim = s.trim().map_or(all, |r| r - o);
        let mut out = vec![];
        if s.print.is_some() && s.background.is_none() {
            out.push(Flaw {
                kind: FlawKind::Clear, id: None, at: all, text: "背景が透明です。何も置いていない所は、紙の色のまま印刷されます".into(), by: None
            });
        }
        for l in s.layers.iter().filter(|l| l.visible) {
            self.inspect_layer(doc, s, l, all, trim, &mut out);
            self.inspect_edges(doc, s, l, all, trim, &mut out);
        }
        if s.stamp {
            self.inspect_stamp(doc, s, all, &mut out);
        }
        out.sort_by_key(|f| f.kind);
        out
    }

    fn inspect_layer(&mut self, doc: &Document, s: &Screen, l: &Layer, all: Rect, trim: Rect, out: &mut Vec<Flaw>) {
        if !l.visible {
            return;
        }
        let Some(b) = self.bounds(doc, l) else { return };
        if !touches(b, all) {
            return;
        }
        let flaw = |kind, text: String| Flaw { kind, id: Some(l.id), at: b, text, by: None };
        match &l.content {
            Content::Text(t) if !t.text.trim().is_empty() => {
                let name: String = t.text.lines().next().unwrap_or("").chars().take(12).collect();
                let size = t.size * l.xf.sy.abs();
                // 印刷は、切る線の3mm内側まで。画面は、端にぴったり付いた時だけ
                let (safe, what) = match s.print {
                    Some(p) => (trim.inset(-p.px(SAFE)), "紙を切る線"),
                    None => (all.inset(-all.width().min(all.height()) * 0.008), "画面の端"),
                };
                let fits = b.width() <= safe.width() && b.height() <= safe.height();
                let push = |p0: f64, p1: f64, a0: f64, a1: f64| {
                    if p0 < a0 {
                        (a0 - p0).ceil()
                    } else if p1 > a1 {
                        (a1 - p1).floor()
                    } else {
                        0.0
                    }
                };
                let by = fits.then(|| Vec2::new(push(b.x0, b.x1, safe.x0, safe.x1), push(b.y0, b.y1, safe.y0, safe.y1)));
                if !inside(b, trim, 1.0) {
                    out.push(Flaw { by, ..flaw(FlawKind::Out, format!("「{name}」が、{what}からはみ出しています")) });
                } else if !inside(b, safe, 0.5) {
                    out.push(Flaw { by, ..flaw(FlawKind::Near, format!("「{name}」が、{what}に近すぎます")) });
                } else if let Some(r) = s.spine().map(|r| r - s.origin()) {
                    let fold = [r.x0, r.x1].into_iter().any(|x| b.x0 < x && x < b.x1);
                    if fold {
                        out.push(flaw(FlawKind::Near, format!("「{name}」が、背の折り目にかかっています")));
                    }
                }
                match s.print {
                    Some(p) if size / p.dpi * 72.0 < 6.0 => out.push(flaw(FlawKind::Small, format!("「{name}」は{:.1}ptで、印刷すると読みにくい大きさです", size / p.dpi * 72.0))),
                    None if s.stamp && size < all.width() * 0.07 => out.push(flaw(FlawKind::Small, format!("「{name}」は、トークの画面で小さくて読めません"))),
                    None if !s.stamp && all.width() > PHONE && size * PHONE / all.width() < 8.5 => {
                        out.push(flaw(FlawKind::Small, format!("「{name}」は、スマホの幅に縮めると約{:.0}pxで、読みにくい大きさです", size * PHONE / all.width())))
                    }
                    _ => {}
                }
            }
            Content::Image { asset, nine: None } if doc.assets.contains_key(asset) => {
                let m = l.xf.affine().as_coeffs();
                let k = m[0].hypot(m[1]).max(m[2].hypot(m[3]));
                let (bad, text) = match s.print {
                    Some(p) => (p.dpi / k.max(1e-6) < 220.0, format!("絵が{:.0}dpiで、印刷すると粗く見えます。300dpi以上が目安です", p.dpi / k.max(1e-6))),
                    None => (k > 1.25, format!("絵を{k:.1}倍に広げています。ぼやけて見えます")),
                };
                // 分けたPSDの、いくつものレイヤーで同じことを言わない
                if bad && !out.iter().any(|f| f.kind == FlawKind::Coarse && f.text == text) {
                    out.push(flaw(FlawKind::Coarse, text));
                }
            }
            Content::Folder(_) => {
                if l.slot().is_some() && l.slot_picture().is_none() {
                    out.push(flaw(FlawKind::Empty, format!("「{}」に、絵が入っていません", doc.layer_name(l))));
                }
                l.children().iter().for_each(|c| self.inspect_layer(doc, s, c, all, trim, out));
            }
            _ => {}
        }
    }

    /// 切る線までしか届いていない絵や図形。
    fn inspect_edges(&mut self, doc: &Document, s: &Screen, l: &Layer, all: Rect, trim: Rect, out: &mut Vec<Flaw>) {
        let Some(p) = s.print.filter(|p| p.bleed > 0.0) else { return };
        if matches!(l.content, Content::Text(_)) || l.craft().is_some() {
            return;
        }
        let Some(b) = self.bounds(doc, l).filter(|b| touches(*b, all)) else { return };
        let (slack, near) = (p.px(0.3), p.px(1.0));
        let side = |edge: f64, cut: f64, end: f64| (edge - cut).abs() < near && (edge - end).abs() > slack;
        if side(b.x0, trim.x0, all.x0) || side(b.y0, trim.y0, all.y0) || side(b.x1, trim.x1, all.x1) || side(b.y1, trim.y1, all.y1) {
            let text = format!("「{}」が、塗り足しまで届いていません。切る時にずれると、白い線が出ます", doc.layer_name(l));
            out.push(Flaw { kind: FlawKind::Short, id: Some(l.id), at: b, text, by: None });
        }
    }

    fn inspect_stamp(&mut self, doc: &Document, s: &Screen, all: Rect, out: &mut Vec<Flaw>) {
        let mut add = |text: &str, at| out.push(Flaw { kind: FlawKind::Stamp, id: None, at, text: text.into(), by: None });
        if all.width() > STAMP[0] || all.height() > STAMP[1] {
            add("スタンプの画像は、横370px、縦320pxまでです", all);
        }
        if s.width % 2 + s.height % 2 > 0 {
            add("スタンプの幅と高さは、偶数にします", all);
        }
        if s.background.is_some() {
            add("スタンプの背景は、透明にします", all);
        }
        let ink = s.layers.iter().filter(|l| l.visible).filter_map(|l| self.bounds(doc, l)).reduce(|a, b| a.union(b));
        if let Some(b) = ink.filter(|_| all.width() > 240.0).filter(|b| !inside(*b, all.inset(-STAMP[2] * 0.7), 0.5)) {
            add("絵のまわりに、10pxくらいの余白を空けます", b.intersect(all));
        }
    }

    /// 画面`from`を、`to`の大きさに並べ直した画面を足す。元の画面は変わらない。
    pub fn refit(&mut self, doc: &mut Document, from: Id, to: Screen) -> Option<Id> {
        let s = doc.screen(from)?.clone();
        let (w, h, nw, nh) = (s.width as f64, s.height as f64, to.width as f64, to.height as f64);
        // 紙の仕上がりの外は、余白に数えない
        let inner = |s: &Screen| s.trim().map_or(Rect::new(0.0, 0.0, s.width as f64, s.height as f64), |r| r - s.origin());
        let (a, b) = (inner(&s), inner(&Screen { pos: [0, 0], ..to.clone() }));
        let small = (b.width() / a.width()).min(b.height() / a.height());
        let large = (nw / w).max(nh / h);

        // 一緒に動かす組。上に乗った文字と台を、離さない
        struct Group {
            ids: Vec<usize>,
            at: Rect,
        }
        let boxes: Vec<Option<Rect>> = s.layers.iter().map(|l| self.bounds(doc, l)).collect();
        let spans = |b: &Rect| (b.width() >= w * 0.95, b.height() >= h * 0.95);
        let mut groups: Vec<Group> = vec![];
        for (i, b) in boxes.iter().enumerate() {
            let Some(b) = b.filter(|b| spans(b) == (false, false) && s.layers[i].craft().is_none_or(|c| !fills(c))) else { continue };
            let mut ids = vec![i];
            let mut at = b;
            groups.retain(|g| {
                let c = at.intersect(g.at);
                let over = if touches(at, g.at) { c.area() / at.area().min(g.at.area()).max(1e-6) } else { 0.0 };
                if over > 0.55 {
                    ids.extend(&g.ids);
                    at = at.union(g.at);
                }
                over <= 0.55
            });
            groups.push(Group { ids, at });
        }
        let id = doc.new_id();
        let (background, guides) = (s.background, Guides::NONE);
        doc.screens.push(Screen { id, layers: vec![], background, guides, motion: None, cg: None, ..to });
        for (i, l) in s.layers.iter().enumerate() {
            let mut l = doc.duplicate(l);
            let new = l.id;
            let mut fit = false;
            let mut inner_crafts = vec![];
            let plain = |l: &Layer| l.xf.rot == 0.0 && matches!(&l.content, Content::Shape(s) if s.kind == ShapeKind::Rect);
            match boxes[i] {
                _ if l.craft().is_some_and(fills) => {
                    let was = l.craft().map(|c| (c.at, c.w, c.h));
                    l.transform(Point::ZERO, nw.min(nh) / w.min(h), 0.0);
                    if let Content::Folder(f) = &mut l.content
                        && let (Some(c), Some((at, cw, ch))) = (&mut f.craft, was)
                    {
                        (c.at, c.w, c.h) = (Xf { x: at.x * nw / w, y: at.y * nh / h, ..at }, cw * nw / w, ch * nh / h);
                    }
                    fit = true;
                }
                Some(b) if spans(&b) != (false, false) && l.slot().is_some() => {
                    // 枠は形だけを広げて、絵は枠に合わせ直す
                    let old = l.slot().map(|s| s.0.id);
                    if let Some(list) = l.children_mut() {
                        for c in list.iter_mut().filter(|c| Some(c.id) == old || c.craft().is_some() || matches!(c.content, Content::Shape(_))) {
                            if let Content::Shape(s) = &mut c.content {
                                (s.w, s.h) = (s.w * nw / w, s.h * nh / h);
                                (c.xf.x, c.xf.y) = (c.xf.x * nw / w, c.xf.y * nh / h);
                            }
                            if let Content::Folder(f) = &mut c.content
                                && let Some(k) = f.craft.as_mut().filter(|c| fills(c))
                            {
                                (k.at.x, k.at.y, k.w, k.h) = (k.at.x * nw / w, k.at.y * nh / h, k.w * nw / w, k.h * nh / h);
                                inner_crafts.push(c.id);
                            }
                        }
                    }
                    fit = true;
                }
                Some(b) if spans(&b) == (true, true) => {
                    if plain(&l) {
                        stretch(&mut l, nw / w, nh / h);
                    } else {
                        l.transform(b.center(), large, 0.0);
                        l.translate(Point::new(nw / 2.0, nh / 2.0) - b.center());
                    }
                }
                Some(b) if spans(&b) != (false, false) => {
                    // 端から端までの帯
                    let (wide, _) = spans(&b);
                    if plain(&l) {
                        stretch(&mut l, nw / w, nh / h);
                    } else {
                        let k = if wide { nw / w } else { nh / h };
                        l.transform(b.center(), k, 0.0);
                        let c = b.center();
                        l.translate(Point::new(c.x / w * nw, c.y / h * nh) - c);
                    }
                }
                Some(_) => {
                    let Some(g) = groups.iter().find(|g| g.ids.contains(&i)) else { continue };
                    // はみ出さない範囲で、画面の広さに合わせて少し大きくする
                    let even = (nw * nh / (w * h)).sqrt();
                    let most = (b.width() * 0.94 / g.at.width().max(1.0)).min(b.height() * 0.94 / g.at.height().max(1.0));
                    let k = (small * (even / small).powf(0.45)).min(most.max(small)).max(1e-3);
                    l.transform(g.at.center(), k, 0.0);
                    // 近い方の端からの空きの割合を保つ。左や右でそろえた物は、そろったままになる
                    let place = |p0: f64, p1: f64, a0: f64, a1: f64, b0: f64, b1: f64| {
                        let (near, far, half) = (p0 - a0, a1 - p1, (p1 - p0) * k / 2.0);
                        let scale = (b1 - b0) / (a1 - a0);
                        let c = if (near - far).abs() < (a1 - a0) * 0.02 {
                            (b0 + b1) / 2.0
                        } else if near < far {
                            b0 + near * scale + half
                        } else {
                            b1 - far * scale - half
                        };
                        if near.min(far) < 0.0 || half * 2.0 > b1 - b0 { c } else { c.clamp(b0 + half, b1 - half) }
                    };
                    let c = Point::new(place(g.at.x0, g.at.x1, a.x0, a.x1, b.x0, b.x1), place(g.at.y0, g.at.y1, a.y0, a.y1, b.y0, b.y1));
                    l.translate((c - g.at.center()).round());
                }
                None => l.translate(Vec2::ZERO),
            }
            doc.insert(Place { screen: id, parent: None, index: usize::MAX }, l);
            if fit {
                doc.fit_slot(new, true);
                aim(doc, new);
                inner_crafts.into_iter().chain([new]).for_each(|i| doc.remake(i, |_| {}));
            }
        }
        follow_person(doc, from, id);
        Some(id)
    }
}

/// 枠に合わせて切れる絵は、顔の所を残す。顔が分からない時は、上の方を多めに残す。
fn aim(doc: &mut Document, slot: Id) {
    let Some(l) = doc.layer(slot) else { return };
    let (Some((shape, s)), Some(p)) = (l.slot(), l.slot_picture()) else { return };
    let Some(a) = p.asset().and_then(|a| doc.assets.get(&a)).filter(|a| a.width > 0 && a.height > 0) else { return };
    let (aw, ah) = (a.width as usize, a.height as usize);
    let size = [aw as f64 * p.xf.sx / shape.xf.sx, ah as f64 * p.xf.sy / shape.xf.sy];
    let step = aw.max(ah).div_ceil(200);
    let small: Vec<u8> = (0..ah).step_by(step).flat_map(|y| (0..aw).step_by(step).flat_map(move |x| a.pixels[(y * aw + x) * 4..][..4].iter().copied())).collect();
    let clear = small.chunks_exact(4).filter(|p| p[3] < 128).count() * 4 * 20 > small.len();
    let face = clear.then(|| find_person(&small, aw.div_ceil(step)).face).flatten();
    let eye = face.map_or([0.5, 0.38], |f| [f[0], f[1]]);
    let room = [s.w, s.h];
    let by: [f64; 2] = std::array::from_fn(|i| {
        let over = size[i] - room[i];
        if over < room[i] * 0.02 { 0.0 } else { (room[i] * [0.5, 0.42][i] - eye[i] * size[i]).clamp(-over, 0.0) + over / 2.0 }
    });
    let m = shape.xf.affine();
    let d = m * Point::new(by[0], by[1]) - m * Point::ZERO;
    let id = p.id;
    doc.layer_mut(id).into_iter().for_each(|l| (l.xf.x, l.xf.y) = (l.xf.x + d.x, l.xf.y + d.y));
}

/// 一番大きな絵の、形と、置き方。
fn main_picture(doc: &Document, screen: Id) -> Option<(Affine, Rect)> {
    let mut best: Option<(f64, Affine, Rect)> = None;
    fn look(doc: &Document, l: &Layer, best: &mut Option<(f64, Affine, Rect)>) {
        if let Some(a) = l.asset().filter(|_| l.visible).and_then(|a| doc.assets.get(&a)) {
            let r = Rect::new(0.0, 0.0, a.width as f64, a.height as f64);
            let size = l.xf.affine().transform_rect_bbox(r).area();
            if best.as_ref().is_none_or(|b| b.0 < size) {
                *best = Some((size, l.xf.affine(), r));
            }
        }
        l.children().iter().filter(|_| l.visible && l.craft().is_none()).for_each(|c| look(doc, c, best));
    }
    doc.screen(screen)?.layers.iter().for_each(|l| look(doc, l, &mut best));
    best.filter(|b| b.0 > 0.0).map(|b| (b.1, b.2))
}
/// 並べ直して絵が動いた分だけ、飾りが避ける顔の場所も動かす。
fn follow_person(doc: &mut Document, from: Id, to: Id) {
    let (Some((a, ra)), Some((b, rb))) = (main_picture(doc, from), main_picture(doc, to)) else { return };
    if ra != rb {
        return;
    }
    let (Some(s), Some(n)) = (doc.screen(from), doc.screen(to)) else { return };
    let (old, new) = ([s.width as f64, s.height as f64], [n.width as f64, n.height as f64]);
    let m = b * a.inverse();
    let k = m.as_coeffs();
    let k = [k[0].hypot(k[1]), k[2].hypot(k[3])];
    let turn = |e: [f64; 4]| {
        let c = m * Point::new(e[0] * old[0], e[1] * old[1]);
        [c.x / new[0], c.y / new[1], e[2] * old[0] * k[0] / new[0], e[3] * old[1] * k[1] / new[1]]
    };
    let mut ids = vec![];
    n.layers.iter().for_each(|l| l.visit(&mut |l| ids.extend(l.craft().filter(|c| matches!(c.make, Make::Mood(_))).map(|_| l.id))));
    for id in ids {
        doc.remake(id, |c| {
            if let Make::Mood(m) = &mut c.make {
                m.space = Space { face: m.space.face.map(turn), person: m.space.person.map(turn) };
            }
        });
    }
}

/// 画面いっぱいに広がる飾りか。
fn fills(c: &Craft) -> bool {
    matches!(c.make, Make::Mood(_) | Make::Scatter(_))
}
fn stretch(l: &mut Layer, kx: f64, ky: f64) {
    if let Content::Shape(s) = &mut l.content {
        (s.w, s.h) = (s.w * kx, s.h * ky);
        (l.xf.x, l.xf.y) = (l.xf.x * kx, l.xf.y * ky);
    }
}
