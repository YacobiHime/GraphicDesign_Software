//! 物の大きさと向きをまとめて変える。

use kurbo::{Affine, Point, Vec2};

use crate::{Content, Document, Effects, Layer, Screen};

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
        if let Some(i) = &mut self.inline {
            (i.width, i.gap) = (i.width * k, i.gap * k);
        }
        if let Some(r) = &mut self.rough {
            r.size *= k;
        }
        self.blur *= k;
        self.glass.iter_mut().for_each(|g| *g *= k);
    }
}

impl Layer {
    /// 画面座標の点`c`を中心に、`k`倍にして`deg`度回す。フォルダは中身ごと変わる。
    pub fn transform(&mut self, center: Point, k: f64, deg: f64) {
        let c = center;
        let turn = Affine::rotate(deg.to_radians());
        let whole = Affine::translate(c.to_vec2()) * turn * Affine::scale(k) * Affine::translate(-c.to_vec2());
        self.visit_mut(&mut |l| {
            match &mut l.content {
                Content::Image { .. } | Content::Paint { .. } => (l.xf.sx, l.xf.sy) = (l.xf.sx * k, l.xf.sy * k),
                Content::Text(t) => {
                    t.size *= k;
                    t.fill.scale(k);
                }
                Content::Shape(s) => s.scale(k),
                Content::Finish(f) => {
                    f.scale(k);
                    l.move_mask(whole);
                }
                Content::Folder(f) => {
                    f.part.iter_mut().for_each(|p| p.scale(k));
                    if let Some(c) = &mut f.craft {
                        c.transform(center, k, deg);
                    }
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

impl Screen {
    /// 中身ごと`k`倍にする。作業台での場所は変えない。
    pub fn scale(&mut self, k: f64) {
        let len = |v: u32| ((v as f64 * k).round() as u32).max(1);
        (self.width, self.height) = (len(self.width), len(self.height));
        self.print.iter_mut().for_each(|p| p.dpi *= k);
        self.guides.x.iter_mut().chain(&mut self.guides.y).for_each(|v| *v *= k);
        self.layers.iter_mut().for_each(|l| l.transform(Point::ZERO, k, 0.0));
    }
    /// 範囲 [左, 上, 右, 下] だけを残す。
    pub fn crop(&mut self, [x0, y0, x1, y1]: [i32; 4]) {
        let (w, h) = (self.width as f64, self.height as f64);
        (self.width, self.height) = ((x1 - x0).max(1) as u32, (y1 - y0).max(1) as u32);
        let (x, y) = (x0 as f64, y0 as f64);
        self.guides.x.iter_mut().for_each(|v| *v -= x);
        self.guides.y.iter_mut().for_each(|v| *v -= y);
        let (nw, nh) = (self.width as f64, self.height as f64);
        for l in &mut self.layers {
            l.translate(Vec2::new(-x, -y));
            l.visit_mut(&mut |l| {
                if let Content::Finish(f) = &mut l.content {
                    f.at = [(f.at[0] * w - x) / nw, (f.at[1] * h - y) / nh];
                }
            });
        }
    }
}

impl Document {
    /// 作品をまるごと`k`倍にする。
    pub fn scale(&mut self, k: f64) {
        for s in &mut self.screens {
            s.pos = s.pos.map(|v| (v as f64 * k).round() as i32);
            s.scale(k);
        }
    }
}
