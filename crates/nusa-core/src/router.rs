//! Routing berbasis hash (`#/halaman`). Berfungsi sama di browser, desktop,
//! dan mobile, termasuk tombol *back*.
//!
//! ```
//! use nusa_core::prelude::*;
//! use nusa_core::router::{link, Router};
//!
//! fn halaman() -> Node {
//!     div()
//!         .child(nav().child(link("/", "Beranda")).child(link("/user/7", "Profil")))
//!         .child(
//!             Router::new()
//!                 .route("/", |_| h1().child("Beranda").into())
//!                 .route("/user/:id", |p| h1().child(format!("User {}", p.get("id"))).into())
//!                 .fallback(|| p().child("404").into())
//!                 .view(),
//!         )
//!         .into()
//! }
//! ```

use std::collections::HashMap;

use crate::node::{el, Element, Node};
use crate::reactive::{current_ctx, RuntimeCtx};
use crate::runtime::Patch;

fn normalize(path: &str) -> String {
    let p = path.trim_start_matches('#');
    if p.is_empty() {
        "/".into()
    } else if p.starts_with('/') {
        p.into()
    } else {
        format!("/{p}")
    }
}

/// Path aktif runtime ini, mis. `"/user/7"`. Dibaca di dalam render, route
/// menjadi dependensi: hanya komponen yang membacanya dirender ulang saat
/// route berubah. Setiap runtime punya route sendiri (ADR-011).
pub fn current() -> String {
    current_ctx().route.get()
}

/// Pindah ke path lain (juga mengubah URL dan riwayat *back*).
///
/// Di dalam runtime (render, handler, task, timer, effect milik komponen)
/// hanya runtime itu yang berpindah. Di luar runtime mana pun, semua runtime
/// di thread ini ikut berpindah (perilaku 0.1).
pub fn navigate(path: &str) {
    let path = normalize(path);
    let targets = match crate::reactive::current_owner().and_then(|o| o.ctx.clone()) {
        Some(ctx) => vec![ctx],
        None => {
            set_in(&crate::reactive::default_ctx(), &path);
            crate::runtime::live_contexts()
        }
    };
    for ctx in targets {
        set_in(&ctx, &path);
        ctx.outbox
            .borrow_mut()
            .push(Patch::Navigate { path: path.clone() });
    }
}

pub(crate) fn set_in(ctx: &RuntimeCtx, path: &str) {
    let path = normalize(path);
    if ctx.route.with_untracked(|cur| *cur != path) {
        ctx.route.set(path)
    }
}

/// Tautan ke route lain. Mendapat kelas `aktif` bila sedang dibuka.
pub fn link(path: &str, label: impl crate::node::IntoChildren) -> Element {
    let path = normalize(path);
    el("a")
        .attr("href", format!("#{path}"))
        .class_if("aktif", current() == path)
        .child(label)
}

/// Parameter dari pola route, mis. `:id`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Params(HashMap<String, String>);

impl Params {
    /// Nilai parameter, atau `""` bila tidak ada.
    pub fn get(&self, name: &str) -> &str {
        self.0.get(name).map(String::as_str).unwrap_or("")
    }
}

/// Cocokkan `pattern` (mis. `"/user/:id"`, `"/file/*"`) dengan `path`.
pub fn match_path(pattern: &str, path: &str) -> Option<Params> {
    let path = path.split('?').next().unwrap_or("");
    let pat: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut params = HashMap::new();
    for (i, p) in pat.iter().enumerate() {
        if *p == "*" {
            params.insert("*".into(), segs.get(i..).unwrap_or_default().join("/"));
            return Some(Params(params));
        }
        let s = segs.get(i)?;
        match p.strip_prefix(':') {
            Some(name) => {
                params.insert(name.into(), s.to_string());
            }
            None if p == s => {}
            None => return None,
        }
    }
    (pat.len() == segs.len()).then_some(Params(params))
}

type View = Box<dyn Fn(&Params) -> Node>;

/// Pemilih halaman berdasarkan path aktif.
#[derive(Default)]
pub struct Router {
    routes: Vec<(String, View)>,
    fallback: Option<Box<dyn Fn() -> Node>>,
}

impl Router {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn route(mut self, pattern: &str, view: impl Fn(&Params) -> Node + 'static) -> Self {
        self.routes.push((pattern.into(), Box::new(view)));
        self
    }

    /// Halaman bila tidak ada route yang cocok (404).
    pub fn fallback(mut self, view: impl Fn() -> Node + 'static) -> Self {
        self.fallback = Some(Box::new(view));
        self
    }

    /// Render halaman untuk path aktif.
    pub fn view(&self) -> Node {
        let path = current();
        for (pattern, view) in &self.routes {
            if let Some(p) = match_path(pattern, &path) {
                return view(&p);
            }
        }
        match &self.fallback {
            Some(f) => f(),
            None => Node::Text(String::new()),
        }
    }
}
