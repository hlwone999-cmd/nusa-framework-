//! Uji aplikasi utuh tanpa browser: [`TestRenderer`] adalah renderer ketiga
//! (DOM di memori) yang memenuhi [`Renderer`], dan [`TestApp`] membungkusnya
//! dengan API seperti uji E2E (klik, isi input, navigasi, baca HTML).
//!
//! ```
//! use transcendence_core::prelude::*;
//! use transcendence_core::testing::TestApp;
//!
//! let app = TestApp::new(|| {
//!     let n = Signal::new(0);
//!     move || {
//!         let n2 = n.clone();
//!         button().id("tambah").on_click(move || n2.update(|x| *x += 1))
//!             .child(n.get()).into()
//!     }
//! });
//! app.click("#tambah").unwrap();
//! assert_eq!(app.text("#tambah").as_deref(), Some("1"));
//! app.assert_text("button#tambah", "1"); // gagal dengan pesan + HTML
//! ```
//!
//! Selektor: `tag`, `*`, `#id`, `.kelas`, `[attr]`, `[attr=nilai]`,
//! gabungannya (`button.utama[type=submit]`), keturunan (`ul li`), dan anak
//! langsung (`ul > li`). Selektor lain (mis. `:hover`, `a, b`) membuat tes
//! panic dengan pesan jelas, bukan diam-diam tidak cocok.
//!
//! [`interval`](crate::interval) berjalan di jam palsu yang hanya maju lewat
//! [`TestApp::advance`]:
//!
//! ```
//! use transcendence_core::prelude::*;
//! use transcendence_core::testing::TestApp;
//!
//! let app = TestApp::new(|| {
//!     let detik = Signal::new(0);
//!     let d = detik.clone();
//!     interval(1000, move || d.update(|x| *x += 1));
//!     move || p().child(detik.get()).into()
//! });
//! app.advance(3000);
//! app.assert_text("p", "3");
//! ```
//!
//! Perilaku yang ditiru sama dengan `nusa.js` di webview native: event
//! menggelembung ke elemen induk, route memakai riwayat sendiri (`back`,
//! `forward`, `replace`), dan `js::eval` dijawab oleh [`TestApp::on_eval`]
//! (bawaan: gagal dengan pesan jelas).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::rc::Rc;

use crate::node::{Event, Node};
use crate::renderer::{Driver, Incoming, RenderError, Renderer};
use crate::router::normalize;
use crate::runtime::{NodeId, Patch, Runtime};
use crate::timer::Timer;

#[derive(Debug, Clone)]
enum Kind {
    Element {
        tag: String,
        attrs: Vec<(String, String)>,
        listeners: Vec<String>,
    },
    Text(String),
}

#[derive(Debug, Clone)]
struct TNode {
    kind: Kind,
    children: Vec<NodeId>,
    parent: Option<NodeId>,
}

type EvalFn = Rc<dyn Fn(&str) -> Result<String, String>>;

#[derive(Default)]
struct Dom {
    nodes: HashMap<NodeId, TNode>,
    /// Pesan yang "dikirim" halaman ke Rust (route, eval), diproses
    /// [`TestApp::settle`].
    outbox: VecDeque<String>,
    history: Vec<String>,
    pos: usize,
    current: String,
    eval: Option<EvalFn>,
    evals: Vec<String>,
}

/// Renderer DOM di memori. Lihat dokumentasi modul.
pub struct TestRenderer {
    dom: RefCell<Dom>,
}

impl Default for TestRenderer {
    fn default() -> Self {
        let mut dom = Dom {
            history: vec!["/".into()],
            current: "/".into(),
            ..Default::default()
        };
        dom.nodes.insert(
            0,
            TNode {
                kind: Kind::Element {
                    tag: "root".into(),
                    attrs: vec![],
                    listeners: vec![],
                },
                children: vec![],
                parent: None,
            },
        );
        TestRenderer {
            dom: RefCell::new(dom),
        }
    }
}

fn msg(id: NodeId, name: &str, value: &str, checked: bool, key: &str) -> String {
    format!(
        "{id}\u{1f}{name}\u{1f}{}\u{1f}{key}\u{1f}{value}",
        if checked { "1" } else { "0" }
    )
}

impl Dom {
    fn detach(&mut self, id: NodeId) {
        if let Some(p) = self.nodes.get_mut(&id).and_then(|n| n.parent.take()) {
            if let Some(pn) = self.nodes.get_mut(&p) {
                pn.children.retain(|c| *c != id);
            }
        }
    }

    fn forget(&mut self, id: NodeId) {
        if let Some(n) = self.nodes.remove(&id) {
            for c in n.children {
                self.forget(c);
            }
        }
    }

    fn attach(
        &mut self,
        parent: NodeId,
        child: NodeId,
        before: Option<NodeId>,
    ) -> Result<(), String> {
        if !self.nodes.contains_key(&child) {
            return Err(format!("node #{child} tidak ada"));
        }
        self.detach(child);
        let p = self
            .nodes
            .get_mut(&parent)
            .ok_or_else(|| format!("induk #{parent} tidak ada"))?;
        match before {
            Some(b) => {
                let i = p
                    .children
                    .iter()
                    .position(|c| *c == b)
                    .ok_or_else(|| format!("#{b} bukan anak #{parent}"))?;
                p.children.insert(i, child);
            }
            None => p.children.push(child),
        }
        self.nodes.get_mut(&child).unwrap().parent = Some(parent);
        Ok(())
    }

    fn set_route(&mut self, path: &str, replace: bool) {
        if replace {
            self.history[self.pos] = path.into();
        } else {
            self.history.truncate(self.pos + 1);
            self.history.push(path.into());
            self.pos += 1;
        }
        self.current = path.into();
    }

    fn travel(&mut self, delta: i32) {
        let to = self.pos as i64 + i64::from(delta);
        if to < 0 || to >= self.history.len() as i64 {
            return;
        }
        self.pos = to as usize;
        if self.history[self.pos] != self.current {
            self.current = self.history[self.pos].clone();
            let m = msg(0, "route", &self.current, false, "");
            self.outbox.push_back(m);
        }
    }

    fn apply_one(&mut self, p: &Patch) -> Result<(), String> {
        let node = |kind| TNode {
            kind,
            children: vec![],
            parent: None,
        };
        match p {
            Patch::CreateElement { id, tag } => {
                self.nodes.insert(
                    *id,
                    node(Kind::Element {
                        tag: tag.clone(),
                        attrs: vec![],
                        listeners: vec![],
                    }),
                );
            }
            Patch::CreateText { id, text } => {
                self.nodes.insert(*id, node(Kind::Text(text.clone())));
            }
            Patch::SetAttr { id, name, value } => match self.kind_mut(*id)? {
                Kind::Element { attrs, .. } => match attrs.iter_mut().find(|(n, _)| n == name) {
                    Some(a) => a.1 = value.clone(),
                    None => attrs.push((name.clone(), value.clone())),
                },
                Kind::Text(_) => return Err(format!("#{id} bukan elemen")),
            },
            Patch::RemoveAttr { id, name } => {
                if let Kind::Element { attrs, .. } = self.kind_mut(*id)? {
                    attrs.retain(|(n, _)| n != name);
                }
            }
            Patch::SetText { id, text } => match self.kind_mut(*id)? {
                Kind::Text(t) => *t = text.clone(),
                Kind::Element { .. } => return Err(format!("#{id} bukan teks")),
            },
            Patch::Append { parent, child } => self.attach(*parent, *child, None)?,
            Patch::InsertBefore {
                parent,
                child,
                before,
            } => self.attach(*parent, *child, Some(*before))?,
            Patch::Replace { old, new } => {
                let parent = self
                    .nodes
                    .get(old)
                    .and_then(|n| n.parent)
                    .ok_or_else(|| format!("#{old} tidak terpasang"))?;
                self.attach(parent, *new, Some(*old))?;
                self.detach(*old);
                self.forget(*old);
            }
            Patch::Remove { id } => {
                self.detach(*id);
                self.forget(*id);
            }
            Patch::Listen { id, event } => {
                if let Kind::Element { listeners, .. } = self.kind_mut(*id)? {
                    listeners.push(event.clone());
                }
            }
            Patch::Unlisten { id, event } => {
                if let Kind::Element { listeners, .. } = self.kind_mut(*id)? {
                    listeners.retain(|e| e != event);
                }
            }
            Patch::Navigate { path, replace } => {
                if self.current != *path {
                    self.set_route(path, *replace);
                }
            }
            Patch::Go { delta } => self.travel(*delta),
            Patch::Eval { id, code } => {
                self.evals.push(code.clone());
                let reply = match &self.eval {
                    Some(f) => f(code),
                    None => Err(
                        "js::eval tidak tersedia di TestRenderer (pakai TestApp::on_eval)".into(),
                    ),
                };
                let value = match reply {
                    Ok(v) => format!("{id}\u{1e}ok\u{1e}{v}"),
                    Err(e) => format!("{id}\u{1e}err\u{1e}{e}"),
                };
                self.outbox.push_back(msg(0, "eval", &value, false, ""));
            }
        }
        Ok(())
    }

    fn kind_mut(&mut self, id: NodeId) -> Result<&mut Kind, String> {
        self.nodes
            .get_mut(&id)
            .map(|n| &mut n.kind)
            .ok_or_else(|| format!("node #{id} tidak ada"))
    }

    fn html(&self, id: NodeId, out: &mut String) {
        let Some(n) = self.nodes.get(&id) else { return };
        match &n.kind {
            Kind::Text(t) => out.push_str(&escape(t)),
            Kind::Element { tag, attrs, .. } => {
                let root = id == 0;
                if !root {
                    out.push('<');
                    out.push_str(tag);
                    for (k, v) in attrs {
                        out.push(' ');
                        out.push_str(k);
                        if !v.is_empty() {
                            out.push_str("=\"");
                            out.push_str(&escape(v));
                            out.push('"');
                        }
                    }
                    out.push('>');
                }
                for c in &n.children {
                    self.html(*c, out);
                }
                if !root {
                    out.push_str("</");
                    out.push_str(tag);
                    out.push('>');
                }
            }
        }
    }

    fn text(&self, id: NodeId, out: &mut String) {
        let Some(n) = self.nodes.get(&id) else { return };
        if let Kind::Text(t) = &n.kind {
            out.push_str(t);
        }
        for c in &n.children {
            self.text(*c, out);
        }
    }

    /// Elemen terpasang yang cocok dengan `sel`, urutan dokumen.
    fn find_all(&self, sel: &str) -> Vec<NodeId> {
        let parts =
            parse_selector(sel).unwrap_or_else(|e| panic!("selektor {sel:?} tidak valid: {e}"));
        let mut out = Vec::new();
        let mut stack = vec![0];
        while let Some(id) = stack.pop() {
            let Some(n) = self.nodes.get(&id) else {
                continue;
            };
            if id != 0 && self.matches(id, &parts) {
                out.push(id);
            }
            stack.extend(n.children.iter().rev());
        }
        out
    }

    fn find(&self, sel: &str) -> Option<NodeId> {
        self.find_all(sel).into_iter().next()
    }

    fn matches(&self, id: NodeId, parts: &[(Comb, Compound)]) -> bool {
        let Some(((comb, last), rest)) = parts.split_last() else {
            return false;
        };
        self.nodes.get(&id).is_some_and(|n| last.matches(&n.kind)) && self.match_up(id, rest, *comb)
    }

    /// Cocokkan `rest` (kanan ke kiri) pada leluhur `id`; `comb` = hubungan
    /// `id` dengan bagian terakhir `rest`.
    fn match_up(&self, id: NodeId, rest: &[(Comb, Compound)], comb: Comb) -> bool {
        let Some(((next_comb, c), before)) = rest.split_last() else {
            return true;
        };
        let mut cur = self.nodes.get(&id).and_then(|n| n.parent);
        while let Some(p) = cur.filter(|p| *p != 0) {
            let Some(n) = self.nodes.get(&p) else {
                return false;
            };
            if c.matches(&n.kind) && self.match_up(p, before, *next_comb) {
                return true;
            }
            if comb == Comb::Child {
                return false;
            }
            cur = n.parent;
        }
        false
    }
}

/// Hubungan dengan bagian selektor sebelumnya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Comb {
    /// `a b`
    Descendant,
    /// `a > b`
    Child,
}

/// Satu selektor majemuk: `tag#id.kelas[attr=nilai]`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Compound {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<(String, Option<String>)>,
}

impl Compound {
    fn is_empty(&self) -> bool {
        *self == Compound::default()
    }

    fn matches(&self, kind: &Kind) -> bool {
        let Kind::Element { tag, attrs, .. } = kind else {
            return false;
        };
        let attr = |name: &str| {
            attrs
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.as_str())
        };
        self.tag
            .as_ref()
            .is_none_or(|t| t == "*" || t.eq_ignore_ascii_case(tag))
            && self.id.as_ref().is_none_or(|i| attr("id") == Some(i))
            && self
                .classes
                .iter()
                .all(|c| attr("class").is_some_and(|have| have.split_whitespace().any(|x| x == c)))
            && self.attrs.iter().all(|(k, v)| match v {
                Some(v) => attr(k) == Some(v),
                None => attr(k).is_some(),
            })
    }
}

/// Selektor yang didukung: `tag`, `*`, `#id`, `.kelas`, `[attr]`,
/// `[attr=nilai]`/`[attr="nilai"]`, digabung (`button.utama[type=submit]`),
/// keturunan (`ul li`), dan anak langsung (`ul > li`).
fn parse_selector(sel: &str) -> Result<Vec<(Comb, Compound)>, String> {
    fn ident(chars: &[char], i: &mut usize) -> Result<String, String> {
        let start = *i;
        while *i < chars.len() && (chars[*i].is_alphanumeric() || matches!(chars[*i], '-' | '_')) {
            *i += 1;
        }
        if *i == start {
            return Err(format!("nama diharapkan di posisi {start}"));
        }
        Ok(chars[start..*i].iter().collect())
    }
    let chars: Vec<char> = sel.chars().collect();
    let mut parts = Vec::new();
    let mut cur = Compound::default();
    let mut comb = Comb::Descendant;
    let flush = |cur: &mut Compound, comb: &mut Comb, parts: &mut Vec<(Comb, Compound)>| {
        if !cur.is_empty() {
            parts.push((*comb, std::mem::take(cur)));
            *comb = Comb::Descendant;
        }
    };
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            c if c.is_whitespace() => {
                flush(&mut cur, &mut comb, &mut parts);
                i += 1;
            }
            '>' => {
                flush(&mut cur, &mut comb, &mut parts);
                if parts.is_empty() || comb == Comb::Child {
                    return Err("`>` harus berada di antara dua selektor".into());
                }
                comb = Comb::Child;
                i += 1;
            }
            '#' => {
                i += 1;
                if cur.id.replace(ident(&chars, &mut i)?).is_some() {
                    return Err("dua #id dalam satu selektor".into());
                }
            }
            '.' => {
                i += 1;
                cur.classes.push(ident(&chars, &mut i)?);
            }
            '[' => {
                i += 1;
                let name = ident(&chars, &mut i)?;
                let value = if chars.get(i) == Some(&'=') {
                    i += 1;
                    let quote = chars.get(i).copied().filter(|c| matches!(c, '"' | '\''));
                    let mut v = String::new();
                    if let Some(q) = quote {
                        i += 1;
                        while i < chars.len() && chars[i] != q {
                            v.push(chars[i]);
                            i += 1;
                        }
                        if i == chars.len() {
                            return Err("kutip nilai atribut tidak ditutup".into());
                        }
                        i += 1;
                    } else {
                        while i < chars.len() && chars[i] != ']' {
                            v.push(chars[i]);
                            i += 1;
                        }
                    }
                    Some(v)
                } else {
                    None
                };
                if chars.get(i) != Some(&']') {
                    return Err("`]` diharapkan".into());
                }
                i += 1;
                cur.attrs.push((name, value));
            }
            '*' if cur.is_empty() => {
                cur.tag = Some("*".into());
                i += 1;
            }
            c if c.is_alphanumeric() && cur.is_empty() => {
                cur.tag = Some(ident(&chars, &mut i)?);
            }
            c => return Err(format!("karakter {c:?} tidak didukung di posisi {i}")),
        }
    }
    flush(&mut cur, &mut comb, &mut parts);
    if parts.is_empty() {
        return Err("selektor kosong".into());
    }
    if comb == Comb::Child {
        return Err("`>` harus berada di antara dua selektor".into());
    }
    Ok(parts)
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

impl Renderer for TestRenderer {
    fn apply(&self, patches: &[Patch]) -> Result<(), RenderError> {
        let mut dom = self.dom.borrow_mut();
        let mut failed = Vec::new();
        for p in patches {
            if let Err(e) = dom.apply_one(p) {
                failed.push(e);
            }
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(RenderError::new(failed.len(), failed.join("; ")))
        }
    }

    fn dispose(&self) {
        let mut dom = self.dom.borrow_mut();
        let kids = std::mem::take(&mut dom.nodes.get_mut(&0).unwrap().children);
        for k in kids {
            dom.forget(k);
        }
        dom.outbox.clear();
    }
}

/// Kegagalan aksi [`TestApp`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestError {
    /// Tidak ada elemen yang cocok dengan selektor.
    NotFound(String),
    /// Elemen ada, tetapi tidak ada pendengar event itu di elemen maupun
    /// induknya.
    NoListener { selector: String, event: String },
}

impl fmt::Display for TestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TestError::NotFound(s) => write!(f, "tidak ada elemen {s:?}"),
            TestError::NoListener { selector, event } => {
                write!(f, "{selector:?} tidak punya pendengar {event:?}")
            }
        }
    }
}

impl std::error::Error for TestError {}

/// Interval yang dijadwalkan jam palsu [`TestApp`].
struct FakeTimer {
    due: u64,
    seq: u64,
    timer: Timer,
}

#[derive(Default)]
struct FakeClock {
    now: Cell<u64>,
    seq: Cell<u64>,
    timers: RefCell<Vec<FakeTimer>>,
}

impl FakeClock {
    fn schedule(&self, timer: Timer) {
        let seq = self.seq.get() + 1;
        self.seq.set(seq);
        self.timers.borrow_mut().push(FakeTimer {
            due: self.now.get() + u64::from(timer.ms),
            seq,
            timer,
        });
    }

    /// Timer berikutnya yang jatuh tempo paling lambat `until`; jadwalnya
    /// langsung dimajukan satu periode.
    fn next_due(&self, until: u64) -> Option<(u64, Rc<dyn Fn()>)> {
        let mut timers = self.timers.borrow_mut();
        timers.retain(|t| !t.timer.is_cancelled());
        let t = timers
            .iter_mut()
            .filter(|t| t.due <= until)
            .min_by_key(|t| (t.due, t.seq))?;
        let due = t.due;
        t.due += u64::from(t.timer.ms);
        Some((due, t.timer.callback.clone()))
    }
}

/// Batas panjang HTML di pesan assertion.
const MAX_HTML_IN_MESSAGE: usize = 4000;

/// Aplikasi Nusa yang dipasang ke [`TestRenderer`].
///
/// [`interval`](crate::interval) memakai jam palsu: tidak berjalan sendiri,
/// hanya maju lewat [`TestApp::advance`]. Jam itu terpasang per thread
/// (seperti penjadwal timer platform), jadi pakai satu `TestApp` aktif per
/// tes; aplikasi yang dibuat belakangan mengambil alih interval baru.
pub struct TestApp {
    driver: Driver<TestRenderer>,
    clock: Rc<FakeClock>,
}

/// Batas putaran [`TestApp::settle`] (mencegah tes menggantung).
const MAX_SETTLE: usize = 10_000;

impl TestApp {
    /// Pasang aplikasi (seperti `transcendence::launch`) dan jalankan task awal.
    pub fn new<R>(setup: impl FnOnce() -> R) -> Self
    where
        R: FnMut() -> Node + 'static,
    {
        let clock = Rc::new(FakeClock::default());
        let c = clock.clone();
        crate::timer::set_scheduler(move |t| c.schedule(t));
        let app = TestApp {
            driver: Driver::new(Runtime::with_setup(setup), TestRenderer::default()),
            clock,
        };
        app.driver.mount();
        app.settle();
        app
    }

    /// Runtime gagal karena panic (fail-fast, D4/ADR-004)?
    pub fn is_failed(&self) -> bool {
        self.driver.is_failed()
    }

    /// Pesan panic pertama yang membuat runtime gagal (`None` bila sehat).
    pub fn panic_message(&self) -> Option<String> {
        self.driver.panic_message()
    }

    /// Jawaban untuk `js::eval` (mis. meniru Web API).
    pub fn on_eval(&self, f: impl Fn(&str) -> Result<String, String> + 'static) {
        self.dom().eval = Some(Rc::new(f));
    }

    /// Kode `js::eval` yang sudah dikirim aplikasi.
    pub fn evals(&self) -> Vec<String> {
        self.dom().evals.clone()
    }

    fn dom(&self) -> std::cell::RefMut<'_, Dom> {
        self.driver.renderer().dom.borrow_mut()
    }

    /// Proses semua pekerjaan tertunda: task siap, pesan dari "halaman"
    /// (route, hasil eval), render, dan hook `on_mount`. Task yang menunggu
    /// timer atau thread lain tidak ditunggu.
    ///
    /// Bila runtime pernah gagal karena panic (fail-fast, D4/ADR-004), setiap
    /// `settle` panik dengan pesan panic tersimpan — tes tidak bisa melanjutkan
    /// diam-diam di atas runtime yang basi.
    pub fn settle(&self) {
        if let Some(msg) = self.driver.panic_message() {
            panic!(
                "[nusa] TestApp: runtime gagal karena panic (fail-fast, D4/ADR-004): {msg}; \
                 buat TestApp baru untuk melanjutkan"
            );
        }
        for _ in 0..MAX_SETTLE {
            let next = self.dom().outbox.pop_front();
            match next {
                Some(m) => {
                    self.driver.receive(&m);
                }
                None => {
                    let ran = crate::task::run_ready();
                    let pending = self.driver.has_pending_work();
                    if !ran && !pending {
                        return;
                    }
                    self.driver.update();
                }
            }
        }
        crate::diag::warn("TestApp::settle: pekerjaan tidak kunjung selesai");
    }

    /// HTML seluruh aplikasi (tanpa elemen akar).
    pub fn html(&self) -> String {
        let mut out = String::new();
        self.driver.renderer().dom.borrow().html(0, &mut out);
        out
    }

    /// HTML elemen pertama yang cocok.
    pub fn html_of(&self, sel: &str) -> Option<String> {
        let dom = self.driver.renderer().dom.borrow();
        let id = dom.find(sel)?;
        let mut out = String::new();
        dom.html(id, &mut out);
        Some(out)
    }

    /// `textContent` elemen pertama yang cocok.
    pub fn text(&self, sel: &str) -> Option<String> {
        let dom = self.driver.renderer().dom.borrow();
        let id = dom.find(sel)?;
        let mut out = String::new();
        dom.text(id, &mut out);
        Some(out)
    }

    /// Nilai atribut elemen pertama yang cocok.
    pub fn attr(&self, sel: &str, name: &str) -> Option<String> {
        let dom = self.driver.renderer().dom.borrow();
        let id = dom.find(sel)?;
        match &dom.nodes[&id].kind {
            Kind::Element { attrs, .. } => attrs
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.clone()),
            Kind::Text(_) => None,
        }
    }

    pub fn exists(&self, sel: &str) -> bool {
        self.driver.renderer().dom.borrow().find(sel).is_some()
    }

    /// Jumlah elemen yang cocok.
    pub fn count(&self, sel: &str) -> usize {
        self.driver.renderer().dom.borrow().find_all(sel).len()
    }

    /// `textContent` semua elemen yang cocok, urutan dokumen.
    pub fn texts(&self, sel: &str) -> Vec<String> {
        let dom = self.driver.renderer().dom.borrow();
        dom.find_all(sel)
            .into_iter()
            .map(|id| {
                let mut out = String::new();
                dom.text(id, &mut out);
                out
            })
            .collect()
    }

    // --- Assertion: gagal dengan selektor dan HTML aplikasi saat itu ------

    #[track_caller]
    fn fail(&self, what: String) -> ! {
        let mut html = self.html();
        if html.len() > MAX_HTML_IN_MESSAGE {
            let mut end = MAX_HTML_IN_MESSAGE;
            while !html.is_char_boundary(end) {
                end -= 1;
            }
            html.truncate(end);
            html.push_str("…(dipotong)");
        }
        panic!("{what}\n  HTML: {html}");
    }

    /// Pastikan `textContent` elemen pertama yang cocok sama dengan `expected`.
    #[track_caller]
    pub fn assert_text(&self, sel: &str, expected: &str) {
        match self.text(sel) {
            Some(t) if t == expected => {}
            Some(t) => self.fail(format!(
                "teks {sel:?} salah\n  diharapkan: {expected:?}\n  sebenarnya: {t:?}"
            )),
            None => self.fail(format!(
                "tidak ada elemen {sel:?} (diharapkan teks {expected:?})"
            )),
        }
    }

    /// Pastikan atribut `name` elemen pertama yang cocok bernilai `expected`
    /// (`None` = atribut tidak ada).
    #[track_caller]
    pub fn assert_attr(&self, sel: &str, name: &str, expected: Option<&str>) {
        if !self.exists(sel) {
            self.fail(format!(
                "tidak ada elemen {sel:?} (memeriksa atribut {name:?})"
            ));
        }
        let got = self.attr(sel, name);
        if got.as_deref() != expected {
            self.fail(format!(
                "atribut {name:?} pada {sel:?} salah\n  diharapkan: {expected:?}\n  sebenarnya: {got:?}"
            ));
        }
    }

    #[track_caller]
    pub fn assert_exists(&self, sel: &str) {
        if !self.exists(sel) {
            self.fail(format!("tidak ada elemen {sel:?}"));
        }
    }

    #[track_caller]
    pub fn assert_missing(&self, sel: &str) {
        let n = self.count(sel);
        if n > 0 {
            self.fail(format!("{sel:?} seharusnya tidak ada, ditemukan {n}"));
        }
    }

    #[track_caller]
    pub fn assert_count(&self, sel: &str, expected: usize) {
        let n = self.count(sel);
        if n != expected {
            self.fail(format!(
                "jumlah {sel:?} salah\n  diharapkan: {expected}\n  sebenarnya: {n}"
            ));
        }
    }

    // --- Jam palsu ----------------------------------------------------------

    /// Majukan jam palsu `ms` milidetik: setiap interval yang jatuh tempo
    /// dijalankan berurutan (termasuk beberapa kali bila periodenya lebih
    /// pendek dari `ms`), masing-masing diikuti [`settle`](TestApp::settle).
    pub fn advance(&self, ms: u64) {
        let until = self.clock.now.get().saturating_add(ms);
        while let Some((due, callback)) = self.clock.next_due(until) {
            self.clock.now.set(due);
            callback();
            self.settle();
        }
        self.clock.now.set(until);
        self.settle();
    }

    /// Waktu jam palsu (ms sejak aplikasi dibuat).
    pub fn now(&self) -> u64 {
        self.clock.now.get()
    }

    /// Jumlah interval yang masih aktif.
    pub fn active_intervals(&self) -> usize {
        let mut timers = self.clock.timers.borrow_mut();
        timers.retain(|t| !t.timer.is_cancelled());
        timers.len()
    }

    /// Picu event pada elemen pertama yang cocok; event menggelembung ke
    /// induk yang punya pendengar (seperti DOM). Lalu [`settle`](TestApp::settle).
    pub fn dispatch(&self, sel: &str, event: Event) -> Result<(), TestError> {
        let targets: Vec<NodeId> = {
            let dom = self.driver.renderer().dom.borrow();
            let mut id = dom
                .find(sel)
                .ok_or_else(|| TestError::NotFound(sel.into()))?;
            let mut out = Vec::new();
            loop {
                let n = &dom.nodes[&id];
                if let Kind::Element { listeners, .. } = &n.kind {
                    if listeners.contains(&event.name) {
                        out.push(id);
                    }
                }
                match n.parent {
                    Some(p) if p != 0 => id = p,
                    _ => break,
                }
            }
            out
        };
        if targets.is_empty() {
            return Err(TestError::NoListener {
                selector: sel.into(),
                event: event.name,
            });
        }
        for id in targets {
            let m = msg(id, &event.name, &event.value, event.checked, &event.key);
            self.driver.receive(&m);
        }
        self.settle();
        Ok(())
    }

    pub fn click(&self, sel: &str) -> Result<(), TestError> {
        self.dispatch(sel, ev("click"))
    }

    /// Isi input: event `input` dengan `value`.
    pub fn input(&self, sel: &str, value: &str) -> Result<(), TestError> {
        self.dispatch(
            sel,
            Event {
                value: value.into(),
                ..ev("input")
            },
        )
    }

    /// Centang/lepas checkbox: event `change` dengan `checked`.
    pub fn check(&self, sel: &str, checked: bool) -> Result<(), TestError> {
        self.dispatch(
            sel,
            Event {
                checked,
                ..ev("change")
            },
        )
    }

    /// Tekan tombol keyboard: event `keydown` dengan `key`.
    pub fn key(&self, sel: &str, key: &str) -> Result<(), TestError> {
        self.dispatch(
            sel,
            Event {
                key: key.into(),
                ..ev("keydown")
            },
        )
    }

    /// Seperti pengguna mengetik URL: entri riwayat baru, lalu event `route`.
    pub fn navigate(&self, route: &str) {
        let route = normalize(route);
        {
            let mut dom = self.dom();
            if dom.current == route {
                return;
            }
            dom.set_route(&route, false);
            let m = msg(0, "route", &route, false, "");
            dom.outbox.push_back(m);
        }
        self.settle();
    }

    /// Tombol *back* platform.
    pub fn back(&self) {
        self.dom().travel(-1);
        self.settle();
    }

    /// Tombol *forward* platform.
    pub fn forward(&self) {
        self.dom().travel(1);
        self.settle();
    }

    /// Route yang ditampilkan "halaman" (sama dengan URL di browser).
    pub fn route(&self) -> String {
        self.driver.renderer().dom.borrow().current.clone()
    }

    /// Jumlah entri riwayat dan posisi saat ini.
    pub fn history(&self) -> (Vec<String>, usize) {
        let dom = self.driver.renderer().dom.borrow();
        (dom.history.clone(), dom.pos)
    }

    /// Terima pesan wire mentah (mis. untuk menguji pesan rusak).
    pub fn receive_raw(&self, msg: &str) -> Incoming {
        let r = self.driver.receive(msg);
        self.settle();
        r
    }

    /// Akses runtime (statistik render, handler).
    pub fn with_runtime<T>(&self, f: impl FnOnce(&mut Runtime) -> T) -> Option<T> {
        self.driver.with_runtime(f)
    }

    /// Lepas aplikasi (cleanup komponen, batalkan task/interval, kosongkan DOM).
    pub fn dispose(&self) {
        self.driver.dispose();
        crate::timer::clear_scheduler();
        self.clock.timers.borrow_mut().clear();
    }
}

fn ev(name: &str) -> Event {
    Event {
        name: name.into(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectors_parse_compound_descendant_and_child() {
        let p = parse_selector(r#"ul.daftar > li[data-x="a b"]#satu .ikon"#).unwrap();
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].0, Comb::Descendant);
        assert_eq!(p[0].1.tag.as_deref(), Some("ul"));
        assert_eq!(p[0].1.classes, ["daftar"]);
        assert_eq!(p[1].0, Comb::Child);
        assert_eq!(p[1].1.id.as_deref(), Some("satu"));
        assert_eq!(
            p[1].1.attrs,
            [("data-x".to_string(), Some("a b".to_string()))]
        );
        assert_eq!(p[2].0, Comb::Descendant);
        assert_eq!(p[2].1.classes, ["ikon"]);
        // Bentuk lama tetap sama artinya.
        for (sel, n) in [
            ("#id", 1),
            (".k", 1),
            ("div", 1),
            ("[a=b]", 1),
            ("[a]", 1),
            ("a>b", 2),
        ] {
            assert_eq!(parse_selector(sel).unwrap().len(), n, "{sel}");
        }
    }

    #[test]
    fn invalid_selectors_are_errors() {
        for bad in [
            "",
            "  ",
            "> a",
            "a >",
            "a > > b",
            "#",
            ".",
            "[a",
            "[a=\"b]",
            "a:hover",
            "div#x#y",
            "#x div:first",
            "a,b",
        ] {
            assert!(parse_selector(bad).is_err(), "{bad:?}");
        }
    }
}
