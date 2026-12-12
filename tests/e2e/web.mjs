// Uji E2E web Nusa di Chromium.
//
// Prasyarat: `transcendence build web` sudah dijalankan di examples/showcase dan
// tests/e2e/lifecycle; untuk uji template, NUSA_TEMPLATE_DIR menunjuk proyek
// hasil `transcendence new` yang sudah dibuild web (lihat ci.yml).
// Jalankan: node tests/e2e/web.mjs
import { createServer } from "node:http";
import { readFile, writeFile } from "node:fs/promises";
import { spawn } from "node:child_process";
import { createRequire } from "node:module";
import { extname, join, normalize, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

const require = createRequire(import.meta.url);
const { chromium } = require("playwright");
const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm", ".json": "application/json" };

// Statistik request /hang: berapa yang dimulai dan berapa yang ditutup klien
// sebelum dijawab (AbortController).
const hang = { started: 0, aborted: 0 };
// Statistik /big-chunked (KB-09): body tanpa content-length yang dikirim
// bertahap. `aborted` > 0 berarti klien berhenti membaca DI TENGAH body —
// bukti batas response ditagih sebelum membaca penuh.
const drip = { started: 0, finished: 0, aborted: 0 };

function serve(dir) {
  const srv = createServer(async (req, res) => {
    let path = decodeURIComponent(new URL(req.url, "http://x").pathname);
    if (path.endsWith("/")) path += "index.html";
    if (path === "/data.json") {
      res.writeHead(200, { "content-type": "application/json" });
      return res.end('{"halo":"nusa"}');
    }
    if (path === "/slow") {
      const t = setTimeout(() => res.end("terlambat"), 3000);
      req.on("close", () => clearTimeout(t));
      return;
    }
    if (path === "/big") {
      res.writeHead(200, { "content-length": "2048" });
      return res.end("x".repeat(2048));
    }
    if (path === "/big-chunked") {
      // Tanpa content-length; body 16 KiB dikirim bertahap (32 × 512 B, 30 ms
      // per potongan ≈ 1 dtk penuh). Klien yang menagih batas di tengah baca
      // membatalkan setelah ~1 KiB → koneksi ditutup sebelum body selesai.
      res.writeHead(200);
      drip.started++;
      let i = 0;
      const t = setInterval(() => {
        res.write("x".repeat(512));
        if (++i >= 32) {
          drip.finished++;
          clearInterval(t);
          res.end();
        }
      }, 30);
      req.on("close", () => { clearInterval(t); if (!drip.finished) drip.aborted++; });
      return;
    }
    if (path === "/hang") {
      hang.started++;
      res.on("close", () => { if (!res.writableEnded) hang.aborted++; });
      return; // tidak pernah dijawab
    }
    if (path === "/stats") {
      res.writeHead(200, { "content-type": "application/json" });
      return res.end(JSON.stringify({ ...hang, drip }));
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

async function waitFor(cond, what, ms = 5000) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (await cond()) return;
    await new Promise((r) => setTimeout(r, 50));
  }
  throw new Error("tidak tercapai: " + what);
}

const tests = [];
const test = (name, fn) => tests.push({ name, fn });

// W4 (5C, D4/ADR-004): panic di handler → fail-fast, bukan zombie: pesan
// PANIC terstruktur di console, lalu event berikutnya ditolak dengan pesan
// ("runtime gagal (panic sebelumnya)") dan tidak diproses.
test("panic: runtime gagal fail-fast, bukan zombie", async (b) => {
  const { pg, base, errors, close } = await page(b, "tests/e2e/lifecycle/dist");
  await pg.goto(base);
  await pg.waitForSelector("#d-panic");
  await pg.click("#d-panic");
  await waitFor(() => errors.some((e) => e.includes("[nusa] error: PANIC")),
    "pesan PANIC terstruktur di console");
  assert.ok(errors.some((e) => e.includes("panic-deliberate-probe")),
    "payload panic harus berjejak: " + errors.join(" | "));
  // Event berikutnya: ditolak dengan pesan, tidak diproses diam-diam.
  await pg.click("#d-run");
  await waitFor(() => errors.some((e) => e.includes("runtime gagal (panic sebelumnya)")),
    "event setelah panic ditolak dengan pesan fail-fast");
  const out = await pg.textContent("#d-out");
  assert.ok(!out.includes("ClipboardWrite"),
    "task device tidak boleh dijalankan setelah runtime gagal: " + out);
  close();
});

// Review pra-Fase 4: jam diagnostik harus performance.now(), bukan Date.now().
// Date.now dibuat melompat 1 menit tiap dipanggil (meniru jam sistem diubah);
// dengan jam dinding, setiap poll task terlihat "memblokir" ±60.000 ms.
test("clock: jam dinding yang melompat tidak memengaruhi diagnostik task", async (b) => {
  const srv = await serve(join(ROOT, "tests/e2e/lifecycle/dist"));
  const base = `http://127.0.0.1:${srv.address().port}/`;
  const ctx = await b.newContext({ permissions: ["geolocation"], geolocation: { latitude: 1, longitude: 2 } });
  await ctx.addInitScript(() => {
    const real = Date.now.bind(Date);
    let skew = 0;
    Date.now = () => real() + (skew += 60000);
  });
  const pg = await ctx.newPage();
  const warnings = [];
  pg.on("console", (m) => warnings.push(m.text()));
  await pg.goto(base);
  await pg.waitForSelector("#d-run");
  assert.ok(await pg.evaluate(() => Date.now() - Date.now() < 0), "Date.now memang melompat");
  await pg.click("#d-run"); // task dengan beberapa poll (eval berantai)
  await pg.waitForFunction(() => /\|/.test(document.querySelector("#d-out").textContent));
  await pg.click("#h-ok");
  await pg.waitForFunction(() => document.querySelector("#h-result").textContent === "ok:200");
  const slow = warnings.filter((w) => w.includes("memblokir thread UI"));
  assert.deepEqual(slow, [], "tidak ada peringatan poll lambat palsu");
  await ctx.close();
  srv.close();
});

// Fase 3 (ADR-008): capability dan izin dengan Web API sungguhan.
test("capability: izin diberi, tidak diberi, dan API tidak tersedia", async (b) => {
  const srv = await serve(join(ROOT, "tests/e2e/lifecycle/dist"));
  const base = `http://127.0.0.1:${srv.address().port}/`;
  const run = async (opts, init) => {
    const ctx = await b.newContext(opts);
    if (init) await ctx.addInitScript(init);
    const pg = await ctx.newPage();
    await pg.goto(base);
    await pg.waitForSelector("#d-run");
    await pg.click("#d-run");
    await pg.waitForFunction(() => {
      const t = document.querySelector("#d-out").textContent;
      return t && t !== "…";
    }, null, { timeout: 15000 });
    const r = (await pg.textContent("#d-out")).split("|");
    await ctx.close();
    return r;
  };
  // Diberi: lokasi dari emulasi Playwright.
  const [caps, perm, geo, vib] = await run({
    permissions: ["geolocation"],
    geolocation: { latitude: -6.2, longitude: 106.8 },
  });
  assert.match(caps, /ClipboardWrite/);
  assert.match(caps, /Geolocation/);
  assert.equal(perm, "Ok(Granted)");
  assert.equal(geo, "-6.2,106.8");
  // vibrate tanpa aktivasi pengguna ditolak Chromium → PermissionDenied, bukan
  // diam-diam "ok". Dengan klik (aktivasi) bisa "ok".
  assert.ok(["ok", "PermissionDenied"].includes(vib), vib);

  // Tidak diberi: status "prompt", permintaan ditolak headless → PermissionDenied.
  const [, perm2, geo2] = await run({});
  assert.equal(perm2, "Ok(Prompt)");
  assert.equal(geo2, "PermissionDenied");

  // API dihapus (meniru webview tanpa geolokasi/getar) → Unsupported.
  const [caps3, perm3, geo3, vib3] = await run({}, () => {
    Object.defineProperty(Navigator.prototype, "geolocation", { get: () => undefined });
    Object.defineProperty(Navigator.prototype, "vibrate", { value: undefined });
  });
  assert.doesNotMatch(caps3, /Geolocation|Vibrate/);
  assert.equal(perm3, "Ok(Unsupported)");
  assert.equal(geo3, "Unsupported");
  assert.equal(vib3, "Unsupported");
  srv.close();
});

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

  // Fase 2: keandalan HTTP di browser.
  const http = async (id) => {
    // Kosongkan lewat sinyal (tombol reset), bukan lewat DOM: node teks
    // dikelola Nusa.
    await pg.click("#h-reset");
    await pg.waitForFunction(() => document.querySelector("#h-result").textContent === "");
    await pg.click("#" + id);
    await pg.waitForFunction(() => {
      const t = document.querySelector("#h-result").textContent;
      return t && t !== "…";
    });
    const r = await pg.textContent("#h-result");
    return r;
  };
  assert.equal(await http("s-quota"), "Quota|false|true", "kuota localStorage → Quota, tulis kecil tetap bisa");
  assert.equal(await http("h-ok"), "ok:200", "URL relatif berfungsi");
  const t0 = Date.now();
  assert.equal(await http("h-timeout"), "Timeout");
  assert.ok(Date.now() - t0 < 2000, "timeout 150 ms, bukan 3 dtk server");
  assert.equal(await http("h-big"), "TooLarge", "content-length melebihi batas");
  assert.equal(await http("h-chunk"), "TooLarge", "body tanpa content-length");
  assert.equal(await http("h-bad"), "InvalidRequest");
  const stats = async () => JSON.parse(await (await fetch(base + "stats")).text());
  await pg.click("#h-hang-show");
  await pg.waitForSelector("#h-hanging");
  await waitFor(async () => (await stats()).started === 1, "request /hang dimulai");
  await pg.click("#h-hang-hide"); // unmount → task batal → AbortController
  await waitFor(async () => (await stats()).aborted === 1, "browser membatalkan request");
  // KB-09: batas body tanpa content-length ditagih DI TENGAH baca — klien
  // membatalkan /big-chunked (16 KiB) setelah ~1 KiB, sebelum body selesai.
  await waitFor(async () => (await stats()).drip.aborted === 1, "klien berhenti membaca body drip (KB-09)");
  assert.equal((await stats()).drip.finished, 0, "body 16 KiB tidak dihabiskan — dibatalkan di ~1 KiB");

  // Fase 3: router — query + encoding, redirect (replace), back/forward.
  const view = () => pg.textContent("#r-view");
  const hash = () => pg.evaluate(() => location.hash);
  const until = (want) => pg.waitForFunction((w) => document.querySelector("#r-view").textContent === w, want);
  assert.equal(await view(), "root");
  await pg.click("#r-a");
  await until("r:satu dua:a b");
  assert.equal(await hash(), "#/r/satu%20dua?q=a%20b");
  await pg.click("#r-b"); // /lama → redirect /r/baru (replace)
  await until("r:baru:-");
  assert.equal(await hash(), "#/r/baru");
  await pg.click("#r-back");
  await until("r:satu dua:a b"); // /lama tidak ada di riwayat
  await pg.click("#r-fwd");
  await until("r:baru:-");
  await pg.goBack(); // tombol back browser
  await until("r:satu dua:a b");
  await pg.goBack();
  await until("root");
  await pg.evaluate(() => { location.hash = "#/r/x%2Fy/?q=1+2"; }); // URL diketik langsung
  await until("r:x/y:1 2");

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

// Fase 4: proyek hasil `transcendence new` disajikan oleh `transcendence serve` dan
// `transcendence dev web` sungguhan (bukan server Node di atas).
const CLI = join(ROOT, "target/debug/transcendence");
const TEMPLATE = process.env.NUSA_TEMPLATE_DIR;

function cli(args, cwd) {
  const p = spawn(CLI, args, { cwd, stdio: ["ignore", "pipe", "pipe"] });
  let log = "";
  p.stdout.on("data", (d) => (log += d));
  p.stderr.on("data", (d) => (log += d));
  return { p, log: () => log, stop: () => new Promise((ok) => { p.once("exit", ok); p.kill("SIGINT"); }) };
}

async function waitHttp(url, ms) {
  await waitFor(async () => { try { return (await fetch(url)).ok; } catch { return false; } }, url, ms);
}

if (TEMPLATE) {
  test("template: transcendence serve menyajikan hasil transcendence new dengan MIME benar", async (b) => {
    const port = 18431;
    const srv = cli(["serve", "--port", String(port)], TEMPLATE);
    try {
      const base = `http://127.0.0.1:${port}/`;
      await waitHttp(base, 10000);
      const wasm = await fetch(base + "app_bg.wasm");
      assert.equal(wasm.headers.get("content-type"), "application/wasm");
      assert.equal(wasm.headers.get("x-content-type-options"), "nosniff");
      assert.equal((await fetch(base + "../Cargo.toml")).status, 404, "file di luar dist/ tidak disajikan");
      const pg = await b.newPage();
      const errors = [];
      pg.on("pageerror", (e) => errors.push(e.message));
      await pg.goto(base);
      await pg.waitForSelector("#hitungan");
      assert.equal(await pg.textContent("#hitungan"), "Diklik 0 kali");
      await pg.click("#tambah");
      assert.equal(await pg.textContent("#hitungan"), "Diklik 1 kali");
      assert.deepEqual(errors, []);
      await pg.close();
    } finally { await srv.stop(); }
  });

  test("template: transcendence dev web build ulang dan memuat ulang saat kode berubah", async (b) => {
    const port = 18432;
    const file = join(TEMPLATE, "src/main.rs");
    const orig = await readFile(file, "utf8");
    const dev = cli(["dev", "web", "--port", String(port)], TEMPLATE);
    try {
      const base = `http://127.0.0.1:${port}/`;
      await waitHttp(base, 180000);
      await waitFor(async () => dev.log().includes("mengawasi perubahan"), "watcher siap", 10000);
      const pg = await b.newPage();
      await pg.goto(base);
      await pg.waitForSelector("h1");
      assert.match(await pg.textContent("h1"), /^Halo dari /);
      await writeFile(file, orig.replace('"Halo dari ', '"Diubah dari '));
      await waitFor(async () => {
        try { return /^Diubah dari /.test(await pg.textContent("h1", { timeout: 500 })); } catch { return false; }
      }, "halaman dimuat ulang dengan teks baru\n" + dev.log(), 180000);
      await pg.close();
    } finally {
      await writeFile(file, orig);
      await dev.stop();
    }
  });
} else {
  console.log("lewati uji template: NUSA_TEMPLATE_DIR tidak diatur");
}

const browser = await chromium.launch();
let failed = 0;
for (const t of tests) {
  try { await t.fn(browser); console.log("ok   ", t.name); }
  catch (e) { failed++; console.log("GAGAL", t.name, "\n", e); }
}
await browser.close();
console.log(`${tests.length - failed}/${tests.length} lulus`);
process.exit(failed ? 1 : 0);
