// Uji E2E Phase 2 (D15-b / SF-06) di Chromium sungguhan.
//
// Halaman memakai CSP yang sama dengan ResourcePolicy::csp_header():
// default-deny eksternal, same-origin + data raster diizinkan, sementara
// inline style/script dan eval masih diizinkan secara eksplisit (SF-07).
// Patch DOM dikirim langsung ke nusa.js untuk menguji lapisan browser/CSP.
//
// Jalankan: node tests/e2e/phase2-resources.mjs
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

const require = createRequire(import.meta.url);
const { chromium } = require("playwright");
const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const NUSA_JS = join(ROOT, "crates/transcendence-core/src/js/nusa.js");

// Harus konsisten dengan ResourcePolicy::csp_header() di resource.rs.
const CSP =
  "default-src 'none'; script-src 'self' 'unsafe-inline' 'unsafe-eval'; " +
  "style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; " +
  "media-src 'self'; frame-src 'self'; connect-src 'self'; object-src 'none'; " +
  "base-uri 'none'; form-action 'self'; manifest-src 'self'; frame-ancestors 'none'";

const PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
  "base64",
);

const HTML = `<!DOCTYPE html><html><head><meta charset="utf-8"><title>phase2</title></head>
<body><div id="root"></div></body></html>`;

function serveApp() {
  const requests = [];
  const srv = createServer(async (req, res) => {
    if (req.url === "/") {
      res.writeHead(200, { "content-type": "text/html", "content-security-policy": CSP });
      return res.end(HTML);
    }
    if (req.url === "/nusa.js") {
      const body = await readFile(NUSA_JS);
      res.writeHead(200, { "content-type": "text/javascript" });
      return res.end(body);
    }
    requests.push(req.url);
    if (req.url === "/same.png" || req.url === "/pixel.png") {
      res.writeHead(200, { "content-type": "image/png" });
      return res.end(PNG);
    }
    if (req.url === "/same.css") {
      res.writeHead(200, { "content-type": "text/css" });
      return res.end("body{color:red}");
    }
    if (req.url === "/same.html") {
      res.writeHead(200, { "content-type": "text/html" });
      return res.end("<!doctype html><title>same</title><p>same</p>");
    }
    res.writeHead(200, { "content-type": "application/json" });
    res.end('{"ok":true}');
  });
  return new Promise((resolve) =>
    srv.listen(0, "127.0.0.1", () => resolve({ srv, requests })),
  );
}

function serveAttacker() {
  const requests = [];
  const srv = createServer((req, res) => {
    requests.push(req.url);
    if (req.url.endsWith(".png") || req.url.endsWith(".woff2")) {
      res.writeHead(200, { "content-type": req.url.endsWith(".woff2") ? "font/woff2" : "image/png" });
      return res.end(req.url.endsWith(".woff2") ? Buffer.from("font") : PNG);
    }
    if (req.url.endsWith(".css")) {
      res.writeHead(200, { "content-type": "text/css" });
      return res.end("body{background:url(/leak.png)}");
    }
    res.writeHead(200, { "content-type": "text/html" });
    res.end("<!doctype html><title>attacker</title><p>attacker</p>");
  });
  return new Promise((resolve) =>
    srv.listen(0, "127.0.0.1", () => resolve({ srv, requests })),
  );
}

async function freshPage(browser) {
  const app = await serveApp();
  const attacker = await serveAttacker();
  const base = `http://127.0.0.1:${app.srv.address().port}/`;
  const attackerBase = `http://127.0.0.1:${attacker.srv.address().port}/`;
  const pg = await browser.newPage();
  pg.on("console", () => {});
  await pg.goto(base);
  await pg.addScriptTag({ url: base + "nusa.js" });
  await pg.evaluate(() => { window.nusa.send = () => {}; });
  return {
    pg,
    base,
    attackerBase,
    appRequests: app.requests,
    attackerRequests: attacker.requests,
    close: () => {
      app.srv.close();
      attacker.srv.close();
    },
  };
}

async function apply(pg, patches) {
  return pg.evaluate((ps) => {
    const root = document.getElementById("root");
    window.nusa.mount(root);
    return window.nusa.apply(ps);
  }, patches);
}

const tests = [];
const test = (name, fn) => tests.push({ name, fn });

test("external CSS/img/font/frame/media requests are blocked by CSP", async (b) => {
  const { pg, attackerBase, attackerRequests, close } = await freshPage(b);
  await apply(pg, [
    ["el", 1, "img"],
    ["at", 1, "src", attackerBase + "img.png"],
    ["ap", 0, 1],
    ["el", 2, "img"],
    ["at", 2, "srcset", attackerBase + "srcset.png 1x"],
    ["ap", 0, 2],
    ["el", 3, "div"],
    ["at", 3, "style", `background:url(${attackerBase}style.png)`],
    ["ap", 0, 3],
    ["el", 4, "div"],
    ["at", 4, "style", `background-image:image-set("${attackerBase}imgset.png" 1x)`],
    ["ap", 0, 4],
    ["el", 5, "style"],
    ["tx", 6, `@import url(${attackerBase}x.css); body{background:url(${attackerBase}css.png)}`],
    ["ap", 5, 6],
    ["ap", 0, 5],
    ["el", 7, "style"],
    ["tx", 8, `@font-face{font-family:x;src:url(${attackerBase}f.woff2)} body{font-family:x}`],
    ["ap", 7, 8],
    ["ap", 0, 7],
    ["el", 9, "link"],
    ["at", 9, "rel", "stylesheet"],
    ["at", 9, "href", attackerBase + "link.css"],
    ["ap", 0, 9],
    ["el", 10, "iframe"],
    ["at", 10, "src", attackerBase + "frame"],
    ["ap", 0, 10],
    ["el", 11, "object"],
    ["at", 11, "data", attackerBase + "object"],
    ["ap", 0, 11],
  ]);
  await pg.evaluate((base) => fetch(base + "fetch").catch(() => {}), attackerBase);
  await pg.waitForTimeout(700);
  assert.equal(
    attackerRequests.length,
    0,
    "tidak boleh ada request eksternal: " + attackerRequests.join(", "),
  );
  close();
});

test("same-origin CSS/img/frame/connect requests are allowed", async (b) => {
  const { pg, base, appRequests, close } = await freshPage(b);
  await apply(pg, [
    ["el", 1, "img"],
    ["at", 1, "src", base + "same.png"],
    ["ap", 0, 1],
    ["el", 2, "div"],
    ["at", 2, "style", `background:url(${base}pixel.png)`],
    ["ap", 0, 2],
    ["el", 3, "link"],
    ["at", 3, "rel", "stylesheet"],
    ["at", 3, "href", base + "same.css"],
    ["ap", 0, 3],
    ["el", 4, "iframe"],
    ["at", 4, "src", base + "same.html"],
    ["ap", 0, 4],
  ]);
  await pg.evaluate(() => fetch("/same.json").then((r) => r.text()));
  await pg.waitForTimeout(700);
  for (const path of ["/same.png", "/pixel.png", "/same.css", "/same.html", "/same.json"]) {
    assert.ok(appRequests.includes(path), `request same-origin ${path} hilang`);
  }
  close();
});

test("raster data URI is allowed; expression() style is rejected by nusa.js", async (b) => {
  const { pg, close } = await freshPage(b);
  await apply(pg, [
    ["el", 1, "img"],
    ["at", 1, "src", "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="],
    ["ap", 0, 1],
    ["el", 2, "div"],
    ["at", 2, "style", "width:expression(alert(1))"],
    ["ap", 0, 2],
  ]);
  const info = await pg.evaluate(() => {
    // `#root` sendiri adalah <div>; pilih div anak yang benar-benar dibuat patch.
    const div = document.querySelector("#root > div");
    return {
      img: !!document.querySelector("img"),
      div: !!div,
      style: div ? div.getAttribute("style") : "TIDAK_ADA",
    };
  });
  assert.equal(info.img, true, "data:image/png tetap didukung");
  assert.equal(info.div, true, "div patch harus ada");
  assert.equal(info.style, null, "style expression() ditolak lapisan nusa.js");
  close();
});

const browser = await chromium.launch();
let failed = 0;
for (const { name, fn } of tests) {
  try {
    await fn(browser);
    console.log(`ok - ${name}`);
  } catch (e) {
    failed++;
    console.error(`not ok - ${name}\n${e.stack || e}`);
  }
}
await browser.close();
if (failed) process.exit(1);
