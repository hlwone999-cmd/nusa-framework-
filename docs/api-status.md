# Status API (ADR-010)

* **Stable** — tidak berubah tanpa catatan migrasi dan kenaikan versi mayor setelah 1.0.
* **Experimental** — boleh berubah di rilis minor; akan dicatat di CHANGELOG.
* **Internal** — `pub` hanya agar renderer bisa memakainya; jangan dipakai aplikasi.

| API | Status | Catatan |
|---|---|---|
| `transcendence::launch`, `Config` (`new`, `size`, `css`, `app_id`, `validate`) | Stable | |
| `Config::resource_policy`, `Config::allow_origin`, `ResourcePolicy`, `ResourceKind` | Stable (additive, Phase 2) | Field `Config::resource_policy` baru; `Config::new` tetap |
| `Signal` (`new`, `get`, `set`, `update`, `with`, `try_set`, `try_update`) | Stable | `get`/`with` kini melacak dependensi (ADR-011) |
| `Signal::{with_untracked, get_untracked}`, `untrack` | Experimental | Fase 1 |
| `Signal::subscriber_count`, `Computed::subscriber_count` | Experimental | untuk diagnosa/tes |
| `computed`, `Computed` (`get`, `with`, `is_disposed`), `effect`, `EffectHandle`, `batch` | Experimental | Fase 1 (ADR-011); computed beku setelah owner di-dispose |
| `component`, `ComponentNode`, `Node::Component` | Experimental | Fase 1 (ADR-011) |
| `on_mount`, `on_cleanup`, `on_unmount` | Experimental | Fase 1 (ADR-011) |
| `memo`, `Memo`, `.key(..)` | Stable | |
| `view!` | Stable | sintaks dasar; atribut baru boleh ditambah |
| Builder elemen (`div()`, `.attr`, `.child`, `.on_click`, …), `Node`, `Element`, `Event` | Stable | |
| `Component` (trait) + props | Experimental | komponen tanpa state; untuk state/lifecycle pakai `component(..)` |
| `spawn`, `TaskHandle`, `TaskStatus` | Stable | |
| `TaskHandle::id`, `task::{yield_now, snapshot, TaskInfo, POLL_BUDGET, SLOW_POLL_MS}` | Experimental | Fase 2 (ADR-013) |
| `clock::{now_ms, set_clock}` | Experimental | milidetik, monoton per thread; web memakai `performance.now()` |
| `interval`, `IntervalHandle` | Stable | |
| `task::oneshot`, `Canceled` | Experimental | `send` membuang nilai bila penerima sudah di-drop |
| `task::{CancelToken, CancelGuard}` | Experimental | pembatalan ke thread pekerja (ADR-004) |
| `router::{Router, link, navigate, current, Params}` | Experimental | route per runtime (Fase 1); `Params` ter-*decode* (Fase 3) |
| `router::{normalize, url, percent_encode, percent_decode, Query, Location, path, query, location, replace, back, forward}`, `Router::{redirect, nest, guard, layout}` | Experimental | Fase 3 (ADR-015) |
| `http::{Request, Response}`, `transcendence::http::{get, post_json, send}` | Experimental | Fase 2: error `http::Error`, timeout & batas body (ADR-013) |
| `http::{Error, ErrorKind, DEFAULT_TIMEOUT, DEFAULT_MAX_RESPONSE_BYTES}` | Experimental | Fase 2 |
| `http::{too_large, timed_out}` | Internal | pesan error seragam untuk renderer |
| `storage::{get, set, remove}`, `StorageError` | Stable | |
| `storage::Backend`, `set_backend` | Experimental | |
| `ssr::{render_to_string, try_render_to_string, render_page}` | Stable | HTML statis saja (ADR-006) |
| `ssr::{Page, TrustedCss, TrustedHtml, render_route, try_render_route}` | Experimental | Fase 3 (ADR-016) |
| `policy::{check_tag, check_attr, Violation}` | Experimental | |
| `diag::{set_sink, warn, error, Level}` | Experimental | |
| `js::{eval, quote}` | Experimental | |
| `device::*` (`DeviceError`, `Capability`, `capabilities`, `permission`, ...) | Experimental | Fase 3 (ADR-008); diuji di Chromium, belum di WebKitGTK/WebView2/WKWebView |
| `renderer::{Renderer, RenderError, Driver, Incoming}` | Experimental | Fase 3 (ADR-005); untuk renderer kustom |
| `testing::{TestApp, TestRenderer, TestError}` | Experimental | Fase 3; Fase 4: `count`, `texts`, `assert_*`, `advance`/`now`/`active_intervals`, selektor gabungan/keturunan/anak ([testing.md](testing.md)) |
| CLI `transcendence` (perintah, flag, kode keluar 0/1/2/130) | Experimental | Fase 4 (ADR-017, [cli.md](cli.md)); kode keluar dianggap kontrak |
| `transcendence_web::{mount, AppHandle, WebError}` | Experimental | |
| `transcendence_native::{check_open_url, OPEN_URL_SCHEMES, data_dir}` | Experimental | |
| `Runtime`, `Patch`, `NodeId` | Internal | dipakai renderer; `Patch::InsertBefore` sejak protokol v2; `Patch::Go` dan `Navigate.replace` sejak v3; `Runtime::update_before_ready` sejak Fase 3 (pakai `renderer::Driver`) |
| `policy::Violation::UnsafeStyle` | Experimental | Fase 3 (ADR-016) |
| `wire::*` (`patches_to_json`, `decode_event`, `parse_event`, `EventError`, `report_event_error`, batas `MAX_*`, `SYSTEM_EVENTS`, `INTERPRETER_JS`, `PROTOCOL_VERSION`) | Internal | format kabel bisa berubah bersama `PROTOCOL_VERSION`; aturan validasi di ADR-014 |
| `task::{run_ready, set_notifier, shutdown, pending_count}`, `timer::{set_scheduler, clear_scheduler, take_pending, cancel_all}` | Internal | |
| `mark_dirty` | Internal | |
