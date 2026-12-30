//! ブラシの一筆。
//!
//! 通った所を、太さの変わる棒をつないだ形として塗る。点を並べて押す方法と違い、
//! 速く動かしても点々にならず、重なった所だけが濃くなることもない。

use std::{collections::BTreeMap, sync::Arc};

use kurbo::{Affine, Point, Vec2};
use rayon::prelude::*;

use crate::{CELL, Cells, Color, cells_in};

const SIDE: usize = CELL as usize;

/// ペン先。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tip {
    /// 作業台の座標
    pub at: Point,
    /// 直径。作業台の画素で数える
    pub size: f64,
    /// 濃さ（0〜1）
    pub flow: f64,
}

impl Tip {
    fn lerp(&self, o: &Tip, t: f64) -> Tip {
        Tip { at: self.at.lerp(o.at, t), size: self.size + (o.size - self.size) * t, flow: self.flow + (o.flow - self.flow) * t }
    }
}

pub struct Trace {
    /// 作業台の座標から、描く先の画素へ
    to_px: Affine,
    /// 描く先の1画素が動いた時の、作業台での動き
    step: [Vec2; 2],
    soft: f64,
    /// 手ブレを抑える強さ（0〜1）
    steady: f64,
    /// 描ける範囲
    limit: [i32; 4],
    cover: BTreeMap<(i32, i32), Vec<u8>>,
    dirty: Vec<(i32, i32)>,
    /// 最後に来た点と、手ブレを抑えた点
    raw: Option<Tip>,
    prev: Option<Tip>,
    /// ここまで塗った
    done: Option<Tip>,
}

impl Trace {
    /// `to_canvas`は、描く先の画素から作業台の座標への変形。`limit`は描く先の画素での範囲。
    pub fn new(to_canvas: Affine, soft: f64, steady: f64, limit: [i32; 4]) -> Self {
        let c = to_canvas.as_coeffs();
        Trace {
            to_px: to_canvas.inverse(),
            step: [Vec2::new(c[0], c[1]), Vec2::new(c[2], c[3])],
            soft: soft.clamp(0.0, 1.0),
            steady: steady.clamp(0.0, 1.0),
            limit,
            cover: BTreeMap::new(),
            dirty: vec![],
            raw: None,
            prev: None,
            done: None,
        }
    }

    /// 次の点まで描く。点の間は、なめらかな曲線でつなぐ。
    pub fn push(&mut self, tip: Tip) {
        self.raw = Some(tip);
        let Some(prev) = self.prev else {
            self.segment(tip, tip);
            (self.prev, self.done) = (Some(tip), Some(tip));
            return;
        };
        let tip = prev.lerp(&tip, 1.0 - self.steady * 0.94);
        if tip == prev {
            return;
        }
        let from = self.done.unwrap_or(prev);
        let mid = prev.lerp(&tip, 0.5);
        self.bend(from, prev, mid);
        (self.prev, self.done) = (Some(tip), Some(mid));
    }
    /// 真っすぐつなぐ（Shiftを押しながら描いた時）。
    pub fn line(&mut self, tip: Tip) {
        let from = self.raw.unwrap_or(tip);
        self.segment(from, tip);
        (self.raw, self.prev, self.done) = (Some(tip), Some(tip), Some(tip));
    }
    /// 描き終わり。手ブレを抑えて遅れていた分を、最後の点まで伸ばす。
    pub fn finish(&mut self) {
        if let (Some(done), Some(prev), Some(raw)) = (self.done, self.prev, self.raw) {
            self.bend(done, prev, raw);
            self.done = Some(raw);
        }
    }

    fn bend(&mut self, a: Tip, c: Tip, b: Tip) {
        let turn = ((c.at - a.at).hypot() + (b.at - c.at).hypot() - (b.at - a.at).hypot()).max(0.0);
        let n = (turn.sqrt() * 2.0).ceil().clamp(1.0, 24.0) as usize;
        let mut from = a;
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let to = a.lerp(&c, t).lerp(&c.lerp(&b, t), t);
            self.segment(from, to);
            from = to;
        }
    }

    /// 太さの変わる棒を1本塗る。
    fn segment(&mut self, a: Tip, b: Tip) {
        let reach = a.size.max(b.size) / 2.0 + self.unit();
        let c = self.to_px.as_coeffs();
        // 作業台での円は、描く先では傾いた楕円になる
        let (ex, ey) = (reach * c[0].hypot(c[2]), reach * c[1].hypot(c[3]));
        let (p, q) = (self.to_px * a.at, self.to_px * b.at);
        let area = [(p.x.min(q.x) - ex).floor(), (p.y.min(q.y) - ey).floor(), (p.x.max(q.x) + ex).ceil(), (p.y.max(q.y) + ey).ceil()].map(|v| v.clamp(-1e8, 1e8) as i32);
        let l = self.limit;
        let area = [area[0].max(l[0]), area[1].max(l[1]), area[2].min(l[2]), area[3].min(l[3])];
        let mut work: Vec<((i32, i32), Vec<u8>)> = cells_in(area).map(|at| (at, self.cover.remove(&at).unwrap_or_else(|| vec![0; SIDE * SIDE]))).collect();
        let shape = Bar { a, b, p, step: self.step, soft: self.soft, unit: self.unit() };
        let one = |(at, px): &mut ((i32, i32), Vec<u8>)| shape.draw(*at, area, px);
        if work.len() > 2 {
            work.par_iter_mut().for_each(one)
        } else {
            work.iter_mut().for_each(one)
        }
        for (at, px) in work {
            if !self.dirty.contains(&at) {
                self.dirty.push(at);
            }
            self.cover.insert(at, px);
        }
    }
    /// 縁のぎざぎざを抑える幅。描く先の画素が作業台より大きい時は、その1画素分
    fn unit(&self) -> f64 {
        self.step[0].cross(self.step[1]).abs().sqrt().max(1.0)
    }

    /// 前に呼んだ時から変わったますを、`before`に一筆を重ねた物へ作り直す。
    /// `ink`には、画素と塗る濃さ（0〜1）を渡す。
    pub fn apply<const N: usize>(&mut self, before: &Cells<N>, now: &mut Cells<N>, ink: impl Fn(&mut [u8], f32) + Sync) {
        let dirty = std::mem::take(&mut self.dirty);
        let done: Vec<_> = dirty
            .into_par_iter()
            .filter_map(|at| {
                let cover = self.cover.get(&at).filter(|c| c.iter().any(|&v| v > 0))?;
                let mut px = before.cell(at).map_or_else(|| vec![before.base(); SIDE * SIDE * N], |c| c.to_vec());
                px.chunks_exact_mut(N).zip(cover).filter(|(_, c)| **c > 0).for_each(|(p, &c)| ink(p, c as f32 / 255.0));
                Some((at, Arc::new(px)))
            })
            .collect();
        done.into_iter().for_each(|(at, px)| now.put(at, px));
    }
}

struct Bar {
    a: Tip,
    b: Tip,
    /// `a`の、描く先での位置
    p: Point,
    step: [Vec2; 2],
    soft: f64,
    unit: f64,
}

impl Bar {
    fn draw(&self, (cy, cx): (i32, i32), area: [i32; 4], px: &mut [u8]) {
        let (ox, oy) = (cx * CELL, cy * CELL);
        let (x0, x1) = (area[0].max(ox), area[2].min(ox + CELL));
        let f = |v: Vec2| (v.x as f32, v.y as f32);
        let (sx, sy) = (f(self.step[0]), f(self.step[1]));
        let dir = f(self.b.at - self.a.at);
        let len2 = dir.0 * dir.0 + dir.1 * dir.1;
        let inv = if len2 > 1e-9 { 1.0 / len2 } else { 0.0 };
        let (r0, dr) = (self.a.size as f32 / 2.0, (self.b.size - self.a.size) as f32 / 2.0);
        let (f0, df) = (self.a.flow as f32, (self.b.flow - self.a.flow) as f32);
        let (unit, soft) = (self.unit as f32, self.soft as f32);
        for y in area[1].max(oy)..area[3].min(oy + CELL) {
            let (qx, qy) = ((x0 as f64 + 0.5 - self.p.x) as f32, (y as f64 + 0.5 - self.p.y) as f32);
            let row = &mut px[(y - oy) as usize * SIDE..][(x0 - ox) as usize..(x1 - ox) as usize];
            for (i, o) in row.iter_mut().enumerate() {
                let q = qx + i as f32;
                let v = (sx.0 * q + sy.0 * qy, sx.1 * q + sy.1 * qy);
                let t = ((v.0 * dir.0 + v.1 * dir.1) * inv).clamp(0.0, 1.0);
                let (dx, dy) = (v.0 - dir.0 * t, v.1 - dir.1 * t);
                let r = r0 + dr * t;
                let far = r + unit * 0.5 - (dx * dx + dy * dy).sqrt();
                if far <= 0.0 {
                    continue;
                }
                let w = (r * soft).max(unit);
                let k = (far / w).min(1.0);
                // ぼかした縁は、急に始まって急に終わる感じをなくす
                let k = if w > unit * 1.5 { k * k * (3.0 - 2.0 * k) } else { k };
                // 1画素より細い線は、薄くすることで細く見せる
                let a = k * (r * 2.0 / unit).min(1.0) * (f0 + df * t);
                *o = (*o).max((a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            }
        }
    }
}

fn byte(v: f32) -> u8 {
    (v + 0.5).clamp(0.0, 255.0) as u8
}
/// 色を塗る。
pub fn paint(c: Color, opacity: f32) -> impl Fn(&mut [u8], f32) + Sync {
    let [r, g, b, a] = c.0.map(f32::from);
    move |p, k| {
        let k = k * opacity * a / 255.0;
        let under = p[3] as f32 / 255.0 * (1.0 - k);
        let all = k + under;
        if all > 0.0 {
            for (p, c) in p.iter_mut().zip([r, g, b]) {
                *p = byte((c * k + *p as f32 * under) / all);
            }
        }
        p[3] = byte(all * 255.0);
    }
}
/// 描いた物を消す。
pub fn erase(opacity: f32) -> impl Fn(&mut [u8], f32) + Sync {
    move |p, k| p[3] = byte(p[3] as f32 * (1.0 - k * opacity))
}
/// マスクで隠す。
pub fn hide(opacity: f32) -> impl Fn(&mut [u8], f32) + Sync {
    move |p, k| p[0] = byte(p[0] as f32 + (255.0 - p[0] as f32) * k * opacity)
}
/// 隠した所を戻す。
pub fn show(opacity: f32) -> impl Fn(&mut [u8], f32) + Sync {
    move |p, k| p[0] = byte(p[0] as f32 * (1.0 - k * opacity))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [i32; 4] = [-4000, -4000, 4000, 4000];
    fn tip(x: f64, y: f64, size: f64) -> Tip {
        Tip { at: Point::new(x, y), size, flow: 1.0 }
    }
    fn draw(t: &mut Trace, before: &Cells<4>) -> Cells<4> {
        let mut now = before.clone();
        t.apply(before, &mut now, paint(Color::rgb(200, 30, 40), 1.0));
        now
    }

    #[test]
    fn a_stroke_is_solid_and_even() {
        let blank = Cells::<4>::new(0);
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL);
        [(100.0, 100.0), (180.0, 100.0), (420.0, 100.0)].into_iter().for_each(|(x, y)| t.push(tip(x, y, 20.0)));
        t.finish();
        let c = draw(&mut t, &blank);
        // 速く動かした所も途切れず、端から端まで同じ太さになる
        (100..420).for_each(|x| assert_eq!(c.get(x, 100), [200, 30, 40, 255], "x={x}"));
        assert_eq!((c.get(300, 92)[3], c.get(300, 88)[3]), (255, 0));
        assert_eq!(c.ink(), Some([90, 90, 430, 110]));
    }

    #[test]
    fn crossing_itself_does_not_get_darker() {
        let blank = Cells::<4>::new(0);
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL);
        for (x, y) in [(0.0, 50.0), (100.0, 50.0), (0.0, 50.0), (100.0, 50.0)] {
            t.push(Tip { flow: 0.5, ..tip(x, y, 10.0) });
        }
        t.finish();
        let c = draw(&mut t, &blank);
        assert_eq!(c.get(50, 50)[3], 128);
    }

    #[test]
    fn pressure_changes_width_smoothly() {
        let blank = Cells::<4>::new(0);
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL);
        t.push(tip(0.0, 0.0, 2.0));
        t.push(tip(200.0, 0.0, 40.0));
        t.finish();
        let c = draw(&mut t, &blank);
        let width = |x: i32| (-30..30).filter(|&y| c.get(x, y)[3] > 127).count();
        let w: Vec<usize> = [20, 60, 100, 140, 180].map(width).to_vec();
        assert!(w.windows(2).all(|w| w[0] < w[1]), "{w:?}");
    }

    #[test]
    fn a_scaled_layer_gets_the_same_size_on_screen() {
        // 2倍に見せているレイヤーでは、描く先の画素は半分になる
        let blank = Cells::<4>::new(0);
        let m = Affine::translate((100.0, 0.0)) * Affine::rotate(0.5) * Affine::scale(2.0);
        let mut t = Trace::new(m, 0.0, 0.0, ALL);
        t.push(tip(300.0, 200.0, 40.0));
        let c = draw(&mut t, &blank);
        let p = m.inverse() * Point::new(300.0, 200.0);
        let [x0, y0, x1, y1] = c.ink().unwrap();
        assert!(((x1 - x0) - 20).abs() <= 2 && ((y1 - y0) - 20).abs() <= 2);
        assert!((x0 as f64 + x1 as f64) / 2.0 - p.x < 1.0 && (y0 as f64 + y1 as f64) / 2.0 - p.y < 1.0);
    }

    #[test]
    fn erasing_and_hiding() {
        let full = Cells::<4>::from_flat(0, 0, 0, 100, 100, &[9, 8, 7, 255].repeat(100 * 100));
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL);
        t.push(tip(50.0, 50.0, 20.0));
        let mut now = full.clone();
        t.apply(&full, &mut now, erase(1.0));
        assert_eq!((now.get(50, 50)[3], now.get(20, 20)), (0, [9, 8, 7, 255]));

        let none = Cells::<1>::new(0);
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL);
        t.push(tip(50.0, 50.0, 20.0));
        let mut m = none.clone();
        t.apply(&none, &mut m, hide(1.0));
        assert_eq!((m.get(50, 50), m.get(20, 20)), ([255], [0]));
        let mut t = Trace::new(Affine::IDENTITY, 0.0, 0.0, ALL);
        t.push(tip(50.0, 50.0, 40.0));
        let mut back = m.clone();
        t.apply(&m, &mut back, show(1.0));
        assert!(back.is_empty(), "全部戻せば、マスクは空になる");
    }

    #[test]
    fn steadying_smooths_a_shaky_hand() {
        let wobble = |steady: f64| {
            let mut t = Trace::new(Affine::IDENTITY, 0.0, steady, ALL);
            (0..60).for_each(|i| t.push(tip(i as f64 * 5.0, if i % 6 < 3 { 0.0 } else { 9.0 }, 4.0)));
            t.finish();
            let c = draw(&mut t, &Cells::new(0));
            let top: Vec<i32> = (100..200).map(|x| (-20..30).find(|&y| c.get(x, y)[3] > 127).unwrap()).collect();
            top.iter().max().unwrap() - top.iter().min().unwrap()
        };
        let (off, on) = (wobble(0.0), wobble(0.8));
        assert!(on * 2 < off, "{off} {on}");
    }
}
