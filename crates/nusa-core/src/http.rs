//! Tipe HTTP bersama. Pengirimannya dilakukan renderer platform
//! (`fetch` di browser, klien HTTP native di desktop/mobile). Lihat ADR-013.
//!
//! Setiap permintaan punya **batas waktu** ([`DEFAULT_TIMEOUT`]) dan **batas
//! ukuran respons** ([`DEFAULT_MAX_RESPONSE_BYTES`]) yang bisa diubah per
//! permintaan. Kegagalan dilaporkan sebagai [`Error`] dengan [`ErrorKind`]
//! sehingga aplikasi bisa membedakan timeout, pembatalan, dan gangguan jaringan.

use std::fmt;
use std::time::Duration;

/// Batas waktu bawaan satu permintaan (koneksi sampai body selesai dibaca).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Batas ukuran body respons bawaan (10 MiB).
pub const DEFAULT_MAX_RESPONSE_BYTES: usize = 10 * 1024 * 1024;

/// Permintaan HTTP.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    /// `None` = [`DEFAULT_TIMEOUT`].
    pub timeout: Option<Duration>,
    /// `None` = [`DEFAULT_MAX_RESPONSE_BYTES`].
    pub max_response_bytes: Option<usize>,
}

impl Request {
    pub fn new(method: &str, url: &str) -> Self {
        Request {
            method: method.into(),
            url: url.into(),
            ..Default::default()
        }
    }
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }
    /// Batas waktu seluruh permintaan.
    pub fn timeout(mut self, d: Duration) -> Self {
        self.timeout = Some(d);
        self
    }
    /// Batas ukuran body respons dalam byte.
    pub fn max_response_bytes(mut self, n: usize) -> Self {
        self.max_response_bytes = Some(n);
        self
    }

    pub fn effective_timeout(&self) -> Duration {
        self.timeout.unwrap_or(DEFAULT_TIMEOUT)
    }

    pub fn effective_max_response_bytes(&self) -> usize {
        self.max_response_bytes
            .unwrap_or(DEFAULT_MAX_RESPONSE_BYTES)
    }

    /// Periksa permintaan sebelum dikirim. Dipanggil renderer web dan native
    /// sehingga aturannya sama di semua platform:
    ///
    /// * metode: token HTTP (huruf, angka, ``!#$%&'*+-.^_`|~``), tidak kosong;
    /// * URL: bila punya skema, harus `http` atau `https` (menolak `file:`,
    ///   `javascript:`, `data:`, dst.); URL relatif (`/api`, `data.json`) boleh
    ///   dan di web di-resolve terhadap halaman. Tanpa spasi/karakter kontrol;
    /// * nama header: token HTTP; nilai header tanpa CR, LF, atau NUL
    ///   (mencegah *header injection*);
    /// * timeout lebih dari 0.
    pub fn validate(&self) -> Result<(), Error> {
        let bad = |m: String| Err(Error::new(ErrorKind::InvalidRequest, m));
        if self.method.is_empty() || !self.method.bytes().all(is_tchar) {
            return bad(format!("metode HTTP tidak valid: {:?}", self.method));
        }
        if let Some(scheme) = self.scheme() {
            if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")) {
                return bad(format!(
                    "skema URL tidak diizinkan: {scheme:?} (hanya http/https)"
                ));
            }
        }
        if self.url.is_empty() {
            return bad("URL kosong".into());
        }
        if self.url.chars().any(|c| c.is_control() || c == ' ') {
            return bad("URL berisi spasi atau karakter kontrol".into());
        }
        for (k, v) in &self.headers {
            if k.is_empty() || !k.bytes().all(is_tchar) {
                return bad(format!("nama header tidak valid: {k:?}"));
            }
            if v.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
                return bad(format!("nilai header {k:?} berisi CR/LF/NUL"));
            }
        }
        if self.timeout == Some(Duration::ZERO) {
            return bad("timeout harus lebih dari 0".into());
        }
        Ok(())
    }
}

impl Request {
    /// Skema URL (`http`, `https`, ...) bila URL absolut; `None` untuk URL
    /// relatif (`/api`, `data.json`, `//host/x`).
    pub fn scheme(&self) -> Option<&str> {
        let (scheme, _) = self.url.split_once(':')?;
        let mut b = scheme.bytes();
        let first_ok = b.next().is_some_and(|c| c.is_ascii_alphabetic());
        let rest_ok = b.all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c));
        (first_ok && rest_ok).then_some(scheme)
    }
}

fn is_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

/// Respons HTTP. Status 4xx/5xx tetap `Ok`; periksa dengan [`Response::ok`].
#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

impl Response {
    /// `true` untuk status 200–299.
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// Jenis kegagalan HTTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// Permintaan ditolak sebelum dikirim (lihat [`Request::validate`]).
    InvalidRequest,
    /// Batas waktu terlampaui.
    Timeout,
    /// Task pemilik dibatalkan (abort, unmount, dispose).
    Canceled,
    /// Body respons melebihi batas ukuran.
    TooLarge,
    /// Gagal koneksi/DNS/TLS/baca, atau browser menolak (CORS, offline).
    Network,
    /// Body bukan UTF-8 yang valid.
    Decode,
    /// HTTP tidak tersedia di build ini (fitur `http` nonaktif).
    Unsupported,
}

/// Error HTTP. `Display` menghasilkan pesan yang bisa ditampilkan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}

impl Error {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Error {
            kind,
            message: message.into(),
        }
    }

    pub fn is_timeout(&self) -> bool {
        self.kind == ErrorKind::Timeout
    }

    pub fn is_canceled(&self) -> bool {
        self.kind == ErrorKind::Canceled
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            ErrorKind::InvalidRequest => "permintaan tidak valid",
            ErrorKind::Timeout => "batas waktu habis",
            ErrorKind::Canceled => "dibatalkan",
            ErrorKind::TooLarge => "respons terlalu besar",
            ErrorKind::Network => "gangguan jaringan",
            ErrorKind::Decode => "body bukan UTF-8",
            ErrorKind::Unsupported => "HTTP tidak tersedia",
        };
        write!(f, "HTTP {what}: {}", self.message)
    }
}

impl std::error::Error for Error {}

/// Kompatibilitas dengan kode 0.x yang memakai `Result<_, String>`.
impl From<Error> for String {
    fn from(e: Error) -> String {
        e.to_string()
    }
}

/// Error [`ErrorKind::TooLarge`] dengan pesan seragam.
pub fn too_large(limit: usize) -> Error {
    Error::new(
        ErrorKind::TooLarge,
        format!("body melebihi {limit} byte (ubah dengan Request::max_response_bytes)"),
    )
}

/// Error [`ErrorKind::Timeout`] dengan pesan seragam.
pub fn timed_out(d: Duration) -> Error {
    Error::new(
        ErrorKind::Timeout,
        format!("tidak selesai dalam {} ms", d.as_millis()),
    )
}
