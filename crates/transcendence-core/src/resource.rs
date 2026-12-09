//! Kebijakan resource eksternal (D15-b / SF-06).
//!
//! Default: resource eksternal ditolak. Resource same-origin (URL relatif)
//! selalu boleh; `data:` hanya untuk gambar raster. Origin eksternal harus
//! didaftarkan eksplisit per jenis resource, tanpa wildcard.
//!
//! Validasi CSS memakai tokenizer `cssparser`, bukan pencocokan string, agar
//! escape CSS, komentar, fungsi seperti `image-set()`, dan `@font-face` ikut
//! diperiksa.

use std::collections::BTreeSet;
use std::fmt;

use cssparser::{BasicParseErrorKind, ParseError, ParseErrorKind, Parser, Token};
use url::Url;

/// Jenis resource yang dapat dimuat dari CSS/HTML.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResourceKind {
    Style,
    Image,
    Font,
    Frame,
    Media,
    Connect,
}

impl ResourceKind {
    fn label(self) -> &'static str {
        match self {
            ResourceKind::Style => "style",
            ResourceKind::Image => "image",
            ResourceKind::Font => "font",
            ResourceKind::Frame => "frame",
            ResourceKind::Media => "media",
            ResourceKind::Connect => "connect",
        }
    }
}

/// Kesalahan validasi CSS/resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CssViolation {
    pub detail: String,
}

impl CssViolation {
    fn new(detail: impl Into<String>) -> Self {
        CssViolation {
            detail: detail.into(),
        }
    }
}

impl fmt::Display for CssViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

impl std::error::Error for CssViolation {}

/// Kebijakan resource per aplikasi.
///
/// `ResourcePolicy::default()` menolak semua resource eksternal. Resource
/// relatif/same-origin dan `data:` gambar raster tetap boleh.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResourcePolicy {
    style: BTreeSet<String>,
    image: BTreeSet<String>,
    font: BTreeSet<String>,
    frame: BTreeSet<String>,
    media: BTreeSet<String>,
    connect: BTreeSet<String>,
}

impl ResourcePolicy {
    pub fn new() -> Self {
        Self::default()
    }

    /// Tambahkan origin eksplisit untuk satu jenis resource. Wildcard, path,
    /// query, fragment, userinfo, dan skema selain http/https (ws/wss untuk
    /// `Connect`) ditolak.
    pub fn allow_origin(&mut self, kind: ResourceKind, origin: &str) -> Result<(), String> {
        let origin = normalize_origin(kind, origin)?;
        self.set_mut(kind).insert(origin);
        Ok(())
    }

    /// Versi builder dari [`allow_origin`](Self::allow_origin).
    pub fn with_origin(mut self, kind: ResourceKind, origin: &str) -> Result<Self, String> {
        self.allow_origin(kind, origin)?;
        Ok(self)
    }

    pub fn origins(&self, kind: ResourceKind) -> &BTreeSet<String> {
        self.set_ref(kind)
    }

    /// Apakah URL resource boleh dimuat? URL relatif/same-origin boleh,
    /// `data:` hanya gambar raster, origin absolut harus terdaftar.
    pub fn allows(&self, kind: ResourceKind, raw: &str) -> bool {
        self.allows_with_base(kind, raw, None)
    }

    /// Seperti [`allows`](Self::allows), tetapi URL absolut yang sama dengan
    /// `base_origin` juga boleh. `base_origin` harus origin ternormalisasi
    /// (`https://host[:port]`).
    pub fn allows_with_base(
        &self,
        kind: ResourceKind,
        raw: &str,
        base_origin: Option<&str>,
    ) -> bool {
        let raw = raw.trim();
        if raw.is_empty() || raw.starts_with('#') {
            return true;
        }
        let clean = clean_url(raw);
        if clean.is_empty() {
            return true;
        }
        if clean.len() > 8192 {
            return false;
        }
        if let Some(rest) = clean.strip_prefix("data:") {
            return kind == ResourceKind::Image && is_raster_data_mime(rest);
        }
        if clean.starts_with("//") {
            let candidate = format!("https:{clean}");
            return self.absolute_allowed(kind, &candidate, base_origin);
        }
        if has_scheme(&clean) {
            return self.absolute_allowed(kind, &clean, base_origin);
        }
        // URL relatif/same-origin.
        true
    }

    /// Periksa daftar kandidat `srcset`/`imagesrcset` secara sederhana:
    /// setiap kandidat URL harus lolos kebijakan.
    pub fn allows_srcset(&self, kind: ResourceKind, value: &str) -> bool {
        split_srcset(value).all(|url| self.allows(kind, url))
    }

    /// Validasi stylesheet CSS (termasuk `@import`, `url()`, `image-set()`,
    /// `@font-face`, escape, dan komentar).
    pub fn validate_css(&self, css: &str) -> Result<(), CssViolation> {
        self.validate_css_impl(css, true)
    }

    /// Validasi CSS tepercaya (`TrustedCss`/`Config.css`). Pola breakout
    /// `<`/`</` sudah dinetralkan oleh renderer, jadi hanya resource dan pola
    /// eksekusi CSS yang diperiksa.
    pub fn validate_css_trusted(&self, css: &str) -> Result<(), CssViolation> {
        self.validate_css_impl(css, false)
    }

    fn validate_css_impl(&self, css: &str, untrusted: bool) -> Result<(), CssViolation> {
        if untrusted && crate::policy::is_unsafe_style(css) {
            return Err(CssViolation::new(
                "CSS memuat pola eksekusi atau breakout yang ditolak",
            ));
        }
        let mut parser = Parser::new(css);
        scan_rule_list(&mut parser, self, Context::normal(), 0)
    }

    /// Validasi isi atribut `style="..."`.
    pub fn validate_style(&self, value: &str) -> Result<(), CssViolation> {
        // Bungkus sebagai deklarasi agar tokenizer memperlakukan input sebagai
        // daftar properti, bukan stylesheet.
        let wrapped = format!("*{{{value}}}");
        self.validate_css(&wrapped)
    }

    /// CSP untuk elemen `<meta http-equiv="Content-Security-Policy">`.
    ///
    /// `'unsafe-inline'`/`'unsafe-eval'` adalah kompatibilitas sementara untuk
    /// bootstrap inline dan `js::eval`; penghapusannya adalah pekerjaan
    /// SF-07/D15-c. Jangan menghapus tanpa refactor tersebut.
    pub fn csp(&self) -> String {
        let mut csp = String::from(
            "default-src 'none'; script-src 'self' 'unsafe-inline' 'unsafe-eval'; \
             style-src 'self' 'unsafe-inline'",
        );
        self.push_origins(&mut csp, ResourceKind::Style);
        csp.push_str("; img-src 'self' data:");
        self.push_origins(&mut csp, ResourceKind::Image);
        csp.push_str("; font-src 'self'");
        self.push_origins(&mut csp, ResourceKind::Font);
        csp.push_str("; media-src 'self'");
        self.push_origins(&mut csp, ResourceKind::Media);
        csp.push_str("; frame-src 'self'");
        self.push_origins(&mut csp, ResourceKind::Frame);
        csp.push_str("; connect-src 'self'");
        self.push_origins(&mut csp, ResourceKind::Connect);
        csp.push_str(
            "; object-src 'none'; base-uri 'none'; form-action 'self'; manifest-src 'self'",
        );
        csp
    }

    /// CSP untuk header HTTP; menambahkan `frame-ancestors` yang tidak berlaku
    /// di `<meta>`.
    pub fn csp_header(&self) -> String {
        format!("{}; frame-ancestors 'none'", self.csp())
    }

    fn push_origins(&self, csp: &mut String, kind: ResourceKind) {
        for origin in self.set_ref(kind) {
            csp.push(' ');
            csp.push_str(origin);
        }
    }

    fn set_ref(&self, kind: ResourceKind) -> &BTreeSet<String> {
        match kind {
            ResourceKind::Style => &self.style,
            ResourceKind::Image => &self.image,
            ResourceKind::Font => &self.font,
            ResourceKind::Frame => &self.frame,
            ResourceKind::Media => &self.media,
            ResourceKind::Connect => &self.connect,
        }
    }

    fn set_mut(&mut self, kind: ResourceKind) -> &mut BTreeSet<String> {
        match kind {
            ResourceKind::Style => &mut self.style,
            ResourceKind::Image => &mut self.image,
            ResourceKind::Font => &mut self.font,
            ResourceKind::Frame => &mut self.frame,
            ResourceKind::Media => &mut self.media,
            ResourceKind::Connect => &mut self.connect,
        }
    }

    fn absolute_allowed(&self, kind: ResourceKind, raw: &str, base_origin: Option<&str>) -> bool {
        let Ok(url) = Url::parse(raw) else {
            return false;
        };
        let scheme = url.scheme();
        let scheme_ok = matches!(scheme, "http" | "https")
            || (kind == ResourceKind::Connect && matches!(scheme, "ws" | "wss"));
        if !scheme_ok {
            return false;
        }
        let origin = url.origin().ascii_serialization();
        if base_origin == Some(origin.as_str()) {
            return true;
        }
        self.set_ref(kind).contains(&origin)
    }
}

fn normalize_origin(kind: ResourceKind, input: &str) -> Result<String, String> {
    if input.contains('*') {
        return Err("wildcard origin tidak diizinkan".into());
    }
    let clean = clean_url(input);
    if clean.is_empty() {
        return Err("origin kosong".into());
    }
    let url = Url::parse(&clean).map_err(|e| format!("origin tidak valid: {e}"))?;
    let scheme = url.scheme();
    let scheme_ok = matches!(scheme, "http" | "https")
        || (kind == ResourceKind::Connect && matches!(scheme, "ws" | "wss"));
    if !scheme_ok {
        return Err(format!("skema origin {scheme:?} tidak diizinkan"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("origin tidak boleh memuat userinfo".into());
    }
    if url.host_str().is_none() {
        return Err("origin harus memuat host".into());
    }
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err("origin harus tanpa path/query/fragment".into());
    }
    Ok(url.origin().ascii_serialization())
}

fn clean_url(raw: &str) -> String {
    // Browser menormalkan `\` menjadi `/` pada URL; `\\host` dan `/\host`
    // adalah URL protocol-relative. Samakan sebelum pemeriksaan agar tidak
    // menjadi celah default-deny.
    raw.chars()
        .filter(|c| !c.is_ascii_whitespace() && !c.is_control())
        .map(|c| if c == '\\' { '/' } else { c })
        .collect()
}

fn has_scheme(value: &str) -> bool {
    let Some(i) = value.find(':') else {
        return false;
    };
    let scheme = &value[..i];
    !scheme.is_empty()
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}

fn is_raster_data_mime(rest: &str) -> bool {
    let mime = rest
        .split([',', ';'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        mime.as_str(),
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

fn split_srcset(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(',')
        .map(|candidate| candidate.split_ascii_whitespace().next().unwrap_or(""))
}

#[derive(Debug, Clone, Copy)]
struct Context {
    font_face: bool,
}

impl Context {
    fn normal() -> Self {
        Context { font_face: false }
    }

    fn kind(self) -> ResourceKind {
        if self.font_face {
            ResourceKind::Font
        } else {
            ResourceKind::Image
        }
    }
}

fn css_err(detail: impl Into<String>) -> CssViolation {
    CssViolation::new(detail)
}

fn parse_error_to_css(err: ParseError<CssViolation>) -> CssViolation {
    match err.kind {
        ParseErrorKind::Custom(custom) => custom,
        ParseErrorKind::Basic(basic) => css_err(basic.to_string()),
    }
}

fn check_url(kind: ResourceKind, raw: &str, policy: &ResourcePolicy) -> Result<(), CssViolation> {
    if policy.allows(kind, raw) {
        Ok(())
    } else {
        Err(css_err(format!(
            "resource {} eksternal ditolak: {raw:?}",
            kind.label()
        )))
    }
}

fn scan_nested<'i, T>(
    parser: &mut Parser<'i>,
    scan: impl FnOnce(&mut Parser<'i>) -> Result<T, CssViolation>,
) -> Result<T, CssViolation> {
    parser
        .parse_nested_block(|nested| scan(nested).map_err(ParseError::custom))
        .map_err(parse_error_to_css)
}

fn scan_rule_list(
    parser: &mut Parser<'_>,
    policy: &ResourcePolicy,
    ctx: Context,
    depth: usize,
) -> Result<(), CssViolation> {
    if depth > 64 {
        return Err(css_err("CSS terlalu dalam"));
    }
    loop {
        let token = match parser.next() {
            Ok(token) => token,
            Err(err) if err.kind == BasicParseErrorKind::EndOfInput => return Ok(()),
            Err(err) => return Err(css_err(err.kind.to_string())),
        };
        match token {
            Token::AtKeyword(name) => {
                let name = name.to_ascii_lowercase();
                if name == "import" {
                    scan_import(parser, policy, depth)?;
                } else {
                    scan_at_rule(parser, policy, name == "font-face", depth)?;
                }
            }
            Token::Function(name) => {
                let name = name.to_string();
                scan_function(parser, &name, policy, ctx, depth)?;
            }
            Token::UnquotedUrl(url) => check_url(ctx.kind(), url, policy)?,
            Token::CurlyBracketBlock => {
                scan_nested(parser, |nested| {
                    scan_declarations(nested, policy, ctx, depth + 1)
                })?;
            }
            Token::BadUrl(_) | Token::BadString(_) => {
                return Err(css_err("token CSS rusak"));
            }
            _ => {}
        }
    }
}

fn scan_import(
    parser: &mut Parser<'_>,
    policy: &ResourcePolicy,
    depth: usize,
) -> Result<(), CssViolation> {
    loop {
        let token = match parser.next() {
            Ok(token) => token,
            Err(err) if err.kind == BasicParseErrorKind::EndOfInput => return Ok(()),
            Err(err) => return Err(css_err(err.kind.to_string())),
        };
        match token {
            Token::Semicolon => return Ok(()),
            Token::QuotedString(url) | Token::UnquotedUrl(url) => {
                check_url(ResourceKind::Style, url, policy)?;
            }
            Token::Function(name) if name.eq_ignore_ascii_case("url") => {
                scan_url_function(parser, policy, ResourceKind::Style, depth)?;
            }
            Token::Function(_) => {}
            Token::CurlyBracketBlock => {
                scan_nested(parser, |nested| {
                    scan_rule_list(nested, policy, Context::normal(), depth + 1)
                })?;
                return Ok(());
            }
            Token::BadUrl(_) | Token::BadString(_) => return Err(css_err("token CSS rusak")),
            _ => {}
        }
    }
}

fn scan_at_rule(
    parser: &mut Parser<'_>,
    policy: &ResourcePolicy,
    font_face: bool,
    depth: usize,
) -> Result<(), CssViolation> {
    let ctx = Context { font_face };
    loop {
        let token = match parser.next() {
            Ok(token) => token,
            Err(err) if err.kind == BasicParseErrorKind::EndOfInput => return Ok(()),
            Err(err) => return Err(css_err(err.kind.to_string())),
        };
        match token {
            Token::CurlyBracketBlock => {
                if font_face {
                    scan_nested(parser, |nested| {
                        scan_declarations(nested, policy, ctx, depth + 1)
                    })?;
                } else {
                    scan_nested(parser, |nested| {
                        scan_rule_list(nested, policy, Context::normal(), depth + 1)
                    })?;
                }
                return Ok(());
            }
            Token::Semicolon => return Ok(()),
            Token::UnquotedUrl(url) => check_url(ctx.kind(), url, policy)?,
            Token::Function(name) if name.eq_ignore_ascii_case("url") => {
                scan_url_function(parser, policy, ctx.kind(), depth)?;
            }
            Token::BadUrl(_) | Token::BadString(_) => return Err(css_err("token CSS rusak")),
            _ => {}
        }
    }
}

fn scan_function(
    parser: &mut Parser<'_>,
    name: &str,
    policy: &ResourcePolicy,
    ctx: Context,
    depth: usize,
) -> Result<(), CssViolation> {
    let lower = name.to_ascii_lowercase();
    if lower == "url" {
        scan_url_function(parser, policy, ctx.kind(), depth)
    } else if lower == "expression" {
        Err(css_err("fungsi expression() ditolak"))
    } else if lower == "image-set" || lower == "-webkit-image-set" {
        scan_nested(parser, |nested| {
            scan_function_args(nested, policy, Context::normal(), depth + 1, true)
        })
    } else {
        scan_nested(parser, |nested| {
            scan_function_args(nested, policy, ctx, depth + 1, false)
        })
    }
}

fn scan_url_function(
    parser: &mut Parser<'_>,
    policy: &ResourcePolicy,
    kind: ResourceKind,
    _depth: usize,
) -> Result<(), CssViolation> {
    let url = scan_nested(parser, |nested| expect_url_string(nested))?;
    check_url(kind, &url, policy)
}

fn expect_url_string(parser: &mut Parser<'_>) -> Result<String, CssViolation> {
    match parser.next() {
        Ok(Token::QuotedString(value) | Token::UnquotedUrl(value)) => Ok(value.to_string()),
        Ok(Token::BadUrl(_) | Token::BadString(_)) => Err(css_err("url() rusak")),
        Ok(_) => Err(css_err("url() harus berisi string")),
        Err(err) => Err(css_err(err.kind.to_string())),
    }
}

fn scan_function_args(
    parser: &mut Parser<'_>,
    policy: &ResourcePolicy,
    ctx: Context,
    depth: usize,
    strings_as_urls: bool,
) -> Result<(), CssViolation> {
    if depth > 64 {
        return Err(css_err("CSS terlalu dalam"));
    }
    loop {
        let token = match parser.next() {
            Ok(token) => token,
            Err(err) if err.kind == BasicParseErrorKind::EndOfInput => return Ok(()),
            Err(err) => return Err(css_err(err.kind.to_string())),
        };
        match token {
            Token::UnquotedUrl(url) => check_url(ctx.kind(), url, policy)?,
            Token::QuotedString(url) if strings_as_urls => {
                check_url(ctx.kind(), url, policy)?;
            }
            Token::Function(name) if name.eq_ignore_ascii_case("url") => {
                scan_url_function(parser, policy, ctx.kind(), depth)?;
            }
            Token::Function(name) if name.eq_ignore_ascii_case("expression") => {
                return Err(css_err("fungsi expression() ditolak"));
            }
            Token::Function(_) => {
                scan_nested(parser, |nested| {
                    scan_function_args(nested, policy, ctx, depth + 1, false)
                })?;
            }
            Token::CurlyBracketBlock => {
                scan_nested(parser, |nested| {
                    scan_declarations(nested, policy, ctx, depth + 1)
                })?;
            }
            Token::BadUrl(_) | Token::BadString(_) => return Err(css_err("token CSS rusak")),
            _ => {}
        }
    }
}

fn scan_declarations(
    parser: &mut Parser<'_>,
    policy: &ResourcePolicy,
    ctx: Context,
    depth: usize,
) -> Result<(), CssViolation> {
    if depth > 64 {
        return Err(css_err("CSS terlalu dalam"));
    }
    let mut property: Option<String> = None;
    loop {
        let token = match parser.next() {
            Ok(token) => token,
            Err(err) if err.kind == BasicParseErrorKind::EndOfInput => return Ok(()),
            Err(err) => return Err(css_err(err.kind.to_string())),
        };
        match token {
            Token::Ident(name) => {
                property = Some(name.to_ascii_lowercase());
            }
            Token::Colon => {
                if let Some(prop) = property.as_deref() {
                    if prop == "behavior" || prop == "-moz-binding" {
                        return Err(css_err(format!("properti {prop} ditolak")));
                    }
                }
            }
            Token::Semicolon => property = None,
            Token::UnquotedUrl(url) => check_url(ctx.kind(), url, policy)?,
            Token::Function(name) if name.eq_ignore_ascii_case("url") => {
                scan_url_function(parser, policy, ctx.kind(), depth)?;
            }
            Token::Function(name) if name.eq_ignore_ascii_case("expression") => {
                return Err(css_err("fungsi expression() ditolak"));
            }
            Token::Function(name)
                if name.eq_ignore_ascii_case("image-set")
                    || name.eq_ignore_ascii_case("-webkit-image-set") =>
            {
                scan_nested(parser, |nested| {
                    scan_function_args(nested, policy, ctx, depth + 1, true)
                })?;
            }
            Token::Function(_) => {
                scan_nested(parser, |nested| {
                    scan_function_args(nested, policy, ctx, depth + 1, false)
                })?;
            }
            Token::CurlyBracketBlock => {
                scan_nested(parser, |nested| {
                    scan_declarations(nested, policy, ctx, depth + 1)
                })?;
            }
            Token::AtKeyword(name) => {
                let name = name.to_ascii_lowercase();
                if name == "import" {
                    scan_import(parser, policy, depth)?;
                } else {
                    scan_at_rule(parser, policy, name == "font-face", depth)?;
                }
            }
            Token::BadUrl(_) | Token::BadString(_) => return Err(css_err("token CSS rusak")),
            _ => {}
        }
    }
}
