//! 置いた絵が、ほかのソフトで上書き保存されたことを知らせる。

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use notify::{Event, EventKind, RecursiveMode, Watcher as _};

/// ファイルではなく、入っているフォルダを見張る。
/// 別名で書いてから置き換える保存では、元のファイルが別の物に変わるため。
pub struct Watcher {
    inner: Option<notify::RecommendedWatcher>,
    dirs: HashSet<PathBuf>,
    files: Arc<Mutex<Vec<PathBuf>>>,
}

fn same(a: &Path, b: &Path) -> bool {
    if cfg!(windows) { a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()) } else { a == b }
}

impl Watcher {
    /// `notify`は別スレッドから呼ばれる。1回の保存で何度も呼ばれることがある。
    pub fn new(notify: impl Fn(PathBuf) + Send + 'static) -> Self {
        let files: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let f = files.clone();
        let inner = notify::recommended_watcher(move |e: notify::Result<Event>| {
            let Ok(e) = e else { return };
            if matches!(e.kind, EventKind::Access(_) | EventKind::Remove(_)) {
                return;
            }
            let files = f.lock().unwrap_or_else(|e| e.into_inner()).clone();
            for p in &e.paths {
                if let Some(hit) = files.iter().find(|w| same(w, p)) {
                    notify(hit.clone());
                }
            }
        })
        .ok();
        Watcher { inner, dirs: HashSet::new(), files }
    }

    /// 見張るファイルを、この一覧に入れ替える。
    pub fn set(&mut self, files: Vec<PathBuf>) {
        let Some(w) = &mut self.inner else { return };
        let want: HashSet<PathBuf> = files.iter().filter_map(|f| f.parent()).filter(|d| d.is_dir()).map(Path::to_owned).collect();
        for d in self.dirs.difference(&want) {
            let _ = w.unwatch(d);
        }
        let mut on: HashSet<PathBuf> = self.dirs.intersection(&want).cloned().collect();
        for d in want.difference(&self.dirs) {
            if w.watch(d, RecursiveMode::NonRecursive).is_ok() {
                on.insert(d.clone());
            }
        }
        self.dirs = on;
        *self.files.lock().unwrap_or_else(|e| e.into_inner()) = files;
    }
}
