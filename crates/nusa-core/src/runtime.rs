//! Runtime: menjalankan fungsi render, membandingkan (diff) pohon lama dan baru,
//! lalu menghasilkan daftar [`Patch`] yang diterapkan oleh renderer platform.
//!
//! Runtime tidak tahu apa pun tentang browser, desktop, atau mobile. Itulah
//! yang membuat satu kode aplikasi bisa berjalan di semua platform.

use std::collections::HashMap;

use crate::node::{Event, Handler, Node};
use crate::signal::take_dirty;

/// ID simpul di sisi platform. `0` adalah wadah root.
pub type NodeId = u32;

/// Satu instruksi perubahan DOM.
#[derive(Debug, Clone, PartialEq)]
pub enum Patch {
    CreateElement { id: NodeId, tag: String },
    CreateText { id: NodeId, text: String },
    SetAttr { id: NodeId, name: String, value: String },
    RemoveAttr { id: NodeId, name: String },
    SetText { id: NodeId, text: String },
    /// Tambahkan (atau pindahkan) `child` ke akhir `parent`.
    Append { parent: NodeId, child: NodeId },
    Replace { old: NodeId, new: NodeId },
    Remove { id: NodeId },
    Listen { id: NodeId, event: String },
    Unlisten { id: NodeId, event: String },
}

/// Simpul yang sudah terpasang di platform, beserta ID-nya.
#[derive(Debug)]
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
}

impl Mounted {
    fn id(&self) -> NodeId {
        match self {
            Mounted::Element { id, .. } | Mounted::Text { id, .. } => *id,
        }
    }
    fn key(&self) -> Option<&str> {
        match self {
            Mounted::Element { key, .. } => key.as_deref(),
            Mounted::Text { .. } => None,
        }
    }
}

fn node_key(n: &Node) -> Option<&str> {
    match n {
        Node::Element(e) => e.key.as_deref(),
        Node::Text(_) => None,
    }
}

/// Mesin UI yang tidak bergantung platform.
pub struct Runtime {
    render: Box<dyn FnMut() -> Node>,
    root: Option<Mounted>,
    handlers: HashMap<(NodeId, String), Handler>,
    next_id: NodeId,
}

impl Runtime {
    /// `render` dipanggil setiap kali state berubah dan harus mengembalikan
    /// pohon UI lengkap.
    pub fn new(render: impl FnMut() -> Node + 'static) -> Self {
        Runtime {
            render: Box::new(render),
            root: None,
            handlers: HashMap::new(),
            next_id: 1,
        }
    }

    /// Render pertama: menghasilkan patch untuk membangun seluruh UI di root (id 0).
    pub fn mount(&mut self) -> Vec<Patch> {
        take_dirty();
        let mut patches = Vec::new();
        self.handlers.clear();
        let tree = (self.render)();
        let mounted = self.create(tree, &mut patches);
        patches.push(Patch::Append { parent: 0, child: mounted.id() });
        self.root = Some(mounted);
        patches
    }

    /// Teruskan event dari platform ke handler, lalu kembalikan patch
    /// jika state berubah.
    pub fn dispatch(&mut self, id: NodeId, event: Event) -> Vec<Patch> {
        if let Some(h) = self.handlers.get(&(id, event.name.clone())).cloned() {
            h(event);
        }
        self.update_if_dirty()
    }

    /// Render ulang hanya jika ada sinyal yang berubah (mis. dari timer).
    pub fn update_if_dirty(&mut self) -> Vec<Patch> {
        if take_dirty() {
            self.rerender()
        } else {
            Vec::new()
        }
    }

    /// Paksa render ulang dan diff.
    pub fn rerender(&mut self) -> Vec<Patch> {
        let mut patches = Vec::new();
        self.handlers.clear();
        let tree = (self.render)();
        let root = match self.root.take() {
            Some(old) => self.diff(old, tree, &mut patches),
            None => {
                let m = self.create(tree, &mut patches);
                patches.push(Patch::Append { parent: 0, child: m.id() });
                m
            }
        };
        self.root = Some(root);
        // Handler bisa mengubah sinyal lagi saat render; itu sudah tercakup.
        take_dirty();
        patches
    }

    fn alloc(&mut self) -> NodeId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn create(&mut self, node: Node, out: &mut Vec<Patch>) -> Mounted {
        let id = self.alloc();
        match node {
            Node::Text(text) => {
                out.push(Patch::CreateText { id, text: text.clone() });
                Mounted::Text { id, text }
            }
            Node::Element(e) => {
                out.push(Patch::CreateElement { id, tag: e.tag.clone() });
                for (name, value) in &e.attrs {
                    out.push(Patch::SetAttr { id, name: name.clone(), value: value.clone() });
                }
                let mut events = Vec::new();
                for (name, h) in e.listeners {
                    if !events.contains(&name) {
                        out.push(Patch::Listen { id, event: name.clone() });
                        events.push(name.clone());
                    }
                    self.handlers.insert((id, name), h);
                }
                let mut children = Vec::with_capacity(e.children.len());
                for c in e.children {
                    let m = self.create(c, out);
                    out.push(Patch::Append { parent: id, child: m.id() });
                    children.push(m);
                }
                Mounted::Element { id, tag: e.tag, key: e.key, attrs: e.attrs, events, children }
            }
        }
    }

    fn diff(&mut self, old: Mounted, new: Node, out: &mut Vec<Patch>) -> Mounted {
        match (old, new) {
            (Mounted::Text { id, text }, Node::Text(new_text)) => {
                if text != new_text {
                    out.push(Patch::SetText { id, text: new_text.clone() });
                }
                Mounted::Text { id, text: new_text }
            }
            (
                Mounted::Element { id, tag, key, attrs, events, children },
                Node::Element(e),
            ) if tag == e.tag && key == e.key => {
                // Atribut
                for (name, value) in &e.attrs {
                    let same = attrs.iter().any(|(n, v)| n == name && v == value);
                    if !same {
                        out.push(Patch::SetAttr { id, name: name.clone(), value: value.clone() });
                    }
                }
                for (name, _) in &attrs {
                    if !e.attrs.iter().any(|(n, _)| n == name) {
                        out.push(Patch::RemoveAttr { id, name: name.clone() });
                    }
                }
                // Event: closure baru selalu menggantikan yang lama.
                let mut new_events = Vec::new();
                for (name, h) in e.listeners {
                    if !new_events.contains(&name) {
                        if !events.contains(&name) {
                            out.push(Patch::Listen { id, event: name.clone() });
                        }
                        new_events.push(name.clone());
                    }
                    self.handlers.insert((id, name), h);
                }
                for name in events {
                    if !new_events.contains(&name) {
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
                let m = self.create(new, out);
                out.push(Patch::Replace { old: old.id(), new: m.id() });
                m
            }
        }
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
            && old.iter().all(|m| m.key().is_some());

        if !keyed {
            // Diff berdasarkan posisi.
            let mut result = Vec::with_capacity(new.len());
            let mut old_iter = old.into_iter();
            for n in new {
                match old_iter.next() {
                    Some(o) => result.push(self.diff(o, n, out)),
                    None => {
                        let m = self.create(n, out);
                        out.push(Patch::Append { parent, child: m.id() });
                        result.push(m);
                    }
                }
            }
            for o in old_iter {
                out.push(Patch::Remove { id: o.id() });
            }
            return result;
        }

        // Diff berdasarkan key: elemen dengan key sama dipakai ulang dan dipindah.
        let old_order: Vec<NodeId> = old.iter().map(Mounted::id).collect();
        let mut by_key: HashMap<String, Mounted> = old
            .into_iter()
            .map(|m| (m.key().unwrap().to_string(), m))
            .collect();
        let mut result = Vec::with_capacity(new.len());
        let mut fresh = Vec::new();
        for n in new {
            let k = node_key(&n).unwrap().to_string();
            match by_key.remove(&k) {
                Some(o) => result.push(self.diff(o, n, out)),
                None => {
                    let m = self.create(n, out);
                    fresh.push(m.id());
                    result.push(m);
                }
            }
        }
        for (_, o) in by_key {
            out.push(Patch::Remove { id: o.id() });
        }
        // Jika urutan elemen lama yang tersisa berubah, susun ulang semuanya;
        // jika tidak, cukup tambahkan elemen baru di tempatnya.
        let kept: Vec<NodeId> = result.iter().map(Mounted::id).filter(|id| !fresh.contains(id)).collect();
        let kept_in_old_order: Vec<NodeId> =
            old_order.into_iter().filter(|id| kept.contains(id)).collect();
        let appended_only = kept == kept_in_old_order
            && result.iter().skip(kept.len()).all(|m| fresh.contains(&m.id()));
        for m in &result {
            if !appended_only || fresh.contains(&m.id()) {
                out.push(Patch::Append { parent, child: m.id() });
            }
        }
        result
    }
}
