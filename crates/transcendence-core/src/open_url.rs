//! Kebijakan [`check_open_url`] untuk membuka tautan eksternal, berlaku sama
//! untuk semua platform renderer (native desktop dan web) — satu sumber
//! kebenaran agar paritasnya bisa diuji (W2, TD-42).

/// Skema yang boleh dibuka `open_url` (ADR-008).
pub const OPEN_URL_SCHEMES: &[&str] = &["http", "https", "mailto"];

/// Periksa URL untuk `open_url`: skema harus ada di [`OPEN_URL_SCHEMES`],
/// tanpa karakter kontrol/spasi, tidak diawali `-` (bukan opsi program),
/// dan tanpa karakter kontrol ter-encode persen (AUD-10).
pub fn check_open_url(url: &str) -> Result<(), String> {
    if url.is_empty() || url.len() > 8192 {
        return Err("URL kosong atau terlalu panjang".into());
    }
    if url
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == '"' || c == '^' || c == '`')
    {
        return Err("URL berisi spasi, karakter kontrol, atau karakter terlarang".into());
    }
    // AUD-10: CRLF ter-encode persen (%0d/%0a pada mailto:) lolos pemeriksaan
    // literal dan didekode klien mail - potensi injeksi header/subjek.
    // Dekode persen lalu tolak bila hasilnya memuat karakter kontrol.
    if let Some(decoded) = percent_decode_bytes(url) {
        if decoded.iter().any(|&b| b < 0x20 || b == 0x7f) {
            return Err("URL memuat karakter kontrol ter-encode (mis. %0d/%0a)".into());
        }
    }
    let scheme = url
        .split_once(':')
        .map(|(s, _)| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !OPEN_URL_SCHEMES.contains(&scheme.as_str()) {
        return Err(format!(
            "skema {scheme:?} tidak diizinkan (hanya {})",
            OPEN_URL_SCHEMES.join(", ")
        ));
    }
    if scheme.starts_with("http") && !url[scheme.len()..].starts_with("://") {
        return Err("URL http(s) harus berbentuk http(s)://host".into());
    }
    Ok(())
}

/// Decode persen sederhana `%XX` menjadi byte. `None` bila encoding rusak.
/// Bekerja pada byte sehingga hasil yang bukan UTF-8 pun tetap bisa diperiksa.
fn percent_decode_bytes(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::check_open_url;

    #[test]
    fn allowlist() {
        for ok in [
            "https://contoh.id/a?b=1&c=2",
            "http://localhost:8080",
            "mailto:halo@contoh.id",
            "HTTPS://CONTOH.ID",
        ] {
            assert!(check_open_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "-h",
            "--help",
            "contoh.id",
            "https://a b",
            "https://a\nb",
            "https://a\"&calc",
            "https:x",
            "ms-settings:",
            "smb://host/share",
            "https://a^b",
            // AUD-10: kontrol ter-encode persen ditolak.
            "mailto:halo@contoh.id?subject=Hai%0d%0aBcc:korban@contoh.id",
            "mailto:halo@contoh.id?subject=%0AInjeksi",
            "https://a%0ab",
        ] {
            assert!(check_open_url(bad).is_err(), "{bad:?}");
        }
        // Persen yang bukan kontrol tetap lolos.
        for ok in [
            "mailto:halo@contoh.id?subject=Hai%20Ada",
            "https://contoh.id/jalur%2Fsub",
        ] {
            assert!(check_open_url(ok).is_ok(), "{ok}");
        }
    }
}
