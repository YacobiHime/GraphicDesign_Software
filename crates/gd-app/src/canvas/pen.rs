//! ペン。点を置いて線や形を作り、後から点を動かして直す。

use eframe::egui::{Color32, Painter, Pos2, Rect as SRect, Shape as Draw, Stroke as Pen, StrokeKind, vec2};
use gd_core::{
    kurbo::{Affine, ParamCurve, ParamCurveNearest, PathSeg, Point, Vec2},
    *,
};

use super::{Kind, region::flat};
use crate::{
    App,
    state::{Drawing, Tab, View},
};

/// つかめる物。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Grab {
    Point(usize),
    Before(usize),
    After(usize),
}

const NEAR: f32 = 9.0;

/// 選んでいる線。穴や離れた部分のある形では、線が何本もある。点の番号は、全部の線を通して数える。
struct Lines {
    id: Id,
    parts: Vec<Vec<Node>>,
    /// 1本目が閉じているか。2本目からは、いつも閉じている
    closed: bool,
    /// 作業台への変形
    m: Affine,
}

impl Lines {
    fn len(&self) -> usize {
        self.parts.iter().map(Vec::len).sum()
    }
    /// 通しの番号`i`の点が、どの線の何番目か。
    fn spot(&self, mut i: usize) -> Option<(usize, usize)> {
        for (k, p) in self.parts.iter().enumerate() {
            if i < p.len() {
                return Some((k, i));
            }
            i -= p.len();
        }
        None
    }
    fn start(&self, part: usize) -> usize {
        self.parts[..part].iter().map(Vec::len).sum()
    }
    fn is_closed(&self, part: usize) -> bool {
        part > 0 || self.closed
    }
    fn get(&self, i: usize) -> Option<&Node> {
        self.spot(i).map(|(k, j)| &self.parts[k][j])
    }
    fn get_mut(&mut self, i: usize) -> Option<&mut Node> {
        self.spot(i).map(|(k, j)| &mut self.parts[k][j])
    }
    /// 番号と、その点。つまみを見せる点なら、続きがtrue。
    fn all(&self, picked: Option<usize>) -> impl Iterator<Item = (usize, &Node, bool)> {
        let picked = picked.and_then(|i| self.spot(i));
        self.parts.iter().enumerate().flat_map(move |(k, p)| {
            let (from, near) = (self.start(k), picked.filter(|s| s.0 == k).map(|s| s.1));
            p.iter().enumerate().map(move |(j, n)| (from + j, n, shows_handles(near, j, p.len(), self.is_closed(k))))
        })
    }
}

impl Tab {
    /// 選んでいる、点を直せる線。
    fn nodes(&self) -> Option<Lines> {
        let l = self.one()?;
        let Content::Shape(s) = &l.content else { return None };
        (s.kind == ShapeKind::Path).then(|| Lines { id: l.id, parts: s.parts(), closed: s.closed, m: Affine::translate(self.origin(l.id)) * l.xf.affine() })
    }
    /// 点を変える。ほかの点が動かないよう、位置を合わせ直す。
    fn set_nodes(&mut self, n: &Lines) {
        let Some(l) = self.doc.layer_mut(n.id) else { return };
        l.keep_mask(|l| {
            let m = l.xf.affine();
            let Content::Shape(s) = &mut l.content else { return };
            let at = s.set_parts(&n.parts, n.closed);
            l.xf.pin(Point::ZERO, m * at);
        });
    }
    /// 描きかけの線。元に戻すなどでなくなっていれば、終わったことにする。
    pub fn drawing(&mut self) -> Option<Drawing> {
        if let Some(Drawing::On(id)) = self.drawing
            && !self.nodes().is_some_and(|n| n.id == id && !n.closed)
        {
            self.drawing = None;
        }
        self.drawing
    }
    /// 選んでいる点。
    pub fn picked_node(&self) -> Option<usize> {
        let n = self.nodes()?;
        self.node.filter(|&i| i < n.len())
    }
    pub fn node_is_curve(&self) -> bool {
        self.nodes().zip(self.picked_node()).is_some_and(|(n, i)| n.get(i).is_some_and(|n| n.before != [0.0; 2] || n.after != [0.0; 2]))
    }

    /// 角と曲線を切り替える。
    pub fn turn_node(&mut self, i: usize) {
        let Some(mut all) = self.nodes() else { return };
        let Some((k, j)) = all.spot(i) else { return };
        let closed = all.is_closed(k);
        let nodes = &mut all.parts[k];
        let (len, n) = (nodes.len(), nodes[j]);
        if n.before != [0.0; 2] || n.after != [0.0; 2] {
            (nodes[j].before, nodes[j].after) = ([0.0; 2], [0.0; 2]);
        } else {
            // 前後の点を結ぶ向きに、なめらかなつまみを出す
            let prev = if j > 0 { Some(j - 1) } else { closed.then_some(len - 1) }.map(|k| nodes[k].point());
            let next = if j + 1 < len { Some(j + 1) } else { closed.then_some(0) }.map(|k| nodes[k].point());
            let p = n.point();
            let (a, b) = (prev.unwrap_or(p), next.unwrap_or(p));
            let dir = (b - a) / (b - a).hypot().max(1e-6);
            let (x, y) = (dir * (p - a).hypot() / 3.0, dir * (b - p).hypot() / 3.0);
            (nodes[j].before, nodes[j].after) = ([-x.x, -x.y], [y.x, y.y]);
        }
        self.change_nodes("点の曲がり方を変更", &all);
        self.node = Some(i);
    }

    /// 線を変えて、1回の操作として覚える。
    fn change_nodes(&mut self, label: &str, n: &Lines) {
        self.edit(label, None, |_| {});
        let before = (self.doc.has_links() || self.doc.has_slots()).then(|| self.doc.clone());
        self.set_nodes(n);
        before.into_iter().for_each(|b| self.sync(&b));
    }

    /// 点を消す。形にならなくなった線は、線ごと消す。
    pub fn drop_node(&mut self, i: usize) {
        let Some(mut n) = self.nodes() else { return };
        let Some((k, j)) = n.spot(i) else { return };
        n.parts[k].remove(j);
        if n.parts.len() == 1 {
            n.closed &= n.parts[0].len() > 2;
        } else if n.parts[k].len() < 3 {
            n.parts.remove(k);
        }
        if n.parts[0].len() < 2 {
            self.edit("点を消す", None, |d| drop(d.remove(n.id)));
        } else {
            self.change_nodes("点を消す", &n);
        }
        self.node = None;
    }

    /// 描きかけの線を、1点だけ戻す。戻す物があったか。
    pub fn step_back(&mut self) -> bool {
        match self.drawing() {
            None => false,
            Some(Drawing::First(_)) => {
                self.drawing = None;
                true
            }
            Some(Drawing::On(_)) => {
                let Some(mut n) = self.nodes() else { return false };
                n.parts[0].pop();
                if let [first] = n.parts[0][..] {
                    self.edit("最後の点を取り消す", None, |d| drop(d.remove(n.id)));
                    self.drawing = Some(Drawing::First(moved(&first, n.m)));
                } else {
                    self.change_nodes("最後の点を取り消す", &n);
                    self.node = Some(n.len() - 1);
                }
                true
            }
        }
    }
}

/// 点を別の座標へ移す。
fn moved(n: &Node, m: Affine) -> Node {
    let c = m.as_coeffs();
    let turn = |v: [f64; 2]| [c[0] * v[0] + c[2] * v[1], c[1] * v[0] + c[3] * v[1]];
    let p = m * n.point();
    Node { at: [p.x, p.y], before: turn(n.before), after: turn(n.after) }
}
/// 縦・横・斜め45度に揃える。
fn straight(from: Point, to: Point) -> Point {
    let v = to - from;
    let a = (v.atan2() / std::f64::consts::FRAC_PI_4).round() * std::f64::consts::FRAC_PI_4;
    from + Vec2::from_angle(a) * v.hypot()
}

impl App {
    pub(super) fn down_pen(&mut self, pos: Pos2, d: Point, alt: bool, shift: bool) {
        let t = &mut self.tabs[self.cur];
        let v = t.view;
        let near = |p: Point| v.to_screen(p).distance(pos) < NEAR;
        let old = t.drawing();
        match old {
            Some(Drawing::First(first)) => {
                if near(first.point()) {
                    return;
                }
                let d = if shift { straight(first.point(), d) } else { d };
                self.begin(pos, d, Kind::Pen { old, node: 1, closing: false });
                self.first_line(first, d);
            }
            Some(Drawing::On(_)) => {
                let Some(mut n) = t.nodes() else { return };
                let (m, nodes) = (n.m, &mut n.parts[0]);
                let last = nodes.len() - 1;
                // 最後の点をもう一度押すと（ダブルクリックでも）描き終わり
                if near(m * nodes[last].point()) {
                    t.drawing = None;
                    return;
                }
                let closing = nodes.len() > 1 && near(m * nodes[0].point());
                let d = if shift && !closing { straight(m * nodes[last].point(), d) } else { d };
                self.begin(pos, d, Kind::Pen { old, node: if closing { 0 } else { last + 1 }, closing });
                let t = &mut self.tabs[self.cur];
                if closing {
                    t.drawing = None;
                    t.node = Some(0);
                } else {
                    nodes.push(Node::corner(m.inverse() * d));
                    t.node = Some(last + 1);
                }
                n.closed = closing;
                t.set_nodes(&n);
            }
            None => {
                if let Some(g) = self.grab_at(pos) {
                    return self.down_node(pos, d, g, alt);
                }
                if alt {
                    return self.pick_color(d);
                }
                if self.split_at(pos, d) {
                    return;
                }
                let t = &mut self.tabs[self.cur];
                t.select(vec![]);
                t.node = None;
                self.begin(pos, d, Kind::Pen { old, node: 0, closing: false });
                self.tabs[self.cur].drawing = Some(Drawing::First(Node::corner(d)));
            }
        }
    }

    /// 2つ目の点を置いた時に、線のレイヤーを作る。
    fn first_line(&mut self, first: Node, d: Point) {
        let line = (!self.set.line_fill).then_some(self.set.line_width.max(0.5));
        let color = self.color;
        let t = &mut self.tabs[self.cur];
        if let Some(s) = t.doc.screens.iter().rev().find(|s| s.rect().contains(first.point())) {
            t.screen = s.id;
        }
        let Some(o) = t.doc.screen(t.screen).map(Screen::origin) else { return };
        let at = t.anchor();
        let m = Affine::translate(-o);
        let mut s = Shape { fill: Fill::Solid(color), line, ..Default::default() };
        let p = s.set_nodes(&[moved(&first, m), Node::corner(m * d)], false);
        let id = t.doc.new_id();
        let mut l = Layer::new(id, Content::Shape(s));
        l.xf = Xf::at(p.x, p.y);
        t.doc.insert(at, l);
        t.select(vec![id]);
        t.drawing = Some(Drawing::On(id));
        t.node = Some(1);
    }

    /// 点を置いたまま引くと、曲線になる。
    pub(super) fn drag_pen(&mut self, start: Point, d: Point, node: usize, closing: bool, shift: bool) {
        let d = if shift { straight(start, d) } else { d };
        let t = &mut self.tabs[self.cur];
        if let Some(Drawing::First(n)) = &mut t.drawing {
            let v = d - n.point();
            (n.before, n.after) = ([-v.x, -v.y], [v.x, v.y]);
            return;
        }
        let Some(mut all) = t.nodes() else { return };
        let q = all.m.inverse() * d;
        let Some(n) = all.get_mut(node) else { return };
        let v = q - n.point();
        n.before = [-v.x, -v.y];
        // 閉じる時は、描き始めに決めた曲がり方を残す
        if !closing {
            n.after = [v.x, v.y];
        }
        t.set_nodes(&all);
    }

    // ---- 描いた後に直す

    /// 押した所の点かつまみ。
    pub(super) fn grab_at(&self, pos: Pos2) -> Option<Grab> {
        let t = &self.tabs[self.cur];
        let all = t.nodes()?;
        let at = |p: Point| t.view.to_screen(all.m * p).distance(pos);
        let mut best: Option<(f32, Grab)> = None;
        let mut see = |dist: f32, g: Grab| {
            if dist < NEAR && best.is_none_or(|b| dist < b.0) {
                best = Some((dist, g));
            }
        };
        for (i, n, handles) in all.all(t.picked_node()) {
            // 重なっている時は、点を先につかめるようにする
            see(at(n.point()) - 3.0, Grab::Point(i));
            if handles {
                if n.before != [0.0; 2] {
                    see(at(n.before()), Grab::Before(i));
                }
                if n.after != [0.0; 2] {
                    see(at(n.after()), Grab::After(i));
                }
            }
        }
        best.map(|b| b.1)
    }

    fn down_node(&mut self, pos: Pos2, d: Point, g: Grab, alt: bool) {
        let t = &mut self.tabs[self.cur];
        if let Some(l) = t.one()
            && t.is_locked(l.id)
        {
            return self.say_with("固定されているので変えられません".into(), "固定を外す", crate::commands::Cmd::Lock);
        }
        if let Grab::Point(i) = g {
            if alt {
                return t.turn_node(i);
            }
            t.node = Some(i);
        }
        self.begin(pos, d, Kind::Node { grab: g, base: None });
    }

    pub(super) fn drag_node(&mut self, before: &Document, start: Point, d: Point, g: Grab, shift: bool, alt: bool) {
        let t = &mut self.tabs[self.cur];
        t.doc = before.clone();
        let Some(mut all) = t.nodes() else { return };
        let m = all.m;
        let q = m.inverse() * d;
        let (Grab::Point(i) | Grab::Before(i) | Grab::After(i)) = g;
        let Some(n) = all.get_mut(i) else { return };
        match g {
            Grab::Point(_) => {
                let mut v = d - start;
                if shift {
                    if v.x.abs() > v.y.abs() { v.y = 0.0 } else { v.x = 0.0 }
                }
                let p = m.inverse() * (m * n.point() + v);
                n.at = [p.x, p.y];
            }
            Grab::Before(_) | Grab::After(_) => {
                let first = matches!(g, Grab::Before(_));
                let q = if shift { m.inverse() * straight(m * n.point(), d) } else { q };
                let v = q - n.point();
                let (this, other) = if first { (&mut n.before, &mut n.after) } else { (&mut n.after, &mut n.before) };
                // 反対のつまみと一直線なら、なめらかなまま回す。Altを押すと、片方だけが動く
                let (a, b) = (Vec2::new(this[0], this[1]), Vec2::new(other[0], other[1]));
                let smooth = !alt && a.hypot() > 1e-6 && b.hypot() > 1e-6 && a.dot(b) < 0.0 && a.cross(b).abs() < a.hypot() * b.hypot() * 0.02;
                *this = [v.x, v.y];
                if smooth && v.hypot() > 1e-6 {
                    let o = -v / v.hypot() * b.hypot();
                    *other = [o.x, o.y];
                }
            }
        }
        t.set_nodes(&all);
    }

    /// 線の端を押すと続きを描き、途中を押すと点を足す。
    pub(super) fn split_at(&mut self, pos: Pos2, d: Point) -> bool {
        let t = &mut self.tabs[self.cur];
        let Some(mut all) = t.nodes() else { return false };
        if t.is_locked(all.id) {
            return false;
        }
        let m = all.m;
        let near = (all.parts.iter().enumerate())
            .flat_map(|(k, p)| (m * nodes_path(p, all.is_closed(k))).segments().enumerate().map(|(i, s)| (k, i, s, s.nearest(d, 0.01))).collect::<Vec<_>>())
            .min_by(|a, b| a.3.distance_sq.total_cmp(&b.3.distance_sq));
        let Some((k, i, seg, at)) = near else { return false };
        let from = all.start(k);
        let nodes = &mut all.parts[k];
        if at.distance_sq.sqrt() * t.view.zoom / t.view.ppp > 7.0 || i >= nodes.len() {
            return false;
        }
        let back = m.inverse();
        let next = (i + 1) % nodes.len();
        let mut new = Node::corner(back * seg.eval(at.t));
        if let PathSeg::Cubic(c) = seg {
            let (a, b) = (c.subsegment(0.0..at.t), c.subsegment(at.t..1.0));
            let part = |p: Point, o: Point| {
                let v = back * p - back * o;
                [v.x, v.y]
            };
            nodes[i].after = part(a.p1, a.p0);
            new.before = part(a.p2, a.p3);
            new.after = part(b.p1, b.p0);
            nodes[next].before = part(b.p2, b.p3);
        }
        nodes.insert(i + 1, new);
        // 足した点は、そのまま引いて動かせる
        self.begin(pos, d, Kind::Node { grab: Grab::Point(from + i + 1), base: None });
        let t = &mut self.tabs[self.cur];
        t.set_nodes(&all);
        t.node = Some(from + i + 1);
        if let Some(Kind::Node { base, .. }) = self.drag.as_mut().map(|g| &mut g.kind) {
            *base = Some(t.doc.clone());
        }
        true
    }

    /// 線の端から描き続ける。
    pub fn go_on(&mut self) {
        let t = &mut self.tabs[self.cur];
        let Some(mut n) = t.nodes().filter(|n| !n.closed) else { return };
        if t.picked_node() == Some(0) {
            n.parts[0].reverse();
            n.parts[0].iter_mut().for_each(|n| std::mem::swap(&mut n.before, &mut n.after));
            t.change_nodes("続きを描く", &n);
        }
        t.node = Some(n.len() - 1);
        t.drawing = Some(Drawing::On(n.id));
    }
    /// 選んだ点から、描き続けられるか。
    pub fn can_go_on(&self) -> bool {
        let t = &self.tabs[self.cur];
        t.drawing.is_none() && t.nodes().zip(t.picked_node()).is_some_and(|(n, i)| !n.closed && (i == 0 || i + 1 == n.len()))
    }

    // ---- 表示

    pub(super) fn pen_overlay(&mut self, q: &Painter, acc: Color32) {
        let busy = self.drag.is_some();
        let at = self.cursor_at.filter(|_| !busy);
        let t = &mut self.tabs[self.cur];
        let v = t.view;
        let drawing = t.drawing();
        let picked = t.picked_node();
        if let Some(Drawing::First(n)) = drawing {
            // まだレイヤーになっていない、1つ目の点
            preview(q, &v, &n, at, acc);
            draw_handles(q, &v, &n, acc);
            draw_node(q, v.to_screen(n.point()), true, acc);
            return;
        }
        let Some(all) = t.nodes() else { return };
        let m = all.m;
        for (k, p) in all.parts.iter().enumerate() {
            q.add(Draw::line(flat(&v, &(m * nodes_path(p, all.is_closed(k)))), Pen::new(1.5, acc)));
        }
        let nodes = &all.parts[0];
        let on = |p: Point| v.to_screen(m * p);
        if drawing.is_some()
            && let Some(n) = nodes.last()
        {
            let close = at.is_some_and(|a| nodes.len() > 1 && on(nodes[0].point()).distance(a) < NEAR);
            preview(q, &v, &moved(n, m), if close { Some(on(nodes[0].point())) } else { at }, acc);
            if close {
                q.circle_stroke(on(nodes[0].point()), 10.0, Pen::new(2.0, acc));
            }
        }
        for (_, n, _) in all.all(picked).filter(|a| a.2) {
            draw_handles(q, &v, &moved(n, m), acc);
        }
        for (i, n, _) in all.all(picked) {
            draw_node(q, on(n.point()), picked == Some(i), acc);
        }
    }
}

/// つまみを見せる点か。選んだ点と、その隣だけにして、線の上が散らからないようにする。
fn shows_handles(picked: Option<usize>, i: usize, len: usize, closed: bool) -> bool {
    picked.is_some_and(|p| p.abs_diff(i) < 2 || (closed && p.abs_diff(i) == len - 1))
}
fn draw_node(q: &Painter, at: Pos2, on: bool, acc: Color32) {
    q.rect(SRect::from_center_size(at, vec2(8.0, 8.0)), 0.0, if on { acc } else { Color32::WHITE }, Pen::new(1.6, if on { Color32::WHITE } else { acc }), StrokeKind::Middle);
}
fn draw_handles(q: &Painter, v: &View, n: &Node, acc: Color32) {
    for (off, p) in [(n.before, n.before()), (n.after, n.after())] {
        if off != [0.0; 2] {
            let (a, b) = (v.to_screen(n.point()), v.to_screen(p));
            q.line_segment([a, b], Pen::new(1.0, acc));
            q.circle(b, 4.0, Color32::WHITE, Pen::new(1.4, acc));
        }
    }
}
/// 次に押すとどうつながるかを、薄い線で見せる。
fn preview(q: &Painter, v: &View, last: &Node, at: Option<Pos2>, acc: Color32) {
    let Some(at) = at else { return };
    let path = nodes_path(&[*last, Node::corner(v.to_doc(at))], false);
    q.add(Draw::line(flat(v, &path), Pen::new(1.3, acc.gamma_multiply(0.6))));
}
