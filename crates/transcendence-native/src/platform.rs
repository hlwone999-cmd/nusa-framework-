//! Pemetaan perilaku per-platform yang dipisah dari `cfg!(target_os)`.
//!
//! `cfg!(target_os)` hanya bisa diverifikasi dengan *mengompilasi* untuk
//! target itu (kontrak ADR-007, job CI "Mobile contract"). Pemetaan murni di
//! modul ini (folder data, perintah pembuka URL) mengambil platform sebagai
//! argumen, sehingga cabang Android/iOS bisa **dijalankan** sebagai unit test
//! di host mana pun — pengujian mobile (wave W8) — sementara pemetaan ke
//! platform nyata tetap dijaga pemeriksaan lintas-target CI.

use std::path::PathBuf;

/// Platform yang diketahui framework (ADR-007, Platform Support Matrix).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Platform {
    Linux,
    Windows,
    MacOS,
    Android,
    Ios,
}

/// Platform kompiksi saat ini — nilai sekali, bukan `cfg!` beruntun.
pub(crate) const CURRENT: Platform = if cfg!(target_os = "android") {
    Platform::Android
} else if cfg!(target_os = "ios") {
    Platform::Ios
} else if cfg!(target_os = "macos") {
    Platform::MacOS
} else if cfg!(target_os = "windows") {
    Platform::Windows
} else {
    Platform::Linux
};

/// Cuplikan lingkungan yang dipakai pemetaan folder data. Dibaca sekali dari
/// `std::env` oleh penelepon; diuji dengan nilai buatan agar deterministik.
pub(crate) struct Env {
    home: Option<PathBuf>,
    appdata: Option<PathBuf>,
    xdg_data_home: Option<PathBuf>,
}

impl Env {
    /// Baca variabel lingkungan yang relevan dari proses saat ini.
    pub(crate) fn from_std_env() -> Self {
        let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
        Env {
            home: var("HOME"),
            appdata: var("APPDATA"),
            xdg_data_home: var("XDG_DATA_HOME"),
        }
    }
}

/// Sanitasi `app_id` menjadi satu segmen nama folder yang aman (AUD-11).
/// Karakter di luar `A-Za-z0-9._-` dipetakan ke `_`; bila hasilnya kosong,
/// tidak diawali huruf/angka, atau memuat segmen titik kosong (`..`/`.`),
/// seluruh `app_id` diganti `app` agar jalur tidak bisa keluar dari folder
/// dasar.
pub(crate) fn safe_data_segment(app_id: &str) -> String {
    let cleaned: String = app_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let risky = cleaned.is_empty()
        || !cleaned.starts_with(|c: char| c.is_ascii_alphanumeric())
        || cleaned.split('.').any(|seg| seg.is_empty());
    if risky {
        "app".to_string()
    } else {
        cleaned
    }
}

/// Folder data aplikasi untuk `os` dengan lingkungan `env`; `app_id`
/// disanitasi di sini (AUD-11: pertahanan kedua berlaku juga di mobile).
/// Murni — tanpa akses `std::env` — agar cabang Android/iOS bisa diuji di
/// host.
///
/// Android: `/data/data/<app_id>/files`, sehingga `Config::app_id` harus
/// sama dengan nama paket aplikasi Android (ADR-007). iOS:
/// `$HOME/Library/Application Support/<app_id>`.
pub(crate) fn data_dir_for(os: Platform, env: &Env, app_id: &str) -> PathBuf {
    let app_id = safe_data_segment(app_id);
    match os {
        Platform::Android => PathBuf::from(format!("/data/data/{app_id}/files")),
        other => data_dir_base(other, env).join(app_id),
    }
}

/// Folder dasar data per platform desktop; Android ditangani di
/// [`data_dir_for`] (jalur hardcode bionic).
fn data_dir_base(os: Platform, env: &Env) -> PathBuf {
    let home = || env.home.clone().unwrap_or_else(std::env::temp_dir);
    match os {
        Platform::Windows => env.appdata.clone().unwrap_or_else(home),
        Platform::MacOS | Platform::Ios => home().join("Library/Application Support"),
        Platform::Linux => env
            .xdg_data_home
            .clone()
            .unwrap_or_else(|| home().join(".local/share")),
        Platform::Android => unreachable!("Android ditangani data_dir_for"),
    }
}

/// Perintah pembuka URL untuk `os`, atau `None` di mobile: belum ada
/// kebijakan pembuka URL yang terverifikasi perangkat di Android/iOS
/// (ADR-007), jadi `open_url` gagal terstruktur, bukan spawn buta.
pub(crate) fn open_url_for(os: Platform, url: &str) -> Option<std::process::Command> {
    // Tanpa shell (`cmd /C start` menafsirkan &, |, ^ di dalam URL); URL
    // selalu diteruskan sebagai satu argumen penuh.
    let (program, pre_args): (&'static str, &[&'static str]) = match os {
        Platform::Windows => ("rundll32", &["url.dll,FileProtocolHandler"]),
        Platform::MacOS => ("open", &[]),
        Platform::Linux => ("xdg-open", &[]),
        Platform::Android | Platform::Ios => return None,
    };
    let mut cmd = std::process::Command::new(program);
    cmd.args(pre_args)
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    Some(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_none() -> Env {
        Env {
            home: None,
            appdata: None,
            xdg_data_home: None,
        }
    }

    fn env_home(home: &str) -> Env {
        Env {
            home: Some(home.into()),
            appdata: None,
            xdg_data_home: None,
        }
    }

    // --- data_dir: cabang mobile dijalankan di host (pengujian mobile W8) ---

    #[test]
    fn android_data_dir_mengikuti_nama_paket() {
        assert_eq!(
            data_dir_for(Platform::Android, &env_none(), "com.contoh.app"),
            PathBuf::from("/data/data/com.contoh.app/files")
        );
    }

    #[test]
    fn android_data_dir_menganitasi_app_id_berbahaya() {
        // AUD-11: app_id tidak bisa mengubah jalur keluar dari folder data
        // aplikasi, termasuk di Android.
        for bad in ["../../etc", "", "..", "com..contoh", ".hidden", "/etc"] {
            assert_eq!(
                data_dir_for(Platform::Android, &env_none(), bad),
                PathBuf::from("/data/data/app/files"),
                "{bad:?}"
            );
        }
        // Karakter ilegal dipetakan, bukan ditolak, bila aman.
        assert_eq!(
            data_dir_for(Platform::Android, &env_none(), "aplikasi kita!"),
            PathBuf::from("/data/data/aplikasi_kita_/files")
        );
    }

    #[test]
    fn ios_data_dir_di_application_support() {
        assert_eq!(
            data_dir_for(
                Platform::Ios,
                &env_home("/Users/pengguna"),
                "com.contoh.app"
            ),
            PathBuf::from("/Users/pengguna/Library/Application Support/com.contoh.app")
        );
    }

    #[test]
    fn ios_tanpa_home_jatuh_ke_folder_sementara() {
        assert_eq!(
            data_dir_for(Platform::Ios, &env_none(), "com.contoh.app"),
            std::env::temp_dir()
                .join("Library/Application Support")
                .join("com.contoh.app")
        );
    }

    // Desktop: perilaku lama dipertahankan oleh pemetaan murni.

    #[test]
    fn windows_data_dir_mengikuti_appdata() {
        let mut env = env_none();
        env.appdata = Some("C:\\Users\\p\\AppData\\Roaming".into());
        assert_eq!(
            data_dir_for(Platform::Windows, &env, "com.contoh.app"),
            PathBuf::from("C:\\Users\\p\\AppData\\Roaming").join("com.contoh.app")
        );
    }

    #[test]
    fn windows_tanpa_appdata_jatuh_ke_home() {
        assert_eq!(
            data_dir_for(Platform::Windows, &env_home("/home/p"), "com.contoh.app"),
            PathBuf::from("/home/p").join("com.contoh.app")
        );
    }

    #[test]
    fn linux_data_dir_mengikuti_xdg_lalu_home() {
        let mut env = env_home("/home/p");
        env.xdg_data_home = Some("/data/xdg".into());
        assert_eq!(
            data_dir_for(Platform::Linux, &env, "com.contoh.app"),
            PathBuf::from("/data/xdg/com.contoh.app")
        );
        assert_eq!(
            data_dir_for(Platform::Linux, &env_home("/home/p"), "com.contoh.app"),
            PathBuf::from("/home/p/.local/share/com.contoh.app")
        );
    }

    // --- open_url: kebijakan per platform ---

    #[test]
    fn open_url_belum_didukung_di_mobile() {
        for os in [Platform::Android, Platform::Ios] {
            assert!(open_url_for(os, "https://contoh.id").is_none());
            assert!(open_url_for(os, "mailto:x@contoh.id").is_none());
        }
    }

    #[test]
    fn open_url_desktop_meneruskan_url_tanpa_shell() {
        let cmd = open_url_for(Platform::Windows, "https://contoh.id?a=1&b=2").unwrap();
        assert_eq!(cmd.get_program(), "rundll32");
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            ["url.dll,FileProtocolHandler", "https://contoh.id?a=1&b=2"]
        );
        let cmd = open_url_for(Platform::MacOS, "mailto:x@contoh.id").unwrap();
        assert_eq!(cmd.get_program(), "open");
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["mailto:x@contoh.id"]);
        let cmd = open_url_for(Platform::Linux, "https://contoh.id").unwrap();
        assert_eq!(cmd.get_program(), "xdg-open");
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["https://contoh.id"]);
    }

    // --- safe_data_segment (AUD-11), pindahan dari lib.rs ---

    #[test]
    fn safe_segment_menolak_segmen_berbahaya() {
        for bad in ["", "..", "com..contoh", ".hidden", "/etc"] {
            assert_eq!(safe_data_segment(bad), "app", "{bad:?}");
        }
        assert_eq!(safe_data_segment("aplikasi kita!"), "aplikasi_kita_");
        assert_eq!(
            safe_data_segment("com.contoh.app-2_x"),
            "com.contoh.app-2_x"
        );
    }
}
