//! Renderer native Transcendence Framework (webview). Linux adalah target rilis awal;
//! Windows/macOS beta, Android/iOS eksperimental (lihat docs/distribution.md).
//!
//! Logika aplikasi (state, render, diff, task async) berjalan sebagai kode
//! Rust native. Tampilan digambar oleh webview bawaan sistem operasi lewat
//! [`wry`]: WebView2 (Windows), WKWebView (macOS/iOS), WebKitGTK (Linux),
//! dan Android WebView. Rust hanya mengirim patch kecil; webview mengirim event.

mod origin;
mod timers;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tao::dpi::LogicalSize;
use tao::event::{Event as TaoEvent, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use transcendence_core::http::{Error as HttpError, ErrorKind as HttpErrorKind, Request, Response};
use transcendence_core::renderer::{Driver, Incoming, RenderError, Renderer};
use transcendence_core::storage::{StorageError, StorageErrorKind};
use transcendence_core::task::CancelToken;
use transcendence_core::{diag, storage, task, timer, wire, Config, Node, Runtime};
use wry::WebViewBuilder;

pub use tao;
pub use wry;

enum UserEvent {
    /// Pesan event dari JavaScript.
    Ipc(String),
    /// Timer dengan nomor ini berbunyi.
    Tick(u64),
    /// Ada task async yang siap dijalankan.
    Wake,
}

const BASE_CSS: &str = "html,body{margin:0;padding:0}";

fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn page(config: &Config, initial: &str) -> String {
    let css = if config
        .resource_policy
        .validate_css_trusted(&config.css)
        .is_ok()
    {
        config.css.replace("</", "<\\/")
    } else {
        diag::warn_once("native: CSS aplikasi ditolak oleh ResourcePolicy");
        String::new()
    };
    let csp = escape_attr(&config.resource_policy.csp());
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1,viewport-fit=cover\">\
<meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\">\
<style>{BASE_CSS}{css}</style></head><body><div id=\"app\"></div><script>{js}\n\
nusa.mount(document.getElementById('app'));\
nusa.send=function(m){{window.ipc.postMessage(m)}};nusa.urlSync=false;nusa.externalLinks=true;\
window.addEventListener('error',function(e){{nusa.send('0\\x1fjs-error\\x1f0\\x1f\\x1f'+e.message+' @'+e.lineno)}});\
nusa.apply({initial});nusa.start();nusa.send(\"0\\x1fready\\x1f0\\x1f\\x1f\");</script></body></html>",
        js = wire::INTERPRETER_JS,
    )
}

/// Folder data aplikasi untuk platform saat ini. Bisa ditimpa dengan
/// variabel lingkungan `NUSA_DATA_DIR`.
///
/// `app_id` disanitasi defensif ([`safe_data_segment`]) agar tidak bisa
/// mengubah jalur keluar dari folder dasar (AUD-11). `Config::validate()`
/// sudah menolak `app_id` semacam itu sejak awal - ini pertahanan kedua
/// untuk pemanggilan `data_dir` langsung.
///
/// Di Android, folder ini adalah `/data/data/<app_id>/files`, sehingga
/// `Config::app_id` harus sama dengan nama paket aplikasi.
pub fn data_dir(app_id: &str) -> PathBuf {
    let app_id = safe_data_segment(app_id);
    if let Some(d) = std::env::var_os("NUSA_DATA_DIR") {
        return PathBuf::from(d).join(&app_id);
    }
    let home = || {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
    };
    if cfg!(target_os = "android") {
        return PathBuf::from(format!("/data/data/{app_id}/files"));
    }
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(home)
    } else if cfg!(any(target_os = "macos", target_os = "ios")) {
        home().join("Library/Application Support")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".local/share"))
    };
    base.join(&app_id)
}

/// Sanitasi `app_id` menjadi satu segmen nama folder yang aman (AUD-11).
/// Karakter di luar `A-Za-z0-9._-` dipetakan ke `_`; bila hasilnya kosong,
/// tidak diawali huruf/angka, atau memuat segmen titik kosong (`..`/`.`),
/// seluruh `app_id` diganti `app` agar jalur tidak bisa keluar dari folder
/// dasar.
fn safe_data_segment(app_id: &str) -> String {
    let cleaned: String = app_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let risky = cleaned.is_empty()
        || !cleaned.starts_with(|c: char| c.is_ascii_alphanumeric())
        || cleaned.split('.').any(|seg| seg.is_empty());
    if risky {
        "app".to_string()
    } else {
        cleaned
    }
}

/// Penyimpanan key-value dalam satu file teks (`storage.tsv`). Lihat ADR-013
/// untuk perilaku saat file rusak.
struct FileStorage {
    path: PathBuf,
    data: HashMap<String, String>,
    /// `Some(alasan)`: file ada tetapi tidak bisa dibaca atau dicadangkan;
    /// penulisan ditolak agar isinya tidak tertimpa.
    read_only: Option<String>,
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
}

fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(c) => out.push(c),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl FileStorage {
    fn open(dir: PathBuf) -> Self {
        let path = dir.join("storage.tsv");
        let mut read_only = None;
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            // Tidak ada file (atau induknya bukan folder): tidak ada yang perlu dilindungi.
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                Vec::new()
            }
            Err(e) => {
                let why = format!("gagal membaca {}: {e}", path.display());
                diag::error(format!(
                    "{why}; storage hanya-baca agar file tidak tertimpa"
                ));
                read_only = Some(why);
                Vec::new()
            }
        };
        let (data, damage) = parse_storage(&bytes);
        if let Some(damage) = damage {
            match backup_corrupt(&path) {
                Ok(backup) => diag::error(format!(
                    "{} rusak ({damage}); salinan asli disimpan di {}, data yang terbaca dipakai",
                    path.display(),
                    backup.display()
                )),
                Err(e) => {
                    let why = format!(
                        "{} rusak ({damage}) dan gagal dicadangkan: {e}",
                        path.display()
                    );
                    diag::error(format!("{why}; storage hanya-baca"));
                    read_only = Some(why);
                }
            }
        }
        FileStorage {
            path,
            data,
            read_only,
        }
    }

    fn writable(&self) -> Result<(), StorageError> {
        match &self.read_only {
            Some(why) => Err(StorageError::new(
                StorageErrorKind::Unavailable,
                why.clone(),
            )),
            None => Ok(()),
        }
    }

    /// Tulis seluruh isi `data` secara atomik (file sementara lalu rename).
    fn save(path: &std::path::Path, data: &HashMap<String, String>) -> Result<(), StorageError> {
        let io = |e: std::io::Error| {
            let kind = if e.kind() == std::io::ErrorKind::StorageFull {
                StorageErrorKind::Quota
            } else {
                StorageErrorKind::Io
            };
            StorageError::new(kind, format!("{}: {e}", path.display()))
        };
        let mut text = String::new();
        for (k, v) in data {
            text.push_str(&esc(k));
            text.push('\t');
            text.push_str(&esc(v));
            text.push('\n');
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let tmp = path.with_extension("tmp");
        // fsync sebelum rename: setelah listrik padam, isinya lama atau baru,
        // bukan file kosong.
        let write = || -> std::io::Result<()> {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()
        };
        write()
            .and_then(|()| std::fs::rename(&tmp, path))
            .map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                io(e)
            })?;
        // Catatan rename di direktori juga harus sampai ke disk (best-effort).
        #[cfg(unix)]
        if let Some(dir) = path.parent() {
            if let Ok(d) = std::fs::File::open(dir) {
                let _ = d.sync_all();
            }
        }
        Ok(())
    }
}

/// Urai `storage.tsv`. Mengembalikan data yang terbaca dan, bila file rusak,
/// keterangan kerusakannya. UTF-8 tidak valid dibaca *lossy*; baris tanpa tab
/// dilewati.
fn parse_storage(bytes: &[u8]) -> (HashMap<String, String>, Option<String>) {
    let text = String::from_utf8_lossy(bytes);
    let mut damage = Vec::new();
    if matches!(text, std::borrow::Cow::Owned(_)) {
        damage.push("bukan UTF-8 yang valid".to_string());
    }
    let mut data = HashMap::new();
    let mut bad_lines = 0;
    for line in text.lines().filter(|l| !l.is_empty()) {
        match line.split_once('\t') {
            Some((k, v)) => {
                data.insert(unesc(k), unesc(v));
            }
            None => bad_lines += 1,
        }
    }
    if bad_lines > 0 {
        damage.push(format!("{bad_lines} baris tanpa pemisah tab"));
    }
    let damage = (!damage.is_empty()).then(|| damage.join(", "));
    (data, damage)
}

/// Salin file rusak ke `storage.tsv.corrupt-<ms>` sebelum ditimpa.
fn backup_corrupt(path: &std::path::Path) -> std::io::Result<PathBuf> {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".corrupt-{ms}"));
    let backup = path.with_file_name(name);
    std::fs::copy(path, &backup)?;
    Ok(backup)
}

impl storage::Backend for FileStorage {
    fn get(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }
    // Perubahan baru berlaku di memori setelah file berhasil ditulis.
    fn set(&mut self, key: &str, value: &str) -> Result<(), StorageError> {
        self.writable()?;
        if self.data.get(key).map(String::as_str) == Some(value) {
            return Ok(());
        }
        let mut next = self.data.clone();
        next.insert(key.into(), value.into());
        Self::save(&self.path, &next)?;
        self.data = next;
        Ok(())
    }
    fn remove(&mut self, key: &str) -> Result<(), StorageError> {
        self.writable()?;
        if !self.data.contains_key(key) {
            return Ok(());
        }
        let mut next = self.data.clone();
        next.remove(key);
        Self::save(&self.path, &next)?;
        self.data = next;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Pekerja latar dan pembatalannya (review P0-02)
// ---------------------------------------------------------------------------
//
// `sleep` dan `fetch` berjalan di thread pekerja. Future di sisi task memegang
// `CancelGuard`; bila task dibatalkan (`TaskHandle::abort`, unmount komponen,
// `Runtime::dispose`), future di-drop, token dibatalkan, dan pekerja:
// * `sleep`: langsung bangun dari `Condvar` dan keluar;
// * `fetch`: berhenti di titik periksa berikutnya (sebelum koneksi, setelah
//   header, di antara potongan body). Fase koneksi + menunggu header di
//   `ureq` tidak bisa diinterupsi: pekerja bisa hidup sampai respons tiba
//   atau batas waktu 30 dtk (best-effort);
// * tidak pernah mengirim hasil yang sudah tidak dibutuhkan.

/// Statistik pekerja (untuk tes).
static WORKERS_ACTIVE: AtomicUsize = AtomicUsize::new(0);
static RESULTS_DISCARDED: AtomicUsize = AtomicUsize::new(0);

struct WorkerCount;

impl Drop for WorkerCount {
    fn drop(&mut self) {
        WORKERS_ACTIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

fn spawn_worker(f: impl FnOnce() + Send + 'static) {
    WORKERS_ACTIVE.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        let _count = WorkerCount; // berkurang juga bila `f` panic
        f();
    });
}

/// Kirim `value` hanya bila task masih menunggunya.
fn deliver<T>(token: &CancelToken, tx: task::Sender<T>, value: T) {
    if token.is_canceled() || tx.is_canceled() {
        RESULTS_DISCARDED.fetch_add(1, Ordering::SeqCst);
        return; // `tx` di-drop tanpa mengirim
    }
    tx.send(value);
}

/// Tunggu `ms` milidetik tanpa memblokir UI. Bila task dibatalkan, thread
/// pekerja langsung berhenti.
pub async fn sleep(ms: u32) {
    let token = CancelToken::new();
    let guard = token.drop_guard();
    let (tx, rx) = task::oneshot();
    spawn_worker(move || {
        if !token.wait_timeout(Duration::from_millis(ms as u64)) {
            deliver(&token, tx, ());
        }
    });
    let _ = rx.await;
    guard.disarm();
}

/// Kirim permintaan HTTP di thread latar.
///
/// * Permintaan divalidasi dulu ([`Request::validate`]).
/// * Batas waktu ([`Request::timeout`], bawaan 30 dtk) mencakup koneksi sampai
///   body selesai dibaca; batas ukuran body ([`Request::max_response_bytes`],
///   bawaan 10 MiB) diperiksa dari `content-length` dan saat membaca.
/// * Pembatalan task diteruskan ke pekerja secara best-effort (lihat komentar
///   modul di atas); hasil yang tidak lagi dibutuhkan dibuang.
pub async fn fetch(req: Request) -> Result<Response, HttpError> {
    req.validate()?;
    if req.scheme().is_none() {
        return Err(HttpError::new(
            HttpErrorKind::InvalidRequest,
            format!("URL relatif hanya didukung di web: {:?}", req.url),
        ));
    }
    let token = CancelToken::new();
    let guard = token.drop_guard();
    let (tx, rx) = task::oneshot();
    spawn_worker(move || {
        let result = fetch_blocking(req, &token);
        deliver(&token, tx, result);
    });
    let result = rx.await.unwrap_or_else(|_| Err(canceled()));
    guard.disarm();
    result
}

fn canceled() -> HttpError {
    HttpError::new(HttpErrorKind::Canceled, "permintaan HTTP dibatalkan")
}

#[cfg(feature = "http")]
fn map_ureq(e: ureq::Error, timeout: Duration) -> HttpError {
    match e {
        ureq::Error::Timeout(_) => transcendence_core::http::timed_out(timeout),
        ureq::Error::Io(io) => map_io(io, timeout),
        ureq::Error::BadUri(m) => HttpError::new(HttpErrorKind::InvalidRequest, m),
        ureq::Error::Http(h) => HttpError::new(HttpErrorKind::InvalidRequest, h.to_string()),
        other => HttpError::new(HttpErrorKind::Network, other.to_string()),
    }
}

#[cfg(feature = "http")]
fn map_io(e: std::io::Error, timeout: Duration) -> HttpError {
    if e.kind() == std::io::ErrorKind::TimedOut {
        return transcendence_core::http::timed_out(timeout);
    }
    let text = e.to_string();
    // ureq membungkus error-nya sendiri di dalam io::Error saat membaca body.
    match e.into_inner() {
        Some(inner) => match inner.downcast::<ureq::Error>() {
            Ok(u) => map_ureq(*u, timeout),
            Err(other) => HttpError::new(HttpErrorKind::Network, other.to_string()),
        },
        None => HttpError::new(HttpErrorKind::Network, text),
    }
}

#[cfg(feature = "http")]
fn fetch_blocking(req: Request, token: &CancelToken) -> Result<Response, HttpError> {
    use std::io::Read;
    if token.is_canceled() {
        return Err(canceled());
    }
    let timeout = req.effective_timeout();
    let limit = req.effective_max_response_bytes();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .build()
        .into();
    let mut builder = ureq::http::Request::builder()
        .method(req.method.as_str())
        .uri(&req.url);
    for (k, v) in &req.headers {
        builder = builder.header(k, v);
    }
    let request = builder
        .body(req.body.unwrap_or_default())
        .map_err(|e| HttpError::new(HttpErrorKind::InvalidRequest, e.to_string()))?;
    // Tidak bisa diinterupsi: koneksi, kirim, tunggu header (dibatasi timeout).
    let mut resp = agent.run(request).map_err(|e| map_ureq(e, timeout))?;
    if token.is_canceled() {
        return Err(canceled());
    }
    let status = resp.status().as_u16();
    let declared = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok());
    if declared.is_some_and(|n| n > limit as u64) {
        return Err(transcendence_core::http::too_large(limit));
    }
    let mut reader = resp
        .body_mut()
        .with_config()
        .limit((limit as u64).saturating_add(1))
        .reader();
    let mut body = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        if token.is_canceled() {
            return Err(canceled()); // koneksi ditutup saat `resp` di-drop
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                body.extend_from_slice(&buf[..n]);
                if body.len() > limit {
                    return Err(transcendence_core::http::too_large(limit));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(map_io(e, timeout)),
        }
    }
    let body = String::from_utf8(body)
        .map_err(|e| HttpError::new(HttpErrorKind::Decode, e.to_string()))?;
    Ok(Response { status, body })
}

#[cfg(not(feature = "http"))]
fn fetch_blocking(_req: Request, _token: &CancelToken) -> Result<Response, HttpError> {
    Err(HttpError::new(
        HttpErrorKind::Unsupported,
        "fitur `http` transcendence-native tidak aktif",
    ))
}

/// Skema yang boleh dibuka [`open_url`] (ADR-008).
pub const OPEN_URL_SCHEMES: &[&str] = &["http", "https", "mailto"];

/// Periksa URL untuk [`open_url`]: skema harus ada di [`OPEN_URL_SCHEMES`],
/// tanpa karakter kontrol/spasi, tidak diawali `-` (bukan opsi program),
/// dan tanpa karakter kontrol ter-encode persen (AUD-10).
pub fn check_open_url(url: &str) -> Result<(), String> {
    if url.is_empty() || url.len() > 8192 {
        return Err("URL kosong atau terlalu panjang".into());
    }
    if url
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == '"' || c == '^' || c == '`')
    {
        return Err("URL berisi spasi, karakter kontrol, atau karakter terlarang".into());
    }
    // AUD-10: CRLF ter-encode persen (%0d/%0a pada mailto:) lolos pemeriksaan
    // literal dan didekode klien mail - potensi injeksi header/subjek.
    // Dekode persen lalu tolak bila hasilnya memuat karakter kontrol.
    if let Some(decoded) = percent_decode_bytes(url) {
        if decoded.iter().any(|&b| b < 0x20 || b == 0x7f) {
            return Err("URL memuat karakter kontrol ter-encode (mis. %0d/%0a)".into());
        }
    }
    let scheme = url
        .split_once(':')
        .map(|(s, _)| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !OPEN_URL_SCHEMES.contains(&scheme.as_str()) {
        return Err(format!(
            "skema {scheme:?} tidak diizinkan (hanya {})",
            OPEN_URL_SCHEMES.join(", ")
        ));
    }
    if scheme.starts_with("http") && !url[scheme.len()..].starts_with("://") {
        return Err("URL http(s) harus berbentuk http(s)://host".into());
    }
    Ok(())
}

/// Decode persen sederhana `%XX` menjadi byte. `None` bila encoding rusak.
/// Bekerja pada byte sehingga hasil yang bukan UTF-8 pun tetap bisa diperiksa.
fn percent_decode_bytes(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    Some(out)
}

/// Buka URL di aplikasi bawaan sistem (browser/email). Hanya `http`, `https`,
/// dan `mailto`; URL diteruskan sebagai satu argumen tanpa shell.
pub fn open_url(url: &str) -> Result<(), String> {
    check_open_url(url)?;
    let mut cmd = if cfg!(target_os = "windows") {
        // Tanpa `cmd /C start`: shell cmd menafsirkan &, |, ^ di dalam URL.
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(any(target_os = "android", target_os = "ios")) {
        return Err("open_url belum didukung di mobile".into());
    } else {
        std::process::Command::new("xdg-open")
    };
    cmd.arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Pesan IPC yang ditolak decoder wire sejak aplikasi berjalan. Dipakai untuk
/// hitungan berjalan di log penolakan (bukti audit E2E malformed/oversize).
static IPC_REJECTED: AtomicUsize = AtomicUsize::new(0);

/// Jalankan aplikasi di jendela native (desktop) atau layar penuh (mobile).
/// Fungsi ini tidak pernah kembali di desktop.
pub fn launch<R>(config: Config, setup: impl FnOnce() -> R)
where
    R: FnMut() -> Node + 'static,
{
    if let Err(e) = config.validate() {
        diag::error(&e);
        std::process::exit(2);
    }
    storage::set_backend(FileStorage::open(data_dir(&config.app_id)));

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let wake_proxy = Mutex::new(event_loop.create_proxy());
    task::set_notifier(move || {
        let _ = wake_proxy.lock().unwrap().send_event(UserEvent::Wake);
    });

    // Timer: satu thread penjadwal untuk semua interval (timers.rs).
    let timers: Rc<RefCell<HashMap<u64, timer::Timer>>> = Default::default();
    let tick_proxy = Mutex::new(event_loop.create_proxy());
    let timer_thread = Rc::new(RefCell::new(timers::TimerThread::start(move |id| {
        tick_proxy
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .send_event(UserEvent::Tick(id))
            .is_ok()
    })));
    {
        let timers = timers.clone();
        let tt = timer_thread.clone();
        let next = std::cell::Cell::new(0u64);
        timer::set_scheduler(move |t| {
            let id = next.get();
            next.set(id + 1);
            tt.borrow().add(id, t.ms, t.cancelled.clone());
            timers.borrow_mut().insert(id, t);
        });
    }

    // Hook on_mount menunggu event "ready" dari halaman: patch awal
    // disisipkan ke HTML dan diterapkan sebelum skrip lain berjalan.
    let driver = Driver::new(
        Runtime::with_setup(setup).with_resource_policy(config.resource_policy.clone()),
        WebviewRenderer::default(),
    )
    .wait_for_ready();
    let initial = wire::patches_to_json(&driver.initial_patches());

    let window = WindowBuilder::new()
        .with_title(&config.title)
        .with_inner_size(LogicalSize::new(config.width, config.height))
        .build(&event_loop)
        .expect("gagal membuat jendela");

    let html = page(&config, &initial);
    if std::env::var_os("NUSA_DEBUG").is_some() {
        let path = std::env::temp_dir().join("nusa-page.html");
        if std::fs::write(&path, &html).is_ok() {
            eprintln!("[nusa] halaman disimpan di {}", path.display());
        }
    }
    let proxy = event_loop.create_proxy();
    let origin = origin::PageOrigin::default();
    let nav_origin = origin.clone();
    let builder = WebViewBuilder::new()
        .with_html(html)
        .with_devtools(cfg!(debug_assertions))
        // Halaman dan iframe tidak boleh pindah ke URL lain. Tautan eksternal
        // dibuka lewat event sistem "open" (nusa.externalLinks), bukan di sini.
        .with_navigation_handler(move |url| {
            let ok = nav_origin.allow_navigation(&url);
            if !ok {
                diag::warn(format!("navigasi webview ke {url:?} diblokir"));
            }
            ok
        })
        .with_new_window_req_handler(|url, _| {
            diag::warn(format!("jendela baru ke {url:?} diblokir"));
            wry::NewWindowResponse::Deny
        })
        .with_ipc_handler(move |req| {
            let uri = req.uri().to_string();
            if !origin.allow_ipc(&uri) {
                // Dipanggil di thread UI; diag aman dipakai.
                diag::warn_once(format!(
                    "pesan IPC dari {uri:?} ditolak (bukan asal halaman)"
                ));
                return;
            }
            let _ = proxy.send_event(UserEvent::Ipc(req.into_body()));
        });

    #[cfg(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "ios",
        target_os = "android"
    ))]
    let webview = builder.build(&window).expect("gagal membuat webview");
    #[cfg(not(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "ios",
        target_os = "android"
    )))]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder
            .build_gtk(window.default_vbox().expect("tidak ada GTK vbox"))
            .expect("gagal membuat webview")
    };

    if driver.renderer().view.set(webview).is_err() {
        unreachable!("webview dipasang sekali");
    }

    // Jalankan task yang di-spawn saat setup.
    let wake = event_loop.create_proxy();
    let _ = wake.send_event(UserEvent::Wake);
    // Masih ada render/hook yang menunggu (mis. state diubah di on_mount):
    // giliran berikutnya.
    let after = move |d: &Driver<WebviewRenderer>| {
        if d.is_ready() && d.has_pending_work() {
            let _ = wake.send_event(UserEvent::Wake);
        }
    };

    let debug = std::env::var_os("NUSA_DEBUG").is_some();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            TaoEvent::UserEvent(UserEvent::Ipc(msg)) => {
                if debug {
                    eprintln!("[nusa] pesan {:?}", msg.replace('\u{1f}', "\u{241f}"));
                }
                match driver.receive(&msg) {
                    Incoming::JsError(e) => eprintln!("[nusa] error JavaScript: {e}"),
                    // Klik tautan eksternal: hanya http/https/mailto (open_url).
                    Incoming::Open(url) => {
                        if let Err(e) = open_url(&url) {
                            diag::warn(format!("tautan {url:?} tidak dibuka: {e}"));
                        }
                    }
                    Incoming::Handled => {}
                    // Pesan ditolak decoder: jangan hilang diam-diam.
                    // `wire::report_event_error` di Driver hanya melapor sekali
                    // per alasan (warn_once); di sini tiap kejadian dicatat
                    // dengan hitungan berjalan sehingga bisa diaudit dan diuji
                    // E2E (tests/e2e/ipc-malformed.py menunggu hitungan
                    // mencapai 9 sebelum menutup aplikasi).
                    Incoming::Rejected(e) => {
                        let n = IPC_REJECTED.fetch_add(1, Ordering::Relaxed) + 1;
                        diag::warn(format!("[ipc] payload ditolak #{n}: {}", e.reason));
                    }
                }
            }
            TaoEvent::UserEvent(UserEvent::Tick(id)) => {
                let timer = timers.borrow().get(&id).cloned();
                match timer {
                    Some(t) if !t.is_cancelled() => {
                        (t.callback)();
                        timer_thread.borrow().done(id);
                    }
                    _ => {
                        timers.borrow_mut().remove(&id);
                        return;
                    }
                }
                driver.update();
            }
            TaoEvent::UserEvent(UserEvent::Wake) => driver.run_tasks(),
            TaoEvent::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                // Shutdown: jalankan cleanup komponen, batalkan task dan timer
                // sebelum jendela/webview dihancurkan.
                driver.dispose();
                task::shutdown();
                timer::clear_scheduler();
                timers.borrow_mut().clear();
                timer_thread.borrow_mut().shutdown();
                *control_flow = ControlFlow::Exit;
                return;
            }
            _ => return,
        }
        after(&driver);
    });
}

/// Renderer webview: patch dikirim ke `nusa.js` lewat `evaluate_script`.
/// Webview dipasang setelah patch awal dihitung (patch itu disisipkan ke HTML
/// halaman), jadi disimpan di `OnceCell`.
#[derive(Default)]
struct WebviewRenderer {
    view: std::cell::OnceCell<wry::WebView>,
}

impl Renderer for WebviewRenderer {
    fn apply(&self, patches: &[transcendence_core::Patch]) -> Result<(), RenderError> {
        let view = self
            .view
            .get()
            .ok_or_else(|| RenderError::new(patches.len(), "webview belum dibuat"))?;
        let js = format!("nusa.apply({})", wire::patches_to_json(patches));
        // Jumlah patch yang gagal dilaporkan halaman sendiri (console);
        // evaluate_script hanya gagal bila webview sudah rusak.
        view.evaluate_script(&js)
            .map_err(|e| RenderError::new(patches.len(), e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use transcendence_core::resource::ResourceKind;

    #[test]
    fn page_has_csp_and_blocks_external_css_by_default() {
        let config = Config::new("csp").css("body{background:url(https://attacker.example/x.png)}");
        let html = page(&config, "[]");
        assert!(html.contains("Content-Security-Policy"), "{html}");
        assert!(html.contains("default-src 'none'"), "{html}");
        assert!(
            !html.contains("attacker.example"),
            "CSS eksternal harus ditolak"
        );

        let config = Config::new("csp")
            .css("body{background:url(https://cdn.example.com/x.png)}")
            .allow_origin(ResourceKind::Image, "https://cdn.example.com")
            .unwrap();
        let html = page(&config, "[]");
        assert!(html.contains("https://cdn.example.com/x.png"), "{html}");
        assert!(
            html.contains("img-src 'self' data: https://cdn.example.com"),
            "{html}"
        );
    }
    use transcendence_core::storage::Backend;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nusa-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn file_storage_roundtrip_and_escape() {
        let dir = tmpdir("rt");
        let mut s = FileStorage::open(dir.clone());
        s.set("a\tb", "baris1\nbaris2\\").unwrap();
        s.set("k", "v").unwrap();
        s.remove("k").unwrap();
        s.remove("tidak-ada").unwrap();
        let s2 = FileStorage::open(dir.clone());
        assert_eq!(s2.get("a\tb").as_deref(), Some("baris1\nbaris2\\"));
        assert_eq!(s2.get("k"), None);
        assert!(!dir.join("storage.tmp").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn file_storage_failure_keeps_old_value() {
        let base = tmpdir("fail");
        std::fs::create_dir_all(&base).unwrap();
        // "dir" adalah file biasa → create_dir_all/tulis gagal.
        let blocker = base.join("bukan-folder");
        std::fs::write(&blocker, "x").unwrap();
        let mut s = FileStorage::open(blocker.join("data"));
        let err = s.set("k", "v").unwrap_err();
        assert_eq!(err.kind, StorageErrorKind::Io);
        assert_eq!(s.get("k"), None, "memori tidak berubah bila tulis gagal");
        let _ = std::fs::remove_dir_all(base);
    }

    fn backups(dir: &std::path::Path) -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.to_string_lossy().contains("storage.tsv.corrupt-"))
            .collect()
    }

    #[test]
    fn corrupt_utf8_storage_is_backed_up_before_overwrite() {
        let dir = tmpdir("utf8");
        std::fs::create_dir_all(&dir).unwrap();
        let original = b"a\t1\nb\t\xff\xfe\n".to_vec();
        std::fs::write(dir.join("storage.tsv"), &original).unwrap();
        let mut s = FileStorage::open(dir.clone());
        assert_eq!(
            s.get("a").as_deref(),
            Some("1"),
            "baris yang valid tetap terbaca"
        );
        let b = backups(&dir);
        assert_eq!(b.len(), 1);
        assert_eq!(
            std::fs::read(&b[0]).unwrap(),
            original,
            "salinan identik dengan asli"
        );
        s.set("c", "3").unwrap();
        let s2 = FileStorage::open(dir.clone());
        assert_eq!(s2.get("c").as_deref(), Some("3"));
        assert_eq!(
            backups(&dir).len(),
            1,
            "file yang sudah sehat tidak dicadangkan lagi"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn malformed_lines_are_skipped_and_backed_up() {
        let dir = tmpdir("lines");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("storage.tsv"), "a\t1\nsampah tanpa tab\nb\t2\n").unwrap();
        let s = FileStorage::open(dir.clone());
        assert_eq!(s.get("a").as_deref(), Some("1"));
        assert_eq!(s.get("b").as_deref(), Some("2"));
        assert_eq!(backups(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unreadable_storage_becomes_read_only_instead_of_overwritten() {
        let dir = tmpdir("ro");
        // storage.tsv berupa direktori → tidak bisa dibaca.
        std::fs::create_dir_all(dir.join("storage.tsv")).unwrap();
        std::fs::write(dir.join("storage.tsv/isi"), "jangan dihapus").unwrap();
        let mut s = FileStorage::open(dir.clone());
        let err = s.set("k", "v").unwrap_err();
        assert_eq!(err.kind, StorageErrorKind::Unavailable);
        assert_eq!(
            s.remove("k").unwrap_err().kind,
            StorageErrorKind::Unavailable
        );
        assert_eq!(s.get("k"), None);
        assert!(dir.join("storage.tsv/isi").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn healthy_storage_creates_no_backup() {
        let dir = tmpdir("sehat");
        let mut s = FileStorage::open(dir.clone());
        s.set("x", "y").unwrap();
        let _ = FileStorage::open(dir.clone());
        assert!(backups(&dir).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn open_url_allowlist() {
        for ok in [
            "https://contoh.id/a?b=1&c=2",
            "http://localhost:8080",
            "mailto:halo@contoh.id",
            "HTTPS://CONTOH.ID",
        ] {
            assert!(check_open_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "-h",
            "--help",
            "contoh.id",
            "https://a b",
            "https://a\nb",
            "https://a\"&calc",
            "https:x",
            "ms-settings:",
            "smb://host/share",
            "https://a^b",
            // AUD-10: kontrol ter-encode persen ditolak.
            "mailto:halo@contoh.id?subject=Hai%0d%0aBcc:korban@contoh.id",
            "mailto:halo@contoh.id?subject=%0AInjeksi",
            "https://a%0ab",
        ] {
            assert!(check_open_url(bad).is_err(), "{bad:?}");
        }
        // Persen yang bukan kontrol tetap lolos.
        for ok in [
            "mailto:halo@contoh.id?subject=Hai%20Ada",
            "https://contoh.id/jalur%2Fsub",
        ] {
            assert!(check_open_url(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn data_dir_uses_app_id_segment() {
        std::env::set_var("NUSA_DATA_DIR", "/tmp/nusa-data");
        assert_eq!(
            data_dir("com.contoh.app"),
            PathBuf::from("/tmp/nusa-data/com.contoh.app")
        );
    }

    #[test]
    fn data_dir_sanitizes_dangerous_segments() {
        std::env::set_var("NUSA_DATA_DIR", "/tmp/nusa-data");
        for bad in [
            "..",
            ".",
            "a/../../b",
            "..\\..\\x",
            "",
            "com..contoh",
            ".hidden",
            "/etc",
        ] {
            let d = data_dir(bad);
            assert_eq!(
                d.file_name().and_then(|s| s.to_str()),
                Some("app"),
                "{bad:?} -> {d:?}"
            );
        }
        // Karakter ilegal dipetakan, bukan ditolak, bila aman.
        assert_eq!(
            data_dir("aplikasi kita!"),
            PathBuf::from("/tmp/nusa-data/aplikasi_kita_")
        );
    }

    // -----------------------------------------------------------------------
    // Review P0-02: pembatalan diteruskan ke thread pekerja
    // -----------------------------------------------------------------------

    use std::cell::Cell;
    use std::future::Future;
    #[cfg(feature = "http")]
    use std::io::{Read as _, Write as _};
    #[cfg(feature = "http")]
    use std::net::TcpListener;
    use std::time::Instant;
    use transcendence_core::prelude::*;
    use transcendence_core::{TaskHandle, TaskStatus};

    /// Tes pekerja memakai penghitung global: jalankan satu per satu.
    static WORKER_TESTS: Mutex<()> = Mutex::new(());

    fn active() -> usize {
        WORKERS_ACTIVE.load(Ordering::SeqCst)
    }

    #[cfg(feature = "http")]
    fn discarded() -> usize {
        RESULTS_DISCARDED.load(Ordering::SeqCst)
    }

    /// Tunggu sampai `cond` benar; kembalikan waktu yang dibutuhkan.
    fn wait_until(limit: Duration, mut cond: impl FnMut() -> bool) -> Duration {
        let start = Instant::now();
        while !cond() {
            assert!(
                start.elapsed() < limit,
                "kondisi tidak tercapai dalam {limit:?}"
            );
            task::run_ready();
            std::thread::sleep(Duration::from_millis(2));
        }
        start.elapsed()
    }

    /// Runtime dengan satu komponen yang menjalankan `work` sebagai task;
    /// `show.set(false)` meng-unmount komponen itu.
    fn app_with_task<F: Future<Output = ()> + 'static>(
        work: impl Fn() -> F + 'static,
    ) -> (Signal<bool>, Rc<RefCell<Option<TaskHandle>>>, Runtime) {
        let show = Signal::new(true);
        let handle: Rc<RefCell<Option<TaskHandle>>> = Rc::default();
        let work = Rc::new(work);
        let (s, h) = (show.clone(), handle.clone());
        let mut rt = Runtime::new(move || {
            if !s.get() {
                return text("");
            }
            let (h, work) = (h.clone(), work.clone());
            component((), move |_| {
                *h.borrow_mut() = Some(transcendence_core::spawn(work()));
                || div().into()
            })
            .into()
        });
        rt.mount();
        task::run_ready(); // poll pertama: pekerja dimulai
        (show, handle, rt)
    }

    fn status(h: &Rc<RefCell<Option<TaskHandle>>>) -> TaskStatus {
        h.borrow().as_ref().unwrap().status()
    }

    #[test]
    fn sleep_completes_and_its_worker_exits() {
        let _g = WORKER_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let base = active();
        let done = Rc::new(Cell::new(false));
        let d = done.clone();
        let h = transcendence_core::spawn(async move {
            sleep(20).await;
            d.set(true);
        });
        wait_until(Duration::from_secs(5), || done.get());
        assert_eq!(h.status(), TaskStatus::Completed);
        wait_until(Duration::from_secs(1), || active() == base);
    }

    #[test]
    fn unmount_interrupts_native_sleep_worker() {
        let _g = WORKER_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let base = active();
        let (show, handle, mut rt) = app_with_task(|| async {
            sleep(60_000).await;
            panic!("sleep tidak boleh selesai");
        });
        assert_eq!(active(), base + 1, "pekerja sleep berjalan");
        assert_eq!(status(&handle), TaskStatus::Pending);

        show.set(false); // unmount → task dibatalkan → token dibatalkan
        rt.update_if_dirty();
        assert_eq!(status(&handle), TaskStatus::Aborted);
        let took = wait_until(Duration::from_secs(2), || active() == base);
        assert!(
            took < Duration::from_secs(1),
            "pekerja berhenti dalam {took:?}"
        );
    }

    #[cfg(feature = "http")]
    /// Server lokal yang mengirim header lalu body sedikit demi sedikit.
    fn trickle_server() -> (String, std::sync::mpsc::Receiver<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/lambat", listener.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf);
            let _ = sock.write_all(
                b"HTTP/1.1 200 OK\r\ncontent-length: 1000000\r\nconnection: close\r\n\r\nawal",
            );
            let _ = tx.send(());
            // Body tidak pernah selesai; berhenti bila klien menutup koneksi.
            for _ in 0..500 {
                std::thread::sleep(Duration::from_millis(10));
                if sock.write_all(b"x").is_err() {
                    break;
                }
            }
        });
        (url, rx)
    }

    #[cfg(feature = "http")]
    #[test]
    fn unmount_stops_http_worker_while_reading_body() {
        let _g = WORKER_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let base = (active(), discarded());
        let (url, started) = trickle_server();
        let (show, handle, mut rt) = app_with_task(move || {
            let url = url.clone();
            async move {
                let _ = fetch(Request::new("GET", &url)).await;
                panic!("fetch tidak boleh selesai");
            }
        });
        started.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(active(), base.0 + 1);

        show.set(false);
        rt.update_if_dirty();
        assert_eq!(status(&handle), TaskStatus::Aborted);
        let took = wait_until(Duration::from_secs(3), || active() == base.0);
        assert!(
            took < Duration::from_secs(1),
            "pekerja HTTP berhenti dalam {took:?}"
        );
        assert_eq!(discarded(), base.1 + 1, "hasil yang dibatalkan dibuang");
    }

    #[cfg(feature = "http")]
    #[test]
    fn late_http_result_is_discarded_after_unmount() {
        // Best-effort: fase menunggu header tidak bisa diinterupsi, tetapi
        // hasilnya tidak pernah dikirim ke task yang sudah dibatalkan.
        let _g = WORKER_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let base = (active(), discarded());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/telat", listener.local_addr().unwrap());
        let (got_req, got_req_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf);
            let _ = got_req.send(());
            std::thread::sleep(Duration::from_millis(200));
            let _ = sock.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok");
        });
        let delivered = Rc::new(Cell::new(false));
        let d = delivered.clone();
        let (show, handle, mut rt) = app_with_task(move || {
            let (url, d) = (url.clone(), d.clone());
            async move {
                let _ = fetch(Request::new("GET", &url)).await;
                d.set(true);
            }
        });
        // Pekerja sudah terblokir di transport (request diterima server).
        got_req_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        show.set(false);
        rt.update_if_dirty();
        assert_eq!(status(&handle), TaskStatus::Aborted);
        assert_eq!(active(), base.0 + 1, "transport tidak bisa diinterupsi");
        let took = wait_until(Duration::from_secs(5), || active() == base.0);
        assert!(
            took >= Duration::from_millis(100),
            "pekerja menunggu respons: {took:?}"
        );
        task::run_ready();
        assert!(!delivered.get());
        assert_eq!(discarded(), base.1 + 1);
    }

    // -----------------------------------------------------------------------
    // Fase 2: keandalan HTTP (timeout, batas ukuran, validasi, decode)
    // -----------------------------------------------------------------------

    /// Server satu koneksi: baca request, tunggu `delay`, lalu kirim `reply`.
    #[cfg(feature = "http")]
    fn one_shot_server(delay: Duration, reply: &'static [u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf);
            std::thread::sleep(delay);
            let _ = sock.write_all(reply);
        });
        url
    }

    /// Jalankan `fetch` sampai selesai di executor thread ini.
    fn run_fetch(req: Request) -> (Result<Response, HttpError>, Duration) {
        let out: Rc<RefCell<Option<Result<Response, HttpError>>>> = Rc::default();
        let o = out.clone();
        let start = Instant::now();
        transcendence_core::spawn(async move {
            *o.borrow_mut() = Some(fetch(req).await);
        });
        wait_until(Duration::from_secs(10), || out.borrow().is_some());
        let r = out.borrow_mut().take().unwrap();
        (r, start.elapsed())
    }

    #[cfg(feature = "http")]
    #[test]
    fn http_success_returns_status_and_body() {
        let _g = WORKER_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let url = one_shot_server(
            Duration::ZERO,
            b"HTTP/1.1 404 Not Found\r\ncontent-length: 5\r\n\r\nhalo!",
        );
        let (r, _) = run_fetch(Request::new("GET", &url));
        let r = r.unwrap();
        assert_eq!((r.status, r.body.as_str(), r.ok()), (404, "halo!", false));
    }

    #[cfg(feature = "http")]
    #[test]
    fn http_timeout_is_enforced_per_request() {
        let _g = WORKER_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        // Server tidak pernah menjawab dalam batas waktu.
        let url = one_shot_server(Duration::from_secs(5), b"");
        let req = Request::new("GET", &url).timeout(Duration::from_millis(200));
        let (r, took) = run_fetch(req);
        let e = r.unwrap_err();
        assert_eq!(e.kind, HttpErrorKind::Timeout, "{e}");
        assert!(
            took < Duration::from_secs(2),
            "timeout 200 ms, selesai {took:?}"
        );
    }

    #[cfg(feature = "http")]
    #[test]
    fn http_body_limit_rejects_declared_and_streamed_bodies() {
        let _g = WORKER_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        // content-length melebihi batas: ditolak sebelum body dibaca.
        let url = one_shot_server(
            Duration::ZERO,
            b"HTTP/1.1 200 OK\r\ncontent-length: 100\r\n\r\n",
        );
        let req = Request::new("GET", &url).max_response_bytes(10);
        assert_eq!(run_fetch(req).0.unwrap_err().kind, HttpErrorKind::TooLarge);
        // Tanpa content-length (dibaca sampai koneksi ditutup): dihentikan saat
        // batas terlampaui.
        let url = one_shot_server(
            Duration::ZERO,
            b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n0123456789abcdefghij",
        );
        let req = Request::new("GET", &url).max_response_bytes(10);
        assert_eq!(run_fetch(req).0.unwrap_err().kind, HttpErrorKind::TooLarge);
        // Tepat di batas: lolos.
        let url = one_shot_server(
            Duration::ZERO,
            b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n0123456789",
        );
        let req = Request::new("GET", &url).max_response_bytes(10);
        assert_eq!(run_fetch(req).0.unwrap().body, "0123456789");
    }

    #[cfg(feature = "http")]
    #[test]
    fn http_non_utf8_body_is_a_decode_error() {
        let _g = WORKER_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let url = one_shot_server(
            Duration::ZERO,
            b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n\xff\xfe",
        );
        let e = run_fetch(Request::new("GET", &url)).0.unwrap_err();
        assert_eq!(e.kind, HttpErrorKind::Decode);
    }

    #[test]
    fn invalid_http_request_is_rejected_without_a_worker() {
        let _g = WORKER_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let base = active();
        let req = Request::new("GET", "file:///etc/passwd");
        let (r, _) = run_fetch(req);
        assert_eq!(r.unwrap_err().kind, HttpErrorKind::InvalidRequest);
        let (r, _) = run_fetch(Request::new("GET", "/api/relatif"));
        assert_eq!(r.unwrap_err().kind, HttpErrorKind::InvalidRequest);
        let req = Request::new("GET", "http://127.0.0.1/").header("X", "a\r\nb: c");
        assert_eq!(
            run_fetch(req).0.unwrap_err().kind,
            HttpErrorKind::InvalidRequest
        );
        assert_eq!(active(), base, "tidak ada thread pekerja yang dibuat");
    }

    #[cfg(not(feature = "http"))]
    #[test]
    fn http_without_feature_reports_unsupported() {
        let _g = WORKER_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let (r, _) = run_fetch(Request::new("GET", "http://127.0.0.1/"));
        assert_eq!(r.unwrap_err().kind, HttpErrorKind::Unsupported);
    }
}
