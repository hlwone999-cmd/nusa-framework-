#!/usr/bin/env python3
"""Harness lintas-platform (Linux/Windows/macOS) untuk probe desktop yang
sungguhan: aplikasi diluncurkan, interval berdetak, probe origin/TOFU dijalankan
dari halaman (navigasi top-level, iframe, dan popup ke origin asing harus
diblokir — SF-11/ADR-014), riwayat route diverifikasi, lalu jendela ditutup
secara normal (proses keluar 0).

Linux (CI): sama dengan desktop-close.py — berjalan di Xvfb (dipilih sendiri
via `-displayfd` bila DISPLAY kosong), close via WM_DELETE_WINDOW (python-xlib),
cek "satu thread timer" via /proc, dan tautan eksternal diverifikasi lewat
xdg-open palsu.

Windows (WebView2) / macOS (WKWebView) — sengaja dieksekusi di W9
([[Execution-Waves]]), tetapi harness ini sudah siap dan tidak lagi bergantung
pada X11 di sana:
- Windows: jendela ditutup lewat WM_CLOSE (user32.FindWindowW + PostMessageW,
  ctypes — setara WM_DELETE_WINDOW);
- macOS: tombol tutup jendela diklik lewat `osascript` (AXCloseButton), dengan
  cadangan `quit`;
- cek /proc dan fake xdg-open hanya di Linux (di luar Linux dilewati dengan
  catatan; open_url Windows/macOS diverifikasi di W9 sesuai mekanisme lokalnya).

Prasyarat: `cargo build -p nusa-e2e-lifecycle` (Linux CI: + python-xlib).
Jalankan: python3 tests/e2e/desktop-probe.py target/debug/nusa-e2e-lifecycle
"""
import http.server, os, shutil, subprocess, sys, tempfile, threading, time

binary = sys.argv[1]
IS_LINUX = sys.platform.startswith("linux")
IS_MAC = sys.platform == "darwin"
tmp = tempfile.mkdtemp(prefix="nusa-e2e-desktop-")
LOG = os.path.join(tmp, "e2e.log")
DATA = os.path.join(tmp, "data")
TITLE = "Nusa Lifecycle"


def start_xvfb():
    """Mulai Xvfb pada display yang dipilih sendiri (`-displayfd`); hanya di
    Linux bila DISPLAY belum diset."""
    import select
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


# Server asing yang TIDAK boleh menerima permintaan: navigasi, iframe, dan
# popup ke sini harus diblokir webview (origin pinning TOFU, SF-11/ADR-014).
hits = []


class Foreign(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        hits.append(self.path)
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b"<html>asing</html>")

    def log_message(self, *a):
        pass


srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Foreign)
threading.Thread(target=srv.serve_forever, daemon=True).start()

# Linux: xdg-open palsu mencatat URL yang diminta open_url.
fake_bin = tempfile.mkdtemp(prefix="nusa-e2e-open-")
OPENED = os.path.join(fake_bin, "opened.txt")
if IS_LINUX:
    with open(os.path.join(fake_bin, "xdg-open"), "w") as f:
        f.write(f'#!/bin/sh\nprintf "%s\\n" "$1" >> {OPENED}\n')
    os.chmod(os.path.join(fake_bin, "xdg-open"), 0o755)

xvfb = None
app = None
try:
    env = dict(os.environ, NUSA_DATA_DIR=DATA, NUSA_E2E_LOG=LOG,
               NUSA_E2E_PROBE_PORT=str(srv.server_address[1]),
               PATH=fake_bin + os.pathsep + os.environ.get("PATH", ""))
    if IS_LINUX:
        if not os.environ.get("DISPLAY"):
            xvfb, disp = start_xvfb()
            env["DISPLAY"] = disp
        env.setdefault("DISPLAY", ":0")
    app = subprocess.Popen([binary], env=env)

    def read_log():
        return open(LOG).read() if os.path.exists(LOG) else ""

    def wait_log(sub, what, timeout=60):
        deadline = time.time() + timeout
        while time.time() < deadline:
            assert app.poll() is None, \
                f"aplikasi keluar sendiri (kode {app.returncode})"
            if sub in read_log():
                return
            time.sleep(0.2)
        raise AssertionError(f"{what} tidak tercapai dalam {timeout} dtk; log:\n{read_log()[-2000:]}")

    wait_log("ticks=20", "interval berdetak")
    print("ok    probe: interval berdetak")
    if IS_LINUX:
        names = []
        for t in os.listdir(f"/proc/{app.pid}/task"):
            try:
                names.append(open(f"/proc/{app.pid}/task/{t}/comm").read().strip())
            except OSError:
                pass
        timer_threads = names.count("nusa-timer")
        print(f"thread: {len(names)} total, {timer_threads} nusa-timer")
        assert timer_threads == 1, names
        print("ok    probe: banyak interval, satu thread timer")
    else:
        print("skip  probe: cek /proc/<pid>/task hanya di Linux (W9)")

    wait_log("router=", "probe router selesai")
    wait_log("probe=", "probe origin selesai")
    probe = [l[len("probe="):] for l in read_log().splitlines()
             if l.startswith("probe=")][-1]
    print(f"probe: {probe}; permintaan ke server asing: {hits}")
    before, nav, frame, popup, after = probe.split("|")
    # Origin pinning TOFU (SF-11): halaman tetap di asal pertama; navigasi,
    # iframe, dan popup ke origin asing diblokir; server asing 0 hit.
    assert nav == before and after == before, f"halaman berpindah: {probe}"
    assert frame != "lintas-asal" and "127.0.0.1" not in frame, \
        f"iframe asing dimuat: {frame}"
    assert popup == "popup-null", "window.open harus ditolak"
    assert hits == [], f"webview memuat URL asing: {hits}"
    print("ok    probe: origin terkunci (TOFU) — navigasi, iframe, popup asing diblokir, server asing 0 hit")
    router = [l[len("router="):] for l in read_log().splitlines()
              if l.startswith("router=")][-1]
    print(f"router: {router}")
    assert router == "root|r:satu dua:a b|r:baru:-|r:satu dua:a b|r:baru:-|r:satu dua:a b|root", router
    print("ok    probe: riwayat route (redirect replace, back, forward)")
    if IS_LINUX:
        deadline = time.time() + 30
        while time.time() < deadline:
            assert app.poll() is None, \
                f"aplikasi keluar sendiri (kode {app.returncode})"
            if os.path.exists(OPENED):
                break
            time.sleep(0.2)
        assert os.path.exists(OPENED), "open_url tidak dipanggil"
        opened = open(OPENED).read().split()
        assert opened == ["https://contoh.invalid/tautan?a=1&b=2"], opened
        print("ok    probe: tautan eksternal diteruskan ke open_url (xdg-open palsu)")
    else:
        print("skip  probe: verifikasi open_url dinamis (fake launcher) — W9")

    assert app.poll() is None, "aplikasi keluar sebelum ditutup"
    if IS_LINUX:
        from Xlib import X, display, protocol
        d = display.Display(env["DISPLAY"])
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

        win = None
        deadline = time.time() + 60
        while time.time() < deadline:
            assert app.poll() is None, \
                f"aplikasi keluar sendiri (kode {app.returncode})"
            win = find(root)
            if win:
                break
            time.sleep(0.25)
        assert win, "jendela tidak muncul dalam 60 dtk"
        ev = protocol.event.ClientMessage(window=win, client_type=WM_PROTOCOLS,
                                          data=(32, [WM_DELETE, X.CurrentTime, 0, 0, 0]))
        win.send_event(ev, event_mask=X.NoEventMask)
        d.flush()
        print("close: WM_DELETE_WINDOW terkirim")
    elif sys.platform == "win32":
        import ctypes
        user32 = ctypes.windll.user32
        hwnd = None
        deadline = time.time() + 60
        while time.time() < deadline and not hwnd:
            hwnd = user32.FindWindowW(None, TITLE)
            if not hwnd:
                time.sleep(0.25)
        assert hwnd, f"jendela {TITLE!r} tidak ditemukan"
        WM_CLOSE = 0x0010
        assert user32.PostMessageW(hwnd, WM_CLOSE, 0, 0), "PostMessageW gagal"
        print("close: WM_CLOSE terkirim (Windows)")
    elif IS_MAC:
        script = ('tell application "System Events" to tell (first process '
                  'whose name contains "nusa-e2e-lifecycle") to perform action '
                  '"AXPress" of (first button whose subrole is "AXCloseButton") '
                  'of window 1')
        r = subprocess.run(["osascript", "-e", script], capture_output=True)
        if r.returncode != 0:
            print(f"close: tombol tutup gagal ({r.stderr.decode().strip()[:120]}), cadangan: quit")
            subprocess.run(["osascript", "-e",
                            'tell application "System Events" to tell (first '
                            'process whose name contains "nusa-e2e-lifecycle") '
                            'to click menu item "Quit" of menu 1 of menu bar item '
                            '"nusa-e2e-lifecycle" of menu bar 1'], check=False)
        else:
            print("close: tombol tutup jendela diklik (macOS)")
    else:
        raise AssertionError(f"platform tidak didukung harness: {sys.platform}")

    code = app.wait(timeout=25)  # Linux CI ±4 dtk; Win/mac dilonggarkan
    assert code == 0, f"proses keluar dengan kode {code}, harus 0"
    print("ok    probe: tutup jendela menghentikan aplikasi (exit 0)")
finally:
    if app is not None and app.poll() is None:
        app.kill()
    if xvfb is not None:
        xvfb.kill()
    srv.shutdown()
    shutil.rmtree(tmp, ignore_errors=True)
    shutil.rmtree(fake_bin, ignore_errors=True)
