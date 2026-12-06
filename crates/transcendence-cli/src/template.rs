//! Template `transcendence new`: satu aplikasi kecil lintas platform (desktop dan
//! web dari kode yang sama) dengan `view!` dan tes `TestApp`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::project::{toml_string, validate_package_name};

/// Nama package facade framework yang dipakai proyek baru.
pub const FRAMEWORK_CRATE: &str = "transcendence";

/// Versi framework untuk dependensi crates.io. CLI dan crate framework
/// dirilis bersamaan (lockstep), jadi versi CLI = versi framework.
pub const FRAMEWORK_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Package workspace framework. Nama proyek baru tidak boleh sama dengan
/// salah satunya (Cargo menolak paket yang bergantung pada namanya sendiri).
const FRAMEWORK_PACKAGES: &[&str] = &[
    "transcendence",
    "transcendence-core",
    "transcendence-macros",
    "transcendence-web",
    "transcendence-native",
    "transcendence-cli",
];

/// Asal crate `transcendence` untuk proyek baru.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameworkSource {
    /// Folder akar repo framework (berisi `crates/transcendence`).
    Path(PathBuf),
    /// Versi crates.io (requirement caret, mis. `"0.1.0"`). Tidak pernah
    /// mengarah ke crate `nusa` milik proyek lain.
    Registry(&'static str),
}

/// Apakah `repo` adalah akar repo Transcendence: `crates/transcendence/Cargo.toml`
/// ada dan nama package-nya `transcendence` (checkout lama sebelum Fase 5A
/// memakai `crates/nusa`, jadi ditolak dengan pesan jelas).
fn is_framework_repo(repo: &Path) -> bool {
    fs::read_to_string(repo.join("crates").join(FRAMEWORK_CRATE).join("Cargo.toml"))
        .ok()
        .and_then(|s| s.parse::<toml::Table>().ok())
        .and_then(|t| {
            t.get("package")?
                .get("name")?
                .as_str()
                .map(|n| n == FRAMEWORK_CRATE)
        })
        .unwrap_or(false)
}

/// Repo tempat CLI ini dibangun, bila masih ada (mis. `cargo install --path
/// crates/transcendence-cli`). Bila CLI dipasang dari crates.io, folder sumbernya
/// ada di cache registry dan bukan repo framework, jadi hasilnya `None`.
fn build_repo() -> Option<PathBuf> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent()?.parent()?;
    is_framework_repo(repo).then(|| repo.to_path_buf())
}

/// Urutan: `--transcendence-path`, variabel `NUSA_PATH`, repo tempat CLI dibangun,
/// lalu crates.io (`transcendence = "<versi CLI>"`).
pub fn resolve_source(flag: Option<&str>) -> Result<FrameworkSource> {
    let explicit = flag
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("NUSA_PATH").map(PathBuf::from));
    if let Some(p) = explicit {
        if !is_framework_repo(&p) {
            let old = p.join("crates/nusa/Cargo.toml").is_file();
            return Err(Error::new(format!(
                "{} bukan repo Transcendence Framework (tidak ada crates/transcendence \
                 dengan package `transcendence`)",
                p.display()
            ))
            .hint(if old {
                "folder ini checkout lama (sebelum Fase 5A, crate `nusa`); perbarui repo \
                 dengan `git pull`"
            } else {
                "arahkan --transcendence-path / NUSA_PATH ke folder akar repo Transcendence Framework"
            }));
        }
        return Ok(FrameworkSource::Path(p.canonicalize().unwrap_or(p)));
    }
    Ok(build_repo()
        .map(FrameworkSource::Path)
        .unwrap_or(FrameworkSource::Registry(FRAMEWORK_VERSION)))
}

fn dependency(src: &FrameworkSource) -> String {
    match src {
        FrameworkSource::Path(p) => {
            let crate_dir = p.join("crates").join(FRAMEWORK_CRATE);
            format!("{{ path = {} }}", toml_string(&crate_dir.to_string_lossy()))
        }
        FrameworkSource::Registry(v) => toml_string(v),
    }
}

/// Isi file template (path relatif, isi).
pub fn files(name: &str, src: &FrameworkSource) -> Vec<(&'static str, String)> {
    let dep = dependency(src);
    vec![
        (
            "Cargo.toml",
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\npublish = false\n\n\
                 [dependencies]\ntranscendence = {dep}\n\n\
                 # Proyek berdiri sendiri, juga bila dibuat di dalam workspace lain.\n[workspace]\n"
            ),
        ),
        ("src/main.rs", MAIN_RS.replace("{name}", name)),
        (".gitignore", "/target\n/dist\n".into()),
        ("README.md", README_MD.replace("{name}", name)),
    ]
}

const MAIN_RS: &str = r##"use transcendence::prelude::*;

const CSS: &str = "
body { font-family: system-ui, sans-serif; margin: 0; }
main { max-width: 360px; margin: 48px auto; text-align: center; }
button { font-size: 16px; padding: 8px 16px; }
";

/// Setup aplikasi: dipanggil sekali, mengembalikan fungsi render. Dipakai oleh
/// `main` (desktop dan web) dan oleh tes di bawah.
fn app() -> impl FnMut() -> Node {
    let hitungan = Signal::new(0);
    move || {
        let h = hitungan.clone();
        view! {
            <main>
                <h1>"Halo dari {name}!"</h1>
                <p id="hitungan">"Diklik " {hitungan.get()} " kali"</p>
                <button id="tambah" on:click={move || h.update(|n| *n += 1)}>"Tambah"</button>
            </main>
        }
    }
}

fn main() {
    transcendence::launch(Config::new("{name}").css(CSS), app);
}

#[cfg(test)]
mod tests {
    use super::*;
    use transcendence::testing::TestApp;

    #[test]
    fn tombol_menambah_hitungan() {
        let t = TestApp::new(app);
        assert_eq!(t.text("#hitungan").as_deref(), Some("Diklik 0 kali"));
        t.click("#tambah").unwrap();
        t.click("#tambah").unwrap();
        assert_eq!(t.text("#hitungan").as_deref(), Some("Diklik 2 kali"));
    }
}
"##;

const README_MD: &str = "# {name}

Aplikasi [Transcendence Framework](https://github.com/hlwone999-cmd/nusa-framework-):
satu kode untuk desktop dan web.

```bash
transcendence run          # jalankan sebagai aplikasi desktop
transcendence dev          # desktop, build ulang otomatis saat kode berubah
transcendence dev web      # web di http://localhost:8080, muat ulang otomatis
transcendence build web    # build web ke dist/
transcendence test         # jalankan tes (tanpa browser)
transcendence doctor       # periksa toolchain bila build gagal
```
";

/// Buat proyek `name` di folder kerja.
pub fn create(name: &str, src: &FrameworkSource) -> Result<PathBuf> {
    validate_package_name(name)?;
    let norm = name.to_ascii_lowercase().replace('_', "-");
    if FRAMEWORK_PACKAGES.contains(&norm.as_str()) {
        return Err(
            Error::usage(format!("nama paket {name:?} sama dengan package framework"))
                .hint("pilih nama lain, mis. `aplikasi-ku`"),
        );
    }
    let dir = PathBuf::from(name);
    if dir.exists() {
        return Err(Error::new(format!("folder '{name}' sudah ada"))
            .hint("pilih nama lain atau hapus folder itu dulu"));
    }
    write_files(&dir, &files(name, src))?;
    Ok(dir)
}

fn write_files(dir: &Path, files: &[(&str, String)]) -> Result<()> {
    for (path, content) in files {
        let p = dir.join(path);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| Error::new(format!("gagal membuat {}: {e}", parent.display())))?;
        }
        fs::write(&p, content)
            .map_err(|e| Error::new(format!("gagal menulis {}: {e}", p.display())))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_files_are_valid() {
        let src = FrameworkSource::Path(PathBuf::from(r#"/repo "x"\x"#));
        let files = files("aplikasi-ku", &src);
        let cargo: toml::Table = files[0].1.parse().expect("Cargo.toml valid");
        assert_eq!(cargo["package"]["name"].as_str(), Some("aplikasi-ku"));
        assert!(cargo.contains_key("workspace"));
        let deps = cargo["dependencies"].as_table().unwrap();
        assert_eq!(deps.keys().collect::<Vec<_>>(), ["transcendence"]);
        let path = deps["transcendence"]["path"].as_str().unwrap();
        assert!(path.starts_with(r#"/repo "x"\x"#), "{path}");
        assert!(path.ends_with("transcendence"), "{path}");
        let main = &files[1].1;
        assert!(main.contains("\"Halo dari aplikasi-ku!\""));
        assert!(main.contains("use transcendence::prelude::*;"));
        assert!(main.contains("TestApp::new(app)"));
        assert!(!main.contains("{name}"));
        assert!(
            !main.contains("nusa::"),
            "template tidak boleh memakai crate nusa"
        );
        assert!(files[3].1.contains("Transcendence Framework"));
    }

    /// Tanpa repo lokal, template bergantung pada `transcendence` versi CLI,
    /// bukan crate `nusa` milik proyek lain (temuan audit Fase 5).
    #[test]
    fn registry_dependency_is_transcendence_at_cli_version() {
        let cargo: toml::Table = files("a", &FrameworkSource::Registry(FRAMEWORK_VERSION))
            .remove(0)
            .1
            .parse()
            .unwrap();
        let deps = cargo["dependencies"].as_table().unwrap();
        assert!(!deps.contains_key("nusa"));
        assert_eq!(
            deps["transcendence"].as_str(),
            Some(env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn explicit_source_must_be_a_transcendence_repo() {
        let e = resolve_source(Some("/tidak/ada")).unwrap_err();
        assert!(e.to_string().contains("bukan repo Transcendence"), "{e}");
        // Repo tempat tes ini dibangun selalu valid.
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(matches!(
            resolve_source(Some(repo.to_str().unwrap())).unwrap(),
            FrameworkSource::Path(_)
        ));
    }

    #[test]
    fn old_nusa_checkout_is_rejected_with_hint() {
        let d = std::env::temp_dir().join(format!("tr-old-{}", std::process::id()));
        fs::create_dir_all(d.join("crates/nusa")).unwrap();
        fs::write(
            d.join("crates/nusa/Cargo.toml"),
            "[package]\nname = \"nusa\"\n",
        )
        .unwrap();
        let e = resolve_source(Some(d.to_str().unwrap())).unwrap_err();
        assert!(
            e.hint.as_deref().unwrap().contains("checkout lama"),
            "{e:?}"
        );
        // Folder `crates/transcendence` berisi package lain juga ditolak.
        fs::create_dir_all(d.join("crates/transcendence")).unwrap();
        fs::write(
            d.join("crates/transcendence/Cargo.toml"),
            "[package]\nname = \"lain\"\n",
        )
        .unwrap();
        assert!(resolve_source(Some(d.to_str().unwrap())).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn create_refuses_existing_folders_and_bad_names() {
        let reg = FrameworkSource::Registry(FRAMEWORK_VERSION);
        assert!(create("../luar", &reg).is_err());
        let e = create("src", &reg);
        // "src" ada di folder kerja tes (crates/transcendence-cli).
        assert!(e.unwrap_err().to_string().contains("sudah ada"));
        for n in ["transcendence", "Transcendence_Core", "transcendence-cli"] {
            let e = create(n, &reg).unwrap_err();
            assert!(e.to_string().contains("package framework"), "{n}: {e}");
        }
    }
}
