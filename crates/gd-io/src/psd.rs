//! PSDの読み込みと、上書き保存された時の差し替え。

use std::{
    collections::{HashMap, HashSet},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::Arc,
};

use ag_psd::psd as raw;
use gd_core::{Asset, BlendMode, Content, Document, Folder, Id, Layer, Source};
use gd_render::Renderer;
use gd_text::Fonts;

use crate::{Error, Picture, Result, read_stable};

pub struct PsdFile {
    pub width: u32,
    pub height: u32,
    /// 中に入っている完成画像
    pub merged: Option<Picture>,
    /// 先頭が一番下
    pub layers: Vec<PsdLayer>,
    /// 読めなかった物など、使う人に伝えること
    pub notes: Vec<String>,
}

pub struct PsdLayer {
    /// フォルダの名前をつなげた、ファイルの中での呼び名。更新の時の照合に使う
    pub key: String,
    pub name: String,
    pub visible: bool,
    pub opacity: f64,
    pub fill: f64,
    pub ps_alpha: bool,
    pub blend: BlendMode,
    pub clip: bool,
    pub kind: Kind,
}

pub enum Kind {
    Folder { children: Vec<PsdLayer>, open: bool },
    Pixels { x: i32, y: i32, width: u32, height: u32, pixels: Arc<Vec<u8>> },
}

/// 重ね直した絵と、PSDの中の完成画像との違い。
#[derive(Clone, Copy, Debug)]
pub struct Check {
    /// 差の平均（0〜255）
    pub mean: f64,
    /// はっきり違う画素の割合（%）
    pub percent: f64,
}
impl Check {
    pub fn looks_same(&self) -> bool {
        self.mean < 1.0 && self.percent < 0.5
    }
}

#[derive(Default, Debug, PartialEq)]
pub struct Refresh {
    pub updated: usize,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// クリックして消した所のうち、別の色が描かれたので、消すのをやめた所の数
    pub kept: usize,
}

fn read(bytes: &[u8], name: &str, opts: &raw::ReadOptions) -> Result<raw::Psd> {
    // 壊れたファイルで読み取り部品が止まっても、作業中の作品を巻き込まない
    match catch_unwind(AssertUnwindSafe(|| ag_psd::read_psd(bytes, opts))) {
        Ok(Ok(p)) => Ok(p),
        Ok(Err(e)) => Err(Error(format!("「{name}」をPSDとして読めませんでした。{e:?}"))),
        Err(_) => Err(Error(format!("「{name}」をPSDとして読めませんでした。ファイルが壊れているかもしれません"))),
    }
}

fn picture(p: raw::PixelData) -> Option<Picture> {
    let ok = p.width > 0 && p.height > 0 && p.data.len() == p.width as usize * p.height as usize * 4;
    ok.then(|| Picture { width: p.width, height: p.height, pixels: Arc::new(p.data) })
}

/// 完成画像だけを読む。
pub(crate) fn merged(bytes: &[u8], name: &str) -> Result<Picture> {
    let opts = raw::ReadOptions { skip_layer_image_data: Some(true), skip_thumbnail: Some(true), use_image_data: Some(true), ..Default::default() };
    let p = read(bytes, name, &opts)?;
    p.image_data.and_then(picture).ok_or_else(|| Error(format!("「{name}」に完成画像が入っていません。「レイヤーを分けて置く」を試してください")))
}

/// レイヤーも含めて読む。
pub fn open_psd(path: &Path) -> Result<PsdFile> {
    let bytes = read_stable(path)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let opts = raw::ReadOptions { skip_thumbnail: Some(true), use_image_data: Some(true), ..Default::default() };
    let p = read(&bytes, &name, &opts)?;
    let mut notes = vec![];
    if p.bits_per_channel.is_some_and(|b| b != 8.0) {
        notes.push("16bitなどの深い色は、8bitにして読みました".into());
    }
    let mut seen = HashMap::new();
    let layers = p.children.unwrap_or_default().into_iter().filter_map(|l| layer(l, "", &[], &mut seen, &mut notes)).collect();
    notes.dedup();
    Ok(PsdFile { width: p.width as u32, height: p.height as u32, merged: p.image_data.and_then(picture), layers, notes })
}

type Mask = Arc<raw::LayerMaskData>;

fn layer(mut l: raw::Layer, parent: &str, masks: &[Mask], seen: &mut HashMap<String, usize>, notes: &mut Vec<String>) -> Option<PsdLayer> {
    let info = &mut l.additional_info;
    let name = info.name.take().unwrap_or_else(|| "レイヤー".into());
    let base = if parent.is_empty() { name.clone() } else { format!("{parent}/{name}") };
    let n = seen.entry(base.clone()).or_insert(0);
    *n += 1;
    let key = if *n > 1 { format!("{base}#{n}") } else { base };

    let mut masks = masks.to_vec();
    if let Some(m) = info.mask.take()
        && m.disabled != Some(true)
    {
        masks.push(Arc::new(m));
    }
    let (mut opacity, mut fill) = (l.opacity.unwrap_or(1.0), info.fill_opacity.unwrap_or(1.0));
    let ps_alpha = info.transparency_shapes_layer.unwrap_or(true);
    let blend = mode(l.blend_mode.unwrap_or(raw::BlendMode::Normal));
    // sai2は不透明度を「塗り」に保存する。1つの不透明度に戻す
    if !ps_alpha || !blend.uses_fill() {
        (opacity, fill) = (opacity * fill, 1.0);
    }
    let kind = match l.children {
        Some(c) => Kind::Folder { children: c.into_iter().filter_map(|c| layer(c, &key, &masks, seen, notes)).collect(), open: l.opened.unwrap_or(true) },
        None => {
            let Some(mut px) = l.image_data.or(l.canvas) else {
                notes.push(format!("「{name}」は絵を持たないレイヤー（色調補正など）なので、読み飛ばしました"));
                return None;
            };
            let (x, y) = (l.left.unwrap_or(0.0) as i32, l.top.unwrap_or(0.0) as i32);
            if px.data.len() != px.width as usize * px.height as usize * 4 {
                notes.push(format!("「{name}」の画素を読めませんでした"));
                return None;
            }
            masks.iter().for_each(|m| apply_mask(&mut px, x, y, m));
            Kind::Pixels { x, y, width: px.width, height: px.height, pixels: Arc::new(px.data) }
        }
    };
    Some(PsdLayer { key, name, visible: l.hidden != Some(true), opacity, fill, ps_alpha, blend, clip: l.clipping == Some(true), kind })
}

fn apply_mask(px: &mut raw::PixelData, x: i32, y: i32, m: &raw::LayerMaskData) {
    let outside = m.default_color.unwrap_or(0.0) as u32;
    let (mx, my) = (m.left.unwrap_or(0.0) as i32, m.top.unwrap_or(0.0) as i32);
    let data = m.image_data.as_ref().or(m.canvas.as_ref());
    for (i, p) in px.data.chunks_exact_mut(4).enumerate() {
        let (cx, cy) = (x + (i as u32 % px.width) as i32 - mx, y + (i as u32 / px.width) as i32 - my);
        let v = data
            .filter(|d| cx >= 0 && cy >= 0 && (cx as u32) < d.width && (cy as u32) < d.height)
            .and_then(|d| {
                // マスクはRGBAの灰色か、1画素1バイトのどちらかで入っている
                let i = cy as usize * d.width as usize + cx as usize;
                let step = d.data.len() / (d.width as usize * d.height as usize).max(1);
                d.data.get(i * step).copied()
            })
            .map_or(outside, u32::from);
        p[3] = ((p[3] as u32 * v + 127) / 255) as u8;
    }
}

fn mode(m: raw::BlendMode) -> BlendMode {
    macro_rules! same { ($($n:ident)*) => { match m { $(raw::BlendMode::$n => BlendMode::$n,)* raw::BlendMode::Subtraction => BlendMode::Subtract, _ => BlendMode::Normal } } }
    same!(PassThrough Normal Darken Multiply ColorBurn LinearBurn DarkerColor Lighten Screen ColorDodge LinearDodge LighterColor Overlay SoftLight HardLight
        VividLight LinearLight PinLight HardMix Difference Exclusion Subtract Divide Hue Saturation Color Luminosity)
}

impl PsdFile {
    pub fn layer_count(&self) -> usize {
        fn count(l: &[PsdLayer]) -> usize {
            l.iter().map(|l| 1 + if let Kind::Folder { children, .. } = &l.kind { count(children) } else { 0 }).sum()
        }
        count(&self.layers)
    }

    /// レイヤーを分けて、1つのフォルダとして作品に入れる。まだどこにも置かれていない。
    pub fn to_folder(&self, doc: &mut Document, path: &Path) -> Layer {
        let mut inside = Folder::new(self.layers.iter().map(|l| build(l, doc, path, &mut HashMap::new(), &mut 0)).collect());
        inside.read_marks();
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let id = doc.new_id();
        let mut f = Layer::new(id, Content::Folder(Folder { psd: Some(path.to_owned()), ..inside }));
        f.name = name;
        f
    }

    /// 重ね直した結果を、完成画像と比べる。
    pub fn check(&self, fonts: &Arc<Fonts>) -> Option<Check> {
        let m = self.merged.as_ref()?;
        let mut doc = Document::new("", self.width, self.height, None);
        let folder = self.to_folder(&mut doc, Path::new("check"));
        doc.screens[0].layers.push(folder);
        let ours = Renderer::new(fonts.clone()).scenes(&doc).remove(0).flatten();
        if ours.len() != m.pixels.len() {
            return None;
        }
        let (mut sum, mut far) = (0u64, 0u64);
        for (a, b) in ours.chunks_exact(4).zip(m.pixels.chunks_exact(4)) {
            // 透明な画素の色は見えないので、白の上に置いた見た目で比べる
            let on_white = |p: &[u8], i: usize| (p[i] as i32 * p[3] as i32 + 255 * (255 - p[3] as i32)) / 255;
            let d = (0..3).map(|i| (on_white(a, i) - on_white(b, i)).abs()).max().unwrap_or(0);
            sum += d as u64;
            far += (d > 8) as u64;
        }
        let n = (m.pixels.len() / 4) as f64;
        Some(Check { mean: sum as f64 / n, percent: far as f64 / n * 100.0 })
    }
}

/// 前からあったレイヤーのうち、使い回す物。鍵はPSDの中での呼び名。
type Old = HashMap<String, Layer>;

fn build(l: &PsdLayer, doc: &mut Document, path: &Path, old: &mut Old, kept: &mut usize) -> Layer {
    let before = old.remove(&l.key);
    let content = match &l.kind {
        Kind::Folder { children, open } => {
            let open = before.as_ref().map_or(*open, |b| if let Content::Folder(f) = &b.content { f.open } else { *open });
            let part = before.as_ref().and_then(|b| b.part().cloned());
            let mut inside = Folder::new(children.iter().map(|c| build(c, doc, path, old, kept)).collect());
            match &before {
                Some(b) => stay(b, &mut inside),
                None => inside.read_marks(),
            }
            Content::Folder(Folder { open, psd_key: Some(l.key.clone()), part, ..inside })
        }
        Kind::Pixels { x, y, width, height, pixels } => {
            let source = Some(Source { path: path.to_owned(), layer: Some(l.key.clone()) });
            let a = Asset { name: l.name.clone(), width: *width, height: *height, cut: None, warp: None, origin: [*x, *y], source, pixels: pixels.clone() };
            // 背景や紙を透明にしたり、変形したりしてあれば、描き直した絵にも同じようにする
            let was = before.as_ref().and_then(|b| doc.assets.get(&b.asset()?)).filter(|a| a.flat().cut.is_some() || a.warp.is_some());
            let a = match was {
                Some(was) => {
                    let flat = was.flat();
                    let mut how = flat.cut.as_ref().map(|c| c.how.clone());
                    // 左や上に描き足すと、絵の左上の場所が変わる
                    how.iter_mut().for_each(|h| h.shift(flat.origin[0] - x, flat.origin[1] - y));
                    let a = a.with_cut(how).bent(was.field().cloned());
                    *kept += a.kept_spots().saturating_sub(was.kept_spots());
                    a
                }
                None => a,
            };
            let asset = doc.new_id();
            doc.assets.insert(asset, Arc::new(a));
            // 角を保って伸ばしてあれば、描き直した絵も同じ大きさに伸ばす
            let nine = before.as_ref().and_then(|b| if let Content::Image { nine, .. } = b.content { nine } else { None });
            Content::Image { asset, nine }
        }
    };
    // 位置と効果はこちらで付けた物を残し、重ね方はPSDに合わせる
    let mut n = match before {
        Some(b) => Layer { content, ..b },
        None => Layer::new(doc.new_id(), content),
    };
    n.name.clone_from(&l.name);
    (n.visible, n.opacity, n.fill, n.ps_alpha, n.blend, n.clip) = (l.visible, l.opacity, l.fill, l.ps_alpha, l.blend, l.clip);
    n
}

/// 差分のフォルダでは、PSDを読み直しても、こちらで選んでいる物を見せたままにする。
fn stay(before: &Layer, new: &mut Folder) {
    new.one = before.is_variant();
    let now = before.options().find(|o| o.visible).map(|o| o.id);
    if new.one {
        new.children.iter_mut().filter(|l| l.is_option()).for_each(|l| l.visible = Some(l.id) == now);
    }
}

fn psd_key(l: &Layer, doc: &Document) -> Option<String> {
    match &l.content {
        Content::Image { asset, .. } => doc.assets.get(asset)?.source.as_ref()?.layer.clone(),
        Content::Folder(f) => f.psd_key.clone(),
        _ => None,
    }
}

impl Refresh {
    /// 1枚の絵として置いた物を、新しい画素に差し替える。
    pub fn picture(doc: &mut Document, path: &Path, new: &Picture) -> Refresh {
        let mut out = Refresh::default();
        let ids: Vec<Id> = doc.assets.iter().filter(|(_, a)| a.source.as_ref().is_some_and(|s| s.path == path && s.layer.is_none())).map(|(id, _)| *id).collect();
        for id in ids {
            let old = &doc.assets[&id];
            if *old.raw() == new.pixels && (old.flat().width, old.flat().height) == (new.width, new.height) {
                continue;
            }
            let a = old.renew(new.width, new.height, new.pixels.clone());
            out.kept += a.kept_spots().saturating_sub(old.kept_spots());
            doc.assets.insert(id, Arc::new(a));
            out.updated += 1;
        }
        out
    }

    /// レイヤーを分けて置いた物を差し替える。間に挟んだ文字などは、すぐ下にあったレイヤーの上に残す。
    pub fn layers(doc: &mut Document, path: &Path, new: &PsdFile) -> Refresh {
        let mut out = Refresh::default();
        let mut folders: Vec<Id> = vec![];
        for s in &doc.screens {
            s.layers.iter().for_each(|l| {
                l.visit(&mut |l| {
                    if matches!(&l.content, Content::Folder(f) if f.psd.as_deref() == Some(path)) {
                        folders.push(l.id)
                    }
                })
            });
        }
        for id in folders {
            let Some(root) = doc.layer(id).cloned() else { continue };
            let before = root.children().to_vec();
            let (mut old, mut own) = (Old::new(), vec![]);
            take_apart(&before, None, doc, &mut old, &mut own);
            let known: HashSet<String> = old.keys().cloned().collect();
            let mut children: Vec<Layer> = new.layers.iter().map(|l| build(l, doc, path, &mut old, &mut out.kept)).collect();
            fn names(l: &[PsdLayer], f: &mut impl FnMut(&PsdLayer)) {
                l.iter().for_each(|l| {
                    f(l);
                    if let Kind::Folder { children, .. } = &l.kind {
                        names(children, f)
                    }
                });
            }
            names(&new.layers, &mut |l| {
                if !known.contains(&l.key) {
                    out.added.push(l.name.clone())
                }
            });
            out.removed.extend(old.into_values().map(|l| l.name));
            for (below, layer) in own {
                put_back(&mut children, below.as_ref(), layer, doc);
            }
            let mut inside = Folder::new(children);
            stay(&root, &mut inside);
            if let Some(c) = doc.layer_mut(id).and_then(Layer::children_mut) {
                *c = inside.children;
            }
            out.updated += 1;
        }
        out.removed.sort();
        out
    }
}

/// 戻す場所。Ok(鍵)はその上、Err(鍵)はそのフォルダの一番下。Noneは全体の一番下。
type Below = Option<std::result::Result<String, String>>;

/// PSDから来た物と、こちらで足した物に分ける。
fn take_apart(list: &[Layer], parent: Option<&str>, doc: &Document, old: &mut Old, own: &mut Vec<(Below, Layer)>) {
    let mut below: Below = parent.map(|p| Err(p.to_owned()));
    let mut at = own.len();
    for l in list {
        match psd_key(l, doc) {
            Some(k) => {
                take_apart(l.children(), Some(&k), doc, old, own);
                old.insert(k.clone(), l.clone());
                below = Some(Ok(k));
                at = own.len();
            }
            None => {
                // 同じ所に続けて挟んだ物は、上から順に戻すと元の並びになる
                own.insert(at, (below.clone(), l.clone()));
            }
        }
    }
}

fn put_back(list: &mut Vec<Layer>, below: Option<&std::result::Result<String, String>>, layer: Layer, doc: &Document) {
    fn go(list: &mut Vec<Layer>, below: &std::result::Result<String, String>, layer: &mut Option<Layer>, doc: &Document) {
        for i in 0..list.len() {
            let key = psd_key(&list[i], doc);
            match below {
                Ok(k) if key.as_ref() == Some(k) => {
                    list.insert(i + 1, layer.take().expect("一度だけ戻す"));
                    return;
                }
                Err(k) if key.as_ref() == Some(k) => {
                    if let Some(c) = list[i].children_mut() {
                        c.insert(0, layer.take().expect("一度だけ戻す"));
                        return;
                    }
                }
                _ => {}
            }
            if let Some(c) = list[i].children_mut() {
                go(c, below, layer, doc);
                if layer.is_none() {
                    return;
                }
            }
        }
    }
    let mut layer = Some(layer);
    match below {
        None => list.insert(0, layer.take().expect("一度だけ戻す")),
        Some(b) => {
            go(list, b, &mut layer, doc);
            // 目印のレイヤーが消えていたら、見失わないよう一番上に置く
            list.extend(layer);
        }
    }
}

/// レイヤーを分けて置いたPSDと、1枚で置いた絵の、元ファイルの一覧。
pub(crate) fn sources(doc: &Document) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = doc.used_assets().values().filter_map(|a| Some(a.source.as_ref()?.path.clone())).collect();
    for s in &doc.screens {
        s.layers.iter().for_each(|l| {
            l.visit(&mut |l| {
                if let Content::Folder(f) = &l.content {
                    v.extend(f.psd.clone())
                }
            })
        });
    }
    v.sort();
    v.dedup();
    v
}
