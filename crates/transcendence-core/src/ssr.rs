//! Server-side rendering: ubah pohon UI menjadi string HTML statis (tanpa
//! hydration, ADR-006). Berguna untuk halaman statis, SEO, atau backend web
//! di Rust.
//!
//! # Kontrak input (ADR-016)
//!
//! | Input | Tipe | Perlakuan |
//! |---|---|---|
//! | teks node | `Node::Text` | selalu di-escape |
//! | nilai atribut | `String` di `Element` | di-escape; nama divalidasi; atribut event, `srcdoc`, URL berbahaya, dan `style` berbahaya ditolak ([`policy`]) |
//! | CSS halaman | [`TrustedCss`] | tidak di-escape (harus dari kode aplikasi); hanya `</` dinetralkan |
//! | teks `<style>` di pohon node | `Node::Text` | tidak di-escape HTML (merusak CSS — KB-06); hanya `</` dinetralkan; kebijakan resource tetap divalidasi |
//! | HTML mentah di `<head>` | [`TrustedHtml`] | disisipkan apa adanya; tidak ada jalur HTML mentah di dalam pohon node |
//! | judul, meta, `lang` | `&str` | di-escape; `lang` divalidasi |
//!
//! Escaping **bukan** sanitasi: `TrustedHtml`/`TrustedCss` tidak boleh dibuat
//! dari input pengguna.

use crate::node::Node;
use crate::policy::{self, Violation};
use crate::reactive::{current_owner, untrack, with_owner, Owner, RuntimeCtx};
use crate::resource::ResourcePolicy;

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

fn escape(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
}

/// Render node menjadi HTML. Event handler diabaikan.
///
/// Tag/atribut yang melanggar [`policy`] dibuang (dilaporkan lewat
/// `diag`), sama seperti di jalur DOM. Pakai [`try_render_to_string`] untuk
/// mode ketat yang mengembalikan error.
pub fn render_to_string(node: &Node) -> String {
    render_to_string_with_policy(node, &ResourcePolicy::default())
}

/// Seperti [`render_to_string`], dengan kebijakan resource aplikasi.
pub fn render_to_string_with_policy(node: &Node, resource_policy: &ResourcePolicy) -> String {
    let mut out = String::new();
    let _ = write(node, &mut out, false, resource_policy);
    out
}

/// Seperti [`render_to_string`], tetapi gagal pada pelanggaran pertama.
pub fn try_render_to_string(node: &Node) -> Result<String, Violation> {
    try_render_to_string_with_policy(node, &ResourcePolicy::default())
}

/// Seperti [`try_render_to_string`], dengan kebijakan resource aplikasi.
pub fn try_render_to_string_with_policy(
    node: &Node,
    resource_policy: &ResourcePolicy,
) -> Result<String, Violation> {
    let mut out = String::new();
    write(node, &mut out, true, resource_policy)?;
    Ok(out)
}

fn write(
    node: &Node,
    out: &mut String,
    strict: bool,
    resource_policy: &ResourcePolicy,
) -> Result<(), Violation> {
    let fail = |v: Violation| -> Result<(), Violation> {
        if strict {
            Err(v)
        } else {
            policy::report(&v);
            Ok(())
        }
    };
    match node {
        Node::Text(t) => escape(t, out),
        Node::Memo(m) => write(&(m.render)(), out, strict, resource_policy)?,
        Node::Component(c) => {
            // Render sekali di owner sementara, lalu bersihkan (tanpa hydration).
            // Warisi konteks runtime (route) pemanggil.
            let ctx = current_owner().and_then(|o| o.ctx.clone());
            let owner = Owner::detached(None, true, ctx);
            let setup = with_owner(Some(owner.clone()), || untrack(|| c.spec.setup()));
            let result = match setup {
                Some((mut render, _props)) => {
                    let tree = with_owner(Some(owner.clone()), || untrack(&mut render));
                    write(&tree, out, strict, resource_policy)
                }
                None => {
                    crate::diag::error("SSR: node komponen yang sama dirender dua kali");
                    Ok(())
                }
            };
            owner.dispose();
            result?
        }
        Node::Element(e) => {
            if let Err(v) = policy::check_tag(&e.tag) {
                fail(v)?;
                out.push('<');
                out.push_str(policy::BLOCKED_TAG);
                out.push_str("></");
                out.push_str(policy::BLOCKED_TAG);
                out.push('>');
                return Ok(());
            }
            let tag = e.tag.to_ascii_lowercase();
            if tag == "style" {
                if let Err(v) = policy::check_style_element(e, resource_policy) {
                    fail(v)?;
                    out.push('<');
                    out.push_str(policy::BLOCKED_TAG);
                    out.push_str("></");
                    out.push_str(policy::BLOCKED_TAG);
                    out.push('>');
                    return Ok(());
                }
            }
            out.push('<');
            out.push_str(&tag);
            for (name, value) in &e.attrs {
                if let Err(v) =
                    policy::check_attr_for_element(&tag, &e.attrs, name, value, resource_policy)
                {
                    fail(v)?;
                    continue;
                }
                out.push(' ');
                out.push_str(name);
                if !value.is_empty() {
                    out.push_str("=\"");
                    escape(value, out);
                    out.push('"');
                }
            }
            out.push('>');
            if VOID.contains(&tag.as_str()) {
                return Ok(());
            }
            if tag == "style" {
                // KB-06: teks CSS di dalam `<style>` tidak di-escape HTML —
                // escaping merusak CSS (`a > b` menjadi `a &gt; b`, `&`
                // menjadi `&amp;`). Kebijakan resource sudah divalidasi di
                // atas; cukup netralkan `</` (aturan yang sama dengan
                // TrustedCss) agar parser HTML tidak menutup elemen lebih awal.
                for c in &e.children {
                    match c {
                        Node::Text(t) => out.push_str(&t.replace("</", "<\\")),
                        _ => write(c, out, strict, resource_policy)?,
                    }
                }
                out.push_str("</");
                out.push_str(&tag);
                out.push('>');
                return Ok(());
            }
            for c in &e.children {
                write(c, out, strict, resource_policy)?;
            }
            out.push_str("</");
            out.push_str(&tag);
            out.push('>');
        }
    }
    Ok(())
}

/// Bungkus HTML menjadi dokumen lengkap. `css` diperlakukan sebagai CSS
/// tepercaya ([`TrustedCss`]), tetapi urutan `</style` dinetralkan agar tidak
/// bisa keluar dari elemen `<style>`. Untuk metadata per halaman pakai [`Page`].
pub fn render_page(title: &str, css: &str, body: &Node) -> String {
    Page::new(title)
        .css(TrustedCss::from_trusted(css))
        .render(body)
}

/// Render `view` seolah-olah route aktif adalah `route` (untuk halaman statis
/// per route). Dijalankan di konteks terpisah: route aplikasi lain di thread
/// ini tidak berubah; komponen dan effect yang dibuat dibersihkan setelahnya.
pub fn render_route(route: &str, view: impl FnOnce() -> Node) -> String {
    render_route_with_policy(route, view, &ResourcePolicy::default())
}

/// Seperti [`render_route`], dengan kebijakan resource aplikasi.
pub fn render_route_with_policy(
    route: &str,
    view: impl FnOnce() -> Node,
    resource_policy: &ResourcePolicy,
) -> String {
    with_route(
        route,
        |node| render_to_string_with_policy(node, resource_policy),
        view,
    )
}

/// Seperti [`render_route`], tetapi gagal pada pelanggaran kebijakan pertama.
pub fn try_render_route(route: &str, view: impl FnOnce() -> Node) -> Result<String, Violation> {
    try_render_route_with_policy(route, view, &ResourcePolicy::default())
}

/// Seperti [`try_render_route`], dengan kebijakan resource aplikasi.
pub fn try_render_route_with_policy(
    route: &str,
    view: impl FnOnce() -> Node,
    resource_policy: &ResourcePolicy,
) -> Result<String, Violation> {
    with_route(
        route,
        |node| try_render_to_string_with_policy(node, resource_policy),
        view,
    )
}

fn with_route<T>(route: &str, write: impl FnOnce(&Node) -> T, view: impl FnOnce() -> Node) -> T {
    let ctx = RuntimeCtx::new();
    crate::router::set_in(&ctx, route);
    let owner = Owner::detached(None, true, Some(ctx));
    let out = with_owner(Some(owner.clone()), || {
        let node = untrack(view);
        write(&node)
    });
    owner.dispose();
    out
}

/// CSS yang **dipercaya** (ditulis oleh pengembang, bukan input pengguna). Tidak
/// di-escape; hanya `</` yang dinetralkan agar tidak bisa menutup `<style>`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrustedCss(String);

impl TrustedCss {
    /// Tandai CSS sebagai tepercaya. Jangan dipakai untuk input pengguna.
    pub fn from_trusted(css: impl Into<String>) -> Self {
        TrustedCss(css.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// HTML yang **dipercaya**, hanya untuk `<head>` dokumen ([`Page::head`]),
/// mis. tag `<link>` atau skrip analitik milik aplikasi. Tidak bisa dimasukkan
/// ke pohon node: konten dinamis selalu lewat `Node`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrustedHtml(String);

impl TrustedHtml {
    /// Tandai HTML sebagai tepercaya. Jangan dipakai untuk input pengguna.
    pub fn from_trusted(html: impl Into<String>) -> Self {
        TrustedHtml(html.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Dokumen HTML lengkap dengan metadata per halaman.
///
/// ```
/// use transcendence_core::prelude::*;
/// use transcendence_core::ssr::{Page, TrustedCss};
///
/// let html = Page::new("Produk <Baru>")
///     .lang("id")
///     .meta("description", "Daftar produk & harga")
///     .property("og:title", "Produk")
///     .css(TrustedCss::from_trusted("body{margin:0}"))
///     .render(&h1().child("Halo").into());
/// assert!(html.contains("<title>Produk &lt;Baru&gt;</title>"));
/// assert!(html.contains(r#"<meta name="description" content="Daftar produk &amp; harga">"#));
/// ```
#[derive(Debug, Clone, Default)]
pub struct Page {
    title: String,
    lang: Option<String>,
    metas: Vec<(&'static str, String, String)>,
    css: Vec<TrustedCss>,
    head: Vec<TrustedHtml>,
    resource_policy: ResourcePolicy,
}

impl Page {
    pub fn new(title: &str) -> Self {
        Page {
            title: title.into(),
            ..Default::default()
        }
    }

    /// Bahasa dokumen (`<html lang>`), mis. `"id"` atau `"en-US"`. Nilai yang
    /// bukan tag bahasa (`[A-Za-z0-9-]`, ≤ 35) diabaikan dengan diagnostik.
    pub fn lang(mut self, lang: &str) -> Self {
        let ok = !lang.is_empty()
            && lang.len() <= 35
            && lang.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        if ok {
            self.lang = Some(lang.into());
        } else {
            crate::diag::warn_once(format!("SSR: atribut lang tidak valid diabaikan: {lang:?}"));
        }
        self
    }

    /// `<meta name=".." content="..">` (keduanya di-escape).
    pub fn meta(mut self, name: &str, content: &str) -> Self {
        self.metas.push(("name", name.into(), content.into()));
        self
    }

    /// `<meta property=".." content="..">`, mis. Open Graph.
    pub fn property(mut self, property: &str, content: &str) -> Self {
        self.metas
            .push(("property", property.into(), content.into()));
        self
    }

    /// Tambah stylesheet tepercaya.
    pub fn css(mut self, css: TrustedCss) -> Self {
        self.css.push(css);
        self
    }

    /// Tambah HTML tepercaya ke `<head>`.
    pub fn head(mut self, html: TrustedHtml) -> Self {
        self.head.push(html);
        self
    }

    /// Tetapkan kebijakan resource aplikasi (default: tolak eksternal).
    pub fn resource_policy(mut self, policy: ResourcePolicy) -> Self {
        self.resource_policy = policy;
        self
    }

    /// Render dokumen dengan `body` (kebijakan longgar, seperti
    /// [`render_to_string`]).
    pub fn render(&self, body: &Node) -> String {
        self.wrap(&render_to_string_with_policy(body, &self.resource_policy))
    }

    /// Seperti [`render`](Page::render), tetapi gagal pada pelanggaran pertama.
    pub fn try_render(&self, body: &Node) -> Result<String, Violation> {
        self.validate_css()?;
        Ok(self.wrap(&try_render_to_string_with_policy(
            body,
            &self.resource_policy,
        )?))
    }

    /// Render dokumen untuk satu route (lihat [`render_route`]).
    pub fn render_route(&self, route: &str, view: impl FnOnce() -> Node) -> String {
        self.wrap(&render_route_with_policy(
            route,
            view,
            &self.resource_policy,
        ))
    }

    fn validate_css(&self) -> Result<(), Violation> {
        for css in &self.css {
            self.resource_policy
                .validate_css_trusted(css.as_str())
                .map_err(|e| Violation::UnsafeStyle(e.to_string()))?;
        }
        Ok(())
    }

    fn wrap(&self, body: &str) -> String {
        let mut out = String::from("<!DOCTYPE html><html");
        if let Some(l) = &self.lang {
            out.push_str(" lang=\"");
            out.push_str(l);
            out.push('"');
        }
        out.push_str(
            "><head><meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>",
        );
        escape(&self.title, &mut out);
        out.push_str("</title>");
        for (kind, name, content) in &self.metas {
            out.push_str("<meta ");
            out.push_str(kind);
            out.push_str("=\"");
            escape(name, &mut out);
            out.push_str("\" content=\"");
            escape(content, &mut out);
            out.push_str("\">");
        }
        if self.css.is_empty() {
            out.push_str("<style></style>");
        }
        for css in &self.css {
            match self.resource_policy.validate_css_trusted(css.as_str()) {
                Ok(()) => {
                    out.push_str("<style>");
                    out.push_str(&escape_style(css.as_str()));
                    out.push_str("</style>");
                }
                Err(e) => crate::diag::warn_once(format!("SSR: CSS ditolak: {e}")),
            }
        }
        for h in &self.head {
            out.push_str(h.as_str());
        }
        out.push_str("</head><body>");
        out.push_str(body);
        out.push_str("</body></html>");
        out
    }
}

/// Netralkan `</` di dalam CSS (`<\/` adalah escape CSS yang sah).
fn escape_style(css: &str) -> String {
    css.replace("</", "<\\/")
}
