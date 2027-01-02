//! PCに入っている書体の一覧と、文字ごとの書体選び。

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use fontdb::{Database, ID, Language, Source, Style};
use rustybuzz::{Face, Variation, ttf_parser::Tag};

const WGHT: Tag = Tag::from_bytes(b"wght");

/// 書体の1ファミリー。
pub struct Family {
    /// 作品に保存する名前。OSの言語で変わらない
    pub name: String,
    /// 画面に出す名前。日本語名があればそれ
    pub label: String,
    /// ひらがなを持つ
    pub japanese: bool,
    /// 選べる太さ
    pub weights: Vec<u16>,
    faces: Vec<Info>,
}

#[derive(Clone)]
struct Info {
    id: ID,
    weight: u16,
    /// 可変書体の太さの範囲
    range: Option<(u16, u16)>,
}

/// 読み込んだ書体の1つの太さ。
#[derive(Clone)]
pub(crate) struct Loaded {
    data: Arc<Vec<u8>>,
    index: u32,
    weight: Option<f32>,
    pub key: (ID, u16),
}

impl Loaded {
    pub fn face(&self) -> Option<Face<'_>> {
        let mut f = Face::from_slice(&self.data, self.index)?;
        if let Some(value) = self.weight {
            f.set_variations(&[Variation { tag: WGHT, value }]);
        }
        Some(f)
    }
    pub fn has(&self, c: char) -> bool {
        self.face().is_some_and(|f| f.glyph_index(c).is_some_and(|g| g.0 != 0))
    }
}

pub struct Fonts {
    db: Database,
    families: Vec<Family>,
    by_name: HashMap<String, usize>,
    data: Mutex<Cache>,
    /// 指定の書体に字がない時に、順に試すファミリー
    fallback: Vec<usize>,
}

/// 読み込んだファイルの控え。書体選びの見本で全部の書体を読むので、上限を決めておく。
#[derive(Default)]
struct Cache {
    /// 後ろほど最近使った物
    files: Vec<(Key, Arc<Vec<u8>>)>,
    /// 代わりの書体を探した結果
    found: HashMap<(char, u16), Option<usize>>,
}
#[derive(Clone, PartialEq)]
enum Key {
    File(PathBuf),
    Face(ID),
}
const KEEP: usize = 300 << 20;

impl Cache {
    fn get(&mut self, key: &Key, read: impl FnOnce() -> Option<Vec<u8>>) -> Option<Arc<Vec<u8>>> {
        let item = match self.files.iter().position(|(k, _)| k == key) {
            Some(i) => self.files.remove(i),
            None => (key.clone(), Arc::new(read()?)),
        };
        let data = item.1.clone();
        self.files.push(item);
        let mut total: usize = self.files.iter().map(|(_, d)| d.len()).sum();
        while total > KEEP && self.files.len() > 1 {
            total -= self.files.remove(0).1.len();
        }
        Some(data)
    }
}

/// 代わりに使う書体の優先順
const PREFERRED: &[&str] = &["BIZ UDPGothic", "Yu Gothic UI", "Yu Gothic", "Meiryo", "Noto Sans JP", "Noto Sans CJK JP", "Hiragino Sans", "IPAPGothic", "MS PGothic"];

impl Fonts {
    /// PCの書体をすべて調べる。数が多いと時間がかかるので、別スレッドで呼ぶ。
    pub fn system() -> Self {
        let mut db = Database::new();
        db.load_system_fonts();
        Self::from_db(db)
    }

    /// 決まったファイルだけを使う（検査用）。
    pub fn from_files<P: AsRef<Path>>(files: &[P]) -> Self {
        let mut db = Database::new();
        for f in files {
            let _ = db.load_font_file(f);
        }
        Self::from_db(db)
    }

    fn from_db(db: Database) -> Self {
        let mut families: Vec<Family> = vec![];
        let mut by_name: HashMap<String, usize> = HashMap::new();
        for f in db.faces() {
            if f.style != Style::Normal {
                continue;
            }
            let Some((name, _)) = f.families.first() else { continue };
            // 名前が`.`や`@`で始まる物は、OSの内部用か縦書き用の別名
            if name.starts_with(['.', '@']) {
                continue;
            }
            let probe = db.with_face_data(f.id, |data, index| {
                let face = Face::from_slice(data, index)?;
                let range = face.variation_axes().into_iter().find(|a| a.tag == WGHT).map(|a| (a.min_value as u16, a.max_value as u16));
                Some((face.glyph_index('あ').is_some(), range, face.glyph_index('A').is_some() || face.glyph_index('あ').is_some()))
            });
            let Some(Some((japanese, range, true))) = probe else { continue };
            let i = *by_name.entry(name.to_lowercase()).or_insert_with(|| {
                let ja = f.families.iter().find(|(_, l)| *l == Language::Japanese_Japan).map(|(n, _)| n.clone());
                families.push(Family { name: name.clone(), label: ja.unwrap_or_else(|| name.clone()), japanese, weights: vec![], faces: vec![] });
                families.len() - 1
            });
            for (alias, _) in &f.families {
                by_name.entry(alias.to_lowercase()).or_insert(i);
            }
            families[i].faces.push(Info { id: f.id, weight: f.weight.0, range });
        }
        for f in &mut families {
            f.faces.sort_by_key(|i| i.weight);
            f.weights = match f.faces.iter().find_map(|i| i.range) {
                Some((a, b)) => (1..=9).map(|w| w * 100).filter(|w| (a..=b).contains(w)).collect(),
                None => f.faces.iter().map(|i| i.weight).collect(),
            };
            f.weights.dedup();
        }
        // 並べ替えで番号が変わるので、別名の表も付け直す
        let mut order: Vec<usize> = (0..families.len()).collect();
        order.sort_by_key(|&i| (!families[i].japanese, families[i].label.to_lowercase()));
        let mut new_index = vec![0; order.len()];
        order.iter().enumerate().for_each(|(new, &old)| new_index[old] = new);
        by_name.values_mut().for_each(|i| *i = new_index[*i]);
        let mut slots: Vec<Option<Family>> = families.into_iter().map(Some).collect();
        let families: Vec<Family> = order.iter().map(|&i| slots[i].take().expect("一度だけ取り出す")).collect();

        let mut fallback: Vec<usize> = PREFERRED.iter().filter_map(|n| by_name.get(&n.to_lowercase()).copied()).collect();
        for (i, f) in families.iter().enumerate() {
            if f.japanese && !fallback.contains(&i) {
                fallback.push(i);
            }
        }
        for n in ["Segoe UI Symbol", "Segoe UI Emoji", "Segoe UI", "Arial", "DejaVu Sans"] {
            fallback.extend(by_name.get(&n.to_lowercase()));
        }
        fallback.dedup();
        Fonts { db, families, by_name, data: Mutex::default(), fallback }
    }

    pub fn families(&self) -> &[Family] {
        &self.families
    }
    pub fn family(&self, name: &str) -> Option<&Family> {
        self.by_name.get(&name.to_lowercase()).map(|&i| &self.families[i])
    }
    /// 最初に使う書体
    pub fn default_family(&self) -> &str {
        self.fallback.first().map_or("", |&i| &self.families[i].name)
    }

    /// 書体のファイルの中身と、その中での番号。画面の文字にも同じ書体を使うため。
    pub fn file(&self, name: &str, weight: u16) -> Option<(Arc<Vec<u8>>, u32)> {
        let l = self.load(*self.by_name.get(&name.to_lowercase())?, weight)?;
        Some((l.data, l.index))
    }

    fn load(&self, family: usize, weight: u16) -> Option<Loaded> {
        let f = &self.families[family];
        let info = f.faces.iter().min_by_key(|i| (i.weight.abs_diff(weight), i.weight < weight && weight >= 600))?;
        let (source, index) = self.db.face_source(info.id)?;
        let mut cache = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let data = match &source {
            Source::File(p) | Source::SharedFile(p, _) => cache.get(&Key::File(p.clone()), || std::fs::read(p).ok()),
            Source::Binary(b) => cache.get(&Key::Face(info.id), || Some(b.as_ref().as_ref().to_vec())),
        }?;
        drop(cache);
        let weight = info.range.map(|(a, b)| weight.clamp(a, b));
        Some(Loaded { data, index, weight: weight.map(f32::from), key: (info.id, weight.unwrap_or(0)) })
    }

    /// 指定の書体。見つからなければ代わりの書体と`true`を返す。
    pub(crate) fn primary(&self, name: &str, weight: u16) -> (Option<Loaded>, bool) {
        match self.by_name.get(&name.to_lowercase()).and_then(|&i| self.load(i, weight)) {
            Some(l) => (Some(l), false),
            None => (self.fallback.iter().find_map(|&i| self.load(i, weight)), true),
        }
    }

    /// 代わりの書体のうち、`ok`に合う最初の物。
    pub(crate) fn slender(&self, weight: u16, ok: impl Fn(&Loaded) -> bool) -> Option<Loaded> {
        self.fallback.iter().filter(|&&i| self.families[i].japanese).filter_map(|&i| self.load(i, weight)).find(ok)
    }

    /// `c`を持つ、代わりの書体。
    pub(crate) fn substitute(&self, c: char, weight: u16) -> Option<Loaded> {
        let cache = || self.data.lock().unwrap_or_else(|e| e.into_inner());
        let known = cache().found.get(&(c, weight)).copied();
        let i = known.unwrap_or_else(|| {
            let i = self.fallback.iter().copied().find(|&i| self.load(i, weight).is_some_and(|l| l.has(c)));
            cache().found.insert((c, weight), i);
            i
        });
        self.load(i?, weight)
    }
}
