# 3. 技術設計

版の番号は2026年12月30日に確認したものです。「未検証」と書いた所は、[最初の技術検証](04-roadmap.md#p0-技術検証)で確かめます。

## 3.1 使う技術

| 役割 | 採用 | 理由 |
|---|---|---|
| 言語 | Rust（安定版） | 速さと、画素を扱う時の安全性。1つのexeで配れる |
| 画面のUI | [egui](https://github.com/emilk/egui) / eframe 0.38 | パネルの多い道具に向く。PhotoCraftという近い先行例がある |
| パネルの分割 | egui_tiles 0.19 | egui 0.38に対応 |
| 画像の合成 | wgpu（eframeと同じ版） | WindowsではDirect3D 12を使える |
| 図形・文字の輪郭 | kurbo、vello_cpu 0.5 | 縁取りの計算と、なめらかな塗り |
| 文字の配置 | parley 0.14、swash | 横書きは任せ、縦書きは自前で並べる |
| PSD | [ag-psd](https://crates.io/crates/ag-psd) 0.3（MIT） | 合成モード・「塗り」・クリッピングを読み書きできた（3.4） |
| PNG・JPEG、SVG | image 0.25、resvg/usvg 0.51 | 広く使われている |
| 更新の監視 | notify 9 | sai2の上書き保存を検知する |
| アトラス | etagere | 素材を1枚に詰める |

### UIの部品で迷った点

| 候補 | 良い点 | 気になる点 |
|---|---|---|
| **egui（採用）** | 自由に描けて、wgpuの画像をそのまま表示できる | 日本語入力は改善が続いている途中 |
| iced 0.14、Slint 1.19 | 作りが整理されている | [2025年4月の調査](https://www.boringcactus.com/2025/04/13/2025-survey-of-rust-gui-libraries.html)で日本語入力に問題があった |
| gpui 0.3 | 日本語入力ができる（同調査） | 文字入力欄などの部品を自分で作る必要がある |
| Tauri（Web画面） | 試作をほぼ流用でき、日本語入力も安定 | 大きな絵と筆圧の受け渡しが重くなりやすい |

一番の不安は**eguiでの日本語入力**です。文字入れが主な用途なので、最初にWindowsの実機で確かめます。問題があれば、キャンバス上の文字編集だけWindows標準の入力欄を重ねます。それでも駄目なら、UIの部品を選び直します。どちらになっても、下の`gd-core`などはそのまま使えます。

## 3.2 プログラムの構成

```mermaid
flowchart TD
  app[gd-app<br>画面・道具・キー] --> render[gd-render<br>合成と描画]
  app --> io[gd-io<br>保存・PSD・監視]
  app --> export[gd-export<br>PNG・SVG・JSON]
  app --> pen[gd-pen<br>Windowsの筆圧]
  export --> render
  render --> text[gd-text<br>文字の配置と輪郭]
  render --> core[gd-core<br>作品のデータ・操作・元に戻す]
  text --> core
  io --> core
```

- `gd-core`は、画面にもWindowsにも依存しません。UIを替えても使え、自動テストもしやすくなります。
- 画面表示と書き出しは、どちらも`gd-render`を通します。見た目と書き出し結果がずれるのを防ぐためです。

## 3.3 作品のデータ

```rust
struct Document { screens: Vec<Screen>, assets: Vec<Asset>, swatches: Vec<Color> }

/// 書き出す枠。Illustratorのアートボードにあたる
struct Screen { name: String, rect: Rect, background: Option<Color>, layers: Vec<LayerId> }

struct Layer {
    name: String,
    visible: bool, locked: bool, opacity: f32, blend: BlendMode, clip_to_below: bool,
    transform: Affine,
    mask: Option<TileImage>,      // 消しゴムと切り抜き。元の絵は変えない
    effects: Effects,             // 縁取り（何重でも）、影、光彩、色合い
    export: Option<ExportSetting>,
    content: Content,
}

enum Content {
    Linked { asset: AssetId },                    // sai2のPSDなど、外の絵
    Paint  { tiles: TileImage },                  // 加筆
    Text   { spans: Vec<Span>, vertical: bool },
    Shape  { path: PathData, fill: Fill },
    Folder { children: Vec<LayerId> },            // 整理用
    Part   { children: Vec<LayerId>, states: States, nine_slice: Option<Insets> },
}
```

**色**: 8bitのsRGBで持ち、値はそのまま合成します。光の量に直してから混ぜる方式は使いません。sai2やPhotoshopの標準の見え方に合わせるためです。

**元に戻す**: 操作ごとに「行う・戻す」の組を記録します。画素は256×256の区切りで持ち、変わった区切りだけを残すので、大きな絵でもメモリを使いすぎません。

**表示の速さ**: 図形・文字・効果は、描いた結果をレイヤーごとに取っておき、変わった所だけ描き直します。目標は、4000×4000・20レイヤーで移動や拡大が引っかからないことです。

### 保存ファイル

中身はzipです。壊れた時に、ふつうの解凍ソフトで絵を取り出せます。

```
作品.（拡張子は名前と一緒に決める）
├ document.json     レイヤー、文字、図形、設定
├ paint/*.png       加筆とマスク
├ assets/*          置いた絵の写し
└ preview.png       一覧に出す絵
```

- 置いた絵は、元の場所と写しの両方を持ちます。PSDを移動や削除しても作品は開けます。
- 保存は、別名で書き終えてから置き換えます。途中で止まっても前の版が残ります。数分ごとの自動控えも作ります。
- 使った書体がないPCで開いた時は、代わりの書体で表示して知らせます。

## 3.4 sai2のPSDを読む

### ag-psdを試した結果

4000×4000、17レイヤー、82MBのPSDを作って読み直しました（Linuxで計測）。

| 項目 | 結果 |
|---|---|
| 全部を読む | 0.76秒 |
| 構造だけ読む | 0.024秒 |
| 日本語の名前、フォルダ、クリッピング、合成モード、不透明度 | 保たれた |
| 画素 | 調べた1レイヤーで完全に一致 |

これは**同じライブラリで書いたPSD**の結果です。**sai2が保存した実物のPSDでは未検証**です。

### 合成モードの対応

[sai2の更新履歴](https://www.systemax.jp/ja/sai/history_v2.txt)による対応です。

| sai2 | PSDの中 | 不透明度の保存先 |
|---|---|---|
| 陰影 | 焼き込み（リニア） | 塗り |
| 発光 | 覆い焼き（リニア） | 塗り |
| 陰影・発光（明暗） | リニアライト | 塗り |
| 焼き込み | 焼き込みカラー | 塗り |
| 覆い焼き | 覆い焼きカラー | 塗り |
| 焼き・覆い | ビビッドライト | 塗り |
| 通常・乗算・スクリーンなど | 同じ名前 | 不透明度 |

「塗り」の6つは「透明シェイプレイヤー」もオフで保存されます。ふつうの不透明度と同じ計算にすると、色が変わります。計算式は実物のPSDの完成画像と比べて決めます。

### 自動更新

1. ファイル単体ではなく、入っているフォルダを監視します。別名で書いてから置き換える保存方法でも見逃しません。
2. 大きさの変化が止まってから読みます。読めなければ少し待って、やり直します。
3. 読み終えるまでは前の絵を表示します。失敗しても、作品の絵は消えません。

## 3.5 書き出し

`layout.json`の例です。試作の書き出し画面にも、同じ形で表示されます。

```json
{
  "version": 1,
  "document": "月夜の魔法使い_UI",
  "images": [
    {
      "name": "btn_settings",
      "state": "normal",
      "files": { "1x": "btn_settings_normal.png", "2x": "btn_settings_normal@2x.png" },
      "size": [374, 110],
      "screen": "タイトル画面",
      "position": [79, 601],
      "nineSlice": { "left": 69, "top": 51, "right": 69, "bottom": 63 }
    }
  ]
}
```

- 座標は1倍の画素数で、原点は画面の左上です。`size`には縁取りと影を含みます。
- `state`は`normal`、`hover`、`press`、`off`の4つです。
- SVGでは、文字を輪郭に変えます。絵や影など、SVGで同じ見た目にできないものは画像として埋め込みます。

## 3.6 難しい所と対策

| 難しい所 | 分かっていること | 対策 |
|---|---|---|
| 日本語入力 | eguiは0.34〜0.38で改善が続いた。以前あったTabキーの問題が直ったかは不明 | 実機で検証。駄目ならWindows標準の入力欄を重ねる |
| 筆圧 | eguiが使うwinit 0.30では、ペンの情報が一部落ちる | Windowsのペン入力（WM_POINTER）を`gd-pen`で直接受ける。古いタブレット用にWinTabも設定で選べるようにし、同時には使わない |
| 縦書き・ルビ | parleyとcosmic-textには、縦組みもルビも見当たらない | 縦書き用の字形と送り幅を書体から読み、自前で並べる。最初の版には入れない |
| 合成の見た目 | sai2・Photoshopと計算が少し違うと色がずれる | 標準はPSD内の完成画像を使う。分けて置く時は差を調べて知らせる |
| 縁取りの角 | とがった字で角が突き出る | 丸い角を標準にし、選べるようにする |
