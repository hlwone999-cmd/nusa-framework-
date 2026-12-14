//! CLI Nusa. Lihat `docs/cli.md` untuk dokumentasi lengkap.
//!
//! Kode keluar: 0 = berhasil, 1 = perintah gagal, 2 = pemakaian salah,
//! 130 = dihentikan Ctrl+C.

#[macro_use]
mod out;

mod args;
mod doctor;
mod error;
mod licenses;
mod project;
mod serve;
mod sha256;
mod template;
mod watch;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{exit, Child, Command};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use args::{Args, Spec};
use error::{Error, Result};
use transcendence_core::resource::{ResourceKind, ResourcePolicy};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const WASM_TARGET: &str = "wasm32-unknown-unknown";

const USAGE: &str =
    "Transcendence Framework (perintah `transcendence`) — satu kode Rust untuk desktop dan web.

Penggunaan: transcendence <perintah> [opsi]

Perintah:
  new <nama> [--transcendence-path <dir>]   Buat proyek baru (dengan contoh tes)
  run [-p <paket>] [--release]              Jalankan sebagai aplikasi desktop
  build web [-p <paket>] [--release]        Build versi web ke dist/
  build desktop [-p <paket>] [--release]    Build aplikasi desktop
  serve [dir] [--port <port>] [--allow-origin <origin[,origin]>]
                                            Sajikan dist/ di http://localhost:8080
  dev [-p <paket>] [--poll]                 Desktop: build & jalankan ulang saat kode berubah
  dev web [-p <paket>] [--port <port>] [--poll] [--allow-origin <origin[,origin]>]
                                            Web: build ulang & muat ulang browser otomatis
  test [-p <paket>] [--release] [-- <arg>]  Jalankan tes (cargo test)
  doctor                                    Periksa toolchain & dependensi platform
  licenses [-p <paket>] [--target <triple>] [--output <file>] [--config <about.toml>] [--no-install]
                                            Buat notice lisensi pihak ketiga per target
                                            (opsional; tidak mengubah build)
  info                                      Ringkasan proyek dan toolchain
  clean [-p <paket>] [--all]                Hapus dist/ dan hasil build paket

Opsi umum: -h/--help, -V/--version
Kode keluar: 0 berhasil, 1 gagal, 2 pemakaian salah, 130 Ctrl+C.";

const PKG: (&str, bool) = ("-p", true);
const RELEASE: (&str, bool) = ("--release", false);
const PORT: (&str, bool) = ("--port", true);
const POLL: (&str, bool) = ("--poll", false);
const ALLOW_ORIGIN: (&str, bool) = ("--allow-origin", true);

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    match dispatch(&raw) {
        Ok(()) => {
            // Output gagal ditulis karena error selain BrokenPipe (KB-14):
            // perintah dianggap gagal, bukan berhasil diam-diam.
            if out::failed() {
                exit(1);
            }
        }
        Err(e) => {
            errln!("error: {e}");
            exit(e.code);
        }
    }
}

fn dispatch(raw: &[String]) -> Result<()> {
    let Some(cmd) = raw.first() else {
        errln!("{USAGE}");
        return Err(Error::usage("perintah wajib diisi").hint("transcendence --help"));
    };
    let rest = &raw[1..];
    // `transcendence <perintah> --help` (sebelum `--`).
    if rest
        .iter()
        .take_while(|a| *a != "--")
        .any(|a| a == "-h" || a == "--help")
    {
        outln!("{USAGE}");
        return Ok(());
    }
    let parse = |spec: Spec, max: usize| -> Result<Args> {
        let a = Args::parse(rest, spec, max)?;
        if !a.rest.is_empty() && cmd != "test" {
            return Err(Error::usage(format!(
                "transcendence {cmd} tidak menerima argumen setelah `--`"
            )));
        }
        Ok(a)
    };
    match cmd.as_str() {
        "-h" | "--help" | "help" => {
            outln!("{USAGE}");
            Ok(())
        }
        "-V" | "--version" | "version" => {
            parse(&[], 0)?;
            outln!("transcendence {VERSION}");
            Ok(())
        }
        "new" => {
            let a = parse(&[("--transcendence-path", true)], 1)?;
            let name = a.pos(0).ok_or_else(|| {
                Error::usage("nama proyek wajib diisi").hint("transcendence new <nama>")
            })?;
            new_project(name, a.value("--transcendence-path"))
        }
        "run" => {
            let a = parse(&[PKG, RELEASE], 0)?;
            let mut cmd = cargo("run", a.value("-p"), a.has("--release"));
            run(&mut cmd)
        }
        "build" => {
            let a = parse(&[PKG, RELEASE], 1)?;
            let pkg = a.value("-p");
            let release = a.has("--release");
            match a.pos(0) {
                Some("web") => build_web(pkg, release),
                Some("desktop") => run(&mut cargo("build", pkg, release)),
                Some(p @ ("android" | "ios")) => Err(mobile_unsupported(p)),
                Some(other) => Err(Error::usage(format!("target build tidak dikenal: {other}"))
                    .hint("target yang tersedia: web, desktop")),
                None => Err(Error::usage("target build wajib diisi")
                    .hint("transcendence build web   atau   transcendence build desktop")),
            }
        }
        "serve" => {
            let a = parse(&[PORT, ALLOW_ORIGIN], 1)?;
            let port = parse_port(a.value("--port"))?;
            let dir = PathBuf::from(a.pos(0).unwrap_or("dist"));
            let policy = parse_resource_policy(&a)?;
            serve::serve_with_policy(dir, port, None, policy).map_err(Error::from)
        }
        "dev" => {
            let a = parse(&[PKG, PORT, POLL, ALLOW_ORIGIN], 1)?;
            let poll = a.has("--poll");
            match a.pos(0) {
                Some("web") => dev_web(
                    a.value("-p"),
                    parse_port(a.value("--port"))?,
                    poll,
                    parse_resource_policy(&a)?,
                ),
                Some("desktop") | None => {
                    if a.has("--port") {
                        return Err(Error::usage("--port hanya untuk `transcendence dev web`"));
                    }
                    if a.has("--allow-origin") {
                        return Err(Error::usage(
                            "--allow-origin hanya untuk `transcendence serve` / `dev web`",
                        ));
                    }
                    dev_desktop(a.value("-p"), poll)
                }
                Some(p @ ("android" | "ios")) => Err(mobile_unsupported(p)),
                Some(other) => Err(Error::usage(format!("target dev tidak dikenal: {other}"))
                    .hint("transcendence dev   atau   transcendence dev web")),
            }
        }
        "test" => {
            let a = parse(&[PKG, RELEASE], 0)?;
            let mut cmd = cargo("test", a.value("-p"), a.has("--release"));
            if !a.rest.is_empty() {
                cmd.arg("--").args(&a.rest);
            }
            run(&mut cmd)
        }
        "doctor" => {
            parse(&[], 0)?;
            if doctor::report(&doctor::run_checks()) {
                Ok(())
            } else {
                Err(Error::new("ada pemeriksaan yang gagal")
                    .hint("ikuti saran (→) di atas, lalu jalankan `transcendence doctor` lagi"))
            }
        }
        "licenses" => {
            let a = parse(
                &[
                    PKG,
                    ("--target", true),
                    ("--output", true),
                    ("--config", true),
                    ("--no-install", false),
                ],
                0,
            )?;
            licenses::run(&licenses::Options {
                target: a.value("--target").map(String::from),
                package: a.value("-p").map(String::from),
                output: a.value("--output").map(PathBuf::from),
                config: a.value("--config").map(PathBuf::from),
                no_install: a.has("--no-install"),
            })
        }
        "info" => {
            parse(&[], 0)?;
            info();
            Ok(())
        }
        "clean" => {
            let a = parse(&[PKG, ("--all", false)], 0)?;
            clean(a.value("-p"), a.has("--all"))
        }
        other => Err(
            Error::usage(format!("perintah tidak dikenal: {other}")).hint(
                suggest(other).map_or_else(
                    || "lihat daftar perintah: transcendence --help".to_string(),
                    |s| format!("maksud Anda `transcendence {s}`?"),
                ),
            ),
        ),
    }
}

const COMMANDS: &[&str] = &[
    "new", "run", "build", "serve", "dev", "test", "doctor", "licenses", "info", "clean", "help",
    "version",
];

/// Perintah terdekat (jarak edit ≤ 2) untuk salah ketik.
fn suggest(input: &str) -> Option<&'static str> {
    fn distance(a: &str, b: &str) -> usize {
        let b: Vec<char> = b.chars().collect();
        let mut prev: Vec<usize> = (0..=b.len()).collect();
        for (i, ca) in a.chars().enumerate() {
            let mut cur = vec![i + 1];
            for (j, cb) in b.iter().enumerate() {
                let sub = prev[j] + usize::from(ca != *cb);
                cur.push(sub.min(prev[j + 1] + 1).min(cur[j] + 1));
            }
            prev = cur;
        }
        prev[b.len()]
    }
    COMMANDS
        .iter()
        .map(|c| (distance(input, c), *c))
        .filter(|(d, _)| *d <= 2)
        .min()
        .map(|(_, c)| c)
}

fn mobile_unsupported(platform: &str) -> Error {
    let prereq = match platform {
        "android" => {
            "Android SDK (ANDROID_HOME), NDK (ANDROID_NDK_HOME), target aarch64-linux-android"
        }
        _ => "macOS dengan Xcode, target aarch64-apple-ios",
    };
    Error::new(format!(
        "`{platform}` belum didukung CLI: alur build {platform} (APK/IPA) belum \
         diimplementasi. Kontrak compile backend {platform} sudah diuji (unit test \
         platform di host + `cargo check` lintas-target Android/iOS di job CI \
         mobile), tetapi rantai build → install → runtime di perangkat (DoD \
         ADR-007) belum ada, jadi backend tetap experimental."
    ))
    .hint(format!(
        "prasyarat yang nanti dibutuhkan: {prereq}\nperiksa toolchain Anda: transcendence doctor"
    ))
}

/// Port dari `--port`; default 8080. 0 ditolak (port acak tidak berguna
/// untuk dibuka di browser).
fn parse_port(arg: Option<&str>) -> Result<u16> {
    match arg {
        None => Ok(8080),
        Some(p) => match p.parse::<u16>() {
            Ok(n) if n > 0 => Ok(n),
            _ => Err(Error::usage(format!(
                "port tidak valid: {p:?} (harus 1-65535)"
            ))),
        },
    }
}

fn cargo(sub: &str, pkg: Option<&str>, release: bool) -> Command {
    let mut cmd = Command::new("cargo");
    cmd.arg(sub);
    if let Some(p) = pkg {
        cmd.args(["-p", p]);
    }
    if release {
        cmd.arg("--release");
    }
    cmd
}

fn describe(cmd: &Command) -> String {
    std::iter::once(cmd.get_program())
        .chain(cmd.get_args())
        .map(|s| s.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ")
}

fn run(cmd: &mut Command) -> Result<()> {
    let status = cmd.status().map_err(|e| {
        let e = Error::new(format!("gagal menjalankan `{}`: {e}", describe(cmd)));
        if cmd.get_program() == "cargo" {
            e.hint("pasang Rust: https://rustup.rs")
        } else {
            e
        }
    })?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::new(format!("perintah gagal: `{}`", describe(cmd))))
    }
}

fn new_project(name: &str, framework_path: Option<&str>) -> Result<()> {
    let src = template::resolve_source(framework_path)?;
    template::create(name, &src)?;
    let dep = match &src {
        template::FrameworkSource::Path(p) => format!("transcendence dari {}", p.display()),
        template::FrameworkSource::Registry(v) => {
            errln!(
                "catatan: repo Transcendence Framework tidak ditemukan; proyek memakai \
                 transcendence = \"{v}\" dari crates.io.\n  \
                 Bila crate itu belum tersedia di crates.io, cargo akan gagal dengan \
                 \"no matching package named `transcendence`\".\n  \
                 saran: hapus folder proyek lalu ulangi dengan --transcendence-path <repo> atau NUSA_PATH"
            );
            format!("transcendence {v} dari crates.io")
        }
    };
    outln!(
        "Proyek '{name}' dibuat ({dep}).\n\n  cd {name}\n  transcendence run          # desktop\n  \
         transcendence dev web      # web dengan muat ulang otomatis\n  transcendence test         # tes"
    );
    Ok(())
}

fn rustup_has_target(target: &str) -> Option<bool> {
    doctor::probe("rustup", &["target", "list", "--installed"])
        .map(|l| l.lines().any(|t| t.trim() == target))
}

fn build_web(pkg: Option<&str>, release: bool) -> Result<()> {
    let name = project::package_name(pkg)?;
    // Prasyarat diperiksa sebelum build agar pesannya jelas.
    if rustup_has_target(WASM_TARGET) == Some(false) {
        return Err(Error::new(format!("target {WASM_TARGET} belum terpasang"))
            .hint(format!("rustup target add {WASM_TARGET}")));
    }
    let lock = project::read_lock().and_then(|l| project::lock_version(&l, "wasm-bindgen"));
    let cli = project::wasm_bindgen_cli_version();
    project::check_wasm_bindgen(cli.as_deref(), lock.as_deref())?;

    let mut cmd = cargo("build", Some(&name), release);
    cmd.args(["--target", WASM_TARGET]);
    run(&mut cmd)?;
    let profile = if release { "release" } else { "debug" };
    let wasm = project::target_dir()
        .join(WASM_TARGET)
        .join(profile)
        .join(format!("{}.wasm", name.replace('-', "_")));
    let wasm = if wasm.exists() {
        wasm
    } else {
        wasm.with_file_name(format!("{name}.wasm"))
    };
    if !wasm.exists() {
        return Err(
            Error::new(format!("hasil build tidak ditemukan: {}", wasm.display()))
                .hint("pastikan paket ini binary (punya src/main.rs), bukan library"),
        );
    }
    fs::create_dir_all("dist").map_err(|e| Error::new(format!("gagal membuat dist/: {e}")))?;
    run(Command::new("wasm-bindgen").arg(&wasm).args([
        "--target",
        "web",
        "--no-typescript",
        "--out-dir",
        "dist",
        "--out-name",
        "app",
    ]))?;
    fs::write(
        "dist/index.html",
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <style>html,body{margin:0;padding:0}</style></head>\
         <body><div id=\"app\"></div><script type=\"module\">\
         import init from './app.js'; init();</script></body></html>\n",
    )
    .map_err(|e| Error::new(format!("gagal menulis dist/index.html: {e}")))?;
    outln!("Selesai: dist/ siap disajikan (transcendence serve).");
    Ok(())
}

fn watcher(poll: bool) -> Result<watch::Watcher> {
    let w = watch::Watcher::new(Path::new("."), poll).map_err(Error::from)?;
    outln!("[transcendence dev] mengawasi perubahan ({}).", w.mode());
    Ok(w)
}

fn dev_desktop(pkg: Option<&str>, poll: bool) -> Result<()> {
    let name = project::package_name(pkg)?;
    let child: Arc<Mutex<Option<Child>>> = Default::default();
    let c = child.clone();
    // Ctrl+C / SIGTERM / SIGHUP: hentikan aplikasi yang dijalankan sebelum keluar.
    ctrlc::set_handler(move || {
        if let Some(mut ch) = c.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = ch.kill();
            let _ = ch.wait();
        }
        exit(130);
    })
    .map_err(|e| Error::new(format!("gagal memasang handler Ctrl+C: {e}")))?;
    let w = watcher(poll)?;
    let exe = project::target_dir()
        .join("debug")
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    loop {
        outln!("[transcendence dev] build {name}...");
        if run(Command::new("cargo").args(["build", "-p", &name])).is_ok() {
            let mut slot = child.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(mut c) = slot.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            match Command::new(&exe).spawn() {
                Ok(c) => {
                    outln!("[transcendence dev] berjalan. Simpan file untuk memuat ulang (Ctrl+C untuk berhenti).");
                    *slot = Some(c);
                }
                Err(e) => errln!(
                    "[transcendence dev] gagal menjalankan {}: {e}",
                    exe.display()
                ),
            }
        } else {
            errln!(
                "[transcendence dev] build gagal; aplikasi lama tetap berjalan. Perbaiki lalu simpan lagi."
            );
        }
        w.wait(None);
    }
}

fn parse_resource_policy(args: &Args) -> Result<ResourcePolicy> {
    let mut policy = ResourcePolicy::default();
    if let Some(list) = args.value("--allow-origin") {
        for origin in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            for kind in [
                ResourceKind::Style,
                ResourceKind::Image,
                ResourceKind::Font,
                ResourceKind::Frame,
                ResourceKind::Media,
                ResourceKind::Connect,
            ] {
                policy
                    .allow_origin(kind, origin)
                    .map_err(|e| Error::usage(format!("--allow-origin {origin:?}: {e}")))?;
            }
        }
    }
    Ok(policy)
}

fn dev_web(pkg: Option<&str>, port: u16, poll: bool, policy: ResourcePolicy) -> Result<()> {
    let version = Arc::new(AtomicU64::new(0));
    build_web(pkg, false)?;
    let v = version.clone();
    std::thread::spawn(move || {
        if let Err(e) = serve::serve_with_policy(PathBuf::from("dist"), port, Some(v), policy) {
            errln!("error: server gagal: {e}");
            exit(1);
        }
    });
    let w = watcher(poll)?;
    outln!("[transcendence dev] buka http://localhost:{port} — halaman dimuat ulang otomatis saat kode berubah.");
    loop {
        w.wait(None);
        outln!("[transcendence dev] perubahan terdeteksi, build ulang...");
        match build_web(pkg, false) {
            Ok(()) => {
                version.fetch_add(1, Ordering::SeqCst);
            }
            Err(e) => errln!("[transcendence dev] build gagal: {e}"),
        }
    }
}

fn info() {
    let line = |k: &str, v: &str| outln!("  {k:<26} {v}");
    let or = |v: Option<String>| v.unwrap_or_else(|| "-".into());
    outln!("Transcendence Framework CLI (transcendence) {VERSION}");
    line(
        "platform host",
        &format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
    );
    line("rustc", &or(doctor::probe("rustc", &["--version"])));
    line("cargo", &or(doctor::probe("cargo", &["--version"])));
    line("wasm-bindgen CLI", &or(project::wasm_bindgen_cli_version()));
    outln!("\nProyek");
    match project::package_name(None) {
        Ok(n) => line("paket", &n),
        Err(e) => line("paket", &format!("- ({})", e.message)),
    }
    let meta = project::metadata();
    line(
        "root workspace",
        &or(meta
            .as_ref()
            .map(|m| m.workspace_root.display().to_string())),
    );
    line(
        "folder target",
        &or(meta.as_ref().map(|m| m.target_dir.display().to_string())),
    );
    let lock = project::read_lock();
    let ver = |n: &str| or(lock.as_deref().and_then(|l| project::lock_version(l, n)));
    line("transcendence (Cargo.lock)", &ver("transcendence"));
    line("wasm-bindgen (Cargo.lock)", &ver("wasm-bindgen"));
    line(
        "dist/",
        if Path::new("dist/index.html").is_file() {
            "ada"
        } else {
            "belum dibuild"
        },
    );
    outln!("\nJalankan `transcendence doctor` untuk pemeriksaan lengkap.");
}

fn clean(pkg: Option<&str>, all: bool) -> Result<()> {
    if Path::new("dist").is_dir() {
        fs::remove_dir_all("dist")
            .map_err(|e| Error::new(format!("gagal menghapus dist/: {e}")))?;
        outln!("dist/ dihapus.");
    }
    if all {
        return run(Command::new("cargo").arg("clean"));
    }
    let name = project::package_name(pkg)?;
    run(Command::new("cargo").args(["clean", "-p", &name]))?;
    // Hasil build web; abaikan bila belum pernah dibuild untuk wasm32.
    if project::target_dir().join(WASM_TARGET).is_dir() {
        run(Command::new("cargo").args(["clean", "-p", &name, "--target", WASM_TARGET]))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    fn code(s: &[&str]) -> i32 {
        dispatch(&v(s)).err().map_or(0, |e| e.code)
    }

    #[test]
    fn ports() {
        assert_eq!(parse_port(None).unwrap(), 8080);
        assert_eq!(parse_port(Some("3000")).unwrap(), 3000);
        for bad in ["0", "65536", "-1", "abc", ""] {
            assert_eq!(parse_port(Some(bad)).unwrap_err().code, 2, "{bad}");
        }
    }

    #[test]
    fn usage_errors_exit_with_code_2() {
        // Sebelum Fase 4 semua ini keluar dengan kode 0.
        for bad in [
            &[][..],
            &["foo"],
            &["build"],
            &["build", "mobile"],
            &["build", "web", "--relase"],
            &["run", "ekstra"],
            &["serve", "--port"],
            &["serve", "--port", "0"],
            &["dev", "--port", "3000"],
            &["doctor", "--x"],
            &["--version", "x"],
            &["new"],
            &["new", "../luar"],
            &["run", "--", "x"],
            &["licenses", "--target"],
            &["licenses", "ekstra"],
            &["licenses", "--no-install=1"],
        ] {
            assert_eq!(code(bad), 2, "{bad:?}");
        }
        for ok in [
            &["--help"][..],
            &["-h"],
            &["help"],
            &["build", "--help"],
            &["--version"],
            &["-V"],
        ] {
            assert_eq!(code(ok), 0, "{ok:?}");
        }
    }

    #[test]
    fn mobile_targets_explain_prerequisites() {
        for p in ["android", "ios"] {
            let e = dispatch(&v(&["build", p])).unwrap_err();
            assert_eq!(e.code, 1);
            assert!(e.message.contains("experimental"), "{e}");
            // Pengujian mobile (kontrak compile + unit test platform) ada dan
            // disebut jujur; yang belum ada adalah rantai perangkat ADR-007.
            assert!(e.message.contains("Kontrak compile"), "{e}");
            assert!(e.message.contains("belum diimplementasi"), "{e}");
            assert!(
                e.hint.as_deref().unwrap().contains("transcendence doctor"),
                "{e}"
            );
        }
        let e = dispatch(&v(&["build", "android"])).unwrap_err();
        assert!(e.to_string().contains("ANDROID_HOME"), "{e}");
    }

    #[test]
    fn typos_get_suggestions() {
        assert_eq!(suggest("biuld"), Some("build"));
        assert_eq!(suggest("doctr"), Some("doctor"));
        assert_eq!(suggest("serv"), Some("serve"));
        assert_eq!(suggest("deploy"), None);
        assert_eq!(suggest("license"), Some("licenses"));
        let e = dispatch(&v(&["tset"])).unwrap_err();
        assert!(e.to_string().contains("transcendence test"), "{e}");
    }
}
