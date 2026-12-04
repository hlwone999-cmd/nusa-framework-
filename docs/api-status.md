# Status API (ADR-010)

* **Stable** — tidak berubah tanpa catatan migrasi dan kenaikan versi mayor setelah 1.0.
* **Experimental** — boleh berubah di rilis minor; akan dicatat di CHANGELOG.
* **Internal** — `pub` hanya agar renderer bisa memakainya; jangan dipakai aplikasi.

| API | Status | Catatan |
|---|---|---|
| `nusa::launch`, `Config` (`new`, `size`, `css`, `app_id`, `validate`) | Stable | |
| `Signal` (`new`, `get`, `set`, `update`, `with`, `try_set`, `try_update`) | Stable | |
| `memo`, `Memo`, `.key(..)` | Stable | |
| `view!` | Stable | sintaks dasar; atribut baru boleh ditambah |
| Builder elemen (`div()`, `.attr`, `.child`, `.on_click`, …), `Node`, `Element`, `Event` | Stable | |
| `Component` + props | Experimental | lifecycle komponen belum ada (ADR-002) |
| `spawn`, `TaskHandle`, `TaskStatus` | Stable | |
| `interval`, `IntervalHandle` | Stable | |
| `task::oneshot`, `Canceled` | Experimental | |
| `router::{Router, link, navigate, current, Params}` | Experimental | sinyal route global per thread |
| `http::{Request, Response}`, `nusa::http::{get, post_json, send}` | Experimental | |
| `storage::{get, set, remove}`, `StorageError` | Stable | |
| `storage::Backend`, `set_backend` | Experimental | |
| `ssr::{render_to_string, try_render_to_string, render_page}` | Stable | HTML statis saja (ADR-006) |
| `policy::{check_tag, check_attr, Violation}` | Experimental | |
| `diag::{set_sink, warn, error, Level}` | Experimental | |
| `js::{eval, quote}` | Experimental | |
| `device::*` | Experimental | notifikasi/geolokasi/getar belum diuji otomatis |
| `nusa_web::{mount, AppHandle, WebError}` | Experimental | |
| `nusa_native::{check_open_url, OPEN_URL_SCHEMES, data_dir}` | Experimental | |
| `Runtime`, `Patch`, `NodeId` | Internal | dipakai renderer |
| `wire::*` (`patches_to_json`, `decode_event`, `INTERPRETER_JS`, `PROTOCOL_VERSION`) | Internal | format kabel bisa berubah bersama `PROTOCOL_VERSION` |
| `task::{run_ready, set_notifier, shutdown, pending_count}`, `timer::{set_scheduler, clear_scheduler, take_pending, cancel_all}` | Internal | |
| `mark_dirty` | Internal | |
