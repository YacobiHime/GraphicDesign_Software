//! キャンバスの上で、文字を直接書き換える。
//!
//! 打った文字はすぐ作品に入り、縁取りなどが付いたまま見える。日本語入力の変換中の文字も同じ。

use std::ops::Range;

use eframe::egui::{Event, ImeEvent, Key, Modifiers};
use gd_core::{Content, Document, Id, Mark, Text};
use gd_text::{Fonts, Layout, layout};
use unicode_segmentation::UnicodeSegmentation;

pub struct TextEditing {
    pub id: Id,
    /// 書き換える前の作品。やめた時と、元に戻す時に使う
    pub before: Document,
    /// 新しく置いた文字か。空のまま終えたら、なかったことにする
    pub fresh: bool,
    /// 打ち終えたら、部品の外へ出てその部品を選ぶ。ボタンを作った直後に使う
    pub leave: bool,
    pub caret: usize,
    /// 選択の反対側の端
    pub anchor: usize,
    /// 変換中の文字の範囲
    pub preedit: Option<Range<usize>>,
    /// 変換中の文字のうち、今選んでいる文節
    pub clause: Option<Range<usize>>,
    /// 変換中だった文字の見た目。確定した文字が受け継ぐ
    pub look: Option<Mark>,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
    /// 最後に動いた時刻。動かした直後はカーソルを点滅させない
    pub touched: f64,
}

/// 続けて何をするか
#[derive(PartialEq, Debug)]
pub enum Next {
    Stay,
    /// 終わる
    Done,
    Copy(String),
}

impl TextEditing {
    pub fn new(id: Id, before: Document, fresh: bool, len: usize) -> Self {
        TextEditing { id, before, fresh, leave: false, caret: len, anchor: 0, preedit: None, clause: None, look: None, undo: vec![], redo: vec![], touched: 0.0 }
    }
    pub fn range(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    fn remember(&mut self, text: &str) {
        self.undo.push((text.to_owned(), self.caret));
        self.redo.clear();
    }
    /// 選んだ範囲（なければカーソルの位置）を`s`に置き換える。
    fn replace(&mut self, t: &mut String, range: Range<usize>, s: &str) {
        self.remember(t);
        t.replace_range(range.clone(), s);
        self.caret = range.start + s.len();
        self.anchor = self.caret;
    }
    fn drop_preedit(&mut self, t: &mut String) {
        self.clause = None;
        if let Some(r) = self.preedit.take() {
            t.replace_range(r.clone(), "");
            (self.caret, self.anchor) = (r.start, r.start);
        }
    }
    fn go(&mut self, to: usize, extend: bool) {
        self.caret = to;
        if !extend {
            self.anchor = to;
        }
    }

    pub fn event(&mut self, e: &Event, t: &mut Text, fonts: &Fonts) -> Next {
        match e {
            Event::Ime(ImeEvent::Preedit { text, active_range_chars }) => {
                self.drop_preedit(&mut t.text);
                if text.is_empty() {
                    return Next::Stay;
                }
                // 選んでいた文字は、変換を始めた時に消える
                if !self.range().is_empty() {
                    self.replace(&mut t.text, self.range(), "");
                }
                let at = self.caret;
                t.text.insert_str(at, text);
                self.preedit = Some(at..at + text.len());
                let byte = |n: usize| at + text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
                self.clause = active_range_chars.as_ref().map(|r| byte(r.start)..byte(r.end)).filter(|r| !r.is_empty());
                self.caret = active_range_chars.as_ref().map_or(at + text.len(), |r| byte(r.end));
                self.anchor = self.caret;
            }
            Event::Ime(ImeEvent::Commit(s)) => {
                self.drop_preedit(&mut t.text);
                if !s.is_empty() {
                    self.replace(&mut t.text, self.range(), s);
                }
            }
            Event::Ime(ImeEvent::DeleteSurrounding { before_chars, after_chars }) => {
                let from = t.text[..self.caret].char_indices().rev().nth(before_chars.saturating_sub(1)).map_or(0, |(i, _)| i);
                let from = if *before_chars == 0 { self.caret } else { from };
                let to = t.text[self.caret..].char_indices().nth(*after_chars).map_or(t.text.len(), |(i, _)| self.caret + i);
                self.replace(&mut t.text, from..to, "");
            }
            Event::Text(s) | Event::Paste(s) if self.preedit.is_none() => {
                let s: String = s.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || !c.is_control()).collect();
                if !s.is_empty() {
                    self.replace(&mut t.text, self.range(), &s);
                }
            }
            Event::Copy if !self.range().is_empty() => return Next::Copy(t.text[self.range()].to_owned()),
            Event::Cut if !self.range().is_empty() => {
                let s = t.text[self.range()].to_owned();
                self.replace(&mut t.text, self.range(), "");
                return Next::Copy(s);
            }
            // 変換中のキーは、日本語入力の側が使う
            Event::Key { key, pressed: true, modifiers, .. } if self.preedit.is_none() => return self.key(*key, *modifiers, t, fonts),
            _ => {}
        }
        Next::Stay
    }

    fn key(&mut self, key: Key, m: Modifiers, t: &mut Text, fonts: &Fonts) -> Next {
        let lay = |t: &Text| layout(fonts, t);
        match key {
            Key::Escape => return Next::Done,
            Key::Enter if m.command => return Next::Done,
            Key::Enter => self.replace(&mut t.text, self.range(), "\n"),
            Key::A if m.command => (self.anchor, self.caret) = (0, t.text.len()),
            Key::Z if m.command && !m.shift => {
                if let Some((s, c)) = self.undo.pop() {
                    self.redo.push((std::mem::replace(&mut t.text, s), self.caret));
                    self.go(c, false);
                }
            }
            Key::Y | Key::Z if m.command => {
                if let Some((s, c)) = self.redo.pop() {
                    self.undo.push((std::mem::replace(&mut t.text, s), self.caret));
                    self.go(c, false);
                }
            }
            Key::Backspace | Key::Delete => {
                let mut r = self.range();
                if r.is_empty() {
                    r = if key == Key::Backspace {
                        let n = t.text[..r.start].grapheme_indices(true).next_back().map_or(0, |(i, _)| i);
                        n..r.start
                    } else {
                        r.start..t.text[r.start..].graphemes(true).next().map_or(r.start, |g| r.start + g.len())
                    };
                }
                if !r.is_empty() {
                    self.replace(&mut t.text, r, "");
                }
            }
            Key::Home | Key::End => {
                let r = if m.command { 0..t.text.len() } else { lay(t).line_range(self.caret) };
                self.go(if key == Key::Home { r.start } else { r.end }, m.shift);
            }
            Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown => {
                let l: Layout = lay(t);
                // 縦書きは、上下で字を進み、左右で行を移る
                let (line, forward) = match (t.vertical, key) {
                    (false, Key::ArrowLeft) | (true, Key::ArrowUp) => (false, false),
                    (false, Key::ArrowRight) | (true, Key::ArrowDown) => (false, true),
                    (false, Key::ArrowUp) | (true, Key::ArrowRight) => (true, false),
                    _ => (true, true),
                };
                let r = self.range();
                let to = if line {
                    l.step_line(self.caret, forward)
                } else if !m.shift && !r.is_empty() {
                    if forward { r.end } else { r.start }
                } else {
                    l.step(self.caret, forward)
                };
                self.go(to, m.shift);
            }
            _ => {}
        }
        Next::Stay
    }
}

pub fn text_of(doc: &mut Document, id: Id) -> Option<&mut Text> {
    match &mut doc.layer_mut(id)?.content {
        Content::Text(t) => Some(t),
        _ => None,
    }
}
