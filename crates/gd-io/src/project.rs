//! 作品ファイル。中身はzipなので、ふつうの解凍ソフトでも絵を取り出せる。

use std::{
    any::Any,
    collections::{BTreeMap, HashMap},
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use gd_core::{Asset, Cells, Content, Cutout, Document, Warped};
use serde::{Deserialize, Serialize};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{Error, Picture, Result, file_error, picture, psd, workspace};

/// 仮の拡張子。名前が決まったら変える
pub const EXTENSION: &str = "gda";
/// 2から、描いた絵とマスクが入る。4から、曲げた文字、内側の影、仕上げ、差分が入る。7から、画像処理が入る。8から、作り直せる飾り、点線、くり返す画面、部品の一覧が入る。9から、動く立ち絵の表情と場面が入る
const VERSION: u32 = 10;

#[derive(Serialize, Deserialize)]
struct Header {
    version: u32,
    /// 元の絵の場所を、作品ファイルから見た道筋でも覚えておく。フォルダごと移しても見つけられる
    #[serde(default)]
    links: BTreeMap<PathBuf, PathBuf>,
    /// 描いた絵とマスクの、置き場所
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    drawn: BTreeMap<String, Drawn>,
    document: Document,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Drawn {
    /// PNGの範囲 [左, 上, 右, 下]。なければPNGもない
    area: Option<[i32; 4]>,
    /// 範囲の外の濃さ
    #[serde(default)]
    base: u8,
}

/// 保存。変わっていない絵は、前に作ったPNGを使い回す。
#[derive(Clone, Default)]
pub struct Saver {
    cache: Arc<Mutex<HashMap<usize, Cached>>>,
}
/// 画素そのものも持ち続ける。番地が使い回されて、別の絵と取り違えるのを防ぐ
type Cached = (Arc<dyn Any + Send + Sync>, Arc<Vec<u8>>);

impl Saver {
    fn png<T: Any + Send + Sync>(&self, src: &Arc<T>, live: &mut Vec<usize>, make: impl Fn() -> Result<Vec<u8>>) -> Result<Arc<Vec<u8>>> {
        let key = Arc::as_ptr(src) as usize;
        live.push(key);
        if let Some((_, p)) = self.cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return Ok(p.clone());
        }
        let p = Arc::new(make()?);
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).insert(key, (src.clone(), p.clone()));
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
        let mut live = vec![];
        for (id, a) in &doc.assets {
            // 透明なだけのレイヤーは、画素を持たない
            if a.width > 0 && a.height > 0 {
                put(&format!("assets/{id}.png"), plain, &self.png(&a.pixels, &mut live, || picture::png(a.width, a.height, &a.pixels, true))?)?;
                // 変形や透明にする前の絵も残して、開き直した後でも調整できるようにする
                let f = a.flat();
                if a.warp.is_some() {
                    put(&format!("assets/{id}.flat.png"), plain, &self.png(&f.pixels, &mut live, || picture::png(f.width, f.height, &f.pixels, true))?)?;
                }
                if let Some(c) = &f.cut {
                    put(&format!("assets/{id}.raw.png"), plain, &self.png(&c.raw, &mut live, || picture::png(f.width, f.height, &c.raw, true))?)?;
                }
            }
        }
        let mut drawn = BTreeMap::new();
        let size = |a: [i32; 4]| ((a[2] - a[0]) as u32, (a[3] - a[1]) as u32);
        let mut layers = vec![];
        doc.screens.iter().flat_map(|s| &s.layers).for_each(|l| l.visit(&mut |l| layers.push((l.id, l.paint().cloned(), l.mask.clone()))));
        for (id, paint, mask) in layers {
            if let Some(px) = paint {
                let (name, area) = (format!("paint/{id}.png"), px.ink());
                if let Some(a) = area {
                    let (w, h) = size(a);
                    put(&name, plain, &self.png(&px, &mut live, || picture::png(w, h, &px.flat(a), true))?)?;
                }
                drawn.insert(name, Drawn { area, base: 0 });
            }
            if let Some(m) = mask {
                let (name, area) = (format!("mask/{id}.png"), m.hide.ink());
                if let Some(a) = area {
                    let (w, h) = size(a);
                    put(&name, plain, &self.png(&m.hide, &mut live, || picture::png_gray(w, h, &m.hide.flat(a)))?)?;
                }
                drawn.insert(name, Drawn { area, base: m.hide.base() });
            }
        }
        // 使わなくなった絵の控えを手放す
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| live.contains(k));

        let json = serde_json::to_vec_pretty(&Header { version: VERSION, links, drawn, document: doc }).map_err(|e| fail(e.to_string()))?;
        put("document.json", packed, &json)?;
        let bytes = zip.finish().map_err(|e| fail(e.to_string()))?.into_inner();
        picture::write_whole(path, &bytes)
    }
}

fn cells<const N: usize>(d: Drawn, px: &[u8]) -> Cells<N> {
    match d.area {
        Some([x, y, x1, y1]) => Cells::from_flat(d.base, x, y, (x1 - x) as u32, (y1 - y) as u32, px),
        None => Cells::new(d.base),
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
        // 透明にする前や変形する前の絵がなければ、今の見た目のまま、ふつうの絵として開く
        let mut side = |kind: &str, w: u32, h: u32| {
            let img = image::load_from_memory(&get(&format!("assets/{id}.{kind}.png")).ok()?).ok()?.into_rgba8();
            (img.dimensions() == (w, h)).then(|| Arc::new(img.into_raw()))
        };
        let mut raw = |a: &Asset| a.cut.clone().and_then(|c| Some(Cutout { raw: side("raw", a.width, a.height)?, ..c }));
        match n.warp.take() {
            Some(w) if w.field.is_whole() && w.flat.warp.is_none() => {
                let cut = raw(&w.flat);
                n.warp = side("flat", w.flat.width, w.flat.height).map(|pixels| Warped { flat: Arc::new(Asset { pixels, cut, ..(*w.flat).clone() }), ..w });
                n.cut = None;
            }
            _ => n.cut = raw(&n),
        }
        *a = Arc::new(n);
    }
    let mut trouble = None;
    for l in doc.screens.iter_mut().flat_map(|s| &mut s.layers) {
        l.visit_mut(&mut |l| {
            let id = l.id;
            let mut read = |name: String, gray: bool| -> std::result::Result<Option<(Drawn, Vec<u8>)>, String> {
                let Some(d) = h.drawn.get(&name) else { return Ok(None) };
                let Some(a) = d.area else { return Ok(Some((*d, vec![]))) };
                let img = image::load_from_memory(&get(&name)?).map_err(|e| e.to_string())?;
                let fits = |v: u32, a: i32, b: i32| a.abs() < 1 << 28 && b.abs() < 1 << 28 && v as i32 == b - a;
                if !fits(img.width(), a[0], a[2]) || !fits(img.height(), a[1], a[3]) {
                    return Err("描いた絵の大きさが合いません".into());
                }
                Ok(Some((*d, if gray { img.into_luma8().into_raw() } else { img.into_rgba8().into_raw() })))
            };
            if let Content::Paint { px } = &mut l.content {
                match read(format!("paint/{id}.png"), false) {
                    Ok(Some((d, v))) => *px = Arc::new(cells(d, &v)),
                    Ok(None) => {}
                    Err(e) => trouble = Some(e),
                }
            }
            if let Some(m) = &mut l.mask {
                match read(format!("mask/{id}.png"), true) {
                    Ok(Some((d, v))) => m.hide = Arc::new(cells(d, &v)),
                    Ok(None) => {}
                    Err(e) => trouble = Some(e),
                }
            }
        });
    }
    if let Some(e) = trouble {
        return Err(broken(e));
    }
    // 元の絵が動いていたら、作品ファイルから見た道筋で探す
    let dir = path.parent().unwrap_or(Path::new(""));
    let mut missing = vec![];
    let mut moved = HashMap::new();
    for p in psd::sources(&doc) {
        let link = h.links.get(&p);
        let own = link.and_then(|r| workspace::beside(dir, r)).filter(|q| q.exists());
        // 作業のフォルダごと写した時は、元のフォルダではなく、一緒に写した絵を使う
        if p.exists() && own.as_ref().is_none_or(|q| *q == p) {
            continue;
        }
        match own.or_else(|| link.map(|r| dir.join(r)).filter(|q| q.exists())) {
            Some(q) => drop(moved.insert(p, q)),
            None => missing.push(p),
        }
    }
    if !moved.is_empty() {
        for a in doc.assets.values_mut() {
            if let Some(q) = a.source.as_ref().and_then(|s| moved.get(&s.path)) {
                let mut n = (**a).clone();
                n.source.as_mut().expect("直前に確かめた").path.clone_from(q);
                if let Some(w) = &mut n.warp {
                    w.flat = Arc::new(Asset { source: n.source.clone(), ..(*w.flat).clone() });
                }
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
