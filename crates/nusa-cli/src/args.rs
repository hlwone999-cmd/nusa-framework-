//! Parser argumen yang ketat: flag tak dikenal, flag tanpa nilai, dan
//! argumen berlebih menjadi error (kode keluar 2), bukan diabaikan.

use crate::error::Error;

/// Argumen satu perintah setelah nama perintahnya.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    pub positional: Vec<String>,
    flags: Vec<(String, Option<String>)>,
    /// Argumen setelah `--`, diteruskan apa adanya (mis. ke `cargo test`).
    pub rest: Vec<String>,
}

/// Deskripsi flag yang diterima: nama (`-p`, `--release`) dan apakah butuh nilai.
pub type Spec = &'static [(&'static str, bool)];

impl Args {
    /// Urai `raw` menurut `spec`. `max_positional` membatasi argumen posisi.
    pub fn parse(raw: &[String], spec: Spec, max_positional: usize) -> Result<Args, Error> {
        let mut out = Args::default();
        let mut it = raw.iter();
        while let Some(a) = it.next() {
            if a == "--" {
                out.rest = it.cloned().collect();
                break;
            }
            if a.starts_with('-') && a.len() > 1 && a.parse::<f64>().is_err() {
                let (name, inline) = match a.split_once('=') {
                    Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
                    _ => (a.as_str(), None),
                };
                let Some(&(_, takes_value)) = spec.iter().find(|(n, _)| *n == name) else {
                    let known: Vec<&str> = spec.iter().map(|(n, _)| *n).collect();
                    return Err(Error::usage(format!("flag tidak dikenal: {name}")).hint(
                        if known.is_empty() {
                            "perintah ini tidak menerima flag".to_string()
                        } else {
                            format!("flag yang diterima: {}", known.join(", "))
                        },
                    ));
                };
                let value = match (takes_value, inline) {
                    (true, Some(v)) => Some(v),
                    (true, None) => match it.next() {
                        Some(v) if !v.starts_with('-') || v.parse::<f64>().is_ok() => {
                            Some(v.clone())
                        }
                        _ => {
                            return Err(Error::usage(format!("{name} membutuhkan nilai")));
                        }
                    },
                    (false, Some(_)) => {
                        return Err(Error::usage(format!("{name} tidak menerima nilai")));
                    }
                    (false, None) => None,
                };
                if out.flags.iter().any(|(n, _)| n == name) {
                    return Err(Error::usage(format!("{name} ditulis dua kali")));
                }
                out.flags.push((name.to_string(), value));
            } else {
                out.positional.push(a.clone());
            }
        }
        if out.positional.len() > max_positional {
            return Err(Error::usage(format!(
                "argumen berlebih: {}",
                out.positional[max_positional..].join(" ")
            )));
        }
        Ok(out)
    }

    pub fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|(n, _)| n == name)
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        self.flags
            .iter()
            .find(|(n, _)| n == name)
            .and_then(|(_, v)| v.as_deref())
    }

    pub fn pos(&self, i: usize) -> Option<&str> {
        self.positional.get(i).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    const SPEC: Spec = &[("-p", true), ("--port", true), ("--release", false)];

    #[test]
    fn flags_values_positional_and_rest() {
        let a = Args::parse(
            &v(&[
                "web",
                "-p",
                "app",
                "--port=3000",
                "--release",
                "--",
                "--nocapture",
            ]),
            SPEC,
            1,
        )
        .unwrap();
        assert_eq!(a.pos(0), Some("web"));
        assert_eq!(a.value("-p"), Some("app"));
        assert_eq!(a.value("--port"), Some("3000"));
        assert!(a.has("--release"));
        assert_eq!(a.rest, ["--nocapture"]);
    }

    #[test]
    fn mistakes_are_errors_not_ignored() {
        for (raw, want) in [
            (&["--relase"][..], "flag tidak dikenal: --relase"),
            (&["-p"][..], "-p membutuhkan nilai"),
            (&["-p", "--release"][..], "-p membutuhkan nilai"),
            (&["--release=1"][..], "--release tidak menerima nilai"),
            (&["-p", "a", "-p", "b"][..], "-p ditulis dua kali"),
            (&["web", "lain"][..], "argumen berlebih: lain"),
        ] {
            let e = Args::parse(&v(raw), SPEC, 1).unwrap_err();
            assert!(e.to_string().contains(want), "{raw:?}: {e}");
            assert_eq!(e.code, 2);
        }
    }

    #[test]
    fn negative_numbers_are_values() {
        let a = Args::parse(&v(&["--port", "-1"]), SPEC, 0).unwrap();
        assert_eq!(a.value("--port"), Some("-1"));
    }
}
