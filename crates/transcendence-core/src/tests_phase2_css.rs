//! Regression tests Phase 2 (D15-b / SF-06): resource eksternal, CSS `url()`,
//! `@import`, `image-set()`, `@font-face`, escape/komentar, dan CSP.

use crate::prelude::*;
use crate::resource::{ResourceKind, ResourcePolicy};
use crate::runtime::Patch;
use crate::{ssr, Runtime};

fn policy_with(kind: ResourceKind, origin: &str) -> ResourcePolicy {
    ResourcePolicy::default().with_origin(kind, origin).unwrap()
}

#[test]
fn default_policy_blocks_external_css_resources() {
    let policy = ResourcePolicy::default();
    for css in [
        "body{background:url(https://attacker.example/x)}",
        "body{background:URL(https://attacker.example/x)}",
        "body{background:u\\72 l(https://attacker.example/x)}",
        "body{background:url(https://attacker.example/x)/**/}",
        "@import url(https://attacker.example/x.css);",
        "@import \"https://attacker.example/x.css\";",
        "body{background-image:image-set(\"https://attacker.example/x\" 1x)}",
        "@font-face{font-family:x;src:url(https://attacker.example/f.woff2)}",
        "body{background:url(data:image/svg+xml,<svg/>)}",
        "body{background:url(data:text/css,x)}",
        "body{background:url(//attacker.example/x)}",
        "p{behavior:url(x)}",
        "p{-moz-binding:url(x)}",
        "p{width:expression(alert(1))}",
    ] {
        assert!(policy.validate_css(css).is_err(), "harus ditolak: {css}");
    }
}

#[test]
fn same_origin_and_raster_data_are_allowed() {
    let policy = ResourcePolicy::default();
    for css in [
        "body{color:red}",
        "body{background:url(/img/a.png)}",
        "body{background:url(./img/a.png)}",
        "body{background:url(../img/a.png)}",
        "body{background:url(data:image/png;base64,AAAA)}",
        "@import url(/same.css);",
        "@font-face{font-family:x;src:url(/f.woff2) format(\"woff2\")}",
        "body{content:\"https://attacker.example/not-a-resource\"}",
        "body{font-family:\"Expression Sans\"}",
    ] {
        assert!(policy.validate_css(css).is_ok(), "harus diizinkan: {css}");
    }
}

#[test]
fn allowlist_is_per_kind_and_without_wildcards() {
    let image = policy_with(ResourceKind::Image, "https://cdn.example.com");
    assert!(image
        .validate_css("body{background:url(https://cdn.example.com/x.png)}")
        .is_ok());
    assert!(image
        .validate_css("body{background:url(https://attacker.example/x.png)}")
        .is_err());
    assert!(image
        .validate_css("@font-face{src:url(https://cdn.example.com/f.woff2)}")
        .is_err());

    let font = policy_with(ResourceKind::Font, "https://cdn.example.com");
    assert!(font
        .validate_css("@font-face{src:url(https://cdn.example.com/f.woff2)}")
        .is_ok());
    assert!(font
        .validate_css("body{background:url(https://cdn.example.com/x.png)}")
        .is_err());

    for bad in [
        "https://*",
        "https://*.example.com",
        "*",
        "https://cdn.example.com/path",
        "https://cdn.example.com?x=1",
        "https://cdn.example.com#x",
        "https://user@cdn.example.com",
    ] {
        assert!(
            ResourcePolicy::default()
                .with_origin(ResourceKind::Image, bad)
                .is_err(),
            "{bad}"
        );
    }
}

#[test]
fn css_escapes_and_functions_are_tokenized_not_string_matched() {
    let policy = policy_with(ResourceKind::Image, "https://cdn.example.com");
    assert!(policy
        .validate_css("body{background:u\\72 l(https://cdn.example.com/x)}")
        .is_ok());
    assert!(policy
        .validate_css("body{background-image:image-set(url(https://cdn.example.com/x) 1x)}")
        .is_ok());
    assert!(policy
        .validate_css("body{background-image:-webkit-image-set(\"https://cdn.example.com/x\" 1x)}")
        .is_ok());
}

#[test]
fn ssr_rejects_external_resources_and_allows_allowlisted_origin() {
    let external_img: Node = el("img")
        .attr("src", "https://attacker.example/x.png")
        .into();
    assert!(ssr::try_render_to_string(&external_img).is_err());

    let policy = policy_with(ResourceKind::Image, "https://cdn.example.com");
    let allowed_img: Node = el("img")
        .attr("src", "https://cdn.example.com/x.png")
        .into();
    let html = ssr::try_render_to_string_with_policy(&allowed_img, &policy).unwrap();
    assert!(html.contains("https://cdn.example.com/x.png"), "{html}");

    let external_link: Node = el("link")
        .attr("rel", "stylesheet")
        .attr("href", "https://attacker.example/x.css")
        .into();
    assert!(ssr::try_render_to_string(&external_link).is_err());
    let style_policy = policy_with(ResourceKind::Style, "https://cdn.example.com");
    let allowed_link: Node = el("link")
        .attr("rel", "stylesheet")
        .attr("href", "https://cdn.example.com/x.css")
        .into();
    assert!(
        ssr::try_render_to_string_with_policy(&allowed_link, &style_policy).is_ok(),
        "stylesheet yang diizinkan"
    );

    let external_frame: Node = el("iframe").attr("src", "https://attacker.example/").into();
    assert!(ssr::try_render_to_string(&external_frame).is_err());
    let frame_policy = policy_with(ResourceKind::Frame, "https://cdn.example.com");
    let allowed_frame: Node = el("iframe").attr("src", "https://cdn.example.com/").into();
    assert!(ssr::try_render_to_string_with_policy(&allowed_frame, &frame_policy).is_ok());
}

#[test]
fn ssr_keeps_navigation_links_but_blocks_style_tag() {
    let nav: Node = el("a")
        .attr("href", "https://contoh.id/")
        .child("tautan")
        .into();
    assert!(
        ssr::try_render_to_string(&nav).is_ok(),
        "navigasi <a> tetap boleh"
    );

    let style: Node = el("style")
        .child("@import url(https://attacker.example/x.css);")
        .into();
    assert!(ssr::try_render_to_string(&style).is_err());
}

#[test]
fn srcset_and_style_attribute_are_checked() {
    let external_srcset: Node = el("img")
        .attr("srcset", "https://attacker.example/a.png 1x, /b.png 2x")
        .into();
    assert!(ssr::try_render_to_string(&external_srcset).is_err());

    let same_srcset: Node = el("img").attr("srcset", "/a.png 1x, /b.png 2x").into();
    assert!(ssr::try_render_to_string(&same_srcset).is_ok());

    let style_attr: Node = el("div")
        .attr("style", "background:url(https://attacker.example/x)")
        .into();
    assert!(ssr::try_render_to_string(&style_attr).is_err());
}

#[test]
fn dom_runtime_applies_resource_policy() {
    let mut rt = Runtime::new(|| {
        el("img")
            .attr("src", "https://attacker.example/x.png")
            .into()
    });
    let patches = rt.mount();
    assert!(
        !patches
            .iter()
            .any(|p| matches!(p, Patch::SetAttr { name, .. } if name == "src")),
        "src eksternal tidak boleh menjadi patch"
    );

    let policy = policy_with(ResourceKind::Image, "https://cdn.example.com");
    let mut rt = Runtime::new(|| {
        el("img")
            .attr("src", "https://cdn.example.com/x.png")
            .into()
    })
    .with_resource_policy(policy);
    let patches = rt.mount();
    assert!(
        patches
            .iter()
            .any(|p| matches!(p, Patch::SetAttr { name, .. } if name == "src")),
        "src yang diizinkan harus menjadi patch"
    );
}

#[test]
fn csp_is_default_deny_with_explicit_origins_and_temporary_allowances() {
    let policy = ResourcePolicy::default()
        .with_origin(ResourceKind::Image, "https://cdn.example.com")
        .unwrap();
    let csp = policy.csp();
    assert!(csp.contains("default-src 'none'"), "{csp}");
    assert!(
        csp.contains("script-src 'self' 'unsafe-inline' 'unsafe-eval'"),
        "{csp}"
    );
    assert!(csp.contains("style-src 'self' 'unsafe-inline'"), "{csp}");
    assert!(
        csp.contains("img-src 'self' data: https://cdn.example.com"),
        "{csp}"
    );
    assert!(csp.contains("object-src 'none'"), "{csp}");
    assert!(csp.contains("base-uri 'none'"), "{csp}");
    assert!(!csp.contains('*'), "{csp}");
    assert!(policy.csp_header().contains("frame-ancestors 'none'"));
}

#[test]
fn raw_url_policy_allows_relative_and_raster_data_only() {
    let policy = ResourcePolicy::default();
    assert!(policy.allows(ResourceKind::Image, "/a.png"));
    assert!(policy.allows(ResourceKind::Image, "data:image/png;base64,AAAA"));
    assert!(!policy.allows(ResourceKind::Image, "data:image/svg+xml,<svg/>"));
    assert!(!policy.allows(ResourceKind::Font, "data:image/png;base64,AAAA"));
    assert!(!policy.allows(ResourceKind::Image, "https://attacker.example/x"));
    assert!(!policy.allows(ResourceKind::Image, "//attacker.example/x"));
    assert!(!policy.allows(ResourceKind::Image, "\\\\attacker.example/x"));
    assert!(!policy.allows(ResourceKind::Image, "/\\attacker.example/x"));
    assert!(!policy.allows(ResourceKind::Image, "file:///etc/passwd"));
    assert!(!policy.allows(ResourceKind::Image, "blob:https://a.b/x"));

    // Backslash di CSS escape juga harus dinormalkan sebelum pemeriksaan.
    assert!(policy
        .validate_css("body{background:url(\\\\\\\\attacker.example/x)}")
        .is_err());
}
