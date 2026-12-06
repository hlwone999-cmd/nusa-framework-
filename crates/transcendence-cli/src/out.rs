//! Output CLI yang tidak pernah panic (KB-14).
//!
//! `println!`/`eprintln!` panic bila penulisan gagal, mis. `transcendence info
//! | head -1`: `head` menutup pipe, penulisan berikutnya gagal dengan
//! `BrokenPipe`, dan CLI keluar dengan kode 101 beserta pesan panic.
//!
//! Makro `outln!`/`out!` (stdout) dan `errln!` (stderr) di sini (tersedia di
//! seluruh crate lewat `#[macro_use]` di `main.rs`) menangani kegagalan tulis
//! tanpa panic:
//!
//! * **`BrokenPipe`** — pembaca sudah pergi; output yang tidak bisa dibaca
//!   siapa pun dibuang tanpa pesan, dan kode keluar tetap milik perintahnya.
//! * **Error I/O lain** (mis. disk penuh, `EIO`) — tidak ditelan: dicatat
//!   ([`failed`]), dilaporkan sekali ke stderr (`error: gagal menulis ke
//!   stdout: ...`) bila stderr masih bisa ditulis, dan `main` mengubah kode
//!   keluar 0 menjadi 1. Kode error perintah sendiri (1, 2) tidak diubah.
//!
//! Tidak memanggil `exit` di tengah jalan, karena `transcendence dev` harus
//! tetap sempat menghentikan aplikasi anaknya.

use std::fmt;
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};

/// Aliran output CLI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Stdout,
    Stderr,
}

impl Stream {
    fn name(self) -> &'static str {
        match self {
            Stream::Stdout => "stdout",
            Stream::Stderr => "stderr",
        }
    }
}

/// Status kegagalan output selama proses berjalan.
pub struct State {
    failed: AtomicBool,
    stdout_reported: AtomicBool,
}

impl State {
    pub const fn new() -> Self {
        State {
            failed: AtomicBool::new(false),
            stdout_reported: AtomicBool::new(false),
        }
    }

    /// Catat hasil satu penulisan. `BrokenPipe` diabaikan; error lain
    /// menandai kegagalan dan (untuk stdout, sekali saja) dilaporkan ke
    /// `report`. Kegagalan menulis laporan itu sendiri diabaikan: kode
    /// keluar tetap mencerminkannya.
    pub fn record(&self, stream: Stream, result: io::Result<()>, report: &mut dyn Write) {
        let Err(e) = result else { return };
        if e.kind() == io::ErrorKind::BrokenPipe {
            return;
        }
        self.failed.store(true, Ordering::SeqCst);
        if stream == Stream::Stdout && !self.stdout_reported.swap(true, Ordering::SeqCst) {
            let _ = writeln!(report, "error: gagal menulis ke {}: {e}", stream.name());
            let _ = report.flush();
        }
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::SeqCst)
    }
}

impl Default for State {
    fn default() -> Self {
        State::new()
    }
}

static STATE: State = State::new();

/// `true` bila ada penulisan stdout/stderr yang gagal dengan error selain
/// `BrokenPipe`. `main` memakainya untuk kode keluar.
pub fn failed() -> bool {
    STATE.failed()
}

/// Tulis ke stdout. Lihat dokumentasi modul untuk penanganan error.
pub fn stdout(args: fmt::Arguments<'_>, newline: bool) {
    let r = write_to(&mut io::stdout().lock(), args, newline);
    STATE.record(Stream::Stdout, r, &mut io::stderr().lock());
}

/// Tulis ke stderr. Error selain `BrokenPipe` dicatat (tidak bisa dilaporkan
/// ke stderr itu sendiri).
pub fn stderr(args: fmt::Arguments<'_>) {
    let r = write_to(&mut io::stderr().lock(), args, true);
    STATE.record(Stream::Stderr, r, &mut io::sink());
}

fn write_to(w: &mut impl Write, args: fmt::Arguments<'_>, newline: bool) -> io::Result<()> {
    w.write_fmt(args)?;
    if newline {
        w.write_all(b"\n")?;
    }
    w.flush()
}

/// Seperti `println!`, tetapi tidak panic bila stdout gagal ditulis.
macro_rules! outln {
    () => { $crate::out::stdout(format_args!(""), true) };
    ($($arg:tt)*) => { $crate::out::stdout(format_args!($($arg)*), true) };
}

/// Seperti `print!`, tetapi tidak panic bila stdout gagal ditulis.
#[allow(unused_macros)]
macro_rules! out {
    ($($arg:tt)*) => { $crate::out::stdout(format_args!($($arg)*), false) };
}

/// Seperti `eprintln!`, tetapi tidak panic bila stderr gagal ditulis.
macro_rules! errln {
    ($($arg:tt)*) => { $crate::out::stderr(format_args!($($arg)*)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Penulis yang selalu gagal dengan `kind` tertentu.
    struct Failing(io::ErrorKind);
    impl Write for Failing {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(self.0))
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::from(self.0))
        }
    }

    fn fail(kind: io::ErrorKind) -> io::Result<()> {
        write_to(&mut Failing(kind), format_args!("x {}", 1), true)
    }

    #[test]
    fn broken_pipe_is_an_error_value_not_a_panic() {
        let e = fail(io::ErrorKind::BrokenPipe).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::BrokenPipe);
    }

    #[test]
    fn broken_pipe_is_ignored_silently() {
        let s = State::new();
        let mut report = Vec::new();
        for stream in [Stream::Stdout, Stream::Stderr] {
            s.record(stream, fail(io::ErrorKind::BrokenPipe), &mut report);
        }
        assert!(!s.failed());
        assert!(report.is_empty());
    }

    #[test]
    fn other_stdout_errors_fail_and_are_reported_once() {
        let s = State::new();
        let mut report = Vec::new();
        for kind in [io::ErrorKind::StorageFull, io::ErrorKind::Other] {
            s.record(Stream::Stdout, fail(kind), &mut report);
        }
        assert!(s.failed());
        let text = String::from_utf8(report).unwrap();
        assert_eq!(
            text.matches("error: gagal menulis ke stdout").count(),
            1,
            "{text}"
        );
        // BrokenPipe setelahnya tidak menghapus status gagal.
        s.record(
            Stream::Stdout,
            fail(io::ErrorKind::BrokenPipe),
            &mut io::sink(),
        );
        assert!(s.failed());
    }

    #[test]
    fn other_stderr_errors_fail_without_report() {
        let s = State::new();
        let mut report = Vec::new();
        s.record(
            Stream::Stderr,
            fail(io::ErrorKind::PermissionDenied),
            &mut report,
        );
        assert!(s.failed());
        assert!(report.is_empty());
    }

    #[test]
    fn failing_report_sink_does_not_panic() {
        let s = State::new();
        let mut sink = Failing(io::ErrorKind::Other);
        s.record(Stream::Stdout, fail(io::ErrorKind::Other), &mut sink);
        assert!(s.failed());
    }

    #[test]
    fn success_changes_nothing() {
        let s = State::new();
        let mut v = Vec::new();
        s.record(
            Stream::Stdout,
            write_to(&mut v, format_args!("ok"), true),
            &mut io::sink(),
        );
        assert!(!s.failed());
        assert_eq!(v, b"ok\n");
    }

    #[test]
    fn writes_text_and_optional_newline() {
        let mut v = Vec::new();
        write_to(&mut v, format_args!("a{}", 1), true).unwrap();
        write_to(&mut v, format_args!("b"), false).unwrap();
        assert_eq!(v, b"a1\nb");
    }
}
