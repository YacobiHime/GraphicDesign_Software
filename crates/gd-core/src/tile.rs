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
    /// 細い斜線
    Pinstripe,
    Zigzag,
    /// 亀甲
    Hexagon,
    Diamonds,
    /// 千鳥格子
    Hound,
    /// 矢絣
    Arrows,
    Gingham,
    /// 紙
    Paper,
    /// 和紙
    Washi,
    /// 布
    Canvas,
    /// 綾織りの布
    Twill,
    /// 木目
    Wood,
    /// ざらざら
    Grain,
    /// もや
    Haze,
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
    ("細い斜線", "基本", Tile::Pinstripe),
    ("ギザギザ", "基本", Tile::Zigzag),
    ("ギンガム", "基本", Tile::Gingham),
    ("網点", "まんが", Tile::Halftone),
    ("網かけ", "まんが", Tile::Hatch),
    ("三角", "図形", Tile::Triangles),
    ("プラス", "図形", Tile::Plus),
    ("ひし形", "図形", Tile::Diamonds),
    ("千鳥格子", "図形", Tile::Hound),
    ("星", "図形", Tile::Stars),
    ("ハート", "図形", Tile::Hearts),
    ("波線", "自然", Tile::Waves),
    ("れんが", "自然", Tile::Brick),
    ("青海波", "和柄", Tile::Scales),
    ("七宝", "和柄", Tile::Rings),
    ("麻の葉", "和柄", Tile::Hemp),
    ("亀甲", "和柄", Tile::Hexagon),
    ("矢絣", "和柄", Tile::Arrows),
    ("紙", "質感", Tile::Paper),
    ("和紙", "質感", Tile::Washi),
    ("布", "質感", Tile::Canvas),
    ("綾織り", "質感", Tile::Twill),
    ("木目", "質感", Tile::Wood),
    ("ざらざら", "質感", Tile::Grain),
    ("もや", "質感", Tile::Haze),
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
            Tile::Zigzag => 0.6,
            Tile::Diamonds => 1.6,
            Tile::Hexagon => 3f64.sqrt(),
            _ => 1.0,
        }
    }
    /// 最初の大きさ（1ますの幅）。
    pub fn start(self) -> f64 {
        match self {
            Tile::Diagonal | Tile::Hatch => 16.0,
            Tile::Halftone => 12.0,
            Tile::Stripes | Tile::Checker | Tile::Grid => 32.0,
            Tile::Hemp | Tile::Hexagon | Tile::Gingham | Tile::Arrows => 48.0,
            Tile::Pinstripe => 14.0,
            Tile::Diamonds => 30.0,
            Tile::Paper | Tile::Washi | Tile::Wood | Tile::Haze => 512.0,
            Tile::Canvas | Tile::Twill | Tile::Grain => 256.0,
            _ => 40.0,
        }
    }
    /// 紙や布のような、むらのある柄か。形の線では表せない。
    pub fn is_texture(self) -> bool {
        use Tile::*;
        matches!(self, Paper | Washi | Canvas | Twill | Wood | Grain | Haze)
    }
    /// 線の形ではなく、濃さで決まる柄の、ますの中での濃さ（0〜1）。`x`と`y`は0〜1で、端どうしがつながる。
    pub fn shade(self, x: f64, y: f64) -> Option<f32> {
        // `n`ますで一周するむら
        let m = |fx: u32, fy: u32, seed: u32| looped(x * fx as f64, y * fy as f64, fx, fy, seed);
        let wrap = |v: f64| v - v.floor();
        // 細い筋。むらの、ちょうど真ん中の高さの所だけを拾う
        let vein = |v: f64, sharp: f64| (1.0 - ((v - 0.5).abs() * 2.0 * sharp)).max(0.0);
        let v = match self {
            Tile::Gingham => {
                let on = |v: f64| if v < 0.5 { 0.5 } else { 0.0 };
                on(x) + on(y)
            }
            Tile::Paper => {
                let low = m(5, 5, 1) * 0.5 + m(13, 13, 2) * 0.5;
                let pulp = m(90, 90, 3) * 0.5 + m(190, 190, 4) * 0.5;
                let (bx, by) = (m(9, 9, 7) * 5.0, m(9, 9, 8) * 5.0);
                let hair = vein(looped(x * 46.0 + bx, y * 20.0 + by, 46, 20, 5), 16.0).max(vein(looped(x * 19.0 + by, y * 44.0 + bx, 19, 44, 6), 16.0));
                let here = ((m(24, 24, 9) - 0.56) * 5.0).clamp(0.0, 1.0);
                0.10 + low * 0.24 + (pulp - 0.5) * 0.52 + hair * here * 0.34
            }
            Tile::Washi => {
                let low = m(4, 4, 11) * 0.6 + m(11, 11, 12) * 0.4;
                let (bx, by) = (m(5, 5, 13) - 0.5, m(5, 5, 14) - 0.5);
                // 向きの違う、長い繊維。`(a, b)`は、端がつながるよう整数にする
                let fiber = |a: f64, b: f64, n: u32, s: u32, on: f64| {
                    let (u, v) = (x * a + y * b, y * a - x * b);
                    let across = looped(v * n as f64 + bx * 3.0, u * 2.0 + by, n, 2, s);
                    let here = ((looped(v * n as f64, u * 5.0 + bx * 2.0, n, 5, s + 1) - on) * 5.0).clamp(0.0, 1.0);
                    vein(across, 11.0) * here
                };
                let hair = [
                    (1.0, 0.0, 26, 15, 0.60),
                    (0.0, 1.0, 24, 17, 0.62),
                    (1.0, 1.0, 20, 19, 0.58),
                    (1.0, -1.0, 19, 21, 0.60),
                    (2.0, 1.0, 13, 23, 0.58),
                    (1.0, -2.0, 13, 25, 0.58),
                    (1.0, 3.0, 9, 27, 0.60),
                    (3.0, -1.0, 9, 29, 0.62),
                ]
                .into_iter()
                .fold(0.0f64, |h, (a, b, n, s, on)| h.max(fiber(a, b, n, s, on)));
                0.06 + low * 0.24 + (m(150, 150, 31) - 0.5) * 0.20 + hair * 0.5
            }
            Tile::Canvas => {
                const N: f64 = 44.0;
                let (u, v) = (x * N, y * N);
                let over = (u.floor() + v.floor()) as i64 % 2 == 0;
                let round = |t: f64| (wrap(t) * std::f64::consts::PI).sin();
                // 糸の太さと色のばらつき
                let tone = |i: f64, along: f64, s: u32| looped(i + 0.5, along * 7.0, N as u32, 7, s);
                let (across, along, t) = if over { (round(v), round(u), tone(v.floor(), x, 31)) } else { (round(u), round(v), tone(u.floor(), y, 32)) };
                0.92 - across.powf(0.55) * 0.55 - along * 0.16 + (t - 0.5) * 0.42 + (m(180, 180, 33) - 0.5) * 0.2
            }
            Tile::Twill => {
                const N: f64 = 40.0;
                let (u, v) = (x * N, y * N);
                let t = wrap((u + v) / 4.0);
                let ridge = (t * std::f64::consts::PI).sin().powf(0.7);
                let thread = looped(u, y * 9.0, N as u32, 9, 41) * 0.5 + looped(x * 9.0, v, 9, N as u32, 42) * 0.5;
                let stitch = (wrap(v) * std::f64::consts::PI).sin();
                0.94 - ridge * 0.58 - stitch * 0.12 + (thread - 0.5) * 0.5 + (m(200, 200, 43) - 0.5) * 0.22
            }
            Tile::Wood => {
                let bend = m(2, 5, 51) * 1.3 + m(3, 11, 52) * 0.35;
                let t = wrap(y * 9.0 + bend * 3.0);
                // 年輪は、片側がゆっくり濃くなり、急に薄くなる
                let ringed = if t < 0.86 { (t / 0.86).powf(2.2) } else { 1.0 - (t - 0.86) / 0.14 };
                let pore = looped(x * 10.0, y * 210.0, 10, 210, 53);
                0.12 + ringed * 0.44 + (pore - 0.5) * 0.4 + (m(3, 40, 54) - 0.5) * 0.2
            }
            Tile::Grain => {
                let v = m(128, 128, 61) * 0.35 + m(230, 230, 62) * 0.65;
                (v - 0.5) * 1.9 + 0.38
            }
            Tile::Haze => {
                let (bx, by) = (m(3, 3, 71) * 1.6, m(3, 3, 72) * 1.6);
                let f = |n: u32, s: u32| looped(x * n as f64 + bx, y * n as f64 + by, n, n, s);
                let v = f(3, 73) * 0.52 + f(6, 74) * 0.27 + f(13, 75) * 0.14 + f(27, 76) * 0.07;
                let t = ((v - 0.28) / 0.46).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            }
            _ => return None,
        };
        Some(v.clamp(0.0, 1.0) as f32)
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
            Tile::Pinstripe => {
                const W: f64 = 0.16;
                add(poly(&[(0.0, 0.0), (W, 0.0), (1.0, 1.0 - W), (1.0, 1.0)]));
                add(poly(&[(0.0, 1.0 - W), (W, 1.0), (0.0, 1.0)]));
            }
            Tile::Zigzag => add(poly(&[(0.0, 0.0), (0.5, 0.3), (1.0, 0.0), (1.0, 0.3), (0.5, 0.6), (0.0, 0.3)])),
            Tile::Hexagon => {
                let h = 3f64.sqrt();
                // 横に1、縦に√3で一周する、辺の長さ1/√3の六角形
                let e = 1.0 / h;
                for (x, y) in [(0.5, h / 2.0), (0.0, 0.0), (1.0, 0.0), (0.0, h), (1.0, h)] {
                    for k in [1.0, 0.52] {
                        let at = |i: usize| {
                            let a = (i as f64 * 60.0 + 30.0).to_radians();
                            (x + a.cos() * e * k, y + a.sin() * e * k)
                        };
                        add(stroked(&poly(&(0..6).map(at).collect::<Vec<_>>()), if k == 1.0 { 0.06 } else { 0.05 }));
                    }
                }
            }
            Tile::Diamonds => add(poly(&[(0.5, 0.0), (1.0, 0.8), (0.5, 1.6), (0.0, 0.8)])),
            Tile::Hound => {
                let q = 0.25;
                let mut k = |p: &[(f64, f64)]| add(poly(&p.iter().map(|&(x, y)| (x * q, y * q)).collect::<Vec<_>>()));
                k(&[(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)]);
                k(&[(2.0, 0.0), (3.0, 0.0), (2.0, 1.0)]);
                k(&[(4.0, 0.0), (4.0, 1.0), (3.0, 2.0), (2.0, 2.0)]);
                k(&[(0.0, 2.0), (1.0, 2.0), (0.0, 3.0)]);
                k(&[(2.0, 2.0), (2.0, 3.0), (1.0, 4.0), (0.0, 4.0)]);
            }
            Tile::Arrows => {
                // 隣の列は、半分ずらして色を入れ替える
                let (a, b) = (0.03, 0.47);
                for (x, y) in [(0.0, 0.0), (0.5, 0.5)] {
                    for y in [y, y - 1.0] {
                        add(poly(&[(x + a, y + 0.14), (x + 0.25, y), (x + b, y + 0.14), (x + b, y + 0.64), (x + 0.25, y + 0.5), (x + a, y + 0.64)]));
                    }
                }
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
            Tile::Gingham => {
                add(Rect::new(0.0, 0.0, 0.5, 1.0).to_path(0.1));
                add(Rect::new(0.5, 0.0, 1.0, 0.5).to_path(0.1));
            }
            Tile::Paper | Tile::Washi | Tile::Canvas | Tile::Twill | Tile::Wood | Tile::Grain | Tile::Haze | Tile::Image(_) => {}
        }
        p
    }
}

/// 横`w`、縦`h`で一周して、端どうしがつながるむら（0〜1）。
fn looped(x: f64, y: f64, w: u32, h: u32, seed: u32) -> f64 {
    let at = |i: f64, j: f64| {
        let (i, j) = ((i as i64).rem_euclid(w as i64) as u32, (j as i64).rem_euclid(h as i64) as u32);
        let mut h = i.wrapping_mul(0x9E37_79B1) ^ j.wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
        h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
        (h ^ (h >> 15)) as f64 / u32::MAX as f64
    };
    let (i, j) = (x.floor(), y.floor());
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let (u, v) = (s(x - i), s(y - j));
    let row = |j: f64| at(i, j) * (1.0 - u) + at(i + 1.0, j) * u;
    row(j) * (1.0 - v) + row(j + 1.0) * v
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
