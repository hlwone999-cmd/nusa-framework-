//! Runtime: menjalankan fungsi render, membandingkan (diff) pohon lama dan baru,
//! lalu menghasilkan daftar [`Patch`] yang diterapkan oleh renderer platform.
//!
//! Runtime tidak tahu apa pun tentang browser, desktop, atau mobile. Itulah
//! yang membuat satu kode aplikasi bisa berjalan di semua platform.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::node::{Event, Handler, Node};
use crate::signal::{detached_epoch, with_scope, ScopeFlag};

/// ID simpul di sisi platform. `0` adalah wadah root sekaligus alamat
/// event sistem (route, balasan JS).
pub type NodeId = u32;

/// Satu instruksi untuk platform.
#[derive(Debug, Clone, PartialEq)]
pub enum Patch {
    CreateElement {
        id: NodeId,
        tag: String,
    },
    CreateText {
        id: NodeId,
        text: String,
    },
    SetAttr {
        id: NodeId,
        name: String,
        value: String,
    },
    RemoveAttr {
        id: NodeId,
        name: String,
    },
    SetText {
        id: NodeId,
        text: String,
    },
    /// Tambahkan (atau pindahkan) `child` ke akhir `parent`.
    Append {
        parent: NodeId,
        child: NodeId,
    },
    Replace {
        old: NodeId,
        new: NodeId,
    },
    Remove {
        id: NodeId,
    },
    Listen {
        id: NodeId,
        event: String,
    },
    Unlisten {
        id: NodeId,
        event: String,
    },
    /// Ubah URL hash (router).
    Navigate {
        path: String,
    },
    /// Jalankan JavaScript dan kirim hasilnya kembali (lihat [`crate::js`]).
    Eval {
        id: u32,
        code: String,
    },
}

thread_local! {
    static OUTBOX: RefCell<Vec<Patch>> = const { RefCell::new(Vec::new()) };
}

/// Antrikan perintah non-DOM; dikirim bersama patch berikutnya.
pub(crate) fn push_command(p: Patch) {
    OUTBOX.with(|o| o.borrow_mut().push(p));
}

/// Simpul yang sudah terpasang di platform, beserta ID-nya.
enum Mounted {
    Element {
        id: NodeId,
        tag: String,
        key: Option<String>,
        attrs: Vec<(String, String)>,
        events: Vec<String>,
        children: Vec<Mounted>,
    },
    Text {
        id: NodeId,
        text: String,
    },
    Memo {
        hash: u64,
        key: Option<String>,
        inner: Box<Mounted>,
    },
}

impl Mounted {
    fn id(&self) -> NodeId {
        match self {
            Mounted::Element { id, .. } | Mounted::Text { id, .. } => *id,
            Mounted::Memo { inner, .. } => inner.id(),
        }
    }
    fn key(&self) -> Option<&str> {
        match self {
            Mounted::Element { key, .. } | Mounted::Memo { key, .. } => key.as_deref(),
            Mounted::Text { .. } => None,
        }
    }
}

fn node_key(n: &Node) -> Option<&str> {
    match n {
        Node::Element(e) => e.key.as_deref(),
        Node::Memo(m) => m.key.as_deref(),
        Node::Text(_) => None,
    }
}

/// Hasher FNV-1a: jauh lebih murah daripada SipHash untuk key pendek dan
/// ID numerik. Tidak tahan HashDoS, tetapi key berasal dari kode aplikasi.
#[derive(Default, Clone, Copy)]
struct Fnv(u64);

impl std::hash::Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let mut h = if self.0 == 0 {
            0xcbf29ce484222325
        } else {
            self.0
        };
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        self.0 = h;
    }
}

type FastBuild = std::hash::BuildHasherDefault<Fnv>;
type FastMap<K, V> = HashMap<K, V, FastBuild>;
type FastSet<K> = std::collections::HashSet<K, FastBuild>;

/// Periksa keunikan key di antara saudara. Key ganda dilaporkan (untuk
/// pohon baru) dan membuat anak-anak di-diff berdasarkan posisi (ADR-003).
fn unique_keys<'a>(parent: NodeId, keys: impl Iterator<Item = &'a str>, report: bool) -> bool {
    let mut seen = FastSet::default();
    for k in keys {
        if !seen.insert(k) {
            if report {
                crate::diag::warn(format!(
                    "key ganda {k:?} di antara anak node #{parent}. Key harus unik di antara \
                     saudara; anak-anak ini di-diff berdasarkan posisi."
                ));
            }
            return false;
        }
    }
    true
}

/// Mesin UI yang tidak bergantung platform.
///
/// Setiap runtime memiliki *scope* sendiri: sinyal yang dibuat selama setup
/// ([`Runtime::with_setup`]), render, atau event handler-nya hanya memicu
/// render ulang runtime ini (ADR-001).
pub struct Runtime {
    render: Box<dyn FnMut() -> Node>,
    root: Option<Mounted>,
    handlers: HashMap<(NodeId, String), Handler>,
    next_id: NodeId,
    /// ID yang bisa dipakai ulang (dilepas di batch sebelumnya).
    free_ids: Vec<NodeId>,
    /// ID yang dilepas di batch ini; baru bebas setelah batch dikirim (ADR-003).
    released_ids: Vec<NodeId>,
    /// Node yang anak-anaknya terakhir di-diff dengan key unik.
    unique_keyed: FastSet<NodeId>,
    scope: ScopeFlag,
    seen_epoch: u64,
}

impl Runtime {
    /// `render` dipanggil setiap kali state berubah dan harus mengembalikan
    /// pohon UI lengkap. Gunakan [`crate::memo`] untuk bagian yang mahal.
    ///
    /// Sinyal yang sudah dibuat sebelum runtime ini ada tidak terikat ke
    /// runtime mana pun; gunakan [`Runtime::with_setup`] agar terikat.
    pub fn new(render: impl FnMut() -> Node + 'static) -> Self {
        Runtime {
            render: Box::new(render),
            root: None,
            handlers: HashMap::new(),
            next_id: 1,
            free_ids: Vec::new(),
            released_ids: Vec::new(),
            unique_keyed: FastSet::default(),
            scope: Default::default(),
            seen_epoch: detached_epoch(),
        }
    }

    /// Jalankan `setup` di dalam scope runtime baru, lalu pakai fungsi render
    /// yang dikembalikannya. Sinyal yang dibuat di `setup` terikat ke runtime ini.
    pub fn with_setup<R>(setup: impl FnOnce() -> R) -> Self
    where
        R: FnMut() -> Node + 'static,
    {
        let scope: ScopeFlag = Default::default();
        let render = with_scope(&scope, setup);
        let mut rt = Runtime::new(render);
        rt.scope = scope;
        rt
    }

    /// Apakah ada perubahan state sejak pemeriksaan terakhir (lalu reset).
    fn take_dirty(&mut self) -> bool {
        let own = self.scope.replace(false);
        let epoch = detached_epoch();
        let detached = epoch != self.seen_epoch;
        self.seen_epoch = epoch;
        own || detached
    }

    /// Render pertama: menghasilkan patch untuk membangun seluruh UI di root (id 0).
    pub fn mount(&mut self) -> Vec<Patch> {
        self.take_dirty();
        let scope = self.scope.clone();
        let patches = with_scope(&scope, || {
            let mut patches = Vec::new();
            let tree = (self.render)();
            let mounted = self.create(tree, &mut patches);
            patches.push(Patch::Append {
                parent: 0,
                child: mounted.id(),
            });
            self.root = Some(mounted);
            patches
        });
        self.flush(patches)
    }

    /// Teruskan event dari platform ke handler, lalu kembalikan patch
    /// jika state berubah.
    pub fn dispatch(&mut self, id: NodeId, event: Event) -> Vec<Patch> {
        if id == 0 {
            match event.name.as_str() {
                "route" => crate::router::set(&event.value),
                "eval" => crate::js::resolve(&event.value),
                _ => {}
            }
        } else if let Some(h) = self.handlers.get(&(id, event.name.clone())).cloned() {
            with_scope(&self.scope, || h(event));
        }
        self.update_if_dirty()
    }

    /// Render ulang hanya jika ada sinyal yang berubah (mis. dari timer atau
    /// task async), dan kirim perintah yang tertunda.
    pub fn update_if_dirty(&mut self) -> Vec<Patch> {
        if self.take_dirty() {
            self.rerender()
        } else {
            self.flush(Vec::new())
        }
    }

    /// Paksa render ulang dan diff.
    pub fn rerender(&mut self) -> Vec<Patch> {
        let scope = self.scope.clone();
        let patches = with_scope(&scope, || {
            let mut patches = Vec::new();
            let tree = (self.render)();
            let root = match self.root.take() {
                Some(old) => self.diff(old, tree, &mut patches),
                None => {
                    let m = self.create(tree, &mut patches);
                    patches.push(Patch::Append {
                        parent: 0,
                        child: m.id(),
                    });
                    m
                }
            };
            self.root = Some(root);
            patches
        });
        // Perubahan sinyal selama render sudah tercermin di pohon ini.
        self.take_dirty();
        self.flush(patches)
    }

    /// Jumlah handler event yang terdaftar (untuk diagnosis/tes).
    pub fn handler_count(&self) -> usize {
        self.handlers.len()
    }

    fn flush(&mut self, mut patches: Vec<Patch>) -> Vec<Patch> {
        OUTBOX.with(|o| patches.append(&mut o.borrow_mut()));
        // Batch ini selesai: ID yang dilepas di dalamnya boleh dipakai lagi.
        self.free_ids.append(&mut self.released_ids);
        patches
    }

    /// Jumlah ID node yang pernah dialokasikan (untuk diagnosis/tes).
    pub fn allocated_ids(&self) -> u32 {
        self.next_id - 1
    }

    #[cfg(test)]
    pub(crate) fn set_next_id_for_test(&mut self, id: NodeId) {
        self.next_id = id;
    }

    fn alloc(&mut self) -> NodeId {
        if let Some(id) = self.free_ids.pop() {
            return id;
        }
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).unwrap_or_else(|| {
            panic!(
                "Nusa: NodeId habis ({} node hidup sekaligus). Ini menandakan pohon UI \
                 yang terus membesar tanpa node yang dihapus.",
                u32::MAX
            )
        });
        id
    }

    /// Hapus handler milik subtree yang dibuang dan lepas ID-nya.
    fn forget(&mut self, m: &Mounted) {
        match m {
            Mounted::Element {
                id,
                events,
                children,
                ..
            } => {
                for e in events {
                    self.handlers.remove(&(*id, e.clone()));
                }
                self.released_ids.push(*id);
                self.unique_keyed.remove(id);
                for c in children {
                    self.forget(c);
                }
            }
            Mounted::Memo { inner, .. } => self.forget(inner),
            Mounted::Text { id, .. } => self.released_ids.push(*id),
        }
    }

    fn create(&mut self, mut node: Node, out: &mut Vec<Patch>) -> Mounted {
        if let Node::Element(e) = &mut node {
            crate::policy::sanitize(e);
        }
        match node {
            Node::Memo(m) => {
                let inner = self.create((m.render)(), out);
                Mounted::Memo {
                    hash: m.hash,
                    key: m.key,
                    inner: Box::new(inner),
                }
            }
            Node::Text(text) => {
                let id = self.alloc();
                out.push(Patch::CreateText {
                    id,
                    text: text.clone(),
                });
                Mounted::Text { id, text }
            }
            Node::Element(e) => {
                let id = self.alloc();
                out.push(Patch::CreateElement {
                    id,
                    tag: e.tag.clone(),
                });
                for (name, value) in &e.attrs {
                    out.push(Patch::SetAttr {
                        id,
                        name: name.clone(),
                        value: value.clone(),
                    });
                }
                let mut events = Vec::new();
                for (name, h) in e.listeners {
                    if !events.contains(&name) {
                        out.push(Patch::Listen {
                            id,
                            event: name.clone(),
                        });
                        events.push(name.clone());
                    }
                    self.handlers.insert((id, name), h);
                }
                let mut children = Vec::with_capacity(e.children.len());
                for c in e.children {
                    let m = self.create(c, out);
                    out.push(Patch::Append {
                        parent: id,
                        child: m.id(),
                    });
                    children.push(m);
                }
                Mounted::Element {
                    id,
                    tag: e.tag,
                    key: e.key,
                    attrs: e.attrs,
                    events,
                    children,
                }
            }
        }
    }

    fn diff(&mut self, old: Mounted, mut new: Node, out: &mut Vec<Patch>) -> Mounted {
        if let Node::Element(e) = &mut new {
            crate::policy::sanitize(e);
        }
        match (old, new) {
            // Memo: dependensi sama → lewati render dan diff sepenuhnya.
            (Mounted::Memo { hash, key, inner }, Node::Memo(m)) if key == m.key => {
                if hash == m.hash {
                    Mounted::Memo { hash, key, inner }
                } else {
                    let inner = self.diff(*inner, (m.render)(), out);
                    Mounted::Memo {
                        hash: m.hash,
                        key,
                        inner: Box::new(inner),
                    }
                }
            }
            (Mounted::Memo { inner, .. }, new @ (Node::Element(_) | Node::Text(_))) => {
                self.diff(*inner, new, out)
            }
            (old @ (Mounted::Element { .. } | Mounted::Text { .. }), Node::Memo(m)) => {
                let inner = self.diff(old, (m.render)(), out);
                Mounted::Memo {
                    hash: m.hash,
                    key: m.key,
                    inner: Box::new(inner),
                }
            }
            (Mounted::Text { id, text }, Node::Text(new_text)) => {
                if text != new_text {
                    out.push(Patch::SetText {
                        id,
                        text: new_text.clone(),
                    });
                }
                Mounted::Text { id, text: new_text }
            }
            (
                Mounted::Element {
                    id,
                    tag,
                    key,
                    attrs,
                    events,
                    children,
                },
                Node::Element(e),
            ) if tag == e.tag && key == e.key => {
                for (name, value) in &e.attrs {
                    if !attrs.iter().any(|(n, v)| n == name && v == value) {
                        out.push(Patch::SetAttr {
                            id,
                            name: name.clone(),
                            value: value.clone(),
                        });
                    }
                }
                for (name, _) in &attrs {
                    if !e.attrs.iter().any(|(n, _)| n == name) {
                        out.push(Patch::RemoveAttr {
                            id,
                            name: name.clone(),
                        });
                    }
                }
                // Closure baru selalu menggantikan yang lama.
                let mut new_events = Vec::new();
                for (name, h) in e.listeners {
                    if !new_events.contains(&name) {
                        if !events.contains(&name) {
                            out.push(Patch::Listen {
                                id,
                                event: name.clone(),
                            });
                        }
                        new_events.push(name.clone());
                    }
                    self.handlers.insert((id, name), h);
                }
                for name in events {
                    if !new_events.contains(&name) {
                        self.handlers.remove(&(id, name.clone()));
                        out.push(Patch::Unlisten { id, event: name });
                    }
                }
                let children = self.diff_children(id, children, e.children, out);
                Mounted::Element {
                    id,
                    tag,
                    key,
                    attrs: e.attrs,
                    events: new_events,
                    children,
                }
            }
            (old, new) => {
                self.forget(&old);
                let m = self.create(new, out);
                out.push(Patch::Replace {
                    old: old.id(),
                    new: m.id(),
                });
                m
            }
        }
    }

    fn remove(&mut self, m: Mounted, out: &mut Vec<Patch>) {
        self.forget(&m);
        out.push(Patch::Remove { id: m.id() });
    }

    /// Apakah key lama dan baru sama-sama unik. Menghindari pemeriksaan penuh
    /// bila daftar lama sudah terbukti unik dan key-nya tidak berubah.
    fn keys_unique(&self, parent: NodeId, old: &[Mounted], new: &[Node]) -> bool {
        let prev_unique = self.unique_keyed.contains(&parent);
        if prev_unique {
            let prefix = old
                .iter()
                .zip(new)
                .take_while(|(o, n)| o.key() == node_key(n))
                .count();
            if prefix == old.len() {
                if prefix == new.len() {
                    return true; // key identik dengan daftar lama yang unik
                }
                // Hanya ada tambahan di akhir: cek key baru terhadap semua key.
                let added: Vec<&str> = new[prefix..].iter().filter_map(node_key).collect();
                let added_set: FastSet<&str> = added.iter().copied().collect();
                let clash = added_set.len() != added.len()
                    || old
                        .iter()
                        .filter_map(Mounted::key)
                        .any(|k| added_set.contains(k));
                if !clash {
                    return true;
                }
                return unique_keys(parent, new.iter().filter_map(node_key), true);
            }
        }
        unique_keys(parent, new.iter().filter_map(node_key), true)
            && (prev_unique || unique_keys(parent, old.iter().filter_map(Mounted::key), false))
    }

    fn diff_children(
        &mut self,
        parent: NodeId,
        old: Vec<Mounted>,
        new: Vec<Node>,
        out: &mut Vec<Patch>,
    ) -> Vec<Mounted> {
        let keyed = !new.is_empty()
            && new.iter().all(|n| node_key(n).is_some())
            && old.iter().all(|m| m.key().is_some())
            && self.keys_unique(parent, &old, &new);
        if keyed {
            self.unique_keyed.insert(parent);
        } else {
            self.unique_keyed.remove(&parent);
        }

        if !keyed {
            let mut result = Vec::with_capacity(new.len());
            let mut old_iter = old.into_iter();
            for n in new {
                match old_iter.next() {
                    Some(o) => result.push(self.diff(o, n, out)),
                    None => {
                        let m = self.create(n, out);
                        out.push(Patch::Append {
                            parent,
                            child: m.id(),
                        });
                        result.push(m);
                    }
                }
            }
            for o in old_iter {
                self.remove(o, out);
            }
            return result;
        }

        // Jalur cepat: awalan dengan key yang sama dan berurutan di-diff di
        // tempat tanpa HashMap (kasus paling umum: mengubah satu item).
        let mut old = old;
        let mut new = new;
        let prefix = old
            .iter()
            .zip(new.iter())
            .take_while(|(o, n)| o.key() == node_key(n))
            .count();
        let old_rest = old.split_off(prefix);
        let new_rest = new.split_off(prefix);
        let mut result: Vec<Mounted> = Vec::with_capacity(prefix + new_rest.len());
        for (o, n) in old.into_iter().zip(new) {
            result.push(self.diff(o, n, out));
        }
        if old_rest.is_empty() && new_rest.is_empty() {
            return result;
        }
        if old_rest.is_empty() {
            for n in new_rest {
                let m = self.create(n, out);
                out.push(Patch::Append {
                    parent,
                    child: m.id(),
                });
                result.push(m);
            }
            return result;
        }
        let rest = self.diff_keyed(parent, old_rest, new_rest, out);
        // Sisa yang tidak berurutan: susun ulang hanya bagian itu (awalan
        // sudah di posisi yang benar karena Append memindah ke akhir).
        result.extend(rest);
        result
    }

    fn diff_keyed(
        &mut self,
        parent: NodeId,
        old: Vec<Mounted>,
        new: Vec<Node>,
        out: &mut Vec<Patch>,
    ) -> Vec<Mounted> {
        // Diff berdasarkan key: elemen dengan key sama dipakai ulang dan dipindah.
        let old_order: Vec<NodeId> = old.iter().map(Mounted::id).collect();
        let mut by_key: FastMap<String, Mounted> = old
            .into_iter()
            .map(|m| (m.key().unwrap().to_string(), m))
            .collect();
        let mut result = Vec::with_capacity(new.len());
        let mut fresh = FastSet::default();
        for n in new {
            let k = node_key(&n).unwrap().to_string();
            match by_key.remove(&k) {
                Some(o) => result.push(self.diff(o, n, out)),
                None => {
                    let m = self.create(n, out);
                    fresh.insert(m.id());
                    result.push(m);
                }
            }
        }
        for (_, o) in by_key {
            self.remove(o, out);
        }
        // Bila elemen lama tetap berurutan dan elemen baru hanya di akhir,
        // cukup tambahkan yang baru. Selain itu, susun ulang semuanya.
        let kept: Vec<NodeId> = result
            .iter()
            .map(Mounted::id)
            .filter(|id| !fresh.contains(id))
            .collect();
        let kept_set: FastSet<_> = kept.iter().copied().collect();
        let kept_in_old_order: Vec<NodeId> = old_order
            .into_iter()
            .filter(|id| kept_set.contains(id))
            .collect();
        let appended_only = kept == kept_in_old_order
            && result
                .iter()
                .skip(kept.len())
                .all(|m| fresh.contains(&m.id()));
        for m in &result {
            if !appended_only || fresh.contains(&m.id()) {
                out.push(Patch::Append {
                    parent,
                    child: m.id(),
                });
            }
        }
        result
    }
}
