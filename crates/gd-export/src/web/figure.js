// 動く立ち絵と動くイベントCGを、Webのゲームで動かす入口。
//
//   import { load } from "./mina/figure.js";
//   const mina = await load("./mina/", document.querySelector("#mina"));
//   mina.scene("考える");     // イベントCGなら shot("ゆっくり寄る")
//
// 使い方は README.md、名前の一覧は figure.d.ts か scene.d.ts にあります。
// このファイルと figure.wasm は MIT ライセンスです（LICENSES.txt）。

const WORKER = "gd-figure";
const HERE = import.meta.url;
const inside = typeof WorkerGlobalScope !== "undefined" && self instanceof WorkerGlobalScope && self.name === WORKER;

/** エンジンの評価値（歩1枚が100くらい）を、形勢の-1〜1に直す。勝率の式と同じ曲がり方。 */
export function moodFromScore(score) {
  return Number.isFinite(score) ? 2 / (1 + Math.exp(-score / 600)) - 1 : score > 0 ? 1 : score < 0 ? -1 : 0;
}

// ---------------------------------------------------------------- 計算と描画

const MODES = [
  "Normal", "Multiply", "Screen", "Overlay", "LinearDodge", "LinearBurn", "LinearLight", "ColorDodge", "ColorBurn", "VividLight", "SoftLight", "HardLight", "PinLight",
  "HardMix", "Darken", "Lighten", "DarkerColor", "LighterColor", "Difference", "Exclusion", "Subtract", "Divide", "Hue", "Saturation", "Color", "Luminosity",
];
const VERTEX = `
attribute vec2 at; attribute vec2 uv; attribute float pale; uniform vec4 map; uniform vec2 sheet; varying vec2 t; varying float v;
void main() { t = uv * sheet; v = pale; gl_Position = vec4(at * map.xy + map.zw, 0.0, 1.0); }`;
const PLAIN = `
precision highp float; varying vec2 t; varying float v; uniform sampler2D tex; uniform float power; uniform float flip;
void main() {
  vec4 c = texture2D(tex, t) * power * v;
  gl_FragColor = flip > 0.5 ? vec4(vec3(1.0 - c.a) + c.rgb, 1.0) : c;
}`;
// 色と濃さに分けた絵を、1枚に戻す
const JOIN = `
precision highp float; varying vec2 t; uniform sampler2D tex; uniform sampler2D back;
void main() { float a = texture2D(back, t).r; gl_FragColor = vec4(texture2D(tex, t).rgb * a, a); }`;
// 合成モードの計算は、ソフトの blend.rs と同じ
const BLEND = `
precision highp float; varying vec2 t; uniform sampler2D tex; uniform sampler2D back; uniform vec2 size;
uniform int mode; uniform float opacity; uniform float fill; uniform float ps; uniform float atop;
float hard(float b, float s) { return s <= 0.5 ? 2.0 * b * s : 1.0 - 2.0 * (1.0 - b) * (1.0 - s); }
float dodge(float b, float s) { return b <= 0.0 ? 0.0 : s >= 1.0 ? 1.0 : min(b / (1.0 - s), 1.0); }
float burn(float b, float i) { return b >= 1.0 ? 1.0 : i >= 1.0 ? 0.0 : max(1.0 - (1.0 - b) / (1.0 - i), 0.0); }
float lum(vec3 c) { return dot(c, vec3(0.3, 0.59, 0.11)); }
float low(vec3 c) { return min(c.r, min(c.g, c.b)); }
float high(vec3 c) { return max(c.r, max(c.g, c.b)); }
vec3 setLum(vec3 c, float l) {
  c += l - lum(c); l = lum(c); float a = low(c), b = high(c);
  if (a < 0.0) c = l + (c - l) * l / (l - a);
  if (b > 1.0) c = l + (c - l) * (1.0 - l) / (b - l);
  return c;
}
vec3 setSat(vec3 c, float s) { float a = low(c), b = high(c); return b > a ? (c - a) * s / (b - a) : vec3(0.0); }
float one(float b, float s, float f) {
  if (mode == 1) return b * s;
  if (mode == 2) return b + s - b * s;
  if (mode == 3) return hard(s, b);
  if (mode == 4) return min(b + f * s, 1.0);
  if (mode == 5) return max(b - f * (1.0 - s), 0.0);
  if (mode == 6) return clamp(b + f * (2.0 * s - 1.0), 0.0, 1.0);
  if (mode == 7) return dodge(b, f * s);
  if (mode == 8) return burn(b, f * (1.0 - s));
  if (mode == 9) return s <= 0.5 ? burn(b, f * (1.0 - 2.0 * s)) : dodge(b, f * (2.0 * s - 1.0));
  if (mode == 10) return s <= 0.5 ? b - (1.0 - 2.0 * s) * b * (1.0 - b) : b + (2.0 * s - 1.0) * (sqrt(b) - b);
  if (mode == 11) return hard(b, s);
  if (mode == 12) return s <= 0.5 ? min(b, 2.0 * s) : max(b, 2.0 * s - 1.0);
  if (mode == 13) return f >= 0.999 ? (b + s >= 1.0 ? 1.0 : 0.0) : clamp((b + f * s - f) / (1.0 - f), 0.0, 1.0);
  if (mode == 14) return min(b, s);
  if (mode == 15) return max(b, s);
  if (mode == 18) return abs(b - f * s);
  if (mode == 19) return b + s - 2.0 * b * s;
  if (mode == 20) return max(b - s, 0.0);
  if (mode == 21) return s <= 0.0 ? (b <= 0.0 ? 0.0 : 1.0) : min(b / s, 1.0);
  return s;
}
vec3 mixed(vec3 b, vec3 s, float f) {
  if (mode == 16) return lum(s) < lum(b) ? s : b;
  if (mode == 17) return lum(s) > lum(b) ? s : b;
  if (mode == 22) return setLum(setSat(s, high(b) - low(b)), lum(b));
  if (mode == 23) return setLum(setSat(b, high(s) - low(s)), lum(b));
  if (mode == 24) return setLum(s, lum(b));
  if (mode == 25) return setLum(b, lum(s));
  return vec3(one(b.r, s.r, f), one(b.g, s.g, f), one(b.b, s.b, f));
}
void main() {
  vec4 p = texture2D(tex, t), d = texture2D(back, gl_FragCoord.xy / size);
  vec3 s = p.a > 0.0 ? min(p.rgb / p.a, 1.0) : vec3(0.0), b = d.a > 0.0 ? min(d.rgb / d.a, 1.0) : vec3(0.0);
  bool filled = (mode >= 4 && mode <= 9) || mode == 13 || mode == 18;
  float amount = filled ? (ps > 0.5 ? fill : p.a * opacity * fill) : 1.0;
  float a = filled ? (ps > 0.5 ? p.a * opacity : 1.0) : p.a * opacity * fill;
  float cover = filled ? (ps > 0.5 ? a * fill : amount) : a;
  if (cover <= 0.0) { gl_FragColor = d; return; }
  float bare = atop > 0.5 ? 0.0 : (1.0 - d.a) * cover;
  gl_FragColor = vec4(d.rgb * (1.0 - a) + d.a * a * mixed(b, s, amount) + bare * s, d.a + bare);
}`;

/** 計算（figure.wasm）と描画（WebGL）。画面の側でも、裏の作業場（Worker）でも同じ物を使う。 */
class Core {
  constructor(canvas, info, wasm, sheet, image, count) {
    Object.assign(this, { canvas, info, wasm, sheet, count, held: false });
    this.now = -2;
    this.modes = new Map(MODES.map((m, i) => [m, i]));
    this.build(image);
  }

  static async open(canvas, info, base, options) {
    const sheet = pickSheet(info, options);
    const images = () => Promise.all([sheet.image, sheet.alpha].map((n) => n && picture(new URL(n, base))));
    const [wasm, image] = await Promise.all([start(new URL("figure.wasm", base)), images()]);
    const { anchors, parts, script, size, cg } = info;
    const text = new TextEncoder().encode(JSON.stringify(cg ? { size, cg, parts } : { anchors, parts, script }));
    // 場所を作ると`buffer`が替わることがあるので、先に作る
    const to = wasm.fig_text(text.length);
    new Uint8Array(wasm.memory.buffer, to, text.length).set(text);
    const count = wasm.fig_load();
    if (count < 0) throw new Error("figure.json を読めませんでした。figure.wasm と figure.json は、同じ時に書き出した物を使ってください");
    const core = new Core(canvas, info, wasm, sheet, image, count);
    image.forEach((i) => i?.close?.());
    // 絵は画面の側の記憶に残さず、描く機械が止められた時だけ読み直す
    canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); core.gl = null; });
    canvas.addEventListener("webglcontextrestored", async () => {
      const again = await images();
      core.build(again);
      again.forEach((i) => i?.close?.());
      core.draw();
    });
    return core;
  }

  build([image, alpha]) {
    const look = { alpha: true, antialias: false, depth: false, stencil: false, premultipliedAlpha: true, powerPreference: "low-power" };
    const two = this.canvas.getContext("webgl2", look);
    const gl = two || this.canvas.getContext("webgl", look);
    if (!gl) throw new Error("この機器では WebGL を使えません");
    if (!two && !gl.getExtension("OES_element_index_uint")) throw new Error("この機器の WebGL では、立ち絵を描けません");
    const program = (fragment) => {
      const p = gl.createProgram();
      for (const [kind, text] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, fragment]]) {
        const s = gl.createShader(kind);
        gl.shaderSource(s, text);
        gl.compileShader(s);
        gl.attachShader(p, s);
      }
      gl.bindAttribLocation(p, 0, "at");
      gl.bindAttribLocation(p, 1, "uv");
      gl.bindAttribLocation(p, 2, "pale");
      gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS) && !gl.isContextLost()) throw new Error("WebGL の準備に失敗しました：" + gl.getProgramInfoLog(p));
      const u = {};
      for (let i = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS) - 1; i >= 0; i--) {
        const { name } = gl.getActiveUniform(p, i);
        u[name] = gl.getUniformLocation(p, name);
      }
      return { p, u };
    };
    this.gl = gl;
    this.plain = program(PLAIN);
    this.blend = this.needsBack(this.info.draw) ? program(BLEND) : null;
    gl.vertexAttrib1f(2, 1);
    gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE);
    this.tex = alpha ? this.join(program(JOIN), image, alpha, !!two) : this.upload(image, !!two);
    if (two) {
      // 小さく出す時に、線がちらつかないようにする。隣の絵がにじむほどは縮めない
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAX_LEVEL, 2);
      gl.generateMipmap(gl.TEXTURE_2D);
    }
    // 点と三角形。パーツの絵の中の場所は変わらないので、先に渡しておく
    const texels = new Float32Array(this.wasm.memory.buffer, this.wasm.fig_texels(), this.count * 2).slice();
    const index = [];
    this.runs = [];
    let at = 0;
    this.info.parts.forEach((p, n) => {
      const dust = p.fall != null;
      const [nx, ny] = p.grid ?? [Math.max(1, Math.ceil((p.w - 1) / p.step)), Math.max(1, Math.ceil((p.h - 1) / p.step))];
      const many = dust ? p.many * 4 : (nx + 1) * (ny + 1), first = index.length, [x, y, w, h] = this.sheet.spots[n];
      for (let i = at; i < at + many; i++) {
        texels[i * 2] = x + (texels[i * 2] * w) / p.w;
        texels[i * 2 + 1] = y + (texels[i * 2 + 1] * h) / p.h;
      }
      // 舞う物は、1つずつの四角。ほかは、絵のある升だけを描く
      for (let a = at; dust && a < at + many; a += 4) index.push(a, a + 1, a + 2, a + 1, a + 3, a + 2);
      for (let r = 0; r < (p.cells?.length ?? 0); r += 2) {
        for (let c = p.cells[r]; c < p.cells[r] + p.cells[r + 1]; c++) {
          const a = at + Math.floor(c / nx) * (nx + 1) + (c % nx);
          index.push(a, a + 1, a + nx + 1, a + 1, a + nx + 2, a + nx + 1);
        }
      }
      this.runs.push({ at, many, first, length: index.length - first, dust });
      at += many;
    });
    const buffer = (kind, data, use) => {
      const b = gl.createBuffer();
      gl.bindBuffer(kind, b);
      gl.bufferData(kind, data, use);
      return b;
    };
    this.index = buffer(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(index), gl.STATIC_DRAW);
    this.texels = buffer(gl.ARRAY_BUFFER, texels, gl.STATIC_DRAW);
    this.points = buffer(gl.ARRAY_BUFFER, this.count * 8, gl.DYNAMIC_DRAW);
    this.pales = this.info.cg ? buffer(gl.ARRAY_BUFFER, this.count * 4, gl.DYNAMIC_DRAW) : null;
    this.quad = buffer(gl.ARRAY_BUFFER, 64, gl.DYNAMIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.enableVertexAttribArray(1);
    gl.disable(gl.DEPTH_TEST);
    gl.enable(gl.SCISSOR_TEST);
    this.bench = [];
    this.back = null;
  }
  needsBack(list) {
    return list.some((n) => (n.group && this.needsBack(n.group)) || !this.simple(n, !!n.clip));
  }
  /** 下の絵を読まずに、描く機械の重ね方だけで済む物か。 */
  simple(n, atop) {
    const m = n.mode || "Normal";
    return m === "Normal" || m === "Screen" || (m === "Multiply" && atop);
  }
  texture(mips) {
    const gl = this.gl, t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, mips ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return t;
  }

  upload(image, mips) {
    const gl = this.gl, t = this.texture(mips);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    return t;
  }
  /** 色の絵（JPEG）と濃さの絵（PNG）を、描く機械の中で1枚にする。元の2枚は残さない。 */
  join({ p, u }, image, alpha, mips) {
    const gl = this.gl, [w, h] = this.sheet.size;
    const a = this.upload(image, false), b = this.upload(alpha, false), out = this.texture(mips);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    const frame = gl.createFramebuffer(), quad = gl.createBuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, out, 0);
    gl.viewport(0, 0, w, h);
    gl.disable(gl.BLEND);
    gl.disable(gl.SCISSOR_TEST);
    gl.useProgram(p);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, b);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, a);
    gl.uniform1i(u.tex, 0);
    gl.uniform1i(u.back, 1);
    gl.uniform2f(u.sheet, 1, 1);
    gl.uniform4f(u.map, 2, 2, -1, -1);
    gl.bindBuffer(gl.ARRAY_BUFFER, quad);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    for (const i of [0, 1]) gl.enableVertexAttribArray(i), gl.vertexAttribPointer(i, 2, gl.FLOAT, false, 0, 0);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.deleteFramebuffer(frame), gl.deleteBuffer(quad), gl.deleteTexture(a), gl.deleteTexture(b);
    gl.bindTexture(gl.TEXTURE_2D, out);
    return out;
  }

  /** 画面の大きさ。 */
  resize(w, h) {
    const c = this.canvas;
    if (this.info.cg) this.wasm.fig_view(w / h);
    if (c.width === w && c.height === h) return;
    (c.width = w), (c.height = h);
    for (const b of this.bench) this.gl?.deleteTexture(b.tex), this.gl?.deleteFramebuffer(b.frame);
    if (this.back) this.gl?.deleteTexture(this.back);
    (this.bench = []), (this.back = null);
    this.held = true;
  }
  sheetOf(w, h) {
    const gl = this.gl, t = this.texture(false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    return t;
  }

  /** `dt`秒進める。見た目が変わったら描き直す。 */
  tick(dt) {
    const changed = this.wasm.fig_step(dt) !== 0;
    if (changed || this.held) this.draw();
    const now = this.info.cg ? this.wasm.fig_camera() : this.wasm.fig_now(), moved = now !== this.now;
    this.now = now;
    return moved;
  }

  draw() {
    const gl = this.gl, { width: w, height: h } = this.canvas;
    if (!gl || gl.isContextLost()) return;
    this.held = false;
    const memory = this.wasm.memory.buffer;
    const pts = new Float32Array(memory, this.wasm.fig_points(), this.count * 2);
    this.shown = new Uint8Array(memory, this.wasm.fig_shown(), this.runs.length);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.points);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, pts);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.index);
    if (this.pales) {
      gl.bindBuffer(gl.ARRAY_BUFFER, this.pales);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, new Float32Array(memory, this.wasm.fig_alphas(), this.count));
    }
    // イベントCGは、画面の形に合わせて見せる範囲が変わる
    const [vx, vy, vw, vh] = this.info.view ?? [0, 0, this.wasm.fig_side(0), this.wasm.fig_side(1)];
    this.map = [2 / vw, -2 / vh, -1 - (2 * vx) / vw, 1 + (2 * vy) / vh];
    // パーツごとの、画面の中での範囲（左、下、右、上）
    this.areas = this.runs.map((r, n) => {
      if (!this.shown[n]) return null;
      let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
      for (let i = r.at * 2; i < (r.at + r.many) * 2; i += 2) {
        const x = pts[i], y = pts[i + 1];
        if (x < x0) x0 = x;
        if (x > x1) x1 = x;
        if (y < y0) y0 = y;
        if (y > y1) y1 = y;
      }
      const fit = (v, n) => Math.min(Math.max(v, 0), n);
      const a = [fit(Math.floor(((x0 - vx) / vw) * w) - 1, w), fit(Math.floor((1 - (y1 - vy) / vh) * h) - 1, h), fit(Math.ceil(((x1 - vx) / vw) * w) + 1, w), fit(Math.ceil((1 - (y0 - vy) / vh) * h) + 1, h)];
      return a[2] > a[0] && a[3] > a[1] ? a : null;
    });
    gl.viewport(0, 0, w, h);
    this.aim(null, [0, 0, w, h]);
    const back = this.info.back;
    gl.clearColor(...(back ? [...back, 1] : [0, 0, 0, 0]));
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.clearColor(0, 0, 0, 0);
    this.list(this.info.draw, null, 0);
  }
  aim(frame, [x0, y0, x1, y1]) {
    this.gl.bindFramebuffer(this.gl.FRAMEBUFFER, frame);
    this.gl.scissor(x0, y0, x1 - x0, y1 - y0);
  }
  /** 見えている所の範囲。何もなければ null。 */
  area(n) {
    if (!n.group) return this.areas[n.part];
    let out = null;
    for (const c of n.group) {
      const a = c.clip ? null : this.area(c);
      if (a) out = out ? [Math.min(out[0], a[0]), Math.min(out[1], a[1]), Math.max(out[2], a[2]), Math.max(out[3], a[3])] : a;
    }
    return out;
  }
  /** 下から順に重ねる。`to`は描く先、`deep`は使っている作業台の数。 */
  list(list, to, deep) {
    for (let i = 0; i < list.length; ) {
      const n = list[i++], clips = [];
      while (i < list.length && list[i].clip) clips.push(list[i++]);
      const area = this.area(n);
      if (!area) continue;
      const over = clips.filter((c) => this.area(c));
      if (!n.group && !over.length) {
        this.put(n, to, area, false);
        continue;
      }
      // フォルダと、クリッピングの下地は、別の作業台で重ねてから置く
      const bench = this.desk(deep);
      this.clear(bench, area);
      this.alone(n, bench, area, deep + 1);
      for (const c of over) this.one(c, bench, area, deep + 1, true);
      this.put(n, to, area, false, bench);
    }
  }
  one(n, to, area, deep, atop) {
    if (!n.group) return this.put(n, to, area, atop);
    const bench = this.desk(deep);
    this.clear(bench, area);
    this.list(n.group, bench, deep + 1);
    this.put(n, to, area, atop, bench);
  }
  /** 不透明度と合成モードを外して置く。 */
  alone(n, bench, area, deep) {
    if (n.group) this.list(n.group, bench, deep);
    else this.put({ part: n.part }, bench, area, false);
  }
  desk(i) {
    if (!this.bench[i]) {
      const gl = this.gl, tex = this.sheetOf(this.canvas.width, this.canvas.height), frame = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
      this.bench[i] = { tex, frame };
    }
    return this.bench[i];
  }
  clear(bench, area) {
    this.aim(bench.frame, area);
    this.gl.clear(this.gl.COLOR_BUFFER_BIT);
  }
  /** パーツ1枚か、作業台の絵を重ねる。 */
  put(n, to, area, atop, bench) {
    const gl = this.gl, { width: w, height: h } = this.canvas;
    const mode = n.mode || "Normal", opacity = n.opacity ?? 1, fill = n.fill ?? 1;
    this.aim(to?.frame ?? null, area);
    const easy = this.simple(n, atop), { p, u } = easy ? this.plain : this.blend;
    gl.useProgram(p);
    if (easy) {
      gl.enable(gl.BLEND);
      if (mode === "Multiply") gl.blendFuncSeparate(gl.ZERO, gl.SRC_COLOR, gl.ZERO, gl.ONE);
      else {
        const src = atop ? gl.DST_ALPHA : gl.ONE, dst = mode === "Screen" ? gl.ONE_MINUS_SRC_COLOR : gl.ONE_MINUS_SRC_ALPHA;
        if (atop) gl.blendFuncSeparate(src, dst, gl.ZERO, gl.ONE);
        else gl.blendFuncSeparate(src, dst, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      }
      gl.uniform1f(u.power, opacity * fill);
      gl.uniform1f(u.flip, mode === "Multiply" ? 1 : 0);
    } else {
      gl.disable(gl.BLEND);
      gl.activeTexture(gl.TEXTURE1);
      if (!this.back) this.back = this.sheetOf(w, h);
      gl.bindTexture(gl.TEXTURE_2D, this.back);
      gl.copyTexSubImage2D(gl.TEXTURE_2D, 0, area[0], area[1], area[0], area[1], area[2] - area[0], area[3] - area[1]);
      gl.activeTexture(gl.TEXTURE0);
      gl.uniform1i(u.back, 1);
      gl.uniform2f(u.size, w, h);
      gl.uniform1i(u.mode, this.modes.get(mode) ?? 0);
      gl.uniform1f(u.opacity, opacity);
      gl.uniform1f(u.fill, fill);
      gl.uniform1f(u.ps, n.ps ? 1 : 0);
      gl.uniform1f(u.atop, atop ? 1 : 0);
    }
    gl.uniform1i(u.tex, 0);
    gl.bindTexture(gl.TEXTURE_2D, bench ? bench.tex : this.tex);
    if (bench) {
      const [x0, y0, x1, y1] = area;
      gl.bindBuffer(gl.ARRAY_BUFFER, this.quad);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, new Float32Array([x0, y0, x1, y0, x0, y1, x1, y1]));
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
      gl.vertexAttribPointer(1, 2, gl.FLOAT, false, 0, 0);
      gl.uniform4f(u.map, 2 / w, 2 / h, -1, -1);
      gl.uniform2f(u.sheet, 1 / w, 1 / h);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    } else {
      const r = this.runs[n.part], [W, H] = this.sheet.size;
      gl.bindBuffer(gl.ARRAY_BUFFER, this.points);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.texels);
      gl.vertexAttribPointer(1, 2, gl.FLOAT, false, 0, 0);
      if (r.dust) {
        gl.bindBuffer(gl.ARRAY_BUFFER, this.pales);
        gl.enableVertexAttribArray(2);
        gl.vertexAttribPointer(2, 1, gl.FLOAT, false, 0, 0);
      }
      gl.uniform4f(u.map, ...this.map);
      gl.uniform2f(u.sheet, 1 / W, 1 / H);
      gl.drawElements(gl.TRIANGLES, r.length, gl.UNSIGNED_INT, r.first * 4);
      if (r.dust) gl.disableVertexAttribArray(2);
    }
  }
  close() {
    this.gl?.getExtension("WEBGL_lose_context")?.loseContext();
    this.gl = null;
  }
}

async function get(url, what) {
  const r = await fetch(url);
  if (!r.ok) throw new Error(`${what} を読めませんでした（${r.status}）：${url}`);
  return r;
}
async function start(url) {
  const r = await get(url, "figure.wasm");
  // 配る側の設定で種類が違っていても動くよう、1度全部を読む
  const { instance } = await WebAssembly.instantiate(await r.arrayBuffer(), {});
  return instance.exports;
}
async function picture(url) {
  if (typeof createImageBitmap === "function") {
    const blob = await (await get(url, "絵")).blob();
    try {
      return await createImageBitmap(blob, { premultiplyAlpha: "premultiply", colorSpaceConversion: "none" });
    } catch {
      if (typeof Image === "undefined") return createImageBitmap(blob);
    }
  }
  const image = new Image();
  image.src = url;
  await image.decode();
  return image;
}
/** 機器に合う大きさの絵を選ぶ。 */
function pickSheet(info, { quality, need, small }) {
  const list = info.sheets;
  if (quality === "large") return list[0];
  if (quality === "small") return list[list.length - 1];
  return [...list].reverse().find((s) => small || s.scale >= need * 0.95) ?? list[0];
}

/** 一定の間隔で動かす。遅れたら、コマ数と絵の大きさを自分で下げる。 */
class Loop {
  constructor(core, tell) {
    Object.assign(this, { core, tell, fps: 30, busy: false, run: false, level: 0, good: 0, late: 0, wait: 4, size: [1, 1], id: 0 });
    this.next = typeof requestAnimationFrame === "function" ? (f) => requestAnimationFrame(f) : (f) => setTimeout(() => f(performance.now()), 8);
    this.drop = typeof cancelAnimationFrame === "function" ? (i) => cancelAnimationFrame(i) : clearTimeout;
    this.turn = this.turn.bind(this);
  }
  go(on) {
    if (this.run === on) return;
    this.run = on;
    if (!on) {
      this.tell("fps", 0);
      return this.drop(this.id);
    }
    (this.last = this.seen = performance.now()), (this.count = 0), (this.since = this.last);
    this.id = this.next(this.turn);
  }
  rate() {
    return this.busy || this.level > 0 ? Math.min(15, this.fps) : this.fps;
  }
  turn(now) {
    if (!this.run) return;
    this.id = this.next(this.turn);
    const gap = now - this.seen, step = 1000 / this.rate();
    this.seen = now;
    this.watch(gap);
    // 画面の更新の間隔に合わせて、早すぎる分だけ待つ
    if (now - this.last < step - 4) return;
    const dt = now - this.last;
    this.last = now;
    this.count++;
    if (this.core.tick(dt / 1000)) this.tell("scene", this.core.now);
    if (now - this.since > 1000) {
      this.tell("fps", Math.round((this.count * 1000) / (now - this.since)));
      (this.count = 0), (this.since = now);
    }
  }
  watch(gap) {
    if (gap > 1000) return; // 裏に回っていた時
    const slow = gap > 45;
    this.late = Math.max(0, this.late + (slow ? gap : -gap * 0.35));
    this.good = slow ? 0 : this.good + gap / 1000;
    if (this.late > 700 && this.level < 3) {
      this.shift(this.level + 1);
      this.wait = Math.min(this.wait * 2, 60);
    } else if (this.good > this.wait && this.level > 0) this.shift(this.level - 1);
  }
  shift(level) {
    Object.assign(this, { level, late: 0, good: 0 });
    this.fit();
  }
  fit(size) {
    if (size) this.size = size;
    const k = [1, 1, 0.75, 0.5][this.level];
    this.core.resize(Math.max(1, Math.round(this.size[0] * k)), Math.max(1, Math.round(this.size[1] * k)));
    if (!this.run) this.core.draw();
  }
}

/** 名前を番号にして渡す先。画面の側か、Workerの中にある。 */
function desk(core, tell) {
  const loop = new Loop(core, tell), w = core.wasm;
  const does = {
    scene: (i) => w.fig_scene(i),
    play: (i) => w.fig_play(i),
    face: (i) => w.fig_face(i),
    wear: (s, o) => w.fig_wear(s, o),
    mood: (v) => w.fig_mood(v),
    look: (on, x, y) => w.fig_look(on, x, y),
    talk: (k, v, who) => w.fig_talk(k, v, who ?? 0),
    shot: (i) => w.fig_shot(i),
    effect: (i, on) => w.fig_fall(i, on),
    calm: (on) => w.fig_calm(on),
    busy: (on) => (loop.busy = on),
    run: (on) => loop.go(on),
    size: (x, y) => loop.fit([x, y]),
    tick: (dt) => core.tick(dt) && tell("scene", core.now),
    close: () => (loop.go(false), core.close()),
  };
  return (name, ...args) => does[name](...args);
}

// ---------------------------------------------------------------- Workerの中

if (inside) {
  let send = null;
  self.onmessage = async ({ data }) => {
    if (send) return send(...data);
    try {
      const core = await Core.open(data.canvas, data.info, data.base, data.options);
      send = desk(core, (...m) => self.postMessage(m));
      send("size", ...data.size);
      self.postMessage(["ready"]);
    } catch (e) {
      self.postMessage(["failed", String(e?.message ?? e)]);
    }
  };
  let ok = false;
  try {
    const gl = new OffscreenCanvas(1, 1).getContext("webgl");
    ok = !!gl && typeof requestAnimationFrame === "function";
    gl?.getExtension("WEBGL_lose_context")?.loseContext();
  } catch {}
  self.postMessage(["hello", ok]);
}

/** Workerで描けるか、実際に作って確かめる。駄目なら null。 */
function hire(canvas) {
  return new Promise((done) => {
    let w;
    const end = (ok) => {
      clearTimeout(timer);
      if (!ok) w?.terminate();
      done(ok ? w : null);
    };
    const timer = setTimeout(end, 4000, false);
    try {
      if (!canvas.transferControlToOffscreen) return end(false);
      w = new Worker(HERE, { type: "module", name: WORKER });
      w.onerror = (e) => (e.preventDefault?.(), end(false));
      w.onmessage = ({ data }) => end(data[0] === "hello" && data[1]);
    } catch {
      end(false);
    }
  });
}

// ---------------------------------------------------------------- ゲームから使う所

/**
 * 立ち絵か、イベントCGを読み込んで動かす。
 * `place`は、<canvas>か、絵を入れる要素。
 */
export async function load(src, place, options = {}) {
  const base = new URL(src.endsWith("/") ? src : src + "/", document.baseURI);
  if (!place) throw new Error("絵を出す <canvas> か要素を渡してください");
  const info = await (await get(new URL("figure.json", base), "figure.json")).json();
  if (info.version !== 1) throw new Error("figure.js と figure.json の版が合いません。同じ時に書き出した物を使ってください");
  const own = !(place instanceof HTMLCanvasElement), canvas = own ? document.createElement("canvas") : place;
  if (own) {
    canvas.style.cssText = "display:block;width:100%;height:100%;" + (info.cg ? "object-fit:cover" : "object-fit:contain;object-position:bottom");
    place.append(canvas);
  }
  if (!canvas.hasAttribute("role")) {
    canvas.setAttribute("role", "img");
    canvas.setAttribute("aria-label", info.name);
  }
  const clean = () => own && canvas.remove();
  try {
    return await begin(info, base, canvas, options, clean);
  } catch (e) {
    clean();
    throw e;
  }
}

async function begin(info, base, canvas, options, clean) {
  const size = () => {
    const r = canvas.getBoundingClientRect();
    if (info.cg) {
      // 置いた所を埋める。絵の画素より細かくしても、きれいにはならない
      const [w, h] = r.width && r.height ? [r.width, r.height] : [960, 540];
      const dots = Math.min(globalThis.devicePixelRatio || 1, options.maxPixelRatio ?? 3);
      const s = Math.min(dots, (info.size[1] * 1.25) / h, (info.size[0] * 1.25) / w);
      return [Math.max(1, Math.round(w * s)), Math.max(1, Math.round(h * s))];
    }
    const [, , vw, vh] = info.view;
    const k = Math.min(r.width / vw, r.height / vh) || Math.min(1, 480 / vh);
    // 描いた絵より大きくしても、きれいにはならない
    const s = Math.min(k * Math.min(globalThis.devicePixelRatio || 1, options.maxPixelRatio ?? 3), 1);
    return [Math.max(1, Math.round(vw * s)), Math.max(1, Math.round(vh * s))];
  };
  const phone = globalThis.matchMedia?.("(pointer: coarse)").matches && Math.min(screen.width, screen.height) < 600;
  const how = { quality: options.quality ?? "auto", need: info.cg ? Math.max(size()[0] / info.size[0], size()[1] / info.size[1]) : size()[0] / info.view[2], small: phone || (navigator.deviceMemory ?? 8) <= 2 };
  const script = info.script, events = { scene: new Set(), shot: new Set(), end: new Set(), fps: new Set() };
  const state = { fps: 0, now: -1, worker: false };
  const tell = (kind, v) => {
    if (kind === "fps") state.fps = v;
    if (kind === "scene" && info.cg) {
      // 番号の2倍に、終わった印の1が足してある
      const i = v >> 1, name = info.cg.shots[i]?.name ?? "", before = state.now >> 1;
      state.now = v;
      if (i !== before) events.shot.forEach((f) => f(name));
      if (v >= 0 && v & 1) events.end.forEach((f) => f(name));
      return;
    }
    if (kind === "scene") state.now = v;
    const out = kind === "scene" ? script.cues[v]?.name ?? "" : v;
    events[kind]?.forEach((f) => f(out));
  };
  const worker = options.manual || options.worker === false ? null : await hire(canvas);
  let send;
  if (worker) {
    const sheet = canvas.transferControlToOffscreen();
    await new Promise((done, fail) => {
      worker.onerror = (e) => fail(new Error(e.message));
      worker.onmessage = ({ data: [kind, v] }) => (kind === "ready" ? done() : kind === "failed" ? fail(new Error(v)) : tell(kind, v));
      worker.postMessage({ canvas: sheet, info, base: base.href, options: how, size: size() }, [sheet]);
    }).catch((e) => (worker.terminate(), Promise.reject(e)));
    state.worker = true;
    send = (...m) => (worker.postMessage(m), m[0] === "close" && worker.terminate());
  } else {
    send = desk(await Core.open(canvas, info, base, how), tell);
    send("size", ...size());
  }
  const all = { info, canvas, options, send, events, state, size, clean };
  return info.cg ? new Scene(all) : new Figure(all);
}

const NAMES = { scene: "場面", face: "表情", play: "動き", wear: "差分", shot: "カメラの動き", effect: "舞う物" };

/** 立ち絵とイベントCGで、同じに使う所。 */
class Live {
  #a;
  #off = [];
  #stopped = false;
  #seen = true;
  #paused = false;
  #voices = new Map();

  constructor(a) {
    this.#a = a;
    const { info, canvas, options, send } = a;
    this.name = info.name;
    this.canvas = canvas;
    const on = (who, kind, f) => {
      who?.addEventListener?.(kind, f);
      this.#off.push(() => who?.removeEventListener?.(kind, f));
    };
    const fit = () => send("size", ...a.size());
    if (typeof ResizeObserver === "function") {
      const r = new ResizeObserver(fit);
      r.observe(canvas);
      this.#off.push(() => r.disconnect());
    } else on(globalThis, "resize", fit);
    // 画面の外や、裏のタブでは止める
    if (typeof IntersectionObserver === "function") {
      const r = new IntersectionObserver((list) => ((this.#seen = list[list.length - 1].isIntersecting), this.#run()));
      r.observe(canvas);
      this.#off.push(() => r.disconnect());
    }
    on(document, "visibilitychange", () => this.#run());
    const less = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)");
    const calm = () => send("calm", (options.calm ?? "auto") === "auto" ? (less?.matches ? 1 : 0) : options.calm ? 1 : 0);
    calm();
    on(less, "change", calm);
    this.listen = on;
    if (options.busy) this.busy(true);
  }
  /** 始めの様子を決め終わったら、動かし始める。 */
  start() {
    if (this.#a.options.manual) this.send("tick", 0);
    this.#run();
  }

  get all() {
    return this.#a;
  }
  /** 今のコマ数、Workerで動いているか。様子を見る時に使う。 */
  get stats() {
    const { fps, worker } = this.#a.state;
    return { fps, worker, width: this.canvas.width, height: this.canvas.height };
  }
  talk(what, who = 0) {
    // 0は全員。ほかの人が話している所は、止めない
    for (const [k, stop] of [...this.#voices]) if (!who || !k || k === who) stop(), this.#voices.delete(k);
    if (what == null || what === false) return this.send("talk", 0, 0, who);
    if (what === true) return this.send("talk", 1, 0, who);
    if (typeof what === "number") return this.send("talk", 2, what, who);
    if (typeof what === "string") {
      // せりふの長さだけ、口を動かす
      const id = setTimeout(() => this.talk(false, who), Math.max(400, [...what].length * 130));
      this.#voices.set(who, () => clearTimeout(id));
      return this.send("talk", 1, 0, who);
    }
    this.#hear(what, who);
    return true;
  }
  busy(on = true) {
    return this.send("busy", !!on);
  }
  pause(on = true) {
    this.#paused = !!on;
    this.#run();
  }
  tick(secs) {
    return this.send("tick", secs);
  }
  on(kind, f) {
    this.#a.events[kind]?.add(f);
    return () => this.#a.events[kind]?.delete(f);
  }
  stop() {
    if (this.#stopped) return;
    this.talk(false);
    this.send("close");
    this.#stopped = true;
    this.#off.forEach((f) => f());
    this.#a.clean();
  }

  send(...m) {
    if (this.#stopped) return false;
    this.#a.send(...m);
    return true;
  }
  find(kind, list, name) {
    const i = list.indexOf(name);
    // 名前を間違えても、ゲームは止めない
    if (i < 0) console.warn(`「${this.name}」に、${NAMES[kind]}「${name}」はありません。使える名前：${list.join("、")}`);
    return i;
  }
  call(kind, list, name) {
    const i = this.find(kind, list, name);
    return i >= 0 && this.send(kind, i);
  }
  #run() {
    this.send("run", !this.#paused && this.#seen && !document.hidden && !this.#a.options.manual);
  }

  /** 声の大きさに、口を合わせる。 */
  async #hear(voice, who) {
    let live = true, id = 0;
    const el = typeof HTMLMediaElement !== "undefined" && voice instanceof HTMLMediaElement ? voice : null;
    const end = () => this.talk(false, who);
    this.#voices.set(who, () => {
      live = false;
      clearInterval(id);
      el?.removeEventListener("ended", end);
      el?.removeEventListener("pause", end);
    });
    el?.addEventListener("ended", end);
    el?.addEventListener("pause", end);
    const meter = await ear(voice, el).catch(() => null);
    if (!live) return;
    if (!meter) return void this.send("talk", 1, 0, who); // 声を調べられない時は、自動の口にする
    const data = new Uint8Array(meter.fftSize);
    id = setInterval(() => {
      meter.getByteTimeDomainData(data);
      let sum = 0;
      for (const v of data) sum += (v - 128) ** 2;
      this.send("talk", 2, Math.min(1, Math.max(0, Math.sqrt(sum / data.length) / 128 - 0.01) * 5.5), who);
    }, 33);
  }
}

class Figure extends Live {
  constructor(a) {
    super(a);
    const { info, options } = a, s = info.script;
    this.scenes = s.cues.map((c) => c.name);
    this.faces = s.feels.map((f) => f.name);
    this.moves = s.takes.map((t) => t.name);
    this.wears = Object.fromEntries(s.switches.filter((w) => !w.face).map((w) => [w.name, w.options.map((o) => o[1])]));
    if (options.scene) this.scene(options.scene);
    if (options.face) this.face(options.face);
    this.start();
  }

  /** 今の場面の名前。 */
  get now() {
    return this.scenes[this.all.state.now] ?? "";
  }

  scene(name) {
    return this.call("scene", this.scenes, name);
  }
  play(name) {
    return this.call("play", this.moves, name);
  }
  face(name) {
    if (name == null || name === "") return this.send("face", -1);
    return this.call("face", this.faces, name);
  }
  wear(what, option) {
    if (this.find("wear", Object.keys(this.wears), what) < 0) return false;
    const s = this.all.info.script.switches.findIndex((w) => !w.face && w.name === what);
    const o = option == null ? -1 : this.find("wear", this.wears[what], option);
    return option != null && o < 0 ? false : this.send("wear", s, o);
  }
  mood(v) {
    return this.send("mood", Number(v) || 0);
  }
  look(x, y) {
    if (x == null || y == null) return this.send("look", 0, 0, 0);
    // 顔の中心から見て、どちらにあるか
    const r = this.canvas.getBoundingClientRect(), { view, anchors } = this.all.info, k = Math.min(r.width / view[2], r.height / view[3]);
    const fit = getComputedStyle(this.canvas).objectPosition.includes("100%") ? 1 : 0.5;
    const cx = r.left + (r.width - view[2] * k) / 2 + (anchors.head.x - view[0]) * k, cy = r.top + (r.height - view[3] * k) * fit + (anchors.head.y - view[1]) * k;
    const far = Math.max(view[3] * k * 0.45, 1);
    return this.send("look", 1, (x - cx) / far, (y - cy) / far);
  }
}

/** 動くイベントCG。 */
class Scene extends Live {
  constructor(a) {
    super(a);
    const { cg } = a.info, { options } = a;
    this.shots = cg.shots.map((s) => s.name);
    this.effects = a.info.effects;
    this.people = [...new Set(cg.folds.filter((f) => f.kind === "Mouth").map((f) => f.who))];
    if (options.follow ?? cg.follow) this.listen(globalThis, "pointermove", (e) => this.look(e.clientX, e.clientY));
    if (options.shot) this.shot(options.shot);
    for (const [name, on] of Object.entries(options.effects ?? {})) this.effect(name, on);
    this.start();
  }

  /** 今のカメラの動きの名前。 */
  get now() {
    return this.shots[this.all.state.now >> 1] ?? "";
  }
  /** カメラを動かす。同じ名前を呼ぶと、始めからやり直す。 */
  shot(name) {
    return this.call("shot", this.shots, name);
  }
  effect(name, on = true) {
    const i = this.find("effect", this.effects, name);
    return i >= 0 && this.send("effect", i, on ? 1 : 0);
  }
  /** 視点を少しだけ動かして、奥行きを見せる。 */
  look(x, y) {
    if (x == null || y == null) return this.send("look", 0, 0, 0);
    const r = this.canvas.getBoundingClientRect();
    return this.send("look", 1, ((x - r.left) / (r.width || 1)) * 2 - 1, ((y - r.top) / (r.height || 1)) * 2 - 1);
  }
}

const ears = new WeakMap();
let sound = null;
/** 声の大きさを読む物。声の出方は変えない。 */
async function ear(voice, el) {
  if (ears.has(voice)) return ears.get(voice);
  const mine = !el;
  // ほかのサイトの音は、調べようとすると聞こえなくなるので触らない
  if (el && el.currentSrc && new URL(el.currentSrc).origin !== location.origin && !/^(blob|data):/.test(el.currentSrc) && !el.crossOrigin) return null;
  const ctx = mine ? voice.context : (sound ??= new AudioContext());
  if (ctx.state !== "running") await Promise.race([ctx.resume(), new Promise((d) => setTimeout(d, 250))]);
  // 動いていないのにつなぐと、音が消えてしまう
  if (ctx.state !== "running") return null;
  const meter = ctx.createAnalyser();
  meter.fftSize = 512;
  if (mine) voice.connect(meter);
  else {
    const s = ctx.createMediaElementSource(el);
    s.connect(meter);
    s.connect(ctx.destination);
  }
  ears.set(voice, meter);
  return meter;
}
