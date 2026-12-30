// 文書データ → SVG。画面の状態（選択や道具）は持たない。
const $ = s => document.querySelector(s);
const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
const rad = d => d * Math.PI / 180;
const r1 = n => Math.round(n * 10) / 10;

const ICON = {
  select: 'M6 3l13 9-6.2 1.2L9.6 19z', marquee: 'M4 8V4h4M12 4h3M20 8V4M20 12v3M20 20h-4M12 20H8M4 20v-4M4 12v-1', text: 'M5 7V4h14v3M12 4v16M9 20h6',
  shape: 'M4 4h10v10H4zM14.5 10a5 5 0 1 1-4.5 6', pen: 'M12 3l5 9-3 7h-4l-3-7zM12 3v9M9 22h6', brush: 'M20 4c-5 2-9 6-11 10l2 2c4-2 8-7 9-12zM8.5 14.5c-3 0-3 3-5 4.5 3 1.5 7 .5 7.5-2.5',
  eraser: 'M9 20l-5-5L14 5l6 6-9 9zM9 10l6 6M9 20h11', fill: 'M5 11l7-7 7 7-7 7zM9 7L7 4M20 15c1 2 1.5 3 1.5 4a1.5 1.5 0 0 1-3 0c0-1 .5-2 1.5-4z', drop: 'M14 6l4 4M12 8l4 4-8 8H4v-4zM16 8l2-3a2 2 0 0 1 3 3l-3 2',
  board: 'M7 2v18M17 4v18M2 7h18M4 17h18', hand: 'M8 13V6a1.5 1.5 0 0 1 3 0v5-7a1.5 1.5 0 0 1 3 0v7-5a1.5 1.5 0 0 1 3 0v8c0 5-3 7-6 7s-4-2-7-7c-1-2 1-3 2-2z',
  eye: 'M2 12c4-7 16-7 20 0-4 7-16 7-20 0zM12 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z', eyeoff: 'M4 4l16 16M2 12c1-2 3-4 5-5M10 6c5-1 10 2 12 6-1 1-2 3-3 3.5M14 18c-5 1-10-2-12-6',
  lock: 'M6 11h12v9H6zM8 11V8a4 4 0 0 1 8 0v3', unlock: 'M6 11h12v9H6zM8 11V7a4 4 0 0 1 7.5-1.5', folder: 'M3 6h6l2 2h10v11H3z', image: 'M3 5h18v14H3zM3 16l5-5 4 4 3-3 6 5M15 9h.01', part: 'M12 3l4 4-4 4-4-4zM12 13l4 4-4 4-4-4zM7 8l4 4-4 4-4-4zM17 8l4 4-4 4-4-4z',
  plus: 'M12 5v14M5 12h14', minus: 'M5 12h14', trash: 'M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5', copy: 'M8 8h12v12H8zM16 8V4H4v12h4', home: 'M3 11l9-8 9 8M6 9v11h12V9', find: 'M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM15.5 15.5L21 21',
  exp: 'M12 3v12M7 8l5-5 5 5M4 14v6h16v-6', down: 'M6 9l6 6 6-6', right: 'M9 6l6 6-6 6', close: 'M6 6l12 12M18 6L6 18', link: 'M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1', refresh: 'M20 5v5h-5M4 19v-5h5M19 10a7.5 7.5 0 0 0-13-3M5 14a7.5 7.5 0 0 0 13 3',
  flip: 'M12 3v18M9 7l-6 10h6zM15 7l6 10h-6z', fit: 'M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5', undo: 'M8 5L4 9l4 4M4 9h10a5 5 0 0 1 0 10H9', redo: 'M16 5l4 4-4 4M20 9H10a5 5 0 0 0 0 10h5', check: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM8 12l3 3 5-6', circle: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z',
  al: 'M4 3v18M8 7h12v3H8zM8 14h7v3H8z', ac: 'M12 3v18M5 7h14v3H5zM8 14h8v3H8z', ar: 'M20 3v18M4 7h12v3H4zM9 14h7v3H9z', at: 'M3 4h18M7 8h3v12H7zM14 8h3v7h-3z', am: 'M3 12h18M7 5h3v14H7zM14 8h3v8h-3z', ab: 'M3 20h18M7 4h3v12H7zM14 9h3v7h-3z',
  tl: 'M4 6h16M4 12h10M4 18h13', tc: 'M4 6h16M7 12h10M5 18h14', tr: 'M4 6h16M10 12h10M7 18h13', vert: 'M17 4v16M12 4v11M7 4v14M17 20l-2-2M17 20l2-2', horz: 'M4 7h16M4 12h11M4 17h14', panel: 'M3 5h18v14H3zM14 5v14', mask: 'M3 5h18v14H3zM12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7z',
  rect: 'M4 6h16v12H4z', ellipse: 'M12 6c5 0 8 2.7 8 6s-3 6-8 6-8-2.7-8-6 3-6 8-6z', star: 'M12 3l2.7 6 6.3.6-4.800 4.200 1.5 6.200-5.7-3.400L6.300 20l1.5-6.200L3 9.600 9.300 9z', round: 'M8 6h8a4 4 0 0 1 4 4v4a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4v-4a4 4 0 0 1 4-4z', tri: 'M12 4l9 16H3z', edit: 'M4 20l1-5L16 4l4 4L9 19zM13 7l4 4', size: 'M4 20L20 4M20 10V4h-6M4 14v6h6', sun: 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5L19 19M5 19l1.5-1.5M17.5 6.5L19 5',
};
const I = n => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="${ICON[n] || ICON.circle}"/></svg>`;

const BLENDS = [['normal', '通常', 'normal', 1], ['multiply', '乗算', 'multiply', 1], ['screen', 'スクリーン', 'screen', 1], ['overlay', 'オーバーレイ', 'overlay', 1], ['lumi', '発光', 'plus-lighter', 1], ['shade', '陰影', 'color-burn', 1],
  ['darken', '比較（暗）', 'darken'], ['lighten', '比較（明）', 'lighten'], ['soft', 'ソフトライト', 'soft-light'], ['hard', 'ハードライト', 'hard-light'], ['diff', '差の絶対値', 'difference'], ['hue', '色相', 'hue'], ['sat', '彩度', 'saturation'], ['color', 'カラー', 'color'], ['lum', '輝度', 'luminosity']];
const blendName = b => BLENDS.find(x => x[0] === b)[1];

// ---- 大きさの計算
const mctx = document.createElement('canvas').getContext('2d');
const weight = f => ({ 'M PLUS Rounded 1c': 800, 'Noto Sans JP': 700, 'Shippori Mincho': 700 }[f] || 400);
const fam = f => `'${f}','Noto Sans JP',sans-serif`;
function measureText(o) {
  mctx.font = `${weight(o.font)} ${o.size}px ${fam(o.font)}`;
  const lines = o.text.split('\n'), len = l => o.vertical
    ? [...l].reduce((a, c) => a + (c.charCodeAt(0) < 256 ? mctx.measureText(c).width : o.size) + o.ls, -o.ls)
    : mctx.measureText(l).width + Math.max(0, [...l].length - 1) * o.ls;
  const long = Math.max(o.size * 0.5, ...lines.map(len)), across = lines.length * o.size * o.lh;
  return o.vertical ? { w: across, h: long } : { w: long, h: across };
}
function fitText(o) {
  const m = measureText(o);
  if (o._center) { o.x = o._center[0] - m.w / 2; o.y = o._center[1] - m.h / 2; }
  else if (o.align === 'center') { o.x += (o.w - m.w) / 2; }
  else if (o.align === 'right') { o.x += o.w - m.w; }
  o.w = m.w; o.h = m.h; delete o._center;
}
function bounds(o) {
  if (o.type !== 'folder') return { x: o.x, y: o.y, w: o.w, h: o.h };
  return union(o.items.map(bounds)) || { x: o.x, y: o.y, w: 0, h: 0 };
}
function union(list) {
  if (!list.length) return null;
  const x = Math.min(...list.map(b => b.x)), y = Math.min(...list.map(b => b.y));
  return { x, y, w: Math.max(...list.map(b => b.x + b.w)) - x, h: Math.max(...list.map(b => b.y + b.h)) - y };
}
// 縁取り・影まで含めた「見た目の大きさ」。書き出しはこの大きさで行う。
function extent(o) {
  if (o.type === 'folder') return union(o.items.filter(i => i.vis).map(extent)) || bounds(o);
  const s = (o.strokes || []).reduce((a, k) => a + k.w, 0), b = bounds(o);
  let l = s, t = s, r = s, d = s;
  if (o.shadow) { const h = o.shadow, k = h.b * 1.6; l = Math.max(l, s + k - h.x); r = Math.max(r, s + k + h.x); t = Math.max(t, s + k - h.y); d = Math.max(d, s + k + h.y); }
  if (o.glow) { const k = s + o.glow.b * 2; l = Math.max(l, k); r = Math.max(r, k); t = Math.max(t, k); d = Math.max(d, k); }
  return { x: b.x - l, y: b.y - t, w: b.w + l + r, h: b.h + t + d };
}

// ---- 形
function starPath(o, n, inner) {
  let d = ''; const cx = o.x + o.w / 2, cy = o.y + o.h / 2;
  for (let i = 0; i < n * 2; i++) { const a = -Math.PI / 2 + i * Math.PI / n, k = i % 2 ? inner : 1; d += (i ? 'L' : 'M') + r1(cx + Math.cos(a) * o.w / 2 * k) + ' ' + r1(cy + Math.sin(a) * o.h / 2 * k); }
  return d + 'Z';
}
function shapePath(o) {
  const { x, y, w, h } = o, X = t => r1(x + w * t), Y = t => r1(y + h * t);
  switch (o.kind) {
    case 'ellipse': return `M${x} ${y + h / 2}a${w / 2} ${h / 2} 0 1 0 ${w} 0a${w / 2} ${h / 2} 0 1 0 ${-w} 0Z`;
    case 'star': return starPath(o, 5, 0.48);
    case 'tri': return `M${x + w / 2} ${y}L${x + w} ${y + h}H${x}Z`;
    case 'drop': return `M${X(.5)} ${Y(0)}C${X(.62)} ${Y(.25)} ${X(1)} ${Y(.42)} ${X(1)} ${Y(.68)}C${X(1)} ${Y(1.1)} ${X(0)} ${Y(1.1)} ${X(0)} ${Y(.68)}C${X(0)} ${Y(.42)} ${X(.38)} ${Y(.25)} ${X(.5)} ${Y(0)}Z`;
    case 'moon': return `M${X(.62)} ${Y(0)}C${X(.1)} ${Y(.02)} ${X(-.12)} ${Y(.55)} ${X(.2)} ${Y(.85)}C${X(.45)} ${Y(1.1)} ${X(.9)} ${Y(1)} ${X(1)} ${Y(.68)}C${X(.6)} ${Y(.8)} ${X(.3)} ${Y(.42)} ${X(.62)} ${Y(0)}Z`;
    case 'path': return penPath(o.pts, o.closed);
    default: { const r = Math.min(o.radius || 0, w / 2, h / 2); return r ? `M${x + r} ${y}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${-(w - 2 * r)}a${r} ${r} 0 0 1 ${-r} ${-r}v${-(h - 2 * r)}a${r} ${r} 0 0 1 ${r} ${-r}Z` : `M${x} ${y}h${w}v${h}h${-w}Z`; }
  }
}
function penPath(pts, closed) { // pts: [x, y, 出ハンドルdx, dy]。入ハンドルは反対側。
  let d = '';
  pts.forEach((p, i) => { if (!i) d = `M${r1(p[0])} ${r1(p[1])}`; else d += seg(pts[i - 1], p); });
  if (closed && pts.length > 2) d += seg(pts[pts.length - 1], pts[0]) + 'Z';
  return d;
  function seg(a, b) { return `C${r1(a[0] + a[2])} ${r1(a[1] + a[3])} ${r1(b[0] - b[2])} ${r1(b[1] - b[3])} ${r1(b[0])} ${r1(b[1])}`; }
}
function strokeSvg(s, col) {
  const c = col || s.c, p = s.pts;
  if (p.length === 1) return `<circle cx="${p[0][0]}" cy="${p[0][1]}" r="${s.s * p[0][2] / 2}" fill="${c}"/>`;
  const flat = p.every(q => q[2] === p[0][2]);
  if (flat) {
    let d = `M${p[0][0]} ${p[0][1]}`;
    for (let i = 1; i < p.length - 1; i++) d += `Q${p[i][0]} ${p[i][1]} ${r1((p[i][0] + p[i + 1][0]) / 2)} ${r1((p[i][1] + p[i + 1][1]) / 2)}`;
    d += `L${p[p.length - 1][0]} ${p[p.length - 1][1]}`;
    return `<path d="${d}" fill="none" stroke="${c}" stroke-width="${r1(s.s * p[0][2])}" stroke-linecap="round" stroke-linejoin="round"/>`;
  }
  let out = ''; for (let i = 1; i < p.length; i++) out += `<path d="M${p[i - 1][0]} ${p[i - 1][1]}L${p[i][0]} ${p[i][1]}" stroke-width="${r1(s.s * (p[i - 1][2] + p[i][2]) / 2)}"/>`;
  return `<g fill="none" stroke="${c}" stroke-linecap="round">${out}</g>`;
}

// ---- 1つ分の絵（p はidの接頭辞）
function fillRef(o, p) {
  const f = o.fill; if (!f) return ['', 'none'];
  if (f.t === 'solid') return ['', f.a];
  return [`<linearGradient id="${p}f${o.id}" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1="${r1(o.y)}" y2="${r1(o.y + o.h)}"><stop offset=".08" stop-color="${f.a}"/><stop offset=".92" stop-color="${f.b}"/></linearGradient>`, `url(#${p}f${o.id})`];
}
function textEl(o, attrs) {
  const L = o.text.split('\n'), step = o.size * o.lh, st = `font-family="${esc(fam(o.font))}" font-weight="${weight(o.font)}" font-size="${r1(o.size)}" letter-spacing="${o.ls}"`;
  return `<g ${st} ${attrs}>` + L.map((l, i) => {
    if (o.vertical) return `<text writing-mode="vertical-rl" x="${r1(o.x + o.w - step * (i + .5))}" y="${r1(o.y)}">${esc(l)}</text>`;
    const w = o.align === 'left' ? 0 : (o.w - measureText({ ...o, text: l }).w) * (o.align === 'center' ? .5 : 1);
    return `<text xml:space="preserve" x="${r1(o.x + w)}" y="${r1(o.y + step * i + step / 2 + o.size * .37)}">${esc(l)}</text>`;
  }).join('') + '</g>';
}
function body(o, p) {
  if (o.type === 'folder') return drawList(o.items, p);
  if (o.type === 'image') {
    const [w, h] = ART_SIZE[o.src], a = o.adj, f = a.b !== 100 || a.s !== 100 || a.h ? ` style="filter:brightness(${a.b}%) saturate(${a.s}%) hue-rotate(${a.h}deg)"` : '';
    return `<g${f}><svg x="${o.x}" y="${o.y}" width="${o.w}" height="${o.h}" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none">${ART[o.src](p + o.src + o.ver, o.ver)}</svg></g>`;
  }
  if (o.type === 'paint') {
    let acc = '', n = 0;
    o.strokes2.forEach(s => {
      if (s.e) { const id = `${p}e${o.id}_${n++}`; acc = `<mask id="${id}" maskUnits="userSpaceOnUse" x="-9999" y="-9999" width="29999" height="29999"><rect x="-9999" y="-9999" width="29999" height="29999" fill="#fff"/>${strokeSvg(s, '#000')}</mask><g mask="url(#${id})">${acc}</g>`; }
      else acc += `<g opacity="${s.o / 100}">${strokeSvg(s)}</g>`;
    });
    return acc;
  }
  const [def, ref] = fillRef(o, p); let out = def, sum = 0; const ks = [];
  (o.strokes || []).forEach(k => { sum += k.w; ks.unshift([k.c, sum]); });
  const el = o.type === 'text' ? a => textEl(o, a) : a => `<path d="${shapePath(o)}" ${a}/>`;
  if (o.kind === 'path' && !o.closed) { out += el(`fill="none" stroke="${ks[0] ? ks[0][0] : '#fff'}" stroke-width="${ks[0] ? ks[0][1] : 2}" stroke-linecap="round" stroke-linejoin="round"`); }
  else { ks.forEach(k => { out += el(`fill="${k[0]}" stroke="${k[0]}" stroke-width="${r1(k[1] * 2)}" stroke-linejoin="round"`); }); out += el(`fill="${ref}"`); }
  if (o.shadow || o.glow) {
    let f = '', m = '';
    if (o.shadow) { const h = o.shadow; f += `<feGaussianBlur in="SourceAlpha" stdDeviation="${h.b / 2}"/><feOffset dx="${h.x}" dy="${h.y}"/><feComponentTransfer result="sa"><feFuncA type="linear" slope="1"/></feComponentTransfer><feFlood flood-color="${h.c}" flood-opacity="${h.op / 100}"/><feComposite in2="sa" operator="in" result="s"/>`; m += '<feMergeNode in="s"/>'; }
    if (o.glow) { const g = o.glow; f += `<feGaussianBlur in="SourceAlpha" stdDeviation="${g.b / 2}" result="gb"/><feFlood flood-color="${g.c}"/><feComposite in2="gb" operator="in" result="g"/>`; m += '<feMergeNode in="g"/><feMergeNode in="g"/>'; }
    const e = extent(o);
    out = `<filter id="${p}x${o.id}" filterUnits="userSpaceOnUse" x="${r1(e.x - 8)}" y="${r1(e.y - 8)}" width="${r1(e.w + 16)}" height="${r1(e.h + 16)}" color-interpolation-filters="sRGB">${f}<feMerge>${m}<feMergeNode in="SourceGraphic"/></feMerge></filter><g filter="url(#${p}x${o.id})">${out}</g>`;
  }
  return out;
}
function drawOne(o, p, list, idx) {
  if (!o.vis) return '';
  let g = body(o, p);
  if (o.type === 'text' && (p === '' || p === 'i')) g = `<rect x="${r1(o.x)}" y="${r1(o.y)}" width="${r1(o.w)}" height="${r1(o.h)}" fill="transparent"/>${g}`; // 文字はすき間をクリックしても選べる
  if (o.er && o.er.length) { const id = `${p}r${o.id}`; g = `<mask id="${id}" maskUnits="userSpaceOnUse" x="-9999" y="-9999" width="29999" height="29999"><rect x="-9999" y="-9999" width="29999" height="29999" fill="#fff"/>${o.er.map(s => s.rect ? `<rect x="${s.rect[0]}" y="${s.rect[1]}" width="${s.rect[2]}" height="${s.rect[3]}"/>` : strokeSvg(s, '#000')).join('')}</mask><g mask="url(#${id})">${g}</g>`; }
  if (o.crop) { const id = `${p}c${o.id}`, c = o.crop; g = `<clipPath id="${id}"><rect x="${c[0]}" y="${c[1]}" width="${c[2]}" height="${c[3]}"/></clipPath><g clip-path="url(#${id})">${g}</g>`; }
  if (o.rot) { const b = bounds(o); g = `<g transform="rotate(${o.rot} ${r1(b.x + b.w / 2)} ${r1(b.y + b.h / 2)})">${g}</g>`; }
  const st = []; let op = o.op;
  if (o.part && o.states && o.state !== 'normal') { const s = o.states[o.state]; g = `<g transform="translate(0 ${s.dy})" style="filter:brightness(${s.b}%) saturate(${s.s}%)">${g}</g>`; op = op * s.op / 100; }
  if (op < 100) st.push(`opacity:${op / 100}`);
  if (o.blend !== 'normal') st.push(`mix-blend-mode:${BLENDS.find(x => x[0] === o.blend)[2]}`);
  if (o.clip && list) {
    let k = idx - 1; while (k >= 0 && list[k].clip) k--;
    if (k >= 0) { const id = `${p}m${o.id}`; g = `<mask id="${id}" style="mask-type:alpha" maskUnits="userSpaceOnUse" x="-9999" y="-9999" width="29999" height="29999">${list[k].vis ? drawOne({ ...list[k], blend: 'normal' }, p + 'k', null, 0) : ''}</mask><g mask="url(#${id})">${g}</g>`; }
  }
  return `<g data-id="${o.id}"${st.length ? ` style="${st.join(';')}"` : ''}>${g}</g>`;
}
const drawList = (list, p) => list.map((o, i) => drawOne(o, p, list, i)).join('');

function thumb(o, pad = 0.06, full) {
  const b = full ? extent(o) : bounds(o), m = Math.max(b.w, b.h, 1) * pad;
  return `<svg viewBox="${r1(b.x - m)} ${r1(b.y - m)} ${r1(b.w + 2 * m)} ${r1(b.h + 2 * m)}">${drawOne({ ...o, vis: true, op: 100, blend: 'normal', clip: false }, 't' + (thumb.n = (thumb.n || 0) + 1) + '_', null, 0)}</svg>`;
}
// 9スライスで横に1.5倍伸ばした見本。角はそのまま、辺と中央だけ伸ばす。
function nine(o) {
  const b = bounds(o), s = o.slice, f = o.items.find(i => i.type === 'shape') || o, e = (f.strokes || []).reduce((a, k) => a + k.w, 0) + 1, W = b.w * 1.5, H = b.h;
  const xs = [-e, s.l, b.w - s.r, b.w + e], ys = [-e, s.t, b.h - s.b, b.h + e], X = [-e, s.l, W - s.r, W + e], Y = ys; let out = '';
  for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) { const w = xs[i + 1] - xs[i], h = ys[j + 1] - ys[j]; if (w > 0 && h > 0) out += `<svg x="${X[i]}" y="${Y[j]}" width="${X[i + 1] - X[i] + .6}" height="${Y[j + 1] - Y[j] + .6}" viewBox="${b.x + xs[i]} ${b.y + ys[j]} ${w} ${h}" preserveAspectRatio="none">${drawOne({ ...f, shadow: null }, `n${i}${j}_`, null, 0)}</svg>`; }
  return `<svg viewBox="${-e} ${-e} ${W + 2 * e} ${H + 2 * e}" style="display:block;width:100%;max-height:96px;margin-top:8px">${out}</svg>`;
}
