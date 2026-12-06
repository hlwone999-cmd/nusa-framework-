//! Jembatan JavaScript lintas platform.
//!
//! Karena UI Nusa selalu tampil di browser atau webview, semua Web API
//! (kamera, geolokasi, clipboard, notifikasi, audio, sensor...) bisa
//! dipanggil dari Rust dengan cara yang sama di web, desktop, dan mobile.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::runtime::{push_command, Patch};
use crate::task::{oneshot, Sender};

type Reply = Sender<Result<String, String>>;

thread_local! {
    static PENDING: RefCell<(u32, HashMap<u32, Reply>)> = RefCell::new((0, HashMap::new()));
}

/// Jalankan kode JavaScript (badan fungsi `async`; pakai `return` untuk
/// mengembalikan nilai). String dikembalikan apa adanya, nilai lain
/// sebagai JSON. Error JS menjadi `Err`.
///
/// ```no_run
/// # async fn f() {
/// let lebar = transcendence_core::js::eval("return window.innerWidth").await;
/// # }
/// ```
pub async fn eval(code: &str) -> Result<String, String> {
    let (tx, rx) = oneshot();
    let id = PENDING.with(|p| {
        let mut p = p.borrow_mut();
        p.0 += 1;
        let id = p.0;
        p.1.insert(id, tx);
        id
    });
    push_command(Patch::Eval {
        id,
        code: code.into(),
    });
    rx.await
        .unwrap_or_else(|_| Err("permintaan JavaScript dibatalkan".into()))
}

/// Ubah string Rust menjadi literal string JavaScript yang aman.
pub fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '<' => out.push_str("\\u003c"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Pesan balasan dari interpreter: `id␞ok|err␞hasil`.
pub(crate) fn resolve(msg: &str) {
    let mut parts = msg.splitn(3, '\u{1e}');
    let (Some(id), Some(status), result) = (parts.next(), parts.next(), parts.next()) else {
        return;
    };
    let Ok(id) = id.parse::<u32>() else { return };
    let result = result.unwrap_or_default().to_string();
    if let Some(tx) = PENDING.with(|p| p.borrow_mut().1.remove(&id)) {
        tx.send(if status == "ok" {
            Ok(result)
        } else {
            Err(result)
        });
    }
}
