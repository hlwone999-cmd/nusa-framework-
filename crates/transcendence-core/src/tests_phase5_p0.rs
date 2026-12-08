//! Regression tests Phase 1 (remediasi P0 keamanan HTML): SF-01, SF-02,
//! SF-03, SF-04, SF-05, SF-12.
//!
//! Setiap vektor diuji di empat lapisan agar SSR dan DOM konsisten:
//! 1. `policy::check_tag`/`check_attr` (keputusan inti, dipakai SSR **dan** DOM).
//! 2. SSR (`ssr::try_render_to_string` harus menolak).
//! 3. DOM/patch (`Runtime` tidak boleh mengeluarkan patch berbahaya).
//! 4. Paritas: vektor yang sama menghasilkan keputusan identik di langkah 1–2.
//!
//! E2E Chromium untuk vektor yang sama ada di `tests/e2e/phase1-security.mjs`.

use crate::policy::{check_attr, check_tag, Violation};
use crate::prelude::*;
use crate::runtime::Patch;
use crate::{ssr, Runtime};

/// Vektor atribut berbahaya per temuan.
fn unsafe_attr_vectors() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        // SF-02: data: non-gambar (SVG/XHTML/XML) dapat menjalankan skrip.
        (
            "iframe src",
            "src",
            "data:image/svg+xml,<svg onload=alert(1)>",
        ),
        (
            "iframe src",
            "src",
            "data:application/xhtml+xml,<script>alert(1)</script>",
        ),
        ("object data", "data", "data:image/svg+xml,<svg/>"),
        ("embed src", "src", "data:image/svg+xml,<svg/>"),
        ("text/xml", "src", "data:text/xml,<x/>"),
        // SF-03/04/05 tetap tertutup untuk skema berbahaya pada atribut URL.
        ("href js", "href", "javascript:alert(1)"),
        ("href vbs", "href", "vbscript:x"),
        // SF-05: action/formaction absolut atau protocol-relative.
        ("form absolute", "action", "https://attacker.example/x"),
        ("form protorel", "action", "//attacker.example/x"),
        (
            "formaction absolute",
            "formaction",
            "https://attacker.example/x",
        ),
        ("formaction protorel", "formaction", "//attacker.example/x"),
        // SF-04: http-equiv.
        ("meta refresh", "http-equiv", "refresh"),
    ]
}

#[test]
fn phase1_sf02_sf04_sf05_policy_rejects() {
    for (label, name, value) in unsafe_attr_vectors() {
        assert!(
            check_attr(name, value).is_err(),
            "policy harus menolak {label}: {name}={value:?}"
        );
    }
}

#[test]
fn phase1_sf01_sf03_policy_rejects_tags() {
    // SF-01: tag animasi SVG yang dapat mengubah href jadi javascript:.
    for tag in [
        "animate",
        "set",
        "animateTransform",
        "animateMotion",
        "discard",
        "Animate",
        "SET",
    ] {
        assert!(
            matches!(check_tag(tag), Err(Violation::ForbiddenTag(_))),
            "tag {tag} harus ditolak"
        );
    }
    // SF-03: tag base.
    assert!(matches!(check_tag("base"), Err(Violation::ForbiddenTag(_))));
    assert!(matches!(check_tag("BASE"), Err(Violation::ForbiddenTag(_))));
}

#[test]
fn phase1_safe_urls_still_allowed() {
    // Gambar raster data: tetap boleh (tidak boleh ada regresi).
    for ok in [
        "data:image/png;base64,iVBORw0KGgo=",
        "data:image/jpeg;base64,AAAA",
        "data:image/gif;base64,AAAA",
        "data:image/webp;base64,AAAA",
    ] {
        assert!(check_attr("src", ok).is_ok(), "{ok:?}");
    }
    // URL relatif & absolut normal untuk href/src tetap boleh.
    for ok in [
        "/relatif",
        "relatif.png",
        "#/route",
        "https://contoh.id/x",
        "mailto:a@b.c",
    ] {
        assert!(check_attr("href", ok).is_ok(), "{ok:?}");
        assert!(check_attr("src", ok).is_ok(), "{ok:?}");
    }
    // action/formaction relatif tetap boleh (perubahan kompatibilitas
    // terdokumentasi: hanya absolute/protocol-relative yang ditolak).
    for ok in ["/kirim", "kirim", "kirim?x=1", "#form"] {
        assert!(check_attr("action", ok).is_ok(), "{ok:?}");
        assert!(check_attr("formaction", ok).is_ok(), "{ok:?}");
    }
    // Atribut non-URL dengan teks apa pun tetap boleh.
    assert!(check_attr("title", "javascript:ok").is_ok());
    assert!(check_attr("value", "data:image/svg+xml,x").is_ok());
}

#[test]
fn phase1_ssr_rejects_all_vectors() {
    let _log = crate::tests::capture_diag();

    // SF-01: animate dengan href javascript: tidak boleh dirender.
    let sf01: Node = el("svg")
        .child(
            el("a").child(
                el("animate")
                    .attr("attributeName", "href")
                    .attr("to", "javascript:alert(1)"),
            ),
        )
        .into();
    assert!(
        ssr::try_render_to_string(&sf01).is_err(),
        "SSR harus menolak <animate> (SF-01)"
    );

    // SF-02: iframe data:image/svg+xml.
    let sf02: Node = el("iframe").attr("src", "data:image/svg+xml,<svg/>").into();
    assert!(
        ssr::try_render_to_string(&sf02).is_err(),
        "SSR harus menolak data: svg (SF-02)"
    );

    // SF-03: base href asing.
    let sf03: Node = el("base").attr("href", "https://attacker.example/").into();
    assert!(
        ssr::try_render_to_string(&sf03).is_err(),
        "SSR harus menolak <base> (SF-03)"
    );

    // SF-04: meta http-equiv refresh.
    let sf04: Node = el("meta")
        .attr("http-equiv", "refresh")
        .attr("content", "0;url=https://attacker.example/")
        .into();
    assert!(
        ssr::try_render_to_string(&sf04).is_err(),
        "SSR harus menolak http-equiv (SF-04)"
    );

    // SF-05: form action asing.
    let sf05: Node = el("form")
        .attr("action", "https://attacker.example/")
        .child(el("input"))
        .into();
    assert!(
        ssr::try_render_to_string(&sf05).is_err(),
        "SSR harus menolak action absolut (SF-05)"
    );
}

#[test]
fn phase1_ssr_safe_document_unaffected() {
    // Dokumen aman dengan <svg> (bukan tag animasi) dan data: gambar tetap lolos.
    let _log = crate::tests::capture_diag();
    let ok: Node = el("svg")
        .attr("viewBox", "0 0 10 10")
        .child(el("circle").attr("cx", "5").attr("cy", "5").attr("r", "4"))
        .into();
    let html = ssr::render_to_string(&ok);
    assert!(html.contains("<svg"), "{html}");
    assert!(html.contains("<circle"), "{html}");

    let img: Node = el("img").attr("src", "data:image/png;base64,AAAA").into();
    assert!(ssr::try_render_to_string(&img).is_ok());
}

#[test]
fn phase1_dom_runtime_emits_no_unsafe_patches() {
    let _log = crate::tests::capture_diag();
    let flip = Signal::new(true);
    let f = flip.clone();
    let mut rt = Runtime::new(move || {
        let svg_tag = if f.get() { "svg" } else { "div" };
        el(svg_tag)
            .child(
                el("a").child(
                    el(if f.get() { "animate" } else { "circle" })
                        .attr("attributeName", "href")
                        .attr("to", "javascript:alert(1)"),
                ),
            )
            .child(el("base").attr("href", "https://attacker.example/"))
            .child(el("form").attr("action", "https://attacker.example/"))
            .child(el("iframe").attr("src", "data:image/svg+xml,<svg/>"))
            .into()
    });
    let check = |ps: &[Patch]| {
        for p in ps {
            match p {
                Patch::CreateElement { tag, .. } => {
                    // check_tag menolak script/base/animate/... sehingga tag
                    // berbahaya tidak mungkin lolos ke renderer (diganti
                    // `nusa-blocked` yang aman oleh sanitize).
                    assert!(check_tag(tag).is_ok(), "patch tag berbahaya: {p:?}");
                }
                Patch::SetAttr { name, value, .. } => {
                    assert!(
                        check_attr(name, value).is_ok(),
                        "patch attr berbahaya: {p:?}"
                    );
                }
                _ => {}
            }
        }
    };
    check(&rt.mount());
    flip.set(false);
    let second = rt.update_if_dirty();
    check(&second);
}

#[test]
fn phase1_ssr_dom_policy_parity() {
    // Setiap vektor harus menghasilkan keputusan identik: apa pun yang ditolak
    // `check_attr`/`check_tag` (yang dipakai SSR) juga ditolak jalur DOM karena
    // keduanya memakai fungsi yang sama. Di sini kita tegaskan invariannya.
    for (label, name, value) in unsafe_attr_vectors() {
        let policy = check_attr(name, value);
        assert!(policy.is_err(), "paritas: {label} harus ditolak");
        // SSR memakai fungsi yang sama -> juga menolak.
        let n: Node = el("div").attr(name, value).into();
        assert!(
            ssr::try_render_to_string(&n).is_err(),
            "paritas SSR/DOM gagal untuk {label}"
        );
    }
}
