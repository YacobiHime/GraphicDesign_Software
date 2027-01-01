//! まとめて加工。1枚の絵にしたことを手順にして、ほかの絵にも同じことをする。

use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use eframe::egui::{self, Color32, ColorImage, Rect, RichText, ScrollArea, Sense, TextureHandle, TextureOptions, Ui, pos2, vec2};
use gd_core::*;
use gd_export::Format;
use gd_io::{EXTENSION, Error};
use gd_render::Renderer;
use gd_text::Fonts;
use serde::{Deserialize, Serialize};

use crate::{
    App, Ask, Dialog,
    jobs::{Msg, file_name, stem},
    state::Tab,
    theme::{bold, checker, pal},
    widgets::*,
};

const WARN: Color32 = Color32::from_rgb(230, 150, 60);
/// 一度に加工する枚数。大きな絵でもメモリーを使い切らないよう、少なくする
const HANDS: usize = 2;
const PICTURES: [&str; 7] = ["psd", "psb", "png", "jpg", "jpeg", "webp", "bmp"];

/// 手順の取り出し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    /// 絵を開いてからしたこと
    Opened,
    /// 記録を始めてからしたこと
    Record,
    /// 作品の全部
    Whole,
    /// 最初からある手順
    Stock(usize),
    /// 残した手順
    Kept(u64),
    /// まだ選んでいない
    Nothing,
}

/// 書き出し方。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BatchSet {
    pub format: Format,
    pub long_side: Option<u32>,
    /// 編集できる作品も残す
    pub work: bool,
}
impl Default for BatchSet {
    fn default() -> Self {
        BatchSet { format: Format::Png, long_side: None, work: false }
    }
}

/// 記録を始めた時の作品。
pub struct Record {
    pub uid: u64,
    doc: Document,
    sel: Vec<Id>,
    /// 最後に数えた時の履歴の位置と、手順の数
    count: Option<(usize, Id, usize)>,
}

pub struct Batch {
    /// 0:この作品から 1:用意した物 2:残した物
    page: usize,
    pub from: From,
    pub steps: Option<Steps>,
    left: Vec<&'static str>,
    pub files: Vec<PathBuf>,
    cur: usize,
    pub dir: Option<PathBuf>,
    name: String,
    /// 見本。作った時の条件と、前・後の絵
    pic: Option<(u64, Result<[TextureHandle; 2], String>)>,
    wait: Option<u64>,
    /// もう一度押すと消す、残した手順
    sure: Option<u64>,
    run: Option<Arc<Run>>,
    pub done: Option<Report>,
}

/// 進み具合。別の場所で進む仕事と分け合う。
#[derive(Default)]
pub struct Run {
    total: usize,
    done: AtomicUsize,
    stop: AtomicBool,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub dir: PathBuf,
    pub made: usize,
    pub stopped: bool,
    /// できなかった絵と、その理由
    pub failed: Vec<(String, String)>,
    /// 仕上がりを確かめてほしい絵
    pub notes: Vec<(String, String)>,
}

/// 1枚の見本。
pub type Tried = Result<[(u32, u32, Vec<u8>); 2], String>;

impl Batch {
    fn new() -> Self {
        Batch {
            page: 0,
            from: From::Nothing,
            steps: None,
            left: vec![],
            files: vec![],
            cur: 0,
            dir: None,
            name: String::new(),
            pic: None,
            wait: None,
            sure: None,
            run: None,
            done: None,
        }
    }
    pub fn is_running(&self) -> bool {
        self.run.is_some()
    }
    /// 今の手順と絵での見本ができているか。
    pub fn has_sample(&self) -> bool {
        self.key().is_some_and(|k| self.pic.as_ref().is_some_and(|p| p.0 == k && p.1.is_ok()))
    }
    fn key(&self) -> Option<u64> {
        let (s, f) = (self.steps.as_ref()?, self.files.get(self.cur)?);
        let mut h = DefaultHasher::new();
        f.hash(&mut h);
        serde_json::to_string(s).ok()?.hash(&mut h);
        // 書き換えた文字は、手順の外に持つ
        (0..s.list.len()).filter_map(|i| s.words(i)).for_each(|w| w.hash(&mut h));
        Some(h.finish())
    }
    /// 書き出す場所。決めていなければ、元の絵の隣に専用のフォルダを作る。
    pub fn out_dir(&self) -> PathBuf {
        self.dir.clone().unwrap_or_else(|| {
            let near = self.files.first().and_then(|p| p.parent()).map(Path::to_owned);
            near.or_else(crate::dialogs::pictures_dir).unwrap_or_default().join("加工した絵")
        })
    }
    /// 1枚ごとの、書き出すファイル。元の絵や、ほかの1枚を上書きしない名前にする。
    pub fn outputs(&self, set: &BatchSet) -> Vec<PathBuf> {
        let (dir, ext) = (self.out_dir(), set.format.extension());
        let same = |a: &Path, b: &Path| a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase();
        let mut out: Vec<PathBuf> = vec![];
        for f in &self.files {
            let base = gd_export::safe_name(&stem(f), "画像");
            let free = |p: &PathBuf| {
                let work = p.with_extension(EXTENSION);
                !self.files.iter().any(|s| same(s, p) || (set.work && same(s, &work))) && !out.iter().any(|o| same(&o.with_extension(""), &p.with_extension("")))
            };
            let name = |n: usize| dir.join(if n == 1 { format!("{base}.{ext}") } else { format!("{base}_{n}.{ext}") });
            let p = (1..).map(name).find(free).unwrap_or_default();
            out.push(p);
        }
        out
    }
    fn add_files(&mut self, list: Vec<PathBuf>) -> usize {
        let mut skipped = 0;
        for p in list {
            let ok = gd_io::is_picture(&p) || p.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
            if !ok {
                skipped += 1;
            } else if !self.files.contains(&p) {
                self.files.push(p);
            }
        }
        self.done = None;
        skipped
    }
}

/// 手順の相手になる物。1つだけ置いた物か、一番大きい絵。
fn subject(d: &Document, screen: Id) -> Option<Id> {
    match &d.screen(screen)?.layers[..] {
        [l] => Some(l.id),
        _ => d.main_picture(screen),
    }
}

/// 1枚を開いて、手順を当てる。前と後の作品を返す。
fn apply(s: &Steps, file: &Path, fonts: &Arc<Fonts>) -> Result<(Document, Document, Renderer, Vec<String>), Error> {
    let name = stem(file);
    let is = |e: &[&str]| file.extension().is_some_and(|x| e.iter().any(|e| x.eq_ignore_ascii_case(e)));
    let side = |v: u32| v.clamp(1, 16384);
    let mut doc = if is(&[EXTENSION]) {
        gd_io::load(file)?.document
    } else if s.split && is(&["psd", "psb"]) {
        let p = gd_io::open_psd(file)?;
        let mut d = Document::new(&name, side(p.width), side(p.height), None);
        let f = p.to_folder(&mut d, file);
        d.screens[0].layers.push(f);
        d
    } else {
        let p = gd_io::open_picture(file)?;
        let mut d = Document::new(&name, side(p.width), side(p.height), None);
        let (a, l) = (d.new_id(), d.new_id());
        let source = Some(Source { path: file.to_owned(), layer: None });
        d.assets.insert(a, Arc::new(Asset { name: file_name(file), width: p.width, height: p.height, cut: None, warp: None, origin: [0, 0], source, pixels: p.pixels }));
        d.screens[0].layers.push(Layer::new(l, Content::Image { asset: a, nine: None }));
        d
    };
    let before = doc.clone();
    let screen = doc.screens[0].id;
    let mut r = Renderer::new(fonts.clone());
    let picked: Vec<Id> = subject(&doc, screen).into_iter().collect();
    let p = s.play(&mut doc, screen, &picked, &mut |d, l| r.bounds(d, l));
    Ok((before, doc, r, p.notes))
}

fn write(s: &Steps, file: &Path, to: &Path, set: &BatchSet, fonts: &Arc<Fonts>) -> Result<Vec<String>, Error> {
    let (_, doc, mut r, mut notes) = apply(s, file, fonts)?;
    let scenes = r.scenes(&doc);
    let scene = scenes.first().ok_or_else(|| Error("中身がありません".into()))?;
    let sc = &doc.screens[0];
    let size = set.long_side.filter(|_| set.format.resizes()).map(|v| {
        let k = v as f64 / sc.width.max(sc.height) as f64;
        let len = |v: u32| ((v as f64 * k).round() as u32).clamp(1, 16384);
        (len(sc.width), len(sc.height))
    });
    notes.extend(gd_export::write_screen(&doc, 0, scene, to, size, set.format, fonts)?);
    if set.work {
        let (w, h, px) = crate::jobs::small(scene);
        gd_io::Saver::default().save(&doc, &to.with_extension(EXTENSION), Some((w, h, &px)))?;
    }
    Ok(notes)
}

/// 止まっても、残りの絵は続ける。
fn safely<T>(f: impl FnOnce() -> Result<T, Error>) -> Result<T, String> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => r.map_err(|e| e.0),
        Err(_) => Err("加工の途中で止まりました".into()),
    }
}

// ---- 残した手順

/// 残した手順。1つごとに、手順の並び（json）と、足す物の入った作品を置く。
#[derive(Default)]
pub struct Shelf {
    pub list: Vec<(u64, Steps)>,
    read: bool,
}

impl Shelf {
    fn load(&mut self, dir: Option<&Path>) {
        if std::mem::replace(&mut self.read, true) {
            return;
        }
        let Some(dir) = dir.map(|d| d.join("steps")) else { return };
        for p in fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")) {
            let Some(id) = p.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<u64>().ok()) else { continue };
            let Some(mut s) = fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Steps>(&b).ok()) else { continue };
            let Ok(l) = gd_io::load(&p.with_extension(EXTENSION)) else { continue };
            s.stock = l.document;
            self.list.push((id, s));
        }
        self.list.sort_by_key(|s| s.0);
    }
}

fn keep(dir: &Path, id: u64, s: &Steps) -> Result<(), Error> {
    let dir = dir.join("steps");
    fs::create_dir_all(&dir).map_err(|e| Error(format!("「{}」を作れませんでした（{e}）", dir.display())))?;
    // 並びの方を後に書く。途中で止まっても、中身のない手順が一覧に出ない
    gd_io::Saver::default().save(&s.stock, &dir.join(format!("{id}.{EXTENSION}")), None)?;
    let b = serde_json::to_vec(s).map_err(|e| Error(e.to_string()))?;
    gd_io::write_whole(&dir.join(format!("{id}.json")), &b)
}

impl App {
    // ---- 手順を取り出す

    pub fn start_record(&mut self) {
        self.finish_typing();
        if let Some(r) = self.record.take() {
            // もう一度押したら、手順を見せる。続けて記録もできるよう、止めるのは別のボタンにする
            if let Some(i) = self.tabs.iter().position(|t| t.uid == r.uid) {
                self.record = Some(r);
                self.show_tab(i);
                self.open_batch(From::Record);
            }
            return;
        }
        let Some(t) = self.tab() else { return };
        self.record = Some(Record { uid: t.uid, doc: t.doc.clone(), sel: t.sel.clone(), count: None });
        self.say("ここからの操作を、手順として記録します。終わったら、上の「できた手順を使う」を押してください".into());
    }
    pub fn stop_record(&mut self) {
        self.record = None;
    }

    /// 記録中に、上のバーへ出す印。
    pub fn record_mark(&mut self, ui: &mut Ui) {
        let Some(mut r) = self.record.take() else { return };
        let Some(t) = self.tabs.iter_mut().find(|t| t.uid == r.uid) else { return };
        let now = (t.history.position(), t.doc.next_id);
        if t.typing.is_none() && self.drag.is_none() && r.count.is_none_or(|c| (c.0, c.1) != now) {
            let n = found(t, &r.doc, &r.sel).map_or(0, |f| f.steps.list.len());
            r.count = Some((now.0, now.1, n));
        }
        let n = r.count.map_or(0, |c| c.2);
        self.record = Some(r);
        let (d, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
        ui.painter().circle_filled(d.center(), 5.0, Color32::from_rgb(232, 72, 72));
        ui.label(RichText::new(format!("記録中（手順{n}）")).font(bold(12.5)));
        if button(ui, "できた手順を使う…").clicked() {
            self.start_record();
        }
        if quiet(ui, "記録をやめる").clicked() {
            self.stop_record();
        }
        ui.separator();
    }

    pub fn open_batch(&mut self, from: From) {
        self.finish_typing();
        self.settle_cut();
        self.shelf.load(self.dir.as_deref());
        let mut b = Batch::new();
        let whole = self.tab().is_some_and(|t| t.path.is_some() || t.first.screens.iter().all(|s| s.layers.is_empty()));
        let from = match from {
            From::Nothing if self.record.as_ref().is_some_and(|r| self.tab().is_some_and(|t| t.uid == r.uid)) => From::Record,
            From::Nothing if self.tab().is_none() => From::Stock(0),
            From::Nothing if whole && self.can_take_whole() => From::Whole,
            From::Nothing => From::Opened,
            f => f,
        };
        b.page = if matches!(from, From::Stock(_)) { 1 } else { 0 };
        self.take_steps(&mut b, from);
        // まだ何もしていない作品なら、用意した手順を見せる
        if b.page == 0 && from != From::Record && b.steps.as_ref().is_none_or(|s| s.list.is_empty()) {
            b.page = 1;
            self.take_steps(&mut b, From::Stock(0));
        }
        self.dialog = Some(Dialog::Batch(Box::new(b)));
    }
    fn can_take_whole(&self) -> bool {
        self.tab().is_some_and(|t| t.doc.main_picture(t.screen).is_some())
    }
    fn take_steps(&mut self, b: &mut Batch, from: From) {
        (b.from, b.steps, b.sure, b.done) = (from, None, None, None);
        b.left.clear();
        let record = self.record.as_ref().map(|r| (r.doc.clone(), r.sel.clone()));
        let made = match from {
            From::Stock(i) => {
                b.steps = steps::stock(self.fonts.default_family()).into_iter().nth(i);
                None
            }
            From::Kept(id) => {
                b.steps = self.shelf.list.iter().find(|s| s.0 == id).map(|s| s.1.clone());
                None
            }
            From::Nothing => None,
            _ if self.home => None,
            From::Opened => self.tabs.get_mut(self.cur).and_then(|t| {
                let (first, screen) = (t.first.clone(), t.screen);
                found(t, &first, &subject(&first, screen).into_iter().collect::<Vec<_>>())
            }),
            From::Record => self.tabs.get_mut(self.cur).zip(record).and_then(|(t, (doc, sel))| {
                let sel = if sel.is_empty() { subject(&doc, t.screen).into_iter().collect() } else { sel };
                found(t, &doc, &sel)
            }),
            From::Whole => self.tabs.get_mut(self.cur).and_then(|t| {
                let main = t.doc.main_picture(t.screen)?;
                let bare = t.doc.bare(t.screen, main)?;
                found(t, &bare, &[main])
            }),
        };
        if let Some(f) = made {
            (b.steps, b.left) = (Some(f.steps), f.left);
        }
        b.name = b.steps.as_ref().map_or(String::new(), |s| s.name.clone());
        if b.name.is_empty() {
            b.name = (1..).map(|n| format!("手順 {n}")).find(|n| self.shelf.list.iter().all(|s| s.1.name != *n)).unwrap_or_default();
        }
    }

    /// 窓へ落とした絵を、まとめて加工の一覧に足す。
    pub fn drop_to_batch(&mut self, list: &mut Vec<PathBuf>) {
        let Some(Dialog::Batch(b)) = self.dialog.as_mut().filter(|_| !list.is_empty()) else { return };
        if b.is_running() {
            return list.clear();
        }
        let mut all = vec![];
        for p in list.drain(..) {
            if p.is_dir() { all.extend(pictures_in(&p)) } else { all.push(p) }
        }
        if b.add_files(all) > 0 {
            self.say("PSD・PNG・JPEG・WebP・BMPの絵と作品ファイルだけを足しました".into());
        }
    }
    pub fn ask_batch(&mut self, d: rfd::FileDialog, a: &Ask) {
        let Some(Dialog::Batch(b)) = &mut self.dialog else { return };
        match a {
            Ask::BatchFiles => {
                let all: Vec<&str> = PICTURES.into_iter().chain([EXTENSION]).collect();
                let f = d.set_title("加工する絵を選ぶ").add_filter("絵と作品", &all).pick_files();
                b.add_files(f.unwrap_or_default());
            }
            Ask::BatchFolder => {
                let f = d.set_title("加工する絵の入ったフォルダを選ぶ").pick_folder();
                b.add_files(f.map(|p| pictures_in(&p)).unwrap_or_default());
            }
            _ => {
                let now = b.out_dir();
                let near = if now.is_dir() { Some(now) } else { now.parent().map(Path::to_owned) };
                if let Some(p) = near.into_iter().fold(d.set_title("加工した絵を置く場所"), |d, n| d.set_directory(n)).pick_folder() {
                    b.dir = Some(p);
                }
            }
        }
    }

    // ---- 当てる

    /// 手順を、今の作品で選んでいる物に当てる。
    pub fn play_here(&mut self, s: &Steps) {
        self.finish_typing();
        let Some(t) = self.tabs.get_mut(self.cur) else { return };
        let sel = if t.sel.is_empty() { subject(&t.doc, t.screen).into_iter().collect() } else { t.sel.clone() };
        let mut d = t.doc.clone();
        let p = s.play(&mut d, t.screen, &sel, &mut |d, l| t.renderer.bounds(d, l));
        if d == t.doc {
            return self.say(format!("変わった所はありません。{}", p.notes.join("。")));
        }
        t.edit("手順を当てる", None, |doc| *doc = d);
        let mut text = "手順を当てました。元に戻す時はCtrl+Zです".to_owned();
        if !p.notes.is_empty() {
            text = format!("手順を当てました。{}", p.notes.join("。"));
        }
        self.say(text);
    }

    fn start_batch(&mut self, b: &mut Batch) {
        let Some(s) = b.steps.clone() else { return };
        let list: Vec<(PathBuf, PathBuf)> = b.files.iter().cloned().zip(b.outputs(&self.set.batch)).collect();
        let (dir, set, fonts, ctx) = (b.out_dir(), self.set.batch.clone(), self.fonts.clone(), self.jobs.context().clone());
        let run = Arc::new(Run { total: list.len(), ..Default::default() });
        b.run = Some(run.clone());
        b.done = None;
        self.jobs.spawn(move || {
            let report = Mutex::new(Report { dir: dir.clone(), ..Default::default() });
            if let Err(e) = fs::create_dir_all(&dir) {
                let mut r = report.into_inner().unwrap_or_default();
                r.failed.push((dir.display().to_string(), format!("フォルダを使えませんでした。{e}")));
                return Msg::Batched(r);
            }
            let next = AtomicUsize::new(0);
            std::thread::scope(|sc| {
                for _ in 0..HANDS.min(list.len()) {
                    sc.spawn(|| {
                        while !run.stop.load(Ordering::Relaxed)
                            && let Some((from, to)) = list.get(next.fetch_add(1, Ordering::Relaxed))
                        {
                            let done = safely(|| write(&s, from, to, &set, &fonts));
                            let mut r = report.lock().unwrap_or_else(|e| e.into_inner());
                            match done {
                                Ok(n) => {
                                    r.made += 1;
                                    if !n.is_empty() {
                                        r.notes.push((file_name(from), n.join("。")));
                                    }
                                }
                                Err(e) => r.failed.push((file_name(from), e)),
                            }
                            run.done.fetch_add(1, Ordering::Relaxed);
                            ctx.request_repaint();
                        }
                    });
                }
            });
            let mut r = report.into_inner().unwrap_or_else(|e| e.into_inner());
            r.stopped = r.made + r.failed.len() < list.len();
            r.failed.sort();
            r.notes.sort();
            Msg::Batched(r)
        });
    }
    pub fn batched(&mut self, r: Report) {
        if let Some(Dialog::Batch(b)) = &mut self.dialog {
            (b.run, b.done) = (None, Some(r));
            return;
        }
        self.say(format!("{}枚を加工しました：{}", r.made, r.dir.display()));
        self.toast.iter_mut().for_each(|t| t.folder = Some(r.dir.clone()));
    }
    /// 見本ができた。
    pub fn tried(&mut self, key: u64, r: Tried) {
        let ctx = self.jobs.context().clone();
        let Some(Dialog::Batch(b)) = &mut self.dialog else { return };
        b.wait = None;
        let load = |(w, h, px): (u32, u32, Vec<u8>)| ctx.load_texture("batch", ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px), TextureOptions::LINEAR);
        b.pic = Some((key, r.map(|p| p.map(load))));
    }
    fn try_one(&mut self, b: &mut Batch) {
        let Some(key) = b.key() else { return };
        if b.wait.is_some() || b.is_running() || b.pic.as_ref().is_some_and(|p| p.0 == key) {
            return;
        }
        b.wait = Some(key);
        let (s, file, fonts) = (b.steps.clone().expect("keyで確かめた"), b.files[b.cur].clone(), self.fonts.clone());
        self.jobs.quick(move || {
            let r = safely(|| {
                let (before, after, mut r, _) = apply(&s, &file, &fonts)?;
                let mut see = |d: &Document| r.scenes(d).first().map(crate::jobs::small).ok_or_else(|| Error("中身がありません".into()));
                Ok([see(&before)?, see(&after)?])
            });
            Msg::Tried(key, r)
        });
    }

    fn keep_steps(&mut self, b: &mut Batch) {
        let Some(s) = &b.steps else { return };
        let mut s = s.clone();
        s.name = b.name.trim().to_owned();
        if s.name.is_empty() {
            s.name = "手順".into();
        }
        let id = self.shelf.list.iter().map(|s| s.0 + 1).max().unwrap_or(1);
        self.shelf.list.push((id, s.clone()));
        self.say(format!("「{}」を残しました。「残した手順」から、いつでも使えます", s.name));
        if let Some(dir) = self.dir.clone() {
            self.jobs.write(move || Msg::StepsKept(keep(&dir, id, &s)));
        }
        (b.page, b.from, b.steps) = (2, From::Kept(id), self.shelf.list.last().map(|s| s.1.clone()));
        b.left.clear();
    }
    fn drop_steps(&mut self, id: u64) {
        self.shelf.list.retain(|s| s.0 != id);
        if let Some(dir) = self.dir.as_ref().map(|d| d.join("steps")) {
            // 残す途中で消した時も、後に残らないようにする
            self.jobs.write(move || {
                let _ = fs::remove_file(dir.join(format!("{id}.json")));
                let _ = fs::remove_file(dir.join(format!("{id}.{EXTENSION}")));
                Msg::StepsKept(Ok(()))
            });
        }
    }

    // ---- 画面

    pub fn batch_dialog(&mut self, ctx: &egui::Context, b: &mut Batch) -> bool {
        let (mut go, mut here) = (false, false);
        b.cur = b.cur.min(b.files.len().saturating_sub(1));
        self.try_one(b);
        let close = dialog(ctx, "まとめて加工", vec2(980.0, 720.0), |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 18, right: 18, top: 12, bottom: 16 }).show(ui, |ui| {
                let report = b.done.as_ref().map_or(0.0, |r| 34.0 + if r.failed.is_empty() && r.notes.is_empty() { 0.0 } else { 70.0 });
                let high = (ui.ctx().content_rect().height() - 32.0).min(720.0) - 134.0 - report;
                ui.add_enabled_ui(!b.is_running(), |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 20.0;
                        let w = (ui.available_width() - 20.0) / 2.0;
                        for right in [false, true] {
                            ui.allocate_ui(vec2(w, high), |ui| {
                                // 下の書き出すボタンは、いつも見える所に置く
                                ui.vertical(|ui| {
                                    ScrollArea::vertical().id_salt(("batch", right)).max_height(high).auto_shrink(false).show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        ui.set_width(w - 8.0);
                                        if right { self.batch_files(ui, b, high) } else { self.batch_steps(ui, b, high) }
                                    });
                                });
                            });
                        }
                    });
                });
                ui.add_space(6.0);
                (go, here) = self.batch_foot(ui, b);
            });
        });
        if go {
            self.start_batch(b);
        }
        if here && let Some(s) = b.steps.clone() {
            self.play_here(&s);
        }
        if close && let Some(r) = &b.run {
            // 閉じたら、途中で止める。書き終えた分は残る
            r.stop.store(true, Ordering::Relaxed);
        }
        !(close || here)
    }

    fn batch_steps(&mut self, ui: &mut Ui, b: &mut Batch, high: f32) {
        ui.label(RichText::new("1. すること").font(bold(14.0)));
        let mut take = None;
        if let Some(n) = seg(ui, &[("この作品から", ""), ("用意した手順", ""), ("残した手順", "")], b.page, None) {
            b.page = n;
            take = match n {
                0 if self.tab().is_some() => Some(From::Opened),
                1 => Some(From::Stock(0)),
                2 => Some(self.shelf.list.last().map_or(From::Nothing, |s| From::Kept(s.0))),
                _ => Some(From::Nothing),
            };
        }
        match b.page {
            0 if self.tab().is_none() => note(ui, "作品を開いて加工してから使うと、その作品にしたことが、ここに並びます。"),
            0 => {
                let mut all = vec![(From::Opened, "開いてから")];
                if self.record.as_ref().is_some_and(|r| self.tab().is_some_and(|t| t.uid == r.uid)) {
                    all.push((From::Record, "記録を始めてから"));
                }
                if self.can_take_whole() {
                    all.push((From::Whole, "作品の全部"));
                }
                let names: Vec<(&str, &str)> = all.iter().map(|a| (a.1, "")).collect();
                let now = all.iter().position(|a| a.0 == b.from).unwrap_or(9);
                if let Some(n) = seg(ui, &names, now, None) {
                    take = Some(all[n].0);
                }
                note(ui, "この作品にしたことが並びます。1枚を仕上げてから開くと、ほかの絵にも同じ加工ができます。");
            }
            1 => {
                ScrollArea::vertical().id_salt("stock").max_height(216.0).show(ui, |ui| {
                    for (i, s) in steps::stock("").iter().enumerate() {
                        if row(ui, &s.name, b.from == From::Stock(i), 0.0).clicked() {
                            take = Some(From::Stock(i));
                        }
                    }
                });
            }
            _ => {
                if self.shelf.list.is_empty() {
                    note(ui, "まだありません。下の「この手順を残す」で残すと、ここから何度でも使えます。");
                }
                let mut gone = None;
                ScrollArea::vertical().id_salt("kept").max_height(170.0).show(ui, |ui| {
                    for (id, s) in &self.shelf.list {
                        ui.horizontal(|ui| {
                            let sure = b.sure == Some(*id);
                            if row(ui, &s.name, b.from == From::Kept(*id), 92.0).clicked() {
                                take = Some(From::Kept(*id));
                            }
                            if quiet(ui, if sure { "本当に消す" } else { "消す" }).on_hover_text(format!("「{}」を一覧から消します", s.name)).clicked() {
                                if sure { gone = Some(*id) } else { b.sure = Some(*id) }
                            }
                        });
                    }
                });
                if let Some(id) = gone {
                    self.drop_steps(id);
                    take = Some(self.shelf.list.last().map_or(From::Nothing, |s| From::Kept(s.0)));
                }
            }
        }
        if let Some(f) = take {
            self.take_steps(b, f);
        }
        ui.separator();
        let Some(s) = &mut b.steps else { return };
        if s.list.is_empty() {
            return note(ui, "まだ何もしていません。この作品を加工してから、もう一度開いてください。");
        }
        let low = if b.page == 2 { 60.0 } else { 104.0 };
        let left = (high - (ui.cursor().top() - ui.min_rect().top()) - low).max(90.0);
        ScrollArea::vertical().id_salt("steps").max_height(left).auto_shrink([false, true]).show(ui, |ui| {
            for i in 0..s.list.len() {
                let label = s.label(&s.list[i]);
                if check(ui, &label, s.list[i].on) {
                    s.list[i].on = !s.list[i].on;
                }
                if s.list[i].on
                    && let Some(w) = s.words_mut(i)
                {
                    ui.horizontal(|ui| {
                        ui.add_space(24.0);
                        let e = ui.add(egui::TextEdit::multiline(w).desired_rows(1).desired_width(ui.available_width() - 8.0));
                        e.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, "足す文字"));
                    });
                }
            }
            if !b.left.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("手順に入らない物：{}", b.left.join("、"))).small().color(WARN));
            }
        });
        let Some(s) = &mut b.steps else { return };
        if check(ui, "絵の大きさに合わせて、文字や飾りの大きさも変える", s.fit) {
            s.fit = !s.fit;
        }
        if b.page != 2 {
            let mut save = false;
            ui.horizontal(|ui| {
                let e = ui.add(egui::TextEdit::singleline(&mut b.name).align(egui::Align2::LEFT_CENTER).desired_width(ui.available_width() - 130.0));
                e.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "手順の名前"));
                save = button(ui, "この手順を残す").clicked();
            });
            if save {
                self.keep_steps(b);
            }
        }
    }

    fn batch_files(&mut self, ui: &mut Ui, b: &mut Batch, high: f32) {
        let q = pal(ui);
        ui.label(RichText::new("2. 加工する絵").font(bold(14.0)));
        ui.horizontal(|ui| {
            if button(ui, "絵を足す…").clicked() {
                self.ask = Some(Ask::BatchFiles);
            }
            if button(ui, "フォルダの中を全部…").clicked() {
                self.ask = Some(Ask::BatchFolder);
            }
            if !b.files.is_empty() && quiet(ui, "一覧を空にする").clicked() {
                b.files.clear();
                (b.pic, b.done) = (None, None);
            }
        });
        // 前と後を並べて見せる
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), (high - 400.0).clamp(130.0, 210.0)), Sense::hover());
        ui.painter().rect_filled(r, 6.0, q.field);
        let fresh = b.key().is_some_and(|k| b.pic.as_ref().is_some_and(|p| p.0 == k));
        let say = |ui: &Ui, s: &str| {
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, s, crate::theme::font(12.5), q.sub);
        };
        match &b.pic {
            _ if b.files.is_empty() => say(ui, "ここへ、絵やフォルダをドラッグして足せます"),
            Some((_, Ok(pics))) => {
                let half = r.width() / 2.0;
                for (i, (t, name)) in pics.iter().zip(["加工前", "加工後"]).enumerate() {
                    let at = Rect::from_min_size(r.min + vec2(half * i as f32, 0.0), vec2(half, r.height())).shrink(8.0).with_min_y(r.top() + 22.0);
                    ui.painter().text(pos2(at.left(), r.top() + 5.0), egui::Align2::LEFT_TOP, name, crate::theme::font(11.5), q.sub);
                    let size = t.resolution_vec2();
                    let k = (at.width() / size.x).min(at.height() / size.y).min(2.0);
                    let pic = Rect::from_center_size(at.center(), size * k);
                    checker(ui.painter(), pic, 8.0);
                    ui.painter().image(t.id(), pic, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), if fresh { Color32::WHITE } else { Color32::from_white_alpha(150) });
                }
            }
            Some((_, Err(e))) if fresh => {
                let g = ui.painter().layout(e.clone(), crate::theme::font(12.0), WARN, r.width() - 24.0);
                ui.painter().galley(r.center() - g.size() / 2.0, g, WARN);
            }
            _ if b.steps.is_none() => say(ui, "左で、することを選んでください"),
            _ => say(ui, "見本を作っています…"),
        }
        let mut gone = None;
        ScrollArea::vertical().id_salt("files").max_height(120.0).min_scrolled_height(60.0).auto_shrink([false, true]).show_rows(ui, 24.0, b.files.len(), |ui, rows| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for i in rows {
                ui.horizontal(|ui| {
                    if row(ui, &file_name(&b.files[i]), i == b.cur, 34.0).on_hover_text(b.files[i].display().to_string()).clicked() {
                        b.cur = i;
                    }
                    if sized_icon(ui, "close", false, Tip::new("この絵を外す"), 22.0, 12.0).clicked() {
                        gone = Some(i);
                    }
                });
            }
        });
        if let Some(i) = gone {
            b.files.remove(i);
            b.cur -= (i < b.cur) as usize;
        }
        ui.separator();
        ui.label(RichText::new("3. 書き出し").font(bold(14.0)));
        let x = &mut self.set.batch;
        ui.horizontal(|ui| {
            ui.label("形式");
            if let Some(n) = seg(ui, &[("PNG", ""), ("JPEG", ""), ("PSD", ""), ("SVG", "")], x.format as usize, None) {
                x.format = Format::ALL[n];
            }
        });
        if x.format.resizes() {
            ui.horizontal(|ui| {
                ui.label("大きさ");
                let sizes = [None, Some(2048), Some(1200), Some(600)];
                let now = sizes.iter().position(|s| *s == x.long_side).unwrap_or(9);
                if let Some(n) = seg(ui, &[("元のまま", ""), ("長い辺 2048", ""), ("1200", ""), ("600", "")], now, None) {
                    x.long_side = sizes[n];
                }
            });
        }
        if check(ui, "後で直せるように、作品ファイルも残す", x.work) {
            x.work = !x.work;
        }
        ui.horizontal(|ui| {
            ui.label("保存先");
            if button(ui, "変更…").clicked() {
                self.ask = Some(Ask::BatchDir);
            }
            elided(ui, b.out_dir().display().to_string()).on_hover_text(b.out_dir().display().to_string());
        });
    }

    /// 下の段。`(書き出す, 今の作品に当てる)`を返す。
    fn batch_foot(&mut self, ui: &mut Ui, b: &mut Batch) -> (bool, bool) {
        let (mut go, mut here) = (false, false);
        if let Some(r) = &b.run {
            let n = r.done.load(Ordering::Relaxed);
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new(n as f32 / r.total.max(1) as f32).desired_width(ui.available_width() - 200.0));
                ui.label(format!("{n} / {}枚", r.total));
                if button(ui, "やめる").clicked() {
                    r.stop.store(true, Ordering::Relaxed);
                }
            });
            return (false, false);
        }
        if let Some(r) = &b.done {
            ui.horizontal(|ui| {
                let s =
                    if r.stopped { format!("途中でやめました。{}枚は書き出してあります", r.made) } else { format!("{}枚を書き出しました", r.made) };
                ui.label(RichText::new(s).font(bold(13.0)));
                if r.made > 0 && button(ui, "フォルダを開く").clicked() {
                    crate::panels::open_folder(&r.dir);
                }
            });
            ScrollArea::vertical().id_salt("report").max_height(64.0).auto_shrink([false, true]).show(ui, |ui| {
                for (f, e) in &r.failed {
                    ui.label(RichText::new(format!("できなかった絵：{f}　{e}")).small().color(WARN));
                }
                for (f, e) in &r.notes {
                    ui.label(RichText::new(format!("{f}：{e}")).small());
                }
            });
        }
        let ready = b.steps.as_ref().is_some_and(|s| !s.is_idle());
        // 手順を取り出した元の作品に、もう一度当てても二重になるだけ
        let other = matches!(b.from, From::Stock(_) | From::Kept(_)) && self.tab().is_some();
        ui.horizontal(|ui| {
            let n = b.files.len();
            let over = n > 0 && b.outputs(&self.set.batch).iter().take(300).any(|p| p.exists() || (self.set.batch.work && p.with_extension(EXTENSION).exists()));
            ui.add_enabled_ui(ready && n > 0, |ui| go = primary(ui, &format!("{}{n}枚を加工して書き出す", if over { "上書きして" } else { "" })).clicked());
            if other {
                ui.add_enabled_ui(ready, |ui| here = button(ui, "今の作品に使う").on_hover_text("選んでいる物に、左の手順を当てます。Ctrl+Zで戻せます").clicked());
            }
            if over {
                ui.label(RichText::new("前に書き出したファイルを上書きします").small().color(WARN));
            } else {
                note(ui, "元の絵は変わりません。");
            }
        });
        (go, here)
    }
}

/// 一覧の1行。
fn row(ui: &mut Ui, name: &str, on: bool, rest: f32) -> egui::Response {
    let q = pal(ui);
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width() - rest, 24.0), Sense::click());
    let c = if on {
        q.accbg
    } else if res.hovered() {
        q.hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, 4.0, c);
    let mut job = egui::text::LayoutJob::simple_singleline(name.into(), crate::theme::font(12.5), q.ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 16.0);
    let g = ui.painter().layout_job(job);
    ui.painter().galley(r.left_center() + vec2(8.0, -g.size().y / 2.0), g, q.ink);
    res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    res
}

/// 始めの作品`from`から、今までにしたこと。
fn found(t: &mut Tab, from: &Document, picked: &[Id]) -> Option<steps::Found> {
    let Tab { doc, renderer, screen, .. } = t;
    Steps::between(from, doc, *screen, picked, &mut |d, l| renderer.bounds(d, l))
}

/// フォルダの中の絵。名前の順に並べる。中のフォルダは見ない。
fn pictures_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && gd_io::is_picture(p)).collect();
    v.sort();
    v
}
