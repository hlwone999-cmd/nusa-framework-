#!/usr/bin/env python3
"""Uji E2E desktop (Linux/X11) untuk gerbang IPC (5D, U6): halaman yang
sungguhan mengirim 9 payload IPC rusak/oversize lewat `window.ipc.postMessage`
(JSON terpotong, field tidak lengkap, id tidak valid, skema terlarang, kontrol
biner, > 1 MiB) — TIDAK SATU PUN boleh hilang diam-diam. Sesuai arsitektur,
bukti penanganannya muncul di tiga jalur log native (stderr):

1. 7 payload rusak di decoder wire → `Incoming::Rejected` → handler native
   mencatat dengan hitungan berjalan: `[ipc] payload ditolak #N: <alasan>`;
2. payload `open javascript:alert(1)` adalah event valid → kebijakan
   `open_url` menolaknya: `tautan ... tidak dibuka: skema "javascript" ...`;
3. payload `js-error {{` adalah event valid → dilaporkan: `error JavaScript: {{`.

Skrip menunggu KE-9 jejak (hitungan #7 + 2 jejak jalur lain) SEBELUM menutup
aplikasi, jadi payload 2 MiB benar-benar sudah diproses. Setelah itu aplikasi
tetap hidup dan tetap bisa ditutup normal (exit 0).

Prasyarat: Xvfb, python-xlib, `cargo build -p nusa-e2e-lifecycle`.
Jalankan: python3 tests/e2e/ipc-malformed.py target/debug/nusa-e2e-lifecycle
"""
import os, select, shutil, subprocess, sys, tempfile, time
from Xlib import X, display, protocol

binary = sys.argv[1]
tmp = tempfile.mkdtemp(prefix="nusa-e2e-ipc-")
LOG = os.path.join(tmp, "e2e.log")
ERR = os.path.join(tmp, "stderr.log")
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
errfile = None
try:
    d = display.Display(disp)
    root = d.screen().root
    WM_DELETE = d.intern_atom("WM_DELETE_WINDOW")
    WM_PROTOCOLS = d.intern_atom("WM_PROTOCOLS")
    NET_WM_NAME = d.intern_atom("_NET_WM_NAME")
    UTF8 = d.intern_atom("UTF8_STRING")

    def title(w):
        try:
            p = w.get_full_property(NET_WM_NAME, UTF8)
            if p and p.value:
                v = p.value
                return v.decode() if isinstance(v, bytes) else str(v)
            return w.get_wm_name()
        except Exception:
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

    def wait_window():
        win = None
        deadline = time.time() + 60
        while time.time() < deadline:
            assert app.poll() is None, f"aplikasi keluar sendiri (kode {app.returncode})"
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

    def wait_stderr(sub, count=1, timeout=60):
        """Tunggu `count` baris stderr yang memuat `sub` (bukti log native)."""
        lines = []
        deadline = time.time() + timeout
        while time.time() < deadline:
            assert app.poll() is None, f"aplikasi keluar sendiri (kode {app.returncode})"
            if os.path.exists(ERR):
                with open(ERR, errors="replace") as f:
                    lines = [l.strip() for l in f if sub in l]
                if len(lines) >= count:
                    return lines
            time.sleep(0.2)
        raise AssertionError(
            f"{sub!r} hanya {len(lines)} dari {count} dalam {timeout} dtk; "
            f"stderr terakhir:\n{err_tail()}")

    def wait_rejections(n, timeout=60):
        """Tunggu bukti penolakan decoder wire dari sisi native: handler IPC
        mencatat tiap payload ditolak dengan hitungan berjalan (diag → stderr)."""
        return wait_stderr("payload ditolak #", count=n, timeout=timeout)

    def err_tail(limit=2000):
        if not os.path.exists(ERR):
            return "(stderr kosong)"
        return open(ERR, errors="replace").read()[-limit:]

    errfile = open(ERR, "wb")
    env = dict(os.environ, DISPLAY=disp, NUSA_E2E_LOG=LOG,
               NUSA_E2E_SCENARIO="ipc-malformed")
    app = subprocess.Popen([binary], env=env, stderr=errfile)
    win = wait_window()
    line = wait_log("e2e:ipc=alive")
    print(f"probe: {line}")
    assert "result=sent:9/9" in line, f"probe tidak mengirim 9 payload: {line}"
    # Bukti penanganan dari sisi native — tunggu semua payload diproses
    # (termasuk 2 MiB) sebelum menutup aplikasi.
    rej = wait_rejections(7)
    for l in rej:
        print(f"native: {l}")
    assert "#7:" in rej[-1], f"hitungan penolakan decoder tidak sampai 7: {rej[-1]}"
    open_rej = wait_stderr('tautan "javascript:alert(1)" tidak dibuka')
    for l in open_rej:
        print(f"native: {l}")
    js_err = wait_stderr("[nusa] error JavaScript: {{")
    for l in js_err:
        print(f"native: {l}")
    # Aplikasi masih hidup dan jendela masih ada setelah semua payload rusak.
    assert app.poll() is None, "aplikasi mati setelah payload rusak"
    assert find(root), "jendela hilang setelah payload rusak"
    # Tidak boleh ada panic di stderr.
    err_text = err_tail()
    assert "panicked" not in err_text, f"panic di stderr:\n{err_text}"
    print("ok    ipc: 9/9 payload tercatat — 7 ditolak decoder, 1 ditolak "
          "kebijakan open_url, 1 dilaporkan JsError; aplikasi tetap hidup")
    # Tutup normal: shutdown yang rapi tetap bekerja setelah IPC rusak.
    ev = protocol.event.ClientMessage(window=win, client_type=WM_PROTOCOLS,
                                      data=(32, [WM_DELETE, X.CurrentTime, 0, 0, 0]))
    win.send_event(ev, event_mask=X.NoEventMask)
    d.flush()
    code = app.wait(timeout=15)
    assert code == 0, f"proses keluar dengan kode {code}, harus 0"
    print("ok    ipc: aplikasi masih bisa ditutup normal (exit 0)")
finally:
    if errfile is not None:
        errfile.close()
    if app is not None and app.poll() is None:
        app.kill()
    xvfb.kill()
    shutil.rmtree(tmp, ignore_errors=True)
