//! 飾り。見本帳の「飾り」から置く、置いた後に数字を変えて作り直す、点線にする。

use std::collections::BTreeMap;

use eframe::egui::{self, ComboBox, Ui};
use gd_core::{
    kurbo::{BezPath, Point, Rect, Vec2},
    *,
};

use crate::{
    App,
    commands::Cmd,
    library::{Item, Page},
    state::Target,
    widgets::*,
};

/// 最初からある飾り。`(名前, まとまり, 中身)`
pub fn stock() -> Vec<(String, &'static str, Item)> {
    let mut out: Vec<(String, &'static str, Item)> = vec![];
    out.extend(craft_stock().into_iter().map(|(n, g, c)| (n.to_owned(), g, Item::Craft(Box::new(c)))));
    for (group, names) in stock::DECOS {
        out.extend(names.iter().map(|n| (n.to_string(), *group, Item::Deco(n.to_string()))));
    }
    let made = |name: &str, kind, w, h, f: fn(&mut Made)| {
        let mut m = Made::new(kind);
        f(&mut m);
        (name.to_owned(), "しぶき・帯・網点", Item::Piece(Shape { kind: ShapeKind::Made, w, h, made: Some(m), ..Default::default() }))
    };
    out.extend([
        made("しぶき", MadeKind::Splash, 340.0, 340.0, |_| {}),
        made("飛び散ったしぶき", MadeKind::Splash, 420.0, 420.0, |m| (m.seed, m.knobs) = (4, [0.9, 0.8, 0.0, 0.9])),
        made("垂れるしぶき", MadeKind::Splash, 360.0, 420.0, |m| (m.seed, m.knobs) = (3, [0.4, 0.3, 0.9, 0.4])),
        made("筆の帯", MadeKind::Band, 760.0, 150.0, |_| {}),
        made("かすれた帯", MadeKind::Band, 760.0, 130.0, |m| (m.seed, m.knobs) = (3, [0.9, 0.8, 0.3, 0.4])),
        made("重ねた帯", MadeKind::Band, 760.0, 320.0, |m| (m.seed, m.count) = (5, 3)),
        made("消える網点", MadeKind::Fade, 600.0, 600.0, |_| {}),
        made("隅の網点", MadeKind::Fade, 500.0, 500.0, |m| m.way = 2),
        made("消えるひし形", MadeKind::Fade, 600.0, 600.0, |m| (m.form, m.way, m.pitch) = (1, 1, 34.0)),
        made("消える線", MadeKind::Fade, 600.0, 600.0, |m| (m.form, m.pitch) = (2, 30.0)),
    ]);
    let line = |name: &str, dash, closed: bool| {
        let mut p = BezPath::new();
        if closed {
            p = Shape { kind: ShapeKind::Ellipse, w: 300.0, h: 300.0, ..Default::default() }.path();
        } else {
            p.move_to((0.0, 0.0));
            p.line_to((600.0, 0.0));
        }
        let s = Shape { line: Some(12.0), dash: Some(dash), closed, ..Shape::from_path(&p) };
        (name.to_owned(), "点線", Item::Piece(s))
    };
    out.extend([
        line("丸い点の線", Dash::DOTS, false),
        line("短い点線", Dash::SHORT, false),
        line("長い点線", Dash::LONG, false),
        line("丸い点の輪", Dash::DOTS, true),
        line("縫い目の輪", Dash { round: true, ..Dash::SHORT }, true),
    ]);
    out
}

/// 飾りの色の名前。
pub fn color_name(m: &Make, i: usize) -> String {
    match (m, i) {
        (Make::Duo(_), 0) => "塗り".into(),
        (Make::Duo(_), 1) => "線".into(),
        (Make::Note(_), 0) => "紙".into(),
        (Make::Note(_), 1) => "罫線".into(),
        (Make::Note(_), 2) => "留め具".into(),
        (Make::Mood(_), i) => MoodColor::ALL.get(i).map_or("色", |r| r.name()).into(),
        _ => format!("飾り {}", i + 1),
    }
}

/// 飾りが入る箱。レイヤーの外側の座標。
pub(crate) fn room(l: &Layer) -> Rect {
    if let Some(c) = l.craft() {
        let p = c.corners();
        return Rect::from_points(p[0], p[2]).union(Rect::from_points(p[1], p[3]));
    }
    match &l.content {
        Content::Shape(s) => l.xf.affine().transform_rect_bbox(s.rect()),
        _ => l.children().iter().map(room).reduce(|a, b| a.union(b)).unwrap_or_default(),
    }
}
/// 見本の箱に収める。散らした物は、大きさが分かるよう、箱いっぱいに広げる。
pub fn fit_in(mut l: Layer, w: f64, h: f64) -> Layer {
    let b = room(&l);
    let (kx, ky) = (w / b.width().max(1.0), h / b.height().max(1.0));
    let k = if matches!(l.craft(), Some(Craft { make: Make::Scatter(_), .. })) { kx.max(ky) } else { kx.min(ky) * 0.8 };
    l.transform(b.center(), k, 0.0);
    l.translate(Point::new(w / 2.0, h / 2.0) - b.center());
    l
}

impl App {
    /// 飾りのページの上に出す、見せ方の選び方。
    pub fn deco_ways(&mut self, ui: &mut Ui) {
        let help = ["飾りを塗る", "飾りを線だけにする", "塗りと線をずらす", "しまで塗る", "水玉で塗る", "飾りをぼかす"];
        let names = Way::ALL.map(|w| (w.name(), help[w as usize]));
        if let Some(n) = seg(ui, &names, self.deco as usize, Some(ui.available_width())) {
            self.deco = Way::ALL[n];
        }
        let now = (self.deco, self.color, self.color2);
        // 色を動かしている間は、見本を描き直さない
        if self.deco_drawn != Some(now) && !ui.input(|i| i.pointer.any_down()) {
            self.deco_drawn = Some(now);
            let ids: Vec<String> = crate::library::stock()
                .iter()
                .chain(&self.library.entries)
                .chain(&self.library.recent)
                .filter(|e| e.item.page() == Some(Page::Deco))
                .map(|e| format!("book {}", e.id))
                .collect();
            ids.iter().for_each(|k| drop(self.thumbs.named.remove(k)));
        }
    }

    /// 飾りのレイヤー。左上を(0, 0)に置く。`k`は、短い辺が1000pxの画面に対する倍率。
    pub fn deco_layer(&self, d: &mut Document, name: &str, item: &Item, k: f64) -> Option<Layer> {
        let (a, b) = (self.color, self.color2);
        match item {
            Item::Deco(n) => {
                let mut s = stock::figure_named(n)?.shape();
                s.scale(k * 3.0);
                if self.deco == Way::Duo && !stock::is_thin(n) {
                    let duo = Duo { shape: Box::new(stock::figure_named(n)?.shape()), angle: 125.0, gap: 0.07, line: 0.028, dash: false, under: false };
                    let c = Craft { make: Make::Duo(duo), seed: 1, at: Xf::default(), w: s.w, h: s.h, colors: vec![a, b] };
                    return Some(c.folder(d, name, ""));
                }
                let mut made = dressed(name, &s, self.deco, a, b);
                made.iter_mut().for_each(|l| l.id = d.new_id());
                if made.len() == 1 {
                    return made.pop();
                }
                let f = Folder::new(made);
                Some(Layer { name: name.into(), blend: BlendMode::PassThrough, ..Layer::new(d.new_id(), Content::Folder(f)) })
            }
            Item::Piece(s) => {
                let mut s = s.clone();
                s.scale(k);
                s.fill = Fill::Solid(a);
                Some(Layer { name: name.into(), ..Layer::new(d.new_id(), Content::Shape(s)) })
            }
            Item::Craft(c) => Some(c.resized(k).folder(d, name, &self.new_font().0)),
            _ => None,
        }
    }

    /// 飾りを、今の画面に置く。
    pub fn put_deco(&mut self, name: &str, item: &Item) {
        let t = &self.tabs[self.cur];
        let Some(s) = t.doc.screen(t.screen).cloned() else { return };
        let (w, h) = (s.width as f64, s.height as f64);
        let k = w.min(h) / 1000.0;
        let mut item = item.clone();
        let mut all = false;
        if let Item::Craft(c) = &mut item
            && let Make::Scatter(x) = &mut c.make
        {
            // 散らす物は、画面いっぱいの箱にする
            (c.w, c.h, all) = (w / k, h / k, true);
            x.size *= (w.max(h) / w.min(h)).sqrt();
            if s.wrap {
                x.flow = Flow::All;
            }
        }
        let at = t.anchor();
        // 見ている所の真ん中。画面の外を見ている時は、画面の真ん中
        let seen = t.view.to_doc(t.view.center()) - s.origin();
        let mid = if Rect::new(w * 0.15, h * 0.15, w * 0.85, h * 0.85).contains(seen) { seen } else { Point::new(w / 2.0, h / 2.0) };
        let mut d = t.doc.clone();
        let Some(mut l) = self.deco_layer(&mut d, name, &item, k) else { return };
        let b = room(&l);
        let mut by = if all { Vec2::ZERO } else { (mid - b.center()).round() };
        // 続けて置いた時に、前の物とぴったり重ならないようにする
        let step = (60.0 * k).round().max(1.0);
        while !all && s.layers.iter().any(|o| o.name == l.name && (room(o).center() - (b.center() + by)).hypot() < step * 0.5) {
            by += Vec2::new(step, step);
            if by.x + b.center().x > w {
                break;
            }
        }
        l.translate(by);
        let id = l.id;
        let t = &mut self.tabs[self.cur];
        t.edit("飾りを置く", None, |doc| {
            doc.next_id = d.next_id;
            doc.insert(at, l);
        });
        t.select(vec![id]);
        self.set_tool(crate::state::Tool::Select);
        self.say(
            match item {
                Item::Craft(c) => match c.make {
                    Make::Note(_) => "貼り紙を置きました。文字は、2回押すと書き換えられます",
                    _ => "散らしました。数や大きさは、右の「散らした飾り」で変えられます",
                },
                _ => "飾りを置きました。動かしたり、大きさを変えたりできます",
            }
            .into(),
        );
    }

    /// 選んでいる飾りを、見本帳に残す形にする。
    pub fn kept_deco(&self) -> Option<Item> {
        let t = self.tab()?;
        let l = t.one()?;
        let s = t.doc.screen(t.doc.place(l.id)?.screen)?;
        let k = 1000.0 / s.width.min(s.height).max(1) as f64;
        match &l.content {
            Content::Folder(f) => Some(Item::Craft(Box::new(f.craft.as_ref()?.resized(k)))),
            Content::Shape(s) if s.made.is_some() || s.dash.is_some() => {
                let mut s = s.clone();
                s.scale(k);
                Some(Item::Piece(s))
            }
            _ => None,
        }
    }

    // ---- 置いた後

    /// 作り直せる飾りの節。
    pub fn craft_props(&mut self, ui: &mut Ui, l: &Layer, run: &mut Option<Cmd>) {
        let Some(c) = l.craft().cloned() else { return };
        let id = l.id;
        let t = &mut self.tabs[self.cur];
        let mut set = |t: &mut crate::state::Tab, key: &str, f: &mut dyn FnMut(&mut Craft)| {
            let key = (!key.is_empty()).then(|| format!("craft {id} {key}"));
            t.edit("飾りを作り直す", key.as_deref(), |d| d.remake(id, |c| f(c)));
        };
        let again = matches!(c.make, Make::Scatter(_) | Make::Mood(_)).then_some("並べ直す");
        let shuffle = section(ui, c.make.name(), again, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                for (i, v) in c.colors.iter().enumerate() {
                    if chip(ui, &Fill::Solid(*v), t.target == Target::Craft(i), &color_name(&c.make, i)).clicked() {
                        t.target = Target::Craft(i);
                    }
                }
                if matches!(c.make, Make::Scatter(_)) {
                    if c.colors.len() < 6 && sized_icon(ui, "plus", false, Tip::new("色を足す"), 26.0, 14.0).clicked() {
                        let last = c.colors.last().copied().unwrap_or(Color::WHITE);
                        set(t, "", &mut |c| c.colors.push(last));
                        t.target = Target::Craft(c.colors.len());
                    }
                    if c.colors.len() > 1 && sized_icon(ui, "close", false, Tip::new("選んだ色を外す"), 26.0, 14.0).clicked() {
                        let i = if let Target::Craft(i) = t.target { i.min(c.colors.len() - 1) } else { c.colors.len() - 1 };
                        set(t, "", &mut |c| {
                            c.colors.remove(i);
                        });
                        t.target = Target::Craft(0);
                    }
                }
            });
            match &c.make {
                Make::Mood(_) => {}
                Make::Scatter(s) => scatter_props(ui, t, s, [c.w, c.h], &mut set),
                Make::Duo(d) => {
                    type Set = fn(&mut Duo, f64);
                    let bars: [(&str, f64, std::ops::RangeInclusive<f64>, &str, Set); 3] = [
                        ("ずらす幅", d.gap * 100.0, 0.0..=30.0, "%", |d, v| d.gap = v / 100.0),
                        ("ずらす向き", d.angle, 0.0..=360.0, "°", |d, v| d.angle = v),
                        ("線の太さ", d.line * 100.0, 0.5..=12.0, "%", |d, v| d.line = v / 100.0),
                    ];
                    for (name, v, r, unit, f) in bars {
                        if let Some(v) = Bar::new(name, r, unit).step(0.5).show(ui, v) {
                            set(t, name, &mut |c| {
                                if let Make::Duo(d) = &mut c.make {
                                    f(d, v)
                                }
                            });
                        }
                    }
                    if check(ui, "線を点線にする", d.dash) {
                        set(t, "", &mut |c| {
                            if let Make::Duo(d) = &mut c.make {
                                d.dash = !d.dash
                            }
                        });
                    }
                    if check(ui, "線を塗りの下に置く", d.under) {
                        set(t, "", &mut |c| {
                            if let Make::Duo(d) = &mut c.make {
                                d.under = !d.under
                            }
                        });
                    }
                }
                Make::Note(n) => {
                    let note_set = |t: &mut crate::state::Tab, key: &str, f: &dyn Fn(&mut Note)| {
                        set(t, key, &mut |c| {
                            if let Make::Note(n) = &mut c.make {
                                f(n)
                            }
                        })
                    };
                    if let Some(i) = seg(ui, &Pin::ALL.map(|p| (p.name(), "")), n.pin as usize, Some(ui.available_width())) {
                        note_set(t, "", &|n| n.pin = Pin::ALL[i]);
                    }
                    if let Some(i) = seg(ui, &Rule::ALL.map(|p| (p.name(), "")), n.rule as usize, None) {
                        note_set(t, "", &|n| n.rule = Rule::ALL[i]);
                    }
                    if let Some(v) = Bar::new("角のめくれ", 0.0..=100.0, "%").show(ui, n.curl * 100.0) {
                        note_set(t, "curl", &|n| n.curl = v / 100.0);
                    }
                    if n.rule != Rule::None
                        && let Some(v) = Bar::new("線の間隔", 4.0..=30.0, "%").step(0.5).show(ui, n.pitch * 100.0)
                    {
                        note_set(t, "pitch", &|n| n.pitch = v / 100.0);
                    }
                    let (w, h) = (c.w, c.h);
                    if let Some(v) = Bar::new("紙の幅", 20.0..=(w * 2.0).max(800.0).round(), "px").show(ui, w) {
                        set(t, "w", &mut |c| c.w = v.max(4.0));
                    }
                    if let Some(v) = Bar::new("紙の高さ", 20.0..=(h * 2.0).max(800.0).round(), "px").show(ui, h) {
                        set(t, "h", &mut |c| c.h = v.max(4.0));
                    }
                }
            }
            if matches!(c.make, Make::Mood(_)) {
                return;
            }
            if wide(ui, "ほかの飾りを見る").clicked() {
                *run = Some(Cmd::Book(Page::Deco));
            }
            note(
                ui,
                match c.make {
                    Make::Scatter(_) => "1つずつ動かすには、左の一覧でフォルダを開いて選びます。数字を変えると並べ直すので、動かすのは最後にします。",
                    Make::Mood(_) => "",
                    Make::Duo(_) => "色は、上の四角を押してから変えます。",
                    Make::Note(_) => "文字や、後から入れた絵はそのまま残ります。",
                },
            );
        });
        if shuffle {
            set(t, "", &mut |c| c.seed = c.seed.wrapping_add(1));
        }
        if let Make::Mood(m) = &c.make {
            self.mood_props(ui, id, m);
            if wide(ui, "ほかの雰囲気を見る").clicked() {
                *run = Some(Cmd::Book(Page::Mood));
            }
            note(ui, "後ろと手前は、別々に変えられます。色は、上の四角を押してから変えます。数字を変えると並べ直すので、1つずつ動かすのは最後にします。");
        }
    }

    /// しぶき・筆の帯・網点の節。
    pub fn made_props(&mut self, ui: &mut Ui, l: &Layer) {
        let Content::Shape(Shape { kind: ShapeKind::Made, made: Some(m), .. }) = &l.content else { return };
        let t = &mut self.tabs[self.cur];
        let set = |t: &mut crate::state::Tab, key: Option<&str>, f: &dyn Fn(&mut Made)| {
            t.edit_sel("形を変える", key, |l| {
                if let Content::Shape(Shape { made: Some(m), .. }) = &mut l.content {
                    f(m)
                }
            })
        };
        let again = (m.kind != MadeKind::Fade).then_some("形を変える");
        let shuffle = section(ui, m.kind.name(), again, |ui| {
            for (list, now, way) in [(m.kind.ways(), m.way, true), (m.kind.forms(), m.form, false)] {
                if list.is_empty() {
                    continue;
                }
                let names: Vec<_> = list.iter().map(|n| (*n, "")).collect();
                if let Some(n) = seg(ui, &names, now as usize, Some(ui.available_width())) {
                    set(t, None, &|m| if way { m.way = n as u8 } else { m.form = n as u8 });
                }
            }
            for (i, name) in m.kind.knobs().into_iter().enumerate().filter(|k| !k.1.is_empty()) {
                if let Some(v) = Bar::new(name, 0.0..=100.0, "%").show(ui, m.knobs[i] * 100.0) {
                    set(t, Some(name), &|m| m.knobs[i] = (v / 100.0).clamp(0.0, 1.0));
                }
            }
            if m.kind == MadeKind::Band
                && let Some(v) = Bar::new("帯の本数", 1.0..=8.0, "本").show(ui, m.count as f64)
            {
                set(t, Some("count"), &|m| m.count = v.round().clamp(1.0, 20.0) as u32);
            }
            if m.kind == MadeKind::Fade
                && let Some(v) = Bar::new("点の間隔", 4.0..=(m.pitch * 2.0).max(60.0).round(), "px").show(ui, m.pitch)
            {
                set(t, Some("pitch"), &|m| m.pitch = v.clamp(2.0, 2000.0));
            }
        });
        if shuffle {
            set(t, None, &|m| m.seed = m.seed.wrapping_add(1));
        }
    }

    /// 線だけの図形を、点線にする。
    pub fn dash_props(&mut self, ui: &mut Ui, s: &Shape) {
        let list = [None, Some(Dash::DOTS), Some(Dash::SHORT), Some(Dash::LONG)];
        let now = match s.dash {
            None => 0,
            Some(d) if d.len <= 0.0 => 1,
            Some(d) if d.len < 4.0 => 2,
            _ => 3,
        };
        let t = &mut self.tabs[self.cur];
        let set = |t: &mut crate::state::Tab, key: Option<&str>, f: &dyn Fn(&mut Option<Dash>)| {
            t.edit_sel("点線", key, |l| {
                if let Content::Shape(s) = &mut l.content {
                    f(&mut s.dash)
                }
            })
        };
        if let Some(n) = seg(ui, &[("実線", ""), ("丸い点", ""), ("点線", ""), ("長い点線", "")], now, Some(ui.available_width())) {
            set(t, None, &|d| *d = list[n]);
        }
        let Some(d) = s.dash else { return };
        if d.len > 0.0
            && let Some(v) = Bar::new("線の長さ", 0.5..=12.0, "倍").step(0.1).show(ui, d.len)
        {
            set(t, Some("dash len"), &|d| d.iter_mut().for_each(|d| d.len = v.clamp(0.1, 100.0)));
        }
        if let Some(v) = Bar::new("すき間", 0.2..=12.0, "倍").step(0.1).show(ui, d.gap) {
            set(t, Some("dash gap"), &|d| d.iter_mut().for_each(|d| d.gap = v.clamp(0.1, 100.0)));
        }
        if d.len > 0.0 && check(ui, "端を丸くする", d.round) {
            set(t, None, &|d| d.iter_mut().for_each(|d| d.round = !d.round));
        }
    }
}

fn scatter_props(ui: &mut Ui, t: &mut crate::state::Tab, s: &Scatter, [w, h]: [f64; 2], set: &mut impl FnMut(&mut crate::state::Tab, &str, &mut dyn FnMut(&mut Craft))) {
    let mut put = |t: &mut crate::state::Tab, key: &str, f: &dyn Fn(&mut Scatter)| {
        set(t, key, &mut |c| {
            if let Make::Scatter(s) = &mut c.make {
                f(s)
            }
        })
    };
    // 同じ形が何度も入っている時は、1つにまとめて見せる
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    s.figures.iter().for_each(|f| *kinds.entry(f).or_default() += 1);
    let names: Vec<&str> = kinds.keys().copied().collect();
    ComboBox::from_id_salt("scatter figures")
        .width(ui.available_width())
        .selected_text(format!("形：{}", names.join("、")))
        .truncate()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            for (group, list) in stock::DECOS {
                note(ui, group);
                for n in *list {
                    let on = kinds.contains_key(n);
                    if ui.selectable_label(on, *n).clicked() && !(on && kinds.len() == 1) {
                        put(t, "", &|s| if on { s.figures.retain(|f| f != n) } else { s.figures.push(n.to_string()) });
                    }
                }
            }
        });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for w in Way::ALL {
            let on = s.ways.contains(&w);
            let b = ui.selectable_label(on, w.name());
            b.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, format!("見せ方 {}", w.name())));
            if b.clicked() && !(on && s.ways.iter().all(|x| *x == w)) {
                put(t, "", &|s| if on { s.ways.retain(|x| *x != w) } else { s.ways.push(w) });
            }
        }
    });
    type Set = fn(&mut Scatter, f64);
    let most = w.min(h);
    let bars: [(&str, f64, std::ops::RangeInclusive<f64>, &str, Set); 5] = [
        ("数", s.count as f64, 1.0..=200.0, "個", |s, v| s.count = v.round().clamp(1.0, 400.0) as u32),
        ("大きさ", s.size, 4.0..=(most * 0.6).max(s.size).max(20.0).round(), "px", |s, v| s.size = v.max(1.0)),
        ("大きさのばらつき", s.vary * 100.0, 0.0..=100.0, "%", |s, v| s.vary = v / 100.0),
        ("向きのばらつき", s.turn * 100.0, 0.0..=100.0, "%", |s, v| s.turn = v / 100.0),
        ("薄い物を混ぜる", s.depth * 100.0, 0.0..=100.0, "%", |s, v| s.depth = v / 100.0),
    ];
    for (name, v, r, unit, f) in bars {
        if let Some(v) = Bar::new(name, r, unit).show(ui, v) {
            put(t, name, &|s| f(s, v));
        }
    }
    ComboBox::from_id_salt("scatter flow").width(ui.available_width()).selected_text(format!("散らす所：{}", s.flow.name())).show_ui(ui, |ui| {
        for f in Flow::ALL {
            if ui.selectable_label(f == s.flow, f.name()).clicked() {
                put(t, "", &|s| s.flow = f);
            }
        }
    });
}
