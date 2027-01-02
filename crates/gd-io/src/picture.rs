//! 1枚の絵の読み書き。

use std::{io::Cursor, path::Path, sync::Arc, thread::sleep, time::Duration};

use image::{
    ExtendedColorType, ImageEncoder, ImageReader,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};

use crate::{Error, Result, file_error, psd};

pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// アルファを掛けていないRGBA8
    pub pixels: Arc<Vec<u8>>,
}

fn extension(path: &Path) -> String {
    path.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}
pub(crate) fn is_psd(path: &Path) -> bool {
    matches!(extension(path).as_str(), "psd" | "psb")
}
/// 置ける絵か（拡張子で判断する）
pub fn is_picture(path: &Path) -> bool {
    is_psd(path) || matches!(extension(path).as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp")
}

/// 書き込みの途中を読まないよう、大きさと時刻が落ち着いてから読む。
pub fn read_stable(path: &Path) -> Result<Vec<u8>> {
    let stamp = || std::fs::metadata(path).map(|m| (m.len(), m.modified().ok()));
    let mut last = Err(std::io::Error::other("読み込み中に書き換えられ続けています"));
    for i in 0..20 {
        if i > 0 {
            sleep(Duration::from_millis(150));
        }
        let before = match stamp() {
            Ok(s) => s,
            Err(e) => {
                last = Err(e);
                // 別名で書いてから置き換える保存では、一瞬だけ消える
                if i >= 4 { break } else { continue }
            }
        };
        match std::fs::read(path) {
            Ok(b) if before.0 > 0 && b.len() as u64 == before.0 && stamp().is_ok_and(|s| s == before) => return Ok(b),
            Ok(_) => {}
            Err(e) => last = Err(e),
        }
    }
    last.map_err(|e| file_error("読め", path, &e))
}

/// 絵を1枚の画素として読む。PSDは、中に入っている完成画像を使う。
pub fn open_picture(path: &Path) -> Result<Picture> {
    let bytes = read_stable(path)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if extension(path).starts_with("sai") {
        return Err(Error(format!("「{name}」は直接読めません。SAIで「PSD」として書き出したファイルを置いてください")));
    }
    if is_psd(path) {
        return psd::merged(&bytes, &name);
    }
    let img = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| Error(e.to_string()))?
        .decode()
        .map_err(|e| Error(format!("「{name}」を絵として読めませんでした。{e}")))?
        .into_rgba8();
    Ok(Picture { width: img.width(), height: img.height(), pixels: Arc::new(img.into_raw()) })
}

/// PNGにする。`fast`は、保存の待ち時間を減らすための軽い圧縮。
pub fn png(w: u32, h: u32, px: &[u8], fast: bool) -> Result<Vec<u8>> {
    encode(w, h, px, fast, ExtendedColorType::Rgba8)
}
/// 白黒の濃さだけのPNGにする。
pub fn png_gray(w: u32, h: u32, px: &[u8]) -> Result<Vec<u8>> {
    encode(w, h, px, true, ExtendedColorType::L8)
}
fn encode(w: u32, h: u32, px: &[u8], fast: bool, color: ExtendedColorType) -> Result<Vec<u8>> {
    let mut out = vec![];
    let level = if fast { CompressionType::Fast } else { CompressionType::Default };
    PngEncoder::new_with_quality(&mut out, level, FilterType::Adaptive).write_image(px, w, h, color).map_err(|e| Error(format!("PNGにできませんでした。{e}")))?;
    Ok(out)
}

pub fn write_png(path: &Path, w: u32, h: u32, px: &[u8]) -> Result<()> {
    write_whole(path, &png(w, h, px, false)?)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Format {
    Png,
    /// 透明な所は白になる
    Jpeg,
}

/// PNGに、印刷した時の細かさを書き足す。
fn with_dpi(mut png: Vec<u8>, dpi: f64) -> Vec<u8> {
    let per_meter = ((dpi / 0.0254).round() as u32).to_be_bytes();
    let mut body = b"pHYs".to_vec();
    body.extend(per_meter.iter().chain(&per_meter).chain(&[1]));
    let mut chunk = 9u32.to_be_bytes().to_vec();
    chunk.extend(&body);
    chunk.extend(crc32fast::hash(&body).to_be_bytes());
    // 決まり通り、先頭の8バイトと大きさの部分（25バイト）のすぐ後に入れる
    png.splice(33..33, chunk);
    png
}

/// 1枚の絵として書き出す。`size`があれば、その大きさに縮める・広げる。`dpi`は、縮める前の細かさ。
pub fn write_picture(path: &Path, w: u32, h: u32, px: Vec<u8>, size: Option<(u32, u32)>, dpi: Option<f64>, format: Format) -> Result<()> {
    let dpi = dpi.map(|d| d * size.map_or(1.0, |s| s.0 as f64 / w as f64)).filter(|d| (1.0..=65000.0).contains(d));
    let (w, h, px) = match size {
        Some((nw, nh)) if (nw, nh) != (w, h) => (nw, nh, resize(w, h, &px, nw, nh)),
        _ => (w, h, px),
    };
    match format {
        Format::Png => {
            let b = png(w, h, &px, false)?;
            write_whole(path, &if let Some(d) = dpi { with_dpi(b, d) } else { b })
        }
        Format::Jpeg => {
            let rgb: Vec<u8> = px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]].map(|c| ((c as u32 * p[3] as u32 + 255 * (255 - p[3] as u32) + 127) / 255) as u8)).collect();
            let mut out = vec![];
            let mut to = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 93);
            if let Some(d) = dpi {
                to.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(d.round() as u16));
            }
            to.write_image(&rgb, w, h, ExtendedColorType::Rgb8).map_err(|e| Error(format!("JPEGにできませんでした。{e}")))?;
            write_whole(path, &out)
        }
    }
}

/// 透明を持たないJPEGにする。
pub fn jpeg(w: u32, h: u32, rgb: &[u8], quality: u8) -> Result<Vec<u8>> {
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
        .write_image(rgb, w, h, ExtendedColorType::Rgb8)
        .map_err(|e| Error(format!("JPEGにできませんでした。{e}")))?;
    Ok(out)
}

/// 透明な画素の色がにじまないよう、アルファを掛けてから大きさを変える。
fn resize(w: u32, h: u32, px: &[u8], nw: u32, nh: u32) -> Vec<u8> {
    let src: Vec<f32> = px
        .chunks_exact(4)
        .flat_map(|p| {
            let a = p[3] as f32 / 255.0;
            [p[0] as f32 / 255.0 * a, p[1] as f32 / 255.0 * a, p[2] as f32 / 255.0 * a, a]
        })
        .collect();
    let img = image::Rgba32FImage::from_raw(w, h, src).expect("画素の数は大きさと合っている");
    let out = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Lanczos3);
    out.pixels()
        .flat_map(|p| {
            let a = p[3].clamp(0.0, 1.0);
            let c = |v: f32| if a > 0.0 { ((v / a).clamp(0.0, 1.0) * 255.0 + 0.5) as u8 } else { 0 };
            [c(p[0]), c(p[1]), c(p[2]), (a * 255.0 + 0.5) as u8]
        })
        .collect()
}

/// 別名で書き終えてから置き換える。途中で止まっても、前のファイルが残る。
pub fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = Path::new(&tmp);
    let go = || {
        use std::io::Write;
        let mut f = std::fs::File::create(tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(tmp, path)
    };
    go().map_err(|e| {
        let _ = std::fs::remove_file(tmp);
        file_error("書け", path, &e)
    })
}
