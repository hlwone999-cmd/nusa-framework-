//! Kunci asal halaman webview (ADR-014).
//!
//! Halaman Nusa dimuat dari HTML langsung (`about:blank` di WebKitGTK). URL
//! pertama yang dilihat (navigasi awal atau pesan IPC pertama) dicatat sebagai
//! asal halaman (*trust on first use*). Setelah itu:
//!
//! * navigasi frame mana pun ke URL lain ditolak, sehingga halaman atau iframe
//!   asing tidak bisa dimuat dan memanggil `window.ipc`;
//! * pesan IPC yang dilaporkan dari URL lain ditolak.
//!
//! Fragmen (`#...`) diabaikan saat membandingkan.

use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub(crate) struct PageOrigin(Arc<Mutex<Option<String>>>);

fn without_fragment(url: &str) -> &str {
    url.split_once('#').map_or(url, |(u, _)| u)
}

impl PageOrigin {
    fn check(&self, url: &str) -> bool {
        let url = without_fragment(url);
        let mut origin = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match origin.as_deref() {
            Some(o) => o == url,
            None => {
                *origin = Some(url.to_string());
                true
            }
        }
    }

    /// Boleh menavigasi frame ke `url`?
    pub(crate) fn allow_navigation(&self, url: &str) -> bool {
        self.check(url)
    }

    /// Boleh menerima pesan IPC yang dilaporkan dari `url`?
    pub(crate) fn allow_ipc(&self, url: &str) -> bool {
        self.check(url)
    }

    #[cfg(test)]
    pub(crate) fn get(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_url_becomes_the_origin_and_others_are_rejected() {
        let o = PageOrigin::default();
        assert!(o.allow_navigation("about:blank"));
        assert_eq!(o.get().as_deref(), Some("about:blank"));
        assert!(
            o.allow_navigation("about:blank#/halaman"),
            "fragmen diabaikan"
        );
        assert!(o.allow_ipc("about:blank"));
        assert!(!o.allow_navigation("https://contoh.invalid/"));
        assert!(!o.allow_navigation("file:///etc/passwd"));
        assert!(!o.allow_ipc("https://contoh.invalid/"));
        assert!(!o.allow_ipc(""));
        assert_eq!(
            o.get().as_deref(),
            Some("about:blank"),
            "asal tidak berubah"
        );
    }

    #[test]
    fn ipc_before_navigation_pins_origin_too() {
        let o = PageOrigin::default();
        assert!(o.allow_ipc("about:blank"));
        assert!(!o.allow_navigation("http://127.0.0.1:9/"));
    }
}
