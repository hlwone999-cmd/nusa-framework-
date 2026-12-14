# Pengujian mobile yang valid (Android/iOS)

Panduan berlapis untuk menguji Transcendence Framework di ponsel, sesuai
kontrak platform ADR-007 dan kebijakan bukti (Platform Support Matrix di
vault). Pelengkap [testing.md](testing.md) (desktop/web) dan
[distribution.md](distribution.md).

## Prinsip validitas

"Valid" bukan sekadar "ada tesnya". Satu platform dianggap **didukung** hanya
setelah rantai ADR-007 lulus di perangkat nyata, dengan bukti yang bisa
diulang:

> **build → install → launch → runtime UI+event → lifecycle → IPC → storage
> → shutdown**

Karena rantai itu masih kosong di mobile, Android/iOS berstatus
*"Experimental, belum didukung"* (D2/ADR-019). Tiga lapis di bawah menaikkan
bukti bertahap — masing-masing punya nilai klaim yang berbeda, dan penting
untuk tidak mengklaim lebih dari yang diuji:

| Lapisan | Yang diuji | Nilai bukti |
|---|---|---|
| 1. Web target di browser ponsel | runtime Web (Chromium/Safari) di perangkat nyata: aplikasi, IPC, storage, lifecycle | bukti penuh untuk jalur **Web** di ponsel — **bukan** jalur native mobile |
| 2. Kontrak compile mobile (CI "Mobile contract") | kode Android ×3 + iOS tetap ter-compile (`-D warnings`) | guard otomatis, bukan bukti runtime |
| 3. Backend native di perangkat (APK/IPA) | webview sistem lewat `wry` (Android WebView / WKWebView) | satu-satunya bukti untuk status "didukung" mobile |

## Lapis 1 — web target di ponsel (bisa dimulai hari ini)

`transcendence dev web` dan `transcendence serve` **hanya** mendengarkan
127.0.0.1 dan menolak header `Host` selain `localhost`/`127.0.0.1`
(AUD-02/SF-10, DNS-rebinding). Jadi jangan buka LAN — pakai penerusan port;
ponsel akan mengakses `localhost` dan otomatis lolos penjaga Host.

### Android (Chrome) — `adb reverse`

```sh
# PC, di root proyek:
transcendence dev web --port 8080        # atau: transcendence serve dist --port 8080

# Ponsel: aktifkan "USB debugging" (Opsi pengembang), sambungkan kabel, lalu:
adb reverse tcp:8080 tcp:8080

# Chrome di ponsel: buka http://localhost:8080
```

`adb reverse` memetakan port 8080 di ponsel ke 8080 di PC. Chrome mengirim
`Host: localhost:8080` → lolos penjaga Host. Semua uji berjalan di Chromium
ponsel — engine Web yang didukung (rilis awal: Web Chromium).

### iOS (Safari) — `iproxy` + inspector Safari

```sh
# Mac (sekali saja): brew install libimobiledevice
iproxy 8080 8080

# iPhone (kabel USB): Safari buka http://localhost:8080
# Inspeksi: Safari di Mac → menu Develop → [nama iPhone] → localhost
```

`iproxy` adalah padanan `adb reverse` untuk perangkat Apple. Tanpa Mac, iOS
tidak punya jalur inspeksi — catat hasil via halaman/log aplikasi saja.

### Checklist uji perangkat minimum

| # | Uji | Cara | Bukti |
|---|---|---|---|
| 1 | mount + render awal | buka halaman | screenshot + log konsol |
| 2 | interaksi + diff | klik tombol contoh (counter) | screenshot sebelum/sesudah |
| 3 | interval timer | fitur timer contoh | nilai bertambah di log |
| 4 | router | tautan/route contoh | URL berubah, halaman benar |
| 5 | storage persisten | isi → tutup tab → buka lagi | nilai bertahan |
| 6 | storage kuota | isi sampai batas | pesan error terstruktur, tidak crash |
| 7 | IPC malformed | kirim payload rusak dari konsol (`window.ipc.postMessage(...)` seperti di README) | ditolak + log terstruktur |
| 8 | viewport / rotasi | putar ponsel | layout tetap benar (`viewport-fit=cover`) |
| 9 | background → foreground | pindah aplikasi, kembali | timer/resume benar |
| 10 | link eksternal | `open_url` / tautan `target=_blank` | kebijakan origin tetap (ADR-014) |
| 11 | offline | matikan jaringan, reload | perilaku terstruktur |
| 12 | tutup/buka tab | lifecycle dispose | tidak ada error di konsol |

**Cara mencatat bukti** (dipakai juga untuk vault): satu baris per uji —
model ponsel + versi OS + versi browser · langkah · hasil · link bukti
(screenshot/log). Android: `chrome://inspect` di PC memberi remote debugging
(konsol + screencast). iOS: inspector Safari di Mac.

**Catatan jujur:** lapis 1 menguji runtime **Web** di perangkat nyata. Ia
tidak menyentuh backend native mobile (wry → Android WebView/WKWebView) dan
tidak boleh dipakai untuk klaim "Android/iOS didukung".

## Lapis 2 — kontrak compile di CI (PR #22 "Mobile contract")

Job CI menjaga agar kode mobile tidak rusak diam-diam:

* Android ×3 (`aarch64`/`x86_64`/`armv7`) di Linux:
  `cargo check --locked --no-default-features -D warnings` + `--all-targets`;
* iOS di **runner macOS** — `objc2-exception-helper` menjalankan `xcrun`
  lewat cc-rs bahkan saat check, jadi iOS wajib toolchain Apple;
* `no-default-features` karena fitur `http` (ureq/rustls/ring) belum
  dijanjikan di mobile (check-nya sendiri sudah terbukti lulus via NDK r27c).

Lapis ini *guard*, bukan bukti runtime. Bila ingin membangun sendiri untuk
Android: target `aarch64-linux-android` + NDK r27c (API 24) — pola persisnya
ada di Lapis 3.

## Lapis 3 — backend native di perangkat (perlu pipeline APK/IPA)

Bukti yang **sudah ada** (2026-12-13, VL-59):

* kontrak compile 3/3 Android + iOS (CI hijau),
* fitur `http` (ring) check OK via NDK r27c (API 24),
* **bukti link cdylib**: `libapk_demo.so` (ELF aarch64, Android 24, NDK r27c,
  ±3,9 MB) dari aplikasi `transcendence new` — artefak yang di-embed APK,
  pertama kali ada.

Yang **belum ada**: pipeline packaging (`transcendence build android` →
template Gradle + entry JNI + WebView Android), template iOS (xcodeproj +
WKWebView), dan seluruh rantai `adb install` → launch → probe IPC/storage/
shutdown di perangkat. Sampai pipeline itu diimplementasi (keputusan pemilik),
lapis 3 belum bisa dimulai.

Resep cdylib (bahan baku APK — sama dengan yang menghasilkan `libapk_demo.so`):

```sh
transcendence new apk-demo && cd apk-demo

# Cargo.toml — tambahkan:
#   [lib]
#   crate-type = ["cdylib"]
#   path = "src/lib.rs"

# src/lib.rs = salinan src/main.rs dengan `fn main()` diganti menjadi:
#   #[no_mangle]
#   pub extern "C" fn nusa_android_main()

# Env NDK r27c (API 24):
export NDK="$HOME/Android/Sdk/ndk/27.2.12479018/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK/aarch64-linux-android24-clang"
export CC_aarch64_linux_android="$NDK/aarch64-linux-android24-clang"
export AR_aarch64_linux_android="$NDK/llvm-ar"

cargo build --release --target aarch64-linux-android --lib
# → target/aarch64-linux-android/release/libapk_demo.so
```

## Ringkasan keputusan

| Pertanyaan | Jawaban |
|---|---|
| Mulai dari mana? | Lapis 1 hari ini — ponsel + `adb reverse` (Android) atau `iproxy` (iOS) |
| Apa yang dijamin lapis 1? | Aplikasi + IPC + storage + lifecycle benar di browser perangkat; bukan backend native |
| Kapan Android naik ke "didukung"? | Setelah pipeline APK ada **dan** rantai ADR-007 lulus di perangkat (install → launch → IPC → storage → shutdown) |
| Siapa memutuskan pipeline? | Pemilik (D2/ADR-019); implementasi `build android` adalah wave tersendiri |
