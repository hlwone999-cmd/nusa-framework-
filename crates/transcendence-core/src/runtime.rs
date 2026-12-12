//! Runtime: menjalankan fungsi render, membandingkan (diff) pohon lama dan baru,
//! lalu menghasilkan daftar [`Patch`] yang diterapkan oleh renderer platform.
//!
//! Runtime tidak tahu apa pun tentang browser, desktop, atau mobile. Itulah
//! yang membuat satu kode aplikasi bisa berjalan di semua platform.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::node::{ComponentSpec, Event, Handler, Node};
use crate::reactive::{self, untrack, with_owner, Kind, Observer, Owner, RuntimeCtx};
use crate::resource::ResourcePolicy;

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
    /// Sisipkan (atau pindahkan) `child` ke `parent` tepat sebelum `before`,
    /// yang harus sudah menjadi anak `parent`. Protokol v2 (ADR-011).
    InsertBefore {
        parent: NodeId,
        child: NodeId,
        before: NodeId,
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
    /// Ubah route (router). `replace`: ganti entri riwayat saat ini alih-alih
    /// menambah entri baru.
    Navigate {
        path: String,
        replace: bool,
    },
    /// Pindah di riwayat route (`-1` = back, `1` = forward).
    Go {
        delta: i32,
    },
    /// Jalankan JavaScript dan kirim hasilnya kembali (lihat [`crate::js`]).
    Eval {
        id: u32,
        code: String,
    },
}

thread_local! {
    /// Instance akar semua runtime di thread ini (untuk [`crate::mark_dirty`]).
    static ROOTS: RefCell<Vec<Weak<Instance>>> = const { RefCell::new(Vec::new()) };
}

/// Konteks semua runtime hidup di thread ini.
pub(crate) fn live_contexts() -> Vec<Rc<RuntimeCtx>> {
    ROOTS.with(|r| {
        let mut r = r.borrow_mut();
        r.retain(|w| w.upgrade().is_some_and(|i| !i.owner.is_disposed()));
        r.iter()
            .filter_map(|w| w.upgrade()?.owner.ctx.clone())
            .collect()
    })
}

pub(crate) fn mark_all_roots_dirty() {
    ROOTS.with(|r| {
        let mut r = r.borrow_mut();
        r.retain(|w| w.strong_count() > 0);
        for i in r.iter().filter_map(Weak::upgrade) {
            i.observer.mark_dirty();
        }
    });
}

/// Instance komponen yang terpasang (termasuk akar runtime).
pub(crate) struct Instance {
    kind: TypeId,
    key: Option<String>,
    depth: u32,
    owner: Rc<Owner>,
    /// Owner untuk satu kali render (effect/computed yang dibuat di render).
    render_owner: RefCell<Option<Rc<Owner>>>,
    observer: Rc<Observer>,
    render: RefCell<Box<dyn FnMut() -> Node>>,
    props: Box<dyn Any>,
    mounted: RefCell<Option<Mounted>>,
}

fn make_instance(
    ctx: &Rc<RuntimeCtx>,
    kind: TypeId,
    key: Option<String>,
    depth: u32,
    owner: Rc<Owner>,
    render: Box<dyn FnMut() -> Node>,
    props: Box<dyn Any>,
) -> Rc<Instance> {
    Rc::new_cyclic(|weak: &Weak<Instance>| {
        let me: Weak<dyn Any> = weak.clone();
        let ctx = Rc::downgrade(ctx);
        let on_dirty = move || {
            if let Some(c) = ctx.upgrade() {
                c.dirty.borrow_mut().push(me.clone());
            }
        };
        Instance {
            kind,
            key,
            depth,
            observer: Observer::new(Kind::Render(Box::new(on_dirty)), Some(owner.clone())),
            owner,
            render_owner: RefCell::new(None),
            render: RefCell::new(render),
            props,
            mounted: RefCell::new(None),
        }
    })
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
    Component {
        inst: Rc<Instance>,
    },
}

impl Mounted {
    fn id(&self) -> NodeId {
        match self {
            Mounted::Element { id, .. } | Mounted::Text { id, .. } => *id,
            Mounted::Memo { inner, .. } => inner.id(),
            Mounted::Component { inst } => inst.mounted.borrow().as_ref().map_or(0, Mounted::id),
        }
    }
    fn key(&self) -> Option<&str> {
        match self {
            Mounted::Element { key, .. } | Mounted::Memo { key, .. } => key.as_deref(),
            Mounted::Component { inst } => inst.key.as_deref(),
            Mounted::Text { .. } => None,
        }
    }
}

fn node_key(n: &Node) -> Option<&str> {
    match n {
        Node::Element(e) => e.key.as_deref(),
        Node::Memo(m) => m.key.as_deref(),
        Node::Component(c) => c.key.as_deref(),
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
/// Runtime adalah komponen akar: fungsi render akar dan setiap
/// [`component`](crate::component) hanya dijalankan ulang bila sinyal yang
/// dibacanya berubah (ADR-011). Setiap runtime punya route, antrean perintah,
/// dan owner scope sendiri; task/interval/effect yang dibuat di dalamnya
/// dibatalkan saat runtime di-dispose atau di-drop.
pub struct Runtime {
    root: Rc<Instance>,
    ctx: Rc<RuntimeCtx>,
    handlers: HashMap<(NodeId, String), (Handler, Weak<Owner>)>,
    next_id: NodeId,
    /// ID yang bisa dipakai ulang (dilepas di batch sebelumnya).
    free_ids: Vec<NodeId>,
    /// ID yang dilepas di batch ini; baru bebas setelah batch dikirim (ADR-003).
    released_ids: Vec<NodeId>,
    /// Node yang anak-anaknya terakhir di-diff dengan key unik.
    unique_keyed: FastSet<NodeId>,
    /// Instance yang sedang dirender (induk bagi komponen dan handler baru).
    cur_inst: Option<Rc<Instance>>,
    mounted: bool,
    disposed: bool,
    /// Jumlah render komponen sejak dibuat (untuk diagnosis/tes).
    renders: u64,
    resource_policy: ResourcePolicy,
}

impl Runtime {
    /// Runtime dengan fungsi render akar. Fungsi ini dijalankan ulang bila
    /// sinyal yang dibacanya berubah.
    pub fn new(render: impl FnMut() -> Node + 'static) -> Self {
        Self::with_setup(move || render)
    }

    /// Jalankan `setup` di dalam owner scope runtime baru, lalu pakai fungsi
    /// render yang dikembalikannya. Effect, task, interval, dan `on_cleanup`
    /// yang dibuat di `setup` dimiliki runtime ini.
    pub fn with_setup<R>(setup: impl FnOnce() -> R) -> Self
    where
        R: FnMut() -> Node + 'static,
    {
        let ctx = RuntimeCtx::new();
        let owner = Owner::detached(None, true, Some(ctx.clone()));
        let render = with_owner(Some(owner.clone()), || untrack(setup));
        let root = make_instance(
            &ctx,
            TypeId::of::<R>(),
            None,
            0,
            owner,
            Box::new(render),
            Box::new(()),
        );
        ROOTS.with(|r| r.borrow_mut().push(Rc::downgrade(&root)));
        Runtime {
            root,
            ctx,
            handlers: HashMap::new(),
            next_id: 1,
            free_ids: Vec::new(),
            released_ids: Vec::new(),
            unique_keyed: FastSet::default(),
            cur_inst: None,
            mounted: false,
            disposed: false,
            renders: 0,
            resource_policy: ResourcePolicy::default(),
        }
    }

    /// Tetapkan kebijakan resource untuk render/diff berikutnya.
    pub fn with_resource_policy(mut self, policy: ResourcePolicy) -> Self {
        self.resource_policy = policy;
        self
    }

    /// Render pertama: menghasilkan patch untuk membangun seluruh UI di root (id 0).
    pub fn mount(&mut self) -> Vec<Patch> {
        let mut patches = Vec::new();
        if self.disposed {
            return patches;
        }
        if self.mounted {
            return self.update_if_dirty();
        }
        self.mounted = true;
        self.ctx.dirty.borrow_mut().clear();
        let root = self.root.clone();
        reactive::batch(|| self.render_instance(&root, &mut patches));
        patches.push(Patch::Append {
            parent: 0,
            child: root.mounted.borrow().as_ref().map_or(0, Mounted::id),
        });
        // Perubahan sinyal di tengah render pertama ikut dikirim sekarang;
        // hook on_mount menunggu patch ini diterapkan (`after_apply`).
        let mut more = self.render_dirty();
        patches.append(&mut more);
        patches
    }

    /// Teruskan event dari platform ke handler, lalu kembalikan patch
    /// jika state berubah.
    pub fn dispatch(&mut self, id: NodeId, event: Event) -> Vec<Patch> {
        // Entri eval yang lewat batas waktu digagalkan pada tiap siklus
        // (KB-05/R7) supaya pemanggil tidak menggantung selamanya.
        crate::js::sweep_all();
        if id == 0 {
            match event.name.as_str() {
                "route" => crate::router::set_in(&self.ctx, &event.value),
                "eval" => {
                    // Bila id tidak ada di registry runtime ini (eval tanpa
                    // owner), konteks bawaan thread mencoba menyerahkannya —
                    // semantik yang sama dengan outbox perintah.
                    crate::js::resolve_for(&mut self.ctx.js_eval.borrow_mut(), &event.value)
                }
                _ => {}
            }
        } else if let Some((h, owner)) = self.handlers.get(&(id, event.name.clone())).cloned() {
            let owner = owner.upgrade();
            if !owner.as_ref().is_some_and(|o| o.is_disposed()) {
                reactive::batch(|| with_owner(owner, || untrack(|| h(event))));
            }
        }
        self.update_if_dirty()
    }

    /// Render ulang komponen yang sinyalnya berubah (mis. dari event, timer,
    /// atau task async), dan kirim perintah yang tertunda.
    pub fn update_if_dirty(&mut self) -> Vec<Patch> {
        crate::js::sweep_all(); // KB-05/R7: gagalkan eval yang lewat batas waktu
        if self.disposed {
            return Vec::new();
        }
        // Hook on_mount dari batch sebelumnya (bila renderer tidak memanggil
        // `after_apply`).
        reactive::run_mount_hooks(&self.ctx);
        self.render_dirty()
    }

    /// Seperti [`update_if_dirty`](Runtime::update_if_dirty) tetapi tanpa
    /// menjalankan hook `on_mount`: untuk renderer yang targetnya belum siap
    /// (webview native sebelum event `ready`).
    pub fn update_before_ready(&mut self) -> Vec<Patch> {
        if self.disposed {
            return Vec::new();
        }
        self.render_dirty()
    }

    fn render_dirty(&mut self) -> Vec<Patch> {
        let mut out = Vec::new();
        if !self.mounted || self.disposed {
            return self.flush(out);
        }
        let mut rounds = 0;
        loop {
            let dirty = std::mem::take(&mut *self.ctx.dirty.borrow_mut());
            if dirty.is_empty() {
                break;
            }
            rounds += 1;
            if rounds > 100 {
                crate::diag::error(
                    "render terus memicu dirinya sendiri (>100 putaran); dihentikan. \
                     Periksa render yang mengubah sinyal yang dibacanya.",
                );
                break;
            }
            let mut insts: Vec<Rc<Instance>> = dirty
                .iter()
                .filter_map(|w| w.upgrade()?.downcast::<Instance>().ok())
                .collect();
            insts.sort_by_key(|i| i.depth);
            insts.dedup_by(|a, b| Rc::ptr_eq(a, b));
            for inst in insts {
                let live = !inst.owner.is_disposed() && inst.mounted.borrow().is_some();
                if live && inst.observer.needs_update() {
                    // Effect yang terpicu selama render dijalankan setelah diff.
                    reactive::batch(|| self.render_instance(&inst, &mut out));
                }
            }
        }
        self.flush(out)
    }

    /// Paksa render ulang akar (dan diff seluruh pohon).
    pub fn rerender(&mut self) -> Vec<Patch> {
        if !self.mounted {
            return self.mount();
        }
        self.root.observer.mark_dirty();
        self.update_if_dirty()
    }

    /// Dipanggil renderer setelah patch diterapkan: menjalankan hook
    /// [`on_mount`](crate::on_mount) yang menunggu.
    pub fn after_apply(&mut self) {
        reactive::run_mount_hooks(&self.ctx);
    }

    /// Lepas seluruh aplikasi: jalankan cleanup semua komponen, hentikan
    /// effect, batalkan task dan interval milik runtime ini. Tidak
    /// menghasilkan patch (DOM dibersihkan oleh renderer). Aman dipanggil
    /// berkali-kali; juga dipanggil saat `Runtime` di-drop.
    pub fn dispose(&mut self) {
        if self.disposed {
            return;
        }
        self.disposed = true;
        let root = self.root.clone();
        self.unmount_instance(&root);
        self.ctx.mount_queue.borrow_mut().clear();
        self.ctx.dirty.borrow_mut().clear();
        // KB-05/R7: balasan eval yang menunggu dibatalkan — drop Sender membuat
        // pemanggil mendapat Err("permintaan JavaScript dibatalkan"), bukan
        // menggantung selamanya. Reload (R14) memanggil dispose ini.
        self.ctx.js_eval.borrow_mut().clear();
        self.handlers.clear();
    }

    /// Ambil balasan `js::eval` yang menunggu (dipakai Driver untuk
    /// menggagalkan permintaan yang ditolak decoder — KB-05/R7).
    pub(crate) fn js_eval_take(
        &mut self,
        id: u32,
    ) -> Option<crate::task::Sender<Result<String, String>>> {
        self.ctx.js_eval.borrow_mut().take(id)
    }

    /// Jumlah balasan `js::eval` yang menunggu (untuk tes).
    #[cfg(test)]
    pub(crate) fn js_eval_len(&self) -> usize {
        self.ctx.js_eval.borrow().len()
    }

    /// Apakah ada komponen kotor, perintah, atau hook `on_mount` yang menunggu
    /// (renderer memakainya untuk memutuskan perlu `update_if_dirty` lagi).
    pub fn has_pending_work(&self) -> bool {
        !self.disposed
            && (!self.ctx.dirty.borrow().is_empty()
                || !self.ctx.outbox.borrow().is_empty()
                || !self.ctx.mount_queue.borrow().is_empty())
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed
    }

    /// Jumlah handler event yang terdaftar (untuk diagnosis/tes).
    pub fn handler_count(&self) -> usize {
        self.handlers.len()
    }

    /// Jumlah eksekusi render komponen (akar dan anak) sejak runtime dibuat
    /// (untuk diagnosis/tes).
    pub fn render_count(&self) -> u64 {
        self.renders
    }

    /// Path route runtime ini.
    pub fn route(&self) -> String {
        self.ctx.route.get_untracked()
    }

    fn flush(&mut self, mut patches: Vec<Patch>) -> Vec<Patch> {
        patches.append(&mut self.ctx.outbox.borrow_mut());
        let shared = reactive::default_ctx();
        if !Rc::ptr_eq(&shared, &self.ctx) {
            patches.append(&mut shared.outbox.borrow_mut());
        }
        // Batch ini selesai: ID yang dilepas di dalamnya boleh dipakai lagi.
        self.free_ids.append(&mut self.released_ids);
        patches
    }

    /// Buat instance komponen anak dari instance yang sedang dirender.
    fn instantiate(
        &mut self,
        spec: &Rc<dyn ComponentSpec>,
        key: Option<String>,
    ) -> Option<Rc<Instance>> {
        let parent = self.cur_inst.as_ref().map(|i| i.owner.clone());
        let depth = self.cur_inst.as_ref().map_or(1, |i| i.depth + 1);
        let owner = Owner::detached(parent.as_ref(), true, Some(self.ctx.clone()));
        let Some((render, props)) = with_owner(Some(owner.clone()), || untrack(|| spec.setup()))
        else {
            crate::diag::error(
                "node komponen yang sama dipasang dua kali; buat node baru dengan `component(..)` \
                 di setiap render",
            );
            owner.dispose();
            return None;
        };
        Some(make_instance(
            &self.ctx,
            spec.kind(),
            key,
            depth,
            owner,
            render,
            props,
        ))
    }

    /// Jalankan render instance dan diff hasilnya dengan subtree lamanya.
    fn render_instance(&mut self, inst: &Rc<Instance>, out: &mut Vec<Patch>) {
        self.renders += 1;
        if let Some(o) = inst.render_owner.borrow_mut().take() {
            o.dispose();
        }
        let render_owner = Owner::new(Some(&inst.owner), false);
        *inst.render_owner.borrow_mut() = Some(render_owner.clone());
        let old = inst.mounted.borrow_mut().take();
        let prev = self.cur_inst.replace(inst.clone());
        let mounted = inst.observer.run_tracked(|| {
            with_owner(Some(render_owner), || {
                let tree = {
                    let mut render = inst.render.borrow_mut();
                    render()
                };
                match old {
                    Some(o) => self.diff(o, tree, out),
                    None => self.create(tree, out),
                }
            })
        });
        self.cur_inst = prev;
        *inst.mounted.borrow_mut() = Some(mounted);
    }

    /// Lepas instance: subtree dulu (anak sebelum induk), lalu owner-nya.
    fn unmount_instance(&mut self, inst: &Rc<Instance>) {
        let mounted = inst.mounted.borrow_mut().take();
        if let Some(m) = mounted {
            self.forget(&m);
        }
        if let Some(o) = inst.render_owner.borrow_mut().take() {
            o.dispose();
        }
        inst.observer.dispose();
        inst.owner.dispose();
    }

    fn current_owner_weak(&self) -> Weak<Owner> {
        self.cur_inst
            .as_ref()
            .map_or_else(Weak::new, |i| Rc::downgrade(&i.owner))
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
            Mounted::Component { inst } => {
                let inst = inst.clone();
                self.unmount_instance(&inst);
            }
        }
    }

    fn create(&mut self, mut node: Node, out: &mut Vec<Patch>) -> Mounted {
        if let Node::Element(e) = &mut node {
            crate::policy::sanitize_with(e, &self.resource_policy);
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
            Node::Component(c) => match self.instantiate(&c.spec, c.key.clone()) {
                Some(inst) => {
                    self.render_instance(&inst, out);
                    Mounted::Component { inst }
                }
                None => self.create(Node::Text(String::new()), out),
            },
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
                let owner = self.current_owner_weak();
                for (name, h) in e.listeners {
                    if !events.contains(&name) {
                        out.push(Patch::Listen {
                            id,
                            event: name.clone(),
                        });
                        events.push(name.clone());
                    }
                    self.handlers.insert((id, name), (h, owner.clone()));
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
            crate::policy::sanitize_with(e, &self.resource_policy);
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
            (Mounted::Component { inst }, Node::Component(c))
                if inst.kind == c.spec.kind() && inst.key == c.key =>
            {
                c.spec.update(&*inst.props);
                if inst.observer.needs_update() {
                    self.render_instance(&inst, out);
                }
                Mounted::Component { inst }
            }
            (
                Mounted::Memo { inner, .. },
                new @ (Node::Element(_) | Node::Text(_) | Node::Component(_)),
            ) => self.diff(*inner, new, out),
            (
                old @ (Mounted::Element { .. } | Mounted::Text { .. } | Mounted::Component { .. }),
                Node::Memo(m),
            ) => {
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
                let owner = self.current_owner_weak();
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
                    self.handlers.insert((id, name), (h, owner.clone()));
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
                let old_id = old.id();
                self.forget(&old);
                let m = self.create(new, out);
                out.push(Patch::Replace {
                    old: old_id,
                    new: m.id(),
                });
                m
            }
        }
    }

    fn remove(&mut self, m: Mounted, out: &mut Vec<Patch>) {
        let id = m.id();
        self.forget(&m);
        out.push(Patch::Remove { id });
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

        // Awalan dan akhiran yang key-nya sama di posisi yang sama dicocokkan
        // dengan perbandingan linear (tanpa peta key) dan di-diff di tempat;
        // elemennya tidak pernah dipindah. Akhiran dibatasi agar tidak
        // tumpang-tindih dengan awalan. Catatan: pemeriksaan keunikan key di
        // `keys_unique` (sebelum titik ini) tetap meng-hash semua key baru,
        // kecuali bila daftar key identik atau hanya bertambah di akhir.
        //
        // Urutan patch: diff awalan, diff akhiran, lalu bagian tengah
        // (`diff_keyed`: diff/buat, hapus, lalu penempatan).
        let mut old = old;
        let mut new = new;
        let prefix = old
            .iter()
            .zip(new.iter())
            .take_while(|(o, n)| o.key() == node_key(n))
            .count();
        let max_suffix = old.len().min(new.len()) - prefix;
        let suffix = old
            .iter()
            .rev()
            .zip(new.iter().rev())
            .take(max_suffix)
            .take_while(|(o, n)| o.key() == node_key(n))
            .count();
        let old_suffix = old.split_off(old.len() - suffix);
        let new_suffix = new.split_off(new.len() - suffix);
        let old_mid = old.split_off(prefix);
        let new_mid = new.split_off(prefix);

        let mut result: Vec<Mounted> = Vec::with_capacity(prefix + new_mid.len() + suffix);
        for (o, n) in old.into_iter().zip(new) {
            result.push(self.diff(o, n, out));
        }
        let suffix_result: Vec<Mounted> = old_suffix
            .into_iter()
            .zip(new_suffix)
            .map(|(o, n)| self.diff(o, n, out))
            .collect();
        // Titik sisip bagian tengah: elemen pertama akhiran (id setelah diff,
        // karena diff bisa mengganti node), atau akhir parent.
        let anchor = suffix_result.first().map(Mounted::id);
        let mid = self.diff_keyed(parent, old_mid, new_mid, anchor, out);
        result.extend(mid);
        result.extend(suffix_result);
        result
    }

    /// `child` ke posisi sebelum `before`, atau ke akhir bila `None`.
    fn place(parent: NodeId, child: NodeId, before: Option<NodeId>, out: &mut Vec<Patch>) {
        out.push(match before {
            Some(before) => Patch::InsertBefore {
                parent,
                child,
                before,
            },
            None => Patch::Append { parent, child },
        });
    }

    /// Diff bagian tengah daftar berkey. Elemen dengan key sama dipakai
    /// ulang; hanya elemen di luar *longest increasing subsequence* (urutan
    /// lama yang dipertahankan) yang dipindah, lewat `InsertBefore`.
    fn diff_keyed(
        &mut self,
        parent: NodeId,
        old: Vec<Mounted>,
        new: Vec<Node>,
        anchor: Option<NodeId>,
        out: &mut Vec<Patch>,
    ) -> Vec<Mounted> {
        if old.is_empty() {
            let mut result = Vec::with_capacity(new.len());
            for n in new {
                let m = self.create(n, out);
                Self::place(parent, m.id(), anchor, out);
                result.push(m);
            }
            return result;
        }
        if new.is_empty() {
            for o in old {
                self.remove(o, out);
            }
            return Vec::new();
        }

        let mut by_key: FastMap<String, (usize, Mounted)> = old
            .into_iter()
            .enumerate()
            .map(|(i, m)| (m.key().unwrap().to_string(), (i, m)))
            .collect();
        let mut result = Vec::with_capacity(new.len());
        // Indeks lama untuk tiap elemen baru; `usize::MAX` = elemen baru.
        let mut sources = Vec::with_capacity(new.len());
        for n in new {
            match by_key.remove(node_key(&n).unwrap()) {
                Some((i, o)) => {
                    result.push(self.diff(o, n, out));
                    sources.push(i);
                }
                None => {
                    result.push(self.create(n, out));
                    sources.push(usize::MAX);
                }
            }
        }
        for (_, (_, o)) in by_key {
            self.remove(o, out);
        }

        let stay = lis_mask(&sources);
        // Dari belakang: setiap elemen ditempatkan sebelum elemen sesudahnya
        // yang posisinya sudah final.
        let mut next = anchor;
        for (i, m) in result.iter().enumerate().rev() {
            let id = m.id();
            if !stay[i] {
                Self::place(parent, id, next, out);
            }
            next = Some(id);
        }
        result
    }
}

/// Tandai elemen yang termasuk salah satu *longest increasing subsequence*
/// dari `seq` (nilai `usize::MAX` diabaikan). O(n log n).
pub(crate) fn lis_mask(seq: &[usize]) -> Vec<bool> {
    let mut tails: Vec<usize> = Vec::new(); // indeks ke seq
    let mut prev = vec![usize::MAX; seq.len()];
    for (i, &v) in seq.iter().enumerate() {
        if v == usize::MAX {
            continue;
        }
        let pos = tails.partition_point(|&t| seq[t] < v);
        if pos > 0 {
            prev[i] = tails[pos - 1];
        }
        if pos == tails.len() {
            tails.push(i);
        } else {
            tails[pos] = i;
        }
    }
    let mut mask = vec![false; seq.len()];
    let mut cur = tails.last().copied();
    while let Some(i) = cur {
        mask[i] = true;
        cur = (prev[i] != usize::MAX).then_some(prev[i]);
    }
    mask
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.dispose();
    }
}
