//! Renderer web Nusa: aplikasi dikompilasi ke WebAssembly dan berjalan di browser.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Function, Promise, Reflect, JSON};
use nusa_core::http::{Request, Response};
use nusa_core::{storage, task, timer, wire, Config, Node, Patch, Runtime};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

struct App {
    runtime: RefCell<Runtime>,
    apply: Function,
    nusa: JsValue,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
    static WAKE_SCHEDULED: Cell<bool> = const { Cell::new(false) };
    static WAKE_FN: RefCell<Option<Closure<dyn Fn()>>> = const { RefCell::new(None) };
}

impl App {
    fn apply(&self, patches: Vec<Patch>) {
        if patches.is_empty() {
            return;
        }
        let json = wire::patches_to_json(&patches);
        let arr = JSON::parse(&json).expect("patch JSON tidak valid");
        self.apply
            .call1(&self.nusa, &arr)
            .expect("gagal menerapkan patch");
    }

    fn with_runtime(&self, f: impl FnOnce(&mut Runtime) -> Vec<Patch>) {
        // Lepas pinjaman sebelum patch diterapkan, agar event yang dipicu
        // secara sinkron oleh DOM tidak bertabrakan.
        let patches = match self.runtime.try_borrow_mut() {
            Ok(mut rt) => f(&mut rt),
            Err(_) => return,
        };
        self.apply(patches);
    }
}

/// Jadwalkan eksekusi task async pada giliran event loop berikutnya.
fn schedule_wake() {
    if WAKE_SCHEDULED.with(|s| s.replace(true)) {
        return;
    }
    WAKE_FN.with(|f| {
        if let Some(f) = &*f.borrow() {
            let _ = web_sys::window()
                .unwrap()
                .set_timeout_with_callback_and_timeout_and_arguments_0(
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
        app.with_runtime(|rt| rt.update_if_dirty());
    }
}

struct LocalStorage(Option<web_sys::Storage>);

impl storage::Backend for LocalStorage {
    fn get(&self, key: &str) -> Option<String> {
        self.0.as_ref()?.get_item(key).ok().flatten()
    }
    fn set(&mut self, key: &str, value: &str) {
        if let Some(s) = &self.0 {
            let _ = s.set_item(key, value);
        }
    }
    fn remove(&mut self, key: &str) {
        if let Some(s) = &self.0 {
            let _ = s.remove_item(key);
        }
    }
}

/// Tunggu `ms` milidetik tanpa memblokir UI.
pub async fn sleep(ms: u32) {
    let promise = Promise::new(&mut |resolve, _| {
        let _ = web_sys::window()
            .unwrap()
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms as i32);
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

/// Kirim permintaan HTTP dengan `fetch` browser.
pub async fn fetch(req: Request) -> Result<Response, String> {
    let init = web_sys::RequestInit::new();
    init.set_method(&req.method);
    if let Some(body) = &req.body {
        init.set_body(&JsValue::from_str(body));
    }
    let headers = web_sys::Headers::new().map_err(js_err)?;
    for (k, v) in &req.headers {
        headers.set(k, v).map_err(js_err)?;
    }
    init.set_headers(&headers);
    let request = web_sys::Request::new_with_str_and_init(&req.url, &init).map_err(js_err)?;
    let resp: web_sys::Response =
        JsFuture::from(web_sys::window().unwrap().fetch_with_request(&request))
            .await
            .map_err(js_err)?
            .dyn_into()
            .map_err(js_err)?;
    let text = JsFuture::from(resp.text().map_err(js_err)?)
        .await
        .map_err(js_err)?;
    Ok(Response {
        status: resp.status(),
        body: text.as_string().unwrap_or_default(),
    })
}

/// Buka URL di tab baru.
pub fn open_url(url: &str) -> Result<(), String> {
    web_sys::window()
        .unwrap()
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
    let id = Rc::new(Cell::new(None::<i32>));
    let ms = t.ms.min(i32::MAX as u32) as i32;
    let (a, id2) = (app.clone(), id.clone());
    let tick = Closure::<dyn Fn()>::new(move || {
        if t.is_cancelled() {
            if let (Some(w), Some(i)) = (web_sys::window(), id2.get()) {
                w.clear_interval_with_handle(i);
            }
            return;
        }
        (t.callback)();
        a.with_runtime(|rt| rt.update_if_dirty());
    });
    if let Ok(i) = window
        .set_interval_with_callback_and_timeout_and_arguments_0(tick.as_ref().unchecked_ref(), ms)
    {
        id.set(Some(i));
    }
    tick.forget();
}

/// Jalankan aplikasi di browser. `setup` dipanggil sekali untuk membuat state,
/// dan mengembalikan fungsi render yang dipanggil setiap state berubah.
///
/// Aplikasi dipasang di elemen `#app` bila ada, atau di `<body>`.
pub fn launch<R>(config: Config, setup: impl FnOnce() -> R)
where
    R: FnMut() -> Node + 'static,
{
    let window = web_sys::window().expect("tidak ada window");
    let doc = window.document().expect("tidak ada document");
    doc.set_title(&config.title);
    if !config.css.is_empty() {
        let style = doc.create_element("style").unwrap();
        style.set_text_content(Some(&config.css));
        doc.head().unwrap().append_child(&style).unwrap();
    }

    storage::set_backend(LocalStorage(window.local_storage().ok().flatten()));
    WAKE_FN.with(|f| *f.borrow_mut() = Some(Closure::new(on_wake)));
    task::set_notifier(schedule_wake);

    Function::new_no_args(wire::INTERPRETER_JS)
        .call0(&JsValue::NULL)
        .expect("gagal memuat interpreter");
    let nusa = Reflect::get(&window, &"nusa".into()).unwrap();
    let method = |name: &str| -> Function {
        Reflect::get(&nusa, &name.into())
            .unwrap()
            .dyn_into()
            .unwrap()
    };

    let root: web_sys::Element = match doc.get_element_by_id("app") {
        Some(e) => e,
        None => doc.body().unwrap().into(),
    };
    method("mount").call1(&nusa, &root).unwrap();

    let runtime = Runtime::with_setup(setup);
    let app = Rc::new(App {
        runtime: RefCell::new(runtime),
        apply: method("apply"),
        nusa: nusa.clone(),
    });
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));

    let a = app.clone();
    let send = Closure::<dyn Fn(String)>::new(move |msg: String| {
        if let Some((id, ev)) = wire::decode_event(&msg) {
            a.with_runtime(|rt| rt.dispatch(id, ev));
        }
    });
    Reflect::set(&nusa, &"send".into(), send.as_ref()).unwrap();
    send.forget();

    let a = app.clone();
    timer::set_scheduler(move |t| schedule_interval(&a, t));

    app.with_runtime(|rt| rt.mount());
    method("start").call0(&nusa).unwrap();
    schedule_wake();
}
