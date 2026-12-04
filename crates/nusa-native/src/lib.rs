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
use nusa_core::{storage, task, timer, wire, Config, Node, Runtime};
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
nusa.apply({initial});nusa.start();</script></body></html>",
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
        let data = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(k, v)| (unesc(k), unesc(v)))
            .collect();
        FileStorage { path, data }
    }
    fn save(&self) {
        let mut text = String::new();
        for (k, v) in &self.data {
            text.push_str(&format!("{}\t{}\n", esc(k), esc(v)));
        }
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Tulis ke file sementara lalu rename, agar file tidak rusak bila
        // aplikasi berhenti di tengah penulisan.
        let tmp = self.path.with_extension("tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &self.path);
        }
    }
}

impl storage::Backend for FileStorage {
    fn get(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }
    fn set(&mut self, key: &str, value: &str) {
        self.data.insert(key.into(), value.into());
        self.save();
    }
    fn remove(&mut self, key: &str) {
        if self.data.remove(key).is_some() {
            self.save();
        }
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

/// Buka URL di browser default sistem.
pub fn open_url(url: &str) -> Result<(), String> {
    let mut cmd = if cfg!(target_os = "windows") {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(any(target_os = "android", target_os = "ios")) {
        return Err("open_url belum didukung di mobile".into());
    } else {
        std::process::Command::new("xdg-open")
    };
    cmd.arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Jalankan aplikasi di jendela native (desktop) atau layar penuh (mobile).
/// Fungsi ini tidak pernah kembali di desktop.
pub fn launch<R>(config: Config, setup: impl FnOnce() -> R)
where
    R: FnMut() -> Node + 'static,
{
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

    let apply = move |patches: Vec<nusa_core::Patch>| {
        if !patches.is_empty() {
            let js = format!("nusa.apply({})", wire::patches_to_json(&patches));
            let _ = webview.evaluate_script(&js);
        }
    };

    let debug = std::env::var_os("NUSA_DEBUG").is_some();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let patches = match event {
            TaoEvent::UserEvent(UserEvent::Ipc(msg)) => match wire::decode_event(&msg) {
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
                // Shutdown: batalkan task dan timer sebelum jendela/webview dihancurkan.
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
