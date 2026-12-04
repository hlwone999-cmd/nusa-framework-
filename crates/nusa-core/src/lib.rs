//! # nusa-core
//!
//! Inti framework Nusa yang tidak bergantung platform:
//!
//! * [`Signal`]: state reaktif.
//! * [`Node`] / [`Element`]: virtual node, disusun dengan API builder.
//! * [`Runtime`]: menjalankan render, diff, dan menghasilkan [`Patch`].
//! * [`ssr`]: render ke string HTML.
//! * [`wire`]: format pertukaran data dengan interpreter JS.

pub mod node;
pub mod runtime;
pub mod signal;
pub mod ssr;
pub mod wire;

pub use node::{el, tags, text, Element, Event, Handler, IntoChildren, Node};
pub use runtime::{NodeId, Patch, Runtime};
pub use signal::{interval, mark_dirty, take_intervals, Signal};

/// Pengaturan aplikasi yang dipakai semua platform.
#[derive(Debug, Clone)]
pub struct Config {
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub css: String,
}

impl Config {
    pub fn new(title: impl Into<String>) -> Self {
        Config { title: title.into(), width: 900.0, height: 640.0, css: String::new() }
    }

    /// Ukuran jendela (desktop). Diabaikan di web dan mobile.
    pub fn size(mut self, width: f64, height: f64) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// CSS global untuk aplikasi.
    pub fn css(mut self, css: impl Into<String>) -> Self {
        self.css.push_str(&css.into());
        self
    }
}

/// Impor semua yang biasa dibutuhkan: `use nusa::prelude::*;`
pub mod prelude {
    pub use crate::node::tags::*;
    pub use crate::{el, interval, text, Config, Element, Event, IntoChildren, Node, Signal};
}

#[cfg(test)]
mod tests;
