# 1. 調査

調べた日: 2026年12月30日

**根拠の強さについて**: Adobeの公式ヘルプは本文を直接読めませんでした（自動取得が拒否されるため）。PhotoshopとIllustratorの記述は、提供いただいた画面17枚と、検索結果に出た公式ページの概要に基づきます。sai2の記述は、SYSTEMAX公式ページの本文を確認しています。

## 1.1 PhotoshopとIllustratorの画面

2つのソフトは、画面の骨組みがほぼ同じです。違うのは、扱うものの考え方です。

| | Photoshop | Illustrator | このソフトでの扱い |
|---|---|---|---|
| 左 | ツール | ツール | 同じ位置に置く。名前を文字で表示 |
| 上 | オプションバー（道具の設定） | コントロールバー（選んだものの設定） | 1本にまとめる。選んだものがあればその設定、なければ道具の設定 |
| 右 | 色、プロパティ、レイヤー | プロパティ、レイヤーほか | 色・プロパティ・レイヤーの3つに絞る |
| キャンバス上 | 次の操作を示す[コンテキストタスクバー](https://helpx.adobe.com/photoshop/using/contextual-task-bar.html) | 同様のバー | 「次にできること」として採用 |
| 書き出す単位 | 主に1枚のキャンバス | [アートボード](https://helpx.adobe.com/illustrator/using/workspace-basics.html)を並べる | Illustrator式。名前は「画面」 |
| 物の考え方 | レイヤーに画素を描く | 物を並べ、後から直す | Illustrator式。sai2の絵は画素のまま置く |

- Illustratorの[プロパティパネル](https://helpx.adobe.com/in/illustrator/using/properties-panel.html)は、選んだものと道具で中身が変わり、何も選んでいない時は文書の設定になります。同じ仕組みを使います。
- Photoshopは[Tabキーでパネルを隠せます](https://helpx.adobe.com/photoshop/using/workspace-basics.html)。これも同じにします。

## 1.2 初心者がつまずく所

| つまずき | 出典 | 対策 |
|---|---|---|
| 背景レイヤーが固定されていて動かせない | [Adobe Learn](https://www.adobe.com/learn/photoshop/web/ps-layers-basics) | 最初から固定されたレイヤーを作らない |
| ボタンが多すぎて圧倒される | [ライフハッカー](https://www.lifehacker.jp/article/170318_beginners_photoshop_skills/)、[@IT](https://atmarkit.itmedia.co.jp/ait/articles/1404/22/news106.html) | 道具は11個。設定は「かんたん・くわしい」で切替 |
| 袋文字に手順が要る（線を塗りの後ろへ移す） | [パソコン工房](https://www.pc-koubou.jp/magazine/27392) | 縁取りは最初から文字の外側に付く。何重でも可 |
| 拡大すると線の太さだけ変わらず、印象が崩れる | [Adobe](https://www.adobe.com/jp/creativecloud/roc/blog/design/quiz-challenge/ui-icon.html) | 均等に拡大した時は、縁取りも一緒に太くする |

## 1.3 sai2

出典は[開発室](https://www.systemax.jp/ja/sai/devdept.html)、[Ver.2の更新履歴](https://www.systemax.jp/ja/sai/history_v2.txt)、[2026-07-02版以降の更新履歴](https://www.systemax.jp/ja/sai/history_20260702.txt)です。

**`.sai2`は直接読めません。** 読み取り用のライブラリは見つかりませんでした。旧形式の`.sai`用なら[libsai](https://github.com/Wunkolo/libsai)があります。そこで、sai2が保存できる**PSDで受け渡します**。

PSDの受け渡しで分かっていること:

- sai2のPSD対応は「基本的なレイヤー構造・ピクセルデータ・レイヤーマスクのみ」です。文字レイヤーは対応が難しいと明記されています。
- sai2の合成モードには、不透明度がPhotoshopの「塗り」として保存されるものがあります。対応は[技術設計](03-architecture.md#34-sai2のpsdを読む)に載せました。
- 2026年の大規模改修版には、PSD保存の不具合が直っていない版があります。**2026-07-02bの安定版か、2026-09-02版以降**を使ってください。

| 版 | 直された不具合 |
|---|---|
| 2026-07-05 | レイヤーフォルダがあると不正なファイルになる |
| 2026-07-06 | レイヤーマスクがあると不正なファイルになる |
| 2026-07-29 | マスクの位置が左右にずれる |
| 2026-09-02 | 読み込める階層の上限 |

キー操作は[defkeyの一覧](https://defkey.com/paint-tool-sai-shortcuts)を参考にしました。版の記載がないため、sai2の実物での確認が必要です。

## 1.4 似たソフト

作り始める前に、既にあるものを知っておくと役に立ちます。

| ソフト | 特徴 | このソフトとの違い |
|---|---|---|
| [Affinity](https://www.affinity.studio/) | 2025年10月に、ベクター・画像・レイアウトを1つのアプリに統合。個人は無料。Windows対応 | 完成度は高い。sai2の保存を受けて更新する流れや、ゲーム用の状態別書き出しに特化してはいない |
| [PhotoCraft](https://github.com/storytold/photocraft) | Rust＋egui＋wgpuのPhotoshop風ソフト。MIT/Apache-2.0。初期開発段階 | 技術構成がほぼ同じで、実装の参考になる |
| [Graphite](https://github.com/GraphiteEditor/Graphite) | Rust製。処理をノードでつなぐ方式。MIT/Apache-2.0 | 仕組みが高度で、初心者向けの目標とは方向が違う |

自作する意味があるのは、次の3つを1本の流れにまとめる所です。

1. sai2で上書き保存すると、置いた絵がすぐ変わる
2. 日本語で、経験がなくても文字入れと縁取りができる
3. ボタンの状態や伸び縮みの情報ごと、ゲームに渡せる

## 1.5 ゲームへの渡し方

ボタンや枠を伸ばすための「9スライス」には、エンジン共通の決まりが見つかりませんでした。[TexturePackerの説明](https://www.codeandweb.com/texturepacker/knowledgebase/nine-scale-borders)にあるとおり、エンジンごとに数値の順番や名前が違います。そこで自前の`layout.json`に上下左右を名前付きで書き、必要になったエンジン用の変換を後から足します。
