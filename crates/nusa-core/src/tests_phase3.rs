//! Regression test Fase 3: router, SSR, kontrak renderer, capability.

use std::cell::RefCell;
use std::rc::Rc;

use crate::node::{el, text, Event, Node};
use crate::router::{self, match_path, normalize, percent_decode, url, Location, Query, Router};
use crate::runtime::Patch;
use crate::tests::capture_diag;
use crate::Runtime;

// ---------------------------------------------------------------------------
// Router
// ---------------------------------------------------------------------------

fn route_event(path: &str) -> Event {
    Event {
        name: "route".into(),
        value: path.into(),
        ..Default::default()
    }
}

/// Runtime yang merender `make()` dan menyimpan HTML hasilnya.
fn app(make: impl Fn() -> Node + 'static) -> (Runtime, Rc<RefCell<String>>) {
    let out = Rc::new(RefCell::new(String::new()));
    let o = out.clone();
    let mut rt = Runtime::new(move || {
        let n = make();
        *o.borrow_mut() = crate::ssr::render_to_string(&n);
        n
    });
    rt.mount();
    (rt, out)
}

#[test]
fn routes_are_normalized_with_a_trailing_slash_policy() {
    for (raw, want) in [
        ("", "/"),
        ("#", "/"),
        ("#/", "/"),
        ("a", "/a"),
        ("/a/", "/a"),
        ("//a//b/", "/a/b"),
        ("/a?", "/a"),
        ("/a/?x=1", "/a?x=1"),
        ("/?q=1", "/?q=1"),
        ("#/user/7?tab=a&b=", "/user/7?tab=a&b="),
        // Bentuk kanonis = yang dibaca dari location.hash di browser.
        ("/satu dua?q=a b", "/satu%20dua?q=a%20b"),
        ("/€/x%20y", "/%E2%82%AC/x%20y"),
        ("/a{b}|c\"<>`^", "/a%7Bb%7D%7Cc%22%3C%3E%60%5E"),
    ] {
        assert_eq!(normalize(want), want, "idempoten: {want:?}");
        assert_eq!(normalize(raw), want, "{raw:?}");
    }
}

#[test]
fn percent_encoding_round_trips_through_url_and_query() {
    assert_eq!(percent_decode("Budi%20S", false), "Budi S");
    assert_eq!(percent_decode("a+b", false), "a+b");
    assert_eq!(percent_decode("a+b", true), "a b");
    assert_eq!(percent_decode("%E2%82%AC", false), "€");
    assert_eq!(
        percent_decode("100%", false),
        "100%",
        "% di akhir dibiarkan"
    );
    assert_eq!(
        percent_decode("%zz%2", false),
        "%zz%2",
        "% tidak valid dibiarkan"
    );
    assert_eq!(
        percent_decode("%FF", false),
        "\u{FFFD}",
        "bukan UTF-8 → U+FFFD"
    );

    let u = url("/cari/", &[("q", "kopi susu"), ("a&b", "=/?#"), ("e", "€")]);
    assert_eq!(u, "/cari?q=kopi%20susu&a%26b=%3D%2F%3F%23&e=%E2%82%AC");
    let loc = Location::parse(&u);
    assert_eq!(loc.path, "/cari");
    assert_eq!(loc.query.get("q"), Some("kopi susu"));
    assert_eq!(loc.query.get("a&b"), Some("=/?#"));
    assert_eq!(loc.query.get("e"), Some("€"));
    assert_eq!(loc.query.get("tidak"), None);

    let q = Query::parse("tag=a&tag=b&kosong&x=1+2");
    assert_eq!(q.get_all("tag").collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(q.get("kosong"), Some(""));
    assert_eq!(q.get("x"), Some("1 2"));
    assert!(Query::parse("").is_empty());
}

#[test]
fn params_are_decoded_and_static_segments_match_encoded_paths() {
    let p = match_path("/user/:id", "/user/Budi%20S%2Fx").unwrap();
    assert_eq!(p.get("id"), "Budi S/x");
    assert!(match_path("/café", "/caf%C3%A9").is_some());
    assert_eq!(
        match_path("/file/*", "/file/a%20b/c").unwrap().get("*"),
        "a b/c"
    );
    assert!(match_path("/a", "/a/").is_some(), "trailing slash");
    assert!(match_path("/a/:x", "/a").is_none());
}

#[test]
fn query_and_location_are_readable_in_render() {
    let (mut rt, out) = app(|| {
        let l = router::location();
        text(format!(
            "{}|{}",
            l.path,
            router::query().get("q").unwrap_or("-")
        ))
    });
    rt.dispatch(0, route_event("/cari/?q=kopi%20susu"));
    assert_eq!(*out.borrow(), "/cari|kopi susu");
    assert_eq!(rt.route(), "/cari?q=kopi%20susu");
}

#[test]
fn link_is_active_regardless_of_query_and_trailing_slash() {
    let (mut rt, out) = app(|| el("nav").child(router::link("/produk/", "P")).into());
    rt.dispatch(0, route_event("/produk?hal=2"));
    assert_eq!(
        *out.borrow(),
        r##"<nav><a href="#/produk" class="aktif">P</a></nav>"##
    );
    rt.dispatch(0, route_event("/lain"));
    assert_eq!(*out.borrow(), r##"<nav><a href="#/produk">P</a></nav>"##);
}

fn shop() -> Node {
    Router::new()
        .route("/", |_| text("beranda"))
        .redirect("/u/:id", "/user/:id")
        .redirect("/lama", "/")
        .route("/user/:id", |p| text(format!("user {}", p.get("id"))))
        .guard("/admin/*", |_| {
            if router::query().get("token") == Some("rahasia") {
                Ok(())
            } else {
                Err("/login".into())
            }
        })
        .route("/login", |_| text("login"))
        .nest(
            "/admin",
            Router::new()
                .route("/", |_| text("dasbor"))
                .route("/user/:uid", |p| {
                    text(format!("admin user {}", p.get("uid")))
                })
                .layout(|n| el("main").child(n).into()),
        )
        .nest(
            "/toko/:toko",
            Router::new()
                .route("/barang/:id", |p| {
                    text(format!("{} barang {}", p.get("toko"), p.get("id")))
                })
                .fallback(|| text("barang tidak ada")),
        )
        .layout(|n| el("div").child(n).into())
        .fallback(|| text("404"))
        .view()
}

fn render_at(rt: &mut Runtime, path: &str) -> Vec<Patch> {
    let mut p = rt.dispatch(0, route_event(path));
    p.extend(rt.update_if_dirty());
    p
}

#[test]
fn redirects_replace_history_and_carry_params_and_query() {
    let (mut rt, out) = app(shop);
    let p = render_at(&mut rt, "/u/Ani%20B?tab=x");
    assert_eq!(*out.borrow(), "<div>user Ani B</div>");
    assert_eq!(rt.route(), "/user/Ani%20B?tab=x");
    assert!(
        p.contains(&Patch::Navigate {
            path: "/user/Ani%20B?tab=x".into(),
            replace: true
        }),
        "redirect memakai replace: {p:?}"
    );
    render_at(&mut rt, "/lama");
    assert_eq!(*out.borrow(), "<div>beranda</div>");
}

#[test]
fn guards_block_or_allow_a_subtree() {
    let (mut rt, out) = app(shop);
    let p = render_at(&mut rt, "/admin/user/3");
    assert_eq!(*out.borrow(), "<div>login</div>");
    assert_eq!(rt.route(), "/login");
    assert!(p.contains(&Patch::Navigate {
        path: "/login".into(),
        replace: true
    }));
    render_at(&mut rt, "/admin/user/3?token=rahasia");
    assert_eq!(*out.borrow(), "<div><main>admin user 3</main></div>");
    render_at(&mut rt, "/admin?token=rahasia");
    assert_eq!(*out.borrow(), "<div><main>dasbor</main></div>");
}

#[test]
fn nested_routers_inherit_prefix_params_and_fallbacks() {
    let (mut rt, out) = app(shop);
    render_at(&mut rt, "/toko/kopi%20kita/barang/9");
    assert_eq!(*out.borrow(), "<div>kopi kita barang 9</div>");
    render_at(&mut rt, "/toko/a/zzz");
    assert_eq!(
        *out.borrow(),
        "<div>barang tidak ada</div>",
        "fallback anak"
    );
    render_at(&mut rt, "/admin/zzz?token=rahasia");
    assert_eq!(
        *out.borrow(),
        "<div>404</div>",
        "anak tanpa fallback → fallback induk"
    );
}

#[test]
fn redirect_loops_stop_with_a_diagnostic() {
    let diags = capture_diag();
    let (mut rt, out) = app(|| {
        Router::new()
            .redirect("/a", "/b")
            .redirect("/b", "/a")
            .fallback(|| text("404"))
            .view()
    });
    render_at(&mut rt, "/a");
    assert_eq!(*out.borrow(), "404");
    assert!(
        diags.borrow().iter().any(|d| d.contains("berputar")),
        "{:?}",
        diags.borrow()
    );
}

#[test]
fn navigate_replace_back_and_forward_emit_history_commands() {
    let (mut rt, _out) = app(|| {
        el("div")
            .child(
                el("button")
                    .attr("id", "n")
                    .on_click(|| router::navigate("/x/")),
            )
            .child(
                el("button")
                    .attr("id", "r")
                    .on_click(|| router::replace("/y")),
            )
            .child(el("button").attr("id", "b").on_click(router::back))
            .child(el("button").attr("id", "f").on_click(router::forward))
            .into()
    });
    let click = || Event {
        name: "click".into(),
        ..Default::default()
    };
    // id tombol: div=1, tombol 2..5 (teks tidak ada).
    let ids: Vec<u32> = (2..=5).collect();
    let p = rt.dispatch(ids[0], click());
    assert!(p.contains(&Patch::Navigate {
        path: "/x".into(),
        replace: false
    }));
    let p = rt.dispatch(ids[1], click());
    assert!(p.contains(&Patch::Navigate {
        path: "/y".into(),
        replace: true
    }));
    assert_eq!(rt.dispatch(ids[2], click()), vec![Patch::Go { delta: -1 }]);
    assert_eq!(rt.dispatch(ids[3], click()), vec![Patch::Go { delta: 1 }]);
    assert_eq!(
        crate::wire::patches_to_json(&[
            Patch::Navigate {
                path: "/y".into(),
                replace: true
            },
            Patch::Go { delta: -1 }
        ]),
        r#"[["nav",1,"/y"],["go",0,"-1"]]"#
    );
}

// ---------------------------------------------------------------------------
// SSR
// ---------------------------------------------------------------------------

#[test]
fn unsafe_inline_styles_are_rejected_in_ssr_and_dom() {
    use crate::policy::{check_attr, Violation};
    for bad in [
        "width: expression(alert(1))",
        "background:url(javascript:alert(1))",
        "background:url( J a v a S c r i p t :x)",
        "x:ex/**/pression(1)",
        "x:exp\\ression(1)",
        "behavior: url(x.htc)",
        "-moz-binding:url(x)",
        "color:red</style><script>",
        "a:b<!--",
    ] {
        assert!(
            matches!(check_attr("style", bad), Err(Violation::UnsafeStyle(_))),
            "{bad:?}"
        );
    }
    for ok in [
        "color: red; margin: 0 auto",
        "background:url(/img/a.png)",
        "background-image:url(data:image/png;base64,AAAA)",
        "font-family:'Expression Sans'",
    ] {
        assert!(check_attr("style", ok).is_ok(), "{ok:?}");
    }
    let n: Node = el("p").attr("style", "x:expression(1)").child("a").into();
    assert_eq!(crate::ssr::render_to_string(&n), "<p>a</p>");
    assert!(crate::ssr::try_render_to_string(&n).is_err());
    // Jalur DOM memakai kebijakan yang sama.
    let mut rt = Runtime::new(|| el("p").attr("style", "x:expression(1)").into());
    assert!(!rt
        .mount()
        .iter()
        .any(|p| matches!(p, Patch::SetAttr { name, .. } if name == "style")));
}

#[test]
fn page_metadata_is_escaped_and_trusted_inputs_are_explicit() {
    use crate::ssr::{Page, TrustedCss, TrustedHtml};
    let body: Node = el("main").child("<isi>").into();
    let html = Page::new("A & <B>")
        .lang("id")
        .meta("description", "\"kutip\" <b>")
        .property("og:title", "Judul")
        .css(TrustedCss::from_trusted(
            "a::after{content:'</style><script>'}",
        ))
        .head(TrustedHtml::from_trusted(
            r#"<link rel="icon" href="/i.png">"#,
        ))
        .render(&body);
    assert!(
        html.starts_with(r#"<!DOCTYPE html><html lang="id"><head>"#),
        "{html}"
    );
    assert!(html.contains("<title>A &amp; &lt;B&gt;</title>"));
    assert!(html.contains(r#"<meta name="description" content="&quot;kutip&quot; &lt;b&gt;">"#));
    assert!(html.contains(r#"<meta property="og:title" content="Judul">"#));
    assert!(html.contains(r#"<style>a::after{content:'<\/style><script>'}</style>"#));
    assert!(html.contains(r#"<link rel="icon" href="/i.png"></head>"#));
    assert!(html.ends_with("<body><main>&lt;isi&gt;</main></body></html>"));
    // lang tidak valid diabaikan
    let html = Page::new("x").lang("id\" onload=\"x").render(&text(""));
    assert!(html.starts_with("<!DOCTYPE html><html><head>"));
    // render_page lama tetap menghasilkan dokumen yang sama bentuknya.
    assert_eq!(
        crate::ssr::render_page("T", "b{}", &text("x")),
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" \
         content=\"width=device-width,initial-scale=1\"><title>T</title><style>b{}</style>\
         </head><body>x</body></html>"
    );
}

#[test]
fn render_route_renders_each_page_in_isolation() {
    use crate::node::component;
    let site = || {
        Router::new()
            .route("/", |_| text("beranda"))
            .route("/produk/:id", |p| {
                let id = p.get("id").to_string();
                // Komponen di dalam halaman membaca route yang sama.
                component((), move |_| {
                    let id = id.clone();
                    move || text(format!("produk {id} @ {}", router::path()))
                })
                .into()
            })
            .redirect("/p/:id", "/produk/:id")
            .fallback(|| text("404"))
            .view()
    };
    assert_eq!(crate::ssr::render_route("/", site), "beranda");
    assert_eq!(
        crate::ssr::render_route("/produk/Kopi%20Susu", site),
        "produk Kopi Susu @ /produk/Kopi%20Susu"
    );
    assert_eq!(crate::ssr::render_route("/zzz", site), "404");
    assert_eq!(
        crate::ssr::render_route("/p/7", site),
        "produk 7 @ /produk/7",
        "redirect diikuti saat render statis"
    );
    // Route global/runtime lain tidak berubah.
    assert_eq!(router::current(), "/");
    let page = crate::ssr::Page::new("P").render_route("/produk/1", site);
    assert!(page.contains("<body>produk 1 @ /produk/1</body>"));
}

// ---------------------------------------------------------------------------
// Kontrak renderer: Driver + TestRenderer + TestApp (ADR-005)
// ---------------------------------------------------------------------------

mod renderer_contract {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use crate::node::{el, text, Node};
    use crate::prelude::*;
    use crate::renderer::{Driver, Incoming, RenderError, Renderer};
    use crate::router::{self, url, Router};
    use crate::runtime::Patch;
    use crate::testing::{TestApp, TestError};
    use crate::tests::capture_diag;
    use crate::Runtime;

    fn counter() -> impl FnMut() -> Node {
        let n = Signal::new(0);
        move || {
            let n2 = n.clone();
            el("div")
                .id("kotak")
                .on_click(move || n2.update(|x| *x += 1))
                .child(el("span").id("isi").child(format!("n={}", n.get())))
                .into()
        }
    }

    #[test]
    fn test_app_clicks_bubble_to_the_nearest_listener() {
        let app = TestApp::new(counter);
        assert_eq!(app.text("#isi").as_deref(), Some("n=0"));
        // Klik pada <span> menggelembung ke <div on_click>.
        app.click("#isi").unwrap();
        app.click("#kotak").unwrap();
        assert_eq!(app.text("#isi").as_deref(), Some("n=2"));
        assert_eq!(
            app.html(),
            r#"<div id="kotak"><span id="isi">n=2</span></div>"#
        );
        assert_eq!(
            app.click("#tidak-ada"),
            Err(TestError::NotFound("#tidak-ada".into()))
        );
        assert!(matches!(
            app.input("#isi", "x"),
            Err(TestError::NoListener { .. })
        ));
    }

    #[test]
    fn test_app_input_check_and_key_reach_handlers() {
        let app = TestApp::new(|| {
            let v = Signal::new(String::new());
            let c = Signal::new(false);
            let k = Signal::new(String::new());
            move || {
                let (v2, c2, k2) = (v.clone(), c.clone(), k.clone());
                el("form")
                    .child(el("input").id("nama").on_input(move |s| v2.set(s)))
                    .child(el("input").id("cek").on_toggle(move |b| c2.set(b)))
                    .child(el("input").id("tombol").on_key(move |k| k2.set(k)))
                    .child(el("p").id("hasil").child(format!(
                        "{}|{}|{}",
                        v.get(),
                        c.get(),
                        k.get()
                    )))
                    .into()
            }
        });
        app.input("#nama", "Ani").unwrap();
        app.check("#cek", true).unwrap();
        app.key("#tombol", "Enter").unwrap();
        assert_eq!(app.text("#hasil").as_deref(), Some("Ani|true|Enter"));
    }

    fn routed() -> impl FnMut() -> Node {
        || {
            Router::new()
                .route("/", |_| text("beranda"))
                .route("/item/:id", |p| {
                    text(format!(
                        "item {} {}",
                        p.get("id"),
                        router::query().get("q").unwrap_or("-")
                    ))
                })
                .redirect("/lama", "/item/baru")
                .view()
        }
    }

    #[test]
    fn test_app_history_matches_the_webview_and_browser() {
        // Urutan yang sama dengan E2E web/desktop (tests/e2e/*): navigasi,
        // redirect (replace), back, forward.
        let app = TestApp::new(routed);
        assert_eq!(app.html(), "beranda");
        router::navigate(&url("/item/satu dua", &[("q", "a b")]));
        app.settle();
        assert_eq!(app.html(), "item satu dua a b");
        assert_eq!(app.route(), "/item/satu%20dua?q=a%20b");

        app.navigate("/lama");
        assert_eq!(app.html(), "item baru -");
        assert_eq!(app.route(), "/item/baru");
        let (hist, pos) = app.history();
        assert_eq!(hist, ["/", "/item/satu%20dua?q=a%20b", "/item/baru"]);
        assert_eq!(pos, 2, "redirect mengganti entri /lama, bukan menambah");

        app.back();
        assert_eq!(app.html(), "item satu dua a b");
        router::forward();
        app.settle();
        assert_eq!(app.html(), "item baru -");
        router::back();
        app.settle();
        app.back();
        assert_eq!(app.html(), "beranda");
        app.back(); // di awal riwayat: tidak ada efek
        assert_eq!(app.route(), "/");
        app.forward();
        assert_eq!(app.route(), "/item/satu%20dua?q=a%20b");
    }

    #[test]
    fn test_app_answers_js_eval_through_the_wire() {
        let app = TestApp::new(|| {
            let out = Signal::new(String::from("menunggu"));
            let o = out.clone();
            crate::task::spawn(async move {
                let a = crate::js::eval("navigator.platform").await;
                let b = crate::js::eval("throw 1").await;
                o.set(format!("{a:?} {b:?}"));
            });
            move || el("p").child(out.get()).into()
        });
        // Bawaan: eval gagal dengan pesan jelas.
        assert!(
            app.text("p").unwrap().contains("tidak tersedia"),
            "{}",
            app.html()
        );

        let app = TestApp::new(|| {
            let out = Signal::new(String::from("menunggu"));
            let o = out.clone();
            crate::task::spawn(async move {
                let a = crate::js::eval("navigator.platform").await;
                o.set(format!("{a:?}"));
            });
            move || el("p").child(out.get()).into()
        });
        // Belum ada jawaban → handler dipasang lalu pesan baru diproses.
        // (Aplikasi pertama sudah membuktikan jalur gagal; yang kedua sudah
        // selesai juga karena settle() di new() menjawab dengan error.)
        assert!(app.text("p").unwrap().starts_with("Err("));
        assert_eq!(app.evals(), ["navigator.platform"]);

        let app = TestApp::new(|| {
            let go = Signal::new(0);
            let out = Signal::new(String::from("-"));
            move || {
                let (g, o) = (go.clone(), out.clone());
                el("button")
                    .on_click(move || {
                        let o = o.clone();
                        g.update(|x| *x += 1);
                        crate::task::spawn(async move {
                            o.set(format!("{:?}", crate::js::eval("1+1").await));
                        });
                    })
                    .child(out.get())
                    .into()
            }
        });
        app.on_eval(|code| {
            if code == "1+1" {
                Ok("2".into())
            } else {
                Err("?".into())
            }
        });
        app.click("button").unwrap();
        assert_eq!(app.text("button").as_deref(), Some(r#"Ok("2")"#));
    }

    #[test]
    fn test_app_dispose_runs_cleanup_once_and_empties_the_dom() {
        let cleaned = Rc::new(Cell::new(0));
        let c = cleaned.clone();
        let app = TestApp::new(move || {
            let c = c.clone();
            on_cleanup(move || c.set(c.get() + 1));
            || el("p").child("hai").into()
        });
        assert_eq!(app.html(), "<p>hai</p>");
        app.dispose();
        app.dispose();
        assert_eq!(cleaned.get(), 1);
        assert_eq!(app.html(), "");
        // Event setelah dispose diabaikan tanpa panic.
        assert_eq!(
            app.receive_raw("1\u{1f}click\u{1f}0\u{1f}\u{1f}"),
            Incoming::Handled
        );
    }

    #[test]
    fn malformed_messages_are_rejected_and_reported() {
        let log = capture_diag();
        let app = TestApp::new(counter);
        assert!(matches!(app.receive_raw("sampah"), Incoming::Rejected(_)));
        assert_eq!(
            app.receive_raw("0\u{1f}js-error\u{1f}0\u{1f}\u{1f}boom"),
            Incoming::JsError("boom".into())
        );
        assert_eq!(
            app.receive_raw("0\u{1f}open\u{1f}0\u{1f}\u{1f}https://contoh.id"),
            Incoming::Open("https://contoh.id".into())
        );
        assert!(!log.borrow().is_empty(), "pesan rusak dilaporkan ke diag");
        assert_eq!(app.text("#isi").as_deref(), Some("n=0"));
    }

    /// Renderer yang mencatat batch dan bisa dibuat gagal.
    #[derive(Default)]
    struct Recorder {
        batches: RefCell<Vec<Vec<Patch>>>,
        fail: Cell<bool>,
        disposed: Cell<u32>,
    }

    impl Renderer for Recorder {
        fn apply(&self, patches: &[Patch]) -> Result<(), RenderError> {
            self.batches.borrow_mut().push(patches.to_vec());
            if self.fail.get() {
                Err(RenderError::new(patches.len(), "target hilang"))
            } else {
                Ok(())
            }
        }
        fn dispose(&self) {
            self.disposed.set(self.disposed.get() + 1);
        }
    }

    #[test]
    fn render_errors_are_reported_and_the_ui_keeps_running() {
        let log = capture_diag();
        let d = Driver::new(Runtime::new(counter()), Recorder::default());
        d.renderer().fail.set(true);
        d.mount();
        assert!(
            log.borrow()
                .iter()
                .any(|m| m.contains("patch gagal diterapkan")),
            "{:?}",
            log.borrow()
        );
        d.renderer().fail.set(false);
        // Elemen #kotak = node pertama yang dibuat; cari dari batch awal.
        let id = d.renderer().batches.borrow()[0]
            .iter()
            .find_map(|p| match p {
                Patch::Listen { id, .. } => Some(*id),
                _ => None,
            })
            .unwrap();
        d.receive(&format!("{id}\u{1f}click\u{1f}0\u{1f}\u{1f}"));
        let last = d.renderer().batches.borrow().last().cloned().unwrap();
        assert!(
            last.iter()
                .any(|p| matches!(p, Patch::SetText { text, .. } if text == "n=1")),
            "{last:?}"
        );
    }

    #[test]
    fn on_mount_waits_for_ready_when_the_target_asks_for_it() {
        let mounted = Rc::new(Cell::new(0));
        let m = mounted.clone();
        let d = Driver::new(
            Runtime::with_setup(move || {
                let m = m.clone();
                on_mount(move || m.set(m.get() + 1));
                || el("p").into()
            }),
            Recorder::default(),
        )
        .wait_for_ready();
        let initial = d.initial_patches();
        assert!(!initial.is_empty());
        d.update();
        assert_eq!(mounted.get(), 0, "belum ready");
        assert_eq!(
            d.receive("0\u{1f}ready\u{1f}0\u{1f}\u{1f}"),
            Incoming::Handled
        );
        assert!(d.is_ready());
        assert_eq!(mounted.get(), 1);
        d.dispose();
        drop(d);
    }

    #[test]
    fn dispose_reaches_the_renderer_exactly_once_even_on_drop() {
        let r = Rc::new(Recorder::default());
        struct Shared(Rc<Recorder>);
        impl Renderer for Shared {
            fn apply(&self, p: &[Patch]) -> Result<(), RenderError> {
                self.0.apply(p)
            }
            fn dispose(&self) {
                self.0.dispose()
            }
        }
        let d = Driver::new(Runtime::new(counter()), Shared(r.clone()));
        d.mount();
        d.dispose();
        assert!(d.is_disposed());
        d.update();
        let n = r.batches.borrow().len();
        drop(d);
        assert_eq!(r.disposed.get(), 1);
        assert_eq!(
            r.batches.borrow().len(),
            n,
            "tidak ada apply setelah dispose"
        );
    }

    /// Renderer yang memicu event sinkron di dalam `apply` (mis. `focus`):
    /// runtime tidak sedang dipinjam, jadi event itu diproses.
    #[test]
    fn events_fired_synchronously_during_apply_are_not_lost() {
        struct Reentrant {
            driver: RefCell<Option<Rc<Driver<Reentrant2>>>>,
        }
        struct Reentrant2(Rc<Reentrant>, Cell<bool>);
        impl Renderer for Reentrant2 {
            fn apply(&self, patches: &[Patch]) -> Result<(), RenderError> {
                if !self.1.replace(true) {
                    let id = patches
                        .iter()
                        .find_map(|p| match p {
                            Patch::Listen { id, .. } => Some(*id),
                            _ => None,
                        })
                        .unwrap();
                    let d = self.0.driver.borrow().clone().unwrap();
                    d.receive(&format!("{id}\u{1f}click\u{1f}0\u{1f}\u{1f}"));
                }
                Ok(())
            }
        }
        let hub = Rc::new(Reentrant {
            driver: RefCell::new(None),
        });
        let count = Rc::new(Cell::new(0));
        let c = count.clone();
        let d = Rc::new(Driver::new(
            Runtime::new(move || {
                let c = c.clone();
                el("b").on_click(move || c.set(c.get() + 1)).into()
            }),
            Reentrant2(hub.clone(), Cell::new(false)),
        ));
        *hub.driver.borrow_mut() = Some(d.clone());
        d.mount();
        assert_eq!(count.get(), 1);
        hub.driver.borrow_mut().take();
    }
}

// ---------------------------------------------------------------------------
// Capability perangkat (ADR-008)
// ---------------------------------------------------------------------------

mod capability {
    use std::cell::RefCell;
    use std::future::Future;
    use std::rc::Rc;

    use crate::device::{self, Capability, DeviceError, DeviceErrorKind, Permission};
    use crate::node::el;
    use crate::testing::TestApp;

    /// Jalankan `fut` (saat tombol diklik) di TestApp yang menjawab
    /// `js::eval` dengan `reply`. Kembalikan hasil dan kode JS yang dikirim.
    fn run<T: 'static, F: Future<Output = T> + 'static>(
        reply: impl Fn(&str) -> Result<String, String> + 'static,
        fut: F,
    ) -> (T, Vec<String>) {
        let out: Rc<RefCell<Option<T>>> = Rc::default();
        let o = out.clone();
        let fut = Rc::new(RefCell::new(Some(fut)));
        let app = TestApp::new(move || {
            move || {
                let (o, fut) = (o.clone(), fut.clone());
                el("button")
                    .on_click(move || {
                        let o = o.clone();
                        if let Some(f) = fut.borrow_mut().take() {
                            crate::task::spawn(async move {
                                *o.borrow_mut() = Some(f.await);
                            });
                        }
                    })
                    .into()
            }
        });
        app.on_eval(reply);
        app.click("button").unwrap();
        let v = out.borrow_mut().take().expect("future selesai");
        (v, app.evals())
    }

    #[test]
    fn js_error_tags_map_to_device_error_kinds() {
        for (msg, kind, text) in [
            (
                "[nusa:denied] izin ditolak",
                DeviceErrorKind::PermissionDenied,
                "izin ditolak",
            ),
            (
                "[nusa:unsupported] tidak ada",
                DeviceErrorKind::Unsupported,
                "tidak ada",
            ),
            (
                "[nusa:platform] timeout",
                DeviceErrorKind::Platform,
                "timeout",
            ),
            (
                "js::eval tidak tersedia",
                DeviceErrorKind::Platform,
                "js::eval tidak tersedia",
            ),
        ] {
            let (r, evals) = run(move |_| Err(msg.into()), device::clipboard_read());
            assert_eq!(r, Err(DeviceError::new(kind, text)), "{msg}");
            assert!(
                evals[0].contains("NotAllowedError"),
                "kode dibungkus guarded()"
            );
        }
        let e = DeviceError::new(DeviceErrorKind::PermissionDenied, "x");
        assert!(e.is_permission_denied() && !e.is_unsupported());
        let s: String = e.into();
        assert_eq!(
            s, "izin ditolak: x",
            "From<DeviceError> for String (kompatibel)"
        );
    }

    #[test]
    fn capabilities_are_detected_at_runtime() {
        let (caps, _) = run(
            |_| Ok("clipboard-write,geolocation,lain".into()),
            device::capabilities(),
        );
        assert!(caps.supports(Capability::ClipboardWrite));
        assert!(caps.supports(Capability::Geolocation));
        assert!(!caps.supports(Capability::Notifications));
        assert_eq!(caps.supported().len(), 2);
        // Pemeriksaan gagal (tidak ada halaman) → tidak ada yang didukung.
        let (caps, _) = run(|_| Err("mati".into()), device::capabilities());
        assert!(caps.supported().is_empty());
    }

    #[test]
    fn permission_states_are_explicit() {
        for (reply, want) in [
            ("granted", Ok(Permission::Granted)),
            ("denied", Ok(Permission::Denied)),
            ("prompt", Ok(Permission::Prompt)),
            ("default", Ok(Permission::Prompt)),
            ("unsupported", Ok(Permission::Unsupported)),
        ] {
            let (r, evals) = run(
                move |_| Ok(reply.into()),
                device::permission(Capability::Notifications),
            );
            assert_eq!(r, want, "{reply}");
            assert!(evals[0].contains("\"notifications\""));
        }
        let (r, _) = run(
            |_| Ok("aneh".into()),
            device::permission(Capability::Geolocation),
        );
        assert_eq!(r.unwrap_err().kind, DeviceErrorKind::Platform);
    }

    #[test]
    fn geolocation_and_vibrate_report_failures_instead_of_no_ops() {
        let (r, _) = run(|_| Ok("-6.2,106.8".into()), device::geolocation());
        assert_eq!(r, Ok((-6.2, 106.8)));
        let (r, _) = run(|_| Ok("rusak".into()), device::geolocation());
        assert_eq!(r.unwrap_err().kind, DeviceErrorKind::Platform);
        let (r, evals) = run(
            |_| Err("[nusa:unsupported] getar tidak didukung".into()),
            device::vibrate(50),
        );
        assert!(r.unwrap_err().is_unsupported());
        assert!(evals[0].contains("navigator.vibrate(50)"));
        let (r, evals) = run(
            |_| Ok(String::new()),
            device::notify("Hai \"x\"", "</script>"),
        );
        assert_eq!(r, Ok(()));
        assert!(
            evals[0].contains(&crate::js::quote("Hai \"x\"")),
            "teks di-quote"
        );
    }
}

// ---------------------------------------------------------------------------
// Jam monoton (review pra-Fase 4)
// ---------------------------------------------------------------------------

mod clock {
    use std::cell::{Cell, RefCell};

    use crate::clock::{now_ms, set_clock};
    use crate::task::{self, TaskStatus};
    use crate::tests::capture_diag;

    thread_local! {
        /// Urutan nilai yang dikembalikan sumber waktu palsu (berulang di akhir).
        static SEQ: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
        static POS: Cell<usize> = const { Cell::new(0) };
    }

    fn scripted() -> f64 {
        let i = POS.with(|p| p.replace(p.get() + 1));
        SEQ.with(|s| {
            let s = s.borrow();
            s[i.min(s.len() - 1)]
        })
    }

    fn script(values: &[f64]) {
        SEQ.with(|s| *s.borrow_mut() = values.to_vec());
        POS.with(|p| p.set(0));
        set_clock(scripted);
    }

    #[test]
    fn now_ms_never_goes_backwards_or_returns_non_finite_values() {
        // Jam dinding diundur (mis. NTP / pengguna) dan nilai rusak.
        script(&[
            1000.0,
            1005.0,
            10.0,
            f64::NAN,
            f64::INFINITY,
            1004.0,
            1010.0,
        ]);
        let got: Vec<f64> = (0..7).map(|_| now_ms().unwrap()).collect();
        assert_eq!(
            got,
            [1000.0, 1005.0, 1005.0, 1005.0, 1005.0, 1005.0, 1010.0]
        );
        assert!(got.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn slow_poll_diagnostics_are_reported_in_milliseconds() {
        let diag = capture_diag();
        // spawn membaca jam sekali (umur task), run_ready sekali sebelum dan
        // sekali sesudah poll: poll berlangsung tepat 75 ms.
        script(&[0.0, 100.0, 175.0]);
        let h = task::spawn(async {});
        task::run_ready();
        assert_eq!(h.status(), TaskStatus::Completed);
        let msgs: Vec<String> = diag
            .borrow()
            .iter()
            .filter(|m| m.contains("memblokir thread UI"))
            .cloned()
            .collect();
        assert_eq!(msgs.len(), 1, "{msgs:?}");
        assert!(msgs[0].contains(" 75 ms "), "{msgs:?}");
    }

    #[test]
    fn a_clock_jump_backwards_never_yields_negative_durations() {
        let diag = capture_diag();
        // Task dibuat pada 1000 ms, lalu jam mundur ke 10 ms di tengah poll:
        // tanpa penjaga monoton durasi poll -990 ms dan umur task -990 ms.
        script(&[1000.0, 1000.0, 10.0]);
        let h = task::spawn(async {
            task::yield_now().await;
            std::future::pending::<()>().await;
        });
        task::run_ready();
        assert!(diag.borrow().iter().all(|m| !m.contains("memblokir")));
        let age = task::snapshot()
            .into_iter()
            .find(|t| t.id == h.id())
            .and_then(|t| t.age_ms)
            .unwrap();
        assert!(age >= 0.0, "umur task {age}");
        h.abort();
    }
}

/// Audit API pra-Fase 4: `render_page` (Stable) kini memakai `Page`, tetapi
/// HTML-nya harus byte-identik dengan versi sebelum Fase 3.
#[test]
fn render_page_output_is_unchanged_since_phase_2() {
    let body: Node = el("p").child("a<b").into();
    let html = crate::ssr::render_page("Judul & <x>", "p{color:red}</style><script>", &body);
    assert_eq!(
        html,
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>Judul &amp; &lt;x&gt;</title><style>p{color:red}<\\/style><script></style>\
         </head><body><p>a&lt;b</p></body></html>"
    );
}
