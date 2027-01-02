//! 重ねる順番に並べた木と、範囲を決めた合成。

use std::sync::Arc;

use gd_core::{BlendMode, Color, Curves, Id, Layer, Part, union};
use rayon::prelude::*;

use crate::{
    blend::{self, Mix},
    finish::Ready,
    leaf::{Tone, Veil},
    raster::Raster,
    warp::meet,
};

/// 画面表示で一度に合成する四角の大きさ
pub const TILE: u32 = 256;

#[derive(Clone)]
pub(crate) enum Body {
    Leaf {
        raster: Arc<Raster>,
        x: i32,
        y: i32,
    },
    Group(Vec<Node>),
    /// 下の絵の全体に掛ける仕上げ
    Finish(Arc<Ready>),
}

#[derive(Clone)]
pub(crate) struct Node {
    pub(crate) id: Id,
    visible: bool,
    opacity: f32,
    fill: f32,
    blend: BlendMode,
    ps_alpha: bool,
    clip: bool,
    /// 色合いの調整と、部品の状態による色合い
    tones: Vec<Tone>,
    pub(crate) veil: Option<Veil>,
    /// マスクで隠す割合。隠した所を薄く見せる時は、1より小さい
    hide: f32,
    body: Body,
    /// 縁取りなどのために、まとまりを1枚の絵にした物
    baked: Option<Baked>,
    bounds: Option<[i32; 4]>,
    /// 画面の全体に効く物（仕上げ）か、それを中に持つ「通過」のフォルダ
    wide: bool,
}

#[derive(Clone)]
pub(crate) struct Baked {
    pub raster: Arc<Raster>,
    pub at: [i32; 2],
}

/// 1行分の、読むための置き場
struct Line {
    px: Vec<[f32; 4]>,
    hide: Vec<f32>,
}
impl Line {
    fn new(w: usize) -> Self {
        Line { px: vec![[0.0; 4]; w], hide: vec![0.0; w] }
    }
}

/// マスクで隠した所を薄く見せる時に、隠す強さ
pub(crate) const GHOST: f32 = 0.65;

/// 1枚の画面を、いつでも重ねられる状態にしたもの。画素は共有しているので、写しは軽い。
#[derive(Clone)]
pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub background: Option<Color>,
    pub(crate) nodes: Vec<Node>,
}

fn placed(r: &Raster, x: i32, y: i32) -> Option<[i32; 4]> {
    let a = r.area();
    (r.width() > 0).then(|| [a[0] + x, a[1] + y, a[2] + x, a[3] + y])
}

/// 前の状態との違い
enum Change {
    None,
    /// この範囲だけ
    Part(Option<[i32; 4]>),
    All,
}

/// `b`を`d`だけずらすと`a`になるか。
pub(crate) fn veil_moved(a: &Option<Veil>, b: &Option<Veil>, d: &mut Option<[i32; 2]>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            let v = [a.x - b.x, a.y - b.y];
            let whole = v.map(|v| v.round() as i32);
            Arc::ptr_eq(&a.px, &b.px) && v == whole.map(|v| v as f32) && *d.get_or_insert(whole) == whole
        }
        (None, None) => true,
        _ => false,
    }
}

/// 「通過」のフォルダでも、中だけで重ねてから置く物か。部品と、まとめて加工したフォルダ。
pub(crate) fn stands_alone(l: &Layer) -> bool {
    let fx = &l.effects;
    l.part().is_some() || fx.has_edge() || fx.blur > 0.0 || Tone::of(&fx.adjust, &fx.curves).is_some()
}

impl Node {
    pub fn new(l: &Layer, body: Body, veil: Option<Veil>, baked: Option<Baked>, ghost: Option<Id>) -> Self {
        let ghost = ghost == Some(l.id) && veil.is_some();
        let bounds = match (&body, &baked) {
            (_, Some(b)) => placed(&b.raster, b.at[0], b.at[1]),
            (Body::Leaf { raster, x, y }, _) => placed(raster, *x, *y),
            (Body::Group(c), _) => c.iter().fold(None, |b, n| union(b, n.bounds)),
            (Body::Finish(_), _) => None,
        };
        let window = veil.as_ref().filter(|_| !ghost).and_then(Veil::window);
        let bounds = match (bounds, window) {
            (Some(b), Some(w)) => Some(meet(b, w)).filter(|b| b[0] < b[2] && b[1] < b[3]),
            (b, _) => b,
        };
        let look = l.part().and_then(Part::shown);
        let opacity = l.opacity * look.map_or(1.0, |k| k.opacity);
        // 縁取りなどがあれば、色合いは絵を作る時に済んでいる
        let own = if l.effects.has_edge() { None } else { Tone::of(&l.effects.adjust, &l.effects.curves) };
        let tones: Vec<Tone> = own.into_iter().chain(look.and_then(|k| Tone::of(&k.adjust, &Curves::default()))).collect();
        let blend = if l.blend == BlendMode::PassThrough && stands_alone(l) { BlendMode::Normal } else { l.blend };
        let wide = match &body {
            Body::Finish(_) => true,
            Body::Group(c) => blend == BlendMode::PassThrough && c.iter().any(|n| n.visible && n.wide),
            Body::Leaf { .. } => false,
        };
        Node {
            id: l.id,
            visible: l.visible && opacity > 0.0,
            opacity: opacity as f32,
            fill: l.fill as f32,
            blend,
            ps_alpha: l.ps_alpha,
            clip: l.clip,
            tones,
            veil,
            hide: if ghost { GHOST } else { 1.0 },
            body,
            baked,
            bounds,
            wide,
        }
    }

    /// 不透明度やマスクを外した物。
    fn plain(&self) -> Node {
        Node { visible: true, opacity: 1.0, fill: 1.0, clip: false, veil: None, ..self.clone() }
    }
    fn mix(&self, atop: bool) -> Mix {
        Mix { mode: self.blend, opacity: self.opacity, fill: self.fill, ps_alpha: self.ps_alpha, atop }
    }
    fn raster(&self) -> Option<(&Arc<Raster>, i32, i32)> {
        match (&self.baked, &self.body) {
            (Some(b), _) => Some((&b.raster, b.at[0], b.at[1])),
            (_, Body::Leaf { raster, x, y }) => Some((raster, *x, *y)),
            _ => None,
        }
    }
    /// 前の状態`o`との違い（中身の木は別に比べる）
    fn change(&self, o: &Node) -> Change {
        let look = self.id == o.id
            && self.hide == o.hide
            && self.tones == o.tones
            && (self.visible, self.opacity, self.fill, self.blend, self.ps_alpha, self.clip) == (o.visible, o.opacity, o.fill, o.blend, o.ps_alpha, o.clip);
        let (mut same, mut area) = (true, None);
        let px = match (self.raster(), o.raster()) {
            (None, None) => match (&self.body, &o.body) {
                (Body::Group(a), Body::Group(b)) => a.len() == b.len(),
                (Body::Finish(a), Body::Finish(b)) => match a.change(b) {
                    Ok(()) => true,
                    Err(d) => {
                        same = false;
                        area = d;
                        d.is_some()
                    }
                },
                _ => false,
            },
            (Some((a, x, y)), Some((b, bx, by))) if (x, y) == (bx, by) => {
                Arc::ptr_eq(a, b)
                    || a.diff(b).is_some_and(|d| {
                        same = false;
                        area = d.map(|d| [d[0] + x, d[1] + y, d[2] + x, d[3] + y]);
                        true
                    })
            }
            _ => false,
        };
        let veil = match (&self.veil, &o.veil) {
            (None, None) => true,
            (Some(a), Some(b)) if (a.x, a.y) == (b.x, b.y) && a.px.full().base() == b.px.full().base() => {
                if !Arc::ptr_eq(&a.px, &b.px) {
                    same = false;
                    let d = a.px.full().diff(b.px.full()).map(|d| d.map(|v| v as f32));
                    area = union(area, d.map(|d| [(d[0] + a.x).floor() as i32, (d[1] + a.y).floor() as i32, (d[2] + a.x).ceil() as i32, (d[3] + a.y).ceil() as i32]));
                }
                true
            }
            _ => false,
        };
        match (look && px && veil, same) {
            (true, true) => Change::None,
            (true, false) => Change::Part(area),
            _ => Change::All,
        }
    }
    /// `o`を`d`だけずらすと同じになるか。`d`がまだ決まっていなければ、ここで決める。
    pub(crate) fn same_moved(&self, o: &Node, d: &mut Option<[i32; 2]>) -> bool {
        let px = match (self.raster(), o.raster()) {
            (Some((a, x, y)), Some((b, bx, by))) => Arc::ptr_eq(a, b) && *d.get_or_insert([x - bx, y - by]) == [x - bx, y - by],
            (None, None) => true,
            _ => false,
        };
        let veil = veil_moved(&self.veil, &o.veil, d);
        let look =
            self.tones == o.tones && (self.visible, self.opacity, self.fill, self.blend, self.ps_alpha, self.clip) == (o.visible, o.opacity, o.fill, o.blend, o.ps_alpha, o.clip);
        look && px
            && veil
            && match (&self.body, &o.body) {
                (Body::Group(a), Body::Group(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same_moved(b, d)),
                (Body::Leaf { .. }, Body::Leaf { .. }) => true,
                _ => false,
            }
    }
}

/// 合成する範囲。`level`は縮小の段で、座標はその段の画素で数える。
#[derive(Clone, Copy)]
pub(crate) struct Area {
    pub level: u32,
    pub x: i32,
    pub y: i32,
    pub w: usize,
    pub h: usize,
    /// 縁のうち、後で使わない幅
    pub spare: usize,
}

impl Area {
    fn touches(&self, b: Option<[i32; 4]>) -> bool {
        let Some(b) = b else { return false };
        let k = 1i64 << self.level;
        let (x0, y0) = ((self.x as i64 - 1) * k, (self.y as i64 - 1) * k);
        let (x1, y1) = ((self.x as i64 + self.w as i64 + 1) * k, (self.y as i64 + self.h as i64 + 1) * k);
        (b[0] as i64) < x1 && (b[2] as i64) > x0 && (b[1] as i64) < y1 && (b[3] as i64) > y0
    }
}

type Buf = Vec<[f32; 4]>;

fn read(raster: &Raster, x: i32, y: i32, a: Area, row: usize, out: &mut [[f32; 4]]) {
    let k = (1u32 << a.level) as f32;
    raster.row(a.level, a.x as f32 - x as f32 / k, (a.y + row as i32) as f32 - y as f32 / k, out);
}

impl Veil {
    /// `row`行目の、隠す濃さ
    fn read(&self, a: Area, row: usize, out: &mut [f32]) {
        let k = (1u32 << a.level) as f32;
        self.px.row(a.level, a.x as f32 - self.x / k, (a.y + row as i32) as f32 - self.y / k, out);
    }
}

/// 読んだ1行に、色合いとマスクを掛ける。
fn finish(n: &Node, a: Area, row: usize, px: &mut [[f32; 4]], hide: &mut [f32]) {
    if let Some(v) = &n.veil {
        v.read(a, row, hide);
        px.iter_mut().zip(hide.iter()).for_each(|(p, h)| p[3] *= 1.0 - h * n.hide);
    }
    for t in &n.tones {
        px.iter_mut().filter(|p| p[3] > 0.0).for_each(|p| {
            let c = t.apply([p[0], p[1], p[2]]);
            p[..3].copy_from_slice(&c);
        });
    }
}

fn unmultiply(buf: &mut [[f32; 4]]) {
    for p in buf {
        if p[3] > 0.0 {
            (0..3).for_each(|i| p[i] = (p[i] / p[3]).min(1.0));
        }
    }
}

/// ノードの中身だけを、不透明度と合成モードを掛けずに取り出す（アルファを掛けていない色）。
fn alone(n: &Node, a: Area) -> Buf {
    let mut out = vec![[0.0; 4]; a.w * a.h];
    let raster = n.raster();
    if let (None, Body::Group(c)) = (raster, &n.body) {
        paint(c, a, &mut out);
        unmultiply(&mut out);
    }
    let mut hide = vec![0.0; a.w];
    for (r, o) in out.chunks_exact_mut(a.w).enumerate() {
        if let Some((raster, x, y)) = raster {
            read(raster, x, y, a, r, o);
        }
        finish(n, a, r, o, &mut hide);
    }
    out
}

/// 重なった絵に、仕上げを掛ける。
fn apply(n: &Node, f: &Ready, a: Area, dst: &mut Buf, line: &mut Line) {
    if f.is_plate() {
        return lay_plate(n, f, a, dst, line);
    }
    // 隣の画素も読む物は、掛ける前の絵を残しておく
    let before = (f.reach() > 0.0).then(|| dst.clone());
    for r in 0..a.h {
        f.row(a, before.as_ref().unwrap_or(dst), r, &mut line.px);
        if let Some(v) = &n.veil {
            v.read(a, r, &mut line.hide);
            line.px.iter_mut().zip(&line.hide).for_each(|(p, h)| p[3] *= 1.0 - h * n.hide);
        }
        blend::row(n.mix(true), &mut dst[r * a.w..][..a.w], &line.px);
    }
}

/// 下の絵から作った絵を、下の絵と入れ替える。合成モードが「通常」でなければ、下の絵の形の中に重ねる。
fn lay_plate(n: &Node, f: &Ready, a: Area, dst: &mut Buf, line: &mut Line) {
    let made = f.plate(a, dst);
    let power = f.power();
    for (r, (d, m)) in dst.chunks_exact_mut(a.w).zip(made.chunks_exact(a.w)).enumerate() {
        match &n.veil {
            Some(v) => v.read(a, r, &mut line.hide),
            None => line.hide.fill(0.0),
        }
        if n.blend == BlendMode::Normal {
            let all = power * n.opacity * n.fill;
            for ((d, m), h) in d.iter_mut().zip(m).zip(&line.hide) {
                let t = all * (1.0 - h * n.hide);
                (0..4).for_each(|i| d[i] += (m[i] - d[i]) * t);
            }
        } else {
            for (((o, d), m), h) in line.px.iter_mut().zip(d.iter()).zip(m).zip(&line.hide) {
                let k = if m[3] > 0.0 { 1.0 / m[3] } else { 0.0 };
                let a = if d[3] > 0.0 { (m[3] / d[3]).min(1.0) } else { 0.0 };
                *o = [(m[0] * k).min(1.0), (m[1] * k).min(1.0), (m[2] * k).min(1.0), a * power * (1.0 - h * n.hide)];
            }
            blend::row(n.mix(true), d, &line.px);
        }
    }
}

/// 番号`id`の物の下に重なっている物と、中だけで重ねるフォルダの中か、とその物自身。
fn scope(list: &[Node], id: Id) -> Option<(Vec<Node>, bool, Node)> {
    for (i, n) in list.iter().enumerate() {
        if n.id == id {
            let base = under_clip(&list[..i]).filter(|_| n.clip);
            return Some(match base {
                Some(b) => (clip_scope(&list[b..i]), true, n.clone()),
                None => (list[..i].to_vec(), false, n.clone()),
            });
        }
        if let Body::Group(c) = &n.body
            && let Some((under, alone, f)) = scope(c, id)
        {
            let own = n.blend != BlendMode::PassThrough || n.baked.is_some() || n.clip || list.get(i + 1).is_some_and(|c| c.clip);
            if alone || own {
                return Some((under, true, f));
            }
            let mut out = list[..i].to_vec();
            out.push(Node { body: Body::Group(under), ..n.plain() });
            return Some((out, false, f));
        }
    }
    None
}
/// 並びの一番上に置いたクリッピングの、下地の場所。
pub(crate) fn under_clip(list: &[Node]) -> Option<usize> {
    let i = list.iter().rposition(|n| !n.clip)?;
    (!matches!(list[i].body, Body::Finish(_))).then_some(i)
}
/// 下地と、その上のクリッピングだけを重ねた物。
pub(crate) fn clip_scope(list: &[Node]) -> Vec<Node> {
    let mut out = list.to_vec();
    if let Some(b) = out.first_mut() {
        *b = Node { veil: b.veil.clone(), ..b.plain() };
        // 「通過」のフォルダも、下地にする時は中だけで重ねる
        b.blend = BlendMode::Normal;
    }
    out
}

/// 下地とクリッピングの組を、1つのフォルダにまとめる。上に仕上げを重ねられるようにする。
fn fold_clips(list: Vec<Node>) -> Vec<Node> {
    let n = list.iter().rposition(|n| n.clip).map_or(0, |i| i + 1);
    let mut list = list;
    let rest = list.split_off(n);
    let bounds = list.iter().fold(None, |b, n| union(b, n.bounds));
    let Some(first) = list.first() else { return rest };
    let folder = Node { bounds, body: Body::Group(list.clone()), baked: None, tones: vec![], veil: None, blend: BlendMode::Normal, wide: false, ..first.plain() };
    std::iter::once(folder).chain(rest).collect()
}

fn paint(nodes: &[Node], a: Area, dst: &mut Buf) {
    let mut line = Line::new(a.w);
    let mut i = 0;
    while i < nodes.len() {
        let n = &nodes[i];
        // すぐ上に続くクリッピングを、まとめて1組として扱う
        // 仕上げには形がないので、下地にはならない
        let clips: &[Node] = if n.clip || matches!(n.body, Body::Finish(_)) { &[] } else { &nodes[i + 1..i + 1 + nodes[i + 1..].iter().take_while(|c| c.clip).count()] };
        i += 1 + clips.len();
        // 後に重なる仕上げが読む幅だけを残して、縁の計算を省く
        let a = Area { spare: a.spare.saturating_sub(((reach(&nodes[i..]) + reach(clips)) / (1u32 << a.level) as f32).ceil() as usize), ..a };
        if !n.visible || !(n.wide || a.touches(n.bounds)) {
            continue;
        }
        let clips: Vec<&Node> = clips.iter().filter(|c| c.visible && (c.wide || a.touches(c.bounds))).collect();
        if clips.is_empty() {
            match (n.raster(), &n.body) {
                (_, Body::Finish(f)) => apply(n, f, a, dst, &mut line),
                (Some((raster, x, y)), _) => {
                    for (r, d) in dst.chunks_exact_mut(a.w).enumerate() {
                        read(raster, x, y, a, r, &mut line.px);
                        finish(n, a, r, &mut line.px, &mut line.hide);
                        blend::row(n.mix(false), d, &line.px);
                    }
                }
                (_, Body::Group(c)) if n.blend == BlendMode::PassThrough => {
                    if n.opacity >= 1.0 && n.veil.is_none() {
                        paint(c, a, dst);
                    } else {
                        let before = dst.clone();
                        paint(c, a, dst);
                        for (r, (d, b)) in dst.chunks_exact_mut(a.w).zip(before.chunks_exact(a.w)).enumerate() {
                            match &n.veil {
                                Some(v) => v.read(a, r, &mut line.hide),
                                None => line.hide.fill(0.0),
                            }
                            for ((d, b), h) in d.iter_mut().zip(b).zip(&line.hide) {
                                (0..4).for_each(|i| d[i] = b[i] + (d[i] - b[i]) * n.opacity * (1.0 - h * n.hide));
                            }
                        }
                    }
                }
                _ => blend::row(n.mix(false), dst, &alone(n, a)),
            }
            continue;
        }
        // 下地の形の中だけに重ねてから、下地の合成モードで全体に重ねる
        let mut group = alone(n, a);
        group.iter_mut().for_each(|p| (0..3).for_each(|i| p[i] *= p[3]));
        for c in clips {
            match &c.body {
                Body::Finish(f) => apply(c, f, a, &mut group, &mut line),
                _ => blend::row(c.mix(true), &mut group, &alone(c, a)),
            }
        }
        unmultiply(&mut group);
        blend::row(n.mix(false), dst, &group);
    }
}

/// 縮めて見る時も、1段細かい絵で計算しておきたい仕上げがあるか。
fn delicate(list: &[Node]) -> bool {
    list.iter().any(|n| {
        n.visible
            && n.baked.is_none()
            && match &n.body {
                Body::Finish(f) => f.is_delicate(),
                Body::Group(c) => delicate(c),
                Body::Leaf { .. } => false,
            }
    })
}

/// 1画素の結果に効く、周りの画素の幅。
fn reach(list: &[Node]) -> f32 {
    list.iter()
        .filter(|n| n.visible && n.baked.is_none())
        .map(|n| match &n.body {
            Body::Finish(f) => f.reach(),
            Body::Group(c) => reach(c),
            Body::Leaf { .. } => 0.0,
        })
        .sum()
}

fn to_u8(v: f32) -> u8 {
    (v * 255.0 + 0.5) as u8
}

impl Scene {
    fn area(&self, a: Area) -> Buf {
        if a.level > 0 && delicate(&self.nodes) {
            let fine = self.area_at(Area { level: a.level - 1, x: a.x * 2, y: a.y * 2, w: a.w * 2, h: a.h * 2, spare: 0 });
            let (w, h) = self.size_at(a.level - 1);
            return (0..a.w * a.h)
                .map(|i| {
                    let (x, y) = (i % a.w * 2, i / a.w * 2);
                    // 大きさが奇数の時の、画面の外へはみ出す1列は混ぜない
                    let (gx, gy) = (a.x * 2 + x as i32, a.y * 2 + y as i32);
                    let (nx, ny) = (if gx + 1 == w as i32 { x } else { x + 1 }, if gy + 1 == h as i32 { y } else { y + 1 });
                    let p = [(x, y), (nx, y), (x, ny), (nx, ny)].map(|(x, y)| fine[y * a.w * 2 + x]);
                    std::array::from_fn(|j| (p[0][j] + p[1][j] + p[2][j] + p[3][j]) / 4.0)
                })
                .collect();
        }
        self.area_at(a)
    }
    fn area_at(&self, a: Area) -> Buf {
        let bg = self.background.map_or([0.0; 4], |c| {
            let v = c.0.map(|v| v as f32 / 255.0);
            [v[0] * v[3], v[1] * v[3], v[2] * v[3], v[3]]
        });
        // 隣の画素も読む仕上げがあれば、その分だけ広く重ねてから、要る所を切り出す
        let more = (reach(&self.nodes) / (1u32 << a.level) as f32).ceil() as usize;
        if more == 0 {
            let mut buf = vec![bg; a.w * a.h];
            paint(&self.nodes, a, &mut buf);
            return buf;
        }
        let big = Area { x: a.x - more as i32, y: a.y - more as i32, w: a.w + more * 2, h: a.h + more * 2, spare: more, ..a };
        let mut buf = vec![bg; big.w * big.h];
        paint(&self.nodes, big, &mut buf);
        (0..a.h).flat_map(|y| buf[(y + more) * big.w + more..][..a.w].iter().copied()).collect()
    }
    /// 縮小の段`level`での、画面全体のアルファを掛けた色。`old`があれば、その中の範囲だけを作り直す。
    pub(crate) fn small(&self, level: u32, old: Option<(&[[f32; 4]], [i32; 4])>) -> Buf {
        let (w, h) = self.size_at(level);
        let (w, h) = (w as usize, h as usize);
        let k = 1i32 << level;
        let [x0, y0, x1, y1] = old.map_or([0, 0, w as i32, h as i32], |(_, r)| {
            let r = r.map(|v| v.div_euclid(k));
            meet([r[0] - 2, r[1] - 2, r[2] + 3, r[3] + 3], [0, 0, w as i32, h as i32])
        });
        let mut out = old.map_or_else(|| vec![[0.0; 4]; w * h], |(o, _)| o.to_vec());
        if x0 >= x1 || y0 >= y1 {
            return out;
        }
        self.ready(level);
        let band = self.band(32, level);
        out[y0 as usize * w..y1 as usize * w].par_chunks_mut(w * band).enumerate().for_each(|(i, rows)| {
            let a = Area { level, spare: 0, x: x0, y: y0 + (i * band) as i32, w: (x1 - x0) as usize, h: rows.len() / w };
            for (to, from) in rows.chunks_exact_mut(w).zip(self.area(a).chunks_exact(a.w)) {
                to[x0 as usize..x1 as usize].copy_from_slice(from);
            }
        });
        out
    }
    /// `without`を隠した画面全体の、長い辺が`side`くらいの絵。`(幅, 高さ, アルファを掛けていないRGBA8, 何分の1か)`
    pub fn preview(&self, without: &[Id], side: u32) -> (u32, u32, Vec<u8>, u32) {
        fn hide(list: &[Node], ids: &[Id]) -> Vec<Node> {
            let one = |n: &Node| {
                let body = if let Body::Group(c) = &n.body { Body::Group(hide(c, ids)) } else { n.body.clone() };
                Node { visible: n.visible && !ids.contains(&n.id), body, ..n.clone() }
            };
            list.iter().map(one).collect()
        }
        let s = Scene { nodes: hide(&self.nodes, without), ..*self };
        let level = (self.width.max(self.height) / side.max(1)).max(1).ilog2();
        let (w, h) = s.size_at(level);
        let px = s.small(level, None);
        let px = px.iter().flat_map(|p| if p[3] > 0.0 { [p[0] / p[3], p[1] / p[3], p[2] / p[3], p[3]].map(to_u8) } else { [0; 4] }).collect();
        (w, h, px, 1 << level)
    }
    /// 1つのレイヤーだけを、背景なしで描いた小さな絵。返す物は`preview`と同じ。
    pub fn alone(&self, id: Id, side: u32) -> Option<(u32, u32, Vec<u8>, u32)> {
        fn find(list: &[Node], id: Id) -> Option<&Node> {
            list.iter().find_map(|n| match &n.body {
                _ if n.id == id => Some(n),
                Body::Group(c) => find(c, id),
                _ => None,
            })
        }
        let n = Node { clip: false, visible: true, ..find(&self.nodes, id)?.clone() };
        Some(Scene { background: None, nodes: vec![n], ..*self }.preview(&[], side))
    }
    /// 仕上げのレイヤーを、上に重ねると同じ見た目になる1枚の絵（アルファを掛けていないRGBA8）にする。
    /// 合成モード・不透明度・マスクは、含めない。
    pub(crate) fn coat(&self, id: Id) -> Option<Vec<u8>> {
        let (under, alone, n) = scope(&self.nodes, id)?;
        let Body::Finish(f) = &n.body else { return None };
        if f.is_plate() {
            return Some(self.plate_coat(f, n.clip && alone, alone, under));
        }
        let clipped = n.clip && alone;
        let s = Scene { background: self.background.filter(|_| !alone), nodes: under, ..*self };
        let w = self.width as usize;
        s.ready(0);
        const BAND: usize = 64;
        let more = f.reach().ceil() as usize;
        let mut out = vec![0u8; w * self.height as usize * 4];
        out.par_chunks_mut(w * 4 * BAND).enumerate().for_each(|(i, rows)| {
            let a = Area { level: 0, spare: 0, x: -(more as i32), y: (i * BAND) as i32 - more as i32, w: w + more * 2, h: rows.len() / (w * 4) + more * 2 };
            let buf = s.area(a);
            let mut px = vec![[0.0; 4]; a.w];
            for (y, row) in rows.chunks_exact_mut(w * 4).enumerate() {
                f.row(a, &buf, y + more, &mut px);
                let under = &buf[(y + more) * a.w + more..][..w];
                for ((o, p), u) in row.chunks_exact_mut(4).zip(&px[more..]).zip(under) {
                    // クリッピングでなければ、透けた所の分を先に薄くしておく
                    let k = if clipped { 1.0 } else { u[3] };
                    o.copy_from_slice(&[p[0], p[1], p[2], p[3] * k].map(to_u8));
                }
            }
        });
        Some(out)
    }

    /// 下の絵の透け方を保つ仕上げの、上に重ねる絵。
    fn plate_coat(&self, f: &Ready, clipped: bool, alone: bool, under: Vec<Node>) -> Vec<u8> {
        let s = Scene { background: self.background.filter(|_| !alone), nodes: under, ..*self };
        let (w, h) = (self.width as usize, self.height as usize);
        let px = s.small(0, None);
        let made = f.plate(Area { level: 0, x: 0, y: 0, w, h, spare: 0 }, &px);
        made.par_iter()
            .zip(&px)
            .flat_map_iter(|(m, u)| {
                let k = if m[3] > 0.0 { 1.0 / m[3] } else { 0.0 };
                let a = if clipped && u[3] > 0.0 { (m[3] / u[3]).min(1.0) } else { m[3] };
                [(m[0] * k).min(1.0), (m[1] * k).min(1.0), (m[2] * k).min(1.0), a * f.power()].map(to_u8)
            })
            .collect()
    }
    /// 下の絵の透け方まで変える仕上げなら、下の絵ごと1枚にした絵。透け方が変わっていなければNone。
    pub(crate) fn swapped(&self, id: Id) -> Option<Vec<u8>> {
        let (mut under, alone, n) = scope(&self.nodes, id)?;
        let Body::Finish(f) = &n.body else { return None };
        if !f.is_plate() || n.blend != BlendMode::Normal || !n.visible {
            return None;
        }
        let mut s = Scene { background: self.background.filter(|_| !alone), nodes: under.clone(), ..*self };
        let before = s.flatten();
        under.push(Node { clip: false, ..n });
        // クリッピングした物も下地も、`scope`が1枚に重なる形に直している
        s.nodes = if alone && under.iter().any(|n| n.clip) { fold_clips(under) } else { under };
        let after = s.flatten();
        let moved = after.par_chunks_exact(4).zip(before.par_chunks_exact(4)).any(|(a, b)| a[3].abs_diff(b[3]) > 3);
        moved.then_some(after)
    }
    /// まとめて計算する行の数。周りを広く読む仕上げがある時は、重なる所が減るように増やす。
    fn band(&self, least: usize, level: u32) -> usize {
        // 広くぼかす時に細く分けると、どの帯もほとんど全部を計算し直すことになる
        least.max((reach(&self.nodes) / (1u32 << level) as f32) as usize * 2)
    }

    /// 縮小の段`level`での大きさ
    pub fn size_at(&self, level: u32) -> (u32, u32) {
        let d = 1 << level;
        (self.width.div_ceil(d).max(1), self.height.div_ceil(d).max(1))
    }

    /// `level`で描く用意をする。`tile`を並べて呼ぶ前に、1度だけ呼ぶ。
    pub fn ready(&self, level: u32) {
        fn walk(nodes: &[Node], level: u32) {
            for n in nodes.iter().filter(|n| n.visible) {
                if let Some(v) = &n.veil {
                    v.px.ready(level);
                }
                match (n.raster(), &n.body) {
                    (Some((r, ..)), _) => r.ready(level),
                    (_, Body::Group(c)) => walk(c, level),
                    _ => {}
                }
            }
        }
        walk(&self.nodes, level);
    }

    /// 画面表示用の1枚。アルファを掛けたRGBA8と、その大きさを返す。
    pub fn tile(&self, level: u32, tx: u32, ty: u32) -> (Vec<u8>, usize, usize) {
        let (w, h) = self.size_at(level);
        let (x, y) = (tx * TILE, ty * TILE);
        let a = Area { level, spare: 0, x: x as i32, y: y as i32, w: (w - x).min(TILE) as usize, h: (h - y).min(TILE) as usize };
        (self.area(a).iter().flat_map(|p| p.map(to_u8)).collect(), a.w, a.h)
    }

    /// 1点の色（アルファを掛けていないRGBA8）。スポイトに使う。
    pub fn pixel(&self, x: i32, y: i32) -> [u8; 4] {
        let mut p = self.area(Area { level: 0, x, y, w: 1, h: 1, spare: 0 });
        unmultiply(&mut p);
        p[0].map(to_u8)
    }

    /// 書き出し用。画面全体を、アルファを掛けていないRGBA8にする。
    pub fn flatten(&self) -> Vec<u8> {
        self.flatten_at(0)
    }
    /// 1/2^levelに縮めた全体（一覧の見本に使う）
    pub fn flatten_at(&self, level: u32) -> Vec<u8> {
        let (w, h) = self.size_at(level);
        self.flat(level, 0, 0, w as usize, h as usize)
    }
    /// 範囲 [左, 上, 右, 下] だけを、`flatten`と同じ形にする。画面の外も取り出せる。
    pub fn cut(&self, [x0, y0, x1, y1]: [i32; 4]) -> Vec<u8> {
        self.flat(0, x0, y0, (x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize)
    }
    /// 見えている物が占める範囲。縁取りや影も含む。
    pub fn bounds(&self) -> Option<[i32; 4]> {
        self.nodes.iter().filter(|n| n.visible).fold(None, |b, n| union(b, n.bounds))
    }

    /// 1つのレイヤーだけを取り出す。隠してあっても見えるようにする。
    pub fn only(&self, id: Id) -> Option<Scene> {
        fn find(list: &[Node], id: Id) -> Option<&Node> {
            list.iter().find_map(|n| match &n.body {
                _ if n.id == id => Some(n),
                Body::Group(c) => find(c, id),
                _ => None,
            })
        }
        let node = Node { visible: true, clip: false, ..find(&self.nodes, id)?.clone() };
        Some(Scene { background: None, nodes: vec![node], ..*self })
    }
    /// 見えている物だけを`w`×`h`に収めた見本。余白は透明。
    pub fn thumbnail(&self, w: u32, h: u32) -> Option<Vec<u8>> {
        let [x0, y0, x1, y1] = self.bounds()?;
        let mut level = 0;
        while (x1 - x0) >> (level + 1) >= w as i32 && (y1 - y0) >> (level + 1) >= h as i32 {
            level += 1;
        }
        let (x, y) = (x0 >> level, y0 >> level);
        let (tw, th) = (((x1 >> level) - x + 1).max(1) as usize, ((y1 >> level) - y + 1).max(1) as usize);
        Some(Raster::new(tw as u32, th as u32, self.flat(level, x, y, tw, th)).thumbnail(w, h))
    }

    fn flat(&self, level: u32, x: i32, y: i32, w: usize, h: usize) -> Vec<u8> {
        let mut out = vec![0u8; w * h * 4];
        if w == 0 {
            return out;
        }
        self.ready(level);
        let band = self.band(64, level);
        out.par_chunks_mut(w * 4 * band).enumerate().for_each(|(i, rows)| {
            let mut buf = self.area(Area { level, spare: 0, x, y: y + (i * band) as i32, w, h: rows.len() / (w * 4) });
            unmultiply(&mut buf);
            rows.chunks_exact_mut(4).zip(&buf).for_each(|(o, p)| o.copy_from_slice(&p.map(to_u8)));
        });
        out
    }

    /// 前の状態から見た目が変わった範囲 [左, 上, 右, 下]。同じならNone。
    pub fn changed(&self, old: &Scene) -> Option<[i32; 4]> {
        let all = Some([0, 0, self.width as i32, self.height as i32]);
        if (self.width, self.height, self.background) != (old.width, old.height, old.background) {
            return all;
        }
        fn flat<'a>(list: &'a [Node], out: &mut Vec<&'a Node>) {
            for n in list {
                out.push(n);
                if let Body::Group(c) = &n.body {
                    flat(c, out);
                }
            }
        }
        let (mut a, mut b) = (vec![], vec![]);
        flat(&old.nodes, &mut a);
        flat(&self.nodes, &mut b);
        let same = |(a, b): &(&&Node, &&Node)| matches!(b.change(a), Change::None);
        let head = a.iter().zip(&b).take_while(same).count();
        let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(same).count();
        let (a, b) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
        if a.is_empty() && b.is_empty() {
            return None;
        }
        // 数が同じなら、変わった物だけを見る。離れた2つを動かした時に範囲が広がらない
        let bounds = if a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.id == b.id) {
            a.iter().zip(b).fold(None, |r, (a, b)| match b.change(a) {
                Change::None => r,
                // ブラシで描いた時は、描いた所だけ
                Change::Part(p) => union(r, p),
                Change::All if a.wide || b.wide => all,
                Change::All => union(r, union(a.bounds, b.bounds)),
            })
        } else if a.iter().chain(b).any(|n| n.wide) {
            all
        } else {
            a.iter().chain(b).fold(None, |r, n| union(r, n.bounds))
        };
        // 隣の画素も読む仕上げの分だけ、広がって変わる
        let m = reach(&self.nodes).max(reach(&old.nodes)).ceil() as i32;
        Some(bounds.map_or([0; 4], |b| [b[0].saturating_sub(m), b[1].saturating_sub(m), b[2].saturating_add(m), b[3].saturating_add(m)]))
    }
}
