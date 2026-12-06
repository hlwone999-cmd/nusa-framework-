//! Regression test Fase 1: reaktivitas granular, komponen, lifecycle, isolasi
//! runtime, dan propagasi pembatalan (ADR-011).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::prelude::*;
use crate::runtime::Patch::{self, *};
use crate::task::{self, TaskStatus};
use crate::tests::{capture_diag, FakeDom};
use crate::Runtime;

type Log = Rc<RefCell<Vec<String>>>;

fn log() -> Log {
    Rc::default()
}

fn push(l: &Log, s: impl Into<String>) {
    l.borrow_mut().push(s.into());
}

fn take(l: &Log) -> Vec<String> {
    std::mem::take(&mut *l.borrow_mut())
}

fn ev(name: &str) -> Event {
    Event {
        name: name.into(),
        ..Default::default()
    }
}

/// ID elemen pertama dengan atribut `id` = `dom_id` di patch.
fn find(patches: &[Patch], dom_id: &str) -> u32 {
    patches
        .iter()
        .find_map(|p| match p {
            SetAttr { id, name, value } if name == "id" && value == dom_id => Some(*id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("elemen #{dom_id} tidak ada di {patches:?}"))
}

// --- Grafik reaktif ---------------------------------------------------------

#[test]
fn render_only_tracks_signals_it_reads() {
    let (a, b) = (Signal::new(1), Signal::new(1));
    let a2 = a.clone();
    let mut rt = Runtime::new(move || text(a2.get().to_string()));
    rt.mount();
    let renders = rt.render_count();
    b.set(2); // tidak dibaca render
    assert!(rt.update_if_dirty().is_empty());
    assert_eq!(rt.render_count(), renders);
    a.set(2);
    assert_eq!(rt.update_if_dirty().len(), 1);
    assert_eq!(rt.render_count(), renders + 1);
}

#[test]
fn dynamic_dependencies_are_dropped() {
    let flag = Signal::new(true);
    let (a, b) = (Signal::new("a"), Signal::new("b"));
    let (f, a2, b2) = (flag.clone(), a.clone(), b.clone());
    let mut rt = Runtime::new(move || text(if f.get() { a2.get() } else { b2.get() }));
    rt.mount();
    assert_eq!((a.subscriber_count(), b.subscriber_count()), (1, 0));
    flag.set(false);
    rt.update_if_dirty();
    assert_eq!((a.subscriber_count(), b.subscriber_count()), (0, 1));
    let renders = rt.render_count();
    a.set("x"); // bukan dependensi lagi
    assert!(rt.update_if_dirty().is_empty());
    assert_eq!(rt.render_count(), renders);
}

#[test]
fn computed_is_lazy_cached_and_cuts_off_equal_values() {
    let n = Signal::new(2);
    let runs = Rc::new(Cell::new(0));
    let (n2, r) = (n.clone(), runs.clone());
    let parity = computed(move || {
        r.set(r.get() + 1);
        n2.get() % 2
    });
    assert_eq!(runs.get(), 0, "lazy: belum dihitung sebelum dibaca");
    assert_eq!(parity.get(), 0);
    assert_eq!(parity.get(), 0);
    assert_eq!(runs.get(), 1, "di-cache");

    let effects = Rc::new(Cell::new(0));
    let (p, e) = (parity.clone(), effects.clone());
    let h = effect(move || {
        p.get();
        e.set(e.get() + 1);
    });
    assert_eq!(effects.get(), 1);
    n.set(4); // paritas tetap 0 → effect tidak dijalankan ulang
    assert_eq!(effects.get(), 1);
    assert_eq!(runs.get(), 2);
    n.set(5);
    assert_eq!(effects.get(), 2);
    assert_eq!(parity.get(), 1);
    h.dispose();
}

#[test]
fn diamond_dependencies_are_glitch_free() {
    let a = Signal::new(1);
    let (a1, a2) = (a.clone(), a.clone());
    let b = computed(move || a1.get() + 1);
    let c = computed(move || a2.get() * 2);
    let seen = log();
    let (b2, c2, s) = (b.clone(), c.clone(), seen.clone());
    let _h = effect(move || {
        let (b, c) = (b2.get(), c2.get());
        push(&s, format!("{b}+{c}"));
    });
    a.set(10);
    // Satu run per perubahan, tidak pernah melihat campuran nilai lama/baru.
    assert_eq!(take(&seen), vec!["2+2", "11+20"]);
}

#[test]
fn effect_cleanup_runs_before_rerun_and_on_dispose() {
    let n = Signal::new(0);
    let l = log();
    let (n2, l2) = (n.clone(), l.clone());
    let h = effect(move || {
        let v = n2.get();
        push(&l2, format!("run {v}"));
        let l3 = l2.clone();
        on_cleanup(move || push(&l3, format!("cleanup {v}")));
    });
    n.set(1);
    h.dispose();
    n.set(2);
    assert_eq!(take(&l), vec!["run 0", "cleanup 0", "run 1", "cleanup 1"]);
    assert!(h.is_disposed());
    assert_eq!(n.subscriber_count(), 0);
}

#[test]
fn batch_runs_effects_once() {
    let (a, b) = (Signal::new(0), Signal::new(0));
    let runs = Rc::new(Cell::new(0));
    let (a2, b2, r) = (a.clone(), b.clone(), runs.clone());
    let _h = effect(move || {
        a2.get();
        b2.get();
        r.set(r.get() + 1);
    });
    batch(|| {
        a.set(1);
        b.set(1);
        a.set(2);
    });
    assert_eq!(runs.get(), 2, "1 run awal + 1 run setelah batch");
}

#[test]
fn untrack_does_not_subscribe() {
    let n = Signal::new(0);
    let runs = Rc::new(Cell::new(0));
    let (n2, r) = (n.clone(), runs.clone());
    let _h = effect(move || {
        untrack(|| n2.get());
        n2.get_untracked();
        r.set(r.get() + 1);
    });
    n.set(1);
    assert_eq!(runs.get(), 1);
}

#[test]
fn self_triggering_effect_is_stopped() {
    let diag = capture_diag();
    let n = Signal::new(0);
    let n2 = n.clone();
    let _h = effect(move || {
        let v = n2.get();
        n2.set(v + 1);
    });
    assert!(n.get() > 1000, "berjalan, lalu dihentikan");
    assert!(diag
        .borrow()
        .iter()
        .any(|m| m.contains("effect terus memicu")));
}

// --- Komponen ---------------------------------------------------------------

fn counter(name: &'static str, renders: Rc<RefCell<Vec<&'static str>>>) -> ComponentNode {
    component((), move |_| {
        let n = Signal::new(0);
        move || {
            renders.borrow_mut().push(name);
            let n2 = n.clone();
            button()
                .attr("id", name)
                .child(n.get())
                .on_click(move || n2.update(|x| *x += 1))
                .into()
        }
    })
}

#[test]
fn only_the_dirty_component_rerenders() {
    let renders: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    let r = renders.clone();
    let mut rt = Runtime::new(move || {
        r.borrow_mut().push("root");
        div()
            .child(counter("a", r.clone()))
            .child(counter("b", r.clone()))
            .into()
    });
    let p = rt.mount();
    assert_eq!(*renders.borrow(), vec!["root", "a", "b"]);
    renders.borrow_mut().clear();
    let a = find(&p, "a");
    let patches = rt.dispatch(a, ev("click"));
    assert_eq!(*renders.borrow(), vec!["a"], "hanya komponen a");
    assert_eq!(patches.len(), 1);
    assert!(matches!(&patches[0], SetText { text, .. } if text == "1"));
}

#[test]
fn props_changes_rerender_child_and_state_survives_parent_render() {
    let label = Signal::new("x".to_string());
    let other = Signal::new(0);
    let setups = Rc::new(Cell::new(0));
    let child_renders = Rc::new(Cell::new(0));
    let (l, o, s, cr) = (
        label.clone(),
        other.clone(),
        setups.clone(),
        child_renders.clone(),
    );
    let mut rt = Runtime::new(move || {
        let (s, cr) = (s.clone(), cr.clone());
        div()
            .child(text(o.get().to_string()))
            .child(component(l.get(), move |props| {
                s.set(s.get() + 1);
                move || {
                    cr.set(cr.get() + 1);
                    text(props.get())
                }
            }))
            .into()
    });
    rt.mount();
    other.set(1); // induk dirender ulang, props sama
    rt.update_if_dirty();
    assert_eq!((setups.get(), child_renders.get()), (1, 1));
    label.set("y".into());
    let p = rt.update_if_dirty();
    assert_eq!((setups.get(), child_renders.get()), (1, 2));
    assert!(p.contains(&SetText {
        id: 3,
        text: "y".into()
    }));
}

#[test]
fn lifecycle_mount_cleanup_unmount_order() {
    let l = log();
    let show = Signal::new(true);
    let (s, l2) = (show.clone(), l.clone());
    let mut rt = Runtime::new(move || {
        let l = l2.clone();
        if !s.get() {
            return text("kosong");
        }
        component((), move |_| {
            let (a, b, c) = (l.clone(), l.clone(), l.clone());
            on_mount(move || push(&a, "induk mount"));
            on_cleanup(move || push(&b, "induk cleanup"));
            let d = c.clone();
            let _e = effect(move || {
                on_unmount({
                    let d = d.clone();
                    move || push(&d, "induk unmount (dari effect)")
                })
            });
            move || {
                let c = c.clone();
                div()
                    .child(component((), move |_| {
                        let (m, u) = (c.clone(), c.clone());
                        on_mount(move || push(&m, "anak mount"));
                        on_cleanup(move || push(&u, "anak cleanup"));
                        || text("anak")
                    }))
                    .into()
            }
        })
        .into()
    });
    rt.mount();
    assert!(take(&l).is_empty(), "on_mount menunggu patch diterapkan");
    rt.after_apply();
    assert_eq!(take(&l), vec!["induk mount", "anak mount"]);
    rt.after_apply();
    assert!(take(&l).is_empty(), "on_mount hanya sekali");
    show.set(false);
    rt.update_if_dirty();
    // Anak dulu, lalu cleanup induk dalam urutan terbalik dari pendaftaran
    // (on_unmount dari effect didaftarkan setelah on_cleanup).
    assert_eq!(
        take(&l),
        vec![
            "anak cleanup",
            "induk unmount (dari effect)",
            "induk cleanup"
        ]
    );
}

#[test]
fn unmount_cancels_tasks_intervals_and_effects() {
    let show = Signal::new(true);
    let src = Signal::new(0);
    let handles: Rc<RefCell<Vec<crate::TaskHandle>>> = Rc::default();
    let intervals: Rc<RefCell<Vec<crate::IntervalHandle>>> = Rc::default();
    let effect_runs = Rc::new(Cell::new(0));
    let (s, h, iv, src2, er) = (
        show.clone(),
        handles.clone(),
        intervals.clone(),
        src.clone(),
        effect_runs.clone(),
    );
    let mut rt = Runtime::new(move || {
        if !s.get() {
            return text("");
        }
        let (h, iv, src2, er) = (h.clone(), iv.clone(), src2.clone(), er.clone());
        component((), move |_| {
            let (tx, rx) = task::oneshot::<()>();
            std::mem::forget(tx); // tidak pernah dikirim: task menunggu selamanya
            let h2 = h.clone();
            h.borrow_mut().push(spawn(async move {
                // Task turunan mewarisi owner yang sama.
                h2.borrow_mut().push(spawn(std::future::pending::<()>()));
                let _ = rx.await;
            }));
            iv.borrow_mut().push(interval(10, || {}));
            let _e = effect(move || {
                src2.get();
                er.set(er.get() + 1);
            });
            || text("hidup")
        })
        .into()
    });
    rt.mount();
    task::run_ready();
    assert_eq!(handles.borrow().len(), 2);
    assert!(handles
        .borrow()
        .iter()
        .all(|t| t.status() == TaskStatus::Pending));
    show.set(false);
    rt.update_if_dirty();
    assert!(handles
        .borrow()
        .iter()
        .all(|t| t.status() == TaskStatus::Aborted));
    assert!(intervals.borrow()[0].is_cancelled());
    let runs = effect_runs.get();
    src.set(1);
    assert_eq!(effect_runs.get(), runs, "effect berhenti setelah unmount");
    assert_eq!(src.subscriber_count(), 0);
}

#[test]
fn tasks_spawned_by_handlers_belong_to_the_component() {
    let show = Signal::new(true);
    let task: Rc<RefCell<Option<crate::TaskHandle>>> = Rc::default();
    let (s, t) = (show.clone(), task.clone());
    let mut rt = Runtime::new(move || {
        if !s.get() {
            return text("");
        }
        let t = t.clone();
        component((), move |_| {
            move || {
                let t = t.clone();
                button()
                    .attr("id", "go")
                    .on_click(move || {
                        *t.borrow_mut() = Some(spawn(std::future::pending::<()>()));
                    })
                    .into()
            }
        })
        .into()
    });
    let p = rt.mount();
    rt.dispatch(find(&p, "go"), ev("click"));
    assert_eq!(
        task.borrow().as_ref().unwrap().status(),
        TaskStatus::Pending
    );
    show.set(false);
    rt.update_if_dirty();
    assert_eq!(
        task.borrow().as_ref().unwrap().status(),
        TaskStatus::Aborted
    );
}

#[test]
fn tasks_spawned_inside_tasks_inherit_the_component_owner() {
    let show = Signal::new(true);
    let inner: Rc<RefCell<Option<crate::TaskHandle>>> = Rc::default();
    let outer: Rc<RefCell<Option<crate::TaskHandle>>> = Rc::default();
    let (s, i, o) = (show.clone(), inner.clone(), outer.clone());
    let mut rt = Runtime::new(move || {
        if !s.get() {
            return text("");
        }
        let (i, o) = (i.clone(), o.clone());
        component((), move |_| {
            let i = i.clone();
            *o.borrow_mut() = Some(spawn(async move {
                *i.borrow_mut() = Some(spawn(std::future::pending::<()>()));
                std::future::pending::<()>().await;
            }));
            || div().into()
        })
        .into()
    });
    rt.mount();
    task::run_ready();
    let status = |h: &Rc<RefCell<Option<crate::TaskHandle>>>| h.borrow().as_ref().unwrap().status();
    assert_eq!(status(&inner), TaskStatus::Pending);
    show.set(false);
    rt.update_if_dirty();
    assert_eq!(status(&outer), TaskStatus::Aborted);
    assert_eq!(status(&inner), TaskStatus::Aborted, "task anak ikut batal");
}

#[test]
fn keyed_components_keep_instances_when_reordered() {
    let items = Signal::new(vec![1u32, 2, 3]);
    let setups = Rc::new(Cell::new(0));
    let cleanups = log();
    let (i, s, c) = (items.clone(), setups.clone(), cleanups.clone());
    let mut rt = Runtime::new(move || {
        ul().children(i.get().into_iter().map(|k| {
            let (s, c) = (s.clone(), c.clone());
            component(k, move |p| {
                s.set(s.get() + 1);
                let p2 = p.clone();
                on_cleanup(move || push(&c, format!("lepas {}", p2.get_untracked())));
                move || li().child(p.get()).into()
            })
            .key(k)
        }))
        .into()
    });
    let mut dom = FakeDom::default();
    dom.apply(&rt.mount());
    items.set(vec![3, 1, 2]);
    dom.apply(&rt.update_if_dirty());
    assert_eq!(setups.get(), 3, "tidak ada instance baru");
    assert_eq!(dom.render(0), "(ul(li(#3()),li(#1()),li(#2())))");
    items.set(vec![3, 2]);
    dom.apply(&rt.update_if_dirty());
    assert_eq!(take(&cleanups), vec!["lepas 1"]);
    assert_eq!(dom.render(0), "(ul(li(#3()),li(#2())))");
}

#[test]
fn randomized_component_lists_match_expected_dom() {
    let mut seed = 0x2026u64;
    let mut rnd = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    // Daftar ber-key berisi komponen; tiap komponen punya sinyal sendiri.
    type Row = (u32, Signal<u32>);
    let rows: Signal<Vec<Row>> = Signal::new(Vec::new());
    let r = rows.clone();
    let mut rt = Runtime::new(move || {
        div()
            .children(r.get().into_iter().map(|(k, sig)| {
                component((), move |_| {
                    move || p().child(format!("{k}:{}", sig.get())).into()
                })
                .key(k)
            }))
            .into()
    });
    let mut dom = FakeDom::default();
    dom.apply(&rt.mount());
    let mut next = 0u32;
    for step in 0..400 {
        match rnd(5) {
            0 => rows.update(|v| {
                let at = rnd(v.len() + 1);
                v.insert(at, (next, Signal::new(0)));
                next += 1;
            }),
            1 if !rows.get_untracked().is_empty() => rows.update(|v| {
                let at = rnd(v.len());
                v.remove(at);
            }),
            2 if rows.get_untracked().len() > 1 => rows.update(|v| {
                let (a, b) = (rnd(v.len()), rnd(v.len()));
                v.swap(a, b);
            }),
            _ if !rows.get_untracked().is_empty() => {
                let v = rows.get_untracked();
                let (_, sig) = &v[rnd(v.len())];
                sig.update(|x| *x += 1); // hanya komponen itu yang kotor
            }
            _ => {}
        }
        dom.apply(&rt.update_if_dirty());
        let want: Vec<String> = rows
            .get_untracked()
            .iter()
            .map(|(k, s)| format!("p(#{k}:{}())", s.get_untracked()))
            .collect();
        assert_eq!(
            dom.render(0),
            format!("(div({}))", want.join(",")),
            "langkah {step}"
        );
    }
}

#[test]
fn runtime_dispose_and_drop_clean_up_everything() {
    let l = log();
    let iv: Rc<RefCell<Option<crate::IntervalHandle>>> = Rc::default();
    let t: Rc<RefCell<Option<crate::TaskHandle>>> = Rc::default();
    let (l2, iv2, t2) = (l.clone(), iv.clone(), t.clone());
    let mut rt = Runtime::with_setup(move || {
        let l3 = l2.clone();
        on_cleanup(move || push(&l3, "app cleanup"));
        *iv2.borrow_mut() = Some(interval(5, || {}));
        *t2.borrow_mut() = Some(spawn(std::future::pending::<()>()));
        let l4 = l2.clone();
        move || {
            let l4 = l4.clone();
            component((), move |_| {
                on_cleanup(move || push(&l4, "komponen cleanup"));
                || text("x")
            })
            .into()
        }
    });
    rt.mount();
    drop(rt);
    assert_eq!(take(&l), vec!["komponen cleanup", "app cleanup"]);
    assert!(iv.borrow().as_ref().unwrap().is_cancelled());
    assert_eq!(t.borrow().as_ref().unwrap().status(), TaskStatus::Aborted);
}

#[test]
fn mark_dirty_forces_root_render() {
    let mut rt = Runtime::new(|| text("x"));
    rt.mount();
    let n = rt.render_count();
    crate::mark_dirty();
    rt.update_if_dirty();
    assert_eq!(rt.render_count(), n + 1);
}

#[test]
fn ssr_renders_components_once_and_cleans_up() {
    let l = log();
    let l2 = l.clone();
    let node: Node = div()
        .child(component(7, move |p| {
            on_cleanup(move || push(&l2, "bersih"));
            move || span().child(p.get()).into()
        }))
        .into();
    assert_eq!(
        crate::ssr::render_to_string(&node),
        "<div><span>7</span></div>"
    );
    assert_eq!(take(&l), vec!["bersih"]);
}

// --- Isolasi antar-runtime --------------------------------------------------

fn router_app() -> Runtime {
    Runtime::new(|| {
        div()
            .child(button().attr("id", "nav").on_click(|| navigate("/b")))
            .child(text(crate::router::current()))
            .into()
    })
}

#[test]
fn routes_are_per_runtime() {
    let mut rt1 = router_app();
    let mut rt2 = router_app();
    let p1 = rt1.mount();
    rt2.mount();
    // Event route dari platform hanya untuk runtime penerima.
    rt1.dispatch(
        0,
        Event {
            name: "route".into(),
            value: "/a".into(),
            ..Default::default()
        },
    );
    assert_eq!((rt1.route(), rt2.route()), ("/a".into(), "/".into()));
    assert!(rt2.update_if_dirty().is_empty());
    // navigate() dari handler rt1: perintah Navigate hanya di patch rt1.
    let p = rt1.dispatch(find(&p1, "nav"), ev("click"));
    assert!(p.contains(&Navigate {
        path: "/b".into(),
        replace: false
    }));
    assert!(rt2.update_if_dirty().is_empty());
    assert_eq!(rt2.route(), "/");
    // navigate() di luar runtime mana pun: semua runtime (kompatibel 0.1).
    navigate("/c");
    assert!(rt1.update_if_dirty().contains(&Navigate {
        path: "/c".into(),
        replace: false
    }));
    assert!(rt2.update_if_dirty().contains(&Navigate {
        path: "/c".into(),
        replace: false
    }));
}

#[test]
fn js_commands_go_to_the_owning_runtime() {
    let mut rt1 = Runtime::with_setup(|| {
        spawn(async {
            let _ = crate::js::eval("return 1").await;
        });
        || text("1")
    });
    let mut rt2 = Runtime::new(|| text("2"));
    rt1.mount();
    rt2.mount();
    task::run_ready();
    let has_eval = |p: &[Patch]| p.iter().any(|p| matches!(p, Eval { .. }));
    assert!(!has_eval(&rt2.update_if_dirty()));
    assert!(has_eval(&rt1.update_if_dirty()));
}

#[test]
fn dropping_one_runtime_cancels_only_its_timers_and_tasks() {
    let made: Rc<RefCell<Vec<(crate::IntervalHandle, crate::TaskHandle)>>> = Rc::default();
    let app = |m: Rc<RefCell<Vec<_>>>| {
        Runtime::with_setup(move || {
            m.borrow_mut()
                .push((interval(5, || {}), spawn(std::future::pending::<()>())));
            || text("x")
        })
    };
    let rt1 = app(made.clone());
    let rt2 = app(made.clone());
    drop(rt1);
    let m = made.borrow();
    assert!(m[0].0.is_cancelled());
    assert_eq!(m[0].1.status(), TaskStatus::Aborted);
    assert!(!m[1].0.is_cancelled());
    assert_eq!(m[1].1.status(), TaskStatus::Pending);
    drop(rt2);
}

#[test]
fn interval_callback_runs_in_its_owner_and_stops_after_unmount() {
    let ticks = Signal::new(0);
    let show = Signal::new(true);
    let timer = crate::timer::take_pending; // tanpa penjadwal: ambil manual
    let (t, s) = (ticks.clone(), show.clone());
    let mut rt = Runtime::new(move || {
        if !s.get() {
            return text("");
        }
        let t = t.clone();
        component((), move |_| {
            let t2 = t.clone();
            interval(10, move || t2.update(|n| *n += 1));
            move || text(t.get().to_string())
        })
        .into()
    });
    rt.mount();
    let timers = timer();
    assert_eq!(timers.len(), 1);
    (timers[0].callback)();
    assert_eq!(
        rt.update_if_dirty(),
        vec![SetText {
            id: 1,
            text: "1".into()
        }]
    );
    show.set(false);
    rt.update_if_dirty();
    assert!(timers[0].is_cancelled());
    (timers[0].callback)(); // renderer yang terlambat: tidak berpengaruh
    assert_eq!(ticks.get(), 1);
}

// ---------------------------------------------------------------------------
// Patch::InsertBefore dan keyed diff berbasis LIS (protokol v2)
// ---------------------------------------------------------------------------

fn keyed_app(init: Vec<u32>) -> (Signal<Vec<u32>>, Runtime) {
    let items = Signal::new(init);
    let i = items.clone();
    let rt = Runtime::new(move || {
        ul().children(i.get().into_iter().map(|k| li().key(k).child(k)))
            .into()
    });
    (items, rt)
}

/// Jumlah patch penempatan (Append/InsertBefore) untuk anak `parent`.
fn placements(p: &[Patch], parent: u32) -> usize {
    p.iter()
        .filter(|x| {
            matches!(x, Append { parent: q, .. } | InsertBefore { parent: q, .. } if *q == parent)
        })
        .count()
}

fn expected_list(v: &[u32]) -> String {
    let lis: Vec<String> = v.iter().map(|k| format!("li(#{k}())")).collect();
    format!("(ul({}))", lis.join(","))
}

#[test]
fn lis_mask_marks_a_longest_increasing_subsequence() {
    use crate::runtime::lis_mask;
    let none = usize::MAX;
    assert_eq!(lis_mask(&[]), Vec::<bool>::new());
    assert_eq!(lis_mask(&[0, 1, 2]), vec![true, true, true]);
    assert_eq!(lis_mask(&[2, 1, 0]).iter().filter(|b| **b).count(), 1);
    assert_eq!(
        lis_mask(&[none, 0, none, 1]),
        vec![false, true, false, true]
    );
    let m = lis_mask(&[3, 0, 4, 1, 2]);
    assert_eq!(m, vec![false, true, false, true, true]);
}

#[test]
fn keyed_diff_moves_are_minimal() {
    let (items, mut rt) = keyed_app((0..1000).collect());
    let mut dom = FakeDom::default();
    dom.apply(&rt.mount());
    let mut check = |rt: &mut Runtime, v: Vec<u32>, want_places: usize, what: &str| {
        items.set(v.clone());
        let p = rt.update_if_dirty();
        dom.apply(&p);
        assert_eq!(dom.render(0), expected_list(&v), "{what}");
        assert_eq!(placements(&p, 1), want_places, "{what}: {p:?}");
    };
    // Prepend: satu InsertBefore, tidak ada elemen lama yang dipindah.
    let mut v: Vec<u32> = std::iter::once(5000).chain(0..1000).collect();
    check(&mut rt, v.clone(), 1, "prepend");
    // Hapus dari tengah: tidak ada penempatan sama sekali.
    v.remove(500);
    check(&mut rt, v.clone(), 0, "hapus tengah");
    // Sisip di tengah: satu InsertBefore.
    v.insert(300, 6000);
    check(&mut rt, v.clone(), 1, "sisip tengah");
    // Tukar dua elemen yang berjauhan: dua perpindahan.
    v.swap(10, 900);
    check(&mut rt, v.clone(), 2, "tukar");
    // Pindah satu elemen dari depan ke belakang: satu perpindahan.
    let first = v.remove(0);
    v.push(first);
    check(&mut rt, v.clone(), 1, "rotasi");
    // Balik urutan: n-1 perpindahan.
    v.reverse();
    let n = v.len();
    check(&mut rt, v, n - 1, "balik");
}

#[test]
fn insert_before_patch_is_encoded_on_the_wire() {
    let json = crate::wire::patches_to_json(&[InsertBefore {
        parent: 1,
        child: 7,
        before: 3,
    }]);
    assert_eq!(json, r#"[["ib",1,7,3]]"#);
    // "ib" ada sejak v2; versi Rust dan interpreter harus sama.
    const { assert!(crate::wire::PROTOCOL_VERSION >= 2) };
    assert!(crate::wire::INTERPRETER_JS
        .contains(&format!("version: {},", crate::wire::PROTOCOL_VERSION)));
    assert!(crate::wire::INTERPRETER_JS.contains(r#"case "ib""#));
}

#[test]
fn anchor_survives_replacement_of_the_following_node() {
    // Elemen akhiran berganti tag (Replace → id baru) bersamaan dengan
    // sisipan di depannya; InsertBefore harus memakai id yang baru.
    let items: Signal<Vec<(u32, bool)>> = Signal::new(vec![(1, false), (2, false), (3, false)]);
    let i = items.clone();
    let mut rt = Runtime::new(move || {
        ul().children(i.get().into_iter().map(|(k, big)| -> Node {
            if big {
                h1().key(k).child(k).into()
            } else {
                li().key(k).child(k).into()
            }
        }))
        .into()
    });
    let mut dom = FakeDom::default();
    dom.apply(&rt.mount());
    items.set(vec![(1, false), (9, false), (2, true), (3, false)]);
    dom.apply(&rt.update_if_dirty());
    assert_eq!(dom.render(0), "(ul(li(#1()),li(#9()),h1(#2()),li(#3())))");
}

#[test]
fn randomized_keyed_diff_matches_dom_with_optimal_moves() {
    let mut seed = 0xB1A5u64;
    let mut rnd = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    // LIS O(n²) sebagai pembanding independen.
    fn lis_len(seq: &[usize]) -> usize {
        let mut best = vec![1usize; seq.len()];
        for i in 0..seq.len() {
            for j in 0..i {
                if seq[j] < seq[i] {
                    best[i] = best[i].max(best[j] + 1);
                }
            }
        }
        best.into_iter().max().unwrap_or(0)
    }
    let (items, mut rt) = keyed_app((0..20).collect());
    let mut dom = FakeDom::default();
    dom.apply(&rt.mount());
    let mut next = 100u32;
    for step in 0..500 {
        let old = items.get_untracked();
        let mut v = old.clone();
        for _ in 0..=rnd(4) {
            match rnd(4) {
                0 => {
                    v.insert(rnd(v.len() + 1), next);
                    next += 1;
                }
                1 if !v.is_empty() => {
                    v.remove(rnd(v.len()));
                }
                _ if v.len() > 1 => {
                    let x = v.remove(rnd(v.len()));
                    v.insert(rnd(v.len() + 1), x);
                }
                _ => {}
            }
        }
        if rnd(20) == 0 {
            v = (0..rnd(6) as u32).map(|k| k + next).collect();
            next += 10;
        }
        items.set(v.clone());
        let p = rt.update_if_dirty();
        dom.apply(&p);
        assert_eq!(dom.render(0), expected_list(&v), "langkah {step}");
        // Optimal: elemen baru + elemen lama di luar LIS.
        let kept: Vec<usize> = v
            .iter()
            .filter_map(|k| old.iter().position(|o| o == k))
            .collect();
        let fresh = v.len() - kept.len();
        if !v.is_empty() {
            assert_eq!(
                placements(&p, 1),
                fresh + kept.len() - lis_len(&kept),
                "langkah {step}: {old:?} -> {v:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Review P0-01: computed terdaftar di owner dan dihentikan saat dispose
// ---------------------------------------------------------------------------

#[test]
fn computed_in_component_is_stopped_when_component_unmounts() {
    let show = Signal::new(true);
    let src = Signal::new(1);
    let runs = Rc::new(Cell::new(0));
    let handle: Rc<RefCell<Option<Computed<i32>>>> = Rc::default();
    let (s, sr, r, h) = (show.clone(), src.clone(), runs.clone(), handle.clone());
    let mut rt = Runtime::new(move || {
        if !s.get() {
            return text("");
        }
        let (sr, r, h) = (sr.clone(), r.clone(), h.clone());
        component((), move |_| {
            let c = computed(move || {
                r.set(r.get() + 1);
                sr.get() * 10
            });
            *h.borrow_mut() = Some(c.clone()); // handle disimpan di luar owner
            move || p().child(c.get()).into()
        })
        .into()
    });
    rt.mount();
    let c = handle.borrow().clone().unwrap();
    assert_eq!((c.get(), runs.get()), (10, 1));
    src.set(2);
    rt.update_if_dirty();
    assert_eq!((c.get(), runs.get()), (20, 2));
    assert_eq!(src.subscriber_count(), 1);
    assert!(!c.is_disposed());

    // Owner komponen di-dispose (unmount).
    show.set(false);
    rt.update_if_dirty();
    assert!(c.is_disposed());
    assert_eq!(src.subscriber_count(), 0, "langganan ke sumber dilepas");
    assert_eq!(c.subscriber_count(), 0, "pengamat computed dilepas");

    // Sumber berubah: tidak ada perhitungan ulang, nilai terakhir beku.
    src.set(3);
    rt.update_if_dirty();
    assert_eq!(c.get(), 20);
    assert_eq!(runs.get(), 2, "tidak menghitung ulang setelah dispose");

    // Membaca computed beku di dalam effect tidak membuat langganan.
    let seen = Rc::new(Cell::new(0));
    let (c2, s2) = (c.clone(), seen.clone());
    let e = effect(move || s2.set(c2.get()));
    assert_eq!((seen.get(), c.subscriber_count()), (20, 0));
    e.dispose();
}

#[test]
fn computed_never_read_before_dispose_is_computed_once_then_frozen() {
    let src = Signal::new(5);
    let runs = Rc::new(Cell::new(0));
    let handle: Rc<RefCell<Option<Computed<i32>>>> = Rc::default();
    let (sr, r, h) = (src.clone(), runs.clone(), handle.clone());
    let mut rt = Runtime::with_setup(move || {
        *h.borrow_mut() = Some(computed(move || {
            r.set(r.get() + 1);
            sr.get() + 1
        }));
        || div().into()
    });
    rt.mount();
    rt.dispose(); // owner runtime di-dispose sebelum computed pernah dibaca
    let c = handle.borrow().clone().unwrap();

    assert_eq!(runs.get(), 0);
    assert_eq!(c.get(), 6);
    assert_eq!(src.subscriber_count(), 0, "bacaan beku tidak berlangganan");
    src.set(100);
    assert_eq!((c.get(), runs.get()), (6, 1));
}

#[test]
fn computed_created_in_dying_owner_and_dropped_handles_do_not_leak() {
    let src = Signal::new(1);
    let sr = src.clone();
    let mut rt = Runtime::with_setup(move || {
        // Handle langsung di-drop: owner hanya memegang Weak.
        for _ in 0..100 {
            let s = sr.clone();
            let c = computed(move || s.get());
            assert_eq!(c.get(), 1);
        }
        || div().into()
    });
    rt.mount();
    assert_eq!(
        src.subscriber_count(),
        0,
        "computed yang di-drop melepas langganan"
    );
    rt.dispose();
}

// ---------------------------------------------------------------------------
// Review P0-02: pembatalan task diteruskan lewat CancelToken
// ---------------------------------------------------------------------------

#[test]
fn unmount_cancels_token_held_by_component_task() {
    use crate::task::CancelToken;
    let show = Signal::new(true);
    let token = CancelToken::new();
    let worker_side = token.clone(); // salinan yang dipegang "thread pekerja"
    let s = show.clone();
    let mut rt = Runtime::new(move || {
        if !s.get() {
            return text("");
        }
        let t = token.clone();
        component((), move |_| {
            let guard = t.drop_guard();
            spawn(async move {
                let _guard = guard; // di-drop saat future dibuang (abort)
                std::future::pending::<()>().await;
            });
            || div().into()
        })
        .into()
    });
    rt.mount();
    task::run_ready();
    assert!(!worker_side.is_canceled());
    show.set(false);
    rt.update_if_dirty();
    assert!(
        worker_side.is_canceled(),
        "unmount -> abort -> token dibatalkan"
    );
    // Pekerja yang menunggu langsung bangun.
    assert!(worker_side.wait_timeout(std::time::Duration::from_secs(60)));
}

#[test]
fn oneshot_send_after_receiver_dropped_is_discarded() {
    let (tx, rx) = task::oneshot::<u32>();
    drop(rx);
    assert!(tx.is_canceled());
    tx.send(1); // tidak panic, tidak membangunkan apa pun
    let guard_token = task::CancelToken::new();
    guard_token.drop_guard().disarm();
    assert!(!guard_token.is_canceled(), "disarm tidak membatalkan");
}
