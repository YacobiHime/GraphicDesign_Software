//! ファイルの読み書き。時間のかかることは別の場所で行い、画面を止めない。

use std::{
    collections::HashMap,
    fs::{self, File},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use eframe::egui::Context;
use gd_core::{
    kurbo::{Point, Vec2},
    *,
};
use gd_export::Format;
use gd_io::{EXTENSION, Error, Loaded, Picture, PsdFile, Refresh, Saver, Watcher, workspace};
use serde::{Deserialize, Serialize};

use crate::{
    App, Ask, Dialog,
    dialogs::Inspect,
    state::{Tab, Tool},
};

type Done<T> = Result<T, Error>;

pub enum Opened {
    Work(Loaded),
    Picture(Picture),
}

pub enum Msg {
    Read {
        files: Vec<(PathBuf, Done<Opened>)>,
        how: How,
        /// 絵を写した作業のフォルダと、写した物
        dir: Option<PathBuf>,
        brought: Vec<work::Material>,
    },
    /// 作業の記録を残し終えた
    WorkKept(Done<()>),
    Saved {
        uid: u64,
        path: PathBuf,
        result: Done<()>,
    },
    BackedUp,
    Exported {
        dir: PathBuf,
        result: Done<usize>,
        /// 中身が空で、書き出さなかった素材
        empty: Vec<String>,
        /// ほかに伝えること
        notes: Vec<String>,
    },
    Changed(PathBuf),
    Reread {
        path: PathBuf,
        picture: Option<Done<Picture>>,
        psd: Option<Done<PsdFile>>,
        asked: bool,
    },
    Split {
        uid: u64,
        id: Id,
        path: PathBuf,
        psd: Done<PsdFile>,
    },
    Inspected(Vec<String>),
    /// 見本帳に足す素材を読んだ
    Packs(Vec<crate::packs::Arrived>),
    /// 見本帳を残し終えた
    Kept(Result<(), gd_io::Error>),
    /// ひな形の保存が終わった
    Template {
        path: PathBuf,
        result: Done<()>,
    },
    Preview(PathBuf, Option<Picture>),
    /// 動く立ち絵の1コマなど
    Stage(Box<crate::motion::Back>),
    Cg(Box<crate::cg::Back>),
    Drafted {
        path: PathBuf,
        result: Done<()>,
    },
    /// まとめて加工が終わった
    Batched(crate::batch::Report),
    /// まとめて加工の見本
    Tried(u64, crate::batch::Tried),
    /// 手順を残し終えた
    StepsKept(Done<()>),
    Moved {
        dir: PathBuf,
        result: Done<usize>,
    },
    /// Webのゲーム用に書き出した
    Figured {
        dir: PathBuf,
        result: Done<gd_export::WebMade>,
    },
    /// 部品が思わぬ止まり方をした
    Crashed,
}

/// 読んだ物をどうするか。
#[derive(Clone, PartialEq)]
pub enum How {
    /// 新しく開く
    Open,
    /// 今の作品に置く（開いていなければ新しく開く）
    Place,
    /// 今の作品の、作業台のこの点に置く
    At { uid: u64, at: [f64; 2] },
    /// 今の作品の枠に、順番に入れる。枠より多い絵は、今の画面に置く
    Into { uid: u64, slots: Vec<Id> },
    /// 新しく開き、レイヤーを分けて、動く立ち絵の画面を出す
    Motion,
    /// 新しく開き、動くイベントCGの画面を出す。何枚も選んだ時は、奥から順に重ねる
    Scene,
    /// 自分のひな形から、新しい作品を作る
    Template(String),
    /// 前回の控えから戻す
    Restore(String),
    /// 新しい作業を始め、そのフォルダに写して開く
    Begin(Box<crate::hub::Fresh>),
}
impl How {
    /// 何枚もの絵を、1枚の動くCGの層として重ねるか。
    fn stacks(&self) -> bool {
        match self {
            How::Scene => true,
            How::Begin(f) => f.work.kind == work::Kind::Scene,
            _ => false,
        }
    }
}

/// 突然終わった時に備えた控え。
#[derive(Clone, Debug)]
pub struct Lost {
    pub file: PathBuf,
    pub name: String,
}
#[derive(Serialize, Deserialize)]
struct Label {
    name: String,
}

pub struct Jobs {
    ctx: Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    /// 保存は、頼まれた順に1つずつ行う
    writer: Sender<Box<dyn FnOnce() + Send>>,
    pub busy: usize,
    /// 終わっていない保存の数
    pub saving: usize,
    watcher: Watcher,
    watched: Vec<PathBuf>,
    /// 上書き保存された絵と、最後に気付いた時刻
    changed: HashMap<PathBuf, (Instant, bool)>,
    /// 絵を動かしている間などに届いた、差し替え待ちの物
    later: Vec<Msg>,
    savers: HashMap<u64, Saver>,
    backup: Option<Backup>,
}

struct Backup {
    dir: PathBuf,
    /// 使っている間は、他に起動したソフトがこの控えを触らない
    _lock: File,
    last: Instant,
}

impl Jobs {
    pub fn new(ctx: &Context, dir: Option<&Path>) -> (Self, Vec<Lost>) {
        let (tx, rx) = channel();
        let (writer, work) = channel::<Box<dyn FnOnce() + Send>>();
        thread::spawn(move || work.into_iter().for_each(|f| f()));
        let watcher = {
            let (tx, ctx) = (tx.clone(), ctx.clone());
            Watcher::new(move |p| {
                let _ = tx.send(Msg::Changed(p));
                ctx.request_repaint();
            })
        };
        let lost = dir.map(find_lost).unwrap_or_default();
        let backup = dir.and_then(|d| {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            let dir = d.join("backup").join(format!("{t}-{}", std::process::id()));
            fs::create_dir_all(&dir).ok()?;
            let lock = File::create(dir.join("lock")).ok()?;
            lock.try_lock().ok()?;
            Some(Backup { dir, _lock: lock, last: Instant::now() })
        });
        let j = Jobs { ctx: ctx.clone(), tx, rx, writer, busy: 0, saving: 0, watcher, watched: vec![], changed: HashMap::new(), later: vec![], savers: HashMap::new(), backup };
        (j, lost)
    }

    fn task(&self, f: impl FnOnce() -> Msg + Send + 'static) -> impl FnOnce() + Send + 'static {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        move || {
            let m = catch_unwind(AssertUnwindSafe(f)).unwrap_or(Msg::Crashed);
            let _ = tx.send(m);
            ctx.request_repaint();
        }
    }
    pub fn spawn(&mut self, f: impl FnOnce() -> Msg + Send + 'static) {
        self.busy += 1;
        thread::spawn(self.task(f));
    }
    pub fn context(&self) -> &Context {
        &self.ctx
    }
    /// 何度も頼む軽い仕事。忙しい印を出さない。
    pub fn quick(&mut self, f: impl FnOnce() -> Msg + Send + 'static) {
        thread::spawn(self.task(f));
    }
    pub fn write(&mut self, f: impl FnOnce() -> Msg + Send + 'static) {
        self.saving += 1;
        let _ = self.writer.send(Box::new(self.task(f)));
    }

    /// 差し替えた絵を、読み直す。
    pub fn look_again(&mut self, files: Vec<PathBuf>) {
        files.into_iter().for_each(|p| {
            self.changed.insert(p, (Instant::now(), false));
        });
        self.ctx.request_repaint();
    }

    /// 頼んだ保存が、すべて書き終わるまで待つ。
    pub fn flush(&self) {
        let (tx, rx) = channel();
        let _ = self.writer.send(Box::new(move || {
            let _ = tx.send(());
        }));
        let _ = rx.recv_timeout(Duration::from_secs(30));
    }
    /// 無事に終わった時は、控えを片付ける。
    pub fn finish(&mut self) {
        if let Some(b) = self.backup.take() {
            let dir = b.dir.clone();
            drop(b);
            let _ = fs::remove_dir_all(dir);
        }
    }
    fn backup_file(&self, uid: u64) -> Option<PathBuf> {
        Some(self.backup.as_ref()?.dir.join(format!("{uid}.{EXTENSION}")))
    }
}

/// 前回の起動が残した控え。まだ動いている別の起動の分は除く。
fn find_lost(dir: &Path) -> Vec<Lost> {
    let mut out = vec![];
    for d in fs::read_dir(dir.join("backup")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        if File::open(d.join("lock")).is_ok_and(|f| f.try_lock().is_err()) {
            continue;
        }
        let mut n = 0;
        for f in fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == EXTENSION)) {
            let name = fs::read(f.with_extension("json")).ok().and_then(|b| serde_json::from_slice::<Label>(&b).ok()).map_or("名前のない作品".into(), |l| l.name);
            out.push(Lost { file: f, name });
            n += 1;
        }
        if n == 0 {
            let _ = fs::remove_dir_all(&d);
        }
    }
    out
}
fn forget(file: &Path) {
    let _ = fs::remove_file(file.with_extension("json"));
    let _ = fs::remove_file(file);
    if let Some(d) = file.parent()
        && fs::read_dir(d).is_ok_and(|r| r.flatten().all(|e| e.file_name() == "lock"))
    {
        let _ = fs::remove_dir_all(d);
    }
}

fn is_work(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}
pub fn stem(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}
pub fn file_name(p: &Path) -> String {
    p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned()
}

/// 一覧に出す小さい絵。
pub fn small(scene: &gd_render::Scene) -> (u32, u32, Vec<u8>) {
    let mut level = 0;
    while scene.size_at(level).0.max(scene.size_at(level).1) > 480 {
        level += 1;
    }
    let (w, h) = scene.size_at(level);
    (w, h, scene.flatten_at(level))
}

/// 書き出す1枚。
pub struct Output {
    pub path: PathBuf,
    /// 何番目の画面か
    pub screen: usize,
    pub scene: gd_render::Scene,
    pub size: (u32, u32),
}

impl App {
    /// 毎回の描画の前に、終わった仕事を受け取る。
    pub fn receive(&mut self) {
        let free = self.is_free();
        let mut list: Vec<Msg> = if free { std::mem::take(&mut self.jobs.later) } else { vec![] };
        list.extend(self.jobs.rx.try_iter());
        for m in list {
            // 絵を動かしている途中で差し替えると、動かした分が消えてしまう
            if !free && matches!(m, Msg::Reread { .. } | Msg::Split { .. }) {
                self.jobs.later.push(m);
            } else {
                self.handle(m);
            }
        }
        // 続けて何度も届くので、落ち着いてから読む
        let ready: Vec<(PathBuf, bool)> = self.jobs.changed.iter().filter(|(_, (t, _))| t.elapsed() >= Duration::from_millis(400)).map(|(p, (_, a))| (p.clone(), *a)).collect();
        for (p, asked) in ready {
            self.jobs.changed.remove(&p);
            self.reread(p, asked);
        }
        if !self.jobs.changed.is_empty() {
            self.jobs.ctx.request_repaint_after(Duration::from_millis(100));
        }
        self.watch();
        self.back_up();
    }

    fn is_free(&self) -> bool {
        self.drag.is_none() && self.tab().is_none_or(|t| t.typing.is_none())
    }

    fn handle(&mut self, m: Msg) {
        match &m {
            Msg::Changed(_) | Msg::Saved { .. } | Msg::BackedUp | Msg::Kept(_) | Msg::Template { .. } | Msg::Stage(_) | Msg::Tried(..) | Msg::StepsKept(_) | Msg::WorkKept(_) => {}
            _ => self.jobs.busy = self.jobs.busy.saturating_sub(1),
        }
        if matches!(m, Msg::Saved { .. } | Msg::BackedUp | Msg::Kept(_) | Msg::Template { .. } | Msg::StepsKept(_) | Msg::WorkKept(_)) {
            self.jobs.saving = self.jobs.saving.saturating_sub(1);
        }
        match m {
            Msg::Changed(p) => drop(self.jobs.changed.insert(p, (Instant::now(), false))),
            Msg::BackedUp => {}
            Msg::Packs(files) => self.packs_arrived(files),
            Msg::Kept(Err(e)) => {
                self.say(format!("見本帳を残せませんでした。30秒ほど後に、もう一度試します。{}", e.0));
                self.retry = Some(self.time + 30.0);
            }
            Msg::Kept(Ok(())) => {
                let same = self.library == self.saved_library;
                if let Some(d) = self.dir.as_deref().filter(|_| same) {
                    self.library.slim(d);
                    self.saved_library = self.library.clone();
                }
            }
            Msg::Crashed => {
                // 保存の途中だったかもしれないので、保存済みとは言わない
                if std::mem::take(&mut self.jobs.saving) > 0 {
                    self.tabs.iter_mut().for_each(|t| t.history.mark_unsaved());
                }
                (self.quitting, self.closing) = (false, None);
                self.say("処理が途中で止まりました。もう一度試してください".into());
            }
            Msg::Read { files, how, dir, brought } => self.arrived(files, how, dir, brought),
            Msg::Saved { uid, path, result } => match result {
                Ok(()) => {
                    self.say(format!("保存しました：{}", file_name(&path)));
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.uid == uid)
                        && !t.is_modified()
                    {
                        t.restored.take().iter().for_each(|f| forget(f));
                        t.backed_up = None;
                        self.jobs.backup_file(uid).iter().for_each(|f| forget_one(f));
                    }
                }
                Err(e) => {
                    self.tabs.iter_mut().filter(|t| t.uid == uid).for_each(|t| t.history.mark_unsaved());
                    self.quitting = false;
                    self.closing = None;
                    self.dialog = Some(Dialog::Message { title: "保存できませんでした".into(), text: e.0 });
                }
            },
            Msg::Exported { dir, result, empty, notes } => match result {
                Ok(n) => {
                    let rest = if empty.is_empty() { String::new() } else { format!("（中身が空の「{}」は除きました）", empty.join("」「")) };
                    let notes: String = notes.iter().map(|n| format!("。{n}")).collect();
                    self.say(format!("{}枚を書き出しました{rest}：{}{notes}", n, dir.display()));
                    self.toast.iter_mut().for_each(|t| t.folder = Some(dir.clone()));
                }
                Err(e) => self.dialog = Some(Dialog::Message { title: "書き出せませんでした".into(), text: e.0 }),
            },
            Msg::Reread { path, picture, psd, asked } => self.replace_source(&path, picture, psd, asked),
            Msg::Split { uid, id, path, psd } => self.put_layers(uid, id, &path, psd),
            Msg::Inspected(lines) => {
                if let Some(Dialog::Inspect(i)) = &mut self.dialog {
                    (i.lines, i.busy) = (lines, false);
                }
            }
            Msg::Template { path, result } => match result {
                Ok(()) => {
                    self.previews.remove(&path);
                    self.say(format!("ひな形「{}」を保存しました。「新規作成」の「保存した物」から使えます", stem(&path)));
                }
                Err(e) => self.dialog = Some(Dialog::Message { title: "ひな形を保存できませんでした".into(), text: e.0 }),
            },
            Msg::Batched(r) => self.batched(r),
            Msg::Tried(k, r) => self.tried(k, r),
            Msg::StepsKept(Ok(())) | Msg::WorkKept(Ok(())) => {}
            Msg::WorkKept(Err(e)) => self.say(format!("作業の進み具合を残せませんでした。{}", e.0)),
            Msg::StepsKept(Err(e)) => self.dialog = Some(Dialog::Message { title: "手順を残せませんでした".into(), text: e.0 }),
            Msg::Stage(b) => self.stage_back(*b),
            Msg::Cg(b) => self.cg_back(*b),
            Msg::Drafted { path, result } => self.drafted(path, result),
            Msg::Moved { dir, result } => self.moved(dir, result),
            Msg::Figured { dir, result } => self.figured(dir, result),
            Msg::Preview(p, pic) => drop(self.previews.insert(p, crate::Preview::Ready(pic))),
        }
    }

    // ---- 開く・置く

    pub fn read_files(&mut self, paths: Vec<PathBuf>, how: How) {
        if paths.is_empty() {
            return;
        }
        let mut dir = self.job().map(|j| j.0.clone()).filter(|_| matches!(how, How::Place | How::At { .. } | How::Into { .. } | How::Motion | How::Scene));
        let mut paths = paths;
        if how.stacks() {
            paths.sort_by(|a, b| gd_core::depth_named(&stem(a)).unwrap_or(0.0).total_cmp(&gd_core::depth_named(&stem(b)).unwrap_or(0.0)));
        }
        self.jobs.spawn(move || {
            let mut how = how;
            let mut brought = vec![];
            let files = paths
                .into_iter()
                .map(|mut p| {
                    let r = if is_work(&p) {
                        gd_io::load(&p).map(Opened::Work)
                    } else if gd_io::is_picture(&p) {
                        gd_io::open_picture(&p).map(Opened::Picture)
                    } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sai2") || e.eq_ignore_ascii_case("sai")) {
                        Err(Error(format!("「{}」はそのままでは開けません。sai2の「ファイル」→「別名で保存」でPSDにしてから開いてください", file_name(&p))))
                    } else {
                        Err(Error(format!("「{}」は開けない種類のファイルです。PSD・PNG・JPEG・WebP・BMPの絵か、作品ファイルを選んでください", file_name(&p))))
                    };
                    let r = r.and_then(|o| {
                        if matches!(o, Opened::Work(_)) {
                            return Ok(o);
                        }
                        // 読めた絵があってから、作業のフォルダを作る
                        if let (How::Begin(f), None) = (&mut how, &dir) {
                            dir = Some(workspace::create(&f.base, &f.name, &mut f.work)?);
                        }
                        if let Some(d) = dir.as_ref().filter(|d| !p.starts_with(d)) {
                            let m = workspace::bring(d, &p)?;
                            p = workspace::material_file(d, &m);
                            brought.push(m);
                        }
                        Ok(o)
                    });
                    (p, r)
                })
                .collect();
            Msg::Read { files, how, dir, brought }
        });
    }

    fn arrived(&mut self, files: Vec<(PathBuf, Done<Opened>)>, how: How, dir: Option<PathBuf>, brought: Vec<work::Material>) {
        self.finish_typing();
        let mut fresh = vec![];
        if let (How::Begin(f), Some(d)) = (&how, &dir) {
            self.coach.works.insert(d.clone(), f.work.clone());
        }
        if let Some(d) = &dir {
            self.add_materials(d, brought);
        }
        let mut errors = vec![];
        let (mut psd, mut new, mut placed) = (None, false, false);
        let (stamps, mut nth) = (self.stamps_from(&how), 0);
        let first = if let How::Into { slots, .. } = &how { slots.first().copied() } else { None };
        let mut slots = match &how {
            How::Into { uid, slots } if self.tab().is_some_and(|t| t.uid == *uid) && !self.home => slots.clone(),
            _ => vec![],
        }
        .into_iter();
        for (path, r) in files {
            match r {
                Err(e) => errors.push(e.0),
                Ok(Opened::Work(l)) if matches!(how, How::Template(_)) => {
                    let How::Template(name) = &how else { continue };
                    self.open_doc(name, l.document);
                    self.say("ひな形から作りました。元のひな形は変わりません".into());
                }
                Ok(Opened::Work(l)) => {
                    if let Some(i) = self.tabs.iter().position(|t| t.path.as_deref() == Some(&path)) {
                        self.show_tab(i);
                        continue;
                    }
                    let restored = if let How::Restore(n) = &how { Some(n.clone()) } else { None };
                    let i = self.open_doc(&restored.clone().unwrap_or_else(|| stem(&path)), l.document);
                    let t = &mut self.tabs[i];
                    if restored.is_some() {
                        t.restored = Some(path.clone());
                        t.history.mark_unsaved();
                        self.lost.retain(|x| x.file != path);
                    } else {
                        t.path = Some(path.clone());
                        self.set.remember(&path);
                        self.link_work(i);
                        self.enter_work();
                    }
                    if !l.missing.is_empty() {
                        let names: Vec<String> = l.missing.iter().map(|p| file_name(p)).collect();
                        self.say(format!("元の絵が見つかりません（{}）。作品の中の写しで表示しています", names.join("、")));
                    }
                    // 閉じている間に描き直された絵も、開いた時に反映する
                    let t = &self.tabs[i];
                    for p in gd_io::sources(&t.doc).into_iter().filter(|p| p.exists()) {
                        self.jobs.changed.insert(p, (Instant::now(), false));
                    }
                }
                Ok(Opened::Picture(p)) => {
                    let name = stem(&path);
                    if how.stacks() && new {
                        self.put_picture(&file_name(&path), Some(path.clone()), p, true);
                        let t = &mut self.tabs[self.cur];
                        (t.history, t.first) = (History::new(), t.doc.clone());
                        t.sel.clear();
                        psd = None;
                        continue;
                    }
                    if matches!(how, How::Open | How::Motion | How::Scene | How::Begin(_)) || self.tabs.is_empty() || (self.home && !new) {
                        let i = self.open_doc(&name, Document::new(&name, p.width.clamp(1, 16384), p.height.clamp(1, 16384), None));
                        new = true;
                        fresh.push(self.tabs[i].uid);
                        if dir.is_none() {
                            self.set.remember(&path);
                        }
                        self.put_picture(&file_name(&path), Some(path.clone()), p, true);
                        // 開いて見ただけなら、閉じる時に保存を聞かない
                        self.tabs[i].history = History::new();
                        self.tabs[i].first = self.tabs[i].doc.clone();
                        self.tabs[i].sel.clear();
                    } else if let Some(slot) = slots.find(|&i| {
                        // 連動する枠には、もう同じ絵が入っている。続きの絵で入れ替えない
                        let t = &self.tabs[self.cur];
                        t.doc.layer(i).is_some_and(|l| l.slot().is_some()) && (Some(i) == first || !t.slot_is_full(i))
                    }) {
                        let source = Some(Source { path: path.clone(), layer: None });
                        self.put_in_slot(slot, Asset { name: file_name(&path), width: p.width, height: p.height, cut: None, warp: None, origin: [0, 0], source, pixels: p.pixels });
                        continue;
                    } else if let Some(&s) = stamps.get(nth) {
                        nth += 1;
                        self.put_stamp(s, &file_name(&path), Some(path.clone()), p);
                    } else {
                        if let How::At { at, .. } = &how
                            && let Some(s) = self.tabs[self.cur].screen_at(Point::new(at[0], at[1]))
                        {
                            self.tabs[self.cur].screen = s;
                            self.tabs[self.cur].sel.clear();
                        }
                        self.put_picture(&file_name(&path), Some(path.clone()), p, false);
                        if let How::At { at, .. } = &how {
                            // 何枚も落とした時は、少しずつずらす
                            let by = nth as f64 * 40.0;
                            nth += 1;
                            self.move_to(Point::new(at[0] + by, at[1] + by));
                        }
                    }
                    placed |= !new;
                    if gd_io::is_picture(&path) && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("psd") || e.eq_ignore_ascii_case("psb")) {
                        psd = Some(self.tabs[self.cur].doc.next_id - 1);
                    }
                }
            }
        }
        if let Some(d) = &dir {
            for uid in &fresh {
                if let Some(i) = self.tabs.iter().position(|t| t.uid == *uid) {
                    self.adopt(d, i);
                }
            }
            if let Some(i) = self.tabs.iter().position(|t| Some(&t.uid) == fresh.first()) {
                self.show_tab(i);
            }
        }
        let puppet = self.job().is_some_and(|j| j.1.kind == work::Kind::Puppet);
        if (how == How::Motion || puppet && matches!(how, How::Begin(_))) && (new || errors.is_empty()) {
            self.open_stage();
            if let Some(id) = psd.take() {
                self.tabs[self.cur].select(vec![id]);
                self.split_selected();
            }
            return;
        }
        if how.stacks() && (new || errors.is_empty()) {
            self.open_cg();
            let only = self.tabs[self.cur].doc.screens[0].layers.len() == 1;
            if let Some(id) = psd.take().filter(|_| only) {
                self.tabs[self.cur].select(vec![id]);
                self.split_selected();
            }
            return;
        }
        // 案内のボタンは、最後に置いて選ばれている絵に効く
        let plain = placed && self.has_plain_back();
        if let Some(id) = psd {
            self.say("絵を置きました。描き直してsai2で上書き保存すると、ここにも反映されます".into());
            if let Some(t) = &mut self.toast {
                t.split = Some(id);
            }
            let on = self.selected_now();
            if plain && let Some(t) = &mut self.toast {
                t.action = Some(("背景を透明にする".into(), crate::Cmd::ClearBack));
                t.on = on;
            }
        } else if plain {
            self.say_with("絵を置きました。1色の背景は、透明にできます".into(), "背景を透明にする", crate::Cmd::ClearBack);
        } else if new {
            self.say("絵を開きました。左の「文字」を選んで、文字を置きたい場所をクリックしてください".into());
        }
        if !errors.is_empty() {
            self.dialog = Some(Dialog::Message { title: "開けないファイルがありました".into(), text: errors.join("\n\n") });
        }
    }

    pub fn open_doc(&mut self, name: &str, doc: Document) -> usize {
        self.finish_typing();
        self.next_uid += 1;
        self.first_color(doc.screens.first().and_then(|s| s.background));
        self.tabs.push(Tab::new(self.next_uid, name, doc, self.fonts.clone()));
        self.show_tab(self.tabs.len() - 1);
        self.cur
    }
    pub fn show_tab(&mut self, i: usize) {
        self.finish_typing();
        self.settle_cut();
        (self.cur, self.home, self.drag, self.hover) = (i, false, None, None);
    }

    /// 絵を今の作品に置く。画面からはみ出すなら、収まる大きさにする。
    fn put_picture(&mut self, name: &str, source: Option<PathBuf>, p: Picture, whole: bool) {
        let t = &mut self.tabs[self.cur];
        let Some(s) = t.doc.screen(t.screen) else { return };
        let (sw, sh, w, h) = (s.width as f64, s.height as f64, p.width as f64, p.height as f64);
        let k = (sw / w).min(sh / h).min(1.0);
        let at = if whole { Point::ZERO } else { Point::new(((sw - w * k) / 2.0).round(), ((sh - h * k) / 2.0).round()) };
        let asset = Asset {
            name: name.into(),
            width: p.width,
            height: p.height,
            cut: None,
            warp: None,
            origin: [0, 0],
            source: source.map(|path| Source { path, layer: None }),
            pixels: p.pixels,
        };
        let a = t.doc.new_id();
        t.doc.assets.insert(a, Arc::new(asset));
        t.add("絵を配置", Content::Image { asset: a, nine: None }, |l| {
            l.xf = Xf { sx: k, sy: k, ..Xf::at(at.x, at.y) };
        });
        self.tool = Tool::Select;
        self.home = false;
    }
    /// 置いたばかりの絵の真ん中を、作業台の点`to`に合わせる。
    fn move_to(&mut self, to: Point) {
        let t = &mut self.tabs[self.cur];
        let Some(q) = t.sel.clone().first().and_then(|&i| Some((i, t.quad(&[i])?))) else { return };
        let (id, c) = (q.0, q.1[0].midpoint(q.1[2]));
        if t.doc.screen(t.screen).is_some_and(|s| s.rect().contains(to)) {
            t.doc.layer_mut(id).into_iter().for_each(|l| l.translate((to - c).round()));
        }
    }
    /// 絵を1枚ずつ入れるスタンプの画面。今の画面から順に、まだ絵のない画面。
    fn stamps_from(&self, how: &How) -> Vec<Id> {
        let Some(t) = self.tab().filter(|_| !self.home) else { return vec![] };
        let from = match how {
            How::Place => t.screen,
            How::At { at, .. } => t.screen_at(Point::new(at[0], at[1])).unwrap_or(t.screen),
            _ => return vec![],
        };
        let Some(i) = t.doc.screens.iter().position(|s| s.id == from && s.stamp) else { return vec![] };
        let bare = |s: &Screen| {
            let mut any = false;
            s.layers.iter().for_each(|l| l.visit(&mut |l| any |= matches!(l.content, Content::Image { .. })));
            !any
        };
        t.doc.screens[i..].iter().filter(|s| s.stamp && (s.id == from || bare(s))).map(|s| s.id).collect()
    }
    /// スタンプの画面に、余白を空けて、文字の下に絵を入れる。
    fn put_stamp(&mut self, screen: Id, name: &str, source: Option<PathBuf>, p: Picture) {
        let t = &mut self.tabs[self.cur];
        let Some(s) = t.doc.screen(screen) else { return };
        let gap = if s.width > 240 { 20.0 } else { 0.0 };
        let (sw, sh, w, h) = (s.width as f64, s.height as f64, p.width as f64, p.height as f64);
        let k = ((sw - gap) / w).min((sh - gap) / h);
        let asset = Asset {
            name: name.into(),
            width: p.width,
            height: p.height,
            cut: None,
            warp: None,
            origin: [0, 0],
            source: source.map(|path| Source { path, layer: None }),
            pixels: p.pixels,
        };
        let mut id = 0;
        t.edit("スタンプに絵を入れる", None, |d| {
            let a = d.new_id();
            d.assets.insert(a, Arc::new(asset));
            id = d.new_id();
            let mut l = Layer::new(id, Content::Image { asset: a, nine: None });
            l.xf = Xf { sx: k, sy: k, ..Xf::at(((sw - w * k) / 2.0).round(), ((sh - h * k) / 2.0).round()) };
            d.insert(Place { screen, parent: None, index: 0 }, l);
        });
        t.inside = None;
        t.select(vec![id]);
        self.tool = Tool::Select;
    }
    pub fn place_picture(&mut self, name: &str, source: Option<PathBuf>, w: u32, h: u32, pixels: Arc<Vec<u8>>) {
        if w == 0 || h == 0 || pixels.len() != w as usize * h as usize * 4 {
            return;
        }
        if let Some(slot) = self.slot_to_fill(false) {
            return self.put_in_slot(
                slot,
                Asset { name: name.into(), width: w, height: h, cut: None, warp: None, origin: [0, 0], source: source.map(|path| Source { path, layer: None }), pixels },
            );
        }
        self.put_picture(name, source, Picture { width: w, height: h, pixels }, false);
        if self.has_plain_back() {
            self.say_with("絵を貼り付けました。1色の背景は、透明にできます".into(), "背景を透明にする", crate::Cmd::ClearBack);
        } else {
            self.say("絵を貼り付けました".into());
        }
    }

    // ---- sai2とのつながり

    pub fn source_of_selected(&self) -> Option<PathBuf> {
        self.source_of(self.tab()?.one()?)
    }

    pub fn open_in_sai(&mut self) {
        if let Some(p) = self.source_of_selected() {
            self.sai_open(p);
        }
    }
    pub fn sai_open(&mut self, p: PathBuf) {
        if !p.exists() {
            return self.say(format!("元のファイルが見つかりません：{}", p.display()));
        }
        let Some(sai) = self.set.sai.clone().filter(|s| s.exists()).or_else(find_sai) else {
            self.say("sai2の場所が分かりません。sai2.exeを選んでください".into());
            return self.ask = Some(Ask::Sai { then: Some(p) });
        };
        self.set.sai = Some(sai.clone());
        self.launch(&sai, &p);
    }
    pub fn launch(&mut self, sai: &Path, file: &Path) {
        match std::process::Command::new(sai).arg(file).spawn() {
            Ok(_) => self.say("sai2で開きました。描き直して上書き保存すると、ここにも反映されます".into()),
            Err(e) => {
                self.set.sai = None;
                self.dialog = Some(Dialog::Message { title: "sai2を起動できませんでした".into(), text: format!("{}\n{e}", sai.display()) });
            }
        }
    }

    pub fn reload_selected(&mut self) {
        if let Some(p) = self.source_of_selected() {
            self.jobs.changed.remove(&p);
            self.reread(p, true);
        }
    }

    /// 1枚の絵として置いた物と、レイヤーを分けて置いた物の、両方に必要な分だけ読む。
    fn reread(&mut self, path: PathBuf, asked: bool) {
        let (mut flat, mut layers) = (false, false);
        for t in &self.tabs {
            flat |= t.doc.assets.values().any(|a| a.source.as_ref().is_some_and(|s| s.path == path && s.layer.is_none()));
            t.doc.screens.iter().for_each(|s| s.layers.iter().for_each(|l| l.visit(&mut |l| layers |= matches!(&l.content, Content::Folder(f) if f.psd.as_ref() == Some(&path)))));
        }
        if flat || layers {
            self.jobs.spawn(move || {
                let picture = flat.then(|| gd_io::open_picture(&path));
                let psd = layers.then(|| gd_io::open_psd(&path));
                Msg::Reread { path, picture, psd, asked }
            });
        }
    }

    fn replace_source(&mut self, path: &Path, picture: Option<Done<Picture>>, psd: Option<Done<PsdFile>>, asked: bool) {
        let mut text = None;
        for t in &mut self.tabs {
            let before = t.doc.clone();
            let mut sum = Refresh::default();
            let parts = [
                picture.as_ref().map(|r| r.as_ref().map(|p| Refresh::picture(&mut t.doc, path, p))),
                psd.as_ref().map(|r| r.as_ref().map(|p| Refresh::layers(&mut t.doc, path, p))),
            ];
            for r in parts.into_iter().flatten() {
                match r {
                    Ok(r) => {
                        sum.updated += r.updated;
                        sum.added.extend(r.added);
                        sum.removed.extend(r.removed);
                        sum.kept += r.kept;
                    }
                    Err(e) => text = Some(e.0.clone()),
                }
            }
            if t.doc != before {
                t.doc.match_twins();
                guess_all(&mut t.doc);
                t.history.record(&before, "元の絵の更新", None);
                t.tidy();
                let mut s = format!("「{}」の変更を反映しました", file_name(path));
                if !sum.added.is_empty() {
                    s += &format!("　増えたレイヤー：{}", sum.added.join("、"));
                }
                if !sum.removed.is_empty() {
                    s += &format!("　なくなったレイヤー：{}", sum.removed.join("、"));
                }
                if sum.kept > 0 {
                    s += &format!("　クリックで消した所のうち{}か所は、別の色になったので消していません。残っていたら、もう一度クリックしてください", sum.kept);
                }
                text = Some(s);
            }
        }
        if asked && text.is_none() {
            text = Some("元の絵は変わっていませんでした".into());
        }
        text.into_iter().for_each(|s| self.say(s));
    }

    pub fn split_selected(&mut self) {
        let (Some(path), Some(t)) = (self.source_of_selected(), self.tab()) else { return };
        let (uid, id) = (t.uid, t.sel[0]);
        self.say("レイヤーを読み込んでいます…".into());
        self.jobs.spawn(move || Msg::Split { uid, id, psd: gd_io::open_psd(&path), path });
    }

    /// 1枚の絵として置いた物を、レイヤーを分けたフォルダに入れ替える。
    fn put_layers(&mut self, uid: u64, id: Id, path: &Path, psd: Done<PsdFile>) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.uid == uid) else { return };
        let psd = match psd {
            Ok(p) => p,
            Err(e) => return self.dialog = Some(Dialog::Message { title: "レイヤーを分けられませんでした".into(), text: e.0 }),
        };
        let (Some(old), Some(at)) = (t.doc.layer(id).cloned(), t.doc.place(id)) else { return };
        let mut new = 0;
        t.edit("PSDのレイヤーを分ける", None, |d| {
            let mut f = psd.to_folder(d, path);
            let xf = old.xf;
            f.transform(Point::ZERO, (xf.sx * xf.sy).abs().sqrt(), xf.rot);
            f.translate(Vec2::new(xf.x, xf.y));
            (f.opacity, f.visible, f.clip, f.locked) = (old.opacity, old.visible, old.clip, old.locked);
            new = f.id;
            d.remove(id);
            d.insert(at, f);
            guess_all(d);
        });
        // 分ける前の絵には、分けた後のレイヤーがない。ここからの操作を手順にする
        t.first = t.doc.clone();
        t.select(vec![new]);
        self.stage_split(uid);
        let mut s = format!(
            "{}枚のレイヤーに分けました。{}",
            psd.layer_count(),
            if self.stage_on() {
                "名前から役割を決めたので、確かめてください"
            } else if self.cg_on() {
                "名前から奥行きを決めたので、確かめてください"
            } else {
                "レイヤーの間に文字を挟めます"
            }
        );
        if !psd.notes.is_empty() {
            s = format!("レイヤーに分けました。{}", psd.notes.join("。"));
        }
        self.say(s);
    }

    /// 開いている作品の元の絵を見張る。
    fn watch(&mut self) {
        let mut list: Vec<PathBuf> = self.tabs.iter().flat_map(|t| gd_io::sources(&t.doc)).collect();
        list.sort();
        list.dedup();
        if list != self.jobs.watched {
            self.jobs.watched.clone_from(&list);
            self.jobs.watcher.set(list);
        }
    }

    // ---- 保存

    pub fn save(&mut self, i: usize, to: Option<PathBuf>) {
        if i == self.cur {
            self.finish_typing();
        }
        let Some(t) = self.tabs.get_mut(i) else { return };
        let Some(path) = to.or_else(|| t.path.clone()) else {
            return self.ask = Some(Ask::SaveAs { uid: t.uid });
        };
        let path = if is_work(&path) { path } else { PathBuf::from(format!("{}.{EXTENSION}", path.display())) };
        t.name = stem(&path);
        t.path = Some(path.clone());
        self.link_work(i);
        let t = &mut self.tabs[i];
        t.history.mark_saved();
        t.refresh();
        let (uid, doc, scene) = (t.uid, t.doc.clone(), t.scenes.first().map(|s| s.1.clone()));
        let saver = self.jobs.savers.entry(uid).or_default().clone();
        self.previews.remove(&path);
        self.set.remember(&path);
        // 保存する前に選んだ書き出し先も、次に開いた時まで覚えておく
        if let Some(d) = self.tabs.get(i).and_then(|t| t.game_dir.clone()) {
            self.set.remember_game_dir(&path, d);
        }
        self.jobs.write(move || {
            let p = scene.as_ref().map(small);
            let result = saver.save(&doc, &path, p.as_ref().map(|(w, h, px)| (*w, *h, &px[..])));
            Msg::Saved { uid, path, result }
        });
    }

    /// 数分ごとに、保存していない作品を控える。
    fn back_up(&mut self) {
        let every = Duration::from_secs(self.set.backup_minutes.max(1) as u64 * 60);
        let Some(b) = &mut self.jobs.backup else { return };
        if b.last.elapsed() < every {
            return self.jobs.ctx.request_repaint_after(every);
        }
        b.last = Instant::now();
        self.back_up_now();
    }
    pub fn back_up_now(&mut self) {
        for i in 0..self.tabs.len() {
            let t = &mut self.tabs[i];
            if !t.is_modified() || t.backed_up.as_ref() == Some(&t.doc) {
                continue;
            }
            t.backed_up = Some(t.doc.clone());
            t.refresh();
            let (uid, doc, name, scene) = (t.uid, t.doc.clone(), t.name.clone(), t.scenes.first().map(|s| s.1.clone()));
            let Some(file) = self.jobs.backup_file(uid) else { return };
            let saver = self.jobs.savers.entry(uid).or_default().clone();
            self.jobs.write(move || {
                let _ = fs::write(file.with_extension("json"), serde_json::to_vec(&Label { name }).unwrap_or_default());
                let p = scene.as_ref().map(small);
                let _ = saver.save(&doc, &file, p.as_ref().map(|(w, h, px)| (*w, *h, &px[..])));
                Msg::BackedUp
            });
        }
    }

    pub fn drop_tab(&mut self, i: usize) {
        self.typing_before = None;
        let t = self.tabs.remove(i);
        // 「保存しない」を選んだ作品の控えは、もう要らない
        t.restored.iter().for_each(|f| forget(f));
        self.jobs.backup_file(t.uid).iter().for_each(|f| forget_one(f));
        self.jobs.savers.remove(&t.uid);
        (self.drag, self.hover) = (None, None);
        if self.cur > i || self.cur >= self.tabs.len() {
            self.cur = self.cur.saturating_sub(1);
        }
        self.home |= self.tabs.is_empty();
        self.forget_works();
    }
    /// 作業の記録を、次に開いた時に読み直す。
    fn forget_works(&mut self) {
        let used: Vec<_> = self.tabs.iter().filter_map(|t| t.work.clone()).collect();
        self.coach.works.retain(|d, _| used.contains(d));
    }
    pub fn forget_lost(&mut self) {
        self.lost.drain(..).for_each(|l| forget(&l.file));
    }

    // ---- 書き出し

    pub fn export(&mut self, list: Vec<Output>, format: Format) {
        let Some(dir) = list.first().and_then(|o| o.path.parent()).map(Path::to_owned) else { return };
        let Some(doc) = self.tab().map(|t| t.doc.clone()) else { return };
        let fonts = self.fonts.clone();
        self.say("書き出しています…".into());
        self.jobs.spawn(move || {
            let mut notes = vec![];
            let mut go = || {
                fs::create_dir_all(&dir).map_err(|e| Error(format!("フォルダ「{}」を使えませんでした。{e}", dir.display())))?;
                for o in &list {
                    for n in gd_export::write_screen(&doc, o.screen, &o.scene, &o.path, Some(o.size), format, &fonts)? {
                        if !notes.contains(&n) {
                            notes.push(n);
                        }
                    }
                }
                Ok(list.len())
            };
            let result = go();
            Msg::Exported { dir, result, empty: vec![], notes }
        });
    }
    pub fn export_selected(&mut self, path: PathBuf) {
        let Some(t) = self.tab() else { return };
        let Some((doc, mut r, _)) = crate::commands::only(t, &t.sel) else { return };
        let path = if path.extension().is_some() { path } else { path.with_extension("png") };
        let dir = path.parent().unwrap_or(Path::new("")).to_owned();
        let fonts = self.fonts.clone();
        self.jobs.spawn(move || {
            let scene = r.scenes(&doc).remove(0);
            let done = gd_export::write_screen(&doc, 0, &scene, &path, None, Format::of(&path), &fonts);
            let notes = done.as_ref().cloned().unwrap_or_default();
            Msg::Exported { dir, result: done.map(|_| 1), empty: vec![], notes }
        });
    }

    // ---- 見本と確認

    pub fn preview(&mut self, p: &Path) {
        if self.previews.contains_key(p) {
            return;
        }
        self.previews.insert(p.to_owned(), crate::Preview::Loading);
        let p = p.to_owned();
        self.jobs.spawn(move || {
            let pic = if is_work(&p) { gd_io::preview(&p) } else { gd_io::open_picture(&p).ok() };
            let pic = pic.map(|x| {
                let k = (320.0 / x.width.max(x.height) as f64).min(1.0);
                let size = |v: u32| ((v as f64 * k) as u32).max(1);
                let (w, h) = (size(x.width), size(x.height));
                let r = gd_render::Raster::shared(x.width, x.height, x.pixels);
                Picture { width: w, height: h, pixels: Arc::new(r.thumbnail(w, h)) }
            });
            Msg::Preview(p, pic)
        });
    }

    pub fn inspect(&mut self, path: PathBuf) {
        if let Some(Dialog::Inspect(i)) = &mut self.dialog {
            *i = Inspect { busy: true, lines: vec![], ..std::mem::take(i) };
        }
        let fonts = self.fonts.clone();
        self.jobs.spawn(move || {
            let mut out = vec![format!("ファイル：{}", file_name(&path))];
            let start = Instant::now();
            match gd_io::open_psd(&path) {
                Err(e) => out.push(format!("結果：読めませんでした。{}", e.0)),
                Ok(p) => {
                    out.push(format!("大きさ：{}×{}　レイヤー：{}枚　読み込み：{:.1}秒", p.width, p.height, p.layer_count(), start.elapsed().as_secs_f32()));
                    out.push(format!("完成画像：{}", if p.merged.is_some() { "入っています" } else { "入っていません" }));
                    match p.check(&fonts) {
                        Some(c) if c.looks_same() => out.push(format!("重ね直した結果：完成画像と同じ見た目です（差の平均 {:.3}、違う画素 {:.3}%）", c.mean, c.percent)),
                        Some(c) => out.push(format!("重ね直した結果：完成画像と違う所があります（差の平均 {:.3}、違う画素 {:.3}%）", c.mean, c.percent)),
                        None => out.push("重ね直した結果：比べる完成画像がありません".into()),
                    }
                    let mut modes: Vec<&str> = vec![];
                    fn go(l: &[gd_io::PsdLayer], out: &mut Vec<&'static str>) {
                        for l in l {
                            out.push(l.blend.name());
                            if let gd_io::Kind::Folder { children, .. } = &l.kind {
                                go(children, out);
                            }
                        }
                    }
                    go(&p.layers, &mut modes);
                    modes.sort_unstable();
                    modes.dedup();
                    out.push(format!("使われている合成モード：{}", modes.join("、")));
                    out.extend(p.notes.iter().map(|n| format!("注意：{n}")));
                }
            }
            Msg::Inspected(out)
        });
    }
}

/// 動く立ち絵の画面に増えたレイヤーに、名前から役割を付ける。
fn guess_all(d: &mut Document) {
    let ids: Vec<Id> = d.screens.iter().filter(|s| s.motion.is_some()).map(|s| s.id).collect();
    for i in ids {
        d.guess_roles(i);
    }
    let ids: Vec<Id> = d.screens.iter().filter(|s| s.cg.is_some()).map(|s| s.id).collect();
    for i in ids {
        d.guess_depths(i);
    }
}

fn forget_one(file: &Path) {
    let _ = fs::remove_file(file.with_extension("json"));
    let _ = fs::remove_file(file);
}

/// よくある場所から、sai2.exeを探す。
pub fn find_sai() -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = vec!["C:\\".into(), "D:\\".into()];
    roots.extend(["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].iter().filter_map(std::env::var_os).map(PathBuf::from));
    if let Some(h) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        roots.extend(["Desktop", "Downloads", "Documents", "OneDrive\\Desktop", "OneDrive\\デスクトップ"].iter().map(|d| h.join(d)));
    }
    let look = |d: &Path| {
        fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().to_lowercase().contains("sai"))
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect::<Vec<_>>()
    };
    roots.iter().flat_map(|r| look(r)).flat_map(|d| look(&d).into_iter().chain([d])).map(|d| d.join("sai2.exe")).find(|p| p.is_file())
}
