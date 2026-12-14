# Transcendence Framework 🦀

**A reactive Rust UI framework: one codebase for Web and Desktop.** Formerly known as *Nusa*.

> **Bahasa Indonesia:** [README.id.md](README.id.md).
> **Note on language:** docs, tests, and runtime/CLI messages are in **Indonesian** for the
> 0.1.0 release — that is a deliberate project style choice ([ADR-025](docs/adr/025-language-policy.md));
> an English migration of public error messages is planned for 0.2.0.

> **Naming.** The framework crates are `transcendence`, `transcendence-core`, `transcendence-macros`,
> `transcendence-web`, `transcendence-native`, and `transcendence-cli`; the CLI command is `transcendence`.
> Legacy runtime identifiers (`window.nusa`, `nusa.js`, `NUSA_*`, `[nusa:*]`) are kept as
> *legacy compatibility identifiers*. The `nusa` crate on crates.io is **not** part of this framework.
>
> **Release status.** Crates are not yet published to crates.io. Initial release targets: Web (Chromium) and
> Linux; Windows/macOS beta, Android/iOS experimental. See [docs/distribution.md](docs/distribution.md).

```rust
use transcendence::prelude::*;

fn main() {
    transcendence::launch(Config::new("Counter"), || {
        let count = Signal::new(0);            // setup: runs once
        move || {                              // render: runs on every state change
            let c = count.clone();
            view! {
                <div>
                    <h1>"Value: " {count.get()}</h1>
                    <button on:click={move || c.update(|n| *n += 1)}>"+1"</button>
                </div>
            }
        }
    });
}
```

| Command | Result |
|---|---|
| `cargo run` / `transcendence run` | Native desktop app |
| `transcendence build web` | Website (WebAssembly) in the `dist/` folder |
| `transcendence dev` / `transcendence dev web` | Rebuild on save + hot reload |
| Android/iOS build (see [Mobile](#mobile)) | `.apk` / `.ipa` app |

| Web (WASM in Chromium) | Desktop (Linux, GTK + WebKit) |
|---|---|
| ![web](docs/showcase-web.png) | ![desktop](docs/showcase-desktop.png) |

## Features

* **`view!`**: JSX-like syntax, checked at compile time with error messages that point at the location.
* **Fine-grained reactivity**: `Signal`, `computed`, `effect`, `batch`. Only components that read a changed
  signal re-render (1 of 10,000 rows: ≈0.001 ms).
* **`memo`**: skip rendering and diffing unchanged parts at the root render.
* **Router** with parameters (`/user/:id`), wildcards, query, redirect, guards, nested routes + layouts,
  404, *back*/*forward* on web and desktop, and direct URLs.
* **Async**: `spawn`, `time::sleep`, and a cross-platform `http` client.
* **Persistent storage**: `localStorage` on web, files on desktop/mobile.
* **Device APIs**: clipboard, notifications, geolocation, vibration, open URL, plus `js::eval` for any
  Web API (camera, sensors, audio).
* **Components**: stateless with props (`<Card title="..."/>`) and stateful (`component(..)`) with the
  `on_mount`/`on_cleanup`/`on_unmount` lifecycle.
* **SSR**: render to HTML for static pages/SEO.
* **Live reload** (`transcendence dev`, filesystem notifications), `transcendence doctor`, and debug mode (`NUSA_DEBUG=1`).
* **Safe by default**: text/attributes are always escaped, raw event attributes and `javascript:` URLs are
  rejected (SSR and DOM), `open_url` only allows http/https/mailto.
* **Clear lifecycle**: component-owned tasks and intervals are cancelled automatically on unmount; a web
  app can be `dispose`d.
* **Minimal keyed diff**: moves are computed with LIS and `InsertBefore` (prepend to 10,000 rows: 7 patches,
  not 10,007).

---

## Architecture

```
             ┌──────────────── your application code (Rust) ────────────────┐
             │ Signal → render (view!/memo) → Node tree · async tasks/HTTP  │
             └──────────────────────────────┬───────────────────────────────┘
                                            │
                     transcendence-core::Runtime (diff old vs new tree, router)
                                            │  minimal Patch list + commands
                     ┌──────────────────────┴──────────────────────┐
                     ▼                                             ▼
          transcendence-web (wasm32)                              transcendence-native (wry + tao)
     Rust runs in the browser,                    Rust runs natively; UI is drawn
     patches applied to the DOM,                  by the OS webview:
     HTTP via fetch()                             • Windows  → WebView2
                                                  • macOS/iOS → WKWebView
                                                  • Linux    → WebKitGTK
                                                  • Android  → Android WebView
                                                  HTTP via a Rust client (ureq)
                     └──────────── nusa.js (the same patch interpreter) ───┘
```

| Crate | Contents |
|---|---|
| `transcendence-core` | Dependency-free: `Signal`, virtual nodes, diff, memo, router, async executor, JS bridge, storage, SSR |
| `transcendence-macros` | The `view!` macro |
| `transcendence-web` | Browser renderer (`wasm-bindgen`) |
| `transcendence-native` | Desktop & mobile renderer ([`wry`](https://github.com/tauri-apps/wry)/[`tao`](https://github.com/tauri-apps/tao), same foundation as Tauri) |
| `transcendence` | The crate you depend on; picks a backend automatically per target |
| `transcendence-cli` | The `transcendence` command |

All application logic is always **Rust**. JavaScript is only a small interpreter that applies patches and sends events back.

---

## Quick start

```bash
# Web prerequisites (once)
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130

# Install the CLI from this repo
cargo install --path crates/transcendence-cli

# Create a project (uses the repo the CLI was built from; or --transcendence-path /path/to/repo)
transcendence new my-app
cd my-app

transcendence doctor              # check the toolchain (Rust, wasm-bindgen, WebKitGTK/WebView2, ...)
transcendence dev                 # desktop, rebuilds and reruns on save
transcendence dev web             # web on http://localhost:8080, hot reload
transcendence test                # TestApp tests shipped with the template (no browser)
transcendence build web --release # production build → dist/
```

All commands and their output: [docs/cli.md](docs/cli.md). (The CLI output is Indonesian; see the note above.)

Examples in this repo:

```bash
cargo run -p showcase                    # every feature: router, HTTP, storage, device APIs
cargo run -p todo                        # todo app (builder API)
cargo run -p counter                     # counter + timer
cd examples/showcase && transcendence dev web     # web version
cargo run --release -p transcendence-core --example bench   # diff benchmark
```

Linux desktop prerequisites: `libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libxdo-dev`.
Windows and macOS need nothing extra.

---

## Guide

### `view!`

```rust
view! {
    <div class="card" class:active={active} id="main" data-x={42}>
        <h1>"Hello, " {name} "!"</h1>                          // text in "..." , expressions in {...}
        <input type="text" value={text.get()} on:input={move |v| t.set(v)} />
        <input type="checkbox" checked={done} on:toggle={move |on| ... } />
        <button on:click={move || ...} disabled={!allowed}>"Save"</button>
        <form on:submit={move || ...}>...</form>               // preventDefault happens automatically
        <input on:key={move |key| if key == "Enter" { ... }} />
        <div on:mouseenter={move |e: Event| ...}></div>         // any event
        {list.iter().map(|x| view! { <li key={x.id}>{&x.name}</li> }).collect::<Vec<_>>()}
        {visible.then(|| view! { <p>"Shown when visible"</p> })}
        <Card title="Info" count={3}><p>"content"</p></Card>
    </div>
}
```

* Boolean attributes (`disabled={x}`) appear only when `true`; `Option` appears only when `Some`.
* Multiple root elements produce a `Vec<Node>`.
* The builder API (`div().class("x").child(...)`) stays available and can be mixed in.

### Components

```rust
#[derive(Default)]
struct Card { title: String, count: i32, children: Vec<Node> }

impl Component for Card {
    fn render(self) -> Node {
        view! { <section class="card"><h3>{self.title}</h3>{self.children}</section> }
    }
}
```

A plain function returning a `Node` also works as a component: `{card("title")}`.

#### Stateful components and lifecycle

`component(props, setup)`: `setup` runs **once** per instance, and the returned render function only
re-runs when the signals it reads change.

```rust
fn counter(start: i32) -> ComponentNode {
    component(start, |start| {                     // props: Signal<i32>
        let n = Signal::new(start.get());
        let double = computed({ let n = n.clone(); move || n.get() * 2 });
        on_mount(|| { /* the DOM is mounted */ });
        on_cleanup(|| { /* on unmount */ });
        spawn(async { /* cancelled automatically on unmount */ });
        move || {
            let n2 = n.clone();
            button().child(format!("{} ({})", n.get(), double.get()))
                .on_click(move || n2.update(|x| *x += 1))
                .into()
        }
    })
}
// use: div().child(counter(3)) or in lists: counter(k).key(k)
```

`effect(f)` runs `f` whenever a signal it reads changes; `batch(f)` defers effects until `f` finishes;
`untrack(f)` reads without subscribing. Details: [ADR-011](docs/adr/011-fine-grained-reactivity.md).

### State

```rust
let name = Signal::new(String::from("Alice"));
name.get();                   // read (clone)
name.with(|s| s.len());       // read without cloning
name.set("Bob".into());       // replace → renders that read `name` re-run
name.update(|s| s.push('!')); // mutate in place → same
let copy = name.clone();      // share the same state (for closures)
```

### Performance: `memo` and `key`

Every signal change re-runs the renders that read it, and Nusa sends only the difference. For large lists
the fastest path is a component per row (`component(..).key(k)`) with a signal per row. At the root render
without components, wrap items in `memo` so unchanged items are **not re-rendered or re-diffed** at all:

```rust
ul().children(items.iter().map(|it| {
    let it2 = it.clone();
    memo(it, move || view! { <li>{&it2.name}</li> }).key(it.id)   // deps = it
}))
```

Put every value used inside into `deps` (the first argument; it must be `Hash`). Give dynamic list items a
`key` so elements are moved instead of recreated.

Result of `cargo run --release -p transcendence-core --example bench` (10,000 rows, changing 1 row; median
of 40 iterations; range across the CI runner and a local sandbox; protocol in
[docs/benchmark.md](docs/benchmark.md), baseline in [docs/benchmark-baseline.md](docs/benchmark-baseline.md)):

| | Time per update |
|---|---|
| Root render, without memo | 14.5–21.0 ms |
| Root render, with memo | 2.5–4.4 ms |
| Component per row | ≈0.001 ms |

These numbers measure the Rust side (render + diff + patch serialization), not browser DOM time.

### Router

```rust
let page = Router::new()
    .route("/", |_| home())
    .route("/user/:id", |p| profile(p.get("id")))
    .route("/files/*", |p| files(p.get("*")))
    .fallback(|| view! { <p>"404"</p> });

view! {
    <div>
        <nav>{link("/", "Home")} {link("/user/7", "Profile")}</nav>   // `active` class automatic
        {page.view()}
    </div>
}
// From code: navigate("/user/7");   Active path: transcendence::router::current()
```

Redirects, guarded access, and sub-pages:

```rust
Router::new()
    .redirect("/profile", "/user/1")                       // replace: not pushed to history
    .guard("/admin/*", |_| if logged_in() { Ok(()) } else { Err("/login".into()) })
    .nest("/admin", Router::new()
        .route("/", |_| dashboard())
        .route("/user/:uid", |p| admin_user(p.get("uid")))
        .layout(|content| view! { <main>{content}</main> }))
    .view();

navigate(&router::url("/search", &[("q", "coffee")]));
router::query().get("q");                                // Some("coffee"), already decoded
router::back(); router::forward(); router::replace("/x");
```

On the web, routes live in the URL (`#/user/7`), so the browser *back* button and direct links work. On
desktop, the *back*/*forward* history is kept in webview memory. Routes are always canonical (`/a/` →
`/a`, spaces → `%20`); `Params::get` and `query()` return decoded values (ADR-015).

### Testing apps without a browser

```rust
use transcendence::testing::TestApp;

let app = TestApp::new(app);            // the same setup fn as transcendence::launch
app.click("#add")?;                     // events bubble like in the DOM
app.input("#name", "Alice")?;
assert_eq!(app.text("#greeting").as_deref(), Some("Hello, Alice"));
app.navigate("/user/7"); app.back();
app.on_eval(|code| Ok("42".into()));   // answers for transcendence::js::eval
app.assert_text("ul.list > li.active", "Alice");  // fails with message + HTML
app.advance(1000);                     // run due intervals (fake clock)
```

`TestApp` uses an in-memory DOM renderer that satisfies the same renderer contract as web and desktop
(ADR-005). CSS, layout, and browser-specific behavior still need E2E tests. Full guide:
[docs/testing.md](docs/testing.md).

### Async and HTTP

```rust
spawn(async move {
    loading.set(true);
    match transcendence::http::get("https://api.example.com/data").await {
        Ok(r) if r.ok() => data.set(r.body),
        Ok(r) => error.set(format!("HTTP {}", r.status)),
        Err(e) if e.is_timeout() => error.set("The server did not respond".into()),
        Err(e) => error.set(e.to_string()),
    }
    loading.set(false);
});

transcendence::time::sleep(500).await;
transcendence::http::post_json(url, r#"{"name":"Alice"}"#).await;
transcendence::http::send(
    Request::new("PUT", url)
        .header("Authorization", "Bearer ...")
        .body("...")
        .timeout(Duration::from_secs(5))      // default 30 s
        .max_response_bytes(1024 * 1024),     // default 10 MiB
).await;
```

Tasks run on the UI thread, so they may hold `Signal`s. State changes inside them update the screen
automatically. On the web, cross-origin requests are subject to browser CORS rules.

HTTP failures are `transcendence::http::Error` values with `kind`: `InvalidRequest` (e.g. a non-http(s)
scheme), `Timeout`, `Canceled`, `TooLarge`, `Network`, `Decode`, `Unsupported`. Cancelled tasks
(component unmounted) also cancel their requests: on the web via `AbortController`, on desktop at the
next checkpoint. Long-running tasks that block the UI thread are reported by diagnostics; break long loops
with `task::yield_now().await`, and inspect hung tasks with `task::snapshot()`.

### Persistent storage

```rust
transcendence::storage::set("theme", "dark")?;      // Result<(), StorageError>
let theme = transcendence::storage::get("theme");     // Option<String>
transcendence::storage::remove("theme")?;
```

If a write fails (full disk, browser quota, permissions), `set` returns an error and the previous value
stays in effect. On desktop/mobile, files are written atomically (temp file + `fsync` + rename). A corrupt
file is copied to `storage.tsv.corrupt-<time>` before it is overwritten. A file that exists but cannot be
read switches storage to read-only (`StorageErrorKind::Unavailable`) so its content is not lost.

Location: `localStorage` (web), or `<data folder>/<app_id>/storage.tsv` on desktop/mobile. Set `app_id` via
`Config::new("...").app_id("com.example.app")` (`[A-Za-z0-9_-]` segments separated by dots; validated at
startup), and override the data folder with `NUSA_DATA_DIR`.

### Device APIs

```rust
use transcendence::device;
device::platform();                              // "web" | "windows" | "macos" | "linux" | "android" | "ios"
device::open_url("https://rust-lang.org")?;    // only http, https, mailto
device::clipboard_write("text").await?;
device::clipboard_read().await?;
device::notify("Title", "Body").await?;
let (lat, lon) = device::geolocation().await?;
device::vibrate(200).await?;

// Support and permissions are checked at runtime (ADR-008):
use transcendence::device::{Capability, DeviceErrorKind, Permission};
if device::capabilities().await.supports(Capability::Geolocation) {
    match device::geolocation().await {
        Ok((lat, lon)) => {}
        Err(e) if e.kind == DeviceErrorKind::PermissionDenied => {}  // or Unsupported / Platform
        Err(_) => {}
    }
}
let perm = device::permission(Capability::Notifications).await;  // Ok(Granted | Denied | Prompt | Unsupported)

// Other Web APIs (camera, sensors, audio, ...) via the JS bridge:
let width = transcendence::js::eval("return window.innerWidth").await?;
let camera = transcendence::js::eval("const s = await navigator.mediaDevices.getUserMedia({video:true}); return s.id").await;
```

Use `transcendence::js::quote(text)` to safely embed a Rust string into JS code.

### Timers

```rust
let clock = interval(1000, move || seconds.update(|n| *n += 1));   // call inside setup
// clock.cancel();  to stop it

let task = spawn(async move { /* ... */ });
task.abort();   // cancel; task.status() → Pending/Completed/Aborted/Panicked
```

When the window closes (desktop) or `AppHandle::dispose()` is called (web), all tasks and intervals are
cancelled. On desktop every interval is served by a single scheduler thread; ticks missed while the UI is
busy are coalesced, not queued up.

### Server-side rendering

```rust
let html = transcendence::ssr::render_page("Home", CSS, &page());
let strict = transcendence::ssr::try_render_to_string(&page())?;   // errors on rejected tags/attributes
```

`render_to_string` drops dangerous tags/attributes (with a warning); `try_render_to_string` rejects them.
Static HTML only (no hydration).

### Web: mounting and unmounting an app

```rust
let app = transcendence::backend::mount(config, setup)?;   // Result<AppHandle, WebError>
app.dispose();                                     // detach DOM, listeners, tasks, intervals
```

### Debug

`NUSA_DEBUG=1 cargo run` prints every event from the webview, shows JavaScript errors in the terminal, and
saves the generated page to a temp folder. In debug builds, webview devtools are also enabled
(right-click → Inspect).

### Security model

Text and attributes are escaped by default; raw event attributes, `javascript:` URLs, and risky tags are
rejected by the same policy in SSR and DOM. External resources in the served page are **default-deny** by
CSP (same-origin only); trusted code evaluation is exposed via `js::eval`, and a stricter CSP story is
planned — the honest, current wording is [docs/csp.md](docs/csp.md) (the framework does **not** claim to
run without `unsafe-inline`/`unsafe-eval` today). The dev server only accepts loopback `Host` headers and
caps active connections. WebView origin (TOFU) is verified dynamically on Linux (WebKitGTK); Windows/macOS
verification is pending — see [docs/known-issues.md](docs/known-issues.md).

---

## Mobile

`transcendence-native` uses `tao` + `wry`, which support Android and iOS. The mobile toolchain is easiest
to set up with [`cargo-mobile2`](https://github.com/tauri-apps/cargo-mobile2):

```bash
cargo install --git https://github.com/tauri-apps/cargo-mobile2
cargo mobile init        # pick the "wry" template
```

Add `tao` and `wry` (same versions as `transcendence-native`) as direct dependencies, because their
Android binding macros refer to those crates. Then replace the template's `src/lib.rs` app function with a
call into Nusa.

> ⚠️ The mobile steps below follow the wry/tao documentation but are **untested** until an APK/IPA exists.

```rust
use transcendence::prelude::*;

#[cfg(target_os = "android")]
fn init() {
    // package & library names match your project
    tao::android_binding!(com_example, my_app, WryActivity, wry::android_setup, _start_app);
    wry::android_binding!(com_example, my_app);
}

pub fn start_app() {
    // On Android, app_id must equal the package name (used for the data folder).
    transcendence::launch(Config::new("MyApp").app_id("com.example.myapp"), || { /* ... */ });
}
```

```bash
cargo android run      # needs the Android SDK + NDK
cargo apple open       # needs macOS + Xcode
```

---

## Testing status

| Area | Status |
|---|---|
| Core | ✅ 304 tests in the workspace (including doc-tests): router (normalization, encoding, redirect/guard/nested, history), renderer contract via `TestApp` (selectors, assertions, fake interval clock, per-component cleanup), device capabilities, reactive graph (computed, effect, batch, diamond), lifecycle and cleanup order, task/interval cancellation on unmount, executor fairness (poll budget), HTTP validation and IPC messages, route/command/timer isolation per runtime, duplicate keys, NodeId reuse, patch ordering, keyed diff LIS with optimal move counts, thousands of random list operations checked against a fake DOM, security policy, SSR, property tests (component keyed diff vs reference DOM, LIS optimality, wire protocol accept/never-panic, SSR anti-escapage) and structural memory-leak tests |
| `view!` | ✅ 4 tests + 5 span diagnostics tests + 12 compile-fail cases (`trybuild`); grammar in [docs/view-macro.md](docs/view-macro.md) |
| Web (WASM) | ✅ Chromium E2E (`tests/e2e/web.mjs`): storage after reload, router + back/forward + redirect (replace) + direct URL + 404, capabilities (granted/denied/unavailable), wall-clock diagnostics tolerant to system clock changes, async HTTP, HTTP timeout/size limit/abort, `localStorage` quota, mount → dispose → remount, keyed component lists reordered (`ib` op), `transcendence new` project served via `transcendence serve` and hot reloaded by `transcendence dev web` |
| Desktop Linux | ✅ Executed: storage, router (back/forward history identical to web), HTTP, JS bridge; 21 intervals on one timer thread; navigation/iframe/popup to foreign URLs blocked and external links handed to `open_url`; window close → clean process exit (`tests/e2e/desktop-close.py`) |
| CLI | ✅ 26 tests: strict arguments (exit code 2), Cargo.toml/Cargo.lock/`cargo metadata` parsed correctly, `wasm-bindgen` matching, `doctor`, templates, notify and polling watchers (Linux, Windows, macOS), MIME, `serve` path confinement (including symlinks); CI runs `transcendence doctor` and `transcendence new` → `transcendence test` → `transcendence build web` |
| Windows | ✅ Full `cargo check` passes, including HTTPS (not yet executed) |
| Android | ⚠️ Experimental. Compile contract green (CI job "Mobile contract", Android ×3 targets, HTTP feature included); a real consumer app (MiraiMirror) built a working APK with this framework — CI artifact audited and independently reproduced (see below); device install → launch → runtime chain still pending |
| macOS / iOS | ⚠️ Experimental. Needs the Apple SDK; iOS compile contract green on a macOS CI runner; no runtime verification yet |
| Notifications, geolocation, vibration | ⚠️ Capabilities, permissions, geolocation, vibration tested in Chromium; desktop/mobile notifications and webviews not yet tested automatically |
| Fuzzing | ✅ Weekly scheduled libFuzzer job (`fuzz/`, 3 targets); first runs may still be pending — `workflow_dispatch` available |

### Mobile APK evidence (2026-12-14)

A real consumer app — **MiraiMirror** ([karakter-ku](https://github.com/hlwone999-cmd/karakter-ku)) —
was built on this framework and its APK was audited end to end: the CI artifact was compared
file-by-file against an independent sandbox build following the same CI steps.

* **CI APK valid:** clean manifest (`INTERNET` permission only, no cleartext traffic), APK Signature
  Scheme v2 verified, 905 ZIP entries; the UI ships inside the Rust runtime (no loose `assets/`).
* **Reproducible equivalence:** all 4 dex files identical byte-for-byte and all 181 dynamic symbols of
  `libmiraimirror.so` identical (zero diff) between the CI artifact and the independent build.
* **Framework traces embedded:** `wry 0.58.2`, `tao 0.38.0`, `transcendence-core` source paths, 21
  `Java_…_Rust_*` JNI bridge symbols.
* **Findings to upstream:** the consumer CI's NDK pin is ineffective (the runner's pre-installed NDK
  wins), and debug certificates differ per build — a release keystore is required before distribution.
* Platform status stays Experimental (D2/ADR-019): device install → launch → runtime validation is
  still pending.

## Limitations

* Fine-grained reactivity applies per component. A root render not split into components still re-renders
  its whole tree when a signal it reads changes.
* `view!` has no tag syntax yet for stateful components; insert them as expressions `{counter(3)}`.
* On desktop/mobile, routes are not stored in the URL (history is in memory and lost when the app closes),
  and the physical Android *back* button is not wired to the router yet.
* Web: one app per page (`window.nusa` global).
* `open_url` is not supported on mobile yet.
* Live reload reloads the app, so in-memory state is lost (`storage` state persists).
* WebView origin protection (navigation/IPC) is verified on Linux (WebKitGTK) only; on Windows and macOS
  it is build-tested only.
* `Signal` is UI-thread only (`!Send`). Heavy work on other threads sends results back via `task::oneshot`.

Full list: [docs/known-issues.md](docs/known-issues.md). Stability of each API: [docs/api-status.md](docs/api-status.md).
Changes: [CHANGELOG.md](CHANGELOG.md) and the [migration guide](docs/migration.md). Design decisions: [docs/adr](docs/adr/README.md).

## Repository layout

```
crates/
  transcendence-core/     dependency-free core (+ src/js/nusa.js, examples/bench.rs)
  transcendence-macros/   the view! macro
  transcendence-web/      browser renderer
  transcendence-native/   desktop & mobile renderer
  transcendence/ the facade crate (+ tests/view.rs)
  transcendence-cli/      the `transcendence` CLI
examples/
  showcase/      router, HTTP, storage, device APIs, view!
  todo/          todo app (builder API)
  counter/       counter + timer
tests/e2e/       browser tests (web.mjs), window-close test (desktop-close.py), lifecycle fixtures
docs/            ADRs, CLI, testing, view! grammar, benchmark, audit baseline, API status, migration, known issues
```

## License

Copyright (c) 2026 Femas Syahrul Khusnaini

Licensed under either of

* Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
* MIT License ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this project by you, as defined in the Apache-2.0 license,
shall be dual licensed as above, without any additional terms or conditions.
