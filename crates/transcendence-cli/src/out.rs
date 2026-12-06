//! Output CLI yang tidak pernah panic (KB-14).
//!
//! `println!`/`eprintln!` panic bila penulisan gagal, mis. `transcendence info
//! | head -1`: `head` menutup pipe, penulisan berikutnya gagal dengan
//! `BrokenPipe`, dan CLI keluar dengan kode 101 beserta pesan panic.
//!
//! Makro `outln!`/`out!` (stdout) dan `errln!` (stderr) di sini (tersedia di
//! seluruh crate lewat `#[macro_use]` di `main.rs`) mengabaikan
//! kegagalan tulis: output yang tidak bisa dibaca siapa pun dibuang, dan
//! perintah tetap berjalan sampai selesai dengan kode keluarnya sendiri.
//! Tidak memanggil `exit` di tengah jalan, karena `transcendence dev` harus
//! tetap sempat menghentikan aplikasi anaknya.

use std::fmt;
use std::io::{self, Write};

/// Tulis ke stdout; kegagalan (termasuk `BrokenPipe`) diabaikan.
pub fn stdout(args: fmt::Arguments<'_>, newline: bool) {
    let mut s = io::stdout().lock();
    let _ = write_to(&mut s, args, newline);
}

/// Tulis ke stderr; kegagalan diabaikan.
pub fn stderr(args: fmt::Arguments<'_>) {
    let mut s = io::stderr().lock();
    let _ = write_to(&mut s, args, true);
}

fn write_to(w: &mut impl Write, args: fmt::Arguments<'_>, newline: bool) -> io::Result<()> {
    w.write_fmt(args)?;
    if newline {
        w.write_all(b"\n")?;
    }
    w.flush()
}

/// Seperti `println!`, tetapi tidak panic bila stdout tertutup.
macro_rules! outln {
    () => { $crate::out::stdout(format_args!(""), true) };
    ($($arg:tt)*) => { $crate::out::stdout(format_args!($($arg)*), true) };
}

/// Seperti `print!`, tetapi tidak panic bila stdout tertutup.
#[allow(unused_macros)]
macro_rules! out {
    ($($arg:tt)*) => { $crate::out::stdout(format_args!($($arg)*), false) };
}

/// Seperti `eprintln!`, tetapi tidak panic bila stderr tertutup.
macro_rules! errln {
    ($($arg:tt)*) => { $crate::out::stderr(format_args!($($arg)*)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Penulis yang selalu gagal seperti pipe yang sudah ditutup.
    struct Closed;
    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
    }

    #[test]
    fn broken_pipe_is_an_error_value_not_a_panic() {
        let e = write_to(&mut Closed, format_args!("x {}", 1), true).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::BrokenPipe);
    }

    #[test]
    fn writes_text_and_optional_newline() {
        let mut v = Vec::new();
        write_to(&mut v, format_args!("a{}", 1), true).unwrap();
        write_to(&mut v, format_args!("b"), false).unwrap();
        assert_eq!(v, b"a1\nb");
    }
}
