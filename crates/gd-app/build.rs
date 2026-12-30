//! exeに、アイコンと名前を入れる。

fn main() {
    println!("cargo::rerun-if-changed=icon");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_language(0x0411);
    r.set_icon("icon/app.ico");
    // 作品ファイルのアイコン。インストーラーが番号で指す
    r.set_icon_with_id("icon/file.ico", "2");
    r.set("ProductName", "グラフィックソフト（仮）");
    r.set("FileDescription", "グラフィックソフト（仮）");
    r.set("OriginalFilename", "GraphicSoft.exe");
    r.compile().expect("exeにアイコンを入れられませんでした");
}
