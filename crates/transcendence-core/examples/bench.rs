//! Benchmark diff Nusa mengikuti protokol di docs/benchmark.md.
//!
//!   cargo run --release -p transcendence-core --example bench
//!
//! Setiap skenario: warm-up, lalu N iterasi terukur. Dilaporkan median,
//! p95, min, dan koefisien variasi. Bandingkan hanya hasil dari mesin,
//! versi Rust, dan profil yang sama.

use std::time::Instant;
use transcendence_core::prelude::*;
use transcendence_core::Runtime;

const WARMUP: usize = 5;
const ITERS: usize = 40;

struct Stats {
    median: f64,
    p95: f64,
    min: f64,
    cv: f64,
}

fn stats(mut xs: Vec<f64>) -> Stats {
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
    Stats {
        median: xs[xs.len() / 2],
        p95: xs[((xs.len() as f64 * 0.95).ceil() as usize - 1).min(xs.len() - 1)],
        min: xs[0],
        cv: if mean > 0.0 {
            var.sqrt() / mean * 100.0
        } else {
            0.0
        },
    }
}

fn report(name: &str, samples: Vec<f64>) {
    let s = stats(samples);
    println!(
        "| {name:<38} | {:>9.3} | {:>9.3} | {:>9.3} | {:>5.1}% |",
        s.median, s.p95, s.min, s.cv
    );
}

fn list_app(rows: &Signal<Vec<u32>>, use_memo: bool) -> Runtime {
    let r = rows.clone();
    Runtime::new(move || {
        ul().children(r.with(|v| {
            v.iter()
                .map(|&k| -> Node {
                    if use_memo {
                        memo(k, move || li().class("baris").child(span().child(k)).into())
                            .key(k)
                            .into()
                    } else {
                        li().key(k).class("baris").child(span().child(k)).into()
                    }
                })
                .collect::<Vec<_>>()
        }))
        .into()
    })
}

/// Ukur `op` (mengubah data) + render ulang + diff, dalam milidetik.
fn measure_update(n: usize, use_memo: bool, op: impl Fn(&mut Vec<u32>, usize)) -> Vec<f64> {
    let rows = Signal::new((0..n as u32).collect::<Vec<_>>());
    let mut rt = list_app(&rows, use_memo);
    rt.mount();
    let mut out = Vec::new();
    for i in 0..WARMUP + ITERS {
        rows.update(|v| op(v, i));
        let t = Instant::now();
        let patches = rt.update_if_dirty();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        std::hint::black_box(patches);
        if i >= WARMUP {
            out.push(ms);
        }
    }
    out
}

fn measure_mount(n: usize) -> Vec<f64> {
    let mut out = Vec::new();
    for i in 0..WARMUP + ITERS {
        let rows = Signal::new((0..n as u32).collect::<Vec<_>>());
        let mut rt = list_app(&rows, false);
        let t = Instant::now();
        let patches = rt.mount();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        std::hint::black_box(patches);
        if i >= WARMUP {
            out.push(ms);
        }
    }
    out
}

/// 10.000 baris, setiap baris komponen dengan sinyalnya sendiri. Mengubah
/// satu sinyal hanya merender ulang komponen itu (ADR-011).
fn measure_component_rows(n: usize) -> Vec<f64> {
    let cells: Vec<Signal<u32>> = (0..n as u32).map(Signal::new).collect();
    let c = cells.clone();
    let mut rt = Runtime::new(move || {
        ul().children(c.iter().enumerate().map(|(k, s)| {
            let s = s.clone();
            component((), move |_| {
                move || li().class("baris").child(span().child(s.get())).into()
            })
            .key(k)
        }))
        .into()
    });
    rt.mount();
    let mut out = Vec::new();
    for i in 0..WARMUP + ITERS {
        cells[(i * 7919) % n].update(|v| *v += 1);
        let t = Instant::now();
        let patches = rt.update_if_dirty();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(patches.len(), 1, "tepat satu SetText");
        std::hint::black_box(patches);
        if i >= WARMUP {
            out.push(ms);
        }
    }
    out
}

/// Satu sinyal dibaca oleh `subs` komponen (dari 1.000 komponen total).
fn measure_fanout(subs: usize) -> Vec<f64> {
    let shared = Signal::new(0u32);
    let s = shared.clone();
    let mut rt = Runtime::new(move || {
        div()
            .children((0..1_000usize).map(|k| {
                let s = s.clone();
                component((), move |_| {
                    move || {
                        let v = if k < subs { s.get() } else { 0 };
                        p().child(v).into()
                    }
                })
                .key(k)
            }))
            .into()
    });
    rt.mount();
    let mut out = Vec::new();
    for i in 0..WARMUP + ITERS {
        shared.set(i as u32 + 1);
        let t = Instant::now();
        let patches = rt.update_if_dirty();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(patches.len(), subs, "satu SetText per subscriber");
        std::hint::black_box(patches);
        if i >= WARMUP {
            out.push(ms);
        }
    }
    out
}

fn main() {
    println!(
        "Lingkungan: {} {} | profil: {}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        if cfg!(debug_assertions) {
            "debug (JANGAN dipakai untuk perbandingan)"
        } else {
            "release"
        }
    );
    println!("Warm-up {WARMUP}, iterasi terukur {ITERS}. Satuan: milidetik.\n");
    println!(
        "| {:<38} | {:>9} | {:>9} | {:>9} | {:>6} |",
        "Skenario", "median", "p95", "min", "CV"
    );
    println!(
        "|{:-<40}|{:->11}|{:->11}|{:->11}|{:->8}|",
        "", "", "", "", ""
    );

    for n in [100, 1_000, 10_000] {
        report(&format!("render awal {n} baris"), measure_mount(n));
    }
    let n = 10_000;
    let change_one = |v: &mut Vec<u32>, i: usize| {
        let j = (i * 7919) % v.len();
        v[j] = 1_000_000 + i as u32;
    };
    report(
        "ubah 1 dari 10.000 (tanpa memo)",
        measure_update(n, false, change_one),
    );
    report(
        "ubah 1 dari 10.000 (dengan memo)",
        measure_update(n, true, change_one),
    );
    report(
        "append 1 ke 10.000",
        measure_update(n, false, |v, i| v.push(2_000_000 + i as u32)),
    );
    report(
        "prepend 1 ke 10.000",
        measure_update(n, false, |v, i| v.insert(0, 3_000_000 + i as u32)),
    );
    report(
        "hapus 1 dari tengah 10.000",
        measure_update(n, false, |v, _| {
            let m = v.len() / 2;
            v.remove(m);
        }),
    );
    report(
        "tukar 2 baris dari 10.000",
        measure_update(n, false, |v, i| {
            let (a, b) = (i % v.len(), v.len() - 1 - i % v.len());
            v.swap(a, b);
        }),
    );
    report(
        "balik urutan 1.000",
        measure_update(1_000, false, |v, _| v.reverse()),
    );
    report(
        "ubah 1 dari 10.000 (komponen/baris)",
        measure_component_rows(n),
    );
    for subs in [1, 100, 1_000] {
        report(
            &format!("sinyal -> {subs} subscriber (1.000 komp.)"),
            measure_fanout(subs),
        );
    }
}
