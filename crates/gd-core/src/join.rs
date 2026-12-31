//! 図形どうしの計算。合わせる・くり抜く・重なりだけを残す。曲線は、曲線のまま残る。

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::mpsc::channel,
    thread,
    time::Duration,
};

use kurbo::{Affine, BezPath, Line, ParamCurve, ParamCurveArclen, PathEl, PathSeg, Point, Rect, Shape as _, Vec2};
use linesweeper::{BinaryOp, FillRule, binary_op_with_eps};

/// 重ねた図形から、どこを残すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// 全部を1つにする
    Add,
    /// 一番下の形から、上の形をくり抜く
    Cut,
    /// 全部が重なっている所だけを残す
    Overlap,
    /// 重なっている所を抜く
    Exclude,
}

/// 計算で動いてよい幅。物の大きさに対する割合
const EPS: f64 = 1e-6;
/// これより長くかかる時は、答えが出ないとみなす。ふつうは1秒もかからない
const LIMIT: Duration = Duration::from_secs(10);

impl Join {
    /// `list`は下から順に並べた輪郭。何も残らなければ、空の線になる。計算できなければNone。
    pub fn of(self, list: &[BezPath]) -> Option<BezPath> {
        // 部品の中で止まったり落ちたりしても、作品を巻き込まないよう、別の所で計算する
        let (send, back) = channel();
        let list = list.to_vec();
        thread::Builder::new().name("join".into()).spawn(move || drop(send.send(self.work(&list)))).ok()?;
        back.recv_timeout(LIMIT).ok()?
    }
    fn work(self, list: &[BezPath]) -> Option<BezPath> {
        let mut all = list.iter().map(closed);
        let first = all.next()?;
        // 1つだけの時も、線どうしの重なりをほどく
        let start = pair(&first, &BezPath::new(), BinaryOp::Union)?;
        all.try_fold(start, |a, b| match self {
            Join::Add => pair(&a, &b, BinaryOp::Union),
            Join::Cut => pair(&a, &b, BinaryOp::Difference),
            Join::Overlap => pair(&a, &b, BinaryOp::Intersection),
            Join::Exclude => pair(&a, &b, BinaryOp::Xor),
        })
    }
}

fn pair(a: &BezPath, b: &BezPath, op: BinaryOp) -> Option<BezPath> {
    let all = a.bounding_box().union(b.bounding_box());
    let size = all.width().max(all.height());
    if !size.is_finite() {
        return None;
    }
    if size <= 0.0 {
        return Some(BezPath::new());
    }
    let eps = (size * EPS).max(1e-9);
    // 線がぴったり重なる形などでうまくいかない時は、目に見えない幅だけずらしてやり直す
    [(0.0, 1.0), (1.7, 1.0), (-4.3, 3.0), (11.0, 10.0)].into_iter().find_map(|(shift, loose)| {
        let b = Affine::translate(Vec2::new(shift, shift * 0.61) * eps * 10.0) * b.clone();
        let out = catch_unwind(AssertUnwindSafe(|| binary_op_with_eps(a, &b, FillRule::NonZero, op, eps * loose))).ok()?.ok()?;
        let mut p = BezPath::new();
        for c in out.contours() {
            if !is_sliver(&c.path, size) {
                p.extend(joined(&closed(&c.path)).elements().iter().copied());
            }
        }
        agrees(a, &b, &p, op, all, size).then_some(p)
    })
}

/// 計算の端数でできた、目に見えない細い切れ端か。
fn is_sliver(p: &BezPath, size: f64) -> bool {
    let around: f64 = p.segments().map(|s| s.arclen(size * 1e-3)).sum();
    around <= 0.0 || p.area().abs() / around < size * 2e-4
}

/// 短い直線の並びにする。
fn straight(p: &BezPath, tolerance: f64) -> Vec<Line> {
    let mut flat = BezPath::new();
    kurbo::flatten(p, tolerance, |e| flat.push(e));
    flat.segments().map(|s| Line::new(s.start(), s.end())).collect()
}
/// 線で囲まれた中か（何重に囲まれていても、中とみなす）。
fn inside(lines: &[Line], q: Point) -> bool {
    let turns: i32 = lines
        .iter()
        .map(|l| {
            let side = (l.p1 - l.p0).cross(q - l.p0);
            match (l.p0.y <= q.y, l.p1.y <= q.y) {
                (true, false) if side > 0.0 => 1,
                (false, true) if side < 0.0 => -1,
                _ => 0,
            }
        })
        .sum();
    turns != 0
}

/// 結果が、点ごとに調べた時と同じになっているか。
fn agrees(a: &BezPath, b: &BezPath, out: &BezPath, op: BinaryOp, all: Rect, size: f64) -> bool {
    const N: usize = 24;
    let [a, b, out] = [a, b, out].map(|p| straight(p, size * 1e-4));
    let mut wrong = 0;
    for i in 0..N * N {
        let q = Point::new(all.x0 + all.width() * ((i % N) as f64 + 0.47) / N as f64, all.y0 + all.height() * ((i / N) as f64 + 0.53) / N as f64);
        let want = |q: Point| {
            let (a, b) = (inside(&a, q), inside(&b, q));
            match op {
                BinaryOp::Union => a || b,
                BinaryOp::Intersection => a && b,
                BinaryOp::Difference => a && !b,
                BinaryOp::Xor => a != b,
            }
        };
        let near = size * 2e-3;
        // 縁のすぐそばは、どちらになってもよい
        if want(q) != inside(&out, q) && [(near, 0.0), (-near, 0.0), (0.0, near), (0.0, -near)].iter().all(|d| want(q + *d) == want(q)) {
            wrong += 1;
        }
    }
    wrong == 0
}

/// どの線も、始まりと終わりがぴったり同じ点になるように閉じる。目に見えないほど短い線は、計算の邪魔になるので省く。
pub(crate) fn closed(p: &BezPath) -> BezPath {
    let mut out = BezPath::new();
    let mut part: Vec<PathEl> = vec![];
    let near = p.bounding_box().size().to_vec2().hypot() * 2e-6;
    let mut finish = |part: &mut Vec<PathEl>| {
        let Some(&PathEl::MoveTo(start)) = part.first() else { return part.clear() };
        if let Some(last) = part.last_mut().filter(|e| e.end_point().is_some_and(|e| (e - start).hypot() <= near)) {
            match last {
                PathEl::LineTo(p) | PathEl::QuadTo(_, p) | PathEl::CurveTo(_, _, p) => *p = start,
                _ => {}
            }
        }
        if part.len() > 1 {
            out.extend(part.drain(..));
            out.close_path();
        }
        part.clear();
    };
    for e in p.elements() {
        match e {
            PathEl::MoveTo(_) => {
                finish(&mut part);
                part.push(*e);
            }
            PathEl::ClosePath => finish(&mut part),
            e => {
                let from = part.last().and_then(PathEl::end_point);
                let tiny = |p: &Point| from.is_some_and(|f| (*p - f).hypot() <= near);
                if !match e {
                    PathEl::LineTo(p) => tiny(p),
                    PathEl::QuadTo(a, p) => tiny(a) && tiny(p),
                    PathEl::CurveTo(a, b, p) => tiny(a) && tiny(b) && tiny(p),
                    _ => false,
                } {
                    part.push(*e);
                }
            }
        }
    }
    finish(&mut part);
    out
}

/// 計算のために割られた線を、つなぎ直す。後で点を直す時に、余計な点が残らないようにするため。
fn joined(p: &BezPath) -> BezPath {
    let mut segs: Vec<PathSeg> = p.segments().filter(|s| s.start() != s.end() || matches!(s, PathSeg::Cubic(_))).collect();
    let near = p.bounding_box().size().to_vec2().hypot() * 1e-5;
    let mut i = 0;
    while segs.len() > 2 && i < segs.len() {
        let next = (i + 1) % segs.len();
        match one(segs[i], segs[next], near) {
            Some(s) => {
                segs[i] = s;
                segs.remove(next);
                // 先頭を消した時は、場所が1つずれる
                i -= usize::from(next == 0);
            }
            None => i += 1,
        }
    }
    let mut out = BezPath::from_path_segments(segs.into_iter());
    out.close_path();
    out
}

/// 続いた2本が、元は1本の線だったなら、その1本を返す。
fn one(a: PathSeg, b: PathSeg, near: f64) -> Option<PathSeg> {
    match (a, b) {
        (PathSeg::Line(p), PathSeg::Line(q)) => {
            let (u, v) = (p.p1 - p.p0, q.p1 - q.p0);
            let whole = q.p1 - p.p0;
            (u.dot(v) > 0.0 && whole.hypot() > 0.0 && (whole.cross(u) / whole.hypot()).abs() <= near).then(|| Line::new(p.p0, q.p1).into())
        }
        (PathSeg::Line(_), _) | (_, PathSeg::Line(_)) => None,
        (a, b) => {
            let (p, q) = (a.to_cubic(), b.to_cubic());
            // 端での速さの比から、元の線のどこで割られたかが分かる
            let (u, v) = (p.p3 - p.p2, q.p1 - q.p0);
            let (lu, lv) = (u.hypot(), v.hypot());
            if lu <= near || lv <= near || u.dot(v) <= 0.0 || (u.cross(v) / (lu * lv)).abs() > 1e-3 {
                return None;
            }
            let t = lu / (lu + lv);
            let c1 = p.p0 + (p.p1 - p.p0) / t;
            let c2 = q.p3 + (q.p2 - q.p3) / (1.0 - t);
            let whole = kurbo::CubicBez::new(p.p0, c1, c2, q.p3);
            let (x, y) = (whole.subsegment(0.0..t), whole.subsegment(t..1.0));
            let same = |a: kurbo::CubicBez, b: kurbo::CubicBez| [(a.p0, b.p0), (a.p1, b.p1), (a.p2, b.p2), (a.p3, b.p3)].iter().all(|(a, b)| (*a - *b).hypot() <= near * 4.0);
            (same(x, p) && same(y, q)).then(|| whole.into())
        }
    }
}
