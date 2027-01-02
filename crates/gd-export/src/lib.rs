//! ゲームで使う素材を、1つずつの画像と、並べ方を書いた`layout.json`にする。
//!
//! - 1つの素材の全部の状態は、同じ大きさ・同じ位置の画像になる。ゲーム側は差し替えるだけでよい
//! - 2倍と3倍は、できた絵を引き伸ばさず、文字と図形を大きく描き直す
//! - 素材の中にある別の素材は、抜いてから書き出す。`layout.json`の順に重ねると、元の画面に戻る

mod atlas;
mod bake;
mod css;
mod cut;
mod layout;
mod motion;
mod psd;
mod stage;
mod svg;
mod variants;
mod web;

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use gd_core::{Document, Id, State};
use gd_io::{Error, Result, write_png, write_whole};
use gd_render::Scene;
use gd_text::Fonts;
use rayon::prelude::*;

pub use css::class_name;
pub use cut::{Cut, Pixels, cut, render};
pub use layout::{AtlasSpot, Image, LayoutFile, NineSlice, RubyInfo, ScreenInfo, TextInfo};
pub use motion::{MotionFormat, MotionOptions, Progress, SHEET_MAX, columns, draft_psd, motion_files, write_motion};
pub use psd::psd;
pub use stage::{ClipOptions, scene_clips, scene_files, scene_guess, scene_web_files, write_scene};
pub use svg::{Svg, svg};
pub use variants::{VARIANT_MAX, VariantOptions, variant_files, variant_list, write_variants};
pub use web::{FIGURE_WASM, WebGuess, WebMade, WebOptions, web_files, web_guess, web_notes, write_web};

/// 書き出し方の設定。
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    pub scales: Vec<u32>,
    /// ボタンの状態ごとに画像を分ける
    pub states: bool,
    /// 全部を1枚の画像に詰める
    pub atlas: bool,
    pub json: bool,
    /// 拡大してもぼやけないSVGも付ける
    pub svg: bool,
    /// Webゲームで使うCSSと、見本のページも付ける
    pub css: bool,
}
impl Default for Options {
    fn default() -> Self {
        Options { scales: vec![1, 2], states: true, atlas: false, json: true, svg: false, css: false }
    }
}

/// 画面を1枚ずつ書き出す時の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Format {
    Png,
    /// 透明な所は白になる
    Jpeg,
    /// レイヤーを分けたまま、sai2やPhotoshopへ渡す
    Psd,
    Svg,
}
impl Format {
    pub const ALL: [Format; 4] = [Format::Png, Format::Jpeg, Format::Psd, Format::Svg];
    pub fn extension(self) -> &'static str {
        ["png", "jpg", "psd", "svg"][self as usize]
    }
    /// 拡張子で決める。知らない物はPNG。
    pub fn of(path: &Path) -> Format {
        match path.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str() {
            "jpg" | "jpeg" => Format::Jpeg,
            "psd" => Format::Psd,
            "svg" => Format::Svg,
            _ => Format::Png,
        }
    }
    /// 大きさを変えて書き出せるか。
    pub fn resizes(self) -> bool {
        matches!(self, Format::Png | Format::Jpeg)
    }
}

/// 画面1つを書き出す。`scene`は、その画面を重ねられる状態にした物。返すのは、使う人に伝えること。
pub fn write_screen(doc: &Document, screen: usize, scene: &Scene, path: &Path, size: Option<(u32, u32)>, format: Format, fonts: &Arc<Fonts>) -> Result<Vec<String>> {
    let picture = |f| gd_io::write_picture(path, scene.width, scene.height, scene.flatten(), size, doc.screens[screen].print.map(|p| p.dpi), f).map(|()| vec![]);
    match format {
        Format::Png => picture(gd_io::Format::Png),
        Format::Jpeg => picture(gd_io::Format::Jpeg),
        Format::Psd => {
            let mut any = false;
            doc.screens[screen].layers.iter().for_each(|l| l.visit(&mut |l| any |= l.finish().is_some()));
            let note = "効果（色味や光）は、絵のレイヤーにして重ねました。下の絵を描き直したら、もう一度書き出してください";
            write_whole(path, &psd(doc, screen, fonts)?).map(|()| any.then(|| note.into()).into_iter().collect())
        }
        Format::Svg => {
            let s = svg(doc, screen, fonts)?;
            write_whole(path, s.text.as_bytes()).map(|()| s.notes)
        }
    }
}

/// CSSと、見本のページのファイル名。
pub const CSS: [&str; 2] = ["ui.css", "sample.html"];

/// 書き出す素材1つ。くり返す模様の画面は、`id`と`screen`が同じになる。
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: Id,
    pub screen: Id,
    /// 使えない文字と重なりを直したファイル名
    pub name: String,
    pub states: Vec<State>,
}

impl Item {
    /// 状態`s`の画像の、倍率と拡張子を除いた名前
    fn stem(&self, s: State) -> String {
        if self.states.len() > 1 { format!("{}_{}", self.name, s.key()) } else { self.name.clone() }
    }
    fn file(&self, s: State, scale: u32) -> String {
        format!("{}{}.png", self.stem(s), suffix(scale))
    }
    fn svg(&self, s: State) -> String {
        format!("{}.svg", self.stem(s))
    }
    /// 書き出す全部のファイル。まとめた画像は除く
    fn files(&self, opt: &Options) -> Vec<String> {
        let png = |s| opt.scales.iter().filter(|_| !opt.atlas).map(move |&k| self.file(s, k));
        self.states.iter().flat_map(|&s| png(s).chain(opt.svg.then(|| self.svg(s)))).collect()
    }
}

fn suffix(scale: u32) -> String {
    if scale == 1 { String::new() } else { format!("@{scale}x") }
}
fn scale_key(scale: u32) -> String {
    format!("{scale}x")
}

/// ファイル名に使えない文字を置き換える。空になったら`or`を使う。
pub fn safe_name(s: &str, or: &str) -> String {
    let s: String = s.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
    let s = s.trim().trim_end_matches(['.', ' ']);
    if s.is_empty() {
        return or.to_owned();
    }
    // Windowsでは、機器の名前をファイル名にできない
    let head = s.split('.').next().unwrap_or(s).trim_end().to_ascii_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&&*head)
        || (head.len() == 4 && (head.starts_with("COM") || head.starts_with("LPT")) && head.ends_with(|c: char| ('1'..='9').contains(&c)));
    if device { format!("_{s}") } else { s.to_owned() }
}

/// 印の付いた素材の一覧。`sources`（元の絵）と同じファイルになる名前は避ける。
pub fn items(doc: &Document, dir: &Path, opt: &Options, sources: &[PathBuf]) -> Vec<Item> {
    // Windowsでは、大文字と小文字だけが違う名前は同じファイルになる
    let low = |p: &Path| p.to_string_lossy().to_lowercase();
    let mut used: Vec<String> = sources.iter().map(|p| low(p)).collect();
    let marked = doc.marked().into_iter().map(|(screen, l)| (screen, l.id, l.export.as_deref().unwrap_or_default(), l.part().is_some_and(|p| p.states.is_some())));
    let tiles = doc.screens.iter().filter(|s| s.wrap && !s.layers.is_empty()).map(|s| (s.id, s.id, &*s.name, false));
    marked
        .chain(tiles)
        .map(|(screen, id, name, button)| {
            let base = safe_name(name, "image");
            let states = if opt.states && button { State::ALL.to_vec() } else { vec![State::Normal] };
            let mut it = Item { id, screen, name: base.clone(), states };
            for n in 2.. {
                // まとめ方を切り替えても名前が変わらないよう、いつも画像を分けた時の名前で比べる
                let files: Vec<String> = it.files(&Options { atlas: false, ..opt.clone() }).iter().map(|f| low(&dir.join(f))).collect();
                if files.iter().all(|f| !used.contains(f)) {
                    used.extend(files);
                    break;
                }
                it.name = format!("{base}_{n}");
            }
            it
        })
        .collect()
}

/// 1つにまとめた時の画像の名前。
fn atlas_file(doc_name: &str, page: usize, scale: u32) -> String {
    let page = if page == 0 { String::new() } else { format!("_{}", page + 1) };
    format!("{}_atlas{page}{}.png", safe_name(doc_name, "ui"), suffix(scale))
}

/// 書き出すファイルの名前。まとめる時は、2枚目以降が増えることがある。
pub fn files(items: &[Item], doc_name: &str, opt: &Options) -> Vec<String> {
    let mut v: Vec<String> = items.iter().flat_map(|i| i.files(opt)).collect();
    if opt.atlas && !items.is_empty() {
        v.splice(0..0, opt.scales.iter().map(|&k| atlas_file(doc_name, 0, k)));
    }
    if opt.json && !items.is_empty() {
        v.push("layout.json".into());
    }
    if opt.css && !opt.atlas && !items.is_empty() {
        v.extend(CSS.map(String::from));
    }
    v
}

/// 書き出した結果。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done {
    /// 書いた画像の数
    pub images: usize,
    /// 中身が空で、書き出さなかった素材
    pub empty: Vec<String>,
    /// SVGでは表せなかったこと
    pub notes: Vec<String>,
}

/// 素材を描いて、`dir`に書き出す。
pub fn write(doc: &Document, doc_name: &str, items: &[Item], dir: &Path, opt: &Options, fonts: &Arc<Fonts>) -> Result<Done> {
    std::fs::create_dir_all(dir).map_err(|e| Error(format!("フォルダ「{}」を使えませんでした。{e}", dir.display())))?;
    let mut scales = opt.scales.clone();
    scales.sort_unstable();
    scales.dedup();
    if scales.is_empty() {
        scales.push(1);
    }
    let cuts: Vec<Option<Cut>> = items.par_iter().map(|i| cut(doc, i, &scales, fonts)).collect();
    let empty = items.iter().zip(&cuts).filter(|(_, c)| c.is_none()).map(|(i, _)| i.name.clone()).collect();
    let ready: Vec<(&Item, Cut)> = items.iter().zip(cuts).filter_map(|(i, c)| Some((i, c?))).collect();
    let mut out = layout::describe(doc, doc_name, &ready);
    let mut images = 0;
    if opt.atlas {
        for (n, &scale) in scales.iter().enumerate() {
            // `out.images`と同じ順に並べる
            let list: Vec<&Pixels> = ready.iter().flat_map(|(_, c)| c.images[n].iter()).collect();
            let (pages, spots) = atlas::pack(&list);
            pages.par_iter().enumerate().try_for_each(|(p, a)| write_png(&dir.join(atlas_file(doc_name, p, scale)), a.width, a.height, &a.pixels))?;
            images += pages.len();
            for (i, (page, rect)) in out.images.iter_mut().zip(spots) {
                i.atlas.insert(scale_key(scale), AtlasSpot { file: atlas_file(doc_name, page, scale), rect });
            }
        }
    } else {
        let mut names = vec![];
        let mut at = 0;
        for (item, c) in &ready {
            for (s, &state) in item.states.iter().enumerate() {
                let files: BTreeMap<String, String> = scales.iter().map(|&k| (scale_key(k), item.file(state, k))).collect();
                names.extend(scales.iter().enumerate().map(|(n, &k)| (item.file(state, k), &c.images[n][s])));
                out.images[at].files = files;
                at += 1;
            }
        }
        names.par_iter().try_for_each(|(f, p)| write_png(&dir.join(f), p.width, p.height, &p.pixels))?;
        images = names.len();
    }
    let mut notes: Vec<String> = vec![];
    if opt.css && !opt.atlas {
        let sheets: Vec<css::Sheet> = ready.iter().map(|(item, c)| css::Sheet { item, cut: c, shape: c.shape }).collect();
        let (text, page) = css::css(doc, &sheets, &scales, CSS[0]);
        write_whole(&dir.join(CSS[0]), text.as_bytes())?;
        write_whole(&dir.join(CSS[1]), page.as_bytes())?;
    }
    if opt.svg {
        let list: Vec<(&Item, &Cut, State)> = ready.iter().flat_map(|(i, c)| i.states.iter().map(move |&s| (*i, c, s))).collect();
        let done: Vec<Vec<String>> = list
            .par_iter()
            .map(|(i, c, s)| {
                let v = match doc.screens.iter().position(|s| s.id == i.id) {
                    Some(n) => svg(doc, n, fonts)?,
                    None => svg::item(doc, i.id, c.shown(*s), c.rect, fonts)?,
                };
                write_whole(&dir.join(i.svg(*s)), v.text.as_bytes()).map(|()| v.notes)
            })
            .collect::<Result<_>>()?;
        images += done.len();
        for n in done.into_iter().flatten() {
            if !notes.contains(&n) {
                notes.push(n);
            }
        }
        for (o, (i, _, s)) in out.images.iter_mut().zip(&list) {
            o.files.insert("svg".into(), i.svg(*s));
        }
    }
    // 画像が全部そろってから、最後に書く
    if opt.json {
        write_whole(&dir.join("layout.json"), out.to_json().as_bytes())?;
    }
    Ok(Done { images, empty, notes })
}
