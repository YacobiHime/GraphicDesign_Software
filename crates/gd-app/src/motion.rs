//! 動く立ち絵の画面。準備、パーツ、点検、動き、表情と場面、書き出しの順に案内する。

use std::{
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering::Relaxed},
    time::SystemTime,
};

use eframe::egui::{
    self, Align2, Color32, ColorImage, ComboBox, CursorIcon, Pos2, Rect, RichText, ScrollArea, Sense, Stroke as Pen, StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use gd_core::{
    kurbo::{self, Point},
    *,
};
use gd_export::{MotionFormat, Progress, WebGuess, WebMade, WebOptions};
use gd_io::Error;
use gd_render::{Finding, Grade, Puppet, puppet_scale};

use crate::{
    App, Ask, Dialog, cast,
    commands::Cmd,
    jobs::{Msg, file_name},
    theme::{bold, checker, font, icon, pal},
    widgets::*,
};

const RED: Color32 = Color32::from_rgb(236, 76, 76);
const AMBER: Color32 = Color32::from_rgb(230, 150, 60);
const GREEN: Color32 = Color32::from_rgb(70, 170, 100);
/// 下の案内を出す高さ。再生のボタンを隠さない
pub const LOW: f32 = 62.0;
const LEFT: f32 = 352.0;
/// 見本の、長い方の辺の画素の数
const SIDE: u32 = 900;
/// 見本を描く間隔。1秒に30コマ
const TICK: f64 = 1.0 / 30.0;

pub const PARTS: usize = 1;
pub const CHECK: usize = 2;
pub const MOVE: usize = 3;
pub const CAST: usize = 4;
pub const OUT: usize = 5;
const STEPS: [&str; 6] = ["準備", "パーツ", "点検", "動き", "表情と場面", "書き出し"];

/// 選んでいる動き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Ready(usize),
    Own(usize),
}

pub struct Stage {
    pub uid: u64,
    pub(crate) screen: Id,
    pub step: usize,
    /// 描く仕事に貸している間は`None`
    puppet: Option<Box<Puppet>>,
    away: bool,
    broken: bool,
    /// 最後に見た作品と、焼き込んだ時の中身
    seen: Option<Document>,
    made: Option<Document>,
    pub findings: Option<Vec<Finding>>,
    /// 点検した時の、範囲と「ない」としたパーツ
    checked: (Goal, Vec<Role>),
    focus: Option<usize>,
    tex: Option<TextureHandle>,
    /// 最後に描いたコマ
    pub shown: Option<Frame>,
    size: (u32, u32),
    /// 自動で決めた中心と、最後に渡した手直し
    joints: Vec<(Joint, Point)>,
    used: BTreeMap<Joint, [f64; 2]>,
    pub pick: Pick,
    pub playing: bool,
    pub clock: f64,
    /// 息と風のための、止まらない時計
    age: f64,
    last: f64,
    sim: Option<Sim>,
    /// 顔がマウスを追う
    pub follow: bool,
    look: [f64; 2],
    pointer: Option<Pos2>,
    /// 選んでいる姿勢
    key: Option<usize>,
    grab: Option<usize>,
    /// 中心を直すつまみを出しているか
    show_joints: bool,
    hot: Option<Id>,
    row: Option<Id>,
    reveal: bool,
    pub draft_size: usize,
    pub draft: Option<PathBuf>,
    /// 書き出す動き
    pub chosen: Vec<Pick>,
    pub dir: Option<PathBuf>,
    progress: Option<Arc<Progress>>,
    /// 場面に合わせて動く役者。「表情と場面」と、Webのゲーム用の書き出しで使う
    pub actor: Option<Actor>,
    /// 作品が変わったので、役者に表を渡し直す
    stale: bool,
    /// 選んでいる場面と、呼び直すか
    pub cue: usize,
    pub call: bool,
    /// 直している表情
    pub feel: Option<usize>,
    /// 試している形勢、せりふ、服
    pub mood: f64,
    pub talk: bool,
    pub wear: Worn,
    /// 次に見せる差分と、最後に描いた差分と、ふだんの差分
    dress: Worn,
    pub worn: Worn,
    plain: Worn,
    /// Webのゲーム用の、大きさと重さの目安
    pub guess: Option<(WebOptions, WebGuess)>,
    /// 最後に書き出した、Webのゲーム用のフォルダ
    pub web_done: Option<PathBuf>,
    /// 下書きを作った時刻と、最後に調べた時と、描いて保存されたか
    draft_time: Option<SystemTime>,
    looked: f64,
    pub drawn: bool,
}

/// 別の場所で進めた仕事の答え。
pub struct Back {
    uid: u64,
    screen: Id,
    puppet: Option<Box<Puppet>>,
    made: Option<Document>,
    frame: Option<(Frame, ColorImage, Worn)>,
    findings: Option<(Vec<Finding>, (Goal, Vec<Role>))>,
    guess: Option<(WebOptions, WebGuess)>,
}

/// 絵の見た目に関わる所だけを残した作品。動きや名前を変えても、焼き込み直さないようにする。
fn look_only(d: &Document, screen: Id) -> Document {
    let screens = d.screens.iter().filter(|s| s.id == screen).map(|s| Screen { motion: None, name: String::new(), pos: [0, 0], ..s.clone() }).collect();
    Document { screens, ..d.clone() }
}
pub(crate) fn motion_of(d: &Document, screen: Id) -> Motion {
    d.screen(screen).and_then(|s| s.motion.clone()).unwrap_or_default()
}
pub(crate) fn with_motion(d: &mut Document, screen: Id, f: impl FnOnce(&mut Motion)) {
    if let Some(s) = d.screen_mut(screen) {
        f(s.motion.get_or_insert_default());
    }
}
pub(crate) fn own_mut(d: &mut Document, screen: Id, i: usize, f: impl FnOnce(&mut Take)) {
    with_motion(d, screen, |m| {
        if let Some(t) = m.takes.get_mut(i) {
            f(t)
        }
    });
}

struct Row {
    id: Id,
    depth: usize,
    name: String,
    role: Option<Role>,
    /// フォルダや、切り抜きの下地から受け継ぐ役割
    from: Option<Role>,
    folder: bool,
    seen: bool,
}

fn rows(d: &Document, screen: Id) -> Vec<Row> {
    fn walk(d: &Document, list: &[Layer], depth: usize, seen: bool, out: &mut Vec<Row>) {
        for l in list.iter().rev().filter(|l| l.finish().is_none()) {
            let from = if l.role.is_none() { d.role_of(l.id) } else { None };
            let seen = seen && l.visible;
            out.push(Row { id: l.id, depth, name: d.layer_name(l), role: l.role, from, folder: l.is_folder(), seen });
            if l.part().is_none() {
                walk(d, l.children(), depth + 1, seen, out);
            }
        }
    }
    let mut out = vec![];
    d.screen(screen).into_iter().for_each(|s| walk(d, &s.layers, 0, true, &mut out));
    out
}

impl Stage {
    fn new(uid: u64, screen: Id, step: usize) -> Self {
        Stage {
            uid,
            screen,
            step,
            puppet: None,
            away: false,
            broken: false,
            seen: None,
            made: None,
            findings: None,
            checked: Default::default(),
            focus: None,
            tex: None,
            shown: None,
            size: (1, 1),
            joints: vec![],
            used: BTreeMap::new(),
            pick: Pick::Ready(0),
            playing: step == MOVE,
            clock: 0.0,
            age: 0.0,
            last: -1.0,
            sim: None,
            follow: false,
            look: [0.0; 2],
            pointer: None,
            key: None,
            grab: None,
            show_joints: false,
            hot: None,
            row: None,
            reveal: false,
            draft_size: 1,
            draft: None,
            chosen: vec![Pick::Ready(0)],
            dir: None,
            progress: None,
            actor: None,
            stale: true,
            cue: 0,
            call: false,
            feel: None,
            mood: 0.0,
            talk: false,
            wear: vec![],
            dress: vec![],
            worn: vec![],
            plain: vec![],
            guess: None,
            web_done: None,
            draft_time: None,
            looked: 0.0,
            drawn: false,
        }
    }
    pub fn go(&mut self, step: usize) {
        self.step = step.min(OUT);
        self.playing = step >= MOVE;
        (self.focus, self.follow, self.show_joints, self.feel) = (None, false, false, None);
        if !self.playing {
            (self.clock, self.sim) = (0.0, None);
        }
    }
    pub fn select(&mut self, p: Pick) {
        (self.pick, self.clock, self.sim, self.key, self.playing, self.follow) = (p, 0.0, None, None, true, false);
    }
    fn seek(&mut self, t: f64) {
        (self.clock, self.playing, self.sim) = (t, false, None);
    }
    /// 頼んだ仕事がなく、最新の絵が出ているか。
    pub fn settled(&self) -> bool {
        (self.playing || !self.away) && self.made.is_some() && self.findings.is_some() && self.shown.is_some()
    }
}

impl App {
    pub fn stage_on(&self) -> bool {
        self.stage.as_ref().is_some_and(|s| self.tab().is_some_and(|t| t.uid == s.uid && t.doc.screen(s.screen).is_some()))
    }

    /// 今の画面を、動く立ち絵として開く。
    pub fn open_stage(&mut self) {
        let Some(t) = self.tab() else { return };
        let (uid, screen) = (t.uid, t.screen);
        let s = t.doc.screen(screen);
        let begun = s.is_some_and(|s| s.motion.is_some());
        let empty = s.is_none_or(|s| s.layers.is_empty());
        let t = &mut self.tabs[self.cur];
        t.sel.clear();
        t.region = None;
        if !begun {
            t.edit("動く立ち絵を始める", None, |d| {
                with_motion(d, screen, |_| {});
                d.guess_roles(screen);
            });
        }
        let known = rows(&t.doc, screen).iter().any(|r| r.role.is_some_and(|r| r != Role::Still));
        let step = if empty {
            0
        } else if begun && known {
            MOVE
        } else if known {
            PARTS
        } else {
            0
        };
        self.desk = None;
        self.stage = Some(Stage::new(uid, screen, step));
        (self.book, self.drag, self.hover) = (None, None, None);
    }
    pub fn toggle_stage(&mut self) {
        if self.stage_on() {
            self.stage = None;
            return;
        }
        let new = self.tab().is_none();
        if new {
            self.open_doc("立ち絵", Document::new("立ち絵", 2000, 2400, None));
        }
        self.open_stage();
        if new {
            // まだ何も描いていないので、閉じる時に保存を聞かない
            self.tabs[self.cur].history = History::new();
        }
    }
    pub fn open_figure(&mut self) {
        self.open_doc("動きの見本", figure());
        self.open_stage();
    }
    pub fn play_page(&mut self) {
        self.play_cg();
        if let Some(s) = &mut self.stage {
            (s.playing, s.sim) = (!s.playing, None);
        }
    }
    /// 動く立ち絵の画面のまま使う命令か。違えば、編集の画面に戻る。
    pub fn stage_keeps(&mut self, c: Cmd) -> bool {
        match c {
            Cmd::Export => {
                self.stage.iter_mut().for_each(|s| s.go(OUT));
                self.desk.iter_mut().for_each(|s| s.go(crate::cg::OUT));
                return false;
            }
            Cmd::Undo
            | Cmd::Redo
            | Cmd::Save
            | Cmd::SaveAs
            | Cmd::New
            | Cmd::Open
            | Cmd::Home
            | Cmd::Coach
            | Cmd::NextStep
            | Cmd::Renew
            | Cmd::Settings
            | Cmd::Find
            | Cmd::Keys
            | Cmd::Inspect
            | Cmd::Licenses
            | Cmd::Practice
            | Cmd::Look
            | Cmd::Labels
            | Cmd::CloseTab
            | Cmd::NextTab
            | Cmd::PrevTab
            | Cmd::Motion
            | Cmd::MotionSample
            | Cmd::Scene
            | Cmd::SceneSample
            | Cmd::Play => {}
            _ => (self.stage, self.desk) = (None, None),
        }
        true
    }
    /// 書き出しが終わった。途中でやめた時は`true`。
    fn end_progress(&mut self) -> bool {
        let now = self.stage.as_mut().and_then(|s| s.progress.take()).or_else(|| self.desk.as_mut().and_then(|s| s.progress.take()));
        now.is_some_and(|p| p.stop.load(Relaxed))
    }
    /// PSDのレイヤーを分け終わった。
    pub fn stage_split(&mut self, uid: u64) {
        if let Some(s) = self.stage.as_mut().filter(|s| s.uid == uid) {
            s.go(PARTS);
        }
    }

    // ---- 描く仕事

    pub fn stage_back(&mut self, b: Back) {
        let Some(s) = self.stage.as_mut().filter(|s| (s.uid, s.screen) == (b.uid, b.screen)) else { return };
        s.away = false;
        s.broken = b.puppet.is_none();
        if s.broken {
            return self.say("動きの見本を作れませんでした。レイヤーを変えると、もう一度試します".into());
        }
        if let Some(p) = &b.puppet {
            s.size = p.size();
            s.joints = Joint::ALL.iter().map(|&j| (j, p.auto_joint(j))).collect();
        }
        s.puppet = b.puppet;
        if let Some(m) = b.made {
            (s.made, s.findings) = (Some(m), None);
        }
        if let Some((f, c)) = b.findings {
            (s.findings, s.checked) = (Some(f), c);
            s.focus = None;
        }
        if b.guess.is_some() {
            s.guess = b.guess;
        }
        if let Some((f, img, worn)) = b.frame {
            (s.shown, s.worn) = (Some(f), worn);
            match &mut s.tex {
                Some(t) => t.set(img, TextureOptions::LINEAR),
                None => s.tex = Some(self.jobs.context().load_texture("stage", img, TextureOptions::LINEAR)),
            }
        }
    }

    /// 選んでいる動き。
    fn stage_take(&self, s: &Stage) -> Take {
        let m = motion_of(&self.tabs[self.cur].doc, s.screen);
        match s.pick {
            Pick::Own(i) => m.takes.get(i).cloned(),
            Pick::Ready(i) => presets().get(i).cloned(),
        }
        .unwrap_or_else(|| presets().remove(0))
    }

    /// 時計を進め、次に見せるコマを決める。
    fn stage_frame(&self, s: &mut Stage, dt: f64) -> Frame {
        if s.step == CAST || s.step == OUT && self.set.for_web {
            return self.act(s, dt);
        }
        s.dress.clone_from(&s.plain);
        let t = self.stage_take(s);
        let tune = motion_of(&self.tabs[self.cur].doc, s.screen).tune;
        if s.step < MOVE && !s.playing {
            return Frame::default();
        }
        if !s.playing {
            // 止めている時は、揺れの落ち着いた姿勢を見せる
            let pose = t.pose(s.clock);
            let mut sim = Sim::new(&pose, &tune);
            return Frame { wind: 0.0, breath: 0.0, ..sim.step(0.0, &pose, 0.0, 0.0, &tune) };
        }
        s.age += dt;
        s.clock += dt;
        let end = if t.looped { t.secs } else { t.secs + 0.8 };
        if s.clock >= end {
            s.clock %= end.max(0.1);
            if !t.looped {
                s.sim = None;
            }
        }
        let at = s.clock.min(t.secs);
        let mut pose = t.pose(at);
        pose.eyes = pose.eyes.min(t.lid(at));
        if s.follow {
            let to = s.pointer.map_or([0.0; 2], |p| [p.x as f64, p.y as f64]);
            let k = 1.0 - (-dt * 9.0).exp();
            (0..2).for_each(|i| s.look[i] += (to[i] - s.look[i]) * k);
            let [x, y] = s.look;
            pose = Pose { turn: x * 0.9, nod: -y * 0.9, tilt: x * 0.15, look_x: x, look_y: -y, eyes: pose.eyes, ..Pose::default() };
        }
        let mut sim = s.sim.unwrap_or_else(|| Sim::new(&pose, &tune));
        let f = sim.step(dt, &pose, s.age / 3.4, s.age / 2.6, &tune);
        s.sim = Some(sim);
        f
    }

    /// ゲームの中と同じように、場面に合わせて動かす。
    fn act(&self, s: &mut Stage, dt: f64) -> Frame {
        if s.actor.is_none() || s.stale {
            let script = self.tabs[self.cur].doc.script(s.screen);
            match &mut s.actor {
                Some(a) => a.revise(script),
                None => (s.actor, s.call) = (Some(Actor::new(script)), true),
            }
            s.stale = false;
        }
        let look = s.pointer.map(|p| [p.x as f64, p.y as f64]).filter(|_| s.follow);
        let Some(a) = &mut s.actor else { return Frame::default() };
        if std::mem::take(&mut s.call) {
            a.cue(s.cue);
        }
        a.feel(s.feel);
        a.mood(s.mood);
        a.look(look);
        a.talk(if s.talk { Talk::Auto } else { Talk::Off });
        s.wear.iter().for_each(|w| a.wear(w.0, w.1));
        let f = a.step(if s.playing { dt } else { 0.0 });
        s.dress.clone_from(a.worn());
        f
    }

    /// 要る仕事があれば、1つだけ頼む。
    fn stage_tick(&mut self, s: &mut Stage, ctx: &egui::Context) {
        let doc = &self.tabs[self.cur].doc;
        if s.seen.as_ref() != Some(doc) {
            s.seen = Some(doc.clone());
            (s.broken, s.stale, s.guess) = (false, true, None);
            s.plain = doc.switches(s.screen).iter().map(|w| (w.id, w.now)).collect();
            let now = look_only(doc, s.screen);
            if s.made.as_ref() != Some(&now) {
                s.made = None;
            }
        }
        let m = motion_of(doc, s.screen);
        if s.checked != (m.goal, m.skip.clone()) {
            s.findings = None;
        }
        if s.away || s.broken {
            return;
        }
        let dt = if s.last < 0.0 { TICK } else { self.time - s.last };
        if s.playing && dt < TICK * 0.95 && s.made.is_some() {
            return ctx.request_repaint_after(std::time::Duration::from_secs_f64((TICK - dt).max(0.001)));
        }
        let frame = self.stage_frame(s, dt.clamp(0.0, 0.1));
        let bake = s.made.is_none();
        let check = !bake && s.findings.is_none();
        let opt = self.set.web.clone();
        let weigh = s.step == OUT && self.set.for_web && !bake && s.guess.as_ref().is_none_or(|g| g.0 != opt);
        let worn = s.dress.clone();
        if !(bake || check || weigh || s.used != m.joints || s.shown != Some(frame) || s.worn != worn) {
            return;
        }
        s.used.clone_from(&m.joints);
        s.last = self.time;
        s.away = true;
        let (uid, screen, puppet, fonts) = (s.uid, s.screen, s.puppet.take(), self.fonts.clone());
        // 重さを抑えるため、絵が変わっていない時は作品を渡さない
        let doc = (bake || check || weigh).then(|| self.tabs[self.cur].doc.clone());
        self.jobs.quick(move || {
            let go = || {
                let mut p = match puppet.filter(|_| !bake) {
                    Some(p) => p,
                    None => {
                        let d = doc.as_ref()?;
                        Box::new(Puppet::new(d, screen, puppet_scale(d.screen(screen)?, SIDE), fonts)?)
                    }
                };
                p.set_joints(&m.joints);
                p.set_worn(&worn);
                let found = check.then(|| doc.as_ref().map(|d| (p.check(d, screen), (m.goal, m.skip.clone())))).flatten();
                let (w, h) = p.size();
                let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &p.draw(&frame));
                let made = doc.as_ref().filter(|_| bake).map(|d| look_only(d, screen));
                let guess = doc.as_ref().filter(|_| weigh).map(|d| (opt.clone(), gd_export::web_guess(d, screen, &p, &opt)));
                Some(Back { uid, screen, puppet: Some(p), made, frame: Some((frame, img, worn)), findings: found, guess })
            };
            let b = catch_unwind(AssertUnwindSafe(go)).ok().flatten();
            Msg::Stage(Box::new(b.unwrap_or(Back { uid, screen, puppet: None, made: None, frame: None, findings: None, guess: None })))
        });
    }

    // ---- 画面

    pub fn stage_page(&mut self, ui: &mut Ui) {
        let Some(mut s) = self.stage.take() else { return };
        let ctx = ui.ctx().clone();
        let p = pal(ui);
        let mut run = None;
        let mut leave = false;
        s.hot = None;
        egui::Panel::left("stage").exact_size(LEFT).resizable(false).frame(egui::Frame::new().fill(p.panel)).show(ui, |ui| {
            leave = self.stage_side(ui, &mut s);
        });
        let own = match s.pick {
            Pick::Own(i) if s.step == MOVE => Some(i),
            _ => None,
        };
        if let Some(i) = own {
            egui::Panel::right("pose").exact_size(270.0).resizable(false).frame(egui::Frame::new().fill(p.panel).inner_margin(12)).show(ui, |ui| self.pose_side(ui, &mut s, i));
        }
        egui::Panel::bottom("play")
            .exact_size(if own.is_some() { 104.0 } else { 46.0 })
            .frame(egui::Frame::new().fill(p.bar).inner_margin(egui::Margin::symmetric(12, 8)))
            .show(ui, |ui| self.play_bar(ui, &mut s, own));
        egui::CentralPanel::no_frame().show(ui, |ui| self.preview_area(ui, &mut s, &mut run));
        self.stage_tick(&mut s, &ctx);
        if !leave {
            self.stage = Some(s);
        }
        if let Some(c) = run {
            self.run(c, &ctx);
        }
    }

    fn preview_area(&mut self, ui: &mut Ui, s: &mut Stage, run: &mut Option<Cmd>) {
        let p = pal(ui);
        let all = ui.available_rect_before_wrap();
        self.work = all;
        let res = ui.interact(all, ui.scope_id().with("stage-view"), Sense::click_and_drag());
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "動きの見え方"));
        let q = ui.painter_at(all);
        q.rect_filled(all, 0.0, p.canvas);
        let doc = &self.tabs[self.cur].doc;
        let Some(sc) = doc.screen(s.screen) else { return };
        let (w, h) = (sc.width as f32, sc.height as f32);
        let k = ((all.width() - 40.0) / w).min((all.height() - 40.0) / h).max(0.001);
        let r = Rect::from_center_size(all.center(), vec2(w, h) * k);
        if sc.background.is_none() {
            checker(&q, r, 9.0);
        }
        q.rect_stroke(r, 0.0, Pen::new(1.0, p.line), StrokeKind::Outside);
        if let Some(t) = &s.tex {
            q.image(t.id(), r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        }
        if sc.layers.is_empty() {
            // 絵がまだない時は、ここで見本を勧める。左の欄の下に置くと、小さい窓では隠れて気付けない
            let card = Rect::from_center_size(all.center(), vec2(230.0, 92.0));
            q.rect_filled(card, 8.0, p.panel);
            q.text(card.center_top() + vec2(0.0, 26.0), Align2::CENTER_CENTER, "ここに、動く絵が出ます", font(14.0), p.ink);
            let b = Rect::from_center_size(card.center_bottom() - vec2(0.0, 30.0), vec2(180.0, 28.0));
            if ui.put(b, egui::Button::new("見本の人で試す").fill(p.soft)).clicked() {
                *run = Some(Cmd::MotionSample);
            }
        } else if s.tex.is_none() || s.made.is_none() && !s.broken {
            q.text(all.left_top() + vec2(14.0, 12.0), Align2::LEFT_TOP, "絵を準備しています…", font(12.5), p.sub);
        }
        let to = |b: kurbo::Rect| Rect::from_min_max(r.min + vec2(b.x0 as f32, b.y0 as f32) * k, r.min + vec2(b.x1 as f32, b.y1 as f32) * k);
        let o = sc.origin();
        let frame = |b: Rect, c: Color32| {
            q.rect_filled(b, 3.0, c.gamma_multiply(0.16));
            q.rect_stroke(b, 3.0, Pen::new(2.0, c), StrokeKind::Outside);
        };
        s.pointer = ui.input(|i| i.pointer.hover_pos()).filter(|p| all.contains(*p)).map(|m| {
            let head = s.head(k).map_or(r.center(), |h| r.min + h.to_vec2());
            let d = (m - head) / (all.height() * 0.45);
            pos2(d.x.clamp(-1.0, 1.0), d.y.clamp(-1.0, 1.0))
        });
        match s.step {
            PARTS => {
                let mark = s.hot.or(s.row).filter(|i| doc.layer(*i).is_some());
                if let Some(b) = mark.and_then(|i| self.tabs[self.cur].bounds(i)) {
                    frame(to(b - o), p.acc);
                }
                if let (true, Some(m), Some(pup)) = (res.clicked(), res.interact_pointer_pos(), &s.puppet) {
                    let at = (m - r.min) / k * pup.scale as f32;
                    s.row = pup.pick(Point::new(at.x as f64, at.y as f64));
                    s.reveal = s.row.is_some();
                }
            }
            CHECK => {
                let list = s.findings.as_deref().unwrap_or_default();
                let look = |f: &Finding, tab: &mut crate::state::Tab| {
                    f.area.or_else(|| tab.bounds_of(&f.layers).map(|b| b - o)).map(|b| (b, if f.grade == Grade::Hint { AMBER } else { RED }))
                };
                let marks: Vec<_> = match s.focus.and_then(|i| list.get(i)) {
                    Some(f) => look(f, &mut self.tabs[self.cur]).into_iter().collect(),
                    None => list.iter().filter(|f| f.area.is_some()).filter_map(|f| look(f, &mut self.tabs[self.cur])).collect(),
                };
                marks.into_iter().for_each(|(b, c)| frame(to(b).expand(3.0), c));
            }
            _ => {}
        }
        if s.show_joints {
            self.joint_handles(ui, s, r, k);
        }
    }

    /// 動きの中心を直すつまみ。
    fn joint_handles(&mut self, ui: &mut Ui, s: &mut Stage, r: Rect, k: f32) {
        let p = pal(ui);
        let t = &mut self.tabs[self.cur];
        let has_arm = rows(&t.doc, s.screen).iter().any(|r| r.role == Some(Role::Arm));
        let fixed = motion_of(&t.doc, s.screen).joints;
        for &(j, auto) in s.joints.iter().filter(|(j, _)| *j == Joint::Neck || has_arm) {
            let at = fixed.get(&j).map_or(auto, |v| Point::new(v[0], v[1]));
            let c = r.min + vec2(at.x as f32, at.y as f32) * k;
            let hit = ui.interact(Rect::from_center_size(c, vec2(26.0, 26.0)), ui.scope_id().with(("joint", j.name())), Sense::drag());
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, j.name()));
            let on = hit.hovered() || hit.dragged();
            let q = ui.painter();
            q.circle(c, 9.0, if on { p.acc } else { p.acc.gamma_multiply(0.75) }, Pen::new(2.0, Color32::WHITE));
            q.circle_filled(c, 2.5, Color32::WHITE);
            let g = q.layout_no_wrap(j.name().into(), bold(12.0), Color32::WHITE);
            let b = Rect::from_min_size(c + vec2(14.0, -g.size().y / 2.0), g.size());
            q.rect_filled(b.expand2(vec2(5.0, 2.0)), 3.0, Color32::from_black_alpha(170));
            q.galley(b.min, g, Color32::WHITE);
            if hit.dragged() && hit.drag_delta() != egui::Vec2::ZERO {
                let d = hit.drag_delta() / k;
                let to = [at.x + d.x as f64, at.y + d.y as f64];
                let id = s.screen;
                t.edit("動きの中心を直す", Some(&format!("joint{}", j.name())), |d| {
                    with_motion(d, id, |m| {
                        m.joints.insert(j, to);
                    })
                });
            }
            hit.on_hover_cursor(CursorIcon::Grab);
        }
    }

    /// 左の案内。編集に戻るなら`true`。
    fn stage_side(&mut self, ui: &mut Ui, s: &mut Stage) -> bool {
        let p = pal(ui);
        let mut leave = false;
        let led = self.coach_on() && self.job().is_some_and(|j| j.1.kind == gd_core::work::Kind::Puppet);
        egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 8, top: 8, bottom: 2 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("動く立ち絵").font(bold(16.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| leave = button(ui, "編集に戻る").clicked());
            });
            // 手順と「次へ」は、案内の方に出る
            if !led {
                ui.add_space(6.0);
                self.step_row(ui, s);
            }
        });
        if !led || s.step == OUT {
            egui::Panel::bottom("stage-next").exact_size(52.0).frame(egui::Frame::new().fill(p.head).inner_margin(egui::Margin::symmetric(14, 11))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if !led && s.step > 0 && button(ui, "前へ").clicked() {
                        s.go(s.step - 1);
                    }
                    let ready = s.step > 0 || self.tabs[self.cur].doc.screen(s.screen).is_some_and(|s| !s.layers.is_empty());
                    if s.step == OUT {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.out_button(ui, s));
                    } else {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add_enabled_ui(ready, |ui| primary(ui, &format!("次へ：{}", STEPS[s.step + 1]))).inner.clicked() {
                                s.go(s.step + 1);
                            }
                        });
                    }
                });
            });
        }
        ScrollArea::vertical().id_salt(("stage", s.step)).auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 14, top: 6, bottom: 14 }).show(ui, |ui| match s.step {
                0 => self.ready_step(ui, s),
                PARTS => self.parts_step(ui, s),
                CHECK => self.check_step(ui, s),
                MOVE => self.move_step(ui, s),
                CAST => self.cast_step(ui, s),
                _ => self.out_step(ui, s),
            });
        });
        leave
    }

    fn step_row(&mut self, ui: &mut Ui, s: &mut Stage) {
        let p = pal(ui);
        let empty = self.tabs[self.cur].doc.screen(s.screen).is_none_or(|s| s.layers.is_empty());
        let bad = if empty { 0 } else { s.findings.iter().flatten().filter(|f| f.grade < Grade::Hint).count() };
        let w = ((ui.available_width() - 6.0) / STEPS.len() as f32).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (i, name) in STEPS.iter().enumerate() {
                let (r, res) = ui.allocate_exact_size(vec2(w, 48.0), Sense::click());
                res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, i == s.step, format!("{} {name}", i + 1)));
                let q = ui.painter();
                let c = pos2(r.center().x, r.top() + 14.0);
                if i > 0 {
                    q.hline(c.x - w + 13.0..=c.x - 13.0, c.y, Pen::new(2.0, if i <= s.step { p.acc } else { p.soft }));
                }
                let on = i == s.step;
                q.circle_filled(
                    c,
                    11.0,
                    if on {
                        p.acc
                    } else if res.hovered() {
                        p.hover
                    } else {
                        p.soft
                    },
                );
                q.text(c, Align2::CENTER_CENTER, format!("{}", i + 1), bold(12.5), if on { Color32::WHITE } else { p.ink });
                q.text(
                    pos2(c.x, r.top() + 29.0),
                    Align2::CENTER_TOP,
                    if i == CAST { "場面" } else { name },
                    if on { bold(12.0) } else { font(12.0) },
                    if on { p.ink } else { p.sub },
                );
                if i == CHECK && bad > 0 {
                    let b = c + vec2(11.0, -8.0);
                    q.circle_filled(b, 7.5, RED);
                    q.text(b, Align2::CENTER_CENTER, format!("{}", bad.min(9)), bold(10.0), Color32::WHITE);
                }
                if res.clicked() {
                    s.go(i);
                }
            }
        });
    }

    // ---- 1 準備

    fn ready_step(&mut self, ui: &mut Ui, s: &mut Stage) {
        let t = &mut self.tabs[self.cur];
        let m = motion_of(&t.doc, s.screen);
        let id = s.screen;
        section(ui, "どこを動かしますか", None, |ui| {
            let list = [("顔だけ", ""), ("顔と体", "")];
            if let Some(n) = seg(ui, &list, (m.goal == Goal::Bust) as usize, None) {
                let g = if n == 1 { Goal::Bust } else { Goal::Face };
                t.edit("動かす範囲", None, |d| with_motion(d, id, |m| m.goal = g));
            }
            note(
                ui,
                if m.goal == Goal::Face {
                    "顔の向き、まばたき、口、髪の揺れを動かします。アイコンや会話の顔絵に向いています。"
                } else {
                    "顔に加えて、体の傾き、呼吸、腕も動かします。立ち絵や配信の絵に向いています。"
                },
            );
        });
        let one = t.doc.screen(id).and_then(|s| match &s.layers[..] {
            [l] if matches!(l.content, Content::Image { .. }) => Some(l.id),
            _ => None,
        });
        let n = rows(&t.doc, id).iter().filter(|r| !r.folder).count();
        let psd = one
            .and_then(|i| self.tabs[self.cur].doc.layer(i).cloned())
            .and_then(|l| self.source_of(&l))
            .filter(|p| p.extension().is_some_and(|e| e.to_ascii_lowercase().to_string_lossy().starts_with("ps")));
        section(ui, "絵を用意する", None, |ui| {
            if let (Some(_), Some(i)) = (&psd, one) {
                note(ui, "PSDが、1枚の絵として置いてあります。動かすには、レイヤーを分けます。");
                if primary(ui, "PSDのレイヤーを分ける").clicked() {
                    self.tabs[self.cur].select(vec![i]);
                    self.split_selected();
                }
            } else if one.is_some() {
                note(ui, "1枚の絵なので、このままでは動かせません。sai2で、髪や目などのレイヤーに分けて描いた絵が要ります。下の下書きを使うと、分け方で迷いません。");
            } else if n > 0 {
                ui.horizontal(|ui| {
                    dot(ui, GREEN);
                    ui.label(format!("この画面の、{n}枚のレイヤーを使います"));
                });
            } else {
                note(ui, "髪や目などを、レイヤーに分けて描いたPSDを選びます。sai2では「別名で保存」でPSDを選ぶと作れます。");
            }
            let first = n == 0;
            let hit = if first { primary(ui, "分けて描いたPSDを選ぶ…") } else { wide(ui, "別のPSDを選ぶ…") };
            if hit.clicked() {
                self.ask = Some(Ask::Puppet);
            }
        });
        section(ui, "まだ描いていない時は", None, |ui| {
            note(ui, "大きさ、レイヤーの名前、隠れる所の描き方、表情の足し方を、1ページにまとめています。");
            if wide(ui, "sai2で描く手順書を見る").clicked() {
                self.open_paper(s);
            }
            ui.add_space(4.0);
            note(ui, "「前髪」「瞳」など、要るレイヤーが空で並んだPSDを作れます。一番上に薄い見本があるので、なぞる位置の目安になります。");
            let sizes = DRAFTS.map(|(n, ..)| (n, ""));
            if let Some(n) = seg(ui, &sizes, s.draft_size, None) {
                s.draft_size = n;
            }
            let (_, w, h) = DRAFTS[s.draft_size];
            note(ui, &format!("{w}×{h}px"));
            if wide(ui, "sai2で描くための下書きを作る…").clicked() {
                self.ask = Some(Ask::Draft);
            }
            if let Some(d) = s.draft.clone() {
                // sai2で保存したら気付く。勝手に読み込んだり、先へ進んだりはしない
                if self.time - s.looked > 1.0 {
                    s.looked = self.time;
                    s.drawn = s.draft_time.is_some_and(|t| std::fs::metadata(&d).and_then(|m| m.modified()).is_ok_and(|n| n != t));
                }
                ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
                if s.drawn {
                    ui.horizontal(|ui| {
                        dot(ui, GREEN);
                        ui.label(format!("「{}」が、sai2で保存されました", file_name(&d)));
                    });
                } else {
                    note(ui, &format!("作った下書き：{}", file_name(&d)));
                }
                ui.horizontal(|ui| {
                    if button(ui, "sai2で開く").clicked() {
                        self.sai_open(d.clone());
                    }
                    let hit = if s.drawn { primary(ui, "描き終えたので読み込む") } else { button(ui, "描き終えたので読み込む") };
                    if hit.clicked() {
                        self.read_files(vec![d.clone()], crate::jobs::How::Motion);
                    }
                });
            }
        });
    }

    pub fn save_draft(&mut self, path: PathBuf) {
        let path = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("psd")) { path } else { PathBuf::from(format!("{}.psd", path.display())) };
        let Some(s) = &self.stage else { return };
        let (_, w, h) = DRAFTS[s.draft_size];
        let goal = self.tab().map(|t| motion_of(&t.doc, s.screen).goal).unwrap_or_default();
        let parts = draft_parts(goal);
        let fonts = self.fonts.clone();
        self.say("下書きを作っています…".into());
        self.jobs.spawn(move || {
            let result = gd_export::draft_psd(&parts, w, h, &fonts).and_then(|b| gd_io::write_whole(&path, &b));
            Msg::Drafted { path, result }
        });
    }
    pub fn drafted(&mut self, path: PathBuf, result: Result<(), Error>) {
        match result {
            Ok(()) => {
                self.say("下書きを作りました。sai2で開いて、名前の通りのレイヤーに描いてください".into());
                self.toast.iter_mut().for_each(|t| t.folder = path.parent().map(Path::to_owned));
                let time = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                self.stage.iter_mut().for_each(|s| (s.draft, s.draft_time, s.drawn) = (Some(path.clone()), time, false));
                self.desk.iter_mut().for_each(|s| s.draft = Some(path.clone()));
            }
            Err(e) => self.dialog = Some(Dialog::Message { title: "下書きを作れませんでした".into(), text: e.0 }),
        }
    }

    // ---- 2 パーツ

    fn parts_step(&mut self, ui: &mut Ui, s: &mut Stage) {
        let p = pal(ui);
        let id = s.screen;
        let list = rows(&self.tabs[self.cur].doc, id);
        let left = self.tabs[self.cur].doc.unassigned(id).len();
        note(ui, "それぞれのレイヤーが何の絵かを選びます。右の絵を押すと、そのレイヤーの行が選ばれます。");
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            dot(ui, if left > 0 { AMBER } else { GREEN });
            ui.label(if left > 0 { format!("あと{left}枚、決まっていません") } else { "全部決まっています".into() });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if quiet(ui, "名前から決め直す").clicked() {
                    let t = &mut self.tabs[self.cur];
                    t.edit("役割を名前から決める", None, |d| {
                        list.iter().filter(|r| Role::guess(&r.name).is_some()).for_each(|r| d.layer_mut(r.id).into_iter().for_each(|l| l.role = None));
                        d.guess_roles(id);
                    });
                }
            });
        });
        ui.add_space(4.0);
        let mut set = None;
        for row in &list {
            let on = s.row == Some(row.id);
            let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
            if on && std::mem::take(&mut s.reveal) {
                res.scroll_to_me(Some(egui::Align::Center));
            }
            if !ui.is_rect_visible(r) {
                continue;
            }
            let over = ui.rect_contains_pointer(r);
            if over {
                s.hot = Some(row.id);
            }
            if res.clicked() {
                s.row = if on { None } else { Some(row.id) };
            }
            if on || over {
                ui.painter().rect_filled(r, 4.0, if on { p.accbg } else { p.hover });
            }
            let x = r.left() + 4.0 + row.depth.min(5) as f32 * 12.0;
            let th = Rect::from_min_size(pos2(x, r.top() + 3.0), vec2(32.0, 32.0));
            if row.folder {
                icon(ui.painter(), "folder", th.center(), 20.0, p.sub);
            } else {
                checker(ui.painter(), th, 5.0);
                if let Some(tex) = self.part_thumb(ui, row.id, th.size()) {
                    ui.painter().image(tex, th, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
                }
            }
            let cw = 138.0;
            let ink = match () {
                _ if on => p.accink,
                _ if row.seen => p.ink,
                _ => p.sub,
            };
            let area = Rect::from_min_max(pos2(th.right() + 7.0, r.top()), pos2(r.right() - cw - 6.0, r.bottom()));
            let q = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
            q.text(area.left_center(), Align2::LEFT_CENTER, &row.name, font(12.5), ink);
            let empty = row.role.or(row.from).is_none() && row.seen && !row.folder;
            let text = match (row.role, row.from) {
                (Some(r), _) => RichText::new(r.name()),
                (None, Some(r)) => RichText::new(format!("（{}）", r.name())).color(p.sub),
                _ if row.folder => RichText::new("中で決める").color(p.sub),
                _ => RichText::new("選んでください").color(if empty { AMBER } else { p.sub }),
            };
            let spot = Rect::from_min_size(pos2(r.right() - cw - 2.0, r.top() + 6.0), vec2(cw, 26.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(spot).id_salt(("role", row.id)), |ui| {
                let c = ComboBox::from_id_salt("role").width(cw - 8.0).height(520.0).selected_text(text).truncate().show_ui(ui, |ui| {
                    ui.set_min_width(250.0);
                    if let Some(r) = role_menu(ui, row.role) {
                        set = Some((row.id, r));
                    }
                });
                c.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, format!("{}の役割", row.name)));
            });
        }
        if list.is_empty() {
            note(ui, "まだレイヤーがありません。「準備」で、絵を選んでください。");
        }
        if let Some((i, r)) = set {
            self.tabs[self.cur].edit("パーツの役割", None, |d| d.layer_mut(i).into_iter().for_each(|l| l.role = r));
        }
    }

    // ---- 3 点検

    fn check_step(&mut self, ui: &mut Ui, s: &mut Stage) {
        let p = pal(ui);
        let id = s.screen;
        let list = s.findings.clone();
        let Some(list) = list else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("動かした時に困る所がないか、調べています…");
            });
            return;
        };
        if list.is_empty() {
            ui.horizontal(|ui| {
                dot(ui, GREEN);
                ui.label(RichText::new("直す所は見つかりませんでした").font(bold(14.0)));
            });
            note(ui, "このまま「動き」へ進めます。");
        } else {
            let stop = list.iter().any(|f| f.grade == Grade::Stop);
            note(
                ui,
                if stop {
                    "赤い印の所を直すと、動かせるようになります。"
                } else {
                    "このままでも動きます。直すと、もっときれいになります。押すと、右の絵に場所を出します。"
                },
            );
        }
        let source = self.stage_source(id);
        for (i, f) in list.iter().enumerate() {
            let (c, tag) = match f.grade {
                Grade::Stop => (RED, "要る物"),
                Grade::Fix => (AMBER, "おすすめ"),
                Grade::Hint => (p.sub, "参考"),
            };
            let on = s.focus == Some(i);
            let r = egui::Frame::new().fill(if on { p.soft } else { p.head }).corner_radius(5).inner_margin(10).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    dot(ui, c);
                    ui.label(RichText::new(tag).font(bold(11.5)).color(c));
                    let missing = f.role.filter(|_| f.area.is_none() && f.layers.is_empty());
                    if let Some(role) = missing {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if tip(quiet(ui, "この絵にはない"), Tip { name: "この絵にはない", help: "描く予定のないパーツなら、知らせないようにします", ..Default::default() })
                                .clicked()
                            {
                                self.tabs[self.cur].edit("ないパーツを決める", None, |d| with_motion(d, id, |m| m.skip.push(role)));
                            }
                        });
                    }
                });
                ui.label(&f.text);
                note(ui, &f.fix);
            });
            let hit = ui.interact(r.response.rect, ui.scope_id().with(("finding", i)), Sense::hover());
            // 中のボタンを押せるように、押した所だけを見る
            if hit.hovered() && ui.input(|i| i.pointer.primary_clicked()) {
                s.focus = if on { None } else { Some(i) };
            }
            ui.add_space(2.0);
        }
        let m = motion_of(&self.tabs[self.cur].doc, id);
        if !m.skip.is_empty() {
            ui.horizontal_wrapped(|ui| {
                note(ui, &format!("ないことにしたパーツ：{}", m.skip.iter().map(|r| r.name()).collect::<Vec<_>>().join("、")));
                if quiet(ui, "元に戻す").clicked() {
                    self.tabs[self.cur].edit("ないパーツを決める", None, |d| with_motion(d, id, |m| m.skip.clear()));
                }
            });
        }
        let web = gd_export::web_notes(&self.tabs[self.cur].doc, id);
        if !web.is_empty() && self.set.for_web {
            section(ui, "Webのゲームに書き出すと変わる所", None, |ui| web.iter().for_each(|t| note(ui, &format!("・{t}"))));
        }
        if let Some(f) = source.filter(|_| !list.is_empty()) {
            ui.add_space(4.0);
            if wide(ui, "sai2で開いて直す").clicked() {
                self.sai_open(f);
            }
            note(ui, "sai2で上書き保存すると、ここにも反映され、もう一度調べます。");
        }
    }

    /// 立ち絵の元のPSD。
    fn stage_source(&self, screen: Id) -> Option<PathBuf> {
        let mut out = None;
        self.tab()?.doc.screen(screen)?.layers.iter().for_each(|l| {
            l.visit(&mut |l| {
                if let Content::Folder(f) = &l.content
                    && out.is_none()
                {
                    out.clone_from(&f.psd);
                }
            })
        });
        out
    }

    // ---- 4 動き

    /// 使える用意した動き。腕のない絵には、手を振る動きを出さない。
    pub(crate) fn ready_takes(&self, screen: Id) -> Vec<(usize, Take)> {
        let arm = rows(&self.tabs[self.cur].doc, screen).iter().any(|r| r.role == Some(Role::Arm));
        presets().into_iter().enumerate().filter(|(_, t)| arm || !t.name.contains('手')).collect()
    }

    fn move_step(&mut self, ui: &mut Ui, s: &mut Stage) {
        let id = s.screen;
        let ready = self.ready_takes(id);
        let m = motion_of(&self.tabs[self.cur].doc, id);
        section(ui, "用意した動き", None, |ui| {
            grid(ui, &ready.iter().map(|(i, t)| (Pick::Ready(*i), t.name.clone(), t.looped)).collect::<Vec<_>>(), s);
            if let Pick::Ready(_) = s.pick
                && wide(ui, "この動きを手直しする").clicked()
            {
                let t = self.stage_take(s);
                self.add_take(s, t);
            }
        });
        section(ui, "自分で作った動き", None, |ui| {
            grid(ui, &m.takes.iter().enumerate().map(|(i, t)| (Pick::Own(i), t.name.clone(), t.looped)).collect::<Vec<_>>(), s);
            if wide(ui, "新しい動きを作る").clicked() {
                let t = Take { name: "動き".into(), secs: 2.0, looped: true, keys: vec![Key { at: 0.0, pose: Pose::default() }], blink: true };
                self.add_take(s, t);
            }
        });
        section(ui, "自動の動き", None, |ui| {
            let t = m.tune;
            let mut new = t;
            let bars: [(&str, f64, &mut f64); 4] =
                [("髪や飾りの揺れ", 200.0, &mut new.sway), ("風", 200.0, &mut new.wind), ("呼吸", 200.0, &mut new.breath), ("動きの大きさ", 150.0, &mut new.size)];
            for (name, top, v) in bars {
                if let Some(n) = Bar::new(name, 0.0..=top, "%").step(5.0).show(ui, *v * 100.0) {
                    *v = n / 100.0;
                }
            }
            if new != t {
                self.tabs[self.cur].edit("自動の動き", Some("tune"), |d| with_motion(d, id, |m| m.tune = new));
            }
        });
        section(ui, "動きの中心", None, |ui| {
            if check(ui, "中心を直すつまみを出す", s.show_joints) {
                s.show_joints = !s.show_joints;
                if s.show_joints {
                    s.seek(0.0);
                }
            }
            if s.show_joints {
                note(ui, "首をかしげたり、腕を振ったりする時の、回る中心です。つまみを引いて動かします。");
                if !m.joints.is_empty() && wide(ui, "自動で決めた場所に戻す").clicked() {
                    self.tabs[self.cur].edit("動きの中心を戻す", None, |d| with_motion(d, id, |m| m.joints.clear()));
                }
            }
        });
    }

    /// 自分の動きとして足して、選ぶ。
    pub fn add_take(&mut self, s: &mut Stage, mut t: Take) {
        let id = s.screen;
        let m = motion_of(&self.tabs[self.cur].doc, id);
        let base = t.name.clone();
        let taken = |n: &str| m.takes.iter().any(|t| t.name == n) || presets().iter().any(|t| t.name == n);
        t.name = (1..).map(|i| format!("{base}{i}")).find(|n| !taken(n)).unwrap_or(base);
        self.tabs[self.cur].edit("動きを作る", None, |d| with_motion(d, id, |m| m.takes.push(t)));
        s.select(Pick::Own(m.takes.len()));
        s.seek(0.0);
        s.key = Some(0);
    }

    /// 右に出す、自分の動きの姿勢。
    fn pose_side(&mut self, ui: &mut Ui, s: &mut Stage, i: usize) {
        let id = s.screen;
        let Some(t) = motion_of(&self.tabs[self.cur].doc, id).takes.get(i).cloned() else {
            s.pick = Pick::Ready(0);
            return;
        };
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let mut gone = false;
            section(ui, "動き", None, |ui| {
                if let Some(n) = text_field(ui, ("take", i), &t.name, 236.0, "動きの名前").filter(|n| !n.trim().is_empty()) {
                    self.tabs[self.cur].edit("動きの名前", None, |d| cast::rename_take(d, id, i, n.trim()));
                }
                if let Some(v) = Bar::new("長さ", Take::MIN..=10.0, "秒").step(0.1).show(ui, t.secs) {
                    let v = v.clamp(Take::MIN, Take::MAX);
                    s.clock *= v / t.secs;
                    self.tabs[self.cur].edit("動きの長さ", Some("secs"), |d| own_mut(d, id, i, |t| t.stretch(v)));
                }
                if check(ui, "くり返す", t.looped) {
                    self.tabs[self.cur].edit("くり返す", None, |d| own_mut(d, id, i, |t| t.looped = !t.looped));
                }
                if check(ui, "まばたきを自動で入れる", t.blink) {
                    self.tabs[self.cur].edit("まばたき", None, |d| own_mut(d, id, i, |t| t.blink = !t.blink));
                }
                gone = wide(ui, "この動きを消す").clicked();
            });
            if gone {
                self.tabs[self.cur].edit("動きを消す", None, |d| cast::drop_take(d, id, i));
                s.chosen.retain(|p| !matches!(p, Pick::Own(_)));
                return s.select(Pick::Ready(0));
            }
            section(ui, "今の時刻の姿勢", None, |ui| {
                note(ui, "下の時間の帯で時刻を選び、つまみを動かすと、その時の姿勢が決まります。間は自動でつながります。");
                let at = s.clock.min(t.secs);
                let pose = t.pose(at);
                let arm = rows(&self.tabs[self.cur].doc, id).iter().any(|r| r.role == Some(Role::Arm));
                for &d in Dial::ALL.iter().filter(|d| arm || !matches!(d, Dial::ArmL | Dial::ArmR)) {
                    let (lo, hi) = d.range();
                    if let Some(v) = Bar::new(d.name(), lo * 100.0..=hi * 100.0, "").step(5.0).show(ui, pose.get(d) * 100.0) {
                        let mut p = pose;
                        p.set(d, v / 100.0);
                        s.seek(at);
                        self.tabs[self.cur].edit("姿勢を変える", Some(&format!("dial{}{at:.3}", d.name())), |x| own_mut(x, id, i, |t| s.key = Some(t.put(at, p))));
                    }
                }
                if wide(ui, "この時刻を、ふだんの姿勢にする").clicked() {
                    s.seek(at);
                    self.tabs[self.cur].edit("ふだんの姿勢", None, |x| own_mut(x, id, i, |t| s.key = Some(t.put(at, Pose::default()))));
                }
            });
        });
    }

    /// 下の、再生のボタンと時間の帯。
    fn play_bar(&mut self, ui: &mut Ui, s: &mut Stage, own: Option<usize>) {
        let p = pal(ui);
        let t = self.stage_take(s);
        ui.horizontal(|ui| {
            let (name, text) = if s.playing { ("pause", "止める") } else { ("play", "再生") };
            if icon_text(ui, name, text, true).clicked() {
                (s.playing, s.sim, s.show_joints) = (!s.playing, None, false);
            }
            ui.add_space(6.0);
            // 姿勢を直す時は右の欄が出て狭いので、入る物だけを出す
            let tight = ui.available_width() < 430.0;
            if (!tight || own.is_none()) && check(ui, "顔がマウスを追う", s.follow) {
                s.follow = !s.follow;
                s.playing |= s.follow;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if s.step == CAST || s.step == OUT && self.set.for_web {
                    return cast::now_playing(ui, s);
                }
                ui.label(RichText::new(format!("{:.1} / {:.1}秒", s.clock.min(t.secs), t.secs)).color(p.sub));
                if !tight || own.is_none() {
                    ui.label(RichText::new(if s.follow { "マウスを追っています" } else { &t.name }).font(bold(12.5)));
                }
                if let (Some(i), Some(k)) = (own, s.key.filter(|k| *k < t.keys.len() && t.keys.len() > 1))
                    && if tight { icon_button(ui, "trash", false, Tip::new("選んだ姿勢を消す")) } else { button(ui, "選んだ姿勢を消す") }.clicked()
                {
                    let id = s.screen;
                    self.tabs[self.cur].edit("姿勢を消す", None, |d| {
                        own_mut(d, id, i, |t| {
                            t.keys.remove(k);
                        })
                    });
                    s.key = None;
                }
            });
        });
        if let Some(i) = own {
            self.time_band(ui, s, i, &t);
        }
    }

    fn time_band(&mut self, ui: &mut Ui, s: &mut Stage, i: usize, t: &Take) {
        let p = pal(ui);
        ui.add_space(4.0);
        let (all, res) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click_and_drag());
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, "時間の帯"));
        let r = all.shrink2(vec2(10.0, 0.0));
        let x = |at: f64| r.left() + r.width() * (at / t.secs) as f32;
        let q = ui.painter();
        q.rect_filled(all, 4.0, p.field);
        let step = if t.secs > 8.0 { 1.0 } else { 0.5 };
        for n in 0..=(t.secs / step) as usize {
            let at = n as f64 * step;
            q.vline(x(at), all.top()..=all.top() + 5.0, Pen::new(1.0, p.sub));
            if at.fract() == 0.0 {
                q.text(pos2(x(at) + 3.0, all.top() + 1.0), Align2::LEFT_TOP, format!("{at:.0}秒"), font(10.0), p.sub);
            }
        }
        let y = all.top() + 31.0;
        q.hline(r.x_range(), y, Pen::new(2.0, p.soft));
        let mouse = res.interact_pointer_pos().or(res.hover_pos());
        let near = mouse.and_then(|m| t.keys.iter().enumerate().map(|(n, k)| (n, (x(k.at) - m.x).abs())).filter(|(_, d)| *d < 9.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|v| v.0));
        for (n, k) in t.keys.iter().enumerate() {
            let c = pos2(x(k.at), y);
            let d = if s.key == Some(n) || near == Some(n) { 8.0 } else { 6.5 };
            let pts = vec![c - vec2(0.0, d), c + vec2(d, 0.0), c + vec2(0.0, d), c - vec2(d, 0.0)];
            q.add(egui::Shape::convex_polygon(pts, if s.key == Some(n) { p.acc } else { p.ink }, Pen::new(1.5, p.field)));
        }
        let now = x(s.clock.min(t.secs));
        q.vline(now, all.y_range(), Pen::new(2.0, RED));
        // 押したまま動かしても、押し始めた所の姿勢をつかむ
        if res.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
            s.grab = near;
        }
        if (res.is_pointer_button_down_on() || res.dragged())
            && let Some(m) = mouse
        {
            let last = if t.looped { t.secs - 0.05 } else { t.secs };
            let at = (((m.x - r.left()) / r.width()).clamp(0.0, 1.0) as f64 * t.secs).clamp(0.0, last);
            match s.grab.filter(|n| *n < t.keys.len()) {
                Some(n) => {
                    s.key = Some(n);
                    let lo = if n > 0 { t.keys[n - 1].at + 0.05 } else { 0.0 };
                    let hi = t.keys.get(n + 1).map_or(last, |k| k.at - 0.05);
                    // 押しただけでは、動かさない
                    let to = if res.dragged() && lo <= hi { at.clamp(lo, hi) } else { t.keys[n].at };
                    if (to - t.keys[n].at).abs() > 1e-3 {
                        let id = s.screen;
                        self.tabs[self.cur].edit("姿勢の時刻", Some(&format!("key{n}")), |d| own_mut(d, id, i, |t| t.keys[n].at = to));
                    }
                    s.seek(to);
                }
                None => {
                    s.key = None;
                    s.seek(at);
                }
            }
        }
        res.on_hover_cursor(if near.is_some() { CursorIcon::Grab } else { CursorIcon::PointingHand });
    }

    // ---- 6 書き出し

    fn motion_base(&self) -> String {
        self.tab().map_or(String::new(), |t| t.name.clone())
    }
    /// 動きの書き出し先。決めていなければ、作品の隣に専用のフォルダを作る。
    pub fn motion_dir(&self) -> PathBuf {
        if let Some(d) = self.stage.as_ref().and_then(|s| s.dir.clone()) {
            return d;
        }
        let name = self.tab().map(|t| format!("{}_動き", t.name)).unwrap_or_default();
        self.motion_home().join(gd_export::safe_name(&name, "動き"))
    }
    pub(crate) fn motion_home(&self) -> PathBuf {
        let Some(t) = self.tab() else { return PathBuf::new() };
        let near = t.path.clone().or_else(|| gd_io::sources(&t.doc).into_iter().next()).and_then(|p| p.parent().map(Path::to_owned));
        self.work_outputs().or(near).or_else(crate::dialogs::pictures_dir).unwrap_or_default()
    }
    fn chosen_takes(&self, s: &Stage) -> Vec<Take> {
        let own = motion_of(&self.tabs[self.cur].doc, s.screen).takes;
        let ready = self.ready_takes(s.screen);
        ready
            .into_iter()
            .filter(|(i, _)| s.chosen.contains(&Pick::Ready(*i)))
            .map(|v| v.1)
            .chain(own.into_iter().enumerate().filter(|(i, _)| s.chosen.contains(&Pick::Own(*i))).map(|v| v.1))
            .collect()
    }

    fn out_step(&mut self, ui: &mut Ui, s: &mut Stage) {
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
        let kinds = [("Webのゲーム", "場面を呼ぶと、動きと表情が変わる部品"), ("画像・動画", "動くPNG、GIF、並べた1枚")];
        ui.add_space(4.0);
        if let Some(n) = seg(ui, &kinds, !self.set.for_web as usize, Some(ui.available_width())) {
            self.set.for_web = n == 0;
        }
        if self.set.for_web {
            return self.web_step(ui, s);
        }
        let own = motion_of(&self.tabs[self.cur].doc, id).takes;
        let list: Vec<(Pick, Take)> =
            self.ready_takes(id).into_iter().map(|(i, t)| (Pick::Ready(i), t)).chain(own.into_iter().enumerate().map(|(i, t)| (Pick::Own(i), t))).collect();
        section(ui, "書き出す動き", None, |ui| {
            for (k, t) in &list {
                ui.horizontal(|ui| {
                    let on = s.chosen.contains(k);
                    if check(ui, &t.name, on) {
                        if on { s.chosen.retain(|c| c != k) } else { s.chosen.push(*k) }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if quiet(ui, "見る").clicked() {
                            s.select(*k);
                        }
                        ui.label(RichText::new(format!("{:.1}秒{}", t.secs, if t.looped { "・くり返し" } else { "" })).small().weak());
                    });
                });
            }
        });
        let takes = self.chosen_takes(s);
        let x = &mut self.set.motion;
        section(ui, "形式", None, |ui| {
            let kinds = [
                (MotionFormat::Apng, "動くPNG（APNG）", "透明もきれいに残ります。ブラウザや配信ソフトでそのまま動きます。"),
                (MotionFormat::Gif, "GIF", "どこでも動きますが、色が減り、縁がぎざぎざになります。"),
                (MotionFormat::Frames, "1コマずつのPNG", "動画の編集ソフトで使う時に。"),
                (MotionFormat::Sheet, "ゲーム用（並べた1枚とJSON）", "UnityやGodotなどで、切り出して動かす時に。"),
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
            if let Some(v) = Bar::new("大きさ", 10.0..=100.0, "%").step(5.0).show(ui, x.percent as f64) {
                x.percent = v.clamp(5.0, 100.0) as u32;
            }
            let rates = [12, 15, 24, 30];
            let now = rates.iter().position(|r| *r == x.fps).unwrap_or(9);
            ui.horizontal(|ui| {
                ui.label("1秒のコマ数");
                if let Some(n) = seg(ui, &[("12", ""), ("15", ""), ("24", ""), ("30", "")], now, None) {
                    x.fps = rates[n];
                }
            });
            if check(ui, "背景と、動かさない絵も入れる", x.back) {
                x.back = !x.back;
            }
            if !x.back && check(ui, "まわりの透明な余白を切り取る", x.trim) {
                x.trim = !x.trim;
            }
            if let Some(sc) = self.tabs[self.cur].doc.screen(id) {
                let k = x.percent as f64 / 100.0;
                let n: usize = takes.iter().map(|t| (t.secs * x.fps as f64).round() as usize).sum();
                let cut = if x.trim && !x.back { "（切り取る前）" } else { "" };
                note(ui, &format!("1コマ {:.0}×{:.0}px{cut}　全部で{n}コマ", sc.width as f64 * k, sc.height as f64 * k));
            }
        });
        // 開いている間は`stage`を外しているので、選んだ場所はこちらから見る
        let dir = s.dir.clone().unwrap_or_else(|| self.motion_dir());
        section(ui, "保存先", None, |ui| {
            ui.horizontal(|ui| {
                if button(ui, "変更…").clicked() {
                    self.ask = Some(Ask::MotionDir);
                }
                elided(ui, dir.display().to_string());
            });
        });
    }

    /// Webのゲーム用のフォルダの名前。
    fn web_name(&self, s: &Stage) -> String {
        let m = motion_of(&self.tabs[self.cur].doc, s.screen).folder;
        gd_export::safe_name(if m.is_empty() { &self.tabs[self.cur].name } else { &m }, "figure")
    }
    pub fn web_dir(&self, s: &Stage) -> PathBuf {
        s.dir.clone().unwrap_or_else(|| self.motion_home()).join(self.web_name(s))
    }

    fn web_step(&mut self, ui: &mut Ui, s: &mut Stage) {
        let id = s.screen;
        note(ui, "ゲームのページに置く部品を、1つのフォルダにまとめて書き出します。素のJavaScriptからも、Vueからも使えます。");
        // 書き出した後に次にする事なので、一番上に出す
        if let Some(done) = s.web_done.clone() {
            self.web_made(ui, s, &done);
        }
        section(ui, "フォルダの名前", None, |ui| {
            let now = self.web_name(s);
            if let Some(n) = text_field(ui, "web folder", &now, 300.0, "mina").filter(|n| n.trim() != now) {
                let n = if n.trim().is_empty() { String::new() } else { gd_export::safe_name(n.trim(), "") };
                self.tabs[self.cur].edit("フォルダの名前", None, |d| with_motion(d, id, |m| m.folder = n));
            }
            if !now.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) {
                note(ui, "minaのような、半角の英数字をおすすめします。どのサーバーに置いても、そのまま使えます。");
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
            let x = &mut self.set.web;
            if let Some(v) = Bar::new("大きさ", 10.0..=100.0, "%").step(5.0).show(ui, x.percent as f64) {
                x.percent = v.clamp(5.0, 100.0) as u32;
            }
            if let Some(sc) = self.tabs[self.cur].doc.screen(id) {
                let k = x.percent as f64 / 100.0;
                note(ui, &format!("{:.0}×{:.0}px　ゲームで出す高さの2倍くらいが目安です。", sc.width as f64 * k, sc.height as f64 * k));
            }
            if check(ui, "「動かさない」絵も入れる", x.back) {
                x.back = !x.back;
            }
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

    fn web_made(&mut self, ui: &mut Ui, s: &Stage, done: &Path) {
        let id = s.screen;
        section(ui, "書き出した物", None, |ui| {
            elided(ui, done.display().to_string());
            if wide(ui, "ブラウザーで試す").clicked() {
                self.try_web(done);
            }
            note(ui, "このPCの中だけで開きます。場面や表情を押して、ゲームと同じ動きを確かめられます。");
            ui.horizontal(|ui| {
                if button(ui, "フォルダを開く").clicked() {
                    crate::panels::open_folder(done);
                }
            });
            let f = file_name(done);
            let scene = self.tabs[self.cur].doc.cues(id).get(s.cue).map_or("待機".into(), |c| c.name.clone());
            note(ui, "ゲームの側に書く文です。詳しい使い方は、README.mdにあります。");
            ui.horizontal(|ui| {
                if button(ui, "JavaScriptをコピー").clicked() {
                    ui.ctx().copy_text(format!(
                        "import {{ load }} from \"./{f}/figure.js\";\n\nconst figure = await load(\"./{f}/\", document.querySelector(\"#figure\"));\nfigure.scene(\"{scene}\");\n"
                    ));
                    self.say("JavaScriptをコピーしました".into());
                }
                if button(ui, "Vueをコピー").clicked() {
                    ui.ctx().copy_text(format!("<LiveFigure src=\"/{f}/\" scene=\"{scene}\" />\n"));
                    self.say("Vueの書き方をコピーしました".into());
                }
            });
        });
    }

    /// 書き出した物を、ブラウザーで開く。
    pub fn try_web(&mut self, dir: &Path) {
        if self.serving.as_ref().is_none_or(|s| s.dir != dir) {
            match crate::serve::Serving::start(dir) {
                Ok(s) => self.serving = Some(s),
                Err(e) => return self.trouble("試し見を始められませんでした", e.to_string()),
            }
        }
        let Some(url) = self.serving.as_ref().map(|s| s.url()) else { return };
        match (self.browse)(&url) {
            Ok(()) => self.say("ブラウザーで開きました。このソフトを閉じると、試し見も終わります".into()),
            Err(_) => self.trouble("ブラウザーを開けませんでした", format!("ブラウザーに、次の場所を貼り付けると見られます。\n{url}")),
        }
    }

    fn export_web(&mut self, s: &mut Stage, dir: PathBuf) {
        let p = Arc::new(Progress::default());
        s.progress = Some(p.clone());
        let (doc, screen, name, opt, fonts) = (self.tabs[self.cur].doc.clone(), s.screen, self.web_name(s), self.set.web.clone(), self.fonts.clone());
        self.jobs.spawn(move || {
            let go = || gd_export::write_web(&doc, screen, &name, &dir, &opt, &fonts, &p);
            let result = catch_unwind(AssertUnwindSafe(go)).unwrap_or_else(|_| Err(Error("書き出しが途中で止まりました".into())));
            Msg::Figured { dir, result }
        });
    }
    pub fn figured(&mut self, dir: PathBuf, result: Result<WebMade, Error>) {
        let stopped = self.end_progress();
        match result {
            Ok(m) => {
                self.say(format!("Webのゲーム用に書き出しました（{:.1}MB）：{}", m.bytes as f64 / 1048576.0, dir.display()));
                self.toast.iter_mut().for_each(|t| t.folder = Some(dir.clone()));
                self.stage.iter_mut().for_each(|s| s.web_done = Some(dir.clone()));
                self.desk.iter_mut().for_each(|s| s.web_done = Some(dir.clone()));
            }
            Err(_) if stopped => self.say("書き出しをやめました".into()),
            Err(e) => self.trouble("書き出せませんでした", e.0),
        }
    }

    /// 下の帯に出す、書き出しのボタン。
    fn out_button(&mut self, ui: &mut Ui, s: &mut Stage) {
        if self.set.for_web {
            let dir = self.web_dir(s);
            let text = if dir.join("figure.json").exists() { "上書きして書き出す" } else { "Webのゲーム用に書き出す" };
            if ui.add_enabled_ui(s.progress.is_none(), |ui| primary(ui, text)).inner.clicked() {
                self.export_web(s, dir);
            }
            return;
        }
        let takes = self.chosen_takes(s);
        let dir = s.dir.clone().unwrap_or_else(|| self.motion_dir());
        let files = gd_export::motion_files(&self.motion_base(), &takes, self.set.motion.format);
        let over = files.iter().any(|f| dir.join(f).exists());
        let text = format!("{}{}つの動きを書き出す", if over { "上書きして" } else { "" }, takes.len());
        let on = !takes.is_empty() && s.progress.is_none();
        if ui.add_enabled_ui(on, |ui| primary(ui, &text)).inner.clicked() {
            self.export_motion(s, takes, dir);
        }
    }

    fn export_motion(&mut self, s: &mut Stage, takes: Vec<Take>, dir: PathBuf) {
        let p = Arc::new(Progress::default());
        s.progress = Some(p.clone());
        s.playing = false;
        let (doc, screen, base, opt, fonts) = (self.tabs[self.cur].doc.clone(), s.screen, self.motion_base(), self.set.motion.clone(), self.fonts.clone());
        self.jobs.spawn(move || {
            let go = || gd_export::write_motion(&doc, screen, &base, &takes, &dir, &opt, &fonts, &p);
            let result = catch_unwind(AssertUnwindSafe(go)).unwrap_or_else(|_| Err(Error("書き出しが途中で止まりました".into())));
            Msg::Moved { dir, result }
        });
    }
    pub fn moved(&mut self, dir: PathBuf, result: Result<usize, Error>) {
        let stopped = self.end_progress();
        match result {
            Ok(n) => {
                self.say(format!("動きを書き出しました（ファイル{n}個）：{}", dir.display()));
                self.toast.iter_mut().for_each(|t| t.folder = Some(dir.clone()));
            }
            Err(_) if stopped => self.say("書き出しをやめました".into()),
            Err(e) => self.dialog = Some(Dialog::Message { title: "書き出せませんでした".into(), text: e.0 }),
        }
    }
}

/// 下書きに入れるパーツ。
pub(crate) fn draft_parts(goal: Goal) -> Vec<Role> {
    Role::ALL
        .iter()
        .copied()
        .filter(|r| {
            r.need(goal) != Need::Free || matches!(r, Role::EyeShut | Role::Nose | Role::Mark | Role::HairSide) || goal == Goal::Bust && matches!(r, Role::Arm | Role::Swing)
        })
        .collect()
}

/// 下書きの大きさ。
pub(crate) const DRAFTS: [(&str, u32, u32); 3] = [("小さめ", 1000, 1200), ("ふつう", 2000, 2400), ("大きめ", 3000, 3600)];

impl Stage {
    /// 画面の左上から見た、顔の場所。
    fn head(&self, k: f32) -> Option<Pos2> {
        let p = self.puppet.as_ref()?;
        let s = k / p.scale as f32;
        Some(pos2(p.anchors.head.x as f32 * s, p.anchors.head.y as f32 * s))
    }
}

pub(crate) fn dot(ui: &mut Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(12.0, 18.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 5.0, c);
}

/// 役割の一覧。選ばれたら返す。
fn role_menu(ui: &mut Ui, now: Option<Role>) -> Option<Option<Role>> {
    let mut out = None;
    let mut group = "";
    for &r in Role::ALL {
        if r.group() != group {
            group = r.group();
            ui.add_space(3.0);
            ui.label(RichText::new(group).font(bold(11.5)).color(pal(ui).sub));
        }
        let b = ui.selectable_label(now == Some(r), r.name());
        if tip(b, Tip { name: r.name(), help: r.hint(), ..Default::default() }).clicked() {
            out = Some(Some(r));
        }
    }
    if now.is_some() {
        ui.separator();
        if ui.selectable_label(false, "決めない（フォルダに合わせる）").clicked() {
            out = Some(None);
        }
    }
    out
}

/// 動きのボタンを2列に並べる。
fn grid(ui: &mut Ui, list: &[(Pick, String, bool)], s: &mut Stage) {
    let p = pal(ui);
    let w = ((ui.available_width() - 6.0) / 2.0).floor();
    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
    for row in list.chunks(2) {
        ui.horizontal(|ui| {
            for (k, name, looped) in row {
                let on = s.pick == *k;
                let (r, res) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
                let bg = if on {
                    p.accbg
                } else if res.hovered() {
                    p.hover
                } else {
                    p.soft
                };
                ui.painter().rect_filled(r, 4.0, bg);
                let ink = if on { p.accink } else { p.ink };
                icon(ui.painter(), if *looped { "refresh" } else { "play" }, r.left_center() + vec2(16.0, 0.0), 14.0, ink);
                let q = ui.painter().with_clip_rect(r.shrink(4.0).intersect(ui.clip_rect()));
                q.text(r.left_center() + vec2(30.0, 0.0), Align2::LEFT_CENTER, name, font(12.5), ink);
                if named(res, ui, on, name).clicked() {
                    s.select(*k);
                }
            }
        });
    }
}
