//! Target fuzz pipeline halaman SSR (W5/R6): judul/meta/CSS tepercaya —
//! escaping, netralisasi `</style` (KB-06), dan metadata tidak boleh panik
//! atau menghasilkan `<script>` literal; jumlah penutup `<style>` harus
//! sama dengan pembukanya.
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let s = String::from_utf8_lossy(data);
    let mut it = s.splitn(4, '\u{241f}');
    let title = it.next().unwrap_or("");
    let meta_name = it.next().unwrap_or("description");
    let meta_value = it.next().unwrap_or("");
    let css = it.next().unwrap_or("");
    let page = transcendence_core::ssr::Page::new(title)
        .meta(meta_name, meta_value)
        .css(transcendence_core::ssr::TrustedCss::from_trusted(css));
    let body: transcendence_core::node::Node = transcendence_core::node::el("div")
        .child("halo")
        .into();
    let out = page.render(&body);
    assert_eq!(
        out.matches("</style>").count(),
        out.matches("<style").count(),
        "penutup <style> tidak seimbang (netralisasi gagal): {out}"
    );
    assert!(!out.contains("<script>"), "escapage halaman: {out}");
});
