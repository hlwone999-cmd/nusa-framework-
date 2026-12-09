//! Tes integrasi `transcendence licenses` (TD-37) dengan cargo-about 0.9.3
//! sungguhan.
//!
//! Butuh `cargo-about 0.9.3` di PATH (atau folder alat pribadi). Bila tidak
//! ada, tes dilewati dengan pesan, kecuali `TRANSCENDENCE_REQUIRE_CARGO_ABOUT=1`
//! (diset job CI "Third-party notices") yang membuatnya gagal. Tes tidak
//! pernah memasang alat (`--no-install`).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_transcendence");

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn have_cargo_about() -> bool {
    let ok = Command::new("cargo-about")
        .arg("--version")
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "cargo-about 0.9.3");
    if !ok {
        if std::env::var("TRANSCENDENCE_REQUIRE_CARGO_ABOUT").as_deref() == Ok("1") {
            panic!("cargo-about 0.9.3 wajib ada (TRANSCENDENCE_REQUIRE_CARGO_ABOUT=1)");
        }
        eprintln!("lewati: cargo-about 0.9.3 tidak ada di PATH");
    }
    ok
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "transcendence-licenses-test-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn licenses(dir: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .current_dir(dir)
        .arg("licenses")
        .arg("--no-install")
        .args(args)
        .output()
        .unwrap()
}

/// Jalankan dan kembalikan isi notice (harus sukses).
fn generate(pkg_dir: &str, target: &str, out: &Path) -> String {
    let o = licenses(
        &repo().join(pkg_dir),
        &["--target", target, "--output", out.to_str().unwrap()],
    );
    assert!(
        o.status.success(),
        "{pkg_dir} {target}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    fs::read_to_string(out).unwrap()
}

fn fails(o: &Output, want: &str) {
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(1), "{err}");
    assert!(err.contains(want), "harus memuat {want:?}:\n{err}");
}

/// Baris tabel "Components": (crate, versi).
fn components(doc: &str) -> BTreeSet<(String, String)> {
    let sec = doc
        .split("## Components")
        .nth(1)
        .unwrap()
        .split("\n## ")
        .next()
        .unwrap();
    sec.lines()
        .filter(|l| l.starts_with("| `"))
        .map(|l| {
            let c: Vec<&str> = l.split('|').map(str::trim).collect();
            (c[1].trim_matches('`').to_string(), c[2].to_string())
        })
        .collect()
}

fn appendix(doc: &str) -> BTreeSet<String> {
    doc.split("## Appendix")
        .nth(1)
        .unwrap()
        .lines()
        .filter(|l| l.starts_with("| `"))
        .map(|l| l.split('`').nth(1).unwrap().to_string())
        .collect()
}

fn tree(pkg: &str, target: &str, edges: &str) -> BTreeSet<(String, String)> {
    let o = Command::new("cargo")
        .current_dir(repo())
        .args([
            "tree",
            "-e",
            edges,
            "--target",
            target,
            "-p",
            pkg,
            "--prefix",
            "none",
            "-f",
            "{p}",
            "--locked",
            "--offline",
        ])
        .output()
        .unwrap();
    assert!(o.status.success());
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            Some((
                it.next()?.to_string(),
                it.next()?.strip_prefix('v')?.to_string(),
            ))
        })
        .filter(|(n, _)| n != pkg)
        .collect()
}

const OBJC2: &[&str] = &["`objc2`", "`block2`", "`dispatch2`", "`objc2-foundation`"];

#[test]
fn apple_targets_are_blocked_without_output() {
    // Tidak butuh cargo-about: ditolak sebelum alat dicari.
    let dir = scratch("apple");
    let out = dir.join("N.md");
    for t in ["aarch64-apple-darwin", "x86_64-apple-darwin"] {
        let o = licenses(
            &repo().join("crates/transcendence-cli"),
            &["--target", t, "--output", out.to_str().unwrap()],
        );
        fails(&o, "TD-37 K1");
        assert!(!out.exists());
    }
    let o = licenses(&repo(), &["--target", "x86_64-pc-windows-gnu"]);
    fails(&o, "belum diaudit");
}

#[test]
fn targets_get_their_own_notices() {
    if !have_cargo_about() {
        return;
    }
    let dir = scratch("targets");
    let linux = generate(
        "examples/showcase",
        "x86_64-unknown-linux-gnu",
        &dir.join("linux.md"),
    );
    let windows = generate(
        "examples/showcase",
        "x86_64-pc-windows-msvc",
        &dir.join("windows.md"),
    );
    let web = generate(
        "examples/showcase",
        "wasm32-unknown-unknown",
        &dir.join("web.md"),
    );

    // Linux desktop: WebKitGTK/gtk-rs, MPL-2.0 option-ext (+ sumber), CDLA.
    assert!(linux.contains("| `gtk` |"));
    assert!(linux.contains("## Mozilla Public License 2.0: Source Code Form"));
    assert!(linux.contains("<https://static.crates.io/crates/option-ext/option-ext-0.2.0.crate>"));
    assert!(linux.contains("(CDLA-Permissive-2.0)"));
    assert!(!linux.contains("Microsoft WebView2 SDK"));
    assert!(!linux.contains("`webview2-com"));

    // Windows MSVC: WebView2 + teks resmi Microsoft (K2), tanpa gtk.
    assert!(windows.contains("## Microsoft WebView2 SDK 1.0.3800.47"));
    let ms = fs::read_to_string(repo().join(
        "crates/transcendence-cli/licenses/texts/Microsoft.Web.WebView2-1.0.3800.47-LICENSE.txt",
    ))
    .unwrap();
    assert!(windows.contains(ms.trim_end()));
    assert!(windows.contains("| `webview2-com-sys` | 0.39.1 |"));
    assert!(!windows.contains("| `gtk` |"));

    // Web: wasm-bindgen ada; cssparser (MPL-2.0) ikut ter-link sejak Phase 2
    // (validasi CSS di `transcendence-core`), jadi teks MPL memang muncul.
    // Tanpa CDLA, Microsoft WebView2, atau gtk.
    assert!(web.contains("| `wasm-bindgen` |"));
    assert!(web.contains("| `cssparser` |"));
    assert!(web.contains("## Mozilla Public License 2.0: Source Code Form"));
    for absent in ["CDLA-Permissive-2.0", "Microsoft WebView2 SDK", "| `gtk` |"] {
        assert!(!web.contains(absent), "web memuat {absent}");
    }

    for (name, doc) in [("linux", &linux), ("windows", &windows), ("web", &web)] {
        for o in OBJC2 {
            assert!(!doc.contains(o), "{name} memuat {o}");
        }
        assert!(doc.contains("## Rust standard library"), "{name}");
        assert!(
            !doc.contains(&dir.display().to_string()),
            "{name}: path absolut"
        );
    }
}

#[test]
fn every_linked_crate_is_covered_and_host_crates_are_separated() {
    if !have_cargo_about() {
        return;
    }
    let dir = scratch("complete");
    for (pkg_dir, pkg, target) in [
        ("examples/showcase", "showcase", "x86_64-unknown-linux-gnu"),
        ("examples/showcase", "showcase", "x86_64-pc-windows-msvc"),
        ("examples/showcase", "showcase", "wasm32-unknown-unknown"),
        (
            "crates/transcendence-cli",
            "transcendence-cli",
            "x86_64-unknown-linux-gnu",
        ),
        (
            "crates/transcendence-cli",
            "transcendence-cli",
            "x86_64-pc-windows-msvc",
        ),
    ] {
        let doc = generate(pkg_dir, target, &dir.join(format!("{pkg}-{target}.md")));
        let linked = tree(pkg, target, "normal,no-proc-macro");
        let normal = tree(pkg, target, "normal");
        assert_eq!(components(&doc), linked, "{pkg} {target}");
        // Proc-macro dan dependensinya: di appendix, bukan di komponen.
        let host: BTreeSet<String> = normal
            .difference(&linked)
            .map(|(n, _)| n.clone())
            .filter(|n| !linked.iter().any(|(l, _)| l == n))
            .collect();
        let app = appendix(&doc);
        for h in &host {
            assert!(app.contains(h), "{pkg} {target}: {h} tidak di appendix");
        }
        // Build-dependency (cc, pkg-config, ...) tidak dianggap ter-link.
        for b in ["cc", "pkg-config", "system-deps", "cfg_aliases"] {
            assert!(
                !components(&doc).iter().any(|(n, _)| n == b),
                "{pkg} {target}: build-dependency {b} masuk komponen"
            );
        }
    }
}

#[test]
fn cli_archive_notices_match_audit_counts() {
    if !have_cargo_about() {
        return;
    }
    let dir = scratch("cli");
    let linux = generate(
        "crates/transcendence-cli",
        "x86_64-unknown-linux-gnu",
        &dir.join("l.md"),
    );
    let windows = generate(
        "crates/transcendence-cli",
        "x86_64-pc-windows-msvc",
        &dir.join("w.md"),
    );
    // TD-37 audit §9 awalnya 25 crate (Linux), 23 crate (Windows). Sejak
    // Phase 2 CLI memakai `transcendence-core` untuk CSP dev server, sehingga
    // cssparser/url dan transitifnya ikut: 56 crate (Linux), 54 crate (Windows).
    assert_eq!(components(&linux).len(), 56);
    assert_eq!(components(&windows).len(), 54);
    assert!(linux.contains("| `xxhash-rust` |") && linux.contains("(BSL-1.0)"));
    assert!(!windows.contains("webview2"));
}

#[test]
fn output_is_reproducible() {
    if !have_cargo_about() {
        return;
    }
    let dir = scratch("repro");
    for target in ["x86_64-pc-windows-msvc", "wasm32-unknown-unknown"] {
        let a = generate("examples/showcase", target, &dir.join("a.md"));
        let b = generate("examples/showcase", target, &dir.join("b.md"));
        assert_eq!(a, b, "{target}");
    }
}

fn custom_config(dir: &Path, edit: impl Fn(String) -> String) -> PathBuf {
    let base =
        fs::read_to_string(repo().join("crates/transcendence-cli/licenses/about.toml")).unwrap();
    let changed = edit(base.clone());
    assert_ne!(changed, base, "edit tidak mengubah konfigurasi");
    let p = dir.join("about.toml");
    fs::write(&p, changed).unwrap();
    p
}

#[test]
fn wrong_checksum_fails_without_output() {
    if !have_cargo_about() {
        return;
    }
    let dir = scratch("checksum");
    let out = dir.join("N.md");
    // Berkas dipatok (webview2-rs) dan berkas di paket (windows-rs).
    for (old, pkg_dir) in [
        (
            "0dcf41516e608bbcb6cdc5229feb7b86fe4a643b85e7df251133c93408fdac73",
            "examples/showcase",
        ),
        (
            "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383",
            "crates/transcendence-cli",
        ),
    ] {
        let cfg = custom_config(&dir, |s| {
            s.replace(
                old,
                "1111111111111111111111111111111111111111111111111111111111111111",
            )
        });
        let o = licenses(
            &repo().join(pkg_dir),
            &[
                "--target",
                "x86_64-pc-windows-msvc",
                "--config",
                cfg.to_str().unwrap(),
                "--output",
                out.to_str().unwrap(),
            ],
        );
        fails(&o, "checksum klarifikasi tidak cocok");
        assert!(!out.exists());
    }
}

#[test]
fn unaccepted_license_fails() {
    if !have_cargo_about() {
        return;
    }
    let dir = scratch("accepted");
    // xxhash-rust (BSL-1.0) ada di CLI Linux.
    let cfg = custom_config(&dir, |s| s.replace("    \"BSL-1.0\",\n", ""));
    let o = licenses(
        &repo().join("crates/transcendence-cli"),
        &[
            "--target",
            "x86_64-unknown-linux-gnu",
            "--config",
            cfg.to_str().unwrap(),
        ],
    );
    fails(&o, "tidak diterima kebijakan");
    assert!(o.stdout.is_empty());
}

/// Workspace kecil: aplikasi `app` (publish = false) + dependensi path
/// `dep` dengan lisensi dan berkas yang ditentukan tes.
fn fixture(name: &str, license: &str, license_file: Option<&str>) -> PathBuf {
    let d = scratch(name);
    fs::create_dir_all(d.join("app/src")).unwrap();
    fs::create_dir_all(d.join("dep/src")).unwrap();
    fs::write(
        d.join("app/Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\npublish = false\n\
         [dependencies]\ndep = { path = \"../dep\" }\n[workspace]\n",
    )
    .unwrap();
    fs::write(d.join("app/src/main.rs"), "fn main() { dep::f(); }\n").unwrap();
    fs::write(
        d.join("dep/Cargo.toml"),
        format!(
            "[package]\nname = \"dep\"\nversion = \"1.0.0\"\nedition = \"2021\"\n\
             license = \"{license}\"\n"
        ),
    )
    .unwrap();
    fs::write(d.join("dep/src/lib.rs"), "pub fn f() {}\n").unwrap();
    if let Some(text) = license_file {
        fs::write(d.join("dep/LICENSE"), text).unwrap();
    }
    let ok = Command::new("cargo")
        .current_dir(d.join("app"))
        .args(["generate-lockfile", "--offline"])
        .status()
        .unwrap()
        .success();
    assert!(ok);
    d.join("app")
}

const MIT_BODY: &str =
    "Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the \"Software\"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
";

#[test]
fn fixture_with_real_license_passes() {
    if !have_cargo_about() {
        return;
    }
    let app = fixture(
        "fx-ok",
        "MIT",
        Some(&format!(
            "MIT License\n\nCopyright (c) 2024 Fixture Author\n\n{MIT_BODY}"
        )),
    );
    let o = licenses(&app, &["--target", "x86_64-unknown-linux-gnu"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let doc = String::from_utf8_lossy(&o.stdout);
    assert!(doc.contains("| `dep` | 1.0.0 | MIT |"), "{doc}");
    assert!(doc.contains("Copyright (c) 2024 Fixture Author"));
    assert!(
        !doc.contains("| `app` |"),
        "aplikasi sendiri bukan pihak ketiga"
    );
}

#[test]
fn placeholder_copyright_fails() {
    if !have_cargo_about() {
        return;
    }
    let app = fixture(
        "fx-placeholder",
        "MIT",
        Some(&format!(
            "MIT License\n\nCopyright (c) <year> <copyright holders>\n\n{MIT_BODY}"
        )),
    );
    let o = licenses(&app, &["--target", "x86_64-unknown-linux-gnu"]);
    fails(&o, "placeholder");
    assert!(o.stdout.is_empty());
}

#[test]
fn missing_license_file_fails_as_generic_text() {
    if !have_cargo_about() {
        return;
    }
    let app = fixture("fx-nofile", "MIT", None);
    let o = licenses(&app, &["--target", "x86_64-unknown-linux-gnu"]);
    fails(&o, "generik");
}

#[test]
fn unknown_license_fails() {
    if !have_cargo_about() {
        return;
    }
    let app = fixture("fx-gpl", "GPL-3.0-only", None);
    let o = licenses(&app, &["--target", "x86_64-unknown-linux-gnu"]);
    fails(&o, "cargo-about gagal");
}
