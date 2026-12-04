//! cargo run --release -p nusa-core --example bench
use nusa_core::prelude::*;
use nusa_core::Runtime;
use std::time::Instant;

const N: usize = 10_000;

fn run(name: &str, use_memo: bool) {
    let rows = Signal::new((0..N).map(|i| format!("Baris {i}")).collect::<Vec<_>>());
    let r = rows.clone();
    let mut rt = Runtime::new(move || {
        ul().children(r.with(|v| {
            v.iter()
                .enumerate()
                .map(|(i, s)| -> Node {
                    let row = move |s: &str| li().key(i).class("baris").child(span().child(s.to_string())).into();
                    if use_memo {
                        let s2 = s.to_string();
                        memo(s, move || row(&s2)).key(i).into()
                    } else {
                        row(s)
                    }
                })
                .collect::<Vec<_>>()
        }))
        .into()
    });
    rt.mount();
    let t = Instant::now();
    let rounds = 50;
    let mut patches = 0;
    for k in 0..rounds {
        rows.update(|v| v[k * 7] = format!("Diubah {k}"));
        patches += rt.update_if_dirty().len();
    }
    let per = t.elapsed().as_secs_f64() * 1000.0 / rounds as f64;
    println!("{name:<14} {per:>7.2} ms per pembaruan  ({} patch/pembaruan)", patches / rounds);
}

fn main() {
    println!("Daftar {N} baris, ubah 1 baris:");
    run("tanpa memo", false);
    run("dengan memo", true);
}
