//! 線で組む文字。字の輪郭から中心の線を取り出し、同じ太さの線で組み直す。
//! 点や線は、字の大きさを1とした座標で持つ。

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use kurbo::{Affine, BezPath, Cap, Circle, Join, ParamCurveNearest as _, PathEl, Point, Shape as _, StrokeOpts, Vec2};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// 組み方。長さは、どれも字の大きさに対する割合。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bones {
    pub width: f64,
    /// 線の端と角を丸くする
    pub round: bool,
    /// 端に付ける玉の直径。線の太さの何倍か。0なら付けない
    pub ball: f64,
    /// 線がぶつかる所に空けるすき間
    pub gap: f64,
}
impl Default for Bones {
    fn default() -> Self {
        Bones { width: 0.06, round: true, ball: 0.0, gap: 0.0 }
    }
}

/// 字を組む線の1本。
#[derive(Clone, Debug, PartialEq)]
struct Limb {
    line: Vec<Point>,
    closed: bool,
    /// 始まりと終わりが、ほかの線に触れていないか
    free: [bool; 2],
}

/// 字1つを何マスで調べるか
const N: f64 = 220.0;
type P = (i32, i32);

/// 中が塗られたマスの一覧。外側に2マスの余白がある。
struct Grid {
    w: i32,
    h: i32,
    on: Vec<bool>,
}
impl Grid {
    fn at(&self, (x, y): P) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h && self.on[(y * self.w + x) as usize]
    }
    fn of(path: &BezPath, origin: Point) -> Grid {
        let b = path.bounding_box();
        let (w, h) = (((b.x1 - origin.x) * N).ceil() as i32 + 3, ((b.y1 - origin.y) * N).ceil() as i32 + 3);
        let mut g = Grid { w, h, on: vec![false; (w * h) as usize] };
        let mut flat = BezPath::new();
        kurbo::flatten(path, 0.2 / N, |e| flat.push(e));
        let mut rows: Vec<Vec<(f64, i32)>> = vec![vec![]; h as usize];
        for s in flat.segments() {
            let (a, b) = ((s.as_line_start() - origin) * N, (s.as_line_end() - origin) * N);
            let (up, a, b) = if a.y <= b.y { (1, a, b) } else { (-1, b, a) };
            let (from, to) = ((a.y - 0.5).ceil().max(0.0) as i32, (b.y - 0.5).ceil().min(h as f64) as i32);
            for y in from..to {
                rows[y as usize].push((a.x + (b.x - a.x) * (y as f64 + 0.5 - a.y) / (b.y - a.y), up));
            }
        }
        for (y, row) in rows.iter_mut().enumerate() {
            row.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut n = 0;
            for p in row.windows(2) {
                n += p[0].1;
                if n != 0 {
                    for x in (p[0].0 - 0.5).ceil().max(0.0) as i32..((p[1].0 - 0.5).ceil() as i32).min(w) {
                        g.on[y * w as usize + x as usize] = true;
                    }
                }
            }
        }
        g
    }
    /// 縁までの、おおよその距離（マス）。
    fn depth(&self) -> Vec<f32> {
        let (w, h) = (self.w as usize, self.h as usize);
        let mut d: Vec<f32> = self.on.iter().map(|&o| if o { 1e6 } else { 0.0 }).collect();
        const D: f32 = std::f32::consts::SQRT_2;
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                d[i] = d[i].min(d[i - 1] + 1.0).min(d[i - w] + 1.0).min(d[i - w - 1] + D).min(d[i - w + 1] + D);
            }
        }
        for y in (1..h - 1).rev() {
            for x in (1..w - 1).rev() {
                let i = y * w + x;
                d[i] = d[i].min(d[i + 1] + 1.0).min(d[i + w] + 1.0).min(d[i + w + 1] + D).min(d[i + w - 1] + D);
            }
        }
        d
    }
    /// 太さ1マスの線になるまで、外から削る（Zhang–Suenの方法）。
    fn thin(&mut self) {
        loop {
            let mut any = false;
            for half in 0..2 {
                let mut gone = vec![];
                for y in 1..self.h - 1 {
                    for x in 1..self.w - 1 {
                        if !self.at((x, y)) {
                            continue;
                        }
                        let n = AROUND.map(|(a, b)| self.at((x + a, y + b)));
                        let count = n.iter().filter(|v| **v).count();
                        let turns = (0..8).filter(|&i| !n[i] && n[(i + 1) % 8]).count();
                        // 上・右・下・左は、0・2・4・6番目
                        let keep = if half == 0 { (n[0] && n[2] && n[4]) || (n[2] && n[4] && n[6]) } else { (n[0] && n[2] && n[6]) || (n[0] && n[4] && n[6]) };
                        if (2..=6).contains(&count) && turns == 1 && !keep {
                            gone.push((y * self.w + x) as usize);
                        }
                    }
                }
                any |= !gone.is_empty();
                gone.into_iter().for_each(|i| self.on[i] = false);
            }
            if !any {
                break;
            }
        }
        // 斜めにつながる階段の角を落として、どの点も隣が2つになるようにする
        for y in 1..self.h - 1 {
            for x in 1..self.w - 1 {
                let at = |a: i32, b: i32| self.at((x + a, y + b));
                let corner = [(1, 0, 0, 1), (0, 1, -1, 0), (-1, 0, 0, -1), (0, -1, 1, 0)]
                    .into_iter()
                    .any(|(a, b, c, d)| at(a, b) && at(c, d) && !at(-a - c, -b - d) && !at(-a, -b) && !at(-c, -d));
                if at(0, 0) && corner {
                    self.on[(y * self.w + x) as usize] = false;
                }
            }
        }
    }
}
/// 上から時計回りの8方向
const AROUND: [P; 8] = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];

trait Ends {
    fn as_line_start(&self) -> Point;
    fn as_line_end(&self) -> Point;
}
impl Ends for kurbo::PathSeg {
    fn as_line_start(&self) -> Point {
        kurbo::ParamCurve::start(self)
    }
    fn as_line_end(&self) -> Point {
        kurbo::ParamCurve::end(self)
    }
}

/// 節から節までの線。
#[derive(Clone)]
struct Edge {
    ends: [usize; 2],
    line: Vec<Point>,
}
struct Graph {
    nodes: Vec<(Point, f64)>,
    edges: Vec<Option<Edge>>,
    rings: Vec<Vec<Point>>,
}

impl Graph {
    fn of(g: &Grid, depth: &[f32]) -> Graph {
        let (w, h) = (g.w, g.h);
        let id = |p: P| (p.1 * w + p.0) as usize;
        let near = |p: P| AROUND.iter().map(move |d| (p.0 + d.0, p.1 + d.1)).filter(|q| g.at(*q));
        let all: Vec<P> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|p| g.at(*p)).collect();
        // 端（隣が1つ）と、分かれ目（隣が3つ以上の、かたまり）を節にする
        let mut of = vec![usize::MAX; (w * h) as usize];
        let mut nodes: Vec<(Point, f64)> = vec![];
        let center = |p: P| Point::new(p.0 as f64 + 0.5, p.1 as f64 + 0.5);
        for &p in &all {
            let n = near(p).count();
            if n == 2 || of[id(p)] != usize::MAX {
                continue;
            }
            let (k, mut list, mut i) = (nodes.len(), vec![p], 0);
            of[id(p)] = k;
            while i < list.len() && n > 2 {
                for q in near(list[i]).collect::<Vec<_>>() {
                    if of[id(q)] == usize::MAX && near(q).count() > 2 {
                        of[id(q)] = k;
                        list.push(q);
                    }
                }
                i += 1;
            }
            let c = list.iter().fold(Vec2::ZERO, |a, p| a + center(*p).to_vec2()) / list.len() as f64;
            nodes.push((c.to_point(), list.iter().map(|p| depth[id(*p)] as f64).fold(0.0, f64::max)));
        }
        let mut done = vec![false; (w * h) as usize];
        let mut edges = vec![];
        let mut starts: Vec<P> = all.iter().copied().filter(|p| of[id(*p)] != usize::MAX).collect();
        starts.sort_by_key(|p| of[id(*p)]);
        for &s in &starts {
            let from = of[id(s)];
            for first in near(s).collect::<Vec<_>>() {
                if of[id(first)] == from || done[id(first)] {
                    continue;
                }
                let (mut line, mut last, mut p) = (vec![nodes[from].0], s, first);
                let to = loop {
                    if of[id(p)] != usize::MAX {
                        break of[id(p)];
                    }
                    done[id(p)] = true;
                    line.push(center(p));
                    // 次は、まだ通っていない隣。節があれば、そこで終わる
                    let next = near(p)
                        .filter(|q| *q != last && !done[id(*q)] && (of[id(*q)] != from || line.len() > 3))
                        .min_by_key(|q| (of[id(*q)] == usize::MAX, (q.0 - p.0).abs() + (q.1 - p.1).abs()));
                    match next {
                        Some(q) => (last, p) = (p, q),
                        None => break from,
                    }
                };
                // 隣り合う節どうしの線は、両側から見つかる
                if line.len() == 1 && to < from {
                    continue;
                }
                line.push(nodes[to].0);
                edges.push(Some(Edge { ends: [from, to], line }));
            }
        }
        // どこにもつながらない輪
        let mut rings = vec![];
        for &s in &all {
            if done[id(s)] || of[id(s)] != usize::MAX {
                continue;
            }
            let (mut line, mut p) = (vec![], s);
            loop {
                done[id(p)] = true;
                line.push(center(p));
                match near(p).filter(|q| !done[id(*q)]).min_by_key(|q| (q.0 - p.0).abs() + (q.1 - p.1).abs()) {
                    Some(q) => p = q,
                    None => break,
                }
            }
            if line.len() > 8 {
                rings.push(line);
            }
        }
        Graph { nodes, edges, rings }
    }
    fn at(&self, n: usize) -> Vec<(usize, usize)> {
        self.edges.iter().enumerate().filter_map(|(i, e)| Some((i, e.as_ref()?))).flat_map(|(i, e)| (0..2).filter(move |&s| e.ends[s] == n).map(move |s| (i, s))).collect()
    }
    /// 角から生えた短いひげを落とし、近い分かれ目を1つにする。
    fn tidy(&mut self) {
        loop {
            // 一番短いひげから落とす
            let hair = (self.edges.iter().enumerate())
                .filter_map(|(i, e)| {
                    let e = e.as_ref()?;
                    let degree = e.ends.map(|n| self.at(n).len());
                    let root = match degree {
                        [1, d] if d > 2 => e.ends[1],
                        [d, 1] if d > 2 => e.ends[0],
                        _ => return None,
                    };
                    let len = length(&e.line);
                    (len < self.nodes[root].1 * 1.42 + 1.5).then_some((i, len))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = hair {
                self.edges[i] = None;
                self.fuse();
                continue;
            }
            let short = self.edges.iter().position(|e| {
                e.as_ref().is_some_and(|e| {
                    let r = self.nodes[e.ends[0]].1.max(self.nodes[e.ends[1]].1);
                    let ends = e.ends.map(|n| self.at(n).len());
                    e.ends[0] != e.ends[1] && ends[0] > 2 && ends[1] > 2 && length(&e.line) < r * 1.5 + 1.0
                })
            });
            let Some(i) = short else { break };
            let Some(e) = self.edges[i].take() else { break };
            let [a, b] = e.ends;
            let mid = self.nodes[a].0.midpoint(self.nodes[b].0);
            self.nodes[a] = (mid, self.nodes[a].1.max(self.nodes[b].1));
            for e in self.edges.iter_mut().flatten() {
                for s in 0..2 {
                    if e.ends[s] == a || e.ends[s] == b {
                        e.ends[s] = a;
                        let k = if s == 0 { 0 } else { e.line.len() - 1 };
                        e.line[k] = mid;
                    }
                }
            }
        }
    }
    /// 線が2本だけ残った節は、つないで1本にする。
    fn fuse(&mut self) {
        for n in 0..self.nodes.len() {
            let [(i, s), (j, t)] = self.at(n)[..] else { continue };
            if i == j {
                // 輪になった
                if let Some(mut e) = self.edges[i].take() {
                    e.line.pop();
                    self.rings.push(e.line);
                }
                continue;
            }
            let (Some(mut a), Some(mut b)) = (self.edges[i].take(), self.edges[j].take()) else { continue };
            if s == 0 {
                (a.ends, a.line) = ([a.ends[1], a.ends[0]], a.line.into_iter().rev().collect());
            }
            if t == 1 {
                (b.ends, b.line) = ([b.ends[1], b.ends[0]], b.line.into_iter().rev().collect());
            }
            a.line.extend(b.line.drain(1..));
            self.edges[i] = Some(Edge { ends: [a.ends[0], b.ends[1]], line: a.line });
        }
    }
}

fn length(l: &[Point]) -> f64 {
    l.windows(2).map(|w| w[0].distance(w[1])).sum()
}
/// 端から`skip`だけ離れた所から、`span`の長さで見た、節から出ていく向き。
fn heading(l: &[Point], skip: f64, span: f64) -> Vec2 {
    let (mut run, mut a) = (0.0, None);
    for w in l.windows(2) {
        run += w[0].distance(w[1]);
        if a.is_none() && run >= skip {
            a = Some(w[1]);
        }
        if run >= skip + span {
            return (w[1] - a.unwrap_or(l[0])).normalize_or(w[1] - l[0]);
        }
    }
    let end = l[l.len() - 1];
    let a = a.filter(|a| a.distance(end) > span * 0.3).unwrap_or(l[0]);
    (end - a).normalize_or(Vec2::new(1.0, 0.0))
}
trait Unit {
    fn normalize_or(self, o: Vec2) -> Vec2;
}
impl Unit for Vec2 {
    fn normalize_or(self, o: Vec2) -> Vec2 {
        let v = if self.hypot() > 1e-9 { self } else { o };
        if v.hypot() > 1e-9 { v / v.hypot() } else { Vec2::new(1.0, 0.0) }
    }
}
/// 始まりから`len`だけ切り落とす。
fn trimmed(l: &[Point], len: f64) -> Vec<Point> {
    let mut left = len;
    for (i, w) in l.windows(2).enumerate() {
        let d = w[0].distance(w[1]);
        if d > left {
            let mut out = vec![w[0].lerp(w[1], left / d)];
            out.extend_from_slice(&l[i + 1..]);
            return out;
        }
        left -= d;
    }
    l[l.len().saturating_sub(2)..].to_vec()
}

/// 字の輪郭から、組む線を取り出す。
fn limbs(path: &BezPath) -> Vec<Limb> {
    let b = path.bounding_box();
    if !(b.width() > 1e-3 && b.height() > 1e-3 && b.width() < 8.0 && b.height() < 8.0) {
        return vec![];
    }
    let origin = b.origin() - Vec2::new(2.0, 2.0) / N;
    let mut g = Grid::of(path, origin);
    let depth = g.depth();
    let solid = g.on.clone();
    let (gw, gh) = (g.w, g.h);
    let inside = |p: Point| p.x >= 0.0 && p.y >= 0.0 && p.x < gw as f64 && p.y < gh as f64 && solid[p.y as usize * gw as usize + p.x as usize];
    // 線の太さの半分。端や分かれ目の近くは当てにならないので、途中の真ん中の値を取る
    let half = |l: &[Point]| {
        let mut v: Vec<f32> = l.iter().map(|p| depth[p.y as usize * gw as usize + p.x as usize]).collect();
        v.sort_by(f32::total_cmp);
        v[v.len() / 2] as f64
    };
    g.thin();
    let mut graph = Graph::of(&g, &depth);
    graph.tidy();
    let back = |p: Point| origin + p.to_vec2() / N;
    let mut out: Vec<Limb> = graph.rings.iter().map(|r| Limb { line: smooth(r, true, &inside), closed: true, free: [false; 2] }).collect();

    // 分かれ目ごとに、まっすぐ続く2本を1本とみなす
    let mut mate: HashMap<(usize, usize), (usize, usize)> = Default::default();
    for (n, (_, r)) in graph.nodes.iter().enumerate() {
        let list = graph.at(n);
        if list.len() < 3 {
            continue;
        }
        let dirs: Vec<Vec2> = (list.iter())
            .map(|&(i, s)| {
                let Some(e) = &graph.edges[i] else { return Vec2::ZERO };
                let l: Vec<Point> = if s == 0 { e.line.clone() } else { e.line.iter().rev().copied().collect() };
                heading(&l, r * 1.3 + 1.0, r * 2.0 + 6.0)
            })
            .collect();
        let mut pairs: Vec<(f64, usize, usize)> =
            (0..list.len()).flat_map(|a| (a + 1..list.len()).map(move |b| (a, b))).map(|(a, b)| (dirs[a].dot(dirs[b]), a, b)).filter(|p| p.0 < -0.72).collect();
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut used = vec![false; list.len()];
        for (_, a, b) in pairs {
            if !used[a] && !used[b] {
                (used[a], used[b]) = (true, true);
                mate.insert(list[a], list[b]);
                mate.insert(list[b], list[a]);
            }
        }
    }
    // つないだ線。分かれ目のまわりは中心がぶれるので、切ってからつなぎ直す
    let mut taken = vec![false; graph.edges.len()];
    let order: Vec<(usize, usize)> = (0..graph.edges.len())
        .flat_map(|i| [(i, 0), (i, 1)])
        .filter(|k| graph.edges[k.0].is_some() && !mate.contains_key(k))
        .chain((0..graph.edges.len()).filter(|&i| graph.edges[i].is_some()).map(|i| (i, 0)))
        .collect();
    let mut joints: Vec<(usize, usize, usize)> = vec![];
    for start in order {
        if taken[start.0] {
            continue;
        }
        let (mut line, mut at): (Vec<Point>, _) = (vec![], start);
        let first = graph.edges[start.0].as_ref().map_or(0, |e| e.ends[start.1]);
        let (last, ring) = loop {
            let Some(e) = &graph.edges[at.0] else { break (first, false) };
            taken[at.0] = true;
            let (from, to) = (e.ends[at.1], e.ends[1 - at.1]);
            let mut l: Vec<Point> = if at.1 == 0 { e.line.clone() } else { e.line.iter().rev().copied().collect() };
            let len = length(&l);
            for n in [from, to] {
                let r = graph.nodes[n].1;
                let own = half(&e.line);
                match graph.at(n).len() {
                    // 線の端は、斜めに切った角の方へ曲がるので、手前の向きのまま伸ばし直す
                    1 => {
                        l = trimmed(&l, (own * 2.2 + 1.0).min(len * 0.35));
                        let dir = heading(&l, 0.0, own + 8.0);
                        // 元の字の端まで
                        let mut end = l[0];
                        while inside(end - dir) {
                            end -= dir;
                        }
                        l.insert(0, end);
                    }
                    0..=2 => {}
                    _ => l = trimmed(&l, (r * 1.2 + 1.0).min(len * 0.4)),
                }
                l.reverse();
            }
            line.extend(l);
            match mate.get(&(at.0, 1 - at.1)) {
                Some(next) if *next == start => break (to, true),
                Some(next) if !taken[next.0] => at = *next,
                _ => break (to, false),
            }
        };
        let k = out.len();
        let free = [first, last].map(|n| graph.at(n).len() == 1 && !ring);
        for (s, n) in [first, last].into_iter().enumerate() {
            if !ring && !free[s] {
                joints.push((k, s, n));
            }
        }
        out.push(Limb { line: smooth(&line, ring, &inside), closed: ring, free });
    }
    // 途中で終わる線は、ぶつかる相手の線まで伸ばす
    for &(k, s, n) in &joints {
        let (c, r) = graph.nodes[n];
        let others: Vec<&Limb> = (out.iter().enumerate()).filter(|(i, _)| *i != k).map(|o| o.1).collect();
        let l = &out[k].line;
        let (end, back) = if s == 0 { (l[0], l[1.min(l.len() - 1)]) } else { (l[l.len() - 1], l[l.len().saturating_sub(2)]) };
        let dir = (end - back).normalize_or(c - end);
        let reach = end.distance(c) + r * 2.5 + 3.0;
        let ray = kurbo::Line::new(end - dir * 1.5, end + dir * reach);
        let mut hit: Option<(f64, Point)> = None;
        for o in &others {
            for w in o.line.windows(2).map(|w| (w[0], w[1])).chain(o.closed.then(|| (o.line[o.line.len() - 1], o.line[0]))) {
                let side = kurbo::Line::new(w.0, w.1);
                if let Some(p) = ray.crossing_point(side).filter(|p| side.nearest(*p, 1e-6).distance_sq < 0.3 && ray.nearest(*p, 1e-6).distance_sq < 1e-3) {
                    let d = p.distance(end);
                    if p.distance(c) < r * 2.5 + 4.0 && hit.is_none_or(|h| d < h.0) {
                        hit = Some((d, p));
                    }
                }
            }
        }
        let to = hit.map_or(c, |h| h.1);
        let l = &mut out[k].line;
        if s == 0 { l.insert(0, to) } else { l.push(to) }
    }
    // 点のような小さな形は、1点になる
    if out.is_empty() && solid.contains(&true) {
        let c = (b.center() - origin) * N;
        let half = Vec2::new((b.width() - b.height()).max(0.0), (b.height() - b.width()).max(0.0)) * N / 2.0;
        out.push(Limb { line: vec![(c - half - Vec2::new(0.01, 0.0)).to_point(), (c + half + Vec2::new(0.01, 0.0)).to_point()], closed: false, free: [true; 2] });
    }
    for l in &mut out {
        l.line.iter_mut().for_each(|p| *p = back(*p));
    }
    out
}

/// 階段状の線をならして、要る点だけを残す。角は、両側のまっすぐな線を伸ばして立てる。
fn smooth(l: &[Point], closed: bool, inside: &dyn Fn(Point) -> bool) -> Vec<Point> {
    if l.len() < 3 {
        return l.to_vec();
    }
    let n = l.len();
    let at = |i: isize| if closed { l[i.rem_euclid(n as isize) as usize] } else { l[i.clamp(0, n as isize - 1) as usize] };
    let soft: Vec<Point> = (0..n as isize)
        .map(|i| {
            // 端の点が内側へ縮まないよう、端に近い所ほど、ならす幅を狭くする
            let r = if closed { 4 } else { 4.min(i).min(n as isize - 1 - i) };
            let (mut s, mut w) = (Vec2::ZERO, 0.0);
            for j in -r..=r {
                let k = (r + 1 - j.abs()) as f64;
                s += at(i + j).to_vec2() * k;
                w += k;
            }
            (s / w).to_point()
        })
        .collect();
    let mut keep = if closed {
        let far = (0..n).max_by(|&a, &b| soft[a].distance(soft[0]).total_cmp(&soft[b].distance(soft[0]))).unwrap_or(n / 2);
        let mut a = few(&soft[..=far], 1.1);
        let mut tail = soft[far..].to_vec();
        tail.push(soft[0]);
        a.pop();
        a.extend(few(&tail, 1.1));
        a.pop();
        a
    } else {
        few(&soft, 1.1)
    };
    corners(&mut keep, closed, inside);
    // ほぼ水平・垂直な線は、ぴったりそろえる
    let n = keep.len();
    for i in 0..if closed { n } else { n - 1 } {
        let (p, q) = (keep[i], keep[(i + 1) % n]);
        let (dx, dy) = ((q.x - p.x).abs(), (q.y - p.y).abs());
        let mid = p.midpoint(q);
        if dx > 14.0 && dy < (dx * 0.05).min(3.0) {
            (keep[i].y, keep[(i + 1) % n].y) = (mid.y, mid.y);
        } else if dy > 14.0 && dx < (dy * 0.05).min(3.0) {
            (keep[i].x, keep[(i + 1) % n].x) = (mid.x, mid.x);
        }
    }
    keep
}
/// 線から`slack`より離れない範囲で、点を減らす（Ramer–Douglas–Peuckerの方法）。
fn few(l: &[Point], slack: f64) -> Vec<Point> {
    let (Some(&a), Some(&b)) = (l.first(), l.last()) else { return vec![] };
    let side = kurbo::Line::new(a, b);
    let far = (1..l.len().saturating_sub(1)).map(|i| (side.nearest(l[i], 1e-9).distance_sq, i)).max_by(|a, b| a.0.total_cmp(&b.0));
    match far {
        Some((d, i)) if d > slack * slack => {
            let mut out = few(&l[..=i], slack);
            out.pop();
            out.extend(few(&l[i..], slack));
            out
        }
        _ => vec![a, b],
    }
}
/// 角の取れた曲がり目を、1つの点の角に戻す。
fn corners(l: &mut Vec<Point>, closed: bool, inside: &dyn Fn(Point) -> bool) {
    let mut i = 0;
    while i < l.len() {
        let n = l.len();
        // 短い線を1〜4本挟んで、大きく曲がっている所を探す
        let found = (1..=4usize).filter(|k| n > k + 2 && (closed || (i > 0 && i + k + 1 < n))).find_map(|k| {
            let at = |j: usize| l[j % n];
            let (p, a, b, q) = (at(i + n - 1), at(i), at(i + k), at(i + k + 1));
            let short: f64 = (i..i + k).map(|j| at(j).distance(at(j + 1))).sum();
            let (u, v) = (a - p, q - b);
            let turn = u.normalize_or(u).dot(v.normalize_or(v)).clamp(-1.0, 1.0).acos().to_degrees();
            if !(50.0..168.0).contains(&turn) || short > 26.0 || u.hypot() < short * 1.6 || v.hypot() < short * 1.6 {
                return None;
            }
            let c = kurbo::Line::new(p, a).crossing_point(kurbo::Line::new(b, q))?;
            let far = short * 2.2 + 2.0;
            // 戻る向きに交わる時は、角ではない
            ((c - a).dot(u) >= -1.0 && (c - b).dot(v) <= 1.0 && c.distance(a) < far && c.distance(b) < far).then_some((k, c))
        });
        if let Some((k, c)) = found {
            // 元の字より外へは、とがらせない
            let mid = l[i].midpoint(l[(i + k) % n]);
            l[i] = (0..=20).map(|j| c.lerp(mid, j as f64 / 20.0)).find(|p| inside(*p)).unwrap_or(mid);
            let mut gone: Vec<usize> = (i + 1..=i + k).map(|j| j % n).collect();
            gone.sort_unstable_by(|a, b| b.cmp(a));
            for j in gone {
                l.remove(j);
            }
        }
        i += 1;
    }
}

/// 点の並びを、なめらかな線にする。大きく曲がる所は、角のまま残す。
fn curve(l: &[Point], closed: bool) -> BezPath {
    let mut out = BezPath::new();
    let n = l.len();
    if n < 2 {
        return out;
    }
    let at = |i: isize| l[i.rem_euclid(n as isize) as usize];
    let tangent = |i: usize| -> Option<Vec2> {
        if !closed && (i == 0 || i + 1 == n) {
            return None;
        }
        let (a, b) = (at(i as isize) - at(i as isize - 1), at(i as isize + 1) - at(i as isize));
        let (x, y) = (a.hypot(), b.hypot());
        let (u, v) = (a.normalize_or(a), b.normalize_or(b));
        // 長いまっすぐな線の方の向きを、強く残す
        (u.dot(v) > 0.72).then(|| (u * x + v * y).normalize_or(u))
    };
    out.move_to(l[0]);
    for i in 0..if closed { n } else { n - 1 } {
        let (p, q) = (l[i], l[(i + 1) % n]);
        let (a, b) = (tangent(i), tangent((i + 1) % n));
        let (d, chord) = (p.distance(q) * 0.36, (q - p).normalize_or(q - p));
        match (a, b) {
            (None, None) => out.line_to(q),
            _ => out.curve_to(p + a.unwrap_or(b.map_or(chord, |b| mirror(b, chord))) * d, q - b.unwrap_or(a.map_or(chord, |a| mirror(a, chord))) * d, q),
        }
    }
    if closed {
        out.close_path();
    }
    out
}
fn mirror(v: Vec2, axis: Vec2) -> Vec2 {
    let m = axis * (2.0 * v.dot(axis)) - v;
    ((m + axis) / 2.0).normalize_or(axis)
}

/// 直角に近い角で、線を分ける。一緒に返すのは、始まりと終わりが角かどうか。
fn at_corners(l: &Limb) -> Vec<(Limb, [bool; 2])> {
    let n = l.line.len();
    let sharp = |i: usize| {
        let (p, a, q) = (l.line[(i + n - 1) % n], l.line[i], l.line[(i + 1) % n]);
        let (u, v) = (a - p, q - a);
        let turn = u.normalize_or(u).dot(v.normalize_or(v)).clamp(-1.0, 1.0).acos().to_degrees();
        (55.0..125.0).contains(&turn) && u.hypot().min(v.hypot()) > 0.08
    };
    let at: Vec<usize> = if l.closed { (0..n).filter(|&i| sharp(i)).collect() } else { (1..n.saturating_sub(1)).filter(|&i| sharp(i)).collect() };
    if at.is_empty() {
        return vec![(l.clone(), [false; 2])];
    }
    if l.closed {
        // 輪は、最初の角から始めて、そこで終わる
        return (0..at.len())
            .map(|k| {
                let (from, to) = (at[k], if k + 1 < at.len() { at[k + 1] } else { at[0] + n });
                (Limb { line: (from..=to).map(|i| l.line[i % n]).collect(), closed: false, free: [false; 2] }, [true; 2])
            })
            .collect();
    }
    let ends: Vec<usize> = std::iter::once(0).chain(at).chain([n - 1]).collect();
    let last = ends.len() - 2;
    (0..=last).map(|k| (Limb { line: l.line[ends[k]..=ends[k + 1]].to_vec(), closed: false, free: [k == 0 && l.free[0], k == last && l.free[1]] }, [k > 0, k < last])).collect()
}

impl Bones {
    /// 線ごとの輪郭。続けて並べると、1つの字になる。
    fn outlines(&self, list: &[Limb]) -> Vec<BezPath> {
        let w = self.width.clamp(0.004, 0.4);
        let style =
            kurbo::Stroke::new(w).with_caps(if self.round { Cap::Round } else { Cap::Butt }).with_join(if self.round { Join::Round } else { Join::Miter }).with_miter_limit(3.0);
        // 平らな端の線は、角で分ける。紙のテープを1本ずつ貼ったように、角で重なる
        let split: Vec<(Limb, [bool; 2])> = list.iter().flat_map(|l| if self.round { vec![(l.clone(), [false; 2])] } else { at_corners(l) }).collect();
        (split.iter())
            .map(|(l, corner)| {
                let mut line = l.line.clone();
                for (s, free) in l.free.into_iter().enumerate().filter(|_| !l.closed) {
                    if s == 1 {
                        line.reverse();
                    }
                    if corner[s] {
                        let dir = (line[0] - line[1]).normalize_or(Vec2::new(1.0, 0.0));
                        line[0] += dir * (w / 2.0);
                    }
                    match free {
                        _ if corner[s] => {}
                        // 丸い端がはみ出す分だけ短くして、元の字の大きさを保つ
                        true if self.round && length(&line) > w => line = trimmed(&line, w / 2.0),
                        true => {}
                        false if self.gap > 0.0 && length(&line) > (self.gap + w) * 1.5 => line = trimmed(&line, self.gap + w / 2.0 + if self.round { w / 2.0 } else { 0.0 }),
                        false => {}
                    }
                    if s == 1 {
                        line.reverse();
                    }
                }
                let mut p = kurbo::stroke(curve(&line, l.closed), &style, &StrokeOpts::default(), w * 0.004 + 1e-5);
                if self.ball > 1.0 {
                    let ends = [line[0], line[line.len() - 1]];
                    for (c, _) in ends.into_iter().zip(l.free).filter(|e| e.1 && !l.closed) {
                        p.extend(Circle::new(c, w * self.ball / 2.0).path_elements(1e-4));
                    }
                }
                p
            })
            .collect()
    }
}

/// 一度調べた字の、線の組。打ち直したり、太さを変えたりするたびに調べ直さないため
static KNOWN: Mutex<Option<HashMap<Vec<i32>, Arc<Vec<Limb>>>>> = Mutex::new(None);

fn known(path: &BezPath) -> Arc<Vec<Limb>> {
    let at = path.bounding_box().origin();
    let key: Vec<i32> = (path.elements().iter())
        .flat_map(|e| {
            let p = |p: Point| ((p - at) * 1e4).to_point().round();
            let (n, list) = match *e {
                PathEl::MoveTo(a) => (0, vec![p(a)]),
                PathEl::LineTo(a) => (1, vec![p(a)]),
                PathEl::QuadTo(a, b) => (2, vec![p(a), p(b)]),
                PathEl::CurveTo(a, b, c) => (3, vec![p(a), p(b), p(c)]),
                PathEl::ClosePath => (4, vec![]),
            };
            std::iter::once(n).chain(list.into_iter().flat_map(|p| [p.x as i32, p.y as i32]))
        })
        .collect();
    let lock = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(l) = lock().get_or_insert_default().get(&key) {
        return l.clone();
    }
    let list = Arc::new(limbs(&(Affine::translate(-at.to_vec2()) * path.clone())));
    let mut all = lock();
    let all = all.get_or_insert_default();
    if all.len() >= 1500 {
        all.clear();
    }
    all.insert(key, list.clone());
    list
}

/// 字の輪郭を、線で組んだ字に変える。字ごとに、線の1本ずつの輪郭を返す。`size`は字の大きさ。
pub fn boned(list: &[&BezPath], size: f64, bones: &Bones) -> Vec<Vec<BezPath>> {
    let size = size.max(1e-6);
    (list.par_iter())
        .map(|p| {
            let m = Affine::translate(p.bounding_box().origin().to_vec2()) * Affine::scale(size);
            bones.outlines(&known(&(m.inverse() * (*p).clone()))).into_iter().map(|p| m * p).collect()
        })
        .collect()
}
