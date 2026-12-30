//! レイヤーを画素にして重ねる。画面表示と書き出しは、必ず同じここを通る。
//!
//! 1. レイヤーごとに、効果まで含めた画素（`Raster`）を作って取っておく
//! 2. 必要な範囲だけを`Scene`で重ねる
//!
//! 色はsRGBの値のまま混ぜる。sai2とPhotoshopの標準の見え方に合わせるため。

mod blend;
mod effects;
mod leaf;
mod raster;
mod scene;

use std::{collections::HashMap, sync::Arc};

use gd_core::{
    Asset, Content, Document, Effects, Id, Layer, Part, Screen, Text, Xf,
    kurbo::{Point, Rect},
};
use gd_text::{Fonts, Layout};
use rayon::prelude::*;

pub use leaf::nine_patch;
pub use raster::Raster;
pub use scene::{Scene, TILE};

/// 描いた結果が変わらない限り同じになる鍵。整数ぶんの移動は含めない。
#[derive(Clone, PartialEq)]
struct Key {
    content: Content,
    effects: Effects,
    xf: Xf,
    asset: Option<Arc<Asset>>,
}

struct Leaf {
    key: Key,
    raster: Arc<Raster>,
    /// 整数ぶんの位置からのずれ
    offset: [i32; 2],
}

/// 部品の状態による、画素単位のずれ。
pub fn shift(l: &Layer) -> [i32; 2] {
    l.part().and_then(Part::shown).map_or([0, 0], |k| [k.dx.round() as i32, k.dy.round() as i32])
}

pub struct Renderer {
    pub fonts: Arc<Fonts>,
    leaves: HashMap<Id, Leaf>,
    layouts: HashMap<Id, (Text, Arc<Layout>)>,
    /// 置いた絵そのもの。縮小版も一緒に使い回す
    assets: HashMap<Id, (Arc<Asset>, Arc<Raster>)>,
}

impl Renderer {
    pub fn new(fonts: Arc<Fonts>) -> Self {
        Renderer { fonts, leaves: HashMap::new(), layouts: HashMap::new(), assets: HashMap::new() }
    }

    /// 文字の配置。変わっていなければ前の結果を返す。
    pub fn layout(&mut self, id: Id, t: &Text) -> Arc<Layout> {
        if let Some((old, l)) = self.layouts.get(&id)
            && old == t
        {
            return l.clone();
        }
        let l = Arc::new(gd_text::layout(&self.fonts, t));
        self.layouts.insert(id, (t.clone(), l.clone()));
        l
    }

    /// 物の箱（局所座標）。フォルダにはない。
    pub fn local_box(&mut self, doc: &Document, l: &Layer) -> Option<Rect> {
        match &l.content {
            Content::Image { asset, nine } => doc.assets.get(asset).map(|a| match nine {
                Some(n) => Rect::from_origin_size(a.rect().origin(), (n.width as f64, n.height as f64)),
                None => a.rect(),
            }),
            Content::Text(t) => {
                let b = self.layout(l.id, t).bounds;
                // 空の文字でも選べる幅を残す
                let m = t.size * 0.1;
                Some(if b.width() < m {
                    b.inflate(m / 2.0, 0.0)
                } else if b.height() < m {
                    b.inflate(0.0, m / 2.0)
                } else {
                    b
                })
            }
            Content::Shape(s) => Some(Rect::new(0.0, 0.0, s.w, s.h)),
            Content::Folder(_) => None,
        }
    }

    /// 画面座標での、傾きを含めた外枠。フォルダは中身をまとめた範囲。
    pub fn bounds(&mut self, doc: &Document, l: &Layer) -> Option<Rect> {
        if let Some(b) = self.local_box(doc, l) {
            return Some(l.xf.affine().transform_rect_bbox(b));
        }
        l.children().iter().filter_map(|c| self.bounds(doc, c)).reduce(|a, b| a.union(b))
    }

    /// 作品の全部の画面を、重ねられる状態にする。変わったレイヤーだけを描き直す。
    pub fn scenes(&mut self, doc: &Document) -> Vec<Scene> {
        let mut todo: Vec<(Id, Key, [i32; 2], Option<Arc<Layout>>)> = vec![];
        let mut alive = vec![];
        for s in &doc.screens {
            for l in &s.layers {
                l.visit(&mut |l| {
                    if l.is_folder() {
                        return;
                    }
                    alive.push(l.id);
                    let (key, _) = self.key(doc, l);
                    if self.leaves.get(&l.id).is_none_or(|old| old.key != key) {
                        let layout = if let Content::Text(t) = &l.content { Some(self.layout(l.id, t)) } else { None };
                        todo.push((l.id, key, [0, 0], layout));
                    }
                });
            }
        }
        self.leaves.retain(|id, _| alive.contains(id));
        self.layouts.retain(|id, _| alive.contains(id));
        self.assets.retain(|id, _| doc.assets.contains_key(id));
        for (id, a) in &doc.assets {
            if self.assets.get(id).is_none_or(|(old, _)| old != a) {
                self.assets.insert(*id, (a.clone(), Arc::new(Raster::shared(a.width, a.height, a.pixels.clone()))));
            }
        }
        let assets = &self.assets;
        let done: Vec<(Id, Leaf)> = todo
            .into_par_iter()
            .map(|(id, key, _, layout)| {
                let src = if let Content::Image { asset, .. } = key.content { assets.get(&asset).map(|a| a.1.clone()) } else { None };
                let (raster, offset) = leaf::render(&key.content, &key.effects, &key.xf, key.asset.as_deref(), src, layout.as_deref());
                (id, Leaf { key, raster, offset })
            })
            .collect();
        self.leaves.extend(done);
        doc.screens.iter().map(|s| self.scene(doc, s)).collect()
    }

    fn key(&self, doc: &Document, l: &Layer) -> (Key, [i32; 2]) {
        let mut xf = l.xf;
        // 拡大も回転もしていない絵は、にじまないよう画素の位置に合わせる
        if matches!(l.content, Content::Image { .. }) && xf.rot == 0.0 && xf.sx == 1.0 && xf.sy == 1.0 {
            (xf.x, xf.y) = (xf.x.round(), xf.y.round());
        }
        let whole = [xf.x.floor(), xf.y.floor()];
        xf.x -= whole[0];
        xf.y -= whole[1];
        let asset = if let Content::Image { asset, .. } = l.content { doc.assets.get(&asset).cloned() } else { None };
        (Key { content: l.content.clone(), effects: l.effects.clone(), xf, asset }, whole.map(|v| v as i32))
    }

    fn scene(&self, doc: &Document, s: &Screen) -> Scene {
        Scene { width: s.width, height: s.height, background: s.background, nodes: self.nodes(doc, &s.layers, [0, 0]) }
    }
    fn nodes(&self, doc: &Document, list: &[Layer], at: [i32; 2]) -> Vec<scene::Node> {
        list.iter()
            .filter_map(|l| {
                let body = if l.is_folder() {
                    let d = shift(l);
                    scene::Body::Group(self.nodes(doc, l.children(), [at[0] + d[0], at[1] + d[1]]))
                } else {
                    let (_, whole) = self.key(doc, l);
                    let leaf = self.leaves.get(&l.id)?;
                    scene::Body::Leaf { raster: leaf.raster.clone(), x: at[0] + whole[0] + leaf.offset[0], y: at[1] + whole[1] + leaf.offset[1] }
                };
                Some(scene::Node::new(l, body))
            })
            .collect()
    }

    /// レイヤーの見本に使う画素と、その左上の位置。
    pub fn raster(&self, doc: &Document, l: &Layer) -> Option<(Arc<Raster>, [i32; 2])> {
        let leaf = self.leaves.get(&l.id)?;
        let (_, whole) = self.key(doc, l);
        Some((leaf.raster.clone(), [whole[0] + leaf.offset[0], whole[1] + leaf.offset[1]]))
    }

    /// 押した場所に、このレイヤーがあるか。絵は透明な所を素通しする。
    pub fn hit(&mut self, doc: &Document, l: &Layer, p: Point) -> bool {
        if let Content::Text(_) = l.content {
            // 文字は、字の隙間でも選べるようにする
            return self.local_box(doc, l).is_some_and(|b| b.contains(l.xf.affine().inverse() * p));
        }
        self.raster(doc, l).is_some_and(|(r, [x, y])| r.alpha(p.x.floor() as i64 - x as i64, p.y.floor() as i64 - y as i64) > 8)
    }
}
