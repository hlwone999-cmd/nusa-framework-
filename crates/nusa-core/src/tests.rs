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
            .child(button().on_click(move || c2.update(|n| *n += 1)).child("+1"))
            .into()
    });
    (count, rt)
}

#[test]
fn mount_builds_tree() {
    let (_, mut rt) = counter_app();
    let p = rt.mount();
    assert_eq!(p[0], CreateElement { id: 1, tag: "div".into() });
    assert!(p.contains(&Listen { id: 4, event: "click".into() }));
    assert_eq!(p.last(), Some(&Append { parent: 0, child: 1 }));
}

#[test]
fn click_produces_minimal_patch() {
    let (count, mut rt) = counter_app();
    rt.mount();
    let p = rt.dispatch(4, Event { name: "click".into(), ..Default::default() });
    assert_eq!(count.get(), 1);
    assert_eq!(p, vec![SetText { id: 3, text: "Nilai: 1".into() }]);
}

#[test]
fn no_change_no_patch() {
    let (_, mut rt) = counter_app();
    rt.mount();
    assert!(rt.dispatch(99, Event { name: "click".into(), ..Default::default() }).is_empty());
    assert!(rt.update_if_dirty().is_empty());
}

#[test]
fn attrs_and_listeners_diff() {
    let on = Signal::new(true);
    let o = on.clone();
    let mut rt = Runtime::new(move || {
        let b = button().class_if("aktif", o.get());
        if o.get() { b.on_click(|| {}).into() } else { b.into() }
    });
    rt.mount();
    on.set(false);
    let p = rt.update_if_dirty();
    assert_eq!(
        p,
        vec![
            RemoveAttr { id: 1, name: "class".into() },
            Unlisten { id: 1, event: "click".into() }
        ]
    );
}

#[test]
fn tag_change_replaces() {
    let flag = Signal::new(true);
    let f = flag.clone();
    let mut rt = Runtime::new(move || {
        div().child(if f.get() { p().child("a") } else { span().child("a") }).into()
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
    let mut rt = Runtime::new(move || ul().children(i.get().into_iter().map(|n| li().child(n))).into());
    rt.mount();
    items.set(vec![1, 2, 3]);
    let p = rt.update_if_dirty();
    assert!(p.contains(&Append { parent: 1, child: 6 }));
    items.set(vec![1]);
    let p = rt.update_if_dirty();
    assert_eq!(p.iter().filter(|x| matches!(x, Remove { .. })).count(), 2);
}

#[test]
fn keyed_list_reorders_without_recreating() {
    let items = Signal::new(vec!["a", "b", "c"]);
    let i = items.clone();
    let mut rt = Runtime::new(move || {
        ul().children(i.get().into_iter().map(|s| li().key(s).child(s))).into()
    });
    rt.mount(); // ul=1, li a=2 (txt 3), b=4 (5), c=6 (7)
    items.set(vec!["c", "a"]);
    let p = rt.update_if_dirty();
    assert!(!p.iter().any(|x| matches!(x, CreateElement { .. })));
    assert!(p.contains(&Remove { id: 4 }));
    let moves: Vec<_> = p.iter().filter(|x| matches!(x, Append { .. })).cloned().collect();
    assert_eq!(moves, vec![Append { parent: 1, child: 6 }, Append { parent: 1, child: 2 }]);

    // Menambah di akhir tidak memindahkan yang lama.
    items.set(vec!["c", "a", "d"]);
    let p = rt.update_if_dirty();
    let moves: Vec<_> = p.iter().filter(|x| matches!(x, Append { parent: 1, .. })).collect();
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

#[test]
fn wire_roundtrip() {
    let json = wire::patches_to_json(&[
        CreateElement { id: 1, tag: "div".into() },
        SetText { id: 2, text: "a\"</script>\n".into() },
        Append { parent: 0, child: 1 },
    ]);
    assert_eq!(json, "[[\"el\",1,\"div\"],[\"st\",2,\"a\\\"\\u003c/script>\\n\"],[\"ap\",0,1]]");
    let (id, e) = wire::decode_event("7\x1finput\x1fhalo\x1f0\x1f").unwrap();
    assert_eq!((id, e.name.as_str(), e.value.as_str(), e.checked), (7, "input", "halo", false));
    assert!(wire::decode_event("x").is_none());
}
