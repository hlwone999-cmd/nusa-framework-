//! Server statis `transcendence serve` / `transcendence dev web`: hanya 127.0.0.1, path dikurung
//! di dalam folder (termasuk symlink), `nosniff`, tanpa cache.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use transcendence_core::resource::ResourcePolicy;

/// Tipe MIME menurut ekstensi (huruf kecil). Tipe yang tidak dikenal
/// disajikan sebagai `application/octet-stream` (dengan `nosniff`, browser
/// tidak menebak isinya).
pub fn mime_for(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "wasm" => "application/wasm",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "txt" => "text/plain; charset=utf-8",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

const RELOAD_JS: &str = "<script>(function(){let v=null;setInterval(async()=>{try{\
const r=await fetch('/__nusa/version');const t=await r.text();\
if(v!==null&&t!==v)location.reload();v=t;}catch(e){}},400);})();</script>";

/// Decode `%XX` pada path URL. `None` bila encoding rusak atau hasilnya
/// bukan UTF-8.
pub fn percent_decode(s: &str) -> Option<String> {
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
pub fn resolve_path(root: &Path, url_path: &str) -> Option<PathBuf> {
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

/// Sajikan folder (hanya di 127.0.0.1) dengan kebijakan CSP/resource aplikasi.
/// Bila `version` diisi, halaman HTML disuntik skrip yang memuat ulang halaman
/// setiap kali versi berubah.
pub fn serve_with_policy(
    dir: PathBuf,
    port: u16,
    version: Option<Arc<AtomicU64>>,
    policy: ResourcePolicy,
) -> Result<(), String> {
    let root = dir
        .canonicalize()
        .map_err(|e| format!("folder {} tidak bisa dibuka: {e}", dir.display()))?;
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("tidak bisa memakai port {port}: {e}"))?;
    outln!("Menyajikan {} di http://localhost:{port}", dir.display());
    let csp = policy.csp_header();
    for stream in listener.incoming().flatten() {
        let root = root.clone();
        let version = version.clone();
        let csp = csp.clone();
        // Satu thread per koneksi + batas waktu: klien lambat tidak memblokir server.
        std::thread::spawn(move || {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
            handle(&stream, &root, version.as_deref(), &csp);
        });
    }
    Ok(())
}

fn respond(
    mut out: &std::net::TcpStream,
    status: &str,
    mime: &str,
    body: &[u8],
    head: bool,
    csp: Option<&str>,
) {
    let csp_header = csp
        .map(|value| {
            format!("Content-Security-Policy: {value}\r\nReferrer-Policy: no-referrer\r\n")
        })
        .unwrap_or_default();
    let _ = write!(
        out,
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n{csp_header}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    if !head {
        let _ = out.write_all(body);
    }
}

fn handle(stream: &std::net::TcpStream, root: &Path, version: Option<&AtomicU64>, csp: &str) {
    let mut reader = BufReader::new(stream.take(8192));
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let head = method == "HEAD";
    if method != "GET" && !head {
        return respond(
            stream,
            "405 Method Not Allowed",
            "text/plain",
            b"",
            false,
            None,
        );
    }
    if let (Some(v), "/__nusa/version") = (version, target) {
        let body = v.load(Ordering::SeqCst).to_string();
        return respond(stream, "200 OK", "text/plain", body.as_bytes(), head, None);
    }
    let Some(file) = resolve_path(root, target) else {
        return respond(
            stream,
            "404 Not Found",
            "text/plain",
            b"tidak ditemukan",
            head,
            None,
        );
    };
    let Ok(mut body) = fs::read(&file) else {
        return respond(
            stream,
            "404 Not Found",
            "text/plain",
            b"tidak ditemukan",
            head,
            None,
        );
    };
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("");
    if version.is_some() && ext == "html" {
        body.extend_from_slice(RELOAD_JS.as_bytes());
    }
    let mime = mime_for(ext);
    let csp = mime.starts_with("text/html").then_some(csp);
    respond(stream, "200 OK", mime, &body, head, csp);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_response_has_csp_and_referrer_policy() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let client = std::net::TcpStream::connect(addr).unwrap();
        let (server, _) = listener.accept().unwrap();
        respond(
            &server,
            "200 OK",
            "text/html; charset=utf-8",
            b"ok",
            false,
            Some("default-src 'none'; frame-ancestors 'none'"),
        );
        drop(server);
        let mut reader = BufReader::new(client);
        let mut response = String::new();
        reader.read_to_string(&mut response).unwrap();
        assert!(
            response.contains("Content-Security-Policy: default-src 'none'"),
            "{response}"
        );
        assert!(
            response.contains("Referrer-Policy: no-referrer"),
            "{response}"
        );
    }

    #[test]
    fn mime_types() {
        for (ext, want) in [
            ("html", "text/html; charset=utf-8"),
            ("WASM", "application/wasm"),
            ("js", "text/javascript; charset=utf-8"),
            ("woff2", "font/woff2"),
            ("webp", "image/webp"),
            ("map", "application/json"),
            ("exe", "application/octet-stream"),
            ("", "application/octet-stream"),
        ] {
            assert_eq!(mime_for(ext), want, "{ext}");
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
