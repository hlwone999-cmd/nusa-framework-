//! Server-side rendering: ubah pohon UI menjadi string HTML.
//! Berguna untuk halaman statis, SEO, atau backend web di Rust.

use crate::node::Node;
use crate::policy::{self, Violation};
use crate::reactive::{untrack, with_owner, Owner};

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
/// Tag/atribut yang melanggar [`policy`](crate::policy) dibuang (dilaporkan lewat
/// `diag`), sama seperti di jalur DOM. Pakai [`try_render_to_string`] untuk
/// mode ketat yang mengembalikan error.
pub fn render_to_string(node: &Node) -> String {
    let mut out = String::new();
    let _ = write(node, &mut out, false);
    out
}

/// Seperti [`render_to_string`], tetapi gagal pada pelanggaran pertama.
pub fn try_render_to_string(node: &Node) -> Result<String, Violation> {
    let mut out = String::new();
    write(node, &mut out, true)?;
    Ok(out)
}

fn write(node: &Node, out: &mut String, strict: bool) -> Result<(), Violation> {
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
        Node::Memo(m) => write(&(m.render)(), out, strict)?,
        Node::Component(c) => {
            // Render sekali di owner sementara, lalu bersihkan (tanpa hydration).
            let owner = Owner::detached(None, true, None);
            let setup = with_owner(Some(owner.clone()), || untrack(|| c.spec.setup()));
            let result = match setup {
                Some((mut render, _props)) => {
                    let tree = with_owner(Some(owner.clone()), || untrack(&mut render));
                    write(&tree, out, strict)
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
            out.push('<');
            out.push_str(&tag);
            for (name, value) in &e.attrs {
                if let Err(v) = policy::check_attr(name, value) {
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
            for c in &e.children {
                write(c, out, strict)?;
            }
            out.push_str("</");
            out.push_str(&tag);
            out.push('>');
        }
    }
    Ok(())
}

/// Bungkus HTML menjadi dokumen lengkap. `css` diperlakukan sebagai CSS
/// tepercaya, tetapi urutan `</style` dinetralkan agar tidak bisa keluar dari
/// elemen `<style>`.
pub fn render_page(title: &str, css: &str, body: &Node) -> String {
    let mut t = String::new();
    escape(title, &mut t);
    let css = escape_style(css);
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{t}</title><style>{css}</style></head><body>{}</body></html>",
        render_to_string(body)
    )
}

/// Netralkan `</` di dalam CSS (`<\/` adalah escape CSS yang sah).
fn escape_style(css: &str) -> String {
    css.replace("</", "<\\/")
}
