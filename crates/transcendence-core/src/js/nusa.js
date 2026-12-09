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
  // Dijaga identik dengan policy.rs agar SSR dan DOM konsisten.
  const URL_ATTRS = /^(href|src|action|formaction|xlink:href|poster|data|background|cite|longdesc|manifest|ping|codebase)$/i;
  const RELATIVE_URL_ATTRS = /^(action|formaction)$/i;
  const FORBIDDEN_TAGS = /^(script|base|animate|set|animatetransform|animatemotion|discard)$/i;
  const SAFE_IMAGE_MIME = /^image\/(png|jpeg|jpg|gif|webp|avif|bmp|x-icon|vnd\.microsoft\.icon|apng)$/;
  function unsafeStyle(value) {
    const v = String(value)
      .replace(/\/\*[\s\S]*?\*\//g, "")
      .replace(/[\s\x00-\x1f\x7f\\]/g, "")
      .toLowerCase();
    return ["expression(", "javascript:", "vbscript:", "-moz-binding", "behavior:", "</", "<!--"]
      .some((k) => v.includes(k));
  }
  function unsafeAttr(name, value) {
    if (/^on/i.test(name) || /^srcdoc$/i.test(name) || /^http-equiv$/i.test(name)) return true;
    if (/^style$/i.test(name) && unsafeStyle(value)) return true;
    const v = String(value).replace(/[\s\x00-\x1f\x7f]/g, "").toLowerCase();
    if (RELATIVE_URL_ATTRS.test(name)) {
      if (v.slice(0, 2) === "//" || /^[a-z][a-z0-9+.\-]*:/.test(v)) return true;
    }
    if (!URL_ATTRS.test(name)) return false;
    if (/^(javascript:|vbscript:)/.test(v)) return true;
    if (v.slice(0, 5) === "data:") {
      const mime = v.slice(5).split(/[,;]/)[0];
      return !SAFE_IMAGE_MIME.test(mime);
    }
    return false;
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

  // Namespace SVG (SF-12): elemen di dalam <svg> harus dibuat dengan
  // createElementNS agar dirender sebagai SVG, bukan XHTML. Anak <foreignObject>
  // tetap HTML. Struktur patch hanya membawa nama tag, jadi namespace anak
  // ditentukan saat di-append berdasarkan induknya; node yang sudah dibuat di
  // namespace keliru dikonversi (rekursif) sebelum dipasang.
  const SVG_NS = "http://www.w3.org/2000/svg";
  const HTML_NS = "http://www.w3.org/1999/xhtml";
  function makeEl(tag, ns) {
    return ns === SVG_NS ? document.createElementNS(SVG_NS, tag) : document.createElement(tag);
  }
  function nsFor(tag, parent) {
    if (parent && parent.namespaceURI === SVG_NS &&
        String(parent.localName).toLowerCase() !== "foreignobject") return SVG_NS;
    if (String(tag).toLowerCase() === "svg") return SVG_NS;
    return HTML_NS;
  }
  // Konversi node elemen (dan turunannya) ke namespace target.
  function adopt(node, ns) {
    if (!node || node.nodeType !== 1) return node;
    let el = node;
    if (node.namespaceURI !== ns) {
      el = makeEl(node.localName, ns);
      for (const a of Array.from(node.attributes)) el.setAttribute(a.name, a.value);
      while (node.firstChild) {
        const c = node.firstChild;
        el.appendChild(c.nodeType === 1 ? adopt(c, nsFor(c.localName, el)) : c);
      }
      const id = ids.get(node);
      if (id !== undefined) {
        nodes.set(id, el);
        ids.set(el, id);
        const h = handlers.get(id);
        if (h) for (const k in h) el.addEventListener(k, h[k]);
      }
      if (node.parentNode) node.parentNode.replaceChild(el, node);
    } else {
      // Node sudah di namespace yang benar; pastikan turunannya juga.
      for (const c of Array.from(el.childNodes)) {
        if (c.nodeType === 1) adopt(c, nsFor(c.localName, el));
      }
    }
    return el;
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
      case "el": { const tag = FORBIDDEN_TAGS.test(a) ? "nusa-blocked" : a; const e = makeEl(tag, nsFor(tag, null)); nodes.set(id, e); ids.set(e, id); break; }
      case "tx": { const t = document.createTextNode(a); nodes.set(id, t); ids.set(t, id); break; }
      case "at": setAttr(nodes.get(id), a, b); break;
      case "ra": removeAttr(nodes.get(id), a); break;
      case "st": nodes.get(id).nodeValue = a; break;
      case "ap": { const parent = nodes.get(id); const child = nodes.get(a); parent.appendChild(adopt(child, nsFor(child.nodeType === 1 ? child.localName : "", parent))); break; }
      case "ib": { const parent = nodes.get(id); const before = nodes.get(b); const child = nodes.get(a); parent.insertBefore(adopt(child, nsFor(child.nodeType === 1 ? child.localName : "", parent)), before); break; }
      case "rp": { const old = nodes.get(id); const upd = nodes.get(a); const parent = old.parentNode; if (parent) { parent.replaceChild(adopt(upd, nsFor(upd.nodeType === 1 ? upd.localName : "", parent)), old); } forget(old); break; }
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
