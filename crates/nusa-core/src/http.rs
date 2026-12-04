//! Tipe HTTP bersama. Pengirimannya dilakukan renderer platform
//! (`fetch` di browser, klien HTTP native di desktop/mobile).

/// Permintaan HTTP.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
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
