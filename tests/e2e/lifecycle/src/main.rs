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

/// Log untuk tests/e2e/desktop-close.py (hanya bila `NUSA_E2E_LOG` diset).
#[cfg(not(target_arch = "wasm32"))]
fn e2e_log(msg: &str) {
    use std::io::Write;
    if let Some(path) = std::env::var_os("NUSA_E2E_LOG") {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{msg}");
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn e2e_log(_msg: &str) {}

fn app() -> impl FnMut() -> Node {
    let ticks = Signal::new(0u32);
    let clicks = Signal::new(0u32);
    let t = ticks.clone();
    interval(20, move || {
        t.update(|n| *n += 1);
        if t.get_untracked() == 20 {
            e2e_log("ticks=20");
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var_os("NUSA_E2E_LOG").is_some() {
        // 20 interval tambahan: desktop harus tetap memakai satu thread timer.
        for _ in 0..20 {
            interval(50, || {});
        }
    }
    let c = clicks.clone();
    // Daftar ber-key berisi komponen (Fase 1): urutan diubah lewat
    // Patch::InsertBefore, state dan node DOM tiap baris harus bertahan.
    let rows = Signal::new(vec![1u32, 2, 3]);
    let mounts = Signal::new(0u32);
    move || {
        let c = c.clone();
        let (r1, r2, r3) = (rows.clone(), rows.clone(), rows.clone());
        let list = ul().id("list").children(rows.get().into_iter().map(|k| {
            let m = mounts.clone();
            component((), move |_| {
                let n = Signal::new(0u32);
                on_mount(move || m.update(|x| *x += 1));
                move || {
                    let n2 = n.clone();
                    li().id(format!("row{k}"))
                        .on_click(move || n2.update(|x| *x += 1))
                        .child(format!("{k}:{}", n.get()))
                        .into()
                }
            })
            .key(k)
        }));
        div()
            .id("lc")
            .child(view! {
                <div>
                    <span id="ticks">{ticks.get()}</span>
                    <button id="btn" on:click={move || c.update(|n| *n += 1)}>{clicks.get()}</button>
                    <a id="bad" href="javascript:alert(1)">"x"</a>
                    <span id="mounts">{mounts.get()}</span>
                    <button id="rev" on:click={move || r1.update(|v| v.reverse())}>"balik"</button>
                    <button id="pre" on:click={move || r2.update(|v| v.insert(0, v.len() as u32 + 1))}>"depan"</button>
                    <button id="mid" on:click={move || r3.update(|v| { if v.len() > 2 { v.remove(v.len() / 2); } })}>"hapus tengah"</button>
                </div>
            })
            .child(list)
            .into()
    }
}
