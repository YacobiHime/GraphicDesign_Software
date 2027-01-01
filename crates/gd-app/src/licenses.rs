//! ソフトに入っている部品の、使用許諾の一覧。中身は`installer/licenses.py`で作る。

use eframe::egui::{self, Align2, Color32, RichText, ScrollArea, Sense, Ui, vec2};
use serde::Deserialize;

use crate::{
    App, commands,
    theme::{bold, font, pal},
    widgets::*,
};

#[derive(Deserialize)]
pub struct Part {
    pub name: String,
    pub version: String,
    pub license: String,
    pub home: String,
    texts: Vec<usize>,
}
#[derive(Deserialize)]
pub struct Book {
    /// 一覧を作った時の、部品の組み合わせの印
    pub lock: String,
    pub parts: Vec<Part>,
    texts: Vec<String>,
}

impl Book {
    pub fn read() -> Book {
        serde_json::from_str(include_str!("licenses.json")).expect("許諾の一覧が壊れている")
    }
    pub fn text(&self, p: &Part) -> String {
        p.texts.iter().filter_map(|&i| self.texts.get(i)).map(String::as_str).collect::<Vec<_>>().join("\n\n────────\n\n")
    }
    /// 全部を1つの文にする。同じ文は、使っている部品をまとめて1回だけ書く。
    pub fn whole(&self) -> String {
        let mut out = String::new();
        for (i, t) in self.texts.iter().enumerate() {
            for p in self.parts.iter().filter(|p| p.texts.contains(&i)) {
                out += &format!("{} {}（{}）{}\n", p.name, p.version, p.license, p.home);
            }
            out += &format!("\n{t}\n\n================================\n\n");
        }
        out
    }
}

pub struct Licenses {
    book: Book,
    pub query: String,
    /// 見ている部品
    pub at: usize,
}
impl Default for Licenses {
    fn default() -> Self {
        Licenses { book: Book::read(), query: String::new(), at: 0 }
    }
}

impl App {
    pub(crate) fn licenses_dialog(&mut self, ctx: &egui::Context, l: &mut Licenses) -> bool {
        let high = (ctx.content_rect().height() - 250.0).clamp(120.0, 420.0);
        let close = dialog(ctx, "使っている部品と使用許諾", vec2(760.0, 620.0), |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 18, right: 18, top: 12, bottom: 16 }).show(ui, |ui| {
                note(ui, "このソフトは、ほかの人が公開している部品を使っています。この一覧はソフトの中に入っているので、人に渡す時も一緒に付いていきます。");
                ui.add_space(4.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(230.0);
                        ui.add(egui::TextEdit::singleline(&mut l.query).align(Align2::LEFT_CENTER).hint_text("部品の名前で探す").desired_width(f32::INFINITY));
                        names(ui, l, high - 34.0);
                    });
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        let Some(p) = l.book.parts.get(l.at) else { return };
                        ui.label(RichText::new(format!("{} {}", p.name, p.version)).font(bold(14.0)));
                        ui.label(RichText::new(format!("{}　{}", p.license, p.home)).font(font(12.0)).color(pal(ui).sub));
                        let text = l.book.text(p);
                        ScrollArea::vertical().id_salt(("license text", l.at)).max_height(high - 44.0).min_scrolled_height(high - 44.0).auto_shrink(false).show(ui, |ui| {
                            ui.label(RichText::new(text).font(font(12.0)).line_height(Some(18.0)));
                        });
                    });
                });
                ui.add_space(6.0);
                if button(ui, "全部をコピー").clicked() {
                    ctx.copy_text(l.book.whole());
                    self.say("使用許諾の文を、全部コピーしました".into());
                }
            });
        });
        !close
    }
}

fn names(ui: &mut Ui, l: &mut Licenses, high: f32) {
    let q = commands::fold(&l.query);
    let list: Vec<usize> = l.book.parts.iter().enumerate().filter(|(_, p)| commands::fold(&p.name).contains(&q)).map(|(i, _)| i).collect();
    if list.is_empty() {
        return note(ui, "見つかりませんでした。");
    }
    ui.spacing_mut().item_spacing.y = 1.0;
    ScrollArea::vertical().id_salt("license names").max_height(high).min_scrolled_height(high).auto_shrink(false).show_rows(ui, 26.0, list.len(), |ui, rows| {
        for &i in &list[rows] {
            let p = &l.book.parts[i];
            let c = pal(ui);
            let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
            let on = i == l.at;
            let back = match () {
                _ if on => c.accbg,
                _ if res.hovered() => c.hover,
                _ => Color32::TRANSPARENT,
            };
            let q = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
            q.rect_filled(r, 4.0, back);
            q.text(r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, &p.name, font(12.5), if on { c.accink } else { c.ink });
            res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, format!("部品 {}", p.name)));
            if res.clicked() {
                l.at = i;
            }
        }
    });
}
