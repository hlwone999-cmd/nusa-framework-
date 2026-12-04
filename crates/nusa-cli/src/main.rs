//! CLI Nusa.
//!
//!   nusa new <nama>                 buat proyek baru
//!   nusa run   [-p paket]           jalankan sebagai aplikasi desktop
//!   nusa build web [-p paket] [--release]   build ke folder dist/
//!   nusa serve [dir] [--port 8080]  sajikan folder (default dist/)
//!   nusa dev [web] [-p paket]       build ulang otomatis saat kode berubah

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{exit, Child, Command};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const USAGE: &str = "Penggunaan:
  nusa new <nama>                        Buat proyek baru
  nusa run [-p <paket>]                  Jalankan sebagai aplikasi desktop
  nusa build web [-p <paket>] [--release]  Build versi web ke dist/
  nusa serve [dir] [--port <port>]       Sajikan dist/ di http://localhost:8080
  nusa dev [-p <paket>]                  Desktop: build & jalankan ulang saat kode berubah
  nusa dev web [-p <paket>] [--port <port>]  Web: build ulang & muat ulang browser otomatis";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let result = match args.first().map(String::as_str) {
        Some("new") => match args.get(1) {
            Some(name) => new_project(name),
            None => Err("nama proyek wajib diisi".into()),
        },
        Some("run") => {
            let mut cmd = Command::new("cargo");
            cmd.arg("run");
            if let Some(p) = flag("-p") {
                cmd.args(["-p", &p]);
            }
            run(&mut cmd)
        }
        Some("build") if args.get(1).map(String::as_str) == Some("web") => {
            build_web(flag("-p"), args.iter().any(|a| a == "--release"))
        }
        Some("serve") => {
            let dir = args
                .get(1)
                .filter(|a| !a.starts_with('-'))
                .cloned()
                .unwrap_or("dist".into());
            parse_port(flag("--port")).and_then(|port| serve(PathBuf::from(dir), port, None))
        }
        Some("dev") if args.get(1).map(String::as_str) == Some("web") => {
            parse_port(flag("--port")).and_then(|port| dev_web(flag("-p"), port))
        }
        Some("dev") => dev_desktop(flag("-p")),
        _ => {
            println!("{USAGE}");
            return;
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        exit(1);
    }
}

/// Port dari `--port`; default 8080. 0 ditolak (port acak tidak berguna
/// untuk dibuka di browser).
fn parse_port(arg: Option<String>) -> Result<u16, String> {
    match arg {
        None => Ok(8080),
        Some(p) => match p.parse::<u16>() {
            Ok(n) if n > 0 => Ok(n),
            _ => Err(format!("port tidak valid: {p:?} (harus 1-65535)")),
        },
    }
}

/// Nama paket yang aman dipakai sebagai nama crate, nama folder, dan nama
/// file: `[A-Za-z0-9_-]`, diawali huruf, maks. 64, bukan kata kunci Rust/nama
/// crate bawaan/nama perangkat Windows.
fn validate_package_name(name: &str) -> Result<(), String> {
    const RESERVED: &[&str] = &[
        "self",
        "super",
        "crate",
        "Self",
        "std",
        "core",
        "alloc",
        "proc_macro",
        "test",
        "fn",
        "mod",
        "struct",
        "enum",
        "impl",
        "use",
        "pub",
        "let",
        "match",
        "async",
        "await",
        "dyn",
        "type",
        "loop",
        "while",
        "for",
        "if",
        "else",
        "return",
        "static",
        "const",
        "con",
        "prn",
        "aux",
        "nul",
        "com1",
        "com2",
        "com3",
        "com4",
        "com5",
        "com6",
        "com7",
        "com8",
        "com9",
        "lpt1",
        "lpt2",
        "lpt3",
        "lpt4",
        "lpt5",
        "lpt6",
        "lpt7",
        "lpt8",
        "lpt9",
    ];
    let err = |why: &str| Err(format!("nama paket {name:?} tidak valid: {why}"));
    if name.is_empty() || name.len() > 64 {
        return err("panjang harus 1-64 karakter");
    }
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return err("harus diawali huruf");
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return err("hanya huruf, angka, '-' dan '_'");
    }
    if RESERVED.contains(&name.to_ascii_lowercase().as_str()) || RESERVED.contains(&name) {
        return err("nama ini dicadangkan");
    }
    Ok(())
}

/// String TOML dasar dengan escape (untuk NUSA_PATH di Cargo.toml).
fn toml_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn run(cmd: &mut Command) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("gagal menjalankan {cmd:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("perintah gagal: {cmd:?}"))
    }
}

fn new_project(name: &str) -> Result<(), String> {
    validate_package_name(name)?;
    let dir = Path::new(name);
    if dir.exists() {
        return Err(format!("folder '{name}' sudah ada"));
    }
    fs::create_dir(dir).map_err(|e| format!("gagal membuat folder '{name}': {e}"))?;
    fs::create_dir(dir.join("src")).map_err(|e| e.to_string())?;
    let nusa_dep = match std::env::var("NUSA_PATH") {
        Ok(p) => format!("{{ path = {} }}", toml_string(&format!("{p}/crates/nusa"))),
        Err(_) => "\"0.1\"".into(),
    };
    let files = [
        (
            "Cargo.toml",
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
                 [dependencies]\nnusa = {nusa_dep}\n"
            ),
        ),
        (
            "src/main.rs",
            format!(
                r#"use nusa::prelude::*;

fn main() {{
    nusa::launch(Config::new("{name}"), || {{
        let count = Signal::new(0);
        move || {{
            let c = count.clone();
            div()
                .child(h1().child("Halo dari Nusa!"))
                .child(button()
                    .child(format!("Diklik {{}} kali", count.get()))
                    .on_click(move || c.update(|n| *n += 1)))
                .into()
        }}
    }});
}}
"#
            ),
        ),
        (".gitignore", "/target\ndist/\n".into()),
    ];
    for (path, content) in files {
        fs::write(dir.join(path), content).map_err(|e| e.to_string())?;
    }
    println!("Proyek '{name}' dibuat.\n\n  cd {name}\n  nusa run          # desktop\n  nusa build web    # web\n  nusa serve");
    Ok(())
}

fn package_name(pkg: &Option<String>) -> Result<String, String> {
    if let Some(p) = pkg {
        validate_package_name(p)?;
        return Ok(p.clone());
    }
    let toml = fs::read_to_string("Cargo.toml")
        .map_err(|_| "Cargo.toml tidak ditemukan; pakai -p <paket>")?;
    toml.lines()
        .skip_while(|l| l.trim() != "[package]")
        .find_map(|l| {
            l.trim().strip_prefix("name").map(|r| {
                r.trim_start_matches([' ', '='])
                    .trim_matches('"')
                    .to_string()
            })
        })
        .ok_or_else(|| "nama paket tidak ditemukan; pakai -p <paket>".to_string())
        .and_then(|n| validate_package_name(&n).map(|_| n))
}

fn target_dir() -> PathBuf {
    let out = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    out.split("\"target_directory\":\"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target"))
}

fn build_web(pkg: Option<String>, release: bool) -> Result<(), String> {
    let name = package_name(&pkg)?;
    let mut cmd = Command::new("cargo");
    cmd.args(["build", "-p", &name, "--target", "wasm32-unknown-unknown"]);
    if release {
        cmd.arg("--release");
    }
    run(&mut cmd)?;
    let profile = if release { "release" } else { "debug" };
    let wasm = target_dir()
        .join("wasm32-unknown-unknown")
        .join(profile)
        .join(format!("{}.wasm", name.replace('-', "_")));
    let wasm = if wasm.exists() {
        wasm
    } else {
        wasm.with_file_name(format!("{name}.wasm"))
    };
    fs::create_dir_all("dist").map_err(|e| e.to_string())?;
    run(Command::new("wasm-bindgen").arg(&wasm).args([
        "--target",
        "web",
        "--no-typescript",
        "--out-dir",
        "dist",
        "--out-name",
        "app",
    ]))
    .map_err(|e| format!("{e}\nPasang dulu: cargo install wasm-bindgen-cli"))?;
    fs::write(
        "dist/index.html",
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <style>html,body{margin:0;padding:0}</style></head>\
         <body><div id=\"app\"></div><script type=\"module\">\
         import init from './app.js'; init();</script></body></html>\n",
    )
    .map_err(|e| e.to_string())?;
    println!("Selesai: dist/ siap disajikan (nusa serve).");
    Ok(())
}

const RELOAD_JS: &str = "<script>(function(){let v=null;setInterval(async()=>{try{\
const r=await fetch('/__nusa/version');const t=await r.text();\
if(v!==null&&t!==v)location.reload();v=t;}catch(e){}},400);})();</script>";

/// Decode `%XX` pada path URL. `None` bila encoding rusak atau hasilnya
/// bukan UTF-8.
fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Ubah path URL menjadi file di dalam `root` (sudah dikanonikalisasi).
/// Menolak `..`, segmen tersembunyi (`.git`), backslash, NUL, dan symlink yang
/// mengarah keluar dari `root`.
fn resolve_path(root: &Path, url_path: &str) -> Option<PathBuf> {
    let path = url_path.split(['?', '#']).next().unwrap_or("/");
    let path = percent_decode(path)?;
    if !path.starts_with('/') || path.contains(['\\', '\0']) {
        return None;
    }
    let mut file = root.to_path_buf();
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        if seg.starts_with('.') || seg.contains(':') {
            return None;
        }
        file.push(seg);
    }
    let mut file = file.canonicalize().ok()?;
    if file.is_dir() {
        file = file.join("index.html").canonicalize().ok()?;
    }
    (file.starts_with(root) && file.is_file()).then_some(file)
}

/// Sajikan folder (hanya di 127.0.0.1). Bila `version` diisi, halaman HTML
/// disuntik skrip yang memuat ulang halaman setiap kali versi berubah.
fn serve(dir: PathBuf, port: u16, version: Option<Arc<AtomicU64>>) -> Result<(), String> {
    let root = dir
        .canonicalize()
        .map_err(|e| format!("folder {} tidak bisa dibuka: {e}", dir.display()))?;
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("tidak bisa memakai port {port}: {e}"))?;
    println!("Menyajikan {} di http://localhost:{port}", dir.display());
    for stream in listener.incoming().flatten() {
        let root = root.clone();
        let version = version.clone();
        // Satu thread per koneksi + batas waktu: klien lambat tidak memblokir server.
        std::thread::spawn(move || {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
            handle(&stream, &root, version.as_deref());
        });
    }
    Ok(())
}

fn respond(mut out: &std::net::TcpStream, status: &str, mime: &str, body: &[u8], head: bool) {
    let _ = write!(
        out,
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    if !head {
        let _ = out.write_all(body);
    }
}

fn handle(stream: &std::net::TcpStream, root: &Path, version: Option<&AtomicU64>) {
    let mut reader = BufReader::new(stream.take(8192));
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let head = method == "HEAD";
    if method != "GET" && !head {
        return respond(stream, "405 Method Not Allowed", "text/plain", b"", false);
    }
    if let (Some(v), "/__nusa/version") = (version, target) {
        let body = v.load(Ordering::SeqCst).to_string();
        return respond(stream, "200 OK", "text/plain", body.as_bytes(), head);
    }
    let Some(file) = resolve_path(root, target) else {
        return respond(
            stream,
            "404 Not Found",
            "text/plain",
            b"tidak ditemukan",
            head,
        );
    };
    let Ok(mut body) = fs::read(&file) else {
        return respond(
            stream,
            "404 Not Found",
            "text/plain",
            b"tidak ditemukan",
            head,
        );
    };
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("");
    if version.is_some() && ext == "html" {
        body.extend_from_slice(RELOAD_JS.as_bytes());
    }
    let mime = match ext {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript",
        "wasm" => "application/wasm",
        "css" => "text/css",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        _ => "application/octet-stream",
    };
    respond(stream, "200 OK", mime, &body, head);
}

/// Waktu modifikasi terbaru dari file sumber di bawah `dir`.
fn latest_change(dir: &Path) -> SystemTime {
    let mut latest = SystemTime::UNIX_EPOCH;
    let Ok(entries) = fs::read_dir(dir) else {
        return latest;
    };
    for e in entries.flatten() {
        let path = e.path();
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || name == "target" || name == "dist" {
            continue;
        }
        let t = if path.is_dir() {
            latest_change(&path)
        } else if matches!(
            path.extension().and_then(|x| x.to_str()),
            Some("rs" | "toml" | "css" | "html" | "js")
        ) {
            e.metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH)
        } else {
            continue;
        };
        latest = latest.max(t);
    }
    latest
}

/// Tunggu sampai ada file yang berubah.
fn wait_for_change(since: SystemTime) -> SystemTime {
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let t = latest_change(Path::new("."));
        if t > since {
            // Beri jeda agar editor selesai menyimpan semua file.
            std::thread::sleep(Duration::from_millis(150));
            return latest_change(Path::new("."));
        }
    }
}

fn dev_desktop(pkg: Option<String>) -> Result<(), String> {
    let name = package_name(&pkg)?;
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
    .map_err(|e| format!("gagal memasang handler Ctrl+C: {e}"))?;
    let mut stamp = latest_change(Path::new("."));
    loop {
        println!("[nusa dev] build {name}...");
        if run(Command::new("cargo").args(["build", "-p", &name])).is_ok() {
            let mut slot = child.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(mut c) = slot.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            let exe = target_dir()
                .join("debug")
                .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
            match Command::new(&exe).spawn() {
                Ok(c) => {
                    println!("[nusa dev] berjalan. Simpan file untuk memuat ulang (Ctrl+C untuk berhenti).");
                    *slot = Some(c);
                }
                Err(e) => eprintln!("[nusa dev] gagal menjalankan {}: {e}", exe.display()),
            }
        } else {
            eprintln!(
                "[nusa dev] build gagal; aplikasi lama tetap berjalan. Perbaiki lalu simpan lagi."
            );
        }
        stamp = wait_for_change(stamp);
    }
}

fn dev_web(pkg: Option<String>, port: u16) -> Result<(), String> {
    let version = Arc::new(AtomicU64::new(0));
    build_web(pkg.clone(), false)?;
    let v = version.clone();
    std::thread::spawn(move || {
        if let Err(e) = serve(PathBuf::from("dist"), port, Some(v)) {
            eprintln!("[nusa dev] server gagal: {e}");
            exit(1);
        }
    });
    println!("[nusa dev] buka http://localhost:{port} — halaman dimuat ulang otomatis saat kode berubah.");
    let mut stamp = latest_change(Path::new("."));
    loop {
        stamp = wait_for_change(stamp);
        println!("[nusa dev] perubahan terdeteksi, build ulang...");
        match build_web(pkg.clone(), false) {
            Ok(()) => {
                version.fetch_add(1, Ordering::SeqCst);
            }
            Err(e) => eprintln!("[nusa dev] build gagal: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_names() {
        for ok in ["app", "todo-nusa", "my_app2", "A"] {
            assert!(validate_package_name(ok).is_ok(), "{ok}");
        }
        for bad in [
            "", "1app", "-app", "../x", "a/b", "a b", "a\"b", "a.b", "self", "std", "CON", "nul",
            "é", "a\nb",
        ] {
            assert!(validate_package_name(bad).is_err(), "{bad:?}");
        }
        assert!(validate_package_name(&"a".repeat(65)).is_err());
    }

    #[test]
    fn toml_escaping() {
        assert_eq!(toml_string(r#"C:\x"y"#), r#""C:\\x\"y""#);
        assert_eq!(toml_string("a\nb"), "\"a\\u000Ab\"");
    }

    #[test]
    fn ports() {
        assert_eq!(parse_port(None), Ok(8080));
        assert_eq!(parse_port(Some("3000".into())), Ok(3000));
        for bad in ["0", "65536", "-1", "abc", ""] {
            assert!(parse_port(Some(bad.into())).is_err(), "{bad}");
        }
    }

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("/a%20b").as_deref(), Some("/a b"));
        assert_eq!(percent_decode("/%2e%2e/x").as_deref(), Some("/../x"));
        assert_eq!(percent_decode("/%zz"), None);
        assert_eq!(percent_decode("/%2"), None);
        assert_eq!(percent_decode("/%ff"), None);
    }

    #[test]
    fn path_confinement() {
        let base = std::env::temp_dir().join(format!("nusa-serve-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("dist");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("index.html"), "i").unwrap();
        fs::write(root.join("sub/index.html"), "s").unwrap();
        fs::write(root.join("app.js"), "j").unwrap();
        fs::write(root.join(".env"), "rahasia").unwrap();
        fs::write(base.join("rahasia.txt"), "r").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(base.join("rahasia.txt"), root.join("tautan.txt")).unwrap();
        let root = root.canonicalize().unwrap();

        let ok = |p: &str| resolve_path(&root, p).map(|f| fs::read_to_string(f).unwrap());
        assert_eq!(ok("/").as_deref(), Some("i"));
        assert_eq!(ok("/index.html?v=1").as_deref(), Some("i"));
        assert_eq!(ok("/sub/").as_deref(), Some("s"));
        assert_eq!(ok("/app%2Ejs").as_deref(), Some("j"));
        for bad in [
            "/../rahasia.txt",
            "/%2e%2e/rahasia.txt",
            "/sub/../../rahasia.txt",
            "/..%2frahasia.txt",
            "/..\\rahasia.txt",
            "/.env",
            "/tautan.txt",
            "/tidak-ada",
            "rahasia.txt",
            "/a%00b",
            "/%zz",
            "/C:/x",
        ] {
            assert_eq!(ok(bad), None, "{bad}");
        }
        let _ = fs::remove_dir_all(base);
    }
}
