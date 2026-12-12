//! Renderer web Transcendence Framework: aplikasi dikompilasi ke WebAssembly dan berjalan di browser.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Function, Promise, Reflect, JSON};
use transcendence_core::http::{Error as HttpError, ErrorKind as HttpErrorKind, Request, Response};
use transcendence_core::renderer::{Driver, Incoming, RenderError, Renderer};
use transcendence_core::storage::{StorageError, StorageErrorKind};
use transcendence_core::{diag, storage, task, timer, wire, Config, Node, Patch, Runtime};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

/// Error saat memasang aplikasi web.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebError {
    /// Tidak berjalan di browser (tidak ada `window`/`document`).
    NoDocument,
    /// Tidak ada elemen `#app` maupun `<body>`.
    NoRoot,
    /// Sudah ada aplikasi yang terpasang di halaman ini; panggil
    /// [`AppHandle::dispose`] dulu.
    AlreadyMounted,
    /// Konfigurasi tidak valid (mis. `app_id`).
    Config(String),
    /// Interpreter gagal dimuat atau versinya tidak cocok.
    Interpreter(String),
}

impl std::fmt::Display for WebError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WebError::NoDocument => f.write_str("tidak ada window/document (bukan browser?)"),
            WebError::NoRoot => f.write_str("tidak ada elemen #app atau <body>"),
            WebError::AlreadyMounted => f.write_str("aplikasi Nusa sudah terpasang"),
            WebError::Config(m) => write!(f, "konfigurasi: {m}"),
            WebError::Interpreter(m) => write!(f, "interpreter: {m}"),
        }
    }
}

impl std::error::Error for WebError {}

/// Interval aktif. `done` diset oleh tick yang mendapati timer dibatalkan;
/// closure-nya baru dibuang setelah itu (tidak pernah saat sedang berjalan).
struct Interval {
    id: i32,
    done: Rc<Cell<bool>>,
    _tick: Closure<dyn Fn()>,
}

type SendFn = Closure<dyn Fn(String)>;

/// Renderer DOM browser: patch dikirim ke interpreter `nusa.js` sebagai JSON.
struct DomRenderer {
    apply: Function,
    nusa: JsValue,
}

impl Renderer for DomRenderer {
    fn apply(&self, patches: &[Patch]) -> Result<(), RenderError> {
        let json = wire::patches_to_json(patches);
        let arr = JSON::parse(&json).map_err(|e| {
            RenderError::new(patches.len(), format!("JSON tidak valid: {}", js_err(e)))
        })?;
        match self.apply.call1(&self.nusa, &arr) {
            Ok(n) => match n.as_f64().unwrap_or(0.0) as usize {
                0 => Ok(()),
                failed => Err(RenderError::new(failed, "lihat konsol browser")),
            },
            Err(e) => Err(RenderError::new(patches.len(), js_err(e))),
        }
    }

    fn dispose(&self) {
        if let Ok(f) = Reflect::get(&self.nusa, &"dispose".into()) {
            if let Some(f) = f.dyn_ref::<Function>() {
                if let Err(e) = f.call0(&self.nusa) {
                    diag::error(format!("dispose interpreter gagal: {}", js_err(e)));
                }
            }
        }
    }
}

struct App {
    driver: Driver<DomRenderer>,
    /// Closure yang dipegang JS; dibuang saat dispose.
    send: RefCell<Option<SendFn>>,
    intervals: RefCell<Vec<Interval>>,
    style: Option<web_sys::Element>,
    disposed: Cell<bool>,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
    static WAKE_SCHEDULED: Cell<bool> = const { Cell::new(false) };
    static WAKE_FN: RefCell<Option<Closure<dyn Fn()>>> = const { RefCell::new(None) };
    /// Runtime gagal karena panic (fail-fast, D4/ADR-004): panic di handler
    /// wasm melewati batas modul, sehingga `catch_unwind` di Driver tidak
    /// selalu tercapai — hook panic menandai flag ini dan event berikutnya
    /// ditolak dengan pesan, bukan zombie diam-diam.
    static PANICKED: Cell<bool> = const { Cell::new(false) };
}

impl App {
    /// Jadwalkan giliran berikutnya bila masih ada render/perintah/hook
    /// yang menunggu (mis. state diubah di `on_mount`).
    fn after(&self) {
        if self.driver.has_pending_work() {
            schedule_wake();
        }
    }

    /// `true` bila runtime sudah gagal (panic sebelumnya) dan pesan
    /// pengingatnya baru saja dilaporkan — pemanggil harus berhenti.
    fn fail_fast(&self) -> bool {
        if PANICKED.get() {
            diag::error_once(
                "runtime gagal (panic sebelumnya) — event diabaikan (fail-fast, D4/ADR-004)",
            );
            return true;
        }
        false
    }

    fn update(&self) {
        if self.fail_fast() {
            return;
        }
        self.driver.update();
        self.after();
    }

    fn receive(&self, msg: &str) {
        if self.fail_fast() {
            return;
        }
        match self.driver.receive(msg) {
            Incoming::JsError(e) => diag::error(format!("error JavaScript: {e}")),
            Incoming::Open(url) => {
                if let Err(e) = open_url(&url) {
                    diag::warn(format!("tautan {url:?} tidak dibuka: {e}"));
                }
            }
            Incoming::Handled | Incoming::Rejected(_) => {}
        }
        self.after();
    }
}

/// Pegangan aplikasi yang terpasang. Membuang handle **tidak** melepas
/// aplikasi; panggil [`AppHandle::dispose`].
pub struct AppHandle {
    app: Rc<App>,
}

impl AppHandle {
    /// Lepas aplikasi: batalkan semua task dan interval, lepas pendengar DOM
    /// dan closure, hapus DOM yang dibuat Nusa. Setelah ini [`mount`] boleh
    /// dipanggil lagi. Aman dipanggil lebih dari sekali.
    pub fn dispose(self) {
        dispose_app(&self.app);
    }

    pub fn is_disposed(&self) -> bool {
        self.app.disposed.get()
    }
}

fn dispose_app(app: &Rc<App>) {
    if app.disposed.replace(true) {
        return;
    }
    // Cleanup komponen dijalankan selagi DOM masih ada, lalu interpreter
    // melepas DOM dan pendengarnya (Driver::dispose).
    app.driver.dispose();
    task::shutdown();
    timer::clear_scheduler();
    task::set_notifier(|| {});
    if let Some(w) = web_sys::window() {
        for iv in app.intervals.borrow().iter() {
            w.clear_interval_with_handle(iv.id);
        }
    }
    if let Some(s) = &app.style {
        s.remove();
    }
    // Buang closure setelah JS tidak lagi bisa memanggilnya.
    app.intervals.borrow_mut().clear();
    app.send.borrow_mut().take();
    APP.with(|a| {
        let mut a = a.borrow_mut();
        if a.as_ref().is_some_and(|x| Rc::ptr_eq(x, app)) {
            *a = None;
        }
    });
    WAKE_FN.with(|f| f.borrow_mut().take());
    WAKE_SCHEDULED.with(|s| s.set(false));
}

/// Jadwalkan eksekusi task async pada giliran event loop berikutnya.
fn schedule_wake() {
    if WAKE_SCHEDULED.with(|s| s.replace(true)) {
        return;
    }
    WAKE_FN.with(|f| {
        if let (Some(f), Some(w)) = (&*f.borrow(), web_sys::window()) {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(
                f.as_ref().unchecked_ref(),
                0,
            );
        }
    });
}

fn on_wake() {
    WAKE_SCHEDULED.with(|s| s.set(false));
    task::run_ready();
    if let Some(app) = APP.with(|a| a.borrow().clone()) {
        app.update();
    }
}

struct LocalStorage(Option<web_sys::Storage>);

fn storage_err(e: JsValue) -> StorageError {
    let name = Reflect::get(&e, &"name".into())
        .ok()
        .and_then(|n| n.as_string())
        .unwrap_or_default();
    StorageError::new(storage_kind_from_name(&name), js_err(e))
}

/// Pemetaan nama exception DOM → jenis `StorageError`; dipisahkan agar bisa
/// diuji native (TD-42).
fn storage_kind_from_name(name: &str) -> StorageErrorKind {
    // Firefox lama memakai NS_ERROR_DOM_QUOTA_REACHED.
    if name == "QuotaExceededError" || name == "NS_ERROR_DOM_QUOTA_REACHED" {
        StorageErrorKind::Quota
    } else {
        StorageErrorKind::Io
    }
}

impl storage::Backend for LocalStorage {
    fn get(&self, key: &str) -> Option<String> {
        self.0.as_ref()?.get_item(key).ok().flatten()
    }
    fn set(&mut self, key: &str, value: &str) -> Result<(), StorageError> {
        let s = self.0.as_ref().ok_or_else(unavailable)?;
        s.set_item(key, value).map_err(storage_err)
    }
    fn remove(&mut self, key: &str) -> Result<(), StorageError> {
        let s = self.0.as_ref().ok_or_else(unavailable)?;
        s.remove_item(key).map_err(storage_err)
    }
}

fn unavailable() -> StorageError {
    StorageError::new(StorageErrorKind::Unavailable, "localStorage tidak tersedia")
}

/// `setTimeout`/`setInterval` di web menerima `i32`: kunci nilai ms di batas
/// itu (dipakai `sleep` dan interval; dipisahkan agar bisa diuji native).
fn clamp_ms(ms: u32) -> i32 {
    ms.min(i32::MAX as u32) as i32
}

/// Tunggu `ms` milidetik tanpa memblokir UI.
pub async fn sleep(ms: u32) {
    let promise = Promise::new(&mut |resolve, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, clamp_ms(ms));
        }
    });
    let _ = JsFuture::from(promise).await;
}

fn js_err(e: JsValue) -> String {
    e.as_string()
        .or_else(|| {
            Reflect::get(&e, &"message".into())
                .ok()
                .and_then(|m| m.as_string())
        })
        .unwrap_or_else(|| format!("{e:?}"))
}

fn window() -> Result<web_sys::Window, String> {
    web_sys::window().ok_or_else(|| "tidak ada window".to_string())
}

/// Membatalkan `fetch` browser lewat `AbortController` bila future di-drop
/// (task dibatalkan, unmount, dispose) atau batas waktu habis.
struct FetchGuard {
    ctrl: web_sys::AbortController,
    timer: Option<i32>,
    _on_timeout: Option<Closure<dyn FnMut()>>,
    finished: bool,
}

impl Drop for FetchGuard {
    fn drop(&mut self) {
        if let (Some(id), Some(w)) = (self.timer.take(), web_sys::window()) {
            w.clear_timeout_with_handle(id);
        }
        if !self.finished {
            self.ctrl.abort(); // browser menghentikan request
        }
    }
}

fn http_err(kind: HttpErrorKind, e: JsValue) -> HttpError {
    HttpError::new(kind, js_err(e))
}

/// Kirim permintaan HTTP dengan `fetch` browser.
///
/// * Permintaan divalidasi dulu ([`Request::validate`]).
/// * Batas waktu memakai `AbortController` + `setTimeout` dan mencakup
///   pembacaan body.
/// * Membatalkan task (abort/unmount/dispose) membatalkan request di browser.
/// * Batas ukuran: ditolak lebih awal bila `content-length` melebihi batas;
///   tanpa `content-length`, body dibaca bertahap lewat `ReadableStream` dan
///   dibatalkan begitu total melebihi batas — bukan setelah dibaca penuh
///   (KB-09/C17).
pub async fn fetch(req: Request) -> Result<Response, HttpError> {
    req.validate()?;
    let net = |e| http_err(HttpErrorKind::Network, e);
    let window = window().map_err(|m| HttpError::new(HttpErrorKind::Unsupported, m))?;
    let ctrl = web_sys::AbortController::new().map_err(net)?;
    let timeout = req.effective_timeout();
    let limit = req.effective_max_response_bytes();
    let timed_out = Rc::new(Cell::new(false));
    let on_timeout = {
        let (c, t) = (ctrl.clone(), timed_out.clone());
        Closure::<dyn FnMut()>::new(move || {
            t.set(true);
            c.abort();
        })
    };
    let ms = timeout.as_millis().min(i32::MAX as u128) as i32;
    let timer = window
        .set_timeout_with_callback_and_timeout_and_arguments_0(
            on_timeout.as_ref().unchecked_ref(),
            ms,
        )
        .ok();
    let mut guard = FetchGuard {
        ctrl: ctrl.clone(),
        timer,
        _on_timeout: Some(on_timeout),
        finished: false,
    };
    let fail = |e: JsValue| {
        if timed_out.get() {
            transcendence_core::http::timed_out(timeout)
        } else {
            net(e)
        }
    };

    let init = web_sys::RequestInit::new();
    init.set_method(&req.method);
    init.set_signal(Some(&ctrl.signal()));
    if let Some(body) = &req.body {
        init.set_body(&JsValue::from_str(body));
    }
    let headers = web_sys::Headers::new().map_err(net)?;
    for (k, v) in &req.headers {
        headers
            .set(k, v)
            .map_err(|e| http_err(HttpErrorKind::InvalidRequest, e))?;
    }
    init.set_headers(&headers);
    let request = web_sys::Request::new_with_str_and_init(&req.url, &init)
        .map_err(|e| http_err(HttpErrorKind::InvalidRequest, e))?;
    let resp: web_sys::Response = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(fail)?
        .dyn_into()
        .map_err(net)?;
    let declared = resp
        .headers()
        .get("content-length")
        .ok()
        .flatten()
        .and_then(|v| v.trim().parse::<u64>().ok());
    if declared.is_some_and(|n| n > limit as u64) {
        return Err(transcendence_core::http::too_large(limit)); // guard membatalkan body
    }
    // KB-09 (C17): tanpa `content-length`, batas tetap ditagih DI TENGAH baca —
    // body dibaca bertahap lewat `ReadableStream` dan dibatalkan begitu total
    // melebihi batas, bukan setelah seluruh body selesai diunduh.
    let bytes = match resp.body() {
        Some(stream) => {
            let reader = stream
                .get_reader()
                .dyn_into::<web_sys::ReadableStreamDefaultReader>()
                .map_err(|e| net(e.into()))?;
            let mut chunks: Vec<js_sys::Uint8Array> = Vec::new();
            let mut total: usize = 0;
            loop {
                let result = JsFuture::from(reader.read()).await.map_err(fail)?;
                let done = Reflect::get(&result, &JsValue::from_str("done")).map_err(net)?;
                if done.is_truthy() {
                    break;
                }
                let chunk = Reflect::get(&result, &JsValue::from_str("value"))
                    .map_err(net)?
                    .dyn_into::<js_sys::Uint8Array>()
                    .map_err(net)?;
                total += chunk.length() as usize;
                if total > limit {
                    // Berhenti SEKARANG: batalkan stream; Drop guard juga
                    // membatalkan request di browser (AbortController).
                    let _ = reader.cancel();
                    return Err(transcendence_core::http::too_large(limit));
                }
                chunks.push(chunk);
            }
            let bytes = js_sys::Uint8Array::new_with_length(total as u32);
            let mut off = 0u32;
            for chunk in &chunks {
                bytes.set(chunk, off);
                off += chunk.length();
            }
            bytes
        }
        // Respons tanpa body (mis. 204): tidak ada yang dibaca.
        None => js_sys::Uint8Array::new_with_length(0),
    };
    guard.finished = true;
    if bytes.length() as usize > limit {
        return Err(transcendence_core::http::too_large(limit));
    }
    let body = String::from_utf8(bytes.to_vec())
        .map_err(|e| HttpError::new(HttpErrorKind::Decode, e.to_string()))?;
    Ok(Response {
        status: resp.status(),
        body,
    })
}

/// Buka URL di tab baru. Kebijakan skema sama dengan platform native
/// (`transcendence_core::check_open_url`): hanya `http`/`https`/`mailto` yang
/// boleh dibuka (paritas policy, W2/TD-42).
pub fn open_url(url: &str) -> Result<(), String> {
    transcendence_core::check_open_url(url)?;
    window()?
        .open_with_url_and_target(url, "_blank")
        .map(|_| ())
        .map_err(js_err)
}

/// Jadwalkan timer dengan `setInterval`; interval dihentikan sendiri begitu
/// timer dibatalkan.
fn schedule_interval(app: &Rc<App>, t: timer::Timer) {
    let Some(window) = web_sys::window() else {
        return;
    };
    if app.disposed.get() {
        return;
    }
    let id = Rc::new(Cell::new(None::<i32>));
    let ms = clamp_ms(t.ms);
    let done = Rc::new(Cell::new(false));
    let (weak, id2, done2) = (Rc::downgrade(app), id.clone(), done.clone());
    let tick = Closure::<dyn Fn()>::new(move || {
        let app = weak.upgrade();
        if t.is_cancelled() || app.as_ref().is_none_or(|a| a.disposed.get()) {
            if let (Some(w), Some(i)) = (web_sys::window(), id2.get()) {
                w.clear_interval_with_handle(i);
            }
            done2.set(true);
            return;
        }
        if app.as_ref().is_some_and(|a| a.fail_fast()) {
            return;
        }
        (t.callback)();
        if let Some(a) = app {
            a.update();
        }
    });
    if let Ok(i) = window
        .set_interval_with_callback_and_timeout_and_arguments_0(tick.as_ref().unchecked_ref(), ms)
    {
        id.set(Some(i));
        let mut list = app.intervals.borrow_mut();
        // Buang closure interval yang sudah dibatalkan agar tidak menumpuk.
        list.retain(|iv| !iv.done.get());
        list.push(Interval {
            id: i,
            done,
            _tick: tick,
        });
    }
}

/// `performance.now()`: milidetik sejak halaman dimuat, monoton.
fn performance_now() -> f64 {
    web_sys::window()
        .and_then(|w| w.performance())
        .map_or(f64::NAN, |p| p.now())
}

fn console_sink(level: diag::Level, msg: &str) {
    let text = JsValue::from_str(&format!("[nusa] {level}: {msg}"));
    let Some(console) = web_sys::window().and_then(|w| Reflect::get(&w, &"console".into()).ok())
    else {
        return;
    };
    let name = match level {
        diag::Level::Warn => "warn",
        diag::Level::Error => "error",
    };
    if let Ok(f) = Reflect::get(&console, &name.into()) {
        if let Some(f) = f.dyn_ref::<Function>() {
            let _ = f.call1(&console, &text);
        }
    }
}

fn load_interpreter(window: &web_sys::Window) -> Result<JsValue, WebError> {
    let err = |m: &str| WebError::Interpreter(m.to_string());
    let existing = Reflect::get(window, &"nusa".into()).unwrap_or(JsValue::UNDEFINED);
    if existing.is_undefined() {
        Function::new_no_args(wire::INTERPRETER_JS)
            .call0(&JsValue::NULL)
            .map_err(|e| WebError::Interpreter(js_err(e)))?;
    }
    let nusa = Reflect::get(window, &"nusa".into()).map_err(|_| err("window.nusa tidak ada"))?;
    if !nusa.is_object() {
        return Err(err("window.nusa tidak ada"));
    }
    let version = Reflect::get(&nusa, &"version".into())
        .ok()
        .and_then(|v| v.as_f64());
    if version != Some(wire::PROTOCOL_VERSION as f64) {
        return Err(WebError::Interpreter(format!(
            "versi protokol interpreter {version:?}, dibutuhkan {}",
            wire::PROTOCOL_VERSION
        )));
    }
    Ok(nusa)
}

fn method(nusa: &JsValue, name: &str) -> Result<Function, WebError> {
    Reflect::get(nusa, &name.into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .ok_or_else(|| WebError::Interpreter(format!("nusa.{name} tidak ada")))
}

/// Pasang aplikasi di browser dan kembalikan pegangannya. `setup` dipanggil
/// sekali untuk membuat state, dan mengembalikan fungsi render yang dipanggil
/// setiap state berubah.
///
/// Aplikasi dipasang di elemen `#app` bila ada, atau di `<body>`. Hanya satu
/// aplikasi boleh terpasang per halaman.
pub fn mount<R>(config: Config, setup: impl FnOnce() -> R) -> Result<AppHandle, WebError>
where
    R: FnMut() -> Node + 'static,
{
    if APP.with(|a| a.borrow().is_some()) {
        return Err(WebError::AlreadyMounted);
    }
    config.validate().map_err(WebError::Config)?;
    let window = web_sys::window().ok_or(WebError::NoDocument)?;
    let doc = window.document().ok_or(WebError::NoDocument)?;
    let root: web_sys::Element = match doc.get_element_by_id("app") {
        Some(e) => e,
        None => doc.body().ok_or(WebError::NoRoot)?.into(),
    };
    let nusa = load_interpreter(&window)?;
    let (mount_fn, apply, start) = (
        method(&nusa, "mount")?,
        method(&nusa, "apply")?,
        method(&nusa, "start")?,
    );

    diag::set_sink(console_sink);
    // D4/ADR-004: panic hook terstruktur — pesan yang jelas di console, lalu
    // Driver menandai runtime gagal (fail-fast): event berikutnya ditolak
    // dengan pesan, bukan zombie yang mengabaikan event diam-diam.
    let _ = std::panic::take_hook();
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| l.to_string())
            .unwrap_or_else(|| "lokasi tidak diketahui".to_string());
        let payload = info
            .payload_as_str()
            .unwrap_or("pesan panic tidak diketahui");
        PANICKED.set(true);
        diag::error(format!(
            "PANIC di {loc}: {payload}; runtime gagal — fail-fast (D4/ADR-004); \
             muat ulang halaman untuk mulai ulang"
        ));
    }));
    doc.set_title(&config.title);
    let resource_policy = config.resource_policy.clone();
    if let Some(head) = doc.head() {
        if let Ok(meta) = doc.create_element("meta") {
            let _ = meta.set_attribute("http-equiv", "Content-Security-Policy");
            let _ = meta.set_attribute("content", &resource_policy.csp());
            let _ = head.append_child(&meta);
        }
    }
    let style = if config.css.is_empty() {
        None
    } else if resource_policy.validate_css_trusted(&config.css).is_err() {
        diag::warn_once("web: CSS aplikasi ditolak oleh ResourcePolicy");
        None
    } else {
        let style = doc.create_element("style").ok();
        if let (Some(s), Some(head)) = (&style, doc.head()) {
            s.set_text_content(Some(&config.css));
            let _ = head.append_child(s);
        }
        style
    };

    storage::set_backend(LocalStorage(window.local_storage().ok().flatten()));
    // Jam monoton: performance.now(), bukan Date.now() (jam dinding bisa
    // diubah pengguna/NTP dan membuat durasi negatif). Tanpa `performance`,
    // diagnostik berbasis waktu dilewati.
    if window.performance().is_some() {
        transcendence_core::clock::set_clock(performance_now);
    }
    WAKE_FN.with(|f| *f.borrow_mut() = Some(Closure::new(on_wake)));
    task::set_notifier(schedule_wake);

    mount_fn
        .call1(&nusa, &root)
        .map_err(|e| WebError::Interpreter(js_err(e)))?;

    let renderer = DomRenderer {
        apply,
        nusa: nusa.clone(),
    };
    let app = Rc::new(App {
        driver: Driver::new(
            Runtime::with_setup(setup).with_resource_policy(resource_policy),
            renderer,
        ),
        send: RefCell::new(None),
        intervals: RefCell::new(Vec::new()),
        style,
        disposed: Cell::new(false),
    });
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));

    let weak = Rc::downgrade(&app);
    let send = Closure::<dyn Fn(String)>::new(move |msg: String| {
        if let Some(a) = weak.upgrade() {
            a.receive(&msg);
        }
    });
    if let Err(e) = Reflect::set(&nusa, &"send".into(), send.as_ref()) {
        dispose_app(&app);
        return Err(WebError::Interpreter(js_err(e)));
    }
    *app.send.borrow_mut() = Some(send);

    let weak = Rc::downgrade(&app);
    timer::set_scheduler(move |t| {
        if let Some(a) = weak.upgrade() {
            schedule_interval(&a, t)
        }
    });

    app.driver.mount();
    app.after();
    if let Err(e) = start.call0(&nusa) {
        dispose_app(&app);
        return Err(WebError::Interpreter(js_err(e)));
    }
    schedule_wake();
    Ok(AppHandle { app })
}

/// Jalankan aplikasi di browser selama halaman terbuka. Kegagalan dilaporkan
/// ke `console.error` (tidak panic). Gunakan [`mount`] bila butuh pegangan
/// untuk [`AppHandle::dispose`].
pub fn launch<R>(config: Config, setup: impl FnOnce() -> R)
where
    R: FnMut() -> Node + 'static,
{
    if let Err(e) = mount(config, setup) {
        console_sink(
            diag::Level::Error,
            &format!("gagal menjalankan aplikasi: {e}"),
        );
    }
}

#[cfg(test)]
mod tests {
    // Unit test native (TD-42 / Phase 5, opsi "pemisahan logika murni"): logika
    // murni `transcendence-web` diuji di host lewat `cargo test --workspace`
    // tanpa browser; perilaku DOM/halaman tetap diuji E2E `tests/e2e/web.mjs`.
    use super::*;

    #[test]
    fn storage_kind_from_name_quota() {
        use StorageErrorKind::{Io, Quota};
        assert_eq!(storage_kind_from_name("QuotaExceededError"), Quota);
        assert_eq!(storage_kind_from_name("NS_ERROR_DOM_QUOTA_REACHED"), Quota);
        // Nama lain (termasuk beda huruf) bukan kuota.
        assert_eq!(storage_kind_from_name("SecurityError"), Io);
        assert_eq!(storage_kind_from_name(""), Io);
        assert_eq!(storage_kind_from_name("quotaexceedederror"), Io);
    }

    #[test]
    fn clamp_ms_identity_and_max() {
        assert_eq!(clamp_ms(0), 0);
        assert_eq!(clamp_ms(20), 20);
        assert_eq!(clamp_ms(i32::MAX as u32), i32::MAX);
        assert_eq!(clamp_ms(u32::MAX), i32::MAX);
    }

    #[test]
    fn open_url_policy_parity_with_native() {
        // Halaman web memakai kebijakan yang sama dengan desktop: skema di
        // luar http/https/mailto ditolak sebelum window.open dipanggil.
        assert!(transcendence_core::check_open_url("https://contoh.id/a?b=1").is_ok());
        assert!(transcendence_core::check_open_url("mailto:halo@contoh.id").is_ok());
        assert!(transcendence_core::check_open_url("javascript:alert(1)").is_err());
        assert!(transcendence_core::check_open_url("file:///etc/passwd").is_err());
        assert!(transcendence_core::check_open_url("data:text/html,hai").is_err());
    }

    #[test]
    fn web_error_messages() {
        assert_eq!(
            WebError::NoDocument.to_string(),
            "tidak ada window/document (bukan browser?)"
        );
        assert_eq!(
            WebError::NoRoot.to_string(),
            "tidak ada elemen #app atau <body>"
        );
        assert_eq!(
            WebError::AlreadyMounted.to_string(),
            "aplikasi Nusa sudah terpasang"
        );
        assert_eq!(
            WebError::Config("app_id".into()).to_string(),
            "konfigurasi: app_id"
        );
        assert_eq!(
            WebError::Interpreter("versi".into()).to_string(),
            "interpreter: versi"
        );
    }
}
