//! 画面と操作。

pub mod batch;
mod book;
pub mod brushes;
mod canvas;
pub mod cast;
pub mod cg;
mod check;
pub mod commands;
pub mod cutout;
pub mod decor;
pub mod dialogs;
mod fills;
mod fine;
mod finishes;
pub mod guides;
pub mod hub;
mod icons;
pub mod jobs;
pub mod keys;
pub mod lessons;
mod letters;
pub mod library;
pub mod licenses;
mod materials;
mod moods;
pub mod motion;
mod ornament;
pub mod packs;
mod panels;
pub mod paper;
mod parts;
pub mod pieces;
pub mod racks;
mod retouch;
mod sample;
pub mod serve;
mod shapes;
pub mod single;
mod sizes;
mod slots;
pub mod start;
pub mod state;
pub mod templates;
pub mod textedit;
pub mod theme;
mod tiles;
mod variants;
pub mod warp;
pub mod widgets;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
};

use eframe::egui::{self, Popup, Ui, ViewportCommand};
use gd_core::{Color, Document, Id, kurbo::Point};
use gd_io::{EXTENSION, Picture};
use gd_text::Fonts;

/// 白い画面で最初に使う色
const DARK: u32 = 0x1b2057;

use commands::{Clipboard, Cmd};
pub use dialogs::Dialog;
use jobs::{How, Jobs, Lost};
use state::{Hsv, Settings, Tab, Thumbs, Tool};

pub const NAME: &str = "グラフィックソフト（仮）";

/// OSの「ファイルを選ぶ」画面で聞くこと。
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Open,
    Place,
    /// 選んでいる枠に入れる絵。もう入っていれば、入れ替える
    Slot,
    SaveAs {
        uid: u64,
    },
    ExportDir,
    /// ゲームの素材を書き出す場所
    GameDir,
    /// 差分の組み合わせを書き出す場所
    VariantDir,
    /// 動く立ち絵にするPSDか作品
    Puppet,
    /// sai2で描くための下書きの置き場所
    Draft,
    /// 動くイベントCGにする絵と、その下書きの置き場所
    CgFiles,
    CgDraft,
    MotionDir,
    ExportSelected,
    Sai {
        then: Option<PathBuf>,
    },
    Inspect,
    /// 見本帳に足す素材
    Pack,
    /// まとめて加工する絵と、置く場所
    BatchFiles,
    BatchFolder,
    BatchDir,
    /// 作業を始める絵
    BeginFiles,
    /// 作業のフォルダを置く場所
    WorkBase,
}

/// 練習の手順の数
pub const STEPS: usize = 5;

pub struct Toast {
    pub text: String,
    pub until: f64,
    pub action: Option<(String, Cmd)>,
    /// ボタンの相手の作品とレイヤー。押すまでに別の物を選んでいたら、選び直す
    pub on: Option<(u64, Id)>,
    /// 「レイヤーを分けて置く」の相手
    pub split: Option<Id>,
    pub folder: Option<PathBuf>,
    /// この部品の中にいる間だけ出す
    pub inside: Option<Id>,
}

pub enum Preview {
    Loading,
    Ready(Option<Picture>),
}

pub struct App {
    pub tabs: Vec<Tab>,
    pub cur: usize,
    next_uid: u64,
    pub home: bool,
    pub tool: Tool,
    /// 次に描く図形
    pub shape: usize,
    /// 見本帳で選んだ図形。`shape`が`SHAPES`の外の時に使う
    stamp: Option<(String, gd_core::Shape)>,
    /// 飾りの見せ方と、見本に使った見せ方と色
    pub deco: gd_core::Way,
    deco_drawn: Option<(gd_core::Way, Color, Color)>,
    /// 雰囲気のセットの置き方
    pub mood: moods::MoodWay,
    /// 素材の棚
    racks: racks::Racks,
    /// 開いている点検
    pub check: Option<check::Check>,
    /// 絵から作ったブラシの先端
    nibs: std::cell::RefCell<Vec<(gd_core::Id, std::sync::Arc<gd_core::brush::Mask>)>>,
    /// 描いた筆の数。ばらつきを、筆ごとに変えるため
    strokes: u64,
    /// 仕上げの見本を続けて押した時に、重ねるか
    pub pile: bool,
    /// 傾きを直している間の控え
    pub tilt: Option<sizes::Tilt>,
    pub color: Color,
    /// 色を自分で選んだか。選ぶまでは、置く場所で見える色にする
    pub color_own: bool,
    pub color2: Color,
    hsv: Hsv,
    fonts: Arc<Fonts>,
    pub set: Settings,
    saved_set: Settings,
    pub book: Option<book::Book>,
    /// 見本帳の小窓の場所
    pub book_area: egui::Rect,
    /// キャンバスの場所と、下の案内の場所
    pub work: egui::Rect,
    pub toast_box: egui::Rect,
    /// 練習の案内の場所
    coach_box: egui::Rect,
    /// 新規作成の、カードの幅
    card: f32,
    pub library: library::Library,
    saved_library: library::Library,
    /// 離した時に反映する、絵を透明にするやり方
    pub cut_wait: Option<cutout::Waiting>,
    /// クリックした所を透明にしている絵
    pub spot: Option<(u64, gd_core::Id)>,
    /// 変形の道具の途中の状態
    warping: Option<warp::Warping>,
    /// 最後に調べた絵と、背景が1色か
    plain: Option<(usize, bool)>,
    /// 見本帳から最後に消した物
    pub removed: Option<library::Removed>,
    /// 見本帳を残せなかった時に、次に試す時刻
    pub retry: Option<f64>,
    /// 「画面いっぱいに敷く」を押した時の塗り
    backdrop: Option<gd_core::Fill>,
    dir: Option<PathBuf>,
    pub dialog: Option<Dialog>,
    pub ask: Option<Ask>,
    pub toast: Option<Toast>,
    pub time: f64,
    /// パネルを隠しているか
    pub hidden: bool,
    fold: [bool; 3],
    clipboard: Option<Clipboard>,
    drag: Option<canvas::Drag>,
    /// 複製しながら動かす時の、写しを作った直後の作品
    drag_base: Option<Document>,
    typing_before: Option<Document>,
    hover: Option<Id>,
    /// 消しゴムで、消した所を戻すか
    pub back: bool,
    /// 「ルビ」の欄を開いているか
    ruby_open: bool,
    bend_open: bool,
    /// 次に描く時に、見える所まで送る欄
    reveal: Option<&'static str>,
    /// トーンカーブで変える色（0:全体 1:赤 2:緑 3:青）
    curve: usize,
    /// キャンバスの上の、ペン先の位置
    cursor_at: Option<egui::Pos2>,
    /// 今のペンの筆圧
    force: Option<f32>,
    /// このソフトの窓の番号（HWND）
    window: isize,
    /// 絵のファイルを引いてきている時の、マウスの場所
    pub over: Option<egui::Pos2>,
    /// WinTabで筆圧を受け取る窓口。開けなかった時はErr
    tablet: Option<Result<gd_pen::Tablet, ()>>,
    /// この描画までに届いた筆圧と、その最後の値
    pressures: Vec<f32>,
    pressure: f32,
    /// 最後に描き終えた所。Shiftを押しながら押すと、ここからつなぐ
    last_tip: Option<(u64, Id, gd_core::brush::Tip)>,
    guides: Vec<[Point; 2]>,
    row_drag: Option<Id>,
    rename: Option<(Id, String, bool)>,
    /// 前の描画の終わりに、キャンバスがキー操作を受け取る状態だったか
    keys_ready: bool,
    /// 動く立ち絵の画面
    pub stage: Option<motion::Stage>,
    /// 動くイベントCGの画面
    pub desk: Option<cg::Desk>,
    /// 書き出した立ち絵を、ブラウザーで試している間の配信
    pub serving: Option<serve::Serving>,
    /// ブラウザーの開き方。検査では開かない物に替える
    pub browse: fn(&str) -> std::io::Result<()>,
    /// 手順の記録
    pub record: Option<batch::Record>,
    /// 残した手順
    pub shelf: batch::Shelf,
    /// 案内と、開いている作業
    pub coach: hub::Coach,
    pub practice: Option<(u64, [bool; STEPS])>,
    thumbs: Thumbs,
    previews: HashMap<PathBuf, Preview>,
    pub jobs: Jobs,
    pub lost: Vec<Lost>,
    /// 保存が終わったら閉じる作品
    closing: Option<u64>,
    /// 保存が終わったらソフトを終える
    quitting: bool,
    discard: bool,
    title: String,
    /// 後から起動した物が渡してきた、開いてほしいファイル
    mail: Option<Receiver<Vec<PathBuf>>>,
    single: Option<single::Window>,
    /// OSの画面を出さない（検査用）
    pub headless: bool,
}

impl App {
    /// `dir`は設定と控えを置く場所。Noneなら何も残さない（検査用）。
    pub fn new(cc: &eframe::CreationContext<'_>, fonts: Arc<Fonts>, dir: Option<PathBuf>, files: Vec<PathBuf>) -> Self {
        let ctx = &cc.egui_ctx;
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        theme::install_fonts(ctx, &fonts);
        let set = dir.as_deref().map(Settings::load).unwrap_or_default();
        theme::apply(ctx, set.dark);
        let (library, trouble) = dir.as_deref().map(|d| library::Library::load(d, &set.tips())).unwrap_or_default();
        let (jobs, lost) = Jobs::new(ctx, dir.as_deref());
        let mut app = App {
            tabs: vec![],
            cur: 0,
            next_uid: 0,
            home: true,
            tool: Tool::Select,
            shape: 0,
            stamp: None,
            nibs: Default::default(),
            strokes: 0,
            pile: false,
            deco: Default::default(),
            deco_drawn: None,
            mood: Default::default(),
            racks: Default::default(),
            check: None,
            tilt: None,
            book: None,
            book_area: egui::Rect::NOTHING,
            work: egui::Rect::NOTHING,
            toast_box: egui::Rect::NOTHING,
            coach_box: egui::Rect::NOTHING,
            card: 218.0,
            backdrop: None,
            saved_library: library.clone(),
            library,
            color: Color::WHITE,
            color_own: false,
            color2: Color::hex(DARK),
            hsv: Hsv { h: 0.0, s: 0.0, v: 1.0 },
            fonts,
            saved_set: set.clone(),
            set,
            dir,
            dialog: trouble.map(|text| Dialog::Message { title: "自分の見本帳について".into(), text }),
            removed: None,
            cut_wait: None,
            spot: None,
            warping: None,
            plain: None,
            retry: None,
            ask: None,
            toast: None,
            time: 0.0,
            hidden: false,
            fold: [false; 3],
            clipboard: None,
            drag: None,
            drag_base: None,
            typing_before: None,
            hover: None,
            back: false,
            ruby_open: false,
            bend_open: false,
            reveal: None,
            curve: 0,
            cursor_at: None,
            force: None,
            window: 0,
            over: None,
            tablet: None,
            pressures: vec![],
            pressure: 0.0,
            last_tip: None,
            guides: vec![],
            row_drag: None,
            rename: None,
            keys_ready: false,
            stage: None,
            desk: None,
            serving: None,
            browse: serve::browse,
            record: None,
            shelf: Default::default(),
            coach: Default::default(),
            practice: None,
            thumbs: Thumbs::default(),
            previews: HashMap::new(),
            jobs,
            lost,
            closing: None,
            quitting: false,
            discard: false,
            title: String::new(),
            mail: None,
            single: None,
            headless: false,
        };
        app.read_files(files, How::Open);
        app
    }

    /// 後から起動した物のファイルを、この窓で開くようにする。
    pub fn listen(&mut self, ctx: &egui::Context, w: single::Window) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        w.listen(move |f| {
            let _ = tx.send(f);
            ctx.request_repaint();
        });
        (self.mail, self.single) = (Some(rx), Some(w));
    }
    fn read_mail(&mut self, ctx: &egui::Context) {
        while let Some(files) = self.mail.as_ref().and_then(|m| m.try_recv().ok()) {
            self.read_files(files, How::Open);
            // 隠れていたら、前に出す
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }

    pub fn tab(&self) -> Option<&Tab> {
        self.tabs.get(self.cur).filter(|_| !self.home)
    }

    pub fn say(&mut self, text: String) {
        // 読み終わる前に消えないよう、長い文は長く出す
        let until = self.time + 4.0 + text.chars().count() as f64 * 0.07;
        self.toast = Some(Toast { text, until, action: None, on: None, split: None, folder: None, inside: None });
    }
    pub fn say_with(&mut self, text: String, name: &str, c: Cmd) {
        self.say(text);
        let on = self.selected_now().filter(|_| matches!(c, Cmd::ClearBack | Cmd::CutSpot | Cmd::SlotInside | Cmd::Lock | Cmd::Visible | Cmd::Unlink | Cmd::EnterPart));
        self.toast.iter_mut().for_each(|t| (t.action, t.on) = (Some((name.into(), c)), on));
    }
    /// 今の作品と、1つだけ選んでいるレイヤー。
    fn selected_now(&self) -> Option<(u64, Id)> {
        self.tab().and_then(|t| Some((t.uid, t.one()?.id)))
    }

    pub fn open_practice(&mut self) {
        let doc = sample::practice(self.fonts.default_family());
        let i = self.open_doc("練習", doc);
        self.practice = Some((self.tabs[i].uid, [false; STEPS]));
    }

    /// 閉じる前に、保存するかを聞く作品か。練習用の作品は聞かない。
    pub fn unsaved(&self, t: &Tab) -> bool {
        t.is_modified() && self.practice.is_none_or(|p| p.0 != t.uid)
    }

    pub fn close_tab(&mut self, i: usize) {
        if i == self.cur {
            self.finish_typing();
        }
        let Some(t) = self.tabs.get(i) else { return };
        if self.unsaved(t) {
            self.dialog = Some(Dialog::CloseTab(t.uid));
        } else {
            self.drop_tab(i);
        }
    }

    /// 終わる前に、保存していない作品がないか確かめる。
    fn closing_time(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.discard {
            self.finish_typing();
            if self.tabs.iter().any(|t| self.unsaved(t)) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.dialog = Some(Dialog::Quit);
            } else if self.jobs.saving > 0 {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.quitting = true;
            }
        }
        if self.quitting {
            if self.discard {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else if self.ask.is_none() && self.jobs.saving == 0 {
                match self.tabs.iter().position(|t| self.unsaved(t)) {
                    Some(i) => self.save(i, None),
                    None => ctx.send_viewport_cmd(ViewportCommand::Close),
                }
            }
        }
        if let Some(uid) = self.closing
            && self.jobs.saving == 0
            && self.ask.is_none()
        {
            self.closing = None;
            if let Some(i) = self.tabs.iter().position(|t| t.uid == uid && !t.is_modified()) {
                self.drop_tab(i);
            }
        }
    }

    /// OSの「ファイルを選ぶ」画面を出し、答えを渡す。
    fn ask_os(&mut self, frame: &eframe::Frame) {
        let Some(a) = self.ask.take() else { return };
        let d = rfd::FileDialog::new().set_parent(frame);
        let pictures = ["psd", "psb", "png", "jpg", "jpeg", "webp", "bmp"];
        match a {
            Ask::Open => {
                let all: Vec<&str> = pictures.into_iter().chain([EXTENSION]).collect();
                let f = d.set_title("開く").add_filter("絵と作品", &all).add_filter("作品ファイル", &[EXTENSION]).pick_files();
                self.read_files(f.unwrap_or_default(), How::Open);
            }
            Ask::Pack => {
                use gd_io::pack::{PACKS, PICTURES};
                let page = self.book.as_ref().map(|b| b.page);
                let list: Vec<&str> = match page {
                    Some(library::Page::Tile | library::Page::Brush) => PACKS.iter().chain(PICTURES).copied().collect(),
                    _ => PACKS.to_vec(),
                };
                let f = d.set_title("見本帳に足す素材を選ぶ").add_filter("素材", &list).pick_files();
                self.read_packs(f.unwrap_or_default());
            }
            Ask::Place | Ask::Slot => {
                let f = d.set_title(if a == Ask::Slot { "枠に入れる絵を選ぶ" } else { "絵を配置" }).add_filter("絵", &pictures).pick_files();
                let how = self.how_to_place(a == Ask::Slot);
                self.read_files(f.unwrap_or_default(), how);
            }
            Ask::SaveAs { uid } => {
                let Some(i) = self.tabs.iter().position(|t| t.uid == uid) else { return };
                let t = &self.tabs[i];
                let mut d = d.set_title("名前を付けて保存").add_filter("作品ファイル", &[EXTENSION]).set_file_name(format!("{}.{EXTENSION}", t.name));
                let near = t.path.clone().or_else(|| gd_io::sources(&t.doc).into_iter().next());
                if let Some(dir) = near.as_deref().and_then(Path::parent) {
                    d = d.set_directory(dir);
                }
                match d.save_file() {
                    Some(p) => self.save(i, Some(p)),
                    // 保存先を決めなかったら、閉じるのもやめる
                    None => (self.quitting, self.closing) = (false, None),
                }
            }
            Ask::ExportDir => {
                let mut d = d.set_title("書き出す場所");
                if let Some(dir) = self.outputs(&[]).first().and_then(|o| o.1.parent().map(Path::to_owned)) {
                    d = d.set_directory(dir);
                }
                if let Some(p) = d.pick_folder() {
                    let job = self.job().is_some();
                    match self.tabs.get_mut(self.cur).filter(|_| job) {
                        Some(t) => t.out_dir = Some(p),
                        None => self.set.export.dir = Some(p),
                    }
                }
            }
            Ask::BeginFiles => {
                let puppet = matches!(&self.dialog, Some(Dialog::Begin(b)) if b.kind == gd_core::work::Kind::Puppet);
                let d = d.set_title("絵を選ぶ").add_filter("絵", if puppet { &pictures[..2] } else { &pictures });
                let f = if puppet { d.pick_file().map(|f| vec![f]) } else { d.pick_files() };
                if let (Some(Dialog::Begin(b)), Some(f)) = (&mut self.dialog, f) {
                    b.files = f;
                }
            }
            Ask::WorkBase => {
                if let Some(p) = d.set_title("作業のフォルダを置く場所").pick_folder() {
                    self.set.work_dir = Some(p);
                }
            }
            Ask::BatchFiles | Ask::BatchFolder | Ask::BatchDir => self.ask_batch(d, &a),
            Ask::GameDir => {
                let d = d.set_title("素材を書き出す場所");
                let now = self.game_dir();
                // まだないフォルダは開けないので、1つ上から始める
                let near = if now.is_dir() { Some(now) } else { now.parent().map(Path::to_owned) };
                if let Some(p) = near.into_iter().fold(d, |d, n| d.set_directory(n)).pick_folder() {
                    self.set_game_dir(p);
                }
            }
            Ask::VariantDir => {
                let d = d.set_title("差分を書き出す場所");
                let now = self.variant_dir();
                let near = if now.is_dir() { Some(now) } else { now.parent().map(Path::to_owned) };
                if let Some(p) = near.into_iter().fold(d, |d, n| d.set_directory(n)).pick_folder() {
                    self.tabs.get_mut(self.cur).into_iter().for_each(|t| t.variant_dir = Some(p.clone()));
                }
            }
            Ask::Puppet => {
                let f = d.set_title("動かす絵を選ぶ").add_filter("PSDと作品", &["psd", "psb", EXTENSION]).pick_file();
                self.read_files(f.into_iter().collect(), How::Motion);
            }
            Ask::CgFiles => {
                let f = d.set_title("動かす絵を選ぶ").add_filter("絵と作品", &["psd", "psb", "png", "jpg", "jpeg", "webp", "bmp", EXTENSION]).pick_files();
                self.read_files(f.unwrap_or_default(), How::Scene);
            }
            Ask::CgDraft => {
                let d = d.set_title("下書きのPSDを置く場所").add_filter("PSD", &["psd"]).set_file_name("イベントCG.psd");
                let d = self.job().map(|j| j.0.join(gd_io::workspace::MATERIALS)).into_iter().fold(d, |d, n| d.set_directory(n));
                let f = d.save_file();
                f.into_iter().for_each(|p| self.save_cg_draft(p));
            }
            Ask::Draft => {
                let d = d.set_title("下書きのPSDを置く場所").add_filter("PSD", &["psd"]).set_file_name("立ち絵.psd");
                let d = self.job().map(|j| j.0.join(gd_io::workspace::MATERIALS)).into_iter().fold(d, |d, n| d.set_directory(n));
                let f = d.save_file();
                f.into_iter().for_each(|p| self.save_draft(p));
            }
            Ask::MotionDir => {
                let d = d.set_title("動きを書き出す場所");
                let now = self.motion_dir();
                let near = if now.is_dir() { Some(now) } else { now.parent().map(Path::to_owned) };
                if let Some(p) = near.into_iter().fold(d, |d, n| d.set_directory(n)).pick_folder() {
                    self.stage.iter_mut().for_each(|s| s.dir = Some(p.clone()));
                    self.desk.iter_mut().for_each(|s| s.dir = Some(p.clone()));
                }
            }
            Ask::ExportSelected => {
                let name = self.tab().and_then(|t| Some(t.doc.layer_name(t.doc.layer(*t.sel.first()?)?))).unwrap_or_default();
                let f = self
                    .work_outputs()
                    .into_iter()
                    .fold(d, |d, n| d.set_directory(n))
                    .set_title("選んだものだけ書き出す")
                    .add_filter("PNG", &["png"])
                    .add_filter("JPEG", &["jpg"])
                    .add_filter("SVG", &["svg"])
                    .add_filter("PSD", &["psd"])
                    .set_file_name(format!("{name}.png"))
                    .save_file();
                f.into_iter().for_each(|p| self.export_selected(p));
            }
            Ask::Sai { then } => {
                if let Some(p) = d.set_title("sai2.exeを選んでください").add_filter("sai2", &["exe"]).pick_file() {
                    self.set.sai = Some(p.clone());
                    then.into_iter().for_each(|f| self.launch(&p, &f));
                }
            }
            Ask::Inspect => {
                let f = d.set_title("sai2のPSDを選んでください").add_filter("PSD", &["psd", "psb"]).pick_file();
                f.into_iter().for_each(|p| self.inspect(p));
            }
        }
    }

    /// WinTabを選んでいれば、届いた筆圧を読む。
    fn read_tablet(&mut self, frame: &eframe::Frame) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        self.pressures.clear();
        if self.window == 0
            && let Ok(RawWindowHandle::Win32(h)) = frame.window_handle().map(|h| h.as_raw())
        {
            self.window = h.hwnd.get();
        }
        if !self.set.wintab {
            self.tablet = None;
            return;
        }
        if self.tablet.is_none() {
            self.tablet = Some(gd_pen::Tablet::open(self.window).map_err(|e| self.say(format!("{e}。筆圧はWindows Inkで受け取ります"))));
        }
        if let Some(Ok(t)) = &mut self.tablet {
            self.pressures = t.read();
            self.pressure = self.pressures.last().copied().unwrap_or(self.pressure);
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let p = theme::pal(ui);
        let frame = |c, m| egui::Frame::new().fill(c).inner_margin(m);
        let edge = egui::Margin::symmetric(8, 5);
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_owned()).collect());
        if !dropped.is_empty() || ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            // 引いてきている間は、窓にマウスの動きが届かない。絵の行き先を見せるため、自分で調べ続ける
            let ppp = ctx.pixels_per_point();
            self.over = gd_pen::pointer(self.window).map(|p| egui::pos2(p[0] as f32 / ppp, p[1] as f32 / ppp)).or_else(|| ctx.input(|i| i.pointer.latest_pos()));
            ctx.request_repaint();
        }
        let mut dropped = dropped;
        self.drop_to_batch(&mut dropped);
        self.drop_to_begin(&mut dropped);
        let dropped = self.take_packs(dropped);
        let how = if self.stage_on() {
            How::Motion
        } else if self.cg_on() {
            How::Scene
        } else {
            self.how_to_drop()
        };
        self.read_files(dropped, how);

        egui::Panel::top("menu").exact_size(38.0).frame(frame(p.bar, edge)).show(ui, |ui| self.menu_bar(ui));
        if !self.home && !self.tabs.is_empty() {
            self.leave_home();
        }
        self.coach_view(ui);
        if self.home || self.tabs.is_empty() {
            self.home = true;
            egui::CentralPanel::default().frame(frame(p.panel, egui::Margin::ZERO)).show(ui, |ui| self.home_page(ui));
            if self.dialog.is_none() && !Popup::is_any_open(&ctx) {
                self.home_keys(&ctx);
            }
        } else if self.page_on() {
            egui::Panel::top("tabs").exact_size(30.0).frame(frame(p.head, egui::Margin::ZERO)).show(ui, |ui| self.tab_bar(ui));
            if self.stage_on() {
                self.stage_page(ui)
            } else {
                self.cg_page(ui)
            }
            if self.page_on() && self.dialog.is_none() && !Popup::is_any_open(&ctx) && !ctx.egui_wants_keyboard_input() {
                self.home_keys(&ctx);
                // ボタンを選んでいる時のスペースは、そのボタンを押すのに使う
                if ctx.memory(|m| m.focused().is_none()) && ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                    self.play_page();
                }
            }
        } else {
            let editing = |a: &Self| !a.home && !a.tabs.is_empty();
            egui::Panel::top("options").exact_size(44.0).frame(frame(p.panel, edge)).show(ui, |ui| self.option_bar(ui));
            if !self.hidden && editing(self) {
                egui::Panel::left("tools")
                    .exact_size(if self.set.labels { 78.0 } else { 48.0 })
                    .resizable(false)
                    .frame(frame(p.panel, egui::Margin::same(6)))
                    .show(ui, |ui| self.tool_bar(ui));
                let left = self.set.layers_left;
                if left && editing(self) {
                    egui::Panel::left("layers").exact_size(272.0).resizable(false).frame(frame(p.panel, egui::Margin::ZERO)).show(ui, |ui| self.column(ui, &[2]));
                }
                if editing(self) {
                    egui::Panel::right("side")
                        .exact_size(panels::RIGHT)
                        .resizable(false)
                        .frame(frame(p.panel, egui::Margin::ZERO))
                        .show(ui, |ui| self.column(ui, if left { &[0, 1] } else { &[0, 1, 2] }));
                }
            }
            if editing(self) {
                egui::Panel::top("tabs").exact_size(30.0).frame(frame(p.head, egui::Margin::ZERO)).show(ui, |ui| self.tab_bar(ui));
            }
            if editing(self) {
                egui::Panel::bottom("status").exact_size(33.0).frame(frame(p.bar, egui::Margin::symmetric(10, 1))).show(ui, |ui| self.status_bar(ui));
            }
            if editing(self) {
                egui::CentralPanel::no_frame().show(ui, |ui| self.canvas(ui));
            }
            if editing(self) {
                self.check_view(&ctx);
            }
            if editing(self) {
                self.book(&ctx);
            }
        }
        self.dialogs(&ctx);
        self.toast_area(
            &ctx,
            if self.home {
                24.0
            } else if self.page_on() {
                motion::LOW
            } else {
                46.0
            },
        );
        self.drop_hint(&ctx);
        self.glow(&ctx);
        self.trim_thumbs();
        // バーを引いている間の変更は、離した時に1回分として締める
        if ctx.input(|i| i.pointer.any_released())
            && let Some(t) = self.tabs.get_mut(self.cur)
        {
            t.history.seal();
        }
        self.keys_ready = self.dialog.is_none() && !Popup::is_any_open(&ctx) && ctx.memory(|m| m.has_focus(canvas::canvas_id()));
    }

    fn home_keys(&mut self, ctx: &egui::Context) {
        let keys: Vec<_> =
            ctx.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Key { key, pressed: true, modifiers, .. } = e { Some((*key, *modifiers)) } else { None }).collect());
        for (k, m) in keys {
            if let Some(c) = self.set.keys.find(k, m).filter(|c| self.enabled(*c)) {
                self.run(c, ctx);
            }
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.time = ctx.input(|i| i.time);
        self.receive();
        self.read_mail(ctx);
        self.heed(ctx);
        self.closing_time(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        if !self.headless {
            self.read_tablet(frame);
        }
        self.show(ui);
        let ctx = ui.ctx().clone();
        if self.cut_wait.is_some() && !ctx.input(|i| i.pointer.any_down()) {
            self.settle_cut();
            ctx.request_repaint();
        }
        if self.spot.is_some() && self.spotting().is_none() {
            self.spot = None;
        }
        // しまっている間は、最大化かどうかが分からない
        if let (Some(m), Some(false)) = ctx.input(|i| (i.viewport().maximized, i.viewport().minimized)) {
            self.set.maximized = m;
        }
        if self.set != self.saved_set {
            if self.set.dark != self.saved_set.dark {
                theme::apply(&ctx, self.set.dark);
                self.thumbs.named.clear();
            }
            // バーを引いている間など、続けて変わる物は最後に1回だけ書く
            if !ctx.input(|i| i.pointer.any_down()) {
                self.dir.iter().for_each(|d| self.set.save(d));
                self.saved_set = self.set.clone();
            }
        }
        let again = self.retry.is_some_and(|t| t <= self.time);
        if (self.library != self.saved_library || again) && !ctx.input(|i| i.pointer.any_down()) {
            if let Some(d) = self.dir.clone() {
                let l = self.library.clone();
                self.jobs.write(move || jobs::Msg::Kept(l.save(&d)));
            }
            self.retry = None;
            self.saved_library = self.library.clone();
        }
        let title = match self.tab() {
            Some(t) => format!("{}{} - {NAME}", t.name, if t.is_modified() { " *" } else { "" }),
            None => NAME.into(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        if !self.headless {
            self.ask_os(frame);
        }
    }

    fn on_exit(&mut self) {
        self.dir.iter().for_each(|d| self.set.save(d));
        if self.library != self.saved_library || self.retry.is_some() {
            self.dir.iter().for_each(|d| drop(self.library.save(d)));
        }
        // 閉じるかを聞けないまま終わる時は、控えを残す
        let keep = !self.discard && self.tabs.iter().any(|t| self.unsaved(t));
        if keep {
            self.back_up_now();
        }
        self.jobs.flush();
        if !keep {
            self.jobs.finish();
        }
    }
}
