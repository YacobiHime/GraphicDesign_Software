//! 小さな部品を拡大して見せる時の、細かく描き直した絵。作業の窓で見せるだけで、書き出す絵は変わらない。

use std::sync::Arc;

use gd_core::{Document, Id, Screen, work::PieceKind};
use gd_render::{Renderer, Scene};
use gd_text::Fonts;

use crate::{state::Tab, tiles::Tiles};

/// 細かく描く絵の、一番大きな辺
const MOST: u32 = 2400;

pub struct Fine {
    renderer: Renderer,
    /// 画面、倍率、作品の描き直しの回数
    of: (Id, u32, u64),
    pub scene: Scene,
    pub tiles: Tiles,
}
impl Fine {
    pub fn k(&self) -> u32 {
        self.of.1
    }
}

/// 何倍で描くか。1なら、ふつうの絵のままでよい。
fn times(s: &Screen, zoom: f64) -> u32 {
    let most = MOST / s.width.max(s.height).max(1);
    let want = if zoom > 2.2 {
        4
    } else if zoom > 1.1 {
        2
    } else {
        1
    };
    if most >= want {
        want
    } else if most >= 2 {
        2
    } else {
        1
    }
}

impl Tab {
    /// 今、何倍に細かく描いて見せているか。
    pub fn sharp_times(&self) -> u32 {
        self.fine.as_ref().map_or(1, Fine::k)
    }
    /// 見せている細かい絵の画素。検査で使う。
    pub fn sharp_pixels(&self) -> Option<Vec<u8>> {
        self.fine.as_ref().map(|f| f.scene.flatten())
    }
    /// 部品を1つだけ大きく見せている時に、細かい絵を用意する。
    pub fn sharpen(&mut self, fonts: &Arc<Fonts>) {
        let plain = |s: &&Screen| {
            let mut crisp = false;
            s.layers.iter().for_each(|l| l.visit(&mut |l| crisp |= l.crisp));
            s.piece.is_some_and(|k| k != PieceKind::Dots) && !crisp
        };
        let s = self.doc.screen(self.screen).filter(|_| self.solo && !self.bare && self.renderer.ghost.is_none()).filter(plain);
        let Some((s, k)) = s.map(|s| (s, times(s, self.view.zoom))).filter(|k| k.1 > 1) else {
            self.fine = None;
            return;
        };
        let of = (s.id, k, self.drawn_times);
        if self.fine.as_ref().is_some_and(|f| f.of == of) {
            return;
        }
        let mut one = Document { assets: self.doc.assets.clone(), screens: vec![s.clone()], ..Document::new("", 1, 1, None) };
        one.scale(k as f64);
        // 大きさも画面も同じなら、前の絵を使い回して、変わった所だけを作る
        let old = self.fine.take().filter(|f| (f.of.0, f.of.1) == (of.0, of.1));
        let (mut renderer, mut tiles, was) = match old {
            Some(f) => (f.renderer, f.tiles, Some(f.scene)),
            None => (Renderer::new(fonts.clone()), Tiles::default(), None),
        };
        let scene = renderer.scenes(&one).remove(0);
        if let Some(was) = was {
            tiles.invalidate(s.id, scene.changed(&was));
        }
        self.fine = Some(Fine { renderer, of, scene, tiles });
    }
}
