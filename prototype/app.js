// UI試作の本体。Rust版の「操作の見本」なので、速度や保存は作り込んでいない。
const S = {
  files: [], cur: 0, tool: 'select', shape: 'rect', sel: [], bsel: 'b1', iso: null, view: { x: 0, y: 0, z: .6, r: 0, f: 1 },
  col: '#ffffff', col2: '#1b2057', hsv: [0, 0, 1], target: 'fill.a', brush: { size: 14, op: 100 }, eraser: { size: 40 }, marq: null, pen: null, editing: null, hover: null, guides: [], mouse: null, space: false,
  ui: { layout: 'ps', look: 'dark', labels: true, pro: false, coach: true }, done: [0, 0, 0, 0], X: { s1: true, s2: true, s3: false, fmt: 'PNG', states: true, json: true, atlas: false, dir: 'D:\\game\\ui' }, clip: null,
};
let H, IX = new Map(), drag = null;
const doc = () => S.files[S.cur].doc;
const stage = $('#stage'), cv = $('#cv'), ov = $('#ov'), app = $('#app');
const clone = o => JSON.parse(JSON.stringify(o));

// ============ 文書の操作 ============
function reindex() {
  IX = new Map();
  const walk = (list, board, par) => list.forEach(o => { IX.set(o.id, { o, list, board, par }); if (o.items) walk(o.items, board, [...par, o]); });
  doc().boards.forEach(b => walk(b.items, b, []));
  S.sel = S.sel.filter(i => IX.has(i));
  if (S.iso && !IX.has(S.iso)) S.iso = null;
  if (!doc().boards.some(b => b.id === S.bsel)) S.bsel = doc().boards[0].id;
}
const get = id => IX.get(id) && IX.get(id).o;
const picked = () => S.sel.map(get);
const one = () => S.sel.length === 1 ? get(S.sel[0]) : null;
const board = () => doc().boards.find(b => b.id === S.bsel);
const nameOf = o => o.name || (o.type === 'text' ? o.text.replace(/\n/g, '') || '（空の文字）' : '名前なし');
function edit(label, fn, key) {
  const t = performance.now();
  if (!(key && key === H.key && t - H.t < 1500)) { push(JSON.stringify(doc()), label); }
  H.key = key; H.t = t; fn(); reindex();
}
function push(s, label) { H.undo.push({ s, label }); H.redo = []; H.key = null; if (H.undo.length > 150) H.undo.shift(); }
function travel(from, to, word) {
  const h = from.pop(); if (!h) return toast(word === '元に戻しました' ? 'これより前には戻れません' : 'やり直す操作はありません');
  to.push({ s: JSON.stringify(doc()), label: h.label }); S.files[S.cur].doc = JSON.parse(h.s); H.key = null; reindex(); render(); toast(`${word}：${h.label}`);
}
const undo = () => travel(H.undo, H.redo, '元に戻しました'), redo = () => travel(H.redo, H.undo, 'やり直しました');

function mapPts(o, fn) {
  const st = s => { if (s.rect) { const a = fn(s.rect[0], s.rect[1]), b = fn(s.rect[0] + s.rect[2], s.rect[1] + s.rect[3]); s.rect = [a[0], a[1], b[0] - a[0], b[1] - a[1]]; } else s.pts.forEach(p => { [p[0], p[1]] = fn(p[0], p[1]); }); };
  (o.er || []).forEach(st); (o.strokes2 || []).forEach(st);
  if (o.crop) { const c = { rect: o.crop }; st(c); o.crop = c.rect; }
  if (o.pts) { const z = fn(0, 0); o.pts.forEach(p => { const h = fn(p[2], p[3]);[p[0], p[1]] = fn(p[0], p[1]); p[2] = h[0] - z[0]; p[3] = h[1] - z[1]; }); }
}
function moveObj(o, dx, dy) { o.x += dx; o.y += dy; mapPts(o, (x, y) => [x + dx, y + dy]); if (o.items) o.items.forEach(i => moveObj(i, dx, dy)); }
function scaleObj(o, A, B) {
  const sx = B.w / (A.w || 1), sy = B.h / (A.h || 1), even = Math.abs(sx - sy) < .002, k = Math.min(sx, sy), fn = (x, y) => [B.x + (x - A.x) * sx, B.y + (y - A.y) * sy];
  const [x, y] = fn(o.x, o.y); mapPts(o, fn);
  if (o.type === 'text') { const c = fn(o.x + o.w / 2, o.y + o.h / 2); o.size = Math.max(4, o.size * k); o.ls *= k; o._center = c; fitText(o); }
  else { o.x = x; o.y = y; o.w *= sx; o.h *= sy; if (o.radius) o.radius *= k; }
  if (even) { (o.strokes || []).forEach(s => { s.w *= k; }); if (o.shadow) { o.shadow.x *= k; o.shadow.y *= k; o.shadow.b *= k; } if (o.glow) o.glow.b *= k; }
  if (o.slice) for (const q in o.slice) o.slice[q] = Math.round(o.slice[q] * k);
  if (o.items) o.items.forEach(i => scaleObj(i, A, B));
}
function setPath(o, p, v) { const k = p.split('.'); let t = o; for (let i = 0; i < k.length - 1; i++) { t = t[k[i]]; if (!t) return; } t[k[k.length - 1]] = v; }
const getPath = (o, p) => p.split('.').reduce((t, k) => t == null ? t : t[k], o);
const LABEL = { x: '位置を変更', y: '位置を変更', w: '大きさを変更', h: '大きさを変更', rot: '回転', op: '不透明度を変更', blend: '合成モードを変更', size: '文字の大きさを変更', font: 'フォントを変更', radius: '角の丸みを変更', text: '文字を書き換え', vis: '表示を切り替え', lock: '固定を切り替え', clip: 'クリッピングを切り替え' };
function setProp(p, v, label) {
  const list = picked(); if (!list.length) return;
  edit(label || LABEL[p.split('.')[0]] || '見た目を変更', () => list.forEach(o => {
    const b = bounds(o);
    if (p === 'x') moveObj(o, v - b.x, 0); else if (p === 'y') moveObj(o, 0, v - b.y);
    else if (p === 'w' || p === 'h') { const B = { ...b, [p]: Math.max(1, v) }; if (o.type !== 'shape') { const k = B[p] / b[p]; B.w = b.w * k; B.h = b.h * k; } scaleObj(o, b, B); }
    else { setPath(o, p, v); if (o.type === 'text' && /^(size|ls|lh|font|vertical|align|text)$/.test(p)) fitText(o); }
  }), p + S.sel.join());
}
function anchor() { // 新しいものを置く場所：選択中のものの1つ上
  if (S.sel.length) { let e = IX.get(S.sel[S.sel.length - 1]); const cut = S.iso ? e.par.findIndex(f => f.id === S.iso) + 1 : 0, part = e.par.slice(cut).find(f => f.part); if (part) e = IX.get(part.id); return { list: e.list, i: e.list.indexOf(e.o) + 1, b: e.board }; }
  if (S.iso) { const f = get(S.iso); return { list: f.items, i: f.items.length, b: IX.get(S.iso).board }; }
  return { list: board().items, i: board().items.length, b: board() };
}
function add(o, label, at) { edit(label, () => { const a = at || anchor(); a.list.splice(a.i, 0, o); }); S.sel = [o.id]; S.target = o.fill ? 'fill.a' : 'strokes.0.c'; reindex(); }
const boardAt = p => doc().boards.find(b => p.x >= b.x && p.y >= b.y && p.x <= b.x + b.w && p.y <= b.y + b.h);
const locked = id => { const e = IX.get(id); return e.o.lock || e.par.some(f => f.lock); };

// ============ 表示位置 ============
const pt = e => { const r = stage.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top }; };
function toDoc(p) { const v = S.view, a = -rad(v.r), x = p.x - v.x, y = p.y - v.y; return { x: (x * Math.cos(a) - y * Math.sin(a)) / (v.z * v.f), y: (x * Math.sin(a) + y * Math.cos(a)) / v.z }; }
function toScr(x, y) { const v = S.view, a = rad(v.r); x *= v.z * v.f; y *= v.z; return { x: x * Math.cos(a) - y * Math.sin(a) + v.x, y: x * Math.sin(a) + y * Math.cos(a) + v.y }; }
function viewAbout(p, ch) { const d = toDoc(p); Object.assign(S.view, ch); const q = toScr(d.x, d.y); S.view.x += p.x - q.x; S.view.y += p.y - q.y; draw(); viewCtl(); }
const mid = () => ({ x: stage.clientWidth / 2, y: stage.clientHeight / 2 });
const zoom = (k, p) => viewAbout(p || mid(), { z: clamp(S.view.z * k, .05, 16) });
function fit(b) {
  b = b || union(doc().boards); const W = stage.clientWidth, h = stage.clientHeight, z = Math.min((W - 56) / b.w, (h - 130) / b.h);
  Object.assign(S.view, { z: clamp(z, .05, 4), r: 0, f: 1 }); S.view.x = W / 2 - (b.x + b.w / 2) * S.view.z; S.view.y = h / 2 - (b.y + b.h / 2) * S.view.z + 12; draw(); viewCtl();
}

// ============ キャンバス ============
function drawCanvas() {
  const v = S.view, c = 14 / v.z;
  let out = `<defs><pattern id="chk" width="${c}" height="${c}" patternUnits="userSpaceOnUse"><rect width="${c}" height="${c}" fill="#b9b9b9"/><path d="M0 0h${c / 2}v${c}h${c / 2}V${c / 2}H0Z" fill="#999"/></pattern></defs><g transform="translate(${v.x} ${v.y}) rotate(${v.r}) scale(${v.z * v.f} ${v.z})">`;
  doc().boards.forEach(b => {
    out += `<clipPath id="bc${b.id}"><rect x="${b.x}" y="${b.y}" width="${b.w}" height="${b.h}"/></clipPath><rect data-board="${b.id}" x="${b.x}" y="${b.y}" width="${b.w}" height="${b.h}" fill="${b.bg || 'url(#chk)'}"/><g clip-path="url(#bc${b.id})" style="isolation:isolate">${drawList(b.items.map(o => hideEdit(o)), '')}</g>`;
    if (S.iso && IX.get(S.iso).board === b) out += `<rect x="${b.x}" y="${b.y}" width="${b.w}" height="${b.h}" fill="#202020" opacity=".68" pointer-events="none"/>${drawOne(hideEdit(get(S.iso)), 'i', null, 0)}`;
  });
  cv.innerHTML = out + '</g>';
}
function hideEdit(o) { if (!S.editing) return o; if (o.id === S.editing) return { ...o, vis: false }; return o.items ? { ...o, items: o.items.map(hideEdit) } : o; }
function quad(o) {
  const b = o.id ? bounds(o) : o, cx = b.x + b.w / 2, cy = b.y + b.h / 2, a = rad(o.rot || 0);
  return (u, w) => { const x = b.w * (u - .5), y = b.h * (w - .5); return toScr(cx + x * Math.cos(a) - y * Math.sin(a), cy + x * Math.sin(a) + y * Math.cos(a)); };
}
const poly = (q, at) => { const p = [q(0, 0), q(1, 0), q(1, 1), q(0, 1)]; return `<polygon points="${p.map(a => r1(a.x) + ',' + r1(a.y)).join(' ')}" ${at}/>`; };
const HS = [[0, 0], [.5, 0], [1, 0], [1, .5], [1, 1], [.5, 1], [0, 1], [0, .5]];
function drawOverlay() {
  let out = ''; const A = 'var(--acc)';
  doc().boards.forEach(b => { const p = toScr(S.view.f < 0 ? b.x + b.w : b.x, b.y), on = b.id === S.bsel && !S.sel.length; out += `<g transform="translate(${p.x} ${p.y}) rotate(${S.view.r})"><text class="h" data-blabel="${b.id}" x="1" y="-8" font-size="13" fill="${on ? 'var(--acc)' : 'var(--ink)'}" font-weight="${on ? 700 : 400}" style="cursor:pointer">${esc(b.name)}　${b.w}×${b.h}</text></g>`; if (on) out += poly(quad(b), `fill="none" stroke="${A}" stroke-width="1.5"`); });
  if (S.hover && !drag && !S.sel.includes(S.hover) && get(S.hover)) out += poly(quad(get(S.hover)), `fill="none" stroke="${A}" stroke-width="1.5" opacity=".75"`);
  if (!S.editing) picked().forEach(o => { out += poly(quad(o), `fill="none" stroke="${A}" stroke-width="1.6"`); });
  const o = one();
  if (o && !S.editing && S.tool === 'select' && !locked(o.id)) {
    const q = quad(o);
    HS.forEach(([u, w], i) => { if (o.type === 'text' && i % 2) return; const p = q(u, w); out += `<rect class="h" data-h="${i}" x="${r1(p.x - 5)}" y="${r1(p.y - 5)}" width="10" height="10" fill="#fff" stroke="${A}" stroke-width="1.6" style="cursor:${['nwse', 'ns', 'nesw', 'ew'][(i + Math.round(((o.rot || 0) + S.view.r) / 45) + 8) % 4]}-resize"/>`; });
    if (o.type !== 'folder') { const t = q(.5, 0), m = q(.5, 1), d = Math.hypot(t.x - m.x, t.y - m.y) || 1, x = t.x + (t.x - m.x) / d * 26, y = t.y + (t.y - m.y) / d * 26; out += `<path d="M${t.x} ${t.y}L${x} ${y}" stroke="${A}"/><circle class="h" data-h="r" cx="${x}" cy="${y}" r="7" fill="#fff" stroke="${A}" stroke-width="1.6" style="cursor:grab"/>`; }
    if (o.slice) { const b = bounds(o), s = o.slice; [['l', s.l / b.w, 1], ['r', 1 - s.r / b.w, 1], ['t', s.t / b.h, 0], ['b', 1 - s.b / b.h, 0]].forEach(([k, f, vert]) => { const p = vert ? q(f, 0) : q(0, f), z = vert ? q(f, 1) : q(1, f); out += `<path d="M${p.x} ${p.y}L${z.x} ${z.y}" stroke="#39e08c" stroke-width="1.5" stroke-dasharray="5 4"/><path class="h" data-s="${k}" d="M${p.x} ${p.y}L${z.x} ${z.y}" stroke="transparent" stroke-width="9" style="cursor:${vert ? 'ew' : 'ns'}-resize"/>`; }); }
  }
  S.guides.forEach(g => { const a = toScr(g[0], g[1]), b = toScr(g[2], g[3]); out += `<path d="M${a.x} ${a.y}L${b.x} ${b.y}" stroke="#ff4fa3" stroke-width="1.2"/>`; });
  if (S.marq) out += poly(quad(S.marq), 'fill="rgba(255,255,255,.08)" stroke="#000" stroke-width="1.5"') + poly(quad(S.marq), 'fill="none" stroke="#fff" stroke-width="1.5" stroke-dasharray="6 5"');
  if (S.band) out += poly(quad(S.band), `fill="${A}" fill-opacity=".12" stroke="${A}"`);
  if (S.pen) { const P = S.pen.pts, all = S.mouse ? [...P, [S.mouse.x, S.mouse.y, 0, 0]] : P, m = `translate(${S.view.x} ${S.view.y}) rotate(${S.view.r}) scale(${S.view.z * S.view.f} ${S.view.z})`; out += `<path d="${penPath(all)}" transform="${m}" fill="none" stroke="${A}" stroke-width="2" vector-effect="non-scaling-stroke"/>`; P.forEach((p, i) => { const c = toScr(p[0], p[1]), h = toScr(p[0] + p[2], p[1] + p[3]), k = toScr(p[0] - p[2], p[1] - p[3]); if (p[2] || p[3]) out += `<path d="M${k.x} ${k.y}L${h.x} ${h.y}" stroke="${A}"/><circle cx="${h.x}" cy="${h.y}" r="3.5" fill="${A}"/><circle cx="${k.x}" cy="${k.y}" r="3.5" fill="${A}"/>`; out += `<rect x="${c.x - 4}" y="${c.y - 4}" width="8" height="8" fill="${i ? '#fff' : A}" stroke="${A}" stroke-width="1.5"/>`; }); }
  if (S.mouse && !S.space && (S.tool === 'brush' || S.tool === 'eraser')) { const c = toScr(S.mouse.x, S.mouse.y), r = (S.tool === 'brush' ? S.brush : S.eraser).size / 2 * S.view.z; out += `<circle cx="${c.x}" cy="${c.y}" r="${Math.max(1.5, r)}" fill="none" stroke="#000" stroke-width="2.5" opacity=".6"/><circle cx="${c.x}" cy="${c.y}" r="${Math.max(1.5, r)}" fill="none" stroke="#fff"/>`; }
  ov.innerHTML = out;
}
function draw() { drawCanvas(); drawOverlay(); placeTask(); placeEdit(); }

// ============ 道具 ============
// [id, 名前, キー, 使い方, 対応する他ソフトの呼び名]
const TOOLS = [
  ['select', '選択', 'V', 'クリックで選び、ドラッグで動かす。角をドラッグすると大きさが変わる。', 'sai2の「移動」、Photoshopの「移動ツール」'],
  ['marquee', '範囲選択', 'M', '絵の上をドラッグして囲み、残す・消すを選ぶ。', 'sai2の「選択範囲」'],
  ['text', '文字', 'T', 'クリックした場所に文字を置く。置いた文字は後から何度でも書き換えられる。', 'sai2の「文字」'],
  ['shape', '図形', 'U', 'ドラッグで四角や丸を描く。Shiftで正方形・正円。', 'sai2の「図形」'],
  ['pen', 'ペン', 'P', 'クリックで点を打ち、ドラッグで曲げる。最初の点をクリックすると閉じる。', 'Illustratorの「ペンツール」、sai2の「曲線」'],
  '-',
  ['brush', 'ブラシ', 'B', '描き足す。筆圧に対応。描く場所がなければ描画レイヤーが自動でできる。', 'sai2の「鉛筆」'],
  ['eraser', '消しゴム', 'E', '見えなくするだけで、元の絵は消えない。後から戻せる。', 'Photoshopの「レイヤーマスク」'],
  ['fill', '塗り', 'G', 'クリックしたものを今の色で塗る。', 'sai2の「バケツ」'],
  ['drop', 'スポイト', 'I', 'クリックした場所の色を取る。右クリックやAlt+クリックでも取れる。', 'sai2の「スポイト」'],
  '-',
  ['board', '画面', 'A', '何もない所をドラッグして、新しい画面（書き出す枠）を作る。', 'Illustratorの「アートボード」'],
  ['hand', '表示移動', 'Space', 'ドラッグで表示位置を動かす。スペースキーを押している間だけでも使える。', 'sai2の「スペース＋ドラッグ」'],
];
const SHAPES = [['rect', '四角'], ['round', '角丸'], ['ellipse', '円'], ['tri', '三角'], ['star', '星']];
function setTool(t) { if (S.pen) endPen(); commitEdit(); if (t !== 'marquee') S.marq = null; S.tool = t; S.hover = null; render(); }

// ドラッグ中はイベントの対象が#stageに固定されるため、座標から直接探す
const under = e => document.elementsFromPoint(e.clientX, e.clientY).filter(x => cv.contains(x) && x !== cv);
function hit(e, deep) {
  const t = under(e)[0], el = t && t.closest('[data-id]'); if (!el) return null;
  const en = IX.get(el.dataset.id); if (!en) return null;
  let chain = [...en.par, en.o]; const k = chain.findIndex(o => o.id === S.iso);
  if (S.iso) { if (k < 0) return null; chain = chain.slice(k + 1); if (!chain.length) return null; }
  const o = deep ? chain[chain.length - 1] : chain.find(c => c.part) || chain[chain.length - 1];
  return locked(o.id) ? null : o.id;
}
// 描き直しで要素が入れ替わるとdblclickが届かないため、自前で判定する
const dbl = {};
function twice(k, x, y) { const t = performance.now(), r = dbl.k === k && t - dbl.t < 420 && Math.hypot(x - dbl.x, y - dbl.y) < 7; Object.assign(dbl, { k, x, y, t: r ? 0 : t }); return r; }
// 押している間に描き直すとclickが消えるため、離した後まで待つ
let held = false, late = false;
addEventListener('pointerdown', () => { held = true; }, true); addEventListener('pointerup', () => setTimeout(() => { held = false; if (late) { late = false; render(); } }), true); addEventListener('pointercancel', () => { held = false; }, true);
const renderSoon = () => { if (held) late = true; else render(); };
const paints = () => ['brush', 'eraser', 'fill', 'drop'].includes(S.tool);
stage.addEventListener('pointerdown', e => {
  if (e.target.closest('#task,#coach,#crumb,#edit')) return;
  closePop(); commitEdit(); stage.focus({ preventScroll: true }); stage.setPointerCapture(e.pointerId);
  const p = pt(e), d = toDoc(p), v0 = { ...S.view }; S.mouse = d; dbl.on = e.button === 0 && twice('cv', p.x, p.y);
  if (e.button === 1 || (e.button === 0 && (S.space || S.tool === 'hand'))) {
    if (S.space && (e.ctrlKey || e.metaKey)) return zoom(e.altKey ? 1 / 1.4 : 1.4, p);
    if (S.space && e.altKey) { const c = mid(), a0 = Math.atan2(p.y - c.y, p.x - c.x); drag = { cur: 'grabbing', move: q => { const a = Math.atan2(q.y - c.y, q.x - c.x); S.view = { ...v0 }; viewAbout(c, { r: Math.round(v0.r + (a - a0) * 180 / Math.PI) }); } }; return; }
    drag = { cur: 'grabbing', move: q => { S.view.x = v0.x + q.x - p.x; S.view.y = v0.y + q.y - p.y; draw(); } }; return;
  }
  if (e.button === 2) { if (S.tool !== 'select') pickColor(e); return; }
  if (e.button) return;
  const bl = e.target.dataset.blabel; if (bl) { S.sel = []; S.bsel = bl; S.iso = null; return render(); }
  if ((e.ctrlKey || e.metaKey) && e.altKey && (S.tool === 'brush' || S.tool === 'eraser')) { const t = S.tool === 'brush' ? S.brush : S.eraser, s0 = t.size; drag = { move: q => { t.size = clamp(Math.round(s0 + (q.x - p.x) / S.view.z / 2), 1, 400); drawOverlay(); optsBar(); } }; return; }
  if (e.altKey && paints()) return pickColor(e);
  if (e.target.dataset.h) return e.target.dataset.h === 'r' ? startRotate(p) : startResize(+e.target.dataset.h, d);
  if (e.target.dataset.s) return startSlice(e.target.dataset.s);
  if (e.ctrlKey || e.metaKey) { if (e.shiftKey) { const id = hit(e, true); if (id) S.sel = [id]; } if (S.sel.length) return startMove(d, p); return; }
  ({ select: downSelect, marquee: downMarquee, text: downText, shape: downShape, pen: downPen, brush: downBrush, eraser: downBrush, fill: downFill, drop: pickColor, board: downBoard })[S.tool](e, d, p);
});
stage.addEventListener('pointermove', e => {
  const p = pt(e); S.mouse = toDoc(p);
  if (drag) { drag.move && drag.move(p, e, S.mouse); return; }
  if (e.target.closest('#task,#coach,#crumb,#edit')) { if (S.hover) { S.hover = null; drawOverlay(); } return; }
  const h = S.tool === 'select' ? hit(e, (e.ctrlKey || e.metaKey) && e.shiftKey) : null;
  if (h !== S.hover || S.pen || S.tool === 'brush' || S.tool === 'eraser') { S.hover = h; drawOverlay(); }
  cursor();
});
const endDrag = e => { if (!drag) return; const g = drag; drag = null; S.guides = []; g.up && g.up(pt(e), e, S.mouse); render(); };
stage.addEventListener('pointerup', e => { endDrag(e); if (dbl.on) { dbl.on = false; openAt(e); } }); stage.addEventListener('pointercancel', endDrag);
stage.addEventListener('pointerleave', () => { if (!drag) { S.mouse = null; S.hover = null; drawOverlay(); } });
stage.addEventListener('contextmenu', e => {
  e.preventDefault(); if (S.tool !== 'select' || e.target.closest('#task,#coach,#crumb')) return;
  const id = hit(e); if (id && !S.sel.includes(id)) { S.sel = [id]; render(); }
  openPop(e.clientX, e.clientY, S.sel.length ? MENU_OBJ() : [['貼り付け', 'Ctrl+V', DO.paste], ['絵を配置…', '', DO.place], '-', ['画面全体を表示', 'Ctrl+0', () => fit()]]);
});
stage.addEventListener('wheel', e => { if (e.target.closest('#task,#edit')) return; e.preventDefault(); if (e.shiftKey) { S.view.x -= e.deltaY || e.deltaX; draw(); } else zoom(e.deltaY < 0 ? 1.12 : 1 / 1.12, pt(e)); }, { passive: false });
function openAt(e) {
  if (S.tool !== 'select' || e.shiftKey) return;
  const id = hit(e); if (!id) { if (S.iso) DO.leave(); return; }
  const o = get(id); S.sel = [id]; if (o.type === 'text') startEdit(o); else if (o.type === 'folder') DO.enter(); else if (o.type === 'image') DO.sai();
}
function cursor() { stage.style.cursor = drag && drag.cur ? drag.cur : S.space || S.tool === 'hand' ? 'grab' : S.tool === 'select' ? (S.hover ? 'move' : 'default') : S.tool === 'text' ? 'text' : S.tool === 'brush' || S.tool === 'eraser' ? 'none' : 'crosshair'; }

function downSelect(e, d, p) {
  const id = hit(e), b = boardAt(d);
  if (id) {
    const was = S.sel.includes(id), o = get(id), bd = IX.get(id).board, bb = bounds(o), back = o.type !== 'folder' && bb.w >= bd.w * .98 && bb.h >= bd.h * .98;
    if (e.shiftKey) S.sel = was ? S.sel.filter(i => i !== id) : [...S.sel, id]; else if (!was) S.sel = [id];
    S.bsel = bd.id; S.target = o.fill ? 'fill.a' : 'strokes.0.c'; render();
    // 画面いっぱいの絵は、1回選んでからでないと動かない（背景をうっかり動かさないため）
    if (!(back && !was) && S.sel.length) return startMove(d, p);
    return startBand(d, p, id);
  }
  if (!e.shiftKey) S.sel = []; if (b) S.bsel = b.id; render(); startBand(d, p);
}
function startBand(d, p, keep) {
  drag = { move: (q, e, m) => { if (Math.hypot(q.x - p.x, q.y - p.y) < 5) return; S.band = rect(d, m); drawOverlay(); }, up: () => {
    const r = S.band; S.band = null; if (!r) return;
    const inside = o => { const b = bounds(o); return b.x < r.x + r.w && b.x + b.w > r.x && b.y < r.y + r.h && b.y + b.h > r.y; };
    S.sel = pickables().filter(o => inside(o) && !(bounds(o).w >= IX.get(o.id).board.w * .98)).map(o => o.id); if (!S.sel.length && keep) S.sel = [keep];
  } };
}
function pickables() { const out = [], w = l => l.forEach(o => { if (!o.vis || o.lock) return; if (o.type === 'folder' && !o.part) w(o.items); else out.push(o); }); if (S.iso) w(get(S.iso).items); else doc().boards.forEach(b => w(b.items)); return out; }
const rect = (a, b, sq) => { let w = b.x - a.x, h = b.y - a.y; if (sq) { const m = Math.max(Math.abs(w), Math.abs(h)); w = m * (w < 0 ? -1 : 1); h = m * (h < 0 ? -1 : 1); } return { x: Math.min(a.x, a.x + w), y: Math.min(a.y, a.y + h), w: Math.abs(w), h: Math.abs(h) }; };
function startMove(d, p) {
  const s0 = JSON.stringify(doc()), b0 = union(picked().map(bounds)), bd = IX.get(S.sel[0]).board; let mx = 0, my = 0, on = false;
  const mine = new Set(); const mark = o => { mine.add(o.id); (o.items || []).forEach(mark); }; picked().forEach(mark);
  const tg = [bd, ...pickables().filter(o => !mine.has(o.id) && IX.get(o.id).board === bd && bounds(o).w < bd.w * .98).map(bounds)];
  drag = { cur: 'move', move: (q, e, m) => {
    if (!on && Math.hypot(q.x - p.x, q.y - p.y) < 4) return; on = true;
    let dx = m.x - d.x, dy = m.y - d.y; if (e.shiftKey) Math.abs(dx) > Math.abs(dy) ? dy = 0 : dx = 0;
    S.guides = []; const lim = 7 / S.view.z; let bx = null, by = null;
    if (!e.altKey) tg.forEach(t => [0, .5, 1].forEach(f => [0, .5, 1].forEach(g => {
      const ux = t.x + t.w * f - (b0.x + dx + b0.w * g), uy = t.y + t.h * f - (b0.y + dy + b0.h * g);
      if (Math.abs(ux) < lim && (!bx || Math.abs(ux) < Math.abs(bx[0]))) bx = [ux, t.x + t.w * f, t]; if (Math.abs(uy) < lim && (!by || Math.abs(uy) < Math.abs(by[0]))) by = [uy, t.y + t.h * f, t];
    })));
    if (bx) { dx += bx[0]; S.guides.push([bx[1], Math.min(bx[2].y, b0.y + dy), bx[1], Math.max(bx[2].y + bx[2].h, b0.y + dy + b0.h)]); } if (by) { dy += by[0]; S.guides.push([Math.min(by[2].x, b0.x + dx), by[1], Math.max(by[2].x + by[2].w, b0.x + dx + b0.w), by[1]]); }
    dx = Math.round(dx); dy = Math.round(dy); picked().forEach(o => moveObj(o, dx - mx, dy - my)); mx = dx; my = dy; draw();
  }, up: () => { if (mx || my) push(s0, '移動'); } };
}
function startResize(i, d) {
  const o = one(), s0 = JSON.stringify(doc()), src = clone(o), b = bounds(o), [u, w] = HS[i], hx = Math.sign(u - .5), hy = Math.sign(w - .5), a = rad(o.rot || 0); let ch = false;
  drag = { move: (q, e, m) => {
    const lx = (m.x - d.x) * Math.cos(a) + (m.y - d.y) * Math.sin(a), ly = -(m.x - d.x) * Math.sin(a) + (m.y - d.y) * Math.cos(a);
    let W = Math.max(4, b.w + hx * lx), Hh = Math.max(4, b.h + hy * ly); const keep = (o.type !== 'shape') !== e.shiftKey;
    if (hx && hy && keep) { const k = Math.max(W / b.w, Hh / b.h); W = b.w * k; Hh = b.h * k; }
    const sx = hx * (W - b.w) / 2, sy = hy * (Hh - b.h) / 2, cx = b.x + b.w / 2 + sx * Math.cos(a) - sy * Math.sin(a), cy = b.y + b.h / 2 + sx * Math.sin(a) + sy * Math.cos(a);
    Object.assign(o, clone(src)); scaleObj(o, b, { x: cx - W / 2, y: cy - Hh / 2, w: W, h: Hh }); ch = true; reindex(); draw();
  }, up: () => { if (ch) push(s0, '大きさを変更'); } };
}
function startRotate(p) {
  const o = one(), s0 = JSON.stringify(doc()), b = bounds(o), c = toScr(b.x + b.w / 2, b.y + b.h / 2), a0 = Math.atan2(p.y - c.y, p.x - c.x), r0 = o.rot || 0; let ch = false;
  drag = { cur: 'grabbing', move: (q, e) => { let r = r0 + (Math.atan2(q.y - c.y, q.x - c.x) - a0) * 180 / Math.PI * S.view.f; r = e.shiftKey ? Math.round(r / 15) * 15 : Math.abs(((r % 90) + 90) % 90) < 2 ? Math.round(r / 90) * 90 : Math.round(r); o.rot = ((r + 540) % 360) - 180; ch = true; draw(); }, up: () => { if (ch) push(s0, '回転'); } };
}
function startSlice(k) {
  const o = one(), s0 = JSON.stringify(doc()), b = bounds(o);
  drag = { move: (q, e, m) => { const v = { l: m.x - b.x, r: b.x + b.w - m.x, t: m.y - b.y, b: b.y + b.h - m.y }[k]; o.slice[k] = Math.round(clamp(v, 0, (k === 'l' || k === 'r' ? b.w : b.h) / 2)); draw(); }, up: () => push(s0, '9スライスを調整') };
}
function downMarquee(e, d) { S.marq = null; render(); drag = { move: (q, e, m) => { const r = rect(d, m, e.shiftKey); if (r.w > 3 && r.h > 3) S.marq = r; drawOverlay(); }, up: () => { if (S.marq && !one()) toast('先にレイヤーを1つ選ぶと、囲んだ部分を残したり消したりできます'); } }; }
function downText(e, d) {
  const id = hit(e); if (id && get(id).type === 'text') { S.sel = [id]; S.tool = 'select'; return startEdit(get(id)); }
  const b = boardAt(d) || board(); S.bsel = b.id; const t = mkText('', d.x, d.y - 30, 48, { font: 'M PLUS Rounded 1c', fill: solid(S.col) }); fitText(t);
  S.sel = S.sel.filter(i => IX.get(i).board === b); add(t, '文字を追加'); S.tool = 'select'; render(); startEdit(t, true); e.preventDefault();
}
function downShape(e, d) {
  const b = boardAt(d) || board(); S.bsel = b.id; if (S.sel.length && IX.get(S.sel[0]).board !== b) S.sel = [];
  const s0 = JSON.stringify(doc()), kind = S.shape === 'round' ? 'rect' : S.shape, o = mkShape(SHAPES.find(s => s[0] === S.shape)[1], kind, d.x, d.y, 1, 1, { fill: solid(S.col), radius: S.shape === 'round' ? 24 : 0 }), a = anchor(); let on = false;
  a.list.splice(a.i, 0, o); reindex(); S.sel = [];
  drag = { move: (q, e, m) => { const r = rect(d, m, e.shiftKey); if (r.w + r.h < 6 / S.view.z) return; on = true; Object.assign(o, { x: Math.round(r.x), y: Math.round(r.y), w: Math.max(1, Math.round(r.w)), h: Math.max(1, Math.round(r.h)) }); draw(); }, up: () => { if (!on) Object.assign(o, { x: Math.round(d.x - 100), y: Math.round(d.y - 50), w: 200, h: kind === 'rect' ? 100 : 200 }); push(s0, '図形を追加'); S.sel = [o.id]; S.target = 'fill.a'; S.tool = 'select'; } };
}
function downPen(e, d) {
  if (!S.pen) S.pen = { pts: [] };
  const P = S.pen.pts, f = P[0] && toScr(P[0][0], P[0][1]), p = pt(e);
  if (P.length > 2 && Math.hypot(f.x - p.x, f.y - p.y) < 10) return endPen(true);
  const n = [r1(d.x), r1(d.y), 0, 0]; P.push(n); drawOverlay(); hint(); drag = { move: (q, e, m) => { n[2] = r1(m.x - n[0]); n[3] = r1(m.y - n[1]); drawOverlay(); } };
}
function endPen(closed) {
  const P = S.pen && S.pen.pts; S.pen = null; if (!P || P.length < 2) return render();
  const xs = P.map(p => p[0]), ys = P.map(p => p[1]), x = Math.min(...xs), y = Math.min(...ys);
  add(mkShape('ペンの形', 'path', x, y, Math.max(1, Math.max(...xs) - x), Math.max(1, Math.max(...ys) - y), { pts: P, closed: !!closed, fill: solid(S.col), strokes: closed ? [] : [{ c: S.col, w: 6 }] }), 'ペンで形を追加'); if (!closed) S.target = 'strokes.0.c'; S.tool = 'select'; render();
}
function toLocal(o, d) { if (!o.rot) return d; const b = bounds(o), cx = b.x + b.w / 2, cy = b.y + b.h / 2, a = -rad(o.rot); return { x: cx + (d.x - cx) * Math.cos(a) - (d.y - cy) * Math.sin(a), y: cy + (d.x - cx) * Math.sin(a) + (d.y - cy) * Math.cos(a) }; }
function downBrush(e, d) {
  const er = S.tool === 'eraser', s0 = JSON.stringify(doc()), b = boardAt(d) || board(); let o = one(); S.bsel = b.id;
  if (er && !o) { const id = hit(e); if (!id) return toast('消したいレイヤーを選んでください'); o = get(id); S.sel = [id]; }
  if (o && locked(o.id)) return toast('このレイヤーは固定されています', '固定を外す', () => { setProp('lock', false); render(); });
  if (!er && (!o || o.type !== 'paint' || IX.get(o.id).board !== b)) {
    if (o && IX.get(o.id).board !== b) S.sel = [];
    o = base('paint', '描画レイヤー', b.x, b.y, b.w, b.h, { strokes2: [] }); const a = anchor(); a.list.splice(a.i, 0, o); S.sel = [o.id]; reindex(); layers(); toast('描画レイヤーを作って、そこに描いています。元の絵はそのままです');
  }
  const pr = e => e.pointerType === 'pen' ? clamp(e.pressure * 1.3, .08, 1) : 1, q = m => { const l = toLocal(o, m); return [r1(l.x), r1(l.y), Math.round(pr(e) * 100) / 100]; };
  const s = { c: S.col, s: er ? S.eraser.size : S.brush.size, o: S.brush.op, e: er, pts: [q(d)] }; (o.type === 'paint' ? o.strokes2 : o.er).push(s); draw();
  drag = { cur: 'none', move: (_, ev, m) => { const l = toLocal(o, m), n = [r1(l.x), r1(l.y), Math.round(pr(ev) * 100) / 100], z = s.pts[s.pts.length - 1]; if (Math.hypot(n[0] - z[0], n[1] - z[1]) * S.view.z < 2) return; s.pts.push(n); draw(); }, up: () => { push(s0, er ? '消しゴム' : 'ブラシ'); if (er && o.type !== 'paint' && o.er.length === 1) toast('見えなくしただけで、元のデータは残っています', '消した部分を戻す', () => { edit('消した部分を戻す', () => { o.er = []; }); render(); }); } };
}
function downFill(e, d) {
  const id = hit(e, true), o = id && get(id);
  if (o && o.fill) { edit('塗り', () => { o.fill = solid(S.col); }); S.sel = [id]; S.target = 'fill.a'; } else if (!o) { const b = boardAt(d); if (b) edit('画面の背景を塗る', () => { b.bg = S.col; }); } else toast('絵のレイヤーは塗りつぶせません。図形か文字、画面の背景をクリックしてください');
  render();
}
function pickColor(e) {
  const rgb = s => { const m = (s || '').match(/[\d.]+/g); return m && m.length >= 3 && (m.length < 4 || +m[3] > .05) ? '#' + m.slice(0, 3).map(n => (+n | 0).toString(16).padStart(2, '0')).join('') : null; };
  for (const el of under(e)) {
    const st = getComputedStyle(el), ref = st.fill.match(/#([^")]+)/); let c = null;
    if (st.fill.includes('url') && ref) { const g = document.getElementById(ref[1]), s = g ? [...g.querySelectorAll('stop')] : []; if (s.length) { const b = el.getBoundingClientRect(), k = clamp((e.clientY - b.top) / (b.height || 1), 0, .999); c = rgb(getComputedStyle(s[Math.floor(k * s.length)]).stopColor); } }
    else c = st.fill !== 'none' ? rgb(st.fill) : rgb(st.stroke);
    if (c) { S.col = c; S.hsv = hex2hsv(c); S.sel.length && !paints() ? 0 : colorPane(); optsBar(); return; }
  }
}
function downBoard(e, d) {
  const id = boardAt(d); if (id) { S.sel = []; S.bsel = id.id; return render(); }
  const s0 = JSON.stringify(doc()), b = { id: nid(), name: '新しい画面', x: d.x, y: d.y, w: 1, h: 1, bg: '#ffffff', items: [] }; let on = false;
  drag = { move: (q, e, m) => { const r = rect(d, m); if (r.w < 10 || r.h < 10) return; if (!on) doc().boards.push(b); on = true; Object.assign(b, { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.w), h: Math.round(r.h) }); draw(); }, up: () => { if (on) { push(s0, '画面を追加'); S.sel = []; S.bsel = b.id; reindex(); } } };
}

// ============ 文字の編集 ============
const ed = $('#edit');
function startEdit(o, fresh) { S.editing = o.id; S.fresh = fresh; ed.hidden = false; ed.value = o.text; draw(); render(); setTimeout(() => { ed.focus(); ed.select(); }); }
function placeEdit() {
  if (!S.editing) return; const o = get(S.editing); if (!o) { S.editing = null; ed.hidden = true; return; }
  const m = measureText({ ...o, text: ed.value || '文字を入力' }), z = S.view.z, p = quad(o)(0, 0);
  Object.assign(ed.style, { left: p.x - 8 + 'px', top: p.y - 4 + 'px', width: m.w * z + 28 + 'px', height: m.h * z + 12 + 'px', fontFamily: fam(o.font), fontWeight: weight(o.font), fontSize: o.size * z + 'px', lineHeight: o.lh, letterSpacing: o.ls * z + 'px', textAlign: o.align, writingMode: o.vertical ? 'vertical-rl' : 'horizontal-tb', transform: `rotate(${S.view.r + o.rot}deg)` });
  ed.placeholder = '文字を入力';
}
ed.addEventListener('input', placeEdit); ed.addEventListener('blur', () => { commitEdit(); renderSoon(); });
ed.addEventListener('keydown', e => { e.stopPropagation(); if (e.isComposing) return; if (e.key === 'Escape' || (e.key === 'Enter' && (e.ctrlKey || e.metaKey))) { e.preventDefault(); commitEdit(); render(); stage.focus(); } });
function commitEdit() {
  if (!S.editing) return; const o = get(S.editing), v = ed.value; S.editing = null; ed.hidden = true; if (!o) return;
  if (!v.trim()) { if (S.fresh) { undoSilent(); return; } return; }
  if (v !== o.text) { if (S.fresh) { o.text = v; fitText(o); } else { edit('文字を書き換え', () => { o.text = v; fitText(o); }); did(0); } } S.fresh = false;
}
function undoSilent() { const h = H.undo.pop(); if (h) { S.files[S.cur].doc = JSON.parse(h.s); reindex(); } }

// ============ 命令 ============
const bandNames = { hover: '重ねた時', press: '押した時', off: '使えない時', normal: '通常' };
const need = f => (...a) => { if (!S.sel.length) return toast('先にレイヤーを選んでください'); f(...a); render(); };
const DO = {
  home: () => { $('#home').hidden = false; homePage(); go('home'); }, editor: () => { $('#home').hidden = true; go('editor'); render(); },
  undo, redo, new: () => newDialog(), save: () => toast(`「${doc().name}」を保存しました（試作では実際には保存されません）`), export: () => exportDialog(), palette: () => palette(), keys: () => keysDialog(), drawer: () => app.classList.toggle('drawer'),
  tool: t => setTool(t), shape: k => { S.shape = k; optsBar(); }, pro: v => { S.ui.pro = v === '1'; saveUi(); render(); },
  layout: () => { S.ui.layout = S.ui.layout === 'ps' ? 'sai' : 'ps'; saveUi(); render(); fit(board()); toast(S.ui.layout === 'sai' ? 'レイヤーを左に置く、sai2に近い配置にしました' : 'レイヤーを右下に置く、Photoshopに近い配置にしました'); },
  look: () => { S.ui.look = S.ui.look === 'dark' ? 'light' : 'dark'; saveUi(); render(); }, labels: () => { S.ui.labels = !S.ui.labels; saveUi(); render(); }, coach: () => { S.ui.coach = !S.ui.coach; saveUi(); render(); },
  fit: () => fit(), fitb: () => fit(board()), z100: () => viewAbout(mid(), { z: 1 }), zin: () => zoom(1.25), zout: () => zoom(.8), flip: () => { viewAbout(mid(), { f: -S.view.f }); toast(S.view.f < 0 ? '表示だけを左右反転しています。Hキーで戻ります' : '表示の反転を戻しました'); }, rot0: () => viewAbout(mid(), { r: 0 }),
  del: need(() => { const n = picked().map(nameOf).join('、'); edit('削除', () => S.sel.forEach(i => { const e = IX.get(i); if (e) e.list.splice(e.list.indexOf(e.o), 1); })); S.sel = []; toast(`「${n.slice(0, 24)}」を削除しました`, '元に戻す', undo); }),
  dup: need(() => { const ids = []; edit('複製', () => S.sel.forEach(i => { const e = IX.get(i), c = fresh(clone(e.o)); moveObj(c, 20, 20); e.list.splice(e.list.indexOf(e.o) + 1, 0, c); ids.push(c.id); })); S.sel = ids; reindex(); }),
  copy: need(() => { S.clip = picked().map(clone); toast('コピーしました'); }), cut: need(() => { S.clip = picked().map(clone); DO.del(); }), paste: () => { if (!S.clip) return toast('コピーしたものがありません'); S.clip.forEach(c => { const n = fresh(clone(c)); moveObj(n, 20, 20); add(n, '貼り付け'); }); render(); },
  up: need(() => order(1)), down: need(() => order(-1)), top: need(() => order(99)), bottom: need(() => order(-99)),
  group: need(() => group(false)), part: need(() => { const o = one(); if (o && o.type === 'folder') edit('部品にする', () => Object.assign(o, { part: true, state: 'normal', states: o.states || null, slice: o.slice || null, exp: true, out: o.out || 'part_' + (S.pn = (S.pn || 0) + 1) })); else group(true); toast('部品にしました。1つのまとまりとして動かせます。ダブルクリックで中を編集できます'); }),
  ungroup: need(() => { const o = one(); if (!o || o.type !== 'folder') return toast('フォルダか部品を選んでください'); const e = IX.get(o.id), k = o.items; edit('まとまりを解除', () => e.list.splice(e.list.indexOf(o), 1, ...k)); S.sel = k.map(i => i.id); reindex(); }),
  enter: () => { const o = one(); if (!o || o.type !== 'folder') return; S.iso = o.id; S.sel = []; render(); }, leave: () => { const i = S.iso; if (!i) return; const e = IX.get(i), up = [...e.par].reverse().find(f => f.part); S.iso = up ? up.id : null; S.sel = [i]; render(); },
  edittext: () => { const o = one(); if (o && o.type === 'text') { S.tool = 'select'; startEdit(o); } },
  clip: need(() => setProp('clip', !picked()[0].clip)), lock: need(() => setProp('lock', !picked()[0].lock)), vertical: need(() => { const o = one(); setProp('vertical', !o.vertical, '縦書き・横書きを切り替え'); }),
  addstroke: need(() => { edit('縁取りを追加', () => picked().forEach(o => { if (o.strokes) o.strokes.push({ c: o.strokes.length % 2 ? '#1b2057' : '#ffffff', w: 6 }); })); S.target = `strokes.${(picked()[0].strokes || []).length - 1}.c`; did(1); }),
  delstroke: i => { edit('縁取りを削除', () => picked().forEach(o => o.strokes.splice(+i, 1))); S.target = 'fill.a'; render(); },
  shadow: need(() => edit('影を切り替え', () => picked().forEach(o => { o.shadow = o.shadow ? null : { c: '#000000', op: 50, x: 0, y: 6, b: 8 }; }))), glow: need(() => edit('光彩を切り替え', () => picked().forEach(o => { o.glow = o.glow ? null : { c: '#ffe27a', b: 14 }; }))),
  grad: need(() => edit('グラデーションを切り替え', () => picked().forEach(o => { if (o.fill) o.fill = o.fill.t === 'grad' ? solid(o.fill.a) : grad(o.fill.a, '#3a3185'); }))),
  style: n => { edit(`スタイル「${STYLES[n].n}」`, () => picked().forEach(o => { if (!o.fill) return; const s = STYLES[n]; if (s.fill) o.fill = clone(s.fill); const k = o.type === 'text' ? clamp(o.size / 80, .35, 2) : 1; o.strokes = s.s.map(x => ({ c: x.c, w: Math.max(1, Math.round(x.w * k)) })); o.shadow = s.sh ? { ...s.sh, x: s.sh.x * k, y: s.sh.y * k, b: s.sh.b * k } : null; o.glow = s.g ? { ...s.g, b: s.g.b * k } : null; })); if (+n) did(1); render(); },
  align: k => { align(k); render(); }, target: p => { S.target = p; const o = one(), c = o && getPath(o, p); if (c) S.hsv = hex2hsv(c); render(); }, setcol: c => applyColor(c, true), swap: () => { [S.col, S.col2] = [S.col2, S.col]; S.hsv = hex2hsv(S.col); render(); },
  tostates: need(() => { const o = one(); edit('状態を追加', () => { o.states = mkStates(); o.state = 'hover'; }); toast('ボタンの4つの状態を作りました。右の「状態」で見た目を変えられます'); }), state: k => { one().state = k; render(); },
  slice: need(() => { const o = one(), b = bounds(o), n = Math.round(Math.min(b.w, b.h) * .4); edit('9スライスを切り替え', () => { o.slice = o.slice ? null : { l: n, t: Math.round(b.h * .4), r: n, b: Math.round(b.h * .4) }; }); }),
  exp: need(() => { const v = !picked()[0].exp; edit(v ? '書き出しに追加' : '書き出しから外す', () => picked().forEach(o => { o.exp = v; if (!o.out) o.out = 'image_' + (S.pn = (S.pn || 0) + 1); })); toast(v ? '書き出す素材に追加しました' : '書き出す素材から外しました'); }),
  mkbutton: need(() => { const o = one(), b = bounds(o), t = mkText('ボタン', 0, 0, Math.round(clamp(b.h * .42, 12, 90)), { font: 'M PLUS Rounded 1c', _center: [b.x + b.w / 2, b.y + b.h / 2] }); fitText(t); const e = IX.get(o.id); edit('ボタンを作る', () => { const p = mkPart('ボタン', 'btn_' + (S.pn = (S.pn || 0) + 1), [o, t], { states: mkStates() }); e.list.splice(e.list.indexOf(o), 1, p); S.sel = [p.id]; }); reindex(); S.iso = S.sel[0]; S.sel = [t.id]; setTimeout(() => startEdit(get(t.id))); }),
  keep: () => { const o = one(); if (!o || !S.marq) return toast('先にレイヤーを1つ選んでください'); const r = S.marq; edit('囲んだ部分だけ残す', () => { o.crop = [r.x, r.y, r.w, r.h]; }); S.marq = null; S.tool = 'select'; toast('見える範囲を絞りました。元の絵は残っています', '元の範囲に戻す', () => { edit('切り抜きを戻す', () => { o.crop = null; }); render(); }); render(); },
  cutout: () => { const o = one(); if (!o || !S.marq) return toast('先にレイヤーを1つ選んでください'); const r = S.marq; edit('囲んだ部分を消す', () => o.er.push({ rect: [r.x, r.y, r.w, r.h] })); S.marq = null; render(); }, nomarq: () => { S.marq = null; render(); }, restore: need(() => edit('消した部分を戻す', () => picked().forEach(o => { o.er = []; o.crop = null; }))),
  sai: () => { const o = one(); toast(`sai2で「${o && o.file || 'PSD'}」を開きます。上書き保存すると、ここの絵も自動で変わります`, '保存したことにする', DO.update); },
  update: () => { const o = one(); const f = o && o.type === 'image' && ART_SIZE[o.src] && /^(night|wizard)$/.test(o.src) ? o.src : 'night', v = o && o.src === f ? 3 - o.ver : 2; let n = 0; edit('sai2の変更を反映', () => IX.forEach(e => { if (e.o.src === f) { e.o.ver = v; n++; } })); did(2); render(); toast(`${f === 'night' ? '背景' : '魔法使い'}.psd が更新されました（${n}か所に反映）`, '前の絵に戻す', undo); },
  place: () => fileIn.click(), addpaint: () => { const b = anchor().b; add(base('paint', '描画レイヤー', b.x, b.y, b.w, b.h, { strokes2: [] }), '描画レイヤーを追加'); S.tool = 'brush'; render(); }, addfolder: () => { if (S.sel.length) return DO.group(); add(mkFolder('フォルダ', []), 'フォルダを追加'); render(); }, addboard: () => { const u = union(doc().boards), b = board(); edit('画面を追加', () => doc().boards.push({ id: nid(), name: '画面 ' + (doc().boards.length + 1), x: u.x + u.w + 120, y: b.y, w: b.w, h: b.h, bg: '#ffffff', items: [] })); S.sel = []; S.bsel = doc().boards[doc().boards.length - 1].id; render(); fit(); },
  vis: id => { const o = get(id); edit(o.vis ? '非表示にする' : '表示する', () => { o.vis = !o.vis; }); render(); }, lockid: id => { const o = get(id); edit(o.lock ? '固定を外す' : '固定する', () => { o.lock = !o.lock; }); render(); }, open: id => { const o = get(id); o.open = !o.open; layers(); }, pickboard: id => { S.sel = []; S.bsel = id; S.iso = null; render(); },
  tab: i => { commitEdit(); S.cur = +i; H = S.files[S.cur].H; S.sel = []; S.iso = null; S.marq = null; reindex(); S.bsel = doc().boards[0].id; render(); fit(board()); }, desel: () => { S.sel = []; S.marq = null; render(); }, all: () => { S.sel = pickables().filter(o => IX.get(o.id).board === board()).map(o => o.id); render(); }, bgnone: () => { edit('背景を透明にする', () => { board().bg = null; }); render(); }, bgcol: () => { edit('背景に色を付ける', () => { board().bg = S.col; }); render(); },
  resetadj: need(() => edit('色合いを元に戻す', () => picked().forEach(o => { if (o.adj) o.adj = { b: 100, s: 100, h: 0 }; }))), xform: () => { setTool('select'); toast(S.sel.length ? '角の四角で大きさ、上の丸で回転できます' : '変形したいものをクリックしてください'); },
};
function fresh(o) { o.id = nid(); if (o.items) o.items.forEach(fresh); if (o.exp && o.out) o.out += '_copy'; return o; }
function order(d) { edit(d > 0 ? '前へ移動' : '後ろへ移動', () => S.sel.forEach(i => { const e = IX.get(i), k = e.list.indexOf(e.o); e.list.splice(k, 1); e.list.splice(clamp(k + d, 0, e.list.length), 0, e.o); })); }
function group(part) {
  const list = pickedInOrder(), last = IX.get(list[list.length - 1].id); let f;
  edit(part ? '部品にする' : 'フォルダにまとめる', () => { f = part ? mkPart('部品', 'part_' + (S.pn = (S.pn || 0) + 1), []) : mkFolder('フォルダ', []); last.list.splice(last.list.indexOf(last.o) + 1, 0, f); list.forEach(o => { const e = IX.get(o.id); e.list.splice(e.list.indexOf(o), 1); f.items.push(o); }); }); S.sel = [f.id]; reindex();
}
const pickedInOrder = () => [...IX.values()].map(e => e.o).filter(o => S.sel.includes(o.id));
function align(k) {
  if (!S.sel.length) return; const L = picked(), one = L.length === 1, r = one ? IX.get(S.sel[0]).board : union(L.map(bounds));
  edit(one ? '画面に合わせて整列' : '整列', () => {
    if (k === 'dv' || k === 'dh') { const ax = k === 'dv' ? 'y' : 'x', sz = k === 'dv' ? 'h' : 'w', M = L.map(o => ({ o, b: bounds(o) })).sort((a, b) => a.b[ax] - b.b[ax]), gap = (r[sz] - M.reduce((a, m) => a + m.b[sz], 0)) / (M.length - 1); let c = r[ax]; M.forEach(m => { const d = Math.round(c - m.b[ax]); moveObj(m.o, ax === 'x' ? d : 0, ax === 'y' ? d : 0); c += m.b[sz] + gap; }); return; }
    L.forEach(o => { const b = bounds(o), t = { l: [r.x - b.x, 0], c: [r.x + r.w / 2 - b.x - b.w / 2, 0], r: [r.x + r.w - b.x - b.w, 0], t: [0, r.y - b.y], m: [0, r.y + r.h / 2 - b.y - b.h / 2], b: [0, r.y + r.h - b.y - b.h] }[k]; moveObj(o, Math.round(t[0]), Math.round(t[1])); });
  });
}
function did(i) { if (!S.done[i]) { S.done[i] = 1; coach(); if (S.done.every(Boolean)) toast('練習はこれで全部です。あとは自由に触ってみてください'); } }

// 絵の配置（PNG・JPG・WebP・SVGは実際に読み込める。PSDの読み込みはRust版で行う）
const fileIn = Object.assign(document.createElement('input'), { type: 'file', accept: 'image/png,image/jpeg,image/webp,image/svg+xml,.psd', multiple: true }); fileIn.id = 'filein';
fileIn.onchange = () => { [...fileIn.files].forEach(placeFile); fileIn.value = ''; };
function placeFile(f) {
  if (/\.(psd|psb|sai2?)$/i.test(f.name)) return toast('試作ではPSDを開けません。sai2からPNGで書き出した絵なら、ここで試せます');
  if (!/^image\//.test(f.type)) return toast('この形式は配置できません');
  const url = URL.createObjectURL(f), im = new Image(); im.onerror = () => toast('絵を読み込めませんでした'); im.onload = () => {
    const w = im.naturalWidth || 512, h = im.naturalHeight || 512, k = 'u' + nid(), b = board(), z = Math.min(1, b.w / w, b.h / h); ART[k] = () => `<image href="${url}" width="${w}" height="${h}" preserveAspectRatio="none"/>`; ART_SIZE[k] = [w, h];
    S.sel = []; add(mkImage(f.name.replace(/\.\w+$/, ''), k, f.name, Math.round(b.x + (b.w - w * z) / 2), Math.round(b.y + (b.h - h * z) / 2), Math.round(w * z), Math.round(h * z)), '絵を配置'); S.tool = 'select'; render(); toast(`「${f.name}」を配置しました`);
  }; im.src = url;
}
addEventListener('dragover', e => e.preventDefault()); addEventListener('drop', e => { e.preventDefault(); if (e.dataTransfer.files.length) { $('#home').hidden = true; [...e.dataTransfer.files].forEach(placeFile); } });
