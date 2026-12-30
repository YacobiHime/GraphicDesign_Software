//! 物の大きさと向きをまとめて変える。

use kurbo::{Affine, Point};

use crate::{Content, Effects, Layer};

impl Effects {
    /// 縁や影の大きさを`k`倍にする。
    pub fn scale(&mut self, k: f64) {
        self.strokes.iter_mut().for_each(|s| s.width *= k);
        if let Some(s) = &mut self.shadow {
            (s.dx, s.dy, s.blur) = (s.dx * k, s.dy * k, s.blur * k);
        }
        if let Some(g) = &mut self.glow {
            g.blur *= k;
        }
    }
}

impl Layer {
    /// 画面座標の点`c`を中心に、`k`倍にして`deg`度回す。フォルダは中身ごと変わる。
    pub fn transform(&mut self, c: Point, k: f64, deg: f64) {
        let turn = Affine::rotate(deg.to_radians());
        self.visit_mut(&mut |l| {
            match &mut l.content {
                Content::Image { .. } => (l.xf.sx, l.xf.sy) = (l.xf.sx * k, l.xf.sy * k),
                Content::Text(t) => t.size *= k,
                Content::Shape(s) => (s.w, s.h, s.radius) = (s.w * k, s.h * k, s.radius * k),
                Content::Folder(f) => {
                    f.part.iter_mut().for_each(|p| p.scale(k));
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
