//! 見本帳。色・グラデーション・柄・スタイル・図形を、見て選ぶ小窓。

use std::collections::BTreeSet;

use eframe::egui::{
    self, Align2, Area, Color32, ColorImage, Context, Frame, Margin, Order, Rect, RichText, ScrollArea, Sense, Stroke as Pen, StrokeKind, TextEdit, TextureOptions, Ui, pos2, vec2,
};
use gd_core::{Align, Color, Content, Document, Fill, Layer, Shape, ShapeKind, Text, Xf};
use gd_render::Renderer;

use crate::{
    App, Ask,
    commands::Cmd,
    commands::{fold, look_scale},
    decor::fit_in,
    fills::fill_box,
    library::{Entry, Item, MINE, Page, stock},
    panels::RIGHT,
    state::{SHAPES, Tool},
    theme::{bold, checker, color32, font, icon, pal},
    widgets::{Tip, button, icon_button, note, quiet, seg, text_field, tip},
};

const WIDTH: f32 = 352.0;

pub struct Book {
    pub page: Page,
    pub query: String,
    /// 次に描く時に、見える所まで送るまとまり
    pub go: Option<String>,
}

impl App {
    /// 開いていなければ、そのページで開く。同じページをもう一度なら閉じる。
    pub fn toggle_book(&mut self, page: Option<Page>) {
        self.book = match (&self.book, page) {
            (Some(_), None) => None,
            (Some(b), Some(p)) if b.page == p => None,
            (_, p) => Some(Book { page: p.unwrap_or(Page::Color), query: String::new(), go: None }),
        };
    }

    pub fn book(&mut self, ctx: &Context) {
        let Some(mut b) = self.book.take() else { return };
        let area = ctx.content_rect();
        let right = area.right() - if self.hidden { 0.0 } else { RIGHT } - 8.0;
        let top = area.top() + 38.0 + 44.0 + 30.0 + 8.0;
        let h = (area.bottom() - 33.0 - 8.0 - top).clamp(200.0, 640.0);
        let mut open = true;
        self.book_area = Rect::from_min_size(pos2(right - WIDTH, top), vec2(WIDTH, h));
        Area::new(egui::Id::unique("book")).order(Order::Middle).fixed_pos(pos2(right - WIDTH, top)).show(ctx, |ui| {
            let p = pal(ui);
            let shadow = ui.visuals().popup_shadow;
            Frame::new().fill(p.panel).stroke(Pen::new(1.0, p.soft)).corner_radius(8.0).shadow(shadow).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.set_width(WIDTH - 22.0);
                ui.set_height(h - 22.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("見本帳").font(bold(14.0)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| open = !icon_button(ui, "close", false, Tip::new("見本帳を閉じる")).clicked());
                });
                let names: Vec<_> = Page::ALL.iter().map(|p| (p.1, p.2)).collect();
                let now = Page::ALL.iter().position(|p| p.0 == b.page).unwrap_or(0);
                // 1段に並べると字が詰まるので、2段にする
                for (i, row) in names.chunks(5).enumerate() {
                    if let Some(n) = seg(ui, row, now.wrapping_sub(i * 5), Some(ui.available_width())) {
                        b.page = Page::ALL[i * 5 + n].0;
                    }
                }
                ui.add(TextEdit::singleline(&mut b.query).hint_text("名前で探す").desired_width(f32::INFINITY));
                self.book_note(ui, b.page);
                if b.page == Page::Deco {
                    self.deco_ways(ui);
                }
                if b.page == Page::Mood {
                    self.mood_ways(ui);
                }
                let foot = if b.page == Page::Shelf { 34.0 } else { 68.0 };
                let list = Rect::from_min_max(ui.cursor().min, pos2(ui.max_rect().right(), ui.max_rect().bottom() - foot));
                ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
                    ScrollArea::vertical().id_salt(("book", b.page)).auto_shrink(false).show(ui, |ui| {
                        ui.set_width(ui.available_width() - 8.0);
                        self.book_list(ui, &mut b);
                    });
                });
                ui.scope_builder(egui::UiBuilder::new().max_rect(list.with_min_y(list.bottom() + 6.0).with_max_y(ui.max_rect().bottom())), |ui| {
                    if b.page == Page::Shelf {
                        ui.horizontal(|ui| {
                            if button(ui, "ほかの絵を置く…").clicked() {
                                self.run(Cmd::Place, ctx);
                            }
                        });
                        return;
                    }
                    ui.horizontal(|ui| {
                        let what = match b.page {
                            Page::Color => "今の色を保存",
                            Page::Ramp => "今のグラデーションを保存",
                            Page::Tile => "今の柄を保存",
                            Page::Style => "今の見た目を保存",
                            Page::Figure => "選んだ図形を保存",
                            Page::Deco => "選んだ飾りを保存",
                            Page::Mood => "今の雰囲気を保存",
                            Page::Shelf => "",
                            Page::Brush => "今のブラシを保存",
                            Page::Finish => "選んだ効果を保存",
                        };
                        if button(ui, what).clicked() {
                            self.keep(b.page);
                        }
                        if b.page == Page::Brush && button(ui, "選んだ絵をブラシにする").clicked() {
                            self.make_nib();
                        }
                        if b.page == Page::Finish {
                            self.finish_mode(ui);
                        }
                    });
                    ui.horizontal(|ui| {
                        if button(ui, "ファイルから読み込む…").clicked() {
                            self.ask = Some(Ask::Pack);
                        }
                        note(ui, "ここへドラッグでも");
                    });
                });
            });
        });
        self.book = open.then_some(b);
    }

    /// 押すと何が起きるか。
    fn book_note(&self, ui: &mut Ui, page: Page) {
        let t = &self.tabs[self.cur];
        let to = match t.one() {
            Some(l) => format!("「{}」", t.doc.layer_name(l).chars().take(9).collect::<String>()),
            None if t.sel.len() > 1 => format!("選んだ{}個", t.sel.len()),
            None => String::new(),
        };
        let s = match page {
            Page::Figure => "押して選び、キャンバスで引くと描けます。".into(),
            Page::Deco => "押すと、画面に置きます。色は、今の2つの色です。".into(),
            Page::Mood => "押すと、絵の後ろと手前に飾りを置きます。続けて押すと入れ替わります。".into(),
            Page::Shelf => "押すか、引いて持っていくと、画面に置きます。".into(),
            Page::Finish => return self.finish_note(ui),
            Page::Brush if self.tool == Tool::Eraser => "押すと、その形の消しゴムになります。".into(),
            Page::Brush => "押すと、そのブラシに持ち替えます。".into(),
            Page::Color if !self.colors_layer() => "押すと、ブラシの色になります。".into(),
            Page::Color if self.line_color().is_some() => format!("押すと、{to}の線の色が変わります。"),
            Page::Color if to.is_empty() => "押すと、次に描く物の色になります。".into(),
            // 絵やフォルダには、変える色がない
            Page::Color if t.one().is_some_and(|l| t.target.get(l).is_none()) => "押すと、次に描く物の色になります。".into(),
            Page::Color => format!("押すと、{to}の色が変わります。"),
            _ if to.is_empty() => "文字・図形・絵を選んでから押してください。".into(),
            Page::Style => format!("押すと、{to}に縁や影が付きます。"),
            _ if t.one().is_some_and(|l| l.fill_ref().is_none()) => format!("押すと、{to}の形に切り抜いて重ねます。"),
            _ => format!("押すと、{to}の塗りが変わります。"),
        };
        note(ui, &s);
    }

    fn book_list(&mut self, ui: &mut Ui, b: &mut Book) {
        let q = fold(&b.query);
        let page = b.page;
        if page == Page::Shelf {
            return self.rack_list(ui, &b.query);
        }
        if page == Page::Finish {
            self.start_tries(ui, self.pile);
        }
        let ok = |e: &&Entry| e.item.page() == Some(page) && (q.is_empty() || fold(&e.name).contains(&q) || fold(&e.group).contains(&q));
        let mut groups: Vec<(String, Vec<Entry>)> = vec![];
        let recent: Vec<Entry> = self.library.recent.iter().filter(ok).cloned().collect();
        if !recent.is_empty() {
            groups.push(("最近使った物".into(), recent));
        }
        let first = groups.len();
        for e in self.library.entries.iter().chain(stock()).filter(ok) {
            // 「最近使った物」と同じ名前のまとまりがあっても、混ぜない
            match groups.iter_mut().skip(first).find(|g| g.0 == e.group) {
                Some(g) => g.1.push(e.clone()),
                None => groups.push((e.group.clone(), vec![e.clone()])),
            }
        }
        if groups.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| note(ui, "見つかりませんでした"));
        }
        let mut pick = None;
        for (name, list) in groups {
            // 探している時は、閉じたまとまりの中も見せる
            let key = format!("{:?} {name}", b.page);
            let shut = q.is_empty() && self.library.closed.contains(&key);
            let own = list.iter().any(|e| self.library.entries.iter().any(|o| o.id == e.id && o.group == name));
            let p = pal(ui);
            let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 23.0), Sense::click());
            res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("まとまり {name}")));
            icon(ui.painter(), if shut { "right" } else { "down" }, r.left_center() + vec2(7.0, 0.0), 13.0, p.sub);
            ui.painter().text(r.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, format!("{name}（{}）", list.len()), bold(12.0), p.ink);
            if b.go.as_ref() == Some(&name) {
                res.scroll_to_me(Some(egui::Align::Min));
                b.go = None;
            }
            if res.clicked() && !self.library.closed.remove(&key) {
                self.library.closed.insert(key);
            }
            if own {
                // 「最近使った物」は、元の見本までは消さない
                let ids: BTreeSet<u64> = list.iter().filter(|e| e.group == name).map(|e| e.id).collect();
                res.context_menu(|ui| {
                    if ui.button("このまとまりを見本帳から消す").clicked() {
                        self.forget(&ids, &name);
                    }
                });
            }
            if !shut && let Some(e) = self.cells(ui, b.page, &list) {
                pick = Some(e);
            }
            ui.add_space(4.0);
        }
        if let Some(e) = pick {
            self.use_entry(&e);
        }
    }

    fn cells(&mut self, ui: &mut Ui, page: Page, list: &[Entry]) -> Option<Entry> {
        // 1段の数、見本の高さ、名前を出すか
        let (cols, h, label) = match page {
            Page::Color => (8, 28.0, false),
            Page::Ramp => (4, 38.0, true),
            Page::Tile => (4, 52.0, true),
            Page::Style => (4, 48.0, true),
            Page::Deco => (4, 54.0, true),
            Page::Figure => (5, 50.0, true),
            Page::Brush => (2, 46.0, true),
            Page::Finish | Page::Shelf => (3, 62.0, true),
            Page::Mood => (3, 112.0, true),
        };
        let gap = if label { 6.0 } else { 4.0 };
        let w = ((ui.available_width() - gap * (cols - 1) as f32) / cols as f32).floor();
        let full = h + if label { 16.0 } else { 0.0 };
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        let mut pick = None;
        for row in list.chunks(cols) {
            ui.horizontal(|ui| {
                for e in row {
                    let p = pal(ui);
                    let (all, res) = ui.allocate_exact_size(vec2(w, full), Sense::click());
                    if !ui.is_rect_visible(all) {
                        continue;
                    }
                    let r = all.with_max_y(all.top() + h);
                    match &e.item {
                        Item::Color(c) => {
                            if c.0[3] < 255 {
                                checker(ui.painter(), r, 5.0);
                            }
                            ui.painter().rect_filled(r, 3.0, color32(*c));
                        }
                        Item::Finish(c) => {
                            ui.painter().rect_filled(r, 4.0, p.field);
                            self.finish_sample(ui, e.id, c, r);
                        }
                        Item::Mood(c) => {
                            ui.painter().rect_filled(r, 4.0, p.field);
                            self.mood_sample(ui, e.id, c, r);
                        }
                        item => {
                            let clear = matches!(item, Item::Fill(f) if !f.is_solid()) || page == Page::Deco;
                            if matches!(item, Item::Craft(_)) {
                                // 白い飾りも淡い飾りも見えるよう、濃い色の上に出す
                                ui.painter().rect_filled(r, 4.0, color32(Color::hex(0x33415f)));
                            } else if clear {
                                checker(ui.painter(), r, 6.0);
                            } else {
                                ui.painter().rect_filled(r, 4.0, p.field);
                            }
                            let tex = self.sample(ui, e, r.size());
                            ui.painter().image(tex, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                    }
                    let line = if res.hovered() { Pen::new(2.0, p.acc) } else { Pen::new(1.0, p.line) };
                    ui.painter().rect_stroke(r, 4.0, line, StrokeKind::Inside);
                    if label {
                        let mut job = egui::text::LayoutJob::simple_singleline(e.name.clone(), font(11.0), p.ink);
                        job.wrap = egui::text::TextWrapping::truncate_at_width(w);
                        let g = ui.painter().layout_job(job);
                        ui.painter().galley(pos2(all.center().x - g.size().x / 2.0, r.bottom() + 1.0), g, p.ink);
                    }
                    let what = Page::ALL.iter().find(|a| a.0 == page).map_or("", |a| a.1);
                    res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{what} {}", e.name)));
                    if res.clicked() {
                        pick = Some(e.clone());
                    }
                    let own = self.library.entries.iter().any(|o| o.id == e.id);
                    if own {
                        res.context_menu(|ui| self.entry_menu(ui, e));
                    }
                    let hex = if let Item::Color(c) = e.item { c.to_hex() } else { String::new() };
                    let help = if own { "右クリックで、名前を変えたり消したりできます" } else { "" };
                    tip(res, Tip { name: &e.name, key: if hex == e.name { "" } else { &hex }, help, ..Default::default() });
                }
            });
        }
        pick
    }

    /// 見本帳から消す。すぐに戻せる。
    pub fn forget(&mut self, ids: &BTreeSet<u64>, name: &str) {
        let r = self.library.remove(ids, &self.set.tips());
        let n = r.len();
        self.removed = Some(r);
        let s = if n > 1 { format!("「{name}」の{n}個を、見本帳から消しました") } else { format!("「{name}」を見本帳から消しました") };
        self.say_with(s, "見本帳に戻す", Cmd::BookBack);
    }
    pub fn bring_back(&mut self) {
        if let Some(r) = self.removed.take() {
            self.library.put_back(r);
            self.say("見本帳に戻しました".into());
        }
    }

    fn entry_menu(&mut self, ui: &mut Ui, e: &Entry) {
        ui.set_min_width(170.0);
        note(ui, "名前");
        if let Some(s) = text_field(ui, ("entry name", e.id), &e.name, 160.0, "").filter(|s| !s.trim().is_empty()) {
            self.library.entries.iter_mut().chain(&mut self.library.recent).filter(|o| o.id == e.id).for_each(|o| o.name = s.trim().into());
        }
        ui.separator();
        if quiet(ui, "見本帳から消す").clicked() {
            self.forget(&[e.id].into(), &e.name);
            ui.close();
        }
    }

    /// 見本の絵。1つの見本につき、1回だけ描く。
    fn sample(&mut self, ui: &Ui, e: &Entry, size: egui::Vec2) -> egui::TextureId {
        if let Item::Brush(b) = &e.item {
            let ink = pal(ui).ink;
            return self.brush_line(ui, b, size, ink);
        }
        let key = format!("book {}", e.id);
        if let Some(t) = self.thumbs.named.get(&key) {
            return t.id();
        }
        let ink = pal(ui).ink;
        let px = self.draw_sample(e, [(size.x * 2.0) as u32, (size.y * 2.0) as u32], Color::rgb(ink.r(), ink.g(), ink.b()));
        let t = ui.ctx().load_texture("book", px, TextureOptions::LINEAR);
        let id = t.id();
        self.thumbs.named.insert(key, t);
        id
    }
    fn draw_sample(&self, e: &Entry, [w, h]: [u32; 2], ink: Color) -> ColorImage {
        let (fw, fh) = (w as f64, h as f64);
        let mut d = Document::new("", w, h, None);
        d.assets.clone_from(&self.library.pictures);
        let layer = |c, x, y| Layer { xf: Xf::at(x, y), ..Layer::new(900, c) };
        let l = match &e.item {
            Item::Fill(f) => {
                let mut f = *f;
                // 柄は、2〜3回の繰り返しが見える大きさにする
                if let Fill::Pattern { size, .. } = &mut f {
                    *size = size.clamp(fw * 0.12, fw * 0.36);
                }
                layer(Content::Shape(Shape { w: fw, h: fh, fill: f, ..Default::default() }), 0.0, 0.0)
            }
            Item::Style { fill, effects, bones } => {
                let size = fh * 0.62;
                let text = Text {
                    text: "あ".into(),
                    font: self.fonts.default_family().to_owned(),
                    weight: 900,
                    size,
                    fill: fill.unwrap_or(Fill::Solid(Color::hex(0x9a9a9a))),
                    align: Align::Center,
                    vertical: false,
                    line_height: 1.0,
                    spacing: 0.0,
                    bones: *bones,
                    ..Default::default()
                };
                let mut l = layer(Content::Text(text), fw / 2.0, fh * 0.19);
                l.effects = effects.clone();
                // 暗い文字は、明るい紙の上に置かないと見えない
                let dark = |c: Color| c.0[..3].iter().map(|v| *v as u32).sum::<u32>() < 270;
                if matches!(fill, Some(Fill::Solid(c)) if dark(*c)) && effects.glow.is_none() && effects.strokes.iter().all(|s| dark(s.color)) {
                    d.screens[0].background = Some(Color::hex(0xefeae0));
                }
                l.effects.scale(size / 80.0);
                l.fill_mut().into_iter().for_each(|f| f.scale(size / 80.0));
                l
            }
            Item::Figure(s) => {
                let mut s = s.clone();
                s.scale((fw * 0.78 / s.w).min(fh * 0.78 / s.h));
                s.fill = Fill::Solid(ink);
                let at = ((fw - s.w) / 2.0, (fh - s.h) / 2.0);
                layer(Content::Shape(s), at.0, at.1)
            }
            Item::Deco(_) | Item::Piece(_) | Item::Craft(_) => match self.deco_layer(&mut d, &e.name, &e.item, 1.0) {
                Some(l) => fit_in(l, fw, fh),
                None => return ColorImage::filled([1, 1], Color32::TRANSPARENT),
            },
            Item::Color(_) | Item::Curves(_) | Item::Brush(_) | Item::Finish(_) | Item::Mood(_) => return ColorImage::filled([1, 1], Color32::TRANSPARENT),
        };
        d.screens[0].layers.push(l);
        let s = Renderer::new(self.fonts.clone()).scenes(&d).remove(0);
        ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &s.flatten())
    }

    pub fn use_entry(&mut self, e: &Entry) {
        match &e.item {
            Item::Color(c) => {
                self.apply_color(*c);
                self.tabs[self.cur].history.seal();
            }
            Item::Fill(f) => self.put_fill(*f, &e.name, e.group == MINE),
            Item::Style { fill, effects, bones } => self.put_style(&e.name, *fill, effects, *bones),
            Item::Figure(s) => {
                self.set_tool(Tool::Shape);
                (self.shape, self.stamp) = (SHAPES.len(), Some((e.name.clone(), s.clone())));
                self.say(format!("「{}」を選びました。キャンバスで引くと、その大きさで描けます", e.name));
            }
            Item::Deco(_) | Item::Piece(_) | Item::Craft(_) => self.put_deco(&e.name, &e.item),
            Item::Mood(c) => self.put_mood(&e.name, c),
            Item::Curves(_) => {}
            Item::Brush(b) => self.pick_brush(&e.name, *b),
            Item::Finish(c) => self.put_finish(&e.name, c),
        }
        self.library.used(e);
    }

    /// 今の色や見た目を、見本帳に足す。
    pub fn keep(&mut self, page: Page) {
        let color = self.current_color();
        let t = &self.tabs[self.cur];
        let l = t.one();
        let fill = l.and_then(Layer::fill_ref).copied();
        let k = l.map_or(1.0, look_scale);
        let item = match page {
            Page::Color => Ok(Item::Color(color)),
            Page::Ramp => fill.filter(|f| matches!(f, Fill::Gradient { .. })).map(Item::Fill).ok_or("グラデーションで塗った文字か図形を、1つ選んでください"),
            Page::Tile => l
                .zip(fill)
                .filter(|(_, f)| matches!(f, Fill::Pattern { .. }))
                .map(|(l, mut f)| {
                    // 使う時に、相手の大きさに合わせて掛ける分を、割っておく
                    f.scale(1.0 / crate::fills::tile_scale(l, &f));
                    Item::Fill(f)
                })
                .ok_or("柄で塗った文字か図形を、1つ選んでください"),
            Page::Style => match l {
                Some(l) if l.effects.has_edge() || fill.is_some() => {
                    let mut effects = gd_core::Effects { adjust: Default::default(), curves: Default::default(), blur: 0.0, ..l.effects.clone() };
                    effects.scale(1.0 / k);
                    let mut fill = fill;
                    fill.iter_mut().for_each(|f| f.scale(1.0 / k));
                    let bones = if let Content::Text(x) = &l.content { x.bones } else { None };
                    Ok(Item::Style { fill, effects, bones })
                }
                _ => Err("縁や影を付けた物を、1つ選んでください"),
            },
            Page::Figure => match l.map(|l| &l.content) {
                Some(Content::Shape(s)) => {
                    let mut s = s.clone();
                    s.scale(100.0 / s.w.max(s.h).max(1.0));
                    s.fill = Fill::None;
                    Ok(Item::Figure(s))
                }
                _ => Err("図形か、ペンで描いた線を、1つ選んでください"),
            },
            Page::Deco => self.kept_deco().ok_or("散らした飾り、貼り紙、しぶき、点線のどれかを、1つ選んでください"),
            Page::Mood => self.kept_mood().ok_or("先に、雰囲気のセットを画面に置いてください"),
            Page::Shelf => return,
            Page::Brush => Ok(Item::Brush(self.brush())),
            Page::Finish => self.kept_finish().map(Item::Finish).ok_or("効果のレイヤーか、効果だけをまとめたフォルダを選んでください"),
        };
        let mut item = match item {
            Ok(i) => i,
            Err(e) => return self.say(e.into()),
        };
        // 柄に使っている絵も、見本帳へ写す
        if let Item::Fill(f) | Item::Style { fill: Some(f), .. } = &mut item
            && let Fill::Pattern { tile: gd_core::Tile::Image(id), .. } = f
        {
            let Some(a) = t.doc.assets.get(id).cloned() else { return };
            *id = self.library.add_picture(&a.name, a.width, a.height, a.pixels.to_vec());
        }
        let name = self.library.next_name(page);
        self.library.closed.remove(&format!("{page:?} {MINE}"));
        self.library.add(MINE, &name, item);
        self.say(format!("見本帳の「{MINE}」に、「{name}」を足しました。右クリックで名前を変えられます"));
    }

    /// 次に描く図形の種類と、四角の角を丸くするか、見本の図形。
    pub fn shape_to_draw(&self) -> Shape {
        match (&self.stamp, SHAPES.get(self.shape)) {
            (_, Some(&(_, _, kind, _))) => Shape { kind, ..Default::default() },
            (Some((_, s)), _) => s.clone(),
            _ => Shape { kind: ShapeKind::Rect, ..Default::default() },
        }
    }

    /// 選んでいる見本の図形の名前。四角や丸なら空。
    pub fn stamp_name(&self) -> String {
        self.stamp.as_ref().filter(|_| self.shape >= SHAPES.len()).map(|s| s.0.clone()).unwrap_or_default()
    }

    /// 図形の道具で選んでいる、見本の図形。
    pub fn stamp_chip(&mut self, ui: &mut Ui) {
        let on = self.shape >= SHAPES.len();
        if let Some((name, s)) = self.stamp.clone() {
            let p = pal(ui);
            let (r, res) = ui.allocate_exact_size(vec2(30.0, 27.0), Sense::click());
            fill_box(ui, r, &Fill::Solid(Color([p.field.r(), p.field.g(), p.field.b(), 255])));
            if on {
                ui.painter().rect_filled(r, 4.0, p.accbg);
            }
            let ink = if on { p.accink } else { p.ink };
            let k = (20.0 / s.w).min(20.0 / s.h);
            let at = r.center() - vec2((s.w * k) as f32, (s.h * k) as f32) / 2.0;
            let mut line = vec![];
            let mut all = vec![];
            gd_core::kurbo::flatten(&s.path(), 0.5, |e| match e {
                gd_core::kurbo::PathEl::MoveTo(q) => {
                    all.push(std::mem::take(&mut line));
                    line.push(at + vec2((q.x * k) as f32, (q.y * k) as f32));
                }
                gd_core::kurbo::PathEl::LineTo(q) => line.push(at + vec2((q.x * k) as f32, (q.y * k) as f32)),
                _ => {}
            });
            all.push(line);
            ui.painter().extend(all.into_iter().filter(|l| l.len() > 1).map(|l| egui::Shape::closed_line(l, Pen::new(1.2, ink))));
            res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, format!("見本の図形 {name}")));
            if tip(res, Tip::new(&name)).clicked() {
                self.shape = SHAPES.len();
            }
        }
        if button(ui, "見本帳…").clicked() {
            self.toggle_book(Some(Page::Figure));
        }
    }
}
