//! W5 (R6/U5): property test — keyed diff VDOM harus cocok dengan DOM
//! referensi di **≥1.000 kasus acak per tes**, dan jalur keamanan (wire,
//! policy HTML/SSR) tidak boleh panik atau mengizinkan pola berbahaya.
//!
//! Kasus gagal otomatis direduksi proptest menjadi kasus terkecil — praktik
//! regression-driven yang sama dengan tes randomized Fase 1, tetapi dengan
//! cakupan kasus yang jauh lebih luas.

use proptest::prelude::*;

use crate::node::{el, Node};
use crate::prelude::*;
use crate::runtime::{Patch, Runtime};
use crate::ssr;
use crate::tests::FakeDom;
use crate::wire;

/// LIS O(n²) sebagai pembanding independen (dari tests_phase1).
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

/// Jumlah patch penempatan (Append/InsertBefore) untuk anak `parent`.
fn placements(p: &[Patch], parent: u32) -> usize {
    p.iter()
        .filter(|x| {
            matches!(x, Patch::Append { parent: q, .. } | Patch::InsertBefore { parent: q, .. } if *q == parent)
        })
        .count()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    /// Daftar ber-key berisi komponen (tiap baris sinyal sendiri): hasil diff
    /// harus identik dengan DOM referensi untuk urutan operasi acak.
    #[test]
    fn keyed_component_diff_sesuai_dom_referensi(
        ops in prop::collection::vec((0u8..5, 0u8..16), 0..90),
    ) {
        type Row = (u32, Signal<u32>);
        let rows = Signal::new(Vec::<Row>::new());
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
        for (kind, n) in ops {
            let len = rows.get_untracked().len();
            match kind % 5 {
                0 => rows.update(|v| {
                    let at = (n as usize) % (v.len() + 1);
                    v.insert(at, (next, Signal::new(0)));
                    next += 1;
                }),
                1 if len > 0 => rows.update(|v| {
                    v.remove((n as usize) % v.len());
                }),
                2 if len > 1 => rows.update(|v| {
                    let a = (n as usize) % v.len();
                    let b = ((n as usize) * 7 + 3) % v.len();
                    v.swap(a, b);
                }),
                _ if len > 0 => {
                    let v = rows.get_untracked();
                    let (_, sig) = &v[(n as usize) % v.len()];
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
            prop_assert_eq!(dom.render(0), format!("(div({}))", want.join(",")));
        }
    }

    /// Keyed diff daftar `li`: DOM cocok referensi DAN jumlah penempatan
    /// minimal (elemen baru + elemen lama di luar LIS).
    #[test]
    fn keyed_diff_optimal_via_lis(
        ops in prop::collection::vec((0u8..4, 0u8..24), 0..110),
    ) {
        let items = Signal::new((0..20).collect::<Vec<u32>>());
        let i = items.clone();
        let mut rt = Runtime::new(move || {
            ul()
                .children(i.get().into_iter().map(|k| li().key(k).child(k)))
                .into()
        });
        let mut dom = FakeDom::default();
        dom.apply(&rt.mount());
        let mut next = 100u32;
        for (kind, n) in ops {
            let old = items.get_untracked();
            let mut v = old.clone();
            for _ in 0..=((n % 5) as usize) {
                match kind % 4 {
                    0 => {
                        v.insert((n as usize) % (v.len() + 1), next);
                        next += 1;
                    }
                    1 if !v.is_empty() => {
                        v.remove((n as usize) % v.len());
                    }
                    _ if v.len() > 1 => {
                        let x = v.remove((n as usize) % v.len());
                        v.insert((n as usize) % (v.len() + 1), x);
                    }
                    _ => {}
                }
            }
            items.set(v.clone());
            let p = rt.update_if_dirty();
            dom.apply(&p);
            let want: Vec<String> = v.iter().map(|k| format!("li(#{k}())")).collect();
            prop_assert_eq!(dom.render(0), format!("(ul({}))", want.join(",")));
            let kept: Vec<usize> = v
                .iter()
                .filter_map(|k| old.iter().position(|o| o == k))
                .collect();
            let fresh = v.len() - kept.len();
            if !v.is_empty() {
                prop_assert_eq!(
                    placements(&p, 1),
                    fresh + kept.len() - lis_len(&kept),
                    "penempatan harus minimal"
                );
            }
        }
    }

    /// Pesan wire UI (id ≥ 1, nama event arbitrer sesuai kontrak) selalu
    /// diterima parser. (Revisi W6: id=0 adalah event *sistem* dengan daftar
    /// nama tertutup — dipisah ke property di bawah; versi lama yang
    /// mencampur keduanya flaky: kebetulan RNG Linux tidak pernah menghasilkan
    /// id=0 dengan nama tak-dikenal, Windows CI menemukannya — CI 48977477325.)
    #[test]
    fn wire_parse_event_pesan_ui_valid_selalu_diterima(
        id in 1u32..10_000,
        name in "[a-z_]{1,16}",
        checked in 0u8..2,
        key in "[A-Z]{0,8}",
        value in prop::collection::vec("[\\x20-\\x7e]{0,40}", 1),
    ) {
        let msg = format!(
            "{id}\u{1f}{name}\u{1f}{checked}\u{1f}{key}\u{1f}{}",
            value.join("")
        );
        let parsed = wire::parse_event(&msg);
        prop_assert!(parsed.is_ok(), "{msg:?} → {:?}", parsed.err().map(|e| e.reason));
    }

    /// Pesan event *sistem* (id=0): nama tertutup (`route`, `eval`, `ready`,
    /// `js-error`, `open`) dengan isi valid per nama — selalu diterima.
    #[test]
    fn wire_parse_event_pesan_sistem_valid_selalu_diterima(
        (name, value) in prop::sample::select(vec![
            ("route".to_string(), "/sistem/42".to_string()),
            ("eval".to_string(), "7\u{1e}ok".to_string()),
            ("ready".to_string(), String::new()),
            ("js-error".to_string(), "".to_string()),
            ("open".to_string(), "https://contoh.id/x".to_string()),
        ]),
        key in "[A-Z]{0,8}",
        checked in 0u8..2,
    ) {
        let msg = format!("0\u{1f}{name}\u{1f}{checked}\u{1f}{key}\u{1f}{value}");
        let parsed = wire::parse_event(&msg);
        prop_assert!(parsed.is_ok(), "{msg:?} → {:?}", parsed.err().map(|e| e.reason));
    }

    /// Parser wire tidak boleh panik untuk input apa pun (input biner
    /// diubah lossy) — batas ukuran, panjang field, dan skema ditangani
    /// sebagai `Err`.
    #[test]
    fn wire_parse_event_tak_pernah_panik(
        data in prop::collection::vec(0u8..=255, 0..256),
    ) {
        let s = String::from_utf8_lossy(&data);
        let _ = wire::parse_event(&s);
    }

    /// Output SSR tidak boleh memuat `<script>` literal atau atribut href
    /// `javascript:` — apa pun tag/atribut/nilai/teks yang diberikan.
    #[test]
    fn ssr_output_tak_pernah_memuat_pola_berbahaya(
        tag in "[a-zA-Z][a-zA-Z0-9]{0,12}",
        attr in "[a-zA-Z-]{0,10}",
        value in "[\\x20-\\x7e]{0,60}",
        text in "[\\x20-\\x7e]{0,40}",
    ) {
        let node: Node = el(tag).attr(attr, value).child(text).into();
        let out = ssr::render_to_string(&node);
        prop_assert!(!out.contains("<script>"), "escapage: {out}");
        prop_assert!(!out.contains("href=\"javascript:"), "url berbahaya lolos: {out}");
    }
}
