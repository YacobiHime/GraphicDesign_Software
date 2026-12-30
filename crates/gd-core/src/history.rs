//! 元に戻す・やり直す。
//!
//! 操作の前の作品をそのまま控える方式。画素は`Arc`で共有しているので、控えは軽い。

use crate::Document;

struct Entry {
    label: String,
    doc: Document,
    /// 1つ前の控えと共有していない画素の量
    bytes: usize,
}

#[derive(Default)]
pub struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    /// 同じ操作の続き（スライダーを動かしている間など）を1回にまとめる鍵
    key: Option<String>,
    /// 保存した時点の位置。Noneは「もう戻れない」
    saved: Option<usize>,
}

const LIMIT: usize = 200;
/// 控えの画素の上限。大きなブラシで塗り続けても、メモリーを使い切らないようにする
const BYTES: usize = 1 << 30;

impl History {
    pub fn new() -> Self {
        History { saved: Some(0), ..Default::default() }
    }

    /// 変更の前に呼ぶ。`key`が直前と同じなら、続きとしてまとめる。
    pub fn record(&mut self, before: &Document, label: &str, key: Option<&str>) {
        if key.is_some() && self.key.as_deref() == key && self.redo.is_empty() {
            return;
        }
        if self.saved.is_some_and(|s| s > self.undo.len()) {
            self.saved = None;
        }
        self.key = key.map(str::to_owned);
        self.redo.clear();
        let bytes = self.undo.last().map_or(0, |e| before.bytes_apart(&e.doc));
        self.undo.push(Entry { label: label.to_owned(), doc: before.clone(), bytes });
        while self.undo.len() > LIMIT || (self.undo.len() > 5 && self.undo[1..].iter().map(|e| e.bytes).sum::<usize>() > BYTES) {
            self.undo.remove(0);
            self.saved = self.saved.and_then(|s| s.checked_sub(1));
        }
    }

    /// まとめを終える。次の`record`は必ず新しい1回になる。
    pub fn seal(&mut self) {
        self.key = None;
    }

    pub fn undo(&mut self, doc: &mut Document) -> Option<String> {
        self.key = None;
        let e = self.undo.pop()?;
        self.redo.push(Entry { label: e.label.clone(), bytes: e.bytes, doc: std::mem::replace(doc, e.doc) });
        Some(e.label)
    }

    pub fn redo(&mut self, doc: &mut Document) -> Option<String> {
        self.key = None;
        let e = self.redo.pop()?;
        self.undo.push(Entry { label: e.label.clone(), bytes: e.bytes, doc: std::mem::replace(doc, e.doc) });
        Some(e.label)
    }

    /// 直前の記録を、やり直しに残さず取り消す（文字を空のまま確定した時など）。
    pub fn cancel(&mut self, doc: &mut Document) {
        self.key = None;
        if let Some(e) = self.undo.pop() {
            *doc = e.doc;
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn mark_saved(&mut self) {
        self.key = None;
        self.saved = Some(self.undo.len());
    }
    pub fn mark_unsaved(&mut self) {
        self.saved = None;
    }
    pub fn is_modified(&self) -> bool {
        self.saved != Some(self.undo.len())
    }
    /// 変わったかを見分けるための番号
    pub fn position(&self) -> usize {
        self.undo.len()
    }
}
