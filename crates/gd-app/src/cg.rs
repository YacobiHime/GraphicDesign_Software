//! 動くイベントCGの画面。層の奥行き、動かす所、カメラと演出、書き出しを、絵を見ながら決める。

use std::{
    collections::BTreeSet,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering::Relaxed},
};

use eframe::egui::{
    self, Align2, Color32, ColorImage, ComboBox, CursorIcon, Pos2, Rect, RichText, ScrollArea, Sense, Stroke as Pen, StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use gd_core::{
    kurbo::{self, Point, Vec2},
    *,
};
use gd_export::{MotionFormat, Progress, WebGuess, WebOptions};
use gd_io::Error;
use gd_render::Diorama;

use crate::{
    App, Ask,
    commands::Cmd,
    jobs::{How, Msg, file_name},
    motion::dot,
    state::Tab,
    theme::{bold, checker, font, pal},
    widgets::*,
};

const AMBER: Color32 = Color32::from_rgb(230, 150, 60);
const GREEN: Color32 = Color32::from_rgb(70, 170, 100);
const BLUE: Color32 = Color32::from_rgb(64, 156, 255);
const ORANGE: Color32 = Color32::from_rgb(255, 132, 50);
const LEFT: f32 = 352.0;
/// 見本の絵と、画面に出す絵の、長い方の辺の画素の数
const SIDE: f64 = 1280.0;
const OUTPUT: f32 = 1000.0;
/// 見本を描く間隔。1秒に30コマ
const TICK: f64 = 1.0 / 30.0;

pub const LAYERS: usize = 0;
pub const MOVE: usize = 1;
pub const CAMERA: usize = 2;
pub const OUT: usize = 3;
const STEPS: [&str; 4] = ["素材", "動かす所", "カメラと演出", "書き出し"];
/// 手順ごとの、作業の手順の番号。「色と光」は、ふつうの画面で行う
const WORK: [usize; 4] = [1, 3, 4, 5];

const DEPTHS: [(&str, f64); 4] = [("奥", -1.0), ("中景", -0.45), ("人物", 0.0), ("手前", 0.8)];
const SHAPE_NAMES: [(&str, &str); 3] = [("横", "PC"), ("4:3", "タブレット"), ("縦", "スマートフォン")];

/// 選んでいる物。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pick {
    #[default]
    None,
    Plane(Id),
    Sway(usize),
    Fold(usize),
}
/// なぞって足す物。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trace {
    #[default]
    Off,
    Sway,
    Eye,
    Mouth,
}
/// 絵の上で直している枠。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Frames {
    #[default]
    Off,
    /// カメラの始めと終わり
    Shot,
    /// 画面の形ごとの、見せる範囲
    Shape,
}

pub struct Desk {
    pub uid: u64,
    pub(crate) screen: Id,
    pub step: usize,
    /// 描く仕事に貸している間は`None`
    scene: Option<Box<Diorama>>,
    away: bool,
    broken: bool,
    seen: Option<Document>,
    /// 焼き込んだ時の中身と、最後に渡した設定
    made: Option<Document>,
    given: Option<Cg>,
    tex: Option<TextureHandle>,
    shown: Option<Look>,
    /// 次に描く大きさ
    size: (u32, u32),
    player: Player,
    pub playing: bool,
    age: f64,
    last: f64,
    pointer: Option<[f64; 2]>,
    /// 今の、絵の上の点と画面の点の対応
    map: Option<Map>,
    pub shape: usize,
    pub talk: bool,
    pub pick: Pick,
    pub trace: Trace,
    line: Vec<[f64; 2]>,
    /// 絵を押して、動かす絵を足したり外したりする
    pub adding: bool,
    /// 閉じ具合を見る時の、閉じた量
    shut: Option<f64>,
    pub frames: Frames,
    pub shot: usize,
    fall: Option<usize>,
    /// 中を分けて見せているフォルダ
    open: BTreeSet<Id>,
    /// 書き出す動き
    chosen: BTreeSet<usize>,
    pub dir: Option<PathBuf>,
    pub(crate) progress: Option<Arc<Progress>>,
    pub guess: Option<(WebOptions, WebGuess)>,
    pub web_done: Option<PathBuf>,
    pub draft: Option<PathBuf>,
}

/// 1コマの見え方。長さは、元の絵の画素で数える。
#[derive(Clone, Debug, PartialEq)]
struct Look {
    frame: CgFrame,
    view: View,
    size: (u32, u32),
    /// 視点を動かす余裕を取るか
    free: bool,
}

/// 別の場所で進めた仕事の答え。
pub struct Back {
    uid: u64,
    screen: Id,
    scene: Option<Box<Diorama>>,
    made: Option<Document>,
    given: Option<Cg>,
    frame: Option<(Look, ColorImage)>,
    guess: Option<(WebOptions, WebGuess)>,
}

/// 絵の見た目と、分けるレイヤーに関わる所だけを残した作品。
fn look_only(d: &Document, screen: Id) -> Document {
    let cg = d.cg_of(screen);
    // 焼き込み直しが要るのは、別々にするレイヤーと、ふだん隠す絵が変わった時だけ
    let keep = Cg {
        depths: d.apart(&cg).into_iter().map(|i| (i, 0.0)).collect(),
        folder: cg.folds.iter().filter_map(|f| f.show).collect::<BTreeSet<_>>().iter().map(|i| format!("{i} ")).collect(),
        ..Cg::default()
    };
    let screens = d.screens.iter().filter(|s| s.id == screen).map(|s| Screen { motion: None, cg: Some(keep.clone()), name: String::new(), pos: [0, 0], ..s.clone() }).collect();
    Document { screens, ..d.clone() }
}
fn with_cg(d: &mut Document, screen: Id, f: impl FnOnce(&mut Cg)) {
    if let Some(s) = d.screen_mut(screen) {
        f(s.cg.get_or_insert_default());
    }
}
fn art_of(d: &Document, screen: Id) -> [f64; 2] {
    d.screen(screen).map_or([1.0, 1.0], |s| [s.width.max(1) as f64, s.height.max(1) as f64])
}
/// フォルダの外の、1枚ずつの絵。下から順に並ぶ。
fn leaves(d: &Document, screen: Id) -> Vec<&Layer> {
    fn walk<'a>(l: &'a Layer, out: &mut Vec<&'a Layer>) {
        if l.finish().is_some() {
        } else if l.is_folder() && l.part().is_none() {
            l.children().iter().for_each(|l| walk(l, out));
        } else {
            out.push(l);
        }
    }
    let mut out = vec![];
    d.screen(screen).into_iter().flat_map(|s| &s.layers).for_each(|l| walk(l, &mut out));
    out
}
fn whole(art: [f64; 2]) -> View {
    View { mid: [art[0] / 2.0, art[1] / 2.0], size: art }
}
fn far(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn long(line: &[[f64; 2]]) -> f64 {
    line.windows(2).map(|w| far(w[0], w[1])).sum()
}
/// 線の上の、始めから`u`（0〜1）の所。
fn along(line: &[[f64; 2]], u: f64) -> [f64; 2] {
    let mut left = long(line) * u.clamp(0.0, 1.0);
    for w in line.windows(2) {
        let n = far(w[0], w[1]);
        if left <= n && n > 0.0 {
            return [0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * left / n);
        }
        left -= n;
    }
    line.last().copied().unwrap_or_default()
}

/// 絵の上の点と、画面の点の行き来。
#[derive(Clone, Copy)]
struct Map {
    r: Rect,
    k: f64,
    z: f64,
    b: Vec2,
}
impl Map {
    fn to(&self, p: [f64; 2]) -> Pos2 {
        self.r.min + vec2(((p[0] * self.z + self.b.x) * self.k) as f32, ((p[1] * self.z + self.b.y) * self.k) as f32)
    }
    fn from(&self, p: Pos2) -> [f64; 2] {
        let q = (p - self.r.min) / self.k as f32;
        [(q.x as f64 - self.b.x) / self.z, (q.y as f64 - self.b.y) / self.z]
    }
    fn by(&self, v: egui::Vec2) -> [f64; 2] {
        [v.x as f64 / self.k / self.z, v.y as f64 / self.k / self.z]
    }
}

impl Desk {
    fn new(uid: u64, screen: Id, step: usize, cg: Cg) -> Self {
        let chosen = (!cg.shots.is_empty()).then_some(0).into_iter().collect();
        let mut d = Desk {
            uid,
            screen,
            step,
            scene: None,
            away: false,
            broken: false,
            seen: None,
            made: None,
            given: None,
            tex: None,
            shown: None,
            size: (2, 2),
            player: Player::new(cg),
            playing: true,
            age: 0.0,
            last: -1.0,
            pointer: None,
            map: None,
            shape: 0,
            talk: false,
            pick: Pick::None,
            trace: Trace::Off,
            line: vec![],
            adding: false,
            shut: None,
            frames: Frames::Off,
            shot: 0,
            fall: None,
            open: BTreeSet::new(),
            chosen,
            dir: None,
            progress: None,
            guess: None,
            web_done: None,
            draft: None,
        };
        d.go(step);
        d
    }
    pub fn go(&mut self, step: usize) {
        self.step = step.min(OUT);
        (self.playing, self.talk, self.pick, self.shut) = (true, false, Pick::None, None);
        self.settle();
    }
    /// 絵の上での操作を終える。
    fn settle(&mut self) {
        (self.trace, self.adding, self.frames) = (Trace::Off, false, Frames::Off);
        self.line.clear();
    }
    pub fn choose(&mut self, p: Pick) {
        self.settle();
        (self.pick, self.shut) = (p, None);
    }
    /// 絵の全体を、カメラを動かさずに見せるか。
    fn wide(&self) -> bool {
        self.step == MOVE || self.frames != Frames::Off
    }
    /// 頼んだ仕事がなく、最新の絵が出ているか。
    pub fn settled(&self) -> bool {
        (self.playing || !self.away) && self.made.is_some() && self.shown.is_some()
    }
    /// 描いたコマの番号代わり。検査で、動いているかを見る。
    pub fn clock(&self) -> f64 {
        self.shown.as_ref().map_or(-1.0, |s| s.frame.beat.t)
    }
    /// 書き出しが終わっているか。
    pub fn progress_done(&self) -> bool {
        self.progress.is_none()
    }
    /// 絵の上の点が、画面のどこにあるか。検査で使う。
    pub fn spot(&self, p: [f64; 2]) -> Pos2 {
        self.map.map_or(Pos2::ZERO, |m| m.to(p))
    }
    /// カメラの動きを、始めから見せる。
    fn play(&mut self, i: usize) {
        (self.shot, self.playing, self.frames) = (i, true, Frames::Off);
        self.player.shot(i);
    }
}

impl App {
    pub fn cg_on(&self) -> bool {
        self.desk.as_ref().is_some_and(|s| self.tab().is_some_and(|t| t.uid == s.uid && t.doc.screen(s.screen).is_some()))
    }
    /// 動きを決める画面が出ているか。ふつうの作業台は出ていない。
    pub fn page_on(&self) -> bool {
        self.stage_on() || self.cg_on()
    }

    /// 今の画面を、動くイベントCGとして開く。
    pub fn open_cg(&mut self) {
        let Some(t) = self.tabs.get_mut(self.cur) else { return };
        let (uid, screen) = (t.uid, t.screen);
        t.sel.clear();
        t.region = None;
        let empty = t.doc.screen(screen).is_none_or(|s| s.layers.is_empty());
        let begun = t.doc.screen(screen).is_some_and(|s| s.cg.is_some());
        let open = t.doc.cg_of(screen);
        if !begun || t.doc.planes(screen).iter().any(|i| !open.depths.contains_key(i)) {
            t.edit("動くイベントCGの準備", None, |d| {
                let art = art_of(d, screen);
                with_cg(d, screen, |c| {
                    if c.shots.is_empty() {
                        c.shots = shots(art, c.focus(art));
                    }
                });
                d.guess_depths(screen);
            });
        }
        let cg = t.doc.cg_of(screen);
        let step = if empty || cg.sways.is_empty() && cg.folds.is_empty() { LAYERS } else { CAMERA };
        self.stage = None;
        self.desk = Some(Desk::new(uid, screen, step, cg));
        (self.book, self.drag, self.hover) = (None, None, None);
    }
    pub fn toggle_cg(&mut self) {
        if self.cg_on() {
            self.desk = None;
            return;
        }
        let new = self.tab().is_none();
        if new {
            self.open_doc("イベントCG", Document::new("イベントCG", 2560, 1440, None));
        }
        self.open_cg();
        if new {
            // まだ何も描いていないので、閉じる時に保存を聞かない
            self.tabs[self.cur].history = History::new();
        }
    }
    pub fn open_vista(&mut self) {
        self.open_doc("動くCGの見本", vista());
        self.open_cg();
    }
    pub fn play_cg(&mut self) {
        if let Some(s) = &mut self.desk {
            s.playing = !s.playing;
        }
    }
    /// 作業の手順に合わせる。「色と光」は、ふつうの画面で行う。
    pub(crate) fn cg_step(&mut self, step: usize) {
        let Some(i) = WORK.iter().position(|w| *w == step) else {
            self.desk = None;
            return;
        };
        if !self.cg_on() {
            self.open_cg();
        }
        self.desk.iter_mut().filter(|s| s.step != i).for_each(|s| s.go(i));
    }
    /// 今の画面に合う、作業の手順。
    pub(crate) fn cg_work(&self) -> Option<usize> {
        self.desk.as_ref().filter(|_| self.cg_on()).map(|s| WORK[s.step])
    }

    // ---- 描く仕事

    pub fn cg_back(&mut self, b: Back) {
        let Some(s) = self.desk.as_mut().filter(|s| (s.uid, s.screen) == (b.uid, b.screen)) else { return };
        s.away = false;
        s.broken = b.scene.is_none();
        if s.broken {
            return self.say("動きの見本を作れませんでした。レイヤーを変えると、もう一度試します".into());
        }
        s.scene = b.scene;
        if b.made.is_some() {
            s.made = b.made;
        }
        if b.given.is_some() {
            s.given = b.given;
        }
        if b.guess.is_some() {
            s.guess = b.guess;
        }
        if let Some((l, img)) = b.frame {
            s.shown = Some(l);
            match &mut s.tex {
                Some(t) => t.set(img, TextureOptions::LINEAR),
                None => s.tex = Some(self.jobs.context().load_texture("cg", img, TextureOptions::LINEAR)),
            }
        }
    }

    /// 時計を進め、次に見せるコマを決める。
    fn cg_look(&self, s: &mut Desk, cg: &Cg, dt: f64) -> Look {
        let dt = if s.playing { dt } else { 0.0 };
        let art = art_of(&self.tabs[self.cur].doc, s.screen);
        if s.player.cg != *cg {
            s.player.revise(cg.clone());
        }
        s.age += dt;
        let wide = s.wide();
        s.player.look(s.pointer.filter(|_| cg.follow && !wide && s.step != LAYERS));
        s.player.talk(0, if s.talk { Talk::Auto } else { Talk::Off });
        let mut frame = s.player.step(dt);
        if s.frames != Frames::Off {
            // 枠を直す時は、見えている範囲が分かるよう、絵を止める
            frame = CgFrame { fade: vec![0.0; cg.falls.len()], shut: vec![0.0; cg.folds.len()], ..Default::default() };
        } else if wide {
            (frame.cam, frame.shake, frame.look) = (None, 0.0, [0.0; 2]);
            frame.fade.iter_mut().for_each(|f| *f = 0.0);
            if !s.playing {
                frame.beat.t = 0.0;
            }
        } else if s.step == LAYERS {
            // 奥行きが見えるように、カメラを左右へ動かす
            let x = (s.age * std::f64::consts::TAU / 7.0).sin();
            (frame.cam, frame.shake) = (Some(Cam { at: [art[0] * (0.5 + 0.05 * x), art[1] / 2.0], zoom: 1.12 }), 0.0);
            frame.look = [0.0; 2];
        }
        if let (Pick::Fold(i), Some(v)) = (s.pick, s.shut) {
            frame.shut.get_mut(i).into_iter().for_each(|o| *o = v);
        }
        let view = if wide { whole(art) } else { cg.view(SHAPES[s.shape], art) };
        Look { frame, view, size: s.size, free: !wide && cg.follow }
    }

    /// 要る仕事があれば、1つだけ頼む。
    fn cg_tick(&mut self, s: &mut Desk, ctx: &egui::Context) {
        let doc = &self.tabs[self.cur].doc;
        if s.seen.as_ref() != Some(doc) {
            s.seen = Some(doc.clone());
            (s.broken, s.guess) = (false, None);
            if s.made.as_ref().is_some_and(|m| *m != look_only(doc, s.screen)) {
                s.made = None;
            }
        }
        if s.away || s.broken || doc.screen(s.screen).is_none_or(|s| s.layers.is_empty()) {
            return;
        }
        let dt = if s.last < 0.0 { TICK } else { self.time - s.last };
        if s.playing && dt < TICK * 0.95 && s.made.is_some() {
            return ctx.request_repaint_after(std::time::Duration::from_secs_f64((TICK - dt).max(0.001)));
        }
        let cg = doc.cg_of(s.screen);
        let look = self.cg_look(s, &cg, dt.clamp(0.0, 0.1));
        let bake = s.made.is_none();
        let give = s.given.as_ref() != Some(&cg);
        let opt = self.set.cg_web.clone();
        let weigh = s.step == OUT && self.set.for_web && !bake && s.guess.as_ref().is_none_or(|g| g.0 != opt);
        if !(bake || give || weigh || s.shown.as_ref() != Some(&look)) {
            return;
        }
        s.last = self.time;
        s.away = true;
        let (uid, screen, scene, fonts) = (s.uid, s.screen, s.scene.take(), self.fonts.clone());
        // 重さを抑えるため、変わっていない時は作品を渡さない
        let doc = (bake || give || weigh).then(|| self.tabs[self.cur].doc.clone());
        self.jobs.quick(move || {
            let go = || {
                let mut p = match scene.filter(|_| !bake) {
                    Some(p) => p,
                    None => {
                        let d = doc.as_ref()?;
                        let art = art_of(d, screen);
                        Box::new(Diorama::new(d, screen, (SIDE / art[0].max(art[1])).min(1.0), fonts)?)
                    }
                };
                if let Some(d) = doc.as_ref().filter(|_| give && !bake) {
                    p.revise(d, screen);
                }
                p.cg.follow = look.free;
                let k = p.scale;
                let mut f = look.frame.clone();
                f.cam.iter_mut().for_each(|c| c.at = c.at.map(|v| v * k));
                // 縮めた絵の大きさは、端数を丸めてある
                let art = doc_size(&look, k, p.art);
                let img = p.draw(&f, art, look.size);
                let img = ColorImage::from_rgba_unmultiplied([look.size.0 as usize, look.size.1 as usize], &img);
                let made = doc.as_ref().filter(|_| bake).map(|d| look_only(d, screen));
                let guess = doc.as_ref().filter(|_| weigh).map(|d| (opt.clone(), gd_export::scene_guess(d, screen, &p, &opt)));
                Some(Back { uid, screen, scene: Some(p), made, given: (bake || give).then_some(cg), frame: Some((look, img)), guess })
            };
            let b = catch_unwind(AssertUnwindSafe(go)).ok().flatten();
            Msg::Cg(Box::new(b.unwrap_or(Back { uid, screen, scene: None, made: None, given: None, frame: None, guess: None })))
        });
    }

    // ---- 画面

    pub fn cg_page(&mut self, ui: &mut Ui) {
        let Some(mut s) = self.desk.take() else { return };
        let ctx = ui.ctx().clone();
        let p = pal(ui);
        let (mut run, mut leave) = (None, false);
        egui::Panel::left("cg").exact_size(LEFT).resizable(false).frame(egui::Frame::new().fill(p.panel)).show(ui, |ui| {
            leave = self.cg_side(ui, &mut s);
        });
        egui::Panel::bottom("cg play").exact_size(46.0).frame(egui::Frame::new().fill(p.bar).inner_margin(egui::Margin::symmetric(12, 8))).show(ui, |ui| self.cg_bar(ui, &mut s));
        egui::CentralPanel::no_frame().show(ui, |ui| self.cg_view(ui, &mut s, &mut run));
        self.cg_tick(&mut s, &ctx);
        if !leave {
            self.desk = Some(s);
        }
        if let Some(c) = run {
            self.run(c, &ctx);
        }
    }

    fn cg_bar(&mut self, ui: &mut Ui, s: &mut Desk) {
        let p = pal(ui);
        let cg = self.tabs[self.cur].doc.cg_of(s.screen);
        ui.horizontal(|ui| {
            let (name, text) = if s.playing { ("pause", "止める") } else { ("play", "再生") };
            if icon_text(ui, name, text, true).clicked() {
                s.playing = !s.playing;
            }
            ui.add_space(6.0);
            if s.step == MOVE {
                ui.label(RichText::new("カメラを止めて、絵の全体を見ています").color(p.sub));
            } else if s.frames == Frames::Off {
                if let Some(n) = seg(ui, &SHAPE_NAMES, s.shape, None) {
                    s.shape = n;
                }
            } else if button(ui, "枠を決めて、動きを見る").clicked() {
                s.play(s.shot);
            }
            if cg.folds.iter().any(|f| f.kind == FoldKind::Mouth) && check(ui, "せりふ", s.talk) {
                s.talk = !s.talk;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(x) = s.player.now().and_then(|n| cg.shots.get(n.0)).filter(|_| !s.wide() && s.step != LAYERS) {
                    ui.label(RichText::new(format!("カメラ：{}", x.name)).font(bold(12.5)));
                }
            });
        });
    }

    /// 奥行き`depth`の点の、今の見え方。
    fn cg_map(&self, s: &Desk, r: Rect, depth: f64) -> Map {
        let doc = &self.tabs[self.cur].doc;
        let (cg, art) = (doc.cg_of(s.screen), art_of(doc, s.screen));
        let l = s.shown.clone().filter(|l| l.free == (!s.wide() && cg.follow) && (l.view == whole(art)) == s.wide());
        let l = l.unwrap_or_else(|| Look { frame: CgFrame::default(), view: if s.wide() { whole(art) } else { cg.view(SHAPES[s.shape], art) }, size: s.size, free: false });
        let (z, b) = Lens::new(&Cg { follow: l.free, ..cg }, &l.frame, l.view, art).at(depth);
        Map { r, k: r.width() as f64 / l.view.size[0], z, b }
    }

    fn cg_view(&mut self, ui: &mut Ui, s: &mut Desk, run: &mut Option<Cmd>) {
        let p = pal(ui);
        let all = ui.available_rect_before_wrap();
        self.work = all;
        let res = ui.interact(all, ui.scope_id().with("cg-view"), Sense::click_and_drag());
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "動くCGの見え方"));
        let q = ui.painter_at(all);
        q.rect_filled(all, 0.0, p.canvas);
        let doc = &self.tabs[self.cur].doc;
        let Some(sc) = doc.screen(s.screen) else { return };
        let art = art_of(doc, s.screen);
        let aspect = if s.wide() { art[0] / art[1] } else { SHAPES[s.shape] } as f32;
        let room = (all.size() - vec2(40.0, 40.0)).max(vec2(40.0, 40.0));
        let w = room.x.min(room.y * aspect);
        let r = Rect::from_center_size(all.center(), vec2(w, w / aspect));
        let k = ui.pixels_per_point().min(OUTPUT / r.width().max(r.height()));
        s.size = (((r.width() * k).round() as u32).max(2), ((r.height() * k).round() as u32).max(2));
        if sc.layers.is_empty() {
            q.rect_stroke(r, 0.0, Pen::new(1.0, p.line), StrokeKind::Outside);
            let card = Rect::from_center_size(all.center(), vec2(240.0, 92.0));
            q.rect_filled(card, 8.0, p.panel);
            q.text(card.center_top() + vec2(0.0, 26.0), Align2::CENTER_CENTER, "ここに、動くCGが出ます", font(14.0), p.ink);
            let b = Rect::from_center_size(card.center_bottom() - vec2(0.0, 30.0), vec2(180.0, 28.0));
            if ui.put(b, egui::Button::new("見本の絵で試す").fill(p.soft)).clicked() {
                *run = Some(Cmd::SceneSample);
            }
            return;
        }
        let clear = sc.background.is_none();
        // 前の形で描いた絵は、引き伸ばして見せない
        let same = s.shown.as_ref().is_some_and(|l| (l.size.0 as f32 / l.size.1 as f32 / aspect - 1.0).abs() < 0.03);
        if let Some(t) = s.tex.as_ref().filter(|_| same) {
            if clear {
                checker(&q, r, 9.0);
            }
            q.image(t.id(), r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        }
        q.rect_stroke(r, 0.0, Pen::new(1.0, p.line), StrokeKind::Outside);
        if s.tex.is_none() || s.made.is_none() && !s.broken {
            q.text(all.left_top() + vec2(14.0, 12.0), Align2::LEFT_TOP, "絵を準備しています…", font(12.5), p.sub);
        }
        s.pointer = ui.input(|i| i.pointer.hover_pos()).filter(|p| r.contains(*p)).map(|m| {
            let d = (m - r.center()) / (r.size() / 2.0);
            [d.x as f64, d.y as f64]
        });
        s.map = Some(self.cg_map(s, r, 0.0));
        let q = q.with_clip_rect(r.expand(14.0).intersect(all));
        if s.step == LAYERS {
            return self.plane_marks(&res, &q, s, r);
        }
        if s.frames != Frames::Off {
            return self.cam_frames(ui, &q, s, r);
        }
        if s.step == MOVE {
            self.move_marks(ui, &res, &q, s, r);
        }
    }

    /// 奥行きを決めている層の枠。絵を押しても選べる。
    fn plane_marks(&mut self, res: &egui::Response, q: &egui::Painter, s: &mut Desk, r: Rect) {
        let (cg, o) = {
            let d = &self.tabs[self.cur].doc;
            (d.cg_of(s.screen), d.screen(s.screen).map_or(Vec2::ZERO, |s| s.origin()))
        };
        if let Pick::Plane(id) = s.pick {
            let depth = self.tabs[self.cur].doc.depth_of(&cg, id);
            let m = self.cg_map(s, r, depth);
            if let Some(b) = self.tabs[self.cur].bounds(id).map(|b| b - o) {
                let b = Rect::from_min_max(m.to([b.x0, b.y0]), m.to([b.x1, b.y1])).intersect(r);
                q.rect_stroke(b, 2.0, Pen::new(2.0, BLUE), StrokeKind::Inside);
            }
        }
        if let (true, Some(at)) = (res.clicked(), res.interact_pointer_pos()) {
            let at = self.cg_map(s, r, 0.0).from(at);
            let t = &mut self.tabs[self.cur];
            let rows = plane_rows(&t.doc, s.screen, &s.open);
            let line = touch(t, s.screen, at).map(|i| t.doc.lineage(i)).unwrap_or_default();
            s.pick = line.into_iter().find(|i| rows.iter().any(|r| r.0 == *i)).map_or(Pick::None, Pick::Plane);
        }
    }

    // ---- 動かす所

    fn move_marks(&mut self, ui: &mut Ui, res: &egui::Response, q: &egui::Painter, s: &mut Desk, r: Rect) {
        let cg = self.tabs[self.cur].doc.cg_of(s.screen);
        let m = self.cg_map(s, r, 0.0);
        let id = s.screen;
        // なぞる
        if s.trace != Trace::Off {
            let at = res.interact_pointer_pos().filter(|_| res.dragged() || res.drag_stopped());
            if res.drag_started() {
                s.line = ui.input(|i| i.pointer.press_origin()).map(|p| m.from(p)).into_iter().collect();
            }
            if let Some(a) = at.map(|p| m.from(p)) {
                if s.line.last().is_none_or(|l| far(*l, a) * m.k > 2.0) {
                    s.line.push(a);
                }
            }
            let pts: Vec<Pos2> = s.line.iter().map(|p| m.to(*p)).collect();
            q.line(pts.clone(), Pen::new(5.0, Color32::from_black_alpha(130)));
            q.line(pts, Pen::new(2.5, Color32::WHITE));
            res.clone().on_hover_cursor(CursorIcon::Crosshair);
            let text = match s.trace {
                Trace::Sway => "根元から先へ向かって、なぞります",
                Trace::Eye => "上まつげを、端から端までなぞります",
                _ => "下くちびるを、端から端までなぞります",
            };
            tag(q, pos2(r.center().x, r.top() + 18.0), text, Color32::from_black_alpha(190));
            if res.drag_stopped() {
                let line = std::mem::take(&mut s.line);
                self.traced(s, line, 24.0 / m.k);
            }
            return;
        }
        // 絵を押して、動かす絵を足す・外す
        if s.adding {
            tag(q, pos2(r.center().x, r.top() + 18.0), "動かす絵を押します。もう一度押すと外れます", Color32::from_black_alpha(190));
            if let (true, Some(p)) = (res.clicked(), res.interact_pointer_pos()) {
                let a = m.from(p);
                let t = &mut self.tabs[self.cur];
                if let Some(l) = touch(t, id, a) {
                    let pick = s.pick;
                    t.edit("動かす絵を変える", None, |d| with_cg(d, id, |c| targets(c, pick).into_iter().for_each(|v| toggle(v, l))));
                }
            }
        }
        // 置いてある線
        for (i, w) in cg.sways.iter().enumerate() {
            let on = s.pick == Pick::Sway(i);
            let pts: Vec<Pos2> = w.line.iter().map(|p| m.to(*p)).collect();
            if on {
                let wide = (w.wide * m.k * 2.0) as f32;
                q.line(pts.clone(), Pen::new(wide, BLUE.gamma_multiply(0.14)));
            }
            q.line(pts.clone(), Pen::new(if on { 5.0 } else { 3.5 }, Color32::from_black_alpha(110)));
            q.line(pts.clone(), Pen::new(if on { 2.5 } else { 1.5 }, if on { BLUE } else { Color32::from_white_alpha(190) }));
            let Some(root) = pts.first().filter(|_| !s.adding) else { continue };
            if !on {
                let hit = ui.interact(Rect::from_center_size(*root, vec2(20.0, 20.0)), ui.scope_id().with(("sway", i)), Sense::click());
                hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("揺れ {}", w.name)));
                q.circle(*root, if hit.hovered() { 7.0 } else { 5.0 }, Color32::WHITE, Pen::new(1.5, Color32::from_black_alpha(150)));
                if hit.on_hover_text(&w.name).clicked() {
                    s.choose(Pick::Sway(i));
                }
                continue;
            }
            for (n, at) in pts.iter().enumerate() {
                let name = if n == 0 { "根元".into() } else { format!("線の点{n}") };
                if let Some(d) = knob(ui, q, *at, &name, ("sway", i, n), if n == 0 { ORANGE } else { BLUE }, &m) {
                    self.tabs[self.cur].edit("揺らす線を直す", Some(&format!("sway{i} {n}")), |x| {
                        with_cg(x, id, |c| (0..2).for_each(|a| c.sways[i].line[n][a] += d[a]));
                    });
                }
            }
            tag(q, *root - vec2(0.0, 20.0), "根元", ORANGE);
        }
        for (i, f) in cg.folds.iter().enumerate() {
            let on = s.pick == Pick::Fold(i);
            let curve = |c: &[[f64; 2]; 3]| -> Vec<Pos2> {
                // 3点を通る線
                (0..=16)
                    .map(|n| {
                        let t = n as f64 / 16.0;
                        let (a, b, e) = (2.0 * (t - 0.5) * (t - 1.0), 4.0 * t * (1.0 - t), 2.0 * t * (t - 0.5));
                        m.to([0, 1].map(|k| c[0][k] * a + c[1][k] * b + c[2][k] * e))
                    })
                    .collect()
            };
            for (c, color) in [(&f.edge, BLUE), (&f.line, ORANGE)] {
                q.line(curve(c), Pen::new(if on { 4.0 } else { 3.0 }, Color32::from_black_alpha(110)));
                q.line(curve(c), Pen::new(if on { 2.0 } else { 1.2 }, color));
            }
            if s.adding {
                // 絵を押すのを、つまみが邪魔しないようにする
                continue;
            }
            let name = fold_name(&cg, i);
            if !on {
                let c = m.to(f.edge[1]);
                let hit = ui.interact(Rect::from_center_size(c, vec2(20.0, 20.0)), ui.scope_id().with(("fold", i)), Sense::click());
                hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("線 {name}")));
                q.circle(c, if hit.hovered() { 7.0 } else { 5.0 }, Color32::WHITE, Pen::new(1.5, Color32::from_black_alpha(150)));
                if hit.on_hover_text(name).clicked() {
                    s.choose(Pick::Fold(i));
                }
                continue;
            }
            for (which, color) in [(0, BLUE), (1, ORANGE)] {
                for n in 0..3 {
                    let at = m.to(if which == 0 { f.edge[n] } else { f.line[n] });
                    let name = format!("{}{}", ["動く線の点", "閉じる線の点"][which], n + 1);
                    if let Some(d) = knob(ui, q, at, &name, ("fold", i, which * 3 + n), color, &m) {
                        self.tabs[self.cur].edit("閉じる線を直す", Some(&format!("fold{i} {which} {n}")), |x| {
                            with_cg(x, id, |c| {
                                let c = &mut c.folds[i];
                                let p = if which == 0 { &mut c.edge[n] } else { &mut c.line[n] };
                                (0..2).for_each(|a| p[a] += d[a]);
                            });
                        });
                    }
                }
            }
            // 名札は、隣の目に重ならないように、線の上と下へ分けて置く
            let all: Vec<Pos2> = f.edge.iter().chain(&f.line).map(|p| m.to(*p)).collect();
            let r = Rect::from_points(&all).expand(20.0);
            let (up, down) = (r.center_top(), r.center_bottom());
            let (a, b) = if f.edge[1][1] <= f.line[1][1] { (up, down) } else { (down, up) };
            tag(q, a, "動く線", BLUE);
            tag(q, b, "閉じる線", ORANGE);
        }
    }

    /// なぞり終えた線から、揺れや、閉じる所を作る。
    fn traced(&mut self, s: &mut Desk, line: Vec<[f64; 2]>, least: f64) {
        let id = s.screen;
        if long(&line) < least || line.len() < 2 {
            return self.say("もう少し長くなぞってください".into());
        }
        let t = &mut self.tabs[self.cur];
        let art = art_of(&t.doc, id);
        let cg = t.doc.cg_of(id);
        if s.trace == Trace::Sway {
            let Some(layer) = under(t, id, &line) else { return self.say("絵のある所をなぞってください".into()) };
            let len = long(&line);
            let (unit, n) = (art[0].min(art[1]), ((len / (art[0].min(art[1]) * 0.09)).round() as usize).clamp(2, 6));
            let name = t.doc.layer(layer).map(|l| t.doc.layer_name(l)).unwrap_or_default();
            let twins = cg.sways.iter().filter(|w| w.layers == [layer]).count();
            let w = Sway {
                name: if twins == 0 { name } else { format!("{name} {}", twins + 1) },
                layers: vec![layer],
                line: (0..=n).map(|i| along(&line, i as f64 / n as f64)).collect(),
                wide: (len * 0.35).clamp(unit * 0.02, unit * 0.25),
                power: 1.0,
                // 短い物ほど、速く揺れる。同じ速さの物がそろうと機械に見えるので、少しずつずらす
                secs: (2.0 + 3.5 * len / unit + 0.23 * (cg.sways.len() % 4) as f64).clamp(1.8, 6.0),
            };
            t.edit("揺らす所を足す", None, |d| with_cg(d, id, |c| c.sways.push(w)));
            s.choose(Pick::Sway(cg.sways.len()));
        } else {
            let kind = if s.trace == Trace::Eye { FoldKind::Eye } else { FoldKind::Mouth };
            let Some(f) = fold_from(t, id, kind, &line) else { return self.say("絵のある所をなぞってください".into()) };
            t.edit(if kind == FoldKind::Eye { "目を足す" } else { "口を足す" }, None, |d| with_cg(d, id, |c| c.folds.push(f)));
            s.choose(Pick::Fold(cg.folds.len()));
        }
        s.playing = true;
    }

    // ---- カメラの枠

    fn cam_frames(&mut self, ui: &mut Ui, q: &egui::Painter, s: &mut Desk, r: Rect) {
        let doc = &self.tabs[self.cur].doc;
        let (cg, art, id) = (doc.cg_of(s.screen), art_of(doc, s.screen), s.screen);
        let m = self.cg_map(s, r, 0.0);
        if s.frames == Frames::Shape {
            let i = s.shape;
            let now = cg.wanted(i, art);
            if let Some(v) = frame_box(ui, q, &m, now, SHAPES[i], art, BLUE, &format!("{}の画面で見せる範囲", SHAPE_NAMES[i].0), "shape") {
                self.tabs[self.cur].edit("見せる範囲を直す", Some(&format!("view{i}")), |d| with_cg(d, id, |c| c.views[i] = Some(v)));
            }
            return;
        }
        let Some(x) = cg.shots.get(s.shot).cloned() else { return s.frames = Frames::Off };
        let view = cg.view(SHAPES[0], art);
        let rect = |c: Cam| {
            let (w, h) = (view.size[0] / c.zoom.max(1.0), view.size[1] / c.zoom.max(1.0));
            [(c.at[0] - w / 2.0).clamp(0.0, (art[0] - w).max(0.0)), (c.at[1] - h / 2.0).clamp(0.0, (art[1] - h).max(0.0)), w, h]
        };
        let (a, b) = (rect(x.from), rect(x.to));
        let mid = |v: [f64; 4]| m.to([v[0] + v[2] / 2.0, v[1] + v[3] / 2.0]);
        let way = mid(b) - mid(a);
        if way.length() > 12.0 {
            q.arrow(mid(a), way, Pen::new(2.0, Color32::from_white_alpha(200)));
        }
        // 小さい方を後に置き、隠れないようにする
        let mut list = [(a, BLUE, "始め", true), (b, ORANGE, "終わり", false)];
        if a[2] < b[2] {
            list.reverse();
        }
        for (v, color, name, first) in list {
            if let Some(v) = frame_box(ui, q, &m, v, SHAPES[0], art, color, name, name) {
                let i = s.shot;
                let to = Cam { at: [v[0] + v[2] / 2.0, v[1] + v[3] / 2.0], zoom: (view.size[0] / v[2]).clamp(1.0, Cam::MAX) };
                self.tabs[self.cur].edit("カメラの枠を直す", Some(&format!("cam{i}{first}")), |d| {
                    with_cg(d, id, |c| *(if first { &mut c.shots[i].from } else { &mut c.shots[i].to }) = to);
                });
            }
        }
    }

    // ---- 左の欄

    /// 左の案内。編集に戻るなら`true`。
    fn cg_side(&mut self, ui: &mut Ui, s: &mut Desk) -> bool {
        let p = pal(ui);
        let mut leave = false;
        let led = self.coach_on() && self.job().is_some_and(|j| j.1.kind == gd_core::work::Kind::Scene);
        egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 8, top: 8, bottom: 2 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("動くイベントCG").font(bold(16.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| leave = button(ui, "編集に戻る").clicked());
            });
            // 手順と「次へ」は、案内の方に出る
            if !led {
                ui.add_space(6.0);
                if let Some(i) = seg(ui, &STEPS.map(|n| (n, "")), s.step, Some(ui.available_width() - 6.0)) {
                    s.go(i);
                }
            }
        });
        let ready = self.tabs[self.cur].doc.screen(s.screen).is_some_and(|s| !s.layers.is_empty());
        if !led || s.step == OUT {
            egui::Panel::bottom("cg-next").exact_size(52.0).frame(egui::Frame::new().fill(p.head).inner_margin(egui::Margin::symmetric(14, 11))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if !led && s.step > 0 && button(ui, "前へ").clicked() {
                        s.go(s.step - 1);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if s.step == OUT {
                            self.cg_out_button(ui, s, ready);
                        } else if ui.add_enabled_ui(ready, |ui| primary(ui, &format!("次へ：{}", STEPS[s.step + 1]))).inner.clicked() {
                            s.go(s.step + 1);
                        }
                    });
                });
            });
        }
        ScrollArea::vertical().id_salt(("cg", s.step)).auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 14, top: 6, bottom: 14 }).show(ui, |ui| match s.step {
                LAYERS => self.cg_layers(ui, s),
                MOVE => self.cg_move(ui, s),
                CAMERA => self.cg_camera(ui, s),
                _ => self.cg_out(ui, s),
            });
        });
        leave
    }

    fn cg_layers(&mut self, ui: &mut Ui, s: &mut Desk) {
        let id = s.screen;
        let t = &self.tabs[self.cur];
        let cg = t.doc.cg_of(id);
        let one = t.doc.screen(id).and_then(|s| match &s.layers[..] {
            [l] if matches!(l.content, Content::Image { .. }) => Some(l.id),
            _ => None,
        });
        let psd = one
            .and_then(|i| t.doc.layer(i).cloned())
            .and_then(|l| self.source_of(&l))
            .filter(|p| p.extension().is_some_and(|e| e.to_ascii_lowercase().to_string_lossy().starts_with("ps")));
        let rows = plane_rows(&self.tabs[self.cur].doc, id, &s.open);
        section(ui, "絵を用意する", None, |ui| {
            if let (Some(_), Some(i)) = (&psd, one) {
                note(ui, "PSDが、1枚の絵として置いてあります。奥行きを付けるには、レイヤーを分けます。");
                if primary(ui, "PSDのレイヤーを分ける").clicked() {
                    self.tabs[self.cur].select(vec![i]);
                    self.split_selected();
                }
            } else if one.is_some() {
                note(ui, "1枚の絵です。奥行きは付きませんが、髪の揺れ、まばたき、花びら、カメラの動きは、このまま付けられます。");
            } else if rows.is_empty() {
                note(ui, "奥・人物・手前を、レイヤーに分けて描いたPSDを選びます。別々のPNGにした時は、まとめて選べます。");
            }
            let hit = if rows.is_empty() { primary(ui, "絵を選ぶ…") } else { wide(ui, "別の絵を選ぶ…") };
            if hit.clicked() {
                self.ask = Some(Ask::CgFiles);
            }
        });
        if rows.len() > 1 || rows.iter().any(|r| r.3) {
            section(ui, "層の奥行き", None, |ui| {
                note(ui, "カメラが動くと、手前の物ほど大きく動きます。上にある物ほど、絵の上に重なっています。");
                let mut set = None;
                for &(l, depth_in, _, folder) in rows.iter().rev() {
                    let d = &self.tabs[self.cur].doc;
                    let Some(layer) = d.layer(l) else { continue };
                    let (name, at) = (d.layer_name(layer), d.depth_of(&cg, l));
                    let on = s.pick == Pick::Plane(l);
                    ui.horizontal(|ui| {
                        ui.add_space(depth_in as f32 * 12.0);
                        let w = ui.available_width() - 178.0;
                        let res = ui.add_sized([w.max(40.0), 24.0], egui::Button::selectable(on, &name).truncate());
                        if res.on_hover_text(&name).clicked() {
                            s.pick = if on { Pick::None } else { Pick::Plane(l) };
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let near = DEPTHS.iter().position(|d| (d.1 - at).abs() < 0.16).unwrap_or(9);
                            ui.push_id(l, |ui| {
                                if let Some(n) = seg(ui, &DEPTHS.map(|d| (d.0, "")), near, Some(172.0)) {
                                    set = Some((l, DEPTHS[n].1));
                                }
                            });
                        });
                    });
                    if on {
                        ui.indent(("plane", l), |ui| {
                            if let Some(v) = Bar::new("細かく決める", -100.0..=100.0, "").step(5.0).show(ui, at * 100.0) {
                                set = Some((l, v.clamp(-100.0, 100.0) / 100.0));
                            }
                            if folder && wide(ui, "中のレイヤーも分けて決める").clicked() {
                                s.open.insert(l);
                            }
                        });
                    }
                }
                if let Some((l, v)) = set {
                    self.tabs[self.cur].edit("奥行きを変える", Some(&format!("depth{l}")), |d| {
                        with_cg(d, id, |c| {
                            c.depths.insert(l, v);
                        })
                    });
                }
                ui.add_space(4.0);
                if let Some(v) = Bar::new("奥行きの強さ", 0.0..=200.0, "%").step(5.0).show(ui, cg.deep * 100.0) {
                    self.tabs[self.cur].edit("奥行きの強さ", Some("deep"), |d| with_cg(d, id, |c| c.deep = (v / 100.0).clamp(0.0, 2.0)));
                }
            });
        }
        section(ui, "まだ描いていない時は", None, |ui| {
            note(ui, "大きさは、横2560×縦1440pxがおすすめです。大事な物は、まわりを5%ずつ空けた内側に描きます。カメラが動いた時に、端が見えないようにするためです。");
            note(ui, "人物の後ろになる所の背景も、描いておきます。層がずれた時に、すき間が見えなくなります。");
            if wide(ui, "sai2で描くための下書きを作る…").clicked() {
                self.ask = Some(Ask::CgDraft);
            }
            if let Some(d) = s.draft.clone() {
                note(ui, &format!("作った下書き：{}", file_name(&d)));
                ui.horizontal(|ui| {
                    if button(ui, "sai2で開く").clicked() {
                        self.sai_open(d.clone());
                    }
                    if button(ui, "描き終えたので読み込む").clicked() {
                        self.read_files(vec![d.clone()], How::Scene);
                    }
                });
            }
        });
    }

    fn cg_move(&mut self, ui: &mut Ui, s: &mut Desk) {
        let id = s.screen;
        let cg = self.tabs[self.cur].doc.cg_of(id);
        let mut pick = None;
        section(ui, "揺らす所", None, |ui| {
            let on = s.trace == Trace::Sway;
            note(ui, "髪、布、木の枝などを、根元から先へなぞります。なぞった所のまわりだけが揺れます。");
            if trace_button(ui, "brush", "なぞって揺らす", on) {
                s.choose(Pick::None);
                s.trace = if on { Trace::Off } else { Trace::Sway };
            }
            for (i, w) in cg.sways.iter().enumerate() {
                if ui.add_sized([ui.available_width(), 24.0], egui::Button::selectable(s.pick == Pick::Sway(i), &w.name).truncate()).clicked() {
                    pick = Some(Pick::Sway(i));
                }
                if s.pick == Pick::Sway(i) {
                    self.sway_form(ui, s, i, w);
                }
            }
            if !cg.sways.is_empty()
                && let Some(v) = Bar::new("風の強さ（全部）", 0.0..=300.0, "%").step(5.0).show(ui, cg.wind * 100.0)
            {
                self.tabs[self.cur].edit("風の強さ", Some("wind"), |d| with_cg(d, id, |c| c.wind = (v / 100.0).clamp(0.0, 3.0)));
            }
        });
        section(ui, "目と口", None, |ui| {
            note(ui, "目は上まつげ、口は開いた口の下くちびるをなぞります。斜めを向いた顔や、何人いる絵でも使えます。");
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 8.0) / 2.0;
                for (k, icon, text) in [(Trace::Eye, "eye", "目を足す"), (Trace::Mouth, "plus", "口を足す")] {
                    let on = s.trace == k;
                    ui.allocate_ui(vec2(w, 30.0), |ui| {
                        if trace_button(ui, icon, text, on) {
                            s.choose(Pick::None);
                            s.trace = if on { Trace::Off } else { k };
                        }
                    });
                }
            });
            for (i, f) in cg.folds.iter().enumerate() {
                if ui.add_sized([ui.available_width(), 24.0], egui::Button::selectable(s.pick == Pick::Fold(i), fold_name(&cg, i)).truncate()).clicked() {
                    pick = Some(Pick::Fold(i));
                }
                if s.pick == Pick::Fold(i) {
                    self.fold_form(ui, s, i, f);
                }
            }
        });
        if let Some(k) = pick {
            s.choose(if s.pick == k { Pick::None } else { k });
        }
    }

    fn sway_form(&mut self, ui: &mut Ui, s: &mut Desk, i: usize, w: &Sway) {
        let id = s.screen;
        let edit = |t: &mut Tab, label: &str, f: &dyn Fn(&mut Sway)| t.edit(label, Some(&format!("sway{i}{label}")), |d| with_cg(d, id, |c| f(&mut c.sways[i])));
        ui.indent(("sway form", i), |ui| {
            let t = &mut self.tabs[self.cur];
            ui.horizontal(|ui| {
                ui.label("名前");
                if let Some(n) = text_field(ui, ("sway name", i), &w.name, 200.0, "").filter(|n| !n.trim().is_empty() && *n != w.name) {
                    edit(t, "名前を変える", &|w| w.name = n.trim().into());
                }
            });
            if let Some(v) = Bar::new("揺れの大きさ", 0.0..=300.0, "%").step(5.0).show(ui, w.power * 100.0) {
                edit(t, "揺れの大きさ", &|w| w.power = (v / 100.0).clamp(0.0, 3.0));
            }
            if let Some(v) = Bar::new("1往復の長さ", 1.0..=10.0, "秒").step(0.1).show(ui, w.secs) {
                edit(t, "揺れの速さ", &|w| w.secs = v.clamp(0.5, 20.0));
            }
            let most = art_of(&t.doc, id).map(|v| v / 2.0);
            if let Some(v) = Bar::new("一緒に動く幅", 4.0..=most[0].min(most[1]), "px").show(ui, w.wide) {
                edit(t, "一緒に動く幅", &|w| w.wide = v.max(1.0));
            }
            ui.horizontal(|ui| {
                if button(ui, "根元と先を入れ替える").clicked() {
                    edit(t, "根元と先を入れ替える", &|w| w.line.reverse());
                    t.history.seal();
                }
            });
            self.target_list(ui, s, &w.layers);
            if button(ui, "この揺れを消す").clicked() {
                self.tabs[self.cur].edit("揺れを消す", None, |d| {
                    with_cg(d, id, |c| {
                        c.sways.remove(i);
                    })
                });
                s.choose(Pick::None);
            }
        });
    }

    fn fold_form(&mut self, ui: &mut Ui, s: &mut Desk, i: usize, f: &Fold) {
        let id = s.screen;
        let edit = |t: &mut Tab, label: &str, g: &dyn Fn(&mut Fold)| t.edit(label, Some(&format!("fold{i}{label}")), |d| with_cg(d, id, |c| g(&mut c.folds[i])));
        ui.indent(("fold form", i), |ui| {
            note(ui, "青い線が動く側、橙の線が閉じる場所です。丸をつまんで、絵に合わせます。");
            if let Some(v) = Bar::new("閉じ具合を見る", 0.0..=100.0, "%").show(ui, s.shut.unwrap_or(0.0) * 100.0) {
                s.shut = Some((v / 100.0).clamp(0.0, 1.0)).filter(|v| *v > 0.0);
            }
            let t = &mut self.tabs[self.cur];
            let w = far(f.edge[0], f.edge[2]).max(8.0);
            if f.show.is_none()
                && let Some(v) = Bar::new("線の太さ", 1.0..=(w * 0.5).max(2.0), "px").show(ui, f.thick)
            {
                edit(t, "線の太さ", &|f| f.thick = v.max(0.5));
            }
            ui.horizontal(|ui| {
                ui.label("何人目");
                if let Some(n) = seg(ui, &[("1", ""), ("2", ""), ("3", ""), ("4", "")], (f.who.max(1) - 1) as usize, None) {
                    edit(t, "何人目かを変える", &|f| f.who = n as u32 + 1);
                }
            });
            let names: Vec<(Id, String)> = leaves(&t.doc, id).iter().rev().map(|l| (l.id, t.doc.layer_name(l))).collect();
            let (label, none) =
                if f.kind == FoldKind::Eye { ("閉じた目の絵", "なし（曲げて閉じる）") } else { ("開いた口の絵", "なし（曲げて閉じる）") };
            ui.horizontal(|ui| {
                ui.label(label);
                let now = f.show.and_then(|s| names.iter().find(|n| n.0 == s)).map_or(none, |n| &n.1);
                ComboBox::from_id_salt(("show", i)).selected_text(now).width(170.0).show_ui(ui, |ui| {
                    if ui.selectable_label(f.show.is_none(), none).clicked() {
                        edit(t, "差し替える絵", &|f| f.show = None);
                    }
                    for (l, n) in &names {
                        if ui.selectable_label(f.show == Some(*l), n).clicked() {
                            edit(t, "差し替える絵", &|f| f.show = Some(*l));
                        }
                    }
                });
            });
            self.target_list(ui, s, &f.layers);
            if button(ui, if f.kind == FoldKind::Eye { "この目を消す" } else { "この口を消す" }).clicked() {
                self.tabs[self.cur].edit("目や口を消す", None, |d| {
                    with_cg(d, id, |c| {
                        c.folds.remove(i);
                    })
                });
                s.choose(Pick::None);
            }
        });
    }

    /// 一緒に動かすレイヤー。
    fn target_list(&mut self, ui: &mut Ui, s: &mut Desk, list: &[u64]) {
        let (id, pick) = (s.screen, s.pick);
        let d = &self.tabs[self.cur].doc;
        let names: Vec<(Id, String)> = list.iter().filter_map(|i| Some((*i, d.layer_name(d.layer(*i)?)))).collect();
        ui.label(RichText::new("動かす絵").font(bold(12.5)));
        if names.is_empty() {
            ui.horizontal(|ui| {
                dot(ui, AMBER);
                ui.label("まだありません。下のボタンで選びます");
            });
        }
        let mut gone = None;
        for (l, n) in &names {
            ui.horizontal(|ui| {
                let close = sized_icon(ui, "close", false, Tip::new("動かす絵から外す"), 22.0, 13.0);
                if close.clicked() {
                    gone = Some(*l);
                }
                elided(ui, n);
            });
        }
        if let Some(l) = gone {
            self.tabs[self.cur].edit("動かす絵を変える", None, |d| with_cg(d, id, |c| targets(c, pick).into_iter().for_each(|v| toggle(v, l))));
        }
        if ui.add(egui::Button::selectable(s.adding, "絵を押して、足す・外す")).clicked() {
            s.adding = !s.adding;
        }
    }

    // ---- カメラと演出

    fn cg_camera(&mut self, ui: &mut Ui, s: &mut Desk) {
        let id = s.screen;
        let t = &self.tabs[self.cur];
        let (cg, art) = (t.doc.cg_of(id), art_of(&t.doc, id));
        section(ui, "カメラの動き", None, |ui| {
            for (i, x) in cg.shots.iter().enumerate() {
                let on = s.shot == i;
                ui.horizontal(|ui| {
                    let w = ui.available_width() - 96.0;
                    if ui.add_sized([w, 24.0], egui::Button::selectable(on, &x.name).truncate()).clicked() {
                        s.play(i);
                    }
                    ui.label(RichText::new(format!("{:.1}秒{}", x.secs, if x.looped { "・くり返し" } else { "" })).small().weak());
                });
                if on {
                    self.shot_form(ui, s, i, x);
                }
            }
            if wide(ui, "動きを足す").clicked() {
                let mut x = shots(art, cg.focus(art)).remove(0);
                x.name = (1..).map(|n| format!("動き{n}")).find(|n| cg.shots.iter().all(|s| s.name != *n)).unwrap_or_default();
                self.tabs[self.cur].edit("カメラの動きを足す", None, |d| with_cg(d, id, |c| c.shots.push(x)));
                (s.shot, s.frames, s.shape) = (cg.shots.len(), Frames::Shot, 0);
            }
            if check(ui, "マウスや指の方へ、少しだけ視点を動かす", cg.follow) {
                self.tabs[self.cur].edit("視点の動き", None, |d| with_cg(d, id, |c| c.follow = !c.follow));
            }
        });
        section(ui, "舞う物", None, |ui| {
            ui.horizontal_wrapped(|ui| {
                for k in FallKind::ALL {
                    if button(ui, &format!("＋{}", k.name())).clicked() {
                        self.tabs[self.cur].edit("舞う物を足す", None, |d| with_cg(d, id, |c| c.falls.push(Fall::new(k))));
                        s.fall = Some(cg.falls.len());
                    }
                }
            });
            for (i, f) in cg.falls.iter().enumerate() {
                let on = s.fall == Some(i);
                let twins = cg.falls[..i].iter().filter(|o| o.kind == f.kind).count();
                let name = if twins == 0 { f.kind.name().to_owned() } else { format!("{}{}", f.kind.name(), twins + 1) };
                if ui.add_sized([ui.available_width(), 24.0], egui::Button::selectable(on, name)).clicked() {
                    s.fall = (!on).then_some(i);
                }
                if on {
                    self.fall_form(ui, s, i, f);
                }
            }
        });
        section(ui, "画面の形ごとの範囲", None, |ui| {
            note(ui, "1枚の絵を、どの機器でも使えるように、見せる範囲を決めます。枠の中は、必ず画面に入ります。");
            if let Some(n) = seg(ui, &[("横（PC）", ""), ("タブレット", ""), ("縦（スマホ）", "")], s.shape, Some(ui.available_width())) {
                s.shape = n;
            }
            ui.horizontal(|ui| {
                let on = s.frames == Frames::Shape;
                if ui.add(egui::Button::selectable(on, "見せる範囲を直す")).clicked() {
                    s.frames = if on { Frames::Off } else { Frames::Shape };
                }
                if cg.views[s.shape].is_some() && button(ui, "自動に戻す").clicked() {
                    let i = s.shape;
                    self.tabs[self.cur].edit("見せる範囲を自動に戻す", None, |d| with_cg(d, id, |c| c.views[i] = None));
                }
            });
        });
    }

    fn shot_form(&mut self, ui: &mut Ui, s: &mut Desk, i: usize, x: &Shot) {
        let id = s.screen;
        let edit = |t: &mut Tab, label: &str, g: &dyn Fn(&mut Shot)| t.edit(label, Some(&format!("shot{i}{label}")), |d| with_cg(d, id, |c| g(&mut c.shots[i])));
        ui.indent(("shot form", i), |ui| {
            ui.horizontal(|ui| {
                ui.label("名前");
                if let Some(n) = text_field(ui, ("shot name", i), &x.name, 200.0, "").map(|n| n.trim().to_owned()).filter(|n| !n.is_empty() && *n != x.name) {
                    if self.tabs[self.cur].doc.cg_of(id).shots.iter().any(|s| s.name == n) {
                        self.say("同じ名前の動きがあります".into());
                    } else {
                        edit(&mut self.tabs[self.cur], "名前を変える", &|x| x.name.clone_from(&n));
                    }
                }
            });
            let t = &mut self.tabs[self.cur];
            if let Some(n) = seg(ui, &[("1回だけ", ""), ("行って戻る", "ずっとくり返す")], x.looped as usize, None) {
                edit(t, "くり返し方", &|x| x.looped = n == 1);
                t.history.seal();
            }
            if let Some(v) = Bar::new("長さ", Shot::MIN..=30.0, "秒").step(0.1).show(ui, x.secs) {
                edit(t, "動きの長さ", &|x| x.secs = v.clamp(Shot::MIN, Shot::MAX));
            }
            if let Some(v) = Bar::new("手ぶれ", 0.0..=100.0, "%").step(5.0).show(ui, x.shake * 50.0) {
                edit(t, "手ぶれ", &|x| x.shake = (v / 50.0).clamp(0.0, 2.0));
            }
            ui.horizontal(|ui| {
                let on = s.frames == Frames::Shot;
                if ui.add(egui::Button::selectable(on, "始めと終わりの枠を直す")).clicked() {
                    if on { s.play(i) } else { (s.frames, s.shape) = (Frames::Shot, 0) }
                }
                if button(ui, "消す").clicked() {
                    t.edit("カメラの動きを消す", None, |d| {
                        with_cg(d, id, |c| {
                            c.shots.remove(i);
                        })
                    });
                    (s.shot, s.frames) = (0, Frames::Off);
                    s.chosen.clear();
                    s.chosen.insert(0);
                }
            });
        });
    }

    fn fall_form(&mut self, ui: &mut Ui, s: &mut Desk, i: usize, f: &Fall) {
        let id = s.screen;
        let edit = |t: &mut Tab, label: &str, g: &dyn Fn(&mut Fall)| t.edit(label, Some(&format!("fall{i}{label}")), |d| with_cg(d, id, |c| g(&mut c.falls[i])));
        ui.indent(("fall form", i), |ui| {
            let t = &mut self.tabs[self.cur];
            if let Some(v) = Bar::new("数", 1.0..=Fall::MAX as f64, "").show(ui, f.count as f64) {
                edit(t, "舞う物の数", &|f| f.count = (v.round() as u32).clamp(1, Fall::MAX));
            }
            if let Some(v) = Bar::new("大きさ", 20.0..=400.0, "%").step(5.0).show(ui, f.size * 100.0) {
                edit(t, "舞う物の大きさ", &|f| f.size = (v / 100.0).clamp(0.1, 8.0));
            }
            if let Some(v) = Bar::new("速さ", 20.0..=400.0, "%").step(5.0).show(ui, f.speed * 100.0) {
                edit(t, "舞う物の速さ", &|f| f.speed = (v / 100.0).clamp(0.05, 8.0));
            }
            if f.kind != FallKind::Twinkle
                && let Some(v) = Bar::new("横へ流れる量", -100.0..=100.0, "%").step(5.0).show(ui, f.drift * 100.0)
            {
                edit(t, "横へ流れる量", &|f| f.drift = (v / 100.0).clamp(-2.0, 2.0));
            }
            ui.horizontal(|ui| {
                let list = [(Spread::Back, "人物の後ろ"), (Spread::Front, "手前"), (Spread::Both, "両方")];
                let now = list.iter().position(|l| l.0 == f.place).unwrap_or(0);
                if let Some(n) = seg(ui, &list.map(|l| (l.1, "")), now, None) {
                    edit(t, "舞う場所", &|f| f.place = list[n].0);
                }
            });
            ui.horizontal(|ui| {
                ui.label("色");
                let mut c = f.color;
                if ui.color_edit_button_srgb(&mut c).changed() {
                    edit(t, "舞う物の色", &|f| f.color = c);
                }
                if button(ui, "消す").clicked() {
                    t.edit("舞う物を消す", None, |d| {
                        with_cg(d, id, |c| {
                            c.falls.remove(i);
                        })
                    });
                    s.fall = None;
                }
            });
        });
    }

    // ---- 書き出し

    fn cg_name(&self, s: &Desk) -> String {
        let t = &self.tabs[self.cur];
        let n = t.doc.cg_of(s.screen).folder;
        gd_export::safe_name(if n.is_empty() { &t.name } else { &n }, "scene")
    }
    /// 動画を入れる場所。
    fn cg_clip_dir(&self, s: &Desk) -> PathBuf {
        s.dir.clone().unwrap_or_else(|| self.motion_home().join(gd_export::safe_name(&format!("{}_動き", self.tabs[self.cur].name), "動き")))
    }
    pub fn cg_web_dir(&self, s: &Desk) -> PathBuf {
        s.dir.clone().unwrap_or_else(|| self.motion_home()).join(self.cg_name(s))
    }

    fn cg_out(&mut self, ui: &mut Ui, s: &mut Desk) {
        let id = s.screen;
        if let Some(p) = s.progress.clone() {
            let (done, all) = (p.done.load(Relaxed), p.all.load(Relaxed).max(1));
            section(ui, "書き出しています", None, |ui| {
                ui.add(egui::ProgressBar::new(done as f32 / all as f32).show_percentage());
                if wide(ui, "やめる").clicked() {
                    p.stop.store(true, Relaxed);
                }
            });
            return ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        let kinds = [("Webのゲーム", "カメラの動きを呼び分けられる部品"), ("画像・動画", "動くPNG、GIF、1コマずつのPNG")];
        ui.add_space(4.0);
        if let Some(n) = seg(ui, &kinds, !self.set.for_web as usize, Some(ui.available_width())) {
            self.set.for_web = n == 0;
        }
        let cg = self.tabs[self.cur].doc.cg_of(id);
        let art = art_of(&self.tabs[self.cur].doc, id);
        if self.set.for_web {
            return self.cg_web(ui, s, &cg, art);
        }
        section(ui, "書き出すカメラの動き", None, |ui| {
            for (i, x) in cg.shots.iter().enumerate() {
                ui.horizontal(|ui| {
                    let on = s.chosen.contains(&i);
                    if check(ui, &x.name, on) {
                        if on {
                            s.chosen.remove(&i)
                        } else {
                            s.chosen.insert(i)
                        };
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if quiet(ui, "見る").clicked() {
                            s.play(i);
                        }
                        ui.label(RichText::new(format!("{:.1}秒{}", x.whole(), if x.looped { "・くり返し" } else { "" })).small().weak());
                    });
                });
            }
        });
        let x = &mut self.set.clip;
        section(ui, "形式", None, |ui| {
            let kinds = [
                (MotionFormat::Apng, "動くPNG（APNG）", "きれいに残りますが、ファイルは大きくなります。短い動きに向きます。"),
                (MotionFormat::Gif, "GIF", "どこでも動きますが、色が減ります。"),
                (MotionFormat::Frames, "1コマずつのPNG", "動画の編集ソフトへ読み込んで、MP4などにする時に。"),
            ];
            for (k, name, text) in kinds {
                if ui.radio(x.format == k, name).clicked() {
                    x.format = k;
                }
                if x.format == k {
                    ui.indent(name, |ui| note(ui, text));
                }
            }
        });
        section(ui, "大きさとなめらかさ", None, |ui| {
            if let Some(n) = seg(ui, &[("横", ""), ("4:3", ""), ("縦", "")], x.shape, Some(ui.available_width())) {
                (x.shape, s.shape) = (n, n);
            }
            let sizes = [360, 540, 720, 1080];
            ui.horizontal(|ui| {
                ui.label("高さ");
                if let Some(n) = seg(ui, &[("360", ""), ("540", ""), ("720", ""), ("1080", "")], sizes.iter().position(|v| *v == x.height).unwrap_or(9), None) {
                    x.height = sizes[n];
                }
            });
            let rates = [12, 20, 24, 30];
            ui.horizontal(|ui| {
                ui.label("1秒のコマ数");
                if let Some(n) = seg(ui, &[("12", ""), ("20", ""), ("24", ""), ("30", "")], rates.iter().position(|v| *v == x.fps).unwrap_or(9), None) {
                    x.fps = rates[n];
                }
            });
            let (w, h) = x.size();
            let n: usize = s.chosen.iter().filter_map(|i| cg.shots.get(*i)).map(|s| x.frames(s)).sum();
            note(ui, &format!("1コマ {w}×{h}px　全部で{n}コマ"));
            if n as u64 * w as u64 * h as u64 > 120_000_000 && x.format != MotionFormat::Frames {
                ui.horizontal_top(|ui| {
                    dot(ui, AMBER);
                    ui.add(egui::Label::new(RichText::new("ファイルがとても大きくなります。高さかコマ数を減らすか、1コマずつのPNGから動画にしてください").small()).wrap());
                });
            }
        });
        let dir = self.cg_clip_dir(s);
        section(ui, "保存先", None, |ui| {
            ui.horizontal(|ui| {
                if button(ui, "変更…").clicked() {
                    self.ask = Some(Ask::MotionDir);
                }
                elided(ui, dir.display().to_string());
            });
        });
    }

    fn cg_web(&mut self, ui: &mut Ui, s: &mut Desk, cg: &Cg, art: [f64; 2]) {
        let id = s.screen;
        note(ui, "ゲームのページに置く部品を、1つのフォルダにまとめて書き出します。素のJavaScriptからも、Vueからも使えます。");
        if let Some(done) = s.web_done.clone() {
            self.cg_made(ui, s, cg, &done);
        }
        section(ui, "フォルダの名前", None, |ui| {
            let now = self.cg_name(s);
            if let Some(n) = text_field(ui, "cg folder", &now, 300.0, "ending").filter(|n| n.trim() != now) {
                let n = if n.trim().is_empty() { String::new() } else { gd_export::safe_name(n.trim(), "") };
                self.tabs[self.cur].edit("フォルダの名前", None, |d| with_cg(d, id, |c| c.folder = n));
            }
            if !now.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) {
                note(ui, "endingのような、半角の英数字をおすすめします。どのサーバーに置いても、そのまま使えます。");
            }
            let home = s.dir.clone().unwrap_or_else(|| self.motion_home());
            ui.horizontal(|ui| {
                if button(ui, "場所を変更…").clicked() {
                    self.ask = Some(Ask::MotionDir);
                }
                elided(ui, home.display().to_string());
            });
        });
        section(ui, "大きさ", None, |ui| {
            let x = &mut self.set.cg_web;
            if let Some(v) = Bar::new("大きさ", 10.0..=100.0, "%").step(5.0).show(ui, x.percent as f64) {
                x.percent = v.clamp(5.0, 100.0) as u32;
            }
            let k = x.percent as f64 / 100.0;
            note(ui, &format!("{:.0}×{:.0}px　PCの画面いっぱいに出すなら、横1920pxくらいが目安です。", art[0] * k, art[1] * k));
        });
        section(ui, "重さの目安", None, |ui| {
            let Some((_, g)) = &s.guess else { return note(ui, "調べています…") };
            let mb = |v: u64| (v as f64 / 1048576.0).max(0.1);
            ui.label(format!("読み込む量　約{:.1}MB", mb(g.bytes)));
            let [pc, phone] = g.memory.map(|v| format!("約{:.0}MB", mb(v)));
            ui.label(if pc == phone { format!("使うメモリー　{pc}") } else { format!("使うメモリー　PC {pc}、スマートフォン {phone}") });
            for t in &g.notes {
                ui.horizontal_top(|ui| {
                    dot(ui, AMBER);
                    ui.add(egui::Label::new(RichText::new(t).small()).wrap());
                });
            }
            if g.notes.is_empty() {
                ui.horizontal(|ui| {
                    dot(ui, GREEN);
                    ui.label("気になる所はありません");
                });
            }
        });
    }

    fn cg_made(&mut self, ui: &mut Ui, s: &Desk, cg: &Cg, done: &Path) {
        section(ui, "書き出した物", None, |ui| {
            elided(ui, done.display().to_string());
            if wide(ui, "ブラウザーで試す").clicked() {
                self.try_web(done);
            }
            note(ui, "このPCの中だけで開きます。カメラの動きを押したり、窓を細くしたりして、確かめられます。");
            if button(ui, "フォルダを開く").clicked() {
                crate::panels::open_folder(done);
            }
            let f = file_name(done);
            let shot = cg.shots.get(s.shot).map_or("", |x| &x.name).replace('\\', "\\\\").replace('"', "\\\"");
            note(ui, "ゲームの側に書く文です。詳しい使い方は、README.mdにあります。");
            ui.horizontal(|ui| {
                if button(ui, "JavaScriptをコピー").clicked() {
                    ui.ctx().copy_text(format!(
                        "import {{ load }} from \"./{f}/figure.js\";\n\nconst cg = await load(\"./{f}/\", document.querySelector(\"#cg\"));\ncg.shot(\"{shot}\");\n"
                    ));
                    self.say("JavaScriptをコピーしました".into());
                }
                if button(ui, "Vueをコピー").clicked() {
                    ui.ctx().copy_text(format!("<LiveScene src=\"/{f}/\" shot=\"{}\" />\n", shot.replace("\\\"", "&quot;")));
                    self.say("Vueの書き方をコピーしました".into());
                }
            });
        });
    }

    /// 下の帯に出す、書き出しのボタン。
    fn cg_out_button(&mut self, ui: &mut Ui, s: &mut Desk, ready: bool) {
        let free = ready && s.progress.is_none();
        let p = Arc::new(Progress::default());
        let (doc, id, fonts) = (&self.tabs[self.cur].doc, s.screen, self.fonts.clone());
        if self.set.for_web {
            let (dir, name) = (self.cg_web_dir(s), self.cg_name(s));
            let text = if dir.join("figure.json").exists() { "上書きして書き出す" } else { "Webのゲーム用に書き出す" };
            if ui.add_enabled_ui(free, |ui| primary(ui, text)).inner.clicked() {
                let (doc, opt) = (doc.clone(), self.set.cg_web.clone());
                s.progress = Some(p.clone());
                self.jobs.spawn(move || {
                    let go = || gd_export::write_scene(&doc, id, &name, &dir, &opt, &fonts, &p);
                    let result = catch_unwind(AssertUnwindSafe(go)).unwrap_or_else(|_| Err(Error("書き出しが途中で止まりました".into())));
                    Msg::Figured { dir, result }
                });
            }
            return;
        }
        let shots = doc.cg_of(id).shots;
        let list: Vec<usize> = s.chosen.iter().copied().filter(|i| *i < shots.len()).collect();
        let (dir, base) = (self.cg_clip_dir(s), self.tabs[self.cur].name.clone());
        let chosen: Vec<Shot> = list.iter().map(|i| shots[*i].clone()).collect();
        let over = gd_export::scene_files(&base, &chosen, self.set.clip.format).iter().any(|f| dir.join(f).exists());
        let text = format!("{}{}つの動きを書き出す", if over { "上書きして" } else { "" }, list.len());
        if ui.add_enabled_ui(free && !list.is_empty(), |ui| primary(ui, &text)).inner.clicked() {
            let (doc, opt) = (doc.clone(), self.set.clip.clone());
            s.progress = Some(p.clone());
            s.playing = false;
            self.jobs.spawn(move || {
                let go = || gd_export::scene_clips(&doc, id, &base, &list, &dir, &opt, &fonts, &p);
                let result = catch_unwind(AssertUnwindSafe(go)).unwrap_or_else(|_| Err(Error("書き出しが途中で止まりました".into())));
                Msg::Moved { dir, result }
            });
        }
    }

    /// sai2で描き始めるための下書きを作る。
    pub fn save_cg_draft(&mut self, path: PathBuf) {
        let path = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("psd")) { path } else { PathBuf::from(format!("{}.psd", path.display())) };
        let fonts = self.fonts.clone();
        self.say("下書きを作っています…".into());
        self.jobs.spawn(move || {
            let result = gd_export::psd(&cg_draft(2560, 1440), 0, &fonts).and_then(|b| gd_io::write_whole(&path, &b));
            Msg::Drafted { path, result }
        });
    }
}

/// 奥行きを決める行。番号、字下げ、決めてあるか、中を分けられるか。下から順に並ぶ。
fn plane_rows(d: &Document, screen: Id, open: &BTreeSet<Id>) -> Vec<(Id, usize, bool, bool)> {
    let cg = d.cg_of(screen);
    fn walk(d: &Document, cg: &Cg, open: &BTreeSet<Id>, id: Id, n: usize, out: &mut Vec<(Id, usize, bool, bool)>) {
        let Some(l) = d.layer(id) else { return };
        let folder = l.is_folder() && l.part().is_none() && !l.children().is_empty();
        let mut inner = false;
        l.children().iter().for_each(|c| c.visit(&mut |c| inner |= cg.depths.contains_key(&c.id)));
        if folder && (open.contains(&id) || inner) {
            l.children().iter().filter(|c| c.finish().is_none() && !c.clip).for_each(|c| walk(d, cg, open, c.id, n + 1, out));
            out.push((id, n, true, false));
        } else {
            out.push((id, n, cg.depths.contains_key(&id), folder));
        }
    }
    let mut out = vec![];
    d.planes(screen).into_iter().for_each(|i| walk(d, &cg, open, i, 0, &mut out));
    out
}

fn targets(c: &mut Cg, p: Pick) -> Option<&mut Vec<u64>> {
    match p {
        Pick::Sway(i) => c.sways.get_mut(i).map(|s| &mut s.layers),
        Pick::Fold(i) => c.folds.get_mut(i).map(|f| &mut f.layers),
        _ => None,
    }
}
fn toggle(v: &mut Vec<u64>, l: u64) {
    match v.iter().position(|x| *x == l) {
        Some(i) => drop(v.remove(i)),
        None => v.push(l),
    }
}
/// 「2人目の目 1」のような名前。
fn fold_name(cg: &Cg, i: usize) -> String {
    let f = &cg.folds[i];
    let many = cg.folds.iter().any(|o| o.who != f.who);
    let n = cg.folds[..i].iter().filter(|o| (o.kind, o.who) == (f.kind, f.who)).count() + 1;
    let who = if many { format!("{}人目の", f.who) } else { String::new() };
    format!("{who}{}{n}", if f.kind == FoldKind::Eye { "目" } else { "口" })
}

/// その点に描いてある、一番上の絵。光や影として重ねる物と、とても薄い物は飛ばす。
fn touch(t: &mut Tab, screen: Id, p: [f64; 2]) -> Option<Id> {
    t.refresh();
    let (doc, r) = (&t.doc, &mut t.renderer);
    let solid = |l: &Layer| l.visible && l.opacity > 0.4 && matches!(l.blend, BlendMode::Normal | BlendMode::PassThrough);
    for l in leaves(doc, screen).into_iter().rev().filter(|l| solid(l)) {
        // 外側のフォルダがずれている分を戻す
        let outer: Vec<&Layer> = doc.ancestors(l.id).into_iter().filter_map(|i| doc.layer(i)).collect();
        let p = outer.iter().fold(Point::new(p[0], p[1]), |p, l| {
            let [x, y] = gd_render::shift(l).map(f64::from);
            p - Vec2::new(x, y)
        });
        let base = doc.lineage(l.id).get(1).copied().filter(|_| l.clip).and_then(|i| doc.layer(i)).filter(|b| !b.is_folder());
        if outer.iter().all(|l| solid(l)) && r.hit(doc, l, p) && base.is_none_or(|b| r.hit(doc, b, p)) {
            return Some(l.id);
        }
    }
    None
}

/// 線の下に一番多く見えている絵。
fn under(t: &mut Tab, screen: Id, line: &[[f64; 2]]) -> Option<Id> {
    // 根元は、ほかの絵の下に隠れていることが多い
    let hits: Vec<Id> = (2..=12)
        .filter_map(|i| {
            let p = along(line, i as f64 / 12.0);
            touch(t, screen, p)
        })
        .collect();
    hits.iter().copied().max_by_key(|h| (hits.iter().filter(|x| *x == h).count(), *h))
}

/// なぞった線から、目や口の線と、動かす絵を決める。
fn fold_from(t: &mut Tab, screen: Id, kind: FoldKind, line: &[[f64; 2]]) -> Option<Fold> {
    let edge = [line[0], along(line, 0.5), *line.last()?];
    let v = Vec2::new(edge[2][0] - edge[0][0], edge[2][1] - edge[0][1]);
    let w = v.hypot();
    if w < 1.0 {
        return None;
    }
    let mid = [0, 1].map(|i| (edge[0][i] + edge[2][i]) / 2.0);
    let up = Vec2::new(-v.y, v.x) / w;
    let bulge = (edge[1][0] - mid[0]) * up.x + (edge[1][1] - mid[1]) * up.y;
    // 閉じる向きは、ふくらみの反対側。まっすぐなら、目は下、口は上へ閉じる
    let eye = kind == FoldKind::Eye;
    let way = if bulge.abs() > w * 0.04 { up * -bulge.signum() } else { up * if (up.y > 0.0) == eye { 1.0 } else { -1.0 } };
    let shift = |p: [f64; 2], k: f64| [p[0] + way.x * k, p[1] + way.y * k];
    let o = t.doc.screen(screen)?.origin();
    let cg = t.doc.cg_of(screen);
    let middle = if eye { shift(mid, w * 0.15) } else { shift(edge[1], bulge.abs() * 0.5) };
    let top = touch(t, screen, middle).or_else(|| touch(t, screen, edge[1]))?;
    // 目や口の大きさで、そこに描いてある絵だけを選ぶ。顔や髪は動かさない
    let area = [edge[0], edge[1], edge[2], shift(mid, if eye { w * 0.55 } else { w * 0.15 })];
    let b = area.iter().fold(kurbo::Rect::new(f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, p| kurbo::Rect::new(b.x0.min(p[0]), b.y0.min(p[1]), b.x1.max(p[0]), b.y1.max(p[1])));
    let b = b.inflate(w * 0.08, w * 0.08);
    let depth = t.doc.depth_of(&cg, top);
    let near: Vec<(Id, String)> = leaves(&t.doc, screen).iter().filter(|l| l.visible && t.doc.depth_of(&cg, l.id) == depth).map(|l| (l.id, t.doc.layer_name(l))).collect();
    let mut list = vec![];
    let mut low = 0f64;
    for (id, name) in near {
        let Some(c) = t.bounds(id).map(|b| b - o) else { continue };
        let on = c.intersect(b);
        let fits = c.height() < w * 2.2 && c.width() < w * 4.5 && on.width() > 0.0 && on.height() > 0.0 && on.area() > c.area() * 0.2;
        if fits && !["髪", "眉", "めがね", "眼鏡", "メガネ", "頬"].iter().any(|n| name.contains(n)) {
            list.push(id);
            // 目の下の端までの長さ
            let ends = [(c.x0, c.y0), (c.x1, c.y0), (c.x0, c.y1), (c.x1, c.y1)];
            if c.width() < w * 1.6 {
                low = ends.iter().map(|e| (e.0.clamp(b.x0, b.x1) - mid[0]) * way.x + (e.1 - mid[1]) * way.y).fold(low, f64::max);
            }
        }
    }
    if list.is_empty() {
        list.push(top);
    }
    let depth = if !eye {
        w * 0.03
    } else if low > 0.0 {
        (low * 0.72).clamp(w * 0.15, w * 0.9)
    } else {
        w * 0.3
    };
    let ends = if eye { depth * 0.42 } else { 0.0 };
    // まだ片方の目しかない人がいれば、その人の目にする。口は、一番近い目の人の物にする
    let close = |f: &&Fold| far(f.edge[1], edge[1]);
    let eyes = |who: u32| cg.folds.iter().filter(|f| f.kind == FoldKind::Eye && f.who == who).count();
    let most = cg.folds.iter().map(|f| f.who).max().unwrap_or(0);
    let who = if eye {
        cg.folds.iter().filter(|f| f.kind == FoldKind::Eye && eyes(f.who) == 1 && close(f) < w * 8.0).min_by(|a, b| close(a).total_cmp(&close(b))).map_or(most + 1, |f| f.who)
    } else {
        cg.folds.iter().filter(|f| f.kind == FoldKind::Eye).min_by(|a, b| close(a).total_cmp(&close(b))).map_or(most.max(1), |f| f.who)
    };
    Some(Fold { kind, who, layers: list, line: [shift(edge[0], ends), shift(mid, depth), shift(edge[2], ends)], edge, thick: w * if eye { 0.12 } else { 0.05 }, show: None })
}

/// 絵の上の説明。
fn tag(q: &egui::Painter, c: Pos2, text: &str, fill: Color32) {
    let g = q.layout_no_wrap(text.into(), bold(12.0), Color32::WHITE);
    let b = Rect::from_center_size(c, g.size());
    q.rect_filled(b.expand2(vec2(6.0, 3.0)), 4.0, fill);
    q.galley(b.min, g, Color32::WHITE);
}
/// 線の点をつまむ丸。動かしたら、絵の上での量を返す。
fn knob(ui: &mut Ui, q: &egui::Painter, at: Pos2, name: &str, key: impl std::hash::Hash + std::fmt::Debug, color: Color32, m: &Map) -> Option<[f64; 2]> {
    let hit = ui.interact(Rect::from_center_size(at, vec2(22.0, 22.0)), ui.scope_id().with(key), Sense::drag());
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    q.circle(at, if hit.hovered() || hit.dragged() { 8.0 } else { 6.0 }, color, Pen::new(2.0, Color32::WHITE));
    let d = hit.drag_delta();
    let moved = hit.dragged() && d != egui::Vec2::ZERO;
    hit.on_hover_cursor(CursorIcon::Grab);
    moved.then(|| m.by(d))
}
/// 動かせて、角で大きさを変えられる枠。形は変わらず、絵の外には出ない。
#[allow(clippy::too_many_arguments)]
fn frame_box(ui: &mut Ui, q: &egui::Painter, m: &Map, v: [f64; 4], aspect: f64, art: [f64; 2], color: Color32, name: &str, key: &str) -> Option<[f64; 4]> {
    let [x, y, w, h] = v;
    let r = Rect::from_min_max(m.to([x, y]), m.to([x + w, y + h]));
    let body = ui.interact(r, ui.scope_id().with(("frame", key)), Sense::drag());
    body.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("枠 {name}")));
    q.rect_stroke(r, 0.0, Pen::new(5.0, Color32::from_black_alpha(90)), StrokeKind::Middle);
    q.rect_stroke(r, 0.0, Pen::new(if body.hovered() { 3.5 } else { 2.5 }, color), StrokeKind::Middle);
    tag(q, r.left_top() + vec2(name.chars().count() as f32 * 6.5 + 12.0, 16.0), name, color);
    let mut out = None;
    if body.dragged() {
        let d = m.by(body.drag_delta());
        out = Some([x + d[0], y + d[1], w, h]);
    }
    body.on_hover_cursor(CursorIcon::Grab);
    let most = art[0].min(art[1] * aspect);
    for (n, (sx, sy)) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].into_iter().enumerate() {
        let at = m.to([x + w * sx, y + h * sy]);
        if let Some(d) = knob(ui, q, at, &format!("{name}の角{}", n + 1), ("corner", key, n), color, m) {
            let grow = d[0] * (sx * 2.0 - 1.0) + d[1] * (sy * 2.0 - 1.0) * aspect;
            let w2 = (w + grow / 2.0).clamp(most / Cam::MAX, most);
            let h2 = w2 / aspect;
            out = Some([x + (w - w2) * (1.0 - sx), y + (h - h2) * (1.0 - sy), w2, h2]);
        }
    }
    out.filter(|o| *o != v).map(|[x, y, w, h]| [x.clamp(0.0, (art[0] - w).max(0.0)), y.clamp(0.0, (art[1] - h).max(0.0)), w, h])
}
fn trace_button(ui: &mut Ui, icon: &str, text: &str, on: bool) -> bool {
    let (w, text) = (ui.available_width(), if on { "やめる" } else { text });
    icon_wide(ui, if on { "close" } else { icon }, text, w).clicked()
}
/// 縮めた絵での、見せる範囲。絵の外が出ないように収める。
fn doc_size(l: &Look, k: f64, art: [f64; 2]) -> View {
    let size = [0, 1].map(|i| (l.view.size[i] * k).min(art[i]));
    View { mid: [0, 1].map(|i| (l.view.mid[i] * k).clamp(size[i] / 2.0, (art[i] - size[i] / 2.0).max(size[i] / 2.0))), size }
}
