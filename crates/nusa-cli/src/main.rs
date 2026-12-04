//! CLI Nusa.
//!
//!   nusa new <nama>                 buat proyek baru
//!   nusa run   [-p paket]           jalankan sebagai aplikasi desktop
//!   nusa build web [-p paket] [--release]   build ke folder dist/
//!   nusa serve [dir] [--port 8080]  sajikan folder (default dist/)

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{exit, Command};

const USAGE: &str = "Penggunaan:
  nusa new <nama>                        Buat proyek baru
  nusa run [-p <paket>]                  Jalankan sebagai aplikasi desktop
  nusa build web [-p <paket>] [--release]  Build versi web ke dist/
  nusa serve [dir] [--port <port>]       Sajikan dist/ di http://localhost:8080";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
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
            let dir = args.get(1).filter(|a| !a.starts_with('-')).cloned().unwrap_or("dist".into());
            let port = flag("--port").unwrap_or("8080".into());
            serve(Path::new(&dir), &port)
        }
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

fn run(cmd: &mut Command) -> Result<(), String> {
    let status = cmd.status().map_err(|e| format!("gagal menjalankan {cmd:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("perintah gagal: {cmd:?}"))
    }
}

fn new_project(name: &str) -> Result<(), String> {
    let dir = Path::new(name);
    if dir.exists() {
        return Err(format!("folder '{name}' sudah ada"));
    }
    fs::create_dir_all(dir.join("src")).map_err(|e| e.to_string())?;
    let nusa_dep = match std::env::var("NUSA_PATH") {
        Ok(p) => format!("{{ path = \"{p}/crates/nusa\" }}"),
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
        return Ok(p.clone());
    }
    let toml = fs::read_to_string("Cargo.toml").map_err(|_| "Cargo.toml tidak ditemukan; pakai -p <paket>")?;
    toml.lines()
        .skip_while(|l| l.trim() != "[package]")
        .find_map(|l| l.trim().strip_prefix("name").map(|r| r.trim_start_matches([' ', '=']).trim_matches('"').to_string()))
        .ok_or_else(|| "nama paket tidak ditemukan; pakai -p <paket>".into())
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
    let wasm = if wasm.exists() { wasm } else { wasm.with_file_name(format!("{name}.wasm")) };
    fs::create_dir_all("dist").map_err(|e| e.to_string())?;
    run(Command::new("wasm-bindgen")
        .arg(&wasm)
        .args(["--target", "web", "--no-typescript", "--out-dir", "dist", "--out-name", "app"]))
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

fn serve(dir: &Path, port: &str) -> Result<(), String> {
    let listener = TcpListener::bind(format!("127.0.0.1:{port}")).map_err(|e| e.to_string())?;
    println!("Menyajikan {} di http://localhost:{port}", dir.display());
    for stream in listener.incoming().flatten() {
        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            continue;
        }
        let path = line.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("/");
        let rel = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
        let file = dir.join(rel);
        let mut stream = &stream;
        let safe = !rel.split('/').any(|p| p == "..");
        match fs::read(&file).ok().filter(|_| safe) {
            Some(body) => {
                let mime = match file.extension().and_then(|e| e.to_str()) {
                    Some("html") => "text/html; charset=utf-8",
                    Some("js") => "text/javascript",
                    Some("wasm") => "application/wasm",
                    Some("css") => "text/css",
                    _ => "application/octet-stream",
                };
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(&body);
            }
            None => {
                let _ = write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            }
        }
    }
    Ok(())
}
