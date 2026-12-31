//! レイヤーを画素にして重ねる。画面表示と書き出しは、必ず同じここを通る。
//!
//! 1. レイヤーごとに、効果まで含めた画素（`Raster`）を作って取っておく
//! 2. 必要な範囲だけを`Scene`で重ねる
//!
//! 色はsRGBの値のまま混ぜる。sai2とPhotoshopの標準の見え方に合わせるため。

mod blend;
mod effects;
mod leaf;
mod nib;
mod paint;
mod raster;
mod region;
mod scene;
mod soften;
mod warp;

use std::{collections::HashMap, sync::Arc};

use gd_core::{
    Asset, Cells, Content, Document, Effects, Id, Layer, Part, Text, Xf,
    kurbo::{Affine, Point, Rect},
};
use gd_text::{Fonts, Layout};
use rayon::prelude::*;

use leaf::Veil;
pub use leaf::{Tone, nine_patch};
pub use nib::nib_mask;
pub use paint::tile_path;
pub use raster::{Pyramid, Raster};
pub use region::{erase_region, hide_region};
use scene::Baked;
pub use scene::{Scene, TILE};

/// 描いた結果が変わらない限り同じになる鍵。整数ぶんの移動は含めない。
#[derive(Clone, PartialEq)]
struct Key {
    content: Content,
    effects: Effects,
    xf: Xf,
    asset: Option<Arc<Asset>>,
    /// `asset`の番号
    source: Option<Id>,
    /// 縁取りや影の形に効く時だけ
    veil: Option<Veil>,
}

struct Leaf {
    key: Key,
    raster: Arc<Raster>,
    /// 整数ぶんの位置からのずれ
    offset: [i32; 2],
    /// ブラシで描いた絵の、変形する前の画素
    paint: Option<Arc<Pyramid<4>>>,
}

/// 画面の画素に合わせ直したマスク。
struct Fitted {
    src: Arc<Pyramid<1>>,
    m: Affine,
    clip: [i32; 4],
    out: Arc<Pyramid<1>>,
}

/// 縁取りやぼかしのために、1枚にまとめたフォルダ。
struct Whole {
    nodes: Vec<scene::Node>,
    effects: Effects,
    veil: Option<Veil>,
    baked: Baked,
}

/// 部品の状態による、画素単位のずれ。
pub fn shift(l: &Layer) -> [i32; 2] {
    l.part().and_then(Part::shown).map_or([0, 0], |k| [k.dx.round() as i32, k.dy.round() as i32])
}

pub struct Renderer {
    pub fonts: Arc<Fonts>,
    /// マスクで隠した所を、薄く見せるレイヤー。隠した所を戻す間に使う
    pub ghost: Option<Id>,
    leaves: HashMap<Id, Leaf>,
    layouts: HashMap<Id, (Text, Arc<Layout>)>,
    /// 置いた絵そのもの。縮小版も一緒に使い回す
    assets: HashMap<Id, (Arc<Asset>, Arc<Raster>)>,
    masks: HashMap<Id, Fitted>,
    wholes: HashMap<Id, Whole>,
}

impl Renderer {
    pub fn new(fonts: Arc<Fonts>) -> Self {
        Renderer { fonts, ghost: None, leaves: HashMap::new(), layouts: HashMap::new(), assets: HashMap::new(), masks: HashMap::new(), wholes: HashMap::new() }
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

    /// 物の箱（局所座標）。フォルダと、何も描いていない絵にはない。
    pub fn local_box(&mut self, doc: &Document, l: &Layer) -> Option<Rect> {
        let b = self.content_box(doc, l)?;
        // 囲んだ所だけを残した物は、残した所を箱にする
        let window = window(l).map(|w| l.xf.affine().inverse().transform_rect_bbox(w));
        Some(window.map(|w| b.intersect(w)).filter(|r| r.area() > 0.0).unwrap_or(b))
    }
    fn content_box(&mut self, doc: &Document, l: &Layer) -> Option<Rect> {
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
            Content::Shape(s) => Some(s.rect()),
            Content::Paint { px } => px.ink().map(|[a, b, c, d]| Rect::new(a as f64, b as f64, c as f64, d as f64)),
            Content::Folder(_) => None,
        }
    }

    /// 画面座標での、傾きを含めた外枠。フォルダは中身をまとめた範囲。
    pub fn bounds(&mut self, doc: &Document, l: &Layer) -> Option<Rect> {
        if let Some(b) = self.local_box(doc, l) {
            return Some(l.xf.affine().transform_rect_bbox(b));
        }
        // クリッピングした物は、下地の外には見えないので数えない
        let mut base = false;
        let seen = l.children().iter().filter(|c| {
            let cut = c.clip && base;
            base |= !c.clip;
            !cut
        });
        let b = seen.filter_map(|c| self.bounds(doc, c)).reduce(|a, b| a.union(b))?;
        Some(window(l).map(|w| b.intersect(w)).filter(|r| r.area() > 0.0).unwrap_or(b))
    }

    /// 文字や図形の輪郭（画面座標、塗りつぶす所）。フォルダは、見えている中身を合わせた形。
    /// 絵のように、線の形で表せない物が入っていればNone。
    pub fn outline(&mut self, l: &Layer) -> Option<gd_core::kurbo::BezPath> {
        match &l.content {
            Content::Text(t) => Some(l.xf.affine() * self.layout(l.id, t).outline.clone()),
            Content::Shape(s) => Some(l.xf.affine() * s.outline()),
            Content::Folder(_) => {
                // クリッピングした物は、下地の形の外には出ない
                let mut base = false;
                let mut list = vec![];
                for c in l.children().iter().filter(|c| c.visible) {
                    if !(c.clip && base) {
                        list.push(self.outline(c)?);
                    }
                    base |= !c.clip;
                }
                if list.len() == 1 { list.pop() } else { gd_core::Join::Add.of(&list) }
            }
            _ => None,
        }
    }

    /// 縁取りなどのある物は、マスクした形に合わせて縁が付くので、薄くするだけでは元の姿が見えない。
    /// 代わりに、マスクする前の姿を下に薄く敷く。
    fn faint(&self, doc: &Document) -> Option<Document> {
        let id = self.ghost?;
        let l = doc.layer(id).filter(|l| l.mask.is_some() && l.effects.has_edge())?;
        let under = Layer { id: Id::MAX, mask: None, opacity: l.opacity * (1.0 - scene::GHOST as f64), ..l.clone() };
        let at = doc.place(id)?;
        let mut doc = doc.clone();
        doc.insert(at, under);
        Some(doc)
    }

    /// 作品の全部の画面を、重ねられる状態にする。変わったレイヤーだけを描き直す。
    pub fn scenes(&mut self, doc: &Document) -> Vec<Scene> {
        let faint = self.faint(doc);
        let doc = faint.as_ref().unwrap_or(doc);
        let mut leaves: Vec<&Layer> = vec![];
        let mut alive = vec![];
        fn walk<'a>(list: &'a [Layer], leaves: &mut Vec<&'a Layer>, alive: &mut Vec<Id>) {
            for l in list {
                alive.push(l.id);
                if l.is_folder() { walk(l.children(), leaves, alive) } else { leaves.push(l) }
            }
        }
        doc.screens.iter().for_each(|s| walk(&s.layers, &mut leaves, &mut alive));
        self.leaves.retain(|id, _| alive.contains(id));
        self.layouts.retain(|id, _| alive.contains(id));
        self.masks.retain(|id, _| alive.contains(id));
        self.wholes.retain(|id, _| alive.contains(id));
        self.assets.retain(|id, _| doc.assets.contains_key(id));
        for (id, a) in &doc.assets {
            if self.assets.get(id).is_none_or(|(old, _)| old != a) {
                self.assets.insert(*id, (a.clone(), Arc::new(Raster::shared(a.width, a.height, a.pixels.clone()))));
            }
        }
        let mut todo: Vec<(Id, Key, Option<Arc<Layout>>)> = vec![];
        for l in leaves {
            let key = self.key(doc, l);
            if self.leaves.get(&l.id).is_none_or(|old| old.key != key) {
                let layout = if let Content::Text(t) = &l.content { Some(self.layout(l.id, t)) } else { None };
                todo.push((l.id, key, layout));
            }
        }
        let (assets, leaves) = (&self.assets, &self.leaves);
        let done: Vec<(Id, Leaf)> = todo
            .into_par_iter()
            .map(|(id, key, layout)| {
                let old = leaves.get(&id);
                let d = leaf::render(leaf::Job {
                    content: &key.content,
                    fx: &key.effects,
                    xf: &key.xf,
                    asset: key.asset.as_deref(),
                    source: key.source.and_then(|a| assets.get(&a).map(|a| a.1.clone())),
                    layout: layout.as_deref(),
                    veil: key.veil.as_ref(),
                    before: old.and_then(|o| o.paint.as_ref()),
                    drawn: old.filter(|o| o.key.xf == key.xf && !o.key.effects.has_edge() && o.key.effects.blur <= 0.0).map(|o| &*o.raster),
                });
                (id, Leaf { key, raster: d.raster, offset: d.at, paint: d.paint })
            })
            .collect();
        self.leaves.extend(done);
        doc.screens.iter().map(|s| Scene { width: s.width, height: s.height, background: s.background, nodes: self.nodes(doc, &s.layers, [0, 0]) }).collect()
    }

    /// 端数だけにした位置と、整数ぶんの位置。
    fn split(l: &Layer) -> (Xf, [i32; 2]) {
        let mut xf = l.xf;
        // 拡大も回転もしていない絵は、にじまないよう画素の位置に合わせる
        if matches!(l.content, Content::Image { .. } | Content::Paint { .. }) && xf.rot == 0.0 && xf.sx == 1.0 && xf.sy == 1.0 {
            (xf.x, xf.y) = (xf.x.round(), xf.y.round());
        }
        let whole = [xf.x.floor(), xf.y.floor()];
        xf.x -= whole[0];
        xf.y -= whole[1];
        (xf, whole.map(|v| v as i32))
    }
    fn key(&mut self, doc: &Document, l: &Layer) -> Key {
        let (xf, _) = Self::split(l);
        let edge = l.effects.has_edge();
        let veil = if edge { self.veil(doc, l) } else { None };
        // 縁取りなどがなければ、色合いは重ねる時に掛けられるので、描き直さずに済む
        let effects = if edge { l.effects.clone() } else { Effects { blur: l.effects.blur, ..Default::default() } };
        let asset = l.asset().and_then(|a| doc.assets.get(&a).cloned());
        Key { content: l.content.clone(), effects, xf, asset, source: l.asset(), veil }
    }

    /// 画面の画素に合わせたマスク。位置は、レイヤーの整数ぶんの位置から数える（フォルダは画面座標）。
    fn veil(&mut self, doc: &Document, l: &Layer) -> Option<Veil> {
        let mask = l.mask.as_ref()?;
        let m = l.mask_affine_at(&Self::split(l).0)?;
        let old = self.masks.get(&l.id);
        let src = match old {
            Some(o) if o.src.full() == &mask.hide => o.src.clone(),
            o => Arc::new(Pyramid::new(mask.hide.clone(), o.map(|o| &*o.src))),
        };
        let c = m.as_coeffs();
        if (c[0] - 1.0).abs() < 1e-7 && c[1].abs() < 1e-7 && c[2].abs() < 1e-7 && (c[3] - 1.0).abs() < 1e-7 {
            // 小さな計算の誤差で、余計な混ぜ合わせをしない
            let near = |v: f64| if (v - v.round()).abs() < 1e-4 { v.round() } else { v } as f32;
            self.masks.insert(l.id, Fitted { src: src.clone(), m, clip: [0; 4], out: src.clone() });
            return Some(Veil { px: src, x: near(c[4]), y: near(c[5]) });
        }
        let whole = if l.is_folder() { [c[4].floor(), c[5].floor()] } else { [0.0; 2] };
        let at = Veil { px: src.clone(), x: whole[0] as f32, y: whole[1] as f32 };
        let m = Affine::translate((-whole[0], -whole[1])) * m;
        let clip = self.clip(doc, l, whole);
        let old = self.masks.get(&l.id).filter(|o| o.m == m && o.clip == clip);
        if let Some(o) = old
            && Arc::ptr_eq(&o.src, &src)
        {
            return Some(Veil { px: o.out.clone(), ..at });
        }
        let cells = warp::warp(&src, m, clip, old.map(|o| (&*o.src, &**o.out.full())));
        let out = Arc::new(Pyramid::new(Arc::new(cells), old.map(|o| &*o.out)));
        self.masks.insert(l.id, Fitted { src, m, clip, out: out.clone() });
        Some(Veil { px: out, ..at })
    }
    /// マスクが要る範囲。中身の外側まで作っても使わない。
    fn clip(&mut self, doc: &Document, l: &Layer, whole: [f64; 2]) -> [i32; 4] {
        let spread = 2.0 + l.effects.blur * 3.0;
        let r = if l.is_folder() {
            let mut b: Option<Rect> = None;
            for c in l.children() {
                let one = self.bounds(doc, c).map(|r| r.inflate(c.effects.stroke_width() + spread, c.effects.stroke_width() + spread));
                b = match (b, one) {
                    (Some(a), Some(c)) => Some(a.union(c)),
                    (a, c) => a.or(c),
                };
            }
            // 中を動かすたびに全部を作り直さないよう、粗く丸める
            b.map(|b| b - gd_core::kurbo::Vec2::new(whole[0], whole[1])).map(|b| {
                let (lo, hi) = (|v: f64| (v / 512.0).floor() * 512.0, |v: f64| (v / 512.0).ceil() * 512.0);
                Rect::new(lo(b.x0), lo(b.y0), hi(b.x1), hi(b.y1))
            })
        } else {
            // 文字は、箱から少しはみ出す字形がある
            let more = if let Content::Text(t) = &l.content { t.size * 0.5 } else { 0.0 };
            self.content_box(doc, l).map(|b| Self::split(l).0.affine().transform_rect_bbox(b.inflate(more, more)).inflate(spread, spread))
        };
        r.map_or([0; 4], |r| warp::reach(Affine::IDENTITY, [r.x0.floor() as i32, r.y0.floor() as i32, r.x1.ceil() as i32, r.y1.ceil() as i32], 1.0))
    }

    fn nodes(&mut self, doc: &Document, list: &[Layer], at: [i32; 2]) -> Vec<scene::Node> {
        list.iter()
            .filter_map(|l| {
                let edge = l.effects.has_edge();
                let veil = self.veil(doc, l);
                if !l.is_folder() {
                    let whole = Self::split(l).1;
                    let at = [at[0] + whole[0], at[1] + whole[1]];
                    let leaf = self.leaves.get(&l.id)?;
                    let body = scene::Body::Leaf { raster: leaf.raster.clone(), x: at[0] + leaf.offset[0], y: at[1] + leaf.offset[1] };
                    return Some(scene::Node::new(l, body, veil.filter(|_| !edge).map(|v| v.moved(at)), None, self.ghost));
                }
                let d = shift(l);
                let at = [at[0] + d[0], at[1] + d[1]];
                let children = self.nodes(doc, l.children(), at);
                let veil = veil.map(|v| v.moved(at));
                let baked = (edge || l.effects.blur > 0.0).then(|| self.whole(l, &children, veil.clone().filter(|_| edge)));
                Some(scene::Node::new(l, scene::Body::Group(children), veil.filter(|_| !edge), baked, self.ghost))
            })
            .collect()
    }

    /// フォルダを1枚の絵にして、縁取りやぼかしを付ける。中身ごと動かしただけなら、前の結果をずらして使う。
    fn whole(&mut self, l: &Layer, nodes: &[scene::Node], veil: Option<Veil>) -> Baked {
        let mut d = None;
        if let Some(o) = self.wholes.get(&l.id)
            && o.effects == l.effects
            && o.nodes.len() == nodes.len()
            && nodes.iter().zip(&o.nodes).all(|(a, b)| a.same_moved(b, &mut d))
            && scene::veil_moved(&veil, &o.veil, &mut d)
        {
            let d = d.unwrap_or_default();
            return Baked { raster: o.baked.raster.clone(), at: [o.baked.at[0] + d[0], o.baked.at[1] + d[1]] };
        }
        let scene = Scene { width: 1, height: 1, background: None, nodes: nodes.to_vec() };
        let fx = &l.effects;
        let (mut raster, mut at) = (Raster::new(0, 0, vec![]), [0, 0]);
        if let Some(b) = scene.bounds() {
            const MAX: i32 = 16384;
            let b = [b[0], b[1], b[2].min(b[0].saturating_add(MAX)), b[3].min(b[1].saturating_add(MAX))];
            (raster, at) = (Raster::new((b[2] - b[0]) as u32, (b[3] - b[1]) as u32, scene.cut(b)), [b[0], b[1]]);
            if fx.has_edge() {
                (raster, at) = leaf::with_edges(&raster, at, fx, veil.as_ref(), Tone::of(&fx.adjust, &fx.curves).as_ref());
            }
            if fx.blur > 0.0 && raster.width() > 0 {
                let (r, d) = soften::soften(&raster, fx.blur, true);
                (raster, at) = (r, [at[0] + d[0], at[1] + d[1]]);
            }
        }
        let baked = Baked { raster: Arc::new(raster), at };
        self.wholes.insert(l.id, Whole { nodes: nodes.to_vec(), effects: fx.clone(), veil, baked: baked.clone() });
        baked
    }

    /// レイヤーの見本に使う画素と、その左上の位置。
    pub fn raster(&self, l: &Layer) -> Option<(Arc<Raster>, [i32; 2])> {
        let leaf = self.leaves.get(&l.id)?;
        let whole = Self::split(l).1;
        Some((leaf.raster.clone(), [whole[0] + leaf.offset[0], whole[1] + leaf.offset[1]]))
    }

    /// 押した場所に、このレイヤーがあるか。絵は透明な所を素通しする。
    pub fn hit(&mut self, doc: &Document, l: &Layer, p: Point) -> bool {
        if self.hidden(l, p) {
            return false;
        }
        if let Content::Text(_) = l.content {
            // 文字は、字の隙間でも選べるようにする
            return self.local_box(doc, l).is_some_and(|b| b.contains(l.xf.affine().inverse() * p));
        }
        self.raster(l).is_some_and(|(r, [x, y])| r.alpha(p.x.floor() as i64 - x as i64, p.y.floor() as i64 - y as i64) > 8)
    }
    /// 押した場所が、マスクで隠れているか。
    pub fn hidden(&self, l: &Layer, p: Point) -> bool {
        let (Some(m), Some(at)) = (&l.mask, l.mask_affine()) else { return false };
        let q = at.inverse() * p;
        m.hide.get(q.x.floor() as i32, q.y.floor() as i32)[0] > 240
    }
}

/// 囲んだ所だけを残した物の、残した範囲（画面座標）。
fn window(l: &Layer) -> Option<Rect> {
    let hide: &Cells<1> = &l.mask.as_ref()?.hide;
    if hide.base() < 255 {
        return None;
    }
    let [a, b, c, d] = hide.ink().unwrap_or([0; 4]).map(f64::from);
    Some(l.mask_affine()?.transform_rect_bbox(Rect::new(a, b, c, d)))
}
