//! Uji aplikasi utuh tanpa browser: [`TestRenderer`] adalah renderer ketiga
//! (DOM di memori) yang memenuhi [`Renderer`], dan [`TestApp`] membungkusnya
//! dengan API seperti uji E2E (klik, isi input, navigasi, baca HTML).
//!
//! ```
//! use nusa_core::prelude::*;
//! use nusa_core::testing::TestApp;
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
//! ```
//!
//! Perilaku yang ditiru sama dengan `nusa.js` di webview native: event
//! menggelembung ke elemen induk, route memakai riwayat sendiri (`back`,
//! `forward`, `replace`), dan `js::eval` dijawab oleh [`TestApp::on_eval`]
//! (bawaan: gagal dengan pesan jelas).

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::rc::Rc;

use crate::node::{Event, Node};
use crate::renderer::{Driver, Incoming, RenderError, Renderer};
use crate::router::normalize;
use crate::runtime::{NodeId, Patch, Runtime};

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

    /// Cari elemen terpasang pertama (urutan dokumen) yang cocok dengan
    /// selektor sederhana: `#id`, `.kelas`, `tag`, atau `[attr=nilai]`.
    fn find(&self, sel: &str) -> Option<NodeId> {
        let mut stack = vec![0];
        while let Some(id) = stack.pop() {
            let n = self.nodes.get(&id)?;
            if id != 0 && matches(&n.kind, sel) {
                return Some(id);
            }
            stack.extend(n.children.iter().rev());
        }
        None
    }
}

fn matches(kind: &Kind, sel: &str) -> bool {
    let Kind::Element { tag, attrs, .. } = kind else {
        return false;
    };
    let attr = |name: &str| {
        attrs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    };
    if let Some(id) = sel.strip_prefix('#') {
        attr("id") == Some(id)
    } else if let Some(class) = sel.strip_prefix('.') {
        attr("class").is_some_and(|c| c.split_whitespace().any(|x| x == class))
    } else if let Some(inner) = sel.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        match inner.split_once('=') {
            Some((k, v)) => attr(k) == Some(v.trim_matches('"')),
            None => attr(inner).is_some(),
        }
    } else {
        tag.eq_ignore_ascii_case(sel)
    }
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

/// Aplikasi Nusa yang dipasang ke [`TestRenderer`].
pub struct TestApp {
    driver: Driver<TestRenderer>,
}

/// Batas putaran [`TestApp::settle`] (mencegah tes menggantung).
const MAX_SETTLE: usize = 10_000;

impl TestApp {
    /// Pasang aplikasi (seperti `nusa::launch`) dan jalankan task awal.
    pub fn new<R>(setup: impl FnOnce() -> R) -> Self
    where
        R: FnMut() -> Node + 'static,
    {
        let app = TestApp {
            driver: Driver::new(Runtime::with_setup(setup), TestRenderer::default()),
        };
        app.driver.mount();
        app.settle();
        app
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
    pub fn settle(&self) {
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
    }
}

fn ev(name: &str) -> Event {
    Event {
        name: name.into(),
        ..Default::default()
    }
}
