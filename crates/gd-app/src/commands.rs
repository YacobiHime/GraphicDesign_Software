//! 命令。メニュー・キー・ボタン・「機能を探す」は、すべてここを通る。

use std::{collections::BTreeMap, sync::Arc};

use eframe::egui::{Context, OutputCommand};
use gd_core::{
    kurbo::{Affine, Point, Rect, Vec2},
    work::PieceKind,
    *,
};
use gd_render::Renderer;

use crate::{
    App, Ask, Dialog,
    guides::Lay,
    library::Page,
    state::{Tab, Target, Tool},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    New,
    Open,
    Home,
    /// 案内を出す・前に出す
    Coach,
    NextStep,
    /// 描き直された元の絵を、作業の写しに取り込む
    Renew,
    Place,
    Save,
    SaveAs,
    CloseTab,
    Export,
    ExportSelected,
    /// 書き出す前の点検
    Check,
    /// 別の大きさの画面に並べ直す
    Refit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Duplicate,
    Delete,
    Transform,
    /// 変形した絵を、元の形に戻す
    Unwarp,
    SelectAll,
    Deselect,
    Forward,
    Backward,
    Front,
    Back,
    Group,
    Ungroup,
    Clip,
    Lock,
    Visible,
    AddScreen,
    DeleteScreen,
    EditText,
    AddStroke,
    RemoveStroke(usize),
    Shadow,
    Glow,
    Gradient,
    /// 塗りを、1色・グラデーション・柄にする
    FillKind(usize),
    /// 最後に選んだ見本を、画面いっぱいに敷く
    Backdrop,
    /// 見本帳の、決まったページを開く
    Book(Page),
    Books,
    Vertical,
    ResetAdjust,
    FlipH,
    FlipV,
    Sai,
    Reload,
    Split,
    /// 線画の紙を透明にする
    LineOnly,
    /// 絵の背景を透明にする
    ClearBack,
    /// クリックした所を透明にする・終わる
    CutSpot,
    /// 透明にする前の絵に戻す
    Uncut,
    Align(Edge),
    Spread(bool),
    Style(usize),
    Tool(Tool),
    ZoomIn,
    ZoomOut,
    Fit,
    FitScreen,
    Actual,
    FlipView,
    ResetRotation,
    HidePanels,
    SwapColors,
    LayersSide,
    Look,
    Labels,
    Pro,
    Find,
    Keys,
    Settings,
    Inspect,
    /// 使っている部品の使用許諾
    Licenses,
    Practice,
    MakePart,
    /// 図形を、絵を入れる枠にする・やめる
    Slot,
    /// 枠の絵の大きさを合わせる。trueなら、すき間なく広げる
    SlotFit(bool),
    /// 枠に絵を入れる。もう入っていれば、入れ替える
    SlotSwap,
    SlotInside,
    SaveTemplate,
    LoadPack,
    /// 見本帳から消した物を戻す
    BookBack,
    MakeButton,
    /// ボタンの状態をなくす
    DropStates,
    SetState(State),
    EnterPart,
    LeavePart,
    /// 連動する写しを、同じ画面・別の画面に置く
    LinkCopy,
    LinkCopyTo(Id),
    /// 選んだ部品の見た目を揃えて、連動させる
    LinkSame,
    Unlink,
    Slice,
    MarkExport,
    ExportGame,
    /// UI素材の部品を1つ足す
    AddPiece(PieceKind),
    /// 部品を1つだけ大きく見せる・全部を並べる
    AllPieces,
    /// 部品を、スマホ・タブレット・PCの画面に並べて見る
    Devices,
    /// 今の部品だけを書き出す
    ExportPiece,
    /// 模様を並べて、つなぎ目を見る
    Seam,
    /// 絵の端を重ねて、継ぎ目をなくす
    Seamless,
    /// 選んだ物の柄を、くり返す1ますの部品にする
    TilePiece,
    DuplicateScreen,
    /// 囲んだ部分だけ残す・消す・分ける
    RegionKeep,
    RegionCut,
    RegionSplit,
    /// 消した部分を元に戻す
    Restore,
    /// 消した部分を、なぞって戻す
    RestoreBit,
    Blur,
    /// 線だけ・塗り
    Line,
    /// 選んだ点を消す・曲がり方を変える・続きを描く
    DropNode,
    TurnNode,
    GoOn,
    Ruby,
    ResetCurves,
    /// 図形や文字を合わせて、1つの図形にする
    Join(Join),
    /// 文字や図形を、点で直せる形にする。trueなら1文字ずつ分ける
    ToShape(bool),
    /// 文字を曲げる
    Bend,
    /// 1文字ずつ、大きさや向きを変える
    Letters,
    /// 1文字ずつの大きさや向きを、弾んだ並びにする・元に戻す
    Bounce,
    Level,
    /// 内側の影
    Inner,
    /// 立体的な縁
    Bevel,
    Facets,
    Inline,
    Rough,
    Bones,
    /// 縁に当たる光
    Rim,
    /// 絵の全体に、効果を掛ける
    Finish(FinishKind),
    /// 掛ける前の絵を見せる・戻す
    Compare,
    /// 囲んだ所だけを残して、画面を小さくする
    Crop,
    /// 画素数を変える
    Resample,
    /// 傾きを直す
    Straighten,
    /// 線の色を、下の塗りになじませる
    LineTone,
    /// 中身を1つだけ見せるフォルダにする・やめる
    Variant,
    /// 次か前の差分を見せる
    NextVariant,
    PrevVariant,
    ExportVariants,
    /// ガイド線を引く
    Guide(Lay),
    ShowGuides,
    /// 同じ加工を、ほかの絵にもする
    Batch,
    /// ここからの操作を手順にする・終える
    Record,
    /// 動く立ち絵
    Motion,
    MotionSample,
    Scene,
    SceneSample,
    Play,
    /// くっきり・ふんわりを決めて、ブラシを選ぶ
    Hard,
    Soft,
    NextTab,
    PrevTab,
}

pub struct Info {
    pub cmd: Cmd,
    pub name: &'static str,
    /// 他のソフトでの呼び名など、探す時の手がかり
    pub words: &'static str,
    /// 標準のキー。いくつもある時は空白で区切る
    pub key: &'static str,
}

const fn i(cmd: Cmd, name: &'static str, key: &'static str, words: &'static str) -> Info {
    Info { cmd, name, words, key }
}

#[rustfmt::skip]
pub const COMMANDS: &[Info] = &[
    i(Cmd::AddStroke, "縁取りを追加", "", "フチ ふちどり 袋文字 境界線 ストローク アピアランス 輪郭"),
    i(Cmd::Shadow, "影を付ける・外す", "", "ドロップシャドウ シャドウ かげ"),
    i(Cmd::Glow, "光彩を付ける・外す", "", "グロー 外側 発光 ネオン ひかり"),
    i(Cmd::Inner, "内側の影を付ける・外す", "", "シャドウ インナー シャドウ（内側） へこみ くぼみ かげ"),
    i(Cmd::Rim, "リムライトを付ける・外す", "", "逆光 縁の光 ふちの光 光の縁 バックライト 輪郭光 照り返し"),
    i(Cmd::Facets, "面で塗り分ける・やめる", "", "ロゴ 色分け 折り紙 ポリゴン テープ 斜め 帯 しましま ストライプ 1文字ずつ 多色 分割"),
    i(Cmd::Inline, "内側に線を引く・外す", "", "ロゴ インライン 二重線 内線 細い線 ダブルライン"),
    i(Cmd::Rough, "縁を荒らす・かすれさせる・戻す", "", "ロゴ ラフ 手書き 切り絵 版画 はんこ スタンプ かすれ 傷 ひっかき グランジ テクスチャ"),
    i(Cmd::Bones, "線で組む文字にする・戻す", "", "ロゴ 骨組み 線文字 細い 英字 スケルトン モノライン 丸い玉 切れ目 太さ 一定 ネオン管"),
    i(Cmd::Bevel, "立体的な縁を付ける・外す", "", "ベベル エンボス 3D 立体 ふくらみ 浮き彫り 盛り上げる ぷっくり"),
    i(Cmd::Book(Page::Finish), "絵に効果を掛ける…", "", "フィルター 撮影処理 コンポジット 調整レイヤー 色調補正 雰囲気 見本帳 エフェクト グロー効果 夕方 夜 時間帯"),
    i(Cmd::Finish(FinishKind::Tint), "色味を変える", "", "仕上げ 効果 調整レイヤー 色調補正 カラーバランス 夕方 夜 朝 時間帯 色かぶせ レンズフィルター"),
    i(Cmd::Finish(FinishKind::Map), "明るさごとに色を置き換える", "", "仕上げ 効果 グラデーションマップ 調整レイヤー セピア 白黒"),
    i(Cmd::Finish(FinishKind::Wash), "色を重ねる（パラ）", "", "仕上げ 効果 パラ パラフィン グラデーション 照り返し 空気遠近 フレア"),
    i(Cmd::Finish(FinishKind::Bloom), "明るい所の光をにじませる", "", "仕上げ 効果 グロー ブルーム 発光 透過光 グロー効果"),
    i(Cmd::Finish(FinishKind::Soft), "ふんわり光らせる", "", "仕上げ 効果 ディフュージョン ソフトフォーカス グロー 撮影処理 オートン"),
    i(Cmd::Finish(FinishKind::Rays), "差し込む光", "", "仕上げ 効果 ゴッドレイ 光芒 木漏れ日 天使のはしご 光線 入射光"),
    i(Cmd::Finish(FinishKind::Flare), "レンズの光", "", "仕上げ 効果 レンズフレア 逆光 ゴースト 太陽"),
    i(Cmd::Finish(FinishKind::Shift), "色をずらす", "", "仕上げ 効果 色収差 RGBずらし グリッチ"),
    i(Cmd::Finish(FinishKind::Edge), "周りを暗くする", "", "仕上げ 効果 ビネット 周辺減光 四隅"),
    i(Cmd::Finish(FinishKind::Grain), "粒子を足す", "", "仕上げ 効果 ノイズ ざらざら フィルム グレイン"),
    i(Cmd::Finish(FinishKind::Levels), "レベル補正", "", "画像処理 フィルター 明るさ コントラスト 黒 白 ガンマ 色調補正 調整レイヤー"),
    i(Cmd::Finish(FinishKind::Curve), "トーンカーブを重ねる", "", "画像処理 フィルター 明るさ コントラスト 色調補正 調整レイヤー"),
    i(Cmd::Finish(FinishKind::Mono), "白黒にする", "", "画像処理 フィルター モノクロ グレースケール 彩度を下げる チャンネルミキサー"),
    i(Cmd::Finish(FinishKind::Invert), "色を反転する", "", "画像処理 フィルター ネガ 階調の反転 逆"),
    i(Cmd::Finish(FinishKind::Thresh), "二値化", "", "画像処理 フィルター 2階調化 白黒 しきい値 モノクロ2値 線画 スキャン"),
    i(Cmd::Finish(FinishKind::Post), "階調を減らす", "", "画像処理 フィルター ポスタリゼーション 減色 ドット絵 ディザ"),
    i(Cmd::Finish(FinishKind::Dots), "網点にする", "", "画像処理 フィルター トーン ハーフトーン 漫画 印刷 スクリーントーン 斜線"),
    i(Cmd::Finish(FinishKind::Mosaic), "モザイクを掛ける", "", "画像処理 フィルター ピクセレート ぼかす 隠す"),
    i(Cmd::Finish(FinishKind::Lines), "線画を抽出する", "", "画像処理 フィルター 輪郭 エッジ 検出 主線 線画 写真 下書き"),
    i(Cmd::Finish(FinishKind::Weight), "線を太く・細くする", "", "画像処理 フィルター 明るさの最小値 明るさの最大値 膨張 収縮 線幅"),
    i(Cmd::Finish(FinishKind::Clean), "ごみを取る", "", "画像処理 フィルター ダスト スクラッチ 点 汚れ スキャン ノイズ 掃除"),
    i(Cmd::Finish(FinishKind::Blur), "絵をぼかす", "", "画像処理 フィルター ガウス ブラー ピンぼけ"),
    i(Cmd::Finish(FinishKind::Streak), "流れるようにぼかす", "", "画像処理 フィルター モーションブラー 移動 動き 速さ 向き"),
    i(Cmd::Finish(FinishKind::Burst), "放射状・回転にぼかす", "", "画像処理 フィルター ズーム 集中 ラジアル 放射 渦 回転"),
    i(Cmd::Finish(FinishKind::Sharp), "くっきりさせる", "", "画像処理 フィルター シャープ アンシャープマスク 鮮明 ピント"),
    i(Cmd::Finish(FinishKind::Smooth), "ざらつきを減らす", "", "画像処理 フィルター ノイズ 除去 ノイズ軽減 なめらか JPEG"),
    i(Cmd::Finish(FinishKind::Paper), "紙や布の質感を付ける", "", "画像処理 フィルター テクスチャ 画用紙 キャンバス 布目 和紙 紙目"),
    i(Cmd::Finish(FinishKind::Water), "水彩のにじみを付ける", "", "画像処理 フィルター 色だまり 絵の具 ウォーターカラー しみ テクスチャ"),
    i(Cmd::Finish(FinishKind::Scan), "走査線を入れる", "", "画像処理 フィルター スキャンライン ブラウン管 CRT テレビ 横線"),
    i(Cmd::Finish(FinishKind::Glitch), "画面を乱れさせる", "", "画像処理 フィルター グリッチ ノイズ 信号 乱れ バグ"),
    i(Cmd::Compare, "処理や効果を掛ける前と見比べる", "", "比較 ビフォーアフター 元の絵 前後 プレビュー"),
    i(Cmd::Crop, "画像を切り取る", "", "トリミング クロップ 切り抜き キャンバスサイズ 画面 画像処理"),
    i(Cmd::Resample, "画素数を変える…", "", "画像解像度 大きさ 拡大 縮小 リサイズ ドット絵 ニアレストネイバー 画像処理"),
    i(Cmd::Straighten, "傾きを直す…", "", "角度補正 回転 水平 まっすぐ スキャン 画像処理"),
    i(Cmd::LineTone, "線の色を、下の塗りになじませる", "", "色トレス 色トレース 線画 主線 実線 カラートレス 不透明度保護 線の色"),
    i(Cmd::Gradient, "グラデーション・1色", "", "グラデ 塗り"),
    i(Cmd::Books, "見本帳を開く・閉じる", "F6", "素材 スウォッチ ライブラリ テンプレート カタログ パターン シェイプ"),
    i(Cmd::Book(Page::Color), "見本帳：色", "", "スウォッチ カラー パレット"),
    i(Cmd::Book(Page::Ramp), "見本帳：グラデーション", "", "グラデ"),
    i(Cmd::Book(Page::Tile), "見本帳：柄", "", "パターン 模様 水玉 しましま トーン 網点"),
    i(Cmd::Book(Page::Style), "見本帳：スタイル", "", "グラフィックスタイル レイヤースタイル 飾り フチ"),
    i(Cmd::Book(Page::Brush), "見本帳：ブラシ", "", "チョーク 木炭 平筆 筆ペン 鉛筆 しぶき 花びら スタンプ テクスチャ abr"),
    i(Cmd::Book(Page::Figure), "見本帳：図形", "", "シェイプ カスタムシェイプ シンボル ふきだし 矢印 ハート 集中線"),
    i(Cmd::Book(Page::Deco), "見本帳：飾り", "", "散らす 散りばめる きらめき 破片 桜 しぶき インク 網点 貼り紙 メモ 付せん 点線 帯 背景 エフェクト"),
    i(Cmd::Book(Page::Mood), "見本帳：雰囲気", "", "背景 エフェクト 飾り セット 表紙 桜 光 キラキラ 前後"),
    i(Cmd::Book(Page::Shelf), "見本帳：素材の棚", "", "書き出した絵 ロゴ 集める 素材 ライブラリ"),
    i(Cmd::Tool(Tool::Text), "文字を置く", "T", "テキスト もじ 文字入れ"),
    i(Cmd::EditText, "文字を書き換える", "Enter", "テキスト 編集 打ち直す"),
    i(Cmd::Vertical, "縦書き・横書き", "", "たてがき 縦組み テキスト"),
    i(Cmd::Bend, "文字を曲げる・斜めにする", "", "ワープテキスト アーチ 弓なり 円弧 波 旗 変形 斜体 イタリック 遠近 エンベロープ ロゴ"),
    i(Cmd::Letters, "1文字ずつ、大きさや色を変える", "", "文字タッチ ベースラインシフト 回転 ロゴ カーニング 部分"),
    i(Cmd::Bounce, "文字の並びを、でこぼこにする", "", "ポップ 弾む ランダム ロゴ 文字タッチ"),
    i(Cmd::Level, "文字の並びを揃え直す", "", "でこぼこ 元に戻す 大きさ 向き"),
    i(Cmd::ToShape(false), "点で直せる形にする", "", "アウトラインを作成 アウトライン化 シェイプに変換 パスに変換 文字を図形にする ロゴ"),
    i(Cmd::ToShape(true), "文字を1文字ずつの図形に分ける", "", "アウトラインを作成 アウトライン化 ばらす 分解 シェイプに変換 ロゴ"),
    i(Cmd::Join(Join::Add), "図形を合体", "", "パスファインダー シェイプを結合 合成 足す 一つにする 溶接 シェイプ形成"),
    i(Cmd::Join(Join::Cut), "上の図形で型抜き", "", "パスファインダー 前面オブジェクトで型抜き くり抜く 穴を開ける 引く 切り抜き"),
    i(Cmd::Join(Join::Overlap), "重なった所だけ残す", "", "パスファインダー 交差 シェイプ範囲を交差 共通部分"),
    i(Cmd::Join(Join::Exclude), "重なった所を抜く", "", "パスファインダー 中マド 排他 穴"),
    i(Cmd::Tool(Tool::Shape), "図形を描く", "U", "四角 丸 長方形 楕円 シェイプ 星 三角"),
    i(Cmd::Place, "絵を配置…", "", "PSD 画像 読み込み 埋め込み リンク 貼る"),
    i(Cmd::Slot, "絵を入れる枠にする・やめる", "", "フレーム 額縁 コマ 切り抜き クリッピング テンプレート 差し込み"),
    i(Cmd::SlotSwap, "枠の絵を入れ替える…", "", "フレーム 差し替え 置き換え"),
    i(Cmd::SlotInside, "枠の中の絵を動かす", "", "フレーム 位置 大きさ トリミング"),
    i(Cmd::SlotFit(true), "絵を枠いっぱいに広げる", "", "フレーム 合わせる 大きさ"),
    i(Cmd::SlotFit(false), "絵の全体を枠に収める", "", "フレーム 合わせる 大きさ"),
    i(Cmd::Sai, "sai2で開く", "", "サイ PaintTool 直す 編集"),
    i(Cmd::Reload, "元の絵を読み直す", "", "更新 リロード PSD 反映"),
    i(Cmd::Split, "PSDのレイヤーを分ける", "", "ばらす 分解 展開 レイヤー"),
    i(Cmd::Export, "書き出し…", "Ctrl+Shift+E", "PNG JPEG 画像 出力 エクスポート 保存"),
    i(Cmd::Check, "仕上がりを点検する", "", "確認 チェック 塗り足し 断ち落とし 解像度 はみ出し 文字切れ 入稿 プリフライト"),
    i(Cmd::Refit, "別の大きさに並べ直す…", "", "リサイズ サイズ違い SNS 縦長 横長 正方形 展開 アートボード 画面"),
    i(Cmd::ExportSelected, "選んだものだけ書き出す…", "", "PNG SVG PSD 素材 切り出し アセット 透過"),
    i(Cmd::MakePart, "部品にする", "", "スマートオブジェクト シンボル コンポーネント まとめる"),
    i(Cmd::MakeButton, "ボタンにする（4つの状態を作る）", "", "ホバー 重ねた時 押した時 使えない時 ゲーム UI hover press disabled"),
    i(Cmd::EnterPart, "部品の中を編集", "Enter", "開く スマートオブジェクト"),
    i(Cmd::LinkCopy, "連動する写しを置く", "", "同じ部品 共有 シンボル インスタンス コンポーネント リンク まとめて直す 使い回す"),
    i(Cmd::LinkSame, "見た目を揃えて連動させる", "", "同じ部品 共有 シンボル リンク 統一 まとめて直す"),
    i(Cmd::Unlink, "連動をやめる", "", "同じ部品 共有 解除 切り離す リンク"),
    i(Cmd::LeavePart, "部品の編集を終わる", "Esc", "出る 戻る"),
    i(Cmd::SetState(State::Normal), "ボタン：通常の見た目を表示", "", "状態"),
    i(Cmd::SetState(State::Hover), "ボタン：重ねた時の見た目を表示", "", "状態 ホバー hover"),
    i(Cmd::SetState(State::Press), "ボタン：押した時の見た目を表示", "", "状態 press クリック"),
    i(Cmd::SetState(State::Off), "ボタン：使えない時の見た目を表示", "", "状態 無効 disabled off"),
    i(Cmd::DropStates, "ボタンの状態をなくす", "", "削除"),
    i(Cmd::Slice, "角の形を保って伸ばせるようにする・やめる", "", "9スライス 9-slice ナインスライス 9パッチ 拡大 枠 ウィンドウ"),
    i(Cmd::MarkExport, "ゲームの素材にする・外す", "", "書き出し 画像 アセット"),
    i(Cmd::ExportGame, "ゲームの素材をまとめて書き出す…", "", "アセット PNG 倍率 @2x アトラス スプライト layout.json"),
    i(Cmd::AddPiece(PieceKind::Button), "部品を足す：ボタン", "", "UI素材 作る 新しい 追加"),
    i(Cmd::AddPiece(PieceKind::Frame), "部品を足す：枠・窓", "", "UI素材 作る ウィンドウ パネル 追加"),
    i(Cmd::AddPiece(PieceKind::Pattern), "部品を足す：くり返す模様", "", "UI素材 背景 パターン タイル シームレス 追加"),
    i(Cmd::AddPiece(PieceKind::Gauge), "部品を足す：ゲージ", "", "UI素材 体力 HP バー 追加"),
    i(Cmd::AddPiece(PieceKind::Icon), "部品を足す：アイコン", "", "UI素材 印 マーク 追加"),
    i(Cmd::AddPiece(PieceKind::Dots), "部品を足す：ドット絵", "", "UI素材 ピクセルアート アイコン 追加"),
    i(Cmd::AllPieces, "部品をひと揃いで見る・1つだけ見る", "", "UI素材 並べる 全部 一覧 画面"),
    i(Cmd::Devices, "部品を、スマホ・タブレット・PCで見る", "", "UI素材 Webゲーム レスポンシブ 画面 大きさ 機器 確認"),
    i(Cmd::ExportPiece, "この部品だけを書き出す…", "", "UI素材 PNG SVG CSS 1つ"),
    i(Cmd::Seam, "模様を並べて、つなぎ目を見る", "", "パターン くり返し 継ぎ目 シームレス タイル"),
    i(Cmd::Seamless, "絵の端を重ねて、継ぎ目をなくす", "", "パターン くり返し シームレス タイル 背景"),
    i(Cmd::TilePiece, "この柄を、くり返す模様の部品にする", "", "パターン タイル 1ます 背景"),
    i(Cmd::DuplicateScreen, "この画面を複製", "", "アートボード コピー"),
    i(Cmd::Tool(Tool::Region), "範囲選択", "M", "投げ縄 なげなわ 選択範囲 マーキー 自由選択 切り抜き トリミング"),
    i(Cmd::RegionKeep, "囲んだ部分だけ残す", "", "切り抜き トリミング クロップ マスク 抜き出す"),
    i(Cmd::RegionCut, "囲んだ部分を消す", "", "切り取る くり抜く 穴 マスク"),
    i(Cmd::RegionSplit, "囲んだ部分を別のレイヤーに分ける", "", "切り分け 分離 移動 選択範囲"),
    i(Cmd::Tool(Tool::Warp), "変形（四隅・網目・なぞる）", "W", "自由変形 自由な形に 遠近 パース ゆがみ ゆがませる ワープ メッシュ 液化 デッサン 直す 曲げる"),
    i(Cmd::Tool(Tool::Brush), "ブラシ", "B N", "鉛筆 ペン 描く エアブラシ 加筆 筆 ペイント"),
    i(Cmd::Hard, "くっきりしたブラシ", "", "鉛筆 ペン 筆 水彩筆 ハード"),
    i(Cmd::Soft, "ふんわりしたブラシ", "", "エアブラシ ソフト ぼかし 影"),
    i(Cmd::Tool(Tool::Eraser), "消しゴム", "E", "消す マスク レイヤーマスク 隠す"),
    i(Cmd::Restore, "消した部分を元に戻す", "", "マスク 削除 レイヤーマスク 復元"),
    i(Cmd::RestoreBit, "消した部分を、なぞって少しずつ戻す", "", "マスク レイヤーマスク 復元 白で塗る"),
    i(Cmd::Tool(Tool::Pen), "ペン", "P", "曲線 ベジェ パス ペンツール 線 ペン入れ"),
    i(Cmd::Line, "線だけにする・中を塗る", "", "枠線 輪郭 パス ストローク 塗りなし"),
    i(Cmd::TurnNode, "選んだ点を、角・曲線に切り替える", "", "アンカーポイント パス スムーズ コーナー"),
    i(Cmd::DropNode, "選んだ点を消す", "", "アンカーポイント パス 削除"),
    i(Cmd::GoOn, "選んだ点から続きを描く", "", "パス 延長 ペン"),
    i(Cmd::Ruby, "ルビを振る", "", "ふりがな 読み仮名 よみがな"),
    i(Cmd::ClearBack, "絵の背景を透明にする", "", "白い背景 切り抜き 抜き 透過 自動選択 マジックワンド"),
    i(Cmd::LineOnly, "絵の線だけを残す", "", "線画 抽出 輝度を透明度に変換 スキャン 白を透明 透過 下書き"),
    i(Cmd::CutSpot, "絵のクリックした所を透明にする", "", "囲まれた所 背景 マジック消しゴム 自動選択 透過"),
    i(Cmd::Uncut, "透明にする前の絵に戻す", "", "背景 線画 解除"),
    i(Cmd::Blur, "ぼかしを付ける・外す", "", "ガウス ぼかし フィルター ブラー ピンぼけ"),
    i(Cmd::ResetCurves, "トーンカーブを元に戻す", "", "色調補正 レベル補正 明るさ"),
    i(Cmd::Tool(Tool::Select), "選択", "V", "移動 動かす 矢印"),
    i(Cmd::Tool(Tool::Fill), "塗り", "G", "バケツ 塗りつぶし 色"),
    i(Cmd::Tool(Tool::Drop), "スポイト", "I", "色を取る カラー"),
    i(Cmd::Tool(Tool::Screen), "画面を描いて追加", "A", "アートボード キャンバス ページ"),
    i(Cmd::Tool(Tool::Hand), "表示移動", "", "手のひら スクロール"),
    i(Cmd::New, "新規作成…", "Ctrl+N", "新しい作品 キャンバス"),
    i(Cmd::Open, "開く…", "Ctrl+O", "ファイル 作品 PSD"),
    i(Cmd::Home, "ホーム", "", "最近 はじめ 作業の一覧"),
    i(Cmd::Coach, "案内を出す・前に出す", "F2", "手順 ガイド 使い方 ヘルプ 説明"),
    i(Cmd::NextStep, "次の手順へ", "F3", "案内 進む 次へ"),
    i(Cmd::Renew, "描き直した元の絵を取り込む", "", "素材 更新 差し替え 反映"),
    i(Cmd::Save, "保存", "Ctrl+S", "上書き"),
    i(Cmd::SaveAs, "名前を付けて保存…", "Ctrl+Shift+S", "別名"),
    i(Cmd::BookBack, "見本帳から消した物を戻す", "", "元に戻す 復元 素材 見本"),
    i(Cmd::LoadPack, "素材のファイルを読み込む…", "", "abr ase aco gpl grd pat csh svg cube LUT 3D カラールックアップ 色の変換表 ブラシ スウォッチ グラデーション パターン シェイプ 追加 インストール"),
    i(Cmd::SaveTemplate, "ひな形として保存…", "", "テンプレート 雛形 使い回す 型"),
    i(Cmd::CloseTab, "作品を閉じる", "Ctrl+W", "タブ"),
    i(Cmd::NextTab, "次の作品を表示", "Ctrl+Tab", "タブ 切り替え"),
    i(Cmd::PrevTab, "前の作品を表示", "Ctrl+Shift+Tab", "タブ 切り替え"),
    i(Cmd::Undo, "元に戻す", "Ctrl+Z", "取り消し アンドゥ"),
    i(Cmd::Redo, "やり直す", "Ctrl+Y Ctrl+Shift+Z", "リドゥ"),
    i(Cmd::Cut, "切り取り", "Ctrl+X", "カット"),
    i(Cmd::Copy, "コピー", "Ctrl+C", ""),
    i(Cmd::Paste, "貼り付け", "Ctrl+V", "ペースト"),
    i(Cmd::Duplicate, "複製", "Ctrl+J", "コピー 増やす"),
    i(Cmd::Delete, "削除", "Delete", "消す"),
    i(Cmd::Transform, "大きさと向きを変える", "Ctrl+T", "変形 自由変形 拡大 縮小 回転"),
    i(Cmd::Unwarp, "変形した絵を元の形に戻す", "", "ゆがみ ワープ 自由変形 リセット 解除"),
    i(Cmd::FlipH, "左右を反転", "", "ミラー 裏返す"),
    i(Cmd::FlipV, "上下を反転", "", "ミラー 裏返す"),
    i(Cmd::SelectAll, "すべて選択", "Ctrl+A", ""),
    i(Cmd::Deselect, "選択を解除", "Ctrl+D", ""),
    i(Cmd::Forward, "前へ", "Ctrl+]", "重ね順 上へ"),
    i(Cmd::Backward, "後ろへ", "Ctrl+[", "重ね順 下へ"),
    i(Cmd::Front, "一番前へ", "Ctrl+Shift+]", "重ね順 最前面"),
    i(Cmd::Back, "一番後ろへ", "Ctrl+Shift+[", "重ね順 最背面"),
    i(Cmd::Variant, "差分にする・やめる（1つだけ見せる）", "", "表情 衣装 切り替え レイヤーカンプ バリエーション 立ち絵 目パチ 口パク"),
    i(Cmd::NextVariant, "次の差分を見せる", "", "表情 衣装 切り替え 立ち絵"),
    i(Cmd::PrevVariant, "前の差分を見せる", "", "表情 衣装 切り替え 立ち絵"),
    i(Cmd::ExportVariants, "差分をまとめて書き出す…", "", "表情 衣装 立ち絵 組み合わせ 一括 バリエーション 全パターン"),
    i(Cmd::Batch, "同じ加工を、ほかの絵にもする…", "", "まとめて加工 アクション バッチ 一括処理 一括変換 自動処理 手順 繰り返し マクロ リサイズ ドロップレット"),
    i(Cmd::Record, "ここからの操作を、手順として記録する", "", "アクション 記録 録画 マクロ 自動 手順"),
    i(Cmd::Motion, "動く立ち絵を作る・編集に戻る", "", "アニメーション モーション Live2D まばたき 呼吸 揺れ 口パク 動画 GIF APNG スプライト リグ"),
    i(Cmd::Scene, "動くイベントCGを作る・編集に戻る", "", "アニメーション 一枚絵 スチル カメラ 奥行き パララックス 視差 花びら 雪 揺れ まばたき"),
    i(Cmd::SceneSample, "動くイベントCGの見本を開く", "", "アニメーション 一枚絵 スチル 練習"),
    i(Cmd::MotionSample, "動く立ち絵の見本を開く", "", "アニメーション モーション Live2D 練習"),
    i(Cmd::Play, "動きを再生する・止める", "", "アニメーション プレビュー"),
    i(Cmd::Group, "フォルダにまとめる", "Ctrl+G", "グループ化 レイヤーセット"),
    i(Cmd::Ungroup, "まとまりを解除", "Ctrl+Shift+G", "グループ解除"),
    i(Cmd::Clip, "下のレイヤーでクリッピング", "Ctrl+Alt+G", "クリッピングマスク クリップ"),
    i(Cmd::Lock, "固定する・外す", "", "ロック 動かない"),
    i(Cmd::Visible, "表示する・隠す", "", "非表示 目"),
    i(Cmd::AddScreen, "画面を追加", "", "アートボード キャンバス ページ"),
    i(Cmd::DeleteScreen, "この画面を削除", "", "アートボード"),
    i(Cmd::Align(Edge::Left), "左を揃える", "", "整列"),
    i(Cmd::Align(Edge::Center), "左右の中央を揃える", "", "整列 真ん中 センター"),
    i(Cmd::Align(Edge::Right), "右を揃える", "", "整列"),
    i(Cmd::Align(Edge::Top), "上を揃える", "", "整列"),
    i(Cmd::Align(Edge::Middle), "上下の中央を揃える", "", "整列 真ん中 センター"),
    i(Cmd::Align(Edge::Bottom), "下を揃える", "", "整列"),
    i(Cmd::Spread(true), "左右に等間隔で並べる", "", "整列 分布"),
    i(Cmd::Spread(false), "上下に等間隔で並べる", "", "整列 分布"),
    i(Cmd::ResetAdjust, "色合いを元に戻す", "", "明るさ コントラスト 彩度 色相 色調補正"),
    i(Cmd::ZoomIn, "拡大", "Ctrl++", "ズーム"),
    i(Cmd::ZoomOut, "縮小", "Ctrl+-", "ズーム"),
    i(Cmd::Fit, "全体を表示", "Ctrl+0", "フィット"),
    i(Cmd::FitScreen, "今の画面に合わせる", "", "フィット"),
    i(Cmd::Actual, "実寸で表示", "Ctrl+1", "100% 等倍 原寸"),
    i(Cmd::FlipView, "表示だけ左右反転", "H", "ミラー デッサン"),
    i(Cmd::ResetRotation, "表示の回転を戻す", "", ""),
    i(Cmd::HidePanels, "パネルを隠す・出す", "Tab", "全画面"),
    i(Cmd::SwapColors, "2つの色を入れ替える", "X", "描画色 背景色"),
    i(Cmd::LayersSide, "レイヤーの場所を左右入れ替える", "", "配置 パネル sai2"),
    i(Cmd::Look, "明るい配色・暗い配色", "", "テーマ ダーク ライト"),
    i(Cmd::ShowGuides, "ガイド線を表示・隠す", "", "ガイド グリッド 補助線 定規 スナップ"),
    i(Cmd::Guide(Lay::Center), "ガイド線：中央", "", "ガイド 真ん中 補助線 センター"),
    i(Cmd::Guide(Lay::Thirds), "ガイド線：3等分", "", "ガイド 三分割 構図 グリッド 補助線"),
    i(Cmd::Guide(Lay::Margin), "ガイド線：端から同じ幅", "", "ガイド 余白 マージン セーフエリア 補助線"),
    i(Cmd::Guide(Lay::Columns), "ガイド線：列に分ける", "", "ガイド 段組み カラム グリッド 新規ガイドレイアウト 補助線"),
    i(Cmd::Guide(Lay::Down), "ガイド線：縦に1本", "", "ガイド 新規ガイド 補助線 定規"),
    i(Cmd::Guide(Lay::Across), "ガイド線：横に1本", "", "ガイド 新規ガイド 補助線 定規"),
    i(Cmd::Guide(Lay::Clear), "ガイド線を全部消す", "", "ガイド 消去 補助線"),
    i(Cmd::Labels, "道具の名前を表示・隠す", "", "ラベル"),
    i(Cmd::Pro, "かんたん・くわしい", "", "詳細 数値"),
    i(Cmd::Find, "機能を探す", "Ctrl+K", "検索"),
    i(Cmd::Keys, "キー操作の一覧と変更…", "F1", "ショートカット ヘルプ キーボード カスタマイズ 割り当て"),
    i(Cmd::Settings, "設定…", "", "環境設定 sai2の場所 自動の控え"),
    i(Cmd::Inspect, "動作確認…", "", "筆圧 PSD 不具合 テスト"),
    i(Cmd::Licenses, "使っている部品と使用許諾…", "", "ライセンス 著作権 オープンソース 配布 バージョン情報 license"),
    i(Cmd::Practice, "練習用の作品を開く", "", "チュートリアル 使い方 見本"),
];

/// 探す時に、大文字・小文字・ひらがな・カタカナ・全角の違いをなくす。
pub fn fold(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(|c| {
            match c {
                'ぁ'..='ん' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
                '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
                c => c,
            }
            .to_lowercase()
        })
        .collect()
}

pub fn info(c: Cmd) -> Option<&'static Info> {
    COMMANDS.iter().find(|i| i.cmd == c)
}

#[rustfmt::skip]
/// 「画像処理」のメニューの、区切りごとの見出し。初めのひとまとまりには付けない
pub const PROCESSES: [&str; 8] = ["色", "単純にする", "線", "ぼかし・くっきり", "質感", "ずらす・乱す", "光と空気", "形と大きさ"];
pub const MENUS: &[(&str, &[Option<Cmd>])] = &[
    (
        "ファイル",
        &[
            Some(Cmd::New),
            Some(Cmd::Open),
            Some(Cmd::Home),
            None,
            Some(Cmd::Place),
            Some(Cmd::LoadPack),
            None,
            Some(Cmd::Save),
            Some(Cmd::SaveAs),
            Some(Cmd::SaveTemplate),
            Some(Cmd::CloseTab),
            None,
            Some(Cmd::Check),
            Some(Cmd::Export),
            Some(Cmd::ExportSelected),
            Some(Cmd::ExportGame),
            Some(Cmd::ExportVariants),
            None,
            Some(Cmd::Batch),
            Some(Cmd::Record),
            None,
            Some(Cmd::Settings),
        ],
    ),
    (
        "編集",
        &[
            Some(Cmd::Undo),
            Some(Cmd::Redo),
            None,
            Some(Cmd::Cut),
            Some(Cmd::Copy),
            Some(Cmd::Paste),
            Some(Cmd::Duplicate),
            Some(Cmd::Delete),
            None,
            Some(Cmd::Transform),
            Some(Cmd::Tool(Tool::Warp)),
            Some(Cmd::Unwarp),
            Some(Cmd::FlipH),
            Some(Cmd::FlipV),
            None,
            Some(Cmd::Restore),
            Some(Cmd::RestoreBit),
        ],
    ),
    (
        "レイヤー",
        &[
            Some(Cmd::Forward),
            Some(Cmd::Backward),
            Some(Cmd::Front),
            Some(Cmd::Back),
            None,
            Some(Cmd::Group),
            Some(Cmd::Ungroup),
            Some(Cmd::Clip),
            Some(Cmd::Lock),
            Some(Cmd::Visible),
            None,
            Some(Cmd::Variant),
            Some(Cmd::NextVariant),
            Some(Cmd::PrevVariant),
            None,
            Some(Cmd::Join(Join::Add)),
            Some(Cmd::Join(Join::Cut)),
            Some(Cmd::Join(Join::Overlap)),
            Some(Cmd::Join(Join::Exclude)),
            None,
            Some(Cmd::Sai),
            Some(Cmd::Reload),
            Some(Cmd::Renew),
            Some(Cmd::Split),
            None,
            Some(Cmd::AddScreen),
            Some(Cmd::DuplicateScreen),
            Some(Cmd::Refit),
            Some(Cmd::DeleteScreen),
        ],
    ),
    (
        "部品",
        &[
            Some(Cmd::AddPiece(PieceKind::Button)),
            Some(Cmd::AddPiece(PieceKind::Frame)),
            Some(Cmd::AddPiece(PieceKind::Pattern)),
            Some(Cmd::AddPiece(PieceKind::Gauge)),
            Some(Cmd::AddPiece(PieceKind::Icon)),
            Some(Cmd::AddPiece(PieceKind::Dots)),
            Some(Cmd::AllPieces),
            Some(Cmd::Devices),
            None,
            Some(Cmd::Seam),
            Some(Cmd::Seamless),
            Some(Cmd::TilePiece),
            None,
            Some(Cmd::MakePart),
            Some(Cmd::MakeButton),
            Some(Cmd::Slot),
            None,
            Some(Cmd::EnterPart),
            Some(Cmd::LeavePart),
            None,
            Some(Cmd::LinkCopy),
            Some(Cmd::LinkSame),
            Some(Cmd::Unlink),
            None,
            Some(Cmd::Slice),
            Some(Cmd::DropStates),
            None,
            Some(Cmd::MarkExport),
            Some(Cmd::ExportPiece),
            Some(Cmd::ExportGame),
        ],
    ),
    ("選択", &[Some(Cmd::SelectAll), Some(Cmd::Deselect), None, Some(Cmd::Tool(Tool::Region)), Some(Cmd::RegionKeep), Some(Cmd::RegionCut), Some(Cmd::RegionSplit)]),
    (
        "効果",
        &[
            Some(Cmd::AddStroke),
            Some(Cmd::Shadow),
            Some(Cmd::Glow),
            Some(Cmd::Inner),
            Some(Cmd::Bevel),
            Some(Cmd::Rim),
            Some(Cmd::Facets),
            Some(Cmd::Inline),
            Some(Cmd::Rough),
            Some(Cmd::Gradient),
            Some(Cmd::Blur),
            Some(Cmd::Line),
            None,
            Some(Cmd::ClearBack),
            Some(Cmd::LineOnly),
            Some(Cmd::CutSpot),
            Some(Cmd::Uncut),
            None,
            Some(Cmd::ResetAdjust),
            Some(Cmd::ResetCurves),
        ],
    ),
    (
        "画像処理",
        &[
            Some(Cmd::Book(Page::Finish)),
            Some(Cmd::Compare),
            None,
            Some(Cmd::Finish(FinishKind::Levels)),
            Some(Cmd::Finish(FinishKind::Curve)),
            Some(Cmd::Finish(FinishKind::Mono)),
            Some(Cmd::Finish(FinishKind::Invert)),
            Some(Cmd::Finish(FinishKind::Tint)),
            Some(Cmd::Finish(FinishKind::Map)),
            None,
            Some(Cmd::Finish(FinishKind::Thresh)),
            Some(Cmd::Finish(FinishKind::Post)),
            Some(Cmd::Finish(FinishKind::Dots)),
            Some(Cmd::Finish(FinishKind::Mosaic)),
            None,
            Some(Cmd::Finish(FinishKind::Lines)),
            Some(Cmd::LineOnly),
            Some(Cmd::Finish(FinishKind::Weight)),
            Some(Cmd::Finish(FinishKind::Clean)),
            Some(Cmd::LineTone),
            None,
            Some(Cmd::Finish(FinishKind::Blur)),
            Some(Cmd::Finish(FinishKind::Streak)),
            Some(Cmd::Finish(FinishKind::Burst)),
            Some(Cmd::Finish(FinishKind::Sharp)),
            Some(Cmd::Finish(FinishKind::Smooth)),
            None,
            Some(Cmd::Finish(FinishKind::Paper)),
            Some(Cmd::Finish(FinishKind::Water)),
            Some(Cmd::Finish(FinishKind::Grain)),
            None,
            Some(Cmd::Finish(FinishKind::Shift)),
            Some(Cmd::Finish(FinishKind::Scan)),
            Some(Cmd::Finish(FinishKind::Glitch)),
            None,
            Some(Cmd::Finish(FinishKind::Wash)),
            Some(Cmd::Finish(FinishKind::Bloom)),
            Some(Cmd::Finish(FinishKind::Soft)),
            Some(Cmd::Finish(FinishKind::Rays)),
            Some(Cmd::Finish(FinishKind::Flare)),
            Some(Cmd::Finish(FinishKind::Edge)),
            None,
            Some(Cmd::Crop),
            Some(Cmd::Resample),
            Some(Cmd::Straighten),
            Some(Cmd::ClearBack),
        ],
    ),
    ("動き", &[Some(Cmd::Motion), Some(Cmd::Scene), Some(Cmd::Play), None, Some(Cmd::MotionSample), Some(Cmd::SceneSample)]),
    (
        "文字",
        &[
            Some(Cmd::Tool(Tool::Text)),
            Some(Cmd::EditText),
            None,
            Some(Cmd::Vertical),
            Some(Cmd::Ruby),
            None,
            Some(Cmd::Bend),
            Some(Cmd::Bones),
            Some(Cmd::Letters),
            Some(Cmd::Bounce),
            Some(Cmd::Level),
            None,
            Some(Cmd::ToShape(false)),
            Some(Cmd::ToShape(true)),
        ],
    ),
    (
        "表示",
        &[
            Some(Cmd::ZoomIn),
            Some(Cmd::ZoomOut),
            Some(Cmd::Fit),
            Some(Cmd::FitScreen),
            Some(Cmd::Actual),
            None,
            Some(Cmd::FlipView),
            Some(Cmd::ResetRotation),
            None,
            Some(Cmd::ShowGuides),
            Some(Cmd::Guide(Lay::Center)),
            Some(Cmd::Guide(Lay::Thirds)),
            Some(Cmd::Guide(Lay::Margin)),
            Some(Cmd::Guide(Lay::Columns)),
            Some(Cmd::Guide(Lay::Down)),
            Some(Cmd::Guide(Lay::Across)),
            Some(Cmd::Guide(Lay::Clear)),
            None,
            Some(Cmd::HidePanels),
            Some(Cmd::Books),
            None,
            Some(Cmd::LayersSide),
            Some(Cmd::Look),
            Some(Cmd::Labels),
            Some(Cmd::Pro),
        ],
    ),
    ("ヘルプ", &[Some(Cmd::Coach), Some(Cmd::NextStep), None, Some(Cmd::Find), Some(Cmd::Keys), Some(Cmd::Practice), None, Some(Cmd::Inspect), Some(Cmd::Licenses)]),
];

/// 連動する部品の写しができた時の知らせ
const LINKED: &str = "連動する写しができました。1つ直すと、ほかも同じように変わります";

/// コピーした物。絵の画素も一緒に持つので、別の作品にも貼れる。
pub struct Clipboard {
    /// コピーした作品
    uid: u64,
    layers: Vec<Layer>,
    assets: BTreeMap<Id, Arc<Asset>>,
    /// 他のソフトへ渡した絵。貼る時に、他のソフトの絵と見分けるため
    pub image: (u32, u32, Vec<u8>),
}

/// 選んだ物だけの絵と、作業台での左上の位置。影などのはみ出しも含む。
pub fn picture_of(tab: &Tab, ids: &[Id]) -> Option<(u32, u32, Vec<u8>, Point)> {
    let (d, mut r, at) = only(tab, ids)?;
    let s = r.scenes(&d).remove(0);
    Some((s.width, s.height, s.flatten(), at))
}
/// `ids`だけが、ちょうど収まる大きさの作品。左上にあった点も返す。
pub fn only(tab: &Tab, ids: &[Id]) -> Option<(Document, Renderer, Point)> {
    let ids = tab.doc.top_level(ids);
    let mut d = Document::new("", 1, 1, None);
    d.assets.clone_from(&tab.doc.assets);
    for id in ids {
        let mut l = tab.doc.layer(id)?.clone();
        l.translate(tab.doc.screen(tab.doc.place(id)?.screen)?.origin());
        (l.visible, l.clip) = (true, false);
        d.screens[0].layers.push(l);
    }
    let mut r = Renderer::new(tab.renderer.fonts.clone());
    r.scenes(&d);
    let mut area: Option<Rect> = None;
    d.screens[0].layers.iter().for_each(|l| {
        l.visit(&mut |l| {
            if let Some((px, [x, y])) = r.raster(l).filter(|(px, _)| px.width() > 0) {
                let b = Rect::new(x as f64, y as f64, (x + px.width() as i32) as f64, (y + px.height() as i32) as f64);
                area = Some(area.map_or(b, |a| a.union(b)));
            }
        });
    });
    let a = area?;
    let s = &mut d.screens[0];
    (s.width, s.height) = (a.width().clamp(1.0, 16384.0) as u32, a.height().clamp(1.0, 16384.0) as u32);
    s.layers.iter_mut().for_each(|l| l.translate(-a.origin().to_vec2()));
    Some((d, r, a.origin()))
}

impl App {
    /// 今その命令を使えるか。使えない物はメニューで薄くする。
    pub fn enabled(&self, c: Cmd) -> bool {
        let Some(t) = self.tab() else {
            return matches!(
                c,
                Cmd::New
                    | Cmd::Open
                    | Cmd::LoadPack
                    | Cmd::Home
                    | Cmd::Settings
                    | Cmd::Look
                    | Cmd::Find
                    | Cmd::Keys
                    | Cmd::Inspect
                    | Cmd::Licenses
                    | Cmd::Practice
                    | Cmd::Motion
                    | Cmd::MotionSample
                    | Cmd::Scene
                    | Cmd::SceneSample
                    | Cmd::Batch
            );
        };
        if matches!(c, Cmd::NextStep | Cmd::Renew) {
            return self.job().is_some();
        }
        let one = t.one();
        let is_text = one.is_some_and(|l| matches!(l.content, Content::Text(_)));
        let source = one.and_then(|l| self.source_of(l));
        // 効果には自分の形がないので、縁取りや素材にする命令は使えない
        let formless = !t.sel.is_empty() && t.sel.iter().all(|&i| t.doc.layer(i).is_some_and(|l| l.finish().is_some()));
        if formless
            && matches!(
                c,
                Cmd::AddStroke
                    | Cmd::Shadow
                    | Cmd::Glow
                    | Cmd::Inner
                    | Cmd::Bevel
                    | Cmd::Rim
                    | Cmd::Blur
                    | Cmd::Gradient
                    | Cmd::Style(_)
                    | Cmd::Align(_)
                    | Cmd::Spread(_)
                    | Cmd::FlipH
                    | Cmd::FlipV
                    | Cmd::Transform
                    | Cmd::MarkExport
                    | Cmd::ExportSelected
                    | Cmd::MakePart
                    | Cmd::MakeButton
                    | Cmd::Slice
                    | Cmd::RegionSplit
            )
        {
            return false;
        }
        match c {
            Cmd::Variant => one.is_some_and(Layer::can_vary) || t.sel.len() > 1,
            Cmd::NextVariant | Cmd::PrevVariant | Cmd::ExportVariants => t.doc.has_variants(),
            Cmd::Play => self.page_on(),
            Cmd::LineTone => one.is_some_and(|l| l.finish().is_none() && l.part().is_none()),
            Cmd::Undo => t.history.can_undo() || t.typing.is_some(),
            Cmd::Redo => t.history.can_redo(),
            Cmd::NextTab | Cmd::PrevTab => self.tabs.len() > 1,
            Cmd::Cut
            | Cmd::Copy
            | Cmd::Duplicate
            | Cmd::Delete
            | Cmd::Forward
            | Cmd::Backward
            | Cmd::Front
            | Cmd::Back
            | Cmd::Group
            | Cmd::Clip
            | Cmd::Lock
            | Cmd::Visible
            | Cmd::ExportSelected
            | Cmd::MarkExport
            | Cmd::MakePart
            | Cmd::Align(_) => !t.sel.is_empty() && (c != Cmd::MakePart || one.is_none_or(|l| l.part().is_none())),
            Cmd::MakeButton => !t.sel.is_empty() && one.and_then(Layer::part).is_none_or(|p| p.states.is_none()),
            Cmd::DropStates | Cmd::SetState(_) => one.and_then(Layer::part).is_some_and(|p| p.states.is_some()),
            Cmd::EnterPart | Cmd::LinkCopy | Cmd::LinkCopyTo(_) => one.is_some_and(|l| l.part().is_some()),
            Cmd::LinkSame => {
                // もう全部が連動しているなら、することがない
                t.sel.len() > 1 && t.sel.iter().all(|&i| t.doc.is_part(i)) && {
                    let now = t.doc.linked_with(t.sel[0]);
                    !t.sel.iter().all(|i| now.contains(i))
                }
            }
            Cmd::Unlink => one.is_some_and(|l| !t.linked(l.id).is_empty()),
            Cmd::LeavePart => t.inside.is_some(),
            Cmd::AllPieces => t.doc.screens.len() > 1,
            Cmd::Devices => t.doc.screens.iter().any(|s| s.piece.is_some()),
            Cmd::ExportPiece => t.doc.screen(t.screen).is_some_and(|s| !s.layers.is_empty()),
            Cmd::Seam | Cmd::Seamless => t.doc.screen(t.screen).is_some_and(|s| s.wrap),
            Cmd::TilePiece => self.tile_to_take().is_some(),
            Cmd::Slice => one.is_some() && !is_text,
            Cmd::Slot => t.slot_selected().is_some() || one.is_some_and(|l| matches!(l.content, Content::Shape(_))),
            Cmd::SlotSwap => t.slot_selected().is_some(),
            Cmd::ClearBack | Cmd::LineOnly => self.cut_target().or(self.lone_picture()).is_some(),
            Cmd::CutSpot => self.can_spot(),
            Cmd::Uncut => self.cut_now().is_some(),
            Cmd::Unwarp => self.can_unwarp(),
            Cmd::BookBack => self.removed.is_some(),
            Cmd::SlotInside => t.slot_selected().is_some_and(|i| t.slot_is_full(i)),
            // レイヤーを分けたPSDは、1枚の絵としての大きさを持たない
            Cmd::SlotFit(_) => t.slot_selected().and_then(|i| t.doc.layer(i)?.slot_picture()).is_some_and(|l| !l.is_folder()),
            Cmd::AddStroke | Cmd::Shadow | Cmd::Glow | Cmd::Inner | Cmd::Bevel | Cmd::Rim | Cmd::Blur => !t.sel.is_empty(),
            Cmd::Facets | Cmd::Inline | Cmd::Rough => one.is_some_and(|l| matches!(l.content, Content::Text(_) | Content::Shape(_))),
            Cmd::Join(_) => t.can_join(),
            Cmd::ToShape(each) => t.can_be_shape(each),
            Cmd::Level => one.is_some_and(|l| matches!(&l.content, Content::Text(x) if x.marks.iter().any(|m| !m.is_level()))),
            Cmd::FlipH | Cmd::FlipV => !t.sel.is_empty(),
            Cmd::Style(_) => t.sel.iter().any(|&i| t.doc.layer(i).is_some_and(|l| !l.is_folder())),
            Cmd::RegionKeep | Cmd::RegionCut | Cmd::RegionSplit => t.region.is_some() && !t.sel.is_empty(),
            Cmd::Restore => t.sel.iter().any(|&i| t.doc.layer(i).is_some_and(|l| l.mask.is_some())),
            Cmd::RestoreBit => one.is_some_and(|l| l.mask.is_some()),
            Cmd::Line => t.sel.iter().any(|&i| t.doc.layer(i).is_some_and(|l| matches!(l.content, Content::Shape(_)))),
            Cmd::DropNode | Cmd::TurnNode => self.tool == Tool::Pen && t.drawing.is_none() && t.picked_node().is_some(),
            Cmd::GoOn => self.tool == Tool::Pen && self.can_go_on(),
            Cmd::ResetCurves => one.is_some_and(|l| !l.effects.curves.is_default()),
            Cmd::Gradient => t.sel.iter().any(|&i| t.doc.layer(i).is_some_and(|l| l.fill_ref().is_some())),
            Cmd::ResetAdjust => one.is_some_and(|l| l.effects.adjust != Adjust::default()),
            Cmd::Ungroup => one.is_some_and(Layer::is_folder),
            Cmd::EditText | Cmd::Vertical | Cmd::Ruby | Cmd::Bend | Cmd::Bones | Cmd::Letters | Cmd::Bounce => is_text,
            Cmd::Sai | Cmd::Reload => source.is_some(),
            Cmd::Split => {
                one.is_some_and(|l| !l.is_folder()) && source.is_some_and(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("psd") || e.eq_ignore_ascii_case("psb")))
            }
            Cmd::Spread(_) => t.sel.len() > 2,
            Cmd::DeleteScreen => t.doc.screens.len() > 1,
            _ => true,
        }
    }

    /// 元のファイル。PSDを分けて置いたフォルダの中なら、そのPSD。
    pub fn source_of(&self, l: &Layer) -> Option<std::path::PathBuf> {
        let t = self.tab()?;
        match &l.content {
            Content::Image { asset, .. } => t.doc.assets.get(asset)?.source.as_ref().map(|s| s.path.clone()),
            Content::Folder(f) => f.psd.clone(),
            _ => None,
        }
    }

    pub fn run(&mut self, c: Cmd, ctx: &Context) {
        if !self.enabled(c) {
            if let Some(i) = info(c).filter(|_| self.tab().is_some_and(|t| t.sel.is_empty()) && !matches!(c, Cmd::Undo | Cmd::Redo)) {
                self.say(format!("先にレイヤーを選んでから「{}」を使ってください", i.name.trim_end_matches('…')));
            }
            return;
        }
        if self.page_on() && !self.stage_keeps(c) {
            return;
        }
        // 文字を打ちながら変えられる見た目の命令だけは、打つのを続けられる
        let keeps_typing = matches!(
            c,
            Cmd::AddStroke
                | Cmd::RemoveStroke(_)
                | Cmd::Shadow
                | Cmd::Glow
                | Cmd::Inner
                | Cmd::Bevel
                | Cmd::Facets
                | Cmd::Inline
                | Cmd::Rough
                | Cmd::Bones
                | Cmd::Bend
                | Cmd::Letters
                | Cmd::Bounce
                | Cmd::Level
                | Cmd::Gradient
                | Cmd::Vertical
                | Cmd::Ruby
                | Cmd::Blur
                | Cmd::Style(_)
                | Cmd::ZoomIn
                | Cmd::ZoomOut
                | Cmd::Fit
                | Cmd::FitScreen
                | Cmd::Actual
                | Cmd::FlipView
                | Cmd::ResetRotation
                | Cmd::Look
                | Cmd::Labels
                | Cmd::Pro
        );
        if !keeps_typing {
            self.finish_typing();
        }
        // どの作品にも属さない命令
        match c {
            Cmd::New => return self.open_new(""),
            Cmd::Open => return self.ask = Some(Ask::Open),
            Cmd::Home => return self.home = true,
            Cmd::Coach => return self.call_coach(ctx),
            Cmd::NextStep => return self.step_next(gd_core::work::Mark::Done),
            Cmd::Renew => return self.renew_materials(),
            Cmd::Settings => return self.dialog = Some(Dialog::Settings),
            Cmd::Find => return self.dialog = Some(Dialog::Find { query: String::new(), at: 0 }),
            Cmd::Keys => return self.dialog = Some(Dialog::Keys(Default::default())),
            Cmd::Inspect => return self.dialog = Some(Dialog::Inspect(Default::default())),
            Cmd::Licenses => return self.dialog = Some(Dialog::Licenses(Default::default())),
            Cmd::Practice => return self.open_practice(),
            Cmd::Batch => return self.open_batch(crate::batch::From::Nothing),
            Cmd::Record => return self.start_record(),
            Cmd::Motion => return self.toggle_stage(),
            Cmd::Scene => return self.toggle_cg(),
            Cmd::SceneSample => return self.open_vista(),
            Cmd::MotionSample => return self.open_figure(),
            Cmd::Play => return self.play_page(),
            Cmd::Look => return self.set.dark = !self.set.dark,
            Cmd::ShowGuides => return self.set.guides.show = !self.set.guides.show,
            Cmd::Guide(l) => return self.lay_guides(l),
            Cmd::Labels => return self.set.labels = !self.set.labels,
            Cmd::Pro => return self.set.pro = !self.set.pro,
            Cmd::LayersSide => return self.set.layers_left = !self.set.layers_left,
            Cmd::HidePanels => return self.hidden = !self.hidden,
            Cmd::SwapColors => {
                std::mem::swap(&mut self.color, &mut self.color2);
                self.color_own = true;
                return self.hsv.update(self.color);
            }
            Cmd::Tool(t) => return self.set_tool(t),
            Cmd::Hard | Cmd::Soft => {
                (self.set.use_air, self.set.use_picked) = (c == Cmd::Soft, false);
                return self.set_tool(Tool::Brush);
            }
            Cmd::NextTab | Cmd::PrevTab => {
                let n = self.tabs.len();
                return self.show_tab((self.cur + if c == Cmd::NextTab { 1 } else { n - 1 }) % n);
            }
            Cmd::Save => return self.save(self.cur, None),
            Cmd::SaveTemplate => return self.dialog = Some(Dialog::Template { uid: self.tabs[self.cur].uid, name: self.tabs[self.cur].name.clone() }),
            Cmd::Slot | Cmd::SlotFit(_) | Cmd::SlotInside => return self.run_slot(c),
            Cmd::SaveAs => return self.ask = Some(Ask::SaveAs { uid: self.tabs[self.cur].uid }),
            Cmd::CloseTab => return self.close_tab(self.cur),
            Cmd::Place => return self.ask = Some(Ask::Place),
            Cmd::SlotSwap => return self.ask = Some(Ask::Slot),
            Cmd::ClearBack | Cmd::LineOnly | Cmd::CutSpot | Cmd::Uncut => return self.run_cut(c),
            Cmd::Unwarp => return self.unwarp(),
            Cmd::LoadPack => return self.ask = Some(Ask::Pack),
            Cmd::BookBack => return self.bring_back(),
            Cmd::Export => {
                self.practiced(4);
                return self.dialog = Some(Dialog::Export(crate::dialogs::ExportState::new(self)));
            }
            Cmd::ExportGame => return self.dialog = Some(Dialog::Export(crate::dialogs::ExportState::game())),
            Cmd::AddPiece(_) | Cmd::AllPieces | Cmd::Devices | Cmd::ExportPiece | Cmd::Seam | Cmd::Seamless | Cmd::TilePiece => return self.run_piece(c),
            Cmd::MakePart | Cmd::MakeButton | Cmd::DropStates | Cmd::SetState(_) | Cmd::EnterPart | Cmd::LeavePart | Cmd::Slice | Cmd::MarkExport => return self.run_part(c),
            Cmd::LinkCopy | Cmd::LinkCopyTo(_) | Cmd::LinkSame | Cmd::Unlink => return self.run_link(c),
            Cmd::Join(_) | Cmd::ToShape(_) => return self.run_shapes(c),
            Cmd::Bend | Cmd::Letters | Cmd::Bounce | Cmd::Level => return self.run_letters(c),
            Cmd::Facets | Cmd::Inline | Cmd::Rough | Cmd::Bones => return self.run_ornament(c),
            Cmd::RegionKeep | Cmd::RegionCut | Cmd::RegionSplit => return self.run_region(c),
            Cmd::RestoreBit => {
                self.set_tool(Tool::Eraser);
                self.back = true;
                return self.say("薄く見えている所をなぞると、元に戻ります".into());
            }
            Cmd::GoOn => return self.go_on(),
            Cmd::Ruby => {
                (self.ruby_open, self.hidden, self.fold[1]) = (true, false, false);
                return self.say("右の「ルビ」の欄に、読みを入れてください".into());
            }
            Cmd::ExportSelected => return self.ask = Some(Ask::ExportSelected),
            Cmd::Sai => return self.open_in_sai(),
            Cmd::Reload => return self.reload_selected(),
            Cmd::Split => return self.split_selected(),
            Cmd::Copy => return self.copy(ctx, false),
            Cmd::Cut => return self.copy(ctx, true),
            // 他のソフトでコピーした物も貼れるよう、OSに頼む。届いたらキャンバスが受け取る
            Cmd::Paste => return ctx.send_viewport_cmd(eframe::egui::ViewportCommand::RequestPaste),
            _ => {}
        }
        let cur = self.cur;
        let t = &mut self.tabs[cur];
        let sel = t.doc.top_level(&t.sel);
        let center = t.view.center();
        let mut message = None;
        let mut undoable = false;
        match c {
            Cmd::DropNode => t.picked_node().into_iter().for_each(|i| t.drop_node(i)),
            Cmd::TurnNode => t.picked_node().into_iter().for_each(|i| t.turn_node(i)),
            Cmd::Restore => {
                t.edit_sel("消した部分を元に戻す", None, |l| l.mask = None);
                self.back = false;
                message = Some("消した部分を元に戻しました".into());
            }
            Cmd::Line => {
                let width = self.set.line_width.max(1.0);
                let on = t.sel.iter().filter_map(|&i| t.doc.layer(i)).find_map(|l| if let Content::Shape(s) = &l.content { Some(s.line.is_none()) } else { None });
                t.edit_sel(if on == Some(true) { "線だけにする" } else { "中を塗る" }, None, |l| {
                    if let Content::Shape(s) = &mut l.content {
                        s.line = (on == Some(true)).then_some(width);
                    }
                });
            }
            Cmd::Blur => {
                let on = t.one().is_none_or(|l| l.effects.blur <= 0.0);
                t.edit_sel(if on { "ぼかす" } else { "ぼかしを外す" }, None, |l| l.effects.blur = if on { 8.0 } else { 0.0 });
            }
            Cmd::ResetCurves => t.edit_sel("トーンカーブを元に戻す", None, |l| l.effects.curves = Curves::default()),
            Cmd::Undo | Cmd::Redo => {
                let (done, word) = if c == Cmd::Undo { (t.history.undo(&mut t.doc), "元に戻しました") } else { (t.history.redo(&mut t.doc), "やり直しました") };
                message = done.map(|l| format!("{word}：{l}"));
                t.tidy();
            }
            Cmd::Delete => {
                let names: Vec<String> = sel.iter().filter_map(|&i| t.doc.layer(i)).map(|l| t.doc.layer_name(l)).collect();
                t.edit("削除", None, |d| sel.iter().for_each(|&i| drop(d.remove(i))));
                message = Some(if names.len() == 1 { format!("「{}」を削除しました", names[0]) } else { format!("{}個を削除しました", names.len()) });
                undoable = true;
            }
            Cmd::Duplicate => {
                let mut ids = vec![];
                t.edit("複製", None, |d| {
                    for &i in &sel {
                        let (Some(l), Some(p)) = (d.layer(i).cloned(), d.place(i)) else { continue };
                        let mut n = d.duplicate(&l);
                        n.translate(Vec2::new(20.0, 20.0));
                        ids.push(n.id);
                        d.insert(Place { index: p.index + 1, ..p }, n);
                    }
                });
                t.select(ids);
                if t.sel.iter().any(|&i| !t.linked(i).is_empty()) {
                    return self.say_with(LINKED.into(), "連動をやめる", Cmd::Unlink);
                }
            }
            Cmd::Transform => {
                self.tool = Tool::Select;
                message = Some(if t.sel.is_empty() { "変形したいものをクリックしてください" } else { "角の四角で大きさ、上の丸で向きを変えられます" }.into());
            }
            Cmd::SelectAll => {
                let screen = t.screen;
                let list = match t.inside.and_then(|i| t.doc.layer(i)) {
                    Some(l) => l.children(),
                    None => t.doc.screen(screen).map_or(&[][..], |s| &s.layers),
                };
                let ids = list.iter().filter(|l| l.visible && !l.locked).map(|l| l.id).collect();
                t.select(ids);
            }
            Cmd::Deselect if t.region.is_some() => t.region = None,
            Cmd::Deselect => t.select(vec![]),
            Cmd::Forward | Cmd::Backward | Cmd::Front | Cmd::Back => {
                let label = if matches!(c, Cmd::Forward | Cmd::Front) { "前へ移動" } else { "後ろへ移動" };
                t.edit(label, None, |d| order(d, &sel, c));
                t.reveal = true;
            }
            Cmd::Group => {
                let mut id = None;
                t.edit("フォルダにまとめる", None, |d| id = d.group(&sel));
                t.select(id.into_iter().collect());
            }
            Cmd::Ungroup => {
                let mut ids = None;
                t.edit("まとまりを解除", None, |d| ids = d.ungroup(sel[0]));
                t.select(ids.unwrap_or_default());
            }
            Cmd::Clip => {
                let on = sel.first().and_then(|&i| t.doc.layer(i)).is_some_and(|l| !l.clip);
                t.edit_sel("クリッピングを切り替え", None, |l| l.clip = on);
            }
            Cmd::Lock => {
                let on = sel.first().and_then(|&i| t.doc.layer(i)).is_some_and(|l| !l.locked);
                t.edit_sel(if on { "固定する" } else { "固定を外す" }, None, |l| l.locked = on);
            }
            Cmd::Visible => {
                let on = sel.first().and_then(|&i| t.doc.layer(i)).is_some_and(|l| !l.visible);
                t.edit_sel(if on { "表示する" } else { "隠す" }, None, |l| l.visible = on);
            }
            Cmd::AddScreen => {
                let (right, s) = (t.doc.screens.iter().map(|s| s.rect().x1).fold(0.0, f64::max), t.doc.screen(t.screen).cloned());
                let Some(s) = s else { return };
                let mut id = 0;
                t.edit("画面を追加", None, |d| {
                    id = d.new_id();
                    let name = format!("画面 {}", d.screens.len() + 1);
                    d.screens.push(Screen { id, name, pos: [right as i32 + 80, s.pos[1]], layers: vec![], ..s });
                });
                t.select(vec![]);
                t.screen = id;
                t.view.fit = Some(None);
            }
            Cmd::DuplicateScreen => {
                let (right, s) = (t.doc.screens.iter().map(|s| s.rect().x1).fold(0.0, f64::max), t.doc.screen(t.screen).cloned());
                let Some(s) = s else { return };
                let (from, mut id) = (s.id, 0);
                t.edit("画面を複製", None, |d| {
                    id = d.new_id();
                    d.screens.push(Screen { id, name: format!("{} の写し", s.name), pos: [right as i32 + 80, s.pos[1]], layers: vec![], ..s });
                    // 1つずつ入れて、素材の名前が重ならないようにする
                    for l in &s.layers {
                        let l = d.duplicate(l);
                        d.insert(Place { screen: id, parent: None, index: usize::MAX }, l);
                    }
                    d.copy_cg(from, id);
                });
                t.inside = None;
                t.select(vec![]);
                t.screen = id;
                t.view.fit = Some(None);
            }
            Cmd::DeleteScreen => {
                let id = t.screen;
                t.edit("画面を削除", None, |d| d.screens.retain(|s| s.id != id));
                message = Some("画面を削除しました".into());
                undoable = true;
            }
            Cmd::Check => return self.toggle_check(),
            Cmd::Refit => return self.start_refit(),
            Cmd::EditText => return self.start_typing(),
            Cmd::AddStroke => {
                let k = t.one().map_or(1.0, look_scale);
                t.edit_sel("縁取りを追加", None, |l| {
                    let colors = [0xffffff, 0x1b2057];
                    let n = l.effects.strokes.len();
                    l.effects.strokes.push(Stroke { color: Color::hex(colors[n % 2]), width: (6.0 * k).round().max(1.0), corner: Corner::Round });
                });
                t.target = Target::Stroke(t.one().map_or(0, |l| l.effects.strokes.len().saturating_sub(1)));
                self.practiced(1);
            }
            Cmd::RemoveStroke(n) => {
                t.edit_sel("縁取りを削除", None, |l| {
                    if n < l.effects.strokes.len() {
                        l.effects.strokes.remove(n);
                    }
                });
                t.target = Target::Fill;
            }
            Cmd::Shadow => {
                let (on, k) = (t.one().is_none_or(|l| l.effects.shadow.is_none()), t.one().map_or(1.0, look_scale));
                t.edit_sel("影を切り替え", None, |l| {
                    l.effects.shadow = on.then(|| {
                        let s = gd_core::Shadow::default();
                        gd_core::Shadow { dy: (s.dy * k).round(), blur: (s.blur * k).round(), ..s }
                    })
                });
            }
            Cmd::Glow => {
                let (on, k) = (t.one().is_none_or(|l| l.effects.glow.is_none()), t.one().map_or(1.0, look_scale));
                t.edit_sel("光彩を切り替え", None, |l| l.effects.glow = on.then(|| gd_core::Glow { blur: (14.0 * k).round(), ..Default::default() }));
            }
            Cmd::Finish(k) => return self.add_finish(k),
            Cmd::Compare => return self.compare(),
            Cmd::Crop => return self.crop_screen(),
            Cmd::Resample => return self.start_resample(),
            Cmd::Straighten => return self.start_tilt(),
            Cmd::LineTone => return self.line_tone(),
            Cmd::Variant => return self.make_variant(),
            Cmd::NextVariant => return self.step_variant(false),
            Cmd::PrevVariant => return self.step_variant(true),
            Cmd::ExportVariants => return self.dialog = Some(Dialog::Export(crate::dialogs::ExportState { vary: true, ..Default::default() })),
            Cmd::Inner => {
                let (on, k) = (t.one().is_none_or(|l| l.effects.inner.is_none()), t.one().map_or(1.0, look_scale));
                t.edit_sel("内側の影を切り替え", None, |l| {
                    let s = gd_core::Shadow::INNER;
                    l.effects.inner = on.then(|| gd_core::Shadow { dy: (s.dy * k).round().max(1.0), blur: (s.blur * k).round().max(1.0), ..s })
                });
            }
            Cmd::Rim => {
                // 人物の絵でも細すぎないように、大きさに合わせる
                let side = t.sel.first().copied().and_then(|i| t.bounds(i)).map_or(300.0, |b| b.width().min(b.height()));
                let on = t.one().is_none_or(|l| l.effects.rim.is_none());
                t.edit_sel("リムライトを切り替え", None, |l| {
                    let w = (side * 0.02).clamp(2.0, 40.0).round();
                    l.effects.rim = on.then(|| gd_core::Rim { width: w, blur: (w * 0.4).round().max(1.0), ..Default::default() })
                });
            }
            Cmd::Bevel => {
                let (on, k) = (t.one().is_none_or(|l| l.effects.bevel.is_none()), t.one().map_or(1.0, look_scale));
                t.edit_sel("立体的な縁を切り替え", None, |l| {
                    let b = gd_core::Bevel::default();
                    l.effects.bevel = on.then(|| gd_core::Bevel { size: (b.size * k).round().max(1.0), ..b })
                });
            }
            Cmd::Gradient => {
                let on = matches!(t.one().and_then(Layer::fill_ref), Some(Fill::Gradient { .. }));
                return self.set_fill_kind(if on { 0 } else { 1 });
            }
            Cmd::FillKind(n) => return self.set_fill_kind(n),
            Cmd::Backdrop => return self.put_backdrop(),
            Cmd::Book(p) => return self.toggle_book(Some(p)),
            Cmd::Books => return self.toggle_book(None),
            Cmd::Style(n) => {
                let s = &STYLES[n];
                return self.put_style(s.name, s.fill, &(s.effects)(1.0), s.bones);
            }
            Cmd::Vertical => t.edit_text_in_place("縦書き・横書きを切り替え", |t| t.vertical = !t.vertical),
            Cmd::ResetAdjust => t.edit_sel("色合いを元に戻す", None, |l| l.effects.adjust = Adjust::default()),
            Cmd::FlipH | Cmd::FlipV => {
                let horizontal = c == Cmd::FlipH;
                let (mut leaves, mut folders) = (vec![], vec![]);
                sel.iter().filter_map(|&i| t.doc.layer(i)).for_each(|l| l.visit(&mut |l| if l.is_folder() { folders.push((l.id, t.origin(l.id))) } else { leaves.push(l.id) }));
                let Some(all) = t.bounds_of(&sel) else { return };
                let centers: Vec<(Id, Point, Vec2)> =
                    leaves.iter().filter_map(|&i| Some((i, t.renderer.local_box(&t.doc, t.doc.layer(i)?)?.center(), t.doc.screen(t.doc.place(i)?.screen)?.origin()))).collect();
                t.edit("反転", None, |d| {
                    // フォルダには自分の位置がないので、マスクを裏返す
                    for (i, o) in folders {
                        let c = all.center() - o;
                        let m = if horizontal { Affine::new([-1.0, 0.0, 0.0, 1.0, 2.0 * c.x, 0.0]) } else { Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, 2.0 * c.y]) };
                        d.layer_mut(i).and_then(|l| l.mask.as_mut()).into_iter().for_each(|k| k.at = m * k.at);
                    }
                    for (i, c, o) in centers {
                        let Some(l) = d.layer_mut(i) else { continue };
                        let mut at = l.xf.affine() * c;
                        l.xf.rot = -l.xf.rot;
                        if horizontal {
                            at.x = 2.0 * (all.center().x - o.x) - at.x;
                            l.xf.sx = -l.xf.sx;
                        } else {
                            at.y = 2.0 * (all.center().y - o.y) - at.y;
                            l.xf.sy = -l.xf.sy;
                        }
                        l.xf.pin(c, at);
                    }
                });
            }
            Cmd::Align(e) => {
                let bounds: Vec<(Id, Rect)> = sel.iter().filter_map(|&i| Some((i, t.bounds(i)?))).collect();
                let to = if let [(id, _)] = bounds[..] {
                    t.doc.place(id).and_then(|p| t.doc.screen(p.screen)).map(Screen::rect)
                } else {
                    bounds.iter().map(|b| b.1).reduce(|a, b| a.union(b))
                };
                let Some(r) = to else { return };
                t.edit(if bounds.len() == 1 { "画面に合わせて整列" } else { "整列" }, None, |d| {
                    for (i, b) in &bounds {
                        let v = match e {
                            Edge::Left => (r.x0 - b.x0, 0.0),
                            Edge::Center => (r.center().x - b.center().x, 0.0),
                            Edge::Right => (r.x1 - b.x1, 0.0),
                            Edge::Top => (0.0, r.y0 - b.y0),
                            Edge::Middle => (0.0, r.center().y - b.center().y),
                            Edge::Bottom => (0.0, r.y1 - b.y1),
                        };
                        d.layer_mut(*i).into_iter().for_each(|l| l.translate(Vec2::new(v.0.round(), v.1.round())));
                    }
                });
            }
            Cmd::Spread(x) => {
                let mut b: Vec<(Id, Rect)> = sel.iter().filter_map(|&i| Some((i, t.bounds(i)?))).collect();
                let span = |r: &Rect| if x { (r.x0, r.width()) } else { (r.y0, r.height()) };
                b.sort_by(|p, q| span(&p.1).0.total_cmp(&span(&q.1).0));
                let (first, last) = (span(&b[0].1).0, b.iter().map(|b| span(&b.1).0 + span(&b.1).1).fold(f64::MIN, f64::max));
                let gap = (last - first - b.iter().map(|b| span(&b.1).1).sum::<f64>()) / (b.len() - 1) as f64;
                t.edit("等間隔に並べる", None, |d| {
                    let mut at = first;
                    for (i, r) in &b {
                        let v = (at - span(r).0).round();
                        d.layer_mut(*i).into_iter().for_each(|l| l.translate(if x { Vec2::new(v, 0.0) } else { Vec2::new(0.0, v) }));
                        at += span(r).1 + gap;
                    }
                });
            }
            Cmd::ZoomIn => t.view.change(center, |v| v.zoom *= 1.25),
            Cmd::ZoomOut => t.view.change(center, |v| v.zoom /= 1.25),
            Cmd::Fit => t.view.fit = Some(None),
            Cmd::FitScreen => t.view.fit = Some(Some(t.screen)),
            Cmd::Actual => t.view.change(center, |v| v.zoom = 1.0),
            Cmd::FlipView => {
                t.view.change(center, |v| v.flip = !v.flip);
                message = Some(if t.view.flip { "表示だけを左右反転しています。Hキーで戻ります" } else { "表示の反転を戻しました" }.into());
            }
            Cmd::ResetRotation => t.view.change(center, |v| v.rot = 0.0),
            _ => {}
        }
        if let Some(m) = message {
            self.say(m);
            if undoable && let Some(t) = &mut self.toast {
                t.action = Some(("元に戻す".into(), Cmd::Undo));
            }
        }
    }

    fn copy(&mut self, ctx: &Context, cut: bool) {
        let t = &self.tabs[self.cur];
        let ids = t.doc.top_level(&t.sel);
        if t.region.is_some() {
            return self.copy_region(ctx, cut);
        }
        let layers: Vec<Layer> = ids
            .iter()
            .filter_map(|&i| {
                let mut l = t.doc.layer(i)?.clone();
                l.translate(t.doc.screen(t.doc.place(i)?.screen)?.origin());
                Some(l)
            })
            .collect();
        let image = picture_of(t, &ids).map(|(w, h, px, _)| (w, h, px)).unwrap_or_default();
        self.keep_copy(ctx, layers, image);
        if cut {
            self.run(Cmd::Delete, ctx);
        } else {
            self.say("コピーしました".into());
        }
    }

    /// 囲んだ部分だけをコピーする。
    fn copy_region(&mut self, ctx: &Context, cut: bool) {
        let Some((doc, ids)) = self.region_piece() else { return self.say("囲んだ所に、選んだものがありません".into()) };
        let mut t = Tab::new(0, "", doc, self.fonts.clone());
        t.sel = ids.clone();
        let layers = ids
            .iter()
            .filter_map(|&i| {
                let mut l = t.doc.layer(i)?.clone();
                l.translate(t.origin(i));
                Some(l)
            })
            .collect();
        let image = picture_of(&t, &ids).map(|(w, h, px, _)| (w, h, px)).unwrap_or_default();
        self.keep_copy(ctx, layers, image);
        if cut {
            self.run(Cmd::RegionCut, ctx);
        } else {
            self.say("囲んだ部分をコピーしました".into());
        }
    }

    fn keep_copy(&mut self, ctx: &Context, layers: Vec<Layer>, image: (u32, u32, Vec<u8>)) {
        if image.0 > 0 {
            // sai2など、他のソフトにもそのまま貼れるようにする
            let img = eframe::egui::ColorImage::from_rgba_unmultiplied([image.0 as usize, image.1 as usize], &image.2);
            ctx.send_cmd(OutputCommand::CopyImage(img));
        }
        self.clipboard = Some(Clipboard { uid: self.tabs[self.cur].uid, layers, assets: self.tabs[self.cur].doc.assets.clone(), image });
    }

    pub fn paste(&mut self) {
        let Some(c) = &self.clipboard else { return self.say("コピーしたものがありません".into()) };
        let t = &mut self.tabs[self.cur];
        let (at, uid) = (t.anchor(), t.uid);
        let mut ids = vec![];
        let origin = t.doc.screen(at.screen).map_or(Vec2::ZERO, Screen::origin);
        t.edit("貼り付け", None, |d| {
            let mut layers = c.layers.clone();
            if c.uid != uid {
                d.adopt_links(&mut layers);
            }
            for (n, l) in layers.iter().enumerate() {
                let mut l = d.duplicate(l);
                l.translate(Vec2::new(20.0, 20.0) - origin);
                l.visit_mut(&mut |l| {
                    if let Some(asset) = l.asset_mut()
                        && let Some(a) = c.assets.get(asset)
                        && d.assets.get(asset) != Some(a)
                    {
                        *asset = match d.assets.iter().find(|(_, b)| *b == a) {
                            Some((id, _)) => *id,
                            None => {
                                let id = d.new_id();
                                d.assets.insert(id, a.clone());
                                id
                            }
                        };
                    }
                });
                ids.push(l.id);
                d.insert(Place { index: at.index.saturating_add(n), ..at }, l);
            }
        });
        t.select(ids);
        if t.sel.iter().any(|&i| !t.linked(i).is_empty()) {
            self.say_with(LINKED.into(), "連動をやめる", Cmd::Unlink);
        }
    }

    /// 他のソフトでコピーした絵を貼る。
    pub fn paste_image(&mut self, w: u32, h: u32, px: Vec<u8>) {
        if let Some(c) = &self.clipboard
            && (c.image.0, c.image.1) == (w, h)
        {
            // 自分でコピーした物なら、文字などのまま貼る。受け渡しで色が1だけ変わることがある
            let (mut sum, mut n) = (0u64, 0u64);
            for (a, b) in c.image.2.chunks_exact(4).zip(px.chunks_exact(4)).step_by(7) {
                if a[3] == 255 {
                    sum += (0..3).map(|i| a[i].abs_diff(b[i]) as u64).sum::<u64>();
                    n += 3;
                }
            }
            if sum <= n * 2 {
                return self.paste();
            }
        }
        self.place_picture("貼り付けた絵", None, w, h, Arc::new(px));
    }
}

/// 縁や影の太さを決める倍率。小さい物に太い縁が付くのを防ぐ。
pub fn look_scale(l: &Layer) -> f64 {
    match &l.content {
        Content::Text(t) => (t.size / 80.0).max(0.2),
        Content::Shape(s) => (s.w.min(s.h) / 120.0).clamp(0.3, 6.0),
        Content::Image { .. } | Content::Paint { .. } | Content::Finish(_) | Content::Folder(_) => 1.0,
    }
}

fn order(d: &mut Document, ids: &[Id], c: Cmd) {
    // 上へ動かす時は上の物から動かすと、選んだ物どうしが追い越し合わない
    let mut ids = ids.to_vec();
    if matches!(c, Cmd::Forward | Cmd::Back) {
        ids.reverse();
    }
    let mut limit: Option<(Place, usize)> = None;
    for id in ids {
        let Some(p) = d.place(id) else { continue };
        let Some(l) = d.remove(id) else { continue };
        let len = d.list_mut(p.screen, p.parent).map_or(0, |v| v.len());
        let mut to = match c {
            Cmd::Forward => (p.index + 1).min(len),
            Cmd::Backward => p.index.saturating_sub(1),
            Cmd::Front => len,
            _ => 0,
        };
        if let Some((q, at)) = limit
            && (q.screen, q.parent) == (p.screen, p.parent)
        {
            to = match c {
                Cmd::Forward if to >= at => p.index,
                Cmd::Backward if to <= at => p.index,
                _ => to,
            };
        }
        limit = Some((p, to));
        d.insert(Place { index: to, ..p }, l);
    }
}
