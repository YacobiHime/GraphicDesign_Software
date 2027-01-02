//! 動くイベントCGを、Webのゲームで使う物と、動画に書き出す。

use std::{collections::HashMap, path::Path, sync::Arc, sync::atomic::Ordering::Relaxed};

use gd_core::{Cg, Document, Flat, FoldKind, Id, SHAPES, Shot};
use gd_io::{Error, Result, write_whole};
use gd_render::{Diorama, Scrap, flake_sprite};
use gd_text::Fonts;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    MotionFormat, Pixels, Progress, WebGuess, WebMade, WebOptions, atlas,
    motion::{Clip, clip_files, write_clips},
    web::{FIGURE_WASM, GAP, LARGE, LICENSES, Node, SCRIPT, SheetFile, bytes, guard, nodes, web_notes},
};

const TYPES: &str = include_str!("web/scene.d.ts");
const VUE: &str = include_str!("web/LiveScene.vue");
const PAGE: &str = include_str!("web/scene.html");
const README: &str = include_str!("web/SCENE.md");

/// スマートフォン用の、1枚の画素の数の限度
const SMALL: f64 = 4096.0 * 2048.0;
/// JPEGの細かさ。線のまわりのもやが見えない所まで上げる
const FINE: u8 = 92;

/// `figure.json`の中身。
#[derive(Serialize)]
struct SceneFile<'a> {
    version: u32,
    name: &'a str,
    size: [f64; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    back: Option<[f64; 3]>,
    cg: &'a Cg,
    /// 舞う物の名前
    effects: Vec<String>,
    parts: Vec<PartFile>,
    draw: &'a [Node],
    sheets: Vec<SheetFile>,
}
#[derive(Serialize)]
struct PartFile {
    name: String,
    #[serde(flatten)]
    flat: Flat,
    #[serde(skip_serializing_if = "Option::is_none")]
    grid: Option<(usize, usize)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cells: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fall: Option<usize>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    front: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    many: Option<usize>,
}

/// 舞う物の、ゲームから呼ぶ名前。同じ種類が2つあれば、番号を付ける。
pub(crate) fn effects(cg: &Cg) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for f in &cg.falls {
        let n = cg.falls[..out.len()].iter().filter(|o| o.kind == f.kind).count();
        out.push(if n == 0 { f.kind.name().into() } else { format!("{}{}", f.kind.name(), n + 1) });
    }
    out
}

/// 何か描いてある升。始まりと数の組が並ぶ。
fn cells(f: &Flat, px: &[[f32; 4]]) -> Vec<usize> {
    let mut out: Vec<usize> = vec![];
    let list = f.ys.windows(2).flat_map(|y| f.xs.windows(2).map(move |x| (x, y)));
    for (n, (x, y)) in list.enumerate() {
        if (y[0]..=y[1]).any(|y| px[y as usize * f.w + x[0] as usize..=y as usize * f.w + x[1] as usize].iter().any(|c| c[3] > 0.0)) {
            match out.as_mut_slice() {
                [.., from, many] if *from + *many == n => *many += 1,
                _ => out.extend([n, 1]),
            }
        }
    }
    out
}

type Art = (Vec<[f32; 4]>, usize, usize);
/// 縮めない絵は、写さずに使う。
fn arts<'a>(d: &'a Diorama) -> Vec<(std::borrow::Cow<'a, [[f32; 4]]>, usize, usize, bool)> {
    d.scraps()
        .map(|(_, s)| match s {
            Scrap::Flat { flat, px } => (px.into(), flat.w, flat.h, true),
            Scrap::Fall { fall, .. } => {
                let (px, n) = flake_sprite(d.cg.falls[fall].kind, d.cg.falls[fall].color);
                (px.into(), n, n, false)
            }
        })
        .collect()
}

/// `k`倍に縮めて1枚に詰める。画素の数が`most`を超えるなら`None`。
fn sheet(d: &Diorama, k: f64, most: f64) -> Option<(Pixels, Vec<[f64; 4]>)> {
    let arts = arts(d);
    let size = |w: usize, flat: bool| (if flat { w as f64 * k } else { w as f64 }) + GAP as f64;
    let area: f64 = arts.iter().map(|a| size(a.1, a.3) * size(a.2, a.3)).sum();
    if area > most || arts.iter().any(|a| size(a.1.max(a.2), a.3) - GAP as f64 > LARGE as f64) {
        return None;
    }
    let list: Vec<(Pixels, [f64; 4])> = arts
        .par_iter()
        .map(|(px, w, h, flat)| {
            if k >= 1.0 || !flat {
                return (Pixels { width: *w as u32, height: *h as u32, pixels: bytes(px) }, [0.0, 0.0, *w as f64, *h as f64]);
            }
            let (px, nw, nh): Art = gd_render::shrink_sprite(px, *w, *h, k);
            (Pixels { width: nw as u32, height: nh as u32, pixels: bytes(&px) }, [1.0, 1.0, *w as f64 * k, *h as f64 * k])
        })
        .collect();
    let (mut pages, spots) = atlas::pack_in(&list.iter().map(|p| &p.0).collect::<Vec<_>>(), GAP, LARGE);
    if pages.len() != 1 || pages[0].width as f64 * pages[0].height as f64 > most {
        return None;
    }
    let spots = spots.iter().zip(&list).map(|((_, r), (_, o))| [r[0] as f64 + o[0], r[1] as f64 + o[1], o[2], o[3]]).collect();
    Some((pages.remove(0), spots))
}

/// 透明な所に近くの色を敷いた、JPEG用の色と、濃さ。
fn apart(p: &Pixels) -> (Vec<u8>, Vec<u8>) {
    let (w, h) = (p.width as usize, p.height as usize);
    let mut rgb = vec![128u8; w * h * 3];
    // JPEGは8画素ずつの升で絵を表すので、升ごとに平均の色を敷くと、縁ににじまない
    rgb.par_chunks_mut(w * 3 * 8).enumerate().for_each(|(by, rows)| {
        let y0 = by * 8;
        for x0 in (0..w).step_by(8) {
            let all = || (y0..(y0 + 8).min(h)).flat_map(|y| (x0..(x0 + 8).min(w)).map(move |x| (x, y)));
            let mut sum = [0u32; 4];
            for (x, y) in all() {
                let c = &p.pixels[(y * w + x) * 4..][..4];
                (0..3).for_each(|i| sum[i] += c[i] as u32 * c[3] as u32);
                sum[3] += c[3] as u32;
            }
            if sum[3] == 0 {
                continue;
            }
            let mean = [0, 1, 2].map(|i| (sum[i] / sum[3]) as u8);
            for (x, y) in all() {
                let c = &p.pixels[(y * w + x) * 4..][..4];
                rows[((y - y0) * w + x) * 3..][..3].copy_from_slice(if c[3] > 0 { &c[..3] } else { &mean });
            }
        }
    });
    (rgb, p.pixels.chunks_exact(4).map(|c| c[3]).collect())
}

/// 書き出すファイルの名前。
pub fn scene_web_files() -> [&'static str; 14] {
    let [a, b, c, d, e, f] = IMAGES;
    ["figure.json", a, b, c, d, e, f, "figure.js", "scene.d.ts", "LiveScene.vue", "figure.wasm", "index.html", "README.md", "LICENSES.txt"]
}
const IMAGES: [&str; 6] = ["layers.png", "layers.jpg", "layers-alpha.png", "layers-small.png", "layers-small.jpg", "layers-small-alpha.png"];

/// 画面`screen`のイベントCGを、フォルダ`dir`に書き出す。
pub fn write_scene(doc: &Document, screen: Id, name: &str, dir: &Path, opt: &WebOptions, fonts: &Arc<Fonts>, p: &Progress) -> Result<WebMade> {
    std::fs::create_dir_all(dir).map_err(|e| Error(format!("フォルダ「{}」を使えませんでした。{e}", dir.display())))?;
    guard(dir, &scene_web_files(), true)?;
    p.all.store(6, Relaxed);
    let most = (LARGE as f64).powi(2);
    let mut percent = opt.percent.clamp(5, 100) as f64;
    let (scene, big) = loop {
        let s = Diorama::for_web(doc, screen, percent / 100.0, fonts.clone()).ok_or(Error("書き出す画面がありません".into()))?;
        if s.is_empty() {
            return Err(Error("何も描かれていません".into()));
        }
        match sheet(&s, 1.0, most) {
            Some(m) => break (s, m),
            None if percent > 5.0 => percent = (percent * 0.88).max(5.0),
            None => return Err(Error("レイヤーが多すぎて、1枚の絵に入りません。一緒に動く物を、sai2で結合してください".into())),
        }
        p.tick()?;
        p.all.fetch_add(1, Relaxed);
    };
    p.tick()?;
    let mut sheets = vec![(big, 1.0)];
    if sheets[0].0.0.width as f64 * sheets[0].0.0.height as f64 > SMALL {
        sheets.extend([0.8, 0.72, 0.65, 0.58, 0.5, 0.42, 0.35, 0.28, 0.2, 0.1].iter().find_map(|&k| Some((sheet(&scene, k, SMALL)?, k))));
    }
    p.tick()?;
    let mut out: Vec<(String, Vec<u8>)> = vec![];
    let mut books = vec![];
    for (((px, spots), k), names) in sheets.into_iter().zip(IMAGES.chunks(3)) {
        // 塗り重ねた絵はJPEGが、平らに塗った絵はPNGが小さい
        let (png, (jpg, alpha)) = rayon::join(
            || gd_io::png(px.width, px.height, &px.pixels, false),
            || {
                let (rgb, a) = apart(&px);
                rayon::join(|| gd_io::jpeg(px.width, px.height, &rgb, FINE), || gd_io::png_gray(px.width, px.height, &a))
            },
        );
        let (png, jpg, alpha) = (png?, jpg?, alpha?);
        let split = jpg.len() + alpha.len() < png.len() * 4 / 5;
        books.push(SheetFile { image: names[split as usize].into(), alpha: split.then(|| names[2].into()), size: [px.width, px.height], scale: k, spots });
        if split {
            out.extend([(names[1].into(), jpg), (names[2].into(), alpha)]);
        } else {
            out.push((names[0].into(), png));
        }
        p.tick()?;
    }
    let at: HashMap<Id, usize> = scene.scraps().enumerate().map(|(i, s)| (s.0, i)).collect();
    let names = effects(&scene.cg);
    let parts = scene
        .scraps()
        .zip(arts(&scene))
        .map(|((id, s), (_, w, h, _))| match s {
            Scrap::Flat { flat, px } => PartFile {
                name: doc.layer(id).map_or(String::new(), |l| doc.layer_name(l)),
                flat: flat.clone(),
                grid: Some(flat.grid()),
                cells: cells(flat, px),
                fall: None,
                front: false,
                many: None,
            },
            Scrap::Fall { fall, front, .. } => {
                let many = Some(scene.cg.falls[fall].many(front));
                PartFile { name: names[fall].clone(), flat: Flat { layer: id, w, h, ..Default::default() }, grid: None, cells: vec![], fall: Some(fall), front, many }
            }
        })
        .collect();
    let draw = nodes(scene.layers(), &at);
    let file = SceneFile {
        version: 1,
        name,
        size: scene.art,
        back: scene.background().map(|c| [c.0[0], c.0[1], c.0[2]].map(|v| (v as f64 / 255.0 * 1e4).round() / 1e4)),
        cg: &scene.cg,
        effects: names.clone(),
        parts,
        draw: &draw,
        sheets: books,
    };
    out.insert(0, ("figure.json".into(), serde_json::to_vec(&file).map_err(|e| Error(e.to_string()))?));
    let folder = dir.file_name().map_or("scene".into(), |n| n.to_string_lossy().into_owned());
    let images: Vec<String> = out[1..].iter().map(|f| f.0.clone()).collect();
    out.extend(texts(name, &folder, &scene.cg, &names, &images));
    out.push(("figure.wasm".into(), FIGURE_WASM.into()));
    for (n, b) in &out {
        write_whole(&dir.join(n), b)?;
    }
    // 前に書き出した、もう使わない絵を残さない
    for n in IMAGES.iter().filter(|n| !images.iter().any(|i| i == *n)) {
        let old = dir.join(n);
        if old.is_file() {
            std::fs::remove_file(old).ok();
        }
    }
    p.tick()?;
    Ok(WebMade { files: out.len(), bytes: out.iter().map(|f| f.1.len() as u64).sum(), percent: percent.round() as u32 })
}

fn texts(name: &str, folder: &str, cg: &Cg, effects: &[String], images: &[String]) -> Vec<(String, Vec<u8>)> {
    let word = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let any = |v: Vec<String>| if v.is_empty() { "never".to_owned() } else { v.join(" | ") };
    let mut who: Vec<String> = cg.folds.iter().filter(|f| f.kind == FoldKind::Mouth).map(|f| f.who.to_string()).collect();
    who.sort();
    who.dedup();
    let safe = name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let line = name.replace("*/", "* /").replace(['\n', '\r'], " ");
    let shot = cg.shots.first().map_or("", |s| s.name.as_str());
    let types = TYPES
        .replace("@SHOTS@", &any(cg.shots.iter().map(|s| word(&s.name)).collect()))
        .replace("@EFFECTS@", &any(effects.iter().map(|e| word(e)).collect()))
        .replace("@PEOPLE@", &any(who))
        .replace("@NAME@", &line);
    let note = README
        .replace("@IMAGES@", &images.iter().map(|i| format!("`{i}`")).collect::<Vec<_>>().join("、"))
        .replace("@FOLDER@", folder)
        .replace("@SHOT@", shot)
        .replace("@EFFECT@", effects.first().map_or("花びら", |e| e))
        .replace("@NAME@", &line);
    [
        ("figure.js", SCRIPT.into()),
        ("scene.d.ts", types),
        ("LiveScene.vue", VUE.into()),
        ("index.html", PAGE.replace("@NAME@", &safe)),
        ("README.md", note),
        ("LICENSES.txt", LICENSES.into()),
    ]
    .map(|(n, t): (&str, String)| (n.to_owned(), t.replace("\r\n", "\n").into_bytes()))
    .into()
}

/// 見本のために用意した絵から、大きさと重さの目安を出す。
pub fn scene_guess(doc: &Document, screen: Id, d: &Diorama, opt: &WebOptions) -> WebGuess {
    let k = opt.percent.clamp(5, 100) as f64 / 100.0 / d.scale;
    let flats: Vec<(&Flat, &[[f32; 4]])> = d.scraps().filter_map(|(_, s)| if let Scrap::Flat { flat, px } = s { Some((flat, px)) } else { None }).collect();
    let area = |k: f64| flats.iter().map(|f| (f.0.w as f64 * k + GAP as f64) * (f.0.h as f64 * k + GAP as f64)).sum::<f64>() * 1.15;
    let most = (LARGE as f64).powi(2);
    let fit = (most / area(k).max(1.0)).sqrt().min(1.0);
    let big = 2f64.powf(area(k * fit).max(4096.0).log2().ceil()).min(most);
    let small = big.min(SMALL);
    let ink: f64 = flats.iter().map(|f| f.1.iter().step_by(7).filter(|c| c[3] > 0.0).count() as f64 * 7.0).sum::<f64>() * (k * fit).powi(2);
    let mut out = WebGuess {
        percent: (opt.percent as f64 * fit).round() as u32,
        bytes: (ink * 0.45 * if big > small { 1.6 } else { 1.0 }) as u64 + 420_000,
        memory: [big, small].map(|v| (v * 4.0 * 1.33) as u64 + 14_000_000),
        notes: vec![],
    };
    if fit < 0.97 {
        out.notes.push(format!("頼んだ大きさでは1枚に入らないので、約{}%に縮めて書き出します。一緒に動く物をsai2で結合しておくと、きれいに入ります", out.percent));
    }
    if flats.len() > 40 {
        out.notes.push(format!("別々に動く絵が{}枚あります。スマートフォンでは40枚くらいまでが安心です", flats.len()));
    }
    out.notes.extend(web_notes(doc, screen));
    out
}

/// 動画にする時の選び方。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipOptions {
    pub format: MotionFormat,
    pub fps: u32,
    /// 画面の形。`SHAPES`の番号
    pub shape: usize,
    /// 縦の画素の数
    pub height: u32,
}
impl Default for ClipOptions {
    fn default() -> Self {
        ClipOptions { format: MotionFormat::Apng, fps: 20, shape: 0, height: 540 }
    }
}
impl ClipOptions {
    pub fn size(&self) -> (u32, u32) {
        let h = self.height.clamp(64, 4320) / 2 * 2;
        // 動画を作るソフトに渡せるよう、偶数にする
        (((h as f64 * SHAPES[self.shape.min(2)] / 2.0).round() as u32 * 2).max(2), h)
    }
    pub fn frames(&self, s: &Shot) -> usize {
        ((s.whole() * self.fps.clamp(1, 60) as f64).round() as usize).max(1)
    }
}
/// カメラの動きごとに作るファイル。
pub fn scene_files(base: &str, shots: &[Shot], f: MotionFormat) -> Vec<String> {
    clip_files(base, shots.iter().map(|s| s.name.as_str()), f)
}

/// カメラの動き`list`番目を、動画として`dir`に書き出す。くり返しの物は、つなぎ目なく続く。
#[allow(clippy::too_many_arguments)]
pub fn scene_clips(doc: &Document, screen: Id, base: &str, list: &[usize], dir: &Path, opt: &ClipOptions, fonts: &Arc<Fonts>, p: &Progress) -> Result<usize> {
    let whole = doc.cg_of(screen);
    let shots: Vec<Shot> = list.iter().filter_map(|i| whole.shots.get(*i)).cloned().collect();
    let (w, h) = opt.size();
    let s = doc.screen(screen).ok_or(Error("書き出す画面がありません".into()))?;
    // 一番寄った時にも、元の細かさを超えない分だけ用意する
    let near = shots.iter().map(|s| s.from.zoom.max(s.to.zoom)).fold(1.0, f64::max);
    let mut scene = {
        let view = whole.view(w as f64 / h as f64, [s.width as f64, s.height as f64]);
        Diorama::new(doc, screen, (h as f64 / view.size[1] * near).min(1.0), fonts.clone()).ok_or(Error("書き出す画面がありません".into()))?
    };
    if scene.is_empty() {
        return Err(Error("何も描かれていません".into()));
    }
    let view = scene.cg.view(w as f64 / h as f64, scene.art);
    let clips: Vec<Clip> = shots.iter().map(|s| Clip { name: s.name.clone(), looped: s.looped, secs: s.whole(), many: opt.frames(s) }).collect();
    let files = scene_files(base, &shots, opt.format);
    write_clips(&clips, &files, dir, opt.format, (w, h), false, p, &mut |i, n| {
        let (c, which) = (&clips[i], list[i]);
        let f = scene.cg.frame(Some(which), n as f64 * c.secs / c.many as f64, c.looped.then_some(c.secs));
        scene.draw(&f, view, (w, h))
    })
}
