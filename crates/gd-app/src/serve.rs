//! 書き出した立ち絵を、ブラウザーで試すための小さな配信。
//! ファイルを直接開くと、ブラウザーは部品の読み込みを止める。そのため、このPCの中だけに配る。

use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    thread,
    time::Duration,
};

/// 一度に相手をする数
const MOST: usize = 16;

/// 配っている間の札。なくなると配るのをやめる。
pub struct Serving {
    pub dir: PathBuf,
    port: u16,
    stop: Arc<AtomicBool>,
}
impl Serving {
    /// `dir`の中の、書き出した物だけを配る。ほかのPCからは見えない。
    pub fn start(dir: &Path) -> io::Result<Serving> {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = l.local_addr()?.port();
        let (stop, busy) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
        let (end, home) = (stop.clone(), dir.to_owned());
        thread::spawn(move || {
            for s in l.incoming() {
                if end.load(SeqCst) {
                    break;
                }
                let Ok(s) = s else {
                    thread::sleep(Duration::from_millis(50));
                    continue;
                };
                if busy.fetch_add(1, SeqCst) >= MOST {
                    busy.fetch_sub(1, SeqCst);
                    continue;
                }
                let (home, busy) = (home.clone(), busy.clone());
                thread::spawn(move || {
                    let _ = answer(s, &home, port);
                    busy.fetch_sub(1, SeqCst);
                });
            }
        });
        Ok(Serving { dir: dir.to_owned(), port, stop })
    }
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port)
    }
}
impl Drop for Serving {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        // 待っている所を起こして、終わらせる
        let _ = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, self.port).into(), Duration::from_millis(200));
    }
}

fn answer(mut s: TcpStream, dir: &Path, port: u16) -> io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(20)))?;
    let mut head = vec![];
    let mut b = [0; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = s.read(&mut b)?;
        if n == 0 || head.len() > 16 * 1024 {
            return Ok(());
        }
        head.extend_from_slice(&b[..n]);
    }
    let text = String::from_utf8_lossy(&head);
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (how, at) = (first.next().unwrap_or_default(), first.next().unwrap_or_default());
    // よそのページが、名前を変えてのぞきに来るのを断る
    let host = lines.filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case("host")).map(|v| v.1.trim().to_owned());
    let known = host.is_some_and(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}"));
    let name = at.split(['?', '#']).next().unwrap_or_default().trim_start_matches('/');
    let name = if name.is_empty() { "index.html" } else { name };
    // 決まった名前の物だけを渡すので、フォルダの外には出られない
    let file = gd_export::web_files().into_iter().find(|f| *f == name).filter(|_| known && how == "GET");
    let body = file.and_then(|f| std::fs::read(dir.join(f)).ok());
    let kind = match name.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "wasm" => "application/wasm",
        _ => "text/plain; charset=utf-8",
    };
    let (state, kind, body) = match body {
        Some(b) => ("200 OK", kind, b),
        None => ("404 Not Found", "text/plain; charset=utf-8", "ありません".as_bytes().to_vec()),
    };
    // 思考エンジンを動かすページと同じ条件にする
    write!(
        s,
        "HTTP/1.1 {state}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nCross-Origin-Embedder-Policy: require-corp\r\nCross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Resource-Policy: same-origin\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    s.write_all(&body)?;
    s.flush()
}

/// いつものブラウザーで開く。
pub fn browse(url: &str) -> io::Result<()> {
    let mut c = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    c.arg(url).spawn().map(drop)
}
