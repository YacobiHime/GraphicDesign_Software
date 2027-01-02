//! レイヤーを画素にして重ねる。画面表示と書き出しは、必ず同じここを通る。
//!
//! 1. レイヤーごとに、効果まで含めた画素（`Raster`）を作って取っておく
//! 2. 必要な範囲だけを`Scene`で重ねる
//!
//! 色はsRGBの値のまま混ぜる。sai2とPhotoshopの標準の見え方に合わせるため。

mod arrange;
mod blend;
mod diorama;
mod effects;
mod finish;
mod leaf;
mod nib;
mod paint;
mod pop;
mod process;
mod puppet;
mod raster;
mod region;
mod scene;
mod soften;
mod trim;
mod warp;

use std::{collections::HashMap, sync::Arc};

use gd_core::{
    Asset, BlendMode, Cells, Color, Content, Document, Effects, Finish, FinishKind, Id, Layer, Part, Text, Xf,
    kurbo::{Affine, Point, Rect},
};
use gd_text::{Fonts, Layout};
use rayon::prelude::*;

pub use arrange::{Flaw, FlawKind};
pub use diorama::{Diorama, Scrap, flake_sprite};
use finish::{Glow, Ready, Source};
use leaf::Veil;
pub use leaf::{Tone, nine_patch, shape_patches, text_patches};
pub use nib::nib_mask;
pub use paint::{tile_path, tile_picture};
pub use pop::pop_out;
pub use puppet::{Finding, Grade, Puppet, Sprite, puppet_scale, shrink_sprite};
pub use raster::{Pyramid, Raster};
pub use region::{erase_region, hide_region};
use scene::Baked;
pub use scene::{Scene, TILE};
pub use trim::Patch;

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
    crisp: bool,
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
    glows: HashMap<Id, Glowing>,
    /// すりガラスの形
    panes: HashMap<Id, Pane>,
}

/// すりガラスにする形。塗りが透けていても、形の中の全部に効く。
struct Pane {
    content: Content,
    xf: Xf,
    hide: Arc<Pyramid<1>>,
    at: [i32; 2],
}

/// 仕上げの、下の絵をぼかした物。
struct Glowing {
    /// ぼかす前の、下の絵
    under: Scene,
    /// ぼかし方に効く値だけを残した設定
    finish: Finish,
    source: Source,
    glow: Arc<Glow>,
}

/// 画面の、どこを組み立てているか。
#[derive(Clone)]
struct Stage {
    w: u32,
    h: u32,
    background: Option<Color>,
    /// 外側の、もう重ねた物。中だけで重ねるフォルダでは空
    under: Vec<scene::Node>,
    /// 中だけで重ねるフォルダの外も含めた、下にある物と画面の色。線の色に使う
    below: Vec<scene::Node>,
    paper: Option<Color>,
    /// 外側のフォルダが、全部見えているか
    seen: bool,
    /// 中だけで重ねるフォルダの中か。すりガラスは、その外で先に済ませてある
    inside: bool,
}

impl Renderer {
    pub fn new(fonts: Arc<Fonts>) -> Self {
        Renderer {
            fonts,
            ghost: None,
            leaves: HashMap::new(),
            layouts: HashMap::new(),
            assets: HashMap::new(),
            masks: HashMap::new(),
            wholes: HashMap::new(),
            glows: HashMap::new(),
            panes: HashMap::new(),
        }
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
            Content::Finish(_) => None,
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
        let popped = pop_out(doc);
        let doc = popped.as_ref().unwrap_or(doc);
        let faint = self.faint(doc);
        let doc = faint.as_ref().unwrap_or(doc);
        let mut leaves: Vec<&Layer> = vec![];
        let mut alive = vec![];
        fn walk<'a>(list: &'a [Layer], leaves: &mut Vec<&'a Layer>, alive: &mut Vec<Id>) {
            for l in list {
                alive.push(l.id);
                match &l.content {
                    Content::Folder(f) => walk(&f.children, leaves, alive),
                    Content::Finish(_) => {}
                    _ => leaves.push(l),
                }
            }
        }
        doc.screens.iter().for_each(|s| walk(&s.layers, &mut leaves, &mut alive));
        self.leaves.retain(|id, _| alive.contains(id));
        self.layouts.retain(|id, _| alive.contains(id));
        self.masks.retain(|id, _| alive.contains(id));
        self.wholes.retain(|id, _| alive.contains(id));
        self.glows.retain(|id, _| alive.contains(id));
        self.panes.retain(|id, _| alive.contains(id));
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
                    crisp: key.crisp,
                    before: old.and_then(|o| o.paint.as_ref()),
                    drawn: old.filter(|o| o.key.xf == key.xf && !key.crisp && !o.key.effects.has_edge() && o.key.effects.blur <= 0.0).map(|o| &*o.raster),
                });
                (id, Leaf { key, raster: d.raster, offset: d.at, paint: d.paint })
            })
            .collect();
        self.leaves.extend(done);
        doc.screens
            .iter()
            .map(|s| {
                let stage = Stage { w: s.width, h: s.height, background: s.background, under: vec![], below: vec![], paper: s.background, seen: true, inside: false };
                if s.wrap {
                    let nodes = self.wrapped(doc, &s.layers, &stage);
                    return Scene { width: s.width, height: s.height, background: s.background, nodes };
                }
                Scene { width: s.width, height: s.height, background: s.background, nodes: self.nodes(doc, &s.layers, [0, 0], &stage) }
            })
            .collect()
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
        Key { content: l.content.clone(), effects, xf, asset, source: l.asset(), veil, crisp: l.crisp }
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
        let whole = if l.floats() { [c[4].floor(), c[5].floor()] } else { [0.0; 2] };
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
        let r = if l.finish().is_some() {
            // 仕上げは、画面の全体に掛かる
            doc.place(l.id).and_then(|p| doc.screen(p.screen)).map(|s| Rect::new(0.0, 0.0, s.width as f64, s.height as f64) - gd_core::kurbo::Vec2::new(whole[0], whole[1]))
        } else if l.is_folder() {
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

    /// くり返す模様の1ます。はみ出した分を、周りの8ますから持ってくる。
    fn wrapped(&mut self, doc: &Document, list: &[Layer], stage: &Stage) -> Vec<scene::Node> {
        let mut out: Vec<scene::Node> = vec![];
        let mut i = 0;
        while i < list.len() {
            // 切り抜きの組は、離さずに写す
            let n = 1 + list[i + 1..].iter().take_while(|l| l.clip).count();
            let run = &list[i..i + n];
            i += n;
            let mut wide = false;
            run[0].visit(&mut |l| wide |= l.finish().is_some());
            let stage = Stage { under: stage.under.iter().chain(&out).cloned().collect(), ..stage.clone() };
            if wide {
                out.extend(self.nodes(doc, run, [0, 0], &stage));
                continue;
            }
            for (x, y) in (-1..=1).flat_map(|y| (-1..=1).map(move |x| (x * stage.w as i32, y * stage.h as i32))) {
                let nodes = self.nodes(doc, run, [x, y], &stage);
                let seen = Scene { width: stage.w, height: stage.h, background: None, nodes: nodes.clone() };
                if seen.bounds().is_some_and(|b| b[0] < stage.w as i32 && b[1] < stage.h as i32 && b[2] > 0 && b[3] > 0) {
                    out.extend(nodes);
                }
            }
        }
        out
    }

    /// すりガラスの形`l`の後ろをぼかす仕上げ。
    fn pane(&mut self, l: &Layer, at: [i32; 2], out: &[scene::Node], stage: &Stage) -> Option<scene::Node> {
        let size = l.effects.glass.filter(|g| *g > 0.0 && l.visible && !l.clip)?;
        let (xf, whole) = Self::split(l);
        let asset = matches!(l.content, Content::Image { .. } | Content::Paint { .. });
        let content = match &l.content {
            Content::Shape(s) => Content::Shape(gd_core::Shape { fill: gd_core::Fill::Solid(Color::BLACK), ..s.clone() }),
            _ => l.content.clone(),
        };
        if self.panes.get(&l.id).is_none_or(|p| p.content != content || p.xf != xf) {
            let (raster, d) = if asset {
                let f = self.leaves.get(&l.id)?;
                (f.raster.clone(), f.offset)
            } else {
                let layout = if let Content::Text(t) = &content { Some(self.layout(l.id, t)) } else { None };
                let none = Effects::default();
                let job =
                    leaf::Job { content: &content, fx: &none, xf: &xf, asset: None, source: None, layout: layout.as_deref(), veil: None, crisp: false, before: None, drawn: None };
                let d = leaf::render(job);
                (d.raster, d.at)
            };
            let a = raster.area();
            let hide: Vec<u8> = raster.pixels().chunks_exact(4).map(|p| 255 - p[3]).collect();
            let cells = Cells::from_flat(255, a[0], a[1], raster.width(), raster.height(), &hide);
            self.panes.insert(l.id, Pane { content, xf, hide: Arc::new(Pyramid::new(Arc::new(cells), None)), at: d });
        }
        let p = self.panes.get(&l.id)?;
        let veil = Veil { px: p.hide.clone(), x: (at[0] + whole[0] + p.at[0]) as f32, y: (at[1] + whole[1] + p.at[1]) as f32 };
        let f = Finish { size, power: 1.0, ..Finish::new(FinishKind::Blur) };
        let l = Layer::new(l.id, Content::Finish(f.clone()));
        let glow = if process::wants_under(&f.tidy()) && stage.seen { self.glow(&l, &f, out, stage) } else { None };
        Some(scene::Node::new(&l, scene::Body::Finish(Arc::new(Ready::new(&f, stage.w, stage.h, glow))), Some(veil), None, None))
    }
    /// すりガラスの後ろのぼけを、ふつうの仕上げのレイヤーに置き換える。ほかの形式で書き出す前に使う。
    pub fn frost(&mut self, doc: &mut Document, screen: usize) {
        if !doc.screens[screen].layers.iter().any(glassy) {
            return;
        }
        let stage = Stage { w: doc.screens[screen].width, h: doc.screens[screen].height, under: vec![], paper: None, seen: false, inside: false, background: None, below: vec![] };
        // 絵のすりガラスに使う画素を、先に作っておく
        self.scenes(doc);
        let mut next = Id::MAX / 2 + 4096;
        let mut list = std::mem::take(&mut doc.screens[screen].layers);
        self.frosted(&mut list, [0, 0], &stage, &mut next);
        doc.screens[screen].layers = list;
    }
    fn frosted(&mut self, list: &mut Vec<Layer>, at: [i32; 2], stage: &Stage, next: &mut Id) {
        let mut i = 0;
        while i < list.len() {
            let through = list[i].is_folder() && list[i].blend == BlendMode::PassThrough && list[i].part().is_none() && !list[i].clip;
            if through {
                let d = shift(&list[i]);
                let c = list[i].children_mut().map(std::mem::take);
                if let Some(mut c) = c {
                    self.frosted(&mut c, [at[0] + d[0], at[1] + d[1]], stage, next);
                    list[i].children_mut().into_iter().for_each(|x| *x = std::mem::take(&mut c));
                }
            } else if glassy(&list[i]) {
                let mut panes = vec![];
                self.panes_in(&list[i], at, &mut panes, stage);
                let mut sizes = vec![];
                list[i].visit(&mut |l| sizes.extend(l.effects.glass.filter(|g| *g > 0.0).map(|g| (l.id, g))));
                for p in panes {
                    let (Some(v), Some(&(_, size))) = (&p.veil, sizes.iter().find(|s| s.0 == p.id)) else { continue };
                    *next += 1;
                    let f = Finish { size, power: 1.0, ..Finish::new(FinishKind::Blur) };
                    let mask = gd_core::Mask { hide: v.px.full().clone(), at: gd_core::kurbo::Affine::translate(((v.x - at[0] as f32) as f64, (v.y - at[1] as f32) as f64)) };
                    list.insert(i, Layer { name: "すりガラスのぼけ".into(), mask: Some(mask), ..Layer::new(*next, Content::Finish(f)) });
                    i += 1;
                }
                list[i].visit_mut(&mut |l| l.effects.glass = None);
            }
            i += 1;
        }
    }
    /// `l`の中にある、すりガラスの全部。
    fn panes_in(&mut self, l: &Layer, at: [i32; 2], out: &mut Vec<scene::Node>, stage: &Stage) {
        if !l.visible {
            return;
        }
        if !l.is_folder() {
            let p = self.pane(l, at, out, stage);
            return out.extend(p);
        }
        let d = shift(l);
        for c in l.children() {
            self.panes_in(c, [at[0] + d[0], at[1] + d[1]], out, stage);
        }
    }

    fn nodes(&mut self, doc: &Document, list: &[Layer], at: [i32; 2], stage: &Stage) -> Vec<scene::Node> {
        let mut out: Vec<scene::Node> = vec![];
        let flat = unfold(list);
        let list = flat.as_deref().unwrap_or(list);
        for (i, l) in list.iter().enumerate() {
            let edge = l.effects.has_edge();
            let veil = self.veil(doc, l);
            if let Content::Finish(f) = &l.content {
                let glow = if process::wants_under(&f.tidy()) && l.visible && stage.seen { self.glow(l, f, &out, stage) } else { None };
                let body = scene::Body::Finish(Arc::new(Ready::new(f, stage.w, stage.h, glow)));
                out.push(scene::Node::new(l, body, veil.map(|v| v.moved(at)), None, self.ghost));
                continue;
            }
            if !l.is_folder() {
                if !stage.inside && l.effects.glass.is_some() {
                    self.panes_in(l, at, &mut out, stage);
                }
                let whole = Self::split(l).1;
                let at = [at[0] + whole[0], at[1] + whole[1]];
                let Some(leaf) = self.leaves.get(&l.id) else { continue };
                let body = scene::Body::Leaf { raster: leaf.raster.clone(), x: at[0] + leaf.offset[0], y: at[1] + leaf.offset[1] };
                out.push(scene::Node::new(l, body, veil.filter(|_| !edge).map(|v| v.moved(at)), None, self.ghost));
                continue;
            }
            let d = shift(l);
            let from = at;
            let at = [at[0] + d[0], at[1] + d[1]];
            let own = l.blend != BlendMode::PassThrough || scene::stands_alone(l) || l.clip || list.get(i + 1).is_some_and(|c| c.clip);
            // 中だけで重ねるフォルダの中からは後ろが見えないので、置く前に、後ろをぼかしておく
            if own && !stage.inside && glassy(l) {
                self.panes_in(l, from, &mut out, stage);
            }
            let mut inner =
                Stage { inside: stage.inside || own, under: vec![], below: vec![], seen: stage.seen && l.visible, background: stage.background.filter(|_| !own), ..*stage };
            // 下の絵をぼかす仕上げが中にある時だけ、下の物を渡す
            if blurs(l) {
                if !own {
                    inner.under = stage.under.iter().chain(&out).cloned().collect();
                }
                inner.below = stage.below.iter().chain(&out).cloned().collect();
            }
            let children = self.nodes(doc, l.children(), at, &inner);
            let veil = veil.map(|v| v.moved(at));
            let baked = (edge || l.effects.blur > 0.0).then(|| self.whole(l, &children, veil.clone().filter(|_| edge)));
            out.push(scene::Node::new(l, scene::Body::Group(children), veil.filter(|_| !edge), baked, self.ghost));
        }
        out
    }

    /// 仕上げ`l`の下に重なった絵を、縮めてぼかす。下の絵が変わらなければ、前の結果を使う。
    fn glow(&mut self, l: &Layer, f: &Finish, out: &[scene::Node], stage: &Stage) -> Option<Arc<Glow>> {
        let base = scene::under_clip(out).filter(|_| l.clip);
        let all = |n: usize| stage.under.iter().chain(&out[..n]).cloned().collect();
        let (nodes, background) = match (f.kind, base) {
            // 線の下にある塗りの色を使う
            (FinishKind::Trace, Some(b)) => (stage.below.iter().chain(&out[..b]).cloned().collect(), stage.paper),
            (FinishKind::Trace, None) => return None,
            (_, Some(b)) => (scene::clip_scope(&out[b..]), None),
            (_, None) => (all(out.len()), stage.background),
        };
        let under = Scene { width: stage.w, height: stage.h, background, nodes };
        let bloom = f.kind == FinishKind::Bloom;
        let base = Finish::new(f.kind);
        let size = if process::wants_hint(f) { base.size } else { f.size };
        let finish = Finish { size, way: f.way, from: if bloom { f.from } else { 0.0 }, fill: if bloom { f.fill } else { base.fill }, ..base };
        let level = Source::level_for(&finish, stage.w, stage.h);
        let old = self.glows.get(&l.id).filter(|o| o.source.level == level && (o.under.width, o.under.height) == (stage.w, stage.h));
        let part = old.map(|o| under.changed(&o.under));
        if let (Some(o), Some(None)) = (old, part)
            && o.finish == finish
        {
            return Some(o.glow.clone());
        }
        let source = match (old, part) {
            (Some(o), Some(None)) => o.source.clone(),
            (o, r) => {
                let (w, h) = under.size_at(level);
                let px = under.small(level, o.zip(r.flatten()).map(|(o, r)| (&**o.source.px, r)));
                Source { level, w: w as usize, h: h as usize, px: Arc::new(px) }
            }
        };
        let since = old.filter(|o| o.finish == finish).zip(part.flatten()).map(|(o, r)| (&o.glow, r));
        let glow = Arc::new(source.glow(&finish, since));
        self.glows.insert(l.id, Glowing { under, finish, source, glow: glow.clone() });
        Some(glow)
    }

    /// 仕上げのレイヤーを、同じ見た目になる絵のレイヤーに置き換えた作品。仕上げを知らない形式で書き出す時に使う。
    /// 画面`screen`に仕上げがなければNone。
    pub fn settle(&mut self, doc: &Document, screen: usize) -> Option<Document> {
        let mut doc = doc.clone();
        spread(&mut doc.screens[screen].layers);
        let mut ids = vec![];
        doc.screens[screen].layers.iter().for_each(|l| l.visit(&mut |l| ids.extend(l.finish().map(|_| l.id))));
        if ids.is_empty() {
            return None;
        }
        let scene = self.scenes(&doc).swap_remove(screen);
        let out = printed(&doc, &scene, &ids);
        // 影のように薄い所へ絵を重ねると、その分だけ濃くなる。目立つ時は、下の絵で切り抜く形にする
        let want = scene.flatten();
        let plain = far(&want, &self.scenes(&out).swap_remove(screen).flatten());
        if plain <= want.len() / 4 / 1000 {
            return Some(out);
        }
        let alone = doc.screens[screen].background.is_none();
        nest(&mut doc.screens[screen].layers, alone, &mut doc.next_id);
        let scene = self.scenes(&doc).swap_remove(screen);
        let nested = printed(&doc, &scene, &ids);
        let better = far(&want, &self.scenes(&nested).swap_remove(screen).flatten()) < plain;
        Some(if better { nested } else { out })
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

/// 仕上げのレイヤー`ids`を、`scene`で見えている色の絵に置き換える。
fn printed(doc: &Document, scene: &Scene, ids: &[Id]) -> Document {
    let mut out = doc.clone();
    for &id in ids {
        // 隠してある物は、空の絵にする
        let shown = doc.layer(id).is_some_and(|l| l.visible);
        let swap = scene.swapped(id).filter(|_| shown);
        let swaps = swap.is_some();
        let px = swap.or_else(|| scene.coat(id)).filter(|_| shown);
        let name = doc.layer(id).map(|l| doc.layer_name(l)).unwrap_or_default();
        let asset = px.map(|px| {
            let a = out.new_id();
            out.assets.insert(
                a,
                Arc::new(Asset { name: name.clone(), width: scene.width, height: scene.height, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(px) }),
            );
            a
        });
        if let Some(l) = out.layer_mut(id) {
            l.content = asset.map_or_else(|| Content::Paint { px: Arc::default() }, |asset| Content::Image { asset, nine: None });
            (l.name, l.xf, l.effects) = (name, Xf::default(), Effects::default());
        }
        if swaps {
            lay_over(&mut out, id);
        }
    }
    out
}

/// 下の絵ごと1枚にした`id`だけが見えるようにする。下の物は消さずに隠す。
fn lay_over(doc: &mut Document, id: Id) {
    /// 背景まで含めて重なる所なら、trueを返す
    fn walk(list: &mut [Layer], id: Id) -> Option<bool> {
        let i = list.iter().position(|l| l.id == id || l.children().iter().any(|c| has(c, id)))?;
        if list[i].id != id {
            let next = list.get(i + 1).is_some_and(|c| c.clip);
            let own = list[i].blend != BlendMode::PassThrough || scene::stands_alone(&list[i]) || list[i].clip || next;
            let open = walk(list[i].children_mut()?, id)? && !own;
            if open {
                list[..i].iter_mut().for_each(|l| l.visible = false);
            }
            return Some(open);
        }
        let base = if list[i].clip { list[..i].iter().rposition(|l| !l.clip).filter(|&b| list[b].finish().is_none()) } else { None };
        list[base.unwrap_or(0)..i].iter_mut().for_each(|l| l.visible = false);
        let (blend, opacity, fill) = base.map_or((BlendMode::Normal, 1.0, 1.0), |b| (list[b].blend, list[b].opacity, list[b].fill));
        let l = &mut list[i];
        (l.blend, l.opacity, l.fill, l.clip, l.mask) = (if blend == BlendMode::PassThrough { BlendMode::Normal } else { blend }, opacity, fill, false, None);
        Some(base.is_none())
    }
    fn has(l: &Layer, id: Id) -> bool {
        l.id == id || l.children().iter().any(|c| has(c, id))
    }
    for s in &mut doc.screens {
        if walk(&mut s.layers, id) == Some(true) {
            s.background = None;
        }
    }
}

/// 白の上に置いた時に、はっきり違って見える画素の数。
fn far(a: &[u8], b: &[u8]) -> usize {
    let on_white = |p: &[u8], i: usize| (p[i] as i32 * p[3] as i32 + 255 * (255 - p[3] as i32)) / 255;
    a.par_chunks(1 << 16)
        .zip(b.par_chunks(1 << 16))
        .map(|(a, b)| a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| (0..3).any(|i| (on_white(p, i) - on_white(q, i)).abs() > 5)).count())
        .sum()
}

/// 仕上げより下の物をフォルダにまとめ、仕上げをそこへクリッピングする。濃さが下の絵と同じに保たれる。
/// `alone`は、この並びが、外の絵と混ざらずに重なるか。
fn nest(list: &mut Vec<Layer>, alone: bool, next: &mut Id) {
    for l in list.iter_mut() {
        let alone = l.blend != BlendMode::PassThrough || scene::stands_alone(l);
        if let Some(c) = l.children_mut() {
            nest(c, alone, next);
        }
    }
    let finish = |l: &Layer| l.visible && !l.clip && l.finish().is_some();
    if !alone || !list.iter().any(finish) {
        return;
    }
    let mut out: Vec<Layer> = vec![];
    // すぐ下が、まとめたフォルダと、そこへクリッピングした仕上げだけか
    let mut ready = false;
    for mut l in std::mem::take(list) {
        if finish(&l) && !out.is_empty() {
            if !ready {
                let mut f = Layer::new(*next, Content::Folder(gd_core::Folder { open: false, ..gd_core::Folder::new(std::mem::take(&mut out)) }));
                (f.name, f.blend) = ("仕上げの下の絵".into(), BlendMode::Normal);
                *next += 1;
                out.push(f);
            }
            l.clip = true;
            ready = true;
        } else {
            ready &= l.clip;
        }
        out.push(l);
    }
    *list = out;
}

/// クリッピングした「通過」のフォルダに仕上げが入っている時は、中の物を1つずつクリッピングした物とみなす。
/// フォルダの中だけで重ねると、掛ける相手がなくなってしまう。
fn unfold(list: &[Layer]) -> Option<Vec<Layer>> {
    let loose = |l: &Layer| {
        let bare = l.clip && l.is_folder() && l.blend == BlendMode::PassThrough && !scene::stands_alone(l);
        bare && l
            .children()
            .iter()
            .any(|c| !c.clip && (c.finish().is_some() || c.is_folder() && c.blend == BlendMode::PassThrough && unfold(&[Layer { clip: true, ..c.clone() }]).is_some()))
    };
    if !list.iter().any(loose) {
        return None;
    }
    let mut out = vec![];
    for l in list {
        if !loose(l) {
            out.push(l.clone());
            continue;
        }
        for c in l.children() {
            let mut c = c.clone();
            (c.clip, c.visible, c.opacity) = (true, c.visible && l.visible, c.opacity * l.opacity);
            if c.floats() && c.mask.is_none() {
                c.mask.clone_from(&l.mask);
            }
            out.push(c);
        }
    }
    Some(unfold(&out).unwrap_or(out))
}
/// `unfold`を、フォルダの中まで行う。
fn spread(list: &mut Vec<Layer>) {
    if let Some(l) = unfold(list) {
        *list = l;
    }
    list.iter_mut().filter_map(Layer::children_mut).for_each(spread);
}

fn glassy(l: &Layer) -> bool {
    let mut any = false;
    l.visit(&mut |l| any |= l.effects.glass.is_some());
    any
}

/// 下の絵をぼかす仕上げが、中にあるか。
fn blurs(l: &Layer) -> bool {
    let mut any = false;
    l.visit(&mut |l| any |= l.effects.glass.is_some() || l.finish().is_some_and(|f| process::wants_under(&f.tidy())));
    any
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
