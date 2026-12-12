//! # transcendence-core
//!
//! Inti Transcendence Framework (dulu Nusa) yang tidak bergantung platform:
//!
//! * [`Signal`], [`computed`], [`effect`], [`batch`]: state reaktif dengan
//!   dependency tracking (ADR-011).
//! * [`component`]: komponen dengan owner scope dan lifecycle
//!   ([`on_mount`], [`on_cleanup`], [`on_unmount`]).
//! * [`Node`] / [`Element`]: virtual node, disusun dengan API builder.
//! * [`Runtime`]: menjalankan render, diff, dan menghasilkan [`Patch`].
//! * [`ssr`]: render ke string HTML.
//! * [`wire`]: format pertukaran data dengan interpreter JS.
//! * [`router`]: routing berbasis hash.
//! * [`task`]: executor async ([`spawn`]).
//! * [`js`]: jembatan ke Web API (kamera, clipboard, dll.).
//! * [`storage`]: penyimpanan persisten.

pub mod clock;
pub mod device;
pub mod diag;
pub mod http;
pub mod js;
pub mod node;
pub mod open_url;
pub mod policy;
pub mod reactive;
pub mod renderer;
pub mod resource;
pub mod router;
pub mod runtime;
pub mod signal;
pub mod ssr;
pub mod storage;
pub mod task;
pub mod testing;
pub mod timer;
pub mod wire;

pub use open_url::check_open_url;

pub use node::{
    component, el, memo, tags, text, AttrValue, Component, ComponentNode, Element, Event, Handler,
    IntoChildren, Memo, Node,
};
pub use reactive::{
    batch, computed, effect, on_cleanup, on_mount, on_unmount, untrack, Computed, EffectHandle,
};
pub use runtime::{NodeId, Patch, Runtime};
pub use signal::{mark_dirty, Signal, SignalBusy};
pub use task::spawn;
pub use task::{TaskHandle, TaskStatus};
pub use timer::{interval, IntervalHandle};

/// Pengaturan aplikasi yang dipakai semua platform.
#[derive(Debug, Clone)]
pub struct Config {
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub css: String,
    /// Pengenal aplikasi, mis. `"com.contoh.todo"`. Dipakai untuk nama folder data.
    pub app_id: String,
    /// Kebijakan resource eksternal; default menolak semua origin eksternal.
    pub resource_policy: resource::ResourcePolicy,
}

/// Periksa `app_id`: 1–128 karakter, segmen `[A-Za-z0-9_-]` dipisah titik
/// (gaya reverse-DNS, mis. `com.contoh.todo`), diawali huruf/angka. `app_id`
/// dipakai sebagai nama folder data, sehingga `/`, `\\`, `..` dan sejenisnya
/// ditolak.
pub fn validate_app_id(id: &str) -> Result<(), String> {
    let err = |why: &str| Err(format!("app_id {id:?} tidak valid: {why}"));
    if id.is_empty() || id.len() > 128 {
        return err("panjang harus 1-128 karakter");
    }
    for seg in id.split('.') {
        if seg.is_empty() {
            return err("segmen kosong (titik di awal/akhir atau '..')");
        }
        if !seg.starts_with(|c: char| c.is_ascii_alphanumeric()) {
            return err("setiap segmen harus diawali huruf atau angka");
        }
        if !seg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return err("hanya huruf, angka, '_', '-', dan '.' yang diizinkan");
        }
    }
    Ok(())
}

impl Config {
    /// Periksa konfigurasi (saat ini: [`validate_app_id`]). Dipanggil renderer
    /// sebelum aplikasi dijalankan.
    pub fn validate(&self) -> Result<(), String> {
        validate_app_id(&self.app_id)
    }

    pub fn new(title: impl Into<String>) -> Self {
        let title = title.into();
        let mut app_id: String = title
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .take(64)
            .collect();
        if !app_id.starts_with(|c: char| c.is_ascii_alphanumeric()) {
            app_id.insert_str(0, "app");
        }
        Config {
            title,
            width: 900.0,
            height: 640.0,
            css: String::new(),
            app_id,
            resource_policy: resource::ResourcePolicy::default(),
        }
    }

    /// Ukuran jendela (desktop). Diabaikan di web dan mobile.
    pub fn size(mut self, width: f64, height: f64) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// Pengenal aplikasi (lihat [`validate_app_id`]). Divalidasi saat aplikasi
    /// dijalankan.
    pub fn app_id(mut self, id: impl Into<String>) -> Self {
        self.app_id = id.into();
        self
    }

    /// CSS global untuk aplikasi.
    pub fn css(mut self, css: impl Into<String>) -> Self {
        self.css.push_str(&css.into());
        self
    }

    /// Tetapkan kebijakan resource eksternal untuk aplikasi ini.
    pub fn resource_policy(mut self, policy: resource::ResourcePolicy) -> Self {
        self.resource_policy = policy;
        self
    }

    /// Izinkan satu origin eksplisit untuk jenis resource tertentu.
    /// Wildcard, path, query, dan fragment ditolak.
    pub fn allow_origin(
        mut self,
        kind: resource::ResourceKind,
        origin: &str,
    ) -> Result<Self, String> {
        self.resource_policy.allow_origin(kind, origin)?;
        Ok(self)
    }
}

/// Impor semua yang biasa dibutuhkan: `use transcendence::prelude::*;`
pub mod prelude {
    pub use crate::node::tags::*;
    pub use crate::resource::{ResourceKind, ResourcePolicy};
    pub use crate::router::{link, navigate, Params, Router};
    pub use crate::{
        batch, component, computed, effect, el, interval, memo, on_cleanup, on_mount, on_unmount,
        spawn, text, untrack, Component, ComponentNode, Computed, Config, Element, Event,
        IntoChildren, Memo, Node, Signal,
    };
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_eval;
#[cfg(test)]
mod tests_memory;
#[cfg(test)]
mod tests_phase1;
#[cfg(test)]
mod tests_phase2;
#[cfg(test)]
mod tests_phase2_css;
#[cfg(test)]
mod tests_phase3;
#[cfg(test)]
mod tests_phase4;
#[cfg(test)]
mod tests_phase5;
#[cfg(test)]
mod tests_phase5_p0;
#[cfg(test)]
mod tests_property;
