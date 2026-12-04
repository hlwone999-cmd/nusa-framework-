//! Penyimpanan key-value persisten yang tetap ada setelah aplikasi ditutup.
//!
//! * Web: `localStorage` browser.
//! * Desktop/mobile: file di folder data aplikasi.
//!
//! `set`/`remove` mengembalikan `Result` (ADR-009): kegagalan menulis
//! (disk penuh, izin, kuota browser) dilaporkan, dan nilai di memori **tidak**
//! berubah bila penulisan gagal.

use std::cell::RefCell;
use std::fmt;

/// Jenis kegagalan penyimpanan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageErrorKind {
    /// Penyimpanan tidak tersedia (mis. `localStorage` diblokir).
    Unavailable,
    /// Kuota/ruang habis.
    Quota,
    /// Kegagalan I/O lain.
    Io,
}

/// Error dari [`set`]/[`remove`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageError {
    pub kind: StorageErrorKind,
    pub message: String,
}

impl StorageError {
    pub fn new(kind: StorageErrorKind, message: impl Into<String>) -> Self {
        StorageError {
            kind,
            message: message.into(),
        }
    }
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "penyimpanan gagal ({:?}): {}", self.kind, self.message)
    }
}

impl std::error::Error for StorageError {}

/// Implementasi penyimpanan; dipasang oleh renderer platform.
pub trait Backend {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&mut self, key: &str, value: &str) -> Result<(), StorageError>;
    fn remove(&mut self, key: &str) -> Result<(), StorageError>;
}

/// Penyimpanan di memori (dipakai di tes, atau sebelum renderer dipasang).
#[derive(Default)]
pub struct Memory(std::collections::HashMap<String, String>);

impl Backend for Memory {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set(&mut self, key: &str, value: &str) -> Result<(), StorageError> {
        self.0.insert(key.into(), value.into());
        Ok(())
    }
    fn remove(&mut self, key: &str) -> Result<(), StorageError> {
        self.0.remove(key);
        Ok(())
    }
}

thread_local! {
    static BACKEND: RefCell<Box<dyn Backend>> = RefCell::new(Box::new(Memory::default()));
}

/// Dipakai renderer platform.
pub fn set_backend(b: impl Backend + 'static) {
    BACKEND.with(|s| *s.borrow_mut() = Box::new(b));
}

pub fn get(key: &str) -> Option<String> {
    BACKEND.with(|s| s.borrow().get(key))
}

/// Simpan nilai. Bila gagal, nilai lama tetap berlaku.
pub fn set(key: &str, value: &str) -> Result<(), StorageError> {
    BACKEND.with(|s| s.borrow_mut().set(key, value))
}

/// Hapus nilai. Menghapus kunci yang tidak ada bukan error.
pub fn remove(key: &str) -> Result<(), StorageError> {
    BACKEND.with(|s| s.borrow_mut().remove(key))
}
