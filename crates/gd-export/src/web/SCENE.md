# 動くイベントCG「@NAME@」

置いた場所いっぱいに絵を出し、揺れや花びらと一緒に、カメラを動かします。画面の形（PC、タブレット、スマートフォン）に合わせて、見せる範囲が変わります。

| ファイル | 中身 |
|---|---|
| `figure.js` | 入口。素のJavaScriptから使う。動く立ち絵と同じ物 |
| `scene.d.ts` | TypeScriptの型。カメラの動きの名前の打ち間違いが分かる |
| `LiveScene.vue` | Vueの部品 |
| `figure.json` | 層、揺れ、カメラの動きの表 |
| @IMAGES@ | 全部の層を詰めた絵。機器に合う方だけを読む |
| `figure.wasm` | 動きの計算 |
| `index.html` | 試し見のページ。ゲームには要らない |
| `LICENSES.txt` | `figure.js`などの使用条件。ゲームと一緒に配る |

`index.html`はファイルを直接開いても動きません。ソフトの「ブラウザーで試す」で開くか、このフォルダで次を動かして、出てきた場所を開きます。

```bash
npx serve
```

## 素のJavaScript

```html
<div id="cg" style="position: fixed; inset: 0"></div>
<script type="module">
  import { load } from "./@FOLDER@/figure.js";
  const cg = await load("./@FOLDER@/", document.querySelector("#cg"));
  cg.shot("@SHOT@");
  cg.on("end", (name) => console.log(name, "が終わった"));
</script>
```

## Vue（Vite）

1. このフォルダを、`public`の中へ置きます。
2. `LiveScene.vue`と`scene.d.ts`を、`src/components/@FOLDER@`などへ写します。

```vue
<script setup lang="ts">
import { ref } from "vue";
import LiveScene from "./components/@FOLDER@/LiveScene.vue";
import type { ShotName } from "./components/@FOLDER@/scene";

const shot = ref<ShotName>("@SHOT@");
const line = ref("");
</script>

<template>
  <div style="position: fixed; inset: 0">
    <LiveScene src="/@FOLDER@/" :shot="shot" :talk="line" />
  </div>
</template>
```

## よく使うこと

```js
cg.effect("@EFFECT@", false);        // 舞う物を止める
cg.talk("ここまで来られたのは、あなたのおかげです。"); // せりふの長さだけ、口を動かす
cg.talk(audio, 2);                    // 2人目の口を、声に合わせる
cg.busy(true);                        // 思考エンジンが動いている間
cg.stop();                            // 場面が終わったら、必ず片付ける
```

- 1回だけのカメラの動きは、終わった所で止まり、揺れと花びらは続きます。
- イベントCGを出している間は、立ち絵の方を`pause()`しておくと軽くなります。
- 画面の外や裏のタブでは止まります。「動きを減らす」設定の機器では、カメラと揺れを止めて、絵だけを見せます。
- ふだんは1秒30コマです。遅れると自動で15コマへ落とし、まだ遅ければ細かさを下げます。

## WASM版のやねうら王と一緒に動かす時

複数のスレッドを使うエンジンには、ページ全体に次の2つの設定が要ります。このフォルダの物も同じサーバーに置けば、そのまま動きます。外のサイトからは何も読みません。

```
Cross-Origin-Embedder-Policy: require-corp
Cross-Origin-Opener-Policy: same-origin
```

## 使用条件

- 絵と動き（@IMAGES@、`figure.json`）は、描いた人の物です。
- `figure.js`、`scene.d.ts`、`figure.wasm`、`LiveScene.vue`はMITライセンスです。`LICENSES.txt`を一緒に配ってください。
