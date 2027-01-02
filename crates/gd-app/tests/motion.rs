//! 動く立ち絵の画面の検査。

mod common;

use common::*;
use eframe::egui::{Key as K, Modifiers, vec2};
use egui_kittest::kittest::Queryable;
use gd_app::{
    commands::Cmd,
    jobs::How,
    motion::{CAST, CHECK, MOVE, OUT, PARTS, Pick, Stage},
};
use gd_core::*;
use gd_export::MotionFormat;

impl Window {
    fn stage(&mut self) -> &mut Stage {
        self.app().stage.as_mut().expect("動く立ち絵の画面が出ていない")
    }
    /// 最新の絵と点検がそろうまで待つ。
    fn settle(&mut self) {
        self.steps(2);
        self.wait("動きの準備", |a| a.stage.as_ref().is_some_and(|s| s.settled()));
    }
    fn motion(&mut self) -> Motion {
        self.doc().screens[0].motion.clone().unwrap()
    }
    fn role(&mut self, name: &str) -> Option<Role> {
        let mut out = None;
        self.doc().screens[0].layers.iter().for_each(|l| {
            l.visit(&mut |l| {
                if l.name == name {
                    out = l.role
                }
            })
        });
        out
    }
}

#[test]
fn the_sample_moves_and_stops() {
    let mut s = start(None);
    s.run(Cmd::MotionSample);
    s.settle();
    assert_eq!((s.stage().step, s.stage().playing), (MOVE, true));
    assert!(s.stage().findings.as_ref().unwrap().is_empty());
    let a = s.stage().shown;
    s.wait("次のコマ", |x| x.stage.as_ref().unwrap().shown != a);
    // 何もしていないので、保存を聞かれない
    assert!(!s.tab().is_modified());
    s.key(Modifiers::NONE, K::Space);
    assert!(!s.stage().playing);
    s.key(Modifiers::NONE, K::Space);
    s.press("止める");
    assert!(!s.stage().playing);
    s.press("喜ぶ");
    assert!(s.stage().playing && matches!(s.stage().pick, Pick::Ready(i) if presets()[i].name == "喜ぶ"));
    // 編集に戻ると、いつもの画面になる
    s.press("編集に戻る");
    assert!(s.app().stage.is_none());
    let id = s.doc().screens[0].layers[6].id;
    s.tab().select(vec![id]);
    s.steps(2);
    s.run(Cmd::Motion);
    s.settle();
    // 動きの画面にない命令を使うと、編集に戻ってから効く
    s.run(Cmd::SelectAll);
    assert!(s.app().stage.is_none() && s.tab().sel.len() > 5);
}

#[test]
fn a_psd_from_sai2_goes_all_the_way() {
    let dir = tempfile::tempdir().unwrap();
    // 見本の人を、sai2で描いたPSDの代わりにする
    let mut d = figure();
    d.screens[0].layers.retain(|l| l.role != Some(Role::Brow));
    d.screens[0].layers.iter_mut().find(|l| l.role == Some(Role::Swing)).unwrap().name = "レイヤー7".into();
    let file = dir.path().join("女の子.psd");
    std::fs::write(&file, gd_export::psd(&d, 0, &test_fonts()).unwrap()).unwrap();
    let mut s = start(None);
    s.run(Cmd::Motion);
    assert!(s.stage().step == 0 && !s.tab().is_modified());
    s.app().read_files(vec![file.clone()], How::Motion);
    s.wait("PSDを分ける", |a| a.stage.as_ref().is_some_and(|s| s.step == PARTS));
    s.settle();
    assert_eq!(s.app().tabs.len(), 2);
    assert_eq!((s.role("前髪"), s.role("瞳"), s.role("後ろ髪"), s.role("閉じた目")), (Some(Role::HairFront), Some(Role::Iris), Some(Role::HairBack), Some(Role::EyeShut)));
    // 名前で分からない物だけを選ぶ
    assert_eq!(s.role("レイヤー7"), None);
    s.h.get_by_label("あと1枚、決まっていません");
    s.h.get_by_label("レイヤー7の役割").click();
    s.steps(4);
    s.h.get_by_label("揺れる飾り").scroll_to_me();
    s.steps(4);
    s.h.get_by_label("揺れる飾り").click();
    s.steps(4);
    assert_eq!(s.role("レイヤー7"), Some(Role::Swing));
    s.h.get_by_label("全部決まっています");
    // 点検：足りない物を知らせ、「ない」と決められる
    s.press("次へ：点検");
    s.settle();
    assert_eq!(s.stage().step, CHECK);
    let roles = |s: &mut Window| s.stage().findings.as_ref().unwrap().iter().filter_map(|f| f.role).collect::<Vec<_>>();
    assert_eq!(roles(&mut s), [Role::Brow]);
    s.press("この絵にはない");
    s.settle();
    assert!(roles(&mut s).is_empty() && s.motion().skip == [Role::Brow]);
    s.key(CTRL, K::Z);
    s.settle();
    assert_eq!(roles(&mut s), [Role::Brow]);
    // sai2で眉を描き足して上書き保存すると、増えたレイヤーにも役割が付く
    let whole = figure();
    std::fs::write(&file, gd_export::psd(&whole, 0, &test_fonts()).unwrap()).unwrap();
    s.wait("描き直しの反映", |a| {
        let mut n = 0;
        a.tabs[1].doc.screens[0].layers.iter().for_each(|l| l.visit(&mut |l| n += (l.role == Some(Role::Brow)) as usize));
        n == 1
    });
    s.settle();
    assert!(!roles(&mut s).contains(&Role::Brow));
}

#[test]
fn making_a_motion_by_hand() {
    let mut s = start(None);
    s.run(Cmd::MotionSample);
    s.settle();
    s.press("新しい動きを作る");
    assert_eq!((s.motion().takes.len(), s.stage().pick), (1, Pick::Own(0)));
    s.settle();
    // 時間の帯の真ん中を押して、つまみを動かすと、姿勢が1つ増える
    let band = s.h.get_by_label("時間の帯").rect();
    s.click_at(band.center());
    let at = s.stage().clock;
    assert!((at - 1.0).abs() < 0.02 && !s.stage().playing, "{at}");
    let dial = s.h.get_by_label("首のかしげ").rect();
    s.drag_at(dial.center(), dial.right_center() - vec2(4.0, 0.0));
    let t = s.motion().takes[0].clone();
    assert!(t.keys.len() == 2 && t.keys[1].pose.tilt > 0.9 && t.keys[0].pose.tilt == 0.0, "{t:?}");
    s.settle();
    assert!(s.stage().shown.unwrap().pose.tilt > 0.9);
    // 置いた姿勢を、右へ動かす
    s.drag_at(band.center() + vec2(0.0, 7.0), band.center() + vec2(band.width() * 0.2, 7.0));
    let t = s.motion().takes[0].clone();
    assert!(t.keys.len() == 2 && t.keys[1].at > 1.3, "{t:?}");
    // 1回ずつ、元に戻せる
    s.key(CTRL, K::Z);
    assert!((s.motion().takes[0].keys[1].at - 1.0).abs() < 0.02);
    s.key(CTRL, K::Z);
    assert_eq!(s.motion().takes[0].keys.len(), 1);
    // 用意した動きを手直しする
    s.press("うなずく");
    s.press("この動きを手直しする");
    let m = s.motion();
    assert!(m.takes.len() == 2 && m.takes[1].name.starts_with("うなずく") && m.takes[1].keys.len() > 1);
    s.press("この動きを消す");
    assert_eq!((s.motion().takes.len(), s.stage().pick), (1, Pick::Ready(0)));
    // 中心のつまみ
    s.press("中心を直すつまみを出す");
    s.settle();
    let j = s.h.get_by_label("首の付け根").rect().center();
    s.drag_at(j, j + vec2(0.0, 40.0));
    let m = s.motion();
    assert!(m.joints.len() == 1 && m.joints[&Joint::Neck][1] > 680.0, "{:?}", m.joints);
    s.settle();
    s.press("自動で決めた場所に戻す");
    assert!(s.motion().joints.is_empty());
}

#[test]
fn exporting_and_the_draft() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(None);
    s.run(Cmd::MotionSample);
    s.settle();
    s.run(Cmd::Export);
    assert_eq!(s.stage().step, OUT);
    let out = dir.path().join("動き");
    s.stage().dir = Some(out.clone());
    s.app().set.for_web = false;
    (s.app().set.motion.percent, s.app().set.motion.fps) = (10, 12);
    s.steps(3);
    s.press("うなずく");
    s.press("ゲーム用（並べた1枚とJSON）");
    assert_eq!(s.app().set.motion.format, MotionFormat::Sheet);
    s.press("2つの動きを書き出す");
    s.wait("書き出し", |a| a.toast.as_ref().is_some_and(|t| t.text.contains("書き出しました")));
    let mut names: Vec<String> = std::fs::read_dir(&out).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["動きの見本_うなずく.json", "動きの見本_うなずく.png", "動きの見本_待機.json", "動きの見本_待機.png"]);
    s.steps(3);
    s.h.get_by_label("上書きして2つの動きを書き出す");
    // 下書き
    s.press("1 準備");
    let psd = dir.path().join("立ち絵.psd");
    s.app().save_draft(psd.clone());
    s.wait("下書き", |a| a.stage.as_ref().unwrap().draft.is_some());
    let p = gd_io::open_psd(&psd).unwrap();
    assert_eq!((p.width, p.height), (2000, 2400));
    // 何も描いていない下書きを読んでも、止まらない
    s.app().read_files(vec![psd], How::Motion);
    s.wait("下書きを読む", |a| a.stage.as_ref().is_some_and(|s| s.step == PARTS));
    s.settle();
}

/// 絵を描くのは別の場所の仕事なので、その場面になるまで待つ
fn expect(s: &mut Window, scene: &str) {
    s.wait(scene, |a| a.stage.as_ref().unwrap().actor.as_ref().is_some_and(|a| a.now().is_some_and(|i| a.script.cues[i].name == scene)));
}
fn pick(s: &mut Window, field: &str, name: &str) {
    s.h.get_by_role_and_label(eframe::egui::Role::ComboBox, field).click();
    s.steps(4);
    s.h.get_all_by_label(name).last().unwrap().click();
    s.steps(4);
}

#[test]
fn scenes_and_faces_are_chosen_and_tried() {
    let mut s = start(None);
    s.open("人", cast());
    s.run(Cmd::Motion);
    s.settle();
    s.stage().go(CAST);
    s.steps(4);
    expect(&mut s, "待機");
    // 待機は、消したり名前を変えたりできない
    assert!(s.h.query_by_label("この場面を消す").is_none());
    s.press("場面 勝ち");
    s.steps(3);
    expect(&mut s, "勝ち");
    assert!(s.motion().cues.is_none() && s.motion().feels.is_none());
    // 場面に表情を付けると、その場で絵が変わる
    let id = s.doc().screens[0].id;
    let smile = s.doc().feels(id)[1].pick[0];
    assert!(!s.stage().worn.contains(&smile));
    pick(&mut s, "表情", "笑顔");
    assert_eq!(s.motion().cues.unwrap()[8].feel, "笑顔");
    s.wait("笑顔", move |a| a.stage.as_ref().unwrap().worn.contains(&smile));
    // 表情の名前を変えると、場面も付いてくる
    s.press("表情 笑顔");
    s.steps(3);
    s.h.get(egui_kittest::kittest::By::new().role(eframe::egui::Role::TextInput).value("笑顔")).click();
    s.steps(2);
    s.key(CTRL, K::A);
    s.h.event(eframe::egui::Event::Text("にっこり".into()));
    s.steps(2);
    s.key(Modifiers::NONE, K::Enter);
    s.steps(3);
    let m = s.motion();
    assert_eq!((m.feels.unwrap()[1].name.as_str(), m.cues.as_ref().unwrap()[8].feel.as_str()), ("にっこり", "にっこり"));
    // 消すと、場面は「変えない」に戻る
    s.press("この表情を消す");
    let m = s.motion();
    assert!(m.feels.unwrap().len() == 1 && m.cues.unwrap()[8].feel.is_empty());
    s.key(CTRL, K::Z);
    assert_eq!(s.motion().feels.unwrap().len(), 2);
    s.press("自動で作り直す");
    assert!(s.motion().feels.is_none());
    // 場面を足して、消して、表を戻す
    s.press("場面を足す");
    assert_eq!(s.motion().cues.unwrap()[12].name, "新しい場面");
    s.steps(3);
    expect(&mut s, "新しい場面");
    s.press("この場面を消す");
    assert_eq!(s.motion().cues.unwrap().len(), 12);
    s.press("最初の表に戻す");
    assert!(s.motion().cues.is_none());
    // 試すだけの物は、作品に残らない
    let n = s.doc().clone();
    s.stage().mood = -1.0;
    s.press("せりふを話す");
    pick(&mut s, "リボン", "青");
    s.settle();
    assert!(s.stage().wear.len() == 1 && *s.doc() == n);
    // ほかの手順では、ふだんの姿に戻る
    s.stage().go(MOVE);
    s.steps(4);
    let id = n.screens[0].id;
    let plain: Worn = n.switches(id).iter().map(|w| (w.id, w.now)).collect();
    s.wait("ふだんの姿", move |a| a.stage.as_ref().unwrap().worn == plain);
}

#[test]
fn renamed_and_removed_motions_are_followed_by_scenes() {
    let mut d = figure();
    let id = d.screens[0].id;
    let take = |n: &str| Take { name: n.into(), ..presets().remove(0) };
    let m = d.screens[0].motion.get_or_insert_default();
    m.takes = vec![take("決めポーズ"), take("別の動き")];
    let mut list = cues();
    list[8].take = "決めポーズ".into();
    m.cues = Some(list);
    gd_app::cast::rename_take(&mut d, id, 0, "勝ち名乗り");
    assert_eq!((d.cues(id)[8].take.as_str(), d.script(id).takes[12].name.as_str()), ("勝ち名乗り", "勝ち名乗り"));
    // もうある名前には、数字を付ける
    gd_app::cast::rename_take(&mut d, id, 0, "喜ぶ");
    assert_eq!(d.cues(id)[8].take, "喜ぶ2");
    gd_app::cast::drop_take(&mut d, id, 0);
    assert_eq!((d.cues(id)[8].take.as_str(), d.script(id).takes.len()), ("待機", 13));
}

/// 手順書の通りに、`*`を付けたフォルダで描いたPSDは、そのまま表情と服の切り替えになる。
#[test]
fn a_psd_with_marked_folders_gets_faces() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = cast();
    d.screens[0].layers.iter_mut().for_each(|l| {
        if let Content::Folder(f) = &mut l.content {
            f.one = false;
            f.children.iter_mut().for_each(|c| c.name = format!("*{}", c.name));
        }
    });
    let file = dir.path().join("人.psd");
    std::fs::write(&file, gd_export::psd(&d, 0, &common::test_fonts()).unwrap()).unwrap();
    let mut s = start(None);
    s.run(Cmd::Motion);
    s.app().read_files(vec![file], How::Motion);
    s.wait("PSDを分ける", |a| a.stage.as_ref().is_some_and(|s| s.step == PARTS));
    s.settle();
    let id = s.tab().screen;
    let names: Vec<String> = s.doc().feels(id).into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["ふつう", "笑顔"]);
    let switches = s.doc().switches(id);
    assert!(switches.iter().any(|w| w.face && w.options.len() == 2) && switches.iter().any(|w| !w.face && w.options.len() == 2), "{switches:?}");
}

fn get(url: &str, path: &str, host: &str) -> (String, Vec<u8>) {
    use std::io::{Read, Write};
    let at = url.trim_start_matches("http://").trim_end_matches('/');
    let mut c = std::net::TcpStream::connect(at).unwrap();
    write!(c, "GET {path} HTTP/1.1\r\nHost: {}\r\n\r\n", if host.is_empty() { at } else { host }).unwrap();
    let mut b = vec![];
    let _ = c.read_to_end(&mut b);
    let i = b.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    (String::from_utf8_lossy(&b[..i]).into_owned(), b[i + 4..].to_vec())
}

#[test]
fn a_figure_for_the_web_is_written_and_tried() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("secret.txt"), "x").unwrap();
    let mut s = start(None);
    s.app().browse = |_| Ok(());
    s.open("人", cast());
    s.run(Cmd::Motion);
    s.settle();
    s.run(Cmd::Export);
    assert_eq!((s.stage().step, s.app().set.for_web), (OUT, true));
    s.stage().dir = Some(dir.path().into());
    s.app().set.web.percent = 30;
    s.wait("目安", |a| a.stage.as_ref().unwrap().guess.as_ref().is_some_and(|g| g.0.percent == 30));
    let id = s.doc().screens[0].id;
    s.app().tabs[0].edit("", None, |d| d.screen_mut(id).unwrap().motion.as_mut().unwrap().folder = "mina".into());
    s.steps(3);
    s.press("Webのゲーム用に書き出す");
    s.wait("書き出し", |a| a.stage.as_ref().unwrap().web_done.is_some());
    let out = dir.path().join("mina");
    assert!(out.join("figure.js").is_file() && out.join("LiveFigure.vue").is_file());
    s.steps(3);
    s.h.get_by_label("上書きして書き出す");
    // ブラウザーで試す
    s.app().try_web(&out);
    let url = s.app().serving.as_ref().unwrap().url();
    let (head, body) = get(&url, "/", "");
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("require-corp") && String::from_utf8(body).unwrap().contains("mina"));
    assert_eq!(get(&url, "/figure.wasm?1", "").1, gd_export::FIGURE_WASM);
    // 書き出した物のほかは、渡さない
    for p in ["/../secret.txt", "/%2e%2e/secret.txt", "/secret.txt", "//etc/passwd", "/figure.json/../../secret.txt"] {
        assert!(get(&url, p, "").0.starts_with("HTTP/1.1 404"), "{p}");
    }
    assert!(get(&url, "/", "evil.example").0.starts_with("HTTP/1.1 404"));
    // 同じ物なら、同じ場所のまま。替えると、前の配信は止まる
    s.app().try_web(&out);
    assert_eq!(s.app().serving.as_ref().unwrap().url(), url);
    s.app().serving = None;
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(std::net::TcpStream::connect(url.trim_start_matches("http://").trim_end_matches('/')).is_err());
}

#[test]
fn the_sheet_for_sai2_is_the_same_everywhere() {
    use gd_app::paper::Paper;
    for goal in [Goal::Face, Goal::Bust] {
        let p = Paper { goal, size: (2000, 2400) };
        let (text, html) = (p.text(), p.html());
        for w in ["2000×2400px", "前髪", "*笑顔", "隠れる所"] {
            assert!(text.contains(w) && html.contains(w), "{w}");
        }
        assert_eq!(text.contains("｜腕｜"), goal == Goal::Bust);
        // 図に書いた名前は、本当に役割が決まる
        for n in ["眉", "上まつ毛", "瞳", "白目", "開いた口", "閉じた口", "閉じた目"] {
            assert!(text.contains(n) && Role::guess(n).is_some_and(|r| r.name() == n), "{n}");
        }
    }
    // 下書きを保存すると気付く。勝手に先へは進まない
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(None);
    s.run(Cmd::Motion);
    s.steps(3);
    s.press("sai2で描く手順書を見る");
    s.steps(3);
    s.h.get_by_label("3. 描く順番");
    s.press("閉じる");
    let psd = dir.path().join("人.psd");
    s.app().save_draft(psd.clone());
    s.wait("下書き", |a| a.stage.as_ref().unwrap().draft.is_some());
    s.steps(70);
    assert!(!s.stage().drawn);
    let f = std::fs::File::options().write(true).open(&psd).unwrap();
    f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(9)).unwrap();
    drop(f);
    s.wait("気付く", |a| a.stage.as_ref().unwrap().drawn);
    assert_eq!(s.stage().step, 0);
}

#[test]
fn saved_work_keeps_the_motion() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(None);
    s.run(Cmd::MotionSample);
    s.settle();
    s.press("この動きを手直しする");
    let want = s.motion();
    let file = dir.path().join("a.gda");
    s.app().save(0, Some(file.clone()));
    s.app().jobs.flush();
    s.wait("保存", |a| a.jobs.saving == 0);
    let d = gd_io::load(&file).unwrap().document;
    assert_eq!(d.screens[0].motion.as_ref(), Some(&want));
    assert_eq!(d.screens[0].layers.iter().map(|l| l.role).collect::<Vec<_>>(), figure().screens[0].layers.iter().map(|l| l.role).collect::<Vec<_>>());
    // 別の作品に切り替えても、戻ると続きから
    s.open("別", page(vec![]));
    assert!(!s.app().stage_on());
    s.run(Cmd::PrevTab);
    assert!(s.app().stage_on());
    s.settle();
    s.key(Modifiers::NONE, K::Delete);
    assert_eq!(s.doc().screens[0].layers.len(), figure().screens[0].layers.len());
}

#[test]
#[ignore = "速さを測る"]
fn speed_of_the_page() {
    // 8枚の大きな絵のレイヤーを足した、重めの作品
    let mut d = figure();
    for i in 0..8u8 {
        let a = d.new_id();
        let px: Vec<u8> = (0..2000 * 2400).flat_map(|n| [(n % 251) as u8, i * 20, 90, if n % 2000 < 900 { 255 } else { 0 }]).collect();
        d.assets.insert(
            a,
            std::sync::Arc::new(Asset { name: "絵".into(), width: 2000, height: 2400, cut: None, warp: None, origin: [0, 0], source: None, pixels: std::sync::Arc::new(px) }),
        );
        let id = d.new_id();
        let mut l = Layer::new(id, Content::Image { asset: a, nine: None });
        (l.role, l.name) = (Some(Role::HairBack), format!("髪{i}"));
        d.screens[0].layers.insert(0, l);
    }
    let mut s = start(None);
    s.open("重い", d);
    let time = |s: &mut Window, what: &str| {
        s.steps(10);
        let t = std::time::Instant::now();
        s.steps(60);
        println!("{what} {:.1?}", t.elapsed() / 60);
    };
    time(&mut s, "編集の画面");
    s.run(Cmd::Motion);
    let t = std::time::Instant::now();
    s.settle();
    println!("準備と点検 {:.1?}", t.elapsed());
    for step in [PARTS, CHECK, MOVE, CAST, OUT] {
        s.stage().go(step);
        time(&mut s, &format!("{}番目", step + 1));
    }
}
