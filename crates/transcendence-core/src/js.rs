//! Jembatan JavaScript lintas platform.
//!
//! Karena UI Nusa selalu tampil di browser atau webview, semua Web API
//! (kamera, geolokasi, clipboard, notifikasi, audio, sensor...) bisa
//! dipanggil dari Rust dengan cara yang sama di web, desktop, dan mobile.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::runtime::Patch;
use crate::task::{oneshot, Sender};

type Reply = Sender<Result<String, String>>;

/// Batas waktu default [`eval`] (KB-05/R7: sebelumnya eval bisa menunggu
/// selamanya bila halaman tidak pernah menjawab).
const EVAL_TIMEOUT: Duration = Duration::from_secs(30);

/// Antrian balasan `js::eval` milik **satu runtime** (KB-05/R7): bukan lagi
/// per thread, sehingga dua runtime di satu thread (mis. tes) tidak saling
/// menelan balasan. Registry dibersihkan saat [`crate::Runtime::dispose`]
/// (drop Sender → pemanggil mendapat `Err("permintaan JavaScript dibatalkan")`)
/// dan entri yang melewati batas waktu digagalkan pada tiap siklus
/// ([`sweep_all`]).
#[derive(Default)]
pub(crate) struct EvalPending {
    next: u32,
    map: HashMap<u32, (Reply, Option<Instant>)>,
}

impl EvalPending {
    /// Daftarkan peminta balasan; `deadline = None` berarti tanpa batas waktu.
    pub(crate) fn insert(&mut self, tx: Reply, deadline: Option<Instant>) -> u32 {
        self.next += 1;
        self.map.insert(self.next, (tx, deadline));
        self.next
    }

    /// Ambil entri (balasan datang, atau dibatalkan).
    pub(crate) fn take(&mut self, id: u32) -> Option<Reply> {
        self.map.remove(&id).map(|(tx, _)| tx)
    }

    /// Batalkan semua entri (runtime dispose/reload, R14): drop Sender membuat
    /// pemanggil mendapat `Err("permintaan JavaScript dibatalkan")`.
    pub(crate) fn clear(&mut self) {
        self.map.clear();
    }

    /// Gagalkan semua entri yang melewati batas waktu.
    pub(crate) fn sweep(&mut self, now: Instant) {
        let expired: Vec<u32> = self
            .map
            .iter()
            .filter(|(_, (_, d))| d.is_some_and(|d| d <= now))
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            if let Some((tx, _)) = self.map.remove(&id) {
                tx.send(Err(
                    "Timeout: halaman tidak menjawab dalam batas waktu (KB-05/R7)".into(),
                ));
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.map.len()
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

/// Jalankan kode JavaScript (badan fungsi `async`; pakai `return` untuk
/// mengembalikan nilai). String dikembalikan apa adanya, nilai lain
/// sebagai JSON. Error JS menjadi `Err`; bila halaman tidak menjawab dalam
/// 30 detik, permintaan gagal `Timeout` pada siklus berikutnya (KB-05/R7).
///
/// ```no_run
/// # async fn f() {
/// let lebar = transcendence_core::js::eval("return window.innerWidth").await;
/// # }
/// ```
pub async fn eval(code: &str) -> Result<String, String> {
    eval_timeout(code, EVAL_TIMEOUT).await
}

/// Seperti [`eval`], tetapi dengan batas waktu eksplisit.
pub async fn eval_timeout(code: &str, timeout: Duration) -> Result<String, String> {
    let (tx, rx) = oneshot();
    let deadline = Some(Instant::now() + timeout);
    {
        let ctx = crate::reactive::current_ctx();
        let mut pending = ctx.js_eval.borrow_mut();
        let id = pending.insert(tx, deadline);
        ctx.outbox.borrow_mut().push(Patch::Eval {
            id,
            code: code.into(),
        });
    };
    rx.await
        .unwrap_or_else(|_| Err("permintaan JavaScript dibatalkan".into()))
}

/// Gagalkan semua `eval` yang melewati batas waktu di semua runtime hidup
/// (termasuk konteks bawaan thread untuk eval tanpa owner). Dipanggil pada
/// tiap siklus (dispatch, update, executor) — biaya O(n) dengan n = eval
/// yang menunggu.
pub(crate) fn sweep_all() {
    let now = Instant::now();
    for ctx in crate::runtime::live_contexts() {
        ctx.js_eval.borrow_mut().sweep(now);
    }
    crate::reactive::default_ctx()
        .js_eval
        .borrow_mut()
        .sweep(now);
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

/// Pesan balasan dari interpreter: `id␞ok|err␞hasil`. Registry-nya milik
/// runtime ([`crate::RuntimeCtx::js_eval`]) — dipanggil dari
/// [`crate::Runtime::dispatch`]. Mengembalikan `true` bila entri ditemukan.
pub(crate) fn resolve_with(reg: &mut EvalPending, msg: &str) -> bool {
    let mut parts = msg.splitn(3, '\u{1e}');
    let (Some(id), Some(status), result) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let Ok(id) = id.parse::<u32>() else {
        return false;
    };
    let result = result.unwrap_or_default().to_string();
    if let Some(tx) = reg.take(id) {
        tx.send(if status == "ok" {
            Ok(result)
        } else {
            Err(result)
        });
        true
    } else {
        false
    }
}

/// Balasan untuk eval yang dikirim **tanpa owner** (di luar runtime mana
/// pun): entri ada di konteks bawaan thread — semantik yang sama dengan
/// outbox perintah.
pub(crate) fn resolve_default(msg: &str) {
    resolve_with(
        &mut crate::reactive::default_ctx().js_eval.borrow_mut(),
        msg,
    );
}

/// Selesaikan balasan di registry runtime; bila id tidak ada di situ
/// (eval tanpa owner), coba konteks bawaan thread.
pub(crate) fn resolve_for(reg: &mut EvalPending, msg: &str) {
    if !resolve_with(reg, msg) {
        resolve_default(msg);
    }
}
