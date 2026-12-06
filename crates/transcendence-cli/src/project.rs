//! Informasi proyek: nama paket (Cargo.toml diurai dengan crate `toml`),
//! `cargo metadata` (JSON), dan versi dependensi dari `Cargo.lock`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crate::error::{Error, Result};

/// Nama paket yang aman dipakai sebagai nama crate, folder, dan file:
/// `[A-Za-z0-9_-]`, diawali huruf, maks. 64, bukan kata kunci Rust/nama crate
/// bawaan/nama perangkat Windows.
pub fn validate_package_name(name: &str) -> Result<()> {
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
    let err = |why: &str| {
        Err(Error::usage(format!(
            "nama paket {name:?} tidak valid: {why}"
        )))
    };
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

/// String TOML dasar dengan escape (untuk path di Cargo.toml template).
pub fn toml_string(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

/// Isi `Cargo.toml` yang relevan untuk CLI.
#[derive(Debug, PartialEq, Eq)]
pub enum Manifest {
    Package(String),
    /// Root workspace tanpa `[package]`; berisi anggota (pola apa adanya).
    Workspace(Vec<String>),
}

/// Urai isi `Cargo.toml`.
pub fn parse_manifest(src: &str) -> Result<Manifest> {
    let doc: toml::Table = src
        .parse()
        .map_err(|e| Error::new(format!("Cargo.toml tidak valid: {e}")))?;
    if let Some(pkg) = doc.get("package") {
        let name = pkg
            .get("name")
            .and_then(|n| n.as_str())
            .ok_or_else(|| Error::new("Cargo.toml: [package] tidak punya `name` berupa string"))?;
        return Ok(Manifest::Package(name.to_string()));
    }
    if let Some(ws) = doc.get("workspace") {
        let members = ws
            .get("members")
            .and_then(|m| m.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        return Ok(Manifest::Workspace(members));
    }
    Err(Error::new(
        "Cargo.toml tidak punya [package] maupun [workspace]",
    ))
}

/// Nama paket dari `-p` atau `Cargo.toml` di folder kerja.
pub fn package_name(pkg: Option<&str>) -> Result<String> {
    if let Some(p) = pkg {
        validate_package_name(p)?;
        return Ok(p.to_string());
    }
    let src = fs::read_to_string("Cargo.toml").map_err(|_| {
        Error::new("Cargo.toml tidak ditemukan di folder ini")
            .hint("jalankan dari folder proyek, atau pakai -p <paket>")
    })?;
    match parse_manifest(&src)? {
        Manifest::Package(name) => {
            validate_package_name(&name)?;
            Ok(name)
        }
        Manifest::Workspace(members) => Err(Error::new(
            "Cargo.toml ini adalah root workspace; paket mana yang dimaksud?",
        )
        .hint(format!(
            "pakai -p <paket>{}",
            if members.is_empty() {
                String::new()
            } else {
                format!(" (anggota: {})", members.join(", "))
            }
        ))),
    }
}

/// Hasil `cargo metadata --no-deps` yang dipakai CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metadata {
    pub target_dir: PathBuf,
    pub workspace_root: PathBuf,
}

pub fn parse_metadata(json: &str) -> Option<Metadata> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    Some(Metadata {
        target_dir: PathBuf::from(v.get("target_directory")?.as_str()?),
        workspace_root: PathBuf::from(v.get("workspace_root")?.as_str()?),
    })
}

/// `cargo metadata` untuk folder kerja; `None` bila bukan proyek Cargo.
pub fn metadata() -> Option<Metadata> {
    let out = Command::new("cargo")
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_metadata(&String::from_utf8_lossy(&out.stdout))
}

pub fn target_dir() -> PathBuf {
    metadata()
        .map(|m| m.target_dir)
        .unwrap_or_else(|| PathBuf::from("target"))
}

/// Versi paket `name` di isi `Cargo.lock` (versi pertama bila ada beberapa).
pub fn lock_version(lock: &str, name: &str) -> Option<String> {
    let doc: toml::Table = lock.parse().ok()?;
    doc.get("package")?
        .as_array()?
        .iter()
        .find(|p| p.get("name").and_then(|n| n.as_str()) == Some(name))?
        .get("version")?
        .as_str()
        .map(String::from)
}

/// `Cargo.lock` proyek ini (di root workspace), bila ada.
pub fn read_lock() -> Option<String> {
    let root = metadata()
        .map(|m| m.workspace_root)
        .unwrap_or_else(|| PathBuf::from("."));
    fs::read_to_string(root.join("Cargo.lock")).ok()
}

/// Versi dari keluaran `wasm-bindgen --version` (`"wasm-bindgen 0.2.130"`).
pub fn parse_tool_version(out: &str) -> Option<String> {
    out.split_whitespace()
        .find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(|w| {
            w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.')
                .to_string()
        })
}

/// Versi `wasm-bindgen` CLI yang terpasang.
pub fn wasm_bindgen_cli_version() -> Option<String> {
    let out = Command::new("wasm-bindgen")
        .arg("--version")
        .output()
        .ok()?;
    parse_tool_version(&String::from_utf8_lossy(&out.stdout))
}

/// CLI `wasm-bindgen` harus sama persis dengan crate `wasm-bindgen` di
/// Cargo.lock; bila tidak, build web gagal dengan pesan skema yang
/// membingungkan.
pub fn check_wasm_bindgen(cli: Option<&str>, lock: Option<&str>) -> Result<()> {
    let install = |v: &str| format!("cargo install wasm-bindgen-cli --version {v} --locked");
    match (cli, lock) {
        (None, Some(l)) => Err(Error::new("wasm-bindgen CLI tidak ditemukan").hint(install(l))),
        (None, None) => Err(Error::new("wasm-bindgen CLI tidak ditemukan")
            .hint("cargo install wasm-bindgen-cli --locked")),
        (Some(c), Some(l)) if c != l => Err(Error::new(format!(
            "versi wasm-bindgen CLI ({c}) berbeda dengan crate wasm-bindgen di Cargo.lock ({l})"
        ))
        .hint(install(l))),
        _ => Ok(()),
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
        // Apa pun bentuk kutipnya, nilainya harus kembali utuh.
        for raw in [r#"C:\x"y"#, "a\nb\u{7f}", "'", r#"a'b"c\"#] {
            let back: toml::Table = format!("a = {}", toml_string(raw)).parse().unwrap();
            assert_eq!(back["a"].as_str(), Some(raw), "{raw:?}");
        }
    }

    #[test]
    fn manifests_are_parsed_as_toml() {
        // Kasus yang salah dibaca parser per baris sebelum Fase 4.
        assert_eq!(
            parse_manifest("[package]\nname = 'kutip'\n").unwrap(),
            Manifest::Package("kutip".into())
        );
        assert_eq!(
            parse_manifest("[package]\nnamespace-x = \"zz\"\nname=\"ok\"\n").unwrap(),
            Manifest::Package("ok".into())
        );
        assert_eq!(
            parse_manifest("[package]\nname = \"a\" # komentar\n[dependencies]\nname = \"b\"")
                .unwrap(),
            Manifest::Package("a".into())
        );
        assert_eq!(
            parse_manifest("[workspace]\nmembers = [\"a\", \"crates/*\"]\n").unwrap(),
            Manifest::Workspace(vec!["a".into(), "crates/*".into()])
        );
        assert!(parse_manifest("[package\nname=").is_err());
        assert!(parse_manifest("[package]\nname = 3").is_err());
        assert!(parse_manifest("[dependencies]\n").is_err());
    }

    #[test]
    fn metadata_json_handles_windows_paths() {
        let m = parse_metadata(
            r#"{"packages":[],"target_directory":"C:\\Users\\a \"b\"\\target","workspace_root":"C:\\w"}"#,
        )
        .unwrap();
        assert_eq!(m.target_dir, PathBuf::from("C:\\Users\\a \"b\"\\target"));
        assert_eq!(m.workspace_root, PathBuf::from("C:\\w"));
        assert_eq!(parse_metadata("bukan json"), None);
    }

    #[test]
    fn lock_versions() {
        let lock = "version = 4\n[[package]]\nname = \"wasm-bindgen\"\nversion = \"0.2.130\"\n\
                    [[package]]\nname = \"wasm-bindgen-macro\"\nversion = \"0.2.130\"\n";
        assert_eq!(
            lock_version(lock, "wasm-bindgen").as_deref(),
            Some("0.2.130")
        );
        assert_eq!(lock_version(lock, "transcendence"), None);
    }

    #[test]
    fn wasm_bindgen_versions_must_match() {
        assert_eq!(
            parse_tool_version("wasm-bindgen 0.2.130\n").as_deref(),
            Some("0.2.130")
        );
        assert!(check_wasm_bindgen(Some("0.2.130"), Some("0.2.130")).is_ok());
        assert!(check_wasm_bindgen(Some("0.2.130"), None).is_ok());
        let e = check_wasm_bindgen(Some("0.2.100"), Some("0.2.130")).unwrap_err();
        assert!(e.to_string().contains("--version 0.2.130 --locked"), "{e}");
        let e = check_wasm_bindgen(None, Some("0.2.130")).unwrap_err();
        assert!(e.to_string().contains("tidak ditemukan"), "{e}");
    }
}
