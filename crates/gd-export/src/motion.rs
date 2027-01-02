//! 動く立ち絵の書き出しと、sai2で描き始めるための下書き。

use std::{
    io::BufWriter,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
};

use gd_core::{Document, Frame, Id, Role, Take, draft};
use gd_io::{Error, Result, write_png, write_whole};
use gd_render::Puppet;
use gd_text::Fonts;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::safe_name;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MotionFormat {
    /// 1つのファイルで動くPNG。透明もきれいに残る
    Apng,
    Gif,
    /// 1コマずつのPNG
    Frames,
    /// 全部のコマを並べた1枚と、切り出し方のJSON
    Sheet,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionOptions {
    pub format: MotionFormat,
    pub fps: u32,
    /// 元の大きさに対する割合（%）
    pub percent: u32,
    /// まわりの透明な余白を切り取る
    pub trim: bool,
    /// 画面の背景と、動かさない絵も入れる
    pub back: bool,
}
impl Default for MotionOptions {
    fn default() -> Self {
        MotionOptions { format: MotionFormat::Apng, fps: 24, percent: 50, trim: true, back: false }
    }
}

/// 並べた1枚の、縦横の限り。古いスマートフォンでも読める大きさ。
pub const SHEET_MAX: usize = 8192;

/// 描いたコマを覚えておく量の限り（バイト）
const KEEP: usize = 600 << 20;

/// 書き出しの進み具合。画面から見たり、途中で止めたりする。
#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub all: AtomicUsize,
    pub stop: AtomicBool,
}
impl Progress {
    pub(crate) fn tick(&self) -> Result<()> {
        self.done.fetch_add(1, Relaxed);
        if self.stop.load(Relaxed) { Err(Error("書き出しをやめました".into())) } else { Ok(()) }
    }
}

/// 動きごとに作るファイル。コマごとのPNGでは、入れるフォルダ。
pub fn motion_files(base: &str, takes: &[Take], f: MotionFormat) -> Vec<String> {
    clip_files(base, takes.iter().map(|t| t.name.as_str()), f)
}
pub(crate) fn clip_files<'a>(base: &str, names: impl Iterator<Item = &'a str>, f: MotionFormat) -> Vec<String> {
    let mut used: Vec<String> = vec![];
    names
        .map(|t| {
            let whole = safe_name(&format!("{base}_{t}"), "動き");
            let mut name = whole.clone();
            for n in 2.. {
                if !used.contains(&name.to_lowercase()) {
                    break;
                }
                name = format!("{whole}_{n}");
            }
            used.push(name.to_lowercase());
            match f {
                MotionFormat::Apng | MotionFormat::Sheet => name + ".png",
                MotionFormat::Gif => name + ".gif",
                MotionFormat::Frames => name,
            }
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SheetFile<'a> {
    version: u32,
    name: &'a str,
    image: &'a str,
    /// 1コマの大きさ
    frame: [usize; 2],
    columns: usize,
    count: usize,
    fps: f64,
    #[serde(rename = "loop")]
    looped: bool,
    /// 元の画面での、コマの左上（書き出した大きさで数える）
    offset: [i32; 2],
    screen: [u32; 2],
}

/// 動きを`dir`に書き出す。返すのは、作ったファイルの数。
#[allow(clippy::too_many_arguments)]
pub fn write_motion(doc: &Document, screen: Id, base: &str, takes: &[Take], dir: &Path, opt: &MotionOptions, fonts: &Arc<Fonts>, p: &Progress) -> Result<usize> {
    let tune = doc.screen(screen).and_then(|s| s.motion.as_ref()).map(|m| m.tune).unwrap_or_default();
    let mut puppet = Puppet::new(doc, screen, opt.percent.clamp(5, 100) as f64 / 100.0, fonts.clone()).ok_or(Error("書き出す画面がありません".into()))?;
    if !puppet.alive() {
        return Err(Error("動かせるパーツがありません。「パーツ」で役割を決めてください".into()));
    }
    if !opt.back {
        puppet.set_background(None);
        puppet.hide_still();
    }
    let runs: Vec<Vec<Frame>> = takes.iter().map(|t| t.frames(opt.fps as f64, &tune)).collect();
    let clips: Vec<Clip> = takes.iter().zip(&runs).map(|(t, r)| Clip { name: t.name.clone(), looped: t.looped, secs: t.secs, many: r.len() }).collect();
    let files = motion_files(base, takes, opt.format);
    let size = puppet.size();
    write_clips(&clips, &files, dir, opt.format, size, opt.trim && !opt.back, p, &mut |i, n| puppet.draw(&runs[i][n]))
}

/// 1本の動き。
pub(crate) struct Clip {
    pub name: String,
    pub looped: bool,
    pub secs: f64,
    /// コマの数
    pub many: usize,
}
/// 何本かの動きを書く。`shot`は、何本目の何コマ目かを渡すと、その絵を返す。
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_clips(
    clips: &[Clip],
    files: &[String],
    dir: &Path,
    format: MotionFormat,
    (w, h): (u32, u32),
    trim: bool,
    p: &Progress,
    shot: &mut dyn FnMut(usize, usize) -> Vec<u8>,
) -> Result<usize> {
    let fail = |e: std::io::Error| Error(format!("フォルダ「{}」を使えませんでした。{e}", dir.display()));
    std::fs::create_dir_all(dir).map_err(fail)?;
    let total: usize = clips.iter().map(|c| c.many).sum();
    let mut area = [0, 0, w as usize, h as usize];
    // 余白を調べた時に描いたコマは、覚えておける量なら使い回す
    let keep = total * w as usize * h as usize * 4 <= KEEP;
    let mut kept: std::collections::VecDeque<Vec<u8>> = Default::default();
    p.all.store(if trim { total * 2 } else { total }, Relaxed);
    if trim {
        // どの動きのどのコマも入る範囲。大きさが揃うので、ゲームで差し替えてもずれない
        let mut b: Option<[usize; 4]> = None;
        for (i, n) in clips.iter().enumerate().flat_map(|(i, c)| (0..c.many).map(move |n| (i, n))) {
            let px = shot(i, n);
            if let Some(n) = ink(&px, w as usize) {
                b = Some(b.map_or(n, |b| [b[0].min(n[0]), b[1].min(n[1]), b[2].max(n[2]), b[3].max(n[3])]));
            }
            if keep {
                kept.push_back(px);
            }
            p.tick()?;
        }
        area = b.ok_or(Error("何も描かれていません".into()))?;
    }
    let (cw, ch) = (area[2] - area[0], area[3] - area[1]);
    let mut made = 0;
    for ((i, take), file) in clips.iter().enumerate().zip(files) {
        let frames = take.many;
        let fps = frames as f64 / take.secs.max(0.05);
        let path = dir.join(file);
        let mut draw = |n: usize| cut(&kept.pop_front().unwrap_or_else(|| shot(i, n)), w as usize, area);
        match format {
            MotionFormat::Apng => {
                save(&path, |to| apng(to, cw as u32, ch as u32, frames, take.looped, fps, &mut draw, p))?;
                made += 1;
            }
            MotionFormat::Gif => {
                save(&path, |to| gif_file(to, cw, ch, frames, take.looped, fps, &mut draw, p))?;
                made += 1;
            }
            MotionFormat::Frames => {
                std::fs::create_dir_all(&path).map_err(fail)?;
                for from in (0..frames).step_by(8) {
                    let shots: Vec<Vec<u8>> = (from..frames.min(from + 8)).map(&mut draw).collect();
                    shots.par_iter().enumerate().try_for_each(|(i, px)| {
                        write_png(&path.join(format!("{:04}.png", from + i + 1)), cw as u32, ch as u32, px)?;
                        p.tick()
                    })?;
                }
                made += frames;
            }
            MotionFormat::Sheet => {
                let Some(cols) = columns(frames, cw, ch) else {
                    return Err(Error(format!("「{}」は{}コマあり、1枚に並べると{SHEET_MAX}pxを超えます。大きさか、1秒のコマ数を減らしてください", take.name, frames)));
                };
                let rows = frames.div_ceil(cols);
                let sw = cols * cw;
                let mut out = vec![0u8; sw * rows * ch * 4];
                for i in 0..frames {
                    let px = draw(i);
                    let (x, y) = (i % cols * cw, i / cols * ch);
                    px.chunks_exact(cw * 4).enumerate().for_each(|(r, row)| {
                        let a = ((y + r) * sw + x) * 4;
                        out[a..a + cw * 4].copy_from_slice(row);
                    });
                    p.tick()?;
                }
                write_png(&path, sw as u32, (rows * ch) as u32, &out)?;
                let info = SheetFile {
                    version: 1,
                    name: &take.name,
                    image: file,
                    frame: [cw, ch],
                    columns: cols,
                    count: frames,
                    fps,
                    looped: take.looped,
                    offset: [area[0] as i32, area[1] as i32],
                    screen: [w, h],
                };
                let text = serde_json::to_string_pretty(&info).map_err(|e| Error(e.to_string()))?;
                write_whole(&path.with_extension("json"), text.as_bytes())?;
                made += 2;
            }
        }
    }
    Ok(made)
}

/// 正方形に近くなる列の数。どう並べても大きすぎればNone。
pub fn columns(n: usize, w: usize, h: usize) -> Option<usize> {
    let most = SHEET_MAX / w.max(1);
    let best = ((n as f64 * h as f64 / w as f64).sqrt().ceil() as usize).clamp(1, most.max(1));
    (best..=most).find(|c| n.div_ceil(*c) * h <= SHEET_MAX)
}

/// 途中で止まっても、前のファイルを壊さないように書く。
fn save(path: &Path, f: impl FnOnce(&mut BufWriter<std::fs::File>) -> Result<()>) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let bad = |e: std::io::Error| Error(format!("「{}」に書けませんでした。{e}", path.display()));
    let go = || {
        let mut to = BufWriter::new(std::fs::File::create(&tmp).map_err(bad)?);
        f(&mut to)?;
        to.into_inner().map_err(|e| bad(e.into_error()))?.sync_all().map_err(bad)?;
        std::fs::rename(&tmp, path).map_err(bad)
    };
    go().inspect_err(|_| drop(std::fs::remove_file(&tmp)))
}

type Draw<'a> = &'a mut dyn FnMut(usize) -> Vec<u8>;

#[allow(clippy::too_many_arguments)]
fn apng(to: &mut BufWriter<std::fs::File>, w: u32, h: u32, frames: usize, looped: bool, fps: f64, draw: Draw, p: &Progress) -> Result<()> {
    let bad = |e: png::EncodingError| Error(format!("動くPNGにできませんでした。{e}"));
    let mut e = png::Encoder::new(to, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Fast);
    e.set_animated(frames as u32, if looped { 0 } else { 1 }).map_err(bad)?;
    e.set_frame_delay(100, (fps * 100.0).round().clamp(1.0, 65535.0) as u16).map_err(bad)?;
    e.set_blend_op(png::BlendOp::Source).map_err(bad)?;
    e.set_dispose_op(png::DisposeOp::None).map_err(bad)?;
    let mut out = e.write_header().map_err(bad)?;
    let mut last: Option<Vec<u8>> = None;
    for f in 0..frames {
        let px = draw(f);
        // 前のコマから変わった所だけを入れて、小さくする
        let r = last.as_ref().map_or([0, 0, w as usize, h as usize], |l| changed(l, &px, w as usize));
        out.reset_frame_position().map_err(bad)?;
        out.set_frame_dimension((r[2] - r[0]) as u32, (r[3] - r[1]) as u32).map_err(bad)?;
        out.set_frame_position(r[0] as u32, r[1] as u32).map_err(bad)?;
        out.write_image_data(&cut(&px, w as usize, r)).map_err(bad)?;
        last = Some(px);
        p.tick()?;
    }
    out.finish().map_err(bad)
}

#[allow(clippy::too_many_arguments)]
fn gif_file(to: &mut BufWriter<std::fs::File>, w: usize, h: usize, frames: usize, looped: bool, fps: f64, draw: Draw, p: &Progress) -> Result<()> {
    let bad = |e: gif::EncodingError| Error(format!("GIFにできませんでした。{e}"));
    if w > u16::MAX as usize || h > u16::MAX as usize {
        return Err(Error("GIFにするには大きすぎます".into()));
    }
    let mut e = gif::Encoder::new(to, w as u16, h as u16, &[]).map_err(bad)?;
    if looped {
        e.set_repeat(gif::Repeat::Infinite).map_err(bad)?;
    }
    for from in (0..frames).step_by(8) {
        let shots: Vec<Vec<u8>> = (from..frames.min(from + 8)).map(&mut *draw).collect();
        let done: Vec<gif::Frame> = shots
            .into_par_iter()
            .enumerate()
            .map(|(i, mut px)| {
                // GIFには半透明がないので、濃い所だけを残す
                px.chunks_exact_mut(4).for_each(|p| if p[3] < 128 { p.fill(0) } else { p[3] = 255 });
                let mut f = gif::Frame::from_rgba_speed(w as u16, h as u16, &mut px, 10);
                f.dispose = gif::DisposalMethod::Background;
                // 1/100秒ずつしか決められないので、端数がたまらないように配る
                let at = |k: usize| (k as f64 * 100.0 / fps).round() as u16;
                let k = from + i;
                f.delay = (at(k + 1) - at(k)).max(1);
                f
            })
            .collect();
        for f in done {
            e.write_frame(&f).map_err(bad)?;
            p.tick()?;
        }
    }
    Ok(())
}

fn cut(px: &[u8], w: usize, r: [usize; 4]) -> Vec<u8> {
    (r[1]..r[3]).flat_map(|y| px[(y * w + r[0]) * 4..(y * w + r[2]) * 4].iter().copied()).collect()
}
/// 透明でない所の範囲。
fn ink(px: &[u8], w: usize) -> Option<[usize; 4]> {
    bounds(px.chunks_exact(4).map(|p| p[3] > 0), w)
}
/// 2枚で違う所の範囲。同じなら1画素だけ。
fn changed(a: &[u8], b: &[u8], w: usize) -> [usize; 4] {
    bounds(a.chunks_exact(4).zip(b.chunks_exact(4)).map(|(a, b)| a != b), w).unwrap_or([0, 0, 1, 1])
}
fn bounds(on: impl Iterator<Item = bool>, w: usize) -> Option<[usize; 4]> {
    let mut b = [usize::MAX, usize::MAX, 0, 0];
    let (mut x, mut y) = (0, 0);
    for v in on {
        if v {
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), y + 1];
        }
        x += 1;
        if x == w {
            (x, y) = (0, y + 1);
        }
    }
    (b[2] > 0).then_some(b)
}

/// sai2で描き始めるためのPSD。パーツの名前の付いた空のレイヤーと、薄い見本が入る。
pub fn draft_psd(parts: &[Role], width: u32, height: u32, fonts: &Arc<Fonts>) -> Result<Vec<u8>> {
    crate::psd(&draft(parts, width, height), 0, fonts)
}
