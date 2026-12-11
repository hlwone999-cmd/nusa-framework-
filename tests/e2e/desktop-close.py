#!/usr/bin/env python3
"""Uji E2E desktop (Linux/X11): menutup jendela lewat WM_DELETE_WINDOW harus
menghentikan proses dengan kode 0 dalam beberapa detik, walau ada interval dan
task yang masih aktif.

Prasyarat: Xvfb, python-xlib, `cargo build -p nusa-e2e-lifecycle`.
Jalankan: python3 tests/e2e/desktop-close.py target/debug/nusa-e2e-lifecycle
"""
import http.server, os, select, shutil, subprocess, sys, tempfile, threading, time
from Xlib import X, display, protocol

# Server yang TIDAK boleh menerima permintaan: navigasi, iframe, dan popup ke
# sini harus diblokir webview (ADR-014).
hits = []
class Probe(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        hits.append(self.path)
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b"<html>asing</html>")
    def log_message(self, *a):
        pass
srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Probe)
threading.Thread(target=srv.serve_forever, daemon=True).start()
# xdg-open palsu: mencatat URL yang diminta open_url.
fake_bin = tempfile.mkdtemp()
OPENED = os.path.join(fake_bin, "opened.txt")
with open(os.path.join(fake_bin, "xdg-open"), "w") as f:
    f.write(f'#!/bin/sh\nprintf "%s\\n" "$1" >> {OPENED}\n')
os.chmod(os.path.join(fake_bin, "xdg-open"), 0o755)

binary = sys.argv[1]
# Log + data dir di bawah satu direktori sementara yang dibersihkan di akhir.
tmp = tempfile.mkdtemp(prefix="nusa-e2e-desktop-close-")
LOG = os.path.join(tmp, "e2e.log")
DATA = os.path.join(tmp, "data")


def start_xvfb():
    """Mulai Xvfb pada display yang dipilih sendiri (`-displayfd`) supaya aman
    dijalankan berdampingan dengan skrip X11 lain (tidak mematok :97)."""
    r, w = os.pipe()
    xvfb = subprocess.Popen(["Xvfb", "-displayfd", str(w), "-screen", "0",
                             "800x600x24"],
                            pass_fds=(w,), stdout=subprocess.DEVNULL,
                            stderr=subprocess.DEVNULL)
    os.close(w)
    num = ""
    deadline = time.time() + 30
    while time.time() < deadline:
        if xvfb.poll() is not None:
            raise AssertionError("Xvfb keluar sebelum menyebut nomor display")
        if select.select([r], [], [], 1)[0]:
            num = os.read(r, 64).decode().strip()
            if num:
                break
    os.close(r)
    if not num.isdigit():
        raise AssertionError(f"Xvfb tidak menyebut nomor display: {num!r}")
    return xvfb, f":{num}"


xvfb, disp = start_xvfb()
env = dict(os.environ, DISPLAY=disp, NUSA_DATA_DIR=DATA, NUSA_E2E_LOG=LOG,
           NUSA_E2E_PROBE_PORT=str(srv.server_address[1]),
           PATH=fake_bin + os.pathsep + os.environ.get("PATH", ""))
app = subprocess.Popen([binary], env=env)
try:
    d = display.Display(disp)
    root = d.screen().root
    WM_DELETE = d.intern_atom("WM_DELETE_WINDOW")
    WM_PROTOCOLS = d.intern_atom("WM_PROTOCOLS")

    NET_WM_NAME = d.intern_atom("_NET_WM_NAME")
    UTF8 = d.intern_atom("UTF8_STRING")
    TITLE = "Nusa Lifecycle"

    def title(w):
        # GTK bisa hanya mengisi _NET_WM_NAME (UTF-8), bukan WM_NAME.
        try:
            p = w.get_full_property(NET_WM_NAME, UTF8)
            if p and p.value:
                v = p.value
                return v.decode() if isinstance(v, bytes) else str(v)
            return w.get_wm_name()
        except Exception:  # jendela hilang di tengah pencarian
            return None

    def find(w):
        if title(w) == TITLE:
            return w
        try:
            children = w.query_tree().children
        except Exception:
            return None
        for c in children:
            r = find(c)
            if r:
                return r
        return None

    # Runner CI baru bisa lambat memulai proses WebKit: tunggu sampai 60 dtk.
    win = None
    deadline = time.time() + 60
    while time.time() < deadline:
        assert app.poll() is None, f"aplikasi keluar sendiri (kode {app.returncode})"
        win = find(root)
        if win:
            break
        time.sleep(0.25)
    assert win, "jendela tidak muncul dalam 60 dtk"
    print(f"jendela muncul setelah {60 - (deadline - time.time()):.1f} dtk")
    # Interval berdetak (20 tick x 20 ms) di event loop native.
    deadline = time.time() + 30
    while time.time() < deadline:
        if os.path.exists(LOG) and "ticks=20" in open(LOG).read():
            break
        time.sleep(0.1)
    else:
        raise AssertionError("interval tidak berdetak dalam 30 dtk")
    print("ok    desktop: interval berdetak")
    # 21 interval aktif dilayani satu thread penjadwal (bukan satu thread per
    # interval).
    names = []
    for t in os.listdir(f"/proc/{app.pid}/task"):
        try:
            names.append(open(f"/proc/{app.pid}/task/{t}/comm").read().strip())
        except OSError:
            pass
    timer_threads = names.count("nusa-timer")
    print(f"thread: {len(names)} total, {timer_threads} nusa-timer")
    assert timer_threads == 1, names
    print("ok    desktop: 21 interval, 1 thread timer")
    deadline = time.time() + 30
    probe = None
    while time.time() < deadline:
        for line in open(LOG).read().splitlines():
            if line.startswith("probe="):
                probe = line[len("probe="):]
        if probe and os.path.exists(OPENED):
            break
        time.sleep(0.1)
    print(f"probe: {probe}; permintaan ke server asing: {hits}")
    assert probe, "probe IPC tidak selesai (halaman berpindah?)"
    before, nav, frame, popup, after = probe.split("|")
    assert nav == before and after == before, f"halaman berpindah: {probe}"
    assert frame != "lintas-asal" and "127.0.0.1" not in frame, f"iframe asing dimuat: {frame}"
    assert popup == "popup-null", "window.open harus ditolak"
    assert hits == [], f"webview memuat URL asing: {hits}"
    print("ok    desktop: navigasi, iframe, dan popup asing diblokir")
    opened = open(OPENED).read().split()
    assert opened == ["https://contoh.invalid/tautan?a=1&b=2"], opened
    print("ok    desktop: tautan eksternal diteruskan ke open_url")
    router = next((l[len("router="):] for l in open(LOG).read().splitlines()
                   if l.startswith("router=")), None)
    print(f"router: {router}")
    assert router == "root|r:satu dua:a b|r:baru:-|r:satu dua:a b|r:baru:-|r:satu dua:a b|root", router
    print("ok    desktop: riwayat route (redirect replace, back, forward)")
    assert app.poll() is None, "aplikasi keluar sebelum ditutup"
    ev = protocol.event.ClientMessage(window=win, client_type=WM_PROTOCOLS,
                                      data=(32, [WM_DELETE, X.CurrentTime, 0, 0, 0]))
    win.send_event(ev, event_mask=X.NoEventMask)
    d.flush()
    t0 = time.time()
    code = app.wait(timeout=15)  # runner CI lambat: keluar normal ±4 dtk di sana
    print(f"proses keluar dengan kode {code} dalam {time.time() - t0:.2f} dtk")
    assert code == 0
    print("ok    desktop: tutup jendela menghentikan aplikasi")
finally:
    if app.poll() is None:
        app.kill()
    xvfb.kill()
    srv.shutdown()
    shutil.rmtree(tmp, ignore_errors=True)
    shutil.rmtree(fake_bin, ignore_errors=True)
