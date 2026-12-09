//! Kebijakan keamanan HTML yang berlaku di SSR **dan** di jalur DOM (ADR-006).
//!
//! * Teks dan nilai atribut selalu diperlakukan sebagai data (di-escape di SSR,
//!   `textContent`/`setAttribute` di DOM). Tidak ada API HTML mentah.
//! * Nama tag/atribut harus valid.
//! * Ditolak: atribut event mentah (`onclick`, ...), `srcdoc`, `http-equiv`,
//!   tag `script`/`base` dan tag animasi SVG (`animate`, `set`,
//!   `animateTransform`, `animateMotion`, `discard`), URL berskema
//!   `javascript:`/`vbscript:` dan `data:` non-gambar, serta `action`/
//!   `formaction` absolut/protocol-relative. Gunakan event handler Nusa
//!   (`on:click`) dan `js::eval` untuk kode tepercaya.

use std::fmt;

use crate::resource::{ResourceKind, ResourcePolicy};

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

/// Atribut yang hanya boleh berisi URL relatif/tanpa skema. URL absolut
/// (skema apa pun) atau protocol-relative (`//host`) ditolak agar form tidak
/// bisa mengirim data ke host lain (SF-05).
const RELATIVE_URL_ATTRS: &[&str] = &["action", "formaction"];

/// Tag yang tidak pernah dirender, terlepas dari atributnya. `base` mengalihkan
/// seluruh URL relatif (SF-03); tag animasi SVG dapat mengubah atribut URL
/// menjadi `javascript:` saat runtime (SF-01).
const FORBIDDEN_TAGS: &[&str] = &[
    "base",
    "animate",
    "set",
    "animatetransform",
    "animatemotion",
    "discard",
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
    let lower = tag.to_ascii_lowercase();
    if lower == "script" {
        return Err(Violation::ForbiddenTag(lower));
    }
    if FORBIDDEN_TAGS.contains(&lower.as_str()) {
        return Err(Violation::ForbiddenTag(lower));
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
    if lower == "http-equiv" {
        // `<meta http-equiv=refresh>` dapat menavigasi ke host lain (SF-04).
        return Err(Violation::RawHtmlAttr(name.into()));
    }
    if lower == "style" && is_unsafe_style(value) {
        return Err(Violation::UnsafeStyle(value.chars().take(60).collect()));
    }
    if RELATIVE_URL_ATTRS.contains(&lower.as_str()) && is_absolute_or_schemeful(value) {
        // Form hanya boleh mengirim ke URL relatif di origin yang sama (SF-05).
        return Err(Violation::UnsafeUrl {
            attr: name.into(),
            value: value.chars().take(60).collect(),
        });
    }
    if URL_ATTRS.contains(&lower.as_str()) && is_unsafe_url(value) {
        return Err(Violation::UnsafeUrl {
            attr: name.into(),
            value: value.chars().take(60).collect(),
        });
    }
    Ok(())
}

/// URL absolut (`skema:`) atau protocol-relative (`//host`), setelah membuang
/// spasi/kontrol yang diabaikan browser.
fn is_absolute_or_schemeful(value: &str) -> bool {
    let norm: String = value
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && !c.is_control())
        .collect();
    if norm.starts_with("//") {
        return true;
    }
    match norm.find(':') {
        // Skema harus diawali huruf dan hanya [A-Za-z0-9+.-] sebelum ':'.
        Some(i) => {
            let scheme = &norm[..i];
            !scheme.is_empty()
                && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
        }
        None => false,
    }
}

/// Skema berbahaya, setelah membuang spasi/kontrol yang diabaikan browser.
/// `data:` hanya diizinkan untuk gambar raster; `data:` SVG/XHTML/XML dapat
/// menjalankan skrip di origin opaque (SF-02) sehingga ditolak.
fn is_unsafe_url(value: &str) -> bool {
    let norm: String = value
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && !c.is_control())
        .take(32)
        .collect::<String>()
        .to_ascii_lowercase();
    if norm.starts_with("javascript:") || norm.starts_with("vbscript:") {
        return true;
    }
    if let Some(rest) = norm.strip_prefix("data:") {
        // Ambil MIME sebelum ',' atau ';', lalu bandingkan dengan allowlist gambar.
        let mime = rest.split([',', ';']).next().unwrap_or("");
        return !is_safe_image_mime(mime);
    }
    false
}

/// MIME `data:` yang aman di atribut URL mana pun (gambar raster). SVG sengaja
/// tidak termasuk.
fn is_safe_image_mime(mime: &str) -> bool {
    matches!(
        mime,
        "image/png"
            | "image/jpeg"
            | "image/jpg"
            | "image/gif"
            | "image/webp"
            | "image/avif"
            | "image/bmp"
            | "image/x-icon"
            | "image/vnd.microsoft.icon"
            | "image/apng"
    )
}

/// Konstruksi CSS inline yang bisa menjalankan kode (IE `expression`,
/// `behavior`, `-moz-binding`), memuat skema skrip lewat `url()`, atau
/// keluar dari konteks atribut/`<style>`. Spasi, komentar `/* */`, dan escape
/// `\` dibuang lebih dulu agar tidak bisa dipakai menyamarkan kata kunci.
pub(crate) fn is_unsafe_style(value: &str) -> bool {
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

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Jenis resource untuk atribut ini, bila atribut tersebut memicu pemuatan
/// resource. `href` pada `<a>`/`<area>` adalah navigasi, bukan resource.
fn resource_kind_for(tag: &str, attrs: &[(String, String)], name: &str) -> Option<ResourceKind> {
    let attr_name = name.to_ascii_lowercase();
    match tag {
        "a" | "area" => {
            if attr_name == "ping" {
                Some(ResourceKind::Connect)
            } else {
                None
            }
        }
        "link" if attr_name == "href" => {
            let rel = attr(attrs, "rel").unwrap_or("").to_ascii_lowercase();
            let rels: Vec<&str> = rel.split_ascii_whitespace().collect();
            if rels.contains(&"stylesheet") {
                Some(ResourceKind::Style)
            } else if rels.contains(&"icon") {
                Some(ResourceKind::Image)
            } else if rels.contains(&"preconnect") || rels.contains(&"dns-prefetch") {
                Some(ResourceKind::Connect)
            } else if rels.contains(&"preload")
                || rels.contains(&"prefetch")
                || rels.contains(&"modulepreload")
            {
                match attr(attrs, "as")
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "style" => Some(ResourceKind::Style),
                    "image" => Some(ResourceKind::Image),
                    "font" => Some(ResourceKind::Font),
                    "audio" | "video" | "track" => Some(ResourceKind::Media),
                    _ => Some(ResourceKind::Connect),
                }
            } else {
                Some(ResourceKind::Connect)
            }
        }
        "link" if attr_name == "imagesrcset" => Some(ResourceKind::Image),
        "img" if attr_name == "src" || attr_name == "srcset" => Some(ResourceKind::Image),
        "input" if attr_name == "src" => {
            if attr(attrs, "type").is_some_and(|t| t.eq_ignore_ascii_case("image")) {
                Some(ResourceKind::Image)
            } else {
                None
            }
        }
        "source" if attr_name == "src" => Some(ResourceKind::Media),
        "source" if attr_name == "srcset" => Some(ResourceKind::Image),
        "video" if attr_name == "src" => Some(ResourceKind::Media),
        "video" if attr_name == "poster" => Some(ResourceKind::Image),
        "audio" if attr_name == "src" => Some(ResourceKind::Media),
        "track" if attr_name == "src" => Some(ResourceKind::Media),
        "iframe" | "frame" | "embed" if attr_name == "src" => Some(ResourceKind::Frame),
        "object" if attr_name == "data" => Some(ResourceKind::Frame),
        "body" | "table" if attr_name == "background" => Some(ResourceKind::Image),
        "use" | "image" | "feimage" if attr_name == "href" || attr_name == "xlink:href" => {
            Some(ResourceKind::Image)
        }
        _ => None,
    }
}

/// Periksa atribut dengan konteks elemen dan kebijakan resource.
pub(crate) fn check_attr_for_element(
    tag: &str,
    attrs: &[(String, String)],
    name: &str,
    value: &str,
    policy: &ResourcePolicy,
) -> Result<(), Violation> {
    check_attr(name, value)?;
    if name.eq_ignore_ascii_case("style") {
        policy
            .validate_style(value)
            .map_err(|e| Violation::UnsafeStyle(e.to_string()))?;
        return Ok(());
    }
    let Some(kind) = resource_kind_for(tag, attrs, name) else {
        return Ok(());
    };
    let allowed = if name.eq_ignore_ascii_case("srcset") || name.eq_ignore_ascii_case("imagesrcset")
    {
        policy.allows_srcset(kind, value)
    } else {
        policy.allows(kind, value)
    };
    if allowed {
        Ok(())
    } else {
        Err(Violation::UnsafeUrl {
            attr: name.into(),
            value: value.chars().take(80).collect(),
        })
    }
}

pub(crate) fn check_style_element(
    e: &crate::node::Element,
    policy: &ResourcePolicy,
) -> Result<(), Violation> {
    let mut css = String::new();
    for child in &e.children {
        match child {
            crate::node::Node::Text(text) => css.push_str(text),
            _ => {
                return Err(Violation::UnsafeStyle(
                    "elemen <style> hanya boleh berisi teks".into(),
                ))
            }
        }
    }
    policy
        .validate_css(&css)
        .map_err(|e| Violation::UnsafeStyle(e.to_string()))
}

fn block(e: &mut crate::node::Element) {
    e.tag = BLOCKED_TAG.into();
    e.attrs.clear();
    e.listeners.clear();
    e.children.clear();
}

/// Terapkan kebijakan pada satu elemen: tag/atribut terlarang dibuang,
/// resource eksternal yang tidak diizinkan dihapus, dan `<style>` yang berisi
/// resource terlarang diganti [`BLOCKED_TAG`]. Setiap pelanggaran dilaporkan
/// lewat `diag`.
pub(crate) fn sanitize_with(e: &mut crate::node::Element, policy: &ResourcePolicy) {
    if let Err(v) = check_tag(&e.tag) {
        report(&v);
        block(e);
        return;
    }
    let tag = e.tag.to_ascii_lowercase();
    if tag == "style" {
        if let Err(v) = check_style_element(e, policy) {
            report(&v);
            block(e);
            return;
        }
    }
    let attrs = e.attrs.clone();
    e.attrs.retain(
        |(n, v)| match check_attr_for_element(&tag, &attrs, n, v, policy) {
            Ok(()) => true,
            Err(v) => {
                report(&v);
                false
            }
        },
    );
}
