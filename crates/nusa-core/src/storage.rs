//! Penyimpanan key-value persisten yang tetap ada setelah aplikasi ditutup.
//!
//! * Web: `localStorage` browser.
//! * Desktop/mobile: file di folder data aplikasi.

use std::cell::RefCell;

/// Implementasi penyimpanan; dipasang oleh renderer platform.
pub trait Backend {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&mut self, key: &str, value: &str);
    fn remove(&mut self, key: &str);
}

/// Penyimpanan di memori (dipakai di tes, atau sebelum renderer dipasang).
#[derive(Default)]
pub struct Memory(std::collections::HashMap<String, String>);

impl Backend for Memory {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set(&mut self, key: &str, value: &str) {
        self.0.insert(key.into(), value.into());
    }
    fn remove(&mut self, key: &str) {
        self.0.remove(key);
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

pub fn set(key: &str, value: &str) {
    BACKEND.with(|s| s.borrow_mut().set(key, value))
}

pub fn remove(key: &str) {
    BACKEND.with(|s| s.borrow_mut().remove(key))
}
