//! 作業の種類と、その手順。どこまで進んだかは、作業ごとのフォルダに残す。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// したいこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Kind {
    Process,
    Paint,
    Parts,
    Puppet,
    Scene,
    Logo,
    Finish,
}

/// 手順で使う、道具の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Kit {
    Picture,
    Parts,
    /// くり返す模様。描いた絵も使う
    Tile,
    /// ます目に色を置く絵
    Dots,
    Letter,
    Compose,
    Motion,
}

/// 手順の名前と、道具の組。1つ目の手順は、始める前に決めること。
pub type Step = (&'static str, Option<Kit>);

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Process, Kind::Paint, Kind::Parts, Kind::Puppet, Kind::Scene, Kind::Logo, Kind::Finish];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Process => "画像を処理する",
            Kind::Paint => "原画に色を塗る",
            Kind::Parts => "UI素材を作る",
            Kind::Puppet => "動く立ち絵を作る",
            Kind::Scene => "動くイベントCGを作る",
            Kind::Logo => "ロゴを作る",
            Kind::Finish => "完成品に仕上げる",
        }
    }
    pub fn steps(self) -> &'static [Step] {
        use Kit::*;
        match self {
            Kind::Process => &[("画像を選ぶ", None), ("処理する", Some(Picture)), ("見比べる", Some(Picture)), ("書き出し", Some(Picture))],
            Kind::Parts => &[("作る物", None), ("形", Some(Parts)), ("見た目", Some(Parts)), ("状態と伸縮", Some(Parts)), ("書き出し", Some(Parts))],
            Kind::Puppet => &[
                ("設定", None),
                ("素材", Some(Motion)),
                ("パーツ", Some(Motion)),
                ("点検", Some(Motion)),
                ("動き", Some(Motion)),
                ("表情と場面", Some(Motion)),
                ("書き出し", Some(Motion)),
            ],
            Kind::Logo => &[("使い道", None), ("文字", Some(Letter)), ("形", Some(Letter)), ("色と飾り", Some(Letter)), ("書き出し", Some(Letter))],
            Kind::Finish => {
                &[("作る物", None), ("素材を集める", Some(Compose)), ("並べる", Some(Compose)), ("文字と飾り", Some(Compose)), ("点検", Some(Compose)), ("書き出し", Some(Compose))]
            }
            Kind::Scene => {
                &[("設定", None), ("素材", Some(Motion)), ("色と光", Some(Compose)), ("動かす所", Some(Motion)), ("カメラと演出", Some(Motion)), ("書き出し", Some(Motion))]
            }
            Kind::Paint => &[],
        }
    }
    /// 手順の名前。模様は、状態の代わりにつなぎ目を確かめる。
    pub fn step_name(self, i: usize, piece: Option<PieceKind>) -> &'static str {
        match (self, i, piece) {
            (Kind::Parts, 3, Some(PieceKind::Pattern)) => "つなぎ目",
            _ => self.steps().get(i).map_or("", |s| s.0),
        }
    }
    /// まだ作れない作業なら、使えるようになる版。
    pub fn planned(self) -> Option<&'static str> {
        match self {
            Kind::Paint => Some("0.15.0"),
            _ => None,
        }
    }
}

/// UI素材の、部品の種類。部品1つが、作品の中の画面1つになる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PieceKind {
    Button,
    Frame,
    /// 継ぎ目なくくり返す模様
    Pattern,
    Gauge,
    Icon,
    /// ます目に色を置いて描くアイコン
    Dots,
    /// ひな形から始めた、いくつもの部品が並ぶ画面
    Set,
}
impl PieceKind {
    /// 1つずつ足せる物
    pub const ALL: [PieceKind; 6] = [PieceKind::Button, PieceKind::Frame, PieceKind::Pattern, PieceKind::Gauge, PieceKind::Icon, PieceKind::Dots];
    pub fn name(self) -> &'static str {
        ["ボタン", "枠・窓", "模様", "ゲージ", "アイコン", "ドット絵", "ひと揃い"][self as usize]
    }
    /// 使う道具の組
    pub fn kit(self) -> Kit {
        match self {
            PieceKind::Pattern => Kit::Tile,
            PieceKind::Dots => Kit::Dots,
            _ => Kit::Parts,
        }
    }
    /// 書き出すファイルの名前の始まり
    pub fn stem(self) -> &'static str {
        ["btn", "frame", "pattern", "gauge", "icon", "dot", "ui"][self as usize]
    }
}

/// 部品1つの、進み具合。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    /// 作品の中の、画面の番号
    pub screen: u64,
    pub step: usize,
    pub marks: Vec<Mark>,
}

/// 手順の進み具合。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mark {
    #[default]
    Todo,
    Done,
    Skipped,
}

/// ファイルの大きさと、書かれた時刻。変わったかを見分ける。
pub type Stamp = (u64, u64);

/// 作業のフォルダに写した、元の絵。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    /// 写しの名前。「素材」の中にある
    pub copy: String,
    /// 元の絵の場所
    pub from: PathBuf,
    pub stamp: Stamp,
}

/// 1つの作業。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Work {
    pub version: u32,
    pub kind: Kind,
    pub name: String,
    pub step: usize,
    #[serde(default)]
    pub marks: Vec<Mark>,
    /// 作品ファイルの名前。「作業」の中にある。最後に触った物が先頭
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub materials: Vec<Material>,
    /// 部品ごとの進み具合。今選んでいる部品の分は、`step`と`marks`にある
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<Piece>,
    /// 今選んでいる部品の画面
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piece: Option<u64>,
    /// 最後に触った時刻。1970年からの秒
    #[serde(default)]
    pub touched: u64,
}

impl Work {
    pub const VERSION: u32 = 1;

    /// 最初の設定を終えた所から始まる。
    pub fn new(kind: Kind, name: &str) -> Work {
        let mut w =
            Work { version: Work::VERSION, kind, name: name.into(), step: 1, marks: vec![Mark::Done], files: vec![], materials: vec![], pieces: vec![], piece: None, touched: 0 };
        w.mend();
        w
    }
    /// 手順の数と合わない所を直す。手順を足した版で開いた時や、手で書き換えられた時のため。
    pub fn mend(&mut self) {
        let n = self.kind.steps().len();
        // 0.13.0で「表情と場面」を足した。それより前の作業は、後ろの「書き出し」を1つずらす
        if self.kind == Kind::Puppet && self.marks.len() == n - 1 {
            self.marks.insert(5, Mark::Todo);
            self.step += (self.step == 5) as usize;
        }
        self.marks.resize(n, Mark::Todo);
        self.step = self.step.clamp(1.min(n.saturating_sub(1)), n.saturating_sub(1));
    }
    /// 作品にある部品に合わせる。無くなった部品の進み具合は消す。変わったらtrue。
    pub fn follow(&mut self, screens: &[u64]) -> bool {
        let before = (self.pieces.clone(), self.piece);
        self.pieces.retain(|p| screens.contains(&p.screen));
        for &screen in screens {
            if !self.pieces.iter().any(|p| p.screen == screen) {
                // 部品を分ける前からあった作業は、進み具合を1つ目の部品に引き継ぐ
                let first = self.pieces.is_empty() && self.piece.is_none();
                let marks = if first { self.marks.clone() } else { vec![Mark::Done] };
                self.pieces.push(Piece { screen, step: if first { self.step } else { 1 }, marks });
            }
        }
        if self.piece.is_none_or(|p| !screens.contains(&p)) {
            self.piece = None;
            screens.first().into_iter().for_each(|&s| self.choose(s));
        }
        before != (self.pieces.clone(), self.piece)
    }
    /// 今の進み具合を、選んでいる部品に書き戻す。
    fn stow(&mut self) {
        let (step, marks) = (self.step, self.marks.clone());
        self.pieces.iter_mut().filter(|p| Some(p.screen) == self.piece).for_each(|p| (p.step, p.marks) = (step, marks.clone()));
    }
    /// 部品を選ぶ。その部品で進んだ所まで戻る。
    pub fn choose(&mut self, screen: u64) {
        self.stow();
        let Some(p) = self.pieces.iter().find(|p| p.screen == screen).cloned() else { return };
        (self.piece, self.step, self.marks) = (Some(screen), p.step, p.marks);
        self.mend();
    }
    /// 部品の進み具合。今の手順と、手順ごとの印。
    pub fn piece_at(&self, screen: u64) -> Option<(usize, &[Mark])> {
        if self.piece == Some(screen) {
            return Some((self.step, &self.marks));
        }
        self.pieces.iter().find(|p| p.screen == screen).map(|p| (p.step, &p.marks[..]))
    }

    pub fn kit(&self) -> Option<Kit> {
        self.kind.steps().get(self.step).and_then(|s| s.1)
    }
    /// いつでも、戻ったり先へ行ったりできる。1つ目の手順には戻らない。
    pub fn go(&mut self, step: usize) {
        self.step = step;
        self.mend();
    }
    /// 今の手順を終えて、次へ。最後の手順では、そこに残る。
    pub fn next(&mut self, mark: Mark) {
        if let Some(m) = self.marks.get_mut(self.step) {
            *m = mark;
        }
        self.go(self.step + 1);
        self.stow();
    }
    pub fn back(&mut self) {
        self.go(self.step.saturating_sub(1));
    }
    pub fn is_last(&self) -> bool {
        self.step + 1 >= self.kind.steps().len()
    }
    /// 最後の手順まで終えたか。
    pub fn finished(&self) -> bool {
        self.is_last() && self.marks.last() == Some(&Mark::Done)
    }
    /// 終えた手順の数。
    pub fn done(&self) -> usize {
        self.marks.iter().filter(|m| **m != Mark::Todo).count()
    }
    /// 最後に触った作品を、先頭にする。
    pub fn touch(&mut self, file: &str) {
        self.files.retain(|f| f != file);
        self.files.insert(0, file.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_move_and_are_marked() {
        let mut w = Work::new(Kind::Process, "線画");
        assert_eq!((w.step, w.marks.clone()), (1, vec![Mark::Done, Mark::Todo, Mark::Todo, Mark::Todo]));
        w.next(Mark::Done);
        w.next(Mark::Skipped);
        assert!(w.is_last() && !w.finished());
        w.next(Mark::Done);
        assert_eq!((w.step, w.done()), (3, 4));
        assert!(w.finished());
        // 前の手順に戻っても、後の手順の印は消えない
        w.back();
        w.back();
        w.back();
        assert_eq!((w.step, w.done()), (1, 4));
        w.go(99);
        assert_eq!(w.step, 3);
    }

    #[test]
    fn every_piece_keeps_its_own_place() {
        let mut w = Work::new(Kind::Parts, "素材");
        w.next(Mark::Done);
        assert!(w.follow(&[5, 8]));
        assert!(!w.follow(&[5, 8]));
        assert_eq!((w.piece, w.step), (Some(5), 2));
        w.next(Mark::Done);
        w.choose(8);
        assert_eq!((w.step, w.done()), (1, 1));
        w.next(Mark::Skipped);
        // 閉じて開いても、同じ所に戻る
        let mut w: Work = serde_json::from_str(&serde_json::to_string(&w).unwrap()).unwrap();
        assert_eq!((w.piece, w.step), (Some(8), 2));
        w.choose(5);
        assert_eq!((w.step, w.done()), (3, 3));
        assert_eq!(w.piece_at(8).unwrap().0, 2);
        // 部品を消したら、残った部品に移る
        assert!(w.follow(&[8]));
        assert_eq!((w.piece, w.step, w.pieces.len()), (Some(8), 2, 1));
        w.choose(77);
        assert_eq!(w.piece, Some(8));
    }

    #[test]
    fn older_puppets_get_the_new_step() {
        let mut w = Work::new(Kind::Puppet, "人");
        (w.step, w.marks) = (5, vec![Mark::Done, Mark::Done, Mark::Done, Mark::Skipped, Mark::Done, Mark::Done]);
        w.mend();
        assert_eq!((w.step, w.marks[4], w.marks[5], w.marks[6]), (6, Mark::Done, Mark::Todo, Mark::Done));
        assert_eq!(Kind::Puppet.step_name(6, None), "書き出し");
        // 2回目は、何も変えない
        let b = w.clone();
        w.mend();
        assert_eq!(w, b);
    }

    #[test]
    fn odd_numbers_are_mended() {
        for k in Kind::ALL {
            let mut w = Work::new(k, "");
            (w.step, w.marks) = (70, vec![Mark::Done; 90]);
            w.mend();
            assert_eq!(w.marks.len(), k.steps().len());
            assert!(w.step < k.steps().len().max(1));
            // 作れる作業には手順があり、1つ目の後は、どれも道具の組を持つ
            assert_eq!(k.planned().is_some(), k.steps().is_empty());
            assert!(k.steps().iter().enumerate().all(|(i, s)| s.1.is_some() == (i > 0)));
        }
    }
}
