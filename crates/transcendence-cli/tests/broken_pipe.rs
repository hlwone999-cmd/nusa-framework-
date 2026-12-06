//! Regresi KB-14: CLI tidak boleh panic ("failed printing to stdout: Broken
//! pipe", kode 101) saat pembaca output sudah menutup pipe, mis.
//! `transcendence info | head -1`.
//!
//! Ujung baca pipe ditutup **sebelum** proses dijalankan, sehingga setiap
//! penulisan pasti gagal dengan `BrokenPipe` (Rust mengabaikan SIGPIPE, jadi
//! kegagalan muncul sebagai error tulis, bukan sinyal). Tes ini tidak
//! bergantung pada waktu.

use std::io::pipe;
use std::process::{Command, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_transcendence");

/// Jalankan CLI dengan stdout dan/atau stderr ke pipe yang sudah ditutup.
/// Mengembalikan kode keluar dan stderr (bila stderr tidak ikut ditutup).
fn run_closed(args: &[&str], close_stdout: bool, close_stderr: bool) -> (Option<i32>, String) {
    let mut cmd = Command::new(EXE);
    cmd.args(args).stdin(Stdio::null());
    if close_stdout {
        let (reader, writer) = pipe().expect("pipe");
        drop(reader);
        cmd.stdout(writer);
    } else {
        cmd.stdout(Stdio::null());
    }
    if close_stderr {
        let (reader, writer) = pipe().expect("pipe");
        drop(reader);
        cmd.stderr(writer);
    } else {
        cmd.stderr(Stdio::piped());
    }
    let out = cmd.output().expect("binary bisa dijalankan");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn assert_no_panic(args: &[&str], code: Option<i32>, err: &str) {
    assert_ne!(code, Some(101), "{args:?} panic (kode 101):\n{err}");
    assert!(
        !err.contains("panicked") && !err.contains("Broken pipe"),
        "{args:?} menulis panic/Broken pipe ke stderr:\n{err}"
    );
}

#[test]
fn info_with_closed_stdout_exits_cleanly() {
    let (code, err) = run_closed(&["info"], true, false);
    assert_no_panic(&["info"], code, &err);
    // `info` tidak pernah gagal; output yang tidak terbaca dibuang.
    assert_eq!(code, Some(0), "{err}");
}

#[test]
fn help_and_version_with_closed_stdout_exit_cleanly() {
    for args in [
        &["--help"][..],
        &["--version"][..],
        &["build", "--help"][..],
    ] {
        let (code, err) = run_closed(args, true, false);
        assert_no_panic(args, code, &err);
        assert_eq!(code, Some(0), "{args:?}: {err}");
    }
}

#[test]
fn doctor_with_closed_stdout_keeps_its_own_exit_code() {
    // Kode `doctor` bergantung pada toolchain mesin (0 atau 1); yang diuji:
    // bukan panic, dan kodenya sama dengan saat stdout terbaca.
    let (code, err) = run_closed(&["doctor"], true, false);
    assert_no_panic(&["doctor"], code, &err);
    let normal = Command::new(EXE)
        .arg("doctor")
        .stdin(Stdio::null())
        .output()
        .expect("binary bisa dijalankan");
    assert_eq!(code, normal.status.code(), "{err}");
}

#[test]
fn usage_error_with_closed_stderr_keeps_exit_code_2() {
    // Pesan error ditulis ke stderr; stderr yang tertutup tidak boleh
    // mengubah kode keluar menjadi panic.
    let (code, _) = run_closed(&["perintah-tidak-ada"], true, true);
    assert_eq!(code, Some(2));
    let (code, _) = run_closed(&[], true, true);
    assert_eq!(code, Some(2));
}

// --- Error I/O selain BrokenPipe tidak boleh ditelan diam-diam. ---
//
// `/dev/full` menolak setiap penulisan dengan ENOSPC (`StorageFull`), error
// yang deterministik dan bukan BrokenPipe. Hanya ada di Linux; di Windows dan
// macOS perilaku ini diuji lewat unit test `out::tests` (penulis tiruan).

#[cfg(target_os = "linux")]
fn run_dev_full(args: &[&str], full_stdout: bool, full_stderr: bool) -> (Option<i32>, String) {
    use std::fs::OpenOptions;
    let full = || {
        OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .expect("/dev/full")
    };
    let mut cmd = Command::new(EXE);
    cmd.args(args).stdin(Stdio::null());
    if full_stdout {
        cmd.stdout(full());
    } else {
        cmd.stdout(Stdio::null());
    }
    if full_stderr {
        cmd.stderr(full());
    } else {
        cmd.stderr(Stdio::piped());
    }
    let out = cmd.output().expect("binary bisa dijalankan");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[cfg(target_os = "linux")]
#[test]
fn stdout_write_error_is_reported_and_fails_the_command() {
    for args in [&["info"][..], &["--version"][..], &["--help"][..]] {
        let (code, err) = run_dev_full(args, true, false);
        assert_ne!(code, Some(101), "{args:?} panic:\n{err}");
        assert!(!err.contains("panicked"), "{args:?}:\n{err}");
        assert_eq!(code, Some(1), "{args:?} harus gagal (kode 1):\n{err}");
        assert_eq!(
            err.matches("error: gagal menulis ke stdout").count(),
            1,
            "{args:?} harus melaporkan error tepat sekali:\n{err}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn stderr_write_error_fails_the_command_without_panic() {
    // `--version` berhasil (stdout normal) tetapi tidak menulis ke stderr: 0.
    let (code, _) = run_dev_full(&["--version"], false, true);
    assert_eq!(code, Some(0));
    // Tanpa perintah: USAGE ke stderr (gagal ENOSPC) lalu error pemakaian.
    // Kode error perintah (2) dipertahankan, tidak menjadi 101 atau 1.
    let (code, _) = run_dev_full(&[], false, true);
    assert_eq!(code, Some(2));
}

#[cfg(target_os = "linux")]
#[test]
fn command_error_code_wins_over_output_error() {
    // Pemakaian salah tetap kode 2 walau stdout juga gagal ditulis.
    let (code, err) = run_dev_full(&["perintah-tidak-ada"], true, false);
    assert_eq!(code, Some(2), "{err}");
}
