//! ドット絵。ます目に1つずつ色を置く筆と、囲んだ所をまとめて塗る塗り。

use std::{collections::HashSet, sync::Arc};

use eframe::egui::{Color32, Painter, Stroke as Pen};
use gd_core::{kurbo::Point, work::PieceKind, *};

use crate::{App, pieces::cell, state::Tool};

/// 塗りが一度に調べる、一番広い範囲
const MOST: u64 = 2048 * 2048;

/// 描いている途中の、色を置いたます。
#[derive(Default)]
pub(super) struct Dots {
    on: HashSet<(i32, i32)>,
    last: Option<(i32, i32)>,
}
impl Dots {
    /// 前のますから、ここまでを線でつなぐ。
    pub(super) fn line_to(&mut self, p: Point, size: i32) {
        // 大きい筆は、真ん中がペン先に来るようにする
        let to = cell(Point::new(p.x - (size - 1) as f64 / 2.0, p.y - (size - 1) as f64 / 2.0));
        let from = self.last.replace(to).unwrap_or(to);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let n = dx.abs().max(dy.abs()).clamp(1, 60000);
        for i in 0..=n {
            let at = |a: i32, d: i32| a + (d as f64 * i as f64 / n as f64).round() as i32;
            let (x, y) = (at(from.0, dx), at(from.1, dy));
            (0..size).for_each(|v| self.on.extend((0..size).map(|u| (x + u, y + v))));
        }
    }
    pub(super) fn start(&mut self, p: Option<(i32, i32)>) {
        self.last = p;
    }
    /// 置いたますを塗る。`color`がNoneなら透明にする。
    pub(super) fn apply(&self, now: &mut Cells<4>, color: Option<Color>) {
        put(now, &self.on, color);
    }
}

fn put(px: &mut Cells<4>, on: &HashSet<(i32, i32)>, color: Option<Color>) {
    let Some(&(x, y)) = on.iter().next() else { return };
    let area = on.iter().fold([x, y, x + 1, y + 1], |a, &(x, y)| [a[0].min(x), a[1].min(y), a[2].max(x + 1), a[3].max(y + 1)]);
    let c = color.map_or([0; 4], |c| c.0);
    px.edit(area, |x0, y, row| {
        for (i, p) in row.chunks_exact_mut(4).enumerate() {
            if on.contains(&(x0 + i as i32, y)) {
                p.copy_from_slice(&c);
            }
        }
    });
}

/// `p`とつながった、同じ色のます。斜めはつながっていないと数える。
fn same_color(px: &Cells<4>, area: [i32; 4], p: (i32, i32)) -> HashSet<(i32, i32)> {
    let (w, h) = ((area[2] - area[0]) as usize, (area[3] - area[1]) as usize);
    let flat = px.flat(area);
    let at = |x: usize, y: usize| {
        let c = &flat[(y * w + x) * 4..][..4];
        // 透明な所は、残っている色が違っても同じに扱う
        if c[3] == 0 { [0; 4] } else { [c[0], c[1], c[2], c[3]] }
    };
    let mut out = HashSet::new();
    if p.0 < area[0] || p.1 < area[1] || p.0 >= area[2] || p.1 >= area[3] {
        return out;
    }
    let from = ((p.0 - area[0]) as usize, (p.1 - area[1]) as usize);
    let want = at(from.0, from.1);
    let mut seen = vec![false; w * h];
    let mut todo = vec![from];
    seen[from.1 * w + from.0] = true;
    while let Some((x, y)) = todo.pop() {
        out.insert((x as i32 + area[0], y as i32 + area[1]));
        for (x, y) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
            if x < w && y < h && !seen[y * w + x] && at(x, y) == want {
                seen[y * w + x] = true;
                todo.push((x, y));
            }
        }
    }
    out
}

impl App {
    /// ドット絵を描く所か。描いたドット絵のレイヤーを選んでいる時と、ドット絵の部品の時。
    pub fn on_dots(&self) -> bool {
        let Some(t) = self.tab() else { return false };
        match t.one() {
            Some(l) if l.paint().is_some() => l.crisp,
            _ => t.doc.screen(t.screen).is_some_and(|s| s.piece == Some(PieceKind::Dots)),
        }
    }
    /// ドット絵の、つながった所を塗る。ドット絵の上でなければfalse。
    pub(super) fn fill_dots(&mut self, d: Point) -> bool {
        let color = self.color;
        let t = &mut self.tabs[self.cur];
        let Some(s) = t.screen_at(d).and_then(|i| t.doc.screen(i)).cloned() else { return false };
        let mine = |l: &&Layer| l.crisp && l.paint().is_some();
        // 選んでいる物がなければ、一番上のドット絵
        let Some(id) = t.one().filter(mine).or_else(|| s.layers.iter().rev().filter(|l| l.visible && !l.locked).find(mine)).map(|l| l.id) else { return false };
        if t.doc.place(id).is_none_or(|p| p.screen != s.id) || t.is_locked(id) || t.is_hidden(id) {
            return false;
        }
        let m = kurbo::Affine::translate(t.origin(id)) * t.doc.layer(id).map_or(kurbo::Affine::IDENTITY, |l| l.xf.affine());
        let at = cell(m.inverse() * d);
        let b = m.inverse().transform_rect_bbox(s.rect());
        let area = [b.x0.round(), b.y0.round(), b.x1.round(), b.y1.round()].map(|v| v as i32);
        if (b.width() * b.height()) as u64 > MOST {
            return false;
        }
        t.edit("塗り", None, |doc| {
            if let Some(Layer { content: Content::Paint { px }, .. }) = doc.layer_mut(id) {
                let mut now = (**px).clone();
                let on = same_color(&now, area, at);
                put(&mut now, &on, Some(color));
                *px = Arc::new(now);
            }
        });
        t.select(vec![id]);
        true
    }

    /// 拡大している時の、ます目の線。
    pub(super) fn dot_grid(&self, q: &Painter) {
        let t = &self.tabs[self.cur];
        let Some(s) = t.doc.screen(t.screen).filter(|_| self.on_dots()) else { return };
        let v = &t.view;
        let step = v.zoom / v.ppp;
        if step < 7.0 || s.width > 512 || s.height > 512 {
            return;
        }
        let o = s.origin();
        let (w, h) = (s.width as f64, s.height as f64);
        let pen = |i: u32| Pen::new(1.0, Color32::from_gray(70).gamma_multiply(if i.is_multiple_of(8) { 0.8 } else { 0.35 }));
        let line = |a: Point, b: Point, p: Pen| q.line_segment([v.to_screen(a + o), v.to_screen(b + o)], p);
        for x in 1..s.width {
            line(Point::new(x as f64, 0.0), Point::new(x as f64, h), pen(x));
        }
        for y in 1..s.height {
            line(Point::new(0.0, y as f64), Point::new(w, y as f64), pen(y));
        }
    }
    /// 今のペン先で色が付くますを囲む。ドット絵でなければfalse。
    pub(super) fn dot_ring(&self, q: &Painter, at: eframe::egui::Pos2) -> bool {
        if !self.on_dots() || !matches!(self.tool, Tool::Brush | Tool::Eraser) {
            return false;
        }
        let t = &self.tabs[self.cur];
        let n = self.set.dot_size as f64;
        // 紙の上のます目に合わせる。動かしたレイヤーでは、そのレイヤーのます目
        let m = t.one().filter(|l| l.crisp && l.paint().is_some()).map(|l| kurbo::Affine::translate(t.origin(l.id)) * l.xf.affine());
        let m = m.unwrap_or_else(|| kurbo::Affine::translate(t.doc.screen(t.screen).map_or(kurbo::Vec2::ZERO, |s| s.origin())));
        let p = m.inverse() * t.view.to_doc(at);
        let (x, y) = cell(Point::new(p.x - (n - 1.0) / 2.0, p.y - (n - 1.0) / 2.0));
        let (x, y) = (x as f64, y as f64);
        let c = [(x, y), (x + n, y), (x + n, y + n), (x, y + n)].map(|p| t.view.to_screen(m * Point::from(p)));
        q.add(eframe::egui::Shape::closed_line(c.to_vec(), Pen::new(3.0, Color32::from_black_alpha(150))));
        q.add(eframe::egui::Shape::closed_line(c.to_vec(), Pen::new(1.0, Color32::WHITE)));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_have_no_gaps_and_fills_stay_inside() {
        let mut d = Dots::default();
        d.line_to(Point::new(0.5, 0.5), 1);
        d.line_to(Point::new(9.5, 4.5), 1);
        assert_eq!(d.on.len(), 10);
        // 枠を描いて、中だけを塗る
        let mut px = Cells::<4>::new(0);
        let mut d = Dots::default();
        for p in [(2.5, 2.5), (8.5, 2.5), (8.5, 8.5), (2.5, 8.5), (2.5, 2.5)] {
            d.line_to(p.into(), 1);
        }
        d.apply(&mut px, Some(Color::BLACK));
        let on = same_color(&px, [0, 0, 16, 16], (5, 5));
        assert_eq!(on.len(), 25);
        assert_eq!(same_color(&px, [0, 0, 16, 16], (0, 0)).len(), 256 - 49);
        assert!(same_color(&px, [0, 0, 16, 16], (20, 0)).is_empty());
        // 2×2の筆は、4ますに付く
        let mut d = Dots::default();
        d.line_to(Point::new(5.0, 5.0), 2);
        assert_eq!(d.on.len(), 4);
        d.apply(&mut px, None);
    }
}
