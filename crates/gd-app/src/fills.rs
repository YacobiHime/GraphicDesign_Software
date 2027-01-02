//! 塗りの変え方。1色・グラデーション・柄の切り替えと、色の並びの編集。

use eframe::egui::{self, Align as EAlign, Color32, CursorIcon, Layout, Mesh, Rect, Response, RichText, Sense, Stroke as Pen, StrokeKind, Ui, pos2, vec2};
use gd_core::{Color, Content, Document, Fill, FinishKind, Layer, Shape, Stops, Tile, Xf};

use crate::{
    App,
    commands::{Cmd, look_scale},
    library::{Page, bring},
    state::Target,
    theme::{checker, color32, pal},
    widgets::{Bar, Tip, check, chip, quiet, seg, sized_icon, tip, twice},
};

/// 文字の中の柄は細かく、大きな図形の柄は大きくする倍率。
pub fn tile_scale(l: &Layer, f: &Fill) -> f64 {
    let k = match &l.content {
        Content::Text(t) => (t.size / 160.0).max(0.05),
        Content::Shape(s) => area_scale(s.w, s.h),
        _ => 1.0,
    };
    // 絵の柄は、元より大きくするとぼける
    if f.asset().is_some() { k.min(1.0) } else { k }
}
fn area_scale(w: f64, h: f64) -> f64 {
    (w.min(h) / 300.0).clamp(0.4, 4.0)
}
/// 柄に使う、少しだけ明るい色か暗い色。
fn shade(c: Color) -> Color {
    let [r, g, b, a] = c.0;
    let light = 0.3 * r as f32 + 0.59 * g as f32 + 0.11 * b as f32;
    let (to, k) = if light > 150.0 { (0.0, 0.22) } else { (255.0, 0.25) };
    let f = |v: u8| (v as f32 + (to - v as f32) * k).round() as u8;
    Color([f(r), f(g), f(b), a])
}
/// グラデーションを、左から右への帯として描く。
pub fn ramp(ui: &Ui, r: Rect, stops: &[(f32, Color)], down: bool) {
    let mut m = Mesh::default();
    let ends = [(0.0, stops[0].1), (1.0, stops[stops.len() - 1].1)];
    let all = [ends[0]].into_iter().chain(stops.iter().copied()).chain([ends[1]]);
    for (i, (t, c)) in all.enumerate() {
        let c = color32(c);
        let (a, b) = if down {
            let y = r.top() + r.height() * t;
            (pos2(r.left(), y), pos2(r.right(), y))
        } else {
            let x = r.left() + r.width() * t;
            (pos2(x, r.top()), pos2(x, r.bottom()))
        };
        m.colored_vertex(a, c);
        m.colored_vertex(b, c);
        if i > 0 {
            let i = i as u32 * 2;
            m.add_triangle(i - 2, i - 1, i);
            m.add_triangle(i - 1, i, i + 1);
        }
    }
    ui.painter().add(m);
}

impl App {
    /// 「見た目」の、塗りの欄。
    pub fn fill_props(&mut self, ui: &mut Ui, l: &Layer, f: &Fill, run: &mut Option<Cmd>) {
        let kind = match f {
            Fill::None | Fill::Solid(_) => 0,
            Fill::Gradient { .. } => 1,
            Fill::Pattern { .. } => 2,
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new("塗り").color(pal(ui).sub));
            if let Some(n) = seg(ui, &[("1色", "1色にする"), ("グラデーション", "グラデーションにする"), ("柄", "柄にする")], kind, None) {
                *run = Some(Cmd::FillKind(n));
            }
        });
        let t = &mut self.tabs[self.cur];
        match f {
            Fill::None | Fill::Solid(_) => {
                ui.horizontal(|ui| {
                    if chip(ui, f, t.target == Target::Fill, "塗り").clicked() {
                        t.target = Target::Fill;
                    }
                    if quiet(ui, "見本から選ぶ").clicked() {
                        *run = Some(Cmd::Book(Page::Color));
                    }
                });
            }
            Fill::Gradient { angle, round, .. } => {
                self.ramp_box(ui, f);
                ui.horizontal(|ui| {
                    if seg(ui, &[("まっすぐ", "まっすぐなグラデーション"), ("円形", "円形のグラデーション")], *round as usize, None).is_some() {
                        self.tabs[self.cur].edit_sel("グラデーションの形", None, |l| {
                            if let Some(Fill::Gradient { round, .. }) = l.fill_mut() {
                                *round = !*round
                            }
                        });
                    }
                    if sized_icon(ui, "stretch", false, Tip::new("色の並びを逆にする"), 26.0, 16.0).clicked() {
                        self.tabs[self.cur].edit_sel("グラデーションを逆に", None, |l| {
                            if let Some(Fill::Gradient { a, b, mid, .. }) = l.fill_mut() {
                                std::mem::swap(a, b);
                                *mid = Stops::new(&mid.as_slice().iter().map(|&(t, c)| (1.0 - t, c)).collect::<Vec<_>>());
                            }
                        });
                    }
                    ui.with_layout(Layout::right_to_left(EAlign::Center), |ui| {
                        if quiet(ui, "見本から選ぶ").clicked() {
                            *run = Some(Cmd::Book(Page::Ramp));
                        }
                    });
                });
                if !round && let Some(v) = Bar::new("向き", -180.0..=180.0, "°").show(ui, *angle) {
                    self.tabs[self.cur].edit_sel("グラデーションの向き", Some("angle"), |l| {
                        if let Some(Fill::Gradient { angle, .. }) = l.fill_mut() {
                            *angle = v
                        }
                    });
                }
            }
            Fill::Pattern { tile, a, b, size, angle } => {
                ui.horizontal(|ui| {
                    // 絵の柄は、絵の色のまま使う
                    if !matches!(tile, Tile::Image(_)) {
                        if chip(ui, &Fill::Solid(*a), t.target == Target::Fill, "柄").clicked() {
                            t.target = Target::Fill;
                        }
                        if chip(ui, &if b.0[3] == 0 { Fill::None } else { Fill::Solid(*b) }, t.target == Target::Fill2, "柄の下").clicked() {
                            t.target = Target::Fill2;
                        }
                        let clear = b.0[3] == 0;
                        if check(ui, "下を透かす", clear) {
                            t.edit_sel("柄の下を透かす", None, |l| {
                                if let Some(Fill::Pattern { b, .. }) = l.fill_mut() {
                                    b.0[3] = if clear { 255 } else { 0 }
                                }
                            });
                        }
                    }
                    ui.with_layout(Layout::right_to_left(EAlign::Center), |ui| {
                        if quiet(ui, "見本から選ぶ").clicked() {
                            *run = Some(Cmd::Book(Page::Tile));
                        }
                    });
                });
                let top = (tile.start() * tile_scale(l, f) * 4.0).max(size * 1.5).max(40.0).round();
                if let Some(v) = Bar::new("柄の大きさ", 2.0..=top, "px").show(ui, *size) {
                    t.edit_sel("柄の大きさ", Some("tile size"), |l| {
                        if let Some(Fill::Pattern { size, .. }) = l.fill_mut() {
                            *size = v.clamp(1.0, 8192.0)
                        }
                    });
                }
                if let Some(v) = Bar::new("柄の向き", -90.0..=90.0, "°").show(ui, *angle) {
                    t.edit_sel("柄の向き", Some("tile angle"), |l| {
                        if let Some(Fill::Pattern { angle, .. }) = l.fill_mut() {
                            *angle = v
                        }
                    });
                }
            }
        }
    }

    /// 色の並び。つまみを押すとその色を変えられ、帯を押すと色が増える。
    pub fn ramp_box(&mut self, ui: &mut Ui, f: &Fill) {
        let p = pal(ui);
        let stops = f.stops();
        let n = stops.len();
        let (all, bar) = ui.allocate_exact_size(vec2(ui.available_width(), 41.0), Sense::click());
        let r = Rect::from_min_max(all.min + vec2(8.0, 2.0), pos2(all.right() - 8.0, all.top() + 22.0));
        checker(ui.painter(), r, 5.0);
        ramp(ui, r, &stops, false);
        ui.painter().rect_stroke(r, 2.0, Pen::new(1.0, p.line), StrokeKind::Outside);
        let target = |i: usize| match i {
            0 => Target::Fill,
            i if i + 1 == n => Target::Fill2,
            i => Target::Mid(i - 1),
        };
        let place = |x: f32| ((x - r.left()) / r.width()).clamp(0.02, 0.98);
        let bar = tip(
            bar,
            Tip {
                name: "色の並び", help: "帯を押すと、そこに色が増えます。つまみを押すと、その色をカラーサークルで変えられます", ..Default::default()
            },
        );
        bar.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, "色の並び"));
        let t = &mut self.tabs[self.cur];
        let mut next: Option<Vec<(f32, Color)>> = None;
        for (i, &(at, c)) in stops.iter().enumerate() {
            let x = r.left() + r.width() * at;
            let h = Rect::from_center_size(pos2(x, r.bottom() + 10.0), vec2(14.0, 14.0));
            let mid = i > 0 && i + 1 < n;
            let name = match i {
                0 => "グラデーションの上の色".to_owned(),
                _ if mid => format!("グラデーションの途中の色{}", i),
                _ => "グラデーションの下の色".into(),
            };
            let res = ui.interact(h.expand(2.0), all_id(ui, i), if mid { Sense::click_and_drag() } else { Sense::click() });
            let on = t.target == target(i);
            res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &name));
            let q = ui.painter();
            q.line_segment([pos2(x, r.bottom()), pos2(x, h.top())], Pen::new(1.0, p.sub));
            q.rect_filled(h, 3.0, color32(Color([c.0[0], c.0[1], c.0[2], 255])));
            q.rect_stroke(h, 3.0, Pen::new(if on { 2.5 } else { 1.0 }, if on { p.acc } else { p.sub }), StrokeKind::Outside);
            if c.0[3] < 255 {
                // 透けている色の印
                q.line_segment([h.left_bottom(), h.right_top()], Pen::new(1.5, Color32::from_rgb(230, 70, 80)));
            }
            if res.clicked() || res.drag_started() {
                t.target = target(i);
            }
            if mid && (res.secondary_clicked() || twice(&res)) {
                let mut s = stops.clone();
                s.remove(i);
                next = Some(s);
                t.target = Target::Fill;
            } else if mid
                && res.dragged()
                && let Some(q) = res.interact_pointer_pos()
            {
                let mut s = stops.clone();
                let (lo, hi) = (s[i - 1].0 + 0.01, s[i + 1].0 - 0.01);
                s[i].0 = place(q.x).clamp(lo.min(hi), hi.max(lo));
                next = Some(s);
            }
            let help = if mid { "引くと場所が変わり、ダブルクリックで外せます" } else { "押すと、カラーサークルで変えられます" };
            tip(res.on_hover_cursor(CursorIcon::PointingHand), Tip { name: &name, help, ..Default::default() });
        }
        if bar.clicked()
            && let Some(q) = bar.interact_pointer_pos().filter(|q| q.y < r.bottom() + 2.0)
        {
            if n >= Stops::MAX + 2 {
                return self.say(format!("途中の色は{}つまでです", Stops::MAX));
            }
            let at = place(q.x);
            let i = stops.iter().filter(|s| s.0 <= at).count().clamp(1, n - 1);
            let ((t0, a), (t1, b)) = (stops[i - 1], stops[i]);
            let k = ((at - t0) / (t1 - t0).max(1e-6)).clamp(0.0, 1.0);
            let c = Color(std::array::from_fn(|j| (a.0[j] as f32 + (b.0[j] as f32 - a.0[j] as f32) * k).round() as u8));
            let mut s = stops.clone();
            s.insert(i, (at, c));
            next = Some(s);
            t.target = Target::Mid(i - 1);
        }
        if let Some(s) = next {
            t.edit_sel("グラデーションの色", Some("stops"), |l| {
                if let Some(Fill::Gradient { mid, .. }) = l.fill_mut() {
                    *mid = Stops::new(&s[1..s.len() - 1]);
                }
            });
        }
    }

    /// 1色・グラデーション・柄を切り替える。今の色は、できるだけ残す。
    pub fn set_fill_kind(&mut self, n: usize) {
        let t = &mut self.tabs[self.cur];
        t.edit_sel(["1色にする", "グラデーションにする", "柄にする"][n.min(2)], None, |l| {
            let k = tile_scale(l, &Fill::None);
            let Some(f) = l.fill_mut() else { return };
            // 柄の時は、広く見えている下の色を元の色とみなす
            let c = match *f {
                Fill::Pattern { b, .. } if b.0[3] > 0 => b,
                Fill::Pattern { a, .. } => a,
                _ => f.first().unwrap_or(Color::WHITE),
            };
            *f = match n {
                0 => Fill::Solid(c),
                1 => Fill::grad(c, Color::hex(0x3a3185)),
                _ => {
                    let mut f = Fill::pattern(Tile::Dots, shade(c), c);
                    f.scale(k);
                    f
                }
            };
        });
        t.target = Target::Fill;
    }

    /// 選んだ物を、見本の塗りにする。絵やフォルダには、その形に切り抜いた物を重ねる。
    /// `own`は自分で保存した物。色と大きさも、保存した通りにする。
    pub fn put_fill(&mut self, fill: Fill, name: &str, own: bool) {
        let pictures = self.library.pictures.clone();
        let t = &mut self.tabs[self.cur];
        if t.sel.is_empty() {
            self.backdrop = Some(fill);
            return self.say_with("塗る相手がありません。文字・図形・絵を選んでから押してください".into(), "画面いっぱいに敷く", Cmd::Backdrop);
        }
        if let Some(f) = t.one().and_then(Layer::finish) {
            // 仕上げには、使える塗りが決まっている
            let kind = f.kind;
            let ok = matches!(fill, Fill::Gradient { .. }) && matches!(kind, FinishKind::Tint | FinishKind::Map | FinishKind::Wash);
            if !ok {
                return self.say(format!("「{}」には、その見本は使えません。色は、カラーサークルで選べます", kind.name()));
            }
            t.edit_sel(&format!("「{name}」の色にする"), None, |l| l.fill_mut().into_iter().for_each(|f| *f = fill));
            t.target = Target::Fill;
            return;
        }
        let sel = t.sel.clone();
        let boxes: Vec<_> = sel.iter().map(|&i| (i, t.bounds(i), t.origin(i))).collect();
        let mut over = vec![];
        t.edit(&format!("「{name}」で塗る"), None, |d| {
            for (id, area, o) in boxes {
                let mut fill = fill;
                bring(&pictures, d, &mut fill);
                let Some(l) = d.layer_mut(id) else { continue };
                // 絵には、その大きさの図形として重ねる
                let k = if l.fill_ref().is_some() { tile_scale(l, &fill) } else { area.map_or(1.0, |r| area_scale(r.width(), r.height())) };
                fill.scale(if fill.asset().is_some() { k.min(1.0) } else { k });
                if let Some(f) = l.fill_mut().filter(|_| !own) {
                    // 柄を付け替えても、選んだ色は変えない。1色の物は、その色を下に残す
                    let colors = match *f {
                        Fill::Pattern { a, b, .. } => Some((a, b)),
                        Fill::Solid(c) => Some((shade(c), c)),
                        _ => None,
                    };
                    if let (Fill::Pattern { tile, a, b, .. }, Some(c)) = (&mut fill, colors)
                        && !matches!(tile, Tile::Image(_))
                    {
                        (*a, *b) = c;
                    }
                    // 別の柄を試している間は、直した大きさを変えない
                    if let (Fill::Pattern { tile, size, .. }, Fill::Pattern { tile: t, size: s, .. }) = (&mut fill, *f)
                        && !matches!((*tile, t), (Tile::Image(_), _) | (_, Tile::Image(_)))
                    {
                        *size = tile.start() * s / t.start();
                    }
                    *f = fill.or_solid();
                    continue;
                }
                if let Some(f) = l.fill_mut() {
                    *f = fill.or_solid();
                    continue;
                }
                let (Some(area), Some(at)) = (area.map(|r| (r - o).expand()), d.place(id)) else { continue };
                let new = d.new_id();
                let mut l = Layer::new(new, Content::Shape(Shape { w: area.width(), h: area.height(), fill, ..Default::default() }));
                (l.name, l.clip, l.xf) = (name.into(), true, Xf::at(area.x0, area.y0));
                d.insert(gd_core::Place { index: at.index + 1, ..at }, l);
                over.push(new);
            }
        });
        t.target = Target::Fill;
        t.history.seal();
        if !over.is_empty() {
            t.select(over);
            self.say("絵の形に切り抜いて、上に重ねました。合成モードや濃さを変えると、なじみます".into());
        }
    }

    /// 今の画面の一番下に、塗りを敷く。
    pub fn put_backdrop(&mut self) {
        let Some(mut fill) = self.backdrop.take() else { return };
        let pictures = self.library.pictures.clone();
        let t = &mut self.tabs[self.cur];
        let Some((id, w, h)) = t.doc.screen(t.screen).map(|s| (s.id, s.width as f64, s.height as f64)) else { return };
        let mut new = 0;
        t.edit("塗りを敷く", None, |d: &mut Document| {
            bring(&pictures, d, &mut fill);
            fill.scale((w.min(h) / 600.0).clamp(0.4, 4.0));
            new = d.new_id();
            let mut l = Layer::new(new, Content::Shape(Shape { w, h, fill, ..Default::default() }));
            l.name = "背景の塗り".into();
            d.insert(gd_core::Place { screen: id, parent: None, index: 0 }, l);
        });
        t.select(vec![new]);
    }

    /// 選んだ物に、見本の飾りを付ける。
    pub fn put_style(&mut self, name: &str, fill: Option<Fill>, effects: &gd_core::Effects, bones: Option<gd_core::Bones>) {
        let pictures = self.library.pictures.clone();
        let t = &mut self.tabs[self.cur];
        if t.sel.is_empty() {
            return self.say("先に、文字や図形、絵を選んでください".into());
        }
        let sel = t.sel.clone();
        t.edit(&format!("スタイル「{name}」"), None, |d| {
            let mut fill = fill;
            if let Some(f) = &mut fill {
                bring(&pictures, d, f);
            }
            for id in sel {
                let Some(l) = d.layer_mut(id) else { continue };
                let k = look_scale(l);
                let mut new = effects.clone();
                new.scale(k);
                new.strokes.iter_mut().for_each(|s| s.width = s.width.round().max(1.0));
                // 色合いやぼかしは、飾りとは別に決めた物なので残す
                let old = std::mem::take(&mut l.effects);
                l.effects = gd_core::Effects { adjust: old.adjust, curves: old.curves, blur: old.blur, ..new };
                if let gd_core::Content::Text(x) = &mut l.content
                    && (bones.is_some() || x.bones.as_ref().is_some_and(crate::ornament::is_stock))
                {
                    x.bones = bones;
                }
                if let (Some(mut to), Some(f)) = (fill, l.fill_mut()) {
                    to.scale(k);
                    *f = to;
                }
            }
        });
        t.target = Target::Fill;
        self.practiced(1);
    }
}

fn all_id(ui: &Ui, i: usize) -> egui::Id {
    ui.scope_id().with(("ramp stop", i))
}

/// 塗りの見本。グラデーションは色の並び、柄は2色の斜め分けで表す。
pub fn fill_box(ui: &Ui, r: Rect, fill: &Fill) {
    let q = ui.painter();
    match fill {
        Fill::None => {
            q.rect_filled(r, 4.0, pal(ui).field);
            q.line_segment([r.left_bottom(), r.right_top()], Pen::new(1.5, Color32::from_rgb(230, 70, 80)));
        }
        Fill::Solid(c) => drop(q.rect_filled(r, 4.0, color32(*c))),
        Fill::Gradient { .. } => ramp(ui, r, &fill.stops(), true),
        Fill::Pattern { a, b, .. } => {
            q.rect_filled(r, 4.0, color32(*b));
            let mut x = r.left() - r.height();
            while x < r.right() {
                let band = [pos2(x, r.bottom()), pos2(x + r.height(), r.top())];
                q.with_clip_rect(r.intersect(ui.clip_rect())).line_segment(band, Pen::new(3.0, color32(*a)));
                x += 8.0;
            }
        }
    }
}

pub fn book_button(ui: &mut Ui, on: bool) -> Response {
    let p = pal(ui);
    let (bg, ink) = if on { (p.accbg, p.accink) } else { (p.soft, p.ink) };
    let b = ui.add(egui::Button::new(RichText::new("見本帳").size(12.0).color(ink)).fill(bg).min_size(vec2(0.0, 22.0)));
    b.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, "見本帳"));
    crate::widgets::mark(ui.ctx(), "見本帳", b.rect);
    tip(
        b,
        Tip {
            name: "見本帳", help: "色・グラデーション・柄・スタイル・図形を、見本から選びます。自分で保存した物や、読み込んだ物も入ります", ..Default::default()
        },
    )
}
