//! Routing berbasis hash (`#/halaman?kunci=nilai`). Berfungsi sama di browser,
//! desktop, dan mobile, termasuk riwayat *back*/*forward* (ADR-015).
//!
//! ```
//! use transcendence_core::prelude::*;
//! use transcendence_core::router::{link, Router};
//!
//! fn halaman() -> Node {
//!     div()
//!         .child(nav().child(link("/", "Beranda")).child(link("/user/7", "Profil")))
//!         .child(
//!             Router::new()
//!                 .route("/", |_| h1().child("Beranda").into())
//!                 .route("/user/:id", |p| h1().child(format!("User {}", p.get("id"))).into())
//!                 .redirect("/profil", "/user/1")
//!                 .fallback(|| p().child("404").into())
//!                 .view(),
//!         )
//!         .into()
//! }
//! ```
//!
//! # Bentuk route
//!
//! Route disimpan dalam bentuk ternormalisasi `"/a/b?q=1"`:
//!
//! * selalu diawali `/`; `#` di depan dibuang;
//! * `/` ganda digabung (`//a` → `/a`) dan `/` di akhir dibuang (`/a/` → `/a`),
//!   kecuali route akar `/`;
//! * query dipertahankan (masih ter-*encode*); `?` tanpa isi dibuang;
//! * byte yang tidak boleh mentah di URL (spasi, kontrol, non-ASCII,
//!   `"<>\^`{|}`) di-*encode* `%XX`, sama dengan yang dilakukan browser pada
//!   `location.hash`, sehingga route web dan native identik.
//!
//! Path dan query disimpan ter-*encode* persen. [`Params::get`], [`query`], dan
//! [`Location`] mengembalikan nilai yang sudah di-*decode*; [`url`] membangun
//! route ber-query yang di-*encode* dengan benar.

use std::collections::HashMap;
use std::rc::Rc;

use crate::node::{el, Element, Node};
use crate::reactive::{current_ctx, RuntimeCtx};
use crate::runtime::Patch;

/// Normalisasi route (lihat dokumentasi modul).
pub fn normalize(route: &str) -> String {
    let r = route.trim_start_matches('#');
    let (path, query) = match r.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (r, None),
    };
    let mut out = String::with_capacity(r.len() + 1);
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        out.push('/');
        encode_unsafe(seg, &mut out);
    }
    if out.is_empty() {
        out.push('/');
    }
    if let Some(q) = query.filter(|q| !q.is_empty()) {
        out.push('?');
        encode_unsafe(q, &mut out);
    }
    out
}

/// Bentuk kanonis route: byte yang tidak boleh muncul mentah di URL (kontrol,
/// spasi, non-ASCII, `"<>\^`{|}`) di-encode `%XX`; `%XX` yang sudah ada
/// dibiarkan. Sama dengan `normalize` di `nusa.js`, sehingga route dari
/// `location.hash` (yang di-encode browser) sama dengan route dari Rust.
fn encode_unsafe(s: &str, out: &mut String) {
    for b in s.bytes() {
        if b <= 0x20 || b >= 0x7f || b"\"<>\\^`{|}".contains(&b) {
            out.push_str(&format!("%{b:02X}"));
        } else {
            out.push(b as char);
        }
    }
}

/// Decode `%XX` dan (bila `plus`) `+` menjadi spasi. Urutan `%` yang tidak
/// valid dibiarkan apa adanya; byte bukan UTF-8 diganti U+FFFD.
pub fn percent_decode(s: &str, plus: bool) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => match (hex(b[i + 1]), hex(b[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h * 16 + l);
                    i += 3;
                    continue;
                }
                _ => out.push(b'%'),
            },
            b'+' if plus => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Encode persen untuk satu segmen path atau satu kunci/nilai query: hanya
/// karakter *unreserved* (`A-Z a-z 0-9 - . _ ~`) yang dibiarkan.
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Bangun route ber-query: `url("/cari", &[("q", "kopi susu")])` →
/// `"/cari?q=kopi%20susu"`. `path` dipakai apa adanya (dinormalisasi).
pub fn url(path: &str, query: &[(&str, &str)]) -> String {
    let mut out = normalize(path.split('?').next().unwrap_or(""));
    for (i, (k, v)) in query.iter().enumerate() {
        out.push(if i == 0 { '?' } else { '&' });
        out.push_str(&percent_encode(k));
        out.push('=');
        out.push_str(&percent_encode(v));
    }
    out
}

/// Query string yang sudah di-*decode* (`+` dibaca sebagai spasi).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Query(Vec<(String, String)>);

impl Query {
    /// Urai query tanpa `?`, mis. `"a=1&b=x%20y"`.
    pub fn parse(q: &str) -> Self {
        Query(
            q.split('&')
                .filter(|p| !p.is_empty())
                .map(|p| {
                    let (k, v) = p.split_once('=').unwrap_or((p, ""));
                    (percent_decode(k, true), percent_decode(v, true))
                })
                .collect(),
        )
    }

    /// Nilai pertama untuk `key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Semua nilai untuk `key` (mis. `?tag=a&tag=b`).
    pub fn get_all<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.0
            .iter()
            .filter(move |(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Route yang sudah diurai.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Location {
    /// Path ternormalisasi, masih ter-*encode* (mis. `"/user/Budi%20S"`).
    pub path: String,
    /// Query yang sudah di-*decode*.
    pub query: Query,
}

impl Location {
    pub fn parse(route: &str) -> Self {
        let r = normalize(route);
        let (path, q) = r.split_once('?').unwrap_or((&r, ""));
        Location {
            path: path.to_string(),
            query: Query::parse(q),
        }
    }
}

/// Route aktif runtime ini, mis. `"/user/7?tab=a"`. Dibaca di dalam render,
/// route menjadi dependensi: hanya komponen yang membacanya dirender ulang
/// saat route berubah. Setiap runtime punya route sendiri (ADR-011).
pub fn current() -> String {
    current_ctx().route.get()
}

/// Path aktif tanpa query (masih ter-*encode*).
pub fn path() -> String {
    Location::parse(&current()).path
}

/// Query route aktif.
pub fn query() -> Query {
    Location::parse(&current()).query
}

/// Route aktif yang sudah diurai.
pub fn location() -> Location {
    Location::parse(&current())
}

/// Pindah ke route lain dan tambahkan entri riwayat (*back* kembali ke sini).
///
/// Di dalam runtime (render, handler, task, timer, effect milik komponen)
/// hanya runtime itu yang berpindah. Di luar runtime mana pun, semua runtime
/// di thread ini ikut berpindah (perilaku 0.1).
pub fn navigate(path: &str) {
    go_to(path, false)
}

/// Seperti [`navigate`], tetapi mengganti entri riwayat saat ini (dipakai
/// redirect dan guard; *back* tidak kembali ke route lama).
pub fn replace(path: &str) {
    go_to(path, true)
}

/// Kembali satu entri riwayat (seperti tombol *back*). Route berubah saat
/// renderer melaporkan route baru.
pub fn back() {
    history_go(-1)
}

/// Maju satu entri riwayat.
pub fn forward() {
    history_go(1)
}

/// Runtime yang dituju perintah router: runtime pemanggil, atau (di luar
/// runtime) semua runtime hidup. Konteks bawaan hanya ikut diperbarui
/// route-nya (tidak punya renderer).
fn targets() -> (Option<Rc<RuntimeCtx>>, Vec<Rc<RuntimeCtx>>) {
    match crate::reactive::current_owner().and_then(|o| o.ctx.clone()) {
        Some(ctx) => (None, vec![ctx]),
        None => (
            Some(crate::reactive::default_ctx()),
            crate::runtime::live_contexts(),
        ),
    }
}

fn go_to(path: &str, replace: bool) {
    let path = normalize(path);
    let (default, live) = targets();
    if let Some(ctx) = default {
        set_in(&ctx, &path);
    }
    for ctx in live {
        set_in(&ctx, &path);
        ctx.outbox.borrow_mut().push(Patch::Navigate {
            path: path.clone(),
            replace,
        });
    }
}

fn history_go(delta: i32) {
    for ctx in targets().1 {
        ctx.outbox.borrow_mut().push(Patch::Go { delta });
    }
}

pub(crate) fn set_in(ctx: &RuntimeCtx, path: &str) {
    let path = normalize(path);
    if ctx.route.with_untracked(|cur| *cur != path) {
        ctx.route.set(path)
    }
}

/// Tautan ke route lain. Mendapat kelas `aktif` bila path-nya (tanpa query)
/// sama dengan path aktif.
pub fn link(path: &str, label: impl crate::node::IntoChildren) -> Element {
    let route = normalize(path);
    let target = Location::parse(&route).path;
    el("a")
        .attr("href", format!("#{route}"))
        .class_if("aktif", self::path() == target)
        .child(label)
}

/// Parameter dari pola route (mis. `:id`), sudah di-*decode*.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Params(HashMap<String, String>);

impl Params {
    /// Nilai parameter, atau `""` bila tidak ada.
    pub fn get(&self, name: &str) -> &str {
        self.0.get(name).map(String::as_str).unwrap_or("")
    }

    fn merge(&mut self, other: Params) {
        self.0.extend(other.0);
    }
}

fn segments(path: &str) -> Vec<&str> {
    let path = path.split('?').next().unwrap_or("");
    path.split('/').filter(|s| !s.is_empty()).collect()
}

/// Cocokkan `pattern` (mis. `"/user/:id"`, `"/file/*"`) dengan `path`. Query
/// diabaikan; segmen di-*decode* sebelum dibandingkan dengan bagian statis
/// pola dan sebelum disimpan sebagai parameter.
pub fn match_path(pattern: &str, path: &str) -> Option<Params> {
    let segs = segments(path);
    let (params, used) = match_prefix(pattern, &segs)?;
    (used == segs.len() || pattern.ends_with('*')).then_some(params)
}

/// Cocokkan `pattern` dengan awal `segs`. Mengembalikan parameter dan jumlah
/// segmen yang dipakai. `*` memakai semua sisa segmen.
fn match_prefix(pattern: &str, segs: &[&str]) -> Option<(Params, usize)> {
    let pat = segments(pattern);
    let mut params = HashMap::new();
    for (i, p) in pat.iter().enumerate() {
        if *p == "*" {
            let rest: Vec<String> = segs
                .get(i..)
                .unwrap_or_default()
                .iter()
                .map(|s| percent_decode(s, false))
                .collect();
            params.insert("*".into(), rest.join("/"));
            return Some((Params(params), segs.len()));
        }
        let s = percent_decode(segs.get(i)?, false);
        match p.strip_prefix(':') {
            Some(name) => {
                params.insert(name.into(), s);
            }
            None if *p == s => {}
            None => return None,
        }
    }
    Some((Params(params), pat.len()))
}

type View = Rc<dyn Fn(&Params) -> Node>;

#[derive(Clone)]
enum Entry {
    Route(String, View),
    Redirect(String, String),
    Nest(String, Rc<Router>),
}

type Guard = Rc<dyn Fn(&Params) -> Result<(), String>>;

/// Pemilih halaman berdasarkan route aktif.
///
/// Route dicocokkan sesuai urutan pendaftaran. Fitur:
///
/// * [`route`](Router::route): pola statis, `:param`, dan `*` di akhir;
/// * [`redirect`](Router::redirect): ganti route (tanpa entri riwayat baru);
/// * [`guard`](Router::guard): tolak atau alihkan sebelum halaman dirender;
/// * [`nest`](Router::nest): router anak di bawah awalan path;
/// * [`layout`](Router::layout): bungkus semua halaman router ini;
/// * [`fallback`](Router::fallback): halaman bila tidak ada yang cocok.
#[derive(Default, Clone)]
pub struct Router {
    entries: Vec<Entry>,
    guards: Vec<(String, Guard)>,
    layout: Option<Rc<dyn Fn(Node) -> Node>>,
    fallback: Option<Rc<dyn Fn() -> Node>>,
}

/// Batas pengalihan berantai dalam satu resolusi (mencegah loop redirect).
const MAX_REDIRECTS: usize = 16;

impl Router {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn route(mut self, pattern: &str, view: impl Fn(&Params) -> Node + 'static) -> Self {
        self.entries
            .push(Entry::Route(pattern.into(), Rc::new(view)));
        self
    }

    /// Alihkan `from` (pola) ke `to`. Parameter `:nama` di `to` diisi dari
    /// `from`, mis. `.redirect("/u/:id", "/user/:id")`. Query ikut dibawa bila
    /// `to` tidak punya query sendiri.
    pub fn redirect(mut self, from: &str, to: &str) -> Self {
        self.entries.push(Entry::Redirect(from.into(), to.into()));
        self
    }

    /// Router anak untuk semua path di bawah `prefix` (boleh berisi
    /// `:param`). Pola anak ditulis relatif: `.nest("/admin", Router::new()
    /// .route("/", ..).route("/user/:id", ..))` melayani `/admin` dan
    /// `/admin/user/7`. Parameter awalan ikut tersedia di halaman anak.
    pub fn nest(mut self, prefix: &str, child: Router) -> Self {
        self.entries
            .push(Entry::Nest(prefix.into(), Rc::new(child)));
        self
    }

    /// Jalankan `check` sebelum halaman yang path-nya cocok dengan `pattern`
    /// dirender (`"/admin/*"` untuk seluruh subtree). `Err(route)` membatalkan
    /// halaman dan mengalihkan ke `route` (replace).
    pub fn guard(
        mut self,
        pattern: &str,
        check: impl Fn(&Params) -> Result<(), String> + 'static,
    ) -> Self {
        self.guards.push((pattern.into(), Rc::new(check)));
        self
    }

    /// Bungkus halaman yang dirender router ini, mis. dengan menu dan footer.
    pub fn layout(mut self, f: impl Fn(Node) -> Node + 'static) -> Self {
        self.layout = Some(Rc::new(f));
        self
    }

    /// Halaman bila tidak ada route yang cocok (404).
    pub fn fallback(mut self, view: impl Fn() -> Node + 'static) -> Self {
        self.fallback = Some(Rc::new(view));
        self
    }

    /// Render halaman untuk route aktif.
    pub fn view(&self) -> Node {
        let mut route = current();
        for _ in 0..MAX_REDIRECTS {
            match self.resolve(&segments(&route), &Params::default()) {
                Resolved::Page(node) => return node,
                Resolved::Redirect(to) => {
                    let to = carry_query(&to, &route);
                    if normalize(&to) == normalize(&route) {
                        break;
                    }
                    replace(&to);
                    route = normalize(&to);
                }
                Resolved::NoMatch => return self.render_fallback(),
            }
        }
        crate::diag::warn_once(format!("router: pengalihan berputar di {route:?}"));
        self.render_fallback()
    }

    fn render_fallback(&self) -> Node {
        let node = match &self.fallback {
            Some(f) => f(),
            None => Node::Text(String::new()),
        };
        self.wrap(node)
    }

    fn wrap(&self, node: Node) -> Node {
        match &self.layout {
            Some(l) => l(node),
            None => node,
        }
    }

    fn resolve(&self, segs: &[&str], inherited: &Params) -> Resolved {
        for (pattern, check) in &self.guards {
            if let Some((mut p, used)) = match_prefix(pattern, segs) {
                if used == segs.len() || pattern.ends_with('*') {
                    let mut all = inherited.clone();
                    all.merge(std::mem::take(&mut p));
                    if let Err(to) = check(&all) {
                        return Resolved::Redirect(to);
                    }
                }
            }
        }
        for entry in &self.entries {
            match entry {
                Entry::Route(pattern, view) => {
                    if let Some((p, used)) = match_prefix(pattern, segs) {
                        if used == segs.len() || pattern.ends_with('*') {
                            let mut all = inherited.clone();
                            all.merge(p);
                            return Resolved::Page(self.wrap(view(&all)));
                        }
                    }
                }
                Entry::Redirect(from, to) => {
                    if let Some((p, used)) = match_prefix(from, segs) {
                        if used == segs.len() || from.ends_with('*') {
                            let mut all = inherited.clone();
                            all.merge(p);
                            return Resolved::Redirect(fill_params(to, &all));
                        }
                    }
                }
                Entry::Nest(prefix, child) => {
                    if let Some((p, used)) = match_prefix(prefix, segs) {
                        let mut all = inherited.clone();
                        all.merge(p);
                        match child.resolve(&segs[used..], &all) {
                            Resolved::Page(node) => return Resolved::Page(self.wrap(node)),
                            Resolved::Redirect(to) => return Resolved::Redirect(to),
                            Resolved::NoMatch if child.fallback.is_some() => {
                                return Resolved::Page(self.wrap(child.render_fallback()))
                            }
                            Resolved::NoMatch => {}
                        }
                    }
                }
            }
        }
        Resolved::NoMatch
    }
}

enum Resolved {
    Page(Node),
    Redirect(String),
    NoMatch,
}

/// Ganti `:nama` di `to` dengan parameter (di-*encode* ulang).
fn fill_params(to: &str, params: &Params) -> String {
    let (path, q) = match to.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (to, None),
    };
    let mut out = String::new();
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        out.push('/');
        match seg.strip_prefix(':') {
            Some(name) => out.push_str(&percent_encode(params.get(name))),
            None if seg == "*" => out.push_str(
                &params
                    .get("*")
                    .split('/')
                    .map(percent_encode)
                    .collect::<Vec<_>>()
                    .join("/"),
            ),
            None => out.push_str(seg),
        }
    }
    if out.is_empty() {
        out.push('/');
    }
    if let Some(q) = q {
        out.push('?');
        out.push_str(q);
    }
    out
}

/// Bawa query route lama bila tujuan tidak punya query sendiri.
fn carry_query(to: &str, from: &str) -> String {
    match (to.contains('?'), from.split_once('?')) {
        (false, Some((_, q))) if !q.is_empty() => format!("{to}?{q}"),
        _ => to.to_string(),
    }
}
