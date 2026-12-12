//! Inti reaktivitas granular (ADR-011): sumber ([`Signal`],
//! [`Computed`]), observer (render komponen, `computed`, `effect`), dan owner
//! scope yang mengikat sumber daya ke umur komponen/runtime.
//!
//! Algoritma: *push dirty, pull recompute*. Mengubah sinyal menandai observer
//! langsung sebagai `Dirty` dan observer tidak langsung (lewat computed) sebagai
//! `Check`. Observer `Check` baru dijalankan ulang bila salah satu computed yang
//! dibacanya benar-benar berubah nilai (equality cutoff).

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};

use crate::runtime::Patch;
use crate::signal::Signal;
use crate::task::TaskHandle;
use crate::timer::IntervalHandle;

// ---------------------------------------------------------------------------
// Sumber
// ---------------------------------------------------------------------------

/// Sesuatu yang bisa dibaca dan diamati: inti dari `Signal` dan `Computed`.
pub(crate) struct Source {
    version: Cell<u64>,
    subs: RefCell<Vec<Weak<Observer>>>,
    /// Untuk computed: observer yang menghitung nilai sumber ini.
    producer: RefCell<Option<Weak<Observer>>>,
    /// ID run observer terakhir yang sudah mencatat sumber ini (deduplikasi O(1)).
    last_run: Cell<u64>,
}

impl Source {
    pub(crate) fn new() -> Rc<Source> {
        Rc::new(Source {
            version: Cell::new(0),
            subs: RefCell::new(Vec::new()),
            producer: RefCell::new(None),
            last_run: Cell::new(0),
        })
    }

    /// Catat bahwa observer yang sedang berjalan membaca sumber ini.
    pub(crate) fn track(self: &Rc<Self>) {
        CTX.with(|c| {
            let Some(obs) = c.observer.borrow().clone() else {
                return;
            };
            let run = obs.run_id.get();
            if self.last_run.get() == run {
                return;
            }
            self.last_run.set(run);
            obs.sources
                .borrow_mut()
                .push((self.clone(), self.version.get()));
            // Sumber yang sudah berlangganan di run sebelumnya tidak perlu
            // didaftarkan ulang (menghindari biaya O(subscriber) per run).
            if !obs.prev.borrow().contains(self) {
                self.subs.borrow_mut().push(Rc::downgrade(&obs));
            }
        });
    }

    /// Nilai berubah: naikkan versi dan tandai pengamat.
    pub(crate) fn notify(&self) {
        self.version.set(self.version.get().wrapping_add(1));
        self.mark_subs(State::Dirty);
        flush_if_idle();
    }

    fn mark_subs(&self, state: State) {
        let subs: Vec<Rc<Observer>> = {
            let mut s = self.subs.borrow_mut();
            s.retain(|w| w.strong_count() > 0);
            s.iter().filter_map(Weak::upgrade).collect()
        };
        for o in subs {
            o.mark(state);
        }
    }

    fn unsubscribe(&self, obs: *const Observer) {
        self.subs
            .borrow_mut()
            .retain(|w| w.strong_count() > 0 && w.as_ptr() != obs);
    }

    pub(crate) fn subscriber_count(&self) -> usize {
        self.subs
            .borrow()
            .iter()
            .filter(|w| w.strong_count() > 0)
            .count()
    }
}

// ---------------------------------------------------------------------------
// Observer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum State {
    Clean,
    /// Salah satu computed yang dibaca *mungkin* berubah.
    Check,
    Dirty,
}

pub(crate) enum Kind {
    Effect,
    Computed(Rc<Source>),
    /// Render komponen; fungsi dipanggil ketika observer menjadi kotor.
    Render(Box<dyn Fn()>),
}

pub(crate) struct Observer {
    state: Cell<State>,
    kind: Kind,
    sources: RefCell<Vec<(Rc<Source>, u64)>>,
    /// Sumber dari run sebelumnya, selama run berjalan.
    prev: RefCell<SourceSet>,
    run_id: Cell<u64>,
    /// Untuk effect/computed: fungsi yang dijalankan ulang.
    exec: RefCell<Option<Box<dyn FnMut()>>>,
    /// Owner tempat observer dibuat (konteks saat dijalankan ulang).
    owner: Option<Rc<Owner>>,
    /// Owner sekali-pakai untuk satu run effect (`on_cleanup` di dalam effect).
    run_owner: RefCell<Option<Rc<Owner>>>,
    disposed: Cell<bool>,
    running: Cell<bool>,
}

impl Observer {
    pub(crate) fn new(kind: Kind, owner: Option<Rc<Owner>>) -> Rc<Observer> {
        Rc::new(Observer {
            state: Cell::new(State::Dirty),
            kind,
            sources: RefCell::new(Vec::new()),
            prev: RefCell::new(SourceSet::default()),
            run_id: Cell::new(0),
            exec: RefCell::new(None),
            owner,
            run_owner: RefCell::new(None),
            disposed: Cell::new(false),
            running: Cell::new(false),
        })
    }

    fn mark(self: &Rc<Self>, state: State) {
        if self.disposed.get() {
            return;
        }
        let prev = self.state.get();
        if prev >= state {
            return;
        }
        self.state.set(state);
        if prev != State::Clean {
            return; // sudah dijadwalkan/dipropagasi
        }
        match &self.kind {
            Kind::Computed(out) => out.mark_subs(State::Check),
            Kind::Effect => CTX.with(|c| c.queue.borrow_mut().push(self.clone())),
            Kind::Render(on_dirty) => on_dirty(),
        }
    }

    pub(crate) fn mark_dirty(self: &Rc<Self>) {
        self.mark(State::Dirty);
    }

    /// Apakah observer perlu dijalankan ulang. Untuk `Check`, segarkan computed
    /// yang dibaca dan bandingkan versinya.
    pub(crate) fn needs_update(&self) -> bool {
        if self.disposed.get() {
            return false;
        }
        match self.state.get() {
            State::Clean => false,
            State::Dirty => true,
            State::Check => {
                let sources = self.sources.borrow().clone();
                for (src, ver) in sources {
                    let producer = src.producer.borrow().as_ref().and_then(Weak::upgrade);
                    if let Some(p) = producer {
                        p.refresh();
                    }
                    if src.version.get() != ver {
                        return true;
                    }
                }
                self.state.set(State::Clean);
                false
            }
        }
    }

    /// Jalankan ulang effect/computed bila perlu.
    fn refresh(self: &Rc<Self>) {
        if self.needs_update() {
            self.run_exec();
        }
    }

    fn clear_sources(&self) {
        let me = self as *const Observer;
        for (src, _) in self.sources.borrow_mut().drain(..) {
            src.unsubscribe(me);
        }
    }

    /// Jalankan `f` dengan observer ini sebagai pelacak dependensi. Sumber
    /// yang tidak dibaca lagi dilepas setelah `f` selesai.
    pub(crate) fn run_tracked<R>(self: &Rc<Self>, f: impl FnOnce() -> R) -> R {
        let old = std::mem::take(&mut *self.sources.borrow_mut());
        *self.prev.borrow_mut() = SourceSet::new(old);
        struct Finish<'a>(&'a Observer);
        impl Drop for Finish<'_> {
            fn drop(&mut self) {
                let prev = std::mem::take(&mut *self.0.prev.borrow_mut());
                let now = SourceSet::new(self.0.sources.borrow().clone());
                let me = self.0 as *const Observer;
                for (src, _) in prev.list {
                    if !now.contains(&src) {
                        src.unsubscribe(me);
                    }
                }
            }
        }
        let _finish = Finish(self);
        self.state.set(State::Clean);
        let id = CTX.with(|c| {
            let id = c.next_run.get() + 1;
            c.next_run.set(id);
            id
        });
        self.run_id.set(id);
        let prev = CTX.with(|c| c.observer.replace(Some(self.clone())));
        struct Restore(Option<Rc<Observer>>);
        impl Drop for Restore {
            fn drop(&mut self) {
                let p = self.0.take();
                CTX.with(|c| *c.observer.borrow_mut() = p);
            }
        }
        let _r = Restore(prev);
        f()
    }

    fn run_exec(self: &Rc<Self>) {
        if self.disposed.get() || self.running.replace(true) {
            return;
        }
        // Effect: bersihkan run sebelumnya (on_cleanup di dalam effect).
        let run_owner = if matches!(self.kind, Kind::Effect) {
            if let Some(o) = self.run_owner.borrow_mut().take() {
                o.dispose();
            }
            let o = Owner::new(self.owner.as_ref(), false);
            *self.run_owner.borrow_mut() = Some(o.clone());
            Some(o)
        } else {
            self.owner.clone()
        };
        let exec = self.exec.borrow_mut().take();
        if let Some(mut f) = exec {
            let me = self.clone();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                with_owner(run_owner, || me.run_tracked(&mut f))
            }));
            if self.exec.borrow().is_none() && !self.disposed.get() {
                *self.exec.borrow_mut() = Some(f);
            }
            self.running.set(false);
            if let Err(p) = result {
                std::panic::resume_unwind(p);
            }
        } else {
            self.running.set(false);
        }
    }

    pub(crate) fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.clear_sources();
        // Computed yang belum pernah dihitung menyimpan fungsinya agar
        // `Computed::get` masih bisa menghasilkan nilai sekali (lihat
        // dokumentasi `Computed`). Selain itu fungsi dilepas sekarang.
        let never_ran = self.run_id.get() == 0;
        match &self.kind {
            Kind::Computed(out) => {
                out.subs.borrow_mut().clear();
                if !never_ran {
                    self.exec.borrow_mut().take();
                }
            }
            _ => {
                self.exec.borrow_mut().take();
            }
        }
        if let Some(o) = self.run_owner.borrow_mut().take() {
            o.dispose();
        }
    }
}

/// Daftar sumber dengan pencarian cepat untuk daftar besar.
#[derive(Default)]
pub(crate) struct SourceSet {
    list: Vec<(Rc<Source>, u64)>,
    index: Option<std::collections::HashSet<*const Source>>,
}

impl SourceSet {
    fn new(list: Vec<(Rc<Source>, u64)>) -> Self {
        let index = (list.len() > 16).then(|| list.iter().map(|(s, _)| Rc::as_ptr(s)).collect());
        SourceSet { list, index }
    }

    fn contains(&self, src: &Rc<Source>) -> bool {
        match &self.index {
            Some(i) => i.contains(&Rc::as_ptr(src)),
            None => self.list.iter().any(|(s, _)| Rc::ptr_eq(s, src)),
        }
    }
}

// ---------------------------------------------------------------------------
// Owner scope
// ---------------------------------------------------------------------------

type MountHook = (Rc<Owner>, Box<dyn FnOnce()>);

/// Konteks per runtime: route, antrean perintah non-DOM, dan daftar komponen
/// yang perlu dirender ulang.
pub(crate) struct RuntimeCtx {
    pub(crate) route: Signal<String>,
    pub(crate) outbox: RefCell<Vec<Patch>>,
    pub(crate) dirty: RefCell<Vec<Weak<dyn Any>>>,
    /// Hook `on_mount` yang menunggu patch diterapkan.
    pub(crate) mount_queue: RefCell<Vec<MountHook>>,
    /// Balasan `js::eval` yang menunggu — milik runtime ini (KB-05/R7),
    /// bukan lagi per thread; dibersihkan saat runtime dispose.
    pub(crate) js_eval: RefCell<crate::js::EvalPending>,
}

impl RuntimeCtx {
    pub(crate) fn new() -> Rc<RuntimeCtx> {
        Rc::new(RuntimeCtx {
            route: Signal::new("/".into()),
            outbox: RefCell::new(Vec::new()),
            dirty: RefCell::new(Vec::new()),
            mount_queue: RefCell::new(Vec::new()),
            js_eval: RefCell::new(crate::js::EvalPending::default()),
        })
    }
}

/// Scope kepemilikan. Semua yang dibuat di dalamnya (effect, task, interval,
/// cleanup, owner anak) dibersihkan tepat sekali saat owner di-dispose.
pub(crate) struct Owner {
    parent: Option<Weak<Owner>>,
    pub(crate) component: bool,
    pub(crate) ctx: Option<Rc<RuntimeCtx>>,
    cleanups: RefCell<Vec<Box<dyn FnOnce()>>>,
    children: RefCell<Vec<Rc<Owner>>>,
    observers: RefCell<Vec<Rc<Observer>>>,
    /// Computed milik owner ini. `Weak`: umur computed tetap ditentukan
    /// handle-nya; owner hanya menghentikannya saat di-dispose.
    computeds: RefCell<Vec<Weak<Observer>>>,
    tasks: RefCell<Vec<TaskHandle>>,
    intervals: RefCell<Vec<IntervalHandle>>,
    disposed: Cell<bool>,
}

impl fmt::Debug for Owner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Owner")
            .field("component", &self.component)
            .field("disposed", &self.disposed.get())
            .finish()
    }
}

impl Owner {
    /// Owner baru. Bila `parent` diberikan, owner ini didaftarkan sebagai anak
    /// sehingga ikut di-dispose bersama induknya.
    pub(crate) fn new(parent: Option<&Rc<Owner>>, component: bool) -> Rc<Owner> {
        let o = Self::detached(parent, component, parent.and_then(|p| p.ctx.clone()));
        if let Some(p) = parent {
            let mut ch = p.children.borrow_mut();
            ch.retain(|c| !c.disposed.get());
            ch.push(o.clone());
        }
        o
    }

    /// Owner dengan induk logis (untuk konteks dan `on_unmount`) tetapi tanpa
    /// didaftarkan sebagai anak: umurnya diatur pemanggil (mis. instance
    /// komponen yang dilepas lewat diff).
    pub(crate) fn detached(
        parent: Option<&Rc<Owner>>,
        component: bool,
        ctx: Option<Rc<RuntimeCtx>>,
    ) -> Rc<Owner> {
        Rc::new(Owner {
            parent: parent.map(Rc::downgrade),
            component,
            ctx,
            cleanups: RefCell::new(Vec::new()),
            children: RefCell::new(Vec::new()),
            observers: RefCell::new(Vec::new()),
            computeds: RefCell::new(Vec::new()),
            tasks: RefCell::new(Vec::new()),
            intervals: RefCell::new(Vec::new()),
            disposed: Cell::new(false),
        })
    }

    pub(crate) fn is_disposed(&self) -> bool {
        self.disposed.get()
    }

    /// Owner komponen terdekat (diri sendiri atau leluhur).
    pub(crate) fn component_owner(self: &Rc<Self>) -> Rc<Owner> {
        let mut cur = self.clone();
        loop {
            if cur.component {
                return cur;
            }
            match cur.parent.as_ref().and_then(Weak::upgrade) {
                Some(p) => cur = p,
                None => return cur,
            }
        }
    }

    pub(crate) fn add_cleanup(&self, f: Box<dyn FnOnce()>) {
        if self.disposed.get() {
            f(); // sudah di-dispose: jalankan segera
        } else {
            self.cleanups.borrow_mut().push(f);
        }
    }

    pub(crate) fn add_task(&self, t: TaskHandle) {
        if self.disposed.get() {
            t.abort();
            return;
        }
        let mut ts = self.tasks.borrow_mut();
        ts.retain(|t| !t.is_finished());
        ts.push(t);
    }

    pub(crate) fn add_interval(&self, h: IntervalHandle) {
        if self.disposed.get() {
            h.cancel();
            return;
        }
        let mut is = self.intervals.borrow_mut();
        is.retain(|i| !i.is_cancelled());
        is.push(h);
    }

    /// Daftarkan computed. Bila owner sudah di-dispose, computed langsung
    /// dihentikan. Entri yang handle-nya sudah di-drop dibuang secara
    /// teramortisasi (saat panjang daftar berlipat dua).
    fn add_computed(&self, o: &Rc<Observer>) {
        if self.disposed.get() {
            o.dispose();
            return;
        }
        let mut cs = self.computeds.borrow_mut();
        if cs.len() >= 16 && cs.len().is_power_of_two() {
            cs.retain(|w| w.strong_count() > 0);
        }
        cs.push(Rc::downgrade(o));
    }

    fn add_observer(&self, o: Rc<Observer>) {
        let mut os = self.observers.borrow_mut();
        os.retain(|o| !o.disposed.get());
        os.push(o);
    }

    /// Bersihkan: owner anak (terbalik), observer, task, interval, lalu
    /// cleanup milik sendiri (urutan terbalik dari pendaftaran). Panic di satu
    /// cleanup dilaporkan dan tidak menghentikan cleanup lain.
    pub(crate) fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        let children = std::mem::take(&mut *self.children.borrow_mut());
        for c in children.iter().rev() {
            c.dispose();
        }
        for o in std::mem::take(&mut *self.observers.borrow_mut()) {
            o.dispose();
        }
        for c in std::mem::take(&mut *self.computeds.borrow_mut()) {
            if let Some(c) = c.upgrade() {
                c.dispose();
            }
        }
        for t in std::mem::take(&mut *self.tasks.borrow_mut()) {
            t.abort();
        }
        for i in std::mem::take(&mut *self.intervals.borrow_mut()) {
            i.cancel();
        }
        let cleanups = std::mem::take(&mut *self.cleanups.borrow_mut());
        for f in cleanups.into_iter().rev() {
            if let Err(p) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
                crate::diag::error(format!(
                    "cleanup panic: {}",
                    crate::task::panic_message(&*p)
                ));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Konteks thread
// ---------------------------------------------------------------------------

struct ThreadCtx {
    observer: RefCell<Option<Rc<Observer>>>,
    owner: RefCell<Option<Rc<Owner>>>,
    next_run: Cell<u64>,
    batch: Cell<u32>,
    flushing: Cell<bool>,
    queue: RefCell<Vec<Rc<Observer>>>,
    /// Effect yang dibuat di luar owner mana pun hidup selama thread.
    roots: RefCell<Vec<Rc<Observer>>>,
    default_ctx: Rc<RuntimeCtx>,
}

thread_local! {
    static CTX: ThreadCtx = ThreadCtx {
        observer: RefCell::new(None),
        owner: RefCell::new(None),
        next_run: Cell::new(0),
        batch: Cell::new(0),
        flushing: Cell::new(false),
        queue: RefCell::new(Vec::new()),
        roots: RefCell::new(Vec::new()),
        default_ctx: RuntimeCtx::new(),
    };
}

/// Owner yang sedang aktif.
pub(crate) fn current_owner() -> Option<Rc<Owner>> {
    CTX.with(|c| c.owner.borrow().clone())
}

/// Konteks runtime aktif, atau konteks bawaan thread bila di luar runtime.
pub(crate) fn current_ctx() -> Rc<RuntimeCtx> {
    CTX.with(|c| {
        c.owner
            .borrow()
            .as_ref()
            .and_then(|o| o.ctx.clone())
            .unwrap_or_else(|| c.default_ctx.clone())
    })
}

pub(crate) fn default_ctx() -> Rc<RuntimeCtx> {
    CTX.with(|c| c.default_ctx.clone())
}

/// Jalankan `f` dengan `owner` sebagai owner aktif (dan tanpa pelacakan).
pub(crate) fn with_owner<R>(owner: Option<Rc<Owner>>, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Rc<Owner>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let p = self.0.take();
            CTX.with(|c| *c.owner.borrow_mut() = p);
        }
    }
    let prev = CTX.with(|c| c.owner.replace(owner));
    let _r = Restore(prev);
    f()
}

fn flush_if_idle() {
    let idle = CTX.with(|c| c.batch.get() == 0 && !c.flushing.get());
    if idle {
        flush_effects();
    }
}

/// Jalankan effect yang antre sampai tidak ada lagi.
pub(crate) fn flush_effects() {
    if CTX.with(|c| c.flushing.replace(true)) {
        return;
    }
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            CTX.with(|c| c.flushing.set(false));
        }
    }
    let _done = Done;
    let mut rounds = 0u32;
    loop {
        let queue = CTX.with(|c| std::mem::take(&mut *c.queue.borrow_mut()));
        if queue.is_empty() {
            return;
        }
        rounds += 1;
        if rounds > 10_000 {
            crate::diag::error(
                "effect terus memicu dirinya sendiri (>10.000 putaran); dihentikan. \
                 Periksa effect yang mengubah sinyal yang dibacanya.",
            );
            CTX.with(|c| c.queue.borrow_mut().clear());
            return;
        }
        for e in queue {
            if e.needs_update() {
                e.run_exec();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// API publik
// ---------------------------------------------------------------------------

/// Kelompokkan beberapa perubahan sinyal: effect baru dijalankan sekali
/// setelah `f` selesai. (Render memang selalu dijadwalkan sekali per giliran.)
///
/// ```
/// use transcendence_core::prelude::*;
/// let (a, b) = (Signal::new(1), Signal::new(2));
/// batch(|| {
///     a.set(10);
///     b.set(20);
/// });
/// ```
pub fn batch<R>(f: impl FnOnce() -> R) -> R {
    CTX.with(|c| c.batch.set(c.batch.get() + 1));
    struct End;
    impl Drop for End {
        fn drop(&mut self) {
            CTX.with(|c| c.batch.set(c.batch.get() - 1));
        }
    }
    let r = {
        let _end = End;
        f()
    };
    flush_if_idle();
    r
}

/// Baca sinyal di dalam `f` tanpa menjadikannya dependensi observer aktif.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    let prev = CTX.with(|c| c.observer.replace(None));
    struct Restore(Option<Rc<Observer>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let p = self.0.take();
            CTX.with(|c| *c.observer.borrow_mut() = p);
        }
    }
    let _r = Restore(prev);
    f()
}

/// Nilai turunan yang di-cache dan dihitung ulang hanya bila sinyal yang
/// dibacanya berubah. Pengamat hanya diberi tahu bila nilainya benar-benar
/// berbeda (`PartialEq`).
///
/// # Umur
///
/// Computed milik owner tempat ia dibuat (komponen, runtime, atau satu run
/// effect). Saat owner itu di-dispose, computed **dihentikan**: langganannya
/// ke sinyal sumber dilepas, pengamatnya dilepas, dan fungsinya tidak pernah
/// dijalankan lagi. Handle yang masih disimpan tetap aman dipakai:
///
/// * [`Computed::get`] / [`Computed::with`] mengembalikan **nilai terakhir yang
///   sudah dihitung** sebelum dispose (beku), tanpa menghitung ulang dan tanpa
///   menjadikannya dependensi observer yang membacanya. Perubahan sinyal yang
///   belum sempat dihitung sebelum dispose tidak tercermin.
/// * Bila computed belum pernah dibaca sebelum dispose, bacaan pertama
///   menjalankan fungsinya **sekali** tanpa pelacakan, lalu nilai itu beku.
/// * [`Computed::is_disposed`] memberi tahu apakah nilai sudah beku.
///
/// Computed yang dibuat di luar owner mana pun hidup selama handle-nya ada.
///
/// ```
/// use transcendence_core::prelude::*;
/// let harga = Signal::new(10);
/// let h = harga.clone();
/// let total = computed(move || h.get() * 3);
/// assert_eq!(total.get(), 30);
/// harga.set(20);
/// assert_eq!(total.get(), 60);
/// ```
pub struct Computed<T> {
    inner: Rc<ComputedInner<T>>,
}

struct ComputedInner<T> {
    value: RefCell<Option<T>>,
    out: Rc<Source>,
    obs: Rc<Observer>,
}

impl<T> Clone for Computed<T> {
    fn clone(&self) -> Self {
        Computed {
            inner: self.inner.clone(),
        }
    }
}

/// Buat [`Computed`].
pub fn computed<T: PartialEq + 'static>(f: impl Fn() -> T + 'static) -> Computed<T> {
    let out = Source::new();
    let owner = current_owner();
    let obs = Observer::new(Kind::Computed(out.clone()), owner.clone());
    *out.producer.borrow_mut() = Some(Rc::downgrade(&obs));
    let inner = Rc::new(ComputedInner {
        value: RefCell::new(None),
        out,
        obs: obs.clone(),
    });
    let weak = Rc::downgrade(&inner);
    *obs.exec.borrow_mut() = Some(Box::new(move || {
        let Some(inner) = weak.upgrade() else { return };
        let new = f();
        let changed = inner.value.borrow().as_ref() != Some(&new);
        if changed {
            *inner.value.borrow_mut() = Some(new);
            let v = &inner.out.version;
            v.set(v.get().wrapping_add(1));
        }
    }));
    if let Some(o) = &owner {
        o.add_computed(&obs);
    }
    Computed { inner }
}

impl<T: 'static> Computed<T> {
    /// Baca nilai lewat referensi (dihitung ulang dulu bila perlu).
    ///
    /// Setelah owner di-dispose, mengembalikan nilai terakhir (lihat
    /// [`Computed`]).
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let obs = &self.inner.obs;
        if obs.disposed.get() {
            // Nilai beku: tidak dihitung ulang dan tidak dilacak. Bila belum
            // pernah dihitung, hitung sekali tanpa berlangganan.
            if self.inner.value.borrow().is_none() {
                let exec = obs.exec.borrow_mut().take();
                if let Some(mut exec) = exec {
                    untrack(&mut exec);
                }
            }
        } else {
            obs.refresh();
            self.inner.out.track();
        }
        let v = self.inner.value.borrow();
        f(v.as_ref()
            .expect("Nusa: computed belum punya nilai (fungsi computed panic?)"))
    }

    /// Jumlah pengamat aktif (untuk diagnosis/tes).
    pub fn subscriber_count(&self) -> usize {
        self.inner.out.subscriber_count()
    }

    /// `true` bila owner computed ini sudah di-dispose: nilainya beku.
    pub fn is_disposed(&self) -> bool {
        self.inner.obs.disposed.get()
    }
}

impl<T: Clone + 'static> Computed<T> {
    pub fn get(&self) -> T {
        self.with(T::clone)
    }
}

impl<T: fmt::Debug + 'static> fmt::Debug for Computed<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.inner.value.try_borrow() {
            Ok(v) => f.debug_tuple("Computed").field(&*v).finish(),
            Err(_) => f.write_str("Computed(<dipinjam>)"),
        }
    }
}

/// Pegangan [`effect`].
#[derive(Clone)]
pub struct EffectHandle(Weak<Observer>);

impl EffectHandle {
    /// Hentikan effect dan jalankan cleanup-nya sekarang.
    pub fn dispose(&self) {
        if let Some(o) = self.0.upgrade() {
            o.dispose();
        }
    }

    pub fn is_disposed(&self) -> bool {
        self.0.upgrade().is_none_or(|o| o.disposed.get())
    }
}

impl fmt::Debug for EffectHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "EffectHandle(disposed: {})", self.is_disposed())
    }
}

/// Jalankan `f` sekarang, lalu setiap kali sinyal/computed yang dibacanya
/// berubah. `on_cleanup` di dalam `f` dijalankan sebelum run berikutnya dan
/// saat effect di-dispose.
///
/// Effect hidup selama owner tempat ia dibuat (komponen atau runtime). Effect
/// yang dibuat di luar owner hidup sampai [`EffectHandle::dispose`].
///
/// ```
/// use transcendence_core::prelude::*;
/// let n = Signal::new(1);
/// let n2 = n.clone();
/// let log = Signal::new(Vec::new());
/// let l = log.clone();
/// effect(move || { let v = n2.get(); l.update(|x| x.push(v)) });
/// n.set(2);
/// assert_eq!(log.get(), vec![1, 2]);
/// ```
pub fn effect(f: impl FnMut() + 'static) -> EffectHandle {
    let owner = current_owner();
    let obs = Observer::new(Kind::Effect, owner.clone());
    *obs.exec.borrow_mut() = Some(Box::new(f));
    match &owner {
        Some(o) => o.add_observer(obs.clone()),
        None => CTX.with(|c| {
            let mut r = c.roots.borrow_mut();
            r.retain(|o| !o.disposed.get());
            r.push(obs.clone());
        }),
    }
    batch(|| obs.run_exec());
    EffectHandle(Rc::downgrade(&obs))
}

/// Daftarkan pembersihan di owner aktif: di dalam effect, dijalankan sebelum
/// run berikutnya; di dalam komponen/aplikasi, saat di-unmount/di-dispose.
/// Di luar owner, `f` tidak pernah dipanggil (dan diagnostik dilaporkan).
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    match current_owner() {
        Some(o) => o.add_cleanup(Box::new(f)),
        None => crate::diag::warn("on_cleanup dipanggil di luar komponen/effect; diabaikan"),
    }
}

/// Daftarkan fungsi yang dijalankan saat komponen terdekat dilepas, walaupun
/// dipanggil dari dalam effect.
pub fn on_unmount(f: impl FnOnce() + 'static) {
    match current_owner() {
        Some(o) => o.component_owner().add_cleanup(Box::new(f)),
        None => crate::diag::warn("on_unmount dipanggil di luar komponen; diabaikan"),
    }
}

/// Jalankan `f` setelah patch pertama komponen terdekat diserahkan ke
/// renderer (DOM sudah ada). `f` berjalan di owner komponen itu, sehingga
/// task/interval yang dibuatnya ikut dibatalkan saat unmount.
pub fn on_mount(f: impl FnOnce() + 'static) {
    match current_owner() {
        Some(o) => {
            let comp = o.component_owner();
            let ctx = comp.ctx.clone().unwrap_or_else(default_ctx);
            ctx.mount_queue.borrow_mut().push((comp, Box::new(f)));
        }
        None => crate::diag::warn("on_mount dipanggil di luar komponen; diabaikan"),
    }
}

/// Jalankan hook `on_mount` yang antre di `ctx` (dipanggil runtime).
pub(crate) fn run_mount_hooks(ctx: &RuntimeCtx) {
    loop {
        let hooks = std::mem::take(&mut *ctx.mount_queue.borrow_mut());
        if hooks.is_empty() {
            return;
        }
        for (owner, f) in hooks {
            if owner.is_disposed() {
                continue;
            }
            batch(|| with_owner(Some(owner), || untrack(f)));
        }
    }
}
