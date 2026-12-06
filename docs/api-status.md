# Status API (ADR-010)

* **Stable** — tidak berubah tanpa catatan migrasi dan kenaikan versi mayor setelah 1.0.
* **Experimental** — boleh berubah di rilis minor; akan dicatat di CHANGELOG.
* **Internal** — `pub` hanya agar renderer bisa memakainya; jangan dipakai aplikasi.

| API | Status | Catatan |
|---|---|---|
| `nusa::launch`, `Config` (`new`, `size`, `css`, `app_id`, `validate`) | Stable | |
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
| `clock::{now_ms, set_clock}` | Experimental | `set_clock` dipakai renderer web |
| `interval`, `IntervalHandle` | Stable | |
| `task::oneshot`, `Canceled` | Experimental | `send` membuang nilai bila penerima sudah di-drop |
| `task::{CancelToken, CancelGuard}` | Experimental | pembatalan ke thread pekerja (ADR-004) |
| `router::{Router, link, navigate, current, Params}` | Experimental | route per runtime (Fase 1) |
| `http::{Request, Response}`, `nusa::http::{get, post_json, send}` | Experimental | Fase 2: error `http::Error`, timeout & batas body (ADR-013) |
| `http::{Error, ErrorKind, DEFAULT_TIMEOUT, DEFAULT_MAX_RESPONSE_BYTES}` | Experimental | Fase 2 |
| `http::{too_large, timed_out}` | Internal | pesan error seragam untuk renderer |
| `storage::{get, set, remove}`, `StorageError` | Stable | |
| `storage::Backend`, `set_backend` | Experimental | |
| `ssr::{render_to_string, try_render_to_string, render_page}` | Stable | HTML statis saja (ADR-006) |
| `policy::{check_tag, check_attr, Violation}` | Experimental | |
| `diag::{set_sink, warn, error, Level}` | Experimental | |
| `js::{eval, quote}` | Experimental | |
| `device::*` | Experimental | notifikasi/geolokasi/getar belum diuji otomatis |
| `nusa_web::{mount, AppHandle, WebError}` | Experimental | |
| `nusa_native::{check_open_url, OPEN_URL_SCHEMES, data_dir}` | Experimental | |
| `Runtime`, `Patch`, `NodeId` | Internal | dipakai renderer; `Patch::InsertBefore` sejak protokol v2 |
| `wire::*` (`patches_to_json`, `decode_event`, `parse_event`, `EventError`, `report_event_error`, batas `MAX_*`, `SYSTEM_EVENTS`, `INTERPRETER_JS`, `PROTOCOL_VERSION`) | Internal | format kabel bisa berubah bersama `PROTOCOL_VERSION`; aturan validasi di ADR-014 |
| `task::{run_ready, set_notifier, shutdown, pending_count}`, `timer::{set_scheduler, clear_scheduler, take_pending, cancel_all}` | Internal | |
| `mark_dirty` | Internal | |
