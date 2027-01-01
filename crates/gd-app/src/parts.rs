//! 部品。ボタンの状態、9スライス、素材の印と、中を編集している時の表示。

use eframe::egui::{self, Align2, Color32, ColorImage, Id as WId, Mesh, Order, Pos2, Rect as SRect, RichText, Sense, Shape as Draw, Stroke as Pen, TextureOptions, Ui, pos2, vec2};
use gd_core::{
    kurbo::{Point, Rect, Vec2},
    *,
};
use gd_render::Raster;

use crate::{
    App,
    commands::Cmd,
    theme::{bold, checker, pal},
    widgets::*,
};

/// 9スライスの線の色
const GREEN: Color32 = Color32::from_rgb(57, 224, 140);
/// 連動する写しを示す点線の色
pub const LINK: Color32 = Color32::from_rgb(196, 112, 255);
/// 線を引ける、枠の外の印までの距離
const GRIP: f32 = 13.0;

impl App {
    pub fn run_part(&mut self, c: Cmd) {
        let t = &mut self.tabs[self.cur];
        let sel = t.doc.top_level(&t.sel);
        let mut message: Option<String> = None;
        match c {
            Cmd::EnterPart => sel.into_iter().take(1).for_each(|i| t.enter(i)),
            Cmd::LeavePart => t.leave(),
            Cmd::MakePart => {
                let mut id = None;
                t.edit("部品にする", None, |d| id = d.make_part(&sel));
                t.select(id.into_iter().collect());
                message = Some("部品にしました。1つの物として扱えます。中はダブルクリックで直せます".into());
            }
            Cmd::MakeButton => return self.make_button(),
            Cmd::DropStates => {
                t.edit("ボタンの状態をなくす", None, |d| {
                    if let Some(p) = d.layer_mut(sel[0]).and_then(Layer::part_mut) {
                        (p.states, p.state) = (None, State::Normal);
                    }
                });
            }
            Cmd::SetState(s) => {
                // 見え方を切り替えるだけなので、元に戻す対象にはしない
                if let Some(p) = t.doc.layer_mut(sel[0]).and_then(Layer::part_mut) {
                    p.state = s;
                }
                if s != State::Normal {
                    self.practiced(3);
                }
            }
            Cmd::Slice => {
                let id = sel[0];
                if t.doc.layer(id).and_then(Layer::part).is_some_and(|p| p.slice.is_some()) {
                    t.edit("伸ばせるようにするのをやめる", None, |d| d.layer_mut(id).and_then(Layer::part_mut).into_iter().for_each(|p| p.slice = None));
                    return;
                }
                let Some(outer) = t.bounds(id) else { return };
                let mut part = id;
                let mut text = false;
                t.edit("伸ばせるようにする", None, |d| {
                    part = d.make_part(&[id]).unwrap_or(id);
                    let Some(l) = d.layer_mut(part) else { return };
                    let s = suggest_slice(l, outer);
                    l.visit(&mut |l| text |= matches!(l.content, Content::Text(_)));
                    if let Some(p) = l.part_mut() {
                        p.slice = Some(s);
                        // 文字ごと伸びると、字の形がゆがむ
                        p.no_text = text;
                    }
                });
                t.select(vec![part]);
                message = Some(
                    if text {
                        "辺を引くと、角の形を保って伸びます。文字は画像に入れず、ゲーム側で重ねる設定にしました"
                    } else {
                        "辺を引くと、角の形を保って伸びます。緑の線で、伸ばさない角の範囲を決めます"
                    }
                    .into(),
                );
            }
            Cmd::MarkExport => {
                let on = sel.iter().any(|&i| t.doc.layer(i).is_some_and(|l| l.export.is_none()));
                let mut names = vec![];
                t.edit(if on { "素材にする" } else { "素材から外す" }, None, |d| {
                    for &i in &sel {
                        let Some(l) = d.layer(i) else { continue };
                        match (on, l.export.is_some()) {
                            (true, false) => {
                                let name = d.suggest_export_name(&l.clone());
                                names.extend(d.set_export_name(i, &name));
                            }
                            (false, _) => drop(d.set_export_name(i, "")),
                            _ => {}
                        }
                    }
                });
                message = Some(match (&names[..], on) {
                    ([n], _) => format!("素材「{n}」にしました。「書き出し」でまとめて画像にできます"),
                    (_, true) => format!("{}個を素材にしました。「書き出し」でまとめて画像にできます", names.len()),
                    _ => "素材から外しました".into(),
                });
            }
            _ => {}
        }
        if let Some(m) = message {
            self.say(m);
        }
    }

    pub fn run_link(&mut self, c: Cmd) {
        let t = &mut self.tabs[self.cur];
        // 選んだ順。揃える時は、最初に選んだ物が手本になる
        let sel = t.sel.clone();
        let Some(&id) = sel.first() else { return };
        match c {
            Cmd::LinkCopy | Cmd::LinkCopyTo(_) => {
                let (Some(p), Some(b)) = (t.doc.place(id), t.bounds(id)) else { return };
                let to = if let Cmd::LinkCopyTo(s) = c { s } else { p.screen };
                let Some(s) = t.doc.screen(p.screen).map(Screen::rect) else { return };
                // 同じ画面では、下に空きがあれば下に、なければ少しずらして置く
                let d = if to != p.screen {
                    Vec2::ZERO
                } else if b.y1 + b.height() + 16.0 <= s.y1 {
                    Vec2::new(0.0, (b.height() + 16.0).round())
                } else {
                    Vec2::new(20.0, 20.0)
                };
                let mut new = None;
                t.edit("連動する写しを置く", None, |doc| {
                    doc.share(id);
                    let Some(l) = doc.layer(id).cloned() else { return };
                    let mut n = doc.duplicate(&l);
                    n.translate(d);
                    new = Some(n.id);
                    let at = if to == p.screen { Place { index: p.index + 1, ..p } } else { Place { screen: to, parent: None, index: usize::MAX } };
                    doc.insert(at, n);
                });
                t.select(new.into_iter().collect());
                if to != p.screen {
                    t.view.fit = Some(None);
                }
                self.say_with("連動する写しを置きました。どれか1つの中を直すと、ほかも同じように変わります".into(), "中を編集", Cmd::EnterPart);
            }
            Cmd::LinkSame => {
                let Some(from) = t.bounds(id).map(|b| b - t.origin(id)) else { return };
                let others: Vec<(Id, Rect)> = sel[1..].iter().filter_map(|&i| Some((i, t.bounds(i)? - t.origin(i)))).collect();
                let name = t.doc.layer(id).map(|l| t.doc.layer_name(l)).unwrap_or_default();
                let before = t.doc.clone();
                let mut n = 0;
                for (i, b) in others {
                    if !t.doc.link_to(i, id, (b.center() - from.center()).round()) {
                        continue;
                    }
                    n += 1;
                    // 伸ばせる部品なら、それぞれの大きさを保つ
                    if t.doc.layer(i).and_then(Layer::part).is_some_and(|p| p.slice.is_some()) {
                        t.stretch(i, b);
                    }
                }
                if n == 0 {
                    return self.say("連動させられません。部品の中に入っている部品とは、連動できません".into());
                }
                t.sync(&before);
                t.history.record(&before, "見た目を揃えて連動", None);
                t.tidy();
                self.say_with(format!("「{name}」の見た目に、ほかの{n}個を合わせました。これからは、1つ直すと全部変わります"), "元に戻す", Cmd::Undo);
            }
            _ => {
                t.edit("連動をやめる", None, |d| sel.iter().for_each(|&i| d.unshare(i)));
                self.say("連動をやめました。この部品だけを直せます".into());
            }
        }
    }

    /// 連動の節。
    fn link_props(&mut self, ui: &mut Ui, l: &Layer, run: &mut Option<Cmd>) {
        let id = l.id;
        let t = &self.tabs[self.cur];
        let others = t.linked(id);
        let here = t.doc.place(id).map(|p| p.screen);
        let screens: Vec<(Id, String)> = t.doc.screens.iter().filter(|s| Some(s.id) != here).map(|s| (s.id, s.name.clone())).collect();
        let list: Vec<(Id, String)> = others
            .iter()
            .filter_map(|&i| {
                let s = t.doc.screen(t.doc.place(i)?.screen)?;
                Some((i, format!("{}：{}", s.name, t.doc.layer_name(t.doc.layer(i)?))))
            })
            .collect();
        let stop = section(ui, "連動", (!others.is_empty()).then_some("やめる"), |ui| {
            if others.is_empty() {
                note(ui, "写しを置くと、1つ直すだけで全部の見た目が変わります。場所・大きさ・文字は、それぞれで変えられます。");
            } else {
                ui.label(format!("ほかの{}か所も一緒に変わります", others.len()));
                egui::ScrollArea::vertical().id_salt("linked").max_height(112.0).show(ui, |ui| {
                    for (i, name) in list {
                        if quiet(ui, &name).on_hover_text("ここへ移る").clicked() {
                            let t = &mut self.tabs[self.cur];
                            t.select(vec![i]);
                            if Some(t.screen) != here {
                                t.view.fit = Some(Some(t.screen));
                            }
                        }
                    }
                });
                if let Some(k) = l.link()
                    && check(ui, "文字の内容も同じにする", k.words)
                {
                    let on = !k.words;
                    self.tabs[self.cur].edit("文字も連動させるか", None, |d| {
                        d.layer_mut(id).and_then(Layer::part_mut).and_then(|p| p.link.as_mut()).into_iter().for_each(|l| l.words = on);
                    });
                }
            }
            if wide(ui, "連動する写しを置く").clicked() {
                *run = Some(Cmd::LinkCopy);
            }
            if !screens.is_empty() {
                ui.menu_button("ほかの画面の、同じ場所に置く", |ui| {
                    for (s, name) in screens {
                        if ui.button(name).clicked() {
                            *run = Some(Cmd::LinkCopyTo(s));
                            ui.close();
                        }
                    }
                });
            }
        });
        if stop {
            *run = Some(Cmd::Unlink);
        }
    }

    /// 選んだ物をボタンにする。図形1つなら、真ん中に文字も入れる。
    fn make_button(&mut self) {
        let (font, weight) = self.new_font();
        let t = &mut self.tabs[self.cur];
        let sel = t.doc.top_level(&t.sel);
        let (Some(b), Some(one)) = (t.bounds_of(&sel), t.doc.layer(sel[0]).cloned()) else { return };
        let origin = t.doc.place(sel[0]).and_then(|p| t.doc.screen(p.screen)).map(Screen::origin).unwrap_or_default();
        let mut label = None;
        if let (1, Content::Shape(s)) = (sel.len(), &one.content) {
            let bright = |c: Color| c.0[0] as u32 * 3 + c.0[1] as u32 * 6 + c.0[2] as u32 > 1700;
            let ink = if s.fill.first().is_some_and(bright) { Color::hex(0x1b2057) } else { Color::WHITE };
            let size = (b.height() * 0.42).min(b.width() * 0.26).clamp(8.0, 400.0).round();
            let text = Text {
                text: "ボタン".into(),
                font,
                weight,
                size,
                fill: Fill::Solid(ink),
                align: Align::Center,
                vertical: false,
                line_height: 1.25,
                spacing: 0.0,
                ..Default::default()
            };
            let mut l = Layer::new(0, Content::Text(text));
            if let Some(own) = t.renderer.local_box(&t.doc, &l) {
                l.xf.pin(own.center(), b.center() - origin);
                (l.xf.x, l.xf.y) = (l.xf.x.round(), l.xf.y.round());
            }
            label = Some(l);
        }
        let (mut id, mut words) = (None, None);
        t.edit("ボタンにする", None, |d| {
            let mut ids = sel.clone();
            if let (Some(mut l), Some(at)) = (label.clone(), d.place(sel[0])) {
                l.id = d.new_id();
                ids.push(l.id);
                words = Some(l.id);
                d.insert(Place { index: at.index + 1, ..at }, l);
            }
            id = d.make_part(&ids);
            let Some(l) = id.and_then(|i| d.layer_mut(i)) else { return };
            if let Some(p) = l.part_mut() {
                let mut s = States::default();
                // 押した時に沈む深さは、ボタンの大きさに合わせる
                s.press.dy = (b.height() * 0.06).round().clamp(1.0, 40.0);
                p.states = Some(s);
            }
            if l.export.is_none()
                && let Some(i) = id
            {
                let name = d.layer(i).cloned().map(|l| d.suggest_export_name(&l)).unwrap_or_default();
                d.set_export_name(i, &name);
            }
        });
        t.select(id.into_iter().collect());
        if let (Some(part), Some(w)) = (id, words) {
            // 続けて、ボタンの文字を打てるようにする
            t.enter(part);
            t.select(vec![w]);
            self.start_typing();
            self.tabs[self.cur].typing.iter_mut().for_each(|e| e.leave = true);
        }
        self.say(
            if label.is_some() {
                "ボタンにしました。このまま文字を打てます（終わりはEsc）。見た目は右の「状態」で変えられます"
            } else {
                "ボタンの4つの状態を作りました。右の「状態」で、それぞれの見た目を変えられます"
            }
            .into(),
        );
    }

    // ---- キャンバス

    /// 部品の中を編集している間、周りを薄くする。
    pub fn dim_outside(&mut self, ui: &Ui, q: &egui::Painter) {
        let t = &mut self.tabs[self.cur];
        let Some(id) = t.inside else { return };
        let Some((screen, o)) = t.doc.place(id).and_then(|p| t.doc.screen(p.screen)).map(|s| (s.id, s.origin())) else { return };
        let seen = t.scene(screen).and_then(|s| s.only(id)?.bounds()).map(|b| Rect::new(b[0] as f64, b[1] as f64, b[2] as f64, b[3] as f64) + o);
        let Some(hole) = [seen, t.bounds(id)].into_iter().flatten().reduce(|a, b| a.union(b)) else { return };
        let v = t.view;
        let m = 6.0 * v.ppp / v.zoom;
        let hole = hole.inflate(m, m);
        let view = SRect::from_min_size(v.origin, v.size);
        let all = Rect::from_points(v.to_doc(view.left_top()), v.to_doc(view.right_bottom()))
            .union(Rect::from_points(v.to_doc(view.right_top()), v.to_doc(view.left_bottom())))
            .union(hole)
            .inflate(m, m);
        let at = |r: &Rect| [Point::new(r.x0, r.y0), Point::new(r.x1, r.y0), Point::new(r.x1, r.y1), Point::new(r.x0, r.y1)].map(|p| v.to_screen(p));
        // 穴のあいた四角を、すき間なく塗る
        let color = pal(ui).canvas.gamma_multiply(0.7);
        let mut mesh = Mesh::default();
        at(&all).into_iter().chain(at(&hole)).for_each(|p| mesh.colored_vertex(p, color));
        for i in 0..4 {
            let n = (i + 1) % 4;
            mesh.add_triangle(i, n, n + 4);
            mesh.add_triangle(i, n + 4, i + 4);
        }
        q.add(mesh);
    }

    /// 9スライスの線。それぞれの両端と、枠の外にあるつまみの場所。
    fn slice_lines(&mut self) -> Option<(Id, [([Pos2; 2], Pos2); 4])> {
        let t = &mut self.tabs[self.cur];
        if t.typing.is_some() {
            return None;
        }
        let l = t.one()?;
        let (id, s) = (l.id, l.part()?.slice?);
        if t.is_locked(id) || t.is_hidden(id) {
            return None;
        }
        let b = t.bounds(id)?;
        let v = t.view;
        // 小さく見えている時は、引けないので出さない
        if b.width().min(b.height()) * v.zoom / v.ppp < 24.0 {
            return None;
        }
        let line = |a: Point, b: Point| {
            let (a, b) = (v.to_screen(a), v.to_screen(b));
            ([a, b], a + (a - b).normalized() * GRIP)
        };
        let (x, y) = ([b.x0 + s.left, b.x1 - s.right], [b.y0 + s.top, b.y1 - s.bottom]);
        Some((
            id,
            [
                line(Point::new(x[0], b.y0), Point::new(x[0], b.y1)),
                line(Point::new(b.x0, y[0]), Point::new(b.x1, y[0])),
                line(Point::new(x[1], b.y0), Point::new(x[1], b.y1)),
                line(Point::new(b.x0, y[1]), Point::new(b.x1, y[1])),
            ],
        ))
    }
    /// 押した所にある線。部品を動かしにくくならないよう、線の上は狭く、外のつまみは広く取る。
    pub fn slice_at(&mut self, pos: Pos2) -> Option<(Id, usize)> {
        let (id, lines) = self.slice_lines()?;
        let grip = (0..4).map(|i| (lines[i].1.distance(pos), i)).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|g| g.0 < 9.0).map(|g| g.1);
        let near = |[a, b]: [Pos2; 2]| {
            let (d, len) = ((b - a).normalized(), a.distance(b));
            let along = (pos - a).dot(d);
            (0.0..=len).contains(&along) && (pos - a - d * along).length() < 3.0
        };
        Some((id, grip.or_else(|| (0..4).find(|&i| near(lines[i].0)))?))
    }
    pub fn slice_overlay(&mut self, q: &egui::Painter) {
        let Some((_, lines)) = self.slice_lines() else { return };
        for ([a, b], grip) in lines {
            q.line_segment([a, b], Pen::new(3.0, Color32::from_black_alpha(90)));
            q.extend(Draw::dashed_line(&[a, b], Pen::new(1.5, GREEN), 6.0, 4.0));
            let d = (b - a).normalized();
            let n = d.rot90() * 5.5;
            q.add(Draw::convex_polygon(vec![grip + d * 6.0, grip - d * 5.0 + n, grip - d * 5.0 - n], GREEN, Pen::new(1.0, Color32::from_black_alpha(160))));
        }
    }

    /// 今どの部品の中にいるかと、出るボタン。
    pub fn trail(&mut self, ui: &Ui, area: SRect) {
        let t = &self.tabs[self.cur];
        let Some(inside) = t.inside else { return };
        let mut path: Vec<Id> = t.doc.ancestors(inside).into_iter().filter(|&i| t.doc.is_part(i)).collect();
        path.push(inside);
        let screen = t.doc.place(inside).and_then(|p| t.doc.screen(p.screen)).map(|s| s.name.clone()).unwrap_or_default();
        let names: Vec<(Id, String)> = path.iter().filter_map(|&i| Some((i, t.doc.layer_name(t.doc.layer(i)?)))).collect();
        let others = path.iter().rev().map(|&i| t.linked(i).len()).find(|n| *n > 0).unwrap_or(0);
        let (mut go, mut out) = (None, false);
        egui::Area::new(WId::unique("trail")).order(Order::Middle).pivot(Align2::CENTER_TOP).fixed_pos(area.center_top() + vec2(0.0, 9.0)).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin { left: 10, right: 5, top: 3, bottom: 3 }).corner_radius(8).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let sub = pal(ui).sub;
                    if quiet(ui, &screen).clicked() {
                        out = true;
                    }
                    for (i, name) in &names {
                        ui.label(RichText::new("›").color(sub));
                        if *i == inside {
                            ui.label(RichText::new(name).font(bold(13.0)));
                        } else if quiet(ui, name).clicked() {
                            go = Some(*i);
                        }
                    }
                    ui.label("の中を編集中");
                    if others > 0 {
                        ui.label(RichText::new(format!("（ほかの{others}か所も変わります）")).color(LINK));
                    }
                    if primary(ui, "終わる（Esc）").clicked() {
                        self.finish_typing();
                        self.tabs[self.cur].leave();
                    }
                });
            });
        });
        if go.is_some() || out {
            self.finish_typing();
            let t = &mut self.tabs[self.cur];
            match go {
                Some(i) => t.enter(i),
                // 一番外まで出て、外側の部品を選ぶ
                None => t.select(vec![path[0]]),
            }
        }
    }

    // ---- プロパティ

    pub fn part_props(&mut self, ui: &mut Ui, l: &Layer, run: &mut Option<Cmd>) {
        let Some(p) = l.part().cloned() else { return };
        let id = l.id;
        let pro = self.set.pro;
        let slot = l.slot().is_some();
        if slot {
            self.slot_props(ui, id, run);
            if p.states.is_none() {
                return self.link_props(ui, l, run);
            }
        } else {
            section(ui, "部品", None, |ui| {
                if wide(ui, "中を編集").clicked() {
                    *run = Some(Cmd::EnterPart);
                }
            });
        }
        self.link_props(ui, l, run);
        let drop = section(ui, "状態", p.states.is_some().then_some("なくす"), |ui| {
            if p.states.is_none() {
                if wide(ui, "ボタンの4つの状態を作る").clicked() {
                    *run = Some(Cmd::MakeButton);
                }
                note(ui, "ゲームで、マウスを重ねた時・押した時・使えない時に差し替える絵を作れます。");
                return;
            }
            let now = State::ALL.iter().position(|s| *s == p.state).unwrap_or(0);
            if let Some(n) = seg(ui, &State::ALL.map(|s| (s.name(), "")), now, Some(ui.available_width())) {
                *run = Some(Cmd::SetState(State::ALL[n]));
            }
            let Some(k) = p.look(p.state).copied() else {
                return note(ui, "ほかの状態を押すと、その時だけの見た目を決められます。");
            };
            let a = k.adjust;
            let t = &mut self.tabs[self.cur];
            type Set = fn(&mut Look, f64);
            let mut bars: Vec<(&str, f64, std::ops::RangeInclusive<f64>, &str, Set)> = vec![
                ("明るさ", a.brightness * 100.0, 30.0..=170.0, "%", |k, v| k.adjust.brightness = v / 100.0),
                ("あざやかさ", a.saturation * 100.0, 0.0..=200.0, "%", |k, v| k.adjust.saturation = v / 100.0),
                ("下へずらす", k.dy, -20.0..=20.0, "px", |k, v| k.dy = v.round()),
                ("不透明度", k.opacity * 100.0, 0.0..=100.0, "%", |k, v| k.opacity = (v / 100.0).clamp(0.0, 1.0)),
            ];
            if pro {
                bars.push(("コントラスト", a.contrast * 100.0, 40.0..=160.0, "%", |k, v| k.adjust.contrast = v / 100.0));
                bars.push(("色相", a.hue, -180.0..=180.0, "°", |k, v| k.adjust.hue = v));
                bars.push(("右へずらす", k.dx, -20.0..=20.0, "px", |k, v| k.dx = v.round()));
            }
            for (name, v, range, unit, set) in bars {
                if let Some(v) = Bar::new(name, range, unit).show(ui, v) {
                    let key = format!("state {id} {name}");
                    t.edit("状態の見た目", Some(&key), |d| d.layer_mut(id).and_then(Layer::part_mut).and_then(|p| p.look_mut(p.state)).into_iter().for_each(|k| set(k, v)));
                }
            }
        });
        if drop {
            *run = Some(Cmd::DropStates);
        }
        if slot {
            return;
        }
        let mut text = false;
        l.visit(&mut |l| text |= matches!(l.content, Content::Text(_)));
        if text {
            section(ui, "ボタンの文字", None, |ui| {
                let ways = [("画像に入れる", "飾った文字を、見た目のまま出します"), ("HTMLで出す", "画像には入れず、ゲームやページの側で文字を出します")];
                if let Some(n) = seg(ui, &ways, p.no_text as usize, None) {
                    self.tabs[self.cur].edit("素材に文字を入れるか", None, |d| d.layer_mut(id).and_then(Layer::part_mut).into_iter().for_each(|p| p.no_text = n == 1));
                }
                note(
                    ui,
                    if p.no_text {
                        "文字を後から直せます。Webゲームでは「CSSを付ける」で、文字の色と大きさも出します。"
                    } else {
                        "文字の直しが多い時や、いろいろな幅で使う時は「HTMLで出す」が向きます。"
                    },
                );
            });
        }
        section(ui, "9スライス", None, |ui| {
            if check(ui, "角の形を保って伸ばせるようにする", p.slice.is_some()) {
                *run = Some(Cmd::Slice);
            }
            let Some(s) = p.slice else {
                return note(ui, "1枚の画像から、いろいろな大きさのボタンや枠を作れます。");
            };
            let Some(b) = self.tabs[self.cur].bounds(id) else { return };
            if pro {
                let mut n = s;
                for row in [[("左", &mut n.left), ("右", &mut n.right)], [("上", &mut n.top), ("下", &mut n.bottom)]] {
                    ui.horizontal(|ui| {
                        for (name, v) in row {
                            if let Some(x) = number(ui, name, *v, 0.0..=16384.0) {
                                *v = x.round();
                            }
                        }
                    });
                }
                if n != s {
                    let n = n.fit(b.width(), b.height());
                    self.tabs[self.cur].edit("伸ばす範囲を変更", None, |d| d.layer_mut(id).and_then(Layer::part_mut).into_iter().for_each(|p| p.slice = Some(n)));
                }
            }
            note(ui, "ゲームで横に伸ばした時の見本：");
            self.stretched_sample(ui, l);
            note(
                ui,
                if text && !p.no_text {
                    "文字も一緒に伸びています。「ボタンの文字」を「HTMLで出す」にすると防げます。"
                } else {
                    "角がゆがむ時は、キャンバスの緑の線を内側へ動かします。"
                },
            );
        });
    }

    /// 書き出した画像を、ゲームと同じやり方で1.5倍に伸ばした見本。
    fn stretched_sample(&mut self, ui: &mut Ui, l: &Layer) {
        let t = &self.tabs[self.cur];
        let fresh = self.thumbs.stretched.as_ref().is_some_and(|(uid, old, _)| *uid == t.uid && old == l);
        // 動かしている間は、前の見本のままにする
        let busy = self.drag.is_some() && self.thumbs.stretched.as_ref().is_some_and(|(uid, old, _)| *uid == t.uid && old.id == l.id && old.part() == l.part());
        if !fresh && !busy {
            let mut states = vec![State::Normal];
            if let Some(p) = l.part().filter(|p| p.states.is_some()) {
                states = State::ALL.to_vec();
                states.sort_by_key(|s| *s != p.state);
            }
            let made = gd_export::render(&t.doc, l.id, &states, &self.fonts).and_then(|(p, n)| Some((p, n?)));
            let tex = made.map(|(p, n)| {
                let slice = Slice { left: n.left as f64, top: n.top as f64, right: n.right as f64, bottom: n.bottom as f64 };
                let (w, h) = ((p.width * 3 / 2).max(1), p.height);
                let r = gd_render::nine_patch(&Raster::new(p.width, p.height, p.pixels), &slice, w, h);
                // 画面に出す大きさまで縮める
                let k = (ui.available_width() * ui.ctx().pixels_per_point() / w as f32).min(1.0);
                let (tw, th) = (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
                let px = if k < 1.0 { r.thumbnail(tw, th) } else { r.pixels().to_vec() };
                ui.ctx().load_texture("stretched", ColorImage::from_rgba_unmultiplied([tw as usize, th as usize], &px), TextureOptions::LINEAR)
            });
            // 作れなかったことも覚えて、描くたびに試さないようにする
            self.thumbs.stretched = Some((t.uid, l.clone(), tex));
        }
        let Some((_, _, Some(tex))) = &self.thumbs.stretched else {
            return note(ui, "（見本を作れません。大きすぎるか、中身が空です）");
        };
        let size = tex.resolution_vec2() / ui.ctx().pixels_per_point();
        let k = (ui.available_width() / size.x).min(130.0 / size.y).min(1.0);
        let (r, res) = ui.allocate_exact_size(size * k, Sense::hover());
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "伸ばした見本"));
        checker(ui.painter(), r, 7.0);
        ui.painter().image(tex.id(), r, SRect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }

    /// 書き出しの節。どのレイヤーにも出す。
    pub fn export_props(&mut self, ui: &mut Ui, l: &Layer, run: &mut Option<Cmd>) {
        let id = l.id;
        section(ui, "書き出し", None, |ui| {
            if check(ui, "ゲームの素材にする", l.export.is_some()) {
                *run = Some(Cmd::MarkExport);
            }
            if let Some(name) = &l.export {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("ファイル名").color(pal(ui).sub));
                    if let Some(v) = text_field(ui, ("export name", id), name, 170.0, "")
                        && !v.trim().is_empty()
                    {
                        let v = gd_export::safe_name(&v, name);
                        let mut now = None;
                        self.tabs[self.cur].edit("素材のファイル名", None, |d| now = d.set_export_name(id, &v));
                        if let Some(now) = now.filter(|n| *n != v) {
                            self.say(format!("「{v}」はほかの素材が使っているので、「{now}」にしました"));
                        }
                    }
                });
                if wide(ui, "素材をまとめて書き出す…").clicked() {
                    *run = Some(Cmd::ExportGame);
                }
            }
            if wide(ui, "これだけを画像にする…").clicked() {
                *run = Some(Cmd::ExportSelected);
            }
        });
    }

    /// 部品の見本。
    pub fn part_thumb(&mut self, ui: &Ui, id: Id, size: egui::Vec2) -> Option<egui::TextureId> {
        let t = &mut self.tabs[self.cur];
        t.refresh();
        let key = (t.uid, id);
        let old = self.thumbs.parts.get(&key);
        if self.drag.is_some()
            && let Some((_, tex)) = old
        {
            return Some(tex.id());
        }
        let scene = t.scene(t.doc.place(id)?.screen)?.only(id)?;
        if let Some((was, tex)) = old
            && scene.changed(was).is_none()
        {
            return Some(tex.id());
        }
        let k = ui.ctx().pixels_per_point();
        let (w, h) = ((size.x * k).round() as u32, (size.y * k).round() as u32);
        let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &scene.thumbnail(w, h)?);
        let tex = ui.ctx().load_texture("part", img, TextureOptions::LINEAR);
        let id = tex.id();
        self.thumbs.parts.insert(key, (scene, tex));
        Some(id)
    }
}
