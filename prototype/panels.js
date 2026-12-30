// パネル・メニュー・ダイアログ・キー操作と起動処理。
const chip = (p, c, tip) => `<button class="chip${S.target === p && S.sel.length ? ' on' : ''}" data-do="target:${p}" data-cp="${p}" style="background:${c}" aria-label="${tip}の色を変える" data-tip="${tip}の色|押すと、上のカラーサークルで色を変えられます"></button>`;
function bar(label, p, min, max, val, unit = '', scope = 'obj', step = 1) {
  val = Math.round(val / step) * step; return `<label class="bar"><input type="range" id="r_${scope}_${p}" data-p="${p}" data-scope="${scope}" data-u="${unit}" min="${min}" max="${max}" step="${step}" value="${val}" style="--v:${clamp((val - min) / (max - min) * 100, 0, 100)}"><span><i style="font-style:normal">${label}</i><b>${r1(val)}${unit}</b></span></label>`;
}
const num = (label, p, v, scope = 'obj') => `<label>${label}<input type="number" id="n_${scope}_${p}" data-p="${p}" data-scope="${scope}" value="${Math.round(v)}"></label>`;
const check = (label, p, v, d) => `<label style="display:flex;gap:7px;align-items:center"><input type="checkbox" id="c_${p}" ${d ? `data-do="${d}"` : `data-p="${p}" data-scope="obj"`} ${v ? 'checked' : ''}>${label}</label>`;
const seg = (items, cur, cmd) => `<div class="seg${items.length > 3 ? ' tight' : ''}">${items.map(([v, l, t]) => `<button class="${v === cur ? 'on' : ''}" data-do="${cmd}:${v}" ${t ? `aria-label="${t}" title="${t}"` : ''}>${l}</button>`).join('')}</div>`;
const sec = (t, h, r = '') => `<div class="sec"><h3>${t}${r}</h3>${h}</div>`;
const fontSel = o => `<select id="s_font" data-p="font" data-scope="obj" aria-label="フォント">${FONTS.map(f => `<option ${f === o.font ? 'selected' : ''} style="font-family:'${f}'">${f}</option>`).join('')}</select>`;
const typeName = o => o.part ? '部品' : { text: '文字', shape: '図形', image: '絵', paint: '描画レイヤー', folder: 'フォルダ' }[o.type];
const typeIcon = o => o.part ? 'part' : { text: 'text', shape: 'shape', image: 'image', paint: 'brush', folder: 'folder' }[o.type];

// ---- 上のバー：道具と選択物で中身が変わる
function optsBar() {
  const t = TOOLS.find(x => x[0] === S.tool), o = one(); let h = '';
  const what = (i, n) => `<span class="what">${I(i)}${n}</span>`, cc = `<label class="f">色 <button class="chip" style="background:${S.col}" aria-label="ブラシの色" data-tip="今の色|右のカラーサークルで変えられます"></button></label>`;
  if (S.tool === 'brush') h = what('brush', 'ブラシ') + bar('ブラシサイズ', 'size', 1, 200, S.brush.size, 'px', 'brush') + bar('濃度', 'op', 1, 100, S.brush.op, '%', 'brush') + cc + '<span style="color:var(--sub)">[ ] でサイズ変更　Ctrl+Alt+ドラッグでも変えられます</span>';
  else if (S.tool === 'eraser') h = what('eraser', '消しゴム') + bar('消しゴムのサイズ', 'size', 1, 300, S.eraser.size, 'px', 'eraser') + '<span style="color:var(--sub)">絵・文字・図形は見えなくするだけなので、あとで戻せます</span>';
  else if (S.tool === 'shape') h = what('shape', '図形') + `<div class="seg">${SHAPES.map(([k, n]) => `<button class="${S.shape === k ? 'on' : ''}" data-do="shape:${k}" aria-label="${n}" data-tip="${n}">${I(k)}</button>`).join('')}</div>` + cc;
  else if (S.tool !== 'select') h = what(t[0], t[1]) + (['fill', 'pen', 'text', 'drop'].includes(S.tool) ? cc : '') + `<span style="color:var(--sub)">${t[3]}</span>`;
  else if (S.sel.length > 1) h = what('select', `${S.sel.length}個を選択中`) + alignBtns(true) + `<button class="btn" data-do="part">部品にする</button><button class="btn" data-do="group">フォルダにまとめる</button>`;
  else if (!o) h = what('board', esc(board().name)) + `<span style="color:var(--sub)">${board().w} × ${board().h} px</span><button class="btn" data-do="addboard">画面を追加</button><button class="btn" data-do="place">絵を配置…</button>`;
  else {
    h = what(typeIcon(o), typeName(o));
    if (o.type === 'text') h += fontSel(o).replace('s_font', 's_font2') + `<label class="f">大きさ <input type="number" id="n2_size" data-p="size" data-scope="obj" value="${Math.round(o.size)}" min="4"></label>${alignText(o)}<label class="f">文字色 ${chip('fill.a', fillCss(o), '文字')}</label>`;
    if (o.type === 'shape') h += (o.kind !== 'path' || o.closed ? `<label class="f">塗り ${chip('fill.a', fillCss(o), '塗り')}</label>` : '') + (o.kind === 'rect' ? bar('角の丸み', 'radius', 0, Math.round(Math.min(o.w, o.h) / 2), Math.min(o.radius, Math.min(o.w, o.h) / 2), 'px') : '');
    if (o.strokes && o.strokes[0]) h += `<label class="f">縁取り ${chip('strokes.0.c', o.strokes[0].c, '縁取り')}</label>`;
    if (o.type === 'image') h += `<span>${esc(o.file)}</span><button class="btn" data-do="sai">sai2で開く</button>`;
    if (o.part) h += `<button class="btn" data-do="enter">中を編集</button>`;
    h += bar('不透明度', 'op', 0, 100, o.op, '%') + alignBtns();
  }
  keep($('#opts'), h);
}
const fillCss = o => !o.fill ? 'transparent' : o.fill.t === 'solid' ? o.fill.a : `linear-gradient(${o.fill.a},${o.fill.b})`;
const alignText = o => o.vertical ? '' : seg([['left', I('tl'), '左揃え'], ['center', I('tc'), '中央揃え'], ['right', I('tr'), '右揃え']], o.align, 'setalign');
const alignBtns = m => `<span style="display:flex">${[['l', 'al', '左を揃える'], ['c', 'ac', '左右の中央を揃える'], ['r', 'ar', '右を揃える'], ['t', 'at', '上を揃える'], ['m', 'am', '上下の中央を揃える'], ['b', 'ab', '下を揃える']].map(a => `<button class="ib" data-do="align:${a[0]}" aria-label="${a[2]}" data-tip="${a[2]}|${m ? '選んだもの同士を揃えます' : '画面を基準に揃えます'}">${I(a[1])}</button>`).join('')}</span>` + (m && S.sel.length > 2 ? '<button class="btn" data-do="align:dv">上下を等間隔</button><button class="btn" data-do="align:dh">左右を等間隔</button>' : '');
// 中身を差し替えても、キーボードの位置とスクロールを保つ
function keep(el, h) { const id = document.activeElement && el.contains(document.activeElement) && document.activeElement.id, y = el.scrollTop; el.innerHTML = h; el.scrollTop = y; if (id) { const n = document.getElementById(id); if (n) n.focus({ preventScroll: true }); } }

// ---- 道具
function toolBar() {
  keep($('#tools'), TOOLS.map(t => t === '-' ? '<hr>' : `<button id="t_${t[0]}" class="${S.tool === t[0] ? 'on' : ''}" data-do="tool:${t[0]}" aria-pressed="${S.tool === t[0]}" aria-label="${t[1]}" data-tip="${t[1]}|${t[3]}|${t[2]}|${t[4]}">${I(t[0])}<span>${t[1]}</span></button>`).join(''));
}

// ---- 色（sai2のカラーサークル）
function hsv2hex(h, s, v) { const f = n => { const k = (n + h / 60) % 6; return Math.round((v - v * s * Math.max(0, Math.min(k, 4 - k, 1))) * 255).toString(16).padStart(2, '0'); }; return '#' + f(5) + f(3) + f(1); }
function hex2hsv(x) { const [r, g, b] = [1, 3, 5].map(i => parseInt(x.slice(i, i + 2), 16) / 255), v = Math.max(r, g, b), c = v - Math.min(r, g, b); const h = !c ? S.hsv[0] : v === r ? 60 * (((g - b) / c + 6) % 6) : v === g ? 60 * ((b - r) / c + 2) : 60 * ((r - g) / c + 4); return [h, v ? c / v : 0, v]; }
const usable = () => { const o = one(); return !paints() && o && typeof getPath(o, S.target) === 'string' && getPath(o, S.target)[0] === '#'; };
const curCol = () => usable() ? getPath(one(), S.target) : S.col;
const tgName = () => { if (!usable()) return ['次に描くもの', 'の色']; const p = S.target, g = one().fill && one().fill.t === 'grad'; return [nameOf(one()), p === 'fill.a' ? (g ? 'の塗り（上の色）' : 'の塗り') : p === 'fill.b' ? 'の塗り（下の色）' : p.startsWith('strokes') ? `の縁取り ${+p.split('.')[1] + 1}` : p.startsWith('shadow') ? 'の影' : 'の光彩']; };
function colorPane() {
  if (!usable() && one() && !paints()) { const o = one(); S.target = o.fill && (o.kind !== 'path' || o.closed) ? 'fill.a' : 'strokes.0.c'; }
  const c = curCol(); if (hsv2hex(...S.hsv) !== c) S.hsv = hex2hsv(c); const [a, b] = tgName();
  keep($('#pcolor .in'), `<div id="wheel" aria-label="カラーサークル"><div id="sv"></div><i class="knob" id="k1"></i><i class="knob" id="k2"></i></div><div id="cinfo"><div class="tg">いま変える色<b>${esc(a.slice(0, 12))}${b}</b></div><div class="now"></div><input type="text" id="hex" aria-label="色コード" maxlength="7"><div class="pal">${['#ffffff', '#1b2057', '#ffd978', '#e2466b', '#4a62d8', '#39b58a', '#000000', '#7a7a9a', '#ff8a5c', '#ff9db0', '#7d6bd0', '#c8f1ff'].map(x => `<button data-do="setcol:${x}" style="background:${x}" aria-label="色 ${x}"></button>`).join('')}</div></div>`); paintWheel();
}
function paintWheel() {
  const [h, s, v] = S.hsv, a = rad(h - 90), c = hsv2hex(h, s, v); $('#sv').style.setProperty('--hue', `linear-gradient(hsl(${h} 100% 50%),hsl(${h} 100% 50%))`);
  $('#k1').style.cssText = `left:${66 + Math.cos(a) * 59}px;top:${66 + Math.sin(a) * 59}px`; $('#k2').style.cssText = `left:${30 + s * 72}px;top:${30 + (1 - v) * 72}px`; $('#cinfo .now').style.background = c; if (document.activeElement !== $('#hex')) $('#hex').value = c;
}
function applyColor(c, done) {
  c = c.toLowerCase(); if (usable()) { const p = S.target; edit('色を変更', () => { const o = one(); setPath(o, p, c); }, 'col' + p + S.sel); document.querySelectorAll(`[data-cp="${p}"]`).forEach(e => { e.style.background = p.startsWith('fill') ? fillCss(one()) : c; }); draw(); }
  S.col = c; if (done) { S.hsv = hex2hsv(c); render(); } else paintWheel();
}
document.addEventListener('pointerdown', e => {
  const w = e.target.closest && e.target.closest('#wheel'); if (!w) return; const r = w.getBoundingClientRect(), k = 132 / r.width, dx = (e.clientX - r.left) * k - 66, dy = (e.clientY - r.top) * k - 66, ring = Math.hypot(dx, dy) > 50 && !(Math.abs(dx) <= 38 && Math.abs(dy) <= 38);
  const mv = e => { const x = (e.clientX - r.left) * k, y = (e.clientY - r.top) * k; if (ring) S.hsv[0] = (Math.atan2(y - 66, x - 66) * 180 / Math.PI + 450) % 360; else { S.hsv[1] = clamp((x - 30) / 72, 0, 1); S.hsv[2] = 1 - clamp((y - 30) / 72, 0, 1); } applyColor(hsv2hex(...S.hsv)); };
  const up = () => { removeEventListener('pointermove', mv); removeEventListener('pointerup', up); H.key = null; render(); }; addEventListener('pointermove', mv); addEventListener('pointerup', up); mv(e); e.preventDefault();
});

// ---- プロパティ
function propsPane() {
  const o = one(), pro = S.ui.pro; let h = '';
  if (S.sel.length > 1) h = sec(`${S.sel.length}個を選択中`, `<div class="row" style="flex-wrap:wrap">${alignBtns(true)}</div><p class="note">揃える、等間隔に並べる、1つの部品にまとめる、ができます。</p><button class="btn wide" data-do="part">部品にする</button><button class="btn wide" data-do="group">フォルダにまとめる</button>`);
  else if (!o) { const b = board(); h = sec('画面', `<div class="row"><span class="k">名前</span><input type="text" id="b_name" data-p="name" data-scope="board" value="${esc(b.name)}" style="flex:1"></div><div class="grid2">${num('幅', 'w', b.w, 'board')}${num('高さ', 'h', b.h, 'board')}</div>`) + sec('背景', seg([['bgcol', '色を付ける'], ['bgnone', '透明']], b.bg ? 'bgcol' : 'bgnone', 'run') + `<p class="note">${b.bg ? '「塗り」の道具で画面の何もない所をクリックしても変えられます。' : '市松模様の部分は透明です。書き出すと背景なしの画像になります。'}</p>`) + sec('ここに追加', `<button class="btn wide" data-do="place">絵を配置（PNG・JPG）…</button><button class="btn wide" data-do="tool:text">文字を置く</button><button class="btn wide" data-do="tool:shape">図形を描く</button>`); }
  else {
    if (o.type !== 'text' || S.ui.pro) h += sec(`<input type="text" id="o_name" data-p="name" data-scope="obj" value="${esc(o.name)}" placeholder="${esc(nameOf(o))}" aria-label="名前" style="flex:1">`, '');
    if (o.type === 'image') h += sec('sai2とのつながり', `<div class="link"><b>${esc(o.file)}</b><span class="note">${/^(night|wizard)$/.test(o.src) ? `上書き保存で自動更新　版 ${o.ver}` : '配置した画像'}</span></div><button class="btn wide" data-do="sai">sai2で開く</button>${/^(night|wizard)$/.test(o.src) ? '<button class="btn wide" data-do="update">試す：sai2で上書き保存したことにする</button>' : ''}`) + sec('色合い', `<div class="row">${bar('明るさ', 'adj.b', 40, 160, o.adj.b, '%')}</div><div class="row">${bar('あざやかさ', 'adj.s', 0, 200, o.adj.s, '%')}</div><div class="row">${bar('色味', 'adj.h', -180, 180, o.adj.h, '°')}</div>`, '<button data-do="resetadj">元に戻す</button>');
    if (o.type === 'text') h += sec('文字', `<div class="row">${fontSel(o)}</div><div class="row">${bar('大きさ', 'size', 8, 240, o.size, 'px')}</div>${pro ? `<div class="row">${bar('字間', 'ls', -10, 60, o.ls, 'px')}</div><div class="row">${bar('行間', 'lh', .8, 2.4, o.lh, '倍', 'obj', .05)}</div>` : ''}<div class="row">${seg([['0', '横書き'], ['1', '縦書き']], o.vertical ? '1' : '0', 'setvert')}${alignText(o)}</div>`, '<button data-do="edittext">書き換える</button>');
    if (o.part) {
      if (o.states) { const s = o.state !== 'normal' && o.states[o.state]; h += sec('状態', seg(['normal', 'hover', 'press', 'off'].map(k => [k, bandNames[k]]), o.state, 'state') + (s ? `<div class="row">${bar('明るさ', `states.${o.state}.b`, 30, 170, s.b, '%')}</div><div class="row">${bar('あざやかさ', `states.${o.state}.s`, 0, 200, s.s, '%')}</div><div class="row">${bar('下へずらす', `states.${o.state}.dy`, -12, 12, s.dy, 'px')}</div><div class="row">${bar('不透明度', `states.${o.state}.op`, 0, 100, s.op, '%')}</div>` : '<p class="note">ほかの状態を押すと、その時だけの見た目を決められます。</p>')); }
      else h += sec('状態', '<button class="btn wide" data-do="tostates">ボタンの4つの状態を作る</button>');
    }
    if (o.fill !== undefined && o.type !== 'folder') {
      h += sec('スタイル', `<div class="styles">${STYLES.map((s, i) => `<button data-do="style:${i}">${styleSvg(s, i, o.type === 'text')}${s.n}</button>`).join('')}</div>`);
      const open = o.kind === 'path' && !o.closed, g = o.fill && o.fill.t === 'grad';
      h += sec('見た目', (open ? '' : `<div class="row"><span class="k">塗り</span>${chip('fill.a', o.fill.a, g ? '塗り（上）' : '塗り')}${g ? chip('fill.b', o.fill.b, '塗り（下）') : ''}<button data-do="grad" style="margin-left:auto">${g ? '1色にする' : 'グラデーションにする'}</button></div>`) + (o.kind === 'rect' ? `<div class="row">${bar('角の丸み', 'radius', 0, Math.round(Math.min(o.w, o.h) / 2), Math.min(o.radius, Math.min(o.w, o.h) / 2), 'px')}</div>` : '') + o.strokes.map((s, i) => `<div class="row"><span class="k">${open ? '線' : '縁取り' + (o.strokes.length > 1 ? i + 1 : '')}</span>${chip(`strokes.${i}.c`, s.c, '縁取り')}${bar('太さ', `strokes.${i}.w`, 0, 40, s.w, 'px')}<button class="ib" data-do="delstroke:${i}" aria-label="この縁取りを削除">${I('close')}</button></div>`).join('') + `<button class="btn wide" data-do="addstroke">縁取りを追加（外側へ重ねる）</button>`);
      h += sec('効果', check('影', 'sh', o.shadow, 'shadow') + (o.shadow ? `<div class="row">${chip('shadow.c', o.shadow.c, '影')}${bar('濃さ', 'shadow.op', 0, 100, o.shadow.op, '%')}</div>${pro ? `<div class="row">${bar('横', 'shadow.x', -40, 40, o.shadow.x, 'px')}${bar('縦', 'shadow.y', -40, 40, o.shadow.y, 'px')}</div>` : ''}<div class="row">${bar('ぼかし', 'shadow.b', 0, 60, o.shadow.b, 'px')}</div>` : '') + '<div style="height:6px"></div>' + check('光彩（まわりを光らせる）', 'gl', o.glow, 'glow') + (o.glow ? `<div class="row">${chip('glow.c', o.glow.c, '光彩')}${bar('広がり', 'glow.b', 0, 60, o.glow.b, 'px')}</div>` : ''));
    }
    if (o.part) h += sec('9スライス', check('角の形を保って伸ばせるようにする', 'sl', o.slice, 'slice') + (o.slice ? nine(o) + `<p class="note">横に伸ばした見本。緑の点線を動かして、伸ばさない角の範囲を決めます。</p>${pro ? `<div class="grid2">${num('左', 'slice.l', o.slice.l)}${num('右', 'slice.r', o.slice.r)}${num('上', 'slice.t', o.slice.t)}${num('下', 'slice.b', o.slice.b)}</div>` : ''}` : ''));
    if (pro) { const b = bounds(o); h += sec('位置と大きさ', `<div class="grid2">${num('X', 'x', b.x - IX.get(o.id).board.x)}${num('Y', 'y', b.y - IX.get(o.id).board.y)}${num('幅', 'w', b.w)}${num('高さ', 'h', b.h)}${o.type !== 'folder' ? num('回転', 'rot', o.rot) : ''}</div>`); }
    if ((o.er && o.er.length) || o.crop) h += sec('消した部分', '<button class="btn wide" data-do="restore">消した部分を元に戻す</button>');
    h += sec('書き出し', check('この素材を画像として書き出す', 'ex', o.exp, 'exp') + (o.exp ? `<div class="row"><span class="k">ファイル名</span><input type="text" id="o_out" data-p="out" data-scope="obj" value="${esc(o.out || '')}" style="flex:1"></div>` : ''));
  }
  keep($('#pprops .in'), h);
}
function styleSvg(s, i, txt) {
  const o = txt ? mkText('あ', 0, 0, 34, { font: 'Dela Gothic One' }) : mkShape('', 'rect', 0, 0, 46, 30, { radius: 8 }); o.id = 'st' + i; if (txt) fitText(o);
  o.fill = s.fill || solid('#9a9a9a'); o.strokes = s.s.map(x => ({ c: x.c, w: x.w * .45 })); o.shadow = s.sh && { ...s.sh, x: s.sh.x * .5, y: s.sh.y * .5, b: s.sh.b * .5 }; o.glow = s.g && { c: s.g.c, b: 6 };
  const cx = o.x + o.w / 2, cy = o.y + o.h / 2; return `<svg viewBox="${cx - 42} ${cy - 24} 84 48" aria-hidden="true">${drawOne(o, 's', null, 0)}</svg>`;
}

// ---- レイヤー
function layers() {
  const o = one(); let h = '';
  const row = (o, d, inClip) => { const on = S.sel.includes(o.id), m = `${blendName(o.blend)}　${Math.round(o.op)}%`; let r = `<div class="lay${on ? ' on' : ''}${o.vis ? '' : ' off'}" data-lid="${o.id}" style="padding-left:${2 + d * 14}px">${o.clip ? `<i class="cl" style="left:${30 + d * 14}px"></i>` : ''}<button class="ib" data-do="vis:${o.id}" aria-label="${o.vis ? '隠す' : '表示する'}">${I(o.vis ? 'eye' : 'eyeoff')}</button>${o.items ? `<button class="ib" style="width:18px" data-do="open:${o.id}" aria-label="${o.open ? '閉じる' : '開く'}">${I(o.open ? 'down' : 'right')}</button>` : ''}<span class="th" ${o.clip ? 'style="margin-left:8px"' : ''}>${thumb(o)}</span><span class="nm"><b>${esc(nameOf(o))}</b><small>${o.part ? '部品　' : o.type === 'text' ? '文字　' : ''}${m}</small></span>${o.lock ? `<button class="ib" data-do="lockid:${o.id}" aria-label="固定を外す">${I('lock')}</button>` : ''}</div>`; if (o.items && o.open) r += [...o.items].reverse().map(i => row(i, d + 1)).join(''); return r; };
  doc().boards.forEach(b => { h += `<div class="lay board${b.id === S.bsel && !S.sel.length ? ' on' : ''}" data-bid="${b.id}"><span style="padding:0 6px">${I('board')}</span><span class="nm">${esc(b.name)}</span></div>` + [...b.items].reverse().map(i => row(i, 0)).join(''); });
  thumb.n = 0; keep($('#laylist'), h);
  const L = $('#laylist'), cur = o && L.querySelector('.lay.on'); if (cur && o.id !== layers.last) { const a = cur.getBoundingClientRect(), b = L.getBoundingClientRect(); if (a.top < b.top || a.bottom > b.bottom) L.scrollTop += a.top - b.top - (b.height - a.height) / 2; } layers.last = o && o.id;
  const list = S.ui.pro ? BLENDS : BLENDS.filter(b => b[3] || (o && o.blend === b[0]));
  keep($('#layctl'), `<div class="r"><select id="s_blend" style="flex:0 0 116px" data-p="blend" data-scope="obj" aria-label="合成モード" ${S.sel.length ? '' : 'disabled'}>${list.map(b => `<option value="${b[0]}" ${o && o.blend === b[0] ? 'selected' : ''}>${b[1]}</option>`).join('')}</select>${bar('不透明度', 'op', 0, 100, o ? o.op : 100, '%').replace('r_obj_op', 'r_obj_op2')}</div>${check('下のレイヤーでクリッピング', 'clip', o && o.clip)}`);
  $('#laybtn').innerHTML = [['addpaint', 'plus', '新しい描画レイヤー'], ['addfolder', 'folder', 'フォルダを作る'], ['part', 'part', '部品にする'], ['dup', 'copy', '複製'], ['lock', o && o.lock ? 'unlock' : 'lock', o && o.lock ? '固定を外す' : '動かないように固定'], ['del', 'trash', '削除']].map(b => `<button class="ib" data-do="${b[0]}" aria-label="${b[2]}" data-tip="${b[2]}">${I(b[1])}</button>`).join('');
}
// 行をつかんで並べ替え（ペンでも使えるようポインター操作で実装）
document.addEventListener('pointerdown', e => {
  const r = e.target.closest && e.target.closest('.lay[data-lid]'); if (!r || e.target.closest('button,input') || e.button) return;
  const id = r.dataset.lid, y0 = e.clientY; let on = false, drop = null; const clear = () => document.querySelectorAll('.dt,.db,.di').forEach(x => x.classList.remove('dt', 'db', 'di'));
  const mv = e => {
    if (!on && Math.abs(e.clientY - y0) < 6) return; on = true; clear(); drop = null; const t = document.elementFromPoint(e.clientX, e.clientY), k = t && t.closest('.lay'); if (!k) return;
    if (k.dataset.bid) { drop = { b: k.dataset.bid }; k.classList.add('di'); return; } const q = k.dataset.lid, en = IX.get(q); if (q === id || en.par.some(p => p.id === id)) return; const b = k.getBoundingClientRect(), f = (e.clientY - b.top) / b.height, into = en.o.items && f > .3 && f < .7; drop = { q, at: into ? 'in' : f < .5 ? 'above' : 'below' }; k.classList.add(into ? 'di' : f < .5 ? 'dt' : 'db');
  };
  const up = ev => {
    removeEventListener('pointermove', mv); removeEventListener('pointerup', up); removeEventListener('pointercancel', up); clear();
    if (on && drop) { edit('レイヤーを並べ替え', () => { const a = IX.get(id); a.list.splice(a.list.indexOf(a.o), 1); if (drop.b) doc().boards.find(b => b.id === drop.b).items.push(a.o); else { const t = IX.get(drop.q); if (drop.at === 'in') t.o.items.push(a.o); else t.list.splice(t.list.indexOf(t.o) + (drop.at === 'above' ? 1 : 0), 0, a.o); } }); render(); return; }
    if (on || ev.type === 'pointercancel') return; const en = IX.get(id); if (!en) return;
    S.sel = ev.shiftKey || ev.ctrlKey || ev.metaKey ? (S.sel.includes(id) ? S.sel.filter(i => i !== id) : [...S.sel, id]) : [id]; S.bsel = en.board.id; const part = [...en.par].reverse().find(f => f.part); S.iso = part ? part.id : null; S.target = en.o.fill ? 'fill.a' : 'strokes.0.c'; if (S.tool !== 'brush' && S.tool !== 'eraser' && S.tool !== 'marquee') S.tool = 'select'; render(); if (twice('row' + id, ev.clientX, ev.clientY)) setTimeout(() => rename(id));
  };
  addEventListener('pointermove', mv); addEventListener('pointerup', up); addEventListener('pointercancel', up);
});
function rename(id) {
  const n = document.querySelector(`.lay[data-lid="${id}"] .nm`), o = get(id); if (!n) return; const i = Object.assign(document.createElement('input'), { type: 'text', value: nameOf(o) }); i.style.width = '100%'; i.setAttribute('aria-label', 'レイヤーの名前'); n.replaceChildren(i); i.focus(); i.select(); let done = false;
  const end = ok => { if (done) return; done = true; if (ok && i.value && i.value !== nameOf(o)) edit('名前を変更', () => { o.name = i.value; }); renderSoon(); };
  i.onblur = () => end(true); i.onkeydown = e => { e.stopPropagation(); if (e.isComposing) return; if (e.key === 'Enter') end(true); if (e.key === 'Escape') end(false); };
}

// ---- 次にできること・案内
function placeTask() {
  const T = $('#task'); let h = '', box = null; const B = (d, i, t, m) => `<button ${m ? 'class="main"' : ''} data-do="${d}">${I(i)}${t}</button>`;
  if (!drag && !S.editing && !S.shift) {
    const o = one();
    if (S.pen) { h = B('penend', 'check', '線のまま終える', 1) + '<span style="padding:0 8px;color:var(--sub)">最初の点をクリックすると閉じた形になります</span>'; box = S.pen.pts.map(p => ({ x: p[0], y: p[1], w: 0, h: 0 })); }
    else if (S.marq) { h = B('keep', 'marquee', 'ここだけ残す', 1) + B('cutout', 'eraser', 'ここを消す') + B('nomarq', 'close', '選択を解除'); box = [S.marq]; }
    else if (S.tool === 'select' && S.sel.length > 1) { h = B('align:c', 'ac', '中央を揃える') + (S.sel.length > 2 ? B('align:dv', 'am', '等間隔に並べる') : '') + B('part', 'part', '部品にする', 1); box = picked().map(bounds); }
    else if (S.tool === 'select' && o) {
      box = [bounds(o)];
      if (o.type === 'text') h = B('edittext', 'edit', '文字を書き換える', 1) + B('addstroke', 'text', '縁取りを追加') + B('vertical', o.vertical ? 'horz' : 'vert', o.vertical ? '横書きに' : '縦書きに');
      else if (o.type === 'image') h = B('sai', 'image', 'sai2で開く', 1) + B('tool:marquee', 'marquee', '一部を切り抜く') + B('tool:brush', 'brush', '上に描き足す');
      else if (o.type === 'shape') h = (IX.get(o.id).par.some(f => f.part) ? '' : B('mkbutton', 'part', '文字を入れてボタンにする', 1)) + B('addstroke', 'shape', '縁取りを追加') + B('grad', 'fill', o.fill && o.fill.t === 'grad' ? '1色にする' : 'グラデーション');
      else if (o.type === 'paint') h = B('tool:brush', 'brush', '続きを描く', 1) + B('tool:eraser', 'eraser', '消す');
      else if (o.part) h = B('enter', 'edit', '中を編集', 1) + (o.states ? '' : B('tostates', 'copy', '状態を作る')) + (o.slice ? '' : B('slice', 'size', '伸ばせるようにする')) + B('exp', 'exp', o.exp ? '書き出し対象' : '書き出しに追加');
      else h = B('part', 'part', '部品にする', 1) + B('ungroup', 'folder', 'まとまりを解除');
      h += `<span class="sep"></span><button class="ib" data-do="dup" aria-label="複製" data-tip="複製||Ctrl+J">${I('copy')}</button><button class="ib" data-do="del" aria-label="削除" data-tip="削除||Delete">${I('trash')}</button>`;
    }
  }
  T.hidden = !h; if (!h) return; if (T._h !== h) { T.innerHTML = h; T._h = h; }
  const o = one(), q = o && !S.marq && !S.pen ? quad(o) : quad(union(box)), P = [q(0, 0), q(1, 0), q(1, 1), q(0, 1)], x0 = Math.min(...P.map(p => p.x)), x1 = Math.max(...P.map(p => p.x)), y0 = Math.min(...P.map(p => p.y)), y1 = Math.max(...P.map(p => p.y)), W = stage.clientWidth, Hh = stage.clientHeight, w = T.offsetWidth, hh = T.offsetHeight;
  // 下・上・右・左のうち、ほかの物に最も重ならない場所へ出す
  const cx = clamp((x0 + x1) / 2 - w / 2, 8, Math.max(8, W - w - 8)), cy = clamp((y0 + y1) / 2 - hh / 2, 8, Hh - hh - 8), cand = [[cx, y1 + 16], [cx, y0 - hh - 44], [x1 + 18, cy], [x0 - w - 18, cy]];
  const mine = new Set(S.sel), other = pickables().filter(k => !mine.has(k.id) && k.type !== 'paint' && bounds(k).w < IX.get(k.id).board.w * .98).map(k => { const f = quad(k), a = f(0, 0), b = f(1, 1); return [Math.min(a.x, b.x), Math.min(a.y, b.y), Math.max(a.x, b.x), Math.max(a.y, b.y)]; });
  other.push([x0, y0, x1, y1]); let best = null;
  cand.forEach(([x, y], i) => { if (x < 6 || y < 46 || x + w > W - 6 || y + hh > Hh - 6) return; const c = other.reduce((a, b) => a + Math.max(0, Math.min(x + w, b[2]) - Math.max(x, b[0])) * Math.max(0, Math.min(y + hh, b[3]) - Math.max(y, b[1])), 0) + i * 400; if (!best || c < best[0]) best = [c, x, y]; });
  T.style.left = (best ? best[1] : cx) + 'px'; T.style.top = (best ? best[2] : Hh - hh - 12) + 'px';
}
function hint() {
  const o = one(), K = (a, b) => `<b>${a}</b> ${b}`; let l;
  if (S.pen) l = [K('クリック', '点を打つ'), K('ドラッグ', '曲げる'), K('Enter', '線のまま終える'), K('Esc', 'やめる')];
  else if (S.tool === 'select') l = !S.sel.length ? [K('クリック', '選ぶ'), K('ダブルクリック', '文字や部品の中を編集'), K('スペース＋ドラッグ', '表示を動かす'), K('ホイール', '拡大・縮小')] : o && o.type === 'text' ? [K('ダブルクリック', '文字を書き換える'), K('ドラッグ', '動かす'), K('角をドラッグ', '大きさを変える'), K('Shift＋クリック', '一緒に選ぶ')] : o && o.type === 'folder' ? [K('ダブルクリック', '中を編集'), K('ドラッグ', '動かす'), K('Ctrl＋Shift＋クリック', '中身を直接選ぶ')] : [K('ドラッグ', '動かす'), K('角をドラッグ', '大きさを変える'), K('Shift', '縦横比の固定を切り替え'), K('Alt', '吸い付きを止める')];
  else l = { brush: [K('ドラッグ', '描く'), K('[ ]', 'サイズ'), K('右クリック', '色を取る'), K('H', '左右反転')], eraser: [K('ドラッグ', '消す'), K('[ ]', 'サイズ')], marquee: [K('ドラッグ', '囲む'), K('Shift', '正方形')], shape: [K('ドラッグ', '描く'), K('Shift', '正方形・正円')], hand: [K('ドラッグ', '表示を動かす'), K('Alt＋スペース＋ドラッグ', '回転')] }[S.tool] || [TOOLS.find(t => t[0] === S.tool)[3]];
  $('#hint').innerHTML = l.join('<i>|</i>');
}
function viewCtl() {
  const v = S.view, b = (d, i, t, c) => `<button class="ib ${c || ''}" data-do="${d}" aria-label="${t}" data-tip="${t}">${I(i)}</button>`;
  keep($('#viewctl'), `<input type="range" class="wideonly" id="v_rot" data-scope="view" data-p="r" min="-180" max="180" value="${v.r}" aria-label="表示の回転" data-tip="表示の回転|Alt+スペース+ドラッグでも回せます"><output class="wideonly">${v.r}°</output>` + b('flip', 'flip', '表示を左右反転（H）', v.f < 0 ? 'on' : '') + b('zout', 'minus', '縮小') + `<input type="range" id="v_z" data-scope="view" data-p="z" min="0" max="100" value="${Math.round(Math.log(v.z / .05) / Math.log(320) * 100)}" aria-label="表示倍率">` + b('zin', 'plus', '拡大') + `<output>${Math.round(v.z * 100)}%</output>` + b('fit', 'fit', '全体を表示（Ctrl+0）'));
}
function coach() {
  const C = $('#coach'), L = ['ロゴの文字をダブルクリックして、書き換えてみる', '「スタイル」か「縁取りを追加」で飾ってみる', '背景をクリックし、「sai2で上書き保存したことにする」を押す', '右上の「書き出し」を開いてみる'], n = S.done.findIndex(d => !d);
  C.hidden = !S.ui.coach || S.cur !== 0 || !!S.iso || n < 0; if (C.hidden) return;
  C.innerHTML = `<b>練習 ${n + 1}/4</b><span>${L[n]}</span><button class="ib" data-do="coach" aria-label="練習を閉じる">${I('close')}</button>`;
}
function render() {
  if (!$('#pcolor')) return; app.dataset.layout = S.ui.layout; document.documentElement.dataset.look = S.ui.look; app.classList.toggle('nolabel', !S.ui.labels);
  const home = S.ui.layout === 'sai' ? $('#colL') : $('#colR'); if ($('#player').parentNode !== home) home.append($('#player'));
  toolBar(); optsBar(); colorPane(); propsPane(); layers(); hint(); viewCtl(); coach(); cursor();
  $('#propseg').innerHTML = seg([['0', 'かんたん'], ['1', 'くわしい']], S.ui.pro ? '1' : '0', 'pro');
  $('#tabs').innerHTML = S.files.map((f, i) => `<button data-do="tab:${i}" style="${i === S.cur ? '' : 'background:var(--head);color:var(--sub)'}">${esc(f.doc.name)}${f.H.undo.length ? ' *' : ''}</button>`).join('');
  const c = $('#crumb'); c.hidden = !S.iso; if (S.iso) c.innerHTML = `<span>${[IX.get(S.iso).board.name, ...IX.get(S.iso).par.filter(f => f.part).map(nameOf), nameOf(get(S.iso))].map(esc).join(' › ')} の中を編集中</span><button class="primary" data-do="leave">終わる（Esc）</button>`;
  draw();
}

// ============ ダイアログ ============
const modal = $('#modal'); let back = null;
function openModal(h) { back = back || document.activeElement; modal.innerHTML = h; modal.hidden = false; const f = modal.querySelector('[data-first],input,button'); f && f.focus(); }
function closeModal() { modal.hidden = true; modal.innerHTML = ''; if (location.hash === '#export') go($('#home').hidden ? 'editor' : 'home'); if (back && back.isConnected) back.focus(); back = null; }
modal.addEventListener('pointerdown', e => { if (e.target === modal) closeModal(); });
let N = { cat: 'ゲームUI', i: 0 };
function newDialog(cat) {
  if (cat) N = { cat, i: PRESETS.findIndex(p => p.cat === cat) }; const p = PRESETS[N.i], cats = [...new Set(PRESETS.map(x => x.cat))];
  openModal(`<div class="dlg" role="dialog" aria-modal="true" aria-label="新規作成"><header><h1>何を作りますか</h1><button class="ib" data-do="closemodal" aria-label="閉じる">${I('close')}</button></header><div class="body"><div class="main"><div class="cats">${cats.map(c => `<button class="${c === N.cat ? 'on' : ''}" data-do="ncat:${c}">${c}</button>`).join('')}</div><div class="cards">${PRESETS.map((q, i) => q.cat === N.cat ? `<button class="card${i === N.i ? ' on' : ''}" data-do="npre:${i}"><span class="ph"><i style="width:${Math.round(q.w / Math.max(q.w, q.h) * 64)}px;height:${Math.round(q.h / Math.max(q.w, q.h) * 64)}px"></i></span><b>${q.name}</b><small>${q.w} × ${q.h} px</small><small>${q.note}</small></button>` : '').join('')}</div></div><div class="side"><label>名前<input type="text" id="nn" value="新しい作品"></label><label>幅（px）<input type="number" id="nw" value="${p.w}"></label><label>高さ（px）<input type="number" id="nh" value="${p.h}"></label><label class="c"><input type="checkbox" id="nc" ${p.clear ? 'checked' : ''}>背景を透明にする</label>${p.cat === 'イラスト' ? '<label class="c"><input type="checkbox" id="np" checked>見本の絵を置く（sai2のPSDの代わり）</label>' : ''}<span class="grow"></span><button class="primary" data-first data-do="ncreate" style="padding:9px">作成</button></div></div></div>`);
}
function createDoc() {
  const w = clamp(+$('#nw').value || 1280, 1, 20000), h = clamp(+$('#nh').value || 720, 1, 20000), items = []; if ($('#np') && $('#np').checked) items.push(mkImage('背景', 'night', '背景.psd', 0, 0, w, h));
  openDoc({ name: $('#nn').value || '新しい作品', boards: [{ id: nid(), name: '画面 1', x: 0, y: 0, w, h, bg: $('#nc').checked ? null : '#ffffff', items }] }); closeModal(); DO.editor(); fit(board()); toast('作成しました。左の道具から「文字」か「図形」を選ぶか、絵をここへドラッグしてください');
}
function openDoc(d) { d.boards.forEach(b => { const w = l => l.forEach(o => { if (o.type === 'text') fitText(o); if (o.items) w(o.items); }); w(b.items); }); S.files.push({ doc: d, H: { undo: [], redo: [] } }); S.cur = S.files.length - 1; H = S.files[S.cur].H; S.sel = []; S.iso = null; S.bsel = d.boards[0].id; reindex(); }

const exportList = () => [...IX.values()].filter(e => e.o.exp).map(e => e.o);
function exportFiles() {
  const x = S.X, sc = [[1, x.s1], [2, x.s2], [3, x.s3]].filter(s => s[1]).map(s => s[0]), out = [];
  const used = {};
  exportList().filter(o => !o.skip).forEach(o => { const b = extent(o), st = o.states && x.states ? ['normal', 'hover', 'press', 'off'] : ['normal'], bd = IX.get(o.id).board, w = Math.ceil(b.w), h = Math.ceil(b.h), n0 = (o.out || 'image').replace(/[\\/:*?"<>|]/g, '_'), n = used[n0] ? n0 + '_' + (used[n0] + 1) : n0, c = bounds(o); used[n0] = (used[n0] || 0) + 1; st.forEach(k => { const f = n + (st.length > 1 ? '_' + k : ''); out.push({ name: n, state: k, files: Object.fromEntries(sc.map(s => [s + 'x', `${f}${s > 1 ? '@' + s + 'x' : ''}.${x.fmt.toLowerCase()}`])), size: [w, h], screen: bd.name, position: [Math.round(b.x - bd.x), Math.round(b.y - bd.y)], nineSlice: o.slice ? { left: Math.round(o.slice.l + c.x - b.x), top: Math.round(o.slice.t + c.y - b.y), right: Math.round(o.slice.r + b.x + b.w - c.x - c.w), bottom: Math.round(o.slice.b + b.y + b.h - c.y - c.h) } : null }); }); });
  return out;
}
function exportDialog() {
  commitEdit(); const x = S.X, L = exportList(), F = exportFiles(), n = F.reduce((a, f) => a + Object.keys(f.files).length, 0), C = (k, t) => `<label class="c"><input type="checkbox" id="x_${k}" data-x="${k}" ${x[k] ? 'checked' : ''}>${t}</label>`;
  const y = modal.querySelector('.main'), top = y ? y.scrollTop : 0, id = !modal.hidden && document.activeElement && document.activeElement.id;
  openModal(`<div class="dlg" role="dialog" aria-modal="true" aria-label="書き出し"><header><h1>素材をまとめて書き出す</h1><button class="ib" data-do="closemodal" aria-label="閉じる">${I('close')}</button></header><div class="body"><div class="main">${L.length ? `<table><tr><th></th><th>見た目</th><th>ファイル名</th><th>大きさ</th><th class="m">状態</th><th class="m">9スライス</th></tr>${L.map(o => { const e = extent(o); return `<tr><td><input type="checkbox" id="xi_${o.id}" data-xi="${o.id}" ${o.skip ? '' : 'checked'} aria-label="${esc(nameOf(o))}を書き出す"></td><td><span class="th">${thumb(o, .04, true)}</span></td><td><b>${esc(o.out || '')}</b><br><span class="note">${esc(nameOf(o).slice(0, 16))}</span></td><td>${Math.ceil(e.w)}×${Math.ceil(e.h)}</td><td class="m">${o.states ? '4つ' : 'なし'}</td><td class="m">${o.slice ? 'あり' : 'なし'}</td></tr>`; }).join('')}</table><p class="note">縁取りや影がはみ出す分も含めた大きさで書き出します。</p><h2 style="font-size:13px;margin:14px 0 6px">layout.json（位置・大きさ・9スライスの情報）</h2><pre>${esc(JSON.stringify({ version: 1, document: doc().name, images: F.slice(0, 2) }, null, 2))}${F.length > 2 ? `\n… ほか ${F.length - 2} 件` : ''}</pre>` : '<p>書き出す素材がまだありません。レイヤーを選び、プロパティの「書き出し」にチェックを付けてください。</p>'}</div><div class="side"><label>形式<select id="x_fmt" data-x="fmt">${['PNG', 'WebP', 'SVG'].map(f => `<option ${f === x.fmt ? 'selected' : ''}>${f}</option>`).join('')}</select></label><b>倍率</b>${C('s1', '1倍')}${C('s2', '2倍（@2x）')}${C('s3', '3倍（@3x）')}<b>まとめ方</b>${C('states', 'ボタンの状態ごとに分ける')}${C('atlas', '1枚の画像にまとめる（アトラス）')}${C('json', 'layout.jsonを付ける')}<label>保存先<input type="text" id="x_dir" data-x="dir" value="${esc(x.dir)}"></label><span class="grow"></span><button class="primary" data-first data-do="doexport" style="padding:9px" ${n ? '' : 'disabled'}>${x.atlas ? 'アトラスを書き出す' : n + '個の画像を書き出す'}</button></div></div></div>`);
  modal.querySelector('.main').scrollTop = top; if (id && document.getElementById(id)) document.getElementById(id).focus(); go('export'); did(3);
}
const KEYS = [['表示（sai2と同じ）', [['表示を動かす', 'スペース＋ドラッグ'], ['表示を回す', 'Alt＋スペース＋ドラッグ'], ['拡大・縮小', 'ホイール／Ctrl＋スペース＋クリック'], ['左右反転（表示だけ）', 'H'], ['全体を表示', 'Ctrl+0'], ['実寸で表示', 'Ctrl+Shift+0']]], ['描く（sai2と同じ）', [['ブラシ', 'B／N'], ['消しゴム', 'E'], ['サイズ', '[　]　／Ctrl＋Alt＋ドラッグ'], ['色を取る', '右クリック／Alt＋クリック'], ['2つの色を入れ替え', 'X'], ['レイヤーを選んで動かす', 'Ctrl＋Shift＋ドラッグ'], ['どの道具でも動かす', 'Ctrl＋ドラッグ']]], ['道具（Photoshop・Illustratorと同じ）', [['選択', 'V'], ['範囲選択', 'M'], ['文字', 'T'], ['図形', 'U'], ['ペン', 'P'], ['塗り', 'G'], ['スポイト', 'I'], ['画面', 'A']]], ['編集', [['元に戻す', 'Ctrl+Z'], ['やり直す', 'Ctrl+Y'], ['複製', 'Ctrl+J'], ['コピー・貼り付け', 'Ctrl+C／Ctrl+V'], ['フォルダにまとめる', 'Ctrl+G'], ['まとまりを解除', 'Ctrl+Shift+G'], ['クリッピング', 'Ctrl+Alt+G'], ['前へ・後ろへ', 'Ctrl+]／Ctrl+['], ['1pxずつ動かす', '矢印キー（Shiftで10px）'], ['選択を解除', 'Ctrl+D'], ['機能を探す', 'Ctrl+K'], ['書き出し', 'Ctrl+Shift+E']]]];
const keysDialog = () => openModal(`<div class="dlg" role="dialog" aria-modal="true" aria-label="キー操作"><header><h1>キー操作</h1><button class="ib" data-do="closemodal" aria-label="閉じる">${I('close')}</button></header><div class="main" style="padding:8px 18px 18px;overflow:auto"><div class="keys">${KEYS.map(([t, l]) => `<h3>${t}</h3>${l.map(k => `<div><span>${k[0]}</span><kbd>${k[1]}</kbd></div>`).join('')}`).join('')}</div><p class="note">実装版では、すべて好きなキーに変えられるようにします。</p></div></div>`);

// ---- 機能を探す：他ソフトの呼び名でも見つかる
const FIND = [['縁取りを追加', 'フチ 袋文字 境界線 ストローク アピアランス ふちどり', 'addstroke'], ['影を付ける・外す', 'ドロップシャドウ シャドウ', 'shadow'], ['光彩を付ける・外す', '光彩 外側 グロー 発光 ネオン', 'glow'], ['グラデーション', 'グラデ', 'grad'], ['文字を置く', 'テキスト もじ', 'tool:text'], ['縦書き・横書き', 'たてがき 縦組み', 'vertical'], ['図形を描く', '四角 丸 長方形 楕円 シェイプ', 'tool:shape'], ['ペンで形を描く', 'パス ベジェ 曲線 折れ線', 'tool:pen'], ['ブラシ', '鉛筆 筆 描く', 'tool:brush'], ['消しゴム', 'マスク 消す', 'tool:eraser'], ['囲んだ部分だけ残す', '切り抜き トリミング クロップ 選択範囲', 'tool:marquee'], ['画面を追加', 'アートボード キャンバス ページ', 'addboard'], ['絵を配置', '読み込み インポート 画像 PSD リンク スマートオブジェクト', 'place'], ['下のレイヤーでクリッピング', 'クリッピングマスク', 'clip'], ['部品にする', 'シンボル コンポーネント ボタン グループ スマートオブジェクト', 'part'], ['ボタンの状態を作る', 'ホバー 押下 無効', 'tostates'], ['角を保って伸ばす（9スライス）', 'ナインスライス ninepatch 引き伸ばし 枠', 'slice'], ['フォルダにまとめる', 'グループ化 レイヤーセット', 'group'], ['まとまりを解除', 'グループ解除', 'ungroup'], ['左右の中央に揃える', '整列 センター', 'align:c'], ['上下の中央に揃える', '整列 センター', 'align:m'], ['変形', '自由変形 拡大 縮小 回転', 'xform'], ['複製', 'コピー デュプリケート', 'dup'], ['消した部分を元に戻す', 'マスク解除', 'restore'], ['素材をまとめて書き出す', 'エクスポート アセット 保存 PNG アトラス スライス', 'export'], ['新しい描画レイヤー', '新規レイヤー', 'addpaint'], ['新規作成', 'カンバス', 'new'], ['表示を左右反転', '鏡', 'flip'], ['全体を表示', 'フィット', 'fit'], ['パネルの配置を切り替え', 'sai2 ワークスペース 左 右', 'layout'], ['明るい配色・暗い配色', 'テーマ ダーク ライト', 'look'], ['キー操作の一覧', 'ショートカット', 'keys']];
let palI = 0; const kana = s => s.toLowerCase().replace(/[ぁ-ん]/g, c => String.fromCharCode(c.charCodeAt(0) + 96)).replace(/\s/g, '');
function palette() { palI = 0; openModal(`<div class="dlg" id="pal" style="width:min(520px,100%);align-self:start;margin-top:8vh" role="dialog" aria-modal="true" aria-label="機能を探す"><div class="main" style="padding:14px"><input type="text" id="palq" data-first placeholder="例：フチ、アートボード、切り抜き" autocomplete="off" aria-label="探す言葉"><div class="res"></div></div></div>`); palRes(); }
function palRes() { const q = kana($('#palq').value), L = FIND.filter(f => !q || kana(f[0] + f[1]).includes(q)).slice(0, 9); palI = clamp(palI, 0, Math.max(0, L.length - 1)); $('#pal .res').innerHTML = L.map((f, i) => `<button class="${i === palI ? 'on' : ''}" data-pal="${f[2]}"><span>${f[0]}</span><small>${f[1].split(' ').slice(0, 4).join('、')}</small></button>`).join('') || '<p class="note">見つかりませんでした。別の言葉で試してください。</p>'; }

function homePage() {
  const d = [sampleDoc(), sampleDoc2()], pic = b => { b.items.forEach(function w(o) { if (o.type === 'text') fitText(o); (o.items || []).forEach(w); }); return `<svg viewBox="${b.x} ${b.y} ${b.w} ${b.h}" aria-hidden="true"><rect x="${b.x}" y="${b.y}" width="${b.w}" height="${b.h}" fill="${b.bg}"/>${drawList(b.items, 'h' + b.id)}</svg>`; };
  $('#home').innerHTML = `<nav aria-label="ホーム"><button class="primary" data-do="new">新規作成</button><button data-do="placehome">絵を開く…</button><button class="on">ホーム</button><button data-do="keys">キー操作</button><span class="grow"></span><button data-do="editor">編集画面に戻る</button></nav><div class="pg"><h1>何から始めますか</h1><div class="start"><button data-do="newcat:イラスト">${I('image')}<b>sai2の絵に文字や加工を入れる</b><span>PSDを置いて、文字・縁取り・色合いの調整をする</span></button><button data-do="newcat:ゲームUI">${I('part')}<b>ゲームのUIを作る</b><span>ボタンや枠を作り、状態ごとにまとめて書き出す</span></button><button data-do="newcat:アイコン">${I('star')}<b>アイコンを作る</b><span>図形とペンで描き、いろいろな大きさで書き出す</span></button></div><h2>最近のファイル</h2><div class="rec">${d.map((x, i) => `<button data-do="recent:${i}">${pic(x.boards[0])}<div>${esc(x.name)}<small>見本　画面 ${x.boards.length}枚</small></div></button>`).join('')}</div></div>`;
}
Object.assign(DO, {
  closemodal: closeModal, ncat: c => newDialog(c), npre: i => { N.i = +i; newDialog(); }, ncreate: createDoc, newcat: c => newDialog(c), penend: () => endPen(false), run: k => DO[k](), setvert: v => { setProp('vertical', v === '1', '縦書き・横書きを切り替え'); render(); }, setalign: v => { setProp('align', v, '文字揃えを変更'); render(); },
  recent: i => { const n = +i ? 'イベントCG_文字入れ' : '月夜の魔法使い_UI', k = S.files.findIndex(f => f.doc.name === n); if (k < 0) openDoc(+i ? sampleDoc2() : sampleDoc()); else { S.cur = k; H = S.files[k].H; S.sel = []; reindex(); S.bsel = doc().boards[0].id; } DO.editor(); fit(board()); }, placehome: () => { DO.editor(); fileIn.click(); },
  doexport: () => { const n = exportFiles().length; closeModal(); toast(`実装版では「${S.X.dir}」に保存されます（試作のためファイルは作りません。対象 ${n} 件）`); },
});

// ---- メニュー
const MENU_OBJ = () => { const o = one(); return [['複製', 'Ctrl+J', DO.dup], ['コピー', 'Ctrl+C', DO.copy], ['貼り付け', 'Ctrl+V', DO.paste], '-', ['前へ', 'Ctrl+]', DO.up], ['後ろへ', 'Ctrl+[', DO.down], '-', ...(o && o.type === 'folder' ? [['中を編集', 'ダブルクリック', DO.enter], ['まとまりを解除', 'Ctrl+Shift+G', DO.ungroup]] : [['部品にする', '', DO.part], ['フォルダにまとめる', 'Ctrl+G', DO.group]]), ['下のレイヤーでクリッピング', 'Ctrl+Alt+G', DO.clip], ['固定する・外す', '', DO.lock], ['書き出しに追加・外す', '', DO.exp], '-', ['削除', 'Delete', DO.del]]; };
const MENUS = {
  'ファイル': () => [['新規作成…', 'Ctrl+N', DO.new], ['ホーム', '', DO.home], ['絵を配置…', '', DO.place], '-', ['保存', 'Ctrl+S', DO.save], ['PSDとして保存…', '', null], '-', ['素材をまとめて書き出す…', 'Ctrl+Shift+E', DO.export]],
  '編集': () => [['元に戻す', 'Ctrl+Z', DO.undo], ['やり直す', 'Ctrl+Y', DO.redo], '-', ['切り取り', 'Ctrl+X', DO.cut], ['コピー', 'Ctrl+C', DO.copy], ['貼り付け', 'Ctrl+V', DO.paste], ['複製', 'Ctrl+J', DO.dup], ['削除', 'Delete', DO.del], '-', ['変形', 'Ctrl+T', DO.xform], ['環境設定…', '', null]],
  'レイヤー': () => [['新しい描画レイヤー', '', DO.addpaint], ['新しい画面', '', DO.addboard], '-', ['前へ', 'Ctrl+]', DO.up], ['後ろへ', 'Ctrl+[', DO.down], ['一番前へ', '', DO.top], ['一番後ろへ', '', DO.bottom], '-', ['フォルダにまとめる', 'Ctrl+G', DO.group], ['部品にする', '', DO.part], ['まとまりを解除', 'Ctrl+Shift+G', DO.ungroup], ['下のレイヤーでクリッピング', 'Ctrl+Alt+G', DO.clip], '-', ['下のレイヤーと結合', 'Ctrl+E', null]],
  '選択': () => [['すべて選択', 'Ctrl+A', DO.all], ['選択を解除', 'Ctrl+D', DO.desel], ['範囲選択', 'M', () => setTool('marquee')], ['自動選択（色で選ぶ）', '', null]],
  '効果': () => [['縁取りを追加', '', DO.addstroke], ['影', '', DO.shadow], ['光彩', '', DO.glow], ['グラデーション', '', DO.grad], '-', ['ぼかし…', '', null], ['トーンカーブ…', '', null], ['消した部分を元に戻す', '', DO.restore]],
  '表示': () => [['拡大', 'Ctrl++', DO.zin], ['縮小', 'Ctrl+-', DO.zout], ['全体を表示', 'Ctrl+0', DO.fit], ['今の画面に合わせる', '', DO.fitb], ['実寸で表示', 'Ctrl+Shift+0', DO.z100], '-', ['左右反転', 'H', DO.flip], ['回転を戻す', '', DO.rot0], '-', [S.ui.layout === 'ps' ? 'レイヤーを左に置く（sai2に近い配置）' : 'レイヤーを右に置く（Photoshopに近い配置）', '', DO.layout], [S.ui.look === 'dark' ? '明るい配色にする' : '暗い配色にする', '', DO.look], [S.ui.labels ? '道具の名前を隠す' : '道具の名前を表示', '', DO.labels], [S.ui.coach ? '練習を閉じる' : '練習を表示', '', DO.coach]],
  'ヘルプ': () => [['機能を探す', 'Ctrl+K', DO.palette], ['キー操作', 'F1', DO.keys], ['練習を表示', '', () => { S.ui.coach = true; saveUi(); render(); }]],
};
const pop = $('#pop');
function openPop(x, y, items) { pop.innerHTML = items.map((m, i) => m === '-' ? '<hr>' : `<button data-pi="${i}" ${m[2] ? '' : 'disabled title="実装版で追加"'}><span>${m[0]}${m[2] ? '' : '（実装版で追加）'}</span><kbd>${m[1]}</kbd></button>`).join(''); pop._i = items; pop.hidden = false; pop.style.left = clamp(x, 4, innerWidth - pop.offsetWidth - 4) + 'px'; pop.style.top = clamp(y, 4, innerHeight - pop.offsetHeight - 4) + 'px'; }
function closePop() { pop.hidden = true; document.querySelectorAll('#menus .on').forEach(b => b.classList.remove('on')); }
const openMenu = b => { closePop(); const r = b.getBoundingClientRect(); openPop(r.left, r.bottom + 2, MENUS[b.dataset.menu]()); b.classList.add('on'); };
$('#menus').innerHTML = Object.keys(MENUS).map(m => `<button data-menu="${m}" aria-haspopup="true">${m}</button>`).join('');
$('#menus').addEventListener('pointerover', e => { const b = e.target.closest('[data-menu]'); if (b && !pop.hidden && $('#menus .on') && !b.classList.contains('on')) openMenu(b); });
document.addEventListener('pointerdown', e => { if (!pop.hidden && !e.target.closest('#pop,#menus')) closePop(); }, true);

// ============ 入力 ============
document.addEventListener('click', e => {
  const t = e.target.closest('[data-do],[data-menu],[data-pi],[data-pal]'); if (!t || t.disabled) return; tipOff();
  if (t.dataset.menu) return t.classList.contains('on') ? closePop() : openMenu(t);
  if (t.dataset.pi) { const f = pop._i[+t.dataset.pi][2]; closePop(); return f(); }
  if (t.dataset.pal) { closeModal(); return runCmd(t.dataset.pal); }
  if (S.editing && t.dataset.do !== 'edittext') { commitEdit(); } runCmd(t.dataset.do);
});
function runCmd(c) { const i = c.indexOf(':'); DO[i < 0 ? c : c.slice(0, i)](i < 0 ? undefined : c.slice(i + 1)); }
function field(t) {
  const { p, scope } = t.dataset; let v = t.type === 'checkbox' ? t.checked : t.type === 'range' || t.type === 'number' ? +t.value : t.value; if (t.type === 'number' && t.value === '') return;
  if (t.type === 'range') { t.style.setProperty('--v', (v - t.min) / (t.max - t.min) * 100); const b = t.parentNode.querySelector('b'); if (b) b.textContent = r1(v) + t.dataset.u; }
  if (scope === 'brush' || scope === 'eraser') { S[scope][p] = v; drawOverlay(); return; }
  if (scope === 'view') { if (p === 'z') viewAbout(mid(), { z: .05 * Math.pow(320, v / 100) }); else viewAbout(mid(), { r: Math.abs(v) < 4 ? 0 : v }); return; }
  if (scope === 'board') { edit('画面の設定を変更', () => { board()[p] = p === 'name' ? v : clamp(v, 1, 20000); }, 'b' + p); draw(); return; }
  if (p === 'x' || p === 'y') v += IX.get(S.sel[0]).board[p]; if ((p === 'w' || p === 'h' || p === 'size') && v < 1) return; setProp(p, v); draw();
}
document.addEventListener('input', e => {
  const t = e.target; if (t.id === 'palq') { palI = 0; return palRes(); } if (t.id === 'hex') { if (/^#[0-9a-f]{6}$/i.test(t.value)) { S.hsv = hex2hsv(t.value); applyColor(t.value); } return; }
  if (t.dataset.x || t.dataset.xi) return; if (t.dataset.p) field(t);
});
document.addEventListener('change', e => {
  const t = e.target; if (t.dataset.x) { S.X[t.dataset.x] = t.type === 'checkbox' ? t.checked : t.value; if (t.dataset.x !== 'dir') exportDialog(); return; } if (t.dataset.xi) { get(t.dataset.xi).skip = !t.checked; return exportDialog(); }
  if (t.dataset.p && t.dataset.scope !== 'view') { H.key = null; renderSoon(); }
});
const MAP = { v: 'tool:select', m: 'tool:marquee', t: 'tool:text', u: 'tool:shape', p: 'tool:pen', b: 'tool:brush', n: 'tool:brush', e: 'tool:eraser', g: 'tool:fill', i: 'tool:drop', a: 'tool:board', h: 'flip', x: 'swap', delete: 'del', backspace: 'del', f1: 'keys', 'ctrl+z': 'undo', 'ctrl+y': 'redo', 'ctrl+shift+z': 'redo', 'ctrl+x': 'cut', 'ctrl+c': 'copy', 'ctrl+v': 'paste', 'ctrl+j': 'dup', 'ctrl+d': 'desel', 'ctrl+a': 'all', 'ctrl+g': 'group', 'ctrl+shift+g': 'ungroup', 'ctrl+alt+g': 'clip', 'ctrl+t': 'xform', 'ctrl+s': 'save', 'ctrl+n': 'new', 'ctrl+]': 'up', 'ctrl+[': 'down', 'ctrl+0': 'fit', 'ctrl+shift+0': 'z100', 'ctrl+=': 'zin', 'ctrl++': 'zin', 'ctrl+shift++': 'zin', 'ctrl+-': 'zout', 'ctrl+shift+e': 'export', 'ctrl+k': 'palette' };
addEventListener('keydown', e => {
  if (e.key === 'Shift' && !S.shift) { S.shift = true; if ($('#player')) placeTask(); }
  if (e.isComposing) return; const t = e.target, typing = t.matches && t.matches('input[type=text],input[type=number],textarea,select');
  if (!modal.hidden) { if (e.key === 'Escape') closeModal(); else if (t.id === 'palq') { if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { palI += e.key === 'ArrowDown' ? 1 : -1; palRes(); e.preventDefault(); } if (e.key === 'Enter') { const b = $('#pal .on'); if (b) { closeModal(); runCmd(b.dataset.pal); } e.preventDefault(); } } else if (e.key === 'Tab') { const f = [...modal.querySelectorAll('button:enabled,input,select')]; if (e.shiftKey && t === f[0]) { f[f.length - 1].focus(); e.preventDefault(); } else if (!e.shiftKey && t === f[f.length - 1]) { f[0].focus(); e.preventDefault(); } } return; }
  const k = (e.ctrlKey || e.metaKey ? 'ctrl+' : '') + (e.shiftKey ? 'shift+' : '') + (e.altKey ? 'alt+' : '') + (e.code === 'Digit0' ? '0' : e.key.toLowerCase());
  if (typing && !(k === 'ctrl+k')) { if (e.key === 'Enter' || e.key === 'Escape') { t.blur(); stage.focus(); } return; }
  if (!$('#home').hidden) { if (e.key === 'Escape') DO.editor(); return; }
  if (e.key === ' ') { if (t !== stage && t.matches('button,input')) { if (t.matches('input')) return; t.blur(); } S.space = true; cursor(); drawOverlay(); e.preventDefault(); return; }
  if (e.key === 'Escape') { if (!pop.hidden) closePop(); else if (S.pen) { S.pen = null; render(); } else if (S.marq) DO.nomarq(); else if (S.tool !== 'select') setTool('select'); else if (S.iso) DO.leave(); else DO.desel(); return; }
  if (e.key === 'Enter' && t.matches('button')) return; if (e.key === 'Enter') { if (S.pen) endPen(false); else if (one() && one().type === 'text') { e.preventDefault(); DO.edittext(); } else if (one() && one().type === 'folder') DO.enter(); return; }
  if (/^Arrow/.test(e.key)) { if (t.matches('input[type=range]')) return; if (S.sel.length) { const d = e.shiftKey ? 10 : 1, m = { ArrowLeft: [-d, 0], ArrowRight: [d, 0], ArrowUp: [0, -d], ArrowDown: [0, d] }[e.key]; edit('移動', () => picked().forEach(o => moveObj(o, ...m)), 'nudge' + S.sel); draw(); e.preventDefault(); } return; }
  if (k === '[' || k === ']') { const b = S.tool === 'eraser' ? S.eraser : S.brush, d = b.size < 10 ? 1 : b.size < 40 ? 3 : 10; b.size = clamp(b.size + (k === ']' ? d : -d), 1, 300); optsBar(); drawOverlay(); return; }
  if (k === 'tab' && t === stage) { const c = document.querySelectorAll('.col,#tools,#opts'); const h = !c[0].dataset.h; c.forEach(x => { x.dataset.h = h ? '1' : ''; x.style.display = h ? 'none' : ''; }); e.preventDefault(); draw(); return; }
  if (MAP[k]) { e.preventDefault(); if (k === 'ctrl+c' || k === 'ctrl+v' || !e.repeat || /z|y|\+|-/.test(k)) runCmd(MAP[k]); }
});
addEventListener('keyup', e => { if (e.key === 'Shift') { S.shift = false; placeTask(); } if (e.key === ' ') { S.space = false; cursor(); drawOverlay(); } if (e.key === 'Alt') e.preventDefault(); if (/^Arrow/.test(e.key) && S.sel.length && e.target === stage) render(); }); addEventListener('blur', () => { S.space = S.shift = false; cursor(); });

// ---- 説明の吹き出しと通知
const tip = $('#tip'); let tt = 0; const tipOff = () => { clearTimeout(tt); tip.hidden = true; };
const tipOn = t => { const [a, b, k, m] = t.dataset.tip.split('|'); tip.innerHTML = `<b><span>${esc(a)}</span>${k ? `<kbd>${esc(k)}</kbd>` : ''}</b>${b ? `<span>${esc(b)}</span>` : ''}${m ? `<small>${esc(m)}</small>` : ''}`; tip.hidden = false; const r = t.getBoundingClientRect(), side = t.closest('#tools'); tip.style.left = clamp(side ? r.right + 8 : r.left, 6, innerWidth - tip.offsetWidth - 6) + 'px'; tip.style.top = (side ? clamp(r.top, 6, innerHeight - tip.offsetHeight - 6) : r.bottom + 8 + tip.offsetHeight > innerHeight ? r.top - tip.offsetHeight - 8 : r.bottom + 8) + 'px'; };
document.addEventListener('pointerover', e => { const t = e.target.closest && e.target.closest('[data-tip]'); tipOff(); if (t && e.pointerType !== 'touch') tt = setTimeout(() => t.isConnected && tipOn(t), 450); }); document.addEventListener('focusin', e => { if (e.target.matches('[data-tip]:focus-visible')) tipOn(e.target); }); document.addEventListener('focusout', tipOff);
function toast(m, act, fn) { const d = document.createElement('div'); d.innerHTML = `<span>${esc(m)}</span>${act ? `<button>${esc(act)}</button>` : ''}`; if (act) d.querySelector('button').onclick = () => { d.remove(); fn(); }; const T = $('#toast'); T.append(d); while (T.children.length > 1) T.firstChild.remove(); setTimeout(() => d.remove(), act ? 7000 : 4200); }

// ============ 起動 ============
const saveUi = () => { try { localStorage.setItem('gds-proto-ui', JSON.stringify(S.ui)); } catch { } };
const go = h => { if (location.hash !== '#' + h) try { history.replaceState(null, '', '#' + h); } catch { } };
const fold = (id, t) => `<button class="fold" data-do="fold:${id}" aria-label="${t}をたたむ・開く">${I('down')}${t}</button>`;
DO.fold = id => $('#' + id).classList.toggle('shut');
function boot(d) {
  try { Object.assign(S.ui, JSON.parse(localStorage.getItem('gds-proto-ui') || '{}')); } catch { }
  $('#homebtn').innerHTML = I('home'); $('#findic').innerHTML = I('find'); $('#panelbtn').innerHTML = I('panel'); $('#undob').innerHTML = I('undo'); $('#redob').innerHTML = I('redo');
  $('#colR').innerHTML = `<section class="pane" id="pcolor"><h2>${fold('pcolor', '色')}</h2><div class="in"></div></section><section class="pane" id="pprops"><h2><span class="grow">${fold('pprops', 'プロパティ')}</span><span id="propseg"></span></h2><div class="in"></div></section><section class="pane" id="player"><h2>${fold('player', 'レイヤー')}</h2><div id="layctl"></div><div id="laylist"></div><div id="laybtn"></div></section>`;
  if (d && d.files) { d.files.forEach(openDoc); S.cur = Math.min(d.cur, S.files.length - 1); H = S.files[S.cur].H; S.done = d.done; reindex(); } else { openDoc(sampleDoc()); const L = doc().boards[0].items.find(o => o.out === 'logo'); S.sel = [L.id]; S.hsv = hex2hsv('#ffffff'); }
  const route = () => { const h = location.hash; if (h === '#home') DO.home(); else if (h === '#export') { $('#home').hidden = true; render(); exportDialog(); } }; render(); fit(board()); route(); addEventListener('hashchange', route);
  let W = 0; new ResizeObserver(() => { if (stage.clientWidth && Math.abs(stage.clientWidth - W) > 2) { const first = !W; W = stage.clientWidth; if (first || !H.undo.length) fit(board()); else draw(); } }).observe(stage);
  // フォントが届いたら、文字の大きさを測り直す
  const refit = () => { IX.forEach(e => { const o = e.o; if (o.type === 'text' && !S.editing) { const c = [o.x + o.w / 2, o.y + o.h / 2], par = e.par.some(f => f.part); if (par) o._center = c; fitText(o); } }); render(); };
  if (document.fonts) { document.fonts.ready.then(refit); document.fonts.addEventListener && document.fonts.addEventListener('loadingdone', refit); }
  window.claude?.hot?.snapshot?.(() => ({ files: S.files.map(f => f.doc), cur: S.cur, done: S.done }));
}
if (window.claude?.hot?.ready) window.claude.hot.ready(boot); else boot(window.claude?.hot?.data);
