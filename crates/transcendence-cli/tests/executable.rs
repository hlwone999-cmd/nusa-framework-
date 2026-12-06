//! Executable CLI bernama `transcendence` (D9, ADR-021). Tes ini menjalankan
//! binary hasil build sungguhan. `CARGO_BIN_EXE_transcendence` hanya ada bila
//! target binary bernama `transcendence`, jadi tes ini tidak bisa dikompilasi
//! kalau nama binary berubah.

use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_transcendence");

fn run(args: &[&str]) -> (i32, String, String) {
    let o = Command::new(EXE)
        .args(args)
        .output()
        .expect("binary bisa dijalankan");
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn help_names_the_transcendence_executable() {
    let (code, out, _) = run(&["--help"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("Penggunaan: transcendence <perintah>"),
        "{out}"
    );
    assert!(out.contains("--transcendence-path"), "{out}");
    assert!(
        !out.contains("nusa "),
        "bantuan masih menyebut executable nusa:\n{out}"
    );
}

#[test]
fn version_prints_executable_and_crate_version() {
    let (code, out, _) = run(&["--version"]);
    assert_eq!(code, 0);
    assert_eq!(
        out.trim(),
        format!("transcendence {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn old_nusa_path_flag_is_rejected_with_hint() {
    let (code, _, err) = run(&["new", "x", "--nusa-path", "/tmp"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("flag tidak dikenal: --nusa-path"), "{err}");
    assert!(err.contains("--transcendence-path"), "{err}");
}

#[test]
fn hints_refer_to_transcendence() {
    let (code, _, err) = run(&["biuld"]);
    assert_eq!(code, 2);
    assert!(err.contains("maksud Anda `transcendence build`?"), "{err}");
}

/// Hanya satu target binary, bernama `transcendence`; tidak ada alias `nusa`.
#[test]
fn only_binary_target_is_transcendence() {
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .unwrap()
        .parse::<toml::Table>()
        .unwrap();
    let bins: Vec<&str> = manifest["bin"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["name"].as_str().unwrap())
        .collect();
    assert_eq!(bins, ["transcendence"]);
    assert!(!std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src/bin")).exists());
}
