//! Kemampuan perangkat lewat Web API (ADR-008): clipboard, notifikasi,
//! geolokasi, getar.
//!
//! Setiap kegagalan punya jenis yang bisa diperiksa ([`DeviceErrorKind`]):
//! API tidak ada di platform ini (`Unsupported`), pengguna/kebijakan menolak
//! izin (`PermissionDenied`), atau kegagalan lain dari platform (`Platform`).
//! Tidak ada fungsi yang diam-diam tidak melakukan apa-apa.
//!
//! Dukungan diperiksa saat runtime, bukan dari nama platform, karena isi
//! webview berbeda-beda (mis. WebKitGTK tanpa geolokasi):
//!
//! ```no_run
//! # async fn f() {
//! use transcendence_core::device::{self, Capability, Permission};
//! let caps = device::capabilities().await;
//! if caps.supports(Capability::Notifications)
//!     && device::permission(Capability::Notifications).await != Ok(Permission::Denied)
//! {
//!     let _ = device::notify("Halo", "dari Nusa").await;
//! }
//! # }
//! ```

use std::fmt;

use crate::js::{eval, quote};

/// Jenis kegagalan API perangkat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceErrorKind {
    /// API tidak tersedia di platform/webview ini.
    Unsupported,
    /// Izin ditolak pengguna atau kebijakan (mis. bukan konteks aman).
    PermissionDenied,
    /// Kegagalan lain dari platform (timeout, perangkat sibuk, ...).
    Platform,
}

/// Kegagalan API perangkat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceError {
    pub kind: DeviceErrorKind,
    pub message: String,
}

impl DeviceError {
    pub fn new(kind: DeviceErrorKind, message: impl Into<String>) -> Self {
        DeviceError {
            kind,
            message: message.into(),
        }
    }

    pub fn is_unsupported(&self) -> bool {
        self.kind == DeviceErrorKind::Unsupported
    }

    pub fn is_permission_denied(&self) -> bool {
        self.kind == DeviceErrorKind::PermissionDenied
    }

    /// Urai pesan error `js::eval` dari kode yang dibungkus [`guarded`].
    fn from_js(msg: String) -> Self {
        for (tag, kind) in [
            ("[nusa:unsupported] ", DeviceErrorKind::Unsupported),
            ("[nusa:denied] ", DeviceErrorKind::PermissionDenied),
            ("[nusa:platform] ", DeviceErrorKind::Platform),
        ] {
            if let Some(m) = msg.strip_prefix(tag) {
                return DeviceError::new(kind, m);
            }
        }
        DeviceError::new(DeviceErrorKind::Platform, msg)
    }
}

impl fmt::Display for DeviceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.kind {
            DeviceErrorKind::Unsupported => "tidak didukung",
            DeviceErrorKind::PermissionDenied => "izin ditolak",
            DeviceErrorKind::Platform => "gagal",
        };
        write!(f, "{kind}: {}", self.message)
    }
}

impl std::error::Error for DeviceError {}

/// Agar `?` tetap bekerja di fungsi yang mengembalikan `Result<_, String>`
/// (API sebelum Fase 3).
impl From<DeviceError> for String {
    fn from(e: DeviceError) -> String {
        e.to_string()
    }
}

/// Kemampuan yang bisa diperiksa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    ClipboardRead,
    ClipboardWrite,
    Notifications,
    Geolocation,
    Vibrate,
}

impl Capability {
    pub const ALL: [Capability; 5] = [
        Capability::ClipboardRead,
        Capability::ClipboardWrite,
        Capability::Notifications,
        Capability::Geolocation,
        Capability::Vibrate,
    ];

    fn key(self) -> &'static str {
        match self {
            Capability::ClipboardRead => "clipboard-read",
            Capability::ClipboardWrite => "clipboard-write",
            Capability::Notifications => "notifications",
            Capability::Geolocation => "geolocation",
            Capability::Vibrate => "vibrate",
        }
    }
}

/// Hasil [`capabilities`]: API mana yang ada di platform ini.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Capabilities {
    supported: Vec<Capability>,
}

impl Capabilities {
    pub fn supports(&self, c: Capability) -> bool {
        self.supported.contains(&c)
    }

    pub fn supported(&self) -> &[Capability] {
        &self.supported
    }
}

/// Status izin sebuah kemampuan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Granted,
    Denied,
    /// Pengguna akan ditanya saat API dipakai.
    Prompt,
    /// Kemampuan tidak ada di platform ini.
    Unsupported,
}

/// JS: pembungkus yang menandai jenis error (dibaca [`DeviceError::from_js`]).
/// `U(m)` melempar error `Unsupported`.
fn guarded(body: &str) -> String {
    format!(
        "const U = (m) => {{ const e = new Error(m); e.name = 'NotSupportedError'; return e; }};
try {{ {body}
}} catch (e) {{
  const n = e && e.name, m = e && e.message ? e.message : String(e);
  const denied = n === 'NotAllowedError' || n === 'SecurityError' || n === 'PermissionDeniedError'
    || (e && e.code === 1 && e.PERMISSION_DENIED === 1);
  throw new Error((denied ? '[nusa:denied] ' : n === 'NotSupportedError' ? '[nusa:unsupported] ' : '[nusa:platform] ') + m);
}}"
    )
}

async fn run(body: &str) -> Result<String, DeviceError> {
    eval(&guarded(body)).await.map_err(DeviceError::from_js)
}

const DETECT: &str = "const n = navigator, out = [];
if (n.clipboard && n.clipboard.readText) out.push('clipboard-read');
if ((n.clipboard && n.clipboard.writeText) || (document.queryCommandSupported && document.queryCommandSupported('copy'))) out.push('clipboard-write');
if (typeof Notification === 'function') out.push('notifications');
if (n.geolocation) out.push('geolocation');
if (typeof n.vibrate === 'function') out.push('vibrate');
return out.join(',');";

/// Periksa API mana yang tersedia saat ini. Bila pemeriksaan sendiri gagal
/// (mis. tidak ada halaman), semua dianggap tidak didukung.
pub async fn capabilities() -> Capabilities {
    let list = eval(DETECT).await.unwrap_or_default();
    Capabilities {
        supported: Capability::ALL
            .into_iter()
            .filter(|c| list.split(',').any(|k| k == c.key()))
            .collect(),
    }
}

/// Status izin tanpa meminta izin. `Err` hanya untuk kegagalan platform.
pub async fn permission(c: Capability) -> Result<Permission, DeviceError> {
    let body = format!(
        "const name = {key};
const caps = (() => {{ {DETECT} }})().split(',');
if (!caps.includes(name)) return 'unsupported';
if (name === 'vibrate') return 'granted';
if (name === 'notifications' && typeof Notification === 'function' && Notification.permission !== 'default')
  return Notification.permission;
if (navigator.permissions && navigator.permissions.query) {{
  try {{ return (await navigator.permissions.query({{ name }})).state; }} catch (e) {{}}
}}
return name === 'clipboard-write' ? 'granted' : 'prompt';",
        key = quote(c.key())
    );
    match run(&body).await?.as_str() {
        "granted" => Ok(Permission::Granted),
        "denied" => Ok(Permission::Denied),
        "prompt" | "default" => Ok(Permission::Prompt),
        "unsupported" => Ok(Permission::Unsupported),
        other => Err(DeviceError::new(
            DeviceErrorKind::Platform,
            format!("status izin tidak dikenal: {other:?}"),
        )),
    }
}

/// Salin teks ke clipboard.
pub async fn clipboard_write(text: &str) -> Result<(), DeviceError> {
    let t = quote(text);
    run(&format!(
        "if (navigator.clipboard && navigator.clipboard.writeText) {{
  try {{ await navigator.clipboard.writeText({t}); return; }} catch (e) {{
    if (!(document.queryCommandSupported && document.queryCommandSupported('copy'))) throw e;
  }}
}}
if (!(document.queryCommandSupported && document.queryCommandSupported('copy'))) throw U('clipboard tidak didukung');
const a = document.createElement('textarea'); a.value = {t};
document.body.appendChild(a); a.select();
const ok = document.execCommand('copy'); a.remove();
if (!ok) {{ const e = new Error('penyalinan ditolak'); e.name = 'NotAllowedError'; throw e; }}"
    ))
    .await
    .map(|_| ())
}

/// Baca teks dari clipboard (browser dapat meminta izin pengguna).
pub async fn clipboard_read() -> Result<String, DeviceError> {
    run("if (!(navigator.clipboard && navigator.clipboard.readText)) throw U('membaca clipboard tidak didukung');
return await navigator.clipboard.readText();")
        .await
}

/// Tampilkan notifikasi sistem (meminta izin bila perlu).
pub async fn notify(title: &str, body: &str) -> Result<(), DeviceError> {
    run(&format!(
        "if (typeof Notification !== 'function') throw U('notifikasi tidak didukung');
if (Notification.permission !== 'granted' && await Notification.requestPermission() !== 'granted') {{
  const e = new Error('izin notifikasi ditolak'); e.name = 'NotAllowedError'; throw e;
}}
new Notification({}, {{ body: {} }});",
        quote(title),
        quote(body)
    ))
    .await
    .map(|_| ())
}

/// Lokasi perangkat sebagai (lintang, bujur).
pub async fn geolocation() -> Result<(f64, f64), DeviceError> {
    let r = run(
        "if (!navigator.geolocation) throw U('geolokasi tidak didukung');
const p = await new Promise((ok, err) => navigator.geolocation.getCurrentPosition(ok, err));
return p.coords.latitude + ',' + p.coords.longitude;",
    )
    .await?;
    let bad = |m: &str| DeviceError::new(DeviceErrorKind::Platform, m);
    let (a, b) = r
        .split_once(',')
        .ok_or_else(|| bad("format lokasi tidak valid"))?;
    Ok((
        a.parse().map_err(|_| bad("lintang tidak valid"))?,
        b.parse().map_err(|_| bad("bujur tidak valid"))?,
    ))
}

/// Getarkan perangkat. `Unsupported` bila tidak ada motor getar/API
/// (sebelum Fase 3: diam-diam berhasil).
pub async fn vibrate(ms: u32) -> Result<(), DeviceError> {
    run(&format!(
        "if (typeof navigator.vibrate !== 'function') throw U('getar tidak didukung');
if (!navigator.vibrate({ms})) {{ const e = new Error('getar ditolak'); e.name = 'NotAllowedError'; throw e; }}"
    ))
    .await
    .map(|_| ())
}
