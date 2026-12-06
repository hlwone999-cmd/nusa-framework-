//! Error CLI dengan saran perbaikan dan kode keluar.
//!
//! Kode keluar: `1` = perintah gagal, `2` = pemakaian salah (argumen),
//! `130` = dihentikan Ctrl+C.

use std::fmt;

#[derive(Debug)]
pub struct Error {
    pub message: String,
    /// Langkah perbaikan yang disarankan (dicetak sebagai `saran:`).
    pub hint: Option<String>,
    pub code: i32,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Error {
            message: message.into(),
            hint: None,
            code: 1,
        }
    }

    pub fn usage(message: impl Into<String>) -> Self {
        Error {
            code: 2,
            ..Error::new(message)
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)?;
        if let Some(h) = &self.hint {
            for (i, line) in h.lines().enumerate() {
                let label = if i == 0 { "saran:" } else { "      " };
                write!(f, "\n  {label} {line}")?;
            }
        }
        Ok(())
    }
}

impl From<String> for Error {
    fn from(m: String) -> Self {
        Error::new(m)
    }
}

impl From<&str> for Error {
    fn from(m: &str) -> Self {
        Error::new(m)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
