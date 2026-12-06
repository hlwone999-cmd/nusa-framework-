//! Hitung operasi DOM (patch) per pembaruan untuk skenario benchmark daftar.
//! Deterministik, jadi tidak terpengaruh noise mesin.
//!
//!   cargo run --release -p transcendence-core --example patchcount

use transcendence_core::prelude::*;
use transcendence_core::Runtime;

fn count(n: usize, op: impl Fn(&mut Vec<u32>)) -> (usize, usize) {
    let rows = Signal::new((0..n as u32).collect::<Vec<_>>());
    let r = rows.clone();
    let mut rt = Runtime::new(move || {
        ul().children(r.with(|v| {
            v.iter()
                .map(|&k| li().key(k).class("baris").child(span().child(k)))
                .collect::<Vec<_>>()
        }))
        .into()
    });
    rt.mount();
    rows.update(op);
    let patches = rt.update_if_dirty();
    // Nama variant lewat Debug agar sama untuk protokol v1 dan v2.
    let moves = patches
        .iter()
        .filter(|p| {
            let s = format!("{p:?}");
            s.starts_with("Append") || s.starts_with("InsertBefore")
        })
        .count();
    (patches.len(), moves)
}

type Op = Box<dyn Fn(&mut Vec<u32>)>;

fn main() {
    println!("| Skenario | patch total | Append/InsertBefore |");
    println!("|---|---|---|");
    let n = 10_000;
    let rows: [(&str, usize, Op); 6] = [
        ("append 1 ke 10.000", n, Box::new(|v| v.push(1_000_000))),
        (
            "prepend 1 ke 10.000",
            n,
            Box::new(|v| v.insert(0, 1_000_000)),
        ),
        (
            "sisip 1 di tengah 10.000",
            n,
            Box::new(|v| v.insert(5_000, 1_000_000)),
        ),
        (
            "hapus 1 dari tengah 10.000",
            n,
            Box::new(|v| {
                v.remove(5_000);
            }),
        ),
        (
            "tukar 2 baris dari 10.000",
            n,
            Box::new(|v| v.swap(10, 9_000)),
        ),
        ("balik urutan 1.000", 1_000, Box::new(|v| v.reverse())),
    ];
    for (name, n, op) in rows {
        let (total, moves) = count(n, op);
        println!("| {name} | {total} | {moves} |");
    }
}
