//! 作業の案内。したいことを選び、手順に沿って進め、前の続きから再開する。
//!
//! 案内は、作業の窓とは別の窓に出す。2つの窓は別々に描き直すので、案内が出ていても筆は遅れない。
//! 案内の窓が持つのは、見せる物の写し（`Sight`）と、押された操作の列（`Act`）だけ。

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use eframe::egui::{
    self, Align as Side, Align2, Color32, Context, Key, Layout, Modifiers, Pos2, Rect, RichText, ScrollArea, Sense, Stroke as Pen, StrokeKind, Ui, ViewportBuilder,
    ViewportCommand, ViewportId, WindowLevel, pos2, vec2,
};
use gd_core::{
    work::{Kind, Kit, Mark, Material, PieceKind, Work},
    *,
};
use gd_io::workspace;
use serde::{Deserialize, Serialize};

use crate::{
    App, Ask, Dialog, NAME, Preview,
    commands::{self, Cmd, MENUS},
    dialogs::{card, text_in},
    jobs::{How, Msg, file_name, stem},
    lessons::{Lesson, knack, lesson, lessons},
    pieces::Row,
    state::{TOOLS, Tool, tool_info},
    templates::{TEMPLATES, paper},
    theme::{bold, checker, font, icon, pal},
    widgets::*,
};

const GREEN: Color32 = Color32::from_rgb(70, 170, 95);
const AMBER: Color32 = Color32::from_rgb(222, 150, 50);
/// 案内の窓の幅
const WIDE: f32 = 344.0;
const SLIM: f32 = 216.0;
/// 作業の窓の、一番狭い幅
const LEAST: f32 = 900.0;

/// 案内を出す場所。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    #[default]
    Window,
    /// 作業の窓の中の、横の欄
    Side,
    Off,
}

/// 案内で押された操作。
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    List,
    Next,
    Skip,
    Back,
    Go(usize),
    Show(&'static str),
    Run(Cmd),
    Outputs,
    Folder,
    Hide,
    LineUp,
    Slim,
    Top,
    /// 部品を選ぶ・足す・1つだけ書き出す・全部を書き出す
    Piece(Id),
    AddPiece(PieceKind),
    ExportPiece(Id),
    ExportPieces,
    /// 今の部品の見た目を、この部品に写す
    GiveLook(Id),
    Key(Key, Modifiers),
}

/// 選んでいる処理の、掛ける前と後の見本。
#[derive(Clone, PartialEq)]
struct Made {
    kind: gd_core::FinishKind,
    size: [u32; 2],
    before: egui::TextureHandle,
    after: egui::TextureHandle,
    /// 見本を描き直した回数
    turn: u32,
}

/// 案内に見せる物の写し。変わった時だけ、案内を描き直す。
#[derive(Clone, Default, PartialEq)]
pub struct Sight {
    work: Option<Work>,
    tool: Option<Tool>,
    /// 選んでいる処理
    made: Option<Made>,
    /// UI素材の部品と、選んでいる部品の種類
    rows: Vec<Row>,
    piece: Option<(Id, PieceKind)>,
    /// 部品を1つだけ見せているか
    solo: bool,
    /// 書き出しフォルダの中の、ファイルの数
    outs: usize,
    slim: bool,
    top: bool,
    window: bool,
}

#[derive(Default)]
pub struct Hub {
    sight: Sight,
    pub acts: Vec<Act>,
    query: String,
    /// 足す部品の一覧を開いているか
    adding: bool,
    /// 見た目を写す相手を選んでいるか
    giving: bool,
    /// 最後に見た、案内の窓の場所と大きさ
    seen: (Option<Pos2>, Option<egui::Vec2>),
}

/// `App`が持つ、案内と作業の状態。
pub struct Coach {
    pub hub: Arc<Mutex<Hub>>,
    /// 開いている作業
    pub works: std::collections::BTreeMap<PathBuf, Work>,
    /// この起動の間だけ閉じた・出した
    shut: bool,
    called: bool,
    /// 案内の窓が出ているか
    open: bool,
    /// この起動で、もう窓を並べたか
    lined: bool,
    /// 並べた窓の大きさに、絵の表示を合わせ終える時刻
    refit: f64,
    /// 窓に指定する場所と大きさ。使う人が動かしても、ここは変えない
    at: Option<Pos2>,
    size: egui::Vec2,
    /// 光らせている所と、消える時刻
    glow: Option<(&'static str, f64)>,
    list: Option<Vec<Entry>>,
    focused: bool,
    outs: usize,
    /// 見本の元にした作品と、選んでいた処理
    made: Option<(Made, gd_core::Id, std::sync::Arc<Document>)>,
}
impl Default for Coach {
    fn default() -> Self {
        Coach {
            hub: Default::default(),
            made: None,
            works: Default::default(),
            shut: false,
            called: false,
            open: false,
            lined: false,
            refit: 0.0,
            at: None,
            size: vec2(WIDE, 640.0),
            glow: None,
            list: None,
            focused: true,
            outs: 0,
        }
    }
}

/// 「続きから」の1つ。
struct Entry {
    dir: PathBuf,
    work: Result<Work, String>,
    file: Option<PathBuf>,
}

/// 作業の始まりの形。
#[derive(Clone, Copy)]
enum From {
    Blank(u32, u32),
    /// 幅と高さのmm
    Paper(f64, f64),
    Template(&'static str),
    /// 同人誌の表紙。本の形は、`Begin`で決める
    Cover,
    /// 部品1つ
    Piece(PieceKind),
    /// 選んだ絵
    Files,
}
type Choice = (&'static str, &'static str, From);

const PARTS: &[Choice] = &[
    ("ボタン", "4つの状態と、伸ばせる形", From::Piece(PieceKind::Button)),
    ("枠・窓", "会話の窓、お知らせの枠", From::Piece(PieceKind::Frame)),
    ("くり返す模様", "背景に敷きつめる1ます", From::Piece(PieceKind::Pattern)),
    ("ゲージ", "体力や残り時間の棒", From::Piece(PieceKind::Gauge)),
    ("アイコン", "印、しるし、飾り", From::Piece(PieceKind::Icon)),
    ("ドット絵", "ます目に色を置いて描く", From::Piece(PieceKind::Dots)),
    ("まっさらな所から", "背景は透明。自由に並べる", From::Blank(1200, 1000)),
    ("ボタンと枠のセット", "できている物を変えて作る", From::Template("ボタンと枠のセット")),
    ("体力の棒と操作の表示", "ゲーム中に重ねる部品", From::Template("体力の棒と操作の表示")),
    ("会話画面", "名前と文章の窓、ボタン", From::Template("会話画面")),
    ("メニュー画面", "一覧、持ち物のます目", From::Template("メニュー画面")),
    ("タイトル画面", "題名とボタン、絵の枠", From::Template("タイトル画面")),
];
const LOGO: &[Choice] = &[
    ("横長", "タイトル画面や、画像の上に置く時", From::Blank(1600, 800)),
    ("正方形", "アイコンやSNSに使う時", From::Blank(1200, 1200)),
    ("縦長", "表紙や、スマホの縦の画面に使う時", From::Blank(800, 1600)),
];
const FINISH: &[Choice] = &[
    ("お知らせ（正方形）", "SNSに載せる、文字入りの画像", From::Template("お知らせ（正方形）")),
    ("年賀状", "はがきの大きさ。印刷用", From::Template("年賀状")),
    ("同人誌の表紙", "B5・A5。裏表紙と背も作れます", From::Cover),
    ("お品書き", "即売会のお知らせに", From::Template("お品書き")),
    ("スタンプ（8個）", "申し込みに要る大きさのひと揃い", From::Template("スタンプ（8個）")),
    ("Xのヘッダー", "プロフィールの上の、横長の画像", From::Template("Xのヘッダー")),
    ("動画の表紙", "小さくても読める、大きな文字", From::Template("動画の表紙")),
    ("ストーリー", "スマホいっぱいの、縦長の画像", From::Template("ストーリー")),
    ("縦長の投稿（白紙）", "1080×1350。SNSで大きく見えます", From::Blank(1080, 1350)),
    ("はがき（白紙）", "100×148mm。印刷用", From::Paper(100.0, 148.0)),
    ("横長の画面（白紙）", "1920×1080", From::Blank(1920, 1080)),
    ("正方形（白紙）", "1080×1080", From::Blank(1080, 1080)),
];
const PUPPET: &[Choice] =
    &[("分けて描いたPSDから", "髪や目などを、レイヤーに分けた絵がある時", From::Files), ("これから描く", "sai2で描くための、下書きのPSDを作れます", From::Blank(2000, 2400))];
const SCENE: &[Choice] =
    &[("描いた絵から", "奥・人物・手前に分けたPSDか、PNG。1枚の絵でも作れます", From::Files), ("これから描く", "sai2で描くための、下書きのPSDを作れます", From::Blank(2560, 1440))];
const PROCESS: &[Choice] = &[("画像を選ぶ", "PSD・PNG・JPEG・WebP・BMP。何枚でも選べます", From::Files)];

/// 作業を始める前の設定。
#[derive(Clone)]
pub struct Begin {
    pub kind: Kind,
    pub name: String,
    pub pick: usize,
    /// ロゴの文字
    pub words: String,
    pub files: Vec<PathBuf>,
    pub cover: crate::templates::Cover,
}
impl Begin {
    pub fn new(kind: Kind) -> Begin {
        Begin { kind, name: String::new(), pick: 0, words: String::new(), files: vec![], cover: Default::default() }
    }
    fn choices(&self) -> &'static [Choice] {
        match self.kind {
            Kind::Parts => PARTS,
            Kind::Logo => LOGO,
            Kind::Finish => FINISH,
            Kind::Puppet => PUPPET,
            Kind::Scene => SCENE,
            _ => PROCESS,
        }
    }
    fn from(&self) -> From {
        self.choices()[self.pick.min(self.choices().len() - 1)].2
    }
    pub fn needs_files(&self) -> bool {
        matches!(self.from(), From::Files)
    }
    /// 名前を決めていない時の名前。
    fn hint(&self) -> String {
        let logo = self.words.split_whitespace().collect::<String>();
        match (self.needs_files(), self.files.first()) {
            (true, Some(f)) => stem(f),
            _ if self.kind == Kind::Logo && !logo.is_empty() => logo.chars().take(20).collect(),
            _ => match self.kind {
                Kind::Parts => match self.from() {
                    From::Piece(k) => k.name(),
                    _ => "UI素材",
                },
                Kind::Logo => "ロゴ",
                Kind::Puppet => "立ち絵",
                Kind::Scene => "イベントCG",
                Kind::Finish => self.choices()[self.pick.min(self.choices().len() - 1)].0,
                _ => "画像",
            }
            .into(),
        }
    }
    fn title(&self) -> String {
        let n = self.name.trim();
        gd_export::safe_name(&if n.is_empty() { self.hint() } else { n.to_owned() }, "作業")
    }
}

/// 始め方の数。
pub fn choices(k: Kind) -> usize {
    Begin::new(k).choices().len()
}

/// 絵を読んだ後に作る作業。
#[derive(Clone, PartialEq)]
pub struct Fresh {
    pub work: Work,
    pub base: PathBuf,
    pub name: String,
}

fn kit_tools(k: Kit) -> &'static [Tool] {
    use Tool::*;
    match k {
        Kit::Picture => &[Select, Region, Warp, Brush, Eraser, Drop, Hand],
        Kit::Parts | Kit::Letter => &[Select, Text, Shape, Pen, Fill, Drop, Hand],
        Kit::Tile => &[Select, Region, Text, Shape, Pen, Brush, Eraser, Fill, Drop, Hand],
        Kit::Dots => &[Select, Region, Brush, Eraser, Fill, Drop, Hand],
        Kit::Compose => &[Select, Region, Warp, Text, Shape, Fill, Drop, Hand],
        // 動きの画面には道具がない。「編集に戻る」で描き直す時は、全部を出す
        Kit::Motion => &[],
    }
}
fn kit_menus(k: Kit) -> &'static [&'static str] {
    match k {
        Kit::Picture => &["レイヤー", "選択", "効果", "画像処理"],
        Kit::Parts => &["レイヤー", "部品", "効果", "文字"],
        Kit::Tile => &["レイヤー", "部品", "効果", "画像処理", "文字"],
        Kit::Dots => &["レイヤー", "部品", "選択"],
        Kit::Letter => &["レイヤー", "効果", "文字"],
        Kit::Compose => &["レイヤー", "部品", "選択", "効果", "画像処理", "文字"],
        Kit::Motion => &[],
    }
}
/// いつも出すメニュー。
const ALWAYS: [&str; 4] = ["ファイル", "編集", "表示", "ヘルプ"];

fn ago(then: u64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    match now.saturating_sub(then) / 60 {
        _ if then == 0 => String::new(),
        0 => "たった今".into(),
        m @ 1..60 => format!("{m}分前"),
        m @ 60..1440 => format!("{}時間前", m / 60),
        m => format!("{}日前", m / 1440),
    }
}
fn count_files(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |d| d.flatten().count())
}
fn lock(h: &Mutex<Hub>) -> MutexGuard<'_, Hub> {
    h.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn guide_id() -> ViewportId {
    ViewportId::from_hash_of("coach")
}

// ---- 作業

impl App {
    /// 今の作品の作業と、そのフォルダ。
    pub fn job(&self) -> Option<(&PathBuf, &Work)> {
        self.coach.works.get_key_value(self.tab()?.work.as_ref()?)
    }
    pub fn work_outputs(&self) -> Option<PathBuf> {
        self.job().map(|j| j.0.join(workspace::OUTPUTS))
    }

    // ---- 道具を絞る

    /// 今の手順の、道具の組。絞らない時はNone。
    pub fn kit_of_now(&self) -> Option<Kit> {
        let k = self.job()?.1.kit().filter(|k| *k != Kit::Motion)?;
        Some(if k == Kit::Parts { self.piece_kind().map_or(k, PieceKind::kit) } else { k })
    }
    pub fn all_tools(&self) -> bool {
        self.job().is_none_or(|j| self.set.all_tools.contains(&j.1.kind))
    }
    pub fn show_all_tools(&mut self, on: bool) {
        let Some(k) = self.job().map(|j| j.1.kind) else { return };
        if on {
            self.set.all_tools.insert(k);
        } else {
            self.set.all_tools.remove(&k);
        }
    }
    fn narrowed(&self) -> Option<Kit> {
        self.kit_of_now().filter(|_| !self.all_tools())
    }
    pub fn tool_shown(&self, t: Tool) -> bool {
        self.narrowed().is_none_or(|k| kit_tools(k).contains(&t))
    }
    pub fn menu_shown(&self, name: &str) -> bool {
        self.narrowed().is_none_or(|k| ALWAYS.contains(&name) || kit_menus(k).contains(&name))
    }
    /// 今の画面のどこかに出ている機能か。
    pub fn cmd_shown(&self, c: Cmd) -> bool {
        if let Cmd::Tool(t) = c {
            return self.tool_shown(t);
        }
        let mut homes = MENUS.iter().filter(|m| m.1.contains(&Some(c))).peekable();
        homes.peek().is_none() || homes.any(|m| self.menu_shown(m.0))
    }

    // ---- 作業を始める・続ける

    pub fn begin_work(&mut self, b: &Begin) {
        let (base, name) = (self.set.work_base(), b.title());
        let work = Work::new(b.kind, &name);
        self.coach.shut = false;
        let (w, h) = match b.from() {
            From::Files => return self.read_files(b.files.clone(), How::Begin(Box::new(Fresh { work, base, name }))),
            From::Blank(w, h) => (w, h),
            _ => (1920, 1080),
        };
        let back = (b.kind == Kind::Finish).then_some(Color::WHITE);
        let mut doc = Document::new(&name, w, h, back);
        match b.from() {
            From::Template(t) => {
                if let Some(t) = TEMPLATES.iter().find(|x| x.name == t) {
                    doc = t.build(&self.family());
                }
            }
            From::Paper(w, h) => {
                let s = paper(w, h, 350.0, 3.0);
                let d = &mut doc.screens[0];
                (d.width, d.height, d.print, d.background) = (s.width, s.height, s.print, Some(Color::WHITE));
            }
            From::Cover => doc = b.cover.build(&self.family()),
            From::Piece(k) => {
                doc.screens.clear();
                crate::templates::piece(&mut doc, k, &self.family());
            }
            _ => {}
        }
        if b.kind == Kind::Parts {
            doc.screens.iter_mut().filter(|s| s.piece.is_none()).for_each(|s| s.piece = Some(PieceKind::Set));
        }
        let mut work = work;
        let dir = match workspace::create(&base, &name, &mut work) {
            Ok(d) => d,
            Err(e) => return self.trouble("作業を始められませんでした", e.0),
        };
        let name = work.name.clone();
        self.coach.works.insert(dir.clone(), work);
        let i = self.open_doc(&name, doc);
        if b.kind == Kind::Logo {
            self.first_words(if b.words.trim().is_empty() { "ロゴ" } else { b.words.trim() });
        }
        // まだ何もしていない所を、始まりにする
        let t = &mut self.tabs[i];
        t.history = History::new();
        t.first = t.doc.clone();
        self.tool = Tool::Select;
        self.save(i, Some(workspace::new_file(&dir, &name)));
        self.enter_work();
    }
    /// ロゴの文字を、画面の中央に大きく置く。
    fn first_words(&mut self, s: &str) {
        let (font, weight) = self.new_font();
        let t = &mut self.tabs[self.cur];
        let (w, h) = (t.doc.screens[0].width as f64, t.doc.screens[0].height as f64);
        let text = |size| {
            Content::Text(Text {
                text: s.into(),
                font: font.clone(),
                weight,
                size,
                fill: Fill::Solid(Color::hex(crate::DARK)),
                align: gd_core::Align::Start,
                vertical: h > w * 1.5,
                line_height: 1.25,
                ..Default::default()
            })
        };
        let id = t.add("文字を追加", text(100.0), |_| {});
        let fit = |t: &mut crate::state::Tab| t.doc.layer(id).cloned().and_then(|l| t.renderer.local_box(&t.doc, &l));
        let Some(b) = fit(t).filter(|b| b.width() > 0.0 && b.height() > 0.0) else { return };
        let size = (100.0 * (w * 0.8 / b.width()).min(h * 0.6 / b.height())).clamp(8.0, 1200.0).round();
        t.doc.layer_mut(id).into_iter().for_each(|l| l.content = text(size));
        if let Some(b) = fit(t) {
            let at = kurbo::Point::new(w / 2.0, h / 2.0) - b.center().to_vec2();
            t.doc.layer_mut(id).into_iter().for_each(|l| l.xf = Xf::at(at.x.round(), at.y.round()));
        }
    }
    pub(crate) fn trouble(&mut self, title: &str, text: String) {
        self.dialog = Some(Dialog::Message { title: title.into(), text });
    }

    /// 作業の続きを開く。
    pub fn resume(&mut self, dir: &Path) {
        let w = match workspace::open(dir) {
            Ok(w) => w,
            Err(e) => return self.trouble("作業を開けませんでした", e.0),
        };
        self.coach.shut = false;
        let Some(file) = workspace::latest(dir, &w) else {
            return self.trouble("作業を開けませんでした", format!("「{}」の中に、作品ファイルがありません。", dir.join(workspace::WORKS).display()));
        };
        // 開いている作品なら、そこへ戻る
        if let Some(i) = self.tabs.iter().position(|t| t.work.as_deref() == Some(dir)) {
            self.show_tab(i);
            return self.enter_work();
        }
        self.read_files(vec![file], How::Open);
    }

    /// 作品の場所から、作業に結び付ける。開いた時と、保存した時に呼ぶ。
    pub fn link_work(&mut self, i: usize) {
        let Some(t) = self.tabs.get_mut(i) else { return };
        let known = t.work.take();
        let Some((dir, file)) = t.path.as_deref().and_then(|p| Some((workspace::of(p)?, file_name(p)))) else { return };
        if !self.coach.works.contains_key(&dir) {
            match workspace::open(&dir) {
                Ok(w) => drop(self.coach.works.insert(dir.clone(), w)),
                Err(e) => return self.say(e.0),
            }
        }
        self.tabs[i].work = Some(dir.clone());
        if known.as_ref() != Some(&dir) {
            self.show_pieces(i);
        }
        self.set.remember_work(&dir);
        if let Some(w) = self.coach.works.get_mut(&dir) {
            w.touch(&file);
        }
        self.coach.outs = count_files(&dir.join(workspace::OUTPUTS));
        self.keep_work(&dir);
    }
    fn keep_work(&mut self, dir: &Path) {
        let Some(w) = self.coach.works.get_mut(dir) else { return };
        w.touched = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let (w, dir) = (w.clone(), dir.to_owned());
        self.jobs.write(move || Msg::WorkKept(workspace::keep(&dir, &w)));
    }
    /// 作業の画面にする。動く立ち絵は、動きの画面を開く。
    pub fn enter_work(&mut self) {
        self.show_step();
        self.look_for_changes();
    }
    /// 読んだ絵を、作業のフォルダの作品にする。`i`は新しく開いた作品。
    pub fn adopt(&mut self, dir: &Path, i: usize) {
        let name = gd_export::safe_name(&self.tabs[i].name, "作品");
        // 描く前に作った空の作品は、置き換える
        let empty = |t: &crate::state::Tab| t.work.as_deref() == Some(dir) && t.doc.screens.iter().all(|s| s.layers.is_empty());
        let uid = self.tabs[i].uid;
        let old = self.tabs.iter().position(empty).filter(|&o| o != i);
        let file = match old.and_then(|o| self.tabs[o].path.clone()) {
            Some(p) => p,
            None => workspace::new_file(dir, &name),
        };
        if let Some(o) = old {
            self.drop_tab(o);
        }
        if let Some(i) = self.tabs.iter().position(|t| t.uid == uid) {
            self.show_tab(i);
            self.save(i, Some(file));
        }
    }
    pub fn add_materials(&mut self, dir: &Path, list: Vec<Material>) {
        if let Some(w) = self.coach.works.get_mut(dir).filter(|_| !list.is_empty()) {
            w.materials.extend(list);
            self.keep_work(dir);
        }
    }

    // ---- 手順を進める

    /// 今の手順に合う画面にする。
    fn show_step(&mut self) {
        let Some((kind, step)) = self.job().map(|j| (j.1.kind, j.1.step)) else { return };
        if kind == Kind::Puppet {
            if !self.stage_on() {
                self.open_stage();
            }
            self.stage.iter_mut().filter(|s| s.step != step - 1).for_each(|s| s.go(step - 1));
        }
        if kind == Kind::Scene {
            self.cg_step(step);
        }
        if kind == Kind::Parts {
            let seam = step == 3 && self.piece_kind() == Some(PieceKind::Pattern);
            self.tabs[self.cur].seam = seam;
        }
        if let Some(d) = self.work_outputs() {
            self.coach.outs = count_files(&d);
        }
    }
    /// 進む前に足りない物。
    fn lack(&self) -> Option<&'static str> {
        let (_, w) = self.job()?;
        // 何も置いていない紙は、中身に数えない
        let bare = |l: &Layer| l.paint().is_some_and(|p| p.is_empty());
        let t = self.tab()?;
        let empty = t.doc.screens.iter().filter(|s| w.piece.is_none_or(|p| p == s.id)).all(|s| s.layers.iter().all(bare));
        (empty && !w.is_last()).then_some(match w.kind {
            Kind::Puppet => "先に、分けて描いたPSDを選んでください",
            Kind::Scene => "先に、動かす絵を選んでください",
            Kind::Finish => "先に、絵や文字を1つ置いてください",
            _ => "まだ何も描かれていません。1つ作ってから進みましょう",
        })
    }
    pub fn step_next(&mut self, mark: Mark) {
        if let Some(why) = self.lack() {
            return self.say(why.into());
        }
        self.change_work(|w| w.next(mark));
        // 区切りごとに、自動で保存する
        self.finish_typing();
        if self.tab().is_some_and(|t| t.is_modified() && t.path.is_some()) {
            self.save(self.cur, None);
        }
    }
    pub(crate) fn change_work(&mut self, f: impl FnOnce(&mut Work)) {
        let Some(dir) = self.job().map(|j| j.0.clone()) else { return };
        let mut moved = false;
        if let Some(w) = self.coach.works.get_mut(&dir) {
            let was = w.step;
            f(w);
            moved = w.step != was;
        }
        self.keep_work(&dir);
        self.show_step();
        // 作業の途中で、元の絵をsai2で直していることがある
        if moved {
            self.look_for_changes();
        }
    }

    // ---- 元の絵の変更

    fn look_for_changes(&mut self) {
        let Some((_, w)) = self.job() else { return };
        let Some(name) = w.materials.iter().find(|m| workspace::is_old(m)).map(|m| file_name(&m.from)) else { return };
        self.say_with(format!("元の絵「{name}」が描き直されています"), "取り込む", Cmd::Renew);
        self.toast.iter_mut().for_each(|t| t.until += 20.0);
    }
    pub fn renew_materials(&mut self) {
        let Some(dir) = self.job().map(|j| j.0.clone()) else { return };
        let Some(w) = self.coach.works.get_mut(&dir) else { return };
        let (mut done, mut bad) = (vec![], None);
        for m in w.materials.iter_mut().filter(|m| workspace::is_old(m)) {
            match workspace::renew(&dir, m) {
                Ok(p) => done.push(p),
                Err(e) => bad = Some(e.0),
            }
        }
        self.keep_work(&dir);
        match (bad, done.len()) {
            (Some(e), _) => self.trouble("取り込めない絵がありました", e),
            (None, 0) => self.say("元の絵は、変わっていません".into()),
            (None, n) => self.say(format!("描き直した絵を{n}枚取り込みました。前の写しは「素材」に残しています")),
        }
        self.jobs.look_again(done);
    }
}

// ---- 案内の窓

impl App {
    /// 案内が出ているか。
    pub fn coach_on(&self) -> bool {
        self.tab().is_some() && !self.coach.shut && (self.coach.called || self.set.coach != Place::Off && self.job().is_some())
    }
    fn in_window(&self) -> bool {
        self.set.coach != Place::Side
    }
    pub fn call_coach(&mut self, ctx: &Context) {
        if self.coach_on() && self.in_window() && self.coach.open {
            ctx.send_viewport_cmd_to(guide_id(), ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd_to(guide_id(), ViewportCommand::Focus);
        } else if self.coach_on() {
            (self.coach.shut, self.coach.called) = (true, false);
        } else {
            (self.coach.shut, self.coach.called) = (false, true);
        }
    }

    /// 案内で押されたのと同じ操作を行う（検査用）。
    pub fn heed_all(&mut self, acts: Vec<Act>) {
        lock(&self.coach.hub).acts.extend(acts);
        let ctx = self.jobs.context().clone();
        self.heed(&ctx);
    }
    /// 案内で押された操作を行う。
    pub fn heed(&mut self, ctx: &Context) {
        let acts = std::mem::take(&mut lock(&self.coach.hub).acts);
        for a in acts {
            // 作業の窓で答えを待っている間は、先に進めない
            if self.dialog.is_some() && !matches!(a, Act::Hide | Act::Slim | Act::Top | Act::LineUp | Act::Key(..)) {
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
                continue;
            }
            match a {
                Act::List => {
                    self.finish_typing();
                    self.home = true;
                }
                Act::Next => self.step_next(Mark::Done),
                Act::Skip => self.step_next(Mark::Skipped),
                Act::Back => self.change_work(Work::back),
                Act::Go(n) => self.change_work(|w| w.go(n)),
                Act::Show(s) => self.show_spot(ctx, s),
                Act::Run(c) => {
                    // 絵が1つだけなら、選ぶ手間を省く
                    if !self.enabled(c)
                        && let Some(t) = self.tabs.get_mut(self.cur).filter(|t| t.sel.is_empty())
                        && let [l] = &t.doc.screens[0].layers[..]
                    {
                        let id = l.id;
                        t.select(vec![id]);
                    }
                    self.run(c, ctx);
                }
                Act::Outputs => self.work_outputs().iter().for_each(|d| crate::panels::open_folder(d)),
                Act::Folder => self.job().map(|j| j.0.clone()).iter().for_each(|d| crate::panels::open_folder(d)),
                Act::Hide => {
                    (self.coach.shut, self.coach.called) = (true, false);
                    let key = self.set.keys.show(Cmd::Coach).to_owned();
                    self.say(format!("案内を閉じました。右上の本の印{}で、また出せます", if key.is_empty() { String::new() } else { format!("か、{key}キー") }));
                }
                Act::LineUp => {
                    self.line_up(ctx);
                    ctx.send_viewport_cmd_to(guide_id(), ViewportCommand::InnerSize(self.coach.size));
                    if let Some(at) = self.coach.at {
                        ctx.send_viewport_cmd_to(guide_id(), ViewportCommand::OuterPosition(at));
                    }
                }
                Act::Slim => {
                    self.set.coach_slim = !self.set.coach_slim;
                    let high = lock(&self.coach.hub).seen.1.map_or(self.coach.size.y, |s| s.y);
                    self.coach.size = vec2(if self.set.coach_slim { SLIM } else { WIDE }, high);
                    ctx.send_viewport_cmd_to(guide_id(), ViewportCommand::InnerSize(self.coach.size));
                }
                Act::Top => self.set.coach_top = !self.set.coach_top,
                Act::Piece(id) => self.choose_piece(id),
                Act::AddPiece(k) => self.run(Cmd::AddPiece(k), ctx),
                Act::ExportPiece(id) => self.export_piece(id),
                Act::ExportPieces => self.export_pieces(),
                Act::GiveLook(to) => self.give_look(to),
                Act::Key(k, m) => {
                    let safe = |c: &Cmd| matches!(c, Cmd::Save | Cmd::Undo | Cmd::Redo | Cmd::NextStep | Cmd::Coach | Cmd::Tool(_));
                    if let Some(c) = self.set.keys.find(k, m).filter(safe).filter(|c| self.dialog.is_none() && self.enabled(*c)) {
                        self.run(c, ctx);
                    }
                }
            }
            ctx.request_repaint_of(ViewportId::ROOT);
        }
    }

    /// 2つの窓を、重ならないように並べる。場所が分からない時や、狭い時は、できる範囲で置く。
    fn line_up(&mut self, ctx: &Context) {
        let v = ctx.input_for(ViewportId::ROOT, |i| (i.viewport().monitor_size, i.viewport().outer_rect, i.viewport().inner_rect));
        let (Some(all), Some(out), Some(inner)) = v else { return };
        let guide = self.coach.size.x;
        // 1枚目の画面にいない時は、場所を正しく計算できないので、作業の窓を動かさない
        if !Rect::from_min_size(Pos2::ZERO, all).contains(out.center()) {
            self.coach.at = Some(out.min + vec2(24.0, 90.0));
            return;
        }
        // タスクバーの分を残す
        let (edge, high) = (out.size() - inner.size(), all.y - 52.0);
        let wide = all.x - guide - edge.x * 2.0;
        self.coach.size.y = (high - edge.y).max(360.0);
        if wide < LEAST {
            self.coach.at = Some(pos2((all.x - guide - edge.x - 8.0).max(0.0), 60.0));
            self.coach.size.y = (high - 120.0).max(320.0);
            return;
        }
        self.coach.at = Some(Pos2::ZERO);
        for c in [ViewportCommand::Maximized(false), ViewportCommand::OuterPosition(pos2(guide + edge.x, 0.0)), ViewportCommand::InnerSize(vec2(wide, (high - edge.y).max(560.0)))]
        {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, c);
        }
    }

    /// 選んでいる処理の見本。作品が変わった時だけ描き直す。
    fn made_now(&mut self, ctx: &egui::Context) -> Option<Made> {
        let t = self.tab().filter(|_| !self.page_on())?;
        let (id, kind) = t.one().and_then(|l| Some((l.id, l.finish()?.kind)))?;
        let old = self.coach.made.take();
        let t = &self.tabs[self.cur];
        if let Some((m, i, d)) = old.as_ref().filter(|(m, i, _)| *i == id && m.kind == kind)
            && (**d == t.doc || t.bare || ctx.input(|i| i.pointer.any_down()))
        {
            self.coach.made = Some((m.clone(), *i, d.clone()));
            return Some(m.clone());
        }
        self.tabs[self.cur].refresh();
        let t = &self.tabs[self.cur];
        // この処理と、後から掛かる物を外した絵が、掛ける前になる
        let p = t.doc.place(id)?;
        let list = p.parent.and_then(|i| t.doc.layer(i)).map_or(&t.doc.screen(p.screen)?.layers[..], |l| l.children());
        let above: Vec<gd_core::Id> = list[p.index + 1..].iter().map(|l| l.id).collect();
        let with: Vec<gd_core::Id> = above.iter().copied().chain([id]).collect();
        let scene = t.scene(p.screen)?;
        let image = |hide: &[gd_core::Id]| {
            let (w, h, px, _) = scene.preview(hide, 300);
            egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px)
        };
        let (a, b) = (image(&with), image(&above));
        let doc = std::sync::Arc::new(t.doc.clone());
        let size = a.resolution().map(|v| v as u32);
        let o = egui::TextureOptions::LINEAR;
        let m = match old {
            Some((mut m, ..)) => {
                m.before.set(a, o);
                m.after.set(b, o);
                Made { kind, size, turn: m.turn.wrapping_add(1), ..m }
            }
            None => Made { kind, size, before: ctx.load_texture("before", a, o), after: ctx.load_texture("after", b, o), turn: 0 },
        };
        self.coach.made = Some((m.clone(), id, doc));
        Some(m)
    }

    /// 毎回の描画で、案内を出す。横の欄に出す時は`ui`の左に場所を取る。
    pub fn coach_view(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // 動きの画面で手順が変わったら、案内も合わせる
        if self.stage_on()
            && let (Some(s), Some((_, w))) = (self.stage.as_ref().map(|s| s.step + 1), self.job())
            && w.kind == Kind::Puppet
            && w.step != s
        {
            self.change_work(|w| w.go(s));
        }
        if let (Some(s), Some((_, w))) = (self.cg_work(), self.job())
            && w.kind == Kind::Scene
            && w.step != s
        {
            self.change_work(|w| w.go(s));
        }
        self.follow_pieces();
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        if focused && !self.coach.focused && self.dialog.is_none() {
            self.look_for_changes();
        }
        self.coach.focused = focused;

        let on = self.coach_on();
        let window = self.in_window();
        if (!on || !window) && std::mem::take(&mut self.coach.open) {
            // 次に出す時は、同じ場所に同じ大きさで出す
            let (at, size) = std::mem::take(&mut lock(&self.coach.hub).seen);
            self.coach.at = at.or(self.coach.at);
            self.coach.size = size.unwrap_or(self.coach.size);
        }
        if self.time < self.coach.refit {
            self.tabs[self.cur].view.fit = Some(None);
            ctx.request_repaint();
        }
        if !on {
            return;
        }
        let made = self.made_now(&ctx);
        let now = Sight {
            made,
            rows: self.piece_rows(),
            piece: self.piece_kind().zip(self.tab()).map(|(k, t)| (t.screen, k)),
            solo: self.tab().is_some_and(|t| t.solo),
            work: self.job().map(|j| j.1.clone()),
            tool: (!self.page_on()).then_some(self.tool),
            outs: self.coach.outs,
            slim: self.set.coach_slim && window,
            top: self.set.coach_top,
            window,
        };
        {
            let mut h = lock(&self.coach.hub);
            if h.sight != now {
                h.sight = now;
                if window {
                    ctx.request_repaint_of(guide_id());
                }
            }
        }
        if !window {
            let p = pal(ui);
            let hub = self.coach.hub.clone();
            egui::Panel::left("coach").exact_size(300.0).resizable(false).frame(egui::Frame::new().fill(p.panel)).show(ui, |ui| coach_ui(ui, &mut lock(&hub)));
            self.heed(&ctx);
            return;
        }
        if !self.coach.open {
            self.coach.open = true;
            if self.set.coach_line_up && !self.headless && !std::mem::replace(&mut self.coach.lined, true) {
                self.coach.refit = self.time + 0.7;
                self.line_up(&ctx);
            }
        }
        let mut b = ViewportBuilder::default()
            .with_title(format!("案内 - {NAME}"))
            .with_inner_size(self.coach.size)
            .with_min_inner_size([SLIM, 300.0])
            .with_window_level(if self.set.coach_top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
        if let Some(at) = self.coach.at {
            b = b.with_position(at);
        }
        let hub = self.coach.hub.clone();
        ctx.show_viewport_deferred(guide_id(), b, move |ui, _| {
            let mut h = lock(&hub);
            let ctx = ui.ctx().clone();
            let fill = pal(ui).panel;
            egui::CentralPanel::default().frame(egui::Frame::new().fill(fill)).show(ui, |ui| coach_ui(ui, &mut h));
            // 1つの窓に埋め込まれている時は、作業の窓の入力を横取りしない
            let (typing, own) = (ctx.egui_wants_keyboard_input(), ctx.viewport_id() != ViewportId::ROOT);
            ctx.input(|i| {
                if !own {
                    return;
                }
                if i.viewport().close_requested() {
                    h.acts.push(Act::Hide);
                }
                if i.viewport().minimized != Some(true) {
                    h.seen = (i.viewport().outer_rect.map(|r| r.min), i.viewport().inner_rect.map(|r| r.size()));
                }
                if !typing {
                    h.acts.extend(i.events.iter().filter_map(|e| match e {
                        egui::Event::Key { key, pressed: true, modifiers, .. } => Some(Act::Key(*key, *modifiers)),
                        _ => None,
                    }));
                }
            });
            if !h.acts.is_empty() {
                ctx.request_repaint_of(ViewportId::ROOT);
            }
        });
    }

    // ---- 場所を見る

    fn show_spot(&mut self, ctx: &Context, name: &'static str) {
        // 隠れていたら、出してから光らせる
        self.hidden = false;
        if let Some(i) = ["色", "プロパティ", "レイヤー"].iter().position(|n| *n == name) {
            self.fold[i] = false;
        } else if !TOOLS.iter().flatten().any(|t| t.name == name) && !name.starts_with("メニュー") {
            self.fold[1] = false;
        }
        self.coach.glow = Some((name, self.time + 4.0));
        ctx.data_mut(|d| d.insert_temp(seek_id(), name.to_owned()));
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
    }
    /// 光らせている所に、枠を描く。
    pub fn glow(&mut self, ctx: &Context) {
        let Some((name, until)) = self.coach.glow else { return };
        let left = until - self.time;
        // 出てくるまで、少し待つ
        let r = marked(ctx, name);
        if left <= 0.0 || r.is_none() && left < 3.5 {
            self.coach.glow = None;
            ctx.data_mut(|d| d.remove::<String>(seek_id()));
            if r.is_none() {
                self.say(format!("「{name}」は、今は出ていません。「選択」の道具で、直したい物を先にクリックしてください"));
            }
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(40));
        let Some(r) = r else { return };
        let k = ((left * 5.0).sin() * 0.5 + 0.5) as f32;
        let q = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("glow")));
        let r = r.expand(3.0).intersect(ctx.content_rect().shrink(2.0));
        q.rect_filled(r, 6.0, AMBER.gamma_multiply(0.08 + 0.12 * k));
        q.rect_stroke(r, 6.0, Pen::new(2.0 + 2.0 * k, AMBER), StrokeKind::Inside);
    }
}

// ---- 案内の中身

fn coach_ui(ui: &mut Ui, h: &mut Hub) {
    let p = pal(ui);
    let s = h.sight.clone();
    let mut acts = vec![];
    let kind = s.piece.map(|p| p.1);
    ui.spacing_mut().item_spacing.y = 5.0;
    let pad = |x, y| egui::Frame::new().inner_margin(egui::Margin::symmetric(x, y));
    egui::Panel::top("coach-head").frame(pad(10, 6).fill(p.head)).show(ui, |ui| {
        ui.horizontal(|ui| {
            if sized_icon(ui, "home", false, Tip { name: "作業の一覧", help: "作業を選ぶ所へ戻る。今の作業は開いたままです", ..Default::default() }, 26.0, 17.0).clicked()
            {
                acts.push(Act::List);
            }
            ui.with_layout(Layout::right_to_left(Side::Center), |ui| {
                if s.window {
                    if sized_icon(ui, "panel", s.slim, Tip { name: "手順だけにする", help: "説明を隠して、細い窓にする", ..Default::default() }, 26.0, 16.0).clicked()
                    {
                        acts.push(Act::Slim);
                    }
                    if sized_icon(ui, "lock", s.top, Tip { name: "いつも手前に出す", help: "ほかの窓の後ろに隠れないようにする", ..Default::default() }, 26.0, 16.0).clicked()
                    {
                        acts.push(Act::Top);
                    }
                    if sized_icon(ui, "ac", false, Tip { name: "窓を並べる", help: "作業の窓と、重ならないように並べる", ..Default::default() }, 26.0, 16.0).clicked()
                    {
                        acts.push(Act::LineUp);
                    }
                } else if sized_icon(ui, "close", false, Tip::new("案内を閉じる"), 26.0, 15.0).clicked() {
                    acts.push(Act::Hide);
                }
                if s.work.is_some() && !s.slim && sized_icon(ui, "folder", false, Tip::new("作業のフォルダを開く"), 26.0, 16.0).clicked() {
                    acts.push(Act::Folder);
                }
                ui.with_layout(Layout::left_to_right(Side::Center), |ui| {
                    elided(ui, RichText::new(s.work.as_ref().map_or("自由に作る", |w| w.kind.name())).font(bold(14.0)));
                });
            });
        });
        if let Some(w) = &s.work {
            elided(ui, RichText::new(&w.name).small().color(p.sub));
        }
    });
    if let Some(w) = &s.work {
        egui::Panel::bottom("coach-foot").exact_size(48.0).frame(pad(10, 9).fill(p.head)).show(ui, |ui| foot(ui, w, s.piece.map(|p| p.1), s.slim, &mut acts));
    }
    ScrollArea::vertical().id_salt(("coach", s.work.as_ref().map(|w| (w.kind, w.step)), s.piece)).auto_shrink(false).show(ui, |ui| {
        pad(12, 8).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(w) = &s.work {
                if w.kind == Kind::Parts {
                    pieces(ui, &s, &mut h.adding, &mut h.giving, &mut acts);
                }
                steps(ui, w, kind, &mut acts);
                if !s.slim {
                    ui.add_space(4.0);
                    if w.finished() {
                        done(ui, s.outs, &mut acts);
                    }
                    if let Some(l) = lesson(w.kind, w.step, kind) {
                        now(ui, l, w, kind, s.outs, &mut acts);
                    }
                }
            }
            if !s.slim {
                if let Some(m) = &s.made {
                    about_process(ui, m);
                } else if let Some(t) = s.tool {
                    about_tool(ui, t);
                }
                if let Some(l) = s.work.as_ref().and_then(|w| lesson(w.kind, w.step, kind)) {
                    folded(ui, "くわしく", l.more, true);
                    folded(ui, "困った時", l.help, false);
                }
                search(ui, &mut h.query, s.work.as_ref().map(|w| w.kind));
            }
        });
    });
    h.acts.extend(acts);
}

/// UI素材の部品の一覧。部品ごとに、どこまで進んだかを点で見せる。
fn pieces(ui: &mut Ui, s: &Sight, adding: &mut bool, giving: &mut bool, acts: &mut Vec<Act>) {
    let p = pal(ui);
    ui.horizontal(|ui| {
        ui.label(RichText::new("作る部品").font(bold(13.0)));
        if s.rows.len() > 1 {
            ui.with_layout(Layout::right_to_left(Side::Center), |ui| {
                let text = match (s.solo, s.slim) {
                    (true, false) => "ひと揃いで見る",
                    (true, true) => "全部",
                    (false, false) => "1つだけ見る",
                    (false, true) => "1つ",
                };
                if quiet(ui, text).clicked() {
                    acts.push(Act::Run(Cmd::AllPieces));
                }
            });
        }
    });
    ui.spacing_mut().item_spacing.y = 2.0;
    for r in &s.rows {
        let on = s.piece.is_some_and(|q| q.0 == r.id);
        let (all, res) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
        res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, format!("部品 {}", r.name)));
        let out = Rect::from_min_max(pos2(all.right() - 30.0, all.top() + 2.0), all.max - vec2(3.0, 2.0));
        let b = ui.interact(out, egui::Id::unique(("piece out", r.id)), Sense::click()).on_hover_text("この部品だけを書き出す");
        b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("書き出す {}", r.name)));
        let q = ui.painter();
        let back = if on {
            p.accbg
        } else if res.hovered() {
            p.hover
        } else {
            p.field
        };
        q.rect_filled(all, 5.0, back);
        if b.hovered() {
            q.rect_filled(out, 4.0, p.soft);
        }
        let ink = if on { p.accink } else { p.ink };
        icon(q, "exp", out.center(), 15.0, ink);
        // 終えた手順は緑、飛ばした手順は黄、これからは灰
        for (i, m) in r.marks.iter().enumerate() {
            let c = pos2(out.left() - 8.0 - (r.marks.len() - 1 - i) as f32 * 9.0, all.center().y);
            q.circle_filled(
                c,
                3.0,
                match m {
                    Mark::Done => GREEN,
                    Mark::Skipped => AMBER,
                    Mark::Todo => p.sub.gamma_multiply(0.45),
                },
            );
        }
        let room = Rect::from_min_max(all.min + vec2(9.0, 0.0), pos2(out.left() - 12.0 - r.marks.len() as f32 * 9.0, all.bottom()));
        let mut job = egui::text::LayoutJob::simple_singleline(r.name.clone(), if on { bold(13.0) } else { font(13.0) }, ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room.width());
        let g = q.layout_job(job);
        q.galley(pos2(room.left(), room.center().y - g.size().y / 2.0), g, ink);
        if b.clicked() {
            acts.push(Act::ExportPiece(r.id));
        } else if res.clicked() {
            acts.push(Act::Piece(r.id));
            *giving = false;
        }
    }
    ui.add_space(3.0);
    ui.spacing_mut().item_spacing.y = 5.0;
    ui.horizontal_wrapped(|ui| {
        if button(ui, if *adding { "足すのをやめる" } else { "＋ 部品を足す" }).clicked() {
            *adding = !*adding;
            *giving = false;
        }
        if s.rows.len() > 1 && button(ui, if s.slim { "全部書き出す" } else { "まとめて書き出す…" }).clicked() {
            acts.push(Act::ExportPieces);
        }
        if !s.slim && s.rows.iter().any(|r| r.kind != PieceKind::Set) && button(ui, "スマホ・タブレット・PCで見る").clicked() {
            acts.push(Act::Run(Cmd::Devices));
        }
    });
    // 模様やドット絵には、写せる形がない
    let plain = |k: PieceKind| !matches!(k, PieceKind::Pattern | PieceKind::Dots | PieceKind::Set);
    let to: Vec<&Row> = s.rows.iter().filter(|r| plain(r.kind) && s.piece.is_some_and(|q| q.0 != r.id && plain(q.1))).collect();
    if !to.is_empty() && !s.slim {
        if button(ui, if *giving { "写すのをやめる" } else { "この見た目を、ほかにも使う" }).clicked() {
            *giving = !*giving;
            *adding = false;
        }
        if *giving {
            note(ui, "写す相手を押します。色、縁取り、影と、文字の色が変わります。形は変わりません。");
            ui.horizontal_wrapped(|ui| {
                for r in to {
                    let b = button(ui, &r.name);
                    b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("見た目を写す {}", r.name)));
                    if b.clicked() {
                        acts.push(Act::GiveLook(r.id));
                    }
                }
            });
        }
    }
    if *adding {
        ui.horizontal_wrapped(|ui| {
            for k in PieceKind::ALL {
                let b = button(ui, k.name());
                b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("足す {}", k.name())));
                if b.clicked() {
                    acts.push(Act::AddPiece(k));
                    *adding = false;
                }
            }
        });
    }
    ui.add_space(3.0);
    ui.separator();
    if let Some(r) = s.rows.iter().find(|r| s.piece.is_some_and(|q| q.0 == r.id)).filter(|_| s.rows.len() > 1) {
        elided(ui, RichText::new(format!("「{}」の手順", r.name)).small().color(p.sub));
    }
}

/// 手順の一覧。押すと、いつでも戻ったり先へ行ったりできる。
fn steps(ui: &mut Ui, w: &Work, kind: Option<PieceKind>, acts: &mut Vec<Act>) {
    let p = pal(ui);
    ui.spacing_mut().item_spacing.y = 0.0;
    let n = w.kind.steps().len();
    for i in 0..n {
        let name = w.kind.step_name(i, kind);
        let (now, mark) = (i == w.step && !w.finished(), w.marks.get(i).copied().unwrap_or_default());
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 27.0), Sense::click());
        let word = match mark {
            _ if now => "今ここ",
            Mark::Done => "終わった",
            Mark::Skipped => "飛ばした",
            Mark::Todo => "これから",
        };
        res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, i > 0, now, format!("手順{} {name}（{word}）", i + 1)));
        let q = ui.painter();
        if now || res.hovered() && i > 0 {
            q.rect_filled(r, 5.0, if now { p.accbg } else { p.hover });
        }
        let c = r.left_center() + vec2(16.0, 0.0);
        if i + 1 < n {
            q.vline(c.x, c.y + 10.0..=c.y + 17.0, Pen::new(2.0, if mark == Mark::Todo { p.soft } else { GREEN }));
        }
        let (fill, ink) = match mark {
            _ if now => (p.acc, Color32::WHITE),
            Mark::Done => (GREEN, Color32::WHITE),
            Mark::Skipped => (AMBER, Color32::WHITE),
            Mark::Todo => (p.soft, p.ink),
        };
        q.circle_filled(c, 9.5, fill);
        if mark == Mark::Done && !now {
            q.line(vec![c + vec2(-4.0, 0.0), c + vec2(-1.0, 3.5), c + vec2(4.5, -3.5)], Pen::new(2.0, ink));
        } else {
            q.text(c, Align2::CENTER_CENTER, format!("{}", i + 1), bold(11.5), ink);
        }
        q.text(r.left_center() + vec2(34.0, 0.0), Align2::LEFT_CENTER, name, if now { bold(13.0) } else { font(13.0) }, if now { p.accink } else { p.ink });
        if now || mark == Mark::Skipped {
            q.text(r.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, word, font(11.0), if now { p.accink } else { p.sub });
        }
        if res.clicked() && i > 0 {
            acts.push(Act::Go(i));
        }
        if i == 0 {
            res.on_hover_text("作業を始めた時に決めました");
        }
    }
    ui.spacing_mut().item_spacing.y = 5.0;
}

fn foot(ui: &mut Ui, w: &Work, kind: Option<PieceKind>, slim: bool, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        if ui.add_enabled_ui(w.step > 1, |ui| button(ui, "戻る")).inner.clicked() {
            acts.push(Act::Back);
        }
        if !w.is_last() && quiet(ui, "飛ばす").clicked() {
            acts.push(Act::Skip);
        }
        ui.with_layout(Layout::right_to_left(Side::Center), |ui| {
            let text = match w.kind.steps().get(w.step + 1) {
                _ if slim && !w.is_last() => "次へ".into(),
                Some(_) => format!("次へ：{}", w.kind.step_name(w.step + 1, kind)),
                None if w.finished() => "一覧に戻る".into(),
                None => "できあがり".into(),
            };
            if primary(ui, &text).clicked() {
                acts.push(if w.finished() { Act::List } else { Act::Next });
            }
        });
    });
}

fn done(ui: &mut Ui, outs: usize, acts: &mut Vec<Act>) {
    let p = pal(ui);
    egui::Frame::new().fill(p.field).stroke(Pen::new(1.0, GREEN)).corner_radius(7).inner_margin(11).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("できあがりました").font(bold(14.0)));
        if outs == 0 {
            note(ui, "「書き出し」のフォルダは、まだ空です。画像にするには、下の「書き出し」をしてください。");
        } else {
            note(ui, "直したくなったら、上の手順を押すと戻れます。");
        }
        if button(ui, "書き出しフォルダを開く").clicked() {
            acts.push(Act::Outputs);
        }
    });
}

fn now(ui: &mut Ui, l: &Lesson, w: &Work, kind: Option<PieceKind>, outs: usize, acts: &mut Vec<Act>) {
    let p = pal(ui);
    ui.add_space(6.0);
    ui.label(RichText::new(w.kind.step_name(w.step, kind)).font(bold(16.0)));
    words(ui, l.goal);
    for t in l.todo {
        egui::Frame::new().fill(p.field).corner_radius(6).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            words(ui, t.text);
            if t.act.is_some() || !t.spot.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    if let Some((name, c)) = t.act
                        && button(ui, name).clicked()
                    {
                        acts.push(Act::Run(c));
                    }
                    if !t.spot.is_empty() {
                        let b = quiet(ui, "場所を見る");
                        b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("場所を見る {}", t.spot)));
                        if b.clicked() {
                            acts.push(Act::Show(t.spot));
                        }
                    }
                });
            }
        });
    }
    if w.is_last() && !w.finished() && outs > 0 && button(ui, "書き出しフォルダを開く").clicked() {
        acts.push(Act::Outputs);
    }
}

/// 選んでいる処理の説明と、掛ける前と後の見本。
fn about_process(ui: &mut Ui, m: &Made) {
    let p = pal(ui);
    ui.add_space(4.0);
    ui.label(RichText::new("今の処理").small().color(p.sub));
    ui.label(RichText::new(m.kind.name()).font(bold(14.0)));
    let w = (ui.available_width() - 8.0) / 2.0;
    let k = (w / m.size[0] as f32).min(170.0 / m.size[1] as f32);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (t, name) in [(&m.before, "掛ける前"), (&m.after, "掛けた後")] {
            ui.vertical(|ui| {
                ui.set_width(w);
                let (r, res) = ui.allocate_exact_size(vec2(m.size[0] as f32, m.size[1] as f32) * k, Sense::hover());
                res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, format!("{name}の見本")));
                checker(ui.painter(), r, 7.0);
                ui.painter().image(t.id(), r, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), egui::Color32::WHITE);
                note(ui, name);
            });
        }
    });
    let (what, when) = crate::lessons::about(m.kind);
    words(ui, what);
    note(ui, &format!("使いどころ：{when}"));
}

fn about_tool(ui: &mut Ui, t: Tool) {
    let (p, i) = (pal(ui), tool_info(t));
    ui.add_space(4.0);
    ui.label(RichText::new("今の道具").small().color(p.sub));
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
        icon(ui.painter(), i.icon, r.center(), 19.0, p.acc);
        ui.label(RichText::new(i.name).font(bold(14.0)));
    });
    words(ui, i.help);
    note(ui, &format!("こつ：{}", knack(t)));
    note(ui, i.also);
}

fn folded(ui: &mut Ui, title: &str, list: &[(&str, &str)], open: bool) {
    ui.add_space(2.0);
    egui::CollapsingHeader::new(RichText::new(title).font(bold(13.5))).id_salt(title).default_open(open).show_unindented(ui, |ui| {
        list.iter().for_each(|(a, b)| entry(ui, a, b));
    });
}
/// 読みやすい行間の文。
fn words(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).line_height(Some(19.0)));
}
fn entry(ui: &mut Ui, title: &str, text: &str) {
    ui.label(RichText::new(title).font(bold(12.5)));
    words(ui, text);
    ui.add_space(5.0);
}

/// 説明を、言葉で探す。
fn search(ui: &mut Ui, query: &mut String, kind: Option<Kind>) {
    ui.add_space(4.0);
    ui.add(egui::TextEdit::singleline(query).hint_text("説明を探す。例：書体、余白").desired_width(f32::INFINITY));
    let q = commands::fold(query);
    if q.is_empty() {
        return;
    }
    // 今の作業の説明を先に出す
    let kinds = kind.into_iter().chain(Kind::ALL.into_iter().filter(|k| Some(*k) != kind));
    let all = kinds.flat_map(|k| lessons(k).iter().flat_map(|l| l.more.iter().chain(l.help)).copied()).chain(TOOLS.iter().flatten().map(|t| (t.name, t.help)));
    let mut hits: Vec<(&str, &str)> = vec![];
    for h in all.filter(|(a, b)| commands::fold(a).contains(&q) || commands::fold(b).contains(&q)) {
        if !hits.contains(&h) && hits.len() < 12 {
            hits.push(h);
        }
    }
    if hits.is_empty() {
        note(ui, "見つかりませんでした。別の言葉で試してください。");
    }
    hits.iter().for_each(|(a, b)| entry(ui, a, b));
}

// ---- ホーム

impl App {
    /// 「何をしますか」。
    pub fn home_works(&mut self, ui: &mut Ui, run: &mut Option<Cmd>) {
        let q = pal(ui);
        ui.label(RichText::new("何をしますか").font(bold(20.0)));
        ui.add_space(8.0);
        let about = |k| match k {
            Kind::Process => ("finish", "線だけを取り出す、背景を消す、色ずれ、明るさの調整"),
            Kind::Parts => ("states", "ボタン、枠、模様など。1つずつ書き出せます"),
            Kind::Puppet => ("person", "まばたきや髪の揺れを付けて、動く画像にします"),
            Kind::Logo => ("text", "文字の形を変えて、色と縁取りを付けます"),
            Kind::Finish => ("image", "絵に文字や飾りを合わせて、投稿や印刷の画像にします"),
            Kind::Paint => ("brush", "塗り分けと、影の描き込み"),
            Kind::Scene => ("play", "1枚絵に、奥行きと揺れとカメラの動きを付けます"),
        };
        let w = (ui.available_width() - 36.0) / 4.0;
        // 作れる物を先に並べる
        let order = [Kind::Process, Kind::Parts, Kind::Puppet, Kind::Scene, Kind::Logo, Kind::Finish];
        let list: Vec<Option<Kind>> = order.into_iter().map(Some).chain([None, Some(Kind::Paint)]).collect();
        for row in list.chunks(4) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for &k in row {
                    let (name, (i, text)) = k.map_or(("自由に作る", ("board", "手順なしで、全部の道具を使います")), |k| (k.name(), about(k)));
                    let later = k.and_then(Kind::planned);
                    let text = later.map_or(text.to_owned(), |v| format!("{v}で追加します"));
                    let res = ui.add_enabled_ui(later.is_none(), |ui| {
                        card(ui, vec2(w, 112.0), false, name, |ui, r| {
                            icon(ui.painter(), i, r.min + vec2(26.0, 25.0), 25.0, if later.is_some() { q.sub } else { q.acc });
                            let body = Rect::from_min_max(r.min + vec2(14.0, 46.0), r.max - vec2(10.0, 6.0));
                            let h = text_in(ui, body, name, bold(14.0), q.ink);
                            text_in(ui, body.with_min_y(body.top() + h + 4.0), &text, font(12.0), q.sub);
                        })
                    });
                    if res.inner.clicked() {
                        match k {
                            Some(k) => self.dialog = Some(Dialog::Begin(Begin::new(k))),
                            None => *run = Some(Cmd::New),
                        }
                    }
                }
            });
            ui.add_space(7.0);
        }
    }

    pub fn leave_home(&mut self) {
        self.coach.list = None;
    }

    /// 「続きから」。
    pub fn home_resume(&mut self, ui: &mut Ui) {
        if self.set.works.is_empty() {
            return;
        }
        if self.coach.list.is_none() {
            let read = |dir: &PathBuf| {
                let work = self.coach.works.get(dir).cloned().map_or_else(|| workspace::open(dir), Ok).map_err(|e| e.0);
                let file = work.as_ref().ok().and_then(|w| workspace::latest(dir, w));
                Entry { dir: dir.clone(), work, file }
            };
            self.coach.list = Some(self.set.works.iter().map(read).collect());
        }
        let q = pal(ui);
        ui.add_space(20.0);
        ui.label(RichText::new("続きから").font(bold(15.0)));
        ui.add_space(6.0);
        let list = self.coach.list.take().unwrap_or_default();
        let w = (ui.available_width() - 48.0) / 5.0;
        let (mut go, mut gone) = (None, None);
        for row in list.chunks(5) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for e in row {
                    e.file.iter().for_each(|f| self.preview(f));
                    let tex = e.file.as_ref().and_then(|f| self.preview_texture(ui, f));
                    let lost = e.file.is_none() || e.file.as_ref().is_some_and(|f| matches!(self.previews.get(f), Some(Preview::Ready(None))));
                    let name = file_name(&e.dir);
                    let res = card(ui, vec2(w, 196.0), false, &format!("続きから {name}"), |ui, r| {
                        let pic = Rect::from_min_max(r.min + vec2(8.0, 8.0), pos2(r.right() - 8.0, r.top() + 112.0));
                        match tex {
                            Some((id, size)) => {
                                let k = (pic.width() / size.x).min(pic.height() / size.y).min(1.0);
                                let at = Rect::from_center_size(pic.center(), size * k);
                                checker(ui.painter(), at, 8.0);
                                ui.painter().image(id, at, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
                            }
                            None => drop(ui.painter().text(pic.center(), Align2::CENTER_CENTER, if lost { "見つかりません" } else { "…" }, font(12.0), q.sub)),
                        }
                        let (x, y) = (r.left() + 10.0, pic.bottom() + 8.0);
                        let line = |y: f32| Rect::from_min_max(pos2(x, y), pos2(r.right() - 8.0, y + 19.0));
                        text_in(ui, line(y), &name, bold(13.0), q.ink);
                        match &e.work {
                            Ok(w) => {
                                let (n, i) = (w.kind.steps().len(), if w.finished() { w.kind.steps().len() } else { w.step });
                                let bar = Rect::from_min_size(pos2(x, y + 24.0), vec2(r.width() - 20.0, 4.0));
                                ui.painter().rect_filled(bar, 2.0, q.soft);
                                ui.painter().rect_filled(bar.with_max_x(bar.left() + bar.width() * i as f32 / n.max(1) as f32), 2.0, GREEN);
                                text_in(ui, line(y + 33.0), w.kind.name(), font(11.5), q.sub);
                                let step = if w.finished() { "できあがり" } else { w.kind.steps().get(w.step).map_or("", |s| s.0) };
                                text_in(ui, line(y + 51.0), step, font(11.5), q.ink);
                                ui.painter().text(line(y + 51.0).right_top() + vec2(0.0, 1.0), Align2::RIGHT_TOP, ago(w.touched), font(11.0), q.sub);
                            }
                            Err(_) => drop(text_in(ui, line(y + 30.0), "開けません", font(11.5), AMBER)),
                        }
                    });
                    let res = res.on_hover_text(e.work.as_ref().err().cloned().unwrap_or_else(|| e.dir.display().to_string()));
                    if res.clicked() {
                        go = Some(e.dir.clone());
                    }
                    res.context_menu(|ui| {
                        if ui.button("フォルダを開く").clicked() {
                            crate::panels::open_folder(&e.dir);
                            ui.close();
                        }
                        if ui.button("一覧から外す（ファイルは消えません）").clicked() {
                            gone = Some(e.dir.clone());
                            ui.close();
                        }
                    });
                }
            });
            ui.add_space(7.0);
        }
        self.coach.list = Some(list);
        if let Some(d) = gone {
            self.set.works.retain(|w| *w != d);
            self.coach.list = None;
        }
        go.iter().for_each(|d| self.resume(d));
    }

    /// 作業を始める前の設定。続けるなら`true`。
    pub fn begin_dialog(&mut self, ctx: &Context, b: &mut Begin) -> bool {
        let mut go = false;
        let close = dialog(ctx, b.kind.name(), vec2(560.0, 720.0), |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 18, right: 18, top: 12, bottom: 14 }).show(ui, |ui| {
                let p = pal(ui);
                ui.label(RichText::new(b.kind.steps()[0].0).font(bold(14.0)));
                let many = b.choices().len() > 8;
                if many {
                    egui::Grid::new("begin").num_columns(2).spacing(vec2(6.0, 5.0)).show(ui, |ui| {
                        for (n, (name, text, _)) in b.choices().iter().enumerate() {
                            if choice(ui, &p, vec2(259.0, 40.0), name, text, b.pick == n) {
                                b.pick = n;
                            }
                            if n % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
                    if b.kind == Kind::Parts {
                        note(ui, "部品は、後からいくつでも足せます。");
                    }
                }
                for (n, (name, text, _)) in b.choices().iter().enumerate().filter(|_| !many) {
                    if b.choices().len() == 1 {
                        note(ui, text);
                        continue;
                    }
                    if choice(ui, &p, vec2(ui.available_width(), 43.0), name, text, b.pick == n) {
                        b.pick = n;
                    }
                }
                if b.needs_files() {
                    ui.horizontal(|ui| {
                        if button(ui, if b.files.is_empty() { "絵を選ぶ…" } else { "選び直す…" }).clicked() {
                            self.ask = Some(Ask::BeginFiles);
                        }
                        let names: Vec<_> = b.files.iter().map(|f| file_name(f)).collect();
                        elided(ui, if names.is_empty() { "ここへ引いてきても選べます".into() } else { names.join("、") });
                    });
                    note(ui, "選んだ絵は、作業のフォルダに写します。元の絵は変わりません。");
                }
                if matches!(b.from(), From::Cover) {
                    cover_form(ui, &mut b.cover);
                }
                if b.kind == Kind::Logo {
                    ui.add_space(4.0);
                    ui.label(RichText::new("ロゴの文字").font(bold(13.0)));
                    ui.add(egui::TextEdit::singleline(&mut b.words).id(egui::Id::unique("logo words")).hint_text("後から何度でも変えられます").desired_width(f32::INFINITY));
                }
                ui.add_space(4.0);
                ui.label(RichText::new("作業の名前").font(bold(13.0)));
                let hint = b.hint();
                ui.add(egui::TextEdit::singleline(&mut b.name).id(egui::Id::unique("work name")).hint_text(hint).desired_width(f32::INFINITY));
                note(ui, &format!("置き場所：{}", self.set.work_base().join(b.title()).display()));
                ui.add_space(4.0);
                ui.label(RichText::new("進み方").font(bold(13.0)));
                let names: Vec<_> = b.kind.steps().iter().enumerate().map(|(i, s)| format!("{} {}", i + 1, s.0)).collect();
                words(ui, &names.join(" → "));
                note(ui, "途中で閉じても、同じ手順から続けられます。要らない手順は飛ばせます。");
                ui.add_space(8.0);
                let ready = !b.needs_files() || !b.files.is_empty();
                go = ui.add_enabled_ui(ready, |ui| primary(ui, "この設定で始める")).inner.clicked();
            });
        });
        if go {
            self.begin_work(b);
            // 始められなかった時の知らせは、残す
            return false;
        }
        !close
    }
    /// 設定の窓へ引いてきた絵を受け取る。
    pub fn drop_to_begin(&mut self, files: &mut Vec<PathBuf>) {
        if let Some(Dialog::Begin(b)) = &mut self.dialog {
            let list: Vec<_> = files.drain(..).filter(|f| gd_io::is_picture(f)).collect();
            if !list.is_empty() {
                b.files = list;
                b.pick = b.choices().iter().position(|c| matches!(c.2, From::Files)).unwrap_or(b.pick);
            }
        }
    }
}

/// 同人誌の表紙の、本の形。
fn cover_form(ui: &mut Ui, c: &mut crate::templates::Cover) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        seg(ui, &[("B5", "182×257mm"), ("A5", "148×210mm")], c.a5 as usize, None).into_iter().for_each(|n| c.a5 = n == 1);
        seg(ui, &[("表紙だけ", ""), ("裏表紙と背も続ける", "")], c.full as usize, None).into_iter().for_each(|n| c.full = n == 1);
    });
    if c.full {
        ui.horizontal(|ui| {
            seg(ui, &[("右とじ", "縦書きの漫画や小説"), ("左とじ", "横書きの本")], !c.right as usize, None).into_iter().for_each(|n| c.right = n == 0);
            ui.label("背の幅（mm）");
            text_field(ui, "spine", &c.spine.to_string(), 50.0, "").and_then(|s| parse_number(&s)).into_iter().for_each(|v| c.spine = v.clamp(1.0, 60.0));
        });
        note(ui, "背の幅は紙とページ数で変わります。印刷所の表の数字を入れます。後から変えられます。");
    }
}

/// 始め方の1つ。押したらtrue。
fn choice(ui: &mut Ui, p: &crate::theme::Pal, size: egui::Vec2, name: &str, text: &str, on: bool) -> bool {
    let (r, res) = ui.allocate_exact_size(size, Sense::click());
    res.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
    ui.painter().rect(r, 6.0, if on { p.accbg } else { p.field }, Pen::new(1.0, if on || res.hovered() { p.acc } else { p.soft }), StrokeKind::Inside);
    let (ink, sub) = if on { (p.accink, p.accink) } else { (p.ink, p.sub) };
    ui.painter().text(r.left_top() + vec2(12.0, 4.0), Align2::LEFT_TOP, name, bold(13.0), ink);
    ui.painter().text(r.left_bottom() + vec2(12.0, -4.0), Align2::LEFT_BOTTOM, text, font(11.5), sub);
    res.clicked()
}
