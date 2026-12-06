//! Template `nusa new`: satu aplikasi kecil lintas platform (desktop dan
//! web dari kode yang sama) dengan `view!` dan tes `TestApp`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::project::{toml_string, validate_package_name};

/// Asal crate `nusa` untuk proyek baru.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NusaSource {
    /// Folder repo Nusa (berisi `crates/nusa`).
    Path(PathBuf),
    /// Versi crates.io.
    Version(&'static str),
}

/// Repo tempat CLI ini dibangun, bila masih ada (mis. `cargo install --path
/// crates/nusa-cli`).
fn build_repo() -> Option<PathBuf> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent()?.parent()?;
    repo.join("crates/nusa/Cargo.toml")
        .is_file()
        .then(|| repo.to_path_buf())
}

/// Urutan: `--nusa-path`, variabel `NUSA_PATH`, repo tempat CLI dibangun,
/// lalu versi crates.io.
pub fn resolve_source(flag: Option<&str>) -> Result<NusaSource> {
    let explicit = flag
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("NUSA_PATH").map(PathBuf::from));
    if let Some(p) = explicit {
        if !p.join("crates/nusa/Cargo.toml").is_file() {
            return Err(Error::new(format!(
                "{} bukan repo Nusa (tidak ada crates/nusa/Cargo.toml)",
                p.display()
            ))
            .hint("arahkan --nusa-path / NUSA_PATH ke folder akar repo Nusa"));
        }
        return Ok(NusaSource::Path(p.canonicalize().unwrap_or(p)));
    }
    Ok(build_repo()
        .map(NusaSource::Path)
        .unwrap_or(NusaSource::Version("0.1")))
}

fn dependency(src: &NusaSource) -> String {
    match src {
        NusaSource::Path(p) => {
            let crate_dir = p.join("crates").join("nusa");
            format!("{{ path = {} }}", toml_string(&crate_dir.to_string_lossy()))
        }
        NusaSource::Version(v) => format!("\"{v}\""),
    }
}

/// Isi file template (path relatif, isi).
pub fn files(name: &str, src: &NusaSource) -> Vec<(&'static str, String)> {
    let dep = dependency(src);
    vec![
        (
            "Cargo.toml",
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\npublish = false\n\n\
                 [dependencies]\nnusa = {dep}\n\n\
                 # Proyek berdiri sendiri, juga bila dibuat di dalam workspace lain.\n[workspace]\n"
            ),
        ),
        ("src/main.rs", MAIN_RS.replace("{name}", name)),
        (".gitignore", "/target\n/dist\n".into()),
        ("README.md", README_MD.replace("{name}", name)),
    ]
}

const MAIN_RS: &str = r##"use nusa::prelude::*;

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
    nusa::launch(Config::new("{name}").css(CSS), app);
}

#[cfg(test)]
mod tests {
    use super::*;
    use nusa::testing::TestApp;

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

Aplikasi [Nusa](https://github.com/hlwone999-cmd/nusa-framework-): satu kode untuk
desktop dan web.

```bash
nusa run          # jalankan sebagai aplikasi desktop
nusa dev          # desktop, build ulang otomatis saat kode berubah
nusa dev web      # web di http://localhost:8080, muat ulang otomatis
nusa build web    # build web ke dist/
nusa test         # jalankan tes (tanpa browser)
nusa doctor       # periksa toolchain bila build gagal
```
";

/// Buat proyek `name` di folder kerja.
pub fn create(name: &str, src: &NusaSource) -> Result<PathBuf> {
    validate_package_name(name)?;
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
        let src = NusaSource::Path(PathBuf::from(r#"/repo "nusa"\x"#));
        let files = files("aplikasi-ku", &src);
        let cargo: toml::Table = files[0].1.parse().expect("Cargo.toml valid");
        assert_eq!(cargo["package"]["name"].as_str(), Some("aplikasi-ku"));
        assert!(cargo.contains_key("workspace"));
        let path = cargo["dependencies"]["nusa"]["path"].as_str().unwrap();
        assert!(path.starts_with(r#"/repo "nusa"\x"#), "{path}");
        let main = &files[1].1;
        assert!(main.contains("\"Halo dari aplikasi-ku!\""));
        assert!(main.contains("TestApp::new(app)"));
        assert!(!main.contains("{name}"));

        let cargo: toml::Table = files_cargo(&NusaSource::Version("0.1")).parse().unwrap();
        assert_eq!(cargo["dependencies"]["nusa"].as_str(), Some("0.1"));
    }

    fn files_cargo(src: &NusaSource) -> String {
        files("a", src).remove(0).1
    }

    #[test]
    fn explicit_source_must_be_a_nusa_repo() {
        let e = resolve_source(Some("/tidak/ada")).unwrap_err();
        assert!(e.to_string().contains("bukan repo Nusa"), "{e}");
        // Repo tempat tes ini dibangun selalu valid.
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(matches!(
            resolve_source(Some(repo.to_str().unwrap())).unwrap(),
            NusaSource::Path(_)
        ));
    }

    #[test]
    fn create_refuses_existing_folders_and_bad_names() {
        assert!(create("../luar", &NusaSource::Version("0.1")).is_err());
        let e = create("src", &NusaSource::Version("0.1"));
        // "src" ada di folder kerja tes (crates/nusa-cli).
        assert!(e.unwrap_err().to_string().contains("sudah ada"));
    }
}
