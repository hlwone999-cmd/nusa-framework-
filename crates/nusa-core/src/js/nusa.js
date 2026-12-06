// Interpreter patch Nusa. Dipakai di browser (WASM), desktop, dan mobile (webview).
// Menerima patch dari Rust dan mengirim event kembali lewat `nusa.send`.
(function () {
  if (window.nusa) return;
  const nodes = new Map();
  const ids = new WeakMap();
  const handlers = new Map(); // id -> { event: fn }
  const SEP = "\x1f";

  // Format pesan: id␟nama␟checked␟key␟value
  function emit(id, name, value, checked, key) {
    nusa.send([id, name, checked ? "1" : "0", key || "", value].join(SEP));
  }

  function forget(node) {
    const walker = document.createTreeWalker(node, NodeFilter.SHOW_ALL);
    let n = node;
    while (n) {
      const id = ids.get(n);
      if (id !== undefined) { nodes.delete(id); handlers.delete(id); }
      n = walker.nextNode();
    }
  }

  // Lapis kedua kebijakan keamanan (lapis utama ada di Rust, policy.rs).
  const URL_ATTRS = /^(href|src|action|formaction|xlink:href|poster|data|background|cite|longdesc|manifest|ping|codebase)$/i;
  function unsafeAttr(name, value) {
    if (/^on/i.test(name) || /^srcdoc$/i.test(name)) return true;
    if (!URL_ATTRS.test(name)) return false;
    const v = String(value).replace(/[\s\x00-\x1f\x7f]/g, "").toLowerCase();
    return /^(javascript:|vbscript:|data:text\/html)/.test(v);
  }

  function setAttr(el, name, value) {
    if (unsafeAttr(name, value)) { console.warn("[nusa] atribut ditolak:", name); return; }
    if (name === "value") { if (el.value !== value) el.value = value; }
    else if (name === "checked") el.checked = true;
    el.setAttribute(name, value);
  }

  function removeAttr(el, name) {
    if (name === "value") el.value = "";
    else if (name === "checked") el.checked = false;
    el.removeAttribute(name);
  }

  // Route aktif disimpan sendiri; URL hanya dicerminkan bila webview mengizinkan
  // (halaman native dimuat dari HTML langsung sehingga hash tidak selalu berfungsi).
  // Sama dengan router::normalize di Rust: "/" di depan, tanpa "/" ganda atau
  // di akhir, query dipertahankan.
  // Karakter yang tidak boleh mentah di URL di-encode %XX (UTF-8), seperti
  // encode_unsafe di Rust; %XX yang sudah ada dibiarkan.
  function enc(c) { try { return encodeURIComponent(c); } catch (e) { return "%EF%BF%BD"; } }
  function canon(s) { return s.replace(/[\ud800-\udbff][\udc00-\udfff]|[\u0000-\u0020"<>\\^`{|}\u007f-\uffff]/g, enc); }
  function normalize(r) {
    const i = r.indexOf("?");
    const path = (i < 0 ? r : r.slice(0, i)).split("/").filter((s) => s).join("/");
    const q = i < 0 ? "" : r.slice(i + 1);
    return canon("/" + path + (q ? "?" + q : ""));
  }
  let current = normalize(location.hash.slice(1));
  // Riwayat sendiri bila URL tidak dicerminkan (webview native).
  const stack = [current];
  let pos = 0;
  function route() { return current; }
  function setUrl(path, replace) {
    if (nusa.urlSync) {
      try {
        if (normalize(location.hash.slice(1)) !== path) history[replace ? "replaceState" : "pushState"](null, "", "#" + path);
      } catch (e) {}
      return;
    }
    if (replace) { stack[pos] = path; return; }
    stack.length = pos + 1;
    stack.push(path);
    pos++;
    if (stack.length > 200) { stack.shift(); pos--; }
  }
  function go(path, fromUrl) {
    path = normalize(path);
    if (path === current) return;
    current = path;
    if (!fromUrl) setUrl(path, false);
    emit(0, "route", path, false, "");
  }
  function travel(delta) {
    if (nusa.urlSync) { history.go(delta); return; }
    const to = pos + delta;
    if (to < 0 || to >= stack.length) return;
    pos = to;
    if (stack[pos] !== current) { current = stack[pos]; emit(0, "route", current, false, ""); }
  }

  function evaluate(id, code) {
    let p;
    try { p = Promise.resolve(new Function("return (async () => {" + code + "\n})()")()); }
    catch (e) { p = Promise.reject(e); }
    p.then(
      (r) => emit(0, "eval", id + "\x1eok\x1e" + (r === undefined || r === null ? "" : typeof r === "string" ? r : JSON.stringify(r)), false, ""),
      (e) => emit(0, "eval", id + "\x1eerr\x1e" + (e && e.message ? e.message : String(e)), false, ""),
    );
  }

  const cleanup = []; // pendengar global yang dilepas oleh dispose()
  function listen(target, type, fn) {
    target.addEventListener(type, fn);
    cleanup.push(() => target.removeEventListener(type, fn));
  }

  const nusa = {
    version: 3, // harus sama dengan wire::PROTOCOL_VERSION
    send: function () {},
    // Cerminkan route ke URL/riwayat browser. Dimatikan di webview native:
    // halaman dimuat dari HTML langsung dan WebKitGTK bisa macet pada pushState.
    urlSync: true,
    // Webview native: cegat klik tautan eksternal dan kirim event "open".
    externalLinks: false,
    mount(root) { nodes.set(0, root); ids.set(root, 0); },
    // Dipanggil setelah `send` terpasang.
    start() {
      const fromUrl = () => go(location.hash.slice(1) || "/", true);
      listen(window, "hashchange", fromUrl);
      listen(window, "popstate", fromUrl);
      // Tangani klik tautan internal sendiri agar bekerja sama di semua webview.
      listen(document, "click", (e) => {
        const a = e.target.closest && e.target.closest('a[href^="#/"]');
        if (a && !e.defaultPrevented && e.button === 0 && !e.metaKey && !e.ctrlKey && !e.shiftKey) {
          e.preventDefault();
          go(a.getAttribute("href").slice(1), false);
          return;
        }
        // Webview native: tautan eksternal dibuka di aplikasi sistem lewat
        // event "open" (webview sendiri tidak boleh berpindah halaman).
        if (!nusa.externalLinks || e.defaultPrevented) return;
        const x = e.target.closest && e.target.closest("a[href]");
        if (!x || /^#/.test(x.getAttribute("href"))) return;
        e.preventDefault();
        if (/^(https?:|mailto:)/i.test(x.href)) emit(0, "open", x.href, false, "");
      });
      if (current !== "/") emit(0, "route", current, false, "");
    },
    // Lepas semua pendengar dan node, lalu hapus `window.nusa` agar aplikasi
    // bisa dipasang ulang.
    dispose() {
      while (cleanup.length) cleanup.pop()();
      for (const [id, h] of handlers) {
        const el = nodes.get(id);
        if (el) for (const k in h) el.removeEventListener(k, h[k]);
      }
      const root = nodes.get(0);
      if (root) for (const c of Array.from(root.childNodes)) if (ids.has(c)) c.remove();
      handlers.clear();
      nodes.clear();
      nusa.send = function () {};
      if (window.nusa === nusa) delete window.nusa;
    },
    // Mengembalikan jumlah patch yang gagal (0 = sukses). Patch yang gagal
    // dilewati agar satu kesalahan tidak menghentikan seluruh batch.
    apply(patches) {
      let failed = 0;
      for (const p of patches) {
        try { op1(p); } catch (e) {
          failed++;
          console.error("[nusa] patch gagal:", JSON.stringify(p), e);
        }
      }
      return failed;
    },
  };
  function op1(p) {
    const [op, id, a, b] = p;
    switch (op) {
      case "el": { const e = document.createElement(/^script$/i.test(a) ? "nusa-blocked" : a); nodes.set(id, e); ids.set(e, id); break; }
      case "tx": { const t = document.createTextNode(a); nodes.set(id, t); ids.set(t, id); break; }
      case "at": setAttr(nodes.get(id), a, b); break;
      case "ra": removeAttr(nodes.get(id), a); break;
      case "st": nodes.get(id).nodeValue = a; break;
      case "ap": nodes.get(id).appendChild(nodes.get(a)); break;
      case "ib": nodes.get(id).insertBefore(nodes.get(a), nodes.get(b)); break;
      case "rp": { const old = nodes.get(id); old.replaceWith(nodes.get(a)); forget(old); break; }
      case "rm": { const n = nodes.get(id); n.remove(); forget(n); break; }
      case "nav": if (current !== a) { current = a; setUrl(a, id === 1); } break;
      case "go": travel(Number(a)); break;
      case "ev": evaluate(id, a); break;
      case "on": {
        const el = nodes.get(id);
        const fn = (ev) => {
          if (a === "submit") ev.preventDefault();
          const t = ev.currentTarget;
          const value = t.value !== undefined && t.value !== null ? String(t.value) : "";
          emit(id, a, value, t.checked, ev.key);
        };
        let h = handlers.get(id);
        if (!h) { h = {}; handlers.set(id, h); }
        if (h[a]) el.removeEventListener(a, h[a]);
        h[a] = fn;
        el.addEventListener(a, fn);
        break;
      }
      case "off": {
        const h = handlers.get(id);
        if (h && h[a]) { nodes.get(id).removeEventListener(a, h[a]); delete h[a]; }
        break;
      }
      default: throw new Error("op tidak dikenal: " + op);
    }
  }
  window.nusa = nusa;
})();
