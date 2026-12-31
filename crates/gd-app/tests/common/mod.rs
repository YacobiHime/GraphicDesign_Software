//! 画面を実際に操作する検査の道具。
#![allow(dead_code)]

pub mod art;

use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use eframe::egui::{Event, ImeEvent, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::{Harness, kittest::Queryable};
use gd_app::{App, commands::Cmd, state::Tab};
use gd_core::{kurbo::Point, *};
use gd_text::Fonts;

pub struct Window {
    pub h: Harness<'static, App>,
    pub mods: Modifiers,
}

pub fn test_fonts() -> Arc<Fonts> {
    Arc::new(Fonts::from_files(&[concat!(env!("CARGO_MANIFEST_DIR"), "/../gd-text/tests/fonts/BIZUDPGothic-subset.ttf")]))
}

pub fn start(dir: Option<&Path>) -> Window {
    let dir = dir.map(Path::to_owned);
    let h = Harness::builder()
        .with_size([1360.0, 1040.0])
        .with_step_dt(1.0 / 60.0)
        // 検査用の書体には、使う字だけが入っている
        .allow_missing_glyphs()
        .with_accessibility_check(false)
        .build_eframe(|cc| {
            let mut a = App::new(cc, test_fonts(), dir, vec![]);
            a.headless = true;
            a
        });
    let mut s = Window { h, mods: Modifiers::NONE };
    s.steps(3);
    s
}

impl Window {
    pub fn app(&mut self) -> &mut App {
        self.h.state_mut()
    }
    pub fn tab(&mut self) -> &mut Tab {
        let a = self.h.state_mut();
        &mut a.tabs[a.cur]
    }
    pub fn doc(&mut self) -> &Document {
        &self.tab().doc
    }
    pub fn steps(&mut self, n: usize) {
        self.h.run_steps(n);
    }
    pub fn open(&mut self, name: &str, doc: Document) {
        self.app().open_doc(name, doc);
        self.steps(3);
    }
    pub fn run(&mut self, c: Cmd) {
        let ctx = self.h.ctx.clone();
        self.app().run(c, &ctx);
        self.steps(2);
    }
    /// 別の場所で進む仕事が終わるまで待つ。
    pub fn wait(&mut self, what: &str, mut ok: impl FnMut(&mut App) -> bool) {
        let t = Instant::now();
        while !ok(self.app()) {
            assert!(t.elapsed() < Duration::from_secs(20), "{what}が終わらない");
            std::thread::sleep(Duration::from_millis(20));
            self.steps(1);
        }
        self.steps(2);
    }

    /// 1つ目の画面の座標が、窓のどこに見えているか。
    pub fn at(&mut self, x: f64, y: f64) -> Pos2 {
        let t = self.tab();
        let o = t.doc.screens[0].origin();
        t.view.to_screen(Point::new(x, y) + o)
    }
    pub fn button(&mut self, p: Pos2, button: PointerButton, pressed: bool) {
        let m = self.mods;
        self.h.event(Event::PointerButton { pos: p, button, pressed, modifiers: m });
        self.steps(1);
    }
    pub fn click_at(&mut self, p: Pos2) {
        self.h.event(Event::PointerMoved(p));
        self.steps(1);
        self.button(p, PointerButton::Primary, true);
        self.button(p, PointerButton::Primary, false);
    }
    pub fn click(&mut self, x: f64, y: f64) {
        let p = self.at(x, y);
        self.click_at(p);
    }
    pub fn double(&mut self, x: f64, y: f64) {
        let p = self.at(x, y);
        self.click_at(p);
        self.click_at(p);
        self.steps(1);
    }
    /// 押したまま動かして離す。`mods`は動かし始めてから押す。
    pub fn drag_at(&mut self, a: Pos2, b: Pos2) {
        self.h.event(Event::PointerMoved(a));
        self.steps(1);
        self.button(a, PointerButton::Primary, true);
        for i in 1..=6 {
            self.h.event(Event::PointerMoved(a + (b - a) * (i as f32 / 6.0)));
            self.steps(1);
        }
        self.button(b, PointerButton::Primary, false);
        self.steps(1);
    }
    pub fn drag(&mut self, a: [f64; 2], b: [f64; 2]) {
        let (a, b) = (self.at(a[0], a[1]), self.at(b[0], b[1]));
        self.drag_at(a, b);
    }
    pub fn key(&mut self, m: Modifiers, k: Key) {
        self.h.key_press_modifiers(m, k);
        self.steps(2);
    }
    /// 押したままにする修飾キー。
    pub fn hold(&mut self, m: Modifiers) {
        self.mods = m;
        self.h.event(Event::ModifiersChanged(m));
        self.steps(1);
    }
    /// 日本語入力。変換の途中を経て確定する。
    pub fn ime(&mut self, steps: &[&str], done: &str) {
        for s in steps {
            self.h.event(Event::Ime(ImeEvent::Preedit { text: (*s).into(), active_range_chars: Some(0..s.chars().count()) }));
            self.steps(1);
        }
        self.h.event(Event::Ime(ImeEvent::Preedit { text: String::new(), active_range_chars: None }));
        self.h.event(Event::Ime(ImeEvent::Commit(done.into())));
        self.steps(2);
    }
    pub fn press(&mut self, label: &str) {
        // 選んだ直後は、まだ出ていないボタンがある
        self.steps(2);
        // 隠れていたら、見える所まで送る
        self.h.get_by_label(label).scroll_to_me();
        self.steps(3);
        self.h.get_by_label(label).click();
        self.steps(3);
    }
    /// 上から順に、名前の一致するレイヤーの文字
    pub fn texts(&mut self) -> Vec<String> {
        let mut v = vec![];
        self.doc().screens.iter().for_each(|s| {
            s.layers.iter().for_each(|l| {
                l.visit(&mut |l| {
                    if let Content::Text(t) = &l.content {
                        v.push(t.text.clone());
                    }
                })
            })
        });
        v
    }
}

pub const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

pub fn shape(id: Id, x: f64, y: f64, w: f64, h: f64, c: u32) -> Layer {
    let mut l = Layer::new(id, Content::Shape(Shape { kind: ShapeKind::Rect, w, h, radius: 0.0, fill: Fill::Solid(Color::hex(c)), ..Default::default() }));
    l.xf = Xf::at(x, y);
    l
}
pub fn text(id: Id, x: f64, y: f64, size: f64, s: &str) -> Layer {
    let t = Text {
        text: s.into(),
        font: "BIZ UDPGothic".into(),
        weight: 400,
        size,
        fill: Fill::Solid(Color::BLACK),
        align: Align::Start,
        vertical: false,
        line_height: 1.25,
        spacing: 0.0,
        ..Default::default()
    };
    let mut l = Layer::new(id, Content::Text(t));
    l.xf = Xf::at(x, y);
    l
}
pub fn page(layers: Vec<Layer>) -> Document {
    let mut d = Document::new("画面", 800, 600, Some(Color::WHITE));
    d.next_id = 1000;
    d.screens[0].layers = layers;
    d
}

/// 連動する写しどうしが、同じ中身と見た目になっているか。違えば、その説明を返す。
pub fn out_of_step(d: &Document) -> Option<String> {
    fn compare(a: &Layer, b: &Layer, k: f64) -> Option<String> {
        if a.children().len() != b.children().len() {
            return Some(format!("数が違う {}:{} {}:{}", a.id, a.children().len(), b.id, b.children().len()));
        }
        a.children().iter().zip(b.children()).find_map(|(x, y)| {
            let mut e = x.effects.clone();
            e.scale(k);
            let near = |p: f64, q: f64| (p - q).abs() < 1e-3 * p.abs().max(1.0);
            let edges = e.strokes.len() == y.effects.strokes.len() && e.strokes.iter().zip(&y.effects.strokes).all(|(p, q)| p.color == q.color && near(p.width, q.width));
            let fill = match (x.fill_ref().copied(), y.fill_ref().copied()) {
                (Some(Fill::Pattern { tile, a, b, size, angle }), Some(Fill::Pattern { tile: t, a: c, b: d, size: s, angle: g })) => {
                    (tile, a, b) == (t, c, d) && near(size * k, s) && near(angle, g)
                }
                (p, q) => p == q,
            };
            let look = fill && x.opacity == y.opacity && x.visible == y.visible && x.clip == y.clip && x.paint() == y.paint() && x.mask.is_some() == y.mask.is_some();
            if x.twin.is_none() || x.twin != y.twin || !look || !edges || !near(e.blur, y.effects.blur) || x.link().map(|l| l.key) != y.link().map(|l| l.key) {
                return Some(format!("見た目が違う（倍率{k}）\n{x:?}\n{y:?}"));
            }
            compare(x, y, k)
        })
    }
    let mut all = vec![];
    d.screens.iter().for_each(|s| s.layers.iter().for_each(|l| l.visit(&mut |l| all.extend(l.link().is_some().then_some(l.id)))));
    all.into_iter().find_map(|i| {
        let a = d.layer(i)?;
        d.linked_with(i).into_iter().filter(|&j| j > i).find_map(|j| {
            let b = d.layer(j)?;
            compare(a, b, b.link()?.scale / a.link()?.scale)
        })
    })
}
/// 連動する写しどうしで、中の図形の並び方（互いの距離）が同じか。片方だけを伸ばした時は使えない。
pub fn out_of_place(d: &Document) -> Option<String> {
    let mut all = vec![];
    d.screens.iter().for_each(|s| s.layers.iter().for_each(|l| l.visit(&mut |l| all.extend(l.link().is_some().then_some(l.id)))));
    let spots = |id: Id| {
        let mut v = vec![];
        d.layer(id).unwrap().visit(&mut |l| {
            if let Content::Shape(s) = &l.content {
                v.extend([(0.0, 0.0), (s.w, 0.0), (s.w, s.h)].map(|p| l.xf.affine() * kurbo::Point::from(p)));
            }
        });
        v
    };
    all.iter().find_map(|&i| {
        d.linked_with(i).into_iter().filter(|&j| j > i).find_map(|j| {
            let k = d.layer(j)?.link()?.scale / d.layer(i)?.link()?.scale;
            let (a, b) = (spots(i), spots(j));
            let bad = a.len() != b.len() || (1..a.len()).any(|n| ((a[n] - a[0]).hypot() * k - (b[n] - b[0]).hypot()).abs() > 0.02 * k.max(1.0));
            bad.then(|| format!("並び方が違う {i} {j} 倍率{k}\n{a:?}\n{b:?}"))
        })
    })
}
