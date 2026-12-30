//! レイヤーを1枚ずつ、画面での位置のまま画素にする。

use std::sync::Arc;

use gd_core::{
    BlendMode, Color, Content, Document, Fill, Folder, Id, Layer, Mask, Shape, Xf,
    kurbo::{Point, Rect},
};
use gd_render::Renderer;
use gd_text::Fonts;

use crate::cut::trim;

pub(crate) struct Spot {
    /// 画面の左上から数えた範囲 [左, 上, 右, 下]
    pub rect: [i32; 4],
    /// アルファを掛けていないRGBA8
    pub pixels: Vec<u8>,
}

impl Spot {
    pub fn size(&self) -> (u32, u32) {
        ((self.rect[2] - self.rect[0]) as u32, (self.rect[3] - self.rect[1]) as u32)
    }
}

pub(crate) struct Baker {
    pub r: Renderer,
    work: Document,
}

pub(crate) fn meet(a: [i32; 4], b: [i32; 4]) -> Option<[i32; 4]> {
    let r = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    (r[0] < r[2] && r[1] < r[3]).then_some(r)
}

impl Baker {
    pub fn new(doc: &Document, fonts: &Arc<Fonts>) -> Self {
        let mut work = Document::new("", 1, 1, None);
        work.assets.clone_from(&doc.assets);
        Baker { r: Renderer::new(fonts.clone()), work }
    }

    /// `l`だけを描く。不透明度と合成モードは、重ねる側で掛けるので入れない。何も見えなければNone。
    pub fn bake(&mut self, l: &Layer, area: [i32; 4]) -> Option<Spot> {
        let blend = if l.blend == BlendMode::PassThrough { l.blend } else { BlendMode::Normal };
        let l = Layer { visible: true, clip: false, opacity: 1.0, fill: 1.0, blend, ..l.clone() };
        self.work.screens[0].layers = vec![l];
        let scene = self.r.scenes(&self.work).remove(0);
        let rough = meet(scene.bounds()?, area)?;
        let px = scene.cut(rough);
        let rect = trim(&px, rough)?;
        if rect == rough {
            return Some(Spot { rect, pixels: px });
        }
        let wide = (rough[2] - rough[0]) as usize * 4;
        let (from, to) = ((rect[0] - rough[0]) as usize * 4, (rect[2] - rough[0]) as usize * 4);
        let rows = (rect[1] - rough[1]) as usize..(rect[3] - rough[1]) as usize;
        Some(Spot { rect, pixels: rows.flat_map(|y| px[y * wide + from..y * wide + to].iter().copied()).collect() })
    }

    /// `l`のマスクで、どれだけ見えているか。`rect`の画素ごとに、0で隠れ、255で見える。
    pub fn seen(&mut self, l: &Layer, rect: [i32; 4]) -> Option<Vec<u8>> {
        let mask = Mask { hide: l.mask.as_ref()?.hide.clone(), at: l.mask_affine()? };
        let (w, h) = ((rect[2] - rect[0]) as f64, (rect[3] - rect[1]) as f64);
        let mut cover = Layer::new(Id::MAX - 1, Content::Shape(Shape { w, h, fill: Fill::Solid(Color::WHITE), ..Default::default() }));
        cover.xf = Xf::at(rect[0] as f64, rect[1] as f64);
        // フォルダのマスクは画面座標なので、どのレイヤーのマスクもそのまま使える
        let mut folder = Layer::new(Id::MAX - 2, Content::Folder(Folder::new(vec![cover])));
        folder.mask = Some(mask);
        self.work.screens[0].layers = vec![folder];
        Some(self.r.scenes(&self.work).remove(0).cut(rect).chunks_exact(4).map(|p| p[3]).collect())
    }

    /// 効果のはみ出しまで含めた、見える範囲。少し大きめに見積もる。
    pub fn reach(&mut self, doc: &Document, l: &Layer) -> Option<Rect> {
        let b = if l.is_folder() {
            l.children().iter().filter(|c| c.visible).filter_map(|c| self.reach(doc, c)).reduce(|a, b| a.union(b))?
        } else {
            let more = if let Content::Text(t) = &l.content { t.size * 0.5 } else { 1.0 };
            // マスクで欠けた箱ではなく、中身の全部を入れる
            self.r.bounds(doc, &Layer { mask: None, ..l.clone() })?.inflate(more, more)
        };
        let fx = &l.effects;
        let out = b.inflate(fx.stroke_width() + 1.0, fx.stroke_width() + 1.0);
        let shadow = fx.shadow.map(|s| (out + Point::new(s.dx, s.dy).to_vec2()).inflate(s.blur * 1.6, s.blur * 1.6));
        let glow = fx.glow.map(|g| out.inflate(g.blur * 1.6, g.blur * 1.6));
        let all = [shadow, glow].into_iter().flatten().fold(out, |a, b| a.union(b));
        Some(all.inflate(fx.blur * 1.6, fx.blur * 1.6))
    }
}
