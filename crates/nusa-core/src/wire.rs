//! Format pertukaran data antara Rust dan interpreter JavaScript (`nusa.js`).
//!
//! * Patch → JSON array ringkas, mis. `[["el",1,"div"],["ap",0,1]]`.
//! * Event → string dipisah karakter `\x1f`: `id␟nama␟checked␟key␟value`
//!   (value terakhir sehingga boleh berisi karakter apa pun).

use crate::node::Event;
use crate::runtime::{NodeId, Patch};

/// Versi protokol patch/event. Harus sama dengan `nusa.version` di
/// interpreter; renderer menolak interpreter dengan versi berbeda (ADR-010).
pub const PROTOCOL_VERSION: u32 = 3;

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
            Patch::Navigate { path, replace } => ("nav", u32::from(*replace), Some(path), None),
            Patch::Go { delta } => {
                out.push_str(&format!("\"go\",0,\"{delta}\"]"));
                continue;
            }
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

/// Ukuran maksimum satu pesan event (1 MiB). Pesan yang lebih besar ditolak
/// tanpa diurai.
pub const MAX_EVENT_BYTES: usize = 1024 * 1024;
/// Panjang maksimum nama event dan field `key`.
pub const MAX_EVENT_NAME: usize = 64;
/// Panjang maksimum route pada event sistem `route`.
pub const MAX_ROUTE_LEN: usize = 2048;

/// Event sistem (node 0) yang dikenali. Lihat ADR-014.
pub const SYSTEM_EVENTS: &[&str] = &["ready", "route", "eval", "js-error", "open"];

/// Pesan event yang ditolak [`parse_event`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventError {
    /// Alasan singkat dan stabil (dipakai untuk diagnostik sekali-lapor).
    pub reason: &'static str,
    /// Bila pesan adalah hasil `js::eval` yang ditolak (mis. terlalu besar),
    /// id permintaannya, agar pemanggil tidak menunggu selamanya.
    pub eval_id: Option<u32>,
}

impl std::fmt::Display for EventError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.reason)
    }
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':')
}

/// Urai dan validasi pesan event dari interpreter JS (`id␟nama␟checked␟key␟value`):
///
/// * ukuran ≤ [`MAX_EVENT_BYTES`]; tepat lima field (value boleh berisi `␟`);
/// * id: angka desimal `u32`;
/// * nama: 1–64 karakter `[A-Za-z0-9_.:-]`;
/// * checked: `"0"` atau `"1"`;
/// * key: ≤ 64 karakter tanpa karakter kontrol;
/// * node 0 hanya menerima [`SYSTEM_EVENTS`]; `route` harus diawali `/`,
///   ≤ [`MAX_ROUTE_LEN`], tanpa karakter kontrol; `eval` harus
///   `id␞ok|err␞hasil`.
pub fn parse_event(msg: &str) -> Result<(NodeId, Event), EventError> {
    let err = |reason| EventError {
        reason,
        eval_id: None,
    };
    if msg.len() > MAX_EVENT_BYTES {
        return Err(EventError {
            reason: "pesan event melebihi 1 MiB",
            eval_id: oversized_eval_id(msg),
        });
    }
    let mut parts = msg.splitn(5, '\u{1f}');
    let (Some(id), Some(name), Some(checked), Some(key), Some(value)) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return Err(err("pesan event tidak lengkap (perlu 5 field)"));
    };
    if id.is_empty() || id.len() > 10 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(err("id node pada event tidak valid"));
    }
    let id: NodeId = id
        .parse()
        .map_err(|_| err("id node pada event tidak valid"))?;
    if name.is_empty() || name.len() > MAX_EVENT_NAME || !name.chars().all(is_name_char) {
        return Err(err("nama event tidak valid"));
    }
    let checked = match checked {
        "0" => false,
        "1" => true,
        _ => return Err(err("field checked pada event harus 0 atau 1")),
    };
    if key.chars().count() > MAX_EVENT_NAME || key.chars().any(char::is_control) {
        return Err(err("field key pada event tidak valid"));
    }
    if id == 0 {
        validate_system(name, value).map_err(err)?;
    }
    Ok((
        id,
        Event {
            name: name.to_string(),
            value: value.to_string(),
            checked,
            key: key.to_string(),
        },
    ))
}

fn validate_system(name: &str, value: &str) -> Result<(), &'static str> {
    match name {
        "route" => {
            if !value.starts_with('/')
                || value.len() > MAX_ROUTE_LEN
                || value.chars().any(char::is_control)
            {
                return Err(
                    "route tidak valid (harus diawali '/', ≤ 2048 byte, tanpa karakter kontrol)",
                );
            }
        }
        "eval" => {
            let mut p = value.splitn(3, '\u{1e}');
            let ok = matches!(
                (p.next(), p.next()),
                (Some(id), Some("ok" | "err")) if id.parse::<u32>().is_ok()
            );
            if !ok {
                return Err("hasil eval tidak valid");
            }
        }
        "ready" | "js-error" | "open" => {}
        _ => return Err("event sistem tidak dikenal"),
    }
    Ok(())
}

/// Ambil id dari awalan `0␟eval␟0␟␟<id>␞` pesan yang terlalu besar.
fn oversized_eval_id(msg: &str) -> Option<u32> {
    let head = msg.get(..64).unwrap_or(msg);
    let rest = head.strip_prefix("0\u{1f}eval\u{1f}0\u{1f}\u{1f}")?;
    rest.split_once('\u{1e}')?.0.parse().ok()
}

/// Laporkan pesan yang ditolak (sekali per alasan) dan, untuk hasil
/// `js::eval` yang ditolak, gagalkan permintaannya agar tidak menunggu
/// selamanya. Dipanggil renderer web dan native.
pub fn report_event_error(e: &EventError) {
    crate::diag::warn_once(format!("pesan event ditolak: {}", e.reason));
    if let Some(id) = e.eval_id {
        crate::js::resolve(&format!("{id}\u{1e}err\u{1e}{}", e.reason));
    }
}

/// Urai pesan event dari interpreter JS. Mengembalikan `None` jika rusak.
/// Sejak 0.3 sama ketatnya dengan [`parse_event`]; pakai itu bila alasan
/// penolakan dibutuhkan.
pub fn decode_event(msg: &str) -> Option<(NodeId, Event)> {
    parse_event(msg).ok()
}
