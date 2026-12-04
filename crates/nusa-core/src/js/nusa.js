// Interpreter patch Nusa. Dipakai di browser (WASM), desktop, dan mobile (webview).
// Menerima patch dari Rust dan mengirim event kembali lewat `nusa.send`.
(function () {
  if (window.nusa) return;
  const nodes = new Map();
  const ids = new WeakMap();
  const handlers = new Map(); // id -> { event: fn }
  const SEP = "\x1f";

  function forget(node) {
    const walker = document.createTreeWalker(node, NodeFilter.SHOW_ALL);
    let n = node;
    while (n) {
      const id = ids.get(n);
      if (id !== undefined) { nodes.delete(id); handlers.delete(id); }
      n = walker.nextNode();
    }
  }

  function setAttr(el, name, value) {
    if (name === "value") { if (el.value !== value) el.value = value; }
    else if (name === "checked") el.checked = true;
    el.setAttribute(name, value);
  }

  function removeAttr(el, name) {
    if (name === "value") el.value = "";
    else if (name === "checked") el.checked = false;
    el.removeAttribute(name);
  }

  const nusa = {
    send: function () {},
    mount(root) { nodes.set(0, root); ids.set(root, 0); },
    apply(patches) {
      for (const p of patches) {
        const [op, id, a, b] = p;
        switch (op) {
          case "el": { const e = document.createElement(a); nodes.set(id, e); ids.set(e, id); break; }
          case "tx": { const t = document.createTextNode(a); nodes.set(id, t); ids.set(t, id); break; }
          case "at": setAttr(nodes.get(id), a, b); break;
          case "ra": removeAttr(nodes.get(id), a); break;
          case "st": nodes.get(id).nodeValue = a; break;
          case "ap": nodes.get(id).appendChild(nodes.get(a)); break;
          case "rp": { const old = nodes.get(id); old.replaceWith(nodes.get(a)); forget(old); break; }
          case "rm": { const n = nodes.get(id); n.remove(); forget(n); break; }
          case "on": {
            const el = nodes.get(id);
            const fn = (ev) => {
              if (a === "submit") ev.preventDefault();
              const t = ev.currentTarget;
              const value = t.value !== undefined && t.value !== null ? String(t.value) : "";
              nusa.send([id, a, value, t.checked ? "1" : "0", ev.key || ""].join(SEP));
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
        }
      }
    },
  };
  window.nusa = nusa;
})();
