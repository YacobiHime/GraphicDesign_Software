//! キャンバスのまわりのパネル。

use eframe::egui::{
    self, Align as EAlign, Align2, Color32, ColorImage, ComboBox, Layout, Mesh, Popup, PopupCloseBehavior, Rect, RichText, ScrollArea, Sense, Stroke as Pen, StrokeKind, TextEdit,
    TextureOptions, Ui, UiBuilder, pos2, vec2,
};
use gd_core::*;
use gd_render::Renderer;

use crate::{
    App,
    commands::{self, Cmd, Edge},
    fills::book_button,
    library::Page,
    state::{SHAPES, TOOLS, Target, Tool, tool_info},
    theme::{bold, checker, color32, font, icon, pal},
    widgets::*,
};

pub const RIGHT: f32 = 296.0;
const ALIGNS: [(Cmd, &str, &str); 6] = [
    (Cmd::Align(Edge::Left), "al", "左を揃える"),
    (Cmd::Align(Edge::Center), "ac", "左右の中央を揃える"),
    (Cmd::Align(Edge::Right), "ar", "右を揃える"),
    (Cmd::Align(Edge::Top), "at", "上を揃える"),
    (Cmd::Align(Edge::Middle), "am", "上下の中央を揃える"),
    (Cmd::Align(Edge::Bottom), "ab", "下を揃える"),
];
#[rustfmt::skip]
const SWATCHES: [u32; 12] = [0xffffff, 0x1b2057, 0xffd978, 0xe2466b, 0x4a62d8, 0x39b58a, 0x000000, 0x7a7a9a, 0xff8a5c, 0xff9db0, 0x7d6bd0, 0xc8f1ff];

pub fn kind_name(l: &Layer) -> (&'static str, &'static str) {
    match &l.content {
        Content::Image { .. } => ("image", "絵"),
        Content::Text(_) => ("text", "文字"),
        Content::Shape(s) if s.kind == ShapeKind::Path && !s.closed => ("pen", "線"),
        Content::Shape(_) => ("shape", "図形"),
        Content::Paint { .. } => ("brush", "描いた絵"),
        Content::Finish(_) => ("finish", "効果"),
        Content::Folder(f) if f.part.as_ref().is_some_and(|p| p.slot) => ("image", "絵の枠"),
        Content::Folder(f) if f.part.is_some() => ("part", if f.part.as_ref().is_some_and(|p| p.states.is_some()) { "ボタン" } else { "部品" }),
        Content::Folder(_) if crate::finishes::is_set(l) => ("finish", "効果"),
        Content::Folder(_) => ("folder", "フォルダ"),
    }
}

impl App {
    // ---- 上のバー

    pub fn menu_items(&self, ui: &mut Ui, list: &[Option<Cmd>]) -> Option<Cmd> {
        let mut hit = None;
        ui.set_min_width(230.0);
        ui.spacing_mut().button_padding = vec2(8.0, 4.0);
        for c in list {
            let Some(c) = *c else {
                ui.separator();
                continue;
            };
            let Some(i) = commands::info(c) else { continue };
            // 切り替える物は、押すとどうなるかを書く
            let one = self.tab().and_then(|t| t.one());
            let name = match c {
                Cmd::Look if self.set.dark => "明るい配色にする",
                Cmd::Look => "暗い配色にする",
                Cmd::LayersSide if self.set.layers_left => "レイヤーを右に置く（Photoshopに近い配置）",
                Cmd::LayersSide => "レイヤーを左に置く（sai2に近い配置）",
                Cmd::ShowGuides if self.set.guides.show => "ガイド線を隠す",
                Cmd::ShowGuides => "ガイド線を表示",
                Cmd::Labels if self.set.labels => "道具の名前を隠す",
                Cmd::Labels => "道具の名前を表示",
                Cmd::Pro if self.set.pro => "「かんたん」にする",
                Cmd::Pro => "「くわしい」にする",
                Cmd::Lock if one.is_some_and(|l| l.locked) => "固定を外す",
                Cmd::Lock => "動かないように固定",
                Cmd::Visible if one.is_some_and(|l| !l.visible) => "表示する",
                Cmd::Visible => "隠す",
                Cmd::Clip if one.is_some_and(|l| l.clip) => "クリッピングを外す",
                Cmd::Vertical => {
                    if one.is_some_and(|l| matches!(&l.content, Content::Text(t) if t.vertical)) {
                        "横書きにする"
                    } else {
                        "縦書きにする"
                    }
                }
                _ => i.name,
            };
            let b = egui::Button::new(name).shortcut_text(RichText::new(self.set.keys.show(c)).small().weak()).min_size(vec2(230.0, 24.0));
            if ui.add_enabled(self.enabled(c), b).clicked() {
                hit = Some(c);
                ui.close();
            }
        }
        hit
    }

    /// 「画像処理」のメニュー。まとまりごとに分け、重ねると今の絵での見本を出す。
    fn process_menu(&mut self, ui: &mut Ui, list: &[Option<Cmd>]) -> Option<Cmd> {
        let mut parts = list.split(Option::is_none);
        let mut hit = self.menu_items(ui, parts.next().unwrap_or_default());
        ui.separator();
        for (name, part) in commands::PROCESSES.iter().zip(parts) {
            ui.menu_button(*name, |ui| {
                ui.set_min_width(200.0);
                ui.spacing_mut().button_padding = vec2(8.0, 4.0);
                for c in part.iter().flatten().copied() {
                    let Some(i) = commands::info(c) else { continue };
                    let b = egui::Button::new(i.name).shortcut_text(RichText::new(self.set.keys.show(c)).small().weak()).min_size(vec2(200.0, 24.0));
                    let r = ui.add_enabled(self.enabled(c), b);
                    if let Cmd::Finish(k) = c
                        && !self.tabs.is_empty()
                    {
                        // 下の項目を隠さないように、横に出す
                        let mut t = egui::Tooltip::for_enabled(&r);
                        t.popup = t.popup.align(egui::RectAlign::RIGHT_START);
                        t.show(|ui| self.try_process(ui, k));
                    }
                    if r.clicked() {
                        hit = Some(c);
                        ui.close();
                    }
                }
            });
        }
        hit
    }

    pub fn menu_bar(&mut self, ui: &mut Ui) {
        let mut run = None;
        egui::MenuBar::new().ui(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            ui.spacing_mut().button_padding = vec2(8.0, 4.0);
            if icon_button(ui, "home", self.home, Tip { name: "ホーム", help: "新しく作る、最近の作品を開く", ..Default::default() }).clicked() {
                run = Some(Cmd::Home);
            }
            for (name, list) in commands::MENUS {
                if !self.menu_shown(name) {
                    continue;
                }
                let m = ui.menu_button(*name, |ui| {
                    let hit = if *name == "画像処理" { self.process_menu(ui, list) } else { self.menu_items(ui, list) };
                    if hit.is_some() {
                        run = hit;
                    }
                });
                mark(ui.ctx(), &format!("メニュー {name}"), m.response.rect);
            }
            ui.add_space(6.0);
            for (c, i) in [(Cmd::Undo, "undo"), (Cmd::Redo, "redo")] {
                let Some(info) = commands::info(c) else { continue };
                if ui.add_enabled_ui(self.enabled(c), |ui| icon_button(ui, i, false, Tip { name: info.name, key: self.set.keys.show(c), ..Default::default() })).inner.clicked() {
                    run = Some(c);
                }
            }
            ui.add_space(8.0);
            let p = pal(ui);
            // 狭い窓では、右の保存と書き出しに重ならないように縮める
            let busy = self.jobs.busy + self.jobs.saving > 0;
            let room = ui.available_width() - if self.tabs.is_empty() { 0.0 } else { 156.0 + if busy { 20.0 } else { 0.0 } };
            let w = if room >= 182.0 {
                182.0
            } else if room >= 104.0 {
                104.0
            } else {
                32.0
            };
            let (r, res) = ui.allocate_exact_size(vec2(w, 27.0), Sense::click());
            ui.painter().rect(r, 4.0, p.field, Pen::new(1.0, if res.hovered() { p.acc } else { p.line }), StrokeKind::Inside);
            icon(ui.painter(), "find", r.left_center() + vec2(16.0, 0.0), 17.0, p.sub);
            if w > 40.0 {
                ui.painter().text(r.left_center() + vec2(if w > 120.0 { 32.0 } else { 28.0 }, 0.0), Align2::LEFT_CENTER, "機能を探す", font(13.0), p.sub);
            }
            if w > 120.0 {
                ui.painter().text(r.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, self.set.keys.show(Cmd::Find), font(11.5), p.sub);
            }
            res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "機能を探す"));
            if tip(
                res,
                Tip {
                    name: "機能を探す", help: "「フチ」「アートボード」など、他のソフトの呼び名でも見つかります", key: self.set.keys.show(Cmd::Find), ..Default::default()
                },
            )
            .clicked()
            {
                run = Some(Cmd::Find);
            }
            if !self.tabs.is_empty() {
                ui.with_layout(Layout::right_to_left(EAlign::Center), |ui| {
                    let out = primary(ui, "書き出し");
                    mark(ui.ctx(), "書き出しボタン", out.rect);
                    if out.clicked() {
                        run = Some(Cmd::Export);
                    }
                    ui.add_space(4.0);
                    if icon_button(ui, "save", false, Tip { name: "保存", key: self.set.keys.show(Cmd::Save), ..Default::default() }).clicked() {
                        run = Some(Cmd::Save);
                    }
                    if !self.home {
                        let t = Tip {
                            name: "案内", help: "手順と、今の道具の使い方を出す。隠れていれば前に出す", key: self.set.keys.show(Cmd::Coach), ..Default::default()
                        };
                        if icon_button(ui, "guide", self.coach_on(), t).clicked() {
                            run = Some(Cmd::Coach);
                        }
                    }
                    if self.jobs.busy + self.jobs.saving > 0 {
                        ui.add(egui::Spinner::new().size(16.0));
                    }
                });
            }
        });
        run.into_iter().for_each(|c| self.run(c, ui.ctx()));
    }

    /// 道具と選んだ物で、中身が変わるバー。
    pub fn option_bar(&mut self, ui: &mut Ui) {
        let id = egui::Id::unique("options ahead");
        // 矢印で送った分。毎回、少しずつ近づける
        let mut ahead: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0.0);
        ui.style_mut().always_scroll_the_only_direction = true;
        let out = ScrollArea::horizontal()
            .id_salt("options")
            .auto_shrink(false)
            .scroll_source(egui::scroll_area::ScrollSource::MOUSE_WHEEL)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                if ahead != 0.0 {
                    let step = if ahead.abs() < 2.0 { ahead } else { ahead * 0.4 };
                    ui.scroll_with_delta_animation(vec2(-step, 0.0), egui::style::ScrollAnimation::none());
                    ahead -= step;
                    ui.ctx().request_repaint();
                }
                self.options(ui)
            });
        let (r, at) = (out.inner_rect, out.state.clamped_offset().x);
        let rest = out.content_size.x - r.width() - at;
        for (show, name, label, x, by) in [(at > 1.0, "left", "前の項目を見る", r.left() + 11.0, -0.6), (rest > 1.0, "right", "続きの項目を見る", r.right() - 11.0, 0.6)]
        {
            if show {
                let b = Rect::from_center_size(pos2(x, r.center().y), vec2(24.0, 30.0));
                let res = ui.interact(b, id.with(name), Sense::click());
                let p = pal(ui);
                ui.painter().rect_filled(b.expand2(vec2(3.0, 6.0)), 0.0, p.panel);
                ui.painter().rect_filled(b, 4.0, if res.hovered() { p.hover } else { p.field });
                icon(ui.painter(), name, b.center(), 15.0, p.ink);
                if tip(named(res, ui, false, label), Tip::new(label)).clicked() {
                    ahead = r.width() * by;
                    ui.ctx().request_repaint();
                }
            }
        }
        ui.ctx().data_mut(|d| d.insert_temp(id, ahead));
    }

    fn options(&mut self, ui: &mut Ui) {
        let mut run = None;
        ui.horizontal_centered(|ui| {
            self.record_mark(ui);
            let what = |ui: &mut Ui, i: &str, name: &str| {
                let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                icon(ui.painter(), i, r.center(), 18.0, pal(ui).ink);
                ui.add(egui::Label::new(RichText::new(name).font(bold(13.0))).extend());
                ui.separator();
            };
            let t = &self.tabs[self.cur];
            if self.tool != Tool::Select && t.typing.is_none() {
                let i = tool_info(self.tool);
                what(ui, i.icon, i.name);
                if self.tool == Tool::Warp {
                    return self.warp_bar(ui, &mut run);
                }
                if matches!(self.tool, Tool::Region | Tool::Pen | Tool::Brush | Tool::Eraser) {
                    return self.tool_options(ui, &mut run);
                }
                if self.tool == Tool::Shape {
                    let names: Vec<(&str, &str)> = SHAPES.iter().map(|s| (s.0, s.1)).collect();
                    if let Some(n) = seg(ui, &names, self.shape, None) {
                        self.shape = n;
                    }
                    self.stamp_chip(ui);
                }
                if matches!(self.tool, Tool::Shape | Tool::Text | Tool::Fill | Tool::Drop) {
                    ui.label("色");
                    chip(ui, &Fill::Solid(self.color), false, "次に描くもの");
                }
                let name = self.stamp_name();
                let help = match i.tool {
                    Tool::Shape if !name.is_empty() => format!("ドラッグした大きさで「{name}」を描く。Shiftで元の縦横の割合。"),
                    _ => i.help.into(),
                };
                hint(ui, &help);
                return;
            }
            let sel = t.sel.len();
            if sel > 1 {
                what(ui, "select", &format!("{sel}個を選択中"));
                self.align_buttons(ui, &mut run);
                if button(ui, "フォルダにまとめる").clicked() {
                    run = Some(Cmd::Group);
                }
                return;
            }
            let Some(l) = t.one().cloned() else {
                let Some(s) = t.doc.screen(t.screen) else { return };
                what(ui, "board", &s.name);
                ui.label(RichText::new(format!("{} × {} px", s.width, s.height)).color(pal(ui).sub));
                for (c, name) in [(Cmd::AddScreen, "画面を追加"), (Cmd::Place, "絵を配置…")] {
                    if button(ui, name).clicked() {
                        run = Some(c);
                    }
                }
                return;
            };
            let (i, name) = kind_name(&l);
            what(ui, i, name);
            let mut target = None;
            match &l.content {
                Content::Text(x) => {
                    self.font_button(ui, &x.font, 176.0);
                    ui.label(RichText::new("大きさ").color(pal(ui).sub));
                    if let Some(v) = text_field(ui, ("size", l.id), &format!("{:.0}", x.size), 48.0, "").and_then(|s| parse_number(&s)) {
                        self.set_text("文字の大きさ", None, |t| t.size = v.clamp(1.0, 4000.0));
                    }
                    self.align_text(ui, x);
                    ui.label(RichText::new("文字色").color(pal(ui).sub));
                    if chip(ui, &x.fill, self.tabs[self.cur].target == Target::Fill, "文字").clicked() {
                        target = Some(Target::Fill);
                    }
                }
                Content::Shape(s) => {
                    ui.label(RichText::new("塗り").color(pal(ui).sub));
                    if chip(ui, &s.fill, self.tabs[self.cur].target == Target::Fill, "塗り").clicked() {
                        target = Some(Target::Fill);
                    }
                }
                Content::Image { asset, .. } => {
                    let name = self.tabs[self.cur].doc.assets.get(asset).map(|a| a.name.clone()).unwrap_or_default();
                    ui.scope(|ui| {
                        ui.set_max_width(240.0);
                        ui.add(egui::Label::new(RichText::new(name).color(pal(ui).sub)).truncate());
                    });
                    if self.enabled(Cmd::Sai) && button(ui, "sai2で開く").clicked() {
                        run = Some(Cmd::Sai);
                    }
                }
                Content::Paint { .. } => {
                    for (c, name) in [(Cmd::Tool(Tool::Brush), "続きを描く"), (Cmd::Tool(Tool::Eraser), "消す")] {
                        if button(ui, name).clicked() {
                            run = Some(c);
                        }
                    }
                }
                Content::Finish(f) => self.finish_bar(ui, f, &mut run),
                Content::Folder(f) => {
                    if l.slot().is_some() {
                        let full = self.enabled(Cmd::SlotInside);
                        if button(ui, if full { "絵を入れ替える…" } else { "絵を入れる…" }).clicked() {
                            run = Some(Cmd::SlotSwap);
                        }
                        if full && button(ui, "中の絵を動かす").clicked() {
                            run = Some(Cmd::SlotInside);
                        }
                    } else if f.part.is_some() && button(ui, "中を編集").clicked() {
                        run = Some(Cmd::EnterPart);
                    }
                }
            }
            if let Some(s) = l.effects.strokes.first() {
                ui.label(RichText::new("縁取り").color(pal(ui).sub));
                if chip(ui, &Fill::Solid(s.color), self.tabs[self.cur].target == Target::Stroke(0), "縁取り").clicked() {
                    target = Some(Target::Stroke(0));
                }
            }
            target.into_iter().for_each(|t| self.tabs[self.cur].target = t);
            if let Some(v) = Bar::new("不透明度", 0.0..=100.0, "%").width(150.0).show(ui, l.opacity * 100.0) {
                self.tabs[self.cur].edit_sel("不透明度", Some("opacity"), |l| l.opacity = (v / 100.0).clamp(0.0, 1.0));
            }
            if ui.available_width() > 190.0 && l.finish().is_none() && !crate::finishes::is_set(&l) {
                self.align_buttons(ui, &mut run);
            }
        });
        run.into_iter().for_each(|c| self.run(c, ui.ctx()));
    }

    fn align_buttons(&self, ui: &mut Ui, run: &mut Option<Cmd>) {
        let many = self.tabs[self.cur].sel.len() > 1;
        ui.spacing_mut().item_spacing.x = 1.0;
        for (c, i, name) in ALIGNS {
            if icon_button(ui, i, false, Tip { name, help: if many { "選んだものどうしを揃えます" } else { "画面を基準に揃えます" }, ..Default::default() }).clicked()
            {
                *run = Some(c);
            }
        }
        if self.tabs[self.cur].sel.len() > 2 {
            for (c, name) in [(Cmd::Spread(true), "左右に等間隔"), (Cmd::Spread(false), "上下に等間隔")] {
                if button(ui, name).clicked() {
                    *run = Some(c);
                }
            }
        }
        ui.spacing_mut().item_spacing.x = 7.0;
    }

    fn align_text(&mut self, ui: &mut Ui, x: &Text) {
        let names = if x.vertical { ["上揃え", "中央揃え", "下揃え"] } else { ["左揃え", "中央揃え", "右揃え"] };
        let all = [Align::Start, Align::Center, Align::End];
        let icons = if x.vertical { [":at", ":am", ":ab"] } else { [":tl", ":tc", ":tr"] };
        let items: Vec<(&str, &str)> = icons.into_iter().zip(names).collect();
        if let Some(n) = seg(ui, &items, all.iter().position(|a| *a == x.align).unwrap_or(0), None) {
            self.tabs[self.cur].edit_text_in_place("文字揃え", |t| t.align = all[n]);
        }
    }

    /// 選んでいる文字をまとめて変える。
    fn set_text(&mut self, label: &str, key: Option<&str>, mut f: impl FnMut(&mut Text)) {
        self.tabs[self.cur].edit_sel(label, key, |l| {
            if let Content::Text(t) = &mut l.content {
                f(t)
            }
        });
    }

    // ---- 書体

    fn font_button(&mut self, ui: &mut Ui, name: &str, width: f32) {
        let p = pal(ui);
        let fonts = self.fonts.clone();
        let family = fonts.family(name);
        let label = family.map_or_else(|| format!("{name}（このPCにない）"), |f| f.label.clone());
        let (r, res) = ui.allocate_exact_size(vec2(width, 27.0), Sense::click());
        ui.painter().rect(r, 4.0, p.field, Pen::new(1.0, if res.hovered() { p.acc } else { p.line }), StrokeKind::Inside);
        let g = ui.painter().layout(label.clone(), font(13.0), p.ink, f32::INFINITY);
        ui.painter().with_clip_rect(r.shrink2(vec2(9.0, 0.0)).with_max_x(r.right() - 24.0)).galley(r.left_center() + vec2(9.0, -g.size().y / 2.0), g, p.ink);
        icon(ui.painter(), "down", r.right_center() - vec2(13.0, 0.0), 15.0, p.sub);
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, format!("書体 {label}")));
        let res = tip(res, Tip { name: "書体", help: "押すと、見本を見ながら選べます", ..Default::default() });
        let mut picked = None;
        let sid = res.id.with("find");
        let opened = res.clicked();
        Popup::from_toggle_button_response(&res).close_behavior(PopupCloseBehavior::CloseOnClickOutside).width(330.0).show(|ui| {
            ui.set_width(330.0);
            let mut q = ui.data(|d| d.get_temp::<String>(sid)).unwrap_or_default();
            if opened {
                q.clear();
            }
            let e = ui.add(TextEdit::singleline(&mut q).align(Align2::LEFT_CENTER).hint_text("書体の名前で探す").desired_width(f32::INFINITY));
            if opened {
                e.request_focus();
            }
            ui.data_mut(|d| d.insert_temp(sid, q.clone()));
            let q = commands::fold(&q);
            let list: Vec<&gd_text::Family> =
                fonts.families().iter().filter(|f| q.is_empty() || commands::fold(&f.label).contains(&q) || commands::fold(&f.name).contains(&q)).collect();
            if list.is_empty() {
                note(ui, "見つかりませんでした");
            }
            let mut left = 3;
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().max_height(400.0).show_rows(ui, 48.0, list.len(), |ui, rows| {
                for f in &list[rows] {
                    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
                    let on = f.name == name;
                    let p = pal(ui);
                    ui.painter().rect_filled(
                        r,
                        3.0,
                        if on {
                            p.accbg
                        } else if res.hovered() {
                            p.hover
                        } else {
                            Color32::TRANSPARENT
                        },
                    );
                    ui.painter().text(r.left_top() + vec2(8.0, 3.0), Align2::LEFT_TOP, &f.label, font(11.5), p.sub);
                    res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &f.label));
                    match self.font_sample(ui, f, &mut left) {
                        Some((tex, size)) => {
                            ui.painter().image(
                                tex,
                                Rect::from_min_size(r.left_bottom() + vec2(8.0, -4.0 - size.y), size),
                                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }
                        None => ui.ctx().request_repaint(),
                    }
                    if res.clicked() {
                        picked = Some(f.name.clone());
                        ui.close();
                    }
                }
            });
        });
        if let Some(f) = picked {
            let weights = fonts.family(&f).map(|f| f.weights.clone()).unwrap_or_default();
            self.set.font = Some(f.clone());
            self.set_text("書体", None, |t| {
                t.font.clone_from(&f);
                t.weight = weights.iter().copied().min_by_key(|w| w.abs_diff(t.weight)).unwrap_or(400);
            });
        }
    }

    /// 書体の見本。1回の描画で作る数を抑え、一覧を滑らかに動かす。
    fn font_sample(&mut self, ui: &Ui, f: &gd_text::Family, left: &mut usize) -> Option<(egui::TextureId, egui::Vec2)> {
        let dark = ui.visuals().dark_mode;
        let key = format!("font {dark} {}", f.name);
        let k = ui.ctx().pixels_per_point();
        if !self.thumbs.named.contains_key(&key) {
            if *left == 0 {
                return None;
            }
            *left -= 1;
            let c = pal(ui).ink;
            let weight = f.weights.iter().copied().min_by_key(|w| w.abs_diff(500)).unwrap_or(400);
            let text = Text {
                text: if f.japanese { "あア永遠の夜 Aa1".into() } else { "Hamburg Aa123".into() },
                font: f.name.clone(),
                weight,
                size: 19.0 * k as f64,
                fill: Fill::Solid(Color([c.r(), c.g(), c.b(), 255])),
                align: Align::Start,
                vertical: false,
                line_height: 1.0,
                spacing: 0.0,
                ..Default::default()
            };
            let mut d = Document::new("", (300.0 * k) as u32, (24.0 * k) as u32, None);
            d.screens[0].layers.push(Layer::new(900, Content::Text(text)));
            let s = Renderer::new(self.fonts.clone()).scenes(&d).remove(0);
            let img = ColorImage::from_rgba_unmultiplied([s.width as usize, s.height as usize], &s.flatten());
            self.thumbs.named.insert(key.clone(), ui.ctx().load_texture("font", img, TextureOptions::LINEAR));
        }
        let t = &self.thumbs.named[&key];
        Some((t.id(), t.resolution_vec2() / k))
    }

    // ---- 道具

    pub fn tool_bar(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        // 手順に要る道具だけを出す。選んでいる道具は、隠さない
        let list: Vec<_> = TOOLS.iter().filter(|t| t.as_ref().is_none_or(|i| i.tool == self.tool || self.tool_shown(i.tool))).collect();
        let n = list.iter().filter(|t| t.is_some()).count() as f32;
        let more = self.kit_of_now().is_some();
        let gaps = (list.len() as f32 - n) * 11.0 + if more { 30.0 } else { 0.0 };
        let most = if self.set.labels { 45.0 } else { 36.0 };
        let h = ((ui.available_height() - gaps) / n - 2.0).clamp(most - 11.0, most);
        for t in list {
            let Some(i) = t else {
                let r = ui.available_rect_before_wrap();
                ui.painter().hline(r.x_range().shrink(6.0), r.top() + 4.0, Pen::new(1.0, pal(ui).soft));
                ui.add_space(9.0);
                continue;
            };
            let mut key = self.set.keys.of(Cmd::Tool(i.tool)).join("／");
            if i.tool == Tool::Hand {
                key = if key.is_empty() { "スペース".into() } else { format!("{key}／スペース") };
            }
            let b = tool_button(ui, i.icon, self.tool == i.tool, self.set.labels, h, Tip { name: i.name, help: i.help, key: &key, also: i.also });
            mark(ui.ctx(), if i.tool == Tool::Text { "文字の道具" } else { i.name }, b.rect);
            if b.clicked() {
                self.set_tool(i.tool);
            }
        }
        if more {
            let all = self.all_tools();
            let (name, help) =
                if all { ("道具を絞る", "この手順で使う道具だけにする") } else { ("ほかの道具も出す", "全部の道具とメニューを出す") };
            ui.vertical_centered(|ui| {
                if sized_icon(ui, if all { "minus" } else { "plus" }, false, Tip { name, help, ..Default::default() }, 26.0, 16.0).clicked() {
                    self.show_all_tools(!all);
                }
            });
        }
    }

    pub fn tab_bar(&mut self, ui: &mut Ui) {
        let (mut show, mut close) = (None, None);
        ScrollArea::horizontal().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                for (i, t) in self.tabs.iter().enumerate() {
                    let p = pal(ui);
                    let on = i == self.cur;
                    let name = if t.is_modified() || t.typing.is_some() { format!("{} *", t.name) } else { t.name.clone() };
                    let g = ui.painter().layout_no_wrap(name.clone(), font(13.0), if on { p.ink } else { p.sub });
                    let (r, res) = ui.allocate_exact_size(vec2(g.size().x + 42.0, 30.0), Sense::click());
                    ui.painter().rect_filled(
                        r,
                        0.0,
                        if on {
                            p.panel
                        } else if res.hovered() {
                            p.hover
                        } else {
                            p.head
                        },
                    );
                    ui.painter().galley(r.left_center() + vec2(13.0, -g.size().y / 2.0), g, p.ink);
                    res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &name));
                    let x = Rect::from_center_size(r.right_center() - vec2(14.0, 0.0), vec2(20.0, 20.0));
                    let cr = ui.interact(x, res.id.with("close"), Sense::click());
                    if cr.hovered() {
                        ui.painter().rect_filled(x, 4.0, p.soft);
                    }
                    if on || res.hovered() || cr.hovered() {
                        icon(ui.painter(), "close", x.center(), 13.0, p.sub);
                    }
                    if cr.clicked() || res.middle_clicked() {
                        close = Some(i);
                    } else if res.clicked() {
                        show = Some(i);
                    }
                    if let Some(p) = &t.path {
                        res.on_hover_text(p.display().to_string());
                    }
                }
            });
        });
        show.into_iter().for_each(|i| self.show_tab(i));
        close.into_iter().for_each(|i| self.close_tab(i));
    }

    /// 今できる操作の案内と、見え方の調整。
    pub fn status_bar(&mut self, ui: &mut Ui) {
        let t = &self.tabs[self.cur];
        let hints: &[(&str, &str)] = if t.typing.is_some() {
            &[("Esc", "終わる"), ("Enter", "改行"), ("Shift＋矢印", "範囲を選ぶ")]
        } else if self.spotting().is_some() {
            &[("クリック", "そこから続く、近い色の所を消す"), ("Ctrl+Z", "戻す"), ("Esc", "終わる")]
        } else {
            match self.tool {
                Tool::Select => match t.one().map(|l| &l.content) {
                    None if t.inside.is_some() => &[("クリック", "部品の中のものを選ぶ"), ("Esc", "部品の編集を終わる")],
                    None if t.sel.is_empty() => &[("クリック", "選ぶ"), ("ダブルクリック", "文字を書き換える"), ("スペース＋ドラッグ", "表示を動かす"), ("ホイール", "拡大・縮小")],
                    None => &[("ドラッグ", "まとめて動かす"), ("Shift＋クリック", "足す・外す"), ("Ctrl+G", "フォルダにまとめる")],
                    Some(Content::Text(_)) => {
                        &[("ダブルクリック", "文字を書き換える"), ("ドラッグ", "動かす"), ("角をドラッグ", "大きさを変える"), ("Shift＋クリック", "一緒に選ぶ")]
                    }
                    Some(Content::Folder(Folder { part: Some(p), .. })) if p.slice.is_some() => {
                        &[("ダブルクリック", "中を編集"), ("辺をドラッグ", "角を保って伸ばす"), ("角をドラッグ", "全体の大きさ"), ("緑の線", "伸ばさない範囲")]
                    }
                    Some(Content::Folder(Folder { part: Some(_), .. })) => {
                        &[("ダブルクリック", "中を編集"), ("ドラッグ", "動かす"), ("Ctrl＋Shift＋クリック", "中のものを直接選ぶ")]
                    }
                    Some(Content::Finish(f)) if f.kind.has_spot() => &[("丸い印をドラッグ", "光や影の中心を動かす"), ("Ctrl+Z", "戻す")],
                    Some(Content::Finish(_)) => &[("右のプロパティ", "強さや色を変える"), ("見本帳", "別の効果に入れ替える")],
                    Some(Content::Folder(_)) => &[("ドラッグ", "フォルダごと動かす"), ("クリック", "中のものを選ぶ"), ("Ctrl+Shift+G", "まとまりを解除")],
                    Some(_) => &[("ドラッグ", "動かす"), ("角をドラッグ", "大きさを変える"), ("Alt＋ドラッグ", "複製"), ("Shift＋クリック", "一緒に選ぶ")],
                },
                Tool::Warp => self.warp_hints(),
                Tool::Text => &[("クリック", "そこに文字を置く"), ("右クリック", "色を取る")],
                Tool::Shape if self.shape >= SHAPES.len() => &[("ドラッグ", "描く"), ("Shift", "元の縦横の割合"), ("右クリック", "色を取る")],
                Tool::Shape => &[("ドラッグ", "描く"), ("Shift", "正方形・正円"), ("右クリック", "色を取る")],
                Tool::Region if t.region.is_some() => &[("Delete", "囲んだ所を消す"), ("囲みの中をドラッグ", "囲みを動かす"), ("Esc", "やめる")],
                Tool::Region => &[("ドラッグ", "囲む"), ("Shift", "正方形・正円"), ("クリック", "切り抜くものを選ぶ")],
                Tool::Pen if t.drawing.is_some() => {
                    &[("クリック", "次の点を置く"), ("ドラッグ", "曲線にする"), ("Enter", "描き終わる"), ("Backspace", "1つ戻す"), ("Shift", "真っすぐ")]
                }
                Tool::Pen if t.sel.is_empty() => &[("クリック", "点を置く"), ("ドラッグ", "曲線にする"), ("右クリック", "色を取る")],
                Tool::Pen => &[("点をドラッグ", "形を直す"), ("Alt＋クリック", "角・曲線を切り替え"), ("線の途中をクリック", "点を足す"), ("Delete", "点を消す")],
                Tool::Brush => &[("ドラッグ", "描く"), ("Shift＋クリック", "真っすぐつなぐ"), ("右クリック", "色を取る"), ("[ ]", "大きさ"), ("Ctrl+Alt＋ドラッグ", "大きさ")],
                Tool::Eraser => &[("ドラッグ", "消す"), ("Shift＋クリック", "真っすぐ消す"), ("[ ]", "大きさ"), ("Ctrl+Alt＋ドラッグ", "大きさ")],
                Tool::Fill => &[("クリック", "今の色で塗る"), ("右クリック", "色を取る")],
                Tool::Drop => &[("クリック", "色を取る")],
                Tool::Screen => &[("何もない所をドラッグ", "画面を作る"), ("画面をドラッグ", "画面を動かす")],
                Tool::Hand => &[("ドラッグ", "表示を動かす"), ("Alt＋スペース＋ドラッグ", "回転")],
            }
        };
        let mut run = None;
        ui.horizontal_centered(|ui| {
            ui.with_layout(Layout::right_to_left(EAlign::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let keys = &self.set.keys;
                let v = &mut self.tabs[self.cur].view;
                let mid = v.center();
                if icon_button(ui, "fit", false, Tip { name: "全体を表示", key: keys.show(Cmd::Fit), ..Default::default() }).clicked() {
                    run = Some(Cmd::Fit);
                }
                let (r, res) = ui.allocate_exact_size(vec2(46.0, 24.0), Sense::click());
                ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, format!("{:.0}%", v.zoom * 100.0), font(12.5), pal(ui).ink);
                if tip(res, Tip { name: "実寸で表示", help: "押すと100%にします", key: keys.show(Cmd::Actual), ..Default::default() }).clicked() {
                    run = Some(Cmd::Actual);
                }
                if icon_button(ui, "plus", false, Tip { name: "拡大", key: keys.show(Cmd::ZoomIn), ..Default::default() }).clicked() {
                    run = Some(Cmd::ZoomIn);
                }
                let mut z = v.zoom.log2();
                ui.spacing_mut().slider_width = 80.0;
                if ui.add(egui::Slider::new(&mut z, -5.0..=5.0).show_value(false)).changed() {
                    v.change(mid, |v| v.zoom = 2f64.powf(z));
                }
                if icon_button(ui, "minus", false, Tip { name: "縮小", key: keys.show(Cmd::ZoomOut), ..Default::default() }).clicked() {
                    run = Some(Cmd::ZoomOut);
                }
                if icon_button(
                    ui,
                    "flip",
                    v.flip,
                    Tip { name: "表示を左右反転", help: "絵は変えずに、見え方だけを裏返します", key: keys.show(Cmd::FlipView), ..Default::default() },
                )
                .clicked()
                {
                    run = Some(Cmd::FlipView);
                }
                if v.rot != 0.0 || ui.available_width() > 420.0 {
                    let (r, res) = ui.allocate_exact_size(vec2(36.0, 24.0), Sense::click());
                    ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, format!("{:.0}°", v.rot), font(12.5), pal(ui).ink);
                    if tip(res, Tip { name: "表示の回転を戻す", ..Default::default() }).clicked() {
                        run = Some(Cmd::ResetRotation);
                    }
                    let mut a = v.rot;
                    let s = ui.add(egui::Slider::new(&mut a, -180.0..=180.0).show_value(false));
                    if s.changed() {
                        v.change(mid, |v| v.rot = if a.abs() < 4.0 { 0.0 } else { a.round() });
                    }
                    tip(s, Tip { name: "表示の回転", help: "Alt＋スペース＋ドラッグでも回せます", ..Default::default() });
                }
                ui.with_layout(Layout::left_to_right(EAlign::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                    for (n, (k, what)) in hints.iter().enumerate() {
                        // 変えられるキーは、今の割り当てで出す
                        let k = match *k {
                            "Ctrl+G" => self.set.keys.show(Cmd::Group),
                            "Ctrl+Shift+G" => self.set.keys.show(Cmd::Ungroup),
                            k => k,
                        };
                        if k.is_empty() {
                            continue;
                        }
                        // 途中で切れるくらいなら、その案内は出さない
                        let w = |s: &str, f| ui.painter().layout_no_wrap(s.to_owned(), f, Color32::WHITE).size().x;
                        if w(k, bold(12.5)) + w(what, font(12.5)) + 26.0 > ui.available_width() {
                            break;
                        }
                        if n > 0 {
                            ui.separator();
                        }
                        ui.label(RichText::new(k).font(bold(12.5)));
                        ui.label(RichText::new(*what).font(font(12.5)).color(pal(ui).sub));
                    }
                });
            });
        });
        run.into_iter().for_each(|c| self.run(c, ui.ctx()));
    }

    // ---- 右の列

    /// 見出し付きの枠。畳んでいれば`None`。
    fn pane(&mut self, ui: &mut Ui, n: usize, area: Rect, title: &str, extra: impl FnOnce(&mut Self, &mut Ui)) -> Option<Rect> {
        let p = pal(ui);
        let head = Rect::from_min_size(area.min, vec2(area.width(), HEAD));
        ui.painter().rect_filled(head, 0.0, p.head);
        ui.painter().hline(head.x_range(), head.top(), Pen::new(1.0, p.line));
        let res = ui.interact(head.with_max_x(head.left() + 110.0), ui.scope_id().with(("pane", n)), Sense::click());
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
        icon(ui.painter(), if self.fold[n] { "right" } else { "down" }, head.left_center() + vec2(14.0, 0.0), 15.0, p.sub);
        ui.painter().text(head.left_center() + vec2(28.0, 0.0), Align2::LEFT_CENTER, title, bold(13.0), p.ink);
        if res.clicked() {
            self.fold[n] = !self.fold[n];
        }
        mark(ui.ctx(), title, if self.fold[n] { head } else { area });
        ui.scope_builder(UiBuilder::new().max_rect(head.shrink2(vec2(4.0, 2.0))).layout(Layout::right_to_left(EAlign::Center)), |ui| extra(self, ui));
        (!self.fold[n]).then(|| Rect::from_min_max(head.left_bottom(), area.max))
    }

    fn body(&mut self, ui: &mut Ui, r: Rect, add: impl FnOnce(&mut Self, &mut Ui)) {
        ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
            ui.set_clip_rect(r.intersect(ui.clip_rect()));
            add(self, ui);
        });
    }

    /// `which`は、上から並べる枠（0:色 1:プロパティ 2:レイヤー）。
    pub fn column(&mut self, ui: &mut Ui, which: &[usize]) {
        let all = ui.available_rect_before_wrap();
        let heads = which.len() as f32 * HEAD;
        let mut free = (all.height() - heads).max(0.0);
        // 低い窓では、色を小さくして、プロパティの場所を空ける
        let short = all.height() < 600.0;
        let color = if which.contains(&0) && !self.fold[0] { if short { COLOR - 34.0 } else { COLOR }.min(free) } else { 0.0 };
        free -= color;
        let both = which.contains(&1) && which.contains(&2) && !self.fold[1] && !self.fold[2];
        let layers = match (which.contains(&2), which.contains(&1)) {
            (true, _) if self.fold[2] => 0.0,
            (true, true) if both => {
                let least = if short { 150.0 } else { 210.0 };
                match self.set.layers_part {
                    Some(k) => (free * k).clamp(130.0, (free - 60.0).max(130.0)).min(free),
                    None => (free * 0.5).max(least).min(free),
                }
            }
            (true, _) => free,
            _ => 0.0,
        };
        let props = free - layers;
        let mut y = all.top();
        for &n in which {
            let h = HEAD + if self.fold[n] { 0.0 } else { [color, props, layers][n] };
            let area = Rect::from_min_size(pos2(all.left(), y), vec2(all.width(), h));
            y += h;
            match n {
                0 => {
                    let head = |a: &mut Self, ui: &mut Ui| {
                        if book_button(ui, a.book.is_some()).clicked() {
                            a.toggle_book(None);
                        }
                    };
                    if let Some(r) = self.pane(ui, 0, area, "色", head) {
                        self.body(ui, r.shrink2(vec2(12.0, if short { 6.0 } else { 10.0 })), |a, ui| a.color_pane(ui, short));
                    }
                }
                1 => {
                    let r = self.pane(ui, 1, area, "プロパティ", |a, ui| {
                        if seg(ui, &[("かんたん", ""), ("くわしい", "")], a.set.pro as usize, None).is_some() {
                            a.set.pro = !a.set.pro;
                        }
                    });
                    if let Some(r) = r {
                        self.body(ui, r, |a, ui| {
                            ScrollArea::vertical().id_salt("props").auto_shrink(false).show(ui, |ui| {
                                egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 12, top: 3, bottom: 12 }).show(ui, |ui| a.props(ui));
                            });
                        });
                    }
                }
                _ => {
                    if let Some(r) = self.pane(ui, 2, area, "レイヤー", |_, _| {}) {
                        self.body(ui, r, |a, ui| a.layers(ui));
                    }
                    if both {
                        self.splitter(ui, area, free);
                    }
                }
            }
        }
        ui.allocate_rect(all, Sense::hover());
    }

    /// プロパティとレイヤーの境目。引くと、場所の分け方を変える。
    fn splitter(&mut self, ui: &mut Ui, area: Rect, free: f32) {
        let line = Rect::from_min_max(pos2(area.left(), area.top() - 4.0), pos2(area.right(), area.top() + 5.0));
        let res = ui.interact(line, ui.scope_id().with("split"), Sense::click_and_drag());
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Splitter, true, "プロパティとレイヤーの境目"));
        if res.hovered() || res.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            ui.painter().hline(area.x_range(), area.top(), Pen::new(2.0, pal(ui).acc));
        }
        if res.double_clicked() {
            self.set.layers_part = None;
        } else if res.dragged()
            && let Some(at) = res.interact_pointer_pos()
            && free > 0.0
        {
            self.set.layers_part = Some(((area.bottom() - HEAD - at.y) / free).clamp(0.05, 0.95));
        }
        res.on_hover_text("引くと、広さを変えられます。ダブルクリックで元の広さ");
    }

    // ---- 色

    pub fn current_color(&self) -> Color {
        let t = &self.tabs[self.cur];
        t.one().filter(|_| self.colors_layer()).and_then(|l| t.target.get(l)).or_else(|| self.line_color()).unwrap_or(self.color)
    }
    /// 色を選ぶと、選んでいる物の色が変わるか。ブラシを持っている時は、これから描く色だけを変える。
    pub fn colors_layer(&self) -> bool {
        self.tool != Tool::Brush
    }
    pub fn apply_color(&mut self, c: Color) {
        if !self.colors_layer() {
            return (self.color, self.color_own) = (c, true);
        }
        let line = self.line_color().is_some();
        let t = &mut self.tabs[self.cur];
        let target = t.target;
        if let (Target::Craft(i), Some(id)) = (target, t.one().filter(|l| target.get(l).is_some()).map(|l| l.id)) {
            t.edit("色", Some(&format!("craft color{id} {i}")), |d| d.remake(id, |k| k.colors[i] = c));
        } else if t.one().is_some_and(|l| target.get(l).is_some()) {
            t.edit_sel("色", Some(&format!("color{target:?}")), |l| target.set(l, c));
        } else if line {
            self.set_line_color(c);
        } else if t.sel.len() > 1 {
            t.edit_sel("色", Some("color"), |l| match &mut l.content {
                Content::Finish(f) => f.recolor(c),
                _ => l.fill_mut().into_iter().for_each(|f| *f = Fill::Solid(c)),
            });
        }
        (self.color, self.color_own) = (c, true);
    }

    fn color_pane(&mut self, ui: &mut Ui, small: bool) {
        let p = pal(ui);
        let now = self.current_color();
        self.hsv.update(now);
        let o = ui.available_rect_before_wrap().min;
        let (side, outer, inner, half) = if small { (110.0f32, 54.0f32, 42.0f32, 29.0f32) } else { (134.0, 66.0, 52.0, 36.0) };
        let wheel = Rect::from_min_size(o, vec2(side, side));
        let c = wheel.center();
        let sq = Rect::from_center_size(c, vec2(half * 2.0, half * 2.0));
        let res = ui.interact(wheel, ui.scope_id().with("wheel"), Sense::click_and_drag());
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColorWell, true, "カラーサークル"));
        if res.is_pointer_button_down_on()
            && let Some(at) = res.interact_pointer_pos()
        {
            let key = res.id.with("ring");
            if ui.input(|i| i.pointer.any_pressed()) {
                ui.data_mut(|d| d.insert_temp(key, at.distance(c) > inner - 3.0 && !sq.expand(2.0).contains(at)));
            }
            let mut h = self.hsv;
            if ui.data(|d| d.get_temp(key)).unwrap_or(false) {
                h.h = ((at - c).angle().to_degrees() as f64 + 450.0) % 360.0;
            } else {
                h.s = ((at.x - sq.left()) / sq.width()).clamp(0.0, 1.0) as f64;
                h.v = 1.0 - ((at.y - sq.top()) / sq.height()).clamp(0.0, 1.0) as f64;
            }
            if h != self.hsv {
                self.hsv = h;
                self.apply_color(h.color());
            }
        }
        let h = self.hsv;
        // 輪
        let mut m = Mesh::default();
        const N: u32 = 96;
        for i in 0..=N {
            let a = (i as f32 / N as f32 * 360.0 - 90.0).to_radians();
            let col = color32(crate::state::Hsv { h: i as f64 / N as f64 * 360.0, s: 1.0, v: 1.0 }.color());
            let d = vec2(a.cos(), a.sin());
            m.colored_vertex(c + d * inner, col);
            m.colored_vertex(c + d * outer, col);
            if i < N {
                m.add_triangle(i * 2, i * 2 + 1, i * 2 + 2);
                m.add_triangle(i * 2 + 1, i * 2 + 2, i * 2 + 3);
            }
        }
        // 四角
        let mut s = Mesh::default();
        const K: u32 = 12;
        for y in 0..=K {
            for x in 0..=K {
                let (u, v) = (x as f32 / K as f32, y as f32 / K as f32);
                s.colored_vertex(sq.lerp_inside(vec2(u, v)), color32(crate::state::Hsv { h: h.h, s: u as f64, v: 1.0 - v as f64 }.color()));
                if x < K && y < K {
                    let i = y * (K + 1) + x;
                    s.add_triangle(i, i + 1, i + K + 1);
                    s.add_triangle(i + 1, i + K + 1, i + K + 2);
                }
            }
        }
        let q = ui.painter();
        q.add(m);
        q.add(s);
        // 輪の縁のぎざぎざを隠す
        q.circle_stroke(c, outer, Pen::new(1.5, p.panel));
        q.circle_stroke(c, inner, Pen::new(1.5, p.panel));
        let a = (h.h as f32 - 90.0).to_radians();
        for at in [c + vec2(a.cos(), a.sin()) * (inner + outer) / 2.0, sq.lerp_inside(vec2(h.s as f32, 1.0 - h.v as f32))] {
            q.circle_stroke(at, 5.0, Pen::new(3.5, Color32::from_black_alpha(160)));
            q.circle_stroke(at, 5.0, Pen::new(2.0, Color32::WHITE));
        }

        let side = Rect::from_min_max(pos2(wheel.right() + 12.0, o.y), ui.max_rect().max);
        ui.scope_builder(UiBuilder::new().max_rect(side), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let t = &self.tabs[self.cur];
            // 長い名前で、塗りか縁取りかが隠れないように分ける
            let (whose, name) = match t.one().filter(|l| t.target.get(l).is_some()) {
                _ if !self.colors_layer() => ("いま変える色".into(), "ブラシの色".into()),
                Some(l) => (format!("「{}」の", t.doc.layer_name(l).chars().take(8).collect::<String>()), t.target.label(l)),
                None if t.sel.len() > 1 => (format!("{}個の", t.sel.len()), "塗り".into()),
                None if self.line_color().is_some() => ("選んだ絵の".into(), "線の色".into()),
                None => ("いま変える色".into(), "次に描くものの色".into()),
            };
            ui.add(egui::Label::new(RichText::new(whose).font(font(12.0)).color(p.sub)).truncate());
            ui.add(egui::Label::new(RichText::new(name).font(bold(12.5))).truncate());
            let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 21.0), Sense::click());
            let two = 26.0;
            ui.painter().rect_filled(r.with_max_x(r.right() - two - 4.0), 3.0, color32(now));
            ui.painter().rect_filled(r.with_min_x(r.right() - two), 3.0, color32(self.color2));
            ui.painter().rect_stroke(r.with_max_x(r.right() - two - 4.0), 3.0, Pen::new(1.0, p.line), StrokeKind::Inside);
            ui.painter().rect_stroke(r.with_min_x(r.right() - two), 3.0, Pen::new(1.0, p.line), StrokeKind::Inside);
            if tip(res, Tip { name: "2つの色を入れ替える", key: self.set.keys.show(Cmd::SwapColors), ..Default::default() }).clicked() {
                std::mem::swap(&mut self.color, &mut self.color2);
                let c = self.color;
                self.color_own = true;
                self.apply_color(c);
            }
            if let Some(c) = text_field(ui, "hex", &now.to_hex(), f32::INFINITY, "").and_then(|s| Color::parse(&s)) {
                self.apply_color(c);
            }
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            ui.spacing_mut().interact_size.y = 15.0;
            let w = (ui.available_width() - 20.0) / 6.0;
            for row in SWATCHES.chunks(6).take(if small { 1 } else { 2 }) {
                ui.horizontal(|ui| {
                    for &v in row {
                        let c = Color::hex(v);
                        let (r, res) = ui.allocate_exact_size(vec2(w, 15.0), Sense::click());
                        ui.painter().rect(r, 2.0, color32(c), Pen::new(1.0, if res.hovered() { p.acc } else { p.line }), StrokeKind::Inside);
                        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColorWell, true, c.to_hex()));
                        if res.clicked() {
                            self.apply_color(c);
                            self.tabs[self.cur].history.seal();
                        }
                    }
                });
            }
        });
    }

    // ---- プロパティ

    fn props(&mut self, ui: &mut Ui) {
        let mut run = None;
        self.brush_props(ui);
        if self.tabs[self.cur].sel.len() > 1 {
            self.join_props(ui, &mut run);
        }
        let t = &self.tabs[self.cur];
        if t.sel.len() > 1 {
            section(ui, &format!("{}個を選択中", t.sel.len()), None, |ui| {
                ui.horizontal(|ui| self.align_buttons_only(ui, &mut run));
                if t.sel.len() > 2 {
                    ui.horizontal(|ui| {
                        for (c, s) in [(Cmd::Spread(true), "左右に等間隔"), (Cmd::Spread(false), "上下に等間隔")] {
                            if button(ui, s).clicked() {
                                run = Some(c);
                            }
                        }
                    });
                }
                if wide(ui, "フォルダにまとめる").clicked() {
                    run = Some(Cmd::Group);
                }
                if wide(ui, "部品にする").clicked() {
                    run = Some(Cmd::MakePart);
                }
                if wide(ui, "ボタンにする").clicked() {
                    run = Some(Cmd::MakeButton);
                }
                if self.enabled(Cmd::LinkSame) {
                    if wide(ui, "見た目を揃えて連動させる").clicked() {
                        run = Some(Cmd::LinkSame);
                    }
                    note(ui, "最初に選んだ部品の見た目に、ほかを合わせます。その後は、1つ直すと全部変わります。文字はそのまま残ります。");
                }
            });
        } else if let Some(l) = t.one().cloned() {
            self.props_of(ui, &l, &mut run);
        } else if let Some(l) = t.inside.and_then(|i| t.doc.layer(i)) {
            let name = t.doc.layer_name(l);
            section(ui, &format!("{name}の中"), None, |ui| {
                if wide(ui, "編集を終わる").clicked() {
                    run = Some(Cmd::LeavePart);
                }
                note(ui, "クリックすると、部品の中の文字や図形を1つずつ選べます。新しく描いた物も、この部品の中に入ります。");
            });
        } else {
            self.screen_props(ui, &mut run);
        }
        run.into_iter().for_each(|c| self.run(c, ui.ctx()));
    }
    fn align_buttons_only(&self, ui: &mut Ui, run: &mut Option<Cmd>) {
        ui.spacing_mut().item_spacing.x = 1.0;
        for (c, i, name) in ALIGNS {
            if icon_button(ui, i, false, Tip::new(name)).clicked() {
                *run = Some(c);
            }
        }
    }

    fn screen_props(&mut self, ui: &mut Ui, run: &mut Option<Cmd>) {
        let t = &mut self.tabs[self.cur];
        let Some(s) = t.doc.screen(t.screen).cloned() else { return };
        section(ui, "画面", None, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("名前").color(pal(ui).sub));
                if let Some(v) = text_field(ui, ("screen name", s.id), &s.name, 190.0, "") {
                    t.edit("画面の名前", None, |d| d.screen_mut(s.id).into_iter().for_each(|s| s.name.clone_from(&v)));
                }
            });
            if s.print.is_some() {
                note(ui, &format!("紙では {}", crate::start::size_text(&s)));
            }
            ui.horizontal(|ui| {
                let w = number(ui, "幅", s.width as f64, 1.0..=16384.0);
                let h = number(ui, "高さ", s.height as f64, 1.0..=16384.0);
                if w.or(h).is_some() {
                    t.edit("画面の大きさ", None, |d| {
                        let Some(s) = d.screen_mut(s.id) else { return };
                        s.width = w.map_or(s.width, |v| v as u32);
                        s.height = h.map_or(s.height, |v| v as u32);
                    });
                }
            });
        });
        // 模様の部品では、先に出す
        if s.wrap {
            self.wrap_props(ui, &s, run);
        }
        let t = &mut self.tabs[self.cur];
        if let Some(p) = s.print {
            section(ui, "印刷", None, |ui| {
                ui.horizontal(|ui| {
                    let dpi = number(ui, "細かさ（dpi）", p.dpi, 1.0..=2400.0);
                    let bleed = number(ui, "塗り足し（mm）", p.bleed, 0.0..=50.0);
                    if dpi.or(bleed).is_some() {
                        let to = Print { dpi: dpi.unwrap_or(p.dpi), bleed: bleed.unwrap_or(p.bleed), ..p };
                        t.edit("印刷の設定", None, |d| d.screen_mut(s.id).into_iter().for_each(|s| s.print = Some(to)));
                    }
                });
                if p.spine > 0.0 {
                    ui.horizontal(|ui| {
                        ui.label("背の幅（mm）");
                        let v = text_field(ui, ("spine", s.id), &p.spine.to_string(), 56.0, "").and_then(|v| parse_number(&v)).map(|v| v.clamp(1.0, 60.0));
                        if let Some(v) = v.filter(|v| *v != p.spine) {
                            t.edit("背の幅", None, |d| crate::templates::change_spine(d, s.id, v));
                        }
                    });
                    note(ui, "青い点線が、背の折り目です。幅は、印刷所の表にある、紙とページ数の数字を使います。");
                }
                note(ui, "画素の数はそのままで、紙での大きさが変わります。赤い線は紙を切る位置で、書き出す絵には入りません。");
            });
        }
        self.tilt_props(ui, &s);
        self.stack_box(ui, None);
        self.shape_props(ui, run);
        if !s.wrap {
            self.wrap_props(ui, &s, run);
        }
        self.guide_props(ui, &s, run);
        self.screen_variants(ui, run);
        let t = &mut self.tabs[self.cur];
        section(ui, "背景", None, |ui| {
            if seg(ui, &[("色を付ける", ""), ("透明", "")], s.background.is_none() as usize, None).is_some() {
                let to = if s.background.is_some() { None } else { Some(Color::WHITE) };
                t.edit("画面の背景", None, |d| d.screen_mut(s.id).into_iter().for_each(|s| s.background = to));
            }
            note(
                ui,
                if s.background.is_some() {
                    "「塗り」の道具で、画面の何もない所をクリックしても変えられます。"
                } else {
                    "PNGで書き出すと、何もない所は透明になります。"
                },
            );
        });
        section(ui, "絵を入れる", None, |ui| {
            if wide(ui, "絵を配置…").clicked() {
                *run = Some(Cmd::Place);
            }
            note(ui, "PSDやPNGのファイルを、ここへドラッグしても置けます。sai2でコピーした絵は Ctrl+V で貼れます。");
        });
        let many = self.tabs[self.cur].doc.screens.len() > 1;
        section(ui, "この画面", None, |ui| {
            for (c, name) in [(Cmd::AddScreen, "画面を追加"), (Cmd::DuplicateScreen, "この画面を複製"), (Cmd::DeleteScreen, "この画面を削除")] {
                if (many || c != Cmd::DeleteScreen) && wide(ui, name).clicked() {
                    *run = Some(c);
                }
            }
            if many {
                note(ui, "左の「画面」の道具で、画面をドラッグして並べ替えられます。");
            }
        });
    }

    fn props_of(&mut self, ui: &mut Ui, l: &Layer, run: &mut Option<Cmd>) {
        let pro = self.set.pro;
        let cur = self.cur;
        if let Content::Finish(f) = &l.content {
            self.finish_props(ui, l, f, run);
            return self.variant_props(ui, l, run);
        }
        if let Content::Text(x) = &l.content {
            let rewrite = section(ui, "文字", Some("書き換える"), |ui| {
                self.font_button(ui, &x.font, ui.available_width());
                let weights = self.fonts.family(&x.font).map(|f| f.weights.clone()).unwrap_or_default();
                if weights.len() > 1 {
                    ComboBox::from_id_salt("weight").width(ui.available_width()).selected_text(weight_name(x.weight)).show_ui(ui, |ui| {
                        for w in weights {
                            if ui.selectable_label(w == x.weight, weight_name(w)).clicked() {
                                self.set_text("太さ", None, |t| t.weight = w);
                            }
                        }
                    });
                }
                if let Some(v) = Bar::new("大きさ", 8.0..=(x.size * 1.5).max(240.0).round(), "px").show(ui, x.size) {
                    self.set_text("文字の大きさ", Some("size"), |t| t.size = v.clamp(1.0, 4000.0));
                }
                if pro {
                    if let Some(v) = Bar::new("字間", -20.0..=100.0, "%").show(ui, x.spacing * 100.0) {
                        self.set_text("字間", Some("spacing"), |t| t.spacing = v / 100.0);
                    }
                    if let Some(v) = Bar::new("行間", 0.8..=2.4, "倍").step(0.05).show(ui, x.line_height) {
                        self.set_text("行間", Some("line"), |t| t.line_height = v.clamp(0.1, 10.0));
                    }
                }
                ui.horizontal(|ui| {
                    if seg(ui, &[("横書き", ""), ("縦書き", "")], x.vertical as usize, None).is_some() {
                        *run = Some(Cmd::Vertical);
                    }
                    self.align_text(ui, x);
                });
            });
            if rewrite {
                *run = Some(Cmd::EditText);
            }
            self.letter_props(ui, x, run);
            self.ruby_props(ui, l.id, x);
        }
        self.set_props(ui, l, run);
        self.craft_props(ui, l, run);
        self.made_props(ui, l);
        self.variant_props(ui, l, run);
        self.paint_props(ui, l, run);
        self.part_props(ui, l, run);
        if let Some(path) = self.source_of(l) {
            section(ui, "sai2とのつながり", None, |ui| {
                ui.add(egui::Label::new(RichText::new(crate::jobs::file_name(&path)).font(bold(12.5))).truncate()).on_hover_text(path.display().to_string());
                note(
                    ui,
                    if path.exists() {
                        "上書き保存すると、自動でここに反映されます。"
                    } else {
                        "元のファイルが見つかりません。作品の中の写しで表示しています。"
                    },
                );
                if wide(ui, "sai2で開く").clicked() {
                    *run = Some(Cmd::Sai);
                }
                if self.enabled(Cmd::Split) && wide(ui, "PSDのレイヤーを分ける").clicked() {
                    *run = Some(Cmd::Split);
                }
            });
        }
        self.cut_props(ui, run);
        if self.can_unwarp() {
            section(ui, "変形", None, |ui| {
                if wide(ui, "変形する前の形に戻す").clicked() {
                    *run = Some(Cmd::Unwarp);
                }
            });
        }
        if !l.is_folder() {
            if section(ui, "スタイル", Some("もっと見る"), |ui| self.styles(ui, l, run)) {
                *run = Some(Cmd::Book(Page::Style));
            }
        }
        // 描いている間は、ブラシの設定を見やすくするために短くする
        if matches!(self.tool, Tool::Brush | Tool::Eraser) && !pro {
            return;
        }
        let shape = if let Content::Shape(s) = &l.content { Some(s) } else { None };
        {
            section(ui, "見た目", None, |ui| {
                if let Some(f) = l.fill_ref() {
                    self.fill_props(ui, l, f, run);
                }
                shape.into_iter().for_each(|s| self.line_props(ui, s, run));
                if let Content::Text(_) = &l.content
                    && wide(ui, "文字を図形に変える…").clicked()
                {
                    *run = Some(Cmd::ToShape(false));
                }
                let t = &mut self.tabs[cur];
                if let Some(s) = shape
                    && s.kind == ShapeKind::Rect
                    && let Some(v) = Bar::new("角の丸み", 0.0..=(s.w.min(s.h) / 2.0).max(1.0).round(), "px").show(ui, s.radius.min(s.w.min(s.h) / 2.0))
                {
                    t.edit_sel("角の丸み", Some("radius"), |l| {
                        if let Content::Shape(s) = &mut l.content {
                            s.radius = v
                        }
                    });
                }
                for (i, s) in l.effects.strokes.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if chip(ui, &Fill::Solid(s.color), t.target == Target::Stroke(i), &format!("縁取り{}", i + 1)).clicked() {
                            t.target = Target::Stroke(i);
                        }
                        let w = ui.available_width() - 33.0;
                        if let Some(v) = Bar::new(&format!("縁取り {}", i + 1), 0.0..=(s.width * 2.0).max(40.0).round(), "px").width(w).show(ui, s.width) {
                            t.edit_sel("縁取りの太さ", Some(&format!("stroke{i}")), |l| l.effects.strokes.get_mut(i).into_iter().for_each(|s| s.width = v));
                        }
                        if sized_icon(ui, "close", false, Tip::new("この縁取りを外す"), 26.0, 14.0).clicked() {
                            *run = Some(Cmd::RemoveStroke(i));
                        }
                    });
                    if pro {
                        ui.horizontal(|ui| {
                            ui.add_space(39.0);
                            if seg(ui, &[("丸い角", ""), ("とがった角", "")], (s.corner == Corner::Sharp) as usize, None).is_some() {
                                let to = if s.corner == Corner::Sharp { Corner::Round } else { Corner::Sharp };
                                t.edit_sel("縁取りの角", None, |l| l.effects.strokes.get_mut(i).into_iter().for_each(|s| s.corner = to));
                            }
                        });
                    }
                }
                if wide(ui, if l.effects.strokes.is_empty() { "＋ 縁取りを追加" } else { "＋ 外側にもう1本追加" }).clicked() {
                    *run = Some(Cmd::AddStroke);
                }
            });
            section(ui, "効果", None, |ui| {
                let t = &mut self.tabs[cur];
                if check(ui, "影", l.effects.shadow.is_some()) {
                    *run = Some(Cmd::Shadow);
                }
                if let Some(s) = l.effects.shadow {
                    let set = |t: &mut crate::state::Tab, key: &str, f: &dyn Fn(&mut Shadow)| t.edit_sel("影", Some(key), |l| l.effects.shadow.iter_mut().for_each(f));
                    ui.horizontal(|ui| {
                        if chip(ui, &Fill::Solid(s.color), t.target == Target::Shadow, "影").clicked() {
                            t.target = Target::Shadow;
                        }
                        if let Some(v) = Bar::new("濃さ", 0.0..=100.0, "%").show(ui, s.opacity * 100.0) {
                            set(t, "shadow opacity", &|s| s.opacity = (v / 100.0).clamp(0.0, 1.0));
                        }
                    });
                    let r = (s.dx.abs().max(s.dy.abs()) * 1.5).max(40.0).round();
                    if pro && let Some(v) = Bar::new("横", -r..=r, "px").show(ui, s.dx) {
                        set(t, "shadow x", &|s| s.dx = v);
                    }
                    if let Some(v) = Bar::new(if pro { "縦" } else { "下へずらす" }, -r..=r, "px").show(ui, s.dy) {
                        set(t, "shadow y", &|s| s.dy = v);
                    }
                    if let Some(v) = Bar::new("ぼかし", 0.0..=(s.blur * 2.0).max(60.0).round(), "px").show(ui, s.blur) {
                        set(t, "shadow blur", &|s| s.blur = v);
                    }
                }
                if check(ui, "光彩（まわりを光らせる）", l.effects.glow.is_some()) {
                    *run = Some(Cmd::Glow);
                }
                if let Some(g) = l.effects.glow {
                    ui.horizontal(|ui| {
                        if chip(ui, &Fill::Solid(g.color), t.target == Target::Glow, "光彩").clicked() {
                            t.target = Target::Glow;
                        }
                        if let Some(v) = Bar::new("広がり", 0.0..=(g.blur * 2.0).max(80.0).round(), "px").show(ui, g.blur) {
                            t.edit_sel("光彩", Some("glow"), |l| l.effects.glow.iter_mut().for_each(|g| g.blur = v));
                        }
                    });
                }
                self.inside_props(ui, l, run);
                self.blur_props(ui, l, run);
            });
            self.ornament_props(ui, l, run);
        }
        self.tone_props(ui, l, run);
        if pro {
            section(ui, "位置と大きさ", None, |ui| self.place_props(ui, l));
        }
        self.export_props(ui, l, run);
    }

    fn place_props(&mut self, ui: &mut Ui, l: &Layer) {
        use kurbo::{Point, Vec2};
        let t = &mut self.tabs[self.cur];
        let id = l.id;
        let (Some(b), Some(o)) = (t.bounds(id), t.doc.place(id).and_then(|p| t.doc.screen(p.screen)).map(Screen::origin)) else { return };
        let b = b - o;
        ui.horizontal(|ui| {
            let x = number(ui, "X", b.x0, -99999.0..=99999.0);
            let y = number(ui, "Y", b.y0, -99999.0..=99999.0);
            if x.or(y).is_some() {
                let d = Vec2::new(x.map_or(0.0, |v| v - b.x0), y.map_or(0.0, |v| v - b.y0));
                t.edit("位置", None, |doc| doc.layer_mut(id).into_iter().for_each(|l| l.translate(d)));
            }
        });
        ui.horizontal(|ui| {
            let w = number(ui, "幅", b.width(), 1.0..=99999.0);
            let h = number(ui, "高さ", b.height(), 1.0..=99999.0);
            if w.or(h).is_none() {
                return;
            }
            if l.part().is_some_and(|p| p.slice.is_some()) {
                let to = kurbo::Rect::from_origin_size(b.origin(), (w.unwrap_or(b.width()), h.unwrap_or(b.height())));
                let before = t.doc.clone();
                t.stretch(id, to);
                t.sync(&before);
                t.history.record(&before, "大きさ", None);
                return;
            }
            let k = w.map_or(1.0, |v| v / b.width().max(1e-6)) * h.map_or(1.0, |v| v / b.height().max(1e-6));
            t.edit("大きさ", None, |doc| {
                let Some(l) = doc.layer_mut(id) else { return };
                match &mut l.content {
                    // 図形と伸ばせる部品は、縦横の比を保たずに変えられる
                    Content::Shape(s) if l.xf.rot == 0.0 => {
                        s.w = w.unwrap_or(s.w);
                        s.h = h.unwrap_or(s.h);
                    }
                    _ => l.transform(Point::new(b.x0, b.y0), k, 0.0),
                }
            });
        });
        if !l.is_folder() {
            ui.horizontal(|ui| {
                if let Some(v) = number(ui, "回転", l.xf.rot, -360.0..=360.0) {
                    t.edit("回転", None, |doc| doc.layer_mut(id).into_iter().for_each(|l| l.transform(b.center(), 1.0, v - l.xf.rot)));
                }
                if quiet(ui, "0°に戻す").clicked() && l.xf.rot != 0.0 {
                    t.edit("回転", None, |doc| doc.layer_mut(id).into_iter().for_each(|l| l.transform(b.center(), 1.0, -l.xf.rot)));
                }
            });
        }
    }

    fn styles(&mut self, ui: &mut Ui, l: &Layer, run: &mut Option<Cmd>) {
        let w = (ui.available_width() - 12.0) / 3.0;
        let text = matches!(l.content, Content::Text(_));
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (r, row) in STYLES[..6].chunks(3).enumerate() {
            ui.horizontal(|ui| {
                for (c, s) in row.iter().enumerate() {
                    let i = r * 3 + c;
                    let p = pal(ui);
                    let (r, res) = ui.allocate_exact_size(vec2(w, 60.0), Sense::click());
                    ui.painter().rect(r, 5.0, p.field, Pen::new(1.0, if res.hovered() { p.acc } else { p.field }), StrokeKind::Inside);
                    let tex = self.style_sample(ui, i, text);
                    ui.painter().image(
                        tex,
                        Rect::from_center_size(r.center_top() + vec2(0.0, 24.0), vec2(72.0, 44.0)),
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    ui.painter().text(r.center_bottom() - vec2(0.0, 2.0), Align2::CENTER_BOTTOM, s.name, font(12.0), p.ink);
                    let name = format!("スタイル {}", s.name);
                    res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                    if res.clicked() {
                        *run = Some(Cmd::Style(i));
                    }
                }
            });
        }
    }
    fn style_sample(&mut self, ui: &Ui, i: usize, text: bool) -> egui::TextureId {
        let key = format!("style {i} {text}");
        if let Some(t) = self.thumbs.named.get(&key) {
            return t.id();
        }
        let s = &STYLES[i];
        let bones = s.bones;
        let fill = s.fill.unwrap_or(Fill::Solid(Color::hex(0x9a9a9a)));
        let mut l = if text {
            let font = self.fonts.default_family().to_owned();
            Layer::new(
                900,
                Content::Text(Text {
                    text: "あ".into(),
                    font,
                    weight: 900,
                    size: 60.0,
                    fill,
                    align: Align::Center,
                    vertical: false,
                    line_height: 1.0,
                    spacing: 0.0,
                    bones,
                    ..Default::default()
                }),
            )
        } else {
            Layer::new(900, Content::Shape(Shape { kind: ShapeKind::Rect, w: 88.0, h: 48.0, radius: 14.0, fill, ..Default::default() }))
        };
        l.effects = (s.effects)(if text { 0.75 } else { 0.62 });
        l.xf = if text { Xf::at(72.0, 14.0) } else { Xf::at(28.0, 20.0) };
        let mut d = Document::new("", 144, 88, None);
        d.screens[0].layers.push(l);
        let s = Renderer::new(self.fonts.clone()).scenes(&d).remove(0);
        let t = ui.ctx().load_texture("style", ColorImage::from_rgba_unmultiplied([144, 88], &s.flatten()), TextureOptions::LINEAR);
        let id = t.id();
        self.thumbs.named.insert(key, t);
        id
    }

    // ---- レイヤー

    fn layers(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let all = ui.max_rect();
        let mut run = None;
        let one = self.tabs[self.cur].one().cloned();
        let any = !self.tabs[self.cur].sel.is_empty();
        egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 7)).show(ui, |ui| {
            ui.add_enabled_ui(any, |ui| {
                ui.horizontal(|ui| {
                    let now = one.as_ref().map_or(BlendMode::Normal, |l| l.blend);
                    let folder = one.as_ref().is_some_and(|l| l.is_folder() && l.part().is_none());
                    let r = ComboBox::from_id_salt("blend").width(112.0).height(480.0).selected_text(now.name()).show_ui(ui, |ui| {
                        for &m in BlendMode::ALL {
                            if m == BlendMode::PassThrough && !folder || (!self.set.pro && !COMMON.contains(&m) && m != now) {
                                continue;
                            }
                            let mut b = ui.selectable_label(m == now, m.name());
                            if m.name() != m.photoshop_name() {
                                b = b.on_hover_text(format!("Photoshopでは「{}」", m.photoshop_name()));
                            }
                            if b.clicked() {
                                self.tabs[self.cur].edit_sel("合成モード", None, |l| l.blend = m);
                            }
                        }
                        if !self.set.pro {
                            note(ui, "「くわしい」にすると、すべて出ます");
                        }
                    });
                    tip(r.response, Tip { name: "合成モード", help: "下のレイヤーとの重ね方", ..Default::default() });
                    let v = one.as_ref().map_or(1.0, |l| l.opacity) * 100.0;
                    if let Some(v) = Bar::new("不透明度", 0.0..=100.0, "%").show(ui, v) {
                        self.tabs[self.cur].edit_sel("不透明度", Some("opacity"), |l| l.opacity = (v / 100.0).clamp(0.0, 1.0));
                    }
                });
                if check(ui, "下のレイヤーでクリッピング", one.as_ref().is_some_and(|l| l.clip)) {
                    run = Some(Cmd::Clip);
                }
            });
        });
        let top = ui.cursor().top();
        let foot = Rect::from_min_max(pos2(all.left(), all.bottom() - 34.0), all.max);
        let list = Rect::from_min_max(pos2(all.left(), top), foot.right_top());
        ui.painter().rect_filled(list, 0.0, p.head);
        self.body(ui, list, |a, ui| a.layer_list(ui, &mut run));
        ui.painter().rect_filled(foot, 0.0, p.panel);
        ui.painter().hline(foot.x_range(), foot.top(), Pen::new(1.0, p.line));
        ui.scope_builder(UiBuilder::new().max_rect(foot.shrink2(vec2(6.0, 2.0))).layout(Layout::left_to_right(EAlign::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let locked = one.as_ref().is_some_and(|l| l.locked);
            let items = [
                (Cmd::Tool(Tool::Text), "text", "文字を置く"),
                (Cmd::Place, "image", "絵を配置"),
                (Cmd::Book(Page::Finish), "finish", "絵に効果を掛ける"),
                (Cmd::Group, "folder", "フォルダにまとめる"),
                (Cmd::Duplicate, "copy", "複製"),
                (Cmd::Lock, if locked { "unlock" } else { "lock" }, if locked { "固定を外す" } else { "動かないように固定" }),
                (Cmd::Delete, "trash", "削除"),
            ];
            for (c, i, name) in items {
                if ui.add_enabled_ui(self.enabled(c), |ui| icon_button(ui, i, false, Tip { name, key: self.set.keys.show(c), ..Default::default() })).inner.clicked() {
                    run = Some(c);
                }
            }
        });
        run.into_iter().for_each(|c| self.run(c, ui.ctx()));
    }

    fn layer_list(&mut self, ui: &mut Ui, run: &mut Option<Cmd>) {
        enum Row {
            Screen(Id),
            Layer(Id, usize),
        }
        fn walk(list: &[Layer], depth: usize, out: &mut Vec<Row>) {
            for l in list.iter().rev() {
                out.push(Row::Layer(l.id, depth));
                if let Content::Folder(f) = &l.content
                    && f.open
                {
                    walk(&f.children, depth + 1, out);
                }
            }
        }
        let mut rows = vec![];
        for s in &self.tabs[self.cur].doc.screens {
            rows.push(Row::Screen(s.id));
            walk(&s.layers, 0, &mut rows);
        }
        let height = |r: &Row| if matches!(r, Row::Screen(_)) { 28.0 } else { ROW };
        let total: f32 = rows.iter().map(height).sum();
        let p = pal(ui);
        let reveal = std::mem::take(&mut self.tabs[self.cur].reveal);
        ScrollArea::vertical().id_salt("layers").auto_shrink(false).show(ui, |ui| {
            let (area, bg) = ui.allocate_exact_size(vec2(ui.available_width(), total.max(ui.available_height())), Sense::click());
            let clip = ui.clip_rect();
            let mut y = area.top();
            let mut spots: Vec<(Rect, Id, bool, bool)> = vec![];
            for row in &rows {
                let r = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), height(row)));
                y = r.bottom();
                let seen = r.intersects(clip.expand(ROW));
                match *row {
                    Row::Screen(id) => {
                        spots.push((r, id, false, true));
                        if seen {
                            self.screen_row(ui, r, id);
                        }
                    }
                    Row::Layer(id, depth) => {
                        let folder = self.tabs[self.cur].doc.layer(id).is_some_and(Layer::is_folder);
                        spots.push((r, id, folder, false));
                        if reveal && self.tabs[self.cur].sel.last() == Some(&id) && !clip.contains_rect(r) {
                            ui.scroll_to_rect(r, None);
                        }
                        // つかんでいる行は、見えない所へ行っても描き続ける
                        if seen || self.row_drag == Some(id) {
                            self.layer_row(ui, r, id, depth, run);
                        }
                    }
                }
            }
            if bg.clicked() {
                self.finish_typing();
                self.tabs[self.cur].select(vec![]);
            }
            // 並べ替え
            if let (Some(id), Some(at)) = (self.row_drag, ui.input(|i| i.pointer.interact_pos())) {
                let mut to = None;
                if let Some(&(r, target, folder, screen)) = spots.iter().find(|s| s.0.y_range().contains(at.y)) {
                    let f = (at.y - r.top()) / r.height();
                    let q = ui.painter();
                    if screen {
                        q.rect_stroke(r, 0.0, Pen::new(2.0, p.acc), StrokeKind::Inside);
                        to = Some((target, None));
                    } else if folder && (0.3..0.7).contains(&f) {
                        q.rect_stroke(r, 0.0, Pen::new(2.0, p.acc), StrokeKind::Inside);
                        to = Some((target, Some(MoveTo::Inside)));
                    } else {
                        let (y, m) = if f < 0.5 { (r.top(), MoveTo::Above) } else { (r.bottom(), MoveTo::Below) };
                        q.hline(r.x_range(), y, Pen::new(3.0, p.acc));
                        to = Some((target, Some(m)));
                    }
                }
                // 端まで引いたら、一覧を送る
                let edge = if at.y < clip.top() + 20.0 {
                    6.0
                } else if at.y > clip.bottom() - 20.0 {
                    -6.0
                } else {
                    0.0
                };
                if edge != 0.0 {
                    ui.scroll_with_delta(vec2(0.0, edge));
                    ui.ctx().request_repaint();
                }
                if ui.input(|i| i.pointer.any_released()) {
                    self.row_drag = None;
                    to.into_iter().for_each(|(t, m)| self.move_rows(id, t, m));
                }
            }
        });
    }

    fn screen_row(&mut self, ui: &mut Ui, r: Rect, id: Id) {
        let p = pal(ui);
        let t = &mut self.tabs[self.cur];
        let on = t.sel.is_empty() && t.screen == id;
        let res = ui.interact(r, ui.scope_id().with(("screen", id)), Sense::click());
        ui.painter().rect_filled(r, 0.0, if on { p.accbg } else { p.bar });
        ui.painter().hline(r.x_range(), r.bottom(), Pen::new(1.0, p.line));
        let name = t.doc.screen(id).map(|s| s.name.clone()).unwrap_or_default();
        icon(ui.painter(), "board", r.left_center() + vec2(17.0, 0.0), 16.0, p.ink);
        ui.painter().text(r.left_center() + vec2(34.0, 0.0), Align2::LEFT_CENTER, &name, bold(13.0), if on { p.accink } else { p.ink });
        res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, format!("画面 {name}")));
        if res.clicked() {
            self.finish_typing();
            let t = &mut self.tabs[self.cur];
            t.select(vec![]);
            t.screen = id;
        }
    }

    fn layer_row(&mut self, ui: &mut Ui, r: Rect, id: Id, depth: usize, run: &mut Option<Cmd>) {
        let p = pal(ui);
        let t = &self.tabs[self.cur];
        let Some(l) = t.doc.layer(id).cloned() else { return };
        let on = t.sel.contains(&id);
        let hidden = t.is_hidden(id);
        let name = t.doc.layer_name(&l);
        let res = ui.interact(r, ui.scope_id().with(("layer", id)), Sense::click_and_drag());
        res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, format!("レイヤー {name}")));
        let bg = if on {
            p.accbg
        } else if res.hovered() {
            p.hover
        } else {
            p.panel
        };
        ui.painter().rect_filled(r, 0.0, bg);
        ui.painter().hline(r.x_range(), r.bottom(), Pen::new(1.0, p.line));
        let ink = if on { p.accink } else { p.ink };
        let ink = if hidden { ink.gamma_multiply(0.5) } else { ink };

        let eye = Rect::from_min_size(r.min, vec2(28.0, r.height()));
        let er = ui.interact(eye, res.id.with("eye"), Sense::click());
        er.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name}を{}", if l.visible { "隠す" } else { "表示する" })));
        let option = l.is_option() && t.doc.place(id).and_then(|p| t.doc.layer(p.parent?)).is_some_and(Layer::is_variant);
        let mark = if er.hovered() { p.acc } else { ink };
        if option {
            // 差分は、どれか1つを選ぶ丸い印にする
            ui.painter().circle_stroke(eye.center(), 6.5, Pen::new(1.6, mark));
            if l.visible {
                ui.painter().circle_filled(eye.center(), 3.6, mark);
            }
        } else {
            icon(ui.painter(), if l.visible { "eye" } else { "eyeoff" }, eye.center(), 17.0, mark);
        }
        if er.clicked() {
            let v = !l.visible;
            self.tabs[self.cur].edit(if v { "表示する" } else { "隠す" }, None, |d| d.layer_mut(id).into_iter().for_each(|l| l.visible = v));
        }
        let mut x = eye.right() + depth as f32 * 13.0;
        if l.clip {
            // 下のレイヤーの形で切り抜いている印
            ui.painter().vline(x + 2.0, r.y_range().shrink(3.0), Pen::new(3.0, Color32::from_rgb(232, 84, 120)));
            x += 7.0;
        }
        if let Content::Folder(f) = &l.content {
            let fr = ui.interact(Rect::from_min_size(pos2(x, r.top()), vec2(18.0, r.height())), res.id.with("open"), Sense::click());
            fr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name}を{}", if f.open { "閉じる" } else { "開く" })));
            icon(ui.painter(), if f.open { "down" } else { "right" }, fr.rect.center(), 14.0, ink);
            if fr.clicked()
                && let Some(Content::Folder(f)) = self.tabs[self.cur].doc.layer_mut(id).map(|l| &mut l.content)
            {
                f.open = !f.open;
            }
            if f.part.is_some() {
                let th = Rect::from_min_size(pos2(x + 20.0, r.top() + 4.0), vec2(44.0, r.height() - 8.0));
                checker(ui.painter(), th, 6.0);
                if let Some(tex) = self.part_thumb(ui, id, th.size()) {
                    ui.painter().image(tex, th, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                ui.painter().rect_stroke(th, 0.0, Pen::new(1.0, p.line), StrokeKind::Outside);
                x = th.right() + 7.0;
            } else {
                icon(ui.painter(), if crate::finishes::is_set(&l) { "finish" } else { "folder" }, pos2(x + 32.0, r.center().y), 20.0, ink);
                x += 48.0;
            }
        } else {
            let th = Rect::from_min_size(pos2(x, r.top() + 4.0), vec2(44.0, r.height() - 8.0));
            if let Some(f) = l.finish() {
                self.finish_thumb(ui, th, f, ink);
            } else {
                checker(ui.painter(), th, 6.0);
            }
            if let Some(tex) = self.layer_thumb(ui, &l, th.size()) {
                ui.painter().image(tex, th, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            ui.painter().rect_stroke(th, 0.0, Pen::new(1.0, p.line), StrokeKind::Outside);
            x = th.right() + 7.0;
        }
        let mut right = r.right() - if l.locked { 26.0 } else { 6.0 };
        if l.export.is_some() {
            // 素材として書き出す印
            right -= 17.0;
            icon(ui.painter(), "exp", pos2(right + 10.0, r.center().y), 14.0, ink.gamma_multiply(0.8));
        }
        if l.locked {
            icon(ui.painter(), "lock", r.right_center() - vec2(14.0, 0.0), 15.0, ink);
        }
        if let Some((rid, text, fresh)) = &mut self.rename
            && *rid == id
        {
            let e = ui.put(Rect::from_min_max(pos2(x - 4.0, r.center().y - 13.0), pos2(right, r.center().y + 13.0)), TextEdit::singleline(text).align(Align2::LEFT_CENTER));
            if std::mem::take(fresh) {
                e.request_focus();
            } else if e.lost_focus() {
                let text = std::mem::take(text);
                self.rename = None;
                if !ui.input(|i| i.key_pressed(egui::Key::Escape)) && !text.trim().is_empty() && text != name {
                    self.tabs[self.cur].edit("名前を変更", None, |d| d.layer_mut(id).into_iter().for_each(|l| l.name.clone_from(&text)));
                }
            }
        } else {
            let q = ui.painter().with_clip_rect(Rect::from_min_max(pos2(x, r.top()), pos2(right, r.bottom())).intersect(ui.clip_rect()));
            let g = q.layout_no_wrap(name.clone(), font(13.0), ink);
            q.galley(pos2(x, r.center().y - 1.0 - g.size().y), g, ink);
            let linked = !self.tabs[self.cur].linked(id).is_empty();
            let info = match l.part() {
                Some(p) => format!("{}　{:.0}%{}", if p.slot { "絵の枠" } else { "部品" }, l.opacity * 100.0, if linked { "　連動" } else { "" }),
                None if l.is_variant() => {
                    let now = l.options().rev().find(|o| o.visible).map_or("なし".into(), |o| self.tabs[self.cur].doc.layer_name(o));
                    format!("差分　{}", plain_name(&now))
                }
                None => format!("{}　{:.0}%", l.blend.name(), l.opacity * 100.0),
            };
            q.text(pos2(x, r.center().y + 2.0), Align2::LEFT_TOP, info, font(11.5), ink.gamma_multiply(0.8));
        }

        if res.drag_started() && ui.input(|i| i.pointer.primary_down()) {
            self.finish_typing();
            if !on {
                self.tabs[self.cur].select(vec![id]);
            }
            self.row_drag = Some(id);
            // 引いている間に、一覧が勝手に動かないように
            self.tabs[self.cur].reveal = false;
        }
        if twice(&res) {
            self.rename = Some((id, name, true));
        } else if res.clicked() {
            self.finish_typing();
            let m = ui.input(|i| i.modifiers);
            let t = &mut self.tabs[self.cur];
            let mut s = t.sel.clone();
            if m.shift || m.command {
                if on { s.retain(|&i| i != id) } else { s.push(id) }
            } else {
                s = vec![id];
            }
            t.select(s);
            t.reveal = false;
            if !matches!(self.tool, Tool::Select) {
                self.tool = Tool::Select;
            }
        } else if res.secondary_clicked() && !on {
            self.finish_typing();
            self.tabs[self.cur].select(vec![id]);
        }
        res.context_menu(|ui| {
            use Cmd::*;
            let list = [
                Some(Duplicate),
                Some(Copy),
                Some(Paste),
                None,
                Some(Forward),
                Some(Backward),
                Some(Front),
                Some(Back),
                None,
                Some(Group),
                Some(Ungroup),
                Some(Clip),
                Some(Lock),
                None,
                Some(MakePart),
                Some(LinkCopy),
                Some(MakeButton),
                Some(Slice),
                Some(MarkExport),
                Some(ExportSelected),
                None,
                Some(Sai),
                Some(Reload),
                Some(Split),
                None,
                Some(Delete),
            ];
            if let Some(c) = self.menu_items(ui, &list) {
                *run = Some(c);
            }
        });
    }

    fn move_rows(&mut self, id: Id, target: Id, to: Option<MoveTo>) {
        let t = &mut self.tabs[self.cur];
        let mut ids = if t.sel.contains(&id) { t.doc.top_level(&t.sel) } else { vec![id] };
        ids.retain(|&i| i != target);
        if ids.is_empty() {
            return;
        }
        // 「上」へは上の物から入れると、元の並びが保たれる
        if to == Some(MoveTo::Above) {
            ids.reverse();
        }
        let before = t.doc.clone();
        for i in ids {
            match to {
                Some(m) => drop(t.doc.move_layer(i, target, m)),
                None => {
                    let (Some(p), Some(o)) = (t.doc.place(i), t.doc.screen(target).map(Screen::origin)) else { continue };
                    let from = t.doc.screen(p.screen).map_or(o, Screen::origin);
                    if let Some(mut l) = t.doc.remove(i) {
                        l.translate(from - o);
                        t.doc.insert(Place { screen: target, parent: None, index: usize::MAX }, l);
                    }
                }
            }
        }
        if t.doc != before {
            t.sync(&before);
            t.tidy();
            t.history.record(&before, "レイヤーを並べ替え", None);
        }
        t.reveal = true;
    }

    fn layer_thumb(&mut self, ui: &Ui, l: &Layer, size: egui::Vec2) -> Option<egui::TextureId> {
        let t = &mut self.tabs[self.cur];
        t.refresh();
        let (r, _) = t.renderer.raster(l)?;
        if r.width() == 0 || r.height() == 0 {
            return None;
        }
        let key = (t.uid, l.id);
        if let Some((old, tex)) = self.thumbs.layers.get(&key)
            && std::sync::Arc::ptr_eq(old, &r)
        {
            return Some(tex.id());
        }
        let k = ui.ctx().pixels_per_point();
        let (w, h) = ((size.x * k).round() as u32, (size.y * k).round() as u32);
        let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &r.thumbnail(w, h));
        let tex = ui.ctx().load_texture("layer", img, TextureOptions::LINEAR);
        let id = tex.id();
        self.thumbs.layers.insert(key, (r, tex));
        Some(id)
    }

    /// なくなったレイヤーの見本を捨てる。
    pub fn trim_thumbs(&mut self) {
        if self.thumbs.layers.len() > 400 {
            let tabs = &self.tabs;
            self.thumbs.layers.retain(|(uid, id), _| tabs.iter().any(|t| t.uid == *uid && t.doc.layer(*id).is_some()));
        }
        let tabs = &self.tabs;
        self.thumbs.parts.retain(|(uid, id), _| tabs.iter().any(|t| t.uid == *uid && t.doc.layer(*id).is_some()));
        if self.thumbs.stretched.as_ref().is_some_and(|(uid, ..)| !tabs.iter().any(|t| t.uid == *uid)) {
            self.thumbs.stretched = None;
        }
    }

    // ---- 知らせ

    pub fn toast_area(&mut self, ctx: &egui::Context, low: f32) {
        let Some(t) = &self.toast else { return };
        let gone = t.on.is_some_and(|(uid, id)| self.tab().is_none_or(|n| n.uid != uid || n.doc.layer(id).is_none()));
        if ctx.input(|i| i.time) > t.until || gone || t.inside.is_some() && self.tab().and_then(|n| n.inside) != t.inside {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let (text, action, split, folder, on) = (t.text.clone(), t.action.clone(), t.split, t.folder.clone(), t.on);
        let mut run = None;
        let mut close = false;
        // キャンバスの上に出し、横のパネルや見本帳のボタンを隠さない
        let all = ctx.content_rect().shrink(30.0);
        // 開いた直後は、キャンバスの場所がまだ決まっていない
        let mut free = if self.home || self.dialog.is_some() || !self.work.is_positive() { all } else { self.work.shrink(8.0) };
        if self.book.is_some() && !self.home {
            free.max.x = free.max.x.min(self.book_area.left() - 8.0);
        }
        // 見本帳の横が狭い時は、下の案内の段に出す
        let mut low = low;
        if free.width() < 330.0 {
            (free, low) = (self.work.shrink(8.0), 1.0);
        }
        let at = pos2(free.center().x, ctx.content_rect().bottom() - low);
        let long = ctx.fonts_mut(|f| f.layout_no_wrap(text.clone(), font(13.0), Color32::WHITE).size().x);
        let beside = 60.0 + 150.0 * [action.is_some(), split.is_some(), folder.is_some()].into_iter().filter(|v| *v).count() as f32;
        let room = (free.width() - beside).max(160.0);
        let r = egui::Area::new(egui::Id::unique("toast")).order(egui::Order::Foreground).pivot(Align2::CENTER_BOTTOM).fixed_pos(at).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin { left: 14, right: 6, top: 5, bottom: 5 }).corner_radius(8).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if long > room {
                        ui.allocate_ui(vec2(room, 0.0), |ui| ui.add(egui::Label::new(text).wrap()));
                    } else {
                        ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend));
                    }
                    if let Some((name, c)) = &action
                        && button(ui, name).clicked()
                    {
                        if let (Some((_, id)), Some(t)) = (on, self.tabs.get_mut(self.cur))
                            && t.sel != [id]
                        {
                            t.select(vec![id]);
                        }
                        run = Some(*c);
                    }
                    if let Some(id) = split
                        && button(ui, "レイヤーを分けて置く").clicked()
                    {
                        self.tabs.get_mut(self.cur).into_iter().for_each(|t| t.select(vec![id]));
                        run = Some(Cmd::Split);
                    }
                    if let Some(d) = &folder
                        && button(ui, "フォルダを開く").clicked()
                    {
                        open_folder(d);
                        close = true;
                    }
                    close |= sized_icon(ui, "close", false, Tip::new("閉じる"), 24.0, 14.0).clicked();
                });
            });
        });
        self.toast_box = r.response.rect;
        if r.response.contains_pointer()
            && let Some(t) = &mut self.toast
        {
            t.until = t.until.max(ctx.input(|i| i.time) + 2.0);
        }
        if close || run.is_some() {
            self.toast = None;
        }
        run.into_iter().for_each(|c| self.run(c, ctx));
    }

    /// 絵のファイルを重ねている間の案内。
    pub fn drop_hint(&self, ctx: &egui::Context) {
        if ctx.input(|i| i.raw.hovered_files.is_empty()) {
            return;
        }
        let r = ctx.content_rect();
        let q = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop")));
        let files: Vec<_> = ctx.input(|i| i.raw.hovered_files.iter().map(|f| f.path.clone()).collect());
        let book = files.iter().all(|f| f.as_ref().is_some_and(|f| self.is_for_book(f)));
        if let (Some(p), Some(t), false) = (self.over, self.tab(), book) {
            q.rect_filled(r, 0.0, Color32::from_black_alpha(90));
            if crate::slots::target(t, &q, p) {
                return;
            }
        }
        q.rect_filled(r, 0.0, Color32::from_black_alpha(150));
        q.rect_stroke(r.shrink(14.0), 10.0, Pen::new(3.0, crate::theme::PRIMARY), StrokeKind::Inside);
        let text = match self.home || self.tabs.is_empty() {
            _ if book => "ここで離すと、見本帳に足します",
            true => "ここで離すと、絵を開きます",
            false => "ここで離すと、今の画面に置きます",
        };
        q.text(r.center(), Align2::CENTER_CENTER, text, bold(20.0), Color32::WHITE);
    }
}

const HEAD: f32 = 31.0;
const COLOR: f32 = 156.0;
const ROW: f32 = 40.0;
const COMMON: [BlendMode; 11] = [
    BlendMode::Normal,
    BlendMode::PassThrough,
    BlendMode::Multiply,
    BlendMode::Screen,
    BlendMode::Overlay,
    BlendMode::LinearDodge,
    BlendMode::LinearBurn,
    BlendMode::ColorDodge,
    BlendMode::SoftLight,
    BlendMode::Color,
    BlendMode::Luminosity,
];

fn weight_name(w: u16) -> String {
    let n = match w {
        0..=150 => "極細",
        151..=250 => "とても細い",
        251..=350 => "細い",
        351..=450 => "ふつう",
        451..=550 => "やや太い",
        551..=650 => "太め",
        651..=750 => "太い",
        751..=850 => "とても太い",
        _ => "極太",
    };
    format!("{n}（{w}）")
}

pub fn open_folder(d: &std::path::Path) {
    let cmd = if cfg!(windows) { "explorer" } else { "xdg-open" };
    let _ = std::process::Command::new(cmd).arg(d).spawn();
}
