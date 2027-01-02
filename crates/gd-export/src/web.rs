//! 動く立ち絵を、Webのゲームで使う物に書き出す。

use std::{collections::HashMap, path::Path, sync::Arc};

use gd_core::{Anchors, BlendMode, Content, Document, Id, Layer, OnWeb, Pose, Role, Script, Skin, Worn, kurbo::Rect};
use gd_io::{Error, Result, write_whole};
use gd_render::{Puppet, Sprite};
use gd_text::Fonts;
use serde::{Deserialize, Serialize};

use crate::{Pixels, Progress, atlas};

/// ゲームに入れる計算。作り直し方は`installer/figure.py`を見る。
pub const FIGURE_WASM: &[u8] = include_bytes!("web/figure.wasm");
pub(crate) const SCRIPT: &str = include_str!("web/figure.js");
const TYPES: &str = include_str!("web/figure.d.ts");
const VUE: &str = include_str!("web/LiveFigure.vue");
const PAGE: &str = include_str!("web/index.html");
const README: &str = include_str!("web/README.md");
pub(crate) const LICENSES: &str = include_str!("web/LICENSES.txt");

/// PC用と、スマートフォン用の、1枚の限度
pub(crate) const LARGE: u32 = 4096;
const SMALL: u32 = 2048;
/// 縮めて出しても、隣の絵がにじまない幅
pub(crate) const GAP: u32 = 6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebOptions {
    /// 元の大きさに対する割合（%）
    pub percent: u32,
    /// 動かさない絵も入れる
    pub back: bool,
}
impl Default for WebOptions {
    fn default() -> Self {
        WebOptions { percent: 50, back: false }
    }
}

/// `figure.json`の中身。
#[derive(Serialize)]
struct FigureFile<'a> {
    version: u32,
    name: &'a str,
    /// 長さは、どれも大きい方の絵の画素で数える
    size: [u32; 2],
    /// 動いた時に絵が入る範囲。左、上、幅、高さ
    view: [i32; 4],
    anchors: &'a Anchors,
    parts: Vec<PartFile<'a>>,
    draw: &'a [Node],
    sheets: Vec<SheetFile>,
    script: &'a Script,
}
#[derive(Serialize)]
struct PartFile<'a> {
    name: String,
    #[serde(flatten)]
    skin: &'a Skin,
    /// 絵のある升。始まりと数の組が並ぶ
    cells: Vec<usize>,
}
#[derive(Serialize)]
pub(crate) struct SheetFile {
    pub image: String,
    /// 色と濃さを分けた時の、濃さの絵
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alpha: Option<String>,
    pub size: [u32; 2],
    pub scale: f64,
    pub spots: Vec<[f64; 4]>,
}
/// 重ね方。下から順に並ぶ。
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(crate) struct Node {
    #[serde(skip_serializing_if = "Option::is_none")]
    part: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    group: Option<Vec<Node>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<BlendMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fill: Option<f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    ps: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    clip: bool,
}

pub(crate) fn nodes(list: &[Layer], at: &HashMap<Id, usize>) -> Vec<Node> {
    let mut out: Vec<Node> = vec![];
    // 下地の絵がなくなったら、クリッピングも出さない
    let mut base = false;
    for (i, l) in list.iter().enumerate() {
        if l.clip && !base && list[..i].iter().any(|b| !b.clip) {
            continue;
        }
        let mut n = Node { ps: l.ps_alpha, clip: l.clip && base, ..Default::default() };
        let below = list.get(i + 1).is_some_and(|c| c.clip);
        let mode = if l.blend == BlendMode::PassThrough { BlendMode::Normal } else { l.blend };
        n.mode = Some(mode).filter(|m| *m != BlendMode::Normal);
        n.opacity = Some(l.opacity).filter(|v| *v < 1.0);
        n.fill = Some(l.fill).filter(|v| *v < 1.0);
        let made = match (&l.content, at.get(&l.id)) {
            (_, Some(&p)) => {
                n.part = Some(p);
                out.push(n);
                true
            }
            (Content::Folder(f), None) => {
                let kids = nodes(&f.children, at);
                let any = !kids.is_empty();
                if any && l.blend == BlendMode::PassThrough && l.opacity >= 1.0 && !l.clip && !below {
                    out.extend(kids);
                } else if any {
                    n.group = Some(kids);
                    out.push(n);
                }
                any
            }
            _ => false,
        };
        if !l.clip {
            base = made;
        }
    }
    out
}

/// 何か描いてある升。
fn cells(s: &Sprite) -> Vec<usize> {
    let p = s.part;
    let (nx, ny) = p.grid();
    let mut out: Vec<usize> = vec![];
    for (n, (i, j)) in (0..ny).flat_map(|j| (0..nx).map(move |i| (i, j))).enumerate() {
        let (a, b) = (p.src(i, j), p.src(i + 1, j + 1));
        let any = (a.1 as usize..=b.1 as usize).any(|y| s.px[y * p.w + a.0 as usize..=y * p.w + b.0 as usize].iter().any(|c| c[3] > 0.0));
        if any {
            match out.as_mut_slice() {
                [.., from, many] if *from + *many == n => *many += 1,
                _ => out.extend([n, 1]),
            }
        }
    }
    out
}

pub(crate) fn bytes(px: &[[f32; 4]]) -> Vec<u8> {
    px.iter()
        .flat_map(|c| {
            let k = if c[3] > 0.0 { 255.0 / c[3] } else { 0.0 };
            [(c[0] * k + 0.5) as u8, (c[1] * k + 0.5) as u8, (c[2] * k + 0.5) as u8, (c[3] * 255.0 + 0.5) as u8]
        })
        .collect()
}

/// 動いた時に絵が入る範囲。画面からはみ出す分は、ソフトの見本と同じに切る。
fn view(p: &Puppet, script: &Script) -> [i32; 4] {
    let (w, h) = p.size();
    let mut b: Option<Rect> = None;
    let n = Pose::default();
    let mut tries: Vec<gd_core::Frame> = script.takes.iter().flat_map(|t| t.frames(8.0, &script.tune)).collect();
    // 視線で向ける、端の姿勢
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        for lag in [[-0.9; 4], [0.9; 4]] {
            tries.push(gd_core::Frame { pose: Pose { turn: x, nod: y, tilt: x * 0.6, lean: x * 0.3, jump: y, ..n }, lag, breath: 1.0, ..Default::default() });
        }
    }
    let worn: Worn = vec![];
    for s in p.sprites() {
        let has = gd_core::Has::of(std::iter::once(s.part), &worn);
        for f in &tries {
            for q in s.part.points(&p.anchors, f, has) {
                let r = Rect::from_points(q, q);
                b = Some(b.map_or(r, |b| b.union(r)));
            }
        }
    }
    let b = b.unwrap_or(Rect::new(0.0, 0.0, w as f64, h as f64)).inflate(4.0, 4.0);
    let (x0, y0) = (b.x0.floor().clamp(0.0, w as f64 - 1.0), b.y0.floor().clamp(0.0, h as f64 - 1.0));
    let (x1, y1) = (b.x1.ceil().clamp(x0 + 1.0, w as f64), b.y1.ceil().clamp(y0 + 1.0, h as f64));
    [x0 as i32, y0 as i32, (x1 - x0) as i32, (y1 - y0) as i32]
}

/// `k`倍に縮めて1枚に詰める。`side`に入らなければ`None`。
fn sheet(parts: &[Sprite], k: f64, side: u32) -> Option<(Pixels, Vec<[f64; 4]>)> {
    let list: Vec<(Pixels, [f64; 4])> = parts
        .iter()
        .map(|s| {
            let (w, h) = (s.part.w, s.part.h);
            if k >= 1.0 {
                return (Pixels { width: w as u32, height: h as u32, pixels: bytes(s.px) }, [0.0, 0.0, w as f64, h as f64]);
            }
            let (px, nw, nh) = gd_render::shrink_sprite(s.px, w, h, k);
            // 縮めた絵は、左と上に1画素の余白が付く
            (Pixels { width: nw as u32, height: nh as u32, pixels: bytes(&px) }, [1.0, 1.0, w as f64 * k, h as f64 * k])
        })
        .collect();
    let area: f64 = list.iter().map(|p| (p.0.width + GAP) as f64 * (p.0.height + GAP) as f64).sum();
    if area > side as f64 * side as f64 || list.iter().any(|p| p.0.width.max(p.0.height) > side) {
        return None;
    }
    let (mut pages, spots) = atlas::pack_in(&list.iter().map(|p| &p.0).collect::<Vec<_>>(), GAP, side);
    if pages.len() != 1 || pages[0].width.max(pages[0].height) > side {
        return None;
    }
    let spots = spots.iter().zip(&list).map(|((_, r), (_, o))| [r[0] as f64 + o[0], r[1] as f64 + o[1], o[2], o[3]]).collect();
    Some((pages.remove(0), spots))
}

/// 書き出すファイルの名前。
pub fn web_files() -> [&'static str; 10] {
    ["figure.json", "parts.png", "parts-small.png", "figure.js", "figure.d.ts", "LiveFigure.vue", "figure.wasm", "index.html", "README.md", "LICENSES.txt"]
}

/// 書き出した結果。
#[derive(Clone, Debug, PartialEq)]
pub struct WebMade {
    pub files: usize,
    pub bytes: u64,
    /// 実際の大きさ（%）。1枚に入らない時は、頼まれた大きさより小さくなる
    pub percent: u32,
}

/// 画面`screen`の立ち絵を、フォルダ`dir`に書き出す。
#[allow(clippy::too_many_arguments)]
pub fn write_web(doc: &Document, screen: Id, name: &str, dir: &Path, opt: &WebOptions, fonts: &Arc<Fonts>, p: &Progress) -> Result<WebMade> {
    std::fs::create_dir_all(dir).map_err(|e| Error(format!("フォルダ「{}」を使えませんでした。{e}", dir.display())))?;
    guard(dir, &web_files(), false)?;
    p.all.store(5, std::sync::atomic::Ordering::Relaxed);
    let mut percent = opt.percent.clamp(5, 100) as f64;
    let (puppet, big) = loop {
        let mut q = Puppet::for_web(doc, screen, percent / 100.0, fonts.clone()).ok_or(Error("書き出す画面がありません".into()))?;
        if !q.alive() {
            return Err(Error("動かせるパーツがありません。「パーツ」で役割を決めてください".into()));
        }
        if !opt.back {
            q.hide_still();
        }
        let made = sheet(&q.sprites().collect::<Vec<_>>(), 1.0, LARGE);
        match made {
            Some(m) => break (q, m),
            None if percent > 5.0 => percent = (percent * 0.88).max(5.0),
            None => return Err(Error("パーツが多すぎて、1枚の絵に入りません。使わないレイヤーを減らしてください".into())),
        }
    };
    p.tick()?;
    let script = doc.script(screen);
    let parts: Vec<Sprite> = puppet.sprites().collect();
    let at: HashMap<Id, usize> = parts.iter().enumerate().map(|(i, s)| (s.layer, i)).collect();
    let mut sheets = vec![(big, 1.0)];
    if sheets[0].0.0.width.max(sheets[0].0.0.height) > SMALL || sheets[0].0.0.width as u64 * sheets[0].0.0.height as u64 > 1024 * 2048 {
        let small = [0.6, 0.5, 0.42, 0.35, 0.28, 0.2, 0.14, 0.1].iter().find_map(|&k| Some((sheet(&parts, k, SMALL)?, k)));
        sheets.extend(small);
    }
    p.tick()?;
    let images: Vec<String> = ["parts.png", "parts-small.png"][..sheets.len()].iter().map(|s| s.to_string()).collect();
    let draw = nodes(puppet.layers(), &at);
    let file = FigureFile {
        version: 1,
        name,
        size: puppet.size().into(),
        view: view(&puppet, &script),
        anchors: &puppet.anchors,
        parts: parts.iter().map(|s| PartFile { name: doc.layer(s.layer).map_or(String::new(), |l| doc.layer_name(l)), skin: s.part, cells: cells(s) }).collect(),
        draw: &draw,
        sheets: sheets
            .iter()
            .zip(&images)
            .map(|(((px, spots), k), n)| SheetFile { image: n.clone(), alpha: None, size: [px.width, px.height], scale: *k, spots: spots.clone() })
            .collect(),
        script: &script,
    };
    let json = serde_json::to_vec(&file).map_err(|e| Error(e.to_string()))?;
    let mut out: Vec<(String, Vec<u8>)> = vec![("figure.json".into(), json)];
    for (((px, _), _), n) in sheets.iter().zip(&images) {
        out.push((n.clone(), gd_io::png(px.width, px.height, &px.pixels, false)?));
        p.tick()?;
    }
    let folder = dir.file_name().map_or("mina".into(), |n| n.to_string_lossy().into_owned());
    out.extend(texts(name, &folder, &script, &images));
    out.push(("figure.wasm".into(), FIGURE_WASM.into()));
    for (n, b) in &out {
        write_whole(&dir.join(n), b)?;
    }
    if images.len() < 2 {
        // 前に書き出した、もう使わない絵を残さない
        let old = dir.join("parts-small.png");
        if old.is_file() {
            std::fs::remove_file(old).ok();
        }
    }
    p.tick()?;
    Ok(WebMade { files: out.len(), bytes: out.iter().map(|f| f.1.len() as u64).sum(), percent: percent.round() as u32 })
}

/// 前に書き出した同じ種類の物の場所でなければ、ゲームのindex.htmlなどを消してしまわないように止める。
pub(crate) fn guard(dir: &Path, files: &[&str], scene: bool) -> Result<()> {
    #[derive(Deserialize)]
    struct Old {
        cg: Option<serde::de::IgnoredAny>,
    }
    match std::fs::read(dir.join("figure.json")) {
        Ok(old) => match serde_json::from_slice::<Old>(&old) {
            Ok(o) if o.cg.is_some() != scene => {
                let what = if scene { "動く立ち絵" } else { "動くイベントCG" };
                Err(Error(format!("「{}」には、{what}が入っています。消してしまわないように、やめました。フォルダの名前を変えてください", dir.display())))
            }
            _ => Ok(()),
        },
        Err(_) => match files.iter().find(|n| dir.join(n).exists()) {
            Some(n) => Err(Error(format!("「{}」には、別の「{n}」があります。消してしまわないように、やめました。フォルダの名前を変えてください", dir.display()))),
            None => Ok(()),
        },
    }
}

/// 名前の入る、説明や型のファイル。
fn texts(name: &str, folder: &str, script: &Script, images: &[String]) -> Vec<(String, Vec<u8>)> {
    let word = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let any = |v: Vec<String>| if v.is_empty() { "never".to_owned() } else { v.join(" | ") };
    let scenes = any(script.cues.iter().map(|c| word(&c.name)).collect());
    let faces = any(script.feels.iter().map(|f| word(&f.name)).collect());
    let moves = any(script.takes.iter().map(|t| word(&t.name)).collect());
    let wears: String = script.switches.iter().filter(|s| !s.face).map(|s| format!("\n  {}: {};", word(&s.name), any(s.options.iter().map(|o| word(&o.1)).collect()))).collect();
    let wears = if wears.is_empty() { "{}".into() } else { format!("{{{wears}\n}}") };
    let safe = name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let first = script.cues.iter().find(|c| c.name == "考える").or(script.cues.first()).map_or("", |c| c.name.as_str());
    let line = name.replace("*/", "* /").replace(['\n', '\r'], " ");
    let note = README
        .replace("@IMAGES@", &images.iter().map(|i| format!("`{i}`")).collect::<Vec<_>>().join("、"))
        .replace("@IMAGES_PLAIN@", &images.join("`、`"))
        .replace("@FOLDER@", folder)
        .replace("@SCENE@", first)
        .replace("@NAME@", &line);
    let types = TYPES.replace("@SCENES@", &scenes).replace("@FACES@", &faces).replace("@MOVES@", &moves).replace("@WEARS@", &wears).replace("@NAME@", &line);
    [
        ("figure.js", SCRIPT.into()),
        ("figure.d.ts", types),
        ("LiveFigure.vue", VUE.into()),
        ("index.html", PAGE.replace("@NAME@", &safe)),
        ("README.md", note),
        ("LICENSES.txt", LICENSES.into()),
    ]
    .map(|(n, t): (&str, String)| (n.to_owned(), t.replace("\r\n", "\n").into_bytes()))
    .into()
}

/// 書き出す前に出す目安。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebGuess {
    /// 実際に入りそうな大きさ（%）
    pub percent: u32,
    /// 絵のファイルの、おおよそのバイト数
    pub bytes: u64,
    /// 動かしている時に使うメモリー。PCとスマートフォン
    pub memory: [u64; 2],
    /// 気を付ける所
    pub notes: Vec<String>,
}

/// 見本のために用意した立ち絵から、大きさと重さの目安を出す。
pub fn web_guess(doc: &Document, screen: Id, puppet: &Puppet, opt: &WebOptions) -> WebGuess {
    let parts: Vec<Sprite> = puppet.sprites().filter(|s| opt.back || s.part.role != Role::Still).collect();
    let k = opt.percent.clamp(5, 100) as f64 / 100.0 / puppet.scale;
    // すき間なく詰めることはできないので、少し多めに数える
    let area = |k: f64| parts.iter().map(|s| (s.part.w as f64 * k + GAP as f64) * (s.part.h as f64 * k + GAP as f64)).sum::<f64>() * 1.25;
    let most = LARGE as f64 * LARGE as f64;
    let fit = (most / area(k).max(1.0)).sqrt().min(1.0);
    let page = |v: f64| {
        let n = v.max(64.0).log2().ceil();
        2f64.powf(n)
    };
    let big = page(area(k * fit)).min(most);
    let small = big.min(SMALL as f64 * SMALL as f64);
    let ink: f64 = parts.iter().map(|s| s.px.iter().step_by(7).filter(|c| c[3] > 0.0).count() as f64 * 7.0).sum::<f64>() * (k * fit) * (k * fit);
    let mut out = WebGuess {
        percent: (opt.percent as f64 * fit).round() as u32,
        bytes: (ink * 1.3 * if big > small { 1.35 } else { 1.0 }) as u64 + 350_000,
        memory: [big, small].map(|v| (v * 4.0 * 1.33) as u64 + 12_000_000),
        notes: vec![],
    };
    if fit < 0.97 {
        out.notes.push(format!("頼んだ大きさでは1枚に入らないので、約{}%に縮めて書き出します", out.percent));
    }
    if parts.len() > 60 {
        out.notes.push(format!("パーツが{}枚あります。スマートフォンでは60枚くらいまでが安心です。一緒に動く物は、sai2で結合しておくと軽くなります", parts.len()));
    }
    out.notes.extend(web_notes(doc, screen));
    out
}

/// Webのゲームに書き出すと、見え方や重さが変わる所。
pub fn web_notes(doc: &Document, screen: Id) -> Vec<String> {
    let mut out = vec![];
    // 下の絵を読みながら混ぜる物は、描くのに時間がかかる
    let (mut slow, mut near, mut gone, mut pass) = (0, vec![], vec![], false);
    if let Some(s) = doc.screen(screen) {
        s.layers.iter().filter(|l| l.visible).for_each(|l| {
            l.visit(&mut |l| {
                if !l.visible {
                    return;
                }
                if let Some(f) = l.finish() {
                    match f.kind.on_web() {
                        OnWeb::Same => {}
                        OnWeb::Near => near.push(f.kind.name()),
                        OnWeb::Gone => gone.push(f.kind.name()),
                    }
                } else if !matches!(l.blend, BlendMode::Normal | BlendMode::PassThrough | BlendMode::Screen) && !(l.clip && l.blend == BlendMode::Multiply) {
                    slow += 1;
                }
                pass |= l.is_folder() && l.blend == BlendMode::PassThrough && l.opacity < 1.0;
            })
        });
    }
    if slow > 8 {
        out.push(format!("特別な合成モードのレイヤーが{slow}枚あります。スマートフォンでは重くなります。sai2で下の絵と結合しておくと軽くなります"));
    }
    let list = |v: &mut Vec<&str>| {
        v.sort_unstable();
        v.dedup();
        v.join("、")
    };
    if !near.is_empty() {
        out.push(format!("「{}」は、パーツごとに焼き込むので、見本と少し変わることがあります", list(&mut near)));
    }
    if !gone.is_empty() {
        out.push(format!("「{}」は、Webのゲームには入りません。ゲームの背景の側に付けてください", list(&mut gone)));
    }
    if pass {
        out.push("「通過」で薄くしたフォルダは、見本と少し変わることがあります".into());
    }
    out
}
