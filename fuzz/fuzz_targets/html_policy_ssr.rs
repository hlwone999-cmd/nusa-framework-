//! Target fuzz kebijakan HTML + SSR (W5/R6): apa pun tag/atribut/nilai yang
//! diberikan, output SSR tidak boleh memuat `<script>` literal atau atribut
//! href `javascript:` (invarian SF-01/SF-12).
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let s = String::from_utf8_lossy(data);
    let mut it = s.splitn(3, '\u{241f}');
    let tag = it.next().unwrap_or("div");
    let attr = it.next().unwrap_or("title");
    let value = it.next().unwrap_or("");
    let node = transcendence_core::node::el(tag)
        .attr(attr, value)
        .child("teks")
        .into();
    let out = transcendence_core::ssr::render_to_string(&node);
    assert!(!out.contains("<script>"), "escapage SSR: {out}");
    assert!(
        !out.contains("href=\"javascript:"),
        "url berbahaya lolos: {out}"
    );
});
