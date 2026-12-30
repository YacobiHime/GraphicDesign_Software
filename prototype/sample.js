// サンプルの絵（sai2で描いたPSDの代わり）と、最初に開く文書。
// 絵はSVGで描いてあり、ver を変えると「sai2で上書き保存した後」の絵になる。
// p はグラデーションなどのidの接頭辞（サムネイルとキャンバスでidを分けるため）。

const ART = {
  night(p, v) {
    const c = v === 1
      ? { a: '#0d1238', b: '#27367f', c: '#6f62ad', d: '#f2ab8d', moon: '#fff4cf', far: '#34357a', mid: '#20255f', near: '#12163f', fore: '#0a0d28' }
      : { a: '#1c0d3d', b: '#5b2a7c', c: '#c9537c', d: '#ffbd74', moon: '#ffe3a3', far: '#5a2b6d', mid: '#3a1c56', near: '#25123f', fore: '#140a26' };
    const r = v === 1 ? 112 : 150;
    let stars = '';
    for (let i = 0; i < 70; i++) {
      const x = (i * 397) % 1280, y = (i * 211) % 400, s = 0.8 + (i % 5) * 0.45;
      stars += `<circle cx="${x}" cy="${y}" r="${s}" fill="#fff" opacity="${0.35 + (i % 4) * 0.18}"/>`;
    }
    const cloud = (x, y, k, o) => `<g transform="translate(${x} ${y}) scale(${k})" fill="#fff" opacity="${o}"><ellipse cx="0" cy="0" rx="150" ry="15"/><ellipse cx="-40" cy="-12" rx="70" ry="18"/><ellipse cx="50" cy="-9" rx="52" ry="14"/></g>`;
    const shoot = v === 2 ? '<path d="M470 96l-120 46M330 60l-70 27" stroke="#fff" stroke-width="3" stroke-linecap="round" opacity=".8"/>' : '';
    return `<defs>
      <linearGradient id="${p}sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${c.a}"/><stop offset=".45" stop-color="${c.b}"/><stop offset=".72" stop-color="${c.c}"/><stop offset=".92" stop-color="${c.d}"/></linearGradient>
      <radialGradient id="${p}halo"><stop offset=".35" stop-color="${c.moon}" stop-opacity=".55"/><stop offset="1" stop-color="${c.moon}" stop-opacity="0"/></radialGradient></defs>
      <rect width="1280" height="720" fill="url(#${p}sky)"/>${stars}${shoot}
      <circle cx="930" cy="220" r="${r * 2.3}" fill="url(#${p}halo)"/><circle cx="930" cy="220" r="${r}" fill="${c.moon}"/>
      <g fill="#e8cf94" opacity=".45"><circle cx="895" cy="190" r="20"/><circle cx="960" cy="255" r="27"/><circle cx="955" cy="165" r="11"/><circle cx="890" cy="265" r="12"/></g>
      ${cloud(1010, 300, 1.1, .5)}${cloud(720, 170, .8, .28)}${cloud(250, 460, 1.3, .16)}
      <path d="M0 560C160 500 300 540 430 520S700 470 860 520 1130 480 1280 530V720H0Z" fill="${c.far}"/>
      <g fill="${c.mid}"><path d="M470 600V470h20v-22l22-40 22 40v22h26v-58l28-56 28 56v58h34v-28l20-38 20 38v28h20v130Z"/><path d="M400 640c60-40 340-46 420 0Z"/></g>
      <g fill="#ffd987"><rect x="506" y="470" width="9" height="15" rx="4"/><rect x="583" y="440" width="10" height="18" rx="5"/><rect x="583" y="490" width="10" height="18" rx="5"/><rect x="646" y="478" width="9" height="15" rx="4"/></g>
      <path d="M0 620C180 560 330 610 520 612S860 560 1010 590s200 0 270-20V720H0Z" fill="${c.near}"/>
      <path d="M620 720c60-70 190-110 330-104s260 40 330 70v34Z" fill="${c.fore}"/>`;
  },
  wizard(p, v) {
    const cape = v === 1 ? ['#5346ad', '#3b3188'] : ['#b0446f', '#87305a'];
    return `<defs><radialGradient id="${p}orb"><stop offset=".1" stop-color="#fffbe0"/><stop offset="1" stop-color="#ffe27a" stop-opacity="0"/></radialGradient></defs>
      <path d="M322 120L302 546" stroke="#8d5d40" stroke-width="11" stroke-linecap="round"/>
      <circle cx="323" cy="104" r="62" fill="url(#${p}orb)"/><path d="M323 66l11 25 27 3-20 18 6 27-24-14-24 14 6-27-20-18 27-3Z" fill="#ffd85e" stroke="#fff6cf" stroke-width="3" stroke-linejoin="round"/>
      <path d="M130 235C86 300 98 400 118 446h166c20-46 28-146-14-211Z" fill="#c6d0fb"/>
      <path d="M152 332C110 400 84 474 70 542q130 34 262 0C318 474 292 400 250 332Z" fill="${cape[0]}"/>
      <path d="M250 332c42 68 68 142 82 210q-46 12-92 16C262 480 262 400 222 332Z" fill="${cape[1]}"/>
      <path d="M186 336l-22 219q38 5 74 0L216 336Z" fill="#f6f0ff"/><path d="M70 542q130 34 262 0" fill="none" stroke="#ffd56b" stroke-width="7"/>
      <path d="M238 350c30 6 58 20 74 44l-12 18c-28-8-54-18-70-34Z" fill="${cape[0]}"/><circle cx="309" cy="402" r="13" fill="#ffe1d0"/>
      <ellipse cx="200" cy="264" rx="72" ry="66" fill="#ffe6d8"/>
      <g fill="#3d2f82"><ellipse cx="174" cy="278" rx="8.5" ry="13"/><ellipse cx="228" cy="278" rx="8.5" ry="13"/></g><g fill="#fff"><circle cx="177" cy="273" r="3.4"/><circle cx="231" cy="273" r="3.4"/></g>
      <g fill="#ffb2a6" opacity=".75"><ellipse cx="156" cy="298" rx="12" ry="6"/><ellipse cx="246" cy="298" rx="12" ry="6"/></g>
      <path d="M192 304q9 8 18 0" fill="none" stroke="#a05252" stroke-width="3.4" stroke-linecap="round"/>
      <path d="M126 268c0-76 148-76 148 0-14-24-30-28-44-12-12-22-40-22-52 2-14-18-36-14-52 10Z" fill="#e4eaff"/>
      <path d="M168 336q32 22 66 0l8 18q-42 22-82 0Z" fill="#ffd56b"/>
      <path d="M116 212C138 124 184 60 276 28c-14 30-24 56-12 84 10 26 18 66 22 100q-84 30-170 0Z" fill="${cape[0]}"/>
      <path d="M264 112c10 26 18 66 22 100q-30 11-62 14c20-40 28-84 40-114Z" fill="${cape[1]}"/>
      <ellipse cx="201" cy="214" rx="136" ry="25" fill="${cape[1]}"/><path d="M121 196q80 30 162 0l3 18q-84 28-168 0Z" fill="#ffd56b"/>`;
  },
};
const ART_SIZE = { night: [1280, 720], wizard: [400, 570] };

const solid = c => ({ t: 'solid', a: c });
const grad = (a, b) => ({ t: 'grad', a, b });
let _n = 0;
const nid = () => 'o' + (++_n).toString(36) + Math.random().toString(36).slice(2, 5);

function base(type, name, x, y, w, h, more) {
  return Object.assign({ id: nid(), type, name, x, y, w, h, rot: 0, op: 100, blend: 'normal', vis: true, lock: false, clip: false, er: [], crop: null }, more);
}
const mkShape = (name, kind, x, y, w, h, more) => base('shape', name, x, y, w, h, Object.assign({ kind, radius: 0, fill: solid('#3f6fd8'), strokes: [], shadow: null, glow: null }, more));
const mkText = (text, x, y, size, more) => base('text', '', x, y, 10, 10, Object.assign({ text, size, font: 'Noto Sans JP', ls: 0, lh: 1.25, align: 'left', vertical: false, fill: solid('#ffffff'), strokes: [], shadow: null, glow: null }, more));
const mkImage = (name, src, file, x, y, w, h, more) => base('image', name, x, y, w, h, Object.assign({ src, file, ver: 1, adj: { b: 100, s: 100, h: 0 } }, more));
const mkFolder = (name, items, more) => base('folder', name, 0, 0, 0, 0, Object.assign({ items, open: true, part: false }, more));
const mkStates = () => ({ hover: { b: 118, s: 110, dy: 0, op: 100 }, press: { b: 82, s: 100, dy: 4, op: 100 }, off: { b: 90, s: 0, dy: 0, op: 55 } });
const mkPart = (name, file, items, more) => mkFolder(name, items, Object.assign({ part: true, open: false, state: 'normal', states: null, slice: null, exp: true, out: file }, more));

function sampleDoc() {
  const btn = (label, file, y) => mkPart(`ボタン「${label}」`, file, [
    mkShape('ボタンの形', 'rect', 96, y, 340, 76, { radius: 38, fill: grad('#4a62d8', '#23308c'), strokes: [{ c: '#ffd978', w: 4 }, { c: '#141a4a', w: 3 }], shadow: { c: '#000000', op: 45, x: 0, y: 6, b: 6 } }),
    mkText(label, 0, 0, 34, { font: 'M PLUS Rounded 1c', ls: 4, strokes: [{ c: '#1b2468', w: 3 }], _center: [266, y + 38] }),
  ], { states: mkStates(), slice: { l: 52, t: 40, r: 52, b: 40 } });
  const slot = (x, name, file, items) => mkPart(`アイテム枠（${name}）`, file, [
    mkShape('枠', 'rect', x, 210, 150, 150, { radius: 22, fill: grad('#2f3a86', '#1a2057'), strokes: [{ c: '#ffd978', w: 4 }] }), ...items], { slice: { l: 30, t: 30, r: 30, b: 30 } });
  const doc = {
    name: '月夜の魔法使い_UI', boards: [
      { id: 'b1', name: 'タイトル画面', x: 0, y: 0, w: 1280, h: 720, bg: '#0d1238', items: [
        mkImage('背景', 'night', '背景.psd', 0, 0, 1280, 720),
        mkImage('魔法使い', 'wizard', '魔法使い.psd', 790, 118, 400, 570),
        mkFolder('メニュー', [btn('設定', 'btn_settings', 612), btn('つづきから', 'btn_continue', 516), btn('はじめる', 'btn_start', 420)]),
        mkText('〜 ひとりぼっちの夜間飛行 〜', 104, 344, 27, { font: 'M PLUS Rounded 1c', ls: 2, strokes: [{ c: '#1a1f5c', w: 3 }] }),
        mkText('月夜の\n魔法使い', 84, 44, 118, { font: 'Dela Gothic One', ls: 2, lh: 1.2, fill: grad('#ffffff', '#ffe49a'), strokes: [{ c: '#4a3aa8', w: 8 }, { c: '#ffffff', w: 5 }], shadow: { c: '#0a0d2e', op: 60, x: 0, y: 8, b: 6 }, exp: true, out: 'logo' }),
        mkText('Ver. 1.0.0', 1150, 678, 18, { op: 80 }),
      ] },
      { id: 'b2', name: 'UI素材', x: 1400, y: 0, w: 640, h: 720, bg: null, items: [
        mkPart('会話ウィンドウ', 'talk_window', [
          mkShape('枠', 'rect', 40, 440, 560, 220, { radius: 26, fill: grad('#27307a', '#141a4a'), strokes: [{ c: '#ffd978', w: 4 }, { c: '#0c1033', w: 3 }] }),
          mkText('こんばんは。\nいい月だね。', 76, 500, 32, { font: 'M PLUS Rounded 1c' }),
          mkShape('名札', 'rect', 66, 412, 190, 54, { radius: 27, fill: solid('#ffd978'), strokes: [{ c: '#0c1033', w: 3 }] }),
          mkText('魔法使い', 0, 0, 26, { font: 'M PLUS Rounded 1c', fill: solid('#1b2057'), _center: [161, 439] }),
        ], { slice: { l: 60, t: 60, r: 60, b: 60 } }),
        slot(410, '月', 'item_moon', [mkShape('月', 'moon', 442, 240, 88, 92, { fill: grad('#fff6c9', '#ffc94d') })]),
        slot(235, 'しずく', 'item_drop', [mkShape('しずく', 'drop', 278, 236, 64, 98, { fill: grad('#c8f1ff', '#4aa5ee') })]),
        slot(60, '星', 'item_star', [mkShape('星', 'star', 85, 233, 100, 100, { fill: grad('#fff3b0', '#ffb52e') })]),
        mkPart('HPゲージ', 'gauge_hp', [
          mkShape('枠', 'rect', 60, 70, 500, 60, { radius: 30, fill: solid('#141a4a'), strokes: [{ c: '#ffd978', w: 4 }] }),
          mkShape('中身', 'rect', 140, 82, 300, 36, { radius: 18, fill: grad('#ff9db0', '#e2466b') }),
          mkText('HP', 82, 80, 32, { font: 'M PLUS Rounded 1c', fill: solid('#ffd978') }),
        ], { slice: { l: 90, t: 30, r: 36, b: 28 } }),
      ] },
    ],
  };
  // 素材ボードは左上を(0,0)として書いてあるので、文書座標へずらす
  const shift = (list, dx) => list.forEach(o => { if (o._center) o._center[0] += dx; o.x += dx; if (o.items) shift(o.items, dx); });
  shift(doc.boards[1].items, 1400);
  return doc;
}

const PRESETS = [
  { cat: 'ゲームUI', name: 'ゲーム画面（フルHD）', w: 1920, h: 1080, note: 'PC・家庭用ゲーム機向け' },
  { cat: 'ゲームUI', name: 'ゲーム画面（HD）', w: 1280, h: 720, note: '軽めのPCゲーム向け' },
  { cat: 'ゲームUI', name: 'スマホ縦画面', w: 1080, h: 1920, note: '縦持ちのゲーム向け' },
  { cat: 'ゲームUI', name: 'UI素材シート', w: 1024, h: 1024, note: 'ボタンや枠だけを作る', clear: true },
  { cat: 'イラスト', name: '絵の大きさに合わせる', w: 1600, h: 1200, note: '選んだPSDと同じ大きさ', psd: true },
  { cat: 'イラスト', name: 'SNS投稿 横長', w: 1600, h: 900, note: '16:9' },
  { cat: 'イラスト', name: 'サムネイル', w: 1280, h: 720, note: '動画の表紙' },
  { cat: 'アイコン', name: 'アプリアイコン', w: 1024, h: 1024, note: '小さくしても見える形に', clear: true },
  { cat: 'アイコン', name: 'アイテムアイコン', w: 256, h: 256, note: '背景は透明', clear: true },
];

const FONTS = ['Noto Sans JP', 'Dela Gothic One', 'M PLUS Rounded 1c', 'RocknRoll One', 'Shippori Mincho', 'DotGothic16', 'Yusei Magic'];

// 見た目のまとめ設定。sは縁取り（内側から外側へ）。
const STYLES = [
  { n: 'なし', fill: null, s: [], sh: null, g: null },
  { n: '白フチ', fill: solid('#e2466b'), s: [{ c: '#ffffff', w: 7 }], sh: { c: '#000000', op: 35, x: 0, y: 4, b: 5 }, g: null },
  { n: '二重フチ', fill: grad('#ffffff', '#ffe49a'), s: [{ c: '#4a3aa8', w: 7 }, { c: '#ffffff', w: 5 }], sh: null, g: null },
  { n: '金', fill: grad('#fff6c2', '#d9962a'), s: [{ c: '#5a3208', w: 5 }], sh: { c: '#000000', op: 50, x: 0, y: 5, b: 4 }, g: null },
  { n: 'ネオン', fill: solid('#ffffff'), s: [{ c: '#ff4fa8', w: 2 }], sh: null, g: { c: '#ff4fa8', b: 14 } },
  { n: 'ポップ', fill: solid('#ffdf3d'), s: [{ c: '#1f1f3a', w: 6 }], sh: { c: '#1f1f3a', op: 100, x: 6, y: 6, b: 0 }, g: null },
];

// 2つ目の見本。sai2の絵に文字を入れて仕上げる使い方。
function sampleDoc2() {
  return { name: 'イベントCG_文字入れ', boards: [{ id: 'c1', name: 'イベントCG', x: 0, y: 0, w: 1280, h: 720, bg: '#000000', items: [
    mkImage('背景', 'night', '背景.psd', 0, 0, 1280, 720, { ver: 2 }),
    mkImage('魔法使い', 'wizard', '魔法使い.psd', 170, 60, 470, 670, { ver: 2 }),
    mkShape('夕焼けの光', 'rect', 0, 0, 1280, 720, { fill: grad('#ff8a5c', '#5a2a8c'), blend: 'overlay', op: 45 }),
    mkText('月が、\nきれいだ。', 930, 90, 84, { font: 'Shippori Mincho', vertical: true, ls: 8, lh: 1.5, shadow: { c: '#2a0f3f', op: 80, x: 0, y: 4, b: 16 } }),
  ] }] };
}
