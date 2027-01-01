//! 描く道具と、加工のためのパネル。

use eframe::egui::{Align2, Color32, CursorIcon, Pos2, RichText, Sense, Shape as Draw, Stroke as Pen, StrokeKind, Ui, pos2, vec2};
use gd_core::*;

use crate::{
    App,
    commands::Cmd,
    state::{BRUSH_MAX, Target, Tool},
    theme::{font, pal},
    widgets::*,
};

/// 1字ずつの欄を並べる数の上限。長い文章では、選んだ所だけに振ってもらう
const RUNS: usize = 12;

impl App {
    /// 道具を選んでいる間の、上のバー。
    pub fn tool_options(&mut self, ui: &mut Ui, run: &mut Option<Cmd>) {
        let sub = pal(ui).sub;
        match self.tool {
            Tool::Brush | Tool::Eraser => {
                if !self.on_dots() {
                    self.brush_choice(ui);
                }
                if self.tool == Tool::Brush {
                    ui.label(RichText::new("色").color(sub));
                    chip(ui, &Fill::Solid(self.color), false, "ブラシ");
                } else if self.erases_by_mask() && seg(ui, &[("消す", ""), ("戻す", "消した所を戻す")], self.back as usize, None).is_some() {
                    self.back = !self.back;
                }
                self.brush_bars(ui, 150.0);
                if ui.available_width() > 300.0 {
                    let one = self.tab().and_then(|t| t.one());
                    let on_paint = one.is_some_and(|l| l.paint().is_some());
                    let lined = one.is_some_and(|l| !l.effects.strokes.is_empty());
                    let s = match (self.tool, self.back) {
                        (Tool::Brush, _) if on_paint => "選んでいる「描いた絵」に描きます",
                        (Tool::Brush, _) => "描くと、選んだもののすぐ上に新しいレイヤーができます",
                        (_, true) => "薄く見えている所をなぞると、元に戻ります",
                        _ if on_paint => "ブラシで描いた線を消します",
                        _ if lined => "後から元に戻せます。縁取りは、残った形に付き直します",
                        _ => "隠すだけなので、後から元に戻せます",
                    };
                    hint(ui, &s);
                }
            }
            Tool::Region => {
                if let Some(n) = seg(ui, &[(":rect", "四角く囲む"), (":ellipse", "丸く囲む"), (":lasso", "自由に囲む")], self.set.region_shape, None) {
                    self.set.region_shape = n;
                }
                if let Some(v) = Bar::new("ふちのぼかし", 0.0..=60.0, "px").width(160.0).show(ui, self.set.region_soft) {
                    self.set.region_soft = v.max(0.0);
                }
                let t = &self.tabs[self.cur];
                let help = if t.region.is_some() {
                    "囲みの中をドラッグすると、囲みだけを動かせます。Escでやめます"
                } else {
                    "ドラッグで囲んでください。何も選んでいなければ、囲んだ所にあるものを選びます"
                };
                hint(ui, help);
            }
            Tool::Pen => {
                let t = &mut self.tabs[self.cur];
                let drawing = t.drawing().is_some();
                let shape = t.one().and_then(|l| if let Content::Shape(s) = &l.content { Some(s.line) } else { None }).filter(|_| drawing || !t.sel.is_empty());
                let fill = shape.map_or(self.set.line_fill, |l| l.is_none());
                if seg(ui, &[("線", "線を描く"), ("塗り", "中を塗った形を描く")], fill as usize, None).is_some() {
                    self.set.line_fill = !fill;
                    if shape.is_some() {
                        *run = Some(Cmd::Line);
                    }
                }
                if !fill && let Some(v) = Bar::new("線の太さ", 1.0..=60.0, "px").width(150.0).show(ui, shape.flatten().unwrap_or(self.set.line_width)) {
                    self.set.line_width = v.clamp(0.5, 1000.0);
                    self.set_line(v);
                }
                if shape.is_none() {
                    ui.label(RichText::new("色").color(sub));
                    chip(ui, &Fill::Solid(self.color), false, "次に描く線");
                }
                if drawing {
                    if button(ui, "描き終わる").clicked() {
                        self.tabs[self.cur].drawing = None;
                    }
                    hint(ui, "最初の点を押すと閉じます。Backspaceで1つ戻します");
                } else if self.enabled(Cmd::TurnNode) {
                    let curve = self.tabs[self.cur].node_is_curve();
                    for (c, name) in [(Cmd::TurnNode, if curve { "角にする" } else { "曲線にする" }), (Cmd::DropNode, "点を消す"), (Cmd::GoOn, "ここから続きを描く")]
                    {
                        if self.enabled(c) && button(ui, name).clicked() {
                            *run = Some(c);
                        }
                    }
                } else {
                    if self.enabled(Cmd::ToShape(false)) && button(ui, "点で直せる形にする").clicked() {
                        *run = Some(Cmd::ToShape(false));
                    }
                    let help = if self.enabled(Cmd::ToShape(false)) {
                        "変えると、点が出て形を直せます"
                    } else if shape.is_some() {
                        "点を押すと直せます。線の途中を押すと点を足します"
                    } else {
                        "クリックで角、ドラッグで曲線になります"
                    };
                    hint(ui, help);
                }
            }
            _ => {}
        }
    }

    /// 消しゴムが、画素を消さずに隠すだけの相手か。
    fn erases_by_mask(&self) -> bool {
        self.tab().and_then(|t| t.one()).is_some_and(|l| l.paint().is_none())
    }

    fn brush_bars(&mut self, ui: &mut Ui, width: f32) {
        if self.on_dots() {
            if let Some(v) = Bar::new("筆の大きさ", 1.0..=8.0, "ます").width(width).show(ui, self.set.dot_size as f64) {
                self.set.dot_size = v.round().clamp(1.0, 64.0) as u32;
            }
            return;
        }
        let b = self.brush();
        if let Some(v) = Bar::new("大きさ", 1.0..=if b.size > 100.0 { BRUSH_MAX } else { 120.0 }, "px").width(width).show(ui, b.size) {
            self.brush_mut().size = v.clamp(1.0, BRUSH_MAX);
        }
        if let Some(v) = Bar::new("濃さ", 1.0..=100.0, "%").width(width).show(ui, b.opacity) {
            self.brush_mut().opacity = v.clamp(1.0, 100.0);
        }
        // 絵を押していくブラシには、ぼかす縁がない
        if b.stamp.is_none_or(|s| s.nib == gd_core::brush::Nib::Round)
            && let Some(v) = Bar::new("ふちのぼかし", 0.0..=100.0, "%").width(width).show(ui, b.soft)
        {
            self.brush_mut().soft = v.clamp(0.0, 100.0);
        }
    }

    /// 右のパネルに出す、ブラシのくわしい設定。
    pub fn brush_props(&mut self, ui: &mut Ui) {
        if !matches!(self.tool, Tool::Brush | Tool::Eraser) {
            return;
        }
        let kind = if self.tool == Tool::Eraser { "消しゴム" } else { "ブラシ" };
        // 長い名前で、パネルの幅が広がらないようにする
        let title = self.picked().map_or(kind.to_owned(), |p| {
            let short: String = p.name.chars().take(18).collect();
            format!("{kind}：{short}{}", if short.len() < p.name.len() { "…" } else { "" })
        });
        section(ui, &title, None, |ui| {
            self.brush_bars(ui, 0.0);
            if self.on_dots() {
                return note(ui, "1ますずつ、はっきりした色を置きます。「塗り」で、囲んだ所をまとめて塗れます。");
            }
            let b = self.brush();
            if let Some(v) = Bar::new("手ブレを抑える", 0.0..=100.0, "%").show(ui, b.steady) {
                self.brush_mut().steady = v.clamp(0.0, 100.0);
            }
            if check(ui, "ペンの筆圧で太さを変える", b.by_size) {
                self.brush_mut().by_size = !b.by_size;
            }
            if check(ui, "ペンの筆圧で濃さを変える", b.by_flow) {
                self.brush_mut().by_flow = !b.by_flow;
            }
            self.nib_props(ui);
            note(ui, "[ と ] のキーか、Ctrl＋Alt＋ドラッグでも大きさを変えられます。");
        });
    }

    fn set_line(&mut self, v: f64) {
        let t = &mut self.tabs[self.cur];
        if t.sel.iter().any(|&i| t.doc.layer(i).is_some_and(|l| matches!(&l.content, Content::Shape(s) if s.line.is_some()))) {
            t.edit_sel("線の太さ", Some("line width"), |l| {
                if let Content::Shape(Shape { line: Some(w), .. }) = &mut l.content {
                    *w = v.clamp(0.5, 1000.0);
                }
            });
        }
    }
    /// 図形の「線だけ」の設定。
    pub fn line_props(&mut self, ui: &mut Ui, s: &Shape, run: &mut Option<Cmd>) {
        ui.horizontal(|ui| {
            if seg(ui, &[("中を塗る", ""), ("線だけ", "")], s.line.is_some() as usize, None).is_some() {
                *run = Some(Cmd::Line);
            }
            if self.tool != Tool::Pen && quiet(ui, "点を直す").clicked() {
                *run = Some(if s.kind == ShapeKind::Path { Cmd::Tool(Tool::Pen) } else { Cmd::ToShape(false) });
            }
        });
        if let Some(w) = s.line
            && let Some(v) = Bar::new("線の太さ", 1.0..=(w * 2.0).max(40.0).round(), "px").show(ui, w)
        {
            self.set_line(v);
        }
        if s.line.is_some() {
            self.dash_props(ui, s);
        }
    }

    /// 描いた絵や、消した部分についての節。
    pub fn paint_props(&mut self, ui: &mut Ui, l: &Layer, run: &mut Option<Cmd>) {
        if l.paint().is_some() && self.tool == Tool::Select {
            section(ui, "描いた絵", None, |ui| {
                if wide(ui, "続きを描く").clicked() {
                    *run = Some(Cmd::Tool(Tool::Brush));
                }
                if wide(ui, "消す").clicked() {
                    *run = Some(Cmd::Tool(Tool::Eraser));
                }
            });
        }
        if l.mask.is_some() {
            section(ui, "消した部分", None, |ui| {
                if wide(ui, "消した部分を元に戻す").clicked() {
                    *run = Some(Cmd::Restore);
                }
                if !(self.tool == Tool::Eraser && self.back) && wide(ui, "なぞって少しずつ戻す").clicked() {
                    *run = Some(Cmd::RestoreBit);
                }
                note(ui, "隠しているだけなので、元の絵や文字は残っています。");
            });
        }
    }

    // ---- ルビ

    pub fn ruby_props(&mut self, ui: &mut Ui, id: Id, x: &Text) {
        let runs = x.kanji();
        let open = self.ruby_open || !x.ruby.is_empty();
        let t = &self.tabs[self.cur];
        // 変換中は本文が動いているので、打ち終わるまで待つ
        let picked = t.typing.as_ref().filter(|e| e.id == id && e.preedit.is_none()).map(|e| e.range()).filter(|r| !r.is_empty() && !x.text[r.clone()].contains('\n'));
        if runs.is_empty() && !open && picked.is_none() {
            return;
        }
        let shut = section(ui, "ルビ（ふりがな）", (self.ruby_open && x.ruby.is_empty()).then_some("閉じる"), |ui| {
            if !open && picked.is_none() {
                if wide(ui, "＋ ルビを振る").clicked() {
                    self.ruby_open = true;
                }
                return;
            }
            // 付いている所と、まだ付いていない漢字を、前から順に並べる
            let mut list: Vec<(std::ops::Range<usize>, String)> = x.ruby.iter().map(|r| (r.start..r.end, r.text.clone())).collect();
            for r in runs {
                if list.iter().all(|(o, _)| o.end <= r.start || o.start >= r.end) {
                    list.push((r, String::new()));
                }
            }
            if let Some(p) = picked.filter(|p| list.iter().all(|(r, _)| r != p)) {
                list.retain(|(r, s)| !s.is_empty() || r.end <= p.start || r.start >= p.end);
                list.push((p, String::new()));
            }
            list.sort_by_key(|(r, _)| r.start);
            let more = list.len().saturating_sub(RUNS);
            let mut set = None;
            for (r, now) in list.into_iter().take(RUNS) {
                let base: String = x.text[r.clone()].to_owned();
                ui.horizontal(|ui| {
                    let (at, _) = ui.allocate_exact_size(vec2(84.0, 26.0), Sense::hover());
                    let g = ui.painter().layout_no_wrap(base.chars().take(6).collect(), font(14.0), pal(ui).ink);
                    ui.painter().galley(pos2(at.right() - g.size().x, at.center().y - g.size().y / 2.0), g, pal(ui).ink);
                    let w = ui.available_width() - 34.0;
                    if let Some(v) = text_field(ui, ("ruby", id, r.start, r.end), &now, w, "よみ") {
                        set = Some((r.clone(), v.trim().to_owned()));
                    }
                    if !now.is_empty() && sized_icon(ui, "close", false, Tip::new("このルビを外す"), 26.0, 14.0).clicked() {
                        set = Some((r.clone(), String::new()));
                    }
                });
            }
            if more > 0 {
                note(ui, &format!("ほかに{more}か所あります。文字を書き換えながら範囲を選ぶと、そこに振れます。"));
            } else {
                note(ui, "漢字ごとに読みを入れてください。別の区切りで振る時は、文字の書き換え中に範囲を選びます。");
            }
            if let Some((r, v)) = set {
                self.tabs[self.cur].edit_text_in_place(if v.is_empty() { "ルビを外す" } else { "ルビを振る" }, |t| {
                    if r.end <= t.text.len() && t.text.is_char_boundary(r.start) && t.text.is_char_boundary(r.end) {
                        t.set_ruby(r.start, r.end, &v)
                    }
                });
            }
        });
        if shut {
            self.ruby_open = false;
        }
    }

    // ---- 色合いとトーンカーブ

    pub fn tone_props(&mut self, ui: &mut Ui, l: &Layer, run: &mut Option<Cmd>) {
        let a = l.effects.adjust;
        let picture = matches!(l.content, Content::Image { .. } | Content::Paint { .. });
        let curved = !l.effects.curves.is_default();
        if !(picture || self.set.pro || a != Adjust::default() || curved) {
            return;
        }
        let t = &mut self.tabs[self.cur];
        let reset = section(ui, "色合い", (a != Adjust::default()).then_some("元に戻す"), |ui| {
            type Set = fn(&mut Adjust, f64);
            let bars: [(&str, f64, std::ops::RangeInclusive<f64>, &str, Set); 4] = [
                ("明るさ", a.brightness * 100.0, 40.0..=160.0, "%", |a, v| a.brightness = v / 100.0),
                ("コントラスト", a.contrast * 100.0, 40.0..=160.0, "%", |a, v| a.contrast = v / 100.0),
                ("あざやかさ", a.saturation * 100.0, 0.0..=200.0, "%", |a, v| a.saturation = v / 100.0),
                ("色相", a.hue, -180.0..=180.0, "°", |a, v| a.hue = v),
            ];
            for (name, v, range, unit, set) in bars {
                if let Some(v) = Bar::new(name, range, unit).show(ui, v) {
                    t.edit_sel("色合い", Some(name), |l| set(&mut l.effects.adjust, v));
                }
            }
        });
        if reset {
            *run = Some(Cmd::ResetAdjust);
        }
        if !(self.set.pro || curved) {
            return;
        }
        let reset = section(ui, "トーンカーブ", curved.then_some("元に戻す"), |ui| {
            if let Some((name, key, new)) = self.curve_box(ui, &l.effects.curves) {
                self.tabs[self.cur].edit_sel(&name, key, |l| l.effects.curves.clone_from(&new));
            }
        });
        if reset {
            *run = Some(Cmd::ResetCurves);
        }
    }

    /// 明るさの変え方を、線の形で決める箱。右が明るい所、上が明るくする向き。
    /// 変えたら、その操作の名前と、まとめるための印と、新しい形を返す。
    pub fn curve_box(&mut self, ui: &mut Ui, c: &Curves) -> Option<(String, Option<&'static str>, Curves)> {
        let mut out = None;
        if let Some(n) = seg(ui, &[("全体", "全体の明るさ"), ("赤", "赤のトーンカーブ"), ("緑", "緑のトーンカーブ"), ("青", "青のトーンカーブ")], self.curve, None)
        {
            self.curve = n;
        }
        ui.menu_button("見本から選ぶ", |ui| {
            for t in gd_core::stock::TONES {
                let new = t.curves();
                if ui.selectable_label(new == *c, t.name).clicked() {
                    out = Some((format!("トーンカーブ「{}」", t.name), None, new));
                    ui.close();
                }
            }
        });
        let p = pal(ui);
        let saved = [&c.all, &c.red, &c.green, &c.blue][self.curve];
        // 何も変えていない時は、両端だけの真っすぐな線から始める
        let mut pts: Vec<[f64; 2]> = if saved.is_empty() { vec![[0.0, 0.0], [1.0, 1.0]] } else { saved.clone() };
        let w = ui.available_width();
        let (area, res) = ui.allocate_exact_size(vec2(w, 168.0), Sense::click_and_drag());
        res.widget_info(|| eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Canvas, true, "トーンカーブ"));
        let r = area.shrink(7.0);
        let to = |v: [f64; 2]| pos2(r.left() + r.width() * v[0] as f32, r.bottom() - r.height() * v[1] as f32);
        let from = |q: Pos2| [((q.x - r.left()) / r.width()).clamp(0.0, 1.0) as f64, ((r.bottom() - q.y) / r.height()).clamp(0.0, 1.0) as f64];
        let near = |pts: &[[f64; 2]], q: Pos2| pts.iter().enumerate().map(|(i, v)| (i, to(*v).distance(q))).filter(|v| v.1 < 12.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|v| v.0);

        let key = res.id.with("point");
        let mut change = false;
        if ui.input(|i| i.pointer.any_pressed())
            && res.is_pointer_button_down_on()
            && let Some(q) = res.interact_pointer_pos()
        {
            let i = near(&pts, q).unwrap_or_else(|| {
                let v = from(q);
                let i = pts.iter().take_while(|p| p[0] < v[0]).count();
                pts.insert(i, v);
                change = true;
                i
            });
            ui.data_mut(|d| d.insert_temp(key, i));
        } else if res.dragged()
            && let Some(q) = res.interact_pointer_pos()
            && let Some(i) = ui.data(|d| d.get_temp::<usize>(key)).filter(|&i| i < pts.len())
        {
            let mut v = from(q);
            // 隣の点を追い越さないようにする
            let (lo, hi) = (if i > 0 { pts[i - 1][0] + 0.01 } else { 0.0 }, if i + 1 < pts.len() { pts[i + 1][0] - 0.01 } else { 1.0 });
            v[0] = v[0].clamp(lo.min(hi), hi.max(lo));
            change = v != pts[i];
            pts[i] = v;
        }
        // 右クリックかダブルクリックで、点を外す。両端は残す
        let gone = if res.secondary_clicked() || twice(&res) { res.interact_pointer_pos().and_then(|q| near(&pts, q)) } else { None };
        if let Some(i) = gone.filter(|&i| i > 0 && i + 1 < pts.len()) {
            pts.remove(i);
            change = true;
        }

        let q = ui.painter();
        q.rect(area, 4.0, p.field, Pen::new(1.0, if res.hovered() { p.acc } else { p.line }), StrokeKind::Inside);
        for i in 1..4 {
            let k = i as f32 / 4.0;
            q.vline(r.left() + r.width() * k, r.y_range(), Pen::new(1.0, p.soft));
            q.hline(r.x_range(), r.top() + r.height() * k, Pen::new(1.0, p.soft));
        }
        q.line_segment([r.left_bottom(), r.right_top()], Pen::new(1.0, p.line));
        let line = [p.ink, Color32::from_rgb(226, 80, 80), Color32::from_rgb(60, 170, 90), Color32::from_rgb(80, 120, 230)][self.curve];
        let steps = curve_steps(&pts, 65);
        q.add(Draw::line(steps.iter().enumerate().map(|(i, y)| to([i as f64 / 64.0, *y as f64])).collect(), Pen::new(2.0, line)));
        for v in &pts {
            q.circle(to(*v), 5.0, p.panel, Pen::new(2.0, line));
        }
        q.text(area.left_bottom() + vec2(7.0, -4.0), Align2::LEFT_BOTTOM, "暗い所", font(11.0), p.sub);
        q.text(area.right_bottom() + vec2(-7.0, -4.0), Align2::RIGHT_BOTTOM, "明るい所", font(11.0), p.sub);
        if let Some(q) = ui.input(|i| i.pointer.hover_pos()).filter(|_| res.hovered()) {
            ui.ctx().set_cursor_icon(if near(&pts, q).is_some() { CursorIcon::Grab } else { CursorIcon::Crosshair });
        }
        note(ui, "線を上へ引くと明るく、下へ引くと暗くなります。点はダブルクリックで外せます。");
        if change {
            let pts = if pts == [[0.0, 0.0], [1.0, 1.0]] { vec![] } else { pts };
            let mut c = c.clone();
            *[&mut c.all, &mut c.red, &mut c.green, &mut c.blue][self.curve] = pts;
            out = Some(("トーンカーブ".into(), Some("curve"), c));
        }
        out
    }

    /// 塗りの上に重なる、内側の影と立体的な縁。
    pub fn inside_props(&mut self, ui: &mut Ui, l: &Layer, run: &mut Option<Cmd>) {
        let pro = self.set.pro;
        let t = &mut self.tabs[self.cur];
        if check(ui, "内側の影", l.effects.inner.is_some()) {
            *run = Some(Cmd::Inner);
        }
        let on = t.target;
        if let Some(s) = l.effects.inner {
            let mut set = |key: &str, f: &dyn Fn(&mut Shadow)| t.edit_sel("内側の影", Some(key), |l| l.effects.inner.iter_mut().for_each(f));
            let mut pick = false;
            ui.horizontal(|ui| {
                pick = chip(ui, &Fill::Solid(s.color), on == Target::Inner, "内側の影").clicked();
                if let Some(v) = Bar::new("内側の影の濃さ", 0.0..=100.0, "%").show(ui, s.opacity * 100.0) {
                    set("inner opacity", &|s| s.opacity = (v / 100.0).clamp(0.0, 1.0));
                }
            });
            let r = (s.dx.abs().max(s.dy.abs()) * 1.5).max(30.0).round();
            if pro && let Some(v) = Bar::new("内側の影の横", -r..=r, "px").show(ui, s.dx) {
                set("inner x", &|s| s.dx = v);
            }
            if let Some(v) = Bar::new("内側の影の縦", -r..=r, "px").show(ui, s.dy) {
                set("inner y", &|s| s.dy = v);
            }
            if let Some(v) = Bar::new("内側の影のぼかし", 0.0..=(s.blur * 2.0).max(40.0).round(), "px").show(ui, s.blur) {
                set("inner blur", &|s| s.blur = v.max(0.0));
            }
            if pick {
                t.target = Target::Inner;
            }
        }
        if check(ui, "リムライト", l.effects.rim.is_some()) {
            *run = Some(Cmd::Rim);
        }
        if let Some(r) = l.effects.rim {
            let mut set = |key: &str, f: &dyn Fn(&mut Rim)| t.edit_sel("リムライト", Some(key), |l| l.effects.rim.iter_mut().for_each(f));
            let mut pick = false;
            ui.horizontal(|ui| {
                pick = chip(ui, &Fill::Solid(r.color), on == Target::Rim, "リムライト").clicked();
                if let Some(v) = Bar::new("リムライトの強さ", 0.0..=100.0, "%").show(ui, r.opacity * 100.0) {
                    set("rim opacity", &|r| r.opacity = (v / 100.0).clamp(0.0, 1.0));
                }
            });
            if let Some(v) = Bar::new("光が来る向き", -180.0..=180.0, "°").show(ui, r.angle) {
                set("rim angle", &|r| r.angle = v);
            }
            if let Some(v) = Bar::new("光の幅", 1.0..=(r.width * 2.0).max(40.0).round(), "px").show(ui, r.width) {
                set("rim width", &|r| r.width = v.clamp(0.5, 500.0));
            }
            if let Some(v) = Bar::new("光のぼかし", 0.0..=(r.blur * 2.0).max(30.0).round(), "px").show(ui, r.blur) {
                set("rim blur", &|r| r.blur = v.clamp(0.0, 500.0));
            }
            if pick {
                t.target = Target::Rim;
            }
        }
        if check(ui, "立体的な縁", l.effects.bevel.is_some()) {
            *run = Some(Cmd::Bevel);
        }
        if let Some(b) = l.effects.bevel {
            let mut set = |key: &str, f: &dyn Fn(&mut Bevel)| t.edit_sel("立体的な縁", Some(key), |l| l.effects.bevel.iter_mut().for_each(f));
            if let Some(v) = Bar::new("縁の幅", 1.0..=(b.size * 2.0).max(40.0).round(), "px").show(ui, b.size) {
                set("bevel size", &|b| b.size = v.clamp(0.5, 500.0));
            }
            if let Some(v) = Bar::new("明暗の強さ", 0.0..=100.0, "%").show(ui, b.power * 100.0) {
                set("bevel power", &|b| b.power = (v / 100.0).clamp(0.0, 1.0));
            }
            if let Some(v) = Bar::new("なめらかさ", 0.0..=100.0, "%").show(ui, b.soft * 100.0) {
                set("bevel soft", &|b| b.soft = (v / 100.0).clamp(0.0, 1.0));
            }
            if let Some(v) = Bar::new("光の向き", -180.0..=180.0, "°").show(ui, b.angle) {
                set("bevel angle", &|b| b.angle = v);
            }
            ui.horizontal(|ui| {
                for (target, c, name) in [(Target::Light, b.light, "縁の明るい所"), (Target::Shade, b.shade, "縁の暗い所")] {
                    if chip(ui, &Fill::Solid(c), t.target == target, name).clicked() {
                        t.target = target;
                    }
                }
                ui.label(RichText::new("明るい所と暗い所の色").small().color(pal(ui).sub));
            });
        }
    }

    pub fn blur_props(&mut self, ui: &mut Ui, l: &Layer, run: &mut Option<Cmd>) {
        let b = l.effects.blur;
        if check(ui, "ぼかす", b > 0.0) {
            *run = Some(Cmd::Blur);
        }
        if b > 0.0
            && let Some(v) = Bar::new("ぼかしの強さ", 0.5..=(b * 2.0).max(60.0).round(), "px").step(0.5).show(ui, b)
        {
            self.tabs[self.cur].edit_sel("ぼかし", Some("blur"), |l| l.effects.blur = v.clamp(0.1, 500.0));
        }
        let t = &mut self.tabs[self.cur];
        if matches!(l.content, Content::Shape(_)) {
            if check(ui, "すりガラスにする", l.effects.glass.is_some()) {
                t.edit_sel("すりガラス", None, |l| {
                    l.effects.glass = if l.effects.glass.is_some() { None } else { Some(16.0) };
                    // 塗りが濃いままだと、後ろが見えない
                    l.fill = if l.effects.glass.is_some() { l.fill.min(0.45) } else { 1.0 };
                });
            }
            if let Some(g) = l.effects.glass {
                if let Some(v) = Bar::new("後ろのぼけ", 1.0..=(g * 2.0).max(40.0).round(), "px").show(ui, g) {
                    t.edit_sel("すりガラス", Some("glass"), |l| l.effects.glass = Some(v.clamp(0.5, 300.0)));
                }
                if let Some(v) = Bar::new("塗りの濃さ", 0.0..=100.0, "%").show(ui, l.fill * 100.0) {
                    t.edit_sel("塗りの濃さ", Some("glass fill"), |l| l.fill = (v / 100.0).clamp(0.0, 1.0));
                }
                note(ui, "下にある絵が、ぼけて見えます。画像だけで書き出すと、後ろのぼけは入りません。Webゲームでは「CSSを付ける」で、ページの上でもぼけます。");
            }
        }
        if matches!(l.content, Content::Image { .. } | Content::Paint { .. }) && check(ui, "ドット絵（角をぼかさない）", l.crisp) {
            t.edit_sel("ドット絵", None, |l| l.crisp = !l.crisp);
        }
    }
}
