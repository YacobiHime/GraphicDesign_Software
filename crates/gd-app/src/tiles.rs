//! キャンバスに貼る絵。256画素ずつに分け、見えている所の変わった分だけを作り直す。

use std::collections::HashMap;

use eframe::egui::{Color32, ColorImage, Context, Mesh, Painter, Pos2, Rect, TextureFilter, TextureHandle, TextureOptions, TextureWrapMode, pos2, vec2};
use gd_core::{
    Id, Screen,
    kurbo::{Point, Vec2},
};
use gd_render::{Scene, TILE};
use rayon::prelude::*;

use crate::state::View;

type Key = (Id, u32, u32, u32);

struct Tile {
    tex: TextureHandle,
    stale: bool,
    used: u64,
    /// 縮めて見せる時の、滑らかな描き方にしてあるか
    smooth: bool,
}

#[derive(Default)]
pub struct Tiles {
    map: HashMap<Key, Tile>,
    frame: u64,
    checker: Option<TextureHandle>,
}

/// 使っていないタイルも、少しの間は取っておく（表示を動かした時にすぐ出せる）
const KEEP: usize = 600;

impl Tiles {
    pub fn invalidate(&mut self, screen: Id, area: Option<[i32; 4]>) {
        let Some(a) = area.map(|a| a.map(i64::from)) else { return };
        for ((_, level, tx, ty), t) in self.map.iter_mut().filter(|(k, _)| k.0 == screen) {
            let size = (TILE as i64) << level;
            let (x, y) = (*tx as i64 * size, *ty as i64 * size);
            // 縮小した画素は隣の画素も混ざるので、その分だけ広く見る
            let m = 2i64 << level;
            t.stale |= a[0] < x + size + m && a[2] > x - m && a[1] < y + size + m && a[3] > y - m;
        }
    }

    pub fn begin(&mut self) {
        self.frame += 1;
    }
    pub fn end(&mut self) {
        if self.map.len() > KEEP {
            let mut ages: Vec<u64> = self.map.values().map(|t| t.used).collect();
            ages.sort_unstable();
            let limit = ages[ages.len() - KEEP].min(self.frame - 1);
            self.map.retain(|_, t| t.used > limit);
        }
    }

    pub fn draw(&mut self, ctx: &Context, painter: &Painter, view: &View, s: &Screen, shift: Vec2, scene: &Scene, k: u32) {
        let clip = painter.clip_rect();
        // `k`倍に細かく描いた絵は、その分だけ縮めて貼る
        let k = k as f64;
        let zoom = view.zoom / k;
        // 1画素より小さく縮む時は、先に縮めておいた絵を使う
        let level = (-zoom.log2()).floor().clamp(0.0, 12.0) as u32;
        let smooth = zoom < 1.0;
        let quad = |x: f64, y: f64, w: f64, h: f64| -> [Pos2; 4] {
            let o = s.origin() + shift;
            [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(|(x, y)| view.to_screen(Point::new(x, y) + o))
        };
        let seen = |q: &[Pos2; 4]| Rect::from_points(q).intersects(clip);
        if s.background.is_none_or(|c| c.0[3] < 255) {
            self.draw_checker(ctx, painter, quad(0.0, 0.0, s.width as f64, s.height as f64));
        }
        let (w, h) = scene.size_at(level);
        let unit = (1u32 << level) as f64 / k;
        let keys: Vec<(Key, [Pos2; 4])> = (0..h.div_ceil(TILE))
            .flat_map(|y| (0..w.div_ceil(TILE)).map(move |x| (x, y)))
            .map(|(x, y)| {
                let (px, py) = ((x * TILE) as f64 * unit, (y * TILE) as f64 * unit);
                let (tw, th) = ((w - x * TILE).min(TILE) as f64 * unit, (h - y * TILE).min(TILE) as f64 * unit);
                ((s.id, level, x, y), quad(px, py, tw, th))
            })
            .filter(|(_, q)| seen(q))
            .collect();
        let todo: Vec<Key> = keys.iter().map(|k| k.0).filter(|k| self.map.get(k).is_none_or(|t| t.stale || t.smooth != smooth)).collect();
        if !todo.is_empty() {
            scene.ready(level);
        }
        let made: Vec<(Key, ColorImage)> = todo
            .into_par_iter()
            .map(|k| {
                let (px, w, h) = scene.tile(k.1, k.2, k.3);
                (k, ColorImage::from_rgba_premultiplied([w, h], &px))
            })
            .collect();
        // 拡大した時は、画素の境目がはっきり見えるようにする
        // 縮めて見る時は、どちらも滑らかにする。わずかな縮小を「拡大」として扱う描き方があり、細い線の太さが途中で変わって見えるため
        let magnification = if smooth { TextureFilter::Linear } else { TextureFilter::Nearest };
        let options = TextureOptions { magnification, minification: TextureFilter::Linear, wrap_mode: TextureWrapMode::ClampToEdge, mipmap_mode: None };
        let frame = self.frame;
        for (k, img) in made {
            match self.map.get_mut(&k) {
                Some(t) if t.tex.resolution() == img.resolution() => {
                    t.tex.set(img, options);
                    (t.stale, t.smooth) = (false, smooth);
                }
                _ => drop(self.map.insert(k, Tile { tex: ctx.load_texture("tile", img, options), stale: false, used: frame, smooth })),
            }
        }
        for (k, q) in keys {
            let Some(t) = self.map.get_mut(&k) else { continue };
            t.used = frame;
            painter.add(image_mesh(t.tex.id(), q, [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)]));
        }
    }

    fn draw_checker(&mut self, ctx: &Context, painter: &Painter, q: [Pos2; 4]) {
        let tex = self.checker.get_or_insert_with(|| {
            let (a, b) = (Color32::from_gray(0xb9), Color32::from_gray(0x99));
            let img = ColorImage::new([2, 2], vec![a, b, b, a]);
            ctx.load_texture("checker", img, TextureOptions { wrap_mode: TextureWrapMode::Repeat, ..TextureOptions::NEAREST })
        });
        // 模様は画面に貼り付いたように見せる。拡大しても粗くならない
        let uv = q.map(|p| ((p - q[0]) / vec2(16.0, 16.0)).to_pos2());
        painter.add(image_mesh(tex.id(), q, uv));
    }
}

fn image_mesh(tex: eframe::egui::TextureId, q: [Pos2; 4], uv: [Pos2; 4]) -> Mesh {
    let mut m = Mesh::with_texture(tex);
    for (pos, uv) in q.into_iter().zip(uv) {
        m.vertices.push(eframe::epaint::Vertex { pos, uv, color: Color32::WHITE });
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    m
}
