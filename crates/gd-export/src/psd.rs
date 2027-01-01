//! sai2やPhotoshopで開ける、レイヤーの分かれたPSD。
//!
//! 文字と図形は画素になる。フォルダ、合成モード、不透明度、クリッピング、マスクは、PSDの同じ機能で表す。
//! 縁取りや色合いの調整は、絵に焼き込む。フォルダ全体に付けた効果は、フォルダごと1枚にまとめる。

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use ag_psd::psd as raw;
use gd_core::{Adjust, BlendMode, Color, Document, Layer, Part};
use gd_io::{Error, Result};
use gd_render::Renderer;
use gd_text::Fonts;

use crate::bake::Baker;

/// PSDの1辺の限度
const LIMIT: u32 = 30000;

/// 画面1つを、PSDのファイルの中身にする。
pub fn psd(doc: &Document, screen: usize, fonts: &Arc<Fonts>) -> Result<Vec<u8>> {
    let (w, h) = (doc.screens[screen].width, doc.screens[screen].height);
    if w > LIMIT || h > LIMIT {
        return Err(Error(format!("PSDにできるのは、1辺が{LIMIT}pxまでの絵です")));
    }
    let merged = Renderer::new(fonts.clone()).scenes(doc).swap_remove(screen).flatten();
    // 仕上げは、重ねると同じ見た目になる絵に置き換える
    let ready = crate::bake::plain(doc, screen, fonts);
    let settled = Renderer::new(fonts.clone()).settle(&ready, screen);
    let doc = settled.as_ref().unwrap_or(&ready);
    let s = &doc.screens[screen];
    // 画面の外の部分も残す。ただし、とても大きな絵がはみ出している時は、画面1つ分の外側までにする
    let area = [-(w as i32), -(h as i32), 2 * w as i32, 2 * h as i32];
    let mut b = Baker::new(doc, fonts);
    let mut children = vec![];
    if let Some(Color(c)) = s.background {
        children.push(pixels("背景", [0, 0, w as i32, h as i32], c.repeat(w as usize * h as usize)));
    }
    children.extend(layers(&mut b, doc, &s.layers, area));
    let mut file =
        raw::Psd { width: w as f64, height: h as f64, children: Some(children), image_data: Some(raw::PixelData { width: w, height: h, data: merged }), ..Default::default() };
    if let Some(p) = s.print {
        let (dot, len) = (raw::ResolutionUnit::Ppi, raw::DimensionUnit::Centimeters);
        file.image_resources.get_or_insert_default().resolution_info = Some(raw::ResolutionInfo {
            horizontal_resolution: p.dpi,
            horizontal_resolution_unit: dot,
            width_unit: len,
            vertical_resolution: p.dpi,
            vertical_resolution_unit: dot,
            height_unit: len,
        });
    }
    // 書き込みの部品は、書けない物があると止まる作りなので、作業中の作品を巻き込まないようにする
    catch_unwind(AssertUnwindSafe(|| ag_psd::write_psd(&file, &raw::WriteOptions { no_background: Some(true), ..Default::default() })))
        .map_err(|_| Error("PSDにできませんでした".into()))
}

fn pixels(name: &str, r: [i32; 4], data: Vec<u8>) -> raw::Layer {
    let [left, top, right, bottom] = r.map(|v| Some(v as f64));
    let image_data = Some(raw::PixelData { width: (r[2] - r[0]) as u32, height: (r[3] - r[1]) as u32, data });
    let mut l = raw::Layer { left, top, right, bottom, image_data, opacity: Some(1.0), ..Default::default() };
    l.additional_info.name = Some(name.into());
    l
}

/// 中だけで1枚に重ねてから効果を付けるフォルダか。PSDのフォルダでは表せない。
fn whole(l: &Layer) -> bool {
    let fx = &l.effects;
    fx.has_edge() || fx.blur > 0.0 || fx.adjust != Adjust::default() || !fx.curves.is_default() || l.part().and_then(Part::shown).is_some()
}

fn layers(b: &mut Baker, doc: &Document, list: &[Layer], area: [i32; 4]) -> Vec<raw::Layer> {
    let mut out = vec![];
    // クリッピングの下地。まだなければNone、何も描かれていなければSome(false)
    let mut base = None;
    for l in list {
        // 何も描かれていない物で切り抜いていた物は、どこにも見えない
        if l.clip && base == Some(false) {
            continue;
        }
        let mut one = layer(b, doc, l, area);
        if !l.clip {
            base = Some(one.is_some());
        } else if base.is_none()
            && let Some(n) = &mut one
        {
            // 下地がなければ、ふつうに描く。印を残すと、足した「背景」で切り抜かれる
            n.clipping = Some(false);
        }
        out.extend(one);
    }
    out
}

fn layer(b: &mut Baker, doc: &Document, l: &Layer, area: [i32; 4]) -> Option<raw::Layer> {
    let name = doc.layer_name(l);
    // 縁取りはマスクした形に付くので、その時だけはマスクも焼き込む
    let own = l.mask.is_some() && !l.effects.has_edge();
    let bare = if own { Layer { mask: None, ..l.clone() } } else { l.clone() };
    let group = l.is_folder() && !whole(l);
    let (mut n, rect) = if group {
        let mut list = layers(b, doc, l.children(), area);
        if l.is_variant() {
            // 差分は、PSDToolなどで切り替えられる名前にする
            let names: Vec<String> = l.options().map(|o| doc.layer_name(o)).collect();
            list.iter_mut().filter(|n| n.clipping != Some(true)).filter_map(|n| n.additional_info.name.as_mut()).for_each(|n| {
                if names.contains(n) && !n.starts_with(['*', '!']) {
                    n.insert(0, '*');
                }
            });
        }
        let mut n = raw::Layer { children: Some(list), opened: Some(true), ..Default::default() };
        n.additional_info.name = Some(name);
        let r = b.reach(doc, l).map(|r| r.expand()).map(|r| [r.x0 as i32, r.y0 as i32, r.x1 as i32, r.y1 as i32]);
        (n, r.and_then(|r| crate::bake::meet(r, area)))
    } else if let Some(s) = b.bake(&bare, area) {
        let rect = s.rect;
        (pixels(&name, rect, s.pixels), Some(rect))
    } else if l.role.is_some() && matches!(l.content, gd_core::Content::Paint { .. }) {
        // 役割の付いた空のレイヤーは、これからsai2で描くための物なので残す
        let mut n = raw::Layer::default();
        n.additional_info.name = Some(name);
        (n, None)
    } else {
        return None;
    };
    if own
        && let Some(r) = rect
        && let Some(seen) = b.seen(l, r)
    {
        let [left, top, right, bottom] = r.map(|v| Some(v as f64));
        let data = seen.into_iter().flat_map(|v| [v, v, v, 255]).collect();
        let image_data = Some(raw::PixelData { width: (r[2] - r[0]) as u32, height: (r[3] - r[1]) as u32, data });
        // 「囲んだ部分だけ残す」のマスクは、外側が隠れている
        let outside = l.mask.as_ref().map_or(0, |m| m.hide.base());
        n.additional_info.mask = Some(raw::LayerMaskData { left, top, right, bottom, default_color: Some(255.0 - outside as f64), image_data, ..Default::default() });
    }
    // 部品は、中だけで重ねてから置く
    let blend = if l.blend == BlendMode::PassThrough && (l.part().is_some() || !group) { BlendMode::Normal } else { l.blend };
    n.blend_mode = Some(mode(blend));
    n.hidden = Some(!l.visible);
    n.clipping = Some(l.clip);
    if blend.uses_fill() && !l.ps_alpha {
        // sai2と同じ書き方。不透明度を「塗り」に入れる
        n.opacity = Some(1.0);
        n.additional_info.fill_opacity = Some(l.opacity * l.fill);
        n.additional_info.transparency_shapes_layer = Some(false);
    } else if blend.uses_fill() {
        n.opacity = Some(l.opacity);
        n.additional_info.fill_opacity = Some(l.fill);
        n.additional_info.transparency_shapes_layer = Some(true);
    } else {
        n.opacity = Some(l.opacity * l.fill);
    }
    Some(n)
}

fn mode(m: BlendMode) -> raw::BlendMode {
    macro_rules! same { ($($n:ident)*) => { match m { $(BlendMode::$n => raw::BlendMode::$n,)* BlendMode::Subtract => raw::BlendMode::Subtraction } } }
    same!(PassThrough Normal Darken Multiply ColorBurn LinearBurn DarkerColor Lighten Screen ColorDodge LinearDodge LighterColor Overlay SoftLight HardLight
        VividLight LinearLight PinLight HardMix Difference Exclusion Divide Hue Saturation Color Luminosity)
}
