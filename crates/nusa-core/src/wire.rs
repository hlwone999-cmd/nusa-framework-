//! Format pertukaran data antara Rust dan interpreter JavaScript (`nusa.js`).
//!
//! * Patch → JSON array ringkas, mis. `[["el",1,"div"],["ap",0,1]]`.
//! * Event → string dipisah karakter `\x1f`: `id␟nama␟checked␟key␟value`
//!   (value terakhir sehingga boleh berisi karakter apa pun).

use crate::node::Event;
use crate::runtime::{NodeId, Patch};

/// Versi protokol patch/event. Harus sama dengan `nusa.version` di
/// interpreter; renderer menolak interpreter dengan versi berbeda (ADR-010).
pub const PROTOCOL_VERSION: u32 = 2;

/// Interpreter patch yang dipakai di browser, desktop, dan mobile.
pub const INTERPRETER_JS: &str = include_str!("js/nusa.js");

fn push_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // `<` di-escape agar aman disisipkan di dalam tag <script>.
            '<' => out.push_str("\\u003c"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Ubah daftar patch menjadi JSON.
pub fn patches_to_json(patches: &[Patch]) -> String {
    let mut out = String::from("[");
    for (i, p) in patches.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('[');
        let (op, id, a, b): (&str, NodeId, Option<&str>, Option<&str>) = match p {
            Patch::CreateElement { id, tag } => ("el", *id, Some(tag), None),
            Patch::CreateText { id, text } => ("tx", *id, Some(text), None),
            Patch::SetAttr { id, name, value } => ("at", *id, Some(name), Some(value)),
            Patch::RemoveAttr { id, name } => ("ra", *id, Some(name), None),
            Patch::SetText { id, text } => ("st", *id, Some(text), None),
            Patch::Remove { id } => ("rm", *id, None, None),
            Patch::Listen { id, event } => ("on", *id, Some(event), None),
            Patch::Unlisten { id, event } => ("off", *id, Some(event), None),
            Patch::Navigate { path } => ("nav", 0, Some(path), None),
            Patch::Eval { id, code } => ("ev", *id, Some(code), None),
            Patch::Append { parent, child } => {
                out.push_str(&format!("\"ap\",{parent},{child}]"));
                continue;
            }
            Patch::InsertBefore {
                parent,
                child,
                before,
            } => {
                out.push_str(&format!("\"ib\",{parent},{child},{before}]"));
                continue;
            }
            Patch::Replace { old, new } => {
                out.push_str(&format!("\"rp\",{old},{new}]"));
                continue;
            }
        };
        push_str(&mut out, op);
        out.push_str(&format!(",{id}"));
        for s in [a, b].into_iter().flatten() {
            out.push(',');
            push_str(&mut out, s);
        }
        out.push(']');
    }
    out.push(']');
    out
}

/// Urai pesan event dari interpreter JS. Mengembalikan `None` jika rusak.
pub fn decode_event(msg: &str) -> Option<(NodeId, Event)> {
    let mut parts = msg.splitn(5, '\u{1f}');
    let id = parts.next()?.parse().ok()?;
    let name = parts.next()?.to_string();
    let checked = parts.next() == Some("1");
    let key = parts.next().unwrap_or_default().to_string();
    let value = parts.next().unwrap_or_default().to_string();
    Some((
        id,
        Event {
            name,
            value,
            checked,
            key,
        },
    ))
}
