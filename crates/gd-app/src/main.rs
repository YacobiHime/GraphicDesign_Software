//! 起動する所。

// 黒い画面を一緒に出さない
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    thread,
};

use eframe::egui;

fn settings_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) { env::var_os("APPDATA").map(PathBuf::from) } else { env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")) };
    base.map(|b| b.join("GraphicDesignSoftware"))
}

fn message(text: &str) {
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title(gd_app::NAME).set_description(text).show();
}

/// 思わぬ止まり方をした時、何も言わずに消えないようにする。
fn report_crashes(dir: Option<PathBuf>) {
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        old(info);
        let log = dir.as_deref().map(|d| d.join("crash.txt"));
        let write = |p: &Path| -> std::io::Result<()> {
            fs::create_dir_all(p.parent().unwrap_or(p))?;
            writeln!(fs::OpenOptions::new().create(true).append(true).open(p)?, "版 {} {info}\n", env!("CARGO_PKG_VERSION"))
        };
        let written = log.as_deref().filter(|p| write(p).is_ok());
        // 裏の仕事が止まった時は、画面の側が知らせる
        if thread::current().name() == Some("main") {
            let place = written.map(|p| format!("\n\n記録：{}", p.display())).unwrap_or_default();
            message(&format!("思わぬ問題で止まりました。もう一度起動すると、ホームに自動の控えが出ます。{place}"));
        }
    }));
}

/// 画面を描く仕組みが使えなかった時に、次に試す物。
fn next_backend() -> Option<&'static str> {
    match env::var("WGPU_BACKEND").as_deref() {
        Err(_) => Some("vulkan"),
        Ok("vulkan") => Some("gl"),
        Ok(_) => None,
    }
}

fn main() {
    let dir = settings_dir();
    report_crashes(dir.clone());
    let files: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).filter(|p| p.exists()).map(|p| std::path::absolute(&p).unwrap_or(p)).collect();
    // もう開いている窓があれば、そこで開いてもらう
    let mut first = None;
    if let Some(d) = &dir {
        first = gd_app::single::enter(d, &files);
        if first.is_none() {
            return;
        }
    }
    // 書体を調べるのは時間がかかるので、窓の準備と並べて進める
    let fonts = thread::spawn(|| Arc::new(gd_text::Fonts::system()));
    let maximized = dir.as_deref().map(gd_app::state::Settings::load).unwrap_or_default().maximized;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(gd_app::NAME)
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../icon/app.png")).unwrap_or_default())
            .with_inner_size([1200.0, 700.0])
            .with_min_inner_size([900.0, 560.0])
            .with_maximized(maximized)
            .with_drag_and_drop(true),
        ..Default::default()
    };
    let result = eframe::run_native(
        "GraphicDesignSoftware",
        options,
        Box::new(move |cc| {
            let fonts = fonts.join().map_err(|_| "書体を読み込めませんでした")?;
            let mut app = gd_app::App::new(cc, fonts, dir, files);
            first.into_iter().for_each(|w| app.listen(&cc.egui_ctx, w));
            Ok(Box::new(app))
        }),
    );
    let Err(e) = result else { return };
    eprintln!("{e}");
    // 窓は1回の起動で1度しか作り直せないので、別の仕組みを指定して起動し直す
    let again = next_backend().and_then(|b| Command::new(env::current_exe().ok()?).args(env::args_os().skip(1)).env("WGPU_BACKEND", b).spawn().ok());
    if again.is_none() {
        message(&format!("画面を表示できませんでした。グラフィックドライバーを新しくすると直ることがあります。\n\n{e}"));
    }
}
