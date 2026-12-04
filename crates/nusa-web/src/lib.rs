//! Renderer web Nusa: aplikasi dikompilasi ke WebAssembly dan berjalan di browser.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Function, Reflect, JSON};
use nusa_core::{take_intervals, wire, Config, Node, Runtime};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

struct App {
    runtime: RefCell<Runtime>,
    apply: Function,
    nusa: JsValue,
}

impl App {
    fn apply(&self, patches: Vec<nusa_core::Patch>) {
        if patches.is_empty() {
            return;
        }
        let json = wire::patches_to_json(&patches);
        let arr = JSON::parse(&json).expect("patch JSON tidak valid");
        self.apply.call1(&self.nusa, &arr).expect("gagal menerapkan patch");
    }

    fn with_runtime(&self, f: impl FnOnce(&mut Runtime) -> Vec<nusa_core::Patch>) {
        // Lepas pinjaman sebelum patch diterapkan, agar event yang dipicu
        // secara sinkron oleh DOM tidak bertabrakan.
        let patches = match self.runtime.try_borrow_mut() {
            Ok(mut rt) => f(&mut rt),
            Err(_) => return,
        };
        self.apply(patches);
    }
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

    Function::new_no_args(wire::INTERPRETER_JS)
        .call0(&JsValue::NULL)
        .expect("gagal memuat interpreter");
    let nusa = Reflect::get(&window, &"nusa".into()).unwrap();
    let method = |name: &str| -> Function {
        Reflect::get(&nusa, &name.into()).unwrap().dyn_into().unwrap()
    };

    let root: web_sys::Element = match doc.get_element_by_id("app") {
        Some(e) => e,
        None => doc.body().unwrap().into(),
    };
    method("mount").call1(&nusa, &root).unwrap();

    let render = setup();
    let timers = take_intervals();
    let app = Rc::new(App {
        runtime: RefCell::new(Runtime::new(render)),
        apply: method("apply"),
        nusa: nusa.clone(),
    });

    let a = app.clone();
    let send = Closure::<dyn Fn(String)>::new(move |msg: String| {
        if let Some((id, ev)) = wire::decode_event(&msg) {
            a.with_runtime(|rt| rt.dispatch(id, ev));
        }
    });
    Reflect::set(&nusa, &"send".into(), send.as_ref()).unwrap();
    send.forget();

    for (ms, f) in timers {
        let a = app.clone();
        let tick = Closure::<dyn Fn()>::new(move || {
            f();
            a.with_runtime(|rt| rt.update_if_dirty());
        });
        window
            .set_interval_with_callback_and_timeout_and_arguments_0(
                tick.as_ref().unchecked_ref(),
                ms as i32,
            )
            .unwrap();
        tick.forget();
    }

    app.with_runtime(|rt| rt.mount());
}
