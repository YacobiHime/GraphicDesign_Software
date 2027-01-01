//! 素材のファイルを読み込んで、見本帳に足す。

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use gd_core::{Coat, Color, Fill, Finish, FinishKind, Tile, brush::Nib};
use gd_io::{
    Error,
    pack::{PICTURES, Pack, Stuff, Want, is_pack, open_pack},
};

use crate::{
    App, Dialog,
    book::Book,
    jobs::{Msg, stem},
    library::{Entry, Item, MINE, Page},
    state::{BRUSH_MAX, BrushSet},
};

/// 1つずつの絵や形を読み込んだ時の、まとまりの名前
pub const LOOSE: &str = "読み込んだ物";

fn page_of(s: &Stuff) -> Page {
    match s {
        Stuff::Color(_) => Page::Color,
        Stuff::Ramp(_) => Page::Ramp,
        Stuff::Tile { .. } => Page::Tile,
        Stuff::Figure(_) => Page::Figure,
        Stuff::Brush(_) => Page::Brush,
        Stuff::Lut(_) => Page::Finish,
    }
}

/// 読み込んだファイルと、中身から作った番号。
pub struct Arrived {
    pub path: PathBuf,
    pub hash: u64,
    pub pack: Result<Pack, Error>,
}
/// 中身から作る番号（FNV-1a）。版が変わっても同じになる。
fn hash(b: &[u8], start: u64) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325 ^ start, |h, &v| (h ^ v as u64).wrapping_mul(0x0100_0000_01b3))
}

impl App {
    /// 見本帳に入れる物だけを取り出して、読み込む。残りを返す。
    pub fn take_packs(&mut self, paths: Vec<PathBuf>) -> Vec<PathBuf> {
        let (packs, rest): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| self.is_for_book(p));
        self.read_packs(packs);
        rest
    }
    /// 今の場所に落とすと、見本帳に入る物か。
    pub fn is_for_book(&self, p: &Path) -> bool {
        // 見本帳の上に落とした絵は、開いているページの素材にする
        let on = |b: &Book| !self.home && matches!(b.page, Page::Tile | Page::Brush) && self.over.is_some_and(|p| self.book_area.contains(p));
        is_pack(p) || (self.book.as_ref().is_some_and(on) && p.extension().is_some_and(|e| PICTURES.iter().any(|x| e.eq_ignore_ascii_case(x))))
    }
    pub fn read_packs(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let want = if self.book.as_ref().is_some_and(|b| b.page == Page::Brush) { Want::Tip } else { Want::Tile };
        self.jobs.spawn(move || {
            let read = |path: PathBuf| {
                // 1枚の絵は、柄とブラシの両方に使える
                let start = (!is_pack(&path) && want == Want::Tip) as u64;
                Arrived { hash: std::fs::read(&path).map_or(0, |b| hash(&b, start)), pack: open_pack(&path, want), path }
            };
            Msg::Packs(paths.into_iter().map(read).collect())
        });
    }

    pub fn packs_arrived(&mut self, files: Vec<Arrived>) {
        let mut errors = vec![];
        let mut counts: Vec<(Page, usize)> = vec![];
        let (mut missed, mut near) = (0, 0);
        let mut names = vec![];
        let mut show = None;
        let mut known = vec![];
        for Arrived { path, hash, pack } in files {
            let pack = match pack {
                Ok(p) => p,
                Err(e) => {
                    errors.push(e.0);
                    continue;
                }
            };
            let file = stem(&path);
            // もう入っている物は、増やさない。一部を消してあれば、その分だけ足す
            let have: BTreeSet<u32> = self.library.entries.iter().filter_map(|e| e.from.filter(|f| f.0 == hash).map(|f| f.1)).collect();
            if (0..pack.list.len() as u32).all(|i| have.contains(&i)) {
                if let Some(e) = self.library.entries.iter().find(|e| e.from.is_some_and(|f| f.0 == hash)) {
                    show.get_or_insert((e.item.page().unwrap_or(Page::Color), e.group.clone()));
                }
                known.push(file);
                continue;
            }
            missed += pack.missed;
            near += pack.near;
            names.push(file.clone());
            // 1つしか入っていない物が、それぞれのまとまりになると見づらい
            let single = pack.list.len() == 1;
            // 同じ名前の別のファイルとは混ぜず、番号を付けて両方残す
            let other = |e: &&Entry| e.from.is_none_or(|f| f.0 != hash);
            let numbered =
                |base: &str, taken: &dyn Fn(&str) -> bool| std::iter::once(base.to_owned()).chain((2..).map(|n| format!("{base}（{n}）"))).find(|s| !taken(s)).unwrap_or_default();
            let first = if file == MINE || file == LOOSE { format!("{file}（読み込み）") } else { file.clone() };
            let label = numbered(&first, &|s| self.library.entries.iter().filter(other).any(|e| e.group == s || e.group.starts_with(&format!("{s}："))));
            let group = |g: &str| match (single, g) {
                (true, _) => LOOSE.to_owned(),
                (_, "") => label.clone(),
                (_, g) => format!("{label}：{g}"),
            };
            for (i, mut f) in pack.list.into_iter().enumerate().filter(|(i, _)| !have.contains(&(*i as u32))) {
                let (group, page) = (group(&f.group), page_of(&f.stuff));
                if single {
                    f.name = numbered(&f.name, &|s| self.library.entries.iter().any(|e| e.group == LOOSE && e.item.page() == Some(page) && e.name == s));
                }
                let item = match f.stuff {
                    Stuff::Color(c) => Item::Color(c),
                    Stuff::Ramp(f) => Item::Fill(f),
                    Stuff::Figure(s) => Item::Figure(*s),
                    Stuff::Lut(l) => {
                        let finish = Finish { lut: Some(Arc::new(l)), ..Finish::new(FinishKind::Lut) };
                        Item::Finish(vec![Coat { name: f.name.clone(), finish, blend: Default::default(), opacity: 1.0 }])
                    }
                    Stuff::Tile { width, height, pixels } => {
                        let id = self.library.add_picture(&f.name, width, height, pixels);
                        Item::Fill(Fill::Pattern { tile: Tile::Image(id), a: Color::WHITE, b: Color([0; 4]), size: width as f64, angle: 0.0 })
                    }
                    Stuff::Brush(b) => {
                        let mut stamp = b.stamp;
                        if let (Some(s), Some((w, h, a))) = (&mut stamp, b.tip) {
                            s.nib = Nib::Image(self.library.add_picture(&f.name, w, h, a.iter().flat_map(|&a| [0, 0, 0, a]).collect()));
                        }
                        Item::Brush(BrushSet {
                            size: b.size.round().clamp(1.0, BRUSH_MAX),
                            opacity: (b.opacity * 100.0).round(),
                            soft: (b.soft * 100.0).round(),
                            steady: 0.0,
                            by_size: b.by_size,
                            by_flow: b.by_flow,
                            grain: (b.grain * 100.0).round(),
                            stamp,
                        })
                    }
                };
                match counts.iter_mut().find(|c| c.0 == page) {
                    Some(c) => c.1 += 1,
                    None => counts.push((page, 1)),
                }
                self.library.closed.remove(&format!("{page:?} {group}"));
                show.get_or_insert((page, group.clone()));
                self.library.add(&group, &f.name, item);
                self.library.entries.last_mut().expect("今足した").from = Some((hash, i as u32));
            }
        }
        if let Some((page, group)) = show {
            self.book = Some(Book { page, query: String::new(), go: Some(group) });
        }
        if names.is_empty() && !known.is_empty() {
            self.say(format!("「{}」は、もう見本帳に入っています", known.join("」「")));
        }
        if !names.is_empty() {
            let what: Vec<String> = counts.iter().map(|(p, n)| format!("{}{n}個", Page::ALL.iter().find(|a| a.0 == *p).map_or("", |a| a.3))).collect();
            let from = if names.len() == 1 { format!("「{}」", names[0]) } else { format!("{}つのファイル", names.len()) };
            let mut rest = if near > 0 { format!("。形を計算して描く{near}個は、似た形にしました") } else { String::new() };
            if missed > 0 {
                rest += &format!("。特別な作りの{missed}個は、使えないので除きました");
            }
            let when = if self.home { "。作品を開くと使えます" } else { "" };
            self.say(format!("{from}から、{}を見本帳に足しました{rest}{when}", what.join("、")));
        }
        if !errors.is_empty() {
            self.dialog = Some(Dialog::Message { title: "読み込めなかったファイルがあります".into(), text: errors.join("\n") });
        }
    }
}
