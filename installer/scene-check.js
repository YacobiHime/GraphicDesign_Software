// Webへ書き出したイベントCGが、ブラウザーでソフトと同じに見えるかを確かめる。
//
//   GD_FIGURE=<フォルダ> cargo test -p gd-export --test stage -- --ignored save_for_the_browser
//   node installer/scene-check.js <フォルダ>
//
// Playwright が要る。思考エンジンが動いている時と同じ、COEP と COOP を付けて配る。
const fs = require("fs"), http = require("http"), path = require("path");
const { chromium } = require("playwright");
const root = path.resolve(process.argv[2]);
const types = { ".js": "text/javascript", ".json": "application/json", ".png": "image/png", ".jpg": "image/jpeg", ".wasm": "application/wasm", ".html": "text/html" };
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
    const page = await browser.newPage({ viewport: { width: 1000, height: 800 } });
    page.on("pageerror", (e) => say(false, "エラー：" + e.message));
    page.on("console", (m) => m.type() === "error" && say(false, "エラー：" + m.text()));
    await page.goto(home);
    // 1. 3つの画面の形で、同じ時刻の絵を、1画素ずつ比べる
    for (const name of ["vista", "hard"]) {
      for (const [k, [w, h]] of [[960, 540], [800, 600], [300, 650]].entries()) {
        const list = await page.evaluate(async ([name, k, w, h]) => {
          const { load } = await import(`/${name}/figure.js`);
          document.body.innerHTML = `<div id=a style="width:${w}px;height:${h}px"></div>`;
          const s = await load(`/${name}/`, document.querySelector("#a"), { manual: true, quality: "large", follow: false });
          const c = s.canvas, out = [];
          for (const [i, n] of s.shots.entries()) {
            s.shot(n);
            if (i === 1) s.talk(0.8);
            if (i === 2) s.effect(s.effects[0], false);
            const r = c.getBoundingClientRect();
            if (i === 3) s.look(r.left + r.width * 0.9, r.top + r.height * 0.25);
            for (let t = 0; t < 40; t++) s.tick(1 / 20);
            const mine = document.createElement("canvas");
            (mine.width = c.width), (mine.height = c.height);
            const x = mine.getContext("2d", { willReadFrequently: true });
            const on = (im) => (x.clearRect(0, 0, w, h), x.drawImage(im, 0, 0), x.getImageData(0, 0, c.width, c.height).data);
            const a = on(c), web = mine.toDataURL();
            const im = new Image();
            im.src = `/soft/${name}-${k}-${i}.png`;
            await im.decode();
            const b = on(im);
            let sum = 0, many = 0, hole = 0;
            for (let p = 0; p < a.length; p += 4) {
              const d = Math.max(Math.abs(a[p] - b[p]), Math.abs(a[p + 1] - b[p + 1]), Math.abs(a[p + 2] - b[p + 2]));
              (sum += d), (many += d > 24), (hole += a[p + 3] < 250);
            }
            const all = a.length / 4;
            out.push({ n, same: im.width === c.width && im.height === c.height, mean: sum / all, far: (many / all) * 100, hole, web });
          }
          s.stop();
          return out;
        }, [name, k, w, h]);
        list.forEach((r, i) => {
          fs.writeFileSync(path.join(root, "soft", `${name}-${k}-${i}-web.png`), Buffer.from(r.web.split(",")[1], "base64"));
          // JPEGにした物は、ざらつきが少しだけ変わる
          say(r.same && r.mean < (name === "hard" ? 1.6 : 0.5) && r.far < 0.5 && !r.hole, `${name} ${w}×${h}「${r.n}」：差の平均 ${r.mean.toFixed(3)}、大きく違う画素 ${r.far.toFixed(3)}%、透けた所 ${r.hole}`);
        });
      }
    }
    // 2. ふつうに動かす。Workerと画面の側、合図、動きを減らす設定
    const live = await page.evaluate(async () => {
      const wait = (ms) => new Promise((d) => setTimeout(d, ms));
      const out = {};
      for (const worker of [true, false]) {
        document.body.innerHTML = "<div id=a style='width:640px;height:360px'></div>";
        const { load } = await import("/hard/figure.js");
        const s = await load("/hard/", document.querySelector("#a"), { worker, effects: { 雪: false } });
        const seen = [];
        s.on("shot", (n) => seen.push("始" + n)), s.on("end", (n) => seen.push("終" + n));
        await wait(400);
        s.shot("一気に迫る"), s.talk("こんにちは", 1);
        await wait(3400);
        out[worker ? "worker" : "page"] = { ...s.stats, now: s.now, seen, wrong: [s.shot("ない"), s.effect("ない")] };
        document.querySelector("#a").style.cssText = "width:240px;height:520px";
        await wait(400);
        Object.assign(out[worker ? "worker" : "page"], { tall: [s.stats.width, s.stats.height] });
        s.stop();
        out.left = document.querySelectorAll("canvas").length;
      }
      return out;
    });
    console.log(JSON.stringify(live));
    for (const k of ["worker", "page"]) {
      const r = live[k];
      say(r.worker === (k === "worker") && r.fps >= 20 && r.now === "一気に迫る" && r.seen.includes("始一気に迫る") && r.seen.at(-1) === "終一気に迫る" && !r.wrong[0] && !r.wrong[1] && r.tall[1] > r.tall[0], `${k}：動き、終わりを知らせ、画面の形に合わせる`);
    }
    say(live.left === 0, "片付けると残らない");
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.evaluate(async () => {
      document.body.innerHTML = "<div id=a style='width:640px;height:360px'></div>";
      const { load } = await import("/vista/figure.js");
      globalThis.s = await load("/vista/", document.querySelector("#a"));
    });
    const shot = async () => (await page.waitForTimeout(900), (await page.screenshot()).toString("base64"));
    say((await shot()) === (await shot()), "動きを減らす設定では、止まった絵になる");
    await page.evaluate(() => s.stop());
    await page.emulateMedia({ reducedMotion: "no-preference" });
    // 3. 試し見のページ
    for (const [w, h, n] of [[1100, 900, "pc"], [390, 844, "phone"]]) {
      await page.setViewportSize({ width: w, height: h });
      await page.goto(home + "hard/index.html");
      await page.waitForFunction(() => globalThis.scene);
      if (n === "phone") await page.getByRole("button", { name: "縦（スマホ）" }).click();
      await page.getByRole("button", { name: "せりふを話す" }).click();
      await page.waitForTimeout(900);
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
