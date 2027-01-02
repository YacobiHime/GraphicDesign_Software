//! 絵とPSDの読み込み、作品の保存、書き出し、上書き保存の監視。

pub mod pack;
mod picture;
mod project;
mod psd;
mod watch;
pub mod workspace;

pub use picture::{Format, Picture, is_picture, jpeg, open_picture, png, png_gray, read_stable, write_picture, write_png, write_whole};
pub use project::{EXTENSION, Loaded, Saver, load, preview, sources};
pub use psd::{Check, Kind, PsdFile, PsdLayer, Refresh, open_psd};
pub use watch::Watcher;

/// 使う人にそのまま見せる、日本語の説明。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn file_error(what: &str, path: &std::path::Path, e: &std::io::Error) -> Error {
    use std::io::ErrorKind::*;
    let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
    let why = match e.kind() {
        NotFound => "ファイルが見つかりません".into(),
        PermissionDenied => "ほかのソフトが使っているか、許可がありません".into(),
        StorageFull => "保存先の空きがありません".into(),
        _ => e.to_string(),
    };
    Error(format!("「{name}」を{what}ませんでした。{why}"))
}
