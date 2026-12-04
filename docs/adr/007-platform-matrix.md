# ADR-007: Matriks dukungan platform native

Status: **Accepted**

UI native = WebView sistem lewat wry/tao, **bukan** widget native.

| Platform | Status 1.0 saat ini | Bukti |
|---|---|---|
| Web (Chromium) | Didukung | E2E Playwright |
| Linux (WebKitGTK 4.1) | Didukung | Dijalankan + diuji manual/otomatis di Xvfb |
| Windows (WebView2) | Experimental | `cargo check`; CI menjalankan build/test |
| macOS (WKWebView) | Experimental | Hanya CI |
| Android | Experimental, belum didukung | `cargo check` tanpa fitur `http` |
| iOS | Experimental, belum didukung | Belum ada |

Status naik menjadi "Didukung" hanya setelah build, install, launch, IPC, storage, dan
shutdown lulus di platform tersebut (Definition of Done, handoff bagian 10).

Batasan WebView yang diketahui: di WebKitGTK, `history.pushState` pada halaman yang
dimuat lewat `load_html` membuat webview berhenti merespons; renderer native tidak
menyentuh URL/riwayat.
