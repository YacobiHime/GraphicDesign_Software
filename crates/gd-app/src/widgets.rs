//! 画面の部品。

use std::ops::RangeInclusive;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo, WidgetText, vec2,
};
use gd_core::Fill;

use crate::theme::{self, PRIMARY, bold, font, icon, pal};

/// 道具などの説明。名前・使い方・キー・他のソフトでの呼び名。
#[derive(Clone, Copy, Default)]
pub struct Tip<'a> {
    pub name: &'a str,
    pub help: &'a str,
    pub key: &'a str,
    pub also: &'a str,
}
impl<'a> Tip<'a> {
    pub fn new(name: &'a str) -> Self {
        Tip { name, ..Default::default() }
    }
}

pub fn tip(r: Response, t: Tip) -> Response {
    r.on_hover_ui(|ui| {
        ui.set_max_width(270.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(t.name).font(bold(13.0)));
            if !t.key.is_empty() {
                ui.label(RichText::new(t.key).small().weak());
            }
        });
        if !t.help.is_empty() {
            ui.label(t.help);
        }
        if !t.also.is_empty() {
            ui.label(RichText::new(t.also).small().weak());
        }
    })
}

pub fn named(r: Response, ui: &Ui, on: bool, name: &str) -> Response {
    r.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), on, name));
    r
}

/// アイコンだけのボタン。
pub fn icon_button(ui: &mut Ui, name: &str, on: bool, t: Tip) -> Response {
    sized_icon(ui, name, on, t, 30.0, 18.0)
}
pub fn sized_icon(ui: &mut Ui, name: &str, on: bool, t: Tip, size: f32, glyph: f32) -> Response {
    let p = pal(ui);
    let (r, res) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let (bg, ink) = match () {
        _ if on => (p.accbg, p.accink),
        _ if !ui.is_enabled() => (Color32::TRANSPARENT, p.ink.gamma_multiply(0.4)),
        _ if res.hovered() => (p.hover, p.ink),
        _ => (Color32::TRANSPARENT, p.ink),
    };
    ui.painter().rect_filled(r, 4.0, bg);
    icon(ui.painter(), name, r.center(), glyph, ink);
    tip(named(res, ui, on, t.name), t)
}

/// 絵と名前が縦に並ぶ、道具のボタン。
pub fn tool_button(ui: &mut Ui, name: &str, on: bool, label: bool, h: f32, t: Tip) -> Response {
    let p = pal(ui);
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let (bg, ink) = if on {
        (p.accbg, p.accink)
    } else if res.hovered() {
        (p.hover, p.ink)
    } else {
        (Color32::TRANSPARENT, p.ink)
    };
    ui.painter().rect_filled(r, 4.0, bg);
    // 低い窓では、絵と名前を詰めて、全部の道具が入るようにする
    let k = ((h - 34.0) / 11.0).clamp(0.0, 1.0);
    let at = if label { r.center_top() + vec2(0.0, 10.0 + 6.0 * k) } else { r.center() };
    icon(ui.painter(), name, at, if label { 17.0 + 4.0 * k } else { h.min(21.0) }, ink);
    if label {
        ui.painter().text(r.center_bottom() - vec2(0.0, 3.0 * k), Align2::CENTER_BOTTOM, t.name, font(12.0), ink);
    }
    tip(named(res, ui, on, t.name), t)
}

/// 絵の付いた、名前入りのボタン。
pub fn icon_text(ui: &mut Ui, name: &str, text: &str, main: bool) -> Response {
    let p = pal(ui);
    let ink = if main { Color32::WHITE } else { p.ink };
    let g = ui.painter().layout_no_wrap(text.into(), font(13.0), ink);
    let (r, res) = ui.allocate_exact_size(vec2(g.size().x + 43.0, 29.0), Sense::click());
    let bg = if main {
        if res.hovered() { theme_lighter(PRIMARY) } else { PRIMARY }
    } else if res.hovered() {
        p.hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, 4.0, bg);
    icon(ui.painter(), name, r.left_center() + vec2(18.0, 0.0), 18.0, ink);
    ui.painter().galley(r.left_center() + vec2(33.0, -g.size().y / 2.0), g, ink);
    named(res, ui, false, text)
}
/// アイコンと名前を並べた、決まった幅のボタン。
pub fn icon_wide(ui: &mut Ui, name: &str, text: &str, w: f32) -> Response {
    let p = pal(ui);
    let (r, res) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    ui.painter().rect_filled(r, 4.0, if res.hovered() { p.hover } else { p.soft });
    icon(ui.painter(), name, r.left_center() + vec2(17.0, 0.0), 19.0, p.ink);
    ui.painter().text(r.left_center() + vec2(32.0, 0.0), Align2::LEFT_CENTER, text, font(12.5), p.ink);
    named(res, ui, false, text)
}
fn theme_lighter(c: Color32) -> Color32 {
    c.lerp_to_gamma(Color32::WHITE, 0.1)
}

/// ダブルクリックか。直前に別の所を押していると3回目と数えられるので、それも含める。
pub fn twice(r: &Response) -> bool {
    r.double_clicked() || r.triple_clicked()
}

/// 一番押してほしいボタン。
pub fn primary(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(text).font(bold(13.0)).color(Color32::WHITE)).fill(PRIMARY).min_size(vec2(0.0, 28.0)))
}
pub fn button(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(text).fill(pal(ui).soft).min_size(vec2(0.0, 26.0)))
}
pub fn wide(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(text).fill(pal(ui).soft).min_size(vec2(ui.available_width(), 28.0)))
}
/// 枠のない、控えめなボタン。
pub fn quiet(ui: &mut Ui, text: &str) -> Response {
    let c = pal(ui).sub;
    ui.add(egui::Button::new(RichText::new(text).color(c)).fill(Color32::TRANSPARENT))
}
/// 上のバーの説明。場所が足りなければ縮め、操作する物の邪魔をしない。
pub fn hint(ui: &mut Ui, text: &str) {
    let w = ui.clip_rect().width() - (ui.cursor().left() - ui.max_rect().left()) - 8.0;
    if w > 70.0 {
        let text = RichText::new(text).color(pal(ui).sub);
        ui.scope(|ui| {
            ui.set_max_width(w);
            ui.add(egui::Label::new(text).truncate());
        });
    }
}

pub fn note(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().weak().line_height(Some(17.0)));
}

/// 選択肢を横に並べたボタン。選ばれた番号を返す。文字列が`:`で始まればアイコン。
pub fn seg(ui: &mut Ui, items: &[(&str, &str)], current: usize, width: Option<f32>) -> Option<usize> {
    let p = pal(ui);
    let mut hit = None;
    let size = |ui: &Ui, s: &str| if s.starts_with(':') { 30.0 } else { ui.painter().layout_no_wrap(s.into(), font(13.0), p.ink).size().x + 15.0 };
    let widths: Vec<f32> = match width {
        Some(w) => vec![(w - 4.0) / items.len() as f32; items.len()],
        None => items.iter().map(|(s, _)| size(ui, s)).collect(),
    };
    let (outer, base) = ui.allocate_exact_size(vec2(widths.iter().sum::<f32>() + 4.0, 27.0), Sense::hover());
    ui.painter().rect_filled(outer, 5.0, p.field);
    let mut x = outer.left() + 2.0;
    for (i, ((s, name), w)) in items.iter().zip(widths).enumerate() {
        let r = Rect::from_min_size(Pos2::new(x, outer.top() + 2.0), vec2(w, 23.0));
        x += w;
        let name = if name.is_empty() { s } else { name };
        let res = named(ui.interact(r, base.id.with(i), Sense::click()), ui, i == current, name);
        let ink = if i == current { p.accink } else { p.ink };
        let bg = if i == current {
            p.accbg
        } else if res.hovered() {
            p.hover
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(r.shrink2(vec2(1.0, 0.0)), 4.0, bg);
        match s.strip_prefix(':') {
            Some(i) => icon(ui.painter(), i, r.center(), 17.0, ink),
            None => drop(ui.painter().text(r.center(), Align2::CENTER_CENTER, s, font(if width.is_some() && items.len() > 3 { 12.0 } else { 13.0 }), ink)),
        }
        if res.clicked() {
            hit = Some(i);
        }
        if s.starts_with(':') {
            tip(res, Tip::new(name));
        } else if name != s {
            tip(res, Tip { name: s, help: name, ..Default::default() });
        }
    }
    hit.filter(|&i| i != current)
}

pub struct Bar<'a> {
    pub label: &'a str,
    pub range: RangeInclusive<f64>,
    pub unit: &'a str,
    pub step: f64,
    pub width: f32,
}
impl<'a> Bar<'a> {
    pub fn new(label: &'a str, range: RangeInclusive<f64>, unit: &'a str) -> Self {
        Bar { label, range, unit, step: 1.0, width: 0.0 }
    }
    pub fn step(self, step: f64) -> Self {
        Bar { step, ..self }
    }
    pub fn width(self, width: f32) -> Self {
        Bar { width, ..self }
    }

    /// sai2と同じ、全体を左右に引いて変えるバー。ダブルクリックで数字を打てる。
    pub fn show(self, ui: &mut Ui, value: f64) -> Option<f64> {
        let p = pal(ui);
        let w = if self.width > 0.0 { self.width } else { ui.available_width() };
        let (r, res) = ui.allocate_exact_size(vec2(w, 24.0), Sense::click_and_drag());
        let id = res.id.with("typing");
        let (lo, hi) = (*self.range.start(), *self.range.end());
        let digits = if self.step >= 1.0 { 0 } else { 2 };
        res.widget_info(|| WidgetInfo::slider(ui.is_enabled(), value, self.label));

        if let Some(mut s) = ui.data(|d| d.get_temp::<String>(id)) {
            let t = ui.put(r, TextEdit::singleline(&mut s).id(id.with("edit")).align(Align2::RIGHT_CENTER));
            let done = t.lost_focus();
            if !done {
                if !t.has_focus() {
                    t.request_focus();
                    select_all(ui, t.id, &s);
                }
                ui.data_mut(|d| d.insert_temp(id, s));
                return None;
            }
            ui.data_mut(|d| d.remove::<String>(id));
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                return None;
            }
            // 打ち込む時は、バーの端より大きい値も受け付ける
            return parse_number(&s).map(|v| v.max(lo)).filter(|&v| v != value);
        }

        let mut out = None;
        if twice(&res) {
            ui.data_mut(|d| d.insert_temp(id, format!("{value:.digits$}")));
        } else if (res.is_pointer_button_down_on() || res.dragged())
            && let Some(pos) = res.interact_pointer_pos()
        {
            let t = ((pos.x - r.left() - 1.0) / (r.width() - 2.0)).clamp(0.0, 1.0) as f64;
            let v = ((lo + (hi - lo) * t) / self.step).round() * self.step;
            out = Some(v).filter(|v| (v - value).abs() > self.step * 1e-6);
        }
        let shown = out.unwrap_or(value);
        let q = ui.painter();
        q.rect_filled(r, 3.0, p.field);
        let t = ((shown - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
        let fill = Rect::from_min_max(r.min, Pos2::new(r.left() + r.width() * t, r.bottom()));
        let on = ui.is_enabled();
        if t > 0.0 {
            q.rect_filled(fill, CornerRadius { nw: 3, sw: 3, ne: 0, se: 0 }, if on { p.accbg } else { p.soft });
        }
        if on {
            q.vline((r.left() + r.width() * t).clamp(r.left() + 1.0, r.right() - 1.0), r.y_range(), Stroke::new(2.0, p.acc));
        }
        q.rect_stroke(r, 3.0, Stroke::new(1.0, if res.hovered() { p.acc } else { p.line }), StrokeKind::Inside);
        // 塗りの上でも、塗りのない所でも読める色にする
        let ink = if on { p.ink } else { p.sub };
        q.text(r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, self.label, font(12.5), ink);
        q.text(r.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, format!("{shown:.digits$}{}", self.unit), bold(12.5), ink);
        res.on_hover_cursor(CursorIcon::ResizeHorizontal);
        out
    }
}

pub fn parse_number(s: &str) -> Option<f64> {
    // 日本語入力のまま打った全角の数字も受け付ける
    let s: String = s
        .chars()
        .map(|c| if ('！'..='～').contains(&c) { char::from_u32(c as u32 - 0xfee0).unwrap_or(c) } else { c })
        .filter(|c| c.is_ascii_digit() || ".-".contains(*c))
        .collect();
    s.parse().ok()
}

fn select_all(ui: &Ui, id: Id, s: &str) {
    use egui::text::{CCursor, CCursorRange};
    let mut st = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(s.chars().count()))));
    TextEdit::store_state(ui.ctx(), id, st);
}

/// 打ち終わった時だけ値を返す入力欄。
pub fn text_field(ui: &mut Ui, salt: impl std::hash::Hash + std::fmt::Debug, value: &str, width: f32, hint: &str) -> Option<String> {
    let id = ui.scope_id().with(salt);
    let mut s = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| value.to_owned());
    let t = ui.add(TextEdit::singleline(&mut s).id(id.with("edit")).align(Align2::LEFT_CENTER).desired_width(width).hint_text(hint));
    if t.gained_focus() {
        select_all(ui, t.id, &s);
    }
    if t.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, s));
        return None;
    }
    let done = t.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape));
    ui.data_mut(|d| d.remove::<String>(id));
    done.then_some(s).filter(|s| s != value)
}

/// 名前付きの数字の欄。
pub fn number(ui: &mut Ui, label: &str, value: f64, range: RangeInclusive<f64>) -> Option<f64> {
    ui.horizontal(|ui| {
        let p = pal(ui);
        ui.add_sized([22.0, 26.0], egui::Label::new(RichText::new(label).color(p.sub)));
        text_field(ui, ("number", label), &format!("{:.0}", value), 56.0, "").and_then(|s| parse_number(&s)).map(|v| v.clamp(*range.start(), *range.end()))
    })
    .inner
}

/// 色の見本。押すと、その色を変える対象になる。
pub fn chip(ui: &mut Ui, fill: &Fill, on: bool, name: &str) -> Response {
    let p = pal(ui);
    let (r, res) = ui.allocate_exact_size(vec2(32.0, 26.0), Sense::click());
    let r = r.shrink(1.0);
    crate::fills::fill_box(ui, r, fill);
    ui.painter().rect_stroke(r, 4.0, Stroke::new(1.0, Color32::from_gray(120)), StrokeKind::Inside);
    if on {
        ui.painter().rect_stroke(r.expand(2.0), 5.0, Stroke::new(2.0, p.acc), StrokeKind::Middle);
    }
    let label = format!("{name}の色");
    tip(named(res, ui, on, &label), Tip { name: &label, help: "押すと、カラーサークルで変えられます", ..Default::default() })
}

/// 「場所を見る」で光らせる所を、覚えておく。
pub fn mark(ctx: &egui::Context, name: &str, r: Rect) {
    if r.is_positive() {
        let now = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(Id::unique(("spot", name)), (r, now)));
    }
}
/// 今の画面に出ている、`name`の場所。
pub fn marked(ctx: &egui::Context, name: &str) -> Option<Rect> {
    let (r, at) = ctx.data(|d| d.get_temp::<(Rect, u64)>(Id::unique(("spot", name))))?;
    (at + 1 >= ctx.cumulative_pass_nr()).then_some(r)
}
/// 「場所を見る」で頼まれた、まだ見える所へ送っていない見出し。
pub fn seek_id() -> Id {
    Id::unique("seek")
}

/// 見出しの付いた区切り。右端に置くボタンの名前を渡すと、押された時にtrueを返す。
pub fn section(ui: &mut Ui, title: &str, action: Option<&str>, add: impl FnOnce(&mut Ui)) -> bool {
    let p = pal(ui);
    let mut hit = false;
    ui.add_space(5.0);
    let head = ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(bold(13.0)));
        if let Some(a) = action {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| hit = quiet(ui, a).clicked());
        }
    });
    let head = head.response.rect;
    add(ui);
    ui.add_space(7.0);
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range().expand(12.0), r.top() - 2.0, Stroke::new(1.0, p.soft));
    let all = Rect::from_min_max(head.min, Pos2::new(r.right().max(head.right()), r.top() - 6.0));
    mark(ui.ctx(), title, all.intersect(ui.clip_rect()));
    if ui.data(|d| d.get_temp::<String>(seek_id())).is_some_and(|s| s == title) {
        ui.scroll_to_rect(all, Some(egui::Align::Center));
        ui.data_mut(|d| d.remove::<String>(seek_id()));
        ui.ctx().request_repaint();
    }
    hit
}

pub fn check(ui: &mut Ui, label: &str, on: bool) -> bool {
    let mut v = on;
    ui.checkbox(&mut v, label).changed()
}

/// 大きな画面の上に出す窓。閉じるなら`true`を返す。
pub fn dialog(ctx: &egui::Context, title: &str, size: egui::Vec2, add: impl FnOnce(&mut Ui)) -> bool {
    let mut close = false;
    let screen = ctx.content_rect();
    let size = size.min(screen.size() - vec2(32.0, 32.0));
    let m = egui::Modal::new(Id::unique("dialog")).backdrop_color(Color32::from_black_alpha(140)).show(ctx, |ui| {
        ui.set_width(size.x);
        ui.set_max_height(size.y);
        let p = pal(ui);
        egui::Frame::new().inner_margin(egui::Margin { left: 18, right: 10, top: 9, bottom: 9 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).font(bold(16.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| close = icon_button(ui, "close", false, Tip::new("閉じる")).clicked());
            });
        });
        let y = ui.cursor().top();
        ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, p.line));
        ui.spacing_mut().item_spacing.y = 6.0;
        // 低い窓で入りきらない時は、中身を送れるようにする
        let high = screen.height() - 32.0 - (y - ui.min_rect().top());
        egui::ScrollArea::vertical().id_salt("dialog body").max_height(high).auto_shrink([false, true]).show(ui, add);
    });
    close || m.should_close()
}

pub fn elided(ui: &mut Ui, text: impl Into<WidgetText>) -> Response {
    ui.add(egui::Label::new(text).truncate())
}

pub use theme::checker;
