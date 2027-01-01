//! 素材のファイルを読む。PhotoshopやIllustrator、GIMPなどで使われている形の物。
//!
//! 使う人が自分のパソコンに持っている物を、見本帳に足すために使う。

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
};

use ag_psd::{
    abr::{BrushShape, ReadAbrOptions},
    descriptor::{Descriptor, DescriptorValue, parse_color, read_descriptor_structure},
    psd::{BooleanOperation, Color as Raw},
    reader::{PsdReader, read_pattern},
};
use gd_core::{
    Color, Fill, Lut, Shape, Stops,
    brush::{Nib, Stamp},
    kurbo::{Affine, BezPath, Cap, Join, PathEl, Point, Shape as _, Stroke, StrokeOpts, stroke},
};

use crate::{Error, Result, picture};

/// 見つかった素材。
#[derive(Clone, Debug)]
pub struct Found {
    pub name: String,
    /// ファイルの中での、まとまりの名前
    pub group: String,
    pub stuff: Stuff,
}
#[derive(Clone, Debug)]
pub enum Stuff {
    Color(Color),
    Ramp(Fill),
    /// 繰り返して使う絵（RGBA8）
    Tile {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    },
    Figure(Box<Shape>),
    Brush(Box<Pen>),
    /// 色の変換表
    Lut(Lut),
}
/// 読み込んだブラシ。割合はどれも0〜1。
#[derive(Clone, Debug)]
pub struct Pen {
    pub size: f64,
    pub opacity: f64,
    pub soft: f64,
    pub grain: f64,
    pub by_size: bool,
    pub by_flow: bool,
    pub stamp: Option<Stamp>,
    /// 先端の形。幅・高さ・濃さ。`stamp`の`nib`は、使う側で入れる
    pub tip: Option<(u32, u32, Vec<u8>)>,
}

/// 1つのファイルに入っていた物。
#[derive(Clone, Debug, Default)]
pub struct Pack {
    pub list: Vec<Found>,
    /// 形が特別で、使えなかった物の数
    pub missed: usize,
    /// 似た形に置き換えた物の数
    pub near: usize,
}

/// 絵のファイルを、何として読むか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Tile,
    Tip,
}

/// 素材だけのファイル
pub const PACKS: &[&str] = &["abr", "ase", "aco", "gpl", "grd", "pat", "csh", "svg", "cube"];
/// 素材としても使える、ふつうの絵
pub const PICTURES: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp"];

fn extension(p: &Path) -> String {
    p.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}
/// 素材のファイルか。
pub fn is_pack(p: &Path) -> bool {
    PACKS.contains(&extension(p).as_str())
}

/// 先端の絵の、長い方の辺の上限
const TIP: u32 = 384;
/// 柄の絵の、長い方の辺の上限
const TILE: u32 = 2048;
/// 1つのファイルから読む数の上限
const MOST: usize = 3000;

pub fn open_pack(path: &Path, want: Want) -> Result<Pack> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = extension(path);
    let mut pack = if PICTURES.contains(&ext.as_str()) {
        let p = picture::open_picture(path)?;
        Pack { list: vec![picture_as(want, &stem, p.width, p.height, &p.pixels)?], ..Default::default() }
    } else {
        let bytes = picture::read_stable(path)?;
        let read = || match ext.as_str() {
            "abr" => brushes(&bytes, &stem),
            "ase" => swatches(&bytes),
            "aco" => old_swatches(&bytes),
            "gpl" => palette(&bytes),
            "grd" => ramps(&bytes),
            "pat" => patterns(&bytes),
            "csh" => figures(&bytes),
            "svg" => drawing(&bytes, &stem),
            "cube" => table(&bytes, &stem),
            _ => Err("この種類の素材は読めません".into()),
        };
        // 壊れたファイルでは、読む部品が途中で止まることがある
        let got = catch_unwind(AssertUnwindSafe(read)).unwrap_or_else(|_| Err("中身が壊れているようです".into()));
        got.map_err(|e| Error(format!("「{name}」を読めませんでした。{e}")))?
    };
    // 同じ色が、何度も入っているファイルがある
    let mut seen = std::collections::HashSet::new();
    pack.list.retain(|f| !matches!(f.stuff, Stuff::Color(c) if !seen.insert((f.group.clone(), f.name.clone(), c.0))));
    pack.list.truncate(MOST);
    if pack.list.is_empty() {
        return Err(Error(format!("「{name}」には、使える素材がありませんでした")));
    }
    for (i, f) in pack.list.iter_mut().enumerate() {
        f.name = tidy(&f.name);
        f.group = tidy(&f.group);
        if f.name.is_empty() {
            f.name = format!("{} {}", stem, i + 1);
        }
    }
    Ok(pack)
}

/// 各国語用の印（`$$$/…=名前`）や、見えない字を除く。
fn tidy(s: &str) -> String {
    let s = if s.starts_with("$$$") { s.rsplit_once('=').map_or(s, |s| s.1) } else { s };
    s.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(60).collect()
}

type Read<T> = std::result::Result<T, String>;

fn table(b: &[u8], stem: &str) -> Read<Pack> {
    let (_, l) = Lut::read_cube(&String::from_utf8_lossy(b))?;
    // 中の名前は「Untitled」や作ったソフトの名前のことが多いので、ファイルの名前にする
    Ok(Pack { list: vec![Found { name: stem.into(), group: String::new(), stuff: Stuff::Lut(l) }], ..Default::default() })
}
fn odd(e: impl std::fmt::Display) -> String {
    format!("中身の形が、知っている物と違います（{e}）")
}

/// 前から順に読む。足りなければ`None`。
struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }
    fn i16(&mut self) -> Option<i16> {
        self.u16().map(|v| v as i16)
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }
    /// 字の数の後に、UTF-16の字が続く
    fn text(&mut self) -> Option<String> {
        let n = self.u32()? as usize;
        let b = self.take(n.checked_mul(2)?)?;
        let units: Vec<u16> = b.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).take_while(|&u| u != 0).collect();
        Some(String::from_utf16_lossy(&units))
    }
}

// ---- 色 ----

fn rgb(r: f64, g: f64, b: f64) -> Color {
    let v = [r, g, b].map(|v| if v.is_finite() { (v * 255.0).round().clamp(0.0, 255.0) as u8 } else { 0 });
    Color([v[0], v[1], v[2], 255])
}
/// 印刷の色。色の設定を使わない、おおよその変換
fn cmyk(c: f64, m: f64, y: f64, k: f64) -> Color {
    let f = |v: f64| (1.0 - v.clamp(0.0, 1.0)) * (1.0 - k.clamp(0.0, 1.0));
    rgb(f(c), f(m), f(y))
}
/// `h`は度、ほかは0〜1
fn hsb(h: f64, s: f64, b: f64) -> Color {
    let f = |n: f64| {
        let k = (n + h / 60.0).rem_euclid(6.0);
        b - b * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    rgb(f(5.0), f(3.0), f(1.0))
}
/// `l`は0〜100
fn lab(l: f64, a: f64, b: f64) -> Color {
    let y = (l + 16.0) / 116.0;
    let f = |t: f64| if t > 6.0 / 29.0 { t * t * t } else { (t - 4.0 / 29.0) * 3.0 * (6.0f64 / 29.0).powi(2) };
    let (x, y, z) = (0.96422 * f(y + a / 500.0), f(y), 0.82521 * f(y - b / 200.0));
    let g = |v: f64| if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    rgb(g(3.1338561 * x - 1.6168667 * y - 0.4906146 * z), g(-0.9787684 * x + 1.9161415 * y + 0.0334540 * z), g(0.0719453 * x - 0.2289914 * y + 1.4052427 * z))
}
fn from_raw(c: &Raw) -> Color {
    match c {
        Raw::Rgba(c) => rgb(c.r / 255.0, c.g / 255.0, c.b / 255.0),
        Raw::Rgb(c) => rgb(c.r / 255.0, c.g / 255.0, c.b / 255.0),
        Raw::Frgb(c) => rgb(c.fr, c.fg, c.fb),
        Raw::Hsb(c) => hsb(c.h, c.s / 100.0, c.b / 100.0),
        Raw::Cmyk(c) => cmyk(c.c / 100.0, c.m / 100.0, c.y / 100.0, c.k / 100.0),
        Raw::Lab(c) => lab(c.l, c.a, c.b),
        Raw::Grayscale(c) => cmyk(0.0, 0.0, 0.0, c.k / 100.0),
    }
}
fn color(name: String, group: &str, c: Color) -> Found {
    Found { name: if name.trim().is_empty() { c.to_hex() } else { name }, group: group.into(), stuff: Stuff::Color(c) }
}

/// Adobeのソフトで共通の色見本（.ase）
fn swatches(b: &[u8]) -> Read<Pack> {
    if b.get(4..6) == Some(&[0xe0, 0xa5]) {
        return Err("Asepriteの絵のファイルです（色見本と拡張子が同じですが、別の物です）。AsepriteでPNGに書き出してから開いてください".into());
    }
    fn name(b: &mut Bytes) -> Option<String> {
        let n = b.u16()? as usize;
        let units: Vec<u16> = b.take(n * 2)?.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).take_while(|&u| u != 0).collect();
        Some(String::from_utf16_lossy(&units))
    }
    fn one(mut b: Bytes, group: &str) -> Option<Found> {
        let name = name(&mut b)?;
        let space = b.take(4)?.to_ascii_uppercase();
        let mut v = || b.u32().map(|v| f32::from_bits(v) as f64);
        let c = match space.as_slice() {
            b"RGB " => rgb(v()?, v()?, v()?),
            b"CMYK" => cmyk(v()?, v()?, v()?, v()?),
            // 1が白
            b"GRAY" => {
                let v = v()?;
                rgb(v, v, v)
            }
            b"LAB " => lab(v()? * 100.0, v()?, v()?),
            _ => return None,
        };
        Some(color(name, group, c))
    }
    let mut b = Bytes(b);
    if b.take(4) != Some(b"ASEF") || b.take(8).is_none() {
        return Err(odd("印がありません"));
    }
    let mut p = Pack::default();
    let mut group = String::new();
    // 数の欄が合っていないファイルもあるので、終わりまで読む
    while let Some(kind) = b.u16() {
        let Some(body) = b.u32().and_then(|n| b.take(n as usize)) else { break };
        match kind {
            0xc001 => group = name(&mut Bytes(body)).unwrap_or_default(),
            0xc002 => group.clear(),
            1 => match one(Bytes(body), &group) {
                Some(f) => p.list.push(f),
                None => p.missed += 1,
            },
            _ => {}
        }
    }
    Ok(p)
}

/// Photoshopの色見本（.aco）
fn old_swatches(b: &[u8]) -> Read<Pack> {
    fn list(b: &mut Bytes, named: bool, out: &mut Pack) -> Option<()> {
        let n = b.u16()?;
        let mut look = Bytes(b.0);
        let mut wide = false;
        for _ in 0..n {
            let v = [look.u16()?, look.u16()?, look.u16()?, look.u16()?, look.u16()?];
            wide |= v[0] == 7 && v[1] > 10000;
            if named {
                look.text()?;
            }
        }
        for _ in 0..n {
            let (space, v) = (b.u16()?, [b.u16()?, b.u16()?, b.u16()?, b.u16()?]);
            let name = if named { b.text()? } else { String::new() };
            let f = v.map(|v| v as f64 / 65535.0);
            let ab = |v: u16| v as i16 as f64 / 100.0;
            let c = match space {
                0 => rgb(f[0], f[1], f[2]),
                1 => hsb(f[0] * 360.0, f[1], f[2]),
                2 => cmyk(1.0 - f[0], 1.0 - f[1], 1.0 - f[2], 1.0 - f[3]),
                // Kritaは、別の幅と順番で書く
                7 if wide => lab(f[2] * 100.0, v[1] as f64 / 256.0 - 128.0, v[0] as f64 / 256.0 - 128.0),
                7 => lab(v[0] as f64 / 100.0, ab(v[1]), ab(v[2])),
                // インクの量なので、0が白
                8 => cmyk(0.0, 0.0, 0.0, v[0] as f64 / 1e4),
                _ => {
                    out.missed += 1;
                    continue;
                }
            };
            out.list.push(color(name, "", c));
        }
        Some(())
    }
    let mut b = Bytes(b);
    let (mut first, mut second) = (Pack::default(), Pack::default());
    let short = || odd("短すぎます");
    match b.u16().ok_or_else(short)? {
        1 => {
            list(&mut b, false, &mut first).ok_or_else(short)?;
            // 新しい物は、名前の付いた同じ色が後に続く
            if b.u16() == Some(2) && list(&mut b, true, &mut second).is_some() && second.list.len() == first.list.len() {
                first = second;
            }
        }
        2 => list(&mut b, true, &mut first).ok_or_else(short)?,
        v => return Err(odd(format!("版 {v}"))),
    }
    Ok(first)
}

/// GIMPやKritaの色見本（.gpl）
fn palette(b: &[u8]) -> Read<Pack> {
    let s = String::from_utf8_lossy(b);
    let mut lines = s.trim_start_matches('\u{feff}').lines();
    if !lines.next().is_some_and(|l| l.trim() == "GIMP Palette") {
        return Err(odd("1行目が違います"));
    }
    let mut p = Pack::default();
    for l in lines.map(str::trim).filter(|l| l.starts_with(|c: char| c.is_ascii_digit())) {
        let mut rest = l;
        let mut v = [0u8; 3];
        let mut ok = true;
        for v in &mut v {
            let (n, r) = rest.split_at(rest.find(char::is_whitespace).unwrap_or(rest.len()));
            ok &= n.parse().map(|n| *v = n).is_ok();
            rest = r.trim_start();
        }
        if ok {
            let name = if rest == "Untitled" { "" } else { rest };
            p.list.push(color(name.into(), "", Color([v[0], v[1], v[2], 255])));
        }
    }
    Ok(p)
}

// ---- グラデーション ----

fn number(d: &Descriptor, key: &str) -> f64 {
    match d.get(key) {
        Some(DescriptorValue::Double(v)) => *v,
        Some(DescriptorValue::UnitDouble(v)) => v.value,
        Some(DescriptorValue::Integer(v)) => *v as f64,
        _ => 0.0,
    }
}
fn items<'a>(d: &'a Descriptor, key: &str) -> Vec<&'a Descriptor> {
    let Some(DescriptorValue::List(l)) = d.get(key) else { return vec![] };
    l.iter().filter_map(|v| if let DescriptorValue::Descriptor(d) = v { Some(d) } else { None }).collect()
}

/// Photoshopのグラデーション（.grd）
fn ramps(b: &[u8]) -> Read<Pack> {
    if b.get(..4) != Some(b"8BGR") {
        return Err(odd("印がありません"));
    }
    let mut head = Bytes(&b[4..]);
    match (head.u16(), head.u32()) {
        (Some(5), Some(16)) => {}
        (Some(v), _) if v < 5 => return Err("古い形（Photoshop 5まで）のグラデーションには対応していません".into()),
        _ => return Err(odd("版が違います")),
    }
    let top = read_descriptor_structure(&mut PsdReader::new(head.0, None, None)).map_err(odd)?;
    let mut p = Pack::default();
    walk(&top, "", 0, &mut p);
    Ok(p)
}
/// 新しいPhotoshopは、まとまりを入れ子にして書く。どの深さにあっても拾う。
fn walk(d: &Descriptor, group: &str, depth: usize, out: &mut Pack) {
    if depth > 8 {
        return;
    }
    if d.get("GrdF").is_some() {
        let name = if let Some(DescriptorValue::Text(n)) = d.get("Nm  ") { n.clone() } else { String::new() };
        match ramp(d) {
            Some(f) => out.list.push(Found { name, group: group.into(), stuff: Stuff::Ramp(f) }),
            None => out.missed += 1,
        }
        return;
    }
    for (_, v) in &d.items {
        match v {
            DescriptorValue::Descriptor(d) => walk(d, group, depth + 1, out),
            DescriptorValue::List(l) => l.iter().for_each(|v| {
                if let DescriptorValue::Descriptor(d) = v {
                    walk(d, group, depth + 1, out)
                }
            }),
            _ => {}
        }
    }
}
fn ramp(d: &Descriptor) -> Option<Fill> {
    let at = |d: &Descriptor| (number(d, "Lctn") / 4096.0).clamp(0.0, 1.0);
    let half = |d: &Descriptor| (number(d, "Mdpn") / 100.0).clamp(0.05, 0.95);
    let clear = items(d, "Trns").iter().map(|t| (at(t), half(t), [number(t, "Opct") / 100.0; 4])).collect::<Vec<_>>();
    let solid = items(d, "Clrs").into_iter().map(|c| {
        let own = match c.get("Clr ") {
            Some(DescriptorValue::Descriptor(v)) => parse_color(v).ok().map(|c| from_raw(&c)),
            _ => None,
        };
        // 色の指定がない所は、その時の描画色や背景色になる。黒から白として読む
        let rest = if matches!(c.get("Type"), Some(DescriptorValue::Enum(e)) if e.ends_with("BckC")) { Color([255; 4]) } else { Color([0, 0, 0, 255]) };
        (at(c), half(c), own.unwrap_or(rest).0.map(|v| v as f64 / 255.0))
    });
    let solid: Vec<_> = solid.collect();
    if solid.is_empty() {
        return None;
    }
    let mut marks: Vec<f64> = vec![0.0, 1.0];
    for l in [&solid, &clear] {
        marks.extend(l.iter().map(|s| s.0));
        // 真ん中がずれている所は、そこにも色を置いて近づける
        marks.extend(l.windows(2).filter(|w| (w[1].1 - 0.5).abs() > 0.03).map(|w| w[0].0 + (w[1].0 - w[0].0) * w[1].1));
    }
    marks.sort_by(f64::total_cmp);
    marks.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    let value = |t: f64| {
        let mut c = between(&solid, t);
        c[3] = if clear.is_empty() { 1.0 } else { between(&clear, t)[0] };
        c
    };
    let mut list: Vec<(f64, [f64; 4])> = marks.iter().map(|&t| (t, value(t))).collect();
    // 多すぎる時は、なくても見た目が変わらない所から減らす
    while list.len() > Stops::MAX + 2 {
        let gap = |i: usize| {
            let (a, b, c) = (list[i - 1], list[i], list[i + 1]);
            let t = (b.0 - a.0) / (c.0 - a.0).max(1e-9);
            (0..4).map(|k| (a.1[k] + (c.1[k] - a.1[k]) * t - b.1[k]).abs()).sum::<f64>() * (c.0 - a.0)
        };
        let least = (1..list.len() - 1).min_by(|&a, &b| gap(a).total_cmp(&gap(b)))?;
        list.remove(least);
    }
    let to = |c: [f64; 4]| Color(c.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8));
    let mid: Vec<(f32, Color)> = list[1..list.len() - 1].iter().map(|&(t, c)| (t as f32, to(c))).collect();
    // Photoshopの見本と同じく、左から右へ
    Some(Fill::Gradient { a: to(list[0].1), b: to(list[list.len() - 1].1), angle: -90.0, mid: Stops::new(&mid), round: false })
}
fn between(list: &[(f64, f64, [f64; 4])], t: f64) -> [f64; 4] {
    let i = list.iter().position(|s| s.0 >= t).unwrap_or(list.len());
    if i == 0 || i == list.len() {
        return list[i.min(list.len() - 1)].2;
    }
    let ((a, _, from), (b, half, to)) = (list[i - 1], list[i]);
    let k = (t - a) / (b - a).max(1e-9);
    let k = if k < half { k / half * 0.5 } else { 0.5 + (k - half) / (1.0 - half) * 0.5 };
    std::array::from_fn(|n| from[n] + (to[n] - from[n]) * k)
}

// ---- 柄と絵 ----

/// 長い方の辺が`most`を超えないよう縮める。
fn shrink(w: u32, h: u32, px: Vec<u8>, most: u32) -> (u32, u32, Vec<u8>) {
    if w.max(h) <= most {
        return (w, h, px);
    }
    let k = most as f64 / w.max(h) as f64;
    let (nw, nh) = (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
    let Some(img) = image::RgbaImage::from_raw(w, h, px) else { return (1, 1, vec![0; 4]) };
    (nw, nh, image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle).into_raw())
}
fn tile(name: String, w: u32, h: u32, px: Vec<u8>) -> Found {
    let (width, height, pixels) = shrink(w, h, px, TILE);
    Found { name, group: String::new(), stuff: Stuff::Tile { width, height, pixels } }
}

/// GIMPの柄（.pat）
fn gimp_pattern(mut b: Bytes) -> Read<Pack> {
    let mut read = || {
        let (head, _, w, h, n) = (b.u32()?, b.u32()?, b.u32()?, b.u32()?, b.u32()? as usize);
        b.take(4)?;
        let name = b.take((head as usize).checked_sub(24)?)?;
        let name = String::from_utf8_lossy(name.split(|&c| c == 0).next()?).into_owned();
        if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) || !(1..=4).contains(&n) {
            return None;
        }
        let px = b.take(w as usize * h as usize * n)?;
        let rgba = px.chunks_exact(n).flat_map(|p| [p[0], p[if n > 2 { 1 } else { 0 }], p[if n > 2 { 2 } else { 0 }], if n % 2 == 0 { p[n - 1] } else { 255 }]).collect();
        Some(tile(name, w, h, rgba))
    };
    Ok(Pack { list: vec![read().ok_or_else(|| odd("短すぎます"))?], ..Default::default() })
}
/// Photoshopの柄（.pat）。拡張子が同じ、GIMPの柄も読む
fn patterns(b: &[u8]) -> Read<Pack> {
    let mut b = Bytes(b);
    if b.0.get(20..24) == Some(b"GPAT") {
        return gimp_pattern(b);
    }
    if b.take(4) != Some(b"8BPT") || b.u16() != Some(1) {
        return Err(odd("印がありません"));
    }
    let mut p = Pack::default();
    for _ in 0..b.u32().unwrap_or(0) {
        // 1つ分の長さは書かれていないので、読み進めて調べる
        let size = |mut s: Bytes| -> Option<usize> {
            let all = s.0.len();
            let (_, mode) = (s.u32()?, s.u32()?);
            s.take(4)?;
            s.text()?;
            let n = s.u8()? as usize;
            s.take(n)?;
            if mode == 2 {
                s.take(256 * 3 + 4)?;
            }
            s.u32()?;
            let n = s.u32()? as usize;
            s.take(n)?;
            Some(all - s.0.len())
        };
        let Some(one) = size(Bytes(b.0)).and_then(|n| b.take(n)) else {
            p.missed += 1;
            break;
        };
        let mut whole = (one.len() as u32).to_be_bytes().to_vec();
        whole.extend(one);
        whole.extend([0; 4]);
        let read = catch_unwind(AssertUnwindSafe(|| read_pattern(&mut PsdReader::new(&whole, None, None))));
        match read {
            Ok(Ok(i)) if i.bounds.w >= 1.0 && i.bounds.h >= 1.0 && i.data.len() == i.bounds.w as usize * i.bounds.h as usize * 4 => {
                p.list.push(tile(i.name, i.bounds.w as u32, i.bounds.h as u32, i.data))
            }
            _ => p.missed += 1,
        }
    }
    Ok(p)
}

fn picture_as(want: Want, name: &str, w: u32, h: u32, px: &[u8]) -> Result<Found> {
    if want == Want::Tile {
        return Ok(tile(name.into(), w, h, px.to_vec()));
    }
    let light = |p: &[u8]| (p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8;
    let solid = px.chunks_exact(4).all(|p| p[3] > 250);
    // 透明な所がない絵は、四隅の色を地の色と見て、地から離れた明るさほど濃くする
    let corners = [0, w - 1, (h - 1) * w, h * w - 1].map(|i| light(&px[i as usize * 4..]));
    let dark = corners.iter().sum::<u32>() < 4 * 128;
    let ink = |p: &[u8]| match (solid, dark) {
        (false, _) => p[3],
        (_, true) => light(p) as u8,
        _ => 255 - light(p) as u8,
    };
    let (w, h, alpha) = crop(w, h, px.chunks_exact(4).map(ink).collect()).ok_or_else(|| Error(format!("「{name}」には、ブラシの先にできる形がありません")))?;
    let stamp = Stamp { gap: 0.25, ..Default::default() };
    let pen = Pen { size: w.max(h).min(80) as f64, opacity: 1.0, soft: 0.0, grain: 0.0, by_size: true, by_flow: false, stamp: Some(stamp), tip: Some(thin(w, h, &alpha)) };
    Ok(Found { name: name.into(), group: String::new(), stuff: Stuff::Brush(Box::new(pen)) })
}
/// 周りの空いた所を除く。
fn crop(w: u32, h: u32, a: Vec<u8>) -> Option<(u32, u32, Vec<u8>)> {
    let (w, h) = (w as usize, h as usize);
    let on = |i: usize| a[i] > 3;
    let (x0, x1) = ((0..w).find(|x| (0..h).any(|y| on(y * w + x)))?, (0..w).rfind(|x| (0..h).any(|y| on(y * w + x)))? + 1);
    let (y0, y1) = ((0..h).find(|y| (0..w).any(|x| on(y * w + x)))?, (0..h).rfind(|y| (0..w).any(|x| on(y * w + x)))? + 1);
    Some(((x1 - x0) as u32, (y1 - y0) as u32, (y0..y1).flat_map(|y| a[y * w + x0..y * w + x1].iter().copied()).collect()))
}
/// 先端の絵を、扱いやすい大きさにする。
fn thin(w: u32, h: u32, a: &[u8]) -> (u32, u32, Vec<u8>) {
    if w.max(h) <= TIP {
        return (w, h, a.to_vec());
    }
    let k = TIP as f64 / w.max(h) as f64;
    let (nw, nh) = (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
    let Some(img) = image::GrayImage::from_raw(w, h, a.to_vec()) else { return (1, 1, vec![0]) };
    (nw, nh, image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle).into_raw())
}

// ---- ブラシ ----

/// Photoshopのブラシ（.abr）
fn brushes(b: &[u8], stem: &str) -> Read<Pack> {
    let version = Bytes(b).u16().ok_or_else(|| odd("短すぎます"))?;
    if version <= 2 {
        return old_brushes(b, stem);
    }
    if !sane(b) {
        return Err(odd("先端の大きさがおかしいです"));
    }
    let abr = match catch_unwind(AssertUnwindSafe(|| ag_psd::read_abr(b, &ReadAbrOptions::default()))) {
        Ok(Ok(a)) => a,
        r => {
            // 設定が読めない時は、先端の形だけでも拾う
            let only = tips_only(b).and_then(|b| ag_psd::read_abr(b, &ReadAbrOptions::default()).ok());
            only.ok_or_else(|| r.map_or_else(|_| odd("途中で止まりました"), |r| r.map_or_else(odd, |_| String::new())))?
        }
    };
    let tip = |id: &str, flip: [bool; 2]| {
        let s = abr.samples.iter().find(|s| s.id == id)?;
        let (w, h) = (s.bounds.w as u32, s.bounds.h as u32);
        let mut a = s.alpha.to_vec();
        if flip[0] {
            a.chunks_exact_mut(w.max(1) as usize).for_each(|r| r.reverse());
        }
        if flip[1] {
            a = a.chunks_exact(w.max(1) as usize).rev().flatten().copied().collect();
        }
        Some(thin(w, h, &a))
    };
    let mut p = Pack::default();
    if abr.brushes.is_empty() {
        for (i, s) in abr.samples.iter().enumerate() {
            let t = thin(s.bounds.w as u32, s.bounds.h as u32, &s.alpha);
            p.list.push(plain(format!("{stem} {}", i + 1), s.bounds.w.max(s.bounds.h) as f64, 0.25, t));
        }
        return Ok(p);
    }
    for b in &abr.brushes {
        let mut nib = Nib::Round;
        let (size, angle, round, gap, soft, tip) = match &b.shape {
            BrushShape::Computed { size, angle, roundness, hardness, spacing, .. } => (*size, *angle, *roundness, *spacing, 1.0 - hardness, None),
            BrushShape::Sampled { size, angle, roundness, spacing, sampled_data, flip_x, flip_y, .. } => match tip(sampled_data, [*flip_x, *flip_y]) {
                Some(t) => (*size, *angle, *roundness, *spacing, 0.0, Some(t)),
                None => {
                    p.missed += 1;
                    continue;
                }
            },
            // 毛の束や、減っていく鉛筆の先は、Photoshopの中で形を計算している。似た形で代わりにする
            BrushShape::Dynamic { size, angle, shape, spacing, .. } => {
                p.near += 1;
                nib = Nib::Bristle;
                (*size, *angle, if shape.starts_with("flat") { 0.35 } else { 1.0 }, *spacing, 0.0, None)
            }
            BrushShape::Tips { size, angle, shape, spacing, tips_type, tips_hardness, .. } => {
                p.near += 1;
                let flat = shape.starts_with("flat");
                if flat {
                    nib = Nib::Flat;
                }
                let soft = if tips_type.starts_with("airbrush") { 1.0 } else { 1.0 - tips_hardness };
                (*size, *angle, 1.0, *spacing, if flat { 0.0 } else { soft }, None)
            }
        };
        // 割合は、読む部品が0〜1に直してある
        let share = |v: f64| v.clamp(0.0, 1.0);
        let mut s = Stamp { nib, gap: gap.clamp(0.01, 10.0), angle: -angle, flat: share(round).max(0.02), ..Default::default() };
        let mut by_size = false;
        if let Some(d) = &b.shape_dynamics {
            by_size = d.size_dynamics.control == "pen pressure";
            s.vary = share(d.size_dynamics.jitter) * (1.0 - share(d.minimum_diameter));
            s.spin = share(d.angle_dynamics.jitter);
            s.follow = d.angle_dynamics.control == "direction";
        }
        if let Some(d) = &b.scatter {
            s.scatter = d.scatter_dynamics.jitter.clamp(0.0, 10.0) / 2.0;
            s.count = d.count.clamp(1.0, 16.0) as u32;
        }
        let mut by_flow = false;
        if let Some(t) = &b.transfer {
            by_flow = [&t.flow_dynamics, &t.opacity_dynamics].iter().any(|d| d.control == "pen pressure");
            s.fade = share(t.flow_dynamics.jitter.max(t.opacity_dynamics.jitter));
        }
        let mut opacity = 1.0;
        if let Some(t) = &b.tool_options {
            by_size |= t.use_pressure_overrides_size;
            by_flow |= t.use_pressure_overrides_opacity;
            s.flow = share(t.flow / 100.0).max(0.01);
            opacity = share(t.opacity / 100.0).max(0.01);
        }
        // ただの丸は、点を並べずに描く方がなめらかになる
        let simple = tip.is_none() && nib == Nib::Round && s.gap <= 0.3 && s.flat > 0.98 && s.scatter == 0.0 && s.vary == 0.0 && s.flow > 0.98;
        let grain = b.texture.as_ref().map_or(0.0, |t| share(t.depth));
        let pen = Pen { size, opacity, soft: soft.clamp(0.0, 1.0), grain, by_size, by_flow, stamp: (!simple).then_some(s), tip };
        p.list.push(Found { name: b.name.clone(), group: String::new(), stuff: Stuff::Brush(Box::new(pen)) });
    }
    Ok(p)
}
fn plain(name: String, size: f64, gap: f64, tip: (u32, u32, Vec<u8>)) -> Found {
    let stamp = Stamp { nib: Nib::Round, gap: gap.clamp(0.01, 10.0), ..Default::default() };
    let pen = Pen { size, opacity: 1.0, soft: 0.0, grain: 0.0, by_size: true, by_flow: false, stamp: Some(stamp), tip: Some(tip) };
    Found { name, group: String::new(), stuff: Stuff::Brush(Box::new(pen)) }
}
/// 先端の大きさが、ありえる範囲か。壊れたファイルの言うままに、大きな場所を取ってしまわないように調べる。
fn sane(all: &[u8]) -> bool {
    let Some(samples) = tips_only(all) else { return true };
    let mut start = Bytes(all);
    let skip = if start.take(4).is_some_and(|v| v[3] == 1) { 10 } else { 264 };
    // 先に別の部分があっても、先端の部分の始まりを探す
    let mut b = start;
    loop {
        b.take(4);
        let found = b.take(4) == Some(b"samp");
        let Some(n) = b.u32() else { return true };
        if found {
            break;
        }
        b.take(n as usize);
    }
    let mut b = Bytes(&b.0[..b.0.len() - (all.len() - samples.len())]);
    while let Some(one) = b.u32().and_then(|n| b.take((n as usize).next_multiple_of(4).min(b.0.len()))) {
        let mut one = Bytes(one);
        let area = one.u8().and_then(|n| one.take(n as usize)).and_then(|_| one.take(skip)).and_then(|_| Some([one.i32()?, one.i32()?, one.i32()?, one.i32()?]));
        let Some([y0, x0, y1, x1]) = area.map(|a| a.map(i64::from)) else { return false };
        if !(1..=16384).contains(&(x1 - x0)) || !(1..=16384).contains(&(y1 - y0)) {
            return false;
        }
    }
    true
}
/// 先端の形が入っている所までを切り出す。
fn tips_only(all: &[u8]) -> Option<&[u8]> {
    let mut b = Bytes(all.get(4..)?);
    loop {
        if b.take(4)? != b"8BIM" {
            return None;
        }
        let samples = b.take(4)? == b"samp";
        let n = b.u32()? as usize;
        b.take(n)?;
        if samples {
            return Some(&all[..all.len() - b.0.len()]);
        }
    }
}
/// Photoshop 6までの形
fn old_brushes(all: &[u8], stem: &str) -> Read<Pack> {
    fn one(mut b: Bytes, kind: u16, version: u16, name: String) -> Option<Found> {
        b.u32()?;
        let gap = b.i16()? as f64 / 100.0;
        if kind == 1 {
            let (size, round, angle, hard) = (b.i16()? as f64, b.i16()? as f64, b.i16()? as f64, b.i16()? as f64);
            let flat = (round / 100.0).clamp(0.02, 1.0);
            let stamp = (gap > 0.3 || flat < 0.98).then(|| Stamp { gap: gap.max(0.01), angle: -angle, flat, ..Default::default() });
            let pen = Pen { size, opacity: 1.0, soft: (1.0 - hard / 100.0).clamp(0.0, 1.0), grain: 0.0, by_size: true, by_flow: false, stamp, tip: None };
            return Some(Found { name, group: String::new(), stuff: Stuff::Brush(Box::new(pen)) });
        }
        let own = if version == 2 { b.text()? } else { String::new() };
        b.take(1 + 8)?;
        let [y0, x0, y1, x1] = [b.i32()?, b.i32()?, b.i32()?, b.i32()?].map(|v| v as i64);
        let (w, h) = (usize::try_from(x1 - x0).ok()?, usize::try_from(y1 - y0).ok()?);
        if w == 0 || h == 0 || w > 16384 || h > 16384 {
            return None;
        }
        let bytes = b.u16()? as usize / 8;
        let packed = b.u8()? == 1;
        let row = w * bytes;
        let mut px = Vec::with_capacity(w * h);
        let mut keep = |r: &[u8]| px.extend(r.chunks_exact(bytes.max(1)).map(|c| c[0]));
        if bytes == 0 || bytes > 2 {
            return None;
        }
        if packed {
            let sizes: Vec<usize> = (0..h).map(|_| b.u16().map(usize::from)).collect::<Option<_>>()?;
            for n in sizes {
                let r = unpack(b.take(n)?, row);
                keep(&r);
            }
        } else {
            for _ in 0..h {
                keep(b.take(row)?);
            }
        }
        let (cw, ch, a) = crop(w as u32, h as u32, px)?;
        Some(plain(if own.is_empty() { name } else { own }, cw.max(ch) as f64, gap, thin(cw, ch, &a)))
    }
    let mut b = Bytes(all);
    let short = || odd("短すぎます");
    let (version, n) = (b.u16().ok_or_else(short)?, b.u16().ok_or_else(short)?);
    let mut p = Pack::default();
    for i in 0..n {
        let (Some(kind), Some(size)) = (b.u16(), b.u32()) else { break };
        let Some(body) = b.take(size as usize) else { break };
        match one(Bytes(body), kind, version, format!("{stem} {}", i + 1)) {
            Some(f) => p.list.push(f),
            None => p.missed += 1,
        }
    }
    Ok(p)
}
/// PackBitsという、続く同じ値をまとめた書き方を元に戻す。
fn unpack(mut b: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    while let (Some((&n, rest)), true) = (b.split_first(), out.len() < len) {
        b = rest;
        let n = n as i8;
        if n >= 0 {
            let (a, r) = rest.split_at(rest.len().min(n as usize + 1));
            out.extend(a);
            b = r;
        } else if n != -128
            && let Some((&v, r)) = rest.split_first()
        {
            out.extend(std::iter::repeat_n(v, (1 - n as isize) as usize));
            b = r;
        }
    }
    out.resize(len, 0);
    out
}

// ---- 図形 ----

/// Photoshopのカスタムシェイプ（.csh）
fn figures(b: &[u8]) -> Read<Pack> {
    let mut p = Pack::default();
    for s in ag_psd::read_csh(b).map_err(odd)?.shapes {
        let mut parts = vec![];
        for path in s.mask.paths.iter().filter(|p| p.knots.len() > 1) {
            // 点は、[前のつまみ, 点, 後のつまみ]の順
            let at = |i: usize, k: usize| {
                let v = &path.knots[i % path.knots.len()].points;
                Point::new(v[k * 2], v[k * 2 + 1])
            };
            let mut one = BezPath::new();
            one.move_to(at(0, 1));
            let n = path.knots.len();
            for i in 0..if path.open { n - 1 } else { n } {
                one.curve_to(at(i, 2), at(i + 1, 0), at(i + 1, 1));
            }
            one.close_path();
            parts.push((one, !matches!(path.operation, Some(BooleanOperation::Combine | BooleanOperation::Intersect))));
        }
        let shape = Shape::from_path(&holes(parts));
        if shape.nodes().is_empty() || !shape.w.is_finite() || !shape.h.is_finite() {
            p.missed += 1;
        } else {
            p.list.push(Found { name: s.name, group: String::new(), stuff: Stuff::Figure(Box::new(even(shape))) });
        }
    }
    Ok(p)
}
/// 大きい方の辺を100にそろえる。
fn even(mut s: Shape) -> Shape {
    let k = 100.0 / s.w.max(s.h).max(1e-6);
    (s.w, s.h) = (s.w * k, s.h * k);
    s
}
/// 内側の輪郭が穴になるよう、回る向きをそろえる。印のない輪郭は、いつも塗る所として足す。
fn holes(parts: Vec<(BezPath, bool)>) -> BezPath {
    let inside: Vec<bool> = parts
        .iter()
        .enumerate()
        .map(|(i, (p, may))| {
            let Some(PathEl::MoveTo(at)) = p.elements().first() else { return false };
            let outer = parts.iter().enumerate().filter(|(j, (o, _))| *j != i && o.bounding_box().area() > p.bounding_box().area() && o.winding(*at) != 0).count();
            *may && outer % 2 == 1
        })
        .collect();
    let mut out = BezPath::new();
    for ((p, _), hole) in parts.into_iter().zip(inside) {
        let turned = (p.area() < 0.0) != hole;
        out.extend(if turned { p.reverse_subpaths() } else { p });
    }
    out
}

/// SVGの形。色は使わず、輪郭だけを1つの図形にまとめる。
fn drawing(b: &[u8], stem: &str) -> Read<Pack> {
    fn go(g: &usvg::Group, out: &mut Vec<BezPath>) {
        for n in g.children() {
            match n {
                usvg::Node::Group(g) => go(g, out),
                usvg::Node::Path(p) if p.is_visible() => {
                    let t = p.abs_transform();
                    let m = Affine::new([t.sx, t.ky, t.kx, t.sy, t.tx, t.ty].map(f64::from));
                    let at = |p: usvg::tiny_skia_path::Point| Point::new(p.x as f64, p.y as f64);
                    let mut path = BezPath::new();
                    for s in p.data().segments() {
                        use usvg::tiny_skia_path::PathSegment::*;
                        match s {
                            MoveTo(a) => path.move_to(at(a)),
                            LineTo(a) => path.line_to(at(a)),
                            QuadTo(a, b) => path.quad_to(at(a), at(b)),
                            CubicTo(a, b, c) => path.curve_to(at(a), at(b), at(c)),
                            Close => path.close_path(),
                        }
                    }
                    if let Some(f) = p.fill() {
                        let whole = m * path.clone();
                        let even = f.rule() == usvg::FillRule::EvenOdd;
                        out.push(outward(if even { holes(split(&whole).into_iter().map(|p| (p, true)).collect()) } else { whole }));
                    }
                    if let Some(s) = p.stroke() {
                        let cap = match s.linecap() {
                            usvg::LineCap::Butt => Cap::Butt,
                            usvg::LineCap::Round => Cap::Round,
                            usvg::LineCap::Square => Cap::Square,
                        };
                        let join = match s.linejoin() {
                            usvg::LineJoin::Round => Join::Round,
                            usvg::LineJoin::Bevel => Join::Bevel,
                            _ => Join::Miter,
                        };
                        let pen = Stroke::new(s.width().get() as f64).with_caps(cap).with_join(join);
                        out.push(outward(m * stroke(path.iter(), &pen, &StrokeOpts::default(), 0.05)));
                    }
                }
                _ => {}
            }
        }
    }
    let tree = usvg::Tree::from_data(b, &usvg::Options::default(), &usvg::Resolvers::default()).map_err(odd)?;
    let mut parts = vec![];
    go(tree.root(), &mut parts);
    let shape = Shape::from_path(&parts.into_iter().flatten().collect());
    if shape.nodes().is_empty() || shape.w <= 0.0 || shape.h <= 0.0 {
        return Err("塗りつぶした形が、見つかりませんでした".into());
    }
    Ok(Pack { list: vec![Found { name: stem.into(), group: String::new(), stuff: Stuff::Figure(Box::new(even(shape))) }], ..Default::default() })
}
/// 重なった所が打ち消し合わないよう、外側の輪郭の回る向きをそろえる。
fn outward(p: BezPath) -> BezPath {
    if p.area() < 0.0 { p.reverse_subpaths() } else { p }
}
fn split(p: &BezPath) -> Vec<BezPath> {
    let mut out: Vec<BezPath> = vec![];
    for e in p.elements() {
        if matches!(e, PathEl::MoveTo(_)) || out.is_empty() {
            out.push(BezPath::new());
        }
        out.last_mut().into_iter().for_each(|o| o.push(*e));
    }
    out
}
