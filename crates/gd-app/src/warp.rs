//! 「変形」の道具。四隅・網目・なぞって直すの3つで、絵の形を変える。
//!
//! 線画と塗りのように分かれたレイヤーも、作業台の同じ場所は同じだけ動かすので、ずれない。
//! いつも始める前の画素から作り直すので、何度直しても絵は荒れない。

use std::sync::Arc;

use eframe::egui::{Color32, CursorIcon, Modifiers, Painter, Pos2, RichText, Shape as Draw, Stroke as Pen, Ui};
use gd_core::{
    kurbo::{Affine, BezPath, Point, Rect, Shape as _, Vec2},
    *,
};
use gd_render::{Raster, nine_patch};
use serde::{Deserialize, Serialize};

use crate::{
    App,
    commands::Cmd,
    shapes::become_shape,
    state::{BrushSet, Tab, Tool},
    theme::pal,
    widgets::{Bar, button, check, seg},
};

/// 引いている間に描き直す画素の目安。これより多い絵は、引いている間だけ粗く見せる
const QUICK: usize = 3_000_000;
/// なぞる時は、変わった所だけを描き直すので、もっと大きくても間に合う
const QUICK_RUB: usize = 9_000_000;
/// 「元に戻す」でつまみも戻せるよう、覚えておく回数
const PAST: usize = 40;
/// なぞる丸の、大きさの上限
pub const RUB_MAX: f64 = 1000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    #[default]
    Corners,
    Net,
    Rub,
}

/// 変形の道具の設定。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WarpSet {
    pub way: Way,
    /// 網目の、1つの辺のつまみの数
    pub knots: usize,
    pub rub: Rub,
    /// なぞる丸。「濃さ」を、動かす強さとして使う
    pub brush: BrushSet,
    /// 画面の端は動かさない
    pub pin: bool,
}
impl Default for WarpSet {
    fn default() -> Self {
        WarpSet { way: Way::Corners, knots: 3, rub: Rub::Push, brush: BrushSet { size: 120.0, opacity: 60.0, steady: 0.0, by_size: false, ..Default::default() }, pin: true }
    }
}

/// つまみの場所。
#[derive(Clone, PartialEq)]
enum Pose {
    /// 左上から時計回り
    Corners([Point; 4]),
    Net(Net),
    Rub,
}

/// 一緒に動かす物の1つ。
struct Piece {
    id: Id,
    /// 自分の座標から、作業台へ
    m: Affine,
    part: Part,
    /// この作業を始めた時と、今の動かし方
    start: Arc<Field>,
    now: Arc<Field>,
    /// 最後に作った絵。続けてなぞる時に、変わった所だけを描き直すため
    made: Option<Arc<Asset>>,
    /// 引いている間に使う、粗くした絵と、その粗さ
    small: Option<(u32, Arc<Asset>)>,
    shown: bool,
}

enum Part {
    /// `baked`は、角を保って伸ばした絵を、ふつうの絵にした物
    Image {
        flat: Arc<Asset>,
        baked: bool,
    },
    /// ブラシで描いた絵。同じ画素を持つ絵として扱う
    Paint(Arc<Asset>),
    Line {
        path: BezPath,
        fill: Fill,
        from: Rect,
        width: Option<f64>,
        name: String,
        text: bool,
    },
    /// `at`は、マスクの画素から、画面の座標へ
    Mask {
        hide: Arc<Cells<1>>,
        at: Affine,
    },
}

/// 変形の道具で見ている物の、今の姿。これが同じ間は、つまみをそのまま使える。
#[derive(Clone, PartialEq)]
struct Seen(Id, Xf, Option<Content>, Option<Mask>, Option<Arc<Asset>>);

struct Past {
    look: Vec<Seen>,
    pose: Pose,
    fields: Vec<Arc<Field>>,
}

/// 変形の途中の状態。
pub struct Warping {
    uid: u64,
    ids: Vec<Id>,
    way: Way,
    /// 始めた時の四角（左上から時計回り、作業台の座標）
    home: [Point; 4],
    /// 画面の四角
    screen: Rect,
    pose: Pose,
    pieces: Vec<Piece>,
    look: Vec<Seen>,
    past: Vec<Past>,
}

/// 引いている所。
pub(crate) enum Hold {
    Corner(usize),
    /// 辺。`i`番目の角から、次の角まで
    Side(usize),
    Knot(usize),
    /// 網目の途中。つまみごとの動かす割合
    Cloth(Vec<f64>),
    /// 全体
    Body,
    Rub,
}
pub(crate) struct Grab {
    hold: Hold,
    pose: Pose,
    was: Vec<Arc<Field>>,
    /// 引いている間の粗さ。1ならそのまま
    coarse: u32,
    last: Option<Point>,
}

impl Grab {
    pub(crate) fn rubs(&self) -> bool {
        matches!(self.hold, Hold::Rub)
    }
    pub(crate) fn label(&self) -> &'static str {
        match self.pose {
            Pose::Corners(_) => "四隅で変形",
            Pose::Net(_) => "網目で変形",
            Pose::Rub => "なぞって変形",
        }
    }
}

const UNIT: [Point; 4] = [Point::new(0.0, 0.0), Point::new(1.0, 0.0), Point::new(1.0, 1.0), Point::new(0.0, 1.0)];

impl Warping {
    fn long(&self) -> f64 {
        let (w, h) = ((self.home[1] - self.home[0]).hypot(), (self.home[3] - self.home[0]).hypot());
        // 細長い物でも、短い向きが粗くならないようにする
        w.max(h).min(w.min(h).max(1.0) * 8.0)
    }
    /// 今のつまみでの、作業台の点の動かし方。
    fn motion(&self) -> Option<Box<dyn Fn(Point) -> Point + Sync>> {
        let unit = Quad::new(self.home, UNIT)?;
        match self.pose.clone() {
            Pose::Corners(c) => {
                let q = Quad::new(UNIT, c)?;
                Some(Box::new(move |p| {
                    let p = unit.at(p);
                    let c = Point::new(p.x.clamp(0.0, 1.0), p.y.clamp(0.0, 1.0));
                    let out = p - c;
                    if out == Vec2::ZERO {
                        return q.at(c);
                    }
                    // 四角の外は、端の傾きのまま続ける。遠近で広がりすぎないようにするため
                    let e = 1e-4 / out.hypot();
                    q.at(c) + (q.at(c) - q.at(c - out * e)) / e
                }))
            }
            Pose::Net(n) => Some(Box::new(move |p| {
                let p = unit.at(p);
                n.at(p.x, p.y)
            })),
            Pose::Rub => None,
        }
    }
    /// 今のつまみに合わせて、動かし方を作り直す。
    fn pull(&mut self) {
        let Some(f) = self.motion() else { return };
        for p in &mut self.pieces {
            let (m, inv) = (p.m, p.m.inverse());
            p.now = Arc::new(p.start.then(|_, q| inv * f(m * q)));
        }
    }
    /// なぞった分だけ動かす。
    fn rub(&mut self, touches: &[Touch], pin: bool) {
        let s = self.screen;
        let long = self.long();
        for p in &mut self.pieces {
            let (m, inv) = (p.m, p.m.inverse());
            let Some(r) = touches.first().map(|t| t.r) else { return };
            // 細い丸でなぞる時は、格子も細かくする
            let now = p.now.fitted(p.area(), m, long.min(r * 24.0));
            let gap = now.pitch(m) * 2.0;
            let hold = |v: f64, lo: f64, hi: f64| if pin { (((v - lo).abs().min((v - hi).abs()) - gap) / (r * 0.5)).clamp(0.0, 1.0) } else { 1.0 };
            let new = now.then(|home, q| {
                let (home, from) = (m * home, m * q);
                let to = touches.iter().fold(from, |at, t| {
                    let d = t.at(home, at) - at;
                    if d == Vec2::ZERO { at } else { at + Vec2::new(d.x * hold(at.x, s.x0, s.x1), d.y * hold(at.y, s.y0, s.y1)) }
                });
                if to == from { q } else { inv * to }
            });
            if new != now {
                p.now = Arc::new(new);
            }
        }
    }

    /// 変わった物だけを、作品に入れる。引いている間（`done`でない時）は、見えている物だけを`coarse`分の1の細かさで作る。
    fn lay(&mut self, d: &mut Document, was: &[Arc<Field>], coarse: u32, done: bool) {
        for (p, was) in self.pieces.iter_mut().zip(was) {
            if Arc::ptr_eq(&p.now, was) || **was == *p.now || (!done && !p.shown) {
                continue;
            }
            let Some(l) = d.layer_mut(p.id) else { continue };
            let k = coarse as f64;
            match &p.part {
                Part::Image { flat, .. } | Part::Paint(flat) => {
                    let (flat, field) = if coarse > 1 {
                        if p.small.as_ref().is_none_or(|s| s.0 != coarse) {
                            p.small = Some((coarse, Arc::new(smaller(flat, coarse))));
                        }
                        (p.small.as_ref().map_or(flat, |s| &s.1), Arc::new(p.now.scaled(1.0 / k, 1.0 / k)))
                    } else {
                        (flat, p.now.clone())
                    };
                    let a = Arc::new(flat.bent_from(Some(field), p.made.as_deref()));
                    p.made = Some(a.clone());
                    if done && matches!(p.part, Part::Paint(_)) {
                        l.content = Content::Paint { px: Arc::new(Cells::from_flat(0, a.origin[0], a.origin[1], a.width, a.height, &a.pixels)) };
                        continue;
                    }
                    l.keep_mask(|l| (l.xf.sx, l.xf.sy) = (l.xf.sx * k, l.xf.sy * k));
                    let id = d.new_id();
                    d.assets.insert(id, a);
                    d.layer_mut(p.id).into_iter().for_each(|l| l.content = Content::Image { asset: id, nine: None });
                }
                Part::Line { path, fill, from, width, name, .. } => {
                    // グラデーションも、形と一緒に動かす
                    let new = p.now.path(path);
                    become_shape(l, &new, fill.moved(*from, path.bounding_box()), new.bounding_box());
                    l.name.clone_from(name);
                    if let Content::Shape(s) = &mut l.content {
                        s.line = *width;
                    }
                }
                Part::Mask { hide, at } => {
                    // 中身の大きさが変わった後でも、画面の同じ場所に置く
                    let now = l.mask_ground();
                    if let Some(m) = &mut l.mask {
                        m.hide = Arc::new(hide.bent(&p.now));
                        m.at = now.inverse() * *at;
                    }
                }
            }
        }
    }
    /// 動かす画素の数。
    fn weight(&self) -> usize {
        self.pieces
            .iter()
            .filter(|p| p.shown)
            .map(|p| match &p.part {
                Part::Image { flat, .. } | Part::Paint(flat) => flat.width as usize * flat.height as usize,
                _ => 0,
            })
            .sum()
    }
    fn keep(&mut self, look: Vec<Seen>) {
        self.look.clone_from(&look);
        self.past.push(Past { look, pose: self.pose.clone(), fields: self.pieces.iter().map(|p| p.now.clone()).collect() });
        // 細かい格子をたくさん覚えると、場所を取る
        let size = |p: &Past| p.fields.iter().map(|f| f.bytes()).sum::<usize>();
        let mut all: usize = self.past.iter().map(size).sum();
        while self.past.len() > PAST || (all > 96 << 20 && self.past.len() > 2) {
            all -= size(&self.past.remove(0));
        }
    }
    /// 作業台の点が、網目のどこにあたるか。外ならNone。
    fn inside_net(net: &Net, p: Point) -> Option<(f64, f64)> {
        const N: usize = 32;
        let at = |i: usize| ((i % (N + 1)) as f64 / N as f64, (i / (N + 1)) as f64 / N as f64);
        let far = |(u, v): (f64, f64)| (net.at(u, v) - p).hypot();
        let mut best = (0..(N + 1) * (N + 1)).map(at).min_by(|a, b| far(*a).total_cmp(&far(*b)))?;
        let mut step = 0.5 / N as f64;
        let wide = (net.at(best.0, best.1) - net.at((best.0 + step * 2.0).min(1.0), best.1))
            .hypot()
            .max((net.at(best.0, best.1) - net.at(best.0, (best.1 + step * 2.0).min(1.0))).hypot());
        if far(best) > wide.max(1.0) * 2.0 {
            return None;
        }
        for _ in 0..12 {
            let near = [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)].map(|(x, y)| ((best.0 + x * step).clamp(0.0, 1.0), (best.1 + y * step).clamp(0.0, 1.0)));
            match near.into_iter().filter(|n| far(*n) < far(best)).min_by(|a, b| far(*a).total_cmp(&far(*b))) {
                Some(n) => best = n,
                None => step /= 2.0,
            }
        }
        (far(best) < wide.max(1.0)).then_some(best)
    }
}

impl Piece {
    fn area(&self) -> Rect {
        let cells = |i: Option<[i32; 4]>| i.map_or(Rect::ZERO, |[a, b, c, d]| Rect::new(a as f64, b as f64, c as f64, d as f64));
        match &self.part {
            Part::Image { flat, .. } | Part::Paint(flat) => flat.rect(),
            Part::Line { path, .. } => path.bounding_box(),
            Part::Mask { hide, .. } => cells(hide.ink()),
        }
    }
}

/// `k`分の1に縮めた絵。引いている間に見せる。
fn smaller(a: &Asset, k: u32) -> Asset {
    let n = k as i32;
    let origin = a.origin.map(|v| v.div_euclid(n));
    let pad = [a.origin[0].rem_euclid(n) as usize, a.origin[1].rem_euclid(n) as usize];
    let (k, w, h) = (k as usize, a.width as usize, a.height as usize);
    let (nw, nh) = ((w + pad[0]).div_ceil(k), (h + pad[1]).div_ceil(k));
    let mut px = vec![0u8; nw * nh * 4];
    for (y, row) in px.chunks_exact_mut(nw * 4).enumerate() {
        for (x, o) in row.chunks_exact_mut(4).enumerate() {
            let mut sum = [0u32; 4];
            for sy in (y * k).max(pad[1])..((y + 1) * k).min(h + pad[1]) {
                let from = (sy - pad[1]) * w;
                for sx in (x * k).max(pad[0])..((x + 1) * k).min(w + pad[0]) {
                    let p = &a.pixels[(from + sx - pad[0]) * 4..][..4];
                    (0..3).for_each(|i| sum[i] += p[i] as u32 * p[3] as u32);
                    sum[3] += p[3] as u32;
                }
            }
            if sum[3] > 0 {
                (0..3).for_each(|i| o[i] = (sum[i] / sum[3]) as u8);
                o[3] = (sum[3] / (k * k) as u32) as u8;
            }
        }
    }
    Asset { name: a.name.clone(), width: nw as u32, height: nh as u32, origin, source: None, cut: None, warp: None, pixels: Arc::new(px) }
}

fn look_at(doc: &Document, ids: &[Id]) -> Vec<Seen> {
    let mut out = vec![];
    for l in ids.iter().filter_map(|&i| doc.layer(i)) {
        l.visit(&mut |l| {
            if l.finish().is_some() {
                return;
            }
            let content = (!l.is_folder()).then(|| l.content.clone());
            let asset = if let Content::Image { asset, .. } = l.content { doc.assets.get(&asset).cloned() } else { None };
            out.push(Seen(l.id, l.xf, content, l.mask.clone(), asset));
        });
    }
    out
}

impl Tab {
    /// 変形する相手。できない時は、その理由。
    fn warp_ids(&mut self) -> Result<(Vec<Id>, [Point; 4]), &'static str> {
        let ids = self.doc.top_level(&self.sel);
        if ids.is_empty() {
            return Err("");
        }
        if ids.iter().any(|&i| self.is_hidden(i)) {
            return Err("隠している物は変形できません。表示してから使ってください");
        }
        let (mut locked, mut some) = (ids.iter().any(|&i| self.is_locked(i)), false);
        for l in ids.iter().filter_map(|&i| self.doc.layer(i)) {
            l.visit(&mut |l| {
                locked |= l.locked;
                some |= !l.floats();
            });
        }
        if locked {
            return Err("固定されている物が入っています。固定を外すと変形できます");
        }
        let Some(q) = self.quad(&ids).filter(|_| some) else { return Err("仕上げや空のフォルダは変形できません。絵や図形を選んでください") };
        if (q[1] - q[0]).hypot() < 2.0 || (q[3] - q[0]).hypot() < 2.0 || !Quad::is_fair(q, q) {
            return Err("細すぎて、つまみを出せません");
        }
        Ok((ids, q))
    }
    /// 変形の材料を作る。
    fn warp_pieces(&mut self, ids: &[Id], long: f64) -> Vec<Piece> {
        let mut layers = vec![];
        for l in ids.iter().filter_map(|&i| self.doc.layer(i)) {
            l.visit(&mut |l| {
                if l.finish().is_none() {
                    let bare = if l.is_folder() { Layer { mask: l.mask.clone(), ..Layer::new(l.id, Content::Folder(Folder::new(vec![]))) } } else { l.clone() };
                    layers.push(bare);
                }
            });
        }
        let mut out = vec![];
        for l in layers {
            let (o, shown) = (Affine::translate(self.origin(l.id)), !self.is_hidden(l.id));
            let mut add = |m: Affine, part: Part, old: Option<Arc<Field>>, made| {
                let still = Arc::new(Field::still(Rect::ZERO, m, 1.0));
                let mut p = Piece { id: l.id, m: o * m, part, start: still.clone(), now: still, made, small: None, shown };
                let (area, m) = (p.area(), p.m);
                if area.width() <= 0.0 && area.height() <= 0.0 || !(m.determinant().abs() > 1e-12) {
                    return;
                }
                p.start = Arc::new(old.map_or_else(|| Field::still(area, m, long), |f| f.fitted(area, m, long)));
                p.now = p.start.clone();
                out.push(p);
            };
            let m = l.xf.affine();
            match &l.content {
                Content::Image { asset, nine } => {
                    if let Some(a) = self.doc.assets.get(asset).filter(|a| a.width > 0 && a.height > 0) {
                        match nine {
                            Some(n) => {
                                let r = nine_patch(&Raster::shared(a.width, a.height, a.pixels.clone()), &n.slice, n.width, n.height);
                                let a = Asset { width: n.width, height: n.height, pixels: Arc::new(r.pixels().to_vec()), source: None, cut: None, warp: None, ..(**a).clone() };
                                add(m, Part::Image { flat: Arc::new(a), baked: true }, None, None);
                            }
                            None => add(m, Part::Image { flat: a.warp.as_ref().map_or_else(|| a.clone(), |w| w.flat.clone()), baked: false }, a.field().cloned(), Some(a.clone())),
                        }
                    }
                }
                Content::Paint { px } => {
                    if let Some(i) = px.ink() {
                        let (w, h) = ((i[2] - i[0]) as u32, (i[3] - i[1]) as u32);
                        let a =
                            Asset { name: self.doc.layer_name(&l), width: w, height: h, origin: [i[0], i[1]], source: None, cut: None, warp: None, pixels: Arc::new(px.flat(i)) };
                        add(m, Part::Paint(Arc::new(a)), None, None);
                    }
                }
                Content::Text(t) => {
                    let y = self.renderer.layout(l.id, t);
                    if !y.outline.elements().is_empty() {
                        add(m, Part::Line { path: y.outline.clone(), fill: t.fill, from: y.bounds, width: None, name: self.doc.layer_name(&l), text: true }, None, None);
                    }
                }
                Content::Shape(s) => {
                    add(m, Part::Line { path: s.path(), fill: s.fill, from: Rect::new(0.0, 0.0, s.w, s.h), width: s.line, name: l.name.clone(), text: false }, None, None)
                }
                Content::Finish(_) | Content::Folder(_) => {}
            }
            if let (Some(k), Some(at)) = (&l.mask, l.mask_affine()) {
                add(at, Part::Mask { hide: k.hide.clone(), at }, None, None);
            }
        }
        out
    }
}

impl App {
    /// 変形の道具の状態を、今の作品に合わせる。
    pub fn sync_warp(&mut self) {
        if self.tool != Tool::Warp || self.home || self.drag.is_some() {
            if self.tool != Tool::Warp {
                self.warping = None;
            }
            return;
        }
        let way = self.set.warp.way;
        let knots = self.set.warp.knots.clamp(3, 5);
        let t = &mut self.tabs[self.cur];
        let ids = t.doc.top_level(&t.sel);
        let screen = ids.first().and_then(|&i| t.doc.place(i)).and_then(|p| t.doc.screen(p.screen)).map_or(Rect::ZERO, Screen::rect);
        if let Some(w) = self.warping.as_mut().filter(|w| w.uid == t.uid && w.ids == ids && w.way == way && w.screen == screen) {
            let now = look_at(&t.doc, &ids);
            let back = if w.look == now { None } else { w.past.iter().rposition(|p| p.look == now) };
            if w.look == now || back.is_some() {
                // 元に戻した時は、つまみもその時の場所に戻す
                if let Some(p) = back.map(|i| &w.past[i]) {
                    w.pose = p.pose.clone();
                    let none = p.fields.is_empty();
                    for (i, x) in w.pieces.iter_mut().enumerate() {
                        x.now = if none { x.start.clone() } else { p.fields[i].clone() };
                        x.made = None;
                    }
                    w.look = now;
                }
                if let Pose::Net(n) = &w.pose
                    && n.n != knots
                {
                    // 網目の数を変えても、今の形をなるべく保つ
                    let at = |i: usize| i as f64 / (knots - 1) as f64;
                    w.pose = Pose::Net(Net { n: knots, pts: (0..knots * knots).map(|i| n.at(at(i % knots), at(i / knots))).collect() });
                }
                return;
            }
        }
        self.warping = None;
        let Ok((ids, home)) = t.warp_ids() else { return };
        let look = look_at(&t.doc, &ids);
        let pose = match way {
            Way::Corners => Pose::Corners(home),
            Way::Net => Pose::Net(Net::new(knots, home)),
            Way::Rub => Pose::Rub,
        };
        let mut w = Warping { uid: t.uid, ids, way, home, screen, pose, pieces: vec![], look: vec![], past: vec![] };
        w.keep(look);
        self.warping = Some(w);
    }

    /// つまみの場所。
    fn warp_knobs(&self) -> Vec<(Hold, Pos2)> {
        let (Some(w), Some(t)) = (&self.warping, self.tab()) else { return vec![] };
        let at = |p: Point| t.view.to_screen(p);
        match &w.pose {
            Pose::Corners(c) => {
                let mut v: Vec<(Hold, Pos2)> = c.iter().enumerate().map(|(i, p)| (Hold::Corner(i), at(*p))).collect();
                for i in 0..4 {
                    let (a, b) = (c[i], c[(i + 1) % 4]);
                    if at(a).distance(at(b)) > 40.0 {
                        v.push((Hold::Side(i), at(a.midpoint(b))));
                    }
                }
                v
            }
            Pose::Net(n) => n.pts.iter().enumerate().map(|(i, p)| (Hold::Knot(i), at(*p))).collect(),
            Pose::Rub => vec![],
        }
    }
    fn warp_hold(&self, pos: Pos2, d: Point) -> Option<Hold> {
        let near = self.warp_knobs().into_iter().filter(|k| k.1.distance(pos) < 11.0).min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos)));
        if let Some(k) = near {
            return Some(k.0);
        }
        match &self.warping.as_ref()?.pose {
            Pose::Corners(c) => {
                let mut p = BezPath::new();
                p.move_to(c[0]);
                c[1..].iter().for_each(|c| p.line_to(*c));
                p.close_path();
                p.contains(d).then_some(Hold::Body)
            }
            Pose::Net(n) => {
                let (u, v) = Warping::inside_net(n, d)?;
                // つまんだ点がちょうど付いてくるように、まわりのつまみへ分ける
                let w: Vec<f64> = (0..n.pts.len())
                    .map(|i| {
                        let mut one = Net { n: n.n, pts: vec![Point::ZERO; n.pts.len()] };
                        one.pts[i].x = 1.0;
                        one.at(u, v).x
                    })
                    .collect();
                // 引いた向きと反対に動くつまみは作らない
                let all: f64 = w.iter().map(|w| w * w.max(0.0)).sum();
                Some(Hold::Cloth(w.into_iter().map(|w| w.max(0.0) / all).collect()))
            }
            Pose::Rub => Some(Hold::Rub),
        }
    }

    /// 押した所から変形を始める。
    pub(crate) fn down_warp(&mut self, pos: Pos2, d: Point) -> Option<Grab> {
        self.sync_warp();
        let t = &mut self.tabs[self.cur];
        let hit = t.hit(d).map(|i| t.unit(i));
        let pick = |t: &Tab, id: Id| !t.sel.contains(&id) && !t.doc.ancestors(id).iter().any(|a| t.sel.contains(a));
        if self.warping.is_none() {
            // 何も選んでいない時と、変形できない物を選んでいる時は、押した物に替える
            match hit.filter(|&i| pick(t, i)) {
                Some(id) => t.select(vec![id]),
                None => {
                    let why = t.warp_ids().err().filter(|s| !s.is_empty()).unwrap_or("変形したい物の上で押してください");
                    self.say(why.into());
                    return None;
                }
            }
            self.sync_warp();
            if self.warping.is_none() {
                let why = self.tabs[self.cur].warp_ids().err().unwrap_or_default();
                self.say(why.into());
                return None;
            }
            // つまみが出たのを見てから引けるよう、1回目は選ぶだけにする
            if self.set.warp.way != Way::Rub {
                return None;
            }
        }
        let Some(hold) = self.warp_hold(pos, d) else {
            let t = &mut self.tabs[self.cur];
            if let Some(id) = hit.filter(|&i| pick(t, i)) {
                t.select(vec![id]);
            }
            return None;
        };
        let t = &mut self.tabs[self.cur];
        let w = self.warping.as_mut()?;
        if w.pieces.is_empty() {
            w.pieces = t.warp_pieces(&w.ids, w.long());
        }
        if w.pieces.is_empty() {
            self.say("変形できる中身がありません".into());
            return None;
        }
        let most = if matches!(hold, Hold::Rub) { QUICK_RUB } else { QUICK };
        let mut coarse = 1;
        while w.weight() / (coarse * coarse) as usize > most && coarse < 16 {
            coarse *= 2;
        }
        if coarse > 1 {
            w.pieces.iter_mut().for_each(|p| p.made = None);
        }
        Some(Grab { hold, pose: w.pose.clone(), was: w.pieces.iter().map(|p| p.now.clone()).collect(), coarse, last: None })
    }

    /// つまみを引いている間。
    pub(crate) fn drag_warp(&mut self, before: &Document, start: Point, d: Point, g: &Grab, m: Modifiers) {
        let Some(w) = &mut self.warping else { return };
        let mut v = d - start;
        let across = v.x.abs() >= v.y.abs();
        let straight = |v: Vec2| if across { Vec2::new(v.x, 0.0) } else { Vec2::new(0.0, v.y) };
        if m.shift {
            v = straight(v);
        }
        let mut pose = g.pose.clone();
        match (&mut pose, &g.hold) {
            (Pose::Corners(c), Hold::Corner(i)) => {
                if m.alt {
                    // 隣の角も反対へ動かして、奥行きを付ける
                    v = straight(v);
                    let other = if across == i.is_multiple_of(2) { (i + 1) % 4 } else { (i + 3) % 4 };
                    c[other] -= v;
                }
                c[*i] += v;
            }
            (Pose::Corners(c), Hold::Side(i)) => {
                c[*i] += v;
                c[(i + 1) % 4] += v;
                if m.alt {
                    c[(i + 2) % 4] -= v;
                    c[(i + 3) % 4] -= v;
                }
            }
            (Pose::Corners(c), _) => c.iter_mut().for_each(|c| *c += v),
            (Pose::Net(n), Hold::Knot(i)) => n.pts[*i] += v,
            (Pose::Net(n), Hold::Cloth(k)) => n.pts.iter_mut().zip(k).for_each(|(p, k)| *p += v * *k),
            _ => {}
        }
        // 裏返ったり、つぶれたりする所までは動かさない
        if let Pose::Corners(c) = &pose
            && !Quad::is_fair(w.home, *c)
        {
            return;
        }
        w.pose = pose;
        w.pull();
        let t = &mut self.tabs[self.cur];
        t.doc = before.clone();
        w.lay(&mut t.doc, &g.was, g.coarse, false);
    }

    /// なぞった分を反映する。`list`は、届いたペン先の場所と筆圧。
    pub(crate) fn rub_on(&mut self, before: &Document, g: &mut Grab, list: Vec<(Pos2, Option<f32>)>, dt: f64) {
        let (s, t) = (self.set.warp, &mut self.tabs[self.cur]);
        let Some(w) = &mut self.warping else { return };
        let mut touches = vec![];
        let n = list.len().max(1) as f64;
        for (pos, force) in list {
            let at = t.view.to_doc(pos);
            let by = at - g.last.replace(at).unwrap_or(at);
            let press = force.map_or(1.0, |f| f.clamp(0.0, 1.0) as f64);
            let power = (s.brush.opacity / 100.0).clamp(0.01, 1.0) * press;
            let one = Touch { rub: s.rub, at, by, r: s.brush.size / 2.0, power };
            if s.rub != Rub::Push {
                // 押したまま止めていても、少しずつ進む
                touches.push(Touch { power: power * (dt * 60.0).clamp(0.2, 3.0) / n, ..one });
            } else if by != Vec2::ZERO {
                touches.extend(one.split());
            }
        }
        if touches.is_empty() {
            return;
        }
        w.rub(&touches, s.pin);
        t.doc = before.clone();
        w.lay(&mut t.doc, &g.was, g.coarse, false);
    }

    /// 離した時に、仕上がりの細かさで作り直す。
    pub(crate) fn settle_warp(&mut self, before: &Document, g: &Grab, moved: bool) {
        let Some(w) = &mut self.warping else { return };
        let t = &mut self.tabs[self.cur];
        let same = w.pieces.iter().zip(&g.was).all(|(p, was)| **was == *p.now);
        if same {
            t.doc = before.clone();
            if g.coarse > 1 {
                w.pieces.iter_mut().for_each(|p| p.made = None);
            }
            if moved && g.rubs() && self.set.warp.rub != Rub::Undo {
                self.say("なぞった所に、選んでいる物がありません。別の物を直す時は、レイヤーの一覧で選んでください".into());
            }
            return;
        }
        if g.coarse > 1 {
            for p in &mut w.pieces {
                p.made = None;
            }
        }
        if g.coarse > 1 || w.pieces.iter().any(|p| !p.shown || matches!(p.part, Part::Paint(_))) {
            t.doc = before.clone();
            w.lay(&mut t.doc, &g.was, 1, true);
        }
        // 使わなくなった前の絵は手放す。元に戻すための控えには残っている
        let used = t.doc.used_assets();
        let gone: Vec<Id> = before.used_assets().into_keys().filter(|i| !used.contains_key(i)).collect();
        gone.iter().for_each(|i| drop(t.doc.assets.remove(i)));
        let changed = |f: &dyn Fn(&Part) -> bool| w.pieces.iter().zip(&g.was).any(|(p, was)| **was == *p.start && f(&p.part));
        let text = changed(&|p| matches!(p, Part::Line { text: true, .. }));
        let baked = changed(&|p| matches!(p, Part::Image { baked: true, .. }));
        if text {
            self.say_with("文字を図形に変えて変形しました。書き換えられる文字のまま曲げる時は、「文字を曲げる・斜めにする」を使ってください".into(), "元に戻す", Cmd::Undo);
        } else if baked {
            self.say_with("角を保って伸ばした絵を、ふつうの絵に変えて変形しました".into(), "元に戻す", Cmd::Undo);
        }
    }
    /// 記録を終えた後に、今の姿を覚える。
    pub(crate) fn keep_warp(&mut self) {
        let Some(w) = &mut self.warping else { return };
        let look = look_at(&self.tabs[self.cur].doc, &w.ids);
        if look != w.look {
            w.keep(look);
        }
    }
    pub(crate) fn cancel_warp(&mut self, g: Grab) {
        let Some(w) = &mut self.warping else { return };
        w.pose = g.pose;
        for (p, was) in w.pieces.iter_mut().zip(g.was) {
            (p.now, p.made) = (was, None);
        }
    }

    /// 変形した絵を、元の形に戻せるか。
    pub fn can_unwarp(&self) -> bool {
        let Some(t) = self.tab() else { return false };
        let mut any = false;
        for l in t.sel.iter().filter_map(|&i| t.doc.layer(i)) {
            l.visit(&mut |l| {
                if let Content::Image { asset, .. } = l.content {
                    any |= t.doc.assets.get(&asset).is_some_and(|a| a.warp.is_some());
                }
            });
        }
        any
    }
    /// 変形した絵を、元の形に戻す。
    pub fn unwarp(&mut self) {
        let t = &mut self.tabs[self.cur];
        let mut ids = vec![];
        for l in t.sel.iter().filter_map(|&i| t.doc.layer(i)) {
            l.visit(&mut |l| ids.push(l.id));
        }
        let mut old = vec![];
        t.edit("元の形に戻す", None, |d| {
            for id in ids {
                let Some(Content::Image { asset, nine: None }) = d.layer(id).map(|l| l.content.clone()) else { continue };
                let Some(w) = d.assets.get(&asset).and_then(|a| a.warp.clone()) else { continue };
                let new = d.new_id();
                d.assets.insert(new, w.flat.clone());
                old.push(asset);
                let Some(l) = d.layer_mut(id) else { continue };
                l.content = Content::Image { asset: new, nine: None };
                let (m, at) = (l.xf.affine(), l.mask_affine());
                if let (Some(k), Some(at), true) = (&mut l.mask, at, m.determinant().abs() > 1e-12) {
                    // マスクも、絵と一緒に元の場所へ戻す
                    let (to, back) = (m.inverse() * at, at.inverse() * m);
                    if let Some([a, b, c, e]) = k.hide.ink() {
                        let r = Rect::new(a as f64, b as f64, c as f64, e as f64);
                        k.hide = Arc::new(k.hide.bent(&Field::still(r, at, r.width().max(r.height())).then(|_, q| back * w.field.back(to * q))));
                    }
                }
            }
        });
        let used = t.doc.used_assets();
        old.iter().filter(|i| !used.contains_key(i)).for_each(|i| drop(t.doc.assets.remove(i)));
        self.say("変形する前の形に戻しました".into());
    }

    // ---- 見た目

    /// 道具を選んでいる間の、上のバー。
    pub(crate) fn warp_bar(&mut self, ui: &mut Ui, run: &mut Option<Cmd>) {
        let sub = pal(ui).sub;
        let s = &mut self.set.warp;
        let ways = [Way::Corners, Way::Net, Way::Rub];
        let names = [
            ("四隅", "角や辺を引いて、奥行きを付けたり、ゆがめたりする"),
            ("網目", "網の目をつまんで、布のように曲げる"),
            ("なぞって直す", "丸いペン先でなぞって、少しずつ形を直す"),
        ];
        if let Some(n) = seg(ui, &names, ways.iter().position(|w| *w == s.way).unwrap_or(0), None) {
            s.way = ways[n];
        }
        match s.way {
            Way::Corners => {}
            Way::Net => {
                ui.label(RichText::new("つまみ").color(sub));
                if let Some(n) = seg(ui, &[("少ない", "大きく曲げる"), ("ふつう", ""), ("多い", "細かく曲げる")], s.knots.clamp(3, 5) - 3, None) {
                    s.knots = n + 3;
                }
            }
            Way::Rub => {
                let rubs = [Rub::Push, Rub::Grow, Rub::Shrink, Rub::Undo];
                let names = [
                    ("押す", "引いた向きへ動かす"),
                    ("ふくらます", "押している間、少しずつ大きくする"),
                    ("縮める", "押している間、少しずつ小さくする"),
                    ("元の形へ", "なぞった所を、変形する前の形に近づける"),
                ];
                if let Some(n) = seg(ui, &names, rubs.iter().position(|r| *r == s.rub).unwrap_or(0), None) {
                    s.rub = rubs[n];
                }
                if let Some(v) = Bar::new("大きさ", 4.0..=if s.brush.size > 300.0 { RUB_MAX } else { 400.0 }, "px").width(130.0).show(ui, s.brush.size) {
                    s.brush.size = v.clamp(4.0, RUB_MAX);
                }
                if let Some(v) = Bar::new("強さ", 1.0..=100.0, "%").width(120.0).show(ui, s.brush.opacity) {
                    s.brush.opacity = v.clamp(1.0, 100.0);
                }
                if check(ui, "画面の端は動かさない", s.pin) {
                    s.pin = !s.pin;
                }
            }
        }
        let t = &self.tabs[self.cur];
        // 線画だけが動いて、塗りとずれるのを防ぐ
        let around = t.one().and_then(|l| t.doc.ancestors(l.id).first().copied()).filter(|&i| t.doc.layer(i).is_some_and(|l| l.part().is_none()));
        if let Some(up) = around
            && button(ui, "フォルダごと変形する").clicked()
        {
            self.tabs[self.cur].select(vec![up]);
        }
        if self.can_unwarp() && button(ui, "元の形に戻す").clicked() {
            *run = Some(Cmd::Unwarp);
        }
        if ui.available_width() > 260.0 {
            let t = &mut self.tabs[self.cur];
            let help = match t.warp_ids() {
                Err("") => "変形したい物を押して選んでください",
                Err(s) => s,
                Ok(_) => match self.set.warp.way {
                    Way::Corners => "角や辺を引いてください。中を引くと、全体が動きます",
                    Way::Net => "網の目や、絵の上をつまんで引いてください",
                    Way::Rub => "絵の上をなぞってください。何度直しても、絵は荒れません",
                },
            };
            ui.add(eframe::egui::Label::new(RichText::new(help).color(sub)).truncate());
        }
    }
    pub(crate) fn warp_hints(&self) -> &'static [(&'static str, &'static str)] {
        if self.warping.is_none() {
            return &[("クリック", "変形する物を選ぶ"), ("Esc", "終わる")];
        }
        match self.set.warp.way {
            Way::Corners => &[("角をドラッグ", "ゆがめる"), ("Alt＋角", "奥行きを付ける"), ("Shift", "真っすぐ動かす"), ("Ctrl+Z", "戻す"), ("Enter", "終わる")],
            Way::Net => &[("網の目をドラッグ", "曲げる"), ("Shift", "真っすぐ動かす"), ("Ctrl+Z", "戻す"), ("Enter", "終わる")],
            Way::Rub => &[("ドラッグ", "形を直す"), ("[ ]", "大きさ"), ("Ctrl+Alt＋ドラッグ", "大きさ"), ("Ctrl+Z", "戻す"), ("Enter", "終わる")],
        }
    }
    pub(crate) fn warp_cursor(&self, pos: Pos2, d: Point) -> CursorIcon {
        match self.warp_hold(pos, d) {
            Some(Hold::Rub) => CursorIcon::Crosshair,
            Some(Hold::Body) => CursorIcon::Move,
            Some(_) => CursorIcon::Grab,
            None => CursorIcon::Default,
        }
    }
    pub(crate) fn warp_overlay(&self, q: &Painter, acc: Color32) {
        let (Some(w), Some(t)) = (&self.warping, self.tab()) else { return };
        let at = |p: Point| t.view.to_screen(p);
        let line = |pts: Vec<Pos2>, bold: bool| {
            q.add(Draw::line(pts.clone(), Pen::new(if bold { 3.4 } else { 2.4 }, Color32::from_black_alpha(70))));
            q.add(Draw::line(pts, Pen::new(if bold { 1.6 } else { 1.0 }, if bold { acc } else { acc.gamma_multiply(0.75) })));
        };
        match &w.pose {
            Pose::Corners(c) => {
                if let Some(f) = Quad::new(UNIT, *c) {
                    for i in 1..4 {
                        let k = i as f64 / 4.0;
                        line(vec![at(f.at(Point::new(k, 0.0))), at(f.at(Point::new(k, 1.0)))], false);
                        line(vec![at(f.at(Point::new(0.0, k))), at(f.at(Point::new(1.0, k)))], false);
                    }
                }
                line(c.iter().chain(&c[..1]).map(|p| at(*p)).collect(), true);
            }
            Pose::Net(n) => {
                for i in 0..n.n {
                    let (k, edge) = (i as f64 / (n.n - 1) as f64, i == 0 || i == n.n - 1);
                    line((0..=32).map(|j| at(n.at(k, j as f64 / 32.0))).collect(), edge);
                    line((0..=32).map(|j| at(n.at(j as f64 / 32.0, k))).collect(), edge);
                }
            }
            Pose::Rub => {}
        }
        for (h, p) in self.warp_knobs() {
            match h {
                Hold::Side(_) => q.circle(p, 5.0, Color32::WHITE, Pen::new(1.6, acc)),
                _ => q.circle(p, 7.0, Color32::WHITE, Pen::new(2.0, acc)),
            };
        }
    }
}
