//! Fixture untuk tests/e2e/web.mjs: aplikasi dengan interval dan task yang
//! bisa di-dispose dan dipasang ulang dari JavaScript lewat
//! `window.__nusaDispose()` / `window.__nusaMount()`. Di desktop: aplikasi biasa
//! untuk uji penutupan jendela.

use transcendence::prelude::*;

#[cfg(target_arch = "wasm32")]
fn main() {
    use std::cell::RefCell;
    use wasm_bindgen::prelude::*;

    thread_local! {
        static HANDLE: RefCell<Option<transcendence::backend::AppHandle>> = const { RefCell::new(None) };
    }

    fn start() -> String {
        let r = transcendence::backend::mount(Config::new("Lifecycle"), app);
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
    transcendence::launch(Config::new("Nusa Lifecycle").size(320.0, 200.0), app);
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

/// Panel uji HTTP (Fase 2): hasil ditulis ke #h-result sebagai `ok:<status>`
/// atau nama `ErrorKind`.
fn http_panel(result: Signal<String>, hanging: Signal<bool>) -> Node {
    use std::time::Duration;
    let run = |id: &str, req: transcendence::http::Request| {
        let r = result.clone();
        button()
            .id(id)
            .on_click(move || {
                let (r, req) = (r.clone(), req.clone());
                r.set("…".into());
                spawn(async move {
                    r.set(match transcendence::http::send(req).await {
                        Ok(resp) => format!("ok:{}", resp.status),
                        Err(e) => format!("{:?}", e.kind),
                    });
                });
            })
            .child(id.to_string())
    };
    use transcendence::http::Request;
    let (h1, h2) = (hanging.clone(), hanging.clone());
    div()
        .child(span().id("h-result").child(result.get()))
        .child({
            // Fase 2: kuota localStorage → StorageErrorKind::Quota, data lama utuh.
            let r = result.clone();
            button()
                .id("s-quota")
                .on_click(move || {
                    let big = "x".repeat(12 * 1024 * 1024);
                    let res = transcendence::storage::set("e2e-big", &big);
                    let small = transcendence::storage::set("e2e-kecil", "ok");
                    r.set(format!(
                        "{}|{}|{}",
                        match res {
                            Ok(()) => "Ok".to_string(),
                            Err(e) => format!("{:?}", e.kind),
                        },
                        transcendence::storage::get("e2e-big").is_some(),
                        small.is_ok()
                    ));
                })
                .child("s-quota")
        })
        .child({
            let r = result.clone();
            button()
                .id("h-reset")
                .on_click(move || r.set(String::new()))
                .child("reset")
        })
        .child(run("h-ok", Request::new("GET", "data.json")))
        .child(run(
            "h-timeout",
            Request::new("GET", "slow").timeout(Duration::from_millis(150)),
        ))
        .child(run(
            "h-big",
            Request::new("GET", "big").max_response_bytes(1024),
        ))
        .child(run(
            "h-chunk",
            Request::new("GET", "big-chunked").max_response_bytes(1024),
        ))
        .child(run("h-bad", Request::new("GET", "file:///etc/passwd")))
        .child(
            button()
                .id("h-hang-show")
                .on_click(move || h1.set(true))
                .child("hang"),
        )
        .child(
            button()
                .id("h-hang-hide")
                .on_click(move || h2.set(false))
                .child("stop"),
        )
        .child(if hanging.get() {
            // Komponen yang menjalankan request tanpa akhir; unmount → abort.
            component((), |_| {
                spawn(async {
                    let _ = transcendence::http::get("hang").await;
                });
                || span().id("h-hanging").child("menunggu").into()
            })
            .into()
        } else {
            text("")
        })
        .into()
}

/// Panel uji router (Fase 3): query, encoding, redirect (replace), back/forward.
fn router_panel() -> Node {
    use transcendence::router::{self, url, Router};
    div()
        .child(
            span().id("r-view").child(
                Router::new()
                    .route("/r/:x", |p| {
                        text(format!(
                            "r:{}:{}",
                            p.get("x"),
                            router::query().get("q").unwrap_or("-")
                        ))
                    })
                    .redirect("/lama", "/r/baru")
                    .fallback(|| text("root"))
                    .view(),
            ),
        )
        .child(
            button()
                .id("r-a")
                .on_click(|| router::navigate(&url("/r/satu dua", &[("q", "a b")])))
                .child("r-a"),
        )
        .child(
            button()
                .id("r-b")
                .on_click(|| router::navigate("/lama"))
                .child("r-b"),
        )
        .child(button().id("r-back").on_click(router::back).child("back"))
        .child(button().id("r-fwd").on_click(router::forward).child("fwd"))
        .into()
}

/// Panel uji capability (Fase 3, ADR-008): dukungan, status izin, dan jenis
/// error yang eksplisit. Hasil: `caps|perm|geo|vib` di `#d-out`.
fn device_panel(out: Signal<String>) -> Node {
    use transcendence::device::{self, Capability, DeviceError};
    let o = out.clone();
    let kind = |e: DeviceError| format!("{:?}", e.kind);
    div()
        .child(
            button()
                .id("d-run")
                .on_click(move || {
                    let o = o.clone();
                    o.set("…".into());
                    spawn(async move {
                        let caps = device::capabilities().await;
                        let caps: Vec<String> =
                            caps.supported().iter().map(|c| format!("{c:?}")).collect();
                        let perm = device::permission(Capability::Geolocation).await;
                        let geo = match device::geolocation().await {
                            Ok((a, b)) => format!("{a},{b}"),
                            Err(e) => kind(e),
                        };
                        let vib = match device::vibrate(10).await {
                            Ok(()) => "ok".to_string(),
                            Err(e) => kind(e),
                        };
                        o.set(format!("{}|{perm:?}|{geo}|{vib}", caps.join(",")));
                    });
                })
                .child("device"),
        )
        // W4 (5C, D4/ADR-004): tombol panic untuk probe WASM — panic di
        // handler harus menghasilkan pesan fail-fast, bukan zombie.
        .child(
            button()
                .id("d-panic")
                .on_click(|| panic!("panic-deliberate-probe"))
                .child("panic"),
        )
        .child(span().id("d-out").child(out.get()))
        .into()
}

#[cfg(not(target_arch = "wasm32"))]
const ROUTER_PROBE: &str = r##"
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const view = () => document.querySelector("#r-view").textContent;
const out = [view()];
for (const id of ["r-a", "r-b", "r-back", "r-fwd", "r-back", "r-back"]) {
  document.querySelector("#" + id).click();
  await wait(150);
  out.push(view());
}
return out.join("|");
"##;

#[cfg(not(target_arch = "wasm32"))]
const IPC_PROBE: &str = r#"
const base = "http://127.0.0.1:PORT";
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const before = location.href;
try { location.href = base + "/nav"; } catch (e) {}
await wait(700);
const nav = location.href;
const f = document.createElement("iframe");
f.src = base + "/frame";
document.body.appendChild(f);
await wait(700);
let frame;
try { frame = f.contentWindow.location.href; } catch (e) { frame = "lintas-asal"; }
f.remove();
const popup = window.open(base + "/popup");
const a = document.createElement("a");
a.href = "https://contoh.invalid/tautan?a=1&b=2";
a.textContent = "x";
document.body.appendChild(a);
a.click();
a.remove();
await wait(300);
return [before, nav, frame, popup === null ? "popup-null" : "popup-ada", location.href].join("|");
"#;

/// Probe W1 (gerbang IPC, U6): kirim 9 payload IPC rusak/oversize dari halaman
/// yang sungguhan lewat `window.ipc.postMessage` — JSON terpotong, field tidak
/// lengkap, id tidak valid, skema terlarang, kontrol biner, dan > 1 MiB.
/// Tidak satu pun boleh hilang diam-diam: 7 ditolak decoder wire
/// (`Incoming::Rejected`, dicatat native dengan hitungan `[ipc] payload
/// ditolak #N`), `open javascript:` ditolak kebijakan `open_url`, dan
/// `js-error {{` dilaporkan sebagai error JavaScript; tanpa panic, aplikasi
/// tetap hidup (tests/e2e/ipc-malformed.py menunggu semua jejak sebelum
/// menutup aplikasi).
#[cfg(not(target_arch = "wasm32"))]
const IPC_MALFORMED_PROBE: &str = r#"
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const payloads = [
  "",
  "{",
  "0\u{1f}click\u{1f}0\u{1f}",
  "x\u{1f}click\u{1f}0\u{1f}k\u{1f}v",
  "99999999999\u{1f}click\u{1f}0\u{1f}k\u{1f}v",
  "0\u{1f}open\u{1f}0\u{1f}k\u{1f}javascript:alert(1)",
  "0\u{1f}js-error\u{1f}0\u{1f}k\u{1f}{{",
  "\u0000\u0001\u0002biner",
  "x".repeat(2 * 1024 * 1024),
];
let sent = 0;
for (const p of payloads) {
  try { window.ipc.postMessage(p); sent++; } catch (e) {}
  await wait(80);
}
return "sent:" + sent + "/" + payloads.length;
"#;

fn app() -> impl FnMut() -> Node {
    let http_result = Signal::new(String::new());
    let hanging = Signal::new(false);
    let device_out = Signal::new(String::new());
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
        // Fase 2 (ADR-014): webview tidak boleh berpindah ke URL lain, memuat
        // iframe asing, atau membuka jendela baru; tautan eksternal diteruskan
        // ke open_url.
        if let Some(port) = std::env::var_os("NUSA_E2E_PROBE_PORT") {
            let port = port.to_string_lossy().into_owned();
            on_mount(move || {
                let code = IPC_PROBE.replace("PORT", &port);
                spawn(async move {
                    let r = transcendence::js::eval(ROUTER_PROBE).await;
                    e2e_log(&format!(
                        "router={}",
                        r.unwrap_or_else(|e| format!("err:{e}"))
                    ));
                    let r = transcendence::js::eval(&code).await;
                    e2e_log(&format!(
                        "probe={}",
                        r.unwrap_or_else(|e| format!("err:{e}"))
                    ));
                });
            });
        }
        // W1 (gerbang 5D, R8/U6): skenario storage persisten & IPC malformed,
        // dipilih lewat `NUSA_E2E_SCENARIO` (tests/e2e/storage-restart.py dan
        // tests/e2e/ipc-malformed.py); hasilnya ditulis ke log E2E.
        match std::env::var("NUSA_E2E_SCENARIO").as_deref() {
            Ok("storage-write") => on_mount(|| {
                let v = format!("persist-{}", std::process::id());
                match transcendence::storage::set("e2e-gate", &v) {
                    Ok(()) => e2e_log(&format!("e2e:storage=written value={v}")),
                    Err(e) => e2e_log(&format!("e2e:storage=write-err {:?}", e.kind)),
                }
            }),
            Ok("storage-read") => on_mount(|| {
                let v = transcendence::storage::get("e2e-gate");
                e2e_log(&format!(
                    "e2e:storage=read value={}",
                    v.unwrap_or_else(|| "missing".to_string())
                ));
            }),
            Ok("ipc-malformed") => on_mount(|| {
                spawn(async {
                    let r = transcendence::js::eval(IPC_MALFORMED_PROBE).await;
                    // Setelah semua payload rusak/oversize ditolak, aplikasi
                    // harus tetap hidup dan tetap bisa ditutup normal.
                    e2e_log(&format!(
                        "e2e:ipc=alive result={}",
                        r.unwrap_or_else(|e| format!("err:{e}"))
                    ));
                });
            }),
            // W4 (5C, D4/ADR-004): panic di callback interval → fail-fast.
            // Tick ke-3 panik: diagnostik terstruktur → dispose → exit 1
            // (bukan 101 tanpa dispose) — tests/e2e/panic-policy.py.
            Ok("panic") => on_mount(|| {
                e2e_log("e2e:panic=armed");
                let tick = std::rc::Rc::new(std::cell::Cell::new(0u32));
                let t = tick.clone();
                interval(120, move || {
                    let n = t.get() + 1;
                    t.set(n);
                    if n >= 3 {
                        panic!("panic-deliberate-probe");
                    }
                });
            }),
            _ => {}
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
            .child(http_panel(http_result.clone(), hanging.clone()))
            .child(router_panel())
            .child(device_panel(device_out.clone()))
            .into()
    }
}
