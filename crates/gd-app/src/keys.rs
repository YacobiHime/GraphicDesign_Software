//! キー操作の割り当て。標準・sai2寄せ・Photoshop寄せから選び、その上で1つずつ変えられる。

use std::collections::BTreeMap;

use eframe::egui::{Align2, Color32, Context, Event, Key, Modifiers, RichText, ScrollArea, Sense, Stroke as Pen, StrokeKind, TextEdit, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};

use crate::{
    App,
    commands::{self, COMMANDS, Cmd, Info, MENUS},
    state::Tool,
    theme::{bold, font, pal},
    widgets::{button, dialog, note, seg},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Base {
    #[default]
    Standard,
    Sai,
    Photoshop,
}
impl Base {
    pub const ALL: [Base; 3] = [Base::Standard, Base::Sai, Base::Photoshop];
    /// 標準と違う所。
    #[rustfmt::skip]
    fn differs(self) -> &'static [(Cmd, &'static str)] {
        match self {
            Base::Standard => &[],
            // Nは鉛筆、Vは筆、Cは水彩筆、Bはエアブラシ、Aは選択ペン
            Base::Sai => &[
                (Cmd::Tool(Tool::Brush), ""),
                (Cmd::Hard, "N V C"),
                (Cmd::Soft, "B"),
                (Cmd::Tool(Tool::Region), "A"),
                (Cmd::Tool(Tool::Select), "M"),
                (Cmd::Tool(Tool::Screen), "Shift+A"),
                (Cmd::Actual, "Ctrl+Shift+0 Ctrl+1"),
                (Cmd::HidePanels, "Tab Shift+Tab F11"),
            ],
            Base::Photoshop => &[
                (Cmd::Tool(Tool::Brush), "B"),
                (Cmd::Tool(Tool::Region), "M L"),
                (Cmd::Tool(Tool::Screen), "Shift+V"),
                (Cmd::Tool(Tool::Hand), "H"),
                (Cmd::FlipView, "Shift+H"),
                (Cmd::Redo, "Ctrl+Shift+Z Ctrl+Y"),
                (Cmd::Visible, "Ctrl+,"),
                (Cmd::Lock, "Ctrl+/"),
                (Cmd::Export, "Ctrl+Alt+Shift+W"),
                (Cmd::Find, "Ctrl+F"),
                (Cmd::Settings, "Ctrl+K"),
                (Cmd::Keys, "F1 Ctrl+Alt+Shift+K"),
            ],
        }
    }
    fn about(self) -> &'static str {
        match self {
            Base::Standard => "表示と描画はsai2、道具はPhotoshop・Illustratorに合わせた割り当てです。",
            Base::Sai => "N・V・Cがくっきりしたブラシ、Bがふんわりしたブラシ、Aが範囲選択になります。「選択」はMです。",
            Base::Photoshop => "Hが表示移動、Lも範囲選択、Ctrl+Fが機能を探す、Ctrl+Kが設定になります。左右反転はShift+Hです。",
        }
    }
}

/// 使う人が選んだ割り当て。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    pub base: Base,
    /// 1つずつ変えた物。命令の名前と、空白で区切ったキー。空ならキーなし
    own: BTreeMap<String, String>,
}

fn id(c: Cmd) -> String {
    format!("{c:?}")
}
/// その時々で役目が変わるなど、変えられない物。
fn fixed(c: Cmd) -> bool {
    matches!(c, Cmd::EditText | Cmd::EnterPart | Cmd::LeavePart | Cmd::Delete | Cmd::Cut | Cmd::Copy | Cmd::Paste)
}

/// 「Ctrl+Shift+E」の形の名前。
pub fn name(key: Key, m: Modifiers) -> String {
    let ctrl = m.command || m.ctrl;
    // キーボードの種類で「+」の場所が違うので、近いキーも同じに扱う
    if ctrl && !m.alt {
        match key {
            Key::Plus | Key::Equals | Key::Semicolon => return "Ctrl++".into(),
            Key::Minus => return "Ctrl+-".into(),
            _ => {}
        }
    }
    let k = match key {
        Key::OpenBracket | Key::OpenCurlyBracket => "[",
        Key::CloseBracket | Key::CloseCurlyBracket => "]",
        Key::Backspace => "Delete",
        Key::Minus => "-",
        k => k.symbol_or_name(),
    };
    format!("{}{k}", held(m))
}
fn held(m: Modifiers) -> String {
    [(m.command || m.ctrl, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+")].iter().filter(|(on, _)| *on).map(|(_, s)| *s).collect()
}

/// 割り当てられないキーなら、その理由。
fn refuse(key: Key, m: Modifiers) -> Option<&'static str> {
    let ctrl = m.command || m.ctrl;
    let plain = !ctrl && !m.alt;
    match key {
        Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown => Some("矢印キーは、選んだものを1pxずつ動かすのに使います"),
        Key::Enter | Key::Delete | Key::Backspace | Key::Escape => Some("このキーは、場面ごとに別の役目があるので変えられません"),
        Key::Space => Some("スペースは、押している間だけ表示を動かすのに使います"),
        Key::OpenBracket | Key::CloseBracket if plain => Some("[ と ] は、ブラシの大きさに使います"),
        Key::Num0 | Key::Num1 | Key::Num2 | Key::Num3 | Key::Num4 | Key::Num5 | Key::Num6 | Key::Num7 | Key::Num8 | Key::Num9 if plain => {
            Some("数字キーは、ブラシの濃さに使います")
        }
        Key::F4 if m.alt => Some("Alt+F4は、Windowsがソフトを終わらせるのに使います"),
        _ => None,
    }
}

impl Keys {
    fn preset(&self, i: &Info) -> &'static str {
        self.base.differs().iter().find(|(c, _)| *c == i.cmd).map_or(i.key, |(_, k)| k)
    }
    /// その命令のキー。何もなければ空。
    pub fn of(&self, c: Cmd) -> Vec<&str> {
        if let Some(k) = self.own.get(&id(c)) {
            return k.split(' ').filter(|k| !k.is_empty()).collect();
        }
        let Some(i) = commands::info(c) else { return vec![] };
        // 別の命令に付け替えたキーは、元の命令からは外れる
        let taken = |k: &str| self.own.values().any(|v| v.split(' ').any(|v| v == k));
        self.preset(i).split(' ').filter(|k| !k.is_empty() && (fixed(c) || !taken(k))).collect()
    }
    /// 画面に出す時の名前。いくつもある時は最初の物。
    pub fn show(&self, c: Cmd) -> &str {
        self.of(c).first().copied().unwrap_or("")
    }
    pub fn find(&self, key: Key, m: Modifiers) -> Option<Cmd> {
        let n = name(key, m);
        COMMANDS.iter().find(|i| self.of(i.cmd).contains(&n.as_str())).map(|i| i.cmd)
    }
    pub fn is_own(&self, c: Cmd) -> bool {
        self.own.contains_key(&id(c))
    }
    /// キーを付け替える。空ならキーなしにする。返すのは、そのキーを使えなくなった命令。
    pub fn set(&mut self, c: Cmd, key: &str) -> Option<Cmd> {
        let lost = COMMANDS.iter().map(|i| i.cmd).find(|&o| o != c && !key.is_empty() && self.of(o).contains(&key));
        self.take(key);
        self.own.insert(id(c), key.into());
        // 元の割り当てと同じになったなら、変えていないことにする
        if commands::info(c).is_some_and(|i| self.preset(i) == key) {
            self.own.remove(&id(c));
        }
        lost
    }
    /// 1つだけ、選んだ割り当てに戻す。
    pub fn reset(&mut self, c: Cmd) {
        self.own.remove(&id(c));
        let keys = commands::info(c).map_or("", |i| self.preset(i));
        keys.split(' ').for_each(|k| self.take(k));
    }
    pub fn reset_all(&mut self) {
        self.own.clear();
    }
    /// 変えた物の中から、そのキーを取り上げる。
    fn take(&mut self, key: &str) {
        for v in self.own.values_mut().filter(|_| !key.is_empty()) {
            *v = v.split(' ').filter(|k| *k != key).collect::<Vec<_>>().join(" ");
        }
    }
}

/// キー操作の窓の状態。
#[derive(Default)]
pub struct KeysState {
    query: String,
    /// 新しいキーを待っている命令
    pub wait: Option<Cmd>,
    said: String,
}

impl App {
    pub fn keys_dialog(&mut self, ctx: &Context, k: &mut KeysState) -> bool {
        self.catch(ctx, k);
        !dialog(ctx, "キー操作の一覧と変更", vec2(800.0, 700.0), |ui| {
            eframe::egui::Frame::new().inner_margin(eframe::egui::Margin { left: 18, right: 18, top: 12, bottom: 14 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    self.base_choice(ui);
                    ui.add_space(10.0);
                    ui.add_enabled_ui(!self.set.keys.own.is_empty(), |ui| {
                        if button(ui, "変えたキーを全部戻す").clicked() {
                            self.set.keys.reset_all();
                            (k.wait, k.said) = (None, "全部のキーを元に戻しました".into());
                        }
                    });
                });
                note(ui, self.set.keys.base.about());
                ui.add_space(4.0);
                let h = ui.available_height().min(ctx.content_rect().height() - 210.0).max(200.0) - 26.0;
                let wide = ui.available_width();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    ui.vertical(|ui| {
                        ui.set_width(wide * 0.46);
                        ScrollArea::vertical().id_salt("fixed keys").max_height(h).auto_shrink([false, true]).show(ui, |ui| {
                            ui.set_max_width(ui.available_width() - 12.0);
                            mouse(ui);
                        });
                    });
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.add(TextEdit::singleline(&mut k.query).align(Align2::LEFT_CENTER).hint_text("例：フチ、保存、Ctrl+G").desired_width(f32::INFINITY));
                        ui.add_space(4.0);
                        ScrollArea::vertical().id_salt("keys").max_height(h - 34.0).auto_shrink([false, true]).show(ui, |ui| {
                            ui.set_max_width(ui.available_width() - 12.0);
                            self.key_list(ui, k);
                        });
                    });
                });
                ui.add_space(4.0);
                if k.said.is_empty() {
                    note(ui, "右のキーを押してから、使いたいキーを押すと変えられます。");
                } else {
                    ui.label(&k.said);
                }
            });
        })
    }

    /// 割り当ての選択。設定の窓と共通。
    pub fn base_choice(&mut self, ui: &mut Ui) {
        let k = &mut self.set.keys;
        if let Some(n) = seg(ui, &[("標準", "標準の割り当て"), ("sai2寄せ", ""), ("Photoshop寄せ", "")], k.base as usize, None) {
            k.base = Base::ALL[n];
        }
    }

    /// 待っている間に押されたキーを受け取る。
    fn catch(&mut self, ctx: &Context, k: &mut KeysState) {
        let Some(c) = k.wait else { return };
        let mut got = None;
        // 窓を閉じたり、探す欄に入ったりしないよう、押したことは取り除く
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                Event::Key { key, pressed: true, modifiers, repeat, .. } => {
                    if !repeat {
                        got.get_or_insert(Ok((*key, *modifiers)));
                    }
                    false
                }
                Event::Cut | Event::Copy | Event::Paste(_) | Event::PasteImage(_) => {
                    got.get_or_insert(Err("切り取り・コピー・貼り付けのキーは変えられません"));
                    false
                }
                Event::Text(_) | Event::Key { .. } => false,
                _ => true,
            })
        });
        let title = |c| commands::info(c).map_or("", |i| i.name);
        match got {
            None => {}
            Some(Ok((Key::Escape, m))) if !m.any() => (k.wait, k.said) = (None, "変えずにやめました".into()),
            Some(Err(why)) => k.said = why.into(),
            Some(Ok((key, m))) => {
                if let Some(why) = refuse(key, m) {
                    return k.said = why.into();
                }
                let n = name(key, m);
                let lost = self.set.keys.set(c, &n).map(|o| format!("（「{}」のキーではなくなりました）", title(o))).unwrap_or_default();
                (k.wait, k.said) = (None, format!("「{}」を {n} にしました{lost}", title(c)));
            }
        }
    }

    fn key_list(&mut self, ui: &mut Ui, k: &mut KeysState) {
        let mut shown = vec![];
        let tools: Vec<Cmd> = COMMANDS.iter().map(|i| i.cmd).filter(|c| matches!(c, Cmd::Tool(_) | Cmd::Hard | Cmd::Soft)).collect();
        let menus = MENUS.iter().map(|(n, l)| (*n, l.iter().flatten().copied().collect()));
        let rest = COMMANDS.iter().map(|i| i.cmd).collect();
        let q = commands::fold(&k.query);
        for (title, list) in std::iter::once(("道具", tools)).chain(menus).chain([("そのほか", rest)]) {
            let list: Vec<&Info> = list
                .into_iter()
                .filter(|c| !shown.contains(c))
                .filter_map(commands::info)
                .filter(|i| q.is_empty() || commands::fold(&format!("{} {} {}", i.name, i.words, self.set.keys.of(i.cmd).join(" "))).contains(&q))
                .collect();
            if list.is_empty() {
                continue;
            }
            ui.label(RichText::new(title).font(bold(13.5)));
            for i in list {
                shown.push(i.cmd);
                self.key_row(ui, i, k);
            }
            ui.add_space(10.0);
        }
        if shown.is_empty() {
            note(ui, "見つかりませんでした。別の言葉で試してください。");
        }
    }

    fn key_row(&mut self, ui: &mut Ui, i: &Info, k: &mut KeysState) {
        let c = pal(ui);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 27.0), Sense::hover());
        let keys = &mut self.set.keys;
        let waiting = k.wait == Some(i.cmd);
        let text = if waiting {
            let h = held(ui.input(|i| i.modifiers));
            if h.is_empty() { "キーを押す…".into() } else { format!("{h}…") }
        } else {
            keys.of(i.cmd).join("／")
        };
        let chip = eframe::egui::Rect::from_min_max(pos2(r.right() - 132.0, r.top() + 2.0), r.max - vec2(0.0, 2.0));
        let mut end = chip.left();
        if waiting {
            for (n, s) in [("戻す", "元の割り当てに戻す"), ("なし", "キーをなくす")] {
                let at = eframe::egui::Rect::from_min_size(pos2(end - 46.0, chip.top()), vec2(42.0, chip.height()));
                end = at.left();
                if ui.put(at, eframe::egui::Button::new(RichText::new(n).font(font(12.0)))).on_hover_text(s).clicked() {
                    if n == "なし" {
                        keys.set(i.cmd, "");
                    } else {
                        keys.reset(i.cmd);
                    }
                    k.said = format!("「{}」のキーを{}", i.name, if n == "なし" { "なくしました" } else { "元に戻しました" });
                    k.wait = None;
                }
            }
        }
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r.with_max_x(end - 6.0)));
        p.text(r.left_center(), Align2::LEFT_CENTER, i.name, font(13.0), c.ink);
        if fixed(i.cmd) {
            ui.painter().text(chip.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, text, font(12.5), c.sub);
            return;
        }
        let res = ui.interact(chip, ui.scope_id().with(("key", i.name)), Sense::click());
        res.widget_info(|| eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Button, true, format!("{}のキー", i.name)));
        let (bg, ink, edge) = match () {
            _ if waiting => (c.accbg, c.accink, c.acc),
            _ if res.hovered() => (c.hover, c.ink, c.acc),
            _ => (Color32::TRANSPARENT, if keys.is_own(i.cmd) { c.ink } else { c.sub }, c.line),
        };
        ui.painter().rect(chip, 4.0, bg, Pen::new(1.0, edge), StrokeKind::Inside);
        let f = if keys.is_own(i.cmd) && !waiting { bold(12.5) } else { font(12.5) };
        ui.painter().with_clip_rect(chip.intersect(ui.clip_rect())).text(chip.center(), Align2::CENTER_CENTER, text, f, ink);
        if res.clicked() {
            k.wait = (!waiting).then_some(i.cmd);
            k.said = if waiting { String::new() } else { format!("「{}」に使いたいキーを押してください。Escでやめます", i.name) };
            ui.memory_mut(|m| m.stop_text_input());
        }
    }
}

/// 割り当てを変えられない、マウスとペンの操作。
fn mouse(ui: &mut Ui) {
    #[rustfmt::skip]
    let groups: [(&str, &[(&str, &str)]); 4] = [
        ("表示（sai2と同じ）", &[("表示を動かす", "スペース＋ドラッグ"), ("表示を回す", "Alt＋スペース＋ドラッグ"), ("拡大・縮小", "ホイール"), ("拡大（クリック）", "Ctrl＋スペース＋クリック"), ("横に動かす", "Shift＋ホイール")]),
        ("マウスとペン", &[("どの道具でも動かす", "Ctrl＋ドラッグ"), ("選んで動かす", "Ctrl＋Shift＋ドラッグ"), ("複製しながら動かす", "Alt＋ドラッグ"), ("まっすぐ動かす", "Shift＋ドラッグ"), ("ぴったり合わせない", "動かしている間にCtrl"), ("一緒に選ぶ", "Shift＋クリック"), ("色を取る（描く道具）", "右クリック／Alt＋クリック"), ("1pxずつ動かす", "矢印キー（Shiftで10px）")]),
        ("描く道具", &[("ブラシ・消しゴムの大きさ", "[ と ]／Ctrl＋Alt＋ドラッグ"), ("濃さ", "数字キー（5で50%、0で100%）"), ("真っすぐつなぐ", "Shift＋クリック"), ("囲んだ所を消す", "範囲選択の間にDelete"), ("ペン：描き終わる", "Enter／最後の点をクリック"), ("ペン：1つ戻す", "Backspace"), ("ペン：角と曲線の切り替え", "点をAlt＋クリック")]),
        ("文字を打っている時", &[("終わる", "Esc／Ctrl+Enter"), ("改行", "Enter"), ("全部を選ぶ", "Ctrl+A")]),
    ];
    for (t, list) in groups {
        ui.label(RichText::new(t).font(bold(13.5)));
        for (a, b) in list {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 23.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, a, font(13.0), pal(ui).ink);
            ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, b, font(12.5), pal(ui).sub);
        }
        ui.add_space(12.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers::NONE;
    fn with(base: Base) -> Keys {
        Keys { base, ..Default::default() }
    }

    #[test]
    fn every_preset_gives_each_key_to_one_command() {
        for b in Base::ALL {
            let k = with(b);
            let mut seen: BTreeMap<String, Cmd> = BTreeMap::new();
            // Enterは、選んだ物で役目が変わる
            for i in COMMANDS.iter().filter(|i| i.key != "Enter") {
                for n in k.of(i.cmd) {
                    let old = seen.insert(n.into(), i.cmd);
                    assert!(old.is_none(), "{b:?}：{n}が{old:?}と{:?}にある", i.cmd);
                }
            }
            for (c, _) in b.differs() {
                assert!(commands::info(*c).is_some(), "{c:?}は一覧にない");
            }
        }
    }

    #[test]
    fn a_key_moves_to_the_new_command() {
        let mut k = Keys::default();
        assert_eq!(k.find(Key::N, NONE), Some(Cmd::Tool(Tool::Brush)));
        assert_eq!(k.set(Cmd::Tool(Tool::Text), "N"), Some(Cmd::Tool(Tool::Brush)));
        assert_eq!((k.find(Key::N, NONE), k.find(Key::T, NONE), k.show(Cmd::Tool(Tool::Brush))), (Some(Cmd::Tool(Tool::Text)), None, "B"));
        // 変えた物どうしでも、1つのキーは1つの命令だけ
        assert_eq!(k.set(Cmd::Fit, "N"), Some(Cmd::Tool(Tool::Text)));
        assert_eq!((k.show(Cmd::Tool(Tool::Text)), k.find(Key::N, NONE)), ("", Some(Cmd::Fit)));
        // 戻すと、別の命令に渡したキーも返ってくる
        k.reset(Cmd::Tool(Tool::Brush));
        assert_eq!((k.find(Key::N, NONE), k.show(Cmd::Fit)), (Some(Cmd::Tool(Tool::Brush)), ""));
        k.set(Cmd::Fit, "Ctrl+0");
        assert!(!k.is_own(Cmd::Fit));
        k.set(Cmd::Undo, "");
        assert_eq!(k.find(Key::Z, Modifiers::COMMAND), None);
        k.reset_all();
        assert_eq!(k, Keys::default());
    }

    #[test]
    fn names_do_not_depend_on_the_keyboard() {
        for key in [Key::Plus, Key::Equals, Key::Semicolon] {
            assert_eq!(Keys::default().find(key, Modifiers::COMMAND), Some(Cmd::ZoomIn));
            assert_eq!(Keys::default().find(key, Modifiers::COMMAND | Modifiers::SHIFT), Some(Cmd::ZoomIn));
        }
        assert_eq!(Keys::default().find(Key::Minus, Modifiers::COMMAND), Some(Cmd::ZoomOut));
        assert_eq!(Keys::default().find(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT), Some(Cmd::Redo));
        assert_eq!(Keys::default().find(Key::CloseCurlyBracket, Modifiers::COMMAND | Modifiers::SHIFT), Some(Cmd::Front));
        assert_eq!(name(Key::Minus, Modifiers::ALT), "Alt+-");
    }

    #[test]
    fn old_and_newer_settings_can_be_read() {
        let k: Keys = serde_json::from_str(r#"{"own":{"まだない命令":"Q","Fit":"F"}}"#).unwrap();
        assert_eq!((k.find(Key::F, NONE), k.find(Key::Q, NONE)), (Some(Cmd::Fit), None));
        let s = serde_json::to_string(&with(Base::Sai)).unwrap();
        assert_eq!(serde_json::from_str::<Keys>(&s).unwrap(), with(Base::Sai));
    }
}
