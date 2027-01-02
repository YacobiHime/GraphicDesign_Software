//! 動く立ち絵を描く。パーツごとの絵を役割に合わせて曲げ、いつもの重ね方で1枚にする。

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use gd_core::{
    kurbo::{Point, Rect, Vec2},
    *,
};
use gd_text::Fonts;
use rayon::prelude::*;

use crate::Renderer;

/// 曲げる前のパーツ。
pub(crate) struct Piece {
    pub layer: Id,
    pub asset: Id,
    /// アルファを掛けたRGBA。まわりに1画素の余白がある
    pub px: Vec<[f32; 4]>,
    pub part: Skin,
}
impl std::ops::Deref for Piece {
    type Target = Skin;
    fn deref(&self) -> &Skin {
        &self.part
    }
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
    /// 差分ごとに見せる物
    worn: Worn,
    /// 初めに見せる物
    first: Worn,
    /// 背景など、動かない絵も出すか
    still: bool,
}

/// 書き出しに使う、パーツ1枚の絵。
pub struct Sprite<'a> {
    pub layer: Id,
    pub part: &'a Skin,
    /// アルファを掛けたRGBA
    pub px: &'a [[f32; 4]],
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

impl Puppet {
    /// `screen`の立ち絵を、縦横`scale`倍（1以下）で用意する。
    pub fn new(doc: &Document, screen: Id, scale: f64, fonts: Arc<Fonts>) -> Option<Puppet> {
        Self::make(doc, screen, scale, fonts, false)
    }
    /// Webのゲームへ書き出すための物。絵の全体に掛ける仕上げは、パーツごとに焼き込む。
    pub fn for_web(doc: &Document, screen: Id, scale: f64, fonts: Arc<Fonts>) -> Option<Puppet> {
        Self::make(doc, screen, scale, fonts, true)
    }
    fn make(doc: &Document, screen: Id, scale: f64, fonts: Arc<Fonts>, web: bool) -> Option<Puppet> {
        let scale = scale.clamp(0.01, 1.0);
        let s = doc.screen(screen)?;
        let mut out = Document { next_id: doc.next_id, screens: vec![Screen { pos: [0, 0], layers: vec![], print: None, ..s.clone() }], assets: Default::default() };
        let mut baker = Baker {
            apart: Default::default(),
            hidden: Default::default(),
            doc,
            renderer: Renderer::new(fonts.clone()),
            scale,
            size: [s.width as i32, s.height as i32],
            pieces: vec![],
            over: vec![],
            web,
            out: &mut out,
        };
        let layers = baker.list(&s.layers, None, &vec![]);
        let mut pieces = baker.pieces;
        let size = |v: u32| ((v as f64 * scale).round() as u32).max(1);
        let sc = &mut out.screens[0];
        (sc.width, sc.height, sc.layers) = (size(s.width), size(s.height), layers);
        pieces.iter_mut().enumerate().for_each(|(i, p)| p.part.phase = i as f64 * 0.9);
        let worn: Worn = doc.switches(screen).iter().map(|s| (s.id, s.now)).collect();
        let auto = {
            // 大きさや中心は、初めに見せる物から決める
            let seen: Vec<&Piece> = pieces.iter().filter(|p| p.shown(&worn)).collect();
            let all: Vec<&Piece> = pieces.iter().collect();
            find(if seen.iter().any(|p| p.role != Role::Still) { &seen } else { &all }, [sc.width as f64, sc.height as f64])
        };
        // 表情ごとに描いた目は、その目の高さで閉じる
        let eyes: Vec<_> = pieces
            .iter()
            .map(|p| {
                let same: Vec<&Piece> = pieces.iter().filter(|q| q.when == p.when).collect();
                let drawn = |r: &[Role]| same.iter().any(|q| r.contains(&q.role));
                let whole = !p.when.is_empty() && (drawn(&[Role::White, Role::Eye]) || (drawn(&[Role::EyeShut]) && !drawn(&[Role::Iris, Role::Lash])));
                whole.then(|| [true, false].map(|l| eye(&same, auto.head, l)))
            })
            .collect();
        let step = auto.step();
        pieces.iter_mut().zip(eyes).for_each(|(p, e)| (p.part.eyes, p.part.step) = (e, step));
        let mut p = Puppet { doc: out, pieces, anchors: auto.clone(), auto, renderer: Renderer::new(fonts), scale, first: worn.clone(), worn, still: true };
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
        self.still = false;
    }
    /// 差分ごとに見せる物を替える。
    pub fn set_worn(&mut self, w: &Worn) {
        self.worn.clone_from(w);
    }
    /// パーツの絵。下から順に並ぶ。
    pub fn sprites(&self) -> impl Iterator<Item = Sprite<'_>> {
        self.pieces.iter().filter(|p| self.still || p.role != Role::Still).map(|p| Sprite { layer: p.layer, part: &p.part, px: &p.px })
    }
    /// パーツに置き換えた後の、レイヤーの重なり方。
    pub fn layers(&self) -> &[Layer] {
        &self.doc.screens[0].layers
    }
    /// 今見えているパーツに、どれがあるか。
    fn has(&self) -> Has {
        Has::of(self.pieces.iter().map(|p| &p.part), &self.worn)
    }
    fn seen(&self) -> impl Iterator<Item = &Piece> {
        self.pieces.iter().filter(|p| p.shown(&self.worn))
    }

    /// 押した所の、一番上のパーツのレイヤー。座標は縮めた後の画面の物。
    pub fn pick(&self, p: Point) -> Option<Id> {
        let has = self.has();
        self.pieces
            .iter()
            .rev()
            .filter(|c| c.shown(&self.worn) && !has.hides(c.role, &Pose::default()))
            .find(|c| {
                let (x, y) = (p.x.floor() as i64 - c.at[0] as i64, p.y.floor() as i64 - c.at[1] as i64);
                x >= 0 && y >= 0 && (x as usize) < c.w && (y as usize) < c.h && c.px[y as usize * c.w + x as usize][3] > 0.2
            })
            .map(|c| c.layer)
    }

    /// 1コマを描く。アルファを掛けていないRGBA。
    pub fn draw(&mut self, f: &Frame) -> Vec<u8> {
        let (a, size, has) = (&self.anchors, self.size(), self.has());
        let done: Vec<Option<(Vec<u8>, u32, u32, [i32; 2])>> = self
            .pieces
            .par_iter()
            .map(|p| if p.role == Role::Still || !p.shown(&self.worn) || has.hides(p.role, &f.pose) { None } else { Some(warp(p, a, f, has, size)) })
            .collect();
        for (p, d) in self.pieces.iter().zip(done) {
            let show = if p.role == Role::Still { self.still && p.shown(&self.worn) } else { d.is_some() };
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
        let worn = std::mem::replace(&mut self.worn, self.first.clone());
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
        let cover = |r: &[Role]| Cover::of(self.seen().filter(|p| r.contains(&p.role)), self.size());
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
            let free: Vec<&Piece> = self.seen().filter(|p| p.role == Role::Iris && !p.clip).collect();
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
        self.worn = worn;
        out.sort_by_key(|f| f.grade);
        out
    }

    fn ink(&self, r: Role) -> Option<Rect> {
        self.seen().filter(|p| p.role == r).map(|p| p.ink).reduce(|a, b| a.union(b))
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
        let still = std::mem::replace(&mut self.still, false);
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
        self.still = still;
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
pub(crate) struct Baker<'a> {
    /// 役割がなくても、別々の1枚にするレイヤーと、隠してあっても使うレイヤー
    pub apart: BTreeSet<Id>,
    pub hidden: BTreeSet<Id>,
    pub doc: &'a Document,
    pub renderer: Renderer,
    pub scale: f64,
    pub size: [i32; 2],
    pub pieces: Vec<Piece>,
    /// 今見ているレイヤーの上に掛かる仕上げ。Web用の時だけ集める
    pub over: Vec<Layer>,
    pub web: bool,
    pub out: &'a mut Document,
}
impl Baker<'_> {
    pub fn list(&mut self, list: &[Layer], above: Option<Role>, when: &Worn) -> Vec<Layer> {
        self.kids(list, above, when, None)
    }
    /// `switch`は、中身を切り替えるフォルダなら、その番号。
    fn kids(&mut self, list: &[Layer], above: Option<Role>, when: &Worn, switch: Option<Id>) -> Vec<Layer> {
        let mut out = vec![];
        let mut base = (above, when.clone(), None);
        for (i, l) in list.iter().enumerate() {
            let role = l.role.or(if l.clip { base.0 } else { above });
            let option = switch.filter(|_| l.is_option());
            let mut need = if l.clip { base.1.clone() } else { when.clone() };
            need.extend(option.map(|f| (f, Some(l.id))));
            if !l.clip {
                base = (role, need.clone(), Some(i));
            }
            // 閉じた目や開いた口は、隠してあっても使う
            let wanted = l.role.is_some_and(Role::hides) || self.hidden.contains(&l.id);
            if !l.visible && !wanted && option.is_none() {
                continue;
            }
            let mut l = l.clone();
            l.visible = true;
            if let Content::Finish(f) = &mut l.content {
                f.scale(self.scale);
                l.mask = None;
                if !self.web {
                    out.push(l);
                }
                continue;
            }
            let held = self.over.len();
            if self.web {
                // 近い物から順に掛かるよう、内側の仕上げを先に置く
                let near: Vec<Layer> = list[i + 1..]
                    .iter()
                    .enumerate()
                    .filter(|(n, o)| {
                        o.visible && o.finish().is_some_and(|f| f.kind.on_web() != OnWeb::Gone) && (!o.clip || list[..i + 1 + n].iter().rposition(|b| !b.clip) == base.2)
                    })
                    .map(|(_, o)| o.clone())
                    .collect();
                self.over.extend(near.into_iter().rev());
            }
            if let Some((kids, one)) = self.open(&l, role) {
                let children = self.kids(&kids, role, &need, one.then_some(l.id));
                if let Content::Folder(f) = &mut l.content {
                    (f.children, f.one) = (children, false);
                }
                out.push(l);
            } else {
                out.extend(self.piece(l, role.unwrap_or(Role::Still), need));
            }
            self.over.truncate(held);
        }
        out
    }
    /// 中身を別々に動かすフォルダなら、その中身。
    fn open(&self, l: &Layer, role: Option<Role>) -> Option<(Vec<Layer>, bool)> {
        let Content::Folder(f) = &l.content else { return None };
        if f.part.is_some() || l.mask.is_some() || l.effects != Effects::default() {
            return None;
        }
        // 切り替える物は、1枚にまとめない
        let mut mixed = l.can_vary() && f.one;
        f.children.iter().for_each(|c| {
            c.visit(&mut |c| {
                mixed |= self.apart.contains(&c.id) || (c.role.is_some() && c.role != role) || (c.is_variant() && c.visible);
                // 外の絵と混ざる塗り方は、1枚にまとめると見た目が変わる
                mixed |= l.blend == BlendMode::PassThrough && !c.is_folder() && c.visible && (c.finish().is_some() || (c.blend != BlendMode::Normal && !c.clip));
            })
        });
        mixed.then(|| (f.children.clone(), f.one))
    }

    fn piece(&mut self, mut l: Layer, role: Role, when: Worn) -> Option<Layer> {
        let mut alone = l.clone();
        (alone.opacity, alone.fill, alone.clip, alone.blend) = (1.0, 1.0, false, BlendMode::Normal);
        let mut d = Document::new("", self.size[0] as u32, self.size[1] as u32, None);
        d.assets.clone_from(&self.doc.assets);
        d.screens[0].layers.push(alone);
        // パーツの形は変えずに、色だけを変える
        d.screens[0].layers.extend(self.over.iter().rev().map(|o| Layer { clip: true, ..o.clone() }));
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
        self.pieces.push(Piece { layer: l.id, asset, px, part: Skin { role, at, w, h, step: 4, ink, phase: 0.0, clip: l.clip, when, eyes: None } });
        l.content = Content::Image { asset, nine: None };
        (l.xf, l.mask, l.effects) = (Xf::default(), None, Effects::default());
        if l.blend == BlendMode::PassThrough {
            l.blend = BlendMode::Normal;
        }
        Some(l)
    }
}

pub(crate) fn bytes(px: &[[f32; 4]]) -> Vec<u8> {
    px.iter()
        .flat_map(|c| {
            if c[3] <= 0.0 {
                return [0; 4];
            }
            let k = 255.0 / c[3];
            [(c[0] * k + 0.5) as u8, (c[1] * k + 0.5) as u8, (c[2] * k + 0.5) as u8, (c[3] * 255.0 + 0.5) as u8]
        })
        .collect()
}

/// パーツの絵を、さらに縮める。まわりに1画素の余白が付く。
pub fn shrink_sprite(px: &[[f32; 4]], w: usize, h: usize, k: f64) -> (Vec<[f32; 4]>, usize, usize) {
    let (out, w, h, _) = shrink(&bytes(px), [0, 0, w as i32, h as i32], k);
    (out, w, h)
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

/// 左右の目の範囲。左右を1枚に描いた絵も多いので、顔の真ん中で分けて数える。
fn eye(pieces: &[&Piece], head: Point, left: bool) -> Option<Rect> {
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
}

/// 動かすための目印を、絵から決める。
fn find(pieces: &[&Piece], size: [f64; 2]) -> Anchors {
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
    Anchors {
        head,
        rx,
        ry,
        neck,
        root,
        tall: (root.y - all.y0).max(1.0),
        shoulders: [arms(true), arms(false)],
        eyes: [eye(pieces, head, true), eye(pieces, head, false)],
        floor: size[1],
        free: low < size[1] * 0.985,
    }
}

/// 格子の点だけを動かし、間は三角形ごとに引き伸ばす。
fn warp(c: &Piece, a: &Anchors, f: &Frame, has: Has, size: (u32, u32)) -> (Vec<u8>, u32, u32, [i32; 2]) {
    let (nx, ny) = c.grid();
    let (xs, ys): (Vec<f64>, Vec<f64>) = ((0..=nx).map(|i| c.src(i, 0).0).collect(), (0..=ny).map(|j| c.src(0, j).1).collect());
    let pts: Vec<Point> = c.part.points(a, f, has).collect();
    stretch(&Cloth { px: &c.px, w: c.w, h: c.h }, &xs, &ys, &pts, size)
}

/// 曲げる絵。
pub(crate) struct Cloth<'a> {
    pub px: &'a [[f32; 4]],
    pub w: usize,
    pub h: usize,
}
/// 縦線`xs`と横線`ys`の交わる点を、`pts`へ動かした絵。`size`の外は描かない。
pub(crate) fn stretch(c: &Cloth, xs: &[f64], ys: &[f64], pts: &[Point], size: (u32, u32)) -> (Vec<u8>, u32, u32, [i32; 2]) {
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    let b = pts.iter().fold(Rect::from_points(pts[0], pts[0]), |b, p| b.union_pt(*p));
    let lim = |v: f64, n: u32| v.clamp(-1.0, n as f64 + 1.0) as i32;
    let (x0, y0) = (lim(b.x0.floor(), size.0), lim(b.y0.floor(), size.1));
    let (w, h) = ((lim(b.x1.ceil(), size.0) - x0).max(1) as usize, (lim(b.y1.ceil(), size.1) - y0).max(1) as usize);
    let mut out = vec![[0f32; 4]; w * h];
    for j in 0..ny {
        for i in 0..nx {
            let (s0, s1) = ((xs[i], ys[j]), (xs[i + 1], ys[j + 1]));
            // 何も描いていない升は飛ばす
            let blank = (s0.1 as usize..=s1.1 as usize).all(|y| c.px[y * c.w + s0.0 as usize..=y * c.w + s1.0 as usize].iter().all(|p| p[3] <= 0.0));
            if blank {
                continue;
            }
            let k = |i: usize, j: usize| (pts[j * (nx + 1) + i] - Vec2::new(x0 as f64 + 0.5, y0 as f64 + 0.5), (xs[i], ys[j]));
            let (p, q, r, s) = (k(i, j), k(i + 1, j), k(i, j + 1), k(i + 1, j + 1));
            tri(&mut out, w, h, [p, q, r], c);
            tri(&mut out, w, h, [q, s, r], c);
        }
    }
    (bytes(&out), w as u32, h as u32, [x0, y0])
}

pub(crate) type Corner = (Point, (f64, f64));
pub(crate) fn tri(out: &mut [[f32; 4]], w: usize, h: usize, t: [Corner; 3], c: &Cloth) {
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
        // 絵の中の場所は、横へ進むと同じ量ずつ変わる
        let at = |x: f64| {
            let p = Point::new(x, fy) - a.0;
            let (u, v) = (p.cross(d.0 - a.0) / area, (b.0 - a.0).cross(p) / area);
            Vec2::new(a.1.0 + u * (b.1.0 - a.1.0) + v * (d.1.0 - a.1.0), a.1.1 + u * (b.1.1 - a.1.1) + v * (d.1.1 - a.1.1))
        };
        let (x0, x1) = ((l - E).ceil().max(0.0) as i64, ((r + E).floor() as i64).min(w as i64 - 1));
        if x1 < x0 {
            continue;
        }
        let (from, step) = (at(x0 as f64), at(x0 as f64 + 1.0) - at(x0 as f64));
        for (n, o) in out[y as usize * w + x0 as usize..=y as usize * w + x1 as usize].iter_mut().enumerate() {
            let s = from + step * n as f64;
            *o = sample(c, s.x, s.y);
        }
    }
}
fn sample(c: &Cloth, x: f64, y: f64) -> [f32; 4] {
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
