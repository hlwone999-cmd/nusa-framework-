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
    ] {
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
