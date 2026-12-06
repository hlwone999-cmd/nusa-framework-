//! Kebijakan keamanan HTML yang berlaku di SSR **dan** di jalur DOM (ADR-006).
//!
//! * Teks dan nilai atribut selalu diperlakukan sebagai data (di-escape di SSR,
//!   `textContent`/`setAttribute` di DOM). Tidak ada API HTML mentah.
//! * Nama tag/atribut harus valid.
//! * Ditolak: atribut event mentah (`onclick`, ...), `srcdoc`, URL berskema
//!   `javascript:`/`vbscript:`/`data:text/html` pada atribut URL, dan tag `script`.
//!   Gunakan event handler Nusa (`on:click`) dan `js::eval` untuk kode tepercaya.

use std::fmt;

/// Pelanggaran kebijakan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    InvalidTag(String),
    ForbiddenTag(String),
    InvalidAttrName(String),
    EventAttr(String),
    RawHtmlAttr(String),
    UnsafeUrl {
        attr: String,
        value: String,
    },
    /// Nilai `style` yang bisa menjalankan kode atau keluar dari konteks CSS.
    UnsafeStyle(String),
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Violation::InvalidTag(t) => write!(f, "nama tag tidak valid: {t:?}"),
            Violation::ForbiddenTag(t) => write!(
                f,
                "tag <{t}> tidak diizinkan; gunakan transcendence::js::eval untuk kode tepercaya"
            ),
            Violation::InvalidAttrName(a) => write!(f, "nama atribut tidak valid: {a:?}"),
            Violation::EventAttr(a) => write!(
                f,
                "atribut event mentah {a:?} ditolak; gunakan handler Nusa (on:{})",
                a.get(2..).unwrap_or("")
            ),
            Violation::RawHtmlAttr(a) => write!(f, "atribut HTML mentah {a:?} ditolak"),
            Violation::UnsafeUrl { attr, value } => {
                write!(f, "URL tidak aman pada atribut {attr:?} ditolak: {value:?}")
            }
            Violation::UnsafeStyle(v) => write!(f, "nilai style tidak aman ditolak: {v:?}"),
        }
    }
}

impl std::error::Error for Violation {}

const URL_ATTRS: &[&str] = &[
    "href",
    "src",
    "action",
    "formaction",
    "xlink:href",
    "poster",
    "data",
    "background",
    "cite",
    "longdesc",
    "manifest",
    "ping",
    "codebase",
];

/// Periksa nama tag.
pub fn check_tag(tag: &str) -> Result<(), Violation> {
    let mut chars = tag.chars();
    let valid = tag.len() <= 64
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !valid {
        return Err(Violation::InvalidTag(tag.into()));
    }
    if tag.eq_ignore_ascii_case("script") {
        return Err(Violation::ForbiddenTag(tag.to_ascii_lowercase()));
    }
    Ok(())
}

/// Periksa satu atribut (nama dan, untuk atribut URL, nilainya).
pub fn check_attr(name: &str, value: &str) -> Result<(), Violation> {
    let mut chars = name.chars();
    let valid = name.len() <= 64
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == ':')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-'));
    if !valid {
        return Err(Violation::InvalidAttrName(name.into()));
    }
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("on") {
        return Err(Violation::EventAttr(name.into()));
    }
    if lower == "srcdoc" {
        return Err(Violation::RawHtmlAttr(name.into()));
    }
    if lower == "style" && is_unsafe_style(value) {
        return Err(Violation::UnsafeStyle(value.chars().take(60).collect()));
    }
    if URL_ATTRS.contains(&lower.as_str()) && is_unsafe_url(value) {
        return Err(Violation::UnsafeUrl {
            attr: name.into(),
            value: value.chars().take(60).collect(),
        });
    }
    Ok(())
}

/// Skema berbahaya, setelah membuang spasi/kontrol yang diabaikan browser.
fn is_unsafe_url(value: &str) -> bool {
    let norm: String = value
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && !c.is_control())
        .take(32)
        .collect::<String>()
        .to_ascii_lowercase();
    norm.starts_with("javascript:")
        || norm.starts_with("vbscript:")
        || norm.starts_with("data:text/html")
}

/// Konstruksi CSS inline yang bisa menjalankan kode (IE `expression`,
/// `behavior`, `-moz-binding`), memuat skema skrip lewat `url()`, atau
/// keluar dari konteks atribut/`<style>`. Spasi, komentar `/* */`, dan escape
/// `\` dibuang lebih dulu agar tidak bisa dipakai menyamarkan kata kunci.
fn is_unsafe_style(value: &str) -> bool {
    let mut norm = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(i) = rest.find("/*") {
        norm.push_str(&rest[..i]);
        rest = rest[i + 2..].split_once("*/").map_or("", |(_, r)| r);
    }
    norm.push_str(rest);
    let norm: String = norm
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control() && *c != '\\')
        .collect::<String>()
        .to_ascii_lowercase();
    [
        "expression(",
        "javascript:",
        "vbscript:",
        "-moz-binding",
        "behavior:",
        "</",
        "<!--",
    ]
    .iter()
    .any(|k| norm.contains(k))
}

/// Laporkan pelanggaran sekali per pesan (render berulang tidak membanjiri log).
pub(crate) fn report(v: &Violation) {
    crate::diag::warn_once(v.to_string());
}

/// Tag pengganti untuk elemen yang ditolak (nama custom element yang valid,
/// tidak dirender apa pun oleh browser).
pub const BLOCKED_TAG: &str = "nusa-blocked";

/// Terapkan kebijakan pada satu elemen (tanpa anak-anaknya): tag yang ditolak
/// diganti [`BLOCKED_TAG`] beserta anak-anaknya dibuang; atribut yang ditolak
/// dihapus. Setiap pelanggaran dilaporkan lewat `diag`.
pub(crate) fn sanitize(e: &mut crate::node::Element) {
    if let Err(v) = check_tag(&e.tag) {
        report(&v);
        e.tag = BLOCKED_TAG.into();
        e.attrs.clear();
        e.listeners.clear();
        e.children.clear();
        return;
    }
    e.attrs.retain(|(n, v)| match check_attr(n, v) {
        Ok(()) => true,
        Err(v) => {
            report(&v);
            false
        }
    });
}
