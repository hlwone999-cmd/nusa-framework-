#!/usr/bin/env python3
"""Uji E2E desktop (Linux/X11) untuk gerbang Storage (5D, R8/U6): aplikasi
menulis satu nilai lewat API storage yang sungguhan (FileStorage di
NUSA_DATA_DIR), jendela ditutup lewat WM_DELETE_WINDOW (proses keluar 0), lalu
aplikasi dimulai ulang dengan NUSA_DATA_DIR yang sama — nilai harus bertahan.

Prasyarat: Xvfb, python-xlib, `cargo build -p nusa-e2e-lifecycle`.
Jalankan: python3 tests/e2e/storage-restart.py target/debug/nusa-e2e-lifecycle
"""
import os, select, shutil, subprocess, sys, tempfile, time
from Xlib import X, display, protocol

binary = sys.argv[1]
# Data dir + log E2E di dalam satu direktori sementara yang dibersihkan di
# akhir; data dir tetap dirandom per menjalankan agar run lama tak tercampur.
tmp = tempfile.mkdtemp(prefix="nusa-e2e-storage-")
data_dir = os.path.join(tmp, "data")
LOG = os.path.join(tmp, "e2e.log")
TITLE = "Nusa Lifecycle"


def start_xvfb():
    """Mulai Xvfb pada display yang dipilih sendiri (`-displayfd`) supaya aman
    dijalankan berdampingan dengan skrip X11 lain (tidak mematok :98/:99)."""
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
app = None
try:
    d = display.Display(disp)
    root = d.screen().root
    WM_DELETE = d.intern_atom("WM_DELETE_WINDOW")
    WM_PROTOCOLS = d.intern_atom("WM_PROTOCOLS")
    NET_WM_NAME = d.intern_atom("_NET_WM_NAME")
    UTF8 = d.intern_atom("UTF8_STRING")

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

    def wait_window(a):
        # Runner CI baru bisa lambat memulai proses WebKit: tunggu sampai 60 dtk.
        win = None
        deadline = time.time() + 60
        while time.time() < deadline:
            assert a.poll() is None, f"aplikasi keluar sendiri (kode {a.returncode})"
            win = find(root)
            if win:
                return win
            time.sleep(0.25)
        raise AssertionError("jendela tidak muncul dalam 60 dtk")

    def wait_log(prefix, timeout=60):
        deadline = time.time() + timeout
        while time.time() < deadline:
            assert app.poll() is None, f"aplikasi keluar sendiri (kode {app.returncode})"
            if os.path.exists(LOG):
                for line in open(LOG).read().splitlines():
                    if line.startswith(prefix):
                        return line
            time.sleep(0.2)
        isi = open(LOG).read() if os.path.exists(LOG) else "(kosong)"
        raise AssertionError(f"{prefix!r} tidak muncul dalam {timeout} dtk; log: {isi}")

    def close_and_wait_exit(a, win):
        ev = protocol.event.ClientMessage(window=win, client_type=WM_PROTOCOLS,
                                          data=(32, [WM_DELETE, X.CurrentTime, 0, 0, 0]))
        win.send_event(ev, event_mask=X.NoEventMask)
        d.flush()
        code = a.wait(timeout=15)  # runner CI lambat: keluar normal ±4 dtk di sana
        assert code == 0, f"proses keluar dengan kode {code}, harus 0"

    def launch(scenario):
        env = dict(os.environ, DISPLAY=disp, NUSA_DATA_DIR=data_dir,
                   NUSA_E2E_LOG=LOG, NUSA_E2E_SCENARIO=scenario)
        return subprocess.Popen([binary], env=env)

    # --- Run 1: tulis nilai lewat storage sungguhan, tutup aplikasi ---
    app = launch("storage-write")
    win = wait_window(app)
    line = wait_log("e2e:storage=written")
    value = line.split("value=", 1)[1]
    print(f"run1 : tulis {value!r} ke storage (NUSA_DATA_DIR={data_dir})")
    close_and_wait_exit(app, win)
    print("run1 : jendela ditutup, proses keluar 0")

    # --- Run 2: mulai ulang dengan NUSA_DATA_DIR yang sama ---
    if os.path.exists(LOG):
        os.remove(LOG)
    app = launch("storage-read")
    win = wait_window(app)
    line = wait_log("e2e:storage=read")
    value2 = line.split("value=", 1)[1]
    assert value2 == value, f"storage tidak persisten: tulis {value!r}, baca {value2!r}"
    print(f"run2 : baca {value2!r} — nilai bertahan antar restart")
    close_and_wait_exit(app, win)
    print("ok    storage: nilai persisten setelah aplikasi ditutup dan dimulai ulang")
finally:
    if app is not None and app.poll() is None:
        app.kill()
    xvfb.kill()
    shutil.rmtree(tmp, ignore_errors=True)
