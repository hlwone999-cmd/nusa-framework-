//! Penjadwal interval desktop: **satu** thread untuk semua timer (Fase 2,
//! known issue P7).
//!
//! * Deadline disimpan di min-heap; thread tidur di `Condvar` sampai deadline
//!   terdekat atau sampai timer baru/shutdown membangunkannya.
//! * Timer yang dibatalkan (`Timer::cancelled`) tidak pernah dipicu lagi dan
//!   dibuang dari jadwal pada deadline berikutnya.
//! * *Coalescing*: selama tick sebelumnya belum diproses thread UI
//!   ([`TimerThread::done`]), tick baru untuk timer itu dilewati, sehingga event
//!   tidak menumpuk bila UI lambat (serupa `setInterval` di browser).
//! * Bila jadwal tertinggal (mis. sistem sempat tidur), tick yang terlewat tidak
//!   dikejar: deadline berikutnya = sekarang + periode.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

struct Entry {
    period: Duration,
    cancelled: Arc<AtomicBool>,
    in_flight: bool,
}

#[derive(Default)]
struct State {
    heap: BinaryHeap<Reverse<(Instant, u64)>>,
    timers: HashMap<u64, Entry>,
    shutdown: bool,
}

#[derive(Default)]
struct Inner {
    state: Mutex<State>,
    cv: Condvar,
}

impl Inner {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub(crate) struct TimerThread {
    inner: Arc<Inner>,
    thread: Option<JoinHandle<()>>,
}

impl TimerThread {
    /// Mulai thread penjadwal. `fire(id)` dipanggil dari thread itu untuk
    /// setiap tick; kembalikan `false` bila penerima sudah tidak ada (thread
    /// lalu berhenti).
    pub(crate) fn start(fire: impl Fn(u64) -> bool + Send + 'static) -> Self {
        let inner = Arc::new(Inner::default());
        let i = inner.clone();
        let thread = std::thread::Builder::new()
            .name("nusa-timer".into())
            .spawn(move || run(&i, fire))
            .expect("gagal membuat thread timer");
        TimerThread {
            inner,
            thread: Some(thread),
        }
    }

    /// Jadwalkan timer `id` setiap `ms` milidetik (minimal 1).
    pub(crate) fn add(&self, id: u64, ms: u32, cancelled: Arc<AtomicBool>) {
        let period = Duration::from_millis(ms.max(1) as u64);
        let mut s = self.inner.lock();
        s.timers.insert(
            id,
            Entry {
                period,
                cancelled,
                in_flight: false,
            },
        );
        s.heap.push(Reverse((Instant::now() + period, id)));
        drop(s);
        self.inner.cv.notify_one();
    }

    /// Thread UI selesai memproses tick `id`; tick berikutnya boleh dikirim.
    pub(crate) fn done(&self, id: u64) {
        if let Some(e) = self.inner.lock().timers.get_mut(&id) {
            e.in_flight = false;
        }
    }

    /// Jumlah timer yang masih terjadwal (untuk tes).
    #[cfg(test)]
    pub(crate) fn scheduled(&self) -> usize {
        self.inner.lock().timers.len()
    }

    /// Hentikan thread dan tunggu sampai keluar.
    pub(crate) fn shutdown(&mut self) {
        self.inner.lock().shutdown = true;
        self.inner.cv.notify_all();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for TimerThread {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run(inner: &Inner, fire: impl Fn(u64) -> bool) {
    let mut due = Vec::new();
    loop {
        {
            let mut s = inner.lock();
            loop {
                if s.shutdown {
                    return;
                }
                let now = Instant::now();
                // Kumpulkan semua timer yang jatuh tempo.
                while let Some(&Reverse((at, id))) = s.heap.peek() {
                    if at > now {
                        break;
                    }
                    s.heap.pop();
                    let Some(e) = s.timers.get_mut(&id) else {
                        continue;
                    };
                    if e.cancelled.load(Ordering::SeqCst) {
                        s.timers.remove(&id);
                        continue;
                    }
                    if !e.in_flight {
                        e.in_flight = true;
                        due.push(id);
                    }
                    let mut next = at + e.period;
                    if next <= now {
                        next = now + e.period; // tertinggal: jangan dikejar
                    }
                    s.heap.push(Reverse((next, id)));
                }
                if !due.is_empty() {
                    break;
                }
                s = match s.heap.peek() {
                    Some(&Reverse((at, _))) => {
                        let wait = at.saturating_duration_since(Instant::now());
                        inner
                            .cv
                            .wait_timeout(s, wait)
                            .unwrap_or_else(|e| e.into_inner())
                            .0
                    }
                    None => inner.cv.wait(s).unwrap_or_else(|e| e.into_inner()),
                };
            }
        }
        // Kirim di luar kunci.
        for id in due.drain(..) {
            if !fire(id) {
                inner.lock().shutdown = true;
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn collect(rx: &mpsc::Receiver<u64>, dur: Duration) -> Vec<u64> {
        let end = Instant::now() + dur;
        let mut out = Vec::new();
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(id) => out.push(id),
                Err(_) => break,
            }
        }
        out
    }

    #[test]
    fn one_thread_drives_many_timers_at_their_own_rate() {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let t = TimerThread::start(move |id| tx.lock().unwrap().send(id).is_ok());
        let flags: Vec<_> = (0..50).map(|_| Arc::new(AtomicBool::new(false))).collect();
        for (i, f) in flags.iter().enumerate() {
            // id 0: 10 ms, id 1: 40 ms, sisanya 1 dtk (tidak sempat berdetak).
            let ms = match i {
                0 => 10,
                1 => 40,
                _ => 1000,
            };
            t.add(i as u64, ms, f.clone());
        }
        // Simulasikan thread UI yang langsung memproses setiap tick.
        let end = Instant::now() + Duration::from_millis(400);
        let (mut fast, mut slow) = (0, 0);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            let Ok(id) = rx.recv_timeout(left) else { break };
            match id {
                0 => fast += 1,
                1 => slow += 1,
                _ => panic!("timer 1 dtk tidak boleh berdetak"),
            }
            t.done(id);
        }
        // Batas atas ketat (tidak boleh berdetak lebih cepat dari periodenya).
        // Batas bawah sangat longgar: runner CI macOS menggabungkan timer OS dan
        // pernah hanya memberi 15, lalu 7, lalu <3 tick 10 ms dalam 400 ms
        // (known issue T10 — dilonggarkan lagi W6, CI 48977477325). Kecepatan
        // relatif diperiksa lewat `fast > slow`.
        assert!((1..=42).contains(&fast), "10 ms selama 400 ms: {fast}");
        assert!((0..=11).contains(&slow), "40 ms selama 400 ms: {slow}");
        assert!(
            fast > slow,
            "timer 10 ms harus lebih sering: {fast} vs {slow}"
        );
        assert_eq!(t.scheduled(), 50, "semua timer dilayani satu thread");
    }

    #[test]
    fn cancelled_timer_stops_and_is_dropped() {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let t = TimerThread::start(move |id| tx.lock().unwrap().send(id).is_ok());
        let flag = Arc::new(AtomicBool::new(false));
        t.add(7, 5, flag.clone());
        let first = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(first, 7);
        flag.store(true, Ordering::SeqCst);
        t.done(7);
        assert!(collect(&rx, Duration::from_millis(80)).is_empty());
        assert_eq!(t.scheduled(), 0, "timer batal dibuang dari jadwal");
    }

    #[test]
    fn ticks_are_coalesced_while_the_ui_is_busy() {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let t = TimerThread::start(move |id| tx.lock().unwrap().send(id).is_ok());
        t.add(1, 5, Arc::new(AtomicBool::new(false)));
        // UI "macet" 100 ms: tidak memanggil done → hanya satu tick terkirim.
        let ticks = collect(&rx, Duration::from_millis(100));
        assert_eq!(ticks, vec![1]);
        t.done(1);
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), 1);
    }

    #[test]
    fn shutdown_and_closed_receiver_stop_the_thread() {
        let mut t = TimerThread::start(|_| true);
        t.add(1, 1, Arc::new(AtomicBool::new(false)));
        let start = Instant::now();
        t.shutdown(); // join
        assert!(start.elapsed() < Duration::from_secs(1));

        let (tx, rx) = mpsc::channel::<u64>();
        drop(rx);
        let tx = Mutex::new(tx);
        let t = TimerThread::start(move |id| tx.lock().unwrap().send(id).is_ok());
        t.add(1, 1, Arc::new(AtomicBool::new(false)));
        let h = t.inner.clone();
        let deadline = Instant::now() + Duration::from_secs(2);
        while !h.lock().shutdown {
            assert!(Instant::now() < deadline, "thread harus berhenti");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}
