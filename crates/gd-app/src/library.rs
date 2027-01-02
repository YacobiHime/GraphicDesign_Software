//! 見本帳に入れる物。最初からある見本と、自分で保存した物、ファイルから読み込んだ物。

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{Arc, OnceLock},
};

use gd_core::{
    Asset, Bones, Coat, Color, Craft, Curves, Effects, Fill, Id, STYLES, Shape, TILES, Tile,
    brush::{Nib, Stamp},
    stock,
};
use serde::{Deserialize, Serialize};

use crate::state::BrushSet;

/// 見本帳のページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Page {
    Color,
    Ramp,
    Tile,
    Style,
    Figure,
    Deco,
    /// 人物の前後に置く、飾りのセット
    Mood,
    Brush,
    Finish,
    /// 集めた素材と、書き出した物
    Shelf,
}
impl Page {
    /// `(ページ, 見出し, 読み上げの名前, 中身の呼び名)`
    pub const ALL: [(Page, &'static str, &'static str, &'static str); 10] = [
        (Page::Color, "色", "色の見本", "色"),
        (Page::Ramp, "グラデ", "グラデーションの見本", "グラデーション"),
        (Page::Tile, "柄", "柄の見本", "柄"),
        (Page::Style, "スタイル", "スタイルの見本", "スタイル"),
        (Page::Figure, "図形", "図形の見本", "図形"),
        (Page::Deco, "飾り", "飾りの見本", "飾り"),
        (Page::Mood, "雰囲気", "雰囲気の見本", "雰囲気"),
        (Page::Brush, "ブラシ", "ブラシの見本", "ブラシ"),
        (Page::Finish, "効果", "効果の見本", "効果"),
        (Page::Shelf, "素材の棚", "素材の棚", "素材"),
    ];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Item {
    Color(Color),
    Fill(Fill),
    /// 塗りと飾り。大きさは、文字80pxに合わせた時の物
    Style {
        fill: Option<Fill>,
        effects: Effects,
        /// 線で組む文字の組み方
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bones: Option<Bones>,
    },
    Figure(Shape),
    /// 見本帳の図形を、選んだ見せ方で置く飾り。中身は図形の名前
    Deco(String),
    /// そのまま置く形（しぶき、筆の帯、点線など）。大きさは、短い辺が1000pxの画面に合わせた時の物
    Piece(Shape),
    /// 作り直せる飾り。大きさは`Piece`と同じ
    Craft(Box<Craft>),
    /// 雰囲気のセット。後ろと手前
    Mood(Vec<Craft>),
    Curves(Curves),
    Brush(BrushSet),
    /// 絵の効果。長さは、短い辺が1000pxの画面に合わせた時の物
    Finish(Vec<Coat>),
}
impl Item {
    pub fn page(&self) -> Option<Page> {
        Some(match self {
            Item::Color(_) => Page::Color,
            Item::Fill(Fill::Pattern { .. }) => Page::Tile,
            Item::Fill(_) => Page::Ramp,
            Item::Style { .. } => Page::Style,
            Item::Figure(_) => Page::Figure,
            Item::Deco(_) | Item::Piece(_) | Item::Craft(_) => Page::Deco,
            Item::Mood(_) => Page::Mood,
            Item::Brush(_) => Page::Brush,
            Item::Finish(_) => Page::Finish,
            Item::Curves(_) => return None,
        })
    }
    /// 使っている絵（柄）の番号
    fn picture(&self) -> Option<Id> {
        match self {
            Item::Fill(f) | Item::Style { fill: Some(f), .. } => f.asset(),
            Item::Figure(s) => s.fill.asset(),
            Item::Brush(BrushSet { stamp: Some(Stamp { nib: Nib::Image(id), .. }), .. }) => Some(*id),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    pub name: String,
    pub group: String,
    pub item: Item,
    /// 読み込んだファイルの中身から作った番号と、その中での順番。同じファイルを2度足さないため
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<(u64, u32)>,
}

/// 自分で保存した物のまとまり
pub const MINE: &str = "自分で保存した物";
/// 「最近」に残す数
const RECENT: usize = 12;
/// 自分の見本の番号は、ここから始める。それより前は、最初からある見本
const OWN: u64 = 1 << 32;

/// 最初からある見本。
pub fn stock() -> &'static [Entry] {
    static LIST: OnceLock<Vec<Entry>> = OnceLock::new();
    LIST.get_or_init(|| {
        let mut out: Vec<(String, &str, Item)> = vec![];
        for g in stock::COLORS {
            out.extend(g.list.iter().map(|&(name, v)| {
                let c = Color::hex(v);
                (if name.is_empty() { c.to_hex() } else { name.into() }, g.name, Item::Color(c))
            }));
        }
        out.extend(stock::RAMPS.iter().map(|r| (r.name.into(), r.group, Item::Fill(r.fill()))));
        out.extend(TILES.iter().map(|&(name, group, t)| (name.into(), group, Item::Fill(tile_fill(t)))));
        out.extend(STYLES.iter().skip(1).map(|s| (s.name.into(), s.group, Item::Style { fill: s.fill, effects: (s.effects)(1.0), bones: s.bones })));
        out.extend(stock::FIGURES.iter().map(|f| (f.name.into(), f.group, Item::Figure(f.shape()))));
        out.extend(crate::brushes::stock().into_iter().map(|(name, group, b)| (name.into(), group, Item::Brush(b))));
        out.extend(crate::decor::stock());
        out.extend(crate::moods::stock());
        out.extend(gd_core::recipes().into_iter().map(|r| (r.name.into(), r.group, Item::Finish(r.coats))));
        out.into_iter().enumerate().map(|(i, (name, group, item))| Entry { id: i as u64, name, group: group.into(), item, from: None }).collect()
    })
}

/// 柄の見本の色。紙や布の質感は、紙らしい色にする。
fn tile_fill(t: Tile) -> Fill {
    let (a, b) = if t.is_texture() { (0xb9a98c, 0xfaf5ea) } else { (0x35508f, 0xf4f1ea) };
    Fill::pattern(t, Color::hex(a), Color::hex(b))
}

/// 自分の見本。設定と同じ場所の`library`に残す。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub entries: Vec<Entry>,
    /// 最近使った物。新しい順
    pub recent: Vec<Entry>,
    /// 閉じているまとまり
    pub closed: BTreeSet<String>,
    /// 絵のファイルを読めなかった見本。次に始めた時に、もう一度読む
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unread: Vec<Entry>,
    next: u64,
    /// 柄の絵の名前
    names: BTreeMap<Id, String>,
    /// 柄の絵と、まだファイルに書いていないブラシの先端
    #[serde(skip)]
    pub pictures: BTreeMap<Id, Arc<Asset>>,
    /// 一覧のファイルを読めなかった。上書きすると元の一覧がなくなるので、今回は何も残さない
    #[serde(skip)]
    frozen: bool,
}
/// 見本帳から消した物。戻す時に使う。
#[derive(Clone, Debug, Default)]
pub struct Removed {
    entries: Vec<(usize, Entry)>,
    recent: Vec<(usize, Entry)>,
    names: BTreeMap<Id, String>,
    pictures: BTreeMap<Id, Arc<Asset>>,
}
impl Removed {
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
impl Default for Library {
    fn default() -> Self {
        Library { entries: vec![], recent: vec![], closed: BTreeSet::new(), unread: vec![], next: OWN, names: BTreeMap::new(), pictures: BTreeMap::new(), frozen: false }
    }
}

/// 読めなかった一覧を残しておく時の名前。
const BROKEN: &str = "library-読めなかった物";

impl Library {
    /// `keep`は、見本帳の外（持っているブラシ）で使っている絵。
    /// 読めなければ空の見本帳と、伝える言葉を返す。
    pub fn load(dir: &Path, keep: &BTreeSet<Id>) -> (Self, Option<String>) {
        let dir = dir.join("library");
        let files = || std::fs::read_dir(&dir).into_iter().flatten().filter_map(|e| Some(e.ok()?.path()));
        // 絵のファイルなら、その番号
        let number = |p: &Path| p.extension().is_some_and(|e| e == "png").then(|| p.file_stem()?.to_str()?.parse::<Id>().ok()).flatten();
        // 残っている絵の番号と重なると、前の絵が出てしまう
        let empty = |frozen: bool| Library { next: files().filter_map(|p| number(&p)).map(|n| n + 1).max().unwrap_or(0).max(OWN), frozen, ..Self::default() };
        let bytes = match std::fs::read(dir.join("library.json")) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (empty(false), None),
            Err(e) => {
                let s = format!("自分の見本帳を読めませんでした（{e}）。元の見本帳を守るため、今回足した見本は残りません。ほかのソフトを閉じてから、開き直してください。");
                return (empty(true), Some(s));
            }
        };
        let Ok(mut l) = serde_json::from_slice::<Library>(&bytes) else {
            // 読めない物を上書きして消さないよう、別の名前で残す
            let name = (1..).map(|n| if n == 1 { format!("{BROKEN}.json") } else { format!("{BROKEN}（{n}）.json") }).find(|n| !dir.join(n).exists()).unwrap_or_default();
            let moved = std::fs::rename(dir.join("library.json"), dir.join(&name)).is_ok();
            let s = if moved {
                format!("元のファイルは、設定の場所に「{name}」として残してあります。")
            } else {
                "元の見本帳を守るため、今回足した見本は残りません。".into()
            };
            return (empty(!moved), Some(format!("自分の見本帳のファイルが壊れていたので、空の見本帳で始めました。{s}")));
        };
        // 最初からある見本の番号は、見本を足した版で変わる
        l.recent.retain_mut(|r| {
            if r.id >= OWN {
                return true;
            }
            let now = stock().iter().find(|e| e.name == r.name && e.item.page() == r.item.page());
            now.into_iter().for_each(|e| r.clone_from(e));
            now.is_some()
        });
        let unread = std::mem::take(&mut l.unread);
        let known: BTreeSet<u64> = unread.iter().map(|e| e.id).collect();
        l.entries.extend(unread);
        let used: BTreeSet<Id> = l.entries.iter().chain(&l.recent).filter_map(|e| e.item.picture()).chain(keep.iter().copied()).collect();
        l.names.retain(|id, _| used.contains(id));
        // 消した見本の絵は、戻せるように残しておき、次に始めた時に片付ける。
        // 壊れた一覧を残してある間は、その一覧で使う絵かもしれないので片付けない
        let broken = files().any(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(BROKEN)));
        files().filter(|_| !broken).filter(|p| number(p).is_some_and(|n| !used.contains(&n))).for_each(|p| drop(std::fs::remove_file(p)));
        // ブラシの先端は数が多くなるので、使う時に読む
        let tips = l.tips();
        for (&id, name) in l.names.iter().filter(|(id, _)| !tips.contains(id)) {
            if let Ok(p) = gd_io::open_picture(&dir.join(format!("{id}.png"))) {
                l.pictures
                    .insert(id, Arc::new(Asset { name: name.clone(), width: p.width, height: p.height, cut: None, warp: None, origin: [0, 0], source: None, pixels: p.pixels }));
            }
        }
        // 絵を読めない柄は使えない。ほかのソフトが使っているだけかもしれないので、ファイルがある物は覚えておく
        let there = |p: Id| dir.join(format!("{p}.png")).try_exists().unwrap_or(true);
        let ok = |e: &Entry| e.item.picture().is_none_or(|p| l.pictures.contains_key(&p) || (tips.contains(&p) && there(p)));
        let (entries, out): (Vec<_>, Vec<_>) = std::mem::take(&mut l.entries).into_iter().partition(ok);
        l.recent.retain(ok);
        l.entries = entries;
        l.unread = out.into_iter().filter(|e| e.item.picture().is_some_and(there)).collect();
        l.next = l.next.max(empty(false).next);
        // 同じ見本のことは、1回だけ伝える
        let n = l.unread.iter().filter(|e| !known.contains(&e.id)).count();
        let s = (n > 0).then(|| format!("自分の見本のうち{n}個は、絵のファイルを読めなかったので、今は出していません。ほかのソフトを閉じて開き直すと、戻ることがあります。"));
        (l, s)
    }
    pub fn save(&self, dir: &Path) -> Result<(), gd_io::Error> {
        if self.frozen {
            return Ok(());
        }
        let dir = dir.join("library");
        std::fs::create_dir_all(&dir).map_err(|e| gd_io::Error(format!("「{}」を作れませんでした（{e}）", dir.display())))?;
        for (id, a) in &self.pictures {
            let p = dir.join(format!("{id}.png"));
            if !p.exists() {
                gd_io::write_png(&p, a.width, a.height, &a.pixels)?;
            }
        }
        let b = serde_json::to_vec(self).map_err(|e| gd_io::Error(e.to_string()))?;
        gd_io::write_whole(&dir.join("library.json"), &b)
    }
    /// ブラシの先端だけに使っている絵
    fn tips(&self) -> BTreeSet<Id> {
        let all = || self.entries.iter().chain(&self.recent);
        let of = |brush: bool| all().filter(move |e| matches!(e.item, Item::Brush(_)) == brush).filter_map(|e| e.item.picture()).collect::<BTreeSet<Id>>();
        &of(true) - &of(false)
    }
    /// ファイルに書き終えたブラシの先端を、手放す。
    pub fn slim(&mut self, dir: &Path) {
        let tips = self.tips();
        self.pictures.retain(|id, _| !tips.contains(id) || !dir.join("library").join(format!("{id}.png")).exists());
    }
    /// 絵。手元になければ、ファイルから読む。
    pub fn picture(&self, dir: Option<&Path>, id: Id) -> Option<Arc<Asset>> {
        if let Some(a) = self.pictures.get(&id) {
            return Some(a.clone());
        }
        let name = self.names.get(&id)?;
        let p = gd_io::open_picture(&dir?.join("library").join(format!("{id}.png"))).ok()?;
        Some(Arc::new(Asset { name: name.clone(), width: p.width, height: p.height, cut: None, warp: None, origin: [0, 0], source: None, pixels: p.pixels }))
    }

    fn new_id(&mut self) -> u64 {
        self.next += 1;
        self.next - 1
    }
    pub fn add(&mut self, group: &str, name: &str, item: Item) -> u64 {
        let id = self.new_id();
        self.entries.push(Entry { id, name: name.into(), group: group.into(), item, from: None });
        id
    }
    /// 柄やブラシの先に使う絵を足す。
    pub fn add_picture(&mut self, name: &str, w: u32, h: u32, px: Vec<u8>) -> Id {
        let id = self.new_id();
        self.names.insert(id, name.into());
        self.pictures.insert(id, Arc::new(Asset { name: name.into(), width: w, height: h, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(px) }));
        id
    }
    /// 見本を消す。`keep`は、見本帳の外で使っている絵。
    pub fn remove(&mut self, ids: &BTreeSet<u64>, keep: &BTreeSet<Id>) -> Removed {
        let take = |list: &mut Vec<Entry>| {
            let out: Vec<_> = list.iter().cloned().enumerate().filter(|(_, e)| ids.contains(&e.id)).collect();
            list.retain(|e| !ids.contains(&e.id));
            out
        };
        let (entries, recent) = (take(&mut self.entries), take(&mut self.recent));
        // 使わなくなった絵は、覚えておくのをやめる
        let used: BTreeSet<Id> = self.entries.iter().chain(&self.recent).chain(&self.unread).filter_map(|e| e.item.picture()).chain(keep.iter().copied()).collect();
        let names = self.names.iter().filter(|(id, _)| !used.contains(id)).map(|(id, n)| (*id, n.clone())).collect();
        let pictures = self.pictures.iter().filter(|(id, _)| !used.contains(id)).map(|(id, a)| (*id, a.clone())).collect();
        self.pictures.retain(|id, _| used.contains(id));
        self.names.retain(|id, _| used.contains(id));
        Removed { entries, recent, names, pictures }
    }
    /// 消した物を、元の場所に戻す。
    pub fn put_back(&mut self, r: Removed) {
        let put = |list: &mut Vec<Entry>, from: Vec<(usize, Entry)>| from.into_iter().for_each(|(i, e)| list.insert(i.min(list.len()), e));
        put(&mut self.entries, r.entries);
        put(&mut self.recent, r.recent);
        self.names.extend(r.names);
        self.pictures.extend(r.pictures);
    }
    /// 使った物を、「最近」の先頭に置く。
    pub fn used(&mut self, e: &Entry) {
        let page = e.item.page();
        self.recent.retain(|r| r.id != e.id && r.item != e.item);
        self.recent.insert(0, e.clone());
        let mut n = 0;
        self.recent.retain(|r| {
            n += (r.item.page() == page) as usize;
            r.item.page() != page || n <= RECENT
        });
    }
    /// 自分で保存した物の、次の名前。
    pub fn next_name(&self, page: Page) -> String {
        let n = self.entries.iter().filter(|e| e.group == MINE && e.item.page() == Some(page)).count();
        let what = match page {
            Page::Color => "色",
            Page::Ramp => "グラデーション",
            Page::Tile => "柄",
            Page::Style => "スタイル",
            Page::Figure => "図形",
            Page::Deco => "飾り",
            Page::Mood => "雰囲気",
            Page::Shelf => "素材",
            Page::Brush => "ブラシ",
            Page::Finish => "効果",
        };
        (n + 1..).map(|n| format!("{what} {n}")).find(|s| self.entries.iter().all(|e| e.name != *s)).unwrap_or_default()
    }
}

/// 柄の絵を、作品の中へ移す。もう入っていれば、それを使う。
pub fn bring(pictures: &BTreeMap<Id, Arc<Asset>>, d: &mut gd_core::Document, f: &mut Fill) {
    let Fill::Pattern { tile: Tile::Image(id), .. } = f else { return };
    let Some(a) = pictures.get(id) else { return };
    let same = |b: &Asset| (a.width, a.height) == (b.width, b.height) && a.pixels == b.pixels;
    *id = d.assets.iter().find(|(_, b)| same(b)).map(|(i, _)| *i).unwrap_or_else(|| {
        let i = d.new_id();
        d.assets.insert(i, a.clone());
        i
    });
}
