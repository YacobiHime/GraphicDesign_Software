//! ガイド線。位置を揃えるための線で、動かした物がぴったり付く。書き出す絵には入らない。

use eframe::egui::{Align2, Color32, CursorIcon, FontId, Painter, Pos2, Ui, vec2};
use gd_core::{
    Document, Id, Screen,
    kurbo::{Point, Rect},
};

use crate::{
    App,
    commands::Cmd,
    state::{Tab, View},
    widgets::*,
};

const LINE: Color32 = Color32::from_rgb(40, 178, 220);

/// ガイド線の引き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lay {
    Center,
    Thirds,
    /// 端から同じ幅だけ内側
    Margin,
    Columns,
    Down,
    Across,
    Clear,
}

/// 動かしている線。
pub struct Held {
    pub screen: Id,
    /// 縦の線か
    down: bool,
    index: usize,
}

impl Held {
    pub fn cursor(&self) -> CursorIcon {
        if self.down { CursorIcon::ResizeColumn } else { CursorIcon::ResizeRow }
    }
}

/// 列を分ける線の位置。余白の内側を`n`個に分け、間を`gap`だけ空ける。
fn columns(w: f64, margin: f64, n: u32, gap: f64) -> Vec<f64> {
    let each = (w - margin * 2.0 - gap * (n - 1) as f64) / n as f64;
    if each < 1.0 {
        return vec![];
    }
    (0..n).flat_map(|i| [margin + (each + gap) * i as f64, margin + (each + gap) * i as f64 + each]).collect()
}

fn lines(s: &Screen, lay: Lay, set: &crate::state::GuideSet) -> (Vec<f64>, Vec<f64>) {
    let (w, h) = (s.width as f64, s.height as f64);
    match lay {
        Lay::Center => (vec![w / 2.0], vec![h / 2.0]),
        Lay::Thirds => (vec![w / 3.0, w * 2.0 / 3.0], vec![h / 3.0, h * 2.0 / 3.0]),
        Lay::Margin => {
            let m = set.margin;
            if m * 2.0 < w.min(h) { (vec![m, w - m], vec![m, h - m]) } else { (vec![], vec![]) }
        }
        Lay::Columns => (columns(w, set.margin, set.columns.max(1), set.gap), vec![]),
        // 初めは真ん中から少し外す。中央の線と重なると、増えたことが分からない
        Lay::Down => (vec![(w * 0.25).round()], vec![]),
        Lay::Across => (vec![], vec![(h * 0.25).round()]),
        Lay::Clear => (vec![], vec![]),
    }
}

impl App {
    pub fn lay_guides(&mut self, lay: Lay) {
        let set = self.set.guides.clone();
        let t = &mut self.tabs[self.cur];
        let Some(s) = t.doc.screen(t.screen).cloned() else { return };
        let (x, y) = lines(&s, lay, &set);
        if lay != Lay::Clear && x.is_empty() && y.is_empty() {
            return self.say("画面より大きいので、引けませんでした。余白や間を小さくしてください".into());
        }
        let near = |list: &[f64], v: f64| list.iter().any(|o| (o - v).abs() < 0.5);
        let mut g = s.guides.clone();
        // 同じ線がもうあれば、引かずに消す。ただし1本ずつ引く時は、空いている所へずらす
        let all = lay != Lay::Clear && x.iter().all(|&v| near(&g.x, v)) && y.iter().all(|&v| near(&g.y, v));
        match lay {
            Lay::Clear => g = Default::default(),
            Lay::Down | Lay::Across => {
                let (list, mut v, end) = if lay == Lay::Down { (&mut g.x, x[0], s.width as f64) } else { (&mut g.y, y[0], s.height as f64) };
                while near(list, v) && v + 20.0 < end {
                    v += 20.0;
                }
                list.push(v);
            }
            _ if all => {
                g.x.retain(|v| !near(&x, *v));
                g.y.retain(|v| !near(&y, *v));
            }
            _ => {
                x.iter().for_each(|&v| {
                    if !near(&g.x, v) {
                        g.x.push(v)
                    }
                });
                y.iter().for_each(|&v| {
                    if !near(&g.y, v) {
                        g.y.push(v)
                    }
                });
            }
        }
        if g == s.guides {
            return;
        }
        t.edit(if lay == Lay::Clear || all { "ガイド線を消す" } else { "ガイド線を引く" }, None, |d| {
            d.screen_mut(s.id).into_iter().for_each(|s| s.guides = g.clone())
        });
        self.set.guides.show = true;
        if matches!(lay, Lay::Down | Lay::Across) {
            self.say("線を引っ張って動かせます。画面の外へ出すと消えます".into());
        }
    }

    pub fn guide_props(&mut self, ui: &mut Ui, s: &Screen, run: &mut Option<Cmd>) {
        section(ui, "ガイド線", None, |ui| {
            let mut add = |ui: &mut Ui, name: &str, l: Lay| {
                if button(ui, name).clicked() {
                    *run = Some(Cmd::Guide(l));
                }
            };
            ui.horizontal_wrapped(|ui| {
                add(ui, "中央", Lay::Center);
                add(ui, "3等分", Lay::Thirds);
                add(ui, "縦に1本", Lay::Down);
                add(ui, "横に1本", Lay::Across);
            });
            let g = &mut self.set.guides;
            ui.horizontal(|ui| {
                if let Some(v) = number(ui, "余白", g.margin, 0.0..=4000.0) {
                    g.margin = v;
                }
                add(ui, "内側に引く", Lay::Margin);
            });
            ui.horizontal(|ui| {
                if let Some(v) = number(ui, "列", g.columns as f64, 1.0..=24.0) {
                    g.columns = v as u32;
                }
                if let Some(v) = number(ui, "間", g.gap, 0.0..=1000.0) {
                    g.gap = v;
                }
                add(ui, "列に分ける", Lay::Columns);
            });
            if !s.guides.is_empty() {
                ui.horizontal(|ui| {
                    if check(ui, "表示する", g.show) {
                        g.show = !g.show;
                    }
                    add(ui, "全部消す", Lay::Clear);
                });
            }
            note(ui, "動かした物が、線にぴったり付きます。書き出す絵には入りません。");
        });
    }

    /// 押した所にある線。物に重なっている時は、物の方を優先する。
    pub fn guide_at(&mut self, pos: Pos2, d: Point, over: bool) -> Option<Held> {
        if !self.set.guides.show {
            return None;
        }
        let t = &mut self.tabs[self.cur];
        let reach = 5.0 * t.view.ppp / t.view.zoom;
        let s = t.doc.screens.iter().rev().find(|s| !s.guides.is_empty() && s.rect().inflate(reach, reach).contains(d))?;
        let p = d - s.origin();
        let best = |list: &[f64], v: f64| list.iter().enumerate().map(|(i, g)| (i, (g - v).abs())).filter(|g| g.1 <= reach).min_by(|a, b| a.1.total_cmp(&b.1));
        let (x, y) = (best(&s.guides.x, p.x), best(&s.guides.y, p.y));
        let down = match (x, y) {
            (Some(a), Some(b)) => a.1 <= b.1,
            (a, _) => a.is_some(),
        };
        let (index, _) = if down { x? } else { y? };
        let held = Held { screen: s.id, down, index };
        // 画面いっぱいの絵は、いつも下にあるので数えない
        let full = s.rect().area() * 0.9;
        let blocked = over && (self.handle_at(pos).is_some() || self.tabs[self.cur].hit(d).is_some_and(|i| self.tabs[self.cur].bounds(i).is_some_and(|b| b.area() < full)));
        (!blocked).then_some(held)
    }

    pub fn draw_guides(&self, q: &Painter, held: Option<&Held>) {
        if !self.set.guides.show {
            return;
        }
        let t = &self.tabs[self.cur];
        let v = &t.view;
        for s in &t.doc.screens {
            let o = s.origin();
            let (w, h) = (s.width as f64, s.height as f64);
            let down = s.guides.x.iter().map(|&x| [Point::new(x, 0.0), Point::new(x, h)]);
            let across = s.guides.y.iter().map(|&y| [Point::new(0.0, y), Point::new(w, y)]);
            for [a, b] in down.chain(across) {
                q.line_segment([v.to_screen(a + o), v.to_screen(b + o)], (1.0, LINE));
            }
            if let Some(g) = held.filter(|g| g.screen == s.id) {
                label(q, v, s, g);
            }
        }
    }
}

/// 動かしている線の位置を、数字で見せる。
fn label(q: &Painter, v: &View, s: &Screen, g: &Held) {
    let Some(&at) = (if g.down { &s.guides.x } else { &s.guides.y }).get(g.index) else { return };
    let (w, h) = (s.width as f64, s.height as f64);
    let out = at < 0.0 || at > if g.down { w } else { h };
    let p = v.to_screen(if g.down { Point::new(at, h * 0.5) } else { Point::new(w * 0.5, at) } + s.origin());
    let text = if out { "離すと消えます".to_owned() } else { format!("{at:.0}px") };
    let g = q.layout_no_wrap(text, FontId::proportional(12.0), Color32::WHITE);
    let r = Align2::LEFT_CENTER.anchor_size(p + vec2(8.0, 0.0), g.size() + vec2(12.0, 6.0));
    q.rect_filled(r, 4.0, Color32::from_black_alpha(200));
    q.galley(r.min + vec2(6.0, 3.0), g, Color32::WHITE);
}

/// 線を動かす。
pub fn drag(t: &mut Tab, g: &Held, d: Point) {
    let Some(s) = t.doc.screen_mut(g.screen) else { return };
    let p = d - s.origin();
    let (list, v) = if g.down { (&mut s.guides.x, p.x) } else { (&mut s.guides.y, p.y) };
    if let Some(o) = list.get_mut(g.index) {
        *o = v.round();
    }
}
/// 画面の外へ出した線を消す。
pub fn tidy(d: &mut Document, screen: Id) {
    let Some(s) = d.screen_mut(screen) else { return };
    let (w, h) = (s.width as f64, s.height as f64);
    s.guides.x.retain(|v| (0.0..=w).contains(v));
    s.guides.y.retain(|v| (0.0..=h).contains(v));
}

/// 動かす物を揃える相手としての、ガイド線。
pub fn rects(s: &Screen) -> Vec<Rect> {
    let r = s.rect();
    let down = s.guides.x.iter().map(|x| Rect::new(r.x0 + x, r.y0, r.x0 + x, r.y1));
    down.chain(s.guides.y.iter().map(|y| Rect::new(r.x0, r.y0 + y, r.x1, r.y0 + y))).collect()
}

/// 点を、近くのガイド線に付ける。`seen`に、付いた線を入れる。
pub fn pull(d: &Document, p: Point, axes: (bool, bool), limit: f64, seen: &mut Vec<[Point; 2]>) -> Point {
    let mut p = p;
    let Some(s) = d.screens.iter().rev().find(|s| s.rect().inflate(limit, limit).contains(p)) else { return p };
    let r = s.rect();
    let near = |list: &[f64], v: f64| list.iter().copied().filter(|g| (g - v).abs() < limit).min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()));
    if let Some(x) = near(&s.guides.x, p.x - r.x0).filter(|_| axes.0) {
        p.x = r.x0 + x;
        seen.push([Point::new(p.x, r.y0), Point::new(p.x, r.y1)]);
    }
    if let Some(y) = near(&s.guides.y, p.y - r.y0).filter(|_| axes.1) {
        p.y = r.y0 + y;
        seen.push([Point::new(r.x0, p.y), Point::new(r.x1, p.y)]);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_share_the_width() {
        assert_eq!(columns(1000.0, 50.0, 3, 30.0), [50.0, 330.0, 360.0, 640.0, 670.0, 950.0]);
        assert!(columns(100.0, 60.0, 2, 10.0).is_empty());
    }
}
