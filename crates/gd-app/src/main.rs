//! 起動する所。

// 黒い画面を一緒に出さない
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::{path::PathBuf, sync::Arc, thread};

use eframe::egui;

fn settings_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) { std::env::var_os("APPDATA").map(PathBuf::from) } else { std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")) };
    base.map(|b| b.join("GraphicDesignSoftware"))
}

fn main() -> eframe::Result {
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).filter(|p| p.exists()).map(|p| std::path::absolute(&p).unwrap_or(p)).collect();
    // 書体を調べるのは時間がかかるので、窓の準備と並べて進める
    let fonts = thread::spawn(|| Arc::new(gd_text::Fonts::system()));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(gd_app::NAME).with_inner_size([1360.0, 860.0]).with_min_inner_size([900.0, 560.0]).with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "GraphicDesignSoftware",
        options,
        Box::new(move |cc| {
            let fonts = fonts.join().map_err(|_| "書体を読み込めませんでした")?;
            Ok(Box::new(gd_app::App::new(cc, fonts, settings_dir(), files)))
        }),
    )
}
