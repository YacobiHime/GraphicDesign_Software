//! 1つの作業の物を、1つのフォルダにまとめて置く。
//!
//! ```text
//! 棋士ミナ/
//! ├ 作業.json    種類、今の手順、進み具合
//! ├ 作業/        作品ファイル
//! ├ 素材/        選んだ絵の写し。元の絵には触らない
//! └ 書き出し/    できあがった物
//! ```

use std::{
    ffi::OsStr,
    fs,
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use gd_core::work::{Material, Stamp, Work};

use crate::{Error, Result, file_error, write_whole};

pub const CARD: &str = "作業.json";
pub const WORKS: &str = "作業";
pub const MATERIALS: &str = "素材";
pub const OUTPUTS: &str = "書き出し";

fn seconds(t: std::io::Result<SystemTime>) -> u64 {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}
pub fn stamp(p: &Path) -> Option<Stamp> {
    let m = fs::metadata(p).ok()?;
    Some((m.len(), seconds(m.modified())))
}
/// フォルダの外を指す名前でないか。
fn plain(name: &str) -> bool {
    !name.contains(['/', '\\']) && matches!(Path::new(name).components().collect::<Vec<_>>()[..], [Component::Normal(_)])
}
/// 作品ファイルから見た道筋`r`が、同じ作業の「素材」の中なら、その場所。`works`は作品ファイルのフォルダ。
pub(crate) fn beside(works: &Path, r: &Path) -> Option<PathBuf> {
    let rest = r.strip_prefix(Path::new("..").join(MATERIALS)).ok()?;
    let inside = works.file_name()? == WORKS && rest.components().all(|c| matches!(c, Component::Normal(_)));
    inside.then(|| works.parent().map(|d| d.join(MATERIALS).join(rest)))?
}

/// `dir`に、まだない名前を作る。`name`は拡張子を除いた名前。
fn free(dir: &Path, name: &str, ext: &str) -> PathBuf {
    let dot = if ext.is_empty() { "" } else { "." };
    let first = dir.join(format!("{name}{dot}{ext}"));
    std::iter::once(first).chain((2..).map(|n| dir.join(format!("{name} {n}{dot}{ext}")))).find(|p| !p.exists()).expect("番号は尽きない")
}

/// 新しい作業のフォルダを作る。同じ名前があれば、番号を付ける。`name`は、フォルダに使える名前。
pub fn create(base: &Path, name: &str, work: &mut Work) -> Result<PathBuf> {
    fs::create_dir_all(base).map_err(|e| file_error("作れ", base, &e))?;
    let dir = loop {
        let d = free(base, name, "");
        match fs::create_dir(&d) {
            Ok(()) => break d,
            // 調べた直後に、ほかの物が作った
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(file_error("作れ", &d, &e)),
        }
    };
    for n in [WORKS, MATERIALS, OUTPUTS] {
        fs::create_dir(dir.join(n)).map_err(|e| file_error("作れ", &dir, &e))?;
    }
    work.name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    keep(&dir, work)?;
    Ok(dir)
}

pub fn keep(dir: &Path, work: &Work) -> Result<()> {
    let w = Work { touched: seconds(Ok(SystemTime::now())), ..work.clone() };
    let b = serde_json::to_vec_pretty(&w).map_err(|e| Error(e.to_string()))?;
    write_whole(&dir.join(CARD), &b)
}

pub fn open(dir: &Path) -> Result<Work> {
    let p = dir.join(CARD);
    let b = fs::read(&p).map_err(|e| file_error("開け", &p, &e))?;
    let version = serde_json::from_slice::<serde_json::Value>(&b).ok().and_then(|v| v.get("version")?.as_u64());
    if version.is_some_and(|v| v > Work::VERSION as u64) {
        return Err(Error("この作業は、新しい版のソフトで作られています。ソフトを更新してください".into()));
    }
    let mut w: Work = serde_json::from_slice(&b).map_err(|_| Error("作業の記録（作業.json）が壊れています。「作業」フォルダの作品ファイルは、そのまま開けます".into()))?;
    w.files.retain(|f| plain(f));
    w.materials.retain(|m| plain(&m.copy));
    w.mend();
    Ok(w)
}

/// 作品ファイルが入っている、作業のフォルダ。
pub fn of(file: &Path) -> Option<PathBuf> {
    let works = file.parent()?;
    let dir = works.parent()?;
    (works.file_name()? == WORKS && dir.join(CARD).is_file()).then(|| dir.to_owned())
}
pub fn work_file(dir: &Path, name: &str) -> PathBuf {
    dir.join(WORKS).join(name)
}
/// 新しい作品ファイルの場所。
pub fn new_file(dir: &Path, name: &str) -> PathBuf {
    free(&dir.join(WORKS), name, crate::EXTENSION)
}
pub fn material_file(dir: &Path, m: &Material) -> PathBuf {
    dir.join(MATERIALS).join(&m.copy)
}
/// 最後に触った作品ファイル。記録になければ、フォルダの中から探す。
pub fn latest(dir: &Path, w: &Work) -> Option<PathBuf> {
    w.files.iter().map(|f| work_file(dir, f)).find(|p| p.is_file()).or_else(|| {
        let list = fs::read_dir(dir.join(WORKS)).ok()?.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|e| e == crate::EXTENSION));
        list.max_by_key(|p| stamp(p).map(|s| s.1))
    })
}

/// 絵を「素材」に写す。元の絵は変えない。
pub fn bring(dir: &Path, from: &Path) -> Result<Material> {
    let at = stamp(from).ok_or_else(|| Error(format!("「{}」が見つかりません", from.display())))?;
    let text = |s: Option<&OsStr>| s.unwrap_or_default().to_string_lossy().into_owned();
    let to = free(&dir.join(MATERIALS), &text(from.file_stem()), &text(from.extension()));
    fs::copy(from, &to).map_err(|e| file_error("写せ", from, &e))?;
    Ok(Material { copy: text(to.file_name()), from: from.into(), stamp: at })
}
/// 写した後に、元の絵が描き直されたか。見つからない時は、変わっていないものとして扱う。
pub fn is_old(m: &Material) -> bool {
    stamp(&m.from).is_some_and(|s| s != m.stamp)
}
/// 写しを、元の絵の今の中身にする。今までの写しは、名前を変えて残す。
pub fn renew(dir: &Path, m: &mut Material) -> Result<PathBuf> {
    let to = material_file(dir, m);
    let at = stamp(&m.from).ok_or_else(|| Error(format!("「{}」が見つかりません", m.from.display())))?;
    let text = |s: Option<&OsStr>| s.unwrap_or_default().to_string_lossy().into_owned();
    let old = free(&dir.join(MATERIALS), &format!("{}（前）", text(to.file_stem())), &text(to.extension()));
    if to.exists() {
        fs::copy(&to, &old).map_err(|e| file_error("写せ", &to, &e))?;
    }
    let b = fs::read(&m.from).map_err(|e| file_error("開け", &m.from, &e))?;
    write_whole(&to, &b)?;
    m.stamp = at;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use gd_core::work::{Kind, Mark};

    use super::*;

    #[test]
    fn a_work_is_kept_in_its_folder() {
        let t = tempfile::tempdir().unwrap();
        let mut w = Work::new(Kind::Logo, "x");
        let dir = create(t.path(), "題名", &mut w).unwrap();
        assert_eq!(w.name, "題名");
        // 同じ名前の作業を作っても、前の物を壊さない
        let mut again = Work::new(Kind::Logo, "x");
        let other = create(t.path(), "題名", &mut again).unwrap();
        assert!(other != dir && again.name == "題名 2");

        w.next(Mark::Skipped);
        w.touch("題名.gda");
        keep(&dir, &w).unwrap();
        let back = open(&dir).unwrap();
        assert!(back.touched > 0);
        assert_eq!(Work { touched: 0, ..back.clone() }, w);

        // フォルダごと移しても開ける
        let moved = t.path().join("移した先");
        fs::rename(&dir, &moved).unwrap();
        assert_eq!(open(&moved).unwrap(), back);
        let file = work_file(&moved, "題名.gda");
        assert_eq!(latest(&moved, &back), None);
        fs::write(&file, "").unwrap();
        assert_eq!(latest(&moved, &back), Some(file.clone()));
        assert_eq!(latest(&moved, &again), Some(file.clone()));
        assert_eq!(of(&file), Some(moved.clone()));
        assert_eq!(of(&moved.join(OUTPUTS).join("a.gda")), None);
    }

    #[test]
    fn a_broken_card_is_told_and_never_points_outside() {
        let t = tempfile::tempdir().unwrap();
        let dir = create(t.path(), "a", &mut Work::new(Kind::Process, "")).unwrap();
        let card = dir.join(CARD);
        fs::write(&card, "{ 途中").unwrap();
        assert!(open(&dir).unwrap_err().0.contains("壊れています"));
        fs::write(&card, r#"{"version":9,"kind":"Mirai"}"#).unwrap();
        assert!(open(&dir).unwrap_err().0.contains("新しい版"));
        let evil = r#"{"version":1,"kind":"Process","name":"a","step":80,"files":["../../x.gda","C:\\x.gda","..","","ok.gda"],
            "materials":[{"copy":"../a.png","from":"a.png","stamp":[1,2]}]}"#;
        fs::write(&card, evil).unwrap();
        let w = open(&dir).unwrap();
        assert_eq!((w.files, w.materials.len(), w.step), (vec!["ok.gda".to_owned()], 0, 3));
        fs::remove_file(&card).unwrap();
        assert!(open(&dir).is_err());
    }

    #[test]
    fn materials_are_copies() {
        let t = tempfile::tempdir().unwrap();
        let dir = create(&t.path().join("作業たち"), "a", &mut Work::new(Kind::Process, "")).unwrap();
        let art = t.path().join("原画.png");
        fs::write(&art, "1").unwrap();
        let mut m = bring(&dir, &art).unwrap();
        assert_eq!(bring(&dir, &art).unwrap().copy, "原画 2.png");
        assert!(!is_old(&m));
        fs::write(&art, "新しい").unwrap();
        assert!(is_old(&m));
        let to = renew(&dir, &mut m).unwrap();
        assert!(!is_old(&m));
        assert_eq!(fs::read_to_string(&to).unwrap(), "新しい");
        // 前の写しも残る
        assert_eq!(fs::read_to_string(dir.join(MATERIALS).join("原画（前）.png")).unwrap(), "1");
        // 元の絵がなくなっても、写しは使える
        fs::remove_file(&art).unwrap();
        assert!(!is_old(&m) && renew(&dir, &mut m).is_err() && to.exists());
    }

    #[test]
    fn a_copied_folder_uses_its_own_materials() {
        use gd_core::*;
        let t = tempfile::tempdir().unwrap();
        let dir = create(t.path(), "a", &mut Work::new(Kind::Process, "")).unwrap();
        let art = t.path().join("原画.png");
        crate::write_png(&art, 1, 1, &[1, 2, 3, 255]).unwrap();
        let m = bring(&dir, &art).unwrap();
        let mut d = Document::new("", 1, 1, None);
        let (a, l) = (d.new_id(), d.new_id());
        let source = Some(Source { path: material_file(&dir, &m), layer: None });
        d.assets.insert(
            a,
            std::sync::Arc::new(Asset { name: "".into(), width: 1, height: 1, origin: [0, 0], source, cut: None, warp: None, pixels: std::sync::Arc::new(vec![1, 2, 3, 255]) }),
        );
        d.screens[0].layers.push(Layer::new(l, Content::Image { asset: a, nine: None }));
        crate::Saver::default().save(&d, &work_file(&dir, "a.gda"), None).unwrap();
        // フォルダごと写す。元のフォルダも残っている
        let b = t.path().join("b");
        for n in [WORKS, MATERIALS] {
            fs::create_dir_all(b.join(n)).unwrap();
            for f in fs::read_dir(dir.join(n)).unwrap() {
                let f = f.unwrap();
                fs::copy(f.path(), b.join(n).join(f.file_name())).unwrap();
            }
        }
        let l = crate::load(&work_file(&b, "a.gda")).unwrap();
        let got = fs::canonicalize(&crate::sources(&l.document)[0]).unwrap();
        assert_eq!(got, fs::canonicalize(b.join(MATERIALS).join(&m.copy)).unwrap());
        let same = crate::load(&work_file(&dir, "a.gda")).unwrap();
        assert_eq!(crate::sources(&same.document), crate::sources(&d));
    }
}
