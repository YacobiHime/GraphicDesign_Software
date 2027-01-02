//! UI素材の部品。部品1つが、作品の中の画面1つになる。足す、選ぶ、1つだけ書き出す、模様のつなぎ目を確かめる。

use std::sync::Arc;

use gd_core::{
    kurbo::{Point, Rect},
    work::{Kind, Mark, PieceKind},
    *,
};
use gd_render::Renderer;

use crate::{
    App,
    commands::{Cmd, look_scale},
    dialogs::{Dialog, ExportState},
    state::Tool,
    templates,
};

/// 見え方を確かめる機器の、画面の大きさ。
pub const DEVICES: [(&str, u32, u32); 3] = [("スマホ縦", 390, 844), ("タブレット", 820, 1180), ("PC", 1440, 900)];
/// 敷いた模様のフォルダの名前
const LAID: &str = "敷いた模様";

/// 模様の1ますを絵にして、画面いっぱいに敷く。前に敷いた物は入れ替える。
fn lay_pattern(d: &mut Document, s: &Screen, to: Id, fonts: &Arc<gd_text::Fonts>) {
    let Some((w, h)) = d.screen(to).map(|s| (s.width, s.height)) else { return };
    let one = Document { screens: vec![s.clone()], ..d.clone() };
    let px = Renderer::new(fonts.clone()).scenes(&one).remove(0).flatten();
    let same = d.screen(to).and_then(|t| t.layers.iter().find(|l| l.name == LAID)).cloned();
    if let Some(l) = &same {
        d.remove(l.id);
    }
    let a = d.new_id();
    d.assets.insert(a, Arc::new(Asset { name: s.name.clone(), width: s.width, height: s.height, origin: [0, 0], source: None, cut: None, warp: None, pixels: Arc::new(px) }));
    // 細かすぎる模様で、数が増えすぎないようにする
    let (nx, ny) = (w.div_ceil(s.width).min(40), h.div_ceil(s.height).min(40));
    let list = (0..nx * ny)
        .map(|i| Layer { xf: Xf::at((i % nx * s.width) as f64, (i / nx * s.height) as f64), ..Layer::new(d.new_id(), Content::Image { asset: a, nine: None }) })
        .collect();
    let l = Layer { name: LAID.into(), locked: true, ..Layer::new(d.new_id(), Content::Folder(Folder { open: false, ..Folder::new(list) })) };
    d.insert(Place { screen: to, parent: None, index: 0 }, l);
}

/// 画面の中で一番大きい、見えている図形（`text`なら文字）。線だけの飾りは数えない。
fn largest(s: &Screen, text: bool) -> Option<&Layer> {
    fn go<'a>(list: &'a [Layer], text: bool, best: &mut Option<(f64, &'a Layer)>) {
        for l in list.iter().filter(|l| l.visible) {
            let size = match &l.content {
                Content::Shape(s) if !text && s.line.is_none() => s.w * s.h,
                Content::Text(t) if text => t.size,
                _ => 0.0,
            };
            if size > best.map_or(0.0, |b| b.0) {
                *best = Some((size, l));
            }
            go(l.children(), text, best);
        }
    }
    let mut best = None;
    go(&s.layers, text, &mut best);
    best.map(|b| b.1)
}

/// 案内の窓に並べる、部品1つ。
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: Id,
    pub name: String,
    pub kind: PieceKind,
    /// 2つ目からの手順の印
    pub marks: Vec<Mark>,
    /// 書き出しまで終えたか
    pub done: bool,
}

/// 継ぎ目をなくす時に重ねる幅。絵の幅に対する割合
const OVERLAP: f64 = 0.16;

/// 絵の端を反対の端に重ねて混ぜ、並べてもつながる絵にする。重ねた分だけ小さくなる。
pub fn seamless(w: usize, h: usize, px: &[u8]) -> (usize, usize, Vec<u8>) {
    // 横に混ぜてから、縦横を入れ替えて、もう一度混ぜる
    fn sides(w: usize, h: usize, px: &[u8]) -> (usize, Vec<u8>) {
        let band = ((w as f64 * OVERLAP).round() as usize).clamp(1, (w / 2).max(1));
        let to = (w - band).max(1);
        let mut out = vec![0u8; to * h * 4];
        for (row, put) in px.chunks_exact(w * 4).zip(out.chunks_exact_mut(to * 4)) {
            for x in 0..to {
                let a = &row[x * 4..x * 4 + 4];
                let to_px = &mut put[x * 4..x * 4 + 4];
                if x >= band || to + x >= w {
                    to_px.copy_from_slice(a);
                    continue;
                }
                let b = &row[(to + x) * 4..(to + x) * 4 + 4];
                let t = (x as f32 + 0.5) / band as f32;
                let t = t * t * (3.0 - 2.0 * t);
                // 透明な所の色が混ざらないよう、濃さを掛けてから混ぜる
                let (ka, kb) = (a[3] as f32 * t, b[3] as f32 * (1.0 - t));
                let sum = ka + kb;
                for i in 0..3 {
                    to_px[i] = if sum > 0.0 { ((a[i] as f32 * ka + b[i] as f32 * kb) / sum).round() as u8 } else { 0 };
                }
                to_px[3] = sum.round() as u8;
            }
        }
        (to, out)
    }
    let turn = |w: usize, h: usize, px: &[u8]| {
        let mut out = vec![0u8; px.len()];
        (0..h).for_each(|y| (0..w).for_each(|x| out[(x * h + y) * 4..][..4].copy_from_slice(&px[(y * w + x) * 4..][..4])));
        out
    };
    let (w2, a) = sides(w, h, px);
    let (h2, b) = sides(h, w2, &turn(w2, h, &a));
    (w2, h2, turn(h2, w2, &b))
}

/// 柄の1ますが、ちょうど入る画面の大きさと、合わせた柄の大きさ。小さな柄は、何ますか並べる。
pub fn cell_of(tile: Tile, size: f64) -> (u32, u32, f64) {
    let r = tile.ratio();
    let mut best = (f64::MAX, 1, 1, size);
    let from = size.round().clamp(2.0, 2048.0) as u32;
    // 幅も高さも整数にならないと、継ぎ目に細い線が出る。近い大きさから探す
    for n in 1..=12u32 {
        for s in from.saturating_sub(from / 20).max(2)..=from + from / 20 + 1 {
            let (w, h) = ((s * n) as f64, s as f64 * r * n as f64);
            let off = (h - h.round()).abs();
            let small = (96.0 - w).max(0.0) / 96.0;
            let score = off * 8.0 + small + n as f64 * 0.01 + (s as f64 - size).abs() / size * 2.0;
            if score < best.0 {
                best = (score, s * n, h.round().max(1.0) as u32, s as f64);
            }
        }
    }
    (best.1, best.2, best.3)
}

impl App {
    /// 今の部品の種類。UI素材の作業の時だけ。
    pub fn piece_kind(&self) -> Option<PieceKind> {
        self.job().filter(|j| j.1.kind == Kind::Parts)?;
        let t = self.tab()?;
        t.doc.screen(t.screen)?.piece
    }
    /// 案内の窓に出す、部品の一覧。
    pub fn piece_rows(&self) -> Vec<Row> {
        let (Some(t), Some((_, w))) = (self.tab(), self.job().filter(|j| j.1.kind == Kind::Parts)) else { return vec![] };
        let row = |s: &Screen| {
            let marks = w.piece_at(s.id).map_or(&[][..], |p| p.1);
            Some(Row { id: s.id, name: s.name.clone(), kind: s.piece?, marks: marks.iter().skip(1).copied().collect(), done: marks.last() == Some(&Mark::Done) })
        };
        t.doc.screens.iter().filter_map(row).collect()
    }

    /// 部品が増えた時、消えた時、選び直した時に、進み具合を合わせる。
    pub fn follow_pieces(&mut self) {
        let Some(t) = self.tab() else { return };
        let (screen, uid) = (t.screen, t.uid);
        if let Some((_, w)) = self.job().filter(|j| j.1.kind == Kind::Parts) {
            let ids: Vec<Id> = t.doc.screens.iter().filter(|s| s.piece.is_some()).map(|s| s.id).collect();
            let same = ids.len() == w.pieces.len() && w.pieces.iter().all(|p| ids.contains(&p.screen)) && (w.piece == Some(screen) || !ids.contains(&screen));
            if !same {
                self.change_work(|w| {
                    w.follow(&ids);
                    if ids.contains(&screen) {
                        w.choose(screen);
                    }
                });
            }
        }
        let Some(t) = self.tabs.iter_mut().find(|t| t.uid == uid) else { return };
        // 見せる物が変わったら、ちょうど収まるように見せる
        let now = (if t.solo { t.screen } else { 0 }, t.solo, t.seam);
        if t.framed.is_some_and(|f| f != now) || t.framed.is_none() && t.solo {
            t.view.fit = Some(None);
        }
        t.framed = Some(now);
    }

    /// 部品を選んで、大きく見せる。
    pub fn choose_piece(&mut self, id: Id) {
        self.finish_typing();
        let Some(t) = self.tabs.get_mut(self.cur).filter(|t| t.doc.screen(id).is_some()) else { return };
        let device = t.doc.screen(t.screen).is_some_and(|s| s.piece.is_none());
        if t.screen != id {
            t.inside = None;
            t.select(vec![]);
            t.screen = id;
            t.seam = false;
        }
        // 機器の画面を見ていた時は、部品を大きく見せる所へ戻る
        t.solo |= device;
        let dots = t.doc.screen(id).filter(|s| s.piece == Some(PieceKind::Dots)).and_then(|s| s.layers.first()).map(|l| l.id);
        if let Some(l) = dots {
            t.select(vec![l]);
            self.set_tool(Tool::Brush);
        } else if matches!(self.tool, Tool::Brush | Tool::Eraser) {
            self.set_tool(Tool::Select);
        }
        self.follow_pieces();
    }

    pub fn run_piece(&mut self, c: Cmd) {
        match c {
            Cmd::AddPiece(k) => self.add_piece(k),
            Cmd::AllPieces => {
                let t = &mut self.tabs[self.cur];
                t.solo = !t.solo;
            }
            Cmd::ExportPiece => self.export_piece(self.tabs[self.cur].screen),
            Cmd::Seam => {
                let t = &mut self.tabs[self.cur];
                t.seam = !t.seam;
            }
            Cmd::Seamless => self.make_seamless(),
            Cmd::TilePiece => self.make_tile_piece(),
            Cmd::Devices => self.show_devices(),
            _ => {}
        }
    }

    /// 今の部品の、一番大きい図形と文字の見た目を、`to`の部品に写す。形と大きさは変えない。
    pub fn give_look(&mut self, to: Id) {
        self.finish_typing();
        let t = &mut self.tabs[self.cur];
        let Some((a, b)) = t.doc.screen(t.screen).zip(t.doc.screen(to)).filter(|(a, b)| a.id != b.id) else { return };
        let name = b.name.clone();
        let pairs: Vec<(Layer, Id)> = [false, true].into_iter().filter_map(|text| Some((largest(a, text)?.clone(), largest(b, text)?.id))).collect();
        if pairs.is_empty() {
            return self.say("写せる図形や文字がありません".into());
        }
        t.edit("見た目を写す", None, |d| {
            for (from, to) in pairs {
                let Some(l) = d.layer_mut(to) else { continue };
                let k = look_scale(l) / look_scale(&from);
                l.effects = from.effects.clone();
                l.effects.scale(k);
                l.effects.strokes.iter_mut().for_each(|s| s.width = s.width.round().max(1.0));
                l.fill = from.fill;
                if let (Some(mut f), Some(old)) = (from.fill_ref().cloned(), l.fill_mut()) {
                    f.scale(k);
                    *old = f;
                }
            }
        });
        self.say(format!("「{name}」に見た目を写しました"));
    }

    fn add_piece(&mut self, k: PieceKind) {
        self.finish_typing();
        let font = self.family();
        let parts = self.job().is_some_and(|j| j.1.kind == Kind::Parts);
        let t = &mut self.tabs[self.cur];
        let mut id = 0;
        t.edit("部品を足す", None, |d| {
            // 部品を分ける前からあった画面も、1つの部品として数える
            if parts && d.screens.iter().all(|s| s.piece.is_none()) {
                d.screens.iter_mut().for_each(|s| s.piece = Some(PieceKind::Set));
            }
            id = templates::piece(d, k, &font);
        });
        self.show_new_piece(id, k);
    }
    fn show_new_piece(&mut self, id: Id, k: PieceKind) {
        let t = &mut self.tabs[self.cur];
        t.inside = None;
        t.select(vec![]);
        (t.screen, t.solo, t.seam) = (id, true, false);
        // ドット絵は、描くレイヤーを選んでおく
        if k == PieceKind::Dots {
            let l = t.doc.screen(id).and_then(|s| s.layers.first()).map(|l| l.id);
            t.select(l.into_iter().collect());
        }
        self.set_tool(if k == PieceKind::Dots { Tool::Brush } else { Tool::Select });
        self.follow_pieces();
        self.say(
            match k {
                PieceKind::Dots => "ドット絵の紙を足しました。1ますずつ、色を置いて描けます",
                PieceKind::Pattern => "模様の1ますを足しました。端からはみ出した物は、反対の端から続きます",
                _ => "部品を足しました。できている形を、色や文字から変えていけます",
            }
            .into(),
        );
    }

    /// 部品に書き出しの印がなければ、全部をまとめて印を付ける。書き出せる物があるか。
    fn ready_piece(&mut self, id: Id) -> bool {
        let t = &mut self.tabs[self.cur];
        let Some(s) = t.doc.screen(id) else { return false };
        let mut marked = s.wrap && !s.layers.is_empty();
        s.layers.iter().for_each(|l| l.visit(&mut |l| marked |= l.export.is_some()));
        if marked {
            return true;
        }
        let ids: Vec<Id> = s.layers.iter().filter(|l| l.visible).map(|l| l.id).collect();
        if ids.is_empty() {
            return false;
        }
        let stem = s.piece.unwrap_or(PieceKind::Set).stem();
        t.edit("部品を素材にする", None, |d| {
            let one = match ids[..] {
                [i] if d.layer(i).is_some_and(|l| !l.is_folder() || l.part().is_some()) => Some(i),
                _ => d.make_part(&ids),
            };
            one.into_iter().for_each(|i| drop(d.set_export_name(i, stem)));
        });
        true
    }
    /// 部品1つだけの、書き出しの窓を開く。
    pub fn export_piece(&mut self, id: Id) {
        self.finish_typing();
        if !self.ready_piece(id) {
            return self.say("まだ何も描かれていません。1つ作ってから書き出しましょう".into());
        }
        self.dialog = Some(Dialog::Export(ExportState { only: Some(id), ..ExportState::game() }));
    }
    /// 全部の部品の、書き出しの窓を開く。
    pub fn export_pieces(&mut self) {
        self.finish_typing();
        let ids: Vec<Id> = self.tabs[self.cur].doc.screens.iter().filter(|s| s.piece.is_some_and(|k| k != PieceKind::Set)).map(|s| s.id).collect();
        for i in ids {
            self.ready_piece(i);
        }
        self.dialog = Some(Dialog::Export(ExportState::game()));
    }

    // ---- 3つの機器

    /// 部品を、スマホ・タブレット・PCの大きさの画面に並べる。もう並べてあれば、新しい部品と、連動しない物を入れ直す。
    fn show_devices(&mut self) {
        self.finish_typing();
        let ids: Vec<Id> = self.tabs[self.cur].doc.screens.iter().filter(|s| s.piece.is_some_and(|k| k != PieceKind::Set)).map(|s| s.id).collect();
        for &i in &ids {
            self.ready_piece(i);
        }
        let fonts = self.fonts.clone();
        let t = &mut self.tabs[self.cur];
        if ids.is_empty() {
            return self.say("先に、ボタンや枠などの部品を足してください".into());
        }
        let before = t.doc.clone();
        let low = t.doc.screens.iter().filter(|s| s.piece.is_some()).map(|s| s.rect().y1).fold(0.0, f64::max);
        let mut x = t.doc.screens[0].pos[0];
        let mut made = vec![];
        for (name, w, h) in DEVICES {
            let old = t.doc.screens.iter().find(|s| s.piece.is_none() && s.name == name).map(|s| s.id);
            let id = old.unwrap_or_else(|| {
                let id = t.doc.new_id();
                let s = Screen {
                    id,
                    name: name.into(),
                    pos: [x, low as i32 + 120],
                    width: w,
                    height: h,
                    background: Some(Color::WHITE),
                    print: None,
                    motion: None,
                    cg: None,
                    guides: Guides::default(),
                    wrap: false,
                    piece: None,
                    stamp: false,
                    layers: vec![],
                };
                t.doc.screens.push(s);
                id
            });
            x += w as i32 + 100;
            made.push(id);
        }
        // 大きい物から置く。模様は後ろに敷く
        let mut order = ids;
        order.sort_by_key(|&i| t.doc.screen(i).and_then(|s| s.piece).map_or(9, |k| [3, 1, 0, 2, 4, 5, 6][k as usize]));
        for &to in &made {
            let Some((w, h)) = t.doc.screen(to).map(|s| (s.width as f64, s.height as f64)) else { continue };
            let (mut at, mut row) = (Point::new(16.0, 24.0), 0.0f64);
            for &from in &order {
                let Some(s) = t.doc.screen(from).cloned() else { continue };
                if s.wrap {
                    lay_pattern(&mut t.doc, &s, to, &fonts);
                    continue;
                }
                let mut list = vec![];
                s.layers.iter().for_each(|l| l.visit(&mut |l| list.extend(l.export.is_some().then(|| l.clone()))));
                for l in list {
                    let linked = l.part().is_some() && t.doc.share(l.id);
                    let here = |d: &Document, i: Id| d.place(i).is_some_and(|p| p.screen == to);
                    if linked && t.doc.linked_with(l.id).into_iter().any(|i| here(&t.doc, i)) {
                        continue;
                    }
                    // 連動しない物は、前の写しと同じ場所に置き直す
                    let name = format!("{}の写し", t.doc.layer_name(&l));
                    let was = t.doc.screen(to).and_then(|s| s.layers.iter().find(|l| l.name == name)).cloned();
                    let Some(l) = t.doc.layer(l.id).cloned() else { continue };
                    let mut n = t.doc.duplicate(&l);
                    n.visit_mut(&mut |l| l.export = None);
                    let Some(b) = t.renderer.bounds(&t.doc, &n) else { continue };
                    if let Some(was) = was {
                        n.translate(Point::new(was.xf.x - n.xf.x, was.xf.y - n.xf.y).to_vec2());
                        n.name = name;
                        let index = t.doc.place(was.id).map_or(usize::MAX, |p| p.index);
                        t.doc.remove(was.id);
                        t.doc.insert(Place { screen: to, parent: None, index }, n);
                        continue;
                    }
                    if !linked {
                        n.name = name;
                    }
                    let stretch = l.part().is_some_and(|p| p.slice.is_some()) && s.piece == Some(PieceKind::Frame);
                    let width = if stretch { (w - 32.0).min(640.0) } else { b.width() };
                    if at.x + width > w - 16.0 && at.x > 16.0 {
                        at = Point::new(16.0, at.y + row + 20.0);
                        row = 0.0;
                    }
                    if at.y + b.height() > h {
                        continue;
                    }
                    n.translate((at - b.origin()).round());
                    let id = n.id;
                    t.doc.insert(Place { screen: to, parent: None, index: usize::MAX }, n);
                    if stretch {
                        t.stretch(id, Rect::from_origin_size(at, (width, b.height())));
                    }
                    at.x += width + 20.0;
                    row = row.max(b.height());
                }
            }
        }
        t.sync(&before);
        t.history.record(&before, "3つの機器に並べる", None);
        t.tidy();
        t.inside = None;
        t.select(vec![]);
        (t.screen, t.solo, t.seam) = (made[0], false, false);
        let all = made.iter().filter_map(|&i| t.doc.screen(i)).map(Screen::rect).reduce(|a, b| a.union(b));
        all.into_iter().for_each(|b| t.view.fit(b));
        t.framed = Some((0, false, false));
        self.set_tool(Tool::Select);
        self.say("3つの機器の画面に並べました。ボタンや枠は、元を直すとここも変わります。模様やアイコンは、もう一度押すと新しくなります".into());
    }

    // ---- 模様

    /// 絵の端を重ねて混ぜ、継ぎ目をなくす。画面の物は、1枚の絵にまとまる。
    fn make_seamless(&mut self) {
        let t = &mut self.tabs[self.cur];
        let Some(s) = t.doc.screen(t.screen).cloned() else { return };
        if s.width < 8 || s.height < 8 || s.layers.iter().all(|l| !l.visible) {
            return self.say("先に、模様にしたい絵を置いてください".into());
        }
        // はみ出した分が反対の端に重ならないよう、ただの画面として描く
        let id = s.id;
        let mut flat = Document { screens: vec![Screen { wrap: false, ..s.clone() }], ..t.doc.clone() };
        let px = Renderer::new(self.fonts.clone()).scenes(&flat).remove(0).flatten();
        flat.screens.clear();
        let (w, h, px) = seamless(s.width as usize, s.height as usize, &px);
        t.edit("継ぎ目をなくす", None, |d| {
            let (a, l) = (d.new_id(), d.new_id());
            d.assets
                .insert(a, Arc::new(Asset { name: s.name.clone(), width: w as u32, height: h as u32, origin: [0, 0], source: None, cut: None, warp: None, pixels: Arc::new(px) }));
            if let Some(s) = d.screen_mut(id) {
                (s.width, s.height) = (w as u32, h as u32);
                s.layers = vec![Layer { name: "つなげた絵".into(), ..Layer::new(l, Content::Image { asset: a, nine: None }) }];
            }
        });
        t.select(vec![]);
        (t.seam, t.framed) = (true, None);
        t.view.fit = Some(None);
        self.say_with("端を重ねて、継ぎ目をなくしました。画面は少し小さくなります".into(), "元に戻す", Cmd::Undo);
    }

    /// 選んだ物の、1ますに取り出せる柄。
    pub fn tile_to_take(&self) -> Option<Fill> {
        self.tab()?.one()?.fill_ref().filter(|f| matches!(f, Fill::Pattern { .. })).cloned()
    }
    fn make_tile_piece(&mut self) {
        let Some(Fill::Pattern { tile, a, b, size, angle }) = self.tile_to_take() else { return };
        let (w, h, size) = cell_of(tile, size);
        let t = &mut self.tabs[self.cur];
        let mut id = 0;
        t.edit("柄を模様の部品にする", None, |d| {
            id = templates::piece(d, PieceKind::Pattern, "");
            let l = d.new_id();
            let Some(s) = d.screen_mut(id) else { return };
            (s.width, s.height, s.background) = (w, h, None);
            let fill = Fill::Pattern { tile, a, b, size, angle: 0.0 };
            let shape = Shape { w: w as f64, h: h as f64, fill, ..Default::default() };
            s.layers = vec![Layer { name: "柄".into(), xf: Xf::at(0.0, 0.0), ..Layer::new(l, Content::Shape(shape)) }];
        });
        self.show_new_piece(id, PieceKind::Pattern);
        let t = &mut self.tabs[self.cur];
        t.seam = true;
        if angle != 0.0 {
            // 傾けた柄は、四角い1ますではくり返せない
            self.say("柄を、くり返す1ますにしました。継ぎ目が出ないよう、傾きは0°に戻しています".into());
        } else {
            self.say("柄を、くり返す1ますにしました。上に飾りを重ねて、好きな模様にできます".into());
        }
    }

    /// 画面の欄に出す、くり返す模様の節。
    pub fn wrap_props(&mut self, ui: &mut eframe::egui::Ui, s: &Screen, run: &mut Option<Cmd>) {
        use crate::widgets::{check, note, section, wide};
        let t = &mut self.tabs[self.cur];
        section(ui, "くり返す模様", None, |ui| {
            if check(ui, "継ぎ目なくくり返す", s.wrap) {
                t.edit("くり返す模様", None, |d| d.screen_mut(s.id).into_iter().for_each(|s| s.wrap = !s.wrap));
                t.seam &= !s.wrap;
            }
            if !s.wrap {
                return note(ui, "この画面を、背景などに敷きつめる1ます分にします。");
            }
            if check(ui, "並べて、つなぎ目を見る", t.seam) {
                *run = Some(Cmd::Seam);
            }
            if wide(ui, "絵の端を重ねて、継ぎ目をなくす").clicked() {
                *run = Some(Cmd::Seamless);
            }
            note(ui, "図形や飾りは、端からはみ出すと反対の端から続きます。写真や描いた絵で線が見える時は、上のボタンで端をなじませます。");
        });
    }

    /// 作業を始めた時や開いた時に、部品を1つだけ大きく見せる。
    pub fn show_pieces(&mut self, i: usize) {
        let Some(t) = self.tabs.get_mut(i) else { return };
        let Some(w) = t.work.as_ref().and_then(|d| self.coach.works.get(d)).filter(|w| w.kind == Kind::Parts) else { return };
        let Some(first) = t.doc.screens.iter().find(|s| s.piece.is_some()).map(|s| s.id) else { return };
        let id = w.piece.filter(|&p| t.doc.screen(p).is_some_and(|s| s.piece.is_some())).unwrap_or(first);
        t.select(vec![]);
        (t.screen, t.solo) = (id, true);
        if t.doc.screen(id).is_some_and(|s| s.piece == Some(PieceKind::Dots)) {
            let l = t.doc.screen(id).and_then(|s| s.layers.first()).map(|l| l.id);
            t.select(l.into_iter().collect());
            if i == self.cur {
                self.set_tool(Tool::Brush);
            }
        }
    }
}

/// 画面の中の点が、どのますに入るか。
pub fn cell(p: Point) -> (i32, i32) {
    (p.x.floor() as i32, p.y.floor() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blended_edges_meet() {
        // 左が暗く右が明るい絵は、そのまま並べると、境目で大きく変わる
        let (w, h) = (100, 60);
        let px: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 2) as u8, (i / w * 4) as u8, 50, 255]).collect();
        let (w2, h2, out) = seamless(w, h, &px);
        assert_eq!((w2, h2), (84, 50));
        assert_eq!(out.len(), w2 * h2 * 4);
        let at = |x: usize, y: usize, i: usize| out[(y * w2 + x) * 4 + i] as i32;
        for y in 0..h2 {
            assert!((at(0, y, 0) - at(w2 - 1, y, 0)).abs() <= 6, "{} {}", at(0, y, 0), at(w2 - 1, y, 0));
        }
        for x in 0..w2 {
            assert!((at(x, 0, 1) - at(x, h2 - 1, 1)).abs() <= 10);
        }
        // 混ぜない所は、元のまま
        assert_eq!(at(50, 30, 0), 100);
    }

    #[test]
    fn cells_have_whole_sizes() {
        for &(_, _, tile) in TILES {
            for size in [tile.start(), 23.0, 61.5] {
                let (w, h, s) = cell_of(tile, size);
                assert!((s - size).abs() <= size * 0.05 + 1.5, "{tile:?}");
                let n = w as f64 / s;
                assert!((n - n.round()).abs() < 1e-9);
                let real = s * tile.ratio() * n.round();
                assert!((real - h as f64).abs() < 0.06, "{tile:?} {size} {w}×{h} {real}");
            }
        }
    }
}
