//! 窓を1つにまとめる。作品をダブルクリックした時、もう開いている窓があれば、そこのタブで開く。

use std::{
    fs::{self, File, TryLockError},
    path::{Path, PathBuf},
    sync::{Arc, Weak},
    thread,
    time::{Duration, Instant},
};

/// 先に開いている窓が、起動の途中や重い仕事の途中でも待つ時間。
const PATIENCE: Duration = Duration::from_secs(10);

/// 最初の窓である印。持っている間、後から起動した物はここへ渡してくる。
pub struct Window {
    _lock: Option<File>,
    alive: Arc<()>,
    inbox: PathBuf,
}

/// 最初の窓なら`Some`。先に開いている窓へ渡せたら`None`で、そのまま終わってよい。
pub fn enter(dir: &Path, files: &[PathBuf]) -> Option<Window> {
    enter_within(dir, files, PATIENCE)
}
fn enter_within(dir: &Path, files: &[PathBuf], patience: Duration) -> Option<Window> {
    let inbox = dir.join("inbox");
    let _ = fs::create_dir_all(&inbox);
    let lock = File::create(dir.join("window.lock")).ok();
    if let Some(Err(TryLockError::WouldBlock)) = lock.as_ref().map(File::try_lock)
        && pass(&inbox, files, patience).is_some()
    {
        return None;
    }
    Some(Window { _lock: lock, alive: Arc::new(()), inbox })
}

/// 開いてほしい物を置いて、受け取られるまで待つ。
fn pass(inbox: &Path, files: &[PathBuf], patience: Duration) -> Option<()> {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    let to = inbox.join(format!("{t}-{}.json", std::process::id()));
    let part = to.with_extension("part");
    // 書きかけを読まれないよう、書き終えてから名前を付ける
    fs::write(&part, serde_json::to_vec(files).ok()?).ok()?;
    fs::rename(&part, &to).ok()?;
    let start = Instant::now();
    while to.exists() {
        if start.elapsed() > patience {
            // 返事がないので、自分で開く。消せなければ、ちょうど受け取られた所
            return fs::remove_file(&to).err().map(|_| ());
        }
        thread::sleep(Duration::from_millis(30));
    }
    Some(())
}

impl Window {
    /// 渡された物を受け取り始める。`open`は別のスレッドから呼ばれる。
    pub fn listen(&self, open: impl Fn(Vec<PathBuf>) + Send + 'static) {
        let (alive, inbox): (Weak<()>, _) = (Arc::downgrade(&self.alive), self.inbox.clone());
        thread::spawn(move || {
            while alive.strong_count() > 0 {
                collect(&inbox).into_iter().for_each(&open);
                thread::sleep(Duration::from_millis(250));
            }
        });
    }
}

fn collect(inbox: &Path) -> Vec<Vec<PathBuf>> {
    let mut list: Vec<PathBuf> = fs::read_dir(inbox).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    list.sort();
    list.into_iter()
        .filter_map(|p| {
            // 前に突然終わった時の残りは、もう待っている人がいない
            let old = fs::metadata(&p).and_then(|m| m.modified()).ok()?.elapsed().is_ok_and(|t| t > PATIENCE * 2);
            let b = fs::read(&p).ok()?;
            // 消せた時だけ受け取る。相手は、消えたことで受け取られたと分かる
            fs::remove_file(&p).ok()?;
            serde_json::from_slice(&b).ok().filter(|_| !old)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn later_windows_pass_their_files_to_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let first = enter(dir.path(), &[]).unwrap();
        // 起動の途中に渡された物も、受け取り始めた時に届く
        let d = dir.path().to_owned();
        let early = thread::spawn(move || enter(&d, &["一.gda".into()]).is_none());
        thread::sleep(Duration::from_millis(120));
        let (tx, rx) = channel();
        first.listen(move |f| tx.send(f).unwrap());
        assert!(early.join().unwrap());
        assert!(enter(dir.path(), &["二.gda".into(), "三.psd".into()]).is_none());
        // 何も持たずに起動した時も、前に出すために知らせる
        assert!(enter(dir.path(), &[]).is_none());
        let got: Vec<Vec<PathBuf>> = rx.iter().take(3).collect();
        assert_eq!(got, [vec![PathBuf::from("一.gda")], vec!["二.gda".into(), "三.psd".into()], vec![]]);
        // 最初の窓が閉じたら、次に起動した物が最初の窓になる
        drop(first);
        assert!(enter(dir.path(), &[]).is_some());
    }

    #[test]
    fn a_silent_window_does_not_block_the_next_one() {
        let dir = tempfile::tempdir().unwrap();
        let _first = enter(dir.path(), &[]).unwrap();
        assert!(enter_within(dir.path(), &["一.gda".into()], Duration::from_millis(100)).is_some());
        // 自分で開いたので、後から二重に開かれない
        assert_eq!(fs::read_dir(dir.path().join("inbox")).unwrap().count(), 0);
    }
}
