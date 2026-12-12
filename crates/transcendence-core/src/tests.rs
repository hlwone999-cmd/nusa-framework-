use crate::prelude::*;
use crate::runtime::Patch::*;
use crate::{ssr, wire, Runtime};

fn counter_app() -> (Signal<i32>, Runtime) {
    let count = Signal::new(0);
    let c = count.clone();
    let rt = Runtime::new(move || {
        let c2 = c.clone();
        div()
            .class("counter")
            .child(h1().child(format!("Nilai: {}", c.get())))
            .child(
                button()
                    .on_click(move || c2.update(|n| *n += 1))
                    .child("+1"),
            )
            .into()
    });
    (count, rt)
}

#[test]
fn mount_builds_tree() {
    let (_, mut rt) = counter_app();
    let p = rt.mount();
    assert_eq!(
        p[0],
        CreateElement {
            id: 1,
            tag: "div".into()
        }
    );
    assert!(p.contains(&Listen {
        id: 4,
        event: "click".into()
    }));
    assert_eq!(
        p.last(),
        Some(&Append {
            parent: 0,
            child: 1
        })
    );
}

#[test]
fn click_produces_minimal_patch() {
    let (count, mut rt) = counter_app();
    rt.mount();
    let p = rt.dispatch(
        4,
        Event {
            name: "click".into(),
            ..Default::default()
        },
    );
    assert_eq!(count.get(), 1);
    assert_eq!(
        p,
        vec![SetText {
            id: 3,
            text: "Nilai: 1".into()
        }]
    );
}

#[test]
fn no_change_no_patch() {
    let (_, mut rt) = counter_app();
    rt.mount();
    assert!(rt
        .dispatch(
            99,
            Event {
                name: "click".into(),
                ..Default::default()
            }
        )
        .is_empty());
    assert!(rt.update_if_dirty().is_empty());
}

#[test]
fn attrs_and_listeners_diff() {
    let on = Signal::new(true);
    let o = on.clone();
    let mut rt = Runtime::new(move || {
        let b = button().class_if("aktif", o.get());
        if o.get() {
            b.on_click(|| {}).into()
        } else {
            b.into()
        }
    });
    rt.mount();
    on.set(false);
    let p = rt.update_if_dirty();
    assert_eq!(
        p,
        vec![
            RemoveAttr {
                id: 1,
                name: "class".into()
            },
            Unlisten {
                id: 1,
                event: "click".into()
            }
        ]
    );
}

#[test]
fn tag_change_replaces() {
    let flag = Signal::new(true);
    let f = flag.clone();
    let mut rt = Runtime::new(move || {
        div()
            .child(if f.get() {
                p().child("a")
            } else {
                span().child("a")
            })
            .into()
    });
    rt.mount();
    flag.set(false);
    let p = rt.update_if_dirty();
    assert_eq!(p.last(), Some(&Replace { old: 2, new: 4 }));
}

#[test]
fn unkeyed_list_grow_and_shrink() {
    let items = Signal::new(vec![1, 2]);
    let i = items.clone();
    let mut rt = Runtime::new(move || {
        ul().children(i.get().into_iter().map(|n| li().child(n)))
            .into()
    });
    rt.mount();
    items.set(vec![1, 2, 3]);
    let p = rt.update_if_dirty();
    assert!(p.contains(&Append {
        parent: 1,
        child: 6
    }));
    items.set(vec![1]);
    let p = rt.update_if_dirty();
    assert_eq!(p.iter().filter(|x| matches!(x, Remove { .. })).count(), 2);
}

#[test]
fn keyed_list_reorders_without_recreating() {
    let items = Signal::new(vec!["a", "b", "c"]);
    let i = items.clone();
    let mut rt = Runtime::new(move || {
        ul().children(i.get().into_iter().map(|s| li().key(s).child(s)))
            .into()
    });
    rt.mount(); // ul=1, li a=2 (txt 3), b=4 (5), c=6 (7)
    items.set(vec!["c", "a"]);
    let p = rt.update_if_dirty();
    assert!(!p.iter().any(|x| matches!(x, CreateElement { .. })));
    assert!(p.contains(&Remove { id: 4 }));
    let moves: Vec<_> = p
        .iter()
        .filter(|x| matches!(x, Append { .. } | InsertBefore { .. }))
        .cloned()
        .collect();
    // Protokol v2: cukup satu perpindahan ("a" tetap, "c" disisipkan sebelumnya).
    assert_eq!(
        moves,
        vec![InsertBefore {
            parent: 1,
            child: 6,
            before: 2
        }]
    );

    // Menambah di akhir tidak memindahkan yang lama.
    items.set(vec!["c", "a", "d"]);
    let p = rt.update_if_dirty();
    let moves: Vec<_> = p
        .iter()
        .filter(|x| matches!(x, Append { parent: 1, .. }))
        .collect();
    assert_eq!(moves.len(), 1);
}

#[test]
fn ssr_escapes() {
    let n: Node = div()
        .attr("title", "a\"b")
        .child("<script>")
        .child(input().attr("type", "text"))
        .into();
    assert_eq!(
        ssr::render_to_string(&n),
        "<div title=\"a&quot;b\">&lt;script&gt;<input type=\"text\"></div>"
    );
}

// KB-06: teks CSS di dalam `<style>` tidak di-escape HTML — escaping merusak
// CSS (`a > b` menjadi `a &gt; b`, `&` menjadi `&amp;`). Kebijakan resource
// tetap berlaku: pola breakout `</style` di teks terlarang diblokir, dan
// netralisasi `</` (aturan yang sama dengan TrustedCss) melindungi sisa
// teks yang lolos validasi.
#[test]
fn ssr_style_element_css_tidak_diescape() {
    let n: Node = el("style").child("a > b { content: \"&\" }").into();
    let html = ssr::render_to_string(&n);
    assert!(html.contains("a > b { content: \"&\" }"), "{html}");
    assert!(!html.contains("&gt;") && !html.contains("&amp;"), "{html}");
    assert!(html.ends_with("</style>"), "{html}");
}

// KB-06 (lapisan kedua): breakout `</style><script>` di teks `<style>`
// diblokir kebijakan (is_unsafe_style) — tidak pernah sampai ke output.
#[test]
fn ssr_style_element_breakout_diblokir_kebijakan() {
    let n: Node = el("style")
        .child("body {} </style><script>alert(1)</script>")
        .into();
    assert_eq!(
        ssr::render_to_string(&n),
        "<nusa-blocked></nusa-blocked>",
        "pola breakout tidak boleh lolos"
    );
}

#[test]
fn wire_roundtrip() {
    let json = wire::patches_to_json(&[
        CreateElement {
            id: 1,
            tag: "div".into(),
        },
        SetText {
            id: 2,
            text: "a\"</script>\n".into(),
        },
        Append {
            parent: 0,
            child: 1,
        },
    ]);
    assert_eq!(
        json,
        "[[\"el\",1,\"div\"],[\"st\",2,\"a\\\"\\u003c/script>\\n\"],[\"ap\",0,1]]"
    );
    let (id, e) = wire::decode_event("7\x1finput\x1f0\x1f\x1fhalo\x1fdunia").unwrap();
    assert_eq!(
        (id, e.name.as_str(), e.value.as_str(), e.checked),
        (7, "input", "halo\x1fdunia", false)
    );
    assert!(wire::decode_event("x").is_none());
}

#[test]
fn memo_skips_render_when_deps_same() {
    use std::cell::Cell;
    use std::rc::Rc;
    let calls = Rc::new(Cell::new(0));
    let other = Signal::new(0);
    let label = Signal::new("a".to_string());
    let (c, o, l) = (calls.clone(), other.clone(), label.clone());
    let mut rt = Runtime::new(move || {
        let calls = c.clone();
        let text = l.get();
        let t2 = text.clone();
        div()
            .child(o.get())
            .child(memo(&text, move || {
                calls.set(calls.get() + 1);
                span().child(t2.clone()).into()
            }))
            .into()
    });
    rt.mount();
    assert_eq!(calls.get(), 1);
    other.set(5);
    let p = rt.update_if_dirty();
    assert_eq!(calls.get(), 1, "memo tidak boleh dirender ulang");
    assert_eq!(
        p,
        vec![SetText {
            id: 2,
            text: "5".into()
        }]
    );
    label.set("b".into());
    let p = rt.update_if_dirty();
    assert_eq!(calls.get(), 2);
    assert_eq!(
        p,
        vec![SetText {
            id: 4,
            text: "b".into()
        }]
    );
}

#[test]
fn memo_keeps_handlers_and_removal_cleans_them() {
    let clicked = Signal::new(0);
    let show = Signal::new(true);
    let (c, s) = (clicked.clone(), show.clone());
    let mut rt = Runtime::new(move || {
        let c = c.clone();
        let btn = memo((), move || {
            let c = c.clone();
            button().on_click(move || c.update(|n| *n += 1)).into()
        });
        div().child(if s.get() { Some(btn) } else { None }).into()
    });
    rt.mount();
    assert_eq!(rt.handler_count(), 1);
    rt.dispatch(
        2,
        Event {
            name: "click".into(),
            ..Default::default()
        },
    );
    rt.dispatch(
        2,
        Event {
            name: "click".into(),
            ..Default::default()
        },
    );
    assert_eq!(clicked.get(), 2, "handler tetap hidup walau memo dilewati");
    show.set(false);
    rt.update_if_dirty();
    assert_eq!(
        rt.handler_count(),
        0,
        "handler subtree yang dihapus dibersihkan"
    );
}

#[test]
fn router_matches_and_navigates() {
    use crate::router::{self, match_path};
    assert_eq!(match_path("/user/:id", "/user/7").unwrap().get("id"), "7");
    assert_eq!(
        match_path("/user/:id", "/user/7?tab=a").unwrap().get("id"),
        "7"
    );
    assert!(match_path("/user/:id", "/user").is_none());
    assert!(match_path("/", "/x").is_none());
    assert_eq!(match_path("/file/*", "/file/a/b").unwrap().get("*"), "a/b");

    let mut rt = Runtime::new(|| {
        Router::new()
            .route("/", |_| text("home"))
            .route("/u/:id", |p| text(format!("user {}", p.get("id"))))
            .fallback(|| text("404"))
            .view()
    });
    rt.mount();
    // Dari platform (klik link / tombol back)
    let p = rt.dispatch(
        0,
        Event {
            name: "route".into(),
            value: "/u/3".into(),
            ..Default::default()
        },
    );
    assert_eq!(
        p,
        vec![SetText {
            id: 1,
            text: "user 3".into()
        }]
    );
    // Dari Rust
    router::navigate("/zzz");
    let p = rt.update_if_dirty();
    assert_eq!(
        p,
        vec![
            SetText {
                id: 1,
                text: "404".into()
            },
            Navigate {
                path: "/zzz".into(),
                replace: false
            }
        ]
    );
    router::navigate("/");
    rt.update_if_dirty();
}

#[test]
fn spawn_and_js_eval_roundtrip() {
    let result = Signal::new(String::new());
    let r = result.clone();
    let mut rt = Runtime::new(move || text(r.get()));
    rt.mount();
    let r = result.clone();
    crate::spawn(async move {
        let v = crate::js::eval("return 1 + 1").await;
        r.set(format!("{v:?}"));
    });
    crate::task::run_ready();
    let p = rt.update_if_dirty();
    let Some(Eval { id, code }) = p.last().cloned() else {
        panic!("{p:?}")
    };
    assert_eq!(code, "return 1 + 1");
    // Interpreter membalas
    let p = rt.dispatch(
        0,
        Event {
            name: "eval".into(),
            value: format!("{id}\x1eok\x1e2"),
            ..Default::default()
        },
    );
    assert!(p.is_empty(), "task belum dipoll");
    crate::task::run_ready();
    let p = rt.update_if_dirty();
    assert_eq!(
        p,
        vec![SetText {
            id: 1,
            text: "Ok(\"2\")".into()
        }]
    );
}

#[test]
fn oneshot_from_other_thread() {
    let done = Signal::new(0);
    let d = done.clone();
    let (tx, rx) = crate::task::oneshot::<i32>();
    crate::spawn(async move { d.set(rx.await.unwrap()) });
    crate::task::run_ready();
    std::thread::spawn(move || tx.send(42)).join().unwrap();
    crate::task::run_ready();
    assert_eq!(done.get(), 42);
}

#[test]
fn storage_memory_backend() {
    crate::storage::set("a", "1").unwrap();
    assert_eq!(crate::storage::get("a").as_deref(), Some("1"));
    crate::storage::remove("a").unwrap();
    assert_eq!(crate::storage::get("a"), None);
}

/// DOM tiruan untuk memverifikasi patch.
#[derive(Default)]
pub(crate) struct FakeDom {
    nodes: std::collections::HashMap<u32, (String, Vec<u32>)>, // tag/teks, anak
    parent: std::collections::HashMap<u32, u32>,
}

impl FakeDom {
    fn detach(&mut self, id: u32) {
        if let Some(p) = self.parent.remove(&id) {
            self.nodes.get_mut(&p).unwrap().1.retain(|c| *c != id);
        }
    }
    pub(crate) fn apply(&mut self, patches: &[crate::Patch]) {
        use crate::Patch::*;
        self.nodes.entry(0).or_default();
        for p in patches {
            match p {
                CreateElement { id, tag } => {
                    self.nodes.insert(*id, (tag.clone(), vec![]));
                }
                CreateText { id, text } => {
                    self.nodes.insert(*id, (format!("#{text}"), vec![]));
                }
                SetText { id, text } => self.nodes.get_mut(id).unwrap().0 = format!("#{text}"),
                Append { parent, child } => {
                    self.detach(*child);
                    self.nodes.get_mut(parent).unwrap().1.push(*child);
                    self.parent.insert(*child, *parent);
                }
                InsertBefore {
                    parent,
                    child,
                    before,
                } => {
                    self.detach(*child);
                    let kids = &mut self.nodes.get_mut(parent).unwrap().1;
                    let i = kids
                        .iter()
                        .position(|c| c == before)
                        .expect("InsertBefore: `before` bukan anak parent");
                    kids.insert(i, *child);
                    self.parent.insert(*child, *parent);
                }
                Replace { old, new } => {
                    let p = self.parent[old];
                    let kids = &mut self.nodes.get_mut(&p).unwrap().1;
                    let i = kids.iter().position(|c| c == old).unwrap();
                    kids[i] = *new;
                    self.parent.remove(old);
                    self.parent.insert(*new, p);
                }
                Remove { id } => self.detach(*id),
                _ => {}
            }
        }
    }
    pub(crate) fn render(&self, id: u32) -> String {
        let (label, kids) = &self.nodes[&id];
        let inner: Vec<String> = kids.iter().map(|k| self.render(*k)).collect();
        format!("{label}({})", inner.join(","))
    }
}

#[test]
fn randomized_keyed_list_diff_matches_expected() {
    // Generator acak sederhana (deterministik).
    let mut seed = 12345u64;
    let mut rnd = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for use_memo in [false, true] {
        let items = Signal::new((0..8).collect::<Vec<u32>>());
        let i = items.clone();
        let mut rt = Runtime::new(move || {
            ul().children(i.get().into_iter().map(|k| -> Node {
                if use_memo {
                    memo(k, move || li().child(k).into()).key(k).into()
                } else {
                    li().key(k).child(k).into()
                }
            }))
            .into()
        });
        let mut dom = FakeDom::default();
        dom.apply(&rt.mount());
        let mut next = 100;
        for _ in 0..500 {
            items.update(|v| match rnd(5) {
                0 if !v.is_empty() => {
                    let j = rnd(v.len());
                    v.remove(j);
                }
                1 => {
                    let j = rnd(v.len() + 1);
                    v.insert(j, next);
                    next += 1;
                }
                2 if v.len() > 1 => {
                    let (a, b) = (rnd(v.len()), rnd(v.len()));
                    v.swap(a, b);
                }
                3 => v.reverse(),
                _ => {
                    v.push(next);
                    next += 1;
                }
            });
            dom.apply(&rt.update_if_dirty());
            let expected: Vec<String> = items.get().iter().map(|k| format!("li(#{k}())")).collect();
            let root = dom.nodes[&0].1[0];
            assert_eq!(
                dom.render(root),
                format!("ul({})", expected.join(",")),
                "memo={use_memo}"
            );
        }
    }
}

// --- P0 reactive: isolasi runtime & aturan borrow (ADR-001) ---

#[test]
fn runtimes_are_isolated() {
    let mut s1 = None;
    let mut rt1 = Runtime::with_setup(|| {
        let s = Signal::new(0);
        s1 = Some(s.clone());
        move || text(s.get().to_string())
    });
    let mut s2 = None;
    let mut rt2 = Runtime::with_setup(|| {
        let s = Signal::new(0);
        s2 = Some(s.clone());
        move || text(s.get().to_string())
    });
    rt1.mount();
    rt2.mount();
    s1.unwrap().set(5);
    assert_eq!(
        rt1.update_if_dirty(),
        vec![SetText {
            id: 1,
            text: "5".into()
        }]
    );
    assert!(
        rt2.update_if_dirty().is_empty(),
        "runtime lain tidak boleh ikut dirender"
    );
    s2.unwrap().set(9);
    assert!(rt1.update_if_dirty().is_empty());
    assert_eq!(
        rt2.update_if_dirty(),
        vec![SetText {
            id: 1,
            text: "9".into()
        }]
    );
}

#[test]
fn detached_signal_notifies_all_runtimes() {
    let shared = Signal::new(1);
    let (a, b) = (shared.clone(), shared.clone());
    let mut rt1 = Runtime::with_setup(move || move || text(a.get().to_string()));
    let mut rt2 = Runtime::with_setup(move || move || text(b.get().to_string()));
    rt1.mount();
    rt2.mount();
    shared.set(2);
    assert_eq!(rt1.update_if_dirty().len(), 1);
    assert_eq!(rt2.update_if_dirty().len(), 1);
}

#[test]
fn signals_created_in_handlers_belong_to_runtime() {
    let made: std::rc::Rc<std::cell::RefCell<Option<Signal<i32>>>> = Default::default();
    let m = made.clone();
    let mut rt = Runtime::with_setup(move || {
        move || {
            let m = m.clone();
            button()
                .on_click(move || *m.borrow_mut() = Some(Signal::new(0)))
                .into()
        }
    });
    let mut other = Runtime::with_setup(|| || text("x"));
    rt.mount();
    other.mount();
    rt.dispatch(
        1,
        Event {
            name: "click".into(),
            ..Default::default()
        },
    );
    made.borrow().as_ref().unwrap().set(1);
    assert!(other.update_if_dirty().is_empty());
}

#[test]
#[should_panic(expected = "sinyal diubah (set/update) ketika nilainya sedang dibaca")]
fn set_inside_with_panics_with_clear_message() {
    let s = Signal::new(1);
    s.with(|_| s.set(2));
}

#[test]
#[should_panic(expected = "sinyal dibaca (get/with) di dalam closure `Signal::update`")]
fn get_inside_update_panics_with_clear_message() {
    let s = Signal::new(1);
    let s2 = s.clone();
    s.update(|_| {
        s2.get();
    });
}

#[test]
fn try_set_reports_busy() {
    let s = Signal::new(1);
    let r = s.with(|_| s.try_set(2));
    assert_eq!(r, Err(crate::signal::SignalBusy));
    assert_eq!(s.get(), 1);
    assert_eq!(s.try_update(|v| *v = 3), Ok(()));
    assert_eq!(s.get(), 3);
}

// --- P0 VDOM: key ganda, NodeId reuse, urutan patch (ADR-003) ---

pub(crate) fn capture_diag() -> std::rc::Rc<std::cell::RefCell<Vec<String>>> {
    let log: std::rc::Rc<std::cell::RefCell<Vec<String>>> = Default::default();
    let l = log.clone();
    crate::diag::set_sink(move |_, m| l.borrow_mut().push(m.to_string()));
    log
}

/// Bentuk pohon yang diharapkan, dalam format yang sama dengan FakeDom::render.
fn expected(n: &Node) -> String {
    match n {
        Node::Text(t) => format!("#{t}()"),
        Node::Memo(m) => expected(&(m.render)()),
        Node::Component(_) => unreachable!("expected() tidak mendukung komponen"),
        Node::Element(e) => {
            let kids: Vec<String> = e.children.iter().map(expected).collect();
            format!("{}({})", e.tag, kids.join(","))
        }
    }
}

#[test]
fn duplicate_keys_are_reported_and_still_correct() {
    let log = capture_diag();
    let items = Signal::new(vec!["a", "b"]);
    let i = items.clone();
    let view = move || -> Node {
        ul().children(i.get().into_iter().map(|s| li().key(s).child(s)))
            .into()
    };
    let v2 = view.clone();
    let mut rt = Runtime::new(view);
    let mut dom = FakeDom::default();
    dom.apply(&rt.mount());
    items.set(vec!["a", "a", "b"]);
    dom.apply(&rt.update_if_dirty());
    assert!(
        log.borrow().iter().any(|m| m.contains("key ganda \"a\"")),
        "{:?}",
        log.borrow()
    );
    let root = dom.nodes[&0].1[0];
    assert_eq!(dom.render(root), expected(&v2()));
    // Kembali ke key unik: tidak ada node yang hilang/ganda.
    items.set(vec!["b", "a"]);
    dom.apply(&rt.update_if_dirty());
    assert_eq!(dom.render(root), expected(&v2()));
}

#[test]
fn node_ids_are_reused_after_batch() {
    let flag = Signal::new(true);
    let f = flag.clone();
    let mut rt = Runtime::new(move || {
        div()
            .child(if f.get() {
                p().child("a")
            } else {
                span().child("b")
            })
            .into()
    });
    let mut dom = FakeDom::default();
    dom.apply(&rt.mount());
    for i in 0..10_000 {
        flag.set(i % 2 == 0);
        let patches = rt.update_if_dirty();
        // Di dalam satu batch, ID baru tidak boleh sama dengan ID yang dilepas.
        let created: Vec<u32> = patches
            .iter()
            .filter_map(|p| match p {
                CreateElement { id, .. } | CreateText { id, .. } => Some(*id),
                _ => None,
            })
            .collect();
        if let Some(Replace { old, .. }) = patches.iter().find(|p| matches!(p, Replace { .. })) {
            assert!(
                !created.contains(old),
                "ID {old} dipakai ulang di batch yang sama"
            );
        }
        dom.apply(&patches);
    }
    assert!(
        rt.allocated_ids() <= 8,
        "ID terus bertambah: {}",
        rt.allocated_ids()
    );
    let root = dom.nodes[&0].1[0];
    assert_eq!(dom.render(root), "div(span(#b()))");
}

#[test]
#[should_panic(expected = "NodeId habis")]
fn node_id_overflow_panics_explicitly() {
    let mut rt = Runtime::new(|| div().child("a").into());
    rt.set_next_id_for_test(u32::MAX - 1);
    rt.mount();
}

#[test]
fn patch_order_children_complete_before_attach() {
    let mut rt = Runtime::new(|| {
        div()
            .attr("id", "x")
            .on_click(|| {})
            .child(span().child("t"))
            .into()
    });
    let p = rt.mount();
    assert_eq!(
        p,
        vec![
            CreateElement {
                id: 1,
                tag: "div".into()
            },
            SetAttr {
                id: 1,
                name: "id".into(),
                value: "x".into()
            },
            Listen {
                id: 1,
                event: "click".into()
            },
            CreateElement {
                id: 2,
                tag: "span".into()
            },
            CreateText {
                id: 3,
                text: "t".into()
            },
            Append {
                parent: 2,
                child: 3
            },
            Append {
                parent: 1,
                child: 2
            },
            Append {
                parent: 0,
                child: 1
            },
        ]
    );
}

#[test]
fn randomized_nested_tree_with_replacements() {
    // Seed dicatat agar kegagalan bisa direproduksi.
    for seed in [1u64, 42, 2026, 987654321] {
        let mut s = seed;
        let mut rnd = move |n: usize| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s % n as u64) as usize
        };
        let data: Signal<Vec<(u32, u32)>> = Signal::new((0..6).map(|k| (k, 0)).collect());
        let d = data.clone();
        let view = move || -> Node {
            section()
                .children(d.get().into_iter().map(|(k, v)| -> Node {
                    // Nilai ganjil → <p>, genap → <div>: memicu Replace saat berubah.
                    let body: Node = if v % 2 == 1 {
                        p().child(format!("{k}:{v}")).into()
                    } else {
                        div().child(span().child(k)).child(v).into()
                    };
                    if k % 3 == 0 {
                        memo((k, v), move || body.clone()).key(k).into()
                    } else {
                        li().key(k).child(body).into()
                    }
                }))
                .into()
        };
        let v2 = view.clone();
        let mut rt = Runtime::new(view);
        let mut dom = FakeDom::default();
        dom.apply(&rt.mount());
        let mut next = 100;
        for step in 0..400 {
            data.update(|v| match rnd(6) {
                0 if !v.is_empty() => {
                    let j = rnd(v.len());
                    v.remove(j);
                }
                1 => {
                    let j = rnd(v.len() + 1);
                    v.insert(j, (next, 0));
                    next += 1;
                }
                2 if v.len() > 1 => {
                    let (a, b) = (rnd(v.len()), rnd(v.len()));
                    v.swap(a, b);
                }
                3 => v.reverse(),
                _ if !v.is_empty() => {
                    let j = rnd(v.len());
                    v[j].1 += 1 + rnd(2) as u32;
                }
                _ => v.push((next, 1)),
            });
            dom.apply(&rt.update_if_dirty());
            let root = dom.nodes[&0].1[0];
            assert_eq!(
                dom.render(root),
                expected(&v2()),
                "seed={seed} langkah={step}"
            );
        }
    }
}

#[test]
fn duplicate_key_appended_at_end_is_detected() {
    let log = capture_diag();
    let items = Signal::new(vec!["a", "b"]);
    let i = items.clone();
    let view = move || -> Node {
        ul().children(i.get().into_iter().map(|s| li().key(s).child(s)))
            .into()
    };
    let v2 = view.clone();
    let mut rt = Runtime::new(view);
    let mut dom = FakeDom::default();
    dom.apply(&rt.mount());
    items.set(vec!["a", "b", "c"]); // menandai daftar sebagai unik
    dom.apply(&rt.update_if_dirty());
    items.set(vec!["a", "b", "c", "a"]); // jalur cepat append dengan key bentrok
    dom.apply(&rt.update_if_dirty());
    assert!(log.borrow().iter().any(|m| m.contains("key ganda \"a\"")));
    let root = dom.nodes[&0].1[0];
    assert_eq!(dom.render(root), expected(&v2()));
}

// --- P0 async & timer (ADR-004) ---

mod async_p0 {
    use crate::task::{self, oneshot, Canceled, TaskStatus};
    use crate::timer::{self, interval, Timer};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn abort_stops_a_pending_task() {
        let (tx, rx) = oneshot::<i32>();
        let got = Rc::new(Cell::new(0));
        let g = got.clone();
        let h = crate::spawn(async move { g.set(rx.await.unwrap()) });
        task::run_ready();
        assert_eq!(h.status(), TaskStatus::Pending);
        h.abort();
        assert_eq!(h.status(), TaskStatus::Aborted);
        assert!(
            tx.is_canceled(),
            "future (dan Receiver) harus sudah dibuang"
        );
        tx.send(5);
        task::run_ready();
        assert_eq!(got.get(), 0);
    }

    #[test]
    fn abort_from_inside_the_task() {
        let slot: Rc<RefCell<Option<crate::TaskHandle>>> = Default::default();
        let s = slot.clone();
        let (_tx, rx) = oneshot::<()>();
        let h = crate::spawn(async move {
            s.borrow().as_ref().unwrap().abort();
            let _ = rx.await;
            unreachable!("tidak boleh dilanjutkan");
        });
        *slot.borrow_mut() = Some(h.clone());
        task::run_ready();
        assert_eq!(h.status(), TaskStatus::Aborted);
        assert_eq!(task::pending_count(), 0);
    }

    #[test]
    fn completion_status() {
        let h = crate::spawn(async {});
        task::run_ready();
        assert_eq!(h.status(), TaskStatus::Completed);
        assert!(h.is_finished());
    }

    #[test]
    fn wakes_are_deduplicated() {
        struct WakeMany(Rc<Cell<u32>>);
        impl std::future::Future for WakeMany {
            type Output = ();
            fn poll(
                self: std::pin::Pin<&mut Self>,
                cx: &mut std::task::Context<'_>,
            ) -> std::task::Poll<()> {
                self.0.set(self.0.get() + 1);
                if self.0.get() == 1 {
                    for _ in 0..50 {
                        cx.waker().wake_by_ref();
                    }
                    std::task::Poll::Pending
                } else {
                    std::task::Poll::Ready(())
                }
            }
        }
        let polls = Rc::new(Cell::new(0));
        crate::spawn(WakeMany(polls.clone()));
        task::run_ready();
        assert_eq!(
            polls.get(),
            2,
            "50 wake harus menghasilkan satu poll tambahan"
        );
    }

    #[test]
    fn panicking_task_is_contained() {
        let log = super::capture_diag();
        let h = crate::spawn(async { panic!("boom") });
        let ok = crate::spawn(async {});
        task::run_ready();
        assert_eq!(h.status(), TaskStatus::Panicked);
        assert_eq!(
            ok.status(),
            TaskStatus::Completed,
            "task lain tetap berjalan"
        );
        assert!(log.borrow().iter().any(|m| m.contains("panic: boom")));
    }

    #[test]
    fn dropped_sender_cancels_receiver() {
        let (tx, rx) = oneshot::<i32>();
        let out: Rc<RefCell<Option<Result<i32, Canceled>>>> = Default::default();
        let o = out.clone();
        crate::spawn(async move { *o.borrow_mut() = Some(rx.await) });
        task::run_ready();
        std::thread::spawn(move || drop(tx)).join().unwrap();
        task::run_ready();
        assert_eq!(*out.borrow(), Some(Err(Canceled)));
    }

    #[test]
    fn shutdown_aborts_tasks_and_timers() {
        let (_tx, rx) = oneshot::<()>();
        let h = crate::spawn(async move {
            let _ = rx.await;
        });
        let t = interval(10, || {});
        task::run_ready();
        task::shutdown();
        assert_eq!(h.status(), TaskStatus::Aborted);
        assert!(t.is_cancelled());
        assert_eq!(task::pending_count(), 0);
    }

    #[test]
    fn interval_zero_is_rejected() {
        let log = super::capture_diag();
        let h = interval(0, || {});
        assert!(h.is_cancelled());
        assert!(timer::take_pending().is_empty());
        assert!(log.borrow().iter().any(|m| m.contains("interval(0")));
    }

    #[test]
    fn intervals_can_be_created_any_time_and_cancelled() {
        let scheduled: Rc<RefCell<Vec<Timer>>> = Default::default();
        let before = interval(5, || {});
        let s = scheduled.clone();
        timer::set_scheduler(move |t| s.borrow_mut().push(t));
        assert_eq!(
            scheduled.borrow().len(),
            1,
            "timer sebelum scheduler ikut dijadwalkan"
        );
        let calls = Arc::new(AtomicUsize::new(0));
        let c = calls.clone();
        let after = interval(7, move || {
            c.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(scheduled.borrow().len(), 2);
        let t = scheduled.borrow()[1].clone();
        assert_eq!(t.ms, 7);
        (t.callback)();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        after.cancel();
        assert!(t.is_cancelled());
        assert!(!before.is_cancelled());
        timer::clear_scheduler();
        timer::cancel_all();
        assert!(before.is_cancelled());
    }
}

mod policy_p0 {
    use super::capture_diag;
    use crate::policy::{check_attr, check_tag, Violation};
    use crate::prelude::*;
    use crate::runtime::Patch;
    use crate::{ssr, Runtime};

    #[test]
    fn tag_and_attr_validation() {
        assert!(check_tag("div").is_ok());
        assert!(check_tag("my-widget").is_ok());
        for bad in ["", "1a", "a b", "a>b", "img/", "<x"] {
            assert!(
                matches!(check_tag(bad), Err(Violation::InvalidTag(_))),
                "{bad}"
            );
        }
        assert!(matches!(
            check_tag("SCRIPT"),
            Err(Violation::ForbiddenTag(_))
        ));
        assert!(check_attr("class", "x").is_ok());
        assert!(check_attr("data-id", "1").is_ok());
        assert!(check_attr("aria-label", "x").is_ok());
        assert!(check_attr("href", "https://contoh.id").is_ok());
        assert!(check_attr("href", "#/tentang").is_ok());
        assert!(matches!(
            check_attr("onclick", "x()"),
            Err(Violation::EventAttr(_))
        ));
        assert!(matches!(
            check_attr("OnLoad", "x()"),
            Err(Violation::EventAttr(_))
        ));
        assert!(matches!(
            check_attr("srcdoc", "<b>"),
            Err(Violation::RawHtmlAttr(_))
        ));
        for bad in ["x\"y", "a b", "a=b", "", "a>"] {
            assert!(
                matches!(check_attr(bad, ""), Err(Violation::InvalidAttrName(_))),
                "{bad}"
            );
        }
        for url in [
            "javascript:alert(1)",
            " JavaScript:alert(1)",
            "java\tscript:alert(1)",
            "jav\u{0}ascript:x",
            "vbscript:x",
            "data:text/html,<b>",
        ] {
            assert!(
                matches!(check_attr("href", url), Err(Violation::UnsafeUrl { .. })),
                "{url:?}"
            );
            assert!(check_attr("src", url).is_err());
            assert!(check_attr("formaction", url).is_err());
        }
        // Atribut non-URL boleh berisi teks apa pun (di-escape saat render).
        assert!(check_attr("title", "javascript:ok").is_ok());
        assert!(check_attr("src", "data:image/png;base64,AAAA").is_ok());
    }

    #[test]
    fn ssr_escapes_and_drops_unsafe() {
        let log = capture_diag();
        let n: Node = div()
            .attr("title", "\"><script>")
            .attr("onclick", "alert(1)")
            .child(a().attr("href", "javascript:alert(1)").child("<b>&"))
            .child(el("script").child("alert(1)"))
            .into();
        let html = ssr::render_to_string(&n);
        assert_eq!(
            html,
            "<div title=\"&quot;&gt;&lt;script&gt;\"><a>&lt;b&gt;&amp;</a>\
             <nusa-blocked></nusa-blocked></div>"
        );
        assert_eq!(log.borrow().len(), 3, "{:?}", log.borrow());
        assert!(ssr::try_render_to_string(&n).is_err());
        let ok: Node = p().attr("class", "x").child("aman").into();
        assert_eq!(
            ssr::try_render_to_string(&ok).unwrap(),
            "<p class=\"x\">aman</p>"
        );
    }

    #[test]
    fn ssr_page_style_cannot_escape() {
        let page = ssr::render_page("<t>", "a{} </style><script>x()</script>", &text("hi"));
        assert!(!page.contains("</style><script>"));
        assert_eq!(page.matches("</style>").count(), 1);
        assert!(page.contains("<title>&lt;t&gt;</title>"));
    }

    #[test]
    fn runtime_never_emits_unsafe_patches() {
        let _log = capture_diag();
        let bad = Signal::new(true);
        let b = bad.clone();
        let mut rt = Runtime::new(move || {
            let url = if b.get() { "javascript:x()" } else { "/aman" };
            div()
                .attr("onmouseover", "x()")
                .child(a().attr("href", url).child("tautan"))
                .child(el(if b.get() { "script" } else { "span" }).child("isi"))
                .into()
        });
        let check = |ps: &[Patch]| {
            for p in ps {
                match p {
                    Patch::SetAttr { name, value, .. } => {
                        assert!(check_attr(name, value).is_ok(), "{p:?}")
                    }
                    Patch::CreateElement { tag, .. } => assert!(check_tag(tag).is_ok(), "{p:?}"),
                    _ => {}
                }
            }
        };
        let first = rt.mount();
        check(&first);
        assert!(!first
            .iter()
            .any(|p| matches!(p, Patch::CreateText { text, .. } if text == "isi")));
        bad.set(false);
        let second = rt.update_if_dirty();
        check(&second);
        assert!(second
            .iter()
            .any(|p| matches!(p, Patch::SetAttr { name, value, .. } if name == "href" && value == "/aman")));
        bad.set(true);
        let third = rt.update_if_dirty();
        check(&third);
        assert!(third
            .iter()
            .any(|p| matches!(p, Patch::RemoveAttr { name, .. } if name == "href")));
    }
}

#[test]
fn app_id_validation() {
    use crate::{validate_app_id, Config};
    for ok in [
        "com.contoh.todo",
        "todo-nusa",
        "a",
        "dev.nusa.showcase",
        "app_1",
    ] {
        assert!(validate_app_id(ok).is_ok(), "{ok}");
    }
    for bad in [
        "", "..", "../etc", "a/b", "a\\b", ".a", "a.", "a..b", "-a", "a b", "a:b", "%2e%2e", "é",
        "C:",
    ] {
        assert!(validate_app_id(bad).is_err(), "{bad:?}");
    }
    assert!(validate_app_id(&"a".repeat(129)).is_err());
    // app_id turunan dari judul selalu valid.
    for title in ["Todo Nusa", "--", "", "Aplikasi ✨ Keren", "../../x"] {
        let c = Config::new(title);
        assert!(c.validate().is_ok(), "{title:?} -> {:?}", c.app_id);
    }
    assert_eq!(Config::new("Todo Nusa").app_id, "todo-nusa");
}
