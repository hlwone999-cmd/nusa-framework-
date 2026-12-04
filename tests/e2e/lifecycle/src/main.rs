//! Fixture untuk tests/e2e/web.mjs: aplikasi dengan interval dan task yang
//! bisa di-dispose dan dipasang ulang dari JavaScript lewat
//! `window.__nusaDispose()` / `window.__nusaMount()`. Di desktop: aplikasi biasa
//! untuk uji penutupan jendela.

use nusa::prelude::*;

#[cfg(target_arch = "wasm32")]
fn main() {
    use std::cell::RefCell;
    use wasm_bindgen::prelude::*;

    thread_local! {
        static HANDLE: RefCell<Option<nusa::backend::AppHandle>> = const { RefCell::new(None) };
    }

    fn start() -> String {
        let r = nusa::backend::mount(Config::new("Lifecycle"), app);
        match r {
            Ok(h) => {
                HANDLE.with(|x| *x.borrow_mut() = Some(h));
                "ok".into()
            }
            Err(e) => e.to_string(),
        }
    }

    let window: JsValue = js_sys::global().into();
    let set = |name: &str, f: Closure<dyn Fn() -> String>| {
        let _ = js_sys::Reflect::set(&window, &name.into(), f.as_ref());
        f.forget(); // fixture: hidup selama halaman
    };
    set("__nusaMount", Closure::new(start));
    set(
        "__nusaDispose",
        Closure::new(|| match HANDLE.with(|x| x.borrow_mut().take()) {
            Some(h) => {
                h.dispose();
                "ok".into()
            }
            None => "tidak terpasang".into(),
        }),
    );
    let first = start();
    assert_eq!(first, "ok");
}

/// Desktop: dipakai tests/e2e/desktop-close.py (tutup jendela → proses keluar).
#[cfg(not(target_arch = "wasm32"))]
fn main() {
    nusa::launch(Config::new("Nusa Lifecycle").size(320.0, 200.0), app);
}

fn app() -> impl FnMut() -> Node {
    let ticks = Signal::new(0u32);
    let clicks = Signal::new(0u32);
    let t = ticks.clone();
    interval(20, move || t.update(|n| *n += 1));
    let c = clicks.clone();
    move || {
        let c = c.clone();
        view! {
            <div id="lc">
                <span id="ticks">{ticks.get()}</span>
                <button id="btn" on:click={move || c.update(|n| *n += 1)}>{clicks.get()}</button>
                <a id="bad" href="javascript:alert(1)">"x"</a>
            </div>
        }
    }
}
