//! `transcendence licenses`: notice pihak ketiga per target build (TD-37,
//! keputusan K2–K7; ADR-023).
//!
//! Alur:
//! 1. Target ditentukan (`--target`, default host). Target Apple ditolak
//!    (TD-37 K1: lisensi objc2 belum terverifikasi); target lain di luar
//!    [`SUPPORTED_TARGETS`] ditolak karena belum diaudit.
//! 2. `cargo fetch`, `cargo metadata`, dan dua kali `cargo tree` memisahkan
//!    crate yang **di-link** ke artefak (`-e normal,no-proc-macro`) dari crate
//!    host (proc-macro dan dependensinya). Build-dependency tidak ikut.
//! 3. `cargo-about` 0.9.3 (dipatok; dipasang otomatis ke folder alat pribadi
//!    bila belum ada) dijalankan dengan `--fail --locked --offline` dan
//!    kebijakan `licenses/about.toml`.
//! 4. Hasil JSON-nya divalidasi di sini, karena cargo-about 0.9.3 hanya
//!    memberi WARN untuk checksum klarifikasi yang salah lalu memakai teks
//!    SPDX generik. Perintah gagal (kode 1) bila: lisensi tidak diterima,
//!    checksum salah, teks generik/placeholder, crate ter-link tanpa notice,
//!    versi crate berbeda dari teks yang dipatok, atau verifikasi WebView2
//!    (K2) gagal.
//! 5. Notice dirender deterministik (urut nama/versi, tanpa waktu atau path
//!    absolut), ditambah bagian manual: sumber MPL-2.0 (K3), Microsoft
//!    WebView2 SDK (K2, hanya `*-windows-msvc`), dan pustaka standar Rust.
//!
//! Perilaku `transcendence build` tidak berubah: perintah ini opsional (K6).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::{Error, Result};
use crate::sha256;

/// Versi cargo-about yang dipatok (K5).
pub const CARGO_ABOUT_VERSION: &str = "0.9.3";

/// Target yang sudah diaudit (TD-37 §9) dan disetujui (K7: Linux, Windows,
/// Web). Target Apple diblokir K1.
pub const SUPPORTED_TARGETS: &[&str] = &[
    "x86_64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "wasm32-unknown-unknown",
];

/// Kebijakan bawaan (lihat komentar di berkasnya).
pub const ABOUT_TOML: &str = include_str!("../licenses/about.toml");
const SHA256SUMS: &str = include_str!("../licenses/texts/SHA256SUMS");
const LICENSES_DIR_TOKEN: &str = "@LICENSES_DIR@";

/// Teks hulu yang dipatok (sumber: `licenses/SOURCES.md`).
const TEXTS: &[(&str, &str)] = &[
    (
        "webview2-rs-LICENSE",
        include_str!("../licenses/texts/webview2-rs-LICENSE"),
    ),
    (
        "dlopen2-LICENSE",
        include_str!("../licenses/texts/dlopen2-LICENSE"),
    ),
    (
        MS_LICENSE,
        include_str!("../licenses/texts/Microsoft.Web.WebView2-1.0.3800.47-LICENSE.txt"),
    ),
    (
        MS_NOTICE,
        include_str!("../licenses/texts/Microsoft.Web.WebView2-1.0.3800.47-NOTICE.txt"),
    ),
];

/// Crate yang teks lisensinya diambil dari `licenses/texts/` (paketnya tidak
/// memuat berkas lisensi) dan versi yang sudah diverifikasi untuk teks itu.
/// Versi lain membuat perintah gagal sampai teks hulu diverifikasi ulang.
pub const VENDORED: &[(&str, &[&str])] = &[
    ("webview2-com", &["0.39.1"]),
    ("webview2-com-sys", &["0.39.1"]),
    ("webview2-com-macros", &["0.8.1"]),
    ("dlopen2", &["0.8.2"]),
    ("dlopen2_derive", &["0.4.3"]),
];

/// Crate objc2 (TD-37 K1). Tidak boleh muncul di notice mana pun sampai K1
/// diselesaikan.
pub const OBJC2_CRATES: &[&str] = &[
    "block2",
    "dispatch2",
    "objc2",
    "objc2-app-kit",
    "objc2-core-foundation",
    "objc2-core-services",
    "objc2-encode",
    "objc2-exception-helper",
    "objc2-foundation",
    "objc2-web-kit",
];

const MS_LICENSE: &str = "Microsoft.Web.WebView2-1.0.3800.47-LICENSE.txt";
const MS_NOTICE: &str = "Microsoft.Web.WebView2-1.0.3800.47-NOTICE.txt";
/// K2: versi SDK, versi crate pembawa biner, dan SHA-256 kesembilan biner di
/// paket `webview2-com-sys` 0.39.1 (identik dengan `build/native/<arch>/` di
/// NuGet `Microsoft.Web.WebView2` 1.0.3800.47, `.nupkg` SHA-256
/// 56c9f26bdd07916a2d1949fb58a5c7e434dfa1173577dca879206050c4e718db).
pub const WEBVIEW2_SDK: &str = "1.0.3800.47";
pub const WEBVIEW2_SYS_VERSION: &str = "0.39.1";
pub const WEBVIEW2_BINARIES: &[(&str, &str)] = &[
    (
        "arm64/WebView2Loader.dll",
        "a0de1844933a10c898f833771a85f0ab9a0e3c745d4715f63d2d9730f9416025",
    ),
    (
        "arm64/WebView2Loader.dll.lib",
        "d70271daa44507865ca0696cd1c1ede5e58e694eec74cb2d06e17dbbe205e9a2",
    ),
    (
        "arm64/WebView2LoaderStatic.lib",
        "4a1ca4b518337c508aa0d778b220c6e59558fce21f4fd0d79a6ea944dd9d5208",
    ),
    (
        "x64/WebView2Loader.dll",
        "86545b66cdb0603bc26b626fb9ad610cb6e71f28d468f5ea66df23b03dda96d5",
    ),
    (
        "x64/WebView2Loader.dll.lib",
        "bfc8ccaaa056be95243a5b66a827e5849d2bb39676fca4dcc2053796d8e15c6d",
    ),
    (
        "x64/WebView2LoaderStatic.lib",
        "89c6b872783b8f6c3cedbff618adb42082d455c615453ae10cfc753f1e8f25d8",
    ),
    (
        "x86/WebView2Loader.dll",
        "161dc6673084a31f64670ace8e61cb0e1b55af815b6c7c8217a0cdd8503454e2",
    ),
    (
        "x86/WebView2Loader.dll.lib",
        "a3ec0ee539d58fe72391f2e89cb814f96fab721c6d8d30953d152ea95dffad49",
    ),
    (
        "x86/WebView2LoaderStatic.lib",
        "0513f7e61304321f2d91e1851475be07e091042aa3640597e660608f72521e6c",
    ),
];

/// Placeholder teks lisensi generik (dibandingkan tanpa membedakan huruf
/// besar/kecil). `[yyyy]` dan `[name of copyright owner]` sengaja tidak
/// termasuk: keduanya bagian appendix resmi teks Apache-2.0.
pub const PLACEHOLDERS: &[&str] = &[
    "<year>",
    "<yyyy>",
    "<copyright holder>",
    "<copyright holders>",
    "<owner>",
    "<organization>",
    "<name of author>",
    "<author>",
    "[year]",
    "[fullname]",
    "[name of copyright holder]",
    "&lt;year&gt;",
    "&lt;copyright holders&gt;",
    "&lt;owner&gt;",
];

// ---------------------------------------------------------------------------
// Target

/// Kebijakan target: `Ok` untuk target yang didukung, error dengan alasan
/// untuk yang lain.
pub fn check_target(target: &str) -> Result<()> {
    if target.contains("-apple-") {
        return Err(Error::new(format!(
            "notice pihak ketiga untuk target Apple ({target}) diblokir: \
             TD-37 K1 (lisensi objc2 dan kode turunan Apple SDK) belum terselesaikan"
        ))
        .hint(
            "artefak macOS tidak boleh didistribusikan publik sampai K1 diputuskan pemilik; \
             lihat docs/supply-chain.md bagian TD-37",
        ));
    }
    if !SUPPORTED_TARGETS.contains(&target) {
        return Err(Error::new(format!(
            "target {target} belum diaudit untuk notice pihak ketiga"
        ))
        .hint(format!(
            "target yang didukung: {}",
            SUPPORTED_TARGETS.join(", ")
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Data

/// Satu paket: nama + versi.
pub type Pkg = (String, String);

/// Satu teks lisensi dari keluaran JSON cargo-about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LicenseText {
    pub id: String,
    pub name: String,
    pub text: String,
    /// `None` = teks SPDX generik (bukan dari berkas mana pun).
    pub source_path: Option<String>,
    pub used_by: Vec<Pkg>,
}

/// Bagian keluaran cargo-about yang dipakai.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AboutReport {
    /// Paket → ekspresi lisensi (dari `Cargo.toml` atau klarifikasi).
    pub crates: BTreeMap<Pkg, String>,
    /// Paket → repository (untuk pernyataan sumber MPL).
    pub repository: BTreeMap<Pkg, String>,
    pub licenses: Vec<LicenseText>,
}

pub fn parse_about_json(json: &str) -> std::result::Result<AboutReport, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("JSON cargo-about tidak valid: {e}"))?;
    let pkg = |p: &serde_json::Value| -> Option<Pkg> {
        Some((
            p.get("name")?.as_str()?.to_string(),
            p.get("version")?.as_str()?.to_string(),
        ))
    };
    let mut out = AboutReport::default();
    for c in v
        .get("crates")
        .and_then(|c| c.as_array())
        .ok_or("JSON cargo-about tanpa `crates`")?
    {
        let p = c.get("package").ok_or("crate tanpa `package`")?;
        let id = pkg(p).ok_or("package tanpa nama/versi")?;
        let expr = c
            .get("license")
            .and_then(|l| l.as_str())
            .unwrap_or_default()
            .to_string();
        if let Some(r) = p.get("repository").and_then(|r| r.as_str()) {
            out.repository.insert(id.clone(), r.to_string());
        }
        out.crates.insert(id, expr);
    }
    for l in v
        .get("licenses")
        .and_then(|l| l.as_array())
        .ok_or("JSON cargo-about tanpa `licenses`")?
    {
        let s = |k: &str| {
            l.get(k)
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string()
        };
        let used_by = l
            .get("used_by")
            .and_then(|u| u.as_array())
            .map(|u| {
                u.iter()
                    .filter_map(|x| x.get("crate").and_then(pkg))
                    .collect()
            })
            .unwrap_or_default();
        out.licenses.push(LicenseText {
            id: s("id"),
            name: s("name"),
            text: s("text"),
            source_path: l
                .get("source_path")
                .and_then(|x| x.as_str())
                .map(String::from),
            used_by,
        });
    }
    Ok(out)
}

/// Klarifikasi dari konfigurasi: crate → path berkas (setelah substitusi).
pub fn clarified_paths(config: &str) -> std::result::Result<BTreeMap<String, Vec<String>>, String> {
    let doc: toml::Table = config
        .parse()
        .map_err(|e| format!("konfigurasi lisensi tidak valid: {e}"))?;
    let mut out = BTreeMap::new();
    for (name, v) in &doc {
        let Some(cl) = v.get("clarify") else { continue };
        let mut paths = Vec::new();
        for key in ["files", "git"] {
            for f in cl.get(key).and_then(|f| f.as_array()).into_iter().flatten() {
                if let Some(p) = f.get("path").and_then(|p| p.as_str()) {
                    paths.push(p.to_string());
                }
            }
        }
        out.insert(name.clone(), paths);
    }
    Ok(out)
}

/// `accepted` dari konfigurasi, berurutan.
#[cfg(test)]
pub fn accepted(config: &str) -> Vec<String> {
    config
        .parse::<toml::Table>()
        .ok()
        .and_then(|d| d.get("accepted").and_then(|a| a.as_array()).cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|v| v.as_str().map(String::from))
        .collect()
}

/// Paket `name vX.Y.Z` dari keluaran `cargo tree -f {p} --prefix none`.
pub fn parse_tree(out: &str) -> BTreeSet<Pkg> {
    out.lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let name = it.next()?;
            let ver = it.next()?.strip_prefix('v')?;
            Some((name.to_string(), ver.to_string()))
        })
        .collect()
}

/// Checksum paket registry di `Cargo.lock`.
pub fn lock_checksums(lock: &str) -> BTreeMap<Pkg, String> {
    let Ok(doc) = lock.parse::<toml::Table>() else {
        return BTreeMap::new();
    };
    doc.get("package")
        .and_then(|p| p.as_array())
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some((
                (
                    p.get("name")?.as_str()?.to_string(),
                    p.get("version")?.as_str()?.to_string(),
                ),
                p.get("checksum")?.as_str()?.to_string(),
            ))
        })
        .collect()
}

/// Hasil verifikasi biner WebView2 (K2) yang sudah dijalankan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebView2Evidence {
    pub crate_version: String,
    /// path relatif → SHA-256 terukur.
    pub binaries: Vec<(String, String)>,
}

/// Semua masukan untuk validasi dan render (tanpa I/O, agar bisa diuji).
#[derive(Debug, Clone, Default)]
pub struct Inputs {
    pub package: Pkg,
    pub target: String,
    /// Crate yang di-link ke artefak (`cargo tree -e normal,no-proc-macro`),
    /// sudah tanpa paket aplikasi sendiri.
    pub linked: BTreeSet<Pkg>,
    /// Semua dependensi normal termasuk proc-macro (`cargo tree -e normal`).
    pub normal: BTreeSet<Pkg>,
    pub about: AboutReport,
    pub about_stderr: String,
    /// Klarifikasi dari konfigurasi: crate → path berkas.
    pub clarified: BTreeMap<String, Vec<String>>,
    pub lock_checksums: BTreeMap<Pkg, String>,
    pub lock_sha256: String,
    pub policy: String,
    pub rustc_version: String,
    pub std_notice: String,
    pub std_notice_sha256: String,
    pub cli_version: String,
    pub webview2: Option<WebView2Evidence>,
}

/// Teks lisensi yang dipakai crate ter-link, setelah validasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub text: String,
    pub used_by: BTreeSet<Pkg>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub groups: Vec<Group>,
    /// Crate ter-link → ekspresi + lisensi yang dipakai.
    pub components: BTreeMap<Pkg, (String, BTreeSet<String>)>,
    /// Crate dari cargo-about yang tidak di-link → alasan.
    pub not_linked: BTreeMap<Pkg, &'static str>,
    /// Crate MPL-2.0 ter-link → (checksum Cargo.lock, repository).
    pub mpl: BTreeMap<Pkg, (String, Option<String>)>,
}

fn pkg_str(p: &Pkg) -> String {
    format!("{} {}", p.0, p.1)
}

/// Placeholder pertama yang ditemukan di `text`.
pub fn find_placeholder(text: &str) -> Option<&'static str> {
    let lower = text.to_lowercase();
    PLACEHOLDERS.iter().copied().find(|p| lower.contains(p))
}

// ---------------------------------------------------------------------------
// Validasi

/// Validasi lengkap. Semua pelanggaran dikumpulkan agar satu kali jalan
/// menunjukkan semuanya.
pub fn validate(inp: &Inputs) -> Result<Notice> {
    let mut errors: Vec<String> = Vec::new();

    // Checksum klarifikasi yang salah: cargo-about 0.9.3 hanya memberi WARN.
    for line in inp.about_stderr.lines() {
        if line.contains("failed to validate all files specified in clarification") {
            let msg = line
                .split("] ")
                .nth(1)
                .unwrap_or(line)
                .trim_end_matches("\u{1b}[0m");
            errors.push(format!("checksum klarifikasi tidak cocok: {msg}"));
        }
    }

    for p in &inp.linked {
        if OBJC2_CRATES.contains(&p.0.as_str()) {
            errors.push(format!(
                "{} ter-link, padahal lisensi objc2 belum terverifikasi (TD-37 K1)",
                pkg_str(p)
            ));
        }
    }

    // Teks per crate ter-link.
    let mut per_crate: BTreeMap<&Pkg, Vec<&LicenseText>> = BTreeMap::new();
    for l in &inp.about.licenses {
        for u in &l.used_by {
            per_crate.entry(u).or_default().push(l);
        }
    }

    let mut components = BTreeMap::new();
    for p in &inp.linked {
        let Some(expr) = inp.about.crates.get(p) else {
            errors.push(format!(
                "notice tidak lengkap: {} di-link ke artefak tetapi tidak ada di hasil cargo-about",
                pkg_str(p)
            ));
            continue;
        };
        let texts = per_crate.get(p).cloned().unwrap_or_default();
        if texts.is_empty() {
            errors.push(format!(
                "notice tidak lengkap: tidak ada teks lisensi untuk {} ({expr})",
                pkg_str(p)
            ));
        }
        for t in &texts {
            match &t.source_path {
                None => errors.push(format!(
                    "{}: teks {} generik (bukan dari berkas lisensi paket); \
                     tambahkan klarifikasi dengan checksum",
                    pkg_str(p),
                    t.id
                )),
                Some(src) => {
                    if let Some(paths) = inp.clarified.get(&p.0) {
                        if !paths.iter().any(|c| src.ends_with(c.as_str())) {
                            errors.push(format!(
                                "{}: klarifikasi tidak diterapkan (teks dari {src}); \
                                 periksa checksum",
                                pkg_str(p)
                            ));
                        }
                    }
                }
            }
            if let Some(ph) = find_placeholder(&t.text) {
                errors.push(format!(
                    "{}: teks {} memuat placeholder {ph:?}",
                    pkg_str(p),
                    t.id
                ));
            }
        }
        if let Some((_, ok)) = VENDORED.iter().find(|(n, _)| *n == p.0) {
            if !ok.contains(&p.1.as_str()) {
                errors.push(format!(
                    "{}: teks lisensi yang dipatok hanya diverifikasi untuk versi {}; \
                     verifikasi ulang teks hulu (licenses/SOURCES.md)",
                    pkg_str(p),
                    ok.join(", ")
                ));
            }
        }
        components.insert(
            p.clone(),
            (
                expr.clone(),
                texts.iter().map(|t| t.id.clone()).collect::<BTreeSet<_>>(),
            ),
        );
    }

    // Teks dikelompokkan per (id, isi), hanya yang dipakai crate ter-link.
    let mut by_text: BTreeMap<(String, String), Group> = BTreeMap::new();
    for l in &inp.about.licenses {
        let users: BTreeSet<Pkg> = l
            .used_by
            .iter()
            .filter(|u| inp.linked.contains(*u))
            .cloned()
            .collect();
        if users.is_empty() {
            continue;
        }
        by_text
            .entry((l.id.clone(), l.text.clone()))
            .or_insert_with(|| Group {
                id: l.id.clone(),
                name: l.name.clone(),
                text: l.text.clone(),
                used_by: BTreeSet::new(),
            })
            .used_by
            .extend(users);
    }
    let mut groups: Vec<Group> = by_text.into_values().collect();
    groups.sort_by(|a, b| {
        (a.id.as_str(), a.used_by.iter().next(), a.text.as_str()).cmp(&(
            b.id.as_str(),
            b.used_by.iter().next(),
            b.text.as_str(),
        ))
    });

    // MPL-2.0 (K3): Source Code Form harus bisa ditunjukkan.
    let mut mpl = BTreeMap::new();
    for g in groups.iter().filter(|g| g.id == "MPL-2.0") {
        for p in &g.used_by {
            match inp.lock_checksums.get(p) {
                Some(sum) => {
                    mpl.insert(
                        p.clone(),
                        (sum.clone(), inp.about.repository.get(p).cloned()),
                    );
                }
                None => errors.push(format!(
                    "{}: berlisensi MPL-2.0 tetapi bukan paket crates.io dengan checksum di \
                     Cargo.lock; Source Code Form tidak dapat ditunjukkan",
                    pkg_str(p)
                )),
            }
        }
    }

    // K2: biner WebView2 di artefak Windows MSVC.
    let has_wv2 = inp.linked.iter().any(|p| p.0 == "webview2-com-sys");
    if has_wv2 && inp.target.ends_with("-windows-msvc") {
        match &inp.webview2 {
            None => errors.push("verifikasi WebView2 (K2) tidak dijalankan".into()),
            Some(ev) => {
                if ev.crate_version != WEBVIEW2_SYS_VERSION {
                    errors.push(format!(
                        "webview2-com-sys {} belum diverifikasi; teks Microsoft hanya \
                         diverifikasi untuk {WEBVIEW2_SYS_VERSION} (SDK {WEBVIEW2_SDK}, TD-37 K2)",
                        ev.crate_version
                    ));
                }
                for (path, want) in WEBVIEW2_BINARIES {
                    match ev.binaries.iter().find(|(p, _)| p == path) {
                        Some((_, got)) if got == want => {}
                        Some((_, got)) => errors.push(format!(
                            "biner WebView2 {path}: SHA-256 {got}, diharapkan {want} \
                             (NuGet {WEBVIEW2_SDK}, TD-37 K2)"
                        )),
                        None => errors.push(format!("biner WebView2 {path} tidak ditemukan")),
                    }
                }
            }
        }
    }

    if inp.std_notice.trim().is_empty() {
        errors.push("notice pustaka standar Rust kosong".into());
    }

    let mut not_linked = BTreeMap::new();
    for p in inp.about.crates.keys() {
        if inp.linked.contains(p) || *p == inp.package {
            continue;
        }
        let why = if inp.normal.contains(p) {
            "procedural macro or one of its dependencies (runs on the build host only)"
        } else {
            "not in the normal dependency graph of this package for this target"
        };
        not_linked.insert(p.clone(), why);
    }

    if errors.is_empty() {
        Ok(Notice {
            groups,
            components,
            not_linked,
            mpl,
        })
    } else {
        errors.sort();
        errors.dedup();
        Err(Error::new(format!(
            "notice pihak ketiga tidak dapat dibuat ({} masalah):\n  - {}",
            errors.len(),
            errors.join("\n  - ")
        ))
        .hint("tidak ada berkas yang ditulis; perbaiki masalah di atas lalu ulangi"))
    }
}

// ---------------------------------------------------------------------------
// Render

/// Pagar kode yang lebih panjang dari deret backtick mana pun di `text`.
fn fence(text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        if c == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    "`".repeat((longest + 1).max(3))
}

fn block(out: &mut String, text: &str) {
    let f = fence(text);
    out.push_str(&f);
    out.push_str("text\n");
    out.push_str(text.trim_end_matches(['\n', '\r']));
    out.push('\n');
    out.push_str(&f);
    out.push_str("\n\n");
}

fn anchor(i: usize) -> String {
    format!("license-{}", i + 1)
}

/// Render Markdown. Deterministik: hanya bergantung pada `inp` dan `n`.
pub fn render(inp: &Inputs, n: &Notice) -> String {
    let mut o = String::new();
    let (name, ver) = &inp.package;
    o.push_str("# Third-party software notices\n\n");
    o.push_str(&format!(
        "Generated by `transcendence licenses` (Transcendence Framework CLI {}). \
         Do not edit by hand: regenerate after changing dependencies or the Rust toolchain.\n\n",
        inp.cli_version
    ));
    o.push_str("| | |\n|---|---|\n");
    o.push_str(&format!("| Package | `{name} {ver}` |\n"));
    o.push_str(&format!("| Target | `{}` |\n", inp.target));
    o.push_str(&format!("| Cargo.lock SHA-256 | `{}` |\n", inp.lock_sha256));
    o.push_str(&format!("| License policy | {} |\n", inp.policy));
    o.push_str(&format!("| cargo-about | {CARGO_ABOUT_VERSION} |\n"));
    o.push_str(&format!("| Rust toolchain | `{}` |\n\n", inp.rustc_version));
    o.push_str(&format!(
        "This file covers the third-party components linked into the `{}` build of `{name}`: \
         the Rust crates listed below{}, and the Rust standard library. For components offered \
         under a choice of licenses, the license used for this distribution is listed. Crates \
         used only at compile time (procedural macros and build scripts) are not part of the \
         artifact; procedural macros are listed in the appendix without license texts.\n\n",
        inp.target,
        if inp.webview2.is_some() {
            ", the Microsoft WebView2 SDK loader"
        } else {
            ""
        }
    ));

    // Komponen.
    let index: BTreeMap<(&str, &Pkg), usize> = n
        .groups
        .iter()
        .enumerate()
        .flat_map(|(i, g)| g.used_by.iter().map(move |p| ((g.id.as_str(), p), i)))
        .collect();
    o.push_str(&format!("## Components ({})\n\n", n.components.len()));
    o.push_str("| Crate | Version | Declared license | License used |\n|---|---|---|---|\n");
    for (p, (expr, ids)) in &n.components {
        let used: Vec<String> = ids
            .iter()
            .map(|id| match index.get(&(id.as_str(), p)) {
                Some(i) => format!("[{id}](#{})", anchor(*i)),
                None => id.clone(),
            })
            .collect();
        o.push_str(&format!(
            "| `{}` | {} | {} | {} |\n",
            p.0,
            p.1,
            expr.replace('|', "\\|"),
            used.join(", ")
        ));
    }
    o.push('\n');

    o.push_str("## License texts\n\n");
    for (i, g) in n.groups.iter().enumerate() {
        o.push_str(&format!(
            "<a id=\"{}\"></a>\n### {}. {} ({})\n\nUsed by: {}\n\n",
            anchor(i),
            i + 1,
            g.name,
            g.id,
            g.used_by
                .iter()
                .map(|p| format!("`{}`", pkg_str(p)))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        block(&mut o, &g.text);
    }

    if !n.mpl.is_empty() {
        o.push_str("## Mozilla Public License 2.0: Source Code Form\n\n");
        o.push_str(
            "The components below are distributed in Executable Form under the Mozilla Public \
             License 2.0 (MPL-2.0). As required by section 3.2(a) of that license, their Source \
             Code Form is available, unmodified, from the locations below. The package checksum \
             is the one recorded in Cargo.lock for this build. The full MPL-2.0 text is included \
             in the license texts above.\n\n",
        );
        for (p, (sum, repo)) in &n.mpl {
            let repo = repo
                .as_ref()
                .map(|r| format!("; upstream repository: <{r}>"))
                .unwrap_or_default();
            o.push_str(&format!(
                "- `{n}`: <https://static.crates.io/crates/{n}/{n}-{v}.crate> \
                 (SHA-256 `{sum}`){repo}\n",
                n = p.0,
                v = p.1,
            ));
        }
        o.push('\n');
    }

    if let Some(ev) = &inp.webview2 {
        o.push_str(&format!("## Microsoft WebView2 SDK {WEBVIEW2_SDK}\n\n"));
        o.push_str(&format!(
            "This build statically links `WebView2LoaderStatic.lib` from the Microsoft WebView2 \
             SDK {WEBVIEW2_SDK}, shipped inside the `webview2-com-sys` {} crate. The SDK binaries \
             in that crate were verified to be byte-identical to the official NuGet package \
             `Microsoft.Web.WebView2` {WEBVIEW2_SDK} (SHA-256 of each binary checked when this \
             file was generated). The WebView2 Runtime itself is not included; it is provided \
             by the operating system. The SDK license and notice files follow.\n\n",
            ev.crate_version
        ));
        for (title, file) in [("LICENSE.txt", MS_LICENSE), ("NOTICE.txt", MS_NOTICE)] {
            o.push_str(&format!(
                "### Microsoft.Web.WebView2 {WEBVIEW2_SDK}: {title}\n\n"
            ));
            block(&mut o, text(file));
        }
    }

    o.push_str("## Rust standard library\n\n");
    o.push_str(&format!(
        "The Rust standard library is linked into every Rust program. The notice below is the \
         one shipped with the toolchain that generated this file (`{}`, \
         `share/doc/rust/COPYRIGHT-library.html`, SHA-256 `{}`), converted to plain text.\n\n",
        inp.rustc_version, inp.std_notice_sha256
    ));
    block(&mut o, &inp.std_notice);

    o.push_str("## Appendix: crates not linked into the artifact\n\n");
    if n.not_linked.is_empty() {
        o.push_str("None.\n");
    } else {
        o.push_str("| Crate | Version | Reason |\n|---|---|---|\n");
        for (p, why) in &n.not_linked {
            o.push_str(&format!("| `{}` | {} | {why} |\n", p.0, p.1));
        }
    }
    o
}

/// Teks dipatok berdasarkan nama berkasnya.
fn text(file: &str) -> &'static str {
    TEXTS
        .iter()
        .find(|(n, _)| *n == file)
        .map(|(_, t)| *t)
        .unwrap_or_default()
}

/// Verifikasi teks dipatok terhadap `licenses/texts/SHA256SUMS`.
pub fn verify_vendored() -> Result<()> {
    let sums: BTreeMap<&str, &str> = SHA256SUMS
        .lines()
        .filter_map(|l| {
            let (h, f) = l.split_once("  ")?;
            Some((f.trim(), h.trim()))
        })
        .collect();
    if sums.len() != TEXTS.len() {
        return Err(Error::new(
            "licenses/texts/SHA256SUMS tidak mencakup tepat semua teks dipatok",
        ));
    }
    for (name, body) in TEXTS {
        let got = sha256::hex(body.as_bytes());
        match sums.get(name) {
            Some(want) if *want == got => {}
            Some(want) => {
                return Err(Error::new(format!(
                    "teks dipatok {name} rusak: SHA-256 {got}, diharapkan {want}"
                ))
                .hint("periksa konversi baris (CRLF) saat checkout; lihat .gitattributes"))
            }
            None => return Err(Error::new(format!("{name} tidak ada di SHA256SUMS"))),
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// HTML → teks (notice pustaka standar Rust)

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find(';').filter(|e| *e <= 10);
        let decoded = end.and_then(|e| {
            let ent = &rest[1..e];
            let c = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some(' '),
                _ => ent
                    .strip_prefix("#x")
                    .or_else(|| ent.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            }?;
            Some((c, e))
        });
        match decoded {
            Some((c, e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Ubah HTML sederhana (berkas COPYRIGHT-library.html) menjadi teks: buang
/// `<head>`, `<style>`, `<script>` dan tag, decode entitas, rapikan baris
/// kosong. Isi teks (termasuk teks lisensi di `<pre>`) tidak diubah selain
/// spasi di akhir baris.
pub fn html_to_text(html: &str) -> String {
    let mut s = html.to_string();
    for tag in ["head", "style", "script"] {
        loop {
            let lower = s.to_ascii_lowercase();
            let Some(a) = lower.find(&format!("<{tag}")) else {
                break;
            };
            let close = format!("</{tag}>");
            let b = lower[a..]
                .find(&close)
                .map(|b| a + b + close.len())
                .unwrap_or(s.len());
            s.replace_range(a..b, "");
        }
    }
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match (in_tag, c) {
            (false, '<') => in_tag = true,
            (true, '>') => in_tag = false,
            (false, c) => out.push(c),
            _ => {}
        }
    }
    let text = unescape(&out);
    let mut lines: Vec<&str> = Vec::new();
    let mut blank = 0;
    for l in text.lines().map(str::trim_end) {
        if l.trim().is_empty() {
            blank += 1;
            if blank > 1 || lines.is_empty() {
                continue;
            }
        } else {
            blank = 0;
        }
        lines.push(l);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.join("\n") + "\n"
}

// ---------------------------------------------------------------------------
// I/O: alat, cargo, berkas

/// Opsi perintah `transcendence licenses`.
#[derive(Debug, Default)]
pub struct Options {
    pub target: Option<String>,
    pub package: Option<String>,
    pub output: Option<PathBuf>,
    pub config: Option<PathBuf>,
    pub no_install: bool,
}

fn output_of(cmd: &mut Command) -> Result<String> {
    let desc = crate::describe(cmd);
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error::new(format!("gagal menjalankan `{desc}`: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(Error::new(format!("`{desc}` gagal:\n{}", err.trim_end())));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn host_triple() -> Result<String> {
    let out = output_of(Command::new(rustc()).arg("-vV"))?;
    out.lines()
        .find_map(|l| l.strip_prefix("host: "))
        .map(|h| h.trim().to_string())
        .ok_or_else(|| Error::new("tidak dapat membaca host dari `rustc -vV`"))
}

fn rustc() -> String {
    std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into())
}

fn cargo_home() -> Option<PathBuf> {
    std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| PathBuf::from(h).join(".cargo"))
        })
}

/// Folder alat pribadi: `$CARGO_HOME/transcendence-tools/cargo-about-0.9.3`.
/// Tidak menimpa `cargo-about` milik pengguna di `~/.cargo/bin`.
pub fn tool_root() -> Option<PathBuf> {
    cargo_home().map(|h| {
        h.join("transcendence-tools")
            .join(format!("cargo-about-{CARGO_ABOUT_VERSION}"))
    })
}

fn about_version(bin: &Path) -> Option<String> {
    let out = Command::new(bin).arg("--version").output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Cari cargo-about 0.9.3: PATH, lalu folder alat pribadi; bila tidak ada,
/// pasang ke folder alat pribadi (`cargo install --locked`), kecuali
/// `--no-install`.
pub fn ensure_cargo_about(no_install: bool) -> Result<PathBuf> {
    let want = format!("cargo-about {CARGO_ABOUT_VERSION}");
    let exe = format!("cargo-about{}", std::env::consts::EXE_SUFFIX);
    let private = tool_root().map(|r| r.join("bin").join(&exe));
    let mut seen = Vec::new();
    for cand in std::iter::once(PathBuf::from(&exe)).chain(private.clone()) {
        match about_version(&cand) {
            Some(v) if v == want => return Ok(cand),
            Some(v) => seen.push(format!("{} = {v}", cand.display())),
            None => {}
        }
    }
    let install = format!(
        "cargo install cargo-about --version ={CARGO_ABOUT_VERSION} --locked --features cli"
    );
    let found = if seen.is_empty() {
        String::new()
    } else {
        format!(" (ditemukan: {})", seen.join(", "))
    };
    if no_install {
        return Err(Error::new(format!(
            "cargo-about {CARGO_ABOUT_VERSION} tidak ditemukan{found}"
        ))
        .hint(format!(
            "{install}\natau jalankan tanpa --no-install agar dipasang otomatis"
        )));
    }
    let root = tool_root().ok_or_else(|| {
        Error::new("folder alat tidak dapat ditentukan (CARGO_HOME/HOME tidak ada)")
            .hint(install.clone())
    })?;
    errln!(
        "[transcendence licenses] cargo-about {CARGO_ABOUT_VERSION} belum terpasang{found}; \
         memasang versi terpatok ke {} (sekali saja, butuh jaringan)...",
        root.display()
    );
    crate::run(
        Command::new("cargo")
            .args([
                "install",
                "cargo-about",
                "--version",
                &format!("={CARGO_ABOUT_VERSION}"),
                "--locked",
                "--features",
                "cli",
                "--root",
            ])
            .arg(&root),
    )?;
    let bin = root.join("bin").join(&exe);
    match about_version(&bin) {
        Some(v) if v == want => Ok(bin),
        other => Err(Error::new(format!(
            "pemasangan cargo-about menghasilkan versi tak terduga: {other:?}"
        ))),
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<TempDir> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let p = std::env::temp_dir().join(format!(
            "transcendence-licenses-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&p)
            .map_err(|e| Error::new(format!("gagal membuat {}: {e}", p.display())))?;
        Ok(TempDir(p))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, body: &[u8]) -> Result<()> {
    fs::write(path, body).map_err(|e| Error::new(format!("gagal menulis {}: {e}", path.display())))
}

/// Path untuk TOML (garis miring maju; aman di Windows).
fn toml_path(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}

/// Error untuk cargo-about yang keluar dengan kode non-zero.
pub fn about_failure(code: Option<i32>, stderr: &str) -> Error {
    let why = if stderr.contains("failed to satisfy license requirements") {
        "ada lisensi yang tidak diterima kebijakan (tidak dikenal atau di luar daftar `accepted`)"
    } else if stderr.contains("unable to synthesize license expression") {
        "ada paket tanpa `license` dan tanpa berkas lisensi"
    } else {
        "lihat keluaran cargo-about di bawah"
    };
    let detail: Vec<&str> = stderr
        .lines()
        .filter(|l| !l.contains("not present in the graph") && !l.trim().is_empty())
        .collect();
    Error::new(format!(
        "cargo-about gagal (kode {}): {why}\n{}",
        code.unwrap_or(-1),
        detail.join("\n")
    ))
    .hint(
        "lisensi yang diterima = `[licenses] allow` di deny.toml framework; \
         aplikasi Anda sendiri harus `publish = false` atau punya `license`; \
         tidak ada berkas yang ditulis",
    )
}

/// Jalankan perintah `transcendence licenses`.
pub fn run(opts: &Options) -> Result<()> {
    verify_vendored()?;
    let target = match &opts.target {
        Some(t) => t.clone(),
        None => host_triple()?,
    };
    check_target(&target)?;
    let name = crate::project::package_name(opts.package.as_deref())?;

    errln!("[transcendence licenses] {name} untuk {target}");
    crate::run(
        Command::new("cargo")
            // Tanpa `--target`: cargo-about menjalankan `cargo metadata`
            // offline untuk seluruh workspace (semua platform), jadi semua
            // paket di Cargo.lock harus sudah ada di cache.
            .args(["fetch", "--locked"])
            .stdout(Stdio::null()),
    )
    .map_err(|e| {
        e.hint("pastikan Cargo.lock mutakhir (`cargo generate-lockfile`) dan jaringan tersedia")
    })?;

    let meta_json = output_of(Command::new("cargo").args([
        "metadata",
        "--format-version",
        "1",
        "--locked",
        "--offline",
        "--filter-platform",
        &target,
    ]))?;
    let meta: serde_json::Value = serde_json::from_str(&meta_json)
        .map_err(|e| Error::new(format!("keluaran cargo metadata tidak valid: {e}")))?;
    let packages = meta["packages"].as_array().cloned().unwrap_or_default();
    let members: BTreeSet<&str> = meta["workspace_members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m.as_str())
        .collect();
    let root_pkg = packages
        .iter()
        .find(|p| p["name"] == name.as_str() && members.contains(p["id"].as_str().unwrap_or("")))
        .ok_or_else(|| Error::new(format!("paket {name} tidak ada di workspace")))?;
    let manifest = PathBuf::from(root_pkg["manifest_path"].as_str().unwrap_or_default());
    let package: Pkg = (
        name.clone(),
        root_pkg["version"].as_str().unwrap_or_default().to_string(),
    );
    // Paket `publish = false` = kode sendiri, bukan pihak ketiga.
    let private: BTreeSet<Pkg> = packages
        .iter()
        .filter(|p| p["publish"].as_array().is_some_and(|a| a.is_empty()))
        .filter_map(|p| {
            Some((
                p["name"].as_str()?.to_string(),
                p["version"].as_str()?.to_string(),
            ))
        })
        .collect();
    let workspace_root = PathBuf::from(meta["workspace_root"].as_str().unwrap_or("."));

    let tree = |edges: &str| -> Result<BTreeSet<Pkg>> {
        let out = output_of(Command::new("cargo").args([
            "tree",
            "-e",
            edges,
            "--target",
            &target,
            "-p",
            &name,
            "--prefix",
            "none",
            "-f",
            "{p}",
            "--locked",
            "--offline",
        ]))?;
        Ok(parse_tree(&out)
            .into_iter()
            .filter(|p| *p != package && !private.contains(p))
            .collect())
    };
    let linked = tree("normal,no-proc-macro")?;
    let normal = tree("normal")?;

    let about_bin = ensure_cargo_about(opts.no_install)?;
    let tmp = TempDir::new()?;
    let texts_dir = tmp.0.join("texts");
    fs::create_dir_all(&texts_dir)
        .map_err(|e| Error::new(format!("gagal membuat {}: {e}", texts_dir.display())))?;
    for (file, body) in TEXTS {
        write(&texts_dir.join(file), body.as_bytes())?;
    }
    let (config_src, policy) = match &opts.config {
        None => (
            ABOUT_TOML.to_string(),
            format!(
                "built-in (`about.toml` SHA-256 `{}`)",
                sha256::hex(ABOUT_TOML.as_bytes())
            ),
        ),
        Some(p) => {
            let s = fs::read_to_string(p)
                .map_err(|e| Error::new(format!("gagal membaca {}: {e}", p.display())))?;
            let policy = format!(
                "custom (`about.toml` SHA-256 `{}`)",
                sha256::hex(s.as_bytes())
            );
            (s, policy)
        }
    };
    let config = config_src.replace(LICENSES_DIR_TOKEN, &toml_path(&texts_dir));
    let clarified = clarified_paths(&config).map_err(Error::new)?;
    let cfg_path = tmp.0.join("about.toml");
    write(&cfg_path, config.as_bytes())?;
    let json_path = tmp.0.join("about.json");

    let out = Command::new(&about_bin)
        .args([
            "--color",
            "never",
            "generate",
            "--format",
            "json",
            "--fail",
            "--locked",
            "--offline",
            "--target",
            &target,
        ])
        .arg("-c")
        .arg(&cfg_path)
        .arg("-m")
        .arg(&manifest)
        .arg("-o")
        .arg(&json_path)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error::new(format!("gagal menjalankan cargo-about: {e}")))?;
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    if !out.status.success() {
        return Err(about_failure(out.status.code(), &stderr));
    }
    let json = fs::read_to_string(&json_path)
        .map_err(|e| Error::new(format!("hasil cargo-about tidak terbaca: {e}")))?;
    let about = parse_about_json(&json).map_err(Error::new)?;

    let lock = fs::read_to_string(workspace_root.join("Cargo.lock"))
        .map_err(|e| Error::new(format!("Cargo.lock tidak terbaca: {e}")))?;

    let rustc_version = output_of(Command::new(rustc()).arg("-V"))?
        .trim()
        .to_string();
    let sysroot = output_of(Command::new(rustc()).args(["--print", "sysroot"]))?;
    let std_html_path = Path::new(sysroot.trim()).join("share/doc/rust/COPYRIGHT-library.html");
    let std_html = fs::read(&std_html_path).map_err(|e| {
        Error::new(format!(
            "notice pustaka standar Rust tidak ditemukan ({}): {e}",
            std_html_path.display()
        ))
        .hint("berkas ini dibawa komponen `rustc` sejak Rust 1.81; perbarui toolchain")
    })?;

    let webview2 = if target.ends_with("-windows-msvc") {
        packages
            .iter()
            .find(|p| {
                p["name"] == "webview2-com-sys"
                    && linked
                        .iter()
                        .any(|l| l.0 == "webview2-com-sys" && p["version"] == l.1.as_str())
            })
            .map(|p| {
                let dir = Path::new(p["manifest_path"].as_str().unwrap_or_default())
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_default();
                WebView2Evidence {
                    crate_version: p["version"].as_str().unwrap_or_default().to_string(),
                    binaries: WEBVIEW2_BINARIES
                        .iter()
                        .filter_map(|(rel, _)| {
                            let body = fs::read(dir.join(rel)).ok()?;
                            Some((rel.to_string(), sha256::hex(&body)))
                        })
                        .collect(),
                }
            })
    } else {
        None
    };

    let inputs = Inputs {
        package,
        target: target.clone(),
        linked,
        normal,
        about,
        about_stderr: stderr,
        clarified,
        lock_checksums: lock_checksums(&lock),
        lock_sha256: sha256::hex(lock.as_bytes()),
        policy,
        rustc_version,
        std_notice: html_to_text(&String::from_utf8_lossy(&std_html)),
        std_notice_sha256: sha256::hex(&std_html),
        cli_version: crate::VERSION.to_string(),
        webview2,
    };
    let notice = validate(&inputs)?;
    let doc = render(&inputs, &notice);
    if let Some(ph) = find_placeholder(&doc) {
        return Err(Error::new(format!(
            "hasil notice memuat placeholder {ph:?}; tidak ada berkas yang ditulis"
        )));
    }

    match &opts.output {
        None => outln!("{}", doc.trim_end()),
        Some(path) => {
            // Tulis atomik: berkas lama tidak tersisa setengah jadi.
            let tmp_out = path.with_extension("tmp-transcendence");
            write(&tmp_out, doc.as_bytes())?;
            fs::rename(&tmp_out, path).map_err(|e| {
                let _ = fs::remove_file(&tmp_out);
                Error::new(format!("gagal menulis {}: {e}", path.display()))
            })?;
            errln!(
                "[transcendence licenses] {} ditulis: {} komponen, {} teks lisensi.",
                path.display(),
                notice.components.len(),
                notice.groups.len()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(n: &str, v: &str) -> Pkg {
        (n.to_string(), v.to_string())
    }

    const MIT: &str = "MIT License\n\nCopyright (c) 2020 Someone\n\nPermission is hereby granted";

    fn lic(id: &str, text: &str, src: Option<&str>, used_by: &[Pkg]) -> LicenseText {
        LicenseText {
            id: id.into(),
            name: format!("{id} License"),
            text: text.into(),
            source_path: src.map(String::from),
            used_by: used_by.to_vec(),
        }
    }

    /// Notice pustaka standar dari toolchain yang sedang dipakai harus
    /// terkonversi tanpa kehilangan isi. Format berkas ini berubah besar di
    /// Rust 1.100 (25 → 141 crate di "Out-of-tree dependencies"); tes ini
    /// menjaga agar perubahan format berikutnya terdeteksi. Pembanding
    /// sengaja memakai jalur dekode terpisah dari `html_to_text`.
    #[test]
    fn toolchain_std_notice_converts_losslessly() {
        let Ok(sysroot) = output_of(Command::new(rustc()).args(["--print", "sysroot"])) else {
            eprintln!("rustc tidak tersedia; dilewati");
            return;
        };
        let path = Path::new(sysroot.trim()).join("share/doc/rust/COPYRIGHT-library.html");
        let Ok(html) = fs::read_to_string(&path) else {
            eprintln!("{} tidak ada; dilewati", path.display());
            return;
        };
        let text = html_to_text(&html);

        // Setiap crate hulu yang dicantumkan ada di teks.
        let crates: Vec<&str> = html
            .split("\u{1F4E6} ")
            .skip(1)
            .map(|c| c.split("</h3>").next().unwrap().trim())
            .collect();
        assert!(
            !crates.is_empty(),
            "tidak ada entri crate di {}",
            path.display()
        );
        for c in &crates {
            assert!(text.contains(c), "crate {c} hilang dari notice std");
        }

        // Isi <body> tanpa tag, dengan dekode entitas sederhana, sama dengan
        // hasil konversi (spasi diabaikan).
        let body = html
            .split_once("<body")
            .unwrap()
            .1
            .split_once('>')
            .unwrap()
            .1;
        let mut stripped = String::new();
        let mut in_tag = false;
        for c in body.chars() {
            match c {
                '<' => in_tag = true,
                '>' if in_tag => in_tag = false,
                c if !in_tag => stripped.push(c),
                _ => {}
            }
        }
        let mut reference = String::new();
        let mut rest = stripped.as_str();
        while let Some(i) = rest.find("&#") {
            reference.push_str(&rest[..i]);
            let end = rest[i..].find(';').expect("entitas tanpa ';'") + i;
            let n: u32 = rest[i + 2..end].parse().expect("entitas numerik desimal");
            reference.push(char::from_u32(n).unwrap());
            rest = &rest[end + 1..];
        }
        reference.push_str(rest);
        let reference = reference
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&amp;", "&");
        let squash = |s: &str| s.split_whitespace().collect::<String>();
        assert_eq!(
            squash(&text),
            squash(&reference),
            "konversi notice std ({}) tidak sama dengan isi HTML",
            path.display()
        );
    }

    /// Masukan sah minimal: aplikasi `app` dengan satu crate ter-link `a`
    /// dan satu proc-macro `m`.
    fn base() -> Inputs {
        let a = p("a", "1.0.0");
        let m = p("m", "0.1.0");
        let mut about = AboutReport::default();
        about.crates.insert(a.clone(), "MIT".into());
        about.crates.insert(m.clone(), "MIT".into());
        about.licenses = vec![lic(
            "MIT",
            MIT,
            Some("/reg/a-1.0.0/LICENSE"),
            &[a.clone(), m.clone()],
        )];
        Inputs {
            package: p("app", "0.1.0"),
            target: "x86_64-unknown-linux-gnu".into(),
            linked: [a.clone()].into(),
            normal: [a, m].into(),
            about,
            std_notice: "Rust std notice\n".into(),
            rustc_version: "rustc 1.0.0".into(),
            cli_version: "0.1.0".into(),
            ..Default::default()
        }
    }

    fn err(inp: &Inputs) -> String {
        validate(inp).unwrap_err().to_string()
    }

    #[test]
    fn valid_input_renders_and_separates_host_crates() {
        let inp = base();
        let n = validate(&inp).unwrap();
        assert_eq!(n.components.len(), 1);
        assert_eq!(
            n.not_linked.get(&p("m", "0.1.0")).copied(),
            Some("procedural macro or one of its dependencies (runs on the build host only)")
        );
        let doc = render(&inp, &n);
        assert!(
            doc.contains("| `a` | 1.0.0 | MIT | [MIT](#license-1) |"),
            "{doc}"
        );
        assert!(doc.contains("Used by: `a 1.0.0`\n"), "{doc}");
        assert!(!doc.contains("Used by: `a 1.0.0`, `m"), "{doc}");
        assert!(doc.contains("| `m` | 0.1.0 | procedural macro"), "{doc}");
        assert!(doc.contains("## Rust standard library"));
    }

    #[test]
    fn output_is_reproducible_and_order_independent() {
        let mut a = base();
        a.about.crates.insert(p("b", "2.0.0"), "Apache-2.0".into());
        a.linked.insert(p("b", "2.0.0"));
        a.about.licenses.push(lic(
            "Apache-2.0",
            "Apache License",
            Some("/reg/b/LICENSE"),
            &[p("b", "2.0.0")],
        ));
        let mut b = a.clone();
        b.about.licenses.reverse();
        let ra = render(&a, &validate(&a).unwrap());
        let rb = render(&b, &validate(&b).unwrap());
        assert_eq!(ra, rb);
        assert_eq!(ra, render(&a, &validate(&a).unwrap()));
    }

    #[test]
    fn bad_checksum_fails() {
        // cargo-about 0.9.3: WARN + teks generik, kode keluar 0.
        let mut inp = base();
        inp.about_stderr = "2026 [\u{1b}[33mWARN\u{1b}[0m] failed to validate all files \
                            specified in clarification for crate a 1.0.0: checksum mismatch\u{1b}[0m"
            .into();
        inp.about.licenses[0].source_path = None;
        inp.clarified
            .insert("a".into(), vec!["/tmp/x/texts/a-LICENSE".into()]);
        let e = err(&inp);
        assert!(e.contains("checksum klarifikasi tidak cocok"), "{e}");
        assert!(e.contains("generik"), "{e}");
    }

    #[test]
    fn clarification_not_applied_fails() {
        let mut inp = base();
        inp.clarified
            .insert("a".into(), vec!["/tmp/x/texts/a-LICENSE".into()]);
        let e = err(&inp);
        assert!(e.contains("klarifikasi tidak diterapkan"), "{e}");
        inp.about.licenses[0].source_path = Some("/tmp/x/texts/a-LICENSE".into());
        assert!(validate(&inp).is_ok());
    }

    #[test]
    fn placeholder_fails() {
        let mut inp = base();
        inp.about.licenses[0].text =
            "MIT License\n\nCopyright (c) <year> <copyright holders>\n".into();
        let e = err(&inp);
        assert!(e.contains("placeholder \"<year>\""), "{e}");
        // Appendix resmi Apache-2.0 bukan placeholder.
        assert_eq!(
            find_placeholder("Copyright [yyyy] [name of copyright owner]"),
            None
        );
        assert_eq!(find_placeholder("Copyright (C) [YEAR] x"), Some("[year]"));
    }

    #[test]
    fn missing_crate_or_text_is_incomplete() {
        let mut inp = base();
        inp.linked.insert(p("z", "9.0.0"));
        let e = err(&inp);
        assert!(e.contains("notice tidak lengkap: z 9.0.0"), "{e}");
        let mut inp = base();
        inp.about.licenses[0].used_by.retain(|u| u.0 != "a");
        let e = err(&inp);
        assert!(e.contains("tidak ada teks lisensi untuk a 1.0.0"), "{e}");
    }

    #[test]
    fn vendored_text_is_pinned_to_versions() {
        let mut inp = base();
        let w = p("webview2-com", "0.40.0");
        inp.linked.insert(w.clone());
        inp.about.crates.insert(w.clone(), "MIT".into());
        inp.about
            .licenses
            .push(lic("MIT", MIT, Some("/t/texts/webview2-rs-LICENSE"), &[w]));
        let e = err(&inp);
        assert!(e.contains("hanya diverifikasi untuk versi 0.39.1"), "{e}");
    }

    #[test]
    fn objc2_never_allowed() {
        let mut inp = base();
        let o = p("objc2", "0.6.5");
        inp.linked.insert(o.clone());
        inp.about.crates.insert(o.clone(), "MIT".into());
        inp.about
            .licenses
            .push(lic("MIT", MIT, Some("/r/objc2"), &[o]));
        assert!(err(&inp).contains("TD-37 K1"));
    }

    #[test]
    fn mpl_needs_lock_checksum_and_gets_source_statement() {
        let mut inp = base();
        let o = p("option-ext", "0.2.0");
        inp.linked.insert(o.clone());
        inp.about.crates.insert(o.clone(), "MPL-2.0".into());
        inp.about
            .repository
            .insert(o.clone(), "https://example.invalid/option-ext".into());
        inp.about.licenses.push(lic(
            "MPL-2.0",
            "Mozilla Public License Version 2.0",
            Some("/r/option-ext-0.2.0/LICENSE.txt"),
            std::slice::from_ref(&o),
        ));
        assert!(err(&inp).contains("Source Code Form tidak dapat ditunjukkan"));
        inp.lock_checksums.insert(o, "abc123".into());
        let doc = render(&inp, &validate(&inp).unwrap());
        assert!(doc.contains(
            "- `option-ext`: <https://static.crates.io/crates/option-ext/option-ext-0.2.0.crate> \
             (SHA-256 `abc123`); upstream repository: <https://example.invalid/option-ext>"
        ));
    }

    fn webview2_input() -> Inputs {
        let mut inp = base();
        inp.target = "x86_64-pc-windows-msvc".into();
        let w = p("webview2-com-sys", "0.39.1");
        inp.linked.insert(w.clone());
        inp.about.crates.insert(w.clone(), "MIT".into());
        inp.about
            .licenses
            .push(lic("MIT", MIT, Some("/t/texts/webview2-rs-LICENSE"), &[w]));
        inp.webview2 = Some(WebView2Evidence {
            crate_version: "0.39.1".into(),
            binaries: WEBVIEW2_BINARIES
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
        });
        inp
    }

    #[test]
    fn webview2_microsoft_texts_and_k2_verification() {
        let inp = webview2_input();
        let doc = render(&inp, &validate(&inp).unwrap());
        assert!(doc.contains("## Microsoft WebView2 SDK 1.0.3800.47"));
        assert!(doc.contains(text(MS_LICENSE).trim_end()));
        assert!(doc.contains(text(MS_NOTICE).trim_end()));

        let mut bad = webview2_input();
        bad.webview2.as_mut().unwrap().binaries[5].1 = "00".into();
        assert!(err(&bad).contains("x64/WebView2LoaderStatic.lib: SHA-256 00"));
        let mut bad = webview2_input();
        bad.webview2.as_mut().unwrap().crate_version = "0.40.0".into();
        assert!(err(&bad).contains("webview2-com-sys 0.40.0 belum diverifikasi"));
        let mut bad = webview2_input();
        bad.webview2 = None;
        assert!(err(&bad).contains("K2"));
    }

    #[test]
    fn targets() {
        for t in SUPPORTED_TARGETS {
            assert!(check_target(t).is_ok(), "{t}");
        }
        for t in [
            "aarch64-apple-darwin",
            "x86_64-apple-darwin",
            "aarch64-apple-ios",
        ] {
            let e = check_target(t).unwrap_err().to_string();
            assert!(e.contains("TD-37 K1"), "{e}");
        }
        let e = check_target("x86_64-pc-windows-gnu")
            .unwrap_err()
            .to_string();
        assert!(e.contains("belum diaudit"), "{e}");
    }

    #[test]
    fn vendored_texts_match_sha256sums() {
        verify_vendored().unwrap();
        for (_, body) in TEXTS {
            assert!(!body.contains('\r'), "teks dipatok harus LF");
        }
    }

    #[test]
    fn config_clarifications_cover_vendored_texts() {
        let cfg = ABOUT_TOML.replace(LICENSES_DIR_TOKEN, "/x");
        let cl = clarified_paths(&cfg).unwrap();
        for (name, _) in VENDORED {
            let paths = cl.get(*name).unwrap_or_else(|| panic!("{name}"));
            assert!(paths.iter().all(|p| p.starts_with("/x/")), "{name}");
        }
        // Setiap klarifikasi berkas dipatok punya pin versi.
        for (name, paths) in &cl {
            if paths.iter().any(|p| p.starts_with("/x/")) {
                assert!(VENDORED.iter().any(|(n, _)| n == name), "{name}");
            }
        }
        // Checksum di about.toml = checksum di SHA256SUMS untuk berkas dipatok.
        let doc: toml::Table = cfg.parse().unwrap();
        for (name, _) in VENDORED {
            for f in doc[*name]["clarify"]["files"].as_array().unwrap() {
                let file = f["path"].as_str().unwrap().trim_start_matches("/x/");
                let sum = f["checksum"].as_str().unwrap();
                assert_eq!(sum, sha256::hex(text(file).as_bytes()), "{name}");
            }
        }
        assert!(OBJC2_CRATES.iter().all(|c| !cl.contains_key(*c)));
    }

    #[test]
    fn accepted_matches_deny_toml() {
        // Dibaca saat tes (bukan include_str!) agar paket crate tetap bisa
        // dikompilasi tanpa deny.toml milik repo framework.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deny.toml");
        let Ok(deny) = fs::read_to_string(&path) else {
            eprintln!(
                "lewati: {} tidak ada (bukan repo framework)",
                path.display()
            );
            return;
        };
        let doc: toml::Table = deny.parse().unwrap();
        let allow: Vec<String> = doc["licenses"]["allow"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        assert_eq!(accepted(ABOUT_TOML), allow);
    }

    #[test]
    fn tree_and_lock_parsing() {
        let t = parse_tree("a v1.0.0\nb v2.0.0 (/path/b)\na v1.0.0 (*)\n\n");
        assert_eq!(t, [p("a", "1.0.0"), p("b", "2.0.0")].into());
        let lock = "version = 4\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n\
                    source = \"registry+x\"\nchecksum = \"ff\"\n[[package]]\nname = \"b\"\n\
                    version = \"2.0.0\"\n";
        let sums = lock_checksums(lock);
        assert_eq!(sums.get(&p("a", "1.0.0")).map(String::as_str), Some("ff"));
        assert!(!sums.contains_key(&p("b", "2.0.0")));
    }

    #[test]
    fn about_json_parsing() {
        let j = r#"{"overview":[],"crates":[{"package":{"name":"a","version":"1.0.0",
            "repository":"https://r"},"license":"MIT"}],"licenses":[{"name":"MIT License",
            "id":"MIT","text":"t","source_path":null,"used_by":[{"crate":{"name":"a",
            "version":"1.0.0"}}]}]}"#;
        let r = parse_about_json(j).unwrap();
        assert_eq!(r.crates[&p("a", "1.0.0")], "MIT");
        assert_eq!(r.repository[&p("a", "1.0.0")], "https://r");
        assert_eq!(r.licenses[0].source_path, None);
        assert_eq!(r.licenses[0].used_by, vec![p("a", "1.0.0")]);
        assert!(parse_about_json("{}").is_err());
    }

    #[test]
    fn html_conversion() {
        let h = "<html><head><title>x</title><style>p{}</style></head><body>\
                 <h1>Title &amp; more</h1>\n\n\n\n<pre>a &lt;b&gt; &#169; &#x41;</pre>\n</body></html>";
        assert_eq!(html_to_text(h), "Title & more\n\na <b> © A\n");
        assert_eq!(unescape("x &unknown; &"), "x &unknown; &");
    }

    #[test]
    fn fences_outgrow_backticks() {
        assert_eq!(fence("plain"), "```");
        assert_eq!(fence("a ```` b"), "`````");
    }
}
