# Sumber teks lisensi yang dipatok (TD-37)

Berkas di `texts/` dipakai `transcendence licenses` untuk paket yang **tidak**
membawa berkas lisensi sendiri, dan untuk notice SDK Microsoft WebView2. Semua
SHA-256 tercatat di `texts/SHA256SUMS` dan diverifikasi saat perintah berjalan
dan oleh tes (`vendored_texts_match_sha256sums`). Berkas disimpan LF
(`.gitattributes`). Diambil 2026-12-07.

| Berkas | Untuk crate (versi diverifikasi) | Sumber | SHA-256 |
|---|---|---|---|
| `webview2-rs-LICENSE` | `webview2-com` 0.39.1, `webview2-com-sys` 0.39.1, `webview2-com-macros` 0.8.1 | `github.com/wravery/webview2-rs`, `LICENSE` di commit `edc2caf88617` (= `.cargo_vcs_info.json` paket 0.39.1; `webview2-com-macros` 0.8.1 dari `dffa41a8a46d`, berkas identik) | `0dcf41516e608bbcb6cdc5229feb7b86fe4a643b85e7df251133c93408fdac73` |
| `dlopen2-LICENSE` | `dlopen2` 0.8.2, `dlopen2_derive` 0.4.3 | `github.com/OpenByteDev/dlopen2`, `LICENSE` di commit `cc80e4a0a90d` (= `.cargo_vcs_info.json` kedua paket) | `39fa265207450e77c62e90c5594a06c085b655d8374c7ced4bf7894b6bd95dd2` |
| `Microsoft.Web.WebView2-1.0.3800.47-LICENSE.txt` | biner SDK di `webview2-com-sys` 0.39.1 | `LICENSE.txt` di paket NuGet resmi `Microsoft.Web.WebView2` 1.0.3800.47 (`api.nuget.org`; `.nupkg` SHA-256 `56c9f26bdd07916a2d1949fb58a5c7e434dfa1173577dca879206050c4e718db`; `.nuspec` `<license type="file">LICENSE.txt</license>`) | `0af8f1b807512aae39c2ac1aa4d0cae65cabecb6fd554b8439a5162a0d6eca55` |
| `Microsoft.Web.WebView2-1.0.3800.47-NOTICE.txt` | idem | `NOTICE.txt` di paket NuGet yang sama | `106423785c5b7eba0a8e61d1837f2132e9c828e20ad530f565d981c1df60dd90` |

Bukti kecocokan biner (K2): kesembilan berkas `x64|x86|arm64/WebView2Loader.dll`,
`WebView2Loader.dll.lib`, `WebView2LoaderStatic.lib` di paket `webview2-com-sys`
0.39.1 identik byte-per-byte dengan `build/native/<arch>/` di `.nupkg` di atas.
SHA-256-nya dipatok di `WEBVIEW2_BINARIES` (`src/licenses.rs`) dan dihitung ulang
setiap kali notice `x86_64-pc-windows-msvc` dibuat.

Klarifikasi lain di `about.toml` (windows-rs, `dpi`, `dunce`) memakai berkas
yang **ada di paket crate itu sendiri**, dikunci dengan checksum.

**Tidak ada** teks untuk crate objc2 (`objc2*`, `block2`, `dispatch2`): TD-37
K1 belum selesai, target Apple ditolak.

Mengganti atau menambah berkas: ambil dari sumber hulu pada commit/versi yang
dipakai paket, perbarui `SHA256SUMS`, checksum di `about.toml`, `VENDORED` atau
konstanta WebView2 di `src/licenses.rs`, dan tabel ini.
