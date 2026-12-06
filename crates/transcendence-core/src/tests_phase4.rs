//! Fase 4: utilitas TestApp (selektor, assertion, jam palsu, cleanup per
//! komponen).

use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

use crate::node::{el, Node};
use crate::prelude::*;
use crate::testing::TestApp;

fn list() -> impl FnMut() -> Node {
    move || {
        el("main")
            .child(
                el("ul")
                    .class("daftar")
                    .child(
                        el("li")
                            .class("item aktif")
                            .attr("data-id", "1")
                            .child("satu"),
                    )
                    .child(el("li").class("item").attr("data-id", "2").child("dua"))
                    .child(
                        el("li")
                            .class("item")
                            .child(el("ul").child(el("li").id("dalam").child("tiga"))),
                    ),
            )
            .child(el("p").attr("title", "a b").child("bawah"))
            .into()
    }
}

#[test]
fn compound_descendant_and_child_selectors() {
    let app = TestApp::new(list);
    assert_eq!(app.count("li"), 4);
    assert_eq!(app.count("ul.daftar > li"), 3, "anak langsung saja");
    assert_eq!(app.count("ul.daftar li"), 4, "semua keturunan");
    assert_eq!(app.count("main li.item"), 3);
    assert_eq!(app.count("li.item.aktif"), 1);
    assert_eq!(app.count("li[data-id]"), 2);
    assert_eq!(app.text("li.item[data-id=\"2\"]").as_deref(), Some("dua"));
    assert_eq!(app.text("p[title='a b']").as_deref(), Some("bawah"));
    assert_eq!(app.text("li li").as_deref(), Some("tiga"));
    assert_eq!(app.count("main > li"), 0);
    assert_eq!(app.count("*"), 8);
    assert_eq!(app.texts("ul.daftar > li[data-id]"), ["satu", "dua"]);
    // Selektor sederhana yang dipakai sejak Fase 3 tetap berfungsi.
    assert!(app.exists("#dalam") && app.exists(".aktif") && app.exists("[data-id=1]"));
}

#[test]
#[should_panic(expected = "selektor \"a:hover\" tidak valid")]
fn invalid_selector_panics_instead_of_silently_matching_nothing() {
    TestApp::new(list).exists("a:hover");
}

fn panic_message(f: impl FnOnce()) -> String {
    let e = catch_unwind(AssertUnwindSafe(f)).expect_err("harus gagal");
    e.downcast_ref::<String>().cloned().unwrap_or_default()
}

#[test]
fn assertions_report_the_selector_values_and_html() {
    let app = TestApp::new(list);
    app.assert_text("#dalam", "tiga");
    app.assert_count("li", 4);
    app.assert_exists("ul.daftar");
    app.assert_missing("table");
    app.assert_attr("p", "title", Some("a b"));
    app.assert_attr("p", "id", None);

    let m = panic_message(|| app.assert_text("#dalam", "empat"));
    assert!(m.contains("teks \"#dalam\" salah"), "{m}");
    assert!(
        m.contains("diharapkan: \"empat\"") && m.contains("sebenarnya: \"tiga\""),
        "{m}"
    );
    assert!(m.contains(r#"HTML: <main><ul class="daftar">"#), "{m}");
    let m = panic_message(|| app.assert_count("li", 3));
    assert!(
        m.contains("diharapkan: 3") && m.contains("sebenarnya: 4"),
        "{m}"
    );
    let m = panic_message(|| app.assert_missing("li"));
    assert!(m.contains("ditemukan 4"), "{m}");
    let m = panic_message(|| app.assert_text("#x", "?"));
    assert!(m.contains("tidak ada elemen \"#x\""), "{m}");
}

#[test]
fn assertion_html_is_truncated_on_a_char_boundary() {
    let app = TestApp::new(|| move || el("p").child("é".repeat(5000)).into());
    let m = panic_message(|| app.assert_text("p", ""));
    assert!(m.ends_with("…(dipotong)"), "{}", &m[m.len() - 40..]);
}

#[test]
fn fake_clock_runs_intervals_only_when_advanced() {
    let app = TestApp::new(|| {
        let n = Signal::new(0);
        let n2 = n.clone();
        interval(100, move || n2.update(|x| *x += 1));
        move || el("p").child(n.get()).into()
    });
    app.assert_text("p", "0");
    assert_eq!(app.active_intervals(), 1);
    app.advance(99);
    app.assert_text("p", "0");
    app.advance(1);
    app.assert_text("p", "1");
    app.advance(250); // 200 dan 300
    app.assert_text("p", "3");
    assert_eq!(app.now(), 350);
}

#[test]
fn fake_clock_orders_intervals_by_due_time() {
    let log = Rc::new(std::cell::RefCell::new(Vec::new()));
    let l = log.clone();
    let app = TestApp::new(move || {
        let (a, b) = (l.clone(), l.clone());
        interval(30, move || a.borrow_mut().push("a"));
        interval(20, move || b.borrow_mut().push("b"));
        || el("p").into()
    });
    app.advance(60);
    // b@20, a@30, b@40, a@60 dan b@60 (a dibuat lebih dulu).
    assert_eq!(*log.borrow(), ["b", "a", "b", "a", "b"]);
}

#[test]
fn interval_created_by_a_handler_starts_from_the_current_time() {
    let app = TestApp::new(|| {
        let n = Signal::new(0);
        move || {
            let n2 = n.clone();
            el("button")
                .on_click(move || {
                    let n3 = n2.clone();
                    interval(50, move || n3.update(|x| *x += 1));
                })
                .child(n.get())
                .into()
        }
    });
    app.advance(1000);
    app.click("button").unwrap();
    app.advance(49);
    app.assert_text("button", "0");
    app.advance(1);
    app.assert_text("button", "1");
}

#[test]
fn unmounting_a_component_runs_cleanup_and_stops_its_interval() {
    let cleaned = Rc::new(Cell::new(0));
    let ticks = Rc::new(Cell::new(0));
    let (c, t) = (cleaned.clone(), ticks.clone());
    let app = TestApp::new(move || {
        let show = Signal::new(true);
        move || {
            let (c, t, s) = (c.clone(), t.clone(), show.clone());
            let child = show.get().then(|| {
                component((), move |_| {
                    let t = t.clone();
                    interval(10, move || t.set(t.get() + 1));
                    on_cleanup(move || c.set(c.get() + 1));
                    || el("span").id("jam").into()
                })
            });
            el("div")
                .child(el("button").id("tutup").on_click(move || s.set(false)))
                .child(child)
                .into()
        }
    });
    app.advance(30);
    assert_eq!(ticks.get(), 3);
    app.assert_exists("#jam");
    app.click("#tutup").unwrap();
    app.assert_missing("#jam");
    assert_eq!(cleaned.get(), 1, "on_cleanup komponen dipanggil sekali");
    assert_eq!(app.active_intervals(), 0, "interval komponen dibatalkan");
    app.advance(100);
    assert_eq!(ticks.get(), 3, "tidak ada tick setelah unmount");
}

#[test]
fn dispose_cancels_root_intervals() {
    let ticks = Rc::new(Cell::new(0));
    let t = ticks.clone();
    let app = TestApp::new(move || {
        interval(10, move || t.set(t.get() + 1));
        || el("p").into()
    });
    app.advance(10);
    app.dispose();
    assert_eq!(app.active_intervals(), 0);
    app.advance(100);
    assert_eq!(ticks.get(), 1);
    assert_eq!(app.html(), "");
}
