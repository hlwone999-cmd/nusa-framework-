//! Pengawas perubahan file untuk `transcendence dev`: notifikasi filesystem (inotify,
//! FSEvents, ReadDirectoryChangesW lewat crate `notify`) dengan fallback
//! polling bila notifikasi tidak tersedia atau `--poll` dipakai.

use std::path::{Component, Path};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use notify::{EventKind, PollWatcher, RecommendedWatcher, RecursiveMode, Watcher as _};

/// Jeda setelah perubahan pertama sebelum build: editor sering menyimpan
/// beberapa file berturut-turut.
pub const DEBOUNCE: Duration = Duration::from_millis(200);
/// Interval mode polling.
pub const POLL_INTERVAL: Duration = Duration::from_millis(500);

/// File yang memicu build ulang: sumber, manifest, dan aset web, di luar
/// `target/`, `dist/`, `node_modules/`, dan folder tersembunyi.
pub fn is_relevant(path: &Path, root: &Path) -> bool {
    let rel = path.strip_prefix(root).unwrap_or(path);
    for c in rel.components() {
        if let Component::Normal(name) = c {
            let name = name.to_string_lossy();
            if name.starts_with('.') || name == "target" || name == "dist" || name == "node_modules"
            {
                return false;
            }
        }
    }
    matches!(
        path.extension().and_then(|x| x.to_str()),
        Some("rs" | "toml" | "css" | "html" | "js")
    )
}

enum Backend {
    // Disimpan agar pengawas tetap hidup.
    Notify(#[allow(dead_code)] RecommendedWatcher),
    Poll(#[allow(dead_code)] PollWatcher),
}

pub struct Watcher {
    rx: Receiver<notify::Result<notify::Event>>,
    root: std::path::PathBuf,
    backend: Backend,
}

impl Watcher {
    /// Awasi `root` secara rekursif. `poll` = paksa mode polling.
    pub fn new(root: &Path, poll: bool) -> Result<Watcher, String> {
        let root = root
            .canonicalize()
            .map_err(|e| format!("folder {} tidak bisa diawasi: {e}", root.display()))?;
        let (tx, rx) = channel();
        let backend = if poll {
            None
        } else {
            let tx = tx.clone();
            match notify::recommended_watcher(move |e| {
                let _ = tx.send(e);
            }) {
                Ok(mut w) => match w.watch(&root, RecursiveMode::Recursive) {
                    Ok(()) => Some(Backend::Notify(w)),
                    Err(e) => {
                        eprintln!("[transcendence dev] notifikasi filesystem gagal ({e}); memakai polling");
                        None
                    }
                },
                Err(e) => {
                    eprintln!(
                        "[transcendence dev] notifikasi filesystem tidak tersedia ({e}); memakai polling"
                    );
                    None
                }
            }
        };
        let backend = match backend {
            Some(b) => b,
            None => {
                let config = notify::Config::default().with_poll_interval(POLL_INTERVAL);
                let mut w = PollWatcher::new(
                    move |e| {
                        let _ = tx.send(e);
                    },
                    config,
                )
                .map_err(|e| format!("pengawas polling gagal: {e}"))?;
                w.watch(&root, RecursiveMode::Recursive)
                    .map_err(|e| format!("pengawas polling gagal: {e}"))?;
                Backend::Poll(w)
            }
        };
        Ok(Watcher { rx, root, backend })
    }

    pub fn mode(&self) -> &'static str {
        match self.backend {
            Backend::Notify(_) => "notifikasi filesystem",
            Backend::Poll(_) => "polling",
        }
    }

    fn relevant(&self, e: &notify::Result<notify::Event>) -> bool {
        match e {
            Ok(ev) => {
                !matches!(ev.kind, EventKind::Access(_))
                    && ev.paths.iter().any(|p| is_relevant(p, &self.root))
            }
            Err(_) => false,
        }
    }

    /// Tunggu perubahan relevan, lalu kumpulkan perubahan lanjutan selama
    /// [`DEBOUNCE`]. `None` bila `timeout` habis lebih dulu.
    pub fn wait(&self, timeout: Option<Duration>) -> Option<()> {
        let deadline = timeout.map(|t| Instant::now() + t);
        loop {
            let left = deadline.map(|d| d.saturating_duration_since(Instant::now()));
            let ev = match left {
                Some(l) => match self.rx.recv_timeout(l) {
                    Ok(e) => e,
                    Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return None,
                },
                None => self.rx.recv().ok()?,
            };
            if self.relevant(&ev) {
                break;
            }
        }
        // Debounce: buang kejadian yang datang dalam jeda singkat.
        let end = Instant::now() + DEBOUNCE;
        while let Some(l) = end.checked_duration_since(Instant::now()) {
            if self.rx.recv_timeout(l).is_err() {
                break;
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn relevant_paths() {
        let root = Path::new("/p");
        for ok in [
            "/p/src/main.rs",
            "/p/Cargo.toml",
            "/p/style.css",
            "/p/web/index.html",
        ] {
            assert!(is_relevant(Path::new(ok), root), "{ok}");
        }
        for bad in [
            "/p/target/debug/x.rs",
            "/p/dist/app.js",
            "/p/.git/HEAD.toml",
            "/p/src/.main.rs.swp",
            "/p/node_modules/a/b.js",
            "/p/src/main.rs~",
            "/p/gambar.png",
        ] {
            assert!(!is_relevant(Path::new(bad), root), "{bad}");
        }
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("nusa-watch-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("src")).unwrap();
        fs::create_dir_all(d.join("target")).unwrap();
        d
    }

    fn detects_changes(poll: bool) {
        let d = tmp(if poll { "poll" } else { "notify" });
        let w = Watcher::new(&d, poll).unwrap();
        assert_eq!(
            w.mode(),
            if poll {
                "polling"
            } else {
                "notifikasi filesystem"
            }
        );
        std::thread::sleep(Duration::from_millis(600)); // pindaian awal polling
                                                        // Perubahan di target/ diabaikan.
        fs::write(d.join("target/out.rs"), "x").unwrap();
        assert_eq!(w.wait(Some(Duration::from_millis(1500))), None);
        fs::write(d.join("src/main.rs"), "fn main() {}").unwrap();
        assert_eq!(w.wait(Some(Duration::from_secs(10))), Some(()));
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn notify_backend_detects_source_changes_and_ignores_target() {
        detects_changes(false);
    }

    #[test]
    fn polling_fallback_detects_source_changes_and_ignores_target() {
        detects_changes(true);
    }
}
