// Webへ書き出した立ち絵が、ブラウザーでソフトと同じに見えるかを確かめる。
//
//   GD_FIGURE=<フォルダ> cargo test -p gd-export --test figure -- --ignored save_for_the_browser
//   node installer/figure-check.js <フォルダ>
//
// Playwright が要る。思考エンジンが動いている時と同じ、COEP と COOP を付けて配る。
const fs = require("fs"), http = require("http"), path = require("path");
const { chromium } = require("playwright");
const root = path.resolve(process.argv[2]);
const types = { ".js": "text/javascript", ".json": "application/json", ".png": "image/png", ".wasm": "application/wasm", ".html": "text/html" };
const server = http.createServer((q, r) => {
  const file = path.join(root, decodeURIComponent(new URL(q.url, "http://a").pathname));
  const head = { "Cross-Origin-Embedder-Policy": "require-corp", "Cross-Origin-Opener-Policy": "same-origin" };
  if (q.url === "/") return r.writeHead(200, { ...head, "content-type": "text/html" }).end("<!doctype html><body style='margin:0'>");
  if (!file.startsWith(root + path.sep) || !fs.existsSync(file)) return r.writeHead(404, head).end();
  r.writeHead(200, { ...head, "content-type": types[path.extname(file)] ?? "application/octet-stream" }).end(fs.readFileSync(file));
});

(async () => {
  await new Promise((d) => server.listen(0, "127.0.0.1", d));
  const home = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch();
  let bad = 0;
  const say = (ok, text) => (console.log(ok ? "○" : "×", text), (bad += !ok));
  try {
    const page = await browser.newPage({ viewport: { width: 900, height: 800 } });
    page.on("pageerror", (e) => say(false, "エラー：" + e.message));
    page.on("console", (m) => m.type() === "error" && say(false, "エラー：" + m.text()));
    await page.goto(home);
    // 1. 同じ時刻の絵を、1画素ずつ比べる
    for (const name of ["mina", "hard"]) {
      const list = await page.evaluate(async (name) => {
        const { load } = await import(`/${name}/figure.js`);
        const info = await (await fetch(`/${name}/figure.json`)).json();
        const c = document.createElement("canvas");
        c.style.cssText = `width:${info.view[2]}px;height:${info.view[3]}px`;
        document.body.replaceChildren(c);
        const f = await load(`/${name}/`, c, { manual: true, quality: "large" });
        const out = [];
        for (const [i, k] of ["考える", "王手をかけられた", "あいさつ", "勝ち", "負け"].entries()) {
          f.scene(k);
          if (i === 3) f.face("笑顔"), f.mood(-0.8), f.wear("リボン", f.wears["リボン"][0]);
          for (let t = 0; t < 24; t++) f.tick(1 / 30);
          const mine = document.createElement("canvas");
          (mine.width = c.width), (mine.height = c.height);
          const x = mine.getContext("2d", { willReadFrequently: true });
          const on = (im) => (x.globalCompositeOperation = "source-over", (x.fillStyle = "#fff"), x.fillRect(0, 0, c.width, c.height), x.drawImage(im, 0, 0), x.getImageData(0, 0, c.width, c.height).data);
          const a = on(c), web = mine.toDataURL();
          const im = new Image();
          im.src = `/soft/${name}-${i}.png`;
          await im.decode();
          const b = on(im);
          let sum = 0, many = 0;
          for (let p = 0; p < a.length; p += 4) {
            const d = Math.max(Math.abs(a[p] - b[p]), Math.abs(a[p + 1] - b[p + 1]), Math.abs(a[p + 2] - b[p + 2]));
            (sum += d), (many += d > 24);
          }
          out.push({ k, same: im.width === c.width && im.height === c.height, mean: sum / (a.length / 4), far: (many / (a.length / 4)) * 100, web });
        }
        f.stop();
        return out;
      }, name);
      list.forEach((r, i) => {
        fs.writeFileSync(path.join(root, "soft", `${name}-${i}-web.png`), Buffer.from(r.web.split(",")[1], "base64"));
        say(r.same && r.mean < 0.35 && r.far < 0.35, `${name}「${r.k}」：差の平均 ${r.mean.toFixed(3)}、大きく違う画素 ${r.far.toFixed(3)}%`);
      });
    }
    // 2. 2人を、Workerで動かす
    const two = await page.evaluate(async () => {
      document.body.innerHTML = "<div id=a style='float:left;width:400px;height:600px'></div><div id=b style='float:left;width:400px;height:600px'></div>";
      const { load } = await import("/mina/figure.js");
      const a = await load("/mina/", document.querySelector("#a")), b = await load("/hard/", document.querySelector("#b"), { worker: false });
      const seen = [];
      a.on("scene", (n) => seen.push(n));
      a.scene("指す"), b.scene("勝ち");
      const wait = (ms) => new Promise((d) => setTimeout(d, ms));
      await wait(3200);
      const wrong = [a.scene("ない場面"), a.face("ない")];
      const out = { a: a.stats, b: b.stats, now: a.now, seen, wrong, isolated: crossOriginIsolated };
      a.busy(true), b.busy(true);
      await wait(2200);
      Object.assign(out, { slowA: a.stats.fps, slowB: b.stats.fps });
      a.stop(), b.stop();
      out.left = document.querySelectorAll("canvas").length;
      return out;
    });
    console.log(two);
    say(two.a.worker && !two.b.worker && two.isolated, "Workerと、画面の側の両方で動く");
    say(two.now === "待機" && two.seen.includes("指す") && two.seen.at(-1) === "待機", "1回だけの場面は、待機に戻る");
    say(two.a.fps >= 24 && two.b.fps >= 24 && two.slowA <= 16 && two.slowB <= 16, "ふだんは30コマ、busyで15コマ");
    say(!two.wrong[0] && !two.wrong[1] && two.left === 0, "間違えた名前では止まらず、片付けると残らない");
    // 3. 試し見のページ
    for (const [w, h, n] of [[1100, 760, "pc"], [390, 780, "phone"]]) {
      await page.setViewportSize({ width: w, height: h });
      await page.goto(home + "mina/index.html");
      await page.waitForFunction(() => globalThis.figure);
      await page.getByRole("button", { name: "喜ぶ" }).count();
      await page.getByRole("button", { name: "勝ち" }).click();
      await page.waitForTimeout(700);
      await page.screenshot({ path: path.join(root, "soft", `page-${n}.png`) });
    }
  } catch (e) {
    say(false, String(e.stack ?? e));
  }
  await browser.close();
  server.close();
  console.log(bad ? `${bad}か所がおかしい` : "全部合格");
  process.exit(bad ? 1 : 0);
})();
