# Architecture Decision Records

| ADR | Judul | Status |
|---|---|---|
| [001](001-reactivity.md) | Model reaktivitas | Superseded oleh 011 (opsi 3 dipilih) |
| [002](002-component-lifecycle.md) | Lifecycle & ownership komponen | Superseded oleh 011 |
| [003](003-nodeid-patch-order.md) | NodeId dan urutan patch | Accepted |
| [004](004-task-cancel-panic.md) | Pembatalan task dan kebijakan panic | Accepted |
| [005](005-renderer-contract.md) | Kontrak renderer | Accepted (Fase 3) |
| [006](006-ssr-scope.md) | Cakupan SSR 1.0 | Accepted |
| [007](007-platform-matrix.md) | Matriks dukungan platform native | Accepted |
| [008](008-capabilities.md) | Capability API dan izin | Accepted (P0 + Fase 3) |
| [009](009-storage.md) | Konsistensi storage | Accepted |
| [010](010-api-stability.md) | Stabilitas API publik | Accepted |
| [011](011-fine-grained-reactivity.md) | Reaktivitas granular hibrida, owner, lifecycle | Accepted (Fase 1) |
| [012](012-insert-before-protocol-v2.md) | `Patch::InsertBefore` dan protokol v2 | Accepted (Fase 1) |
| [013](013-async-platform-reliability.md) | Keandalan executor, timer, HTTP, storage | Accepted (Fase 2) |
| [014](014-ipc-validation.md) | Validasi IPC dan kunci asal webview | Accepted (Fase 2) |
| [015](015-router-history.md) | Router, bentuk route, dan riwayat lintas platform | Accepted (Fase 3) |
| [016](016-ssr-input-contract.md) | Kontrak input SSR dan halaman statis per route | Accepted (Fase 3) |
| [017](017-dx-tooling.md) | Tooling pengembang: CLI, diagnostik, utilitas tes; tanpa `nusa.toml` | Accepted (Fase 4) |
| [018](018-distribution-crate-naming.md) | Distribusi crates.io dan nama package Transcendence | Accepted (Fase 5A; belum dipublikasikan) |
| [019](019-phase5-owner-decisions.md) | Keputusan pemilik Fase 5: platform rilis awal, arah HTML allowlist, panic fail-fast | Accepted sebagai arah (implementasi 5B/5C) |
| [020](020-license.md) | Lisensi `MIT OR Apache-2.0`, copyright holder Femas Syahrul Khusnaini | Accepted (Fase 5A) |
| [021](021-cli-executable-name.md) | Nama executable CLI `transcendence` (D9) | Accepted (Fase 5A) |
| [022](022-public-crates-and-msrv.md) | Enam crate publik (D11) dan hasil uji MSRV | Accepted |
| [023](023-third-party-notices.md) | Notice pihak ketiga per target: `transcendence licenses`, cargo-about 0.9.3 dipatok (TD-37) | Accepted untuk Tahap 0–4; target Apple diblokir (K1) |
| [024](024-resource-policy-csp.md) | Resource eksternal default-deny, allowlist origin, validasi CSS, dan CSP (D15-b / SF-06) | Accepted (Phase 2) |
| [025](025-language-policy.md) | Kebijakan bahasa teks pengguna: README/description EN + `README.id.md`, pesan runtime ID untuk 0.1.0 (R7 / AUD-13) | Accepted (remediasi audit 2026-12-10) |

**Proposed** = perlu persetujuan pemilik proyek sebelum diimplementasikan.
