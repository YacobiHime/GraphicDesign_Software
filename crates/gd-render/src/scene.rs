//! 重ねる順番に並べた木と、範囲を決めた合成。

use std::sync::Arc;

use gd_core::{Adjust, BlendMode, Color, Id, Layer, Part};
use rayon::prelude::*;

use crate::{
    blend::{self, Mix},
    leaf::Tone,
    raster::Raster,
};

/// 画面表示で一度に合成する四角の大きさ
pub const TILE: u32 = 256;

#[derive(Clone)]
pub(crate) enum Body {
    Leaf { raster: Arc<Raster>, x: i32, y: i32 },
    Group(Vec<Node>),
}

#[derive(Clone)]
pub(crate) struct Node {
    id: Id,
    visible: bool,
    opacity: f32,
    fill: f32,
    blend: BlendMode,
    ps_alpha: bool,
    clip: bool,
    /// 部品の状態による、まとまり全体の色合い
    tone: Option<Tone>,
    body: Body,
    bounds: Option<[i32; 4]>,
}

/// 1枚の画面を、いつでも重ねられる状態にしたもの。画素は共有しているので、写しは軽い。
#[derive(Clone)]
pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub background: Option<Color>,
    pub(crate) nodes: Vec<Node>,
}

fn union(a: Option<[i32; 4]>, b: Option<[i32; 4]>) -> Option<[i32; 4]> {
    match (a, b) {
        (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
        (a, b) => a.or(b),
    }
}

impl Node {
    pub fn new(l: &Layer, body: Body) -> Self {
        let bounds = match &body {
            Body::Leaf { raster, x, y } if raster.width() > 0 => Some([*x, *y, x + raster.width() as i32, y + raster.height() as i32]),
            Body::Leaf { .. } => None,
            Body::Group(c) => c.iter().fold(None, |b, n| union(b, n.bounds)),
        };
        let look = l.part().and_then(Part::shown);
        let opacity = l.opacity * look.map_or(1.0, |k| k.opacity);
        Node {
            id: l.id,
            visible: l.visible && opacity > 0.0,
            opacity: opacity as f32,
            fill: l.fill as f32,
            // 部品は、素材にした時と同じ見た目になるよう、中だけで重ねてから置く
            blend: if l.blend == BlendMode::PassThrough && l.part().is_some() { BlendMode::Normal } else { l.blend },
            ps_alpha: l.ps_alpha,
            clip: l.clip,
            tone: look.filter(|k| k.adjust != Adjust::default()).map(|k| Tone::new(&k.adjust)),
            body,
            bounds,
        }
    }

    fn mix(&self, atop: bool) -> Mix {
        Mix { mode: self.blend, opacity: self.opacity, fill: self.fill, ps_alpha: self.ps_alpha, atop }
    }
    /// 同じ見た目になるか（中身の木は別に比べる）
    fn same(&self, o: &Node) -> bool {
        let body = match (&self.body, &o.body) {
            (Body::Leaf { raster: a, x, y }, Body::Leaf { raster: b, x: bx, y: by }) => Arc::ptr_eq(a, b) && x == bx && y == by,
            (Body::Group(a), Body::Group(b)) => a.len() == b.len(),
            _ => false,
        };
        body && self.id == o.id
            && self.tone == o.tone
            && (self.visible, self.opacity, self.fill, self.blend, self.ps_alpha, self.clip) == (o.visible, o.opacity, o.fill, o.blend, o.ps_alpha, o.clip)
    }
}

/// 合成する範囲。`level`は縮小の段で、座標はその段の画素で数える。
#[derive(Clone, Copy)]
struct Area {
    level: u32,
    x: i32,
    y: i32,
    w: usize,
    h: usize,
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
    match &n.body {
        Body::Leaf { raster, x, y } => out.chunks_exact_mut(a.w).enumerate().for_each(|(r, o)| read(raster, *x, *y, a, r, o)),
        Body::Group(c) => {
            paint(c, a, &mut out);
            unmultiply(&mut out);
        }
    }
    if let Some(t) = &n.tone {
        out.iter_mut().filter(|p| p[3] > 0.0).for_each(|p| {
            let c = t.apply([p[0], p[1], p[2]]);
            p[..3].copy_from_slice(&c);
        });
    }
    out
}

fn paint(nodes: &[Node], a: Area, dst: &mut Buf) {
    let mut line = vec![[0.0; 4]; a.w];
    let mut i = 0;
    while i < nodes.len() {
        let n = &nodes[i];
        // すぐ上に続くクリッピングを、まとめて1組として扱う
        let clips: &[Node] = if n.clip { &[] } else { &nodes[i + 1..i + 1 + nodes[i + 1..].iter().take_while(|c| c.clip).count()] };
        i += 1 + clips.len();
        if !n.visible || !a.touches(n.bounds) {
            continue;
        }
        let clips: Vec<&Node> = clips.iter().filter(|c| c.visible && a.touches(c.bounds)).collect();
        if clips.is_empty() {
            match &n.body {
                Body::Leaf { raster, x, y } => {
                    for (r, d) in dst.chunks_exact_mut(a.w).enumerate() {
                        read(raster, *x, *y, a, r, &mut line);
                        blend::row(n.mix(false), d, &line);
                    }
                }
                Body::Group(c) if n.blend == BlendMode::PassThrough => {
                    if n.opacity >= 1.0 {
                        paint(c, a, dst);
                    } else {
                        let before = dst.clone();
                        paint(c, a, dst);
                        for (d, b) in dst.iter_mut().zip(&before) {
                            (0..4).for_each(|i| d[i] = b[i] + (d[i] - b[i]) * n.opacity);
                        }
                    }
                }
                Body::Group(_) => blend::row(n.mix(false), dst, &alone(n, a)),
            }
            continue;
        }
        // 下地の形の中だけに重ねてから、下地の合成モードで全体に重ねる
        let mut group = alone(n, a);
        group.iter_mut().for_each(|p| (0..3).for_each(|i| p[i] *= p[3]));
        for c in clips {
            blend::row(c.mix(true), &mut group, &alone(c, a));
        }
        unmultiply(&mut group);
        blend::row(n.mix(false), dst, &group);
    }
}

fn to_u8(v: f32) -> u8 {
    (v * 255.0 + 0.5) as u8
}

impl Scene {
    fn area(&self, a: Area) -> Buf {
        let bg = self.background.map_or([0.0; 4], |c| {
            let v = c.0.map(|v| v as f32 / 255.0);
            [v[0] * v[3], v[1] * v[3], v[2] * v[3], v[3]]
        });
        let mut buf = vec![bg; a.w * a.h];
        paint(&self.nodes, a, &mut buf);
        buf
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
                match &n.body {
                    Body::Group(c) => walk(c, level),
                    Body::Leaf { raster, .. } => raster.ready(level),
                }
            }
        }
        walk(&self.nodes, level);
    }

    /// 画面表示用の1枚。アルファを掛けたRGBA8と、その大きさを返す。
    pub fn tile(&self, level: u32, tx: u32, ty: u32) -> (Vec<u8>, usize, usize) {
        let (w, h) = self.size_at(level);
        let (x, y) = (tx * TILE, ty * TILE);
        let a = Area { level, x: x as i32, y: y as i32, w: (w - x).min(TILE) as usize, h: (h - y).min(TILE) as usize };
        (self.area(a).iter().flat_map(|p| p.map(to_u8)).collect(), a.w, a.h)
    }

    /// 1点の色（アルファを掛けていないRGBA8）。スポイトに使う。
    pub fn pixel(&self, x: i32, y: i32) -> [u8; 4] {
        let mut p = self.area(Area { level: 0, x, y, w: 1, h: 1 });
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
        const BAND: usize = 64;
        let mut out = vec![0u8; w * h * 4];
        if w == 0 {
            return out;
        }
        self.ready(level);
        out.par_chunks_mut(w * 4 * BAND).enumerate().for_each(|(i, rows)| {
            let mut buf = self.area(Area { level, x, y: y + (i * BAND) as i32, w, h: rows.len() / (w * 4) });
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
        let head = a.iter().zip(&b).take_while(|(a, b)| a.same(b)).count();
        let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(a, b)| a.same(b)).count();
        let (a, b) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
        if a.is_empty() && b.is_empty() {
            return None;
        }
        // 数が同じなら、変わった物だけを見る。離れた2つを動かした時に範囲が広がらない
        let bounds = if a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.id == b.id) {
            a.iter().zip(b).filter(|(a, b)| !a.same(b)).fold(None, |r, (a, b)| union(r, union(a.bounds, b.bounds)))
        } else {
            a.iter().chain(b).fold(None, |r, n| union(r, n.bounds))
        };
        Some(bounds.unwrap_or([0; 4]))
    }
}
