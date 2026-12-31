//! 素材のファイルを読み込んで、見本帳に足す。

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use gd_core::{Color, Fill, Tile, brush::Nib};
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
    }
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
        self.jobs.spawn(move || Msg::Packs(paths.into_iter().map(|p| (open_pack(&p, want), p)).map(|(r, p)| (p, r)).collect()));
    }

    pub fn packs_arrived(&mut self, files: Vec<(PathBuf, Result<Pack, Error>)>) {
        let mut errors = vec![];
        let mut counts: Vec<(Page, usize)> = vec![];
        let (mut missed, mut near) = (0, 0);
        let mut names = vec![];
        let mut show = None;
        for (path, r) in files {
            let pack = match r {
                Ok(p) => p,
                Err(e) => {
                    errors.push(e.0);
                    continue;
                }
            };
            missed += pack.missed;
            near += pack.near;
            let file = stem(&path);
            names.push(file.clone());
            // 1つしか入っていない物が、それぞれのまとまりになると見づらい
            let single = pack.list.len() == 1;
            let group = |g: &str| match (single, g) {
                (true, _) => LOOSE.to_owned(),
                (_, "") if file == MINE => format!("{file}（読み込み）"),
                (_, "") => file.clone(),
                (_, g) => format!("{file}：{g}"),
            };
            // 同じ物をもう一度読み込んだら、増やさずに入れ替える
            let fresh: BTreeSet<(String, Page, String)> =
                pack.list.iter().map(|f| (group(&f.group), page_of(&f.stuff), if single { f.name.clone() } else { String::new() })).collect();
            let same = |e: &Entry| Some((e.group.clone(), e.item.page()?, if single { e.name.clone() } else { String::new() }));
            let old = self.library.entries.iter().filter(|e| same(e).is_some_and(|k| fresh.contains(&k))).map(|e| e.id).collect();
            self.library.remove(&old);
            for f in pack.list {
                let (group, page) = (group(&f.group), page_of(&f.stuff));
                let item = match f.stuff {
                    Stuff::Color(c) => Item::Color(c),
                    Stuff::Ramp(f) => Item::Fill(f),
                    Stuff::Figure(s) => Item::Figure(*s),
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
            }
        }
        if let Some((page, group)) = show {
            self.book = Some(Book { page, query: String::new(), go: Some(group) });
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
