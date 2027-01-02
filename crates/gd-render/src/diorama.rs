//! 動くイベントCGを描く。1枚絵を層ごとの絵に分け、曲げて、カメラから見た姿に重ねる。

use std::sync::Arc;

use gd_core::{
    Lens,
    kurbo::{Point, Vec2},
    *,
};
use gd_text::Fonts;
use rayon::prelude::*;

use crate::{
    Renderer,
    puppet::{Baker, Cloth as Weft, Piece, bytes, stretch},
};

/// 層になっている絵1枚。
struct Sheet {
    asset: Id,
    px: Vec<[f32; 4]>,
    cloth: Cloth,
}
/// 舞う物の、手前か奥の一組。
struct Drift {
    layer: Id,
    asset: Id,
    fall: usize,
    front: bool,
    /// 大きい順に、半分ずつ縮めた絵
    px: Vec<(Vec<[f32; 4]>, usize)>,
}

/// 動かせる状態にした1枚絵。
pub struct Diorama {
    doc: Document,
    sheets: Vec<Sheet>,
    drifts: Vec<Drift>,
    /// 縮めた大きさに合わせた設定
    pub cg: Cg,
    renderer: Renderer,
    pub scale: f64,
    pub art: [f64; 2],
}

/// 書き出しに使う、絵1枚。
pub enum Scrap<'a> {
    Flat { flat: &'a Flat, px: &'a [[f32; 4]] },
    Fall { layer: Id, fall: usize, front: bool },
}

/// 舞う物の絵の、一辺の画素の数
const SPRITE: usize = 64;

/// 舞う物の絵。アルファを掛けたRGBA。
pub fn flake_sprite(kind: FallKind, color: [u8; 3]) -> (Vec<[f32; 4]>, usize) {
    let n = SPRITE;
    let c = color.map(|v| v as f64 / 255.0);
    let edge = |d: f64| (0.5 - d * n as f64 / 2.0).clamp(0.0, 1.0);
    let px = (0..n * n)
        .map(|i| {
            let (x, y) = (((i % n) as f64 + 0.5) / n as f64 * 2.0 - 1.0, ((i / n) as f64 + 0.5) / n as f64 * 2.0 - 1.0);
            let r = x.hypot(y);
            let (a, light) = match kind {
                FallKind::Petal => {
                    // 付け根が細く、先に切れ込みのある桜の花びら
                    let t = ((0.94 - y) / 1.86).clamp(0.0, 1.0);
                    let half = 0.68 * t.powf(0.62) * (1.0 - t.powi(6)).max(0.0).sqrt();
                    let notch = 0.24 - (y + 0.92) - x.abs() * 1.5;
                    let side = ((x.abs() - half) * 0.8).max(y.abs() - 0.94).max(notch * 0.6);
                    (edge(side), 0.22 * t - 0.14 * (-(x * x) / 0.006).exp() * (1.0 - t))
                }
                FallKind::Snow => ((1.0 - r).clamp(0.0, 1.0).powf(0.7) * edge(r - 0.95), 0.0),
                FallKind::Dust => ((-(r * r) / 0.10).exp() * (1.0 - r).clamp(0.0, 1.0).sqrt(), 0.2 * (-(r * r) / 0.02).exp()),
                FallKind::Twinkle => {
                    let ray = |a: f64, b: f64| (0.030 / (b.abs() + 0.030)).powf(1.7) * (1.0 - a.abs()).clamp(0.0, 1.0).powi(2);
                    let v = ray(x, y) + ray(y, x) + 0.9 * (-(r * r) / 0.018).exp();
                    (v.min(1.0), 0.5 * (-(r * r) / 0.02).exp())
                }
            };
            let (a, k) = (a as f32, light);
            let m = |v: f64| ((v + (if k > 0.0 { 1.0 - v } else { v }) * k).clamp(0.0, 1.0) as f32) * a;
            [m(c[0]), m(c[1]), m(c[2]), a]
        })
        .collect();
    (px, n)
}
fn halves(kind: FallKind, color: [u8; 3]) -> Vec<(Vec<[f32; 4]>, usize)> {
    let mut out = vec![flake_sprite(kind, color)];
    while let Some((px, n)) = out.last().filter(|l| l.1 > 8) {
        let m = n / 2;
        let at = |x: usize, y: usize| px[y * n + x];
        let small = (0..m * m).map(|i| {
            let (x, y) = (i % m * 2, i / m * 2);
            let q = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
            std::array::from_fn(|k| q.iter().map(|c| c[k]).sum::<f32>() / 4.0)
        });
        out.push((small.collect(), m));
    }
    out
}

impl Diorama {
    /// `screen`の絵を、縦横`scale`倍（1以下）で用意する。
    pub fn new(doc: &Document, screen: Id, scale: f64, fonts: Arc<Fonts>) -> Option<Diorama> {
        Self::make(doc, screen, scale, fonts, false)
    }
    /// Webのゲームへ書き出すための物。絵の全体に掛ける仕上げは、層ごとに焼き込む。
    pub fn for_web(doc: &Document, screen: Id, scale: f64, fonts: Arc<Fonts>) -> Option<Diorama> {
        Self::make(doc, screen, scale, fonts, true)
    }
    fn make(doc: &Document, screen: Id, scale: f64, fonts: Arc<Fonts>, web: bool) -> Option<Diorama> {
        let scale = scale.clamp(0.01, 1.0);
        let s = doc.screen(screen)?;
        let whole = doc.cg_of(screen);
        let mut out = Document { next_id: doc.next_id, screens: vec![Screen { pos: [0, 0], layers: vec![], print: None, ..s.clone() }], assets: Default::default() };
        let hidden = whole.folds.iter().filter_map(|f| f.show).collect();
        let mut baker = Baker {
            apart: doc.apart(&whole),
            hidden,
            doc,
            renderer: Renderer::new(fonts.clone()),
            scale,
            size: [s.width as i32, s.height as i32],
            pieces: vec![],
            over: vec![],
            web,
            out: &mut out,
        };
        let layers = baker.list(&s.layers, None, &vec![]);
        let pieces = baker.pieces;
        let size = |v: u32| ((v as f64 * scale).round() as u32).max(1);
        let sc = &mut out.screens[0];
        (sc.width, sc.height, sc.layers) = (size(s.width), size(s.height), layers);
        let art = [sc.width as f64, sc.height as f64];
        let flat = |p: &Piece| Flat { layer: p.layer, at: p.part.at, w: p.part.w, h: p.part.h, ..Default::default() };
        let sheets = pieces.into_iter().map(|p| Sheet { asset: p.asset, cloth: Cloth::new(flat(&p), &Cg::default()), px: p.px }).collect();
        let mut d = Diorama { doc: out, sheets, drifts: vec![], cg: Cg::default(), renderer: Renderer::new(fonts), scale, art };
        d.revise(doc, screen);
        Some(d)
    }
    /// 奥行き、揺れ、舞う物などの設定だけを入れ替える。分けてあるレイヤーが同じなら、絵を用意し直さずに済む。
    pub fn revise(&mut self, doc: &Document, screen: Id) {
        let whole = doc.cg_of(screen);
        let cg = whole.scaled(self.scale);
        let lines: Vec<Vec<Id>> = self.sheets.iter().map(|s| doc.lineage(s.cloth.flat.layer)).collect();
        let on = |line: &[Id], ids: &[u64]| ids.iter().any(|i| line.contains(i));
        // 閉じる所ごとの、一番上の絵。まつげは、目の一番上に描いてある
        let top: Vec<Option<usize>> = cg.folds.iter().map(|f| lines.iter().rposition(|l| on(l, &f.layers))).collect();
        for (n, (s, line)) in self.sheets.iter_mut().zip(&lines).enumerate() {
            let pick = |f: &dyn Fn(usize) -> bool, n: usize| (0..n).filter(|i| f(*i)).collect::<Vec<_>>();
            let old = &s.cloth.flat;
            let mut flat = Flat {
                layer: old.layer,
                at: old.at,
                w: old.w,
                h: old.h,
                depth: doc.depth_of(&whole, old.layer),
                sways: pick(&|i| on(line, &cg.sways[i].layers), cg.sways.len()),
                folds: pick(&|i| on(line, &cg.folds[i].layers), cg.folds.len()),
                shown: cg.folds.iter().position(|f| f.show.is_some_and(|s| line.contains(&s))),
                ..Default::default()
            };
            flat.unders = flat.folds.iter().copied().filter(|i| top[*i] != Some(n)).collect();
            flat.weave(&cg);
            s.cloth = Cloth::new(flat, &cg);
        }
        for d in std::mem::take(&mut self.drifts) {
            self.doc.remove(d.layer);
            self.doc.assets.remove(&d.asset);
        }
        // 奥の舞う物は、人物のすぐ後ろに挟む
        let people: Vec<Id> = doc.planes(screen).into_iter().filter(|i| doc.depth_of(&whole, *i) > -0.1).collect();
        for (fall, f) in cg.falls.iter().enumerate() {
            for front in [false, true] {
                if f.many(front) == 0 {
                    continue;
                }
                let (layer, asset) = (self.doc.new_id(), self.doc.new_id());
                let mut l = Layer::new(layer, Content::Image { asset, nine: None });
                l.name = f.kind.name().into();
                if f.kind.shines() {
                    l.blend = BlendMode::Screen;
                }
                let list = &mut self.doc.screens[0].layers;
                if front || !people.iter().any(|i| put_before(list, *i, &l)) {
                    list.push(l);
                }
                // 絵がないと描く側が困るので、空の絵を入れておく
                self.doc.assets.insert(asset, Arc::new(picture(vec![0; 4], 1, 1, [0, 0])));
                self.drifts.push(Drift { layer, asset, fall, front, px: halves(f.kind, f.color) });
            }
        }
        self.cg = cg;
    }
    /// 何も描いていない絵か。
    pub fn is_empty(&self) -> bool {
        self.sheets.is_empty()
    }
    pub fn background(&self) -> Option<Color> {
        self.doc.screens[0].background
    }
    /// 重なり方。
    pub fn layers(&self) -> &[Layer] {
        &self.doc.screens[0].layers
    }
    pub fn scraps(&self) -> impl Iterator<Item = (Id, Scrap<'_>)> {
        let flat = self.sheets.iter().map(|s| (s.cloth.flat.layer, Scrap::Flat { flat: &s.cloth.flat, px: &s.px }));
        flat.chain(self.drifts.iter().map(|d| (d.layer, Scrap::Fall { layer: d.layer, fall: d.fall, front: d.front })))
    }
    /// その場所に描いてある層。手前から順に並ぶ。座標は縮めた後の絵の物。
    pub fn at(&self, p: Point) -> Vec<Id> {
        let on = |s: &&Sheet| {
            let f = &s.cloth.flat;
            let (x, y) = (p.x.floor() as i64 - f.at[0] as i64, p.y.floor() as i64 - f.at[1] as i64);
            f.shown.is_none() && x >= 0 && y >= 0 && (x as usize) < f.w && (y as usize) < f.h && s.px[y as usize * f.w + x as usize][3] > 0.2
        };
        self.sheets.iter().rev().filter(on).map(|s| s.cloth.flat.layer).collect()
    }

    /// 1コマを、`view`の範囲が`size`の大きさになるように描く。アルファを掛けていないRGBA。
    pub fn draw(&mut self, f: &CgFrame, view: View, size: (u32, u32)) -> Vec<u8> {
        let lens = Lens::new(&self.cg, f, view, self.art);
        let k = size.0 as f64 / view.size[0];
        let to = |p: &mut Point| *p = Point::new(p.x * k, p.y * k);
        let cg = &self.cg;
        let flats: Vec<Option<Asset>> = self
            .sheets
            .par_iter()
            .map(|s| {
                s.cloth.seen(f).then(|| {
                    let mut pts = s.cloth.points(cg, f, &lens);
                    pts.iter_mut().for_each(to);
                    let g = &s.cloth.flat;
                    let (xs, ys): (Vec<f64>, Vec<f64>) = (g.xs.iter().map(|v| *v as f64).collect(), g.ys.iter().map(|v| *v as f64).collect());
                    let (px, w, h, at) = stretch(&Weft { px: &s.px, w: g.w, h: g.h }, &xs, &ys, &pts, size);
                    picture(px, w, h, at)
                })
            })
            .collect();
        let art = self.art;
        let falls: Vec<Option<Asset>> = self
            .drifts
            .par_iter()
            .map(|d| {
                let (fall, pale) = (&cg.falls[d.fall], f.fade.get(d.fall).copied().unwrap_or(1.0));
                let (w, h) = (size.0 as usize, size.1 as usize);
                let mut out = vec![[0f32; 4]; if pale > 0.0 { w * h } else { 0 }];
                for i in 0..if pale > 0.0 { fall.many(d.front) } else { 0 } {
                    let mut q = fall.flake(i, d.front, art, f, &lens);
                    q.at.iter_mut().for_each(to);
                    place(&mut out, w, h, &q, &d.px, pale);
                }
                (pale > 0.0).then(|| picture(bytes(&out), size.0, size.1, [0, 0]))
            })
            .collect();
        (self.doc.screens[0].width, self.doc.screens[0].height) = size;
        let list = self.sheets.iter().map(|s| (s.cloth.flat.layer, s.asset)).zip(flats).chain(self.drifts.iter().map(|d| (d.layer, d.asset)).zip(falls));
        for ((layer, asset), pic) in list {
            self.doc.layer_mut(layer).into_iter().for_each(|l| l.visible = pic.is_some());
            if let Some(p) = pic {
                self.doc.assets.insert(asset, Arc::new(p));
            }
        }
        self.renderer.scenes(&self.doc).remove(0).flatten()
    }
    /// 動かさない時の、絵の全体。
    pub fn still(&self) -> (CgFrame, View) {
        let f = CgFrame { fade: vec![0.0; self.cg.falls.len()], shut: vec![0.0; self.cg.folds.len()], ..Default::default() };
        (f, View { mid: [self.art[0] / 2.0, self.art[1] / 2.0], size: self.art })
    }
}

/// `id`のレイヤーのすぐ下に入れる。見つからなければfalse。
fn put_before(list: &mut Vec<Layer>, id: Id, l: &Layer) -> bool {
    if let Some(i) = list.iter().position(|o| o.id == id) {
        list.insert(i, l.clone());
        return true;
    }
    list.iter_mut().any(|o| if let Content::Folder(f) = &mut o.content { put_before(&mut f.children, id, l) } else { false })
}

fn picture(px: Vec<u8>, width: u32, height: u32, origin: [i32; 2]) -> Asset {
    Asset { name: String::new(), width, height, origin, source: None, cut: None, warp: None, pixels: Arc::new(px) }
}

/// 舞う物1つを、上に重ねる。
fn place(out: &mut [[f32; 4]], w: usize, h: usize, q: &Flake, px: &[(Vec<[f32; 4]>, usize)], pale: f64) {
    let (ux, uy, mid) = ((q.at[1] - q.at[0]) / 2.0, (q.at[2] - q.at[0]) / 2.0, q.at[0].midpoint(q.at[3]));
    let det = ux.cross(uy);
    let alpha = (q.alpha * pale) as f32;
    if det.abs() < 1e-3 || alpha <= 0.0 {
        return;
    }
    // 出す大きさに近い絵を使う。縮めすぎると、ちらつく
    let wide = ux.hypot().max(uy.hypot()) * 2.0;
    let (img, n) = px.iter().rev().find(|p| p.1 as f64 >= wide).unwrap_or(&px[0]);
    let m = Vec2::new(ux.x.abs() + uy.x.abs(), ux.y.abs() + uy.y.abs());
    let lim = |v: f64, n: usize| v.clamp(0.0, n as f64) as usize;
    for y in lim((mid.y - m.y).floor(), h)..lim((mid.y + m.y).ceil(), h) {
        for x in lim((mid.x - m.x).floor(), w)..lim((mid.x + m.x).ceil(), w) {
            let d = Point::new(x as f64 + 0.5, y as f64 + 0.5) - mid;
            let (u, v) = (d.cross(uy) / det, ux.cross(d) / det);
            if u.abs() >= 1.0 || v.abs() >= 1.0 {
                continue;
            }
            let at = |t: f64| ((t + 1.0) / 2.0 * *n as f64 - 0.5).clamp(0.0, *n as f64 - 1.0);
            let (sx, sy) = (at(u), at(v));
            let (i, j) = (sx as usize, sy as usize);
            let (i1, j1, fx, fy) = ((i + 1).min(n - 1), (j + 1).min(n - 1), (sx - i as f64) as f32, (sy - j as f64) as f32);
            let c: [f32; 4] = std::array::from_fn(|k| {
                let a = img[j * n + i][k] * (1.0 - fx) + img[j * n + i1][k] * fx;
                let b = img[j1 * n + i][k] * (1.0 - fx) + img[j1 * n + i1][k] * fx;
                (a * (1.0 - fy) + b * fy) * alpha
            });
            let o = &mut out[y * w + x];
            (0..4).for_each(|k| o[k] = c[k] + o[k] * (1.0 - c[3]));
        }
    }
}
