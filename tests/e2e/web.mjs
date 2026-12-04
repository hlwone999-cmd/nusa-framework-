// Uji E2E web Nusa di Chromium.
//
// Prasyarat: `nusa build web` sudah dijalankan di examples/showcase dan
// tests/e2e/lifecycle. Jalankan: node tests/e2e/web.mjs
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { extname, join, normalize, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

const require = createRequire(import.meta.url);
const { chromium } = require("playwright");
const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm", ".json": "application/json" };

function serve(dir) {
  const srv = createServer(async (req, res) => {
    let path = decodeURIComponent(new URL(req.url, "http://x").pathname);
    if (path.endsWith("/")) path += "index.html";
    if (path === "/data.json") {
      res.writeHead(200, { "content-type": "application/json" });
      return res.end('{"halo":"nusa"}');
    }
    const file = normalize(join(dir, path));
    if (!file.startsWith(dir)) { res.writeHead(403); return res.end(); }
    try {
      const body = await readFile(file);
      res.writeHead(200, { "content-type": TYPES[extname(file)] || "application/octet-stream" });
      res.end(body);
    } catch { res.writeHead(404); res.end(); }
  });
  return new Promise((ok) => srv.listen(0, "127.0.0.1", () => ok(srv)));
}

async function page(browser, dir) {
  const srv = await serve(join(ROOT, dir));
  const base = `http://127.0.0.1:${srv.address().port}/`;
  const pg = await browser.newPage();
  const errors = [];
  pg.on("pageerror", (e) => errors.push(e.message));
  pg.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  return { pg, base, errors, close: () => srv.close() };
}

const tests = [];
const test = (name, fn) => tests.push({ name, fn });

test("showcase: klik, storage, router, http", async (b) => {
  const { pg, base, errors, close } = await page(b, "examples/showcase/dist");
  await pg.goto(base);
  await pg.waitForSelector("#klik");
  const before = Number(await pg.textContent("#klik"));
  await pg.click("#tambah");
  await pg.click("#tambah");
  assert.equal(Number(await pg.textContent("#klik")), before + 2);
  await pg.reload();
  await pg.waitForSelector("#klik");
  assert.equal(Number(await pg.textContent("#klik")), before + 2, "storage bertahan setelah reload");
  await pg.click("#ke-profil");
  await pg.waitForSelector("#judul-profil");
  assert.match(await pg.textContent("#judul-profil"), /#7/);
  assert.equal(new URL(pg.url()).hash, "#/user/7");
  await pg.goBack();
  await pg.waitForSelector("#klik");
  await pg.goto(base + "#/user/99");
  await pg.waitForSelector("#judul-profil");
  assert.match(await pg.textContent("#judul-profil"), /#99/);
  await pg.goto(base + "#/tidak-ada");
  await pg.waitForSelector("text=Halaman tidak ditemukan");
  await pg.click("text=Data");
  await pg.waitForSelector("#url");
  await pg.fill("#url", base + "data.json");
  await pg.click("#ambil");
  await pg.waitForSelector("#respons");
  assert.match(await pg.textContent("#respons"), /nusa/);
  assert.deepEqual(errors, []);
  close();
});

test("lifecycle: dispose menghentikan interval, melepas DOM, dan bisa mount ulang", async (b) => {
  const { pg, base, errors, close } = await page(b, "tests/e2e/lifecycle/dist");
  await pg.goto(base);
  await pg.waitForSelector("#ticks");
  await pg.waitForFunction(() => Number(document.querySelector("#ticks").textContent) >= 3);
  // Kebijakan keamanan: href javascript: tidak pernah sampai ke DOM.
  assert.equal(await pg.getAttribute("#bad", "href"), null);
  await pg.click("#btn");
  assert.equal(await pg.textContent("#btn"), "1");

  // Protokol v2: keyed reorder lewat InsertBefore; node DOM dan state
  // komponen tiap baris bertahan, on_mount berjalan sekali per baris baru.
  const rows = () => pg.$$eval("#list li", (ls) => ls.map((l) => l.textContent));
  assert.deepEqual(await rows(), ["1:0", "2:0", "3:0"]);
  assert.equal(await pg.textContent("#mounts"), "3");
  await pg.click("#row2");
  await pg.evaluate(() => { for (const l of document.querySelectorAll("#list li")) l.__tanda = l.id; });
  await pg.click("#rev");
  assert.deepEqual(await rows(), ["3:0", "2:1", "1:0"]);
  await pg.click("#pre");
  assert.deepEqual(await rows(), ["4:0", "3:0", "2:1", "1:0"]);
  await pg.click("#mid");
  assert.deepEqual(await rows(), ["4:0", "3:0", "1:0"]);
  assert.equal(await pg.textContent("#mounts"), "4");
  assert.equal(await pg.evaluate(() => [...document.querySelectorAll("#list li")]
    .filter((l) => l.id !== "row4").every((l) => l.__tanda === l.id)), true, "node DOM dipakai ulang");

  assert.equal(await pg.evaluate(() => window.__nusaMount()), "aplikasi Nusa sudah terpasang");
  assert.equal(await pg.evaluate(() => window.__nusaDispose()), "ok");
  assert.equal(await pg.$("#lc"), null, "DOM aplikasi dihapus");
  assert.equal(await pg.evaluate(() => typeof window.nusa), "undefined");
  assert.equal(await pg.evaluate(() => window.__nusaDispose()), "tidak terpasang");
  await pg.waitForTimeout(150); // interval lama tidak boleh berjalan lagi
  assert.deepEqual(errors, [], "tidak ada error setelah dispose");

  assert.equal(await pg.evaluate(() => window.__nusaMount()), "ok");
  await pg.waitForSelector("#lc");
  assert.equal(await pg.locator("#lc").count(), 1, "tidak ada DOM ganda");
  assert.equal(await pg.textContent("#btn"), "0", "state baru");
  await pg.click("#btn");
  assert.equal(await pg.textContent("#btn"), "1", "event setelah mount ulang");
  assert.equal(await pg.textContent("#mounts"), "3", "state daftar baru");
  await pg.waitForFunction(() => Number(document.querySelector("#ticks").textContent) >= 3);
  assert.deepEqual(errors, []);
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
