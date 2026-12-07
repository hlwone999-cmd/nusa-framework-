//! `transcendence doctor`: periksa toolchain dan dependensi platform, dengan saran
//! perbaikan. Pemeriksaan untuk platform host (desktop) dan web bersifat
//! wajib; Android/iOS hanya informasi (keduanya masih experimental, ADR-007).

use std::path::Path;
use std::process::Command;

use crate::project;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    /// Tidak memblokir (mis. opsional atau platform experimental).
    Warn,
    /// Memblokir build untuk platform host atau web.
    Fail,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub group: &'static str,
    pub name: String,
    pub status: Status,
    pub detail: String,
    pub hint: Option<String>,
}

fn check(group: &'static str, name: &str, status: Status, detail: impl Into<String>) -> Check {
    Check {
        group,
        name: name.into(),
        status,
        detail: detail.into(),
        hint: None,
    }
}

impl Check {
    fn hint(mut self, h: impl Into<String>) -> Self {
        self.hint = Some(h.into());
        self
    }
}

/// Jalankan program dan ambil stdout (atau stderr bila stdout kosong).
pub fn probe(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        Some(String::from_utf8_lossy(&out.stderr).trim().to_string())
    } else {
        Some(s)
    }
}

// --- Pemeriksaan murni (diuji tanpa menjalankan program) -----------------

pub fn rust_check(rustc: Option<&str>, cargo: Option<&str>) -> Check {
    match (rustc, cargo) {
        (Some(r), Some(_)) => check("Rust", "rustc & cargo", Status::Ok, r),
        _ => check("Rust", "rustc & cargo", Status::Fail, "tidak ditemukan")
            .hint("pasang Rust: https://rustup.rs"),
    }
}

/// `installed` = daftar dari `rustup target list --installed` (None bila
/// rustup tidak ada).
pub fn target_check(
    group: &'static str,
    target: &str,
    installed: Option<&str>,
    required: bool,
) -> Check {
    let missing = if required { Status::Fail } else { Status::Warn };
    match installed {
        Some(list) if list.lines().any(|l| l.trim() == target) => {
            check(group, target, Status::Ok, "terpasang")
        }
        Some(_) => check(group, target, missing, "belum terpasang")
            .hint(format!("rustup target add {target}")),
        None => check(
            group,
            target,
            Status::Warn,
            "rustup tidak ditemukan; tidak bisa diperiksa",
        )
        .hint(format!(
            "pastikan target {target} tersedia di toolchain Anda"
        )),
    }
}

pub fn wasm_bindgen_check(cli: Option<&str>, lock: Option<&str>) -> Check {
    match project::check_wasm_bindgen(cli, lock) {
        Ok(()) => check(
            "Web",
            "wasm-bindgen CLI",
            Status::Ok,
            match (cli, lock) {
                (Some(c), Some(_)) => format!("{c} (sama dengan Cargo.lock)"),
                (Some(c), None) => format!("{c} (tidak ada Cargo.lock untuk dibandingkan)"),
                _ => String::new(),
            },
        ),
        Err(e) => {
            let c = check("Web", "wasm-bindgen CLI", Status::Fail, e.message);
            match e.hint {
                Some(h) => c.hint(h),
                None => c,
            }
        }
    }
}

/// `pkg-config --modversion` untuk tiap pustaka (None = tidak ada).
pub fn linux_webview_check(libs: &[(&str, Option<String>)]) -> Vec<Check> {
    libs.iter()
        .map(|(lib, v)| match v {
            Some(v) => check("Desktop (Linux)", lib, Status::Ok, v.clone()),
            None => check("Desktop (Linux)", lib, Status::Fail, "tidak ditemukan").hint(
                "Debian/Ubuntu: sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev \
                 libsoup-3.0-dev pkg-config\nFedora: sudo dnf install webkit2gtk4.1-devel \
                 gtk3-devel libsoup3-devel",
            ),
        })
        .collect()
}

pub fn webview2_check(version: Option<&str>) -> Check {
    match version {
        Some(v) => check("Desktop (Windows)", "WebView2 Runtime", Status::Ok, v),
        None => check(
            "Desktop (Windows)",
            "WebView2 Runtime",
            Status::Fail,
            "tidak ditemukan",
        )
        .hint("pasang Evergreen Runtime: https://developer.microsoft.com/microsoft-edge/webview2/"),
    }
}

pub fn xcode_check(path: Option<&str>, required: bool) -> Check {
    match path {
        Some(p) => check(
            "Desktop (macOS)",
            "Xcode / Command Line Tools",
            Status::Ok,
            p,
        ),
        None => check(
            "Desktop (macOS)",
            "Xcode / Command Line Tools",
            if required { Status::Fail } else { Status::Warn },
            "tidak ditemukan",
        )
        .hint("xcode-select --install"),
    }
}

/// Android: `sdk`/`ndk` = path dari variabel lingkungan yang ada di disk.
pub fn android_checks(sdk: Option<&Path>, ndk: Option<&Path>) -> Vec<Check> {
    let g = "Android (experimental)";
    vec![
        match sdk {
            Some(p) => check(g, "Android SDK", Status::Ok, p.display().to_string()),
            None => check(
                g,
                "Android SDK",
                Status::Warn,
                "ANDROID_HOME/ANDROID_SDK_ROOT tidak diatur",
            )
            .hint("pasang Android Studio, lalu set ANDROID_HOME"),
        },
        match ndk {
            Some(p) => check(g, "Android NDK", Status::Ok, p.display().to_string()),
            None => check(
                g,
                "Android NDK",
                Status::Warn,
                "ANDROID_NDK_HOME tidak diatur",
            )
            .hint(
                "pasang NDK lewat SDK Manager, lalu set ANDROID_NDK_HOME (dibutuhkan fitur http)",
            ),
        },
    ]
}

// --- Probe sistem ---------------------------------------------------------

fn env_dir(vars: &[&str]) -> Option<std::path::PathBuf> {
    vars.iter()
        .filter_map(std::env::var_os)
        .map(std::path::PathBuf::from)
        .find(|p| p.is_dir())
}

/// cargo-about untuk `transcendence licenses` (opsional: dipasang otomatis
/// ke folder alat pribadi saat perintah itu pertama kali dijalankan).
/// `found` = keluaran `--version` dari PATH atau folder alat pribadi.
pub fn cargo_about_check(found: &[String]) -> Check {
    let want = format!("cargo-about {}", crate::licenses::CARGO_ABOUT_VERSION);
    if found.contains(&want) {
        return check("Lisensi (opsional)", "cargo-about", Status::Ok, want);
    }
    let detail = match found.first() {
        Some(v) => format!("{v} (dibutuhkan {})", crate::licenses::CARGO_ABOUT_VERSION),
        None => "tidak ditemukan".to_string(),
    };
    check("Lisensi (opsional)", "cargo-about", Status::Warn, detail).hint(format!(
        "hanya untuk `transcendence licenses`, yang memasangnya otomatis; \
         manual: cargo install cargo-about --version ={} --locked --features cli",
        crate::licenses::CARGO_ABOUT_VERSION
    ))
}

pub fn run_checks() -> Vec<Check> {
    let mut out = vec![rust_check(
        probe("rustc", &["--version"]).as_deref(),
        probe("cargo", &["--version"]).as_deref(),
    )];
    let installed = probe("rustup", &["target", "list", "--installed"]);
    out.push(target_check(
        "Web",
        "wasm32-unknown-unknown",
        installed.as_deref(),
        true,
    ));
    let lock = project::read_lock().and_then(|l| project::lock_version(&l, "wasm-bindgen"));
    out.push(wasm_bindgen_check(
        project::wasm_bindgen_cli_version().as_deref(),
        lock.as_deref(),
    ));

    let mut about = Vec::new();
    about.extend(probe("cargo-about", &["--version"]));
    if let Some(root) = crate::licenses::tool_root() {
        let bin = root
            .join("bin")
            .join(format!("cargo-about{}", std::env::consts::EXE_SUFFIX));
        about.extend(probe(&bin.to_string_lossy(), &["--version"]));
    }
    out.push(cargo_about_check(&about));

    if cfg!(target_os = "linux") {
        let libs: Vec<(&str, Option<String>)> = ["webkit2gtk-4.1", "gtk+-3.0", "libsoup-3.0"]
            .into_iter()
            .map(|l| (l, probe("pkg-config", &["--modversion", l])))
            .collect();
        out.extend(linux_webview_check(&libs));
        out.push(match probe("which", &["xdg-open"]) {
            Some(p) => check("Desktop (Linux)", "xdg-open", Status::Ok, p),
            None => check(
                "Desktop (Linux)",
                "xdg-open",
                Status::Warn,
                "tidak ditemukan",
            )
            .hint("dibutuhkan device::open_url; pasang xdg-utils"),
        });
    }
    if cfg!(target_os = "windows") {
        let key = r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
        let v = probe("reg", &["query", key, "/v", "pv"]).and_then(|s| {
            s.split_whitespace()
                .last()
                .filter(|v| v.contains('.'))
                .map(String::from)
        });
        out.push(webview2_check(v.as_deref()));
    }
    if cfg!(target_os = "macos") {
        out.push(xcode_check(probe("xcode-select", &["-p"]).as_deref(), true));
    }

    out.extend(android_checks(
        env_dir(&["ANDROID_HOME", "ANDROID_SDK_ROOT"]).as_deref(),
        env_dir(&["ANDROID_NDK_HOME", "NDK_HOME"]).as_deref(),
    ));
    out.push(target_check(
        "Android (experimental)",
        "aarch64-linux-android",
        installed.as_deref(),
        false,
    ));
    if cfg!(target_os = "macos") {
        out.push(target_check(
            "iOS (experimental)",
            "aarch64-apple-ios",
            installed.as_deref(),
            false,
        ));
    }
    out
}

/// Cetak laporan; mengembalikan `true` bila tidak ada pemeriksaan `Fail`.
pub fn report(checks: &[Check]) -> bool {
    let mut group = "";
    for c in checks {
        if c.group != group {
            group = c.group;
            outln!("\n{group}");
        }
        let mark = match c.status {
            Status::Ok => "ok  ",
            Status::Warn => "!   ",
            Status::Fail => "GAGAL",
        };
        outln!("  [{mark}] {}: {}", c.name, c.detail);
        if c.status != Status::Ok {
            if let Some(h) = &c.hint {
                for line in h.lines() {
                    outln!("          → {line}");
                }
            }
        }
    }
    let fails = checks.iter().filter(|c| c.status == Status::Fail).count();
    let warns = checks.iter().filter(|c| c.status == Status::Warn).count();
    outln!(
        "\n{} gagal, {} peringatan. Android/iOS masih experimental (belum ada bukti build → install → runtime).",
        fails, warns
    );
    fails == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_and_targets() {
        assert_eq!(
            rust_check(Some("rustc 1.97.0"), Some("cargo")).status,
            Status::Ok
        );
        assert_eq!(rust_check(None, Some("cargo")).status, Status::Fail);
        let list = "x86_64-unknown-linux-gnu\nwasm32-unknown-unknown\n";
        assert_eq!(
            target_check("Web", "wasm32-unknown-unknown", Some(list), true).status,
            Status::Ok
        );
        let c = target_check("Web", "wasm32-unknown-unknown", Some("x86_64"), true);
        assert_eq!(c.status, Status::Fail);
        assert_eq!(
            c.hint.as_deref(),
            Some("rustup target add wasm32-unknown-unknown")
        );
        assert_eq!(
            target_check("A", "aarch64-linux-android", Some(""), false).status,
            Status::Warn,
            "target mobile tidak memblokir"
        );
        assert_eq!(target_check("Web", "x", None, true).status, Status::Warn);
    }

    #[test]
    fn wasm_bindgen_mismatch_fails_with_exact_install_command() {
        assert_eq!(
            wasm_bindgen_check(Some("0.2.130"), Some("0.2.130")).status,
            Status::Ok
        );
        let c = wasm_bindgen_check(Some("0.2.99"), Some("0.2.130"));
        assert_eq!(c.status, Status::Fail);
        assert!(c.hint.unwrap().contains("--version 0.2.130"));
        assert_eq!(wasm_bindgen_check(None, None).status, Status::Fail);
    }

    #[test]
    fn cargo_about_is_optional_and_pinned() {
        let ok = cargo_about_check(&["cargo-about 0.9.3".into()]);
        assert_eq!(ok.status, Status::Ok);
        let old = cargo_about_check(&["cargo-about 0.8.0".into()]);
        assert_eq!(old.status, Status::Warn);
        assert!(old.detail.contains("dibutuhkan 0.9.3"), "{}", old.detail);
        let none = cargo_about_check(&[]);
        assert_eq!(none.status, Status::Warn);
        assert!(none.hint.unwrap().contains("--version =0.9.3 --locked"));
        // Versi lain di PATH tidak menutupi versi benar di folder alat pribadi.
        let both = cargo_about_check(&["cargo-about 0.8.0".into(), "cargo-about 0.9.3".into()]);
        assert_eq!(both.status, Status::Ok);
    }

    #[test]
    fn platform_checks() {
        let c = linux_webview_check(&[("webkit2gtk-4.1", Some("2.44".into())), ("gtk+-3.0", None)]);
        assert_eq!(c[0].status, Status::Ok);
        assert_eq!(c[1].status, Status::Fail);
        assert!(c[1]
            .hint
            .as_deref()
            .unwrap()
            .contains("libwebkit2gtk-4.1-dev"));
        assert_eq!(webview2_check(None).status, Status::Fail);
        assert_eq!(webview2_check(Some("120.0")).status, Status::Ok);
        assert_eq!(xcode_check(None, true).status, Status::Fail);
        let a = android_checks(None, Some(Path::new("/ndk")));
        assert_eq!((a[0].status, a[1].status), (Status::Warn, Status::Ok));
    }

    #[test]
    fn report_fails_only_on_fail() {
        let ok = check("G", "a", Status::Ok, "");
        let warn = check("G", "b", Status::Warn, "");
        assert!(report(&[ok.clone(), warn]));
        assert!(!report(&[ok, check("G", "c", Status::Fail, "")]));
    }
}
