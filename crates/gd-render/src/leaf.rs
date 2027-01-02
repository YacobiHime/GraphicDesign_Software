//! 1レイヤーを、効果まで含めた画素にする。

use std::sync::Arc;

use gd_core::{
    Adjust, Asset, Cells, Chunk, Color, Content, Curves, Effects, Facets, Fill, Rough, RoughKind, Slice, Xf, curve_steps,
    kurbo::{Affine, BezPath, Point, Rect, Shape as _},
};
use gd_text::Layout;
use rayon::prelude::*;

use crate::{
    effects,
    paint::{Painter, unit},
    raster::{Pyramid, Raster},
    soften::soften,
    trim::{self, Patch},
    warp::{meet, reach, warp},
};

/// 1枚の画素の上限。これより大きい物は、はみ出した分を描かない
const MAX: f64 = 16384.0;

/// 画面に合わせたマスク。`(x, y)`は、マスクの原点の位置。
#[derive(Clone)]
pub struct Veil {
    pub px: Arc<Pyramid<1>>,
    pub x: f32,
    pub y: f32,
}

impl PartialEq for Veil {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.px, &o.px) && (self.x, self.y) == (o.x, o.y)
    }
}

impl Veil {
    pub fn moved(&self, d: [i32; 2]) -> Veil {
        Veil { px: self.px.clone(), x: self.x + d[0] as f32, y: self.y + d[1] as f32 }
    }
    /// 見えている所がこの範囲に限られるなら、その範囲。
    pub fn window(&self) -> Option<[i32; 4]> {
        let full = self.px.full();
        if full.base() < 255 {
            return None;
        }
        let i = full.ink().unwrap_or([0; 4]).map(|v| v as f32);
        Some([(i[0] + self.x).floor() as i32, (i[1] + self.y).floor() as i32, (i[2] + self.x).ceil() as i32, (i[3] + self.y).ceil() as i32])
    }
}

/// 1レイヤーを描くのに使う物。
pub struct Job<'a> {
    pub content: &'a Content,
    pub fx: &'a Effects,
    pub xf: &'a Xf,
    pub asset: Option<&'a Asset>,
    pub source: Option<Arc<Raster>>,
    pub layout: Option<&'a Layout>,
    /// 縁取りや影の形に効くマスク
    pub veil: Option<&'a Veil>,
    /// 画素の角を残して拡大する
    pub crisp: bool,
    /// ブラシで描いた絵の、前の画素
    pub before: Option<&'a Arc<Pyramid<4>>>,
    /// `before`を、同じ変形で描いた結果
    pub drawn: Option<&'a Raster>,
}

pub struct Done {
    pub raster: Arc<Raster>,
    /// 画素の原点の位置
    pub at: [i32; 2],
    /// ブラシで描いた絵の、変形する前の画素
    pub paint: Option<Arc<Pyramid<4>>>,
}

pub fn render(j: Job) -> Done {
    let (raster, at, paint) = body(&j).unwrap_or_else(|| (Arc::new(Raster::new(0, 0, vec![])), [0, 0], None));
    if j.fx.blur <= 0.0 || raster.width() == 0 {
        return Done { raster, at, paint };
    }
    let (soft, d) = soften(&raster, j.fx.blur, matches!(j.content, Content::Image { .. }));
    Done { raster: Arc::new(soft), at: [at[0] + d[0], at[1] + d[1]], paint }
}

type Drawn = (Arc<Raster>, [i32; 2], Option<Arc<Pyramid<4>>>);

fn body(j: &Job) -> Option<Drawn> {
    let m = j.xf.affine();
    let scale = m.determinant().abs().sqrt();
    let (fx, edge) = (j.fx, j.fx.has_edge());
    let tone = Tone::of(&fx.adjust, &fx.curves).filter(|_| edge);
    // 輪郭の分かる物は、縁取りもなめらかな線のまま作る。マスクで欠けた形は、画素から作るしかない
    let bare = Effects { facets: fx.facets.clone(), rough: fx.rough.filter(|r| !r.wears()), ..Default::default() };
    let lines = |path: &BezPath, tints: Option<Tints>, chunks: &dyn Fn(&Facets, &Rough) -> Vec<Patch>, local: Rect, fill: &Fill| {
        let fx = if j.veil.is_none() { fx } else { &bare };
        vector(path, tints, chunks, local, fill, j.asset.zip(j.source.as_deref()), fx, tone.as_ref(), m).map(|(r, at)| (r, at, None))
    };
    let (drawn, vector) = match j.content {
        Content::Image { nine, .. } => {
            let (a, src) = (j.asset?, j.source.clone()?);
            let drawn = match nine {
                Some(n) if a.width > 0 && a.height > 0 => {
                    let grown = Arc::new(nine_patch(&src, &n.slice, n.width, n.height));
                    // 効果と変形は、ふつうの絵と同じ道を通す
                    let a = Asset { width: n.width, height: n.height, pixels: Arc::default(), name: String::new(), source: None, cut: None, warp: None, ..*a };
                    placed(&a, grown, j.xf, m)
                }
                _ if j.crisp && !plain(j.xf) => blocky(&src, a.origin, m),
                _ => placed(a, src, j.xf, m),
            };
            ((drawn.0, drawn.1, None), false)
        }
        Content::Paint { px } => (painted(px, j, m)?, false),
        Content::Text(t) => {
            let l = j.layout?;
            (lines(&l.outline, l.tints(), &|f, r| text_patches(l, f, r, scale), l.bounds, &t.fill)?, true)
        }
        Content::Shape(s) => (lines(&s.outline(), None, &|f, r| shape_patches(&s.outline(), f, r, scale), s.rect(), &s.fill)?, true),
        // 仕上げは、重ねる時に計算する
        Content::Folder(_) | Content::Finish(_) => return None,
    };
    if !edge || (vector && j.veil.is_none()) {
        return Some(drawn);
    }
    let (r, at) = with_edges(&drawn.0, drawn.1, fx, j.veil, tone.as_ref().filter(|_| !vector));
    Some((Arc::new(r), at, drawn.2))
}

fn painted(px: &Arc<Cells<4>>, j: &Job, m: Affine) -> Option<Drawn> {
    let ink = px.ink()?;
    let src = match j.before {
        Some(b) if Arc::ptr_eq(b.full(), px) => b.clone(),
        b => Arc::new(Pyramid::new(px.clone(), b.map(|b| &**b))),
    };
    if j.xf.rot == 0.0 && j.xf.sx == 1.0 && j.xf.sy == 1.0 {
        // 拡大も回転もしていなければ、描いた画素をそのまま使う
        return Some((Arc::new(Raster::cells(src.clone())), [j.xf.x as i32, j.xf.y as i32], Some(src)));
    }
    let limit = MAX as i32;
    let small = |ink: [i32; 4]| {
        let r = reach(m, ink, 0.0);
        r[2] - r[0] <= limit && r[3] - r[1] <= limit
    };
    if j.crisp {
        let (r, at) = blocky(&Raster::cells(src.clone()), [0, 0], m);
        return Some((r, at, Some(src)));
    }
    const ALL: [i32; 4] = [i32::MIN / 4, i32::MIN / 4, i32::MAX / 4, i32::MAX / 4];
    let r = reach(m, ink, 0.0);
    let clip = if small(ink) { ALL } else { [r[0], r[1], r[2].min(r[0] + limit), r[3].min(r[1] + limit)] };
    // 前の結果も切り取っていない時だけ、続きから作れる
    let old = j.before.zip(j.drawn.and_then(Raster::pyramid)).filter(|(b, _)| clip == ALL && b.full().ink().is_some_and(small));
    let cells = warp(&src, m, clip, old.map(|(b, d)| (&**b, &**d.full())));
    Some((Arc::new(Raster::cells(Arc::new(Pyramid::new(Arc::new(cells), old.map(|o| o.1))))), [0, 0], Some(src)))
}

/// マスクで欠けさせ、色合いを変えてから、縁取り・影・光彩を付ける。
pub fn with_edges(r: &Raster, at: [i32; 2], fx: &Effects, veil: Option<&Veil>, tone: Option<&Tone>) -> (Raster, [i32; 2]) {
    let a = r.area();
    let full = [a[0] + at[0], a[1] + at[1], a[2] + at[0], a[3] + at[1]];
    let cut = veil.and_then(Veil::window).map_or(full, |w| meet(full, w));
    let (w, h) = ((cut[2] - cut[0]).max(0) as usize, (cut[3] - cut[1]).max(0) as usize);
    if w == 0 || h == 0 {
        return (Raster::new(0, 0, vec![]), [0, 0]);
    }
    let (src, wide) = (r.pixels(), r.width() as usize);
    let (dx, dy) = ((cut[0] - full[0]) as usize, (cut[1] - full[1]) as usize);
    let mut px = vec![0u8; w * h * 4];
    px.par_chunks_mut(w * 4).enumerate().for_each_init(
        || vec![0f32; w],
        |hide, (y, row)| {
            row.copy_from_slice(&src[((y + dy) * wide + dx) * 4..][..w * 4]);
            if let Some(v) = veil {
                v.px.row(0, cut[0] as f32 - v.x, (cut[1] + y as i32) as f32 - v.y, hide);
                row.chunks_exact_mut(4).zip(hide.iter()).for_each(|(p, h)| p[3] = (p[3] as f32 * (1.0 - h) + 0.5) as u8);
            }
            if let Some(t) = tone {
                row.chunks_exact_mut(4).filter(|p| p[3] > 0).for_each(|p| {
                    let v = t.apply([p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]);
                    (0..3).for_each(|i| p[i] = (v[i] * 255.0 + 0.5) as u8);
                });
            }
        },
    );
    edges(Raster::new(w as u32, h as u32, px), [cut[0], cut[1]], fx)
}

/// 影と光彩のために、絵の外側に要る余白 [左, 上, 右, 下]
fn margins(fx: &Effects) -> [f64; 4] {
    let mut m = [0.0f64; 4];
    if let Some(s) = fx.shadow {
        let b = s.blur.max(0.0) * 1.6 + 1.0;
        m = [b - s.dx, b - s.dy, b + s.dx, b + s.dy];
    }
    if let Some(g) = fx.glow {
        let b = g.blur.max(0.0) * 1.6 + 1.0;
        m = m.map(|v| v.max(b));
    }
    m.map(|v| v.max(0.0))
}

fn pixel_box(ink: Rect, fx: &Effects) -> Option<(i32, i32, u32, u32)> {
    let m = margins(fx);
    let r = Rect::new(ink.x0 - m[0], ink.y0 - m[1], ink.x1 + m[2], ink.y1 + m[3]).inflate(1.0, 1.0).expand();
    if !(r.width() >= 1.0 && r.height() >= 1.0 && r.x0.abs() < 1e8 && r.y0.abs() < 1e8) {
        return None;
    }
    Some((r.x0 as i32, r.y0 as i32, r.width().min(MAX) as u32, r.height().min(MAX) as u32))
}

/// 色を変えた文字。残りの形と、色ごとの形
type Tints = (BezPath, Vec<(Color, BezPath)>);

#[allow(clippy::too_many_arguments)]
fn vector(
    outline: &BezPath,
    tints: Option<Tints>,
    patches: &dyn Fn(&Facets, &Rough) -> Vec<Patch>,
    local: Rect,
    fill: &Fill,
    tile: Option<(&Asset, &Raster)>,
    fx: &Effects,
    tone: Option<&Tone>,
    m: Affine,
) -> Option<(Arc<Raster>, [i32; 2])> {
    if outline.elements().is_empty() {
        return None;
    }
    // 手で切った縁は、線のまま作る。縁取りや影も、切った形に付く
    let rough = fx.rough.unwrap_or(FLAT);
    let scale = m.determinant().abs().sqrt();
    let path = m * rough.cut(outline, scale);
    let steps = effects::steps(&fx.strokes);
    let grown: Vec<BezPath> = steps.iter().zip(&fx.strokes).map(|(&g, s)| if g > 0.0 { effects::outline(&path, g, s.corner) } else { BezPath::new() }).collect();
    let ink = grown.iter().filter(|p| !p.elements().is_empty()).fold(path.bounding_box(), |b, p| b.union(p.bounding_box()));
    let (x, y, w, h) = pixel_box(ink, fx)?;
    let shift = Affine::translate((-x as f64, -y as f64));
    let body = effects::coverage(&(shift * path), w, h);
    let tints = tints.map(|(rest, list)| {
        let cover = |p: BezPath| effects::coverage(&(shift * m * rough.cut(&p, scale)), w, h);
        (cover(rest), list.into_iter().map(|(c, p)| (unit(c), cover(p))).collect::<Vec<_>>())
    });
    let layers: Vec<Vec<u8>> = grown
        .into_par_iter()
        .map(|p| {
            let mut c = effects::coverage(&(shift * p), w, h);
            c.iter_mut().zip(&body).for_each(|(c, b)| *c = (*c).max(*b));
            c
        })
        .collect();
    let to_local = (shift * m).inverse();
    let skin = fx.facets.as_ref().map(|f| trim::skin(&patches(f, &rough), f, shift * m, w, h));
    let wear = fx.rough.filter(Rough::wears).map(|r| trim::wear(&r, trim::anchored(to_local), w, h));
    let paint = Painter::new(fill, local, to_local, tile);
    let paint = |i: usize| {
        let c = paint.at(i % w as usize, i / w as usize);
        // 文字の境目では、それぞれが占める広さの割合で混ぜる
        let c = tints.as_ref().map_or(c, |(rest, list)| {
            let all = list.iter().fold(rest[i] as f32, |a, l| a + l.1[i] as f32);
            if all <= 0.0 {
                return c;
            }
            let mut o = c.map(|v| v * rest[i] as f32 / all);
            list.iter().for_each(|(t, v)| (0..4).for_each(|j| o[j] += t[j] * v[i] as f32 / all));
            o
        });
        let c = skin.as_ref().map_or(c, |s| {
            let s = s[i];
            let all = s[3] + c[3] * (1.0 - s[3]);
            if all <= 0.0 { c } else { [0, 1, 2, 3].map(|j| if j == 3 { all } else { (s[j] + c[j] * c[3] * (1.0 - s[3])) / all }) }
        });
        tone.map_or(c, |t| {
            let [r, g, b] = t.apply([c[0], c[1], c[2]]);
            [r, g, b, c[3]]
        })
    };
    Some((Arc::new(compose(w, h, &body, layers, fx, matches!(fill, Fill::None) && fx.facets.is_none(), wear, paint)), [x, y]))
}

/// 何も切らない荒らし方
const FLAT: Rough = Rough { kind: RoughKind::Print, power: 0.0, size: 1.0, angle: 0.0, seed: 0 };

/// 文字ごとの塗り分け。その文字だけの色を付けた物は、塗り分けない。
pub fn text_patches(l: &Layout, f: &Facets, rough: &Rough, scale: f64) -> Vec<Patch> {
    let list: Vec<(BezPath, Vec<BezPath>)> =
        (l.pieces.iter().filter(|p| p.color.is_none())).map(|p| (rough.cut(&p.path, scale), p.parts.iter().map(|q| rough.cut(q, scale)).collect())).collect();
    patches(list, f)
}
pub fn shape_patches(outline: &BezPath, f: &Facets, rough: &Rough, scale: f64) -> Vec<Patch> {
    patches(vec![(rough.cut(outline, scale), vec![])], f)
}
fn patches(mut list: Vec<(BezPath, Vec<BezPath>)>, f: &Facets) -> Vec<Patch> {
    if f.whole && list.len() > 1 && (f.kind.has_count() || f.kind.has_angle()) {
        list = vec![(list.iter().flat_map(|p| p.0.elements().iter().copied()).collect(), vec![])];
    }
    let faces = f.faces(&list.iter().map(|(path, parts)| Chunk { path, parts }).collect::<Vec<_>>());
    list.into_iter().zip(faces).map(|(p, faces)| Patch { clip: p.0, faces }).collect()
}

/// 影・光彩・縁取り・中身を、下から順に重ねる。
fn compose(w: u32, h: u32, body: &[u8], strokes: Vec<Vec<u8>>, fx: &Effects, hollow: bool, wear: Option<Vec<f32>>, color: impl Fn(usize) -> [f32; 4] + Sync) -> Raster {
    let (wu, hu) = (w as usize, h as usize);
    let shape = strokes.last().map_or(body, |v| v);
    // かすれて消えた所は、影も落ちない
    let worn: Option<Vec<u8>> = wear.as_ref().map(|k| shape.iter().zip(k).map(|(s, k)| (*s as f32 * k + 0.5) as u8).collect());
    let shape = worn.as_deref().unwrap_or(shape);
    // 塗りなしの時は、縁取りの内側を抜く
    let ring: Vec<u8>;
    let shape = if hollow {
        ring = shape.iter().zip(body).map(|(s, b)| s.saturating_sub(*b)).collect();
        &ring[..]
    } else {
        shape
    };
    let inner = fx.inner.map(|s| (effects::blur(body, wu, hu, s.blur.max(0.0) / 2.0), s));
    let rim = fx.rim.map(|r| (effects::blur(body, wu, hu, r.blur.max(0.0) / 2.0), r, r.shift()));
    let lines = fx.inline.map(|l| (effects::distance(&body.iter().map(|c| 255 - c).collect::<Vec<_>>(), wu, hu, l.depth() + 2.0), l));
    let slope = fx.bevel.map(|b| (effects::slope(body, wu, hu, &b), b));
    let shadow = fx.shadow.map(|s| (effects::blur(shape, wu, hu, s.blur.max(0.0) / 2.0), s));
    let glow = fx.glow.map(|g| (effects::blur(shape, wu, hu, g.blur.max(0.0) / 2.0), g));
    let f = unit;
    // 塗りの色に、内側の影と縁の明暗を重ねる。塗りが透けていても、影と明暗は見える
    let inside = |i: usize, x: usize, y: usize| {
        let mut c = color(i);
        let mut lay = |s: [f32; 4], a: f32| {
            let a = (s[3] * a).clamp(0.0, 1.0);
            let all = a + c[3] * (1.0 - a);
            if a > 0.0 {
                (0..3).for_each(|j| c[j] = (s[j] * a + c[j] * c[3] * (1.0 - a)) / all);
                c[3] = all;
            }
        };
        if let Some((v, s)) = &inner {
            lay(f(s.color), (1.0 - shifted(v, wu, hu, x as f64 - s.dx, y as f64 - s.dy)) * s.opacity as f32);
        }
        if let Some((v, b)) = &slope {
            lay(f(if v[i] > 0.0 { b.light } else { b.shade }), v[i].abs() * b.power as f32);
        }
        if let Some((v, l)) = &lines {
            lay(f(l.color), l.at(v[i] as f64) as f32);
        }
        if let Some((v, r, d)) = &rim {
            lay(f(r.color), (1.0 - shifted(v, wu, hu, x as f64 - d[0], y as f64 - d[1])) * r.opacity as f32);
        }
        c
    };
    let mut px = vec![0u8; wu * hu * 4];
    px.par_chunks_mut(wu * 4).enumerate().for_each(|(y, row)| {
        for (x, o) in row.chunks_exact_mut(4).enumerate() {
            let i = y * wu + x;
            let mut c = [0.0f32; 4];
            let keep = wear.as_ref().map_or(1.0, |k| k[i]);
            let mut below = [0.0f32; 4];
            let over = |c: &mut [f32; 4], s: [f32; 4], a: f32| {
                let a = s[3] * a;
                if a > 0.0 {
                    (0..3).for_each(|j| c[j] = c[j] * (1.0 - a) + s[j] * a);
                    c[3] += a * (1.0 - c[3]);
                }
            };
            if let Some((v, s)) = &shadow {
                over(&mut below, f(s.color), shifted(v, wu, hu, x as f64 - s.dx, y as f64 - s.dy) * s.opacity as f32);
            }
            if let Some((v, g)) = &glow {
                over(&mut below, f(g.color), (v[i] * 2.0).min(1.0));
            }
            for (v, s) in strokes.iter().zip(&fx.strokes).rev() {
                let v = if hollow { v[i].saturating_sub(body[i]) } else { v[i] };
                over(&mut c, f(s.color), v as f32 / 255.0);
            }
            if body[i] > 0 {
                over(&mut c, inside(i, x, y), body[i] as f32 / 255.0);
            }
            let c: [f32; 4] = std::array::from_fn(|j| c[j] * keep + below[j] * (1.0 - c[3] * keep));
            if c[3] > 0.0 {
                (0..3).for_each(|j| o[j] = (c[j] / c[3] * 255.0 + 0.5).min(255.0) as u8);
                o[3] = (c[3] * 255.0 + 0.5).min(255.0) as u8;
            }
        }
    });
    Raster::new(w, h, px)
}

fn shifted(v: &[f32], w: usize, h: usize, x: f64, y: f64) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = ((x - xi) as f32, (y - yi) as f32);
    let at = |x: f64, y: f64| if x < 0.0 || y < 0.0 || x >= w as f64 || y >= h as f64 { 0.0 } else { v[y as usize * w + x as usize] };
    if fx == 0.0 && fy == 0.0 {
        return at(xi, yi);
    }
    let top = at(xi, yi) * (1.0 - fx) + at(xi + 1.0, yi) * fx;
    let bottom = at(xi, yi + 1.0) * (1.0 - fx) + at(xi + 1.0, yi + 1.0) * fx;
    top * (1.0 - fy) + bottom * fy
}

fn plain(xf: &Xf) -> bool {
    xf.rot == 0.0 && xf.sx == 1.0 && xf.sy == 1.0
}

/// 画素を、角のある四角のまま大きくする。`origin`は、画素の左上の位置。
fn blocky(src: &Raster, origin: [i32; 2], m: Affine) -> (Arc<Raster>, [i32; 2]) {
    let a = src.area();
    let m = m * Affine::translate((origin[0] as f64, origin[1] as f64));
    let r = m.transform_rect_bbox(Rect::new(a[0] as f64, a[1] as f64, a[2] as f64, a[3] as f64));
    let r = Rect::new(r.x0.round(), r.y0.round(), r.x1.round(), r.y1.round());
    let (w, h) = (r.width().clamp(0.0, MAX) as usize, r.height().clamp(0.0, MAX) as usize);
    let (px, wide) = (src.pixels(), src.width() as usize);
    let inv = m.inverse();
    let mut out = vec![0u8; w * h * 4];
    if w > 0 && h > 0 {
        out.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
            for (x, o) in row.chunks_exact_mut(4).enumerate() {
                let p = inv * Point::new(r.x0 + x as f64 + 0.5, r.y0 + y as f64 + 0.5);
                let (u, v) = (p.x.floor() as i64 - a[0] as i64, p.y.floor() as i64 - a[1] as i64);
                if u >= 0 && v >= 0 && (u as usize) < wide && v < (a[3] - a[1]) as i64 {
                    o.copy_from_slice(&px[(v as usize * wide + u as usize) * 4..][..4]);
                }
            }
        });
    }
    (Arc::new(Raster::new(w as u32, h as u32, out)), [r.x0 as i32, r.y0 as i32])
}

fn placed(a: &Asset, src: Arc<Raster>, xf: &Xf, m: Affine) -> (Arc<Raster>, [i32; 2]) {
    if plain(xf) { (src, [a.origin[0] + xf.x as i32, a.origin[1] + xf.y as i32]) } else { resample(a, &src, xf, m) }
}

/// 絵の形に合わせて、縁取り・影・光彩を付ける。
fn edges(adjusted: Raster, at: [i32; 2], fx: &Effects) -> (Raster, [i32; 2]) {
    let grow = fx.stroke_width();
    let ink = Rect::new(0.0, 0.0, adjusted.width() as f64, adjusted.height() as f64).inflate(grow, grow);
    let Some((x, y, w, h)) = pixel_box(ink, fx) else { return (adjusted, at) };
    // 余白を付けた大きさに移してから、アルファをもとに縁取りを作る
    let mut body = vec![0u8; w as usize * h as usize];
    let (iw, ih) = (adjusted.width() as usize, adjusted.height() as usize);
    let (ox, oy) = (-x as usize, -y as usize);
    let px = adjusted.pixels();
    for r in 0..ih.min(h as usize - oy) {
        let to = &mut body[(r + oy) * w as usize + ox..][..iw.min(w as usize - ox)];
        to.iter_mut().enumerate().for_each(|(c, t)| *t = px[(r * iw + c) * 4 + 3]);
    }
    let strokes = if grow > 0.0 {
        let d = effects::distance(&body, w as usize, h as usize, grow + 1.0);
        effects::steps(&fx.strokes).iter().map(|&g| effects::grown(&body, &d, g)).collect()
    } else {
        vec![]
    };
    let color = |i: usize| {
        let (cx, cy) = (i % w as usize - ox, i / w as usize - oy);
        let p = &px[(cy * iw + cx) * 4..][..3];
        [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, 1.0]
    };
    let wear = fx.rough.filter(Rough::wears).map(|r| trim::wear(&r, Affine::translate((x as f64, y as f64)), w, h));
    (compose(w, h, &body, strokes, fx, false, wear, color), [at[0] + x, at[1] + y])
}

/// 拡大・縮小・回転した絵を作る。絵の端は、外の透明と混ぜずに、端の画素の色をそのまま伸ばす。
fn resample(a: &Asset, src: &Raster, xf: &Xf, m: Affine) -> (Arc<Raster>, [i32; 2]) {
    let r = m.transform_rect_bbox(a.rect()).expand();
    let (w, h) = (r.width().clamp(1.0, MAX) as u32, r.height().clamp(1.0, MAX) as u32);
    let (x0, y0) = (r.x0, r.y0);
    // 画素の途中に掛かる端は、掛かる分だけ薄くする
    let edge = m.transform_rect_bbox(a.rect());
    let off_grid = [edge.x0, edge.y0, edge.x1, edge.y1].iter().any(|v| (v - v.round()).abs() > 1e-6);
    // 縮める時は、近い大きさの縮小版から取り、さらに画素を4つに割って平均する
    let shrink = 1.0 / xf.sx.abs().max(xf.sy.abs()).max(1e-6);
    let k = shrink.log2().floor().clamp(0.0, 12.0) as u32;
    let unit = (1u32 << k) as f64;
    let inv = m.inverse();
    let taps: &[(f64, f64)] = if shrink > 1.0 || xf.rot != 0.0 || off_grid { &[(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] } else { &[(0.5, 0.5)] };
    let origin = a.origin.map(f64::from);
    let size = [src.width(), src.height()].map(f64::from);
    let last = size.map(|v| (v / unit).ceil().max(1.0) - 1.0);
    let mut px = vec![0u8; w as usize * h as usize * 4];
    src.ready(k);
    px.par_chunks_mut(w as usize * 4).enumerate().for_each(|(y, row)| {
        for (x, o) in row.chunks_exact_mut(4).enumerate() {
            let mut c = [0.0f32; 4];
            for &(dx, dy) in taps {
                let p = inv * Point::new(x0 + x as f64 + dx, y0 + y as f64 + dy);
                let (u, v) = (p.x - origin[0], p.y - origin[1]);
                if u < 0.0 || v < 0.0 || u >= size[0] || v >= size[1] {
                    continue;
                }
                let s = src.sample(k, (u / unit - 0.5).clamp(0.0, last[0]) as f32, (v / unit - 0.5).clamp(0.0, last[1]) as f32);
                (0..3).for_each(|i| c[i] += s[i] * s[3]);
                c[3] += s[3];
            }
            if c[3] > 0.0 {
                (0..3).for_each(|i| o[i] = (c[i] / c[3] * 255.0 + 0.5) as u8);
                o[3] = (c[3] / taps.len() as f32 * 255.0 + 0.5) as u8;
            }
        }
    });
    (Arc::new(Raster::new(w, h, px)), [x0 as i32, y0 as i32])
}

/// 角の形を保って、別の大きさにする（9スライス）。
pub fn nine_patch(src: &Raster, slice: &Slice, w: u32, h: u32) -> Raster {
    let (sw, sh) = (src.width() as f64, src.height() as f64);
    if src.width() == 0 || src.height() == 0 || w == 0 || h == 0 {
        return Raster::new(0, 0, vec![]);
    }
    let s = slice.fit(sw, sh);
    // 描く先の画素の中心が、元の絵のどこにあたるか。間の部分は、角の画素を混ぜないよう内側に留める
    let axis = |len: u32, from: f64, a: f64, b: f64| -> Vec<f32> {
        let to = len as f64;
        let k = if a + b > to { to / (a + b) } else { 1.0 };
        (0..len)
            .map(|i| {
                let v = i as f64 + 0.5;
                let q = if v <= a * k {
                    v / k
                } else if v >= to - b * k {
                    from - (to - v) / k
                } else {
                    let (lo, hi) = (a + 0.5, (from - b - 0.5).max(a + 0.5));
                    (a + (v - a) / (to - a - b) * (from - a - b)).clamp(lo, hi)
                };
                (q - 0.5) as f32
            })
            .collect()
    };
    let (xs, ys) = (axis(w, sw, s.left, s.right), axis(h, sh, s.top, s.bottom));
    let mut px = vec![0u8; w as usize * h as usize * 4];
    px.par_chunks_mut(w as usize * 4).zip(&ys).for_each(|(row, &y)| {
        for (o, &x) in row.chunks_exact_mut(4).zip(&xs) {
            let c = src.sample(0, x, y);
            (0..4).for_each(|i| o[i] = (c[i] * 255.0 + 0.5) as u8);
        }
    });
    Raster::new(w, h, px)
}

/// 色合いの調整を、続けて掛けられる形にしたもの。
#[derive(Clone, PartialEq)]
pub struct Tone {
    hue: [[f32; 3]; 3],
    brightness: f32,
    contrast: f32,
    saturation: f32,
    /// 赤・緑・青の、明るさの変え方
    steps: Option<Arc<[Vec<f32>; 3]>>,
}

const LUMA: [f32; 3] = [0.213, 0.715, 0.072];

fn look_up(steps: &[f32], v: f32) -> f32 {
    let x = v.clamp(0.0, 1.0) * (steps.len() - 1) as f32;
    let i = (x as usize).min(steps.len() - 2);
    steps[i] + (steps[i + 1] - steps[i]) * (x - i as f32)
}

impl Tone {
    /// 何も変えないならNone。
    pub fn of(a: &Adjust, c: &Curves) -> Option<Self> {
        if *a == Adjust::default() && c.is_default() {
            return None;
        }
        let steps = (!c.is_default()).then(|| {
            let all = curve_steps(&c.all, 256);
            Arc::new([&c.red, &c.green, &c.blue].map(|p| {
                let one = curve_steps(p, 256);
                all.iter().map(|&v| look_up(&one, v)).collect()
            }))
        });
        Some(Tone { steps, ..Self::new(a) })
    }
    pub fn new(a: &Adjust) -> Self {
        let (s, c) = (a.hue.to_radians().sin() as f32, a.hue.to_radians().cos() as f32);
        let l = LUMA;
        let hue = [
            [l[0] + c * 0.787 - s * 0.213, l[1] - c * 0.715 - s * 0.715, l[2] - c * 0.072 + s * 0.928],
            [l[0] - c * 0.213 + s * 0.143, l[1] + c * 0.285 + s * 0.140, l[2] - c * 0.072 - s * 0.283],
            [l[0] - c * 0.213 - s * 0.787, l[1] - c * 0.715 + s * 0.715, l[2] + c * 0.928 + s * 0.072],
        ];
        Tone { hue, brightness: a.brightness as f32, contrast: a.contrast as f32, saturation: a.saturation as f32, steps: None }
    }
    /// `apply`のうち、掛け算と足し算で表せる部分。`色 = 行列 * 元の色 + 足す値`
    pub fn matrix(&self) -> ([[f32; 3]; 3], f32) {
        let k = self.brightness * self.contrast;
        let m = self.hue.map(|h| std::array::from_fn(|j| ((1.0 - self.saturation) * LUMA[j] + self.saturation * h[j]) * k));
        (m, 0.5 - 0.5 * self.contrast)
    }
    /// 行列の後に通す、赤・緑・青の明るさの変え方。0〜1を等分した高さ。
    pub fn steps(&self) -> Option<&[Vec<f32>; 3]> {
        self.steps.as_deref()
    }
    pub fn apply(&self, v: [f32; 3]) -> [f32; 3] {
        let g = LUMA[0] * v[0] + LUMA[1] * v[1] + LUMA[2] * v[2];
        std::array::from_fn(|i| {
            let h = self.hue[i][0] * v[0] + self.hue[i][1] * v[1] + self.hue[i][2] * v[2];
            let c = (((g + (h - g) * self.saturation) * self.brightness - 0.5) * self.contrast + 0.5).clamp(0.0, 1.0);
            self.steps.as_ref().map_or(c, |s| look_up(&s[i], c))
        })
    }
}
