//! Micro-benchmark executor (Fase 2): 10.000 task, masing-masing membangunkan
//! dirinya sendiri 10 kali (11 poll). Mengukur overhead `task::run_ready`.
//!
//! ```bash
//! cargo run --release -p transcendence-core --example executor
//! ```
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Instant;

struct Yield(u32);
impl Future for Yield {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0 == 0 {
            return Poll::Ready(());
        }
        self.0 -= 1;
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}

fn run(n: usize, k: u32) -> f64 {
    let t = Instant::now();
    let hs: Vec<_> = (0..n)
        .map(|_| transcendence_core::task::spawn(Yield(k)))
        .collect();
    while transcendence_core::task::run_ready() {}
    let ms = t.elapsed().as_secs_f64() * 1e3;
    drop(hs);
    ms
}

fn main() {
    for _ in 0..3 {
        run(10_000, 10);
    }
    let mut v: Vec<f64> = (0..15).map(|_| run(10_000, 10)).collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "executor 10.000 task x 11 poll: median {:.2} ms, min {:.2} ms",
        v[7], v[0]
    );
}
