//! 物の大きさと向きをまとめて変える。

use kurbo::{Affine, Point};

use crate::{Content, Document, Effects, Layer};

impl Effects {
    /// 縁や影の大きさを`k`倍にする。
    pub fn scale(&mut self, k: f64) {
        self.strokes.iter_mut().for_each(|s| s.width *= k);
        for s in [&mut self.shadow, &mut self.inner].into_iter().flatten() {
            (s.dx, s.dy, s.blur) = (s.dx * k, s.dy * k, s.blur * k);
        }
        if let Some(g) = &mut self.glow {
            g.blur *= k;
        }
        if let Some(b) = &mut self.bevel {
            b.size *= k;
        }
        if let Some(r) = &mut self.rim {
            (r.width, r.blur) = (r.width * k, r.blur * k);
        }
        self.blur *= k;
    }
}

impl Layer {
    /// 画面座標の点`c`を中心に、`k`倍にして`deg`度回す。フォルダは中身ごと変わる。
    pub fn transform(&mut self, c: Point, k: f64, deg: f64) {
        let turn = Affine::rotate(deg.to_radians());
        let whole = Affine::translate(c.to_vec2()) * turn * Affine::scale(k) * Affine::translate(-c.to_vec2());
        self.visit_mut(&mut |l| {
            match &mut l.content {
                Content::Image { .. } | Content::Paint { .. } => (l.xf.sx, l.xf.sy) = (l.xf.sx * k, l.xf.sy * k),
                Content::Text(t) => {
                    t.size *= k;
                    t.fill.scale(k);
                }
                Content::Shape(s) => {
                    (s.w, s.h, s.radius) = (s.w * k, s.h * k, s.radius * k);
                    s.line.iter_mut().for_each(|w| *w *= k);
                    s.fill.scale(k);
                }
                Content::Finish(f) => {
                    f.scale(k);
                    l.move_mask(whole);
                }
                Content::Folder(f) => {
                    f.part.iter_mut().for_each(|p| p.scale(k));
                    l.effects.scale(k);
                    l.move_mask(whole);
                    return;
                }
            }
            let d = turn * ((Point::new(l.xf.x, l.xf.y) - c) * k).to_point();
            (l.xf.x, l.xf.y) = (c.x + d.x, c.y + d.y);
            if deg != 0.0 {
                l.xf.rot = (l.xf.rot + deg + 540.0).rem_euclid(360.0) - 180.0;
            }
            l.effects.scale(k);
        });
    }
}

impl Document {
    /// 作品をまるごと`k`倍にする。
    pub fn scale(&mut self, k: f64) {
        for s in &mut self.screens {
            let len = |v: u32| ((v as f64 * k).round() as u32).max(1);
            (s.width, s.height, s.pos) = (len(s.width), len(s.height), s.pos.map(|v| (v as f64 * k).round() as i32));
            s.print.iter_mut().for_each(|p| p.dpi *= k);
            s.layers.iter_mut().for_each(|l| l.transform(Point::ZERO, k, 0.0));
        }
    }
}
