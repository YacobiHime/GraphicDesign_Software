# 動く立ち絵「@NAME@」

ゲームから場面の名前を呼ぶと、動きと表情が変わります。

| ファイル | 中身 |
|---|---|
| `figure.js` | 入口。素のJavaScriptから使う |
| `figure.d.ts` | TypeScriptの型。場面や表情の名前の打ち間違いが分かる |
| `LiveFigure.vue` | Vueの部品 |
| `figure.json` | パーツ、動き、表情、場面の表 |
| @IMAGES@ | 全部のパーツを詰めた絵。機器に合う方だけを読む |
| `figure.wasm` | 動きの計算 |
| `index.html` | 試し見のページ。ゲームには要らない |
| `LICENSES.txt` | `figure.js`などの使用条件。ゲームと一緒に配る |

`index.html`はファイルを直接開いても動きません。ソフトの「ブラウザーで試す」で開くか、このフォルダで次を動かして、出てきた場所を開きます。

```bash
npx serve
```

## 素のJavaScript

```html
<div id="mina" style="width: 320px; height: 480px"></div>
<script type="module">
  import { load } from "./@FOLDER@/figure.js";
  const mina = await load("./@FOLDER@/", document.querySelector("#mina"));
  mina.scene("@SCENE@");
</script>
```

## Vue（Vite）

1. このフォルダを、`public`の中へ置きます。
2. `LiveFigure.vue`と`figure.d.ts`を、`src/components`などへ写します。

```vue
<script setup lang="ts">
import { ref } from "vue";
import LiveFigure from "./components/LiveFigure.vue";
import type { SceneName } from "./components/figure";

const scene = ref<SceneName>("@SCENE@");
const mood = ref(0);
const thinking = ref(false);
</script>

<template>
  <div style="width: 320px; height: 480px">
    <LiveFigure src="/@FOLDER@/" :scene="scene" :mood="mood" :busy="thinking" />
  </div>
</template>
```

2人目も、`src`を変えた`<LiveFigure>`をもう1つ置くだけです。名前の型は写した方の人の物になるので、場面の名前を揃えておくと楽です。

## 将棋のゲームとつなぐ見本

立ち絵は、盤面にもエンジンにも触りません。ゲームの側で分かったことを伝えるだけです。

```js
import { moodFromScore } from "./@FOLDER@/figure.js";

// 立ち絵の人が指した時、相手が指した時
function onMove({ mine, check, unlikely }) {
  if (check) mina.scene(mine ? "王手をかけた" : "王手をかけられた");
  else if (!mine && unlikely) mina.scene("意外な手"); // 人間の指し手の予測で、起こりにくいと出た手
  else if (mine) mina.scene("指す");
}

// 思考の始まりと終わり。考えている間は、コマ数を落としてCPUを譲る
function onThink(start) {
  mina.busy(start);
  mina.scene(start ? "考える" : "相手の番");
}

// エンジンの info 行。score cp は手番の側から見た値なので、立ち絵の人から見た値に直して渡す
function onInfo({ cp, mate, turnIsMine }) {
  const score = mate != null ? (mate > 0 ? Infinity : -Infinity) : cp;
  mina.mood(moodFromScore(turnIsMine ? score : -score));
}

function onEnd(result) {
  mina.scene(result === "win" ? "勝ち" : result === "resign" ? "投了" : "負け");
}
```

- 続く場面（考える、勝ちなど）は、次の場面を呼ぶまで続きます。1回だけの場面は、終わると「待機」に戻ります。
- 同じ場面を何度呼んでも、続く場面は途中から始め直しません。

## WASM版のやねうら王と一緒に動かす時

複数のスレッドを使うエンジンには、ページ全体に次の2つの設定が要ります。このフォルダの物も同じサーバーに置けば、そのまま動きます。外のサイトからは何も読みません。

```
Cross-Origin-Embedder-Policy: require-corp
Cross-Origin-Opener-Policy: same-origin
```

- 立ち絵は、1人につき1つのスレッドだけを使います。エンジンのスレッド数は、CPUの数より1つか2つ少なくすると、盤面も立ち絵も滑らかです。
- ふだんは1秒30コマです。遅れると自動で15コマへ落とし、まだ遅ければ絵を小さくします。余裕ができると戻ります。
- 画面の外や裏のタブでは止まります。「動きを減らす」設定の機器では、揺れを止めて表情だけを変えます。

## 使用条件

- 絵と動き（`@IMAGES_PLAIN@`、`figure.json`）は、描いた人の物です。
- `figure.js`、`figure.d.ts`、`figure.wasm`、`LiveFigure.vue`はMITライセンスです。`LICENSES.txt`を一緒に配ってください。
