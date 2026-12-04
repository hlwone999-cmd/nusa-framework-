//! Renderer native Nusa untuk Windows, macOS, Linux, Android, dan iOS.
//!
//! Logika aplikasi (state, render, diff, task async) berjalan sebagai kode
//! Rust native. Tampilan digambar oleh webview bawaan sistem operasi lewat
//! [`wry`]: WebView2 (Windows), WKWebView (macOS/iOS), WebKitGTK (Linux),
//! dan Android WebView. Rust hanya mengirim patch kecil; webview mengirim event.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Mutex;
use std::time::Duration;

use nusa_core::http::{Request, Response};
use nusa_core::storage::{StorageError, StorageErrorKind};
use nusa_core::{diag, storage, task, timer, wire, Config, Node, Runtime};
use tao::dpi::LogicalSize;
use tao::event::{Event as TaoEvent, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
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

fn page(config: &Config, initial: &str) -> String {
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1,viewport-fit=cover\">\
<style>{BASE_CSS}{css}</style></head><body><div id=\"app\"></div><script>{js}\n\
nusa.mount(document.getElementById('app'));\
nusa.send=function(m){{window.ipc.postMessage(m)}};nusa.urlSync=false;\
window.addEventListener('error',function(e){{nusa.send('0\\x1fjs-error\\x1f0\\x1f\\x1f'+e.message+' @'+e.lineno)}});\
nusa.apply({initial});nusa.start();nusa.send(\"0\\x1fready\\x1f0\\x1f\\x1f\");</script></body></html>",
        css = config.css.replace("</", "<\\/"),
        js = wire::INTERPRETER_JS,
    )
}

/// Folder data aplikasi untuk platform saat ini. Bisa ditimpa dengan
/// variabel lingkungan `NUSA_DATA_DIR`.
///
/// Di Android, folder ini adalah `/data/data/<app_id>/files`, sehingga
/// `Config::app_id` harus sama dengan nama paket aplikasi.
pub fn data_dir(app_id: &str) -> PathBuf {
    if let Some(d) = std::env::var_os("NUSA_DATA_DIR") {
        return PathBuf::from(d).join(app_id);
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
    base.join(app_id)
}

/// Penyimpanan key-value dalam satu file teks.
struct FileStorage {
    path: PathBuf,
    data: HashMap<String, String>,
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
        let data = match std::fs::read_to_string(&path) {
            Ok(text) => text
                .lines()
                .filter_map(|l| l.split_once('\t'))
                .map(|(k, v)| (unesc(k), unesc(v)))
                .collect(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => HashMap::new(),
            Err(e) => {
                diag::error(format!("gagal membaca {}: {e}", path.display()));
                HashMap::new()
            }
        };
        FileStorage { path, data }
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
        std::fs::write(&tmp, text).map_err(io)?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            io(e)
        })
    }
}

impl storage::Backend for FileStorage {
    fn get(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }
    // Perubahan baru berlaku di memori setelah file berhasil ditulis.
    fn set(&mut self, key: &str, value: &str) -> Result<(), StorageError> {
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

/// Tunggu `ms` milidetik tanpa memblokir UI.
pub async fn sleep(ms: u32) {
    let (tx, rx) = task::oneshot();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms as u64));
        tx.send(());
    });
    let _ = rx.await;
}

/// Kirim permintaan HTTP di thread latar.
pub async fn fetch(req: Request) -> Result<Response, String> {
    let (tx, rx) = task::oneshot();
    std::thread::spawn(move || tx.send(fetch_blocking(req)));
    rx.await
        .unwrap_or_else(|_| Err("permintaan HTTP dibatalkan".into()))
}

#[cfg(feature = "http")]
fn fetch_blocking(req: Request) -> Result<Response, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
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
        .map_err(|e| e.to_string())?;
    let mut resp = agent.run(request).map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    let body = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    Ok(Response { status, body })
}

#[cfg(not(feature = "http"))]
fn fetch_blocking(_req: Request) -> Result<Response, String> {
    Err("fitur `http` nusa-native tidak aktif".into())
}

/// Skema yang boleh dibuka [`open_url`] (ADR-008).
pub const OPEN_URL_SCHEMES: &[&str] = &["http", "https", "mailto"];

/// Periksa URL untuk [`open_url`]: skema harus ada di [`OPEN_URL_SCHEMES`],
/// tanpa karakter kontrol/spasi, dan tidak diawali `-` (bukan opsi program).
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

    // Timer: satu thread tidur per interval, berhenti begitu timer dibatalkan.
    let timers: Rc<RefCell<HashMap<u64, timer::Timer>>> = Default::default();
    {
        let timers = timers.clone();
        let proxy = event_loop.create_proxy();
        let next = std::cell::Cell::new(0u64);
        timer::set_scheduler(move |t| {
            let id = next.get();
            next.set(id + 1);
            let (ms, cancelled, proxy) = (t.ms, t.cancelled.clone(), proxy.clone());
            timers.borrow_mut().insert(id, t);
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(ms as u64));
                if cancelled.load(std::sync::atomic::Ordering::SeqCst)
                    || proxy.send_event(UserEvent::Tick(id)).is_err()
                {
                    break;
                }
            });
        });
    }

    let runtime = Runtime::with_setup(setup);
    let runtime = Rc::new(RefCell::new(runtime));
    let initial = wire::patches_to_json(&runtime.borrow_mut().mount());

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
    let builder = WebViewBuilder::new()
        .with_html(html)
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |req| {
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

    // Jalankan task yang di-spawn saat setup.
    let _ = event_loop.create_proxy().send_event(UserEvent::Wake);

    // Patch diterapkan berurutan oleh webview; hook on_mount dijalankan
    // setelahnya. Halaman memberi sinyal "ready" setelah patch awal diterapkan.
    let ready_flag = std::rc::Rc::new(std::cell::Cell::new(false));
    let ready = ready_flag.clone();
    let rt = runtime.clone();
    let apply = move |patches: Vec<nusa_core::Patch>| {
        if !patches.is_empty() {
            let js = format!("nusa.apply({})", wire::patches_to_json(&patches));
            let _ = webview.evaluate_script(&js);
        }
        if ready.get() {
            rt.borrow_mut().after_apply();
            let more = rt.borrow_mut().update_if_dirty();
            if !more.is_empty() {
                let js = format!("nusa.apply({})", wire::patches_to_json(&more));
                let _ = webview.evaluate_script(&js);
            }
        }
    };
    let rf = ready_flag;

    let debug = std::env::var_os("NUSA_DEBUG").is_some();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let patches = match event {
            TaoEvent::UserEvent(UserEvent::Ipc(msg)) => match wire::decode_event(&msg) {
                Some((0, ev)) if ev.name == "ready" => {
                    rf.set(true);
                    runtime.borrow_mut().dispatch(0, ev)
                }
                Some((0, ev)) if ev.name == "js-error" => {
                    eprintln!("[nusa] error JavaScript: {}", ev.value);
                    return;
                }
                Some((id, ev)) if debug => {
                    eprintln!("[nusa] event #{id} {} {:?}", ev.name, ev.value);
                    runtime.borrow_mut().dispatch(id, ev)
                }
                Some((id, ev)) => runtime.borrow_mut().dispatch(id, ev),
                None => return,
            },
            TaoEvent::UserEvent(UserEvent::Tick(id)) => {
                let timer = timers.borrow().get(&id).cloned();
                match timer {
                    Some(t) if !t.is_cancelled() => (t.callback)(),
                    _ => {
                        timers.borrow_mut().remove(&id);
                        return;
                    }
                }
                runtime.borrow_mut().update_if_dirty()
            }
            TaoEvent::UserEvent(UserEvent::Wake) => {
                task::run_ready();
                runtime.borrow_mut().update_if_dirty()
            }
            TaoEvent::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                // Shutdown: jalankan cleanup komponen, batalkan task dan timer
                // sebelum jendela/webview dihancurkan.
                runtime.borrow_mut().dispose();
                task::shutdown();
                timer::clear_scheduler();
                timers.borrow_mut().clear();
                *control_flow = ControlFlow::Exit;
                return;
            }
            _ => return,
        };
        apply(patches);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use nusa_core::storage::Backend;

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
        ] {
            assert!(check_open_url(bad).is_err(), "{bad:?}");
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
}
