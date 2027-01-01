//! 動く立ち絵を描く。パーツごとの絵を役割に合わせて曲げ、いつもの重ね方で1枚にする。

use std::{collections::BTreeMap, sync::Arc};

use gd_core::{
    kurbo::{Point, Rect, Vec2},
    *,
};
use gd_text::Fonts;
use rayon::prelude::*;

use crate::Renderer;

/// 曲げる前のパーツ。
struct Piece {
    layer: Id,
    asset: Id,
    role: Role,
    /// アルファを掛けたRGBA。まわりに1画素の余白がある
    px: Vec<[f32; 4]>,
    w: usize,
    h: usize,
    /// 余白も含めた左上
    at: [i32; 2],
    /// 絵のある範囲
    ink: Rect,
    /// 髪の束ごとに、揺れる時をずらす
    phase: f64,
    /// 土台の絵の形で切り抜かれるか
    clip: bool,
}

/// 動かすための目印。縮めた後の座標で持つ。
#[derive(Clone, Debug)]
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

/// 動かせる状態にした立ち絵。
pub struct Puppet {
    /// パーツを絵に置き換えた作品
    doc: Document,
    pieces: Vec<Piece>,
    /// 自動で決めた目印と、手で直した物
    auto: Anchors,
    pub anchors: Anchors,
    renderer: Renderer,
    /// 元の画面に対する大きさ
    pub scale: f64,
    has: Has,
}
#[derive(Clone, Copy, Default)]
struct Has {
    shut: bool,
    open: bool,
    mouth: bool,
}

/// 点検で見つけたこと。
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub grade: Grade,
    pub text: String,
    /// どう直すか
    pub fix: String,
    pub role: Option<Role>,
    pub layers: Vec<Id>,
    /// 元の画面での場所
    pub area: Option<Rect>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grade {
    /// 動かせない
    Stop,
    /// 直すと良くなる
    Fix,
    /// 知っておくとよい
    Hint,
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

impl Puppet {
    /// `screen`の立ち絵を、縦横`scale`倍（1以下）で用意する。
    pub fn new(doc: &Document, screen: Id, scale: f64, fonts: Arc<Fonts>) -> Option<Puppet> {
        let scale = scale.clamp(0.01, 1.0);
        let s = doc.screen(screen)?;
        let mut out = Document { next_id: doc.next_id, screens: vec![Screen { pos: [0, 0], layers: vec![], print: None, ..s.clone() }], assets: Default::default() };
        let mut baker = Baker { doc, renderer: Renderer::new(fonts.clone()), scale, size: [s.width as i32, s.height as i32], pieces: vec![], out: &mut out };
        let layers = baker.list(&s.layers, None);
        let mut pieces = baker.pieces;
        let size = |v: u32| ((v as f64 * scale).round() as u32).max(1);
        let sc = &mut out.screens[0];
        (sc.width, sc.height, sc.layers) = (size(s.width), size(s.height), layers);
        pieces.iter_mut().enumerate().for_each(|(i, p)| p.phase = i as f64 * 0.9);
        let is = |r: Role| pieces.iter().any(|p| p.role == r);
        let has = Has { shut: is(Role::EyeShut), open: is(Role::MouthOpen), mouth: is(Role::Mouth) };
        let auto = Anchors::find(&pieces, [sc.width as f64, sc.height as f64]);
        let mut p = Puppet { doc: out, pieces, anchors: auto.clone(), auto, renderer: Renderer::new(fonts), scale, has };
        p.set_joints(&s.motion.as_ref().map(|m| m.joints.clone()).unwrap_or_default());
        Some(p)
    }

    /// 手で直した中心を使う。`joints`は元の画面の座標。
    pub fn set_joints(&mut self, joints: &BTreeMap<Joint, [f64; 2]>) {
        self.anchors = self.auto.clone();
        for (j, v) in joints {
            *self.anchors.joint_mut(*j) = Point::new(v[0] * self.scale, v[1] * self.scale);
        }
    }
    /// 自動で決めた中心。元の画面の座標。
    pub fn auto_joint(&self, j: Joint) -> Point {
        let p = self.auto.joint(j);
        Point::new(p.x / self.scale, p.y / self.scale)
    }
    pub fn size(&self) -> (u32, u32) {
        (self.doc.screens[0].width, self.doc.screens[0].height)
    }
    /// 動かせるパーツがあるか。
    pub fn alive(&self) -> bool {
        self.pieces.iter().any(|p| p.role != Role::Still)
    }
    /// 画面の背景色を出すか。
    pub fn set_background(&mut self, c: Option<Color>) {
        self.doc.screens[0].background = c;
    }
    /// 動かない絵を隠す。
    pub fn hide_still(&mut self) {
        let ids: Vec<Id> = self.pieces.iter().filter(|p| p.role == Role::Still).map(|p| p.layer).collect();
        ids.into_iter().for_each(|i| self.doc.layer_mut(i).into_iter().for_each(|l| l.visible = false));
    }

    /// 押した所の、一番上のパーツのレイヤー。座標は縮めた後の画面の物。
    pub fn pick(&self, p: Point) -> Option<Id> {
        self.pieces
            .iter()
            .rev()
            .find(|c| {
                let (x, y) = (p.x.floor() as i64 - c.at[0] as i64, p.y.floor() as i64 - c.at[1] as i64);
                x >= 0 && y >= 0 && (x as usize) < c.w && (y as usize) < c.h && c.px[y as usize * c.w + x as usize][3] > 0.2 && !self.hidden(c.role, &Pose::default())
            })
            .map(|c| c.layer)
    }

    fn hidden(&self, r: Role, p: &Pose) -> bool {
        let shut = self.has.shut && p.eyes < 0.2;
        let open = self.has.open && (p.mouth > 0.1 || !self.has.mouth);
        match r {
            Role::EyeShut => !shut,
            Role::White | Role::Iris | Role::Lash | Role::Eye => shut,
            Role::MouthOpen => !open,
            Role::Mouth => open,
            _ => false,
        }
    }

    /// 1コマを描く。アルファを掛けていないRGBA。
    pub fn draw(&mut self, f: &Frame) -> Vec<u8> {
        let a = &self.anchors;
        let size = self.size();
        let done: Vec<Option<(Vec<u8>, u32, u32, [i32; 2])>> =
            self.pieces.par_iter().map(|p| if self.hidden(p.role, &f.pose) || p.role == Role::Still { None } else { Some(warp(p, a, f, self.has, size)) }).collect();
        for (p, d) in self.pieces.iter().zip(done) {
            if p.role == Role::Still {
                continue;
            }
            let show = d.is_some();
            if let Some((px, width, height, origin)) = d {
                self.doc.assets.insert(p.asset, Arc::new(Asset { name: String::new(), width, height, origin, source: None, cut: None, warp: None, pixels: Arc::new(px) }));
            }
            self.doc.layer_mut(p.layer).into_iter().for_each(|l| l.visible = show);
        }
        self.renderer.scenes(&self.doc).remove(0).flatten()
    }

    /// 足りない物や、動かすと困る所を調べる。
    pub fn check(&mut self, doc: &Document, screen: Id) -> Vec<Finding> {
        let mut out = vec![];
        let m = doc.screen(screen).and_then(|s| s.motion.clone()).unwrap_or_default();
        let k = 1.0 / self.scale;
        let up = |r: Rect| Some(Rect::new(r.x0 * k, r.y0 * k, r.x1 * k, r.y1 * k));
        let has = |r: Role| self.pieces.iter().any(|p| p.role == r);
        let eyes = has(Role::Eye);
        // 足りないパーツ
        for &r in Role::ALL {
            let need = r.need(m.goal);
            let covered = (eyes && matches!(r, Role::White | Role::Iris | Role::Lash)) || (r == Role::MouthOpen && !has(Role::Mouth) && m.skip.contains(&Role::Mouth));
            if need == Need::Free || has(r) || m.skip.contains(&r) || covered {
                continue;
            }
            let without = match r {
                Role::Face => "ないと、顔の向きを決められません",
                Role::MouthOpen => "ないと、話す時に閉じた口が伸びるだけになります",
                Role::White | Role::Iris | Role::Lash => "ないと、まばたきや視線の動きが少なくなります",
                Role::HairFront | Role::HairBack => "ないと、髪が揺れません",
                Role::Neck => "ないと、首をかしげた時に継ぎ目が見えやすくなります",
                _ => "ないと、その部分は動きません",
            };
            out.push(Finding {
                grade: if need == Need::Must { Grade::Stop } else { Grade::Fix },
                text: format!("「{}」がありません。{without}", r.name()),
                fix: format!("sai2で描く時：{}", r.hint()),
                role: Some(r),
                layers: vec![],
                area: None,
            });
        }
        let loose = doc.unassigned(screen);
        if !loose.is_empty() {
            let names: Vec<String> = loose.iter().take(4).filter_map(|&i| Some(format!("「{}」", doc.layer_name(doc.layer(i)?)))).collect();
            let more = if loose.len() > 4 { format!("など{}枚", loose.len()) } else { String::new() };
            out.push(Finding {
                grade: Grade::Fix,
                text: format!("{}{more}の役割が決まっていません。動かずに取り残されます", names.join("")),
                fix: "「パーツ」で役割を選びます。背景なら「動かさない」にします".into(),
                role: None,
                layers: loose,
                area: None,
            });
        }
        // 隠れた所の描き足し
        let cover = |r: &[Role]| Cover::of(self.pieces.iter().filter(|p| r.contains(&p.role)), self.size());
        let face = cover(&[Role::Face]);
        if has(Role::Face) {
            for (r, name) in [(Role::White, "目"), (Role::Eye, "目"), (Role::Iris, "瞳"), (Role::Mouth, "口"), (Role::Brow, "眉"), (Role::Nose, "鼻")] {
                if r == Role::Iris && has(Role::White) {
                    continue;
                }
                let over = cover(&[r]);
                if let Some(b) = over.missing(&face, 0.06) {
                    out.push(Finding {
                        grade: Grade::Fix,
                        text: format!("{name}の下の顔が、塗られていません。{name}が動くと、穴が見えます"),
                        fix: format!("sai2で、「顔」のレイヤーの{name}の下を、肌の色で塗りつぶします"),
                        role: Some(Role::Face),
                        layers: vec![],
                        area: up(b),
                    });
                }
            }
            if has(Role::HairFront)
                && let Some(b) = self.bare_brow(&face, &cover(&[Role::HairFront]))
            {
                out.push(Finding {
                    grade: Grade::Fix,
                    text: "前髪の下の、おでこが足りません。前髪が揺れると、すき間が見えます".into(),
                    fix: "sai2で、「顔」のレイヤーのおでこを、前髪に隠れる所まで上へ描き足します".into(),
                    role: Some(Role::Face),
                    layers: vec![],
                    area: up(b),
                });
            }
        }
        if has(Role::White) && has(Role::Iris) {
            if let Some(b) = cover(&[Role::Iris]).missing(&cover(&[Role::White, Role::Lash]), 0.35) {
                out.push(Finding {
                    grade: Grade::Fix,
                    text: "瞳の下の白目が、塗られていません。視線を動かすと、穴が見えます".into(),
                    fix: "sai2で、白目を瞳の下まで塗りつぶします".into(),
                    role: Some(Role::White),
                    layers: vec![],
                    area: up(b),
                });
            }
            let free: Vec<&Piece> = self.pieces.iter().filter(|p| p.role == Role::Iris && !p.clip).collect();
            if !free.is_empty() {
                out.push(Finding {
                    grade: Grade::Hint,
                    text: "瞳が、白目にクリッピングされていません。視線を大きく動かすと、白目からはみ出ることがあります".into(),
                    fix: "瞳のレイヤーを白目のすぐ上に置いて、「下のレイヤーでクリッピング」を付けます".into(),
                    role: Some(Role::Iris),
                    layers: free.iter().map(|p| p.layer).collect(),
                    area: up(free.iter().fold(free[0].ink, |b, p| b.union(p.ink))),
                });
            }
        }
        if let (Some(f), Some(n)) = (self.ink(Role::Face), self.ink(Role::Neck))
            && n.y0 > f.y1 - f.height() * 0.06
        {
            out.push(Finding {
                grade: Grade::Fix,
                text: "首が短く、あごの下に隠れる分がありません。顔が動くと、首との間が空きます".into(),
                fix: "sai2で、首を上へ描き足します。顔の高さの1〜2割が目安です".into(),
                role: Some(Role::Neck),
                layers: vec![],
                area: up(Rect::new(n.x0, f.y1 - f.height() * 0.15, n.x1, n.y0 + 4.0)),
            });
        }
        out.extend(self.dust().into_iter().map(|(id, r, n)| Finding {
            grade: Grade::Hint,
            text: format!("「{}」に、離れた小さな点が{n}個あります。消し残しかもしれません", doc.layer(id).map_or(String::new(), |l| doc.layer_name(l))),
            fix: "sai2で、いらない点なら消します。模様なら、そのままで大丈夫です".into(),
            role: None,
            layers: vec![id],
            area: up(r),
        }));
        if self.alive() && has(Role::Face) {
            out.extend(self.holes().map(|b| Finding {
                grade: Grade::Fix,
                text: "動かした時に、向こう側が透ける所があります".into(),
                fix: "赤い枠の所を、後ろにあるパーツ（後ろ髪、体、首など）に描き足します".into(),
                role: None,
                layers: vec![],
                area: up(b),
            }));
        }
        out.sort_by_key(|f| f.grade);
        out
    }

    fn ink(&self, r: Role) -> Option<Rect> {
        self.pieces.iter().filter(|p| p.role == r).map(|p| p.ink).reduce(|a, b| a.union(b))
    }

    /// 顔の幅の真ん中あたりで、前髪の下の端より上に、顔が十分に伸びているか。
    fn bare_brow(&self, face: &Cover, hair: &Cover) -> Option<Rect> {
        let a = &self.anchors;
        let need = (a.ry * 0.14).max(2.0) as usize;
        let (x0, x1) = ((a.head.x - a.rx * 0.6).max(0.0) as usize, ((a.head.x + a.rx * 0.6) as usize).min(face.w));
        let (mut bad, mut all, mut area) = (0, 0, None::<Rect>);
        for x in x0..x1 {
            // 目より上にある前髪だけを見る
            let limit = (a.head.y as usize).min(face.h);
            let Some(low) = (0..limit).rev().find(|&y| hair.on(x, y)) else { continue };
            let Some(top) = (0..face.h).find(|&y| face.on(x, y)) else { continue };
            all += 1;
            if top + need > low {
                bad += 1;
                let r = Rect::new(x as f64, low.saturating_sub(need) as f64, x as f64 + 1.0, top.max(low) as f64);
                area = Some(area.map_or(r, |b| b.union(r)));
            }
        }
        area.filter(|_| bad * 5 > all && bad > 2)
    }

    /// 端まで動かした時に、絵の中に空く穴。
    fn holes(&mut self) -> Option<Rect> {
        let back = self.doc.screens[0].background.take();
        let still: Vec<Id> = self.pieces.iter().filter(|p| p.role == Role::Still).map(|p| p.layer).collect();
        still.iter().for_each(|&i| self.doc.layer_mut(i).into_iter().for_each(|l| l.visible = false));
        let (w, h) = self.size();
        let (w, h) = (w as usize, h as usize);
        let rest = inner_gaps(&self.draw(&Frame::default()), w, h);
        let p = Pose::default();
        let poses = [
            Pose { turn: 1.0, look_x: 1.0, ..p },
            Pose { turn: -1.0, look_x: -1.0, ..p },
            Pose { nod: 1.0, mouth: 1.0, ..p },
            Pose { nod: -1.0, ..p },
            Pose { tilt: 1.0, lean: 0.6, ..p },
            Pose { tilt: -1.0, lean: -0.6, ..p },
            Pose { arm_l: 0.6, arm_r: 0.6, ..p },
        ];
        let mut found: Option<(usize, Rect)> = None;
        for pose in poses {
            let lag = [-0.4 * pose.turn, -0.4 * pose.turn, -0.4 * pose.turn, 0.0];
            let gaps = inner_gaps(&self.draw(&Frame { pose, lag, ..Default::default() }), w, h);
            // 元からあったすき間は、少し動いても穴とはみなさない
            let near = grow(&rest, w, h, (self.anchors.rx * 0.45) as usize);
            let mut fresh: Vec<bool> = gaps.iter().zip(&near).map(|(g, r)| *g && !r).collect();
            for (n, r) in blobs(&mut fresh, w, h) {
                if found.is_none_or(|f| n > f.0) {
                    found = Some((n, r));
                }
            }
        }
        self.doc.screens[0].background = back;
        still.iter().for_each(|&i| self.doc.layer_mut(i).into_iter().for_each(|l| l.visible = true));
        let least = (self.anchors.rx * self.anchors.ry * 0.0015).max(6.0) as usize;
        found.filter(|f| f.0 >= least).map(|f| f.1.inflate(3.0, 3.0))
    }

    /// 本体から離れた、ごく小さい点。レイヤー、範囲、数。
    fn dust(&self) -> Vec<(Id, Rect, usize)> {
        self.pieces
            .iter()
            .filter(|p| p.role != Role::Still)
            .filter_map(|p| {
                let mut on: Vec<bool> = p.px.iter().map(|c| c[3] > 0.04).collect();
                let parts = blobs(&mut on, p.w, p.h);
                let most = parts.iter().map(|b| b.0).max()?;
                let small: Vec<&(usize, Rect)> = parts.iter().filter(|b| b.0 * 400 < most && b.0 <= 40).collect();
                let area = small.iter().map(|b| b.1).reduce(|a, b| a.union(b))? + Vec2::new(p.at[0] as f64, p.at[1] as f64);
                Some((p.layer, area.inflate(3.0, 3.0), small.len()))
            })
            .collect()
    }
}

/// 画面の大きさの、塗ってある所の地図。
struct Cover {
    w: usize,
    h: usize,
    a: Vec<bool>,
}
impl Cover {
    fn of<'a>(pieces: impl Iterator<Item = &'a Piece>, (w, h): (u32, u32)) -> Cover {
        let (w, h) = (w as usize, h as usize);
        let mut a = vec![false; w * h];
        for p in pieces {
            for (i, _) in p.px.iter().enumerate().filter(|(_, c)| c[3] > 0.6) {
                let (x, y) = ((i % p.w) as i64 + p.at[0] as i64, (i / p.w) as i64 + p.at[1] as i64);
                if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                    a[y as usize * w + x as usize] = true;
                }
            }
        }
        Cover { w, h, a }
    }
    fn on(&self, x: usize, y: usize) -> bool {
        self.a[y * self.w + x]
    }
    /// 自分が覆う所のうち、`under`に塗られていない割合が`limit`を超えたら、その範囲。
    fn missing(&self, under: &Cover, limit: f64) -> Option<Rect> {
        let (mut all, mut bad, mut area) = (0usize, 0usize, None::<Rect>);
        for i in (0..self.a.len()).filter(|&i| self.a[i]) {
            all += 1;
            if !under.a[i] {
                bad += 1;
                let r = Rect::from_origin_size(((i % self.w) as f64, (i / self.w) as f64), (1.0, 1.0));
                area = Some(area.map_or(r, |b| b.union(r)));
            }
        }
        area.filter(|_| bad > 3 && bad as f64 > all as f64 * limit)
    }
}

/// 外側とつながっていない、透けた所。
fn inner_gaps(px: &[u8], w: usize, h: usize) -> Vec<bool> {
    let clear: Vec<bool> = px.chunks_exact(4).map(|p| p[3] < 110).collect();
    let mut gap = clear.clone();
    let mut todo: Vec<usize> = (0..w).flat_map(|x| [x, (h - 1) * w + x]).chain((0..h).flat_map(|y| [y * w, y * w + w - 1])).collect();
    while let Some(i) = todo.pop() {
        if !std::mem::take(&mut gap[i]) {
            continue;
        }
        let (x, y) = (i % w, i / w);
        todo.extend([(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)].into_iter().flatten());
    }
    gap
}
/// 塗った所を、四方へ`r`だけ広げる。
fn grow(a: &[bool], w: usize, h: usize, r: usize) -> Vec<bool> {
    let mut row = vec![false; w * h];
    let mut out = vec![false; w * h];
    for (i, _) in a.iter().enumerate().filter(|(_, v)| **v) {
        let (x, y) = (i % w, i / w);
        row[y * w + x.saturating_sub(r)..=y * w + (x + r).min(w - 1)].fill(true);
    }
    for y in 0..h {
        for q in y.saturating_sub(r)..=(y + r).min(h - 1) {
            for x in 0..w {
                out[q * w + x] |= row[y * w + x];
            }
        }
    }
    out
}
/// つながったかたまりごとの、大きさと範囲。`on`は空になる。
fn blobs(on: &mut [bool], w: usize, h: usize) -> Vec<(usize, Rect)> {
    let mut out = vec![];
    for s in 0..on.len() {
        if !on[s] {
            continue;
        }
        let (mut n, mut b) = (0, [w, h, 0, 0]);
        let mut todo = vec![s];
        while let Some(i) = todo.pop() {
            if !std::mem::take(&mut on[i]) {
                continue;
            }
            n += 1;
            let (x, y) = (i % w, i / w);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (x, y) = (x as i64 + dx, y as i64 + dy);
                if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                    todo.push(y as usize * w + x as usize);
                }
            }
        }
        out.push((n, Rect::new(b[0] as f64, b[1] as f64, b[2] as f64, b[3] as f64)));
    }
    out
}

/// パーツを1枚ずつの絵にする係。
struct Baker<'a> {
    doc: &'a Document,
    renderer: Renderer,
    scale: f64,
    size: [i32; 2],
    pieces: Vec<Piece>,
    out: &'a mut Document,
}
impl Baker<'_> {
    fn list(&mut self, list: &[Layer], above: Option<Role>) -> Vec<Layer> {
        let mut out = vec![];
        let mut base = above;
        for l in list {
            let role = l.role.or(if l.clip { base } else { above });
            if !l.clip {
                base = role;
            }
            // 閉じた目や開いた口は、隠してあっても使う
            let wanted = l.role.is_some_and(Role::hides);
            if !l.visible && !wanted {
                continue;
            }
            let mut l = l.clone();
            l.visible = true;
            if let Content::Finish(f) = &mut l.content {
                f.scale(self.scale);
                l.mask = None;
                out.push(l);
                continue;
            }
            if let Some(kids) = self.open(&l, role) {
                let children = self.list(&kids, role);
                if let Content::Folder(f) = &mut l.content {
                    (f.children, f.one) = (children, false);
                }
                out.push(l);
                continue;
            }
            out.extend(self.piece(l, role.unwrap_or(Role::Still)));
        }
        out
    }
    /// 中身を別々に動かすフォルダなら、その中身。
    fn open(&self, l: &Layer, role: Option<Role>) -> Option<Vec<Layer>> {
        let Content::Folder(f) = &l.content else { return None };
        if f.part.is_some() || l.mask.is_some() || l.effects != Effects::default() {
            return None;
        }
        let mut mixed = false;
        f.children.iter().for_each(|c| {
            c.visit(&mut |c| {
                mixed |= c.role.is_some() && c.role != role;
                // 外の絵と混ざる塗り方は、1枚にまとめると見た目が変わる
                mixed |= l.blend == BlendMode::PassThrough && !c.is_folder() && c.visible && (c.finish().is_some() || (c.blend != BlendMode::Normal && !c.clip));
            })
        });
        mixed.then(|| f.children.clone())
    }

    fn piece(&mut self, mut l: Layer, role: Role) -> Option<Layer> {
        let mut alone = l.clone();
        (alone.opacity, alone.fill, alone.clip, alone.blend) = (1.0, 1.0, false, BlendMode::Normal);
        let mut d = Document::new("", self.size[0] as u32, self.size[1] as u32, None);
        d.assets.clone_from(&self.doc.assets);
        d.screens[0].layers.push(alone);
        let scene = self.renderer.scenes(&d).remove(0);
        let b = scene.bounds()?;
        // 画面の外へはみ出した絵も、動いて見えてくる分は残す
        let far = [self.size[0] / 2, self.size[1] / 2];
        let b = [b[0].max(-far[0]), b[1].max(-far[1]), b[2].min(self.size[0] + far[0]), b[3].min(self.size[1] + far[1])];
        if b[2] <= b[0] || b[3] <= b[1] {
            return None;
        }
        let flat = scene.cut(b);
        let (px, w, h, at) = shrink(&flat, b, self.scale);
        let mut ink: Option<Rect> = None;
        for (i, _) in px.iter().enumerate().filter(|(_, c)| c[3] > 0.04) {
            let r = Rect::from_origin_size(((i % w) as f64 + at[0] as f64, (i / w) as f64 + at[1] as f64), (1.0, 1.0));
            ink = Some(ink.map_or(r, |b| b.union(r)));
        }
        let ink = ink?;
        let asset = self.out.new_id();
        // 動かないパーツは、このまま使い続ける
        self.out.assets.insert(
            asset,
            Arc::new(Asset { name: String::new(), width: w as u32, height: h as u32, origin: at, source: None, cut: None, warp: None, pixels: Arc::new(bytes(&px)) }),
        );
        self.pieces.push(Piece { layer: l.id, asset, role, px, w, h, at, ink, phase: 0.0, clip: l.clip });
        l.content = Content::Image { asset, nine: None };
        (l.xf, l.mask, l.effects) = (Xf::default(), None, Effects::default());
        if l.blend == BlendMode::PassThrough {
            l.blend = BlendMode::Normal;
        }
        Some(l)
    }
}

fn bytes(px: &[[f32; 4]]) -> Vec<u8> {
    px.iter()
        .flat_map(|c| {
            let k = if c[3] > 0.0 { 255.0 / c[3] } else { 0.0 };
            [(c[0] * k + 0.5) as u8, (c[1] * k + 0.5) as u8, (c[2] * k + 0.5) as u8, (c[3] * 255.0 + 0.5) as u8]
        })
        .collect()
}

/// 面積の平均で縮め、まわりに1画素の余白を付ける。
fn shrink(px: &[u8], b: [i32; 4], k: f64) -> (Vec<[f32; 4]>, usize, usize, [i32; 2]) {
    let (sw, sh) = ((b[2] - b[0]) as usize, (b[3] - b[1]) as usize);
    let (x0, y0) = ((b[0] as f64 * k).floor() as i32 - 1, (b[1] as f64 * k).floor() as i32 - 1);
    let (w, h) = (((b[2] as f64 * k).ceil() as i32 + 1 - x0) as usize, ((b[3] as f64 * k).ceil() as i32 + 1 - y0) as usize);
    let spans = |n: usize, at: i32, from: i32, len: usize| -> Vec<Vec<(usize, f32)>> {
        (0..n)
            .map(|i| {
                let (a, z) = ((at + i as i32) as f64 / k - from as f64, (at + i as i32 + 1) as f64 / k - from as f64);
                (a.floor().max(0.0) as usize..z.ceil().clamp(0.0, len as f64) as usize)
                    .map(|s| (s, ((z.min(s as f64 + 1.0) - a.max(s as f64)).max(0.0) * k) as f32))
                    .filter(|s| s.1 > 1e-4)
                    .collect()
            })
            .collect()
    };
    let (xs, ys) = (spans(w, x0, b[0], sw), spans(h, y0, b[1], sh));
    let out = ys
        .par_iter()
        .flat_map_iter(|ys| {
            let mut row = vec![[0f32; 4]; sw];
            for &(y, k) in ys {
                for (o, p) in row.iter_mut().zip(px[y * sw * 4..(y + 1) * sw * 4].chunks_exact(4)) {
                    let a = p[3] as f32 / 255.0 * k;
                    (0..3).for_each(|i| o[i] += p[i] as f32 / 255.0 * a);
                    o[3] += a;
                }
            }
            xs.iter()
                .map(|xs| {
                    let mut o = [0f32; 4];
                    xs.iter().for_each(|&(x, k)| (0..4).for_each(|i| o[i] += row[x][i] * k));
                    o
                })
                .collect::<Vec<_>>()
        })
        .collect();
    (out, w, h, [x0, y0])
}

impl Anchors {
    fn find(pieces: &[Piece], size: [f64; 2]) -> Anchors {
        let ink = |r: &[Role]| pieces.iter().filter(|p| r.contains(&p.role)).map(|p| p.ink).reduce(|a, b| a.union(b));
        let live = pieces.iter().filter(|p| p.role != Role::Still).map(|p| p.ink).reduce(|a, b| a.union(b));
        let all = live.unwrap_or(Rect::new(0.0, 0.0, size[0], size[1]));
        const EYES: [Role; 5] = [Role::White, Role::Eye, Role::Iris, Role::Lash, Role::EyeShut];
        let eyes = ink(&EYES);
        let hair = ink(&[Role::HairFront]);
        let face = match (ink(&[Role::Face]), eyes) {
            // 顔のレイヤーに体まで入っていたら、目から顔の大きさを決める
            (Some(f), Some(e)) if f.height() > e.width() * 2.6 => {
                let w = e.width() * 1.25;
                Rect::from_center_size((e.center().x, e.center().y - w * 0.02), (w, w * 1.2)).intersect(f)
            }
            (Some(f), _) => f,
            (None, Some(e)) => Rect::from_center_size(e.center(), (e.width() * 1.25, e.width() * 1.5)),
            (None, None) => hair.unwrap_or(Rect::new(all.x0, all.y0, all.x1, all.y0 + all.height() * 0.35)),
        };
        let head = face.center();
        let (rx, ry) = ((face.width() / 2.0).max(1.0), (face.height() / 2.0).max(1.0));
        let body = ink(&[Role::Body]).or(ink(&[Role::Neck]));
        let neck = Point::new(head.x, face.y1 - ry * 0.06);
        let low = body.map_or(all.y1, |b| b.y1.max(all.y1.min(b.y1 + ry)));
        let root = Point::new(body.map_or(head.x, |b| b.center().x), low.max(neck.y + 1.0));
        let arms = |left: bool| {
            let mid = root.x;
            let r = pieces.iter().filter(|p| p.role == Role::Arm && (p.ink.center().x < mid) == left).map(|p| p.ink).reduce(|a, b| a.union(b));
            match r {
                Some(r) => Point::new(if left { r.x1 - r.width() * 0.3 } else { r.x0 + r.width() * 0.3 }, r.y0 + r.height() * 0.12),
                None => Point::new(mid + if left { -rx } else { rx }, neck.y + ry * 0.6),
            }
        };
        // 左右の目を1枚に描いた絵も多いので、顔の真ん中で分けて数える
        let eye = |left: bool| {
            let part = |roles: &[Role]| {
                let mut out: Option<Rect> = None;
                for p in pieces.iter().filter(|p| roles.contains(&p.role)) {
                    for (i, _) in p.px.iter().enumerate().filter(|(_, c)| c[3] > 0.3) {
                        let (x, y) = ((i % p.w) as f64 + p.at[0] as f64, (i / p.w) as f64 + p.at[1] as f64);
                        if (x + 0.5 < head.x) == left {
                            let r = Rect::new(x, y, x + 1.0, y + 1.0);
                            out = Some(out.map_or(r, |b| b.union(r)));
                        }
                    }
                }
                out
            };
            part(&[Role::White, Role::Eye]).or_else(|| part(&[Role::Iris, Role::Lash])).or_else(|| part(&[Role::EyeShut]))
        };
        Anchors {
            head,
            rx,
            ry,
            neck,
            root,
            tall: (root.y - all.y0).max(1.0),
            shoulders: [arms(true), arms(false)],
            eyes: [eye(true), eye(false)],
            floor: size[1],
            free: low < size[1] * 0.985,
        }
    }

    pub fn joint(&self, j: Joint) -> Point {
        match j {
            Joint::Neck => self.neck,
            Joint::ArmL => self.shoulders[0],
            Joint::ArmR => self.shoulders[1],
        }
    }
    fn joint_mut(&mut self, j: Joint) -> &mut Point {
        match j {
            Joint::Neck => &mut self.neck,
            Joint::ArmL => &mut self.shoulders[0],
            Joint::ArmR => &mut self.shoulders[1],
        }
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

/// 1点の行き先。
fn go(c: &Piece, a: &Anchors, f: &Frame, has: Has, p: Point) -> Point {
    let mut q = p;
    let pose = &f.pose;
    let left = p.x < a.head.x;
    let eye = a.eyes[if left { 0 } else { 1 }].or(a.eyes[if left { 1 } else { 0 }]);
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
            let m = if has.mouth { 0.25 + 0.75 * pose.mouth } else { 0.1 + 0.9 * pose.mouth };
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

/// 格子の点だけを動かし、間は三角形ごとに引き伸ばす。
fn warp(c: &Piece, a: &Anchors, f: &Frame, has: Has, size: (u32, u32)) -> (Vec<u8>, u32, u32, [i32; 2]) {
    let step = ((a.rx / 7.0) as usize).clamp(4, 48);
    let (nx, ny) = ((c.w - 1).div_ceil(step).max(1), (c.h - 1).div_ceil(step).max(1));
    // 画素の中心どうしを結ぶ
    let src = |i: usize, j: usize| ((i * step).min(c.w - 1) as f64, (j * step).min(c.h - 1) as f64);
    let o = Vec2::new(c.at[0] as f64 + 0.5, c.at[1] as f64 + 0.5);
    let pts: Vec<Point> = (0..=ny)
        .flat_map(|j| (0..=nx).map(move |i| (i, j)))
        .map(|(i, j)| {
            let (x, y) = src(i, j);
            go(c, a, f, has, Point::new(x, y) + o)
        })
        .collect();
    let b = pts.iter().fold(Rect::from_points(pts[0], pts[0]), |b, p| b.union_pt(*p));
    let lim = |v: f64, n: u32| v.clamp(-1.0, n as f64 + 1.0) as i32;
    let (x0, y0) = (lim(b.x0.floor(), size.0), lim(b.y0.floor(), size.1));
    let (w, h) = ((lim(b.x1.ceil(), size.0) - x0).max(1) as usize, (lim(b.y1.ceil(), size.1) - y0).max(1) as usize);
    let mut out = vec![[0f32; 4]; w * h];
    for j in 0..ny {
        for i in 0..nx {
            let (s0, s1) = (src(i, j), src(i + 1, j + 1));
            // 何も描いていない升は飛ばす
            let blank = (s0.1 as usize..=s1.1 as usize).all(|y| c.px[y * c.w + s0.0 as usize..=y * c.w + s1.0 as usize].iter().all(|p| p[3] <= 0.0));
            if blank {
                continue;
            }
            let k = |i: usize, j: usize| (pts[j * (nx + 1) + i] - Vec2::new(x0 as f64 + 0.5, y0 as f64 + 0.5), src(i, j));
            let (p, q, r, s) = (k(i, j), k(i + 1, j), k(i, j + 1), k(i + 1, j + 1));
            tri(&mut out, w, h, [p, q, r], c);
            tri(&mut out, w, h, [q, s, r], c);
        }
    }
    (bytes(&out), w as u32, h as u32, [x0, y0])
}

type Corner = (Point, (f64, f64));
fn tri(out: &mut [[f32; 4]], w: usize, h: usize, t: [Corner; 3], c: &Piece) {
    let [a, b, d] = t;
    let area = (b.0 - a.0).cross(d.0 - a.0);
    if area.abs() < 1e-9 {
        return;
    }
    let (y0, y1) = (a.0.y.min(b.0.y).min(d.0.y), a.0.y.max(b.0.y).max(d.0.y));
    // 隣の三角形との境目に、すき間を作らない
    const E: f64 = 1e-6;
    for y in (y0 - E).ceil().max(0.0) as i64..=((y1 + E).floor() as i64).min(h as i64 - 1) {
        let fy = y as f64;
        let (mut l, mut r) = (f64::MAX, f64::MIN);
        for (p, q) in [(a.0, b.0), (b.0, d.0), (d.0, a.0)] {
            if (p.y - fy) * (q.y - fy) <= E {
                let xs = if (q.y - p.y).abs() < 1e-9 { [p.x, q.x] } else { [p.x + (q.x - p.x) * ((fy - p.y) / (q.y - p.y)).clamp(0.0, 1.0); 2] };
                (l, r) = (l.min(xs[0]).min(xs[1]), r.max(xs[0]).max(xs[1]));
            }
        }
        for x in (l - E).ceil().max(0.0) as i64..=((r + E).floor() as i64).min(w as i64 - 1) {
            let p = Point::new(x as f64, fy) - a.0;
            let u = p.cross(d.0 - a.0) / area;
            let v = (b.0 - a.0).cross(p) / area;
            let sx = a.1.0 + u * (b.1.0 - a.1.0) + v * (d.1.0 - a.1.0);
            let sy = a.1.1 + u * (b.1.1 - a.1.1) + v * (d.1.1 - a.1.1);
            out[y as usize * w + x as usize] = sample(c, sx, sy);
        }
    }
}
fn sample(c: &Piece, x: f64, y: f64) -> [f32; 4] {
    let (x, y) = (x.clamp(0.0, (c.w - 1) as f64), y.clamp(0.0, (c.h - 1) as f64));
    let (i, j) = (x as usize, y as usize);
    let (fx, fy) = ((x - i as f64) as f32, (y - j as f64) as f32);
    let (i1, j1) = ((i + 1).min(c.w - 1), (j + 1).min(c.h - 1));
    let (a, b, d, e) = (c.px[j * c.w + i], c.px[j * c.w + i1], c.px[j1 * c.w + i], c.px[j1 * c.w + i1]);
    std::array::from_fn(|n| {
        let t = a[n] + (b[n] - a[n]) * fx;
        let u = d[n] + (e[n] - d[n]) * fx;
        t + (u - t) * fy
    })
}

/// 立ち絵の、画面に出す時の倍率。長い辺が`side`に収まる大きさ。
pub fn puppet_scale(s: &Screen, side: u32) -> f64 {
    (side as f64 / s.width.max(s.height).max(1) as f64).min(1.0)
}
