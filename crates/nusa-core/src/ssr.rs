//! Server-side rendering: ubah pohon UI menjadi string HTML.
//! Berguna untuk halaman statis, SEO, atau backend web di Rust.

use crate::node::Node;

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
pub fn render_to_string(node: &Node) -> String {
    let mut out = String::new();
    write(node, &mut out);
    out
}

fn write(node: &Node, out: &mut String) {
    match node {
        Node::Text(t) => escape(t, out),
        Node::Memo(m) => write(&(m.render)(), out),
        Node::Element(e) => {
            out.push('<');
            out.push_str(&e.tag);
            for (name, value) in &e.attrs {
                out.push(' ');
                out.push_str(name);
                if !value.is_empty() {
                    out.push_str("=\"");
                    escape(value, out);
                    out.push('"');
                }
            }
            out.push('>');
            if VOID.contains(&e.tag.as_str()) {
                return;
            }
            for c in &e.children {
                write(c, out);
            }
            out.push_str("</");
            out.push_str(&e.tag);
            out.push('>');
        }
    }
}

/// Bungkus HTML menjadi dokumen lengkap.
pub fn render_page(title: &str, css: &str, body: &Node) -> String {
    let mut t = String::new();
    escape(title, &mut t);
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{t}</title><style>{css}</style></head><body>{}</body></html>",
        render_to_string(body)
    )
}
