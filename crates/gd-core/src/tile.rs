//! 柄。1ます分の形を、上下左右に繰り返して塗る。
//!
//! 形は線で持つので、どの大きさでもぼやけない。画面とSVGの両方が、ここの形を使う。

use kurbo::{Affine, Arc, BezPath, Cap, Circle, Join, Point, Rect, Shape as _, Stroke, StrokeOpts, Vec2};
use serde::{Deserialize, Serialize};

use crate::Id;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tile {
    Dots,
    Halftone,
    Stripes,
    Diagonal,
    Hatch,
    Grid,
    Checker,
    Triangles,
    Waves,
    Plus,
    Stars,
    Hearts,
    Brick,
    /// 青海波
    Scales,
    /// 七宝
    Rings,
    /// 麻の葉
    Hemp,
    /// 読み込んだ絵を並べる。番号は`Document::assets`の絵
    Image(Id),
}

/// `(名前, まとまり, 柄)`。まとまりは、Illustratorの柄の分け方に合わせた
pub const TILES: &[(&str, &str, Tile)] = &[
    ("水玉", "基本", Tile::Dots),
    ("縦じま", "基本", Tile::Stripes),
    ("斜めじま", "基本", Tile::Diagonal),
    ("方眼", "基本", Tile::Grid),
    ("市松", "基本", Tile::Checker),
    ("網点", "まんが", Tile::Halftone),
    ("網かけ", "まんが", Tile::Hatch),
    ("三角", "図形", Tile::Triangles),
    ("プラス", "図形", Tile::Plus),
    ("星", "図形", Tile::Stars),
    ("ハート", "図形", Tile::Hearts),
    ("波線", "自然", Tile::Waves),
    ("れんが", "自然", Tile::Brick),
    ("青海波", "和柄", Tile::Scales),
    ("七宝", "和柄", Tile::Rings),
    ("麻の葉", "和柄", Tile::Hemp),
];

fn line(points: &[(f64, f64)], w: f64) -> BezPath {
    let mut p = BezPath::new();
    points.iter().enumerate().for_each(|(i, &(x, y))| if i == 0 { p.move_to((x, y)) } else { p.line_to((x, y)) });
    stroked(&p, w)
}
fn stroked(p: &BezPath, w: f64) -> BezPath {
    kurbo::stroke(p.iter(), &Stroke::new(w).with_join(Join::Miter).with_caps(Cap::Butt), &StrokeOpts::default(), 0.0005)
}
fn dot(x: f64, y: f64, r: f64) -> BezPath {
    Circle::new((x, y), r).to_path(0.0005)
}
fn poly(points: &[(f64, f64)]) -> BezPath {
    let mut p = BezPath::new();
    points.iter().enumerate().for_each(|(i, &(x, y))| if i == 0 { p.move_to((x, y)) } else { p.line_to((x, y)) });
    p.close_path();
    p
}
fn star(x: f64, y: f64, r: f64) -> BezPath {
    let at = |i: usize| {
        let (a, r) = ((i as f64 * 36.0 - 90.0).to_radians(), if i.is_multiple_of(2) { r } else { r * 0.42 });
        (x + a.cos() * r, y + a.sin() * r)
    };
    poly(&(0..10).map(at).collect::<Vec<_>>())
}
fn heart(x: f64, y: f64, r: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to((0.0, 0.9));
    p.curve_to((-0.7, 0.4), (-1.0, 0.05), (-1.0, -0.32));
    p.curve_to((-1.0, -0.68), (-0.76, -0.86), (-0.5, -0.86));
    p.curve_to((-0.26, -0.86), (-0.08, -0.72), (0.0, -0.5));
    p.curve_to((0.08, -0.72), (0.26, -0.86), (0.5, -0.86));
    p.curve_to((0.76, -0.86), (1.0, -0.68), (1.0, -0.32));
    p.curve_to((1.0, 0.05), (0.7, 0.4), (0.0, 0.9));
    p.close_path();
    Affine::translate((x, y)) * Affine::scale(r) * p
}

impl Tile {
    /// 1ますの、幅を1とした時の高さ。
    pub fn ratio(self) -> f64 {
        match self {
            Tile::Hemp => 3f64.sqrt(),
            Tile::Scales => 0.5,
            _ => 1.0,
        }
    }
    /// 最初の大きさ（1ますの幅）。
    pub fn start(self) -> f64 {
        match self {
            Tile::Diagonal | Tile::Hatch => 16.0,
            Tile::Halftone => 12.0,
            Tile::Stripes | Tile::Checker | Tile::Grid => 32.0,
            Tile::Hemp => 48.0,
            _ => 40.0,
        }
    }
    /// 1ます（幅1、高さ`ratio`）の中で、柄の色を塗る所。隣のますにかかる分は、隣からも描かれる。
    pub fn shape(self) -> BezPath {
        let mut p = BezPath::new();
        let mut add = |q: BezPath| p.extend(q.elements().iter().copied());
        match self {
            Tile::Dots => [(0.25, 0.25), (0.75, 0.75)].into_iter().for_each(|(x, y)| add(dot(x, y, 0.13))),
            Tile::Halftone => [(0.0, 0.0), (0.5, 0.5)].into_iter().for_each(|(x, y)| add(dot(x, y, 0.21))),
            Tile::Stripes => add(Rect::new(0.0, 0.0, 0.5, 1.0).to_path(0.1)),
            // 角をまたぐ所は、隣のますに出さず、このますの中に折り返す
            Tile::Diagonal => {
                add(poly(&[(0.0, 0.0), (0.35, 0.0), (1.0, 0.65), (1.0, 1.0)]));
                add(poly(&[(0.0, 0.65), (0.35, 1.0), (0.0, 1.0)]));
            }
            Tile::Hatch => {
                const W: f64 = 0.065;
                let band = [(0.0, 0.0), (W, 0.0), (1.0, 1.0 - W), (1.0, 1.0), (1.0 - W, 1.0), (0.0, W)];
                let corners = [[(1.0 - W, 0.0), (1.0, 0.0), (1.0, W)], [(0.0, 1.0 - W), (W, 1.0), (0.0, 1.0)]];
                for flip in [false, true] {
                    // 裏返すと回る向きも逆になるので、並びも逆にする
                    let turn = |p: &[(f64, f64)]| {
                        if flip { poly(&p.iter().rev().map(|&(x, y)| (1.0 - x, y)).collect::<Vec<_>>()) } else { poly(p) }
                    };
                    add(turn(&band));
                    corners.iter().for_each(|c| add(turn(c)));
                }
            }
            Tile::Grid => {
                add(Rect::new(0.0, 0.0, 1.0, 0.06).to_path(0.1));
                add(Rect::new(0.0, 0.06, 0.06, 1.0).to_path(0.1));
            }
            Tile::Checker => {
                add(Rect::new(0.0, 0.0, 0.5, 0.5).to_path(0.1));
                add(Rect::new(0.5, 0.5, 1.0, 1.0).to_path(0.1));
            }
            Tile::Triangles => add(poly(&[(0.5, 0.0), (1.0, 1.0), (0.0, 1.0)])),
            Tile::Waves => {
                let mut w = BezPath::new();
                w.move_to((-0.25, 0.25));
                (0..2).for_each(|i| {
                    let (x, y) = (-0.25 + i as f64 * 0.5, if i % 2 == 0 { 0.25 } else { 0.75 });
                    w.curve_to((x + 0.18, y), (x + 0.32, 1.0 - y), (x + 0.5, 1.0 - y));
                });
                add(stroked(&w, 0.12));
            }
            Tile::Plus => add(poly(&[
                (0.43, 0.22),
                (0.57, 0.22),
                (0.57, 0.43),
                (0.78, 0.43),
                (0.78, 0.57),
                (0.57, 0.57),
                (0.57, 0.78),
                (0.43, 0.78),
                (0.43, 0.57),
                (0.22, 0.57),
                (0.22, 0.43),
                (0.43, 0.43),
            ])),
            Tile::Stars => [(0.25, 0.27), (0.75, 0.77)].into_iter().for_each(|(x, y)| add(star(x, y, 0.2))),
            Tile::Hearts => [(0.25, 0.25), (0.75, 0.75)].into_iter().for_each(|(x, y)| add(heart(x, y, 0.16))),
            Tile::Brick => {
                // 目地の方を塗る。下の色が、れんがの色になる
                add(Rect::new(0.0, 0.0, 1.0, 0.05).to_path(0.1));
                add(Rect::new(0.0, 0.5, 1.0, 0.55).to_path(0.1));
                add(Rect::new(0.0, 0.05, 0.05, 0.5).to_path(0.1));
                add(Rect::new(0.5, 0.55, 0.55, 1.0).to_path(0.1));
            }
            Tile::Scales => {
                // 下の段の円が、上の段の円を隠す。見えているのは、円の上の扇の部分だけ
                for (x, y) in [(0.5, 0.5), (0.0, 0.25)] {
                    for r in [0.47, 0.31, 0.15] {
                        add(stroked(&fan(x, y, r), 0.055));
                    }
                }
            }
            Tile::Rings => {
                for (x, y) in [(0.0, 0.0), (0.5, 0.5)] {
                    add(stroked(&dot(x, y, 0.5), 0.06));
                }
            }
            Tile::Hemp => {
                let h = 3f64.sqrt();
                // 正三角形の辺と、中心から頂点への線
                for (x, y) in [(0.0, 0.0), (0.5, h / 2.0)] {
                    let (r, d, l) = ((x + 1.0, y), (x + 0.5, y + h / 2.0), (x - 0.5, y + h / 2.0));
                    for (a, b, c) in [((x, y), r, d), ((x, y), d, l)] {
                        let m = ((a.0 + b.0 + c.0) / 3.0, (a.1 + b.1 + c.1) / 3.0);
                        [a, b, c].into_iter().for_each(|q| add(line(&[m, q], 0.035)));
                    }
                    [r, d, l].into_iter().for_each(|q| add(line(&[(x, y), q], 0.035)));
                }
            }
            Tile::Image(_) => {}
        }
        p
    }
}

/// 青海波の1枚。中心が(x, y)で半径rの円のうち、下と隣の段に隠れない所。
fn fan(x: f64, y: f64, r: f64) -> BezPath {
    // 1段下の、左右にずれた円（半径0.5）に入る所は見えない
    let hidden = |a: f64| {
        let p = Point::new(x + r * a.cos(), y + r * a.sin());
        [(-0.5, 0.25), (0.5, 0.25), (0.0, 0.5)].iter().any(|&(dx, dy)| (p - Point::new(x + dx, y + dy)).hypot() < 0.5)
    };
    // 上から左右へ、隠れる所まで
    let mut half = 0.0;
    while half < 180.0 && !hidden((-90.0f64 + half).to_radians()) {
        half += 0.25;
    }
    let from = (-90.0f64 - half).to_radians();
    Arc::new(Point::new(x, y), Vec2::new(r, r), from, (half * 2.0).to_radians(), 0.0).to_path(0.0005)
}
