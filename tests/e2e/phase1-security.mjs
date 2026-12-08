// Uji E2E Phase 1 (P0 security) di Chromium sungguhan.
//
// Memuat interpreter `nusa.js` hasil build langsung ke halaman, lalu mengirim
// patch nyata (protokol v2) yang sama dengan yang dihasilkan `Runtime`. Ini
// menguji jalur DOM/browser sebenarnya tanpa perlu build wasm, sehingga dapat
// dijalankan lokal dan di CI.
//
// Vektor: SF-01, SF-02, SF-03, SF-04, SF-05, SF-12 + paritas/regresi.
// Jalankan: node tests/e2e/phase1-security.mjs [path/ke/nusa.js]
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

const require = createRequire(import.meta.url);
const { chromium } = require("playwright");
const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const NUSA_JS = process.argv[2] || join(ROOT, "crates/transcendence-core/src/js/nusa.js");

const HTML = `<!DOCTYPE html><html><head><meta charset="utf-8"><title>phase1</title></head>
<body><div id="root"></div></body></html>`;

// Server kecil: menyajikan halaman + nusa.js, dan mencatat permintaan + postMessage.
const requests = [];
const messages = [];
function serve() {
  const srv = createServer(async (req, res) => {
    if (req.url === "/") {
      res.writeHead(200, { "content-type": "text/html" });
      return res.end(HTML);
    }
    if (req.url === "/nusa.js") {
      const body = await readFile(NUSA_JS);
      res.writeHead(200, { "content-type": "text/javascript" });
      return res.end(body);
    }
    requests.push(req.url);
    res.writeHead(200, { "content-type": "text/plain" });
    res.end("ok");
  });
  return new Promise((ok) => srv.listen(0, "127.0.0.1", () => ok(srv)));
}

async function freshPage(browser) {
  const srv = await serve();
  const base = `http://127.0.0.1:${srv.address().port}/`;
  const pg = await browser.newPage();
  pg.on("console", () => {});
  await pg.goto(base);
  await pg.addScriptTag({ url: base + "nusa.js" });
  // Stub send agar `nusa.js` tidak error saat emit.
  await pg.evaluate(() => { window.nusa.send = () => {}; });
  // Siarkan postMessage ke window untuk deteksi SF-02.
  await pg.addInitScript(() => {
    window.__msgs = [];
    window.addEventListener("message", (e) => window.__msgs.push(e.data));
  });
  await pg.evaluate(() => {
    window.__msgs = [];
    window.addEventListener("message", (e) => window.__msgs.push(e.data));
  });
  return { pg, base, srv, close: () => srv.close() };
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

// SF-01: tag animasi SVG yang mengubah href → javascript: harus ditolak
// (tidak sampai ke DOM), sehingga tidak ada eksekusi saat diklik.
test("SF-01: <animate> javascript: tidak dibuat; klik tidak mengeksekusi", async (b) => {
  const { pg, close } = await freshPage(b);
  const failed = await apply(pg, [
    ["el", 1, "svg"],
    ["ap", 0, 1],
    ["el", 2, "a"],
    ["at", 2, "href", "#"],
    ["ap", 1, 2],
    ["el", 3, "animate"],
    ["at", 3, "attributeName", "href"],
    ["at", 3, "to", "javascript:window.__sf01=1"],
    ["ap", 2, 3],
    ["el", 4, "text"],
    ["tx", 5, "klik"],
    ["ap", 4, 5],
    ["ap", 2, 4],
  ]);
  const info = await pg.evaluate(() => {
    const anim = document.querySelector("animate");
    const blocked = !!document.querySelector("nusa-blocked");
    return { anim: !!anim, blocked, sf01: !!window.__sf01 };
  });
  assert.equal(info.anim, false, "elemen <animate> tidak boleh ada di DOM");
  assert.equal(info.blocked, true, "tag diganti nusa-blocked");
  // Dispatch klik pada teks tidak boleh menjalankan skrip.
  await pg.evaluate(() => {
    const t = document.querySelector("text");
    if (t) t.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  });
  assert.equal(await pg.evaluate(() => !!window.__sf01), false, "tidak ada eksekusi");
  assert.equal(failed, 0);
  close();
});

// SF-12: elemen di dalam <svg> harus berada di namespace SVG (SVG nyata).
test("SF-12: anak <svg> dibuat di namespace SVG; <foreignObject> HTML", async (b) => {
  const { pg, close } = await freshPage(b);
  await apply(pg, [
    ["el", 1, "svg"],
    ["ap", 0, 1],
    ["el", 2, "circle"],
    ["at", 2, "r", "5"],
    ["ap", 1, 2],
    ["el", 3, "foreignObject"],
    ["ap", 1, 3],
    ["el", 4, "div"],
    ["ap", 3, 4],
  ]);
  const ns = await pg.evaluate(() => {
    const svg = document.querySelector("svg");
    const circle = svg && svg.querySelector("circle");
    const fo = svg && svg.querySelector("foreignObject");
    const div = fo && fo.querySelector("div");
    return {
      svg: svg ? svg.namespaceURI : null,
      circle: circle ? circle.namespaceURI : null,
      div: div ? div.namespaceURI : null,
      circleTag: circle ? circle.localName : null,
    };
  });
  assert.equal(ns.svg, "http://www.w3.org/2000/svg", "svg di NS SVG");
  assert.equal(ns.circle, "http://www.w3.org/2000/svg", "circle di NS SVG (bukan XHTML)");
  assert.equal(ns.circleTag, "circle");
  assert.equal(ns.div, "http://www.w3.org/1999/xhtml", "isi foreignObject tetap HTML");
  close();
});

// SF-02: iframe/object/embed data:image/svg+xml & data:application/xhtml+xml
// harus tidak dibuat (tidak ada eksekusi skrip di origin opaque).
test("SF-02: iframe/object/embed data: svg/xhtml tidak dibuat", async (b) => {
  const { pg, close } = await freshPage(b);
  await apply(pg, [
    ["el", 1, "iframe"],
    ["at", 1, "src", "data:image/svg+xml,<svg onload=\"parent.postMessage('sf02','*')\"/>"],
    ["ap", 0, 1],
    ["el", 2, "object"],
    ["at", 2, "data", "data:image/svg+xml,<svg/>"],
    ["ap", 0, 2],
    ["el", 3, "embed"],
    ["at", 3, "src", "data:application/xhtml+xml,<script>parent.postMessage('x','*')</script>"],
    ["ap", 0, 3],
  ]);
  await pg.waitForTimeout(300);
  const info = await pg.evaluate(() => ({
    ifrSrc: document.querySelector("iframe") ? document.querySelector("iframe").getAttribute("src") : null,
    objData: document.querySelector("object") ? document.querySelector("object").getAttribute("data") : null,
    embSrc: document.querySelector("embed") ? document.querySelector("embed").getAttribute("src") : null,
    msgs: window.__msgs.length,
  }));
  // Atribut URL berbahaya dibuang; elemen tanpa src tidak memuat apa pun.
  assert.equal(info.ifrSrc, null, "src data: svg dibuang dari iframe");
  assert.equal(info.objData, null, "data data: svg dibuang dari object");
  assert.equal(info.embSrc, null, "src data: xhtml dibuang dari embed");
  assert.equal(info.msgs, 0, "tidak ada postMessage dari origin opaque");
  // Regresi: data:image/png pada img tetap didukung.
  await apply(pg, [
    ["el", 10, "img"],
    ["at", 10, "src", "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="],
    ["ap", 0, 10],
  ]);
  assert.equal(await pg.evaluate(() => !!document.querySelector("img")), true, "img data:png tetap ada");
  close();
});

// SF-03: <base href> asing tidak dibuat → baseURI tetap origin aplikasi.
test("SF-03: <base href> asing ditolak; baseURI tetap origin", async (b) => {
  const { pg, close } = await freshPage(b);
  await apply(pg, [
    ["el", 1, "base"],
    ["at", 1, "href", "http://attacker.invalid/"],
    ["ap", 0, 1],
  ]);
  const info = await pg.evaluate(() => ({
    base: !!document.querySelector("base"),
    baseURI: document.baseURI,
  }));
  assert.equal(info.base, false, "<base> asing tidak dibuat");
  assert.ok(!info.baseURI.includes("attacker.invalid"), "baseURI bukan host penyerang: " + info.baseURI);
  close();
});

// SF-04: <meta http-equiv=refresh> tidak dibuat → tidak ada navigasi.
test("SF-04: <meta http-equiv=refresh> ditolak", async (b) => {
  const { pg, close } = await freshPage(b);
  await apply(pg, [
    ["el", 1, "meta"],
    ["at", 1, "http-equiv", "refresh"],
    ["at", 1, "content", "0;url=http://attacker.invalid/"],
    ["ap", 0, 1],
  ]);
  const info = await pg.evaluate(() => {
    const m = document.querySelector('meta[http-equiv="refresh"]');
    return { meta: !!m, href: location.href };
  });
  assert.equal(info.meta, false, "meta refresh tidak dibuat");
  assert.ok(!info.href.includes("attacker.invalid"), "tidak ada navigasi: " + info.href);
  close();
});

// SF-05: form action/fomaction absolut/protocol-relative ditolak; relatif tetap.
test("SF-05: form action absolut ditolak; relatif diizinkan", async (b) => {
  const { pg, close } = await freshPage(b);
  const before = requests.length;
  await apply(pg, [
    ["el", 1, "form"],
    ["at", 1, "action", "http://attacker.invalid/collect"],
    ["ap", 0, 1],
    ["el", 2, "button"],
    ["at", 2, "formaction", "//attacker.invalid/collect"],
    ["ap", 1, 2],
  ]);
  const info = await pg.evaluate(() => ({
    action: document.querySelector("form") ? document.querySelector("form").getAttribute("action") : null,
    formaction: document.querySelector("button") ? document.querySelector("button").getAttribute("formaction") : null,
  }));
  assert.equal(info.action, null, "action absolut tidak diset");
  assert.equal(info.formaction, null, "formaction protocol-relative tidak diset");
  // Relatif tetap boleh.
  await apply(pg, [["at", 1, "action", "/kirim"]]);
  assert.equal(await pg.evaluate(() => document.querySelector("form").getAttribute("action")), "/kirim");
  assert.equal(requests.length, before, "tidak ada request ke host asing");
  close();
});

const browser = await chromium.launch();
let failed = 0;
for (const t of tests) {
  try { await t.fn(browser); console.log("ok   ", t.name); }
  catch (e) { failed++; console.log("GAGAL", t.name, "\n", e); }
}
await browser.close();
console.log(`${tests.length - failed}/${tests.length} lulus`);
process.exit(failed ? 1 : 0);
