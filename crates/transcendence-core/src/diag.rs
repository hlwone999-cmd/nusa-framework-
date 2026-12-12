//! Diagnostik runtime: peringatan dan error yang tidak menghentikan aplikasi
//! (mis. key ganda, atribut ditolak, task panic).
//!
//! Secara bawaan ditulis ke stderr. Renderer web mengarahkannya ke `console`.

use std::cell::RefCell;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Warn,
    Error,
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Level::Warn => "peringatan",
            Level::Error => "error",
        })
    }
}

type Sink = Box<dyn Fn(Level, &str)>;

thread_local! {
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
}

/// Ganti tujuan diagnostik untuk thread ini.
pub fn set_sink(f: impl Fn(Level, &str) + 'static) {
    SINK.with(|s| *s.borrow_mut() = Some(Box::new(f)));
}

/// Laporkan diagnostik.
pub fn report(level: Level, msg: impl AsRef<str>) {
    let msg = msg.as_ref();
    let handled = SINK.with(|s| match s.try_borrow() {
        Ok(s) => match &*s {
            Some(f) => {
                f(level, msg);
                true
            }
            None => false,
        },
        Err(_) => false,
    });
    if !handled {
        eprintln!("[nusa] {level}: {msg}");
    }
}

pub fn warn(msg: impl AsRef<str>) {
    report(Level::Warn, msg)
}

pub fn error(msg: impl AsRef<str>) {
    report(Level::Error, msg)
}

thread_local! {
    static SEEN: RefCell<std::collections::HashSet<String>> = RefCell::new(Default::default());
}

/// Seperti [`warn`], tetapi pesan yang sama hanya dilaporkan sekali per thread
/// (dibatasi 1.000 pesan berbeda).
pub fn warn_once(msg: impl Into<String>) {
    let msg = msg.into();
    let fresh = SEEN.with(|s| {
        let mut s = s.borrow_mut();
        if s.len() >= 1000 || s.contains(&msg) {
            return false;
        }
        s.insert(msg.clone());
        true
    });
    if fresh {
        warn(msg);
    }
}

/// Seperti [`error`], tetapi pesan yang sama hanya dilaporkan sekali per
/// thread (dibatasi 1.000 pesan berbeda) — dipakai untuk pengingat
/// fail-fast yang berulang (D4/ADR-004).
pub fn error_once(msg: impl Into<String>) {
    let msg = msg.into();
    let fresh = SEEN.with(|s| {
        let mut s = s.borrow_mut();
        if s.len() >= 1000 || s.contains(&msg) {
            return false;
        }
        s.insert(msg.clone());
        true
    });
    if fresh {
        error(msg);
    }
}
