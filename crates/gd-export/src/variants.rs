//! 差分の組み合わせを、同じ大きさの絵としてまとめて書き出す。

use std::{collections::BTreeMap, path::Path, sync::Arc};

use gd_core::{Document, Id, Pick};
use gd_io::{Error, Result, write_png, write_whole};
use gd_render::Renderer;
use gd_text::Fonts;
use rayon::prelude::*;
use serde::Serialize;

use crate::safe_name;

/// 差分の書き出し方。
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct VariantOptions {
    /// まわりの透明な余白を、全部同じ範囲で切り取る
    pub trim: bool,
    pub json: bool,
    /// 元の大きさに対する割合（%）
    pub percent: u32,
}
impl Default for VariantOptions {
    fn default() -> Self {
        VariantOptions { trim: true, json: true, percent: 100 }
    }
}

/// 一度に書き出せる数。
pub const VARIANT_MAX: usize = 1000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListFile<'a> {
    version: u32,
    name: &'a str,
    /// 書き出した絵の大きさ
    width: u32,
    height: u32,
    /// 元の画面での、左上の場所と大きさ
    rect: [i32; 4],
    screen: [u32; 2],
    images: Vec<ListImage>,
}
#[derive(Serialize)]
struct ListImage {
    file: String,
    /// 差分の名前と、選んだ物の名前
    choices: BTreeMap<String, String>,
}

/// 組み合わせごとのファイル名。拡張子も付ける。
pub fn variant_files(doc: &Document, base: &str, picks: &[Pick]) -> Vec<String> {
    let mut used: Vec<String> = vec![];
    picks
        .iter()
        .map(|p| {
            let names: Vec<String> = doc.pick_names(p).into_iter().map(|n| n.1).collect();
            let whole = safe_name(&[&[base.to_owned()][..], &names].concat().join("_"), "差分");
            let mut name = whole.clone();
            for n in 2.. {
                // Windowsでは、大文字と小文字だけが違う名前は同じファイルになる
                if !used.contains(&name.to_lowercase()) {
                    break;
                }
                name = format!("{whole}_{n}");
            }
            used.push(name.to_lowercase());
            format!("{name}.png")
        })
        .collect()
}
/// 一覧のファイルの名前。
pub fn variant_list(base: &str) -> String {
    format!("{}_variants.json", safe_name(base, "差分"))
}

/// 差分の組み合わせを、`dir`に書き出す。返すのは絵の数。
pub fn write_variants(doc: &Document, screen: Id, base: &str, picks: &[Pick], dir: &Path, opt: &VariantOptions, fonts: &Arc<Fonts>) -> Result<usize> {
    std::fs::create_dir_all(dir).map_err(|e| Error(format!("フォルダ「{}」を使えませんでした。{e}", dir.display())))?;
    // ほかの画面は描かない
    let mut doc = doc.clone();
    doc.screens.retain(|s| s.id == screen);
    let Some(s) = doc.screens.first() else { return Err(Error("書き出す画面がありません".into())) };
    let (w, h, dpi) = (s.width, s.height, s.print.map(|p| p.dpi));
    let mut r = Renderer::new(fonts.clone());
    let mut area = [0, 0, w as i32, h as i32];
    if opt.trim && s.background.is_none() {
        // 使う物を全部見せた絵の範囲なら、どの組み合わせもはみ出さない
        let mut all = doc.clone();
        all.show_pick(&picks.iter().flatten().map(|p| (p.0, None)).collect());
        picks.iter().flatten().filter_map(|p| p.1).for_each(|i| all.layer_mut(i).into_iter().for_each(|l| l.visible = true));
        if let Some(b) = ink(&r.scenes(&all).remove(0).flatten(), w as usize) {
            area = b;
        }
    }
    let (cw, ch) = ((area[2] - area[0]) as u32, (area[3] - area[1]) as u32);
    let k = opt.percent.clamp(1, 400) as f64 / 100.0;
    let size = [cw, ch].map(|v| ((v as f64 * k).round() as u32).clamp(1, 16384));
    let files = variant_files(&doc, base, picks);
    // 大きな絵を全部ためないよう、少しずつ描いて書く
    for (picks, files) in picks.chunks(4).zip(files.chunks(4)) {
        let shots: Vec<Vec<u8>> = picks
            .iter()
            .map(|p| {
                doc.show_pick(p);
                r.scenes(&doc).remove(0).cut(area)
            })
            .collect();
        shots.into_par_iter().zip(files).try_for_each(|(px, f)| {
            if k == 1.0 && dpi.is_none() {
                return write_png(&dir.join(f), cw, ch, &px);
            }
            gd_io::write_picture(&dir.join(f), cw, ch, px, Some((size[0], size[1])), dpi, gd_io::Format::Png)
        })?;
    }
    if opt.json {
        let images = picks.iter().zip(files).map(|(p, file)| ListImage { file, choices: doc.pick_names(p).into_iter().collect() }).collect();
        let list = ListFile { version: 1, name: base, width: size[0], height: size[1], rect: [area[0], area[1], cw as i32, ch as i32], screen: [w, h], images };
        let text = serde_json::to_string_pretty(&list).map_err(|e| Error(e.to_string()))?;
        write_whole(&dir.join(variant_list(base)), text.as_bytes())?;
    }
    Ok(picks.len())
}

/// 透明でない所の範囲。[左, 上, 右, 下]
fn ink(px: &[u8], w: usize) -> Option<[i32; 4]> {
    let mut out: Option<[i32; 4]> = None;
    for (y, row) in px.chunks_exact(w * 4).enumerate() {
        let Some(a) = row.chunks_exact(4).position(|p| p[3] > 0) else { continue };
        let b = w - row.chunks_exact(4).rev().position(|p| p[3] > 0).unwrap_or(0);
        let (a, b, y) = (a as i32, b as i32, y as i32);
        out = Some(out.map_or([a, y, b, y + 1], |o| [o[0].min(a), o[1], o[2].max(b), y + 1]));
    }
    out
}
