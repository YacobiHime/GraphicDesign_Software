//! 作品ファイル。中身はzipなので、ふつうの解凍ソフトでも絵を取り出せる。

use std::{
    collections::{BTreeMap, HashMap},
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use gd_core::{Asset, Content, Document};
use serde::{Deserialize, Serialize};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{Error, Picture, Result, file_error, picture, psd};

/// 仮の拡張子。名前が決まったら変える
pub const EXTENSION: &str = "gda";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Header {
    version: u32,
    /// 元の絵の場所を、作品ファイルから見た道筋でも覚えておく。フォルダごと移しても見つけられる
    #[serde(default)]
    links: BTreeMap<PathBuf, PathBuf>,
    document: Document,
}

/// 保存。変わっていない絵は、前に作ったPNGを使い回す。
#[derive(Clone, Default)]
pub struct Saver {
    cache: Arc<Mutex<HashMap<usize, Cached>>>,
}
/// 画素そのものも持ち続ける。番地が使い回されて、別の絵と取り違えるのを防ぐ
type Cached = (Arc<Vec<u8>>, Arc<Vec<u8>>);

impl Saver {
    fn png(&self, a: &Asset) -> Result<Arc<Vec<u8>>> {
        let key = Arc::as_ptr(&a.pixels) as usize;
        if let Some((_, p)) = self.cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return Ok(p.clone());
        }
        let p = Arc::new(picture::png(a.width, a.height, &a.pixels, true)?);
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).insert(key, (a.pixels.clone(), p.clone()));
        Ok(p)
    }

    /// `preview`は一覧に出す小さい絵 (幅, 高さ, RGBA)。
    pub fn save(&self, doc: &Document, path: &Path, preview: Option<(u32, u32, &[u8])>) -> Result<()> {
        let mut doc = doc.clone();
        doc.assets = doc.used_assets();
        let dir = path.parent().unwrap_or(Path::new(""));
        let links = psd::sources(&doc).into_iter().filter_map(|p| relative(&p, dir).map(|r| (p, r))).collect();

        let mut zip = ZipWriter::new(Cursor::new(vec![]));
        let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        // PNGは縮まないので、そのまま入れる
        let plain = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let fail = |e: String| Error(format!("作品ファイルを作れませんでした。{e}"));
        let mut put = |name: &str, opt: SimpleFileOptions, bytes: &[u8]| {
            zip.start_file(name, opt).map_err(|e| fail(e.to_string()))?;
            zip.write_all(bytes).map_err(|e| fail(e.to_string()))
        };
        if let Some((w, h, px)) = preview {
            put("preview.png", plain, &picture::png(w, h, px, true)?)?;
        }
        for (id, a) in &doc.assets {
            // 透明なだけのレイヤーは、画素を持たない
            if a.width > 0 && a.height > 0 {
                put(&format!("assets/{id}.png"), plain, &self.png(a)?)?;
            }
        }
        // 使わなくなった絵の控えを手放す
        let live: Vec<usize> = doc.assets.values().map(|a| Arc::as_ptr(&a.pixels) as usize).collect();
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| live.contains(k));

        let json = serde_json::to_vec_pretty(&Header { version: VERSION, links, document: doc }).map_err(|e| fail(e.to_string()))?;
        put("document.json", packed, &json)?;
        let bytes = zip.finish().map_err(|e| fail(e.to_string()))?.into_inner();
        picture::write_whole(path, &bytes)
    }
}

pub struct Loaded {
    pub document: Document,
    /// 見つからなかった元の絵。作品の中の写しで表示できる
    pub missing: Vec<PathBuf>,
}

pub fn load(path: &Path) -> Result<Loaded> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let bytes = std::fs::read(path).map_err(|e| file_error("開け", path, &e))?;
    let broken = |e: String| Error(format!("「{name}」を開けませんでした。作品ファイルではないか、壊れています（{e}）"));
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| broken(e.to_string()))?;
    let mut get = |file: &str| -> std::result::Result<Vec<u8>, String> {
        let mut f = zip.by_name(file).map_err(|e| format!("{file}: {e}"))?;
        let mut v = vec![];
        f.read_to_end(&mut v).map_err(|e| format!("{file}: {e}"))?;
        Ok(v)
    };
    let json = get("document.json").map_err(broken)?;
    let version = serde_json::from_slice::<serde_json::Value>(&json).ok().and_then(|v| v.get("version")?.as_u64());
    if version.is_some_and(|v| v > VERSION as u64) {
        return Err(Error(format!("「{name}」は、新しい版のソフトで作られています。ソフトを更新してください")));
    }
    let h: Header = serde_json::from_slice(&json).map_err(|e| broken(e.to_string()))?;
    let mut doc = h.document;
    for (id, a) in &mut doc.assets {
        let mut n = (**a).clone();
        if n.width > 0 && n.height > 0 {
            let img = image::load_from_memory(&get(&format!("assets/{id}.png")).map_err(broken)?).map_err(|e| broken(e.to_string()))?.into_rgba8();
            if img.dimensions() != (n.width, n.height) {
                return Err(broken("絵の大きさが合いません".into()));
            }
            n.pixels = Arc::new(img.into_raw());
        }
        *a = Arc::new(n);
    }
    // 元の絵が動いていたら、作品ファイルから見た道筋で探す
    let dir = path.parent().unwrap_or(Path::new(""));
    let mut missing = vec![];
    let mut moved = HashMap::new();
    for p in psd::sources(&doc) {
        if p.exists() {
            continue;
        }
        match h.links.get(&p).map(|r| dir.join(r)).filter(|q| q.exists()) {
            Some(q) => drop(moved.insert(p, q)),
            None => missing.push(p),
        }
    }
    if !moved.is_empty() {
        for a in doc.assets.values_mut() {
            if let Some(q) = a.source.as_ref().and_then(|s| moved.get(&s.path)) {
                let mut n = (**a).clone();
                n.source.as_mut().expect("直前に確かめた").path.clone_from(q);
                *a = Arc::new(n);
            }
        }
        for s in &mut doc.screens {
            for l in &mut s.layers {
                l.visit_mut(&mut |l| {
                    if let Content::Folder(f) = &mut l.content
                        && let Some(q) = f.psd.as_ref().and_then(|p| moved.get(p))
                    {
                        f.psd = Some(q.clone());
                    }
                });
            }
        }
    }
    Ok(Loaded { document: doc, missing })
}

/// 一覧に出す小さい絵だけを取り出す。
pub fn preview(path: &Path) -> Option<Picture> {
    let mut zip = ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let mut bytes = vec![];
    zip.by_name("preview.png").ok()?.read_to_end(&mut bytes).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.into_rgba8();
    Some(Picture { width: img.width(), height: img.height(), pixels: Arc::new(img.into_raw()) })
}

/// `dir`から見た道筋。ドライブが違う時など、作れなければNone。
fn relative(path: &Path, dir: &Path) -> Option<PathBuf> {
    let (p, d): (Vec<_>, Vec<_>) = (path.components().collect(), dir.components().collect());
    let same = p.iter().zip(&d).take_while(|(a, b)| a == b).count();
    if same == 0 {
        return None;
    }
    Some(d[same..].iter().map(|_| std::path::Component::ParentDir).chain(p[same..].iter().copied()).collect())
}

/// 保存と読み込みに使う元ファイルの一覧（監視にも使う）。
pub fn sources(doc: &Document) -> Vec<PathBuf> {
    psd::sources(doc)
}
