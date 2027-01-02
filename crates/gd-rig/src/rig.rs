//! パーツの曲げ方。

use kurbo::{Point, Rect, Vec2};
use serde::{Deserialize, Serialize};

use crate::{Frame, Joint, Pose, Role};

/// 差分ごとの、今見せている物。（差分の番号、選んだ物の番号）
pub type Worn = Vec<(u64, Option<u64>)>;

/// 曲げるパーツの、形の分だけ。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skin {
    pub role: Role,
    /// 余白も含めた左上
    pub at: [i32; 2],
    pub w: usize,
    pub h: usize,
    /// 格子の間隔
    pub step: usize,
    /// 絵のある範囲
    pub ink: Rect,
    /// 髪の束ごとに、揺れる時をずらす
    pub phase: f64,
    /// 土台の絵の形で切り抜かれるか
    pub clip: bool,
    /// 見えるための条件。（差分、選んだ物）が全部そろった時だけ見える
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Worn,
    /// 差分の中に目があれば、その目の場所
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eyes: Option<[Option<Rect>; 2]>,
}

/// 動かすための目印。縮めた後の座標で持つ。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Anchors {
    /// 顔の中心と、半分の幅と高さ
    pub head: Point,
    pub rx: f64,
    pub ry: f64,
    pub neck: Point,
    /// 体の一番下の真ん中と、頭の上までの高さ
    pub root: Point,
    pub tall: f64,
    pub shoulders: [Point; 2],
    /// 左右の目
    pub eyes: [Option<Rect>; 2],
    /// 画面の下の端
    pub floor: f64,
    /// 足まで描いてあり、体ごと跳べる
    pub free: bool,
}

/// 今見えているパーツに、どれがあるか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Has {
    /// 開いた目、閉じた目
    pub eyes: bool,
    pub shut: bool,
    pub open: bool,
    pub mouth: bool,
}
impl Has {
    pub fn of<'a>(parts: impl Iterator<Item = &'a Skin>, look: &Worn) -> Has {
        let mut h = Has::default();
        for p in parts.filter(|p| p.shown(look)) {
            match p.role {
                Role::White | Role::Iris | Role::Lash | Role::Eye => h.eyes = true,
                Role::EyeShut => h.shut = true,
                Role::MouthOpen => h.open = true,
                Role::Mouth => h.mouth = true,
                _ => {}
            }
        }
        h
    }
    /// 姿勢の都合で、今は隠す役割か。
    pub fn hides(&self, r: Role, p: &Pose) -> bool {
        // 閉じた目だけで描いた表情（にっこりなど）では、いつも閉じた目を見せる
        let shut = self.shut && (p.eyes < 0.2 || !self.eyes);
        let open = self.open && (p.mouth > 0.1 || !self.mouth);
        match r {
            Role::EyeShut => !shut,
            Role::White | Role::Iris | Role::Lash | Role::Eye => shut,
            Role::MouthOpen => !open,
            Role::Mouth => open,
            _ => false,
        }
    }
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn turn(p: Point, c: Point, deg: f64) -> Point {
    let (s, k) = deg.to_radians().sin_cos();
    let d = p - c;
    Point::new(c.x + d.x * k - d.y * s, c.y + d.x * s + d.y * k)
}

impl Anchors {
    pub fn joint(&self, j: Joint) -> Point {
        match j {
            Joint::Neck => self.neck,
            Joint::ArmL => self.shoulders[0],
            Joint::ArmR => self.shoulders[1],
        }
    }
    pub fn joint_mut(&mut self, j: Joint) -> &mut Point {
        match j {
            Joint::Neck => &mut self.neck,
            Joint::ArmL => &mut self.shoulders[0],
            Joint::ArmR => &mut self.shoulders[1],
        }
    }
    /// 顔の大きさに合う、格子の間隔。
    pub fn step(&self) -> usize {
        ((self.rx / 7.0) as usize).clamp(4, 48)
    }

    /// 頭の向きによる動き。球の表面に貼った絵のように、中心に近い所ほど大きく動く。
    fn face(&self, p: Point, role: Role, f: &Frame) -> Point {
        let r = self.rx.max(self.ry * 0.8) * 1.15;
        let (u, v) = ((p.x - self.head.x) / r, (p.y - self.head.y) / r);
        let s = (1.0 - 0.75 * u * u - 0.35 * v * v).max(0.0);
        let z = match role {
            Role::Face => s * 0.85,
            Role::Nose => s + 0.22,
            Role::Glasses => s + 0.10,
            Role::HairFront => s + 0.16,
            Role::HairPin => s * 0.9 + 0.12,
            Role::HairSide => s * 0.7 + 0.24,
            Role::Ear => s * 0.2,
            Role::HairBack => -0.20,
            _ => s + 0.02,
        };
        let (sx, cx) = (f.pose.turn * 18f64.to_radians()).sin_cos();
        let (sy, cy) = (f.pose.nod * 16f64.to_radians()).sin_cos();
        // 後ろ髪は、幅が縮むと顔の横にすき間ができるので、そのままの幅にする
        let cx = if role == Role::HairBack { 1.0 } else { cx };
        let cy = if role == Role::HairBack { 1.0 } else { cy };
        let q = Point::new(self.head.x + r * (u * cx + z * sx), self.head.y + r * (v * cy - z * sy));
        turn(q, self.neck, f.pose.tilt * 11.0)
    }

    /// 体全体の、しなりと息。足元は動かない。
    fn bend(&self, p: Point, f: &Frame) -> Point {
        let h = ((self.root.y - p.y) / self.tall).max(0.0);
        let lean = f.pose.lean + f.pose.turn * 0.12 + f.pose.tilt * 0.08;
        let c = smooth(h / 0.55);
        let up = f.breath * 0.010 * self.tall * c + f.pose.jump * self.tall * if self.free { 0.05 } else { 0.022 * c };
        Point::new(p.x + lean * 0.10 * self.tall * h.powf(1.6), p.y - up + lean.abs() * 0.008 * self.tall * h * h)
    }
}

/// 遅れて付いてくる揺れ。根元は動かず、先ほど大きく動く。
fn swing(p: Point, q: Point, root: f64, len: f64, lag: f64, f: &Frame, phase: f64) -> Point {
    let t = ((p.y - root) / len.max(1.0)).clamp(0.0, 1.3);
    let wave = (std::f64::consts::TAU * f.wave + phase - t * 1.6).sin();
    let dx = (lag * 0.20 + f.wind * 0.030 * wave) * len * t * t;
    Point::new(q.x + dx, q.y - dx * dx / (2.0 * len.max(1.0)))
}

impl Skin {
    /// 今の差分で見えるか。
    pub fn shown(&self, look: &Worn) -> bool {
        self.when.iter().all(|(g, o)| look.iter().find(|l| l.0 == *g).is_none_or(|l| l.1 == *o))
    }
    /// 格子の、横と縦の升の数。
    pub fn grid(&self) -> (usize, usize) {
        ((self.w - 1).div_ceil(self.step).max(1), (self.h - 1).div_ceil(self.step).max(1))
    }
    /// 格子の点の、元の絵での場所。画素の中心どうしを結ぶ。
    pub fn src(&self, i: usize, j: usize) -> (f64, f64) {
        ((i * self.step).min(self.w - 1) as f64, (j * self.step).min(self.h - 1) as f64)
    }
    /// 格子の点の、動いた後の場所。
    pub fn points<'a>(&'a self, a: &'a Anchors, f: &'a Frame, has: Has) -> impl Iterator<Item = Point> + 'a {
        let (nx, ny) = self.grid();
        let o = Vec2::new(self.at[0] as f64 + 0.5, self.at[1] as f64 + 0.5);
        (0..=ny).flat_map(move |j| (0..=nx).map(move |i| (i, j))).map(move |(i, j)| {
            let (x, y) = self.src(i, j);
            go(self, a, f, has, Point::new(x, y) + o)
        })
    }
}

/// 1点の行き先。
fn go(c: &Skin, a: &Anchors, f: &Frame, has: Has, p: Point) -> Point {
    let mut q = p;
    let pose = &f.pose;
    let left = p.x < a.head.x;
    let eyes = c.eyes.as_ref().unwrap_or(&a.eyes);
    let eye = eyes[if left { 0 } else { 1 }].or(eyes[if left { 1 } else { 0 }]);
    let e = pose.eyes;
    if let Some(b) = eye {
        // まぶたが閉じる高さ
        let line = b.y0 + b.height() * 0.76;
        match c.role {
            Role::White => q.y = line + (q.y - line) * (0.05 + 0.95 * e),
            Role::Eye => q.y = line + (q.y - line) * (0.12 + 0.88 * e),
            Role::Iris => {
                q.x += pose.look_x * 0.15 * b.width();
                q.y -= pose.look_y * 0.12 * b.height();
                if !c.clip {
                    q.y = line + (q.y - line) * (0.05 + 0.95 * e);
                }
            }
            Role::Lash => {
                let n = ((p.x - b.center().x) / (b.width() / 2.0).max(1.0)).clamp(-1.2, 1.2);
                // 弓なりの線を、下がりながら平らにする
                q.y += (1.0 - e) * ((line - b.y0) * 0.80 + b.height() * 0.16 * (1.0 - n * n));
            }
            _ => {}
        }
    }
    match c.role {
        Role::Brow => {
            let inner = 1.0 - ((p.x - a.head.x).abs() / a.rx).min(1.0);
            q.y += (-pose.brow * 0.075 + (-pose.brow).max(0.0) * 0.05 * inner + (1.0 - e) * 0.02) * a.ry * 2.0 * 0.6;
        }
        Role::MouthOpen => {
            let m = match () {
                _ if has.mouth => 0.25 + 0.75 * pose.mouth,
                // 開いた口だけで描いた表情は、ふだんから開いて見せる
                _ if !c.when.is_empty() => 0.8 + 0.2 * pose.mouth,
                _ => 0.1 + 0.9 * pose.mouth,
            };
            q.y = c.ink.y0 + (q.y - c.ink.y0) * m;
            q.x = c.ink.center().x + (q.x - c.ink.center().x) * (0.88 + 0.12 * pose.mouth);
        }
        Role::Mouth if !has.open => q.y = c.ink.y0 + (q.y - c.ink.y0) * (1.0 + 1.6 * pose.mouth),
        _ => {}
    }
    q = match c.role {
        Role::Still => return p,
        Role::HairFront => {
            let root = a.head.y - a.ry * 0.75;
            swing(p, a.face(q, c.role, f), root, (c.ink.y1 - root).max(a.ry * 0.3), f.lag[0] * 0.7, f, c.phase)
        }
        Role::HairSide => {
            let root = a.head.y - a.ry * 0.5;
            swing(p, a.face(q, c.role, f), root, (c.ink.y1 - root).max(a.ry * 0.3), f.lag[1], f, c.phase)
        }
        Role::HairBack => {
            let root = a.head.y - a.ry * 0.2;
            swing(p, a.face(q, c.role, f), root, (c.ink.y1 - root).max(a.ry * 0.3), f.lag[2], f, c.phase)
        }
        Role::Neck => {
            // 上は顔に、下は体に付いていく
            let k = smooth((c.ink.y1 - p.y) / (c.ink.y1 - c.ink.y0).max(1.0) * 1.15 - 0.1);
            let h = Point::new(q.x + pose.turn * a.rx * 0.13, q.y - pose.nod * a.ry * 0.10);
            q + (turn(h, a.neck, pose.tilt * 11.0) - q) * k
        }
        Role::Arm => {
            let l = if c.ink.x0 < a.root.x && c.ink.x1 > a.root.x && c.ink.width() > a.rx * 2.4 { p.x < a.root.x } else { c.ink.center().x < a.root.x };
            let (s, v) = if l { (a.shoulders[0], pose.arm_l) } else { (a.shoulders[1], -pose.arm_r) };
            let r = turn(q, s, v * 32.0);
            if c.ink.y1 < a.floor - 2.0 {
                return a.bend(r, f);
            }
            // 画面の下で切れた腕は、切り口が見えないよう、ひじだけを張り出す
            let mid = c.ink.y0 + c.ink.height() * 0.45;
            q + (r - q) * 0.6 * (1.0 - smooth((p.y - mid) / (c.ink.y1 - mid).max(1.0)))
        }
        Role::Swing => swing(p, q, c.ink.y0, c.ink.height(), f.lag[3], f, c.phase),
        Role::Body => q,
        r => a.face(q, r, f),
    };
    a.bend(q, f)
}
