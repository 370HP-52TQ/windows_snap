"""Optional lifecycle checks for a fresh WindowSnap profile on Windows.

With --tray, opens ONLY the new test instance on the interactive desktop for
a few seconds to exercise Explorer's tray. Other tests use a private desktop.
Does not touch Windows sign-in settings and never requests UAC elevation.
"""
from desktop import (u, c, ptr, w, bind, send, post, find, child, desktop, attach,
                     Process, Startup, launch, wait, k, pump, Path, os, sys, capture)
import winreg
import subprocess
import time

KEY = r"Software\WindowSnapRust"


def read(name):
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY) as key:
        return winreg.QueryValueEx(key, name)[0]


def get_window(pid, cls="WindowSnapRust.Main"):
    more = bind(u, "FindWindowExW", ptr, ptr, ptr, c.c_wchar_p, c.c_wchar_p)
    for _ in range(100):
        win = None
        while (win := more(None, win, cls, None)):
            owner = w.DWORD()
            u.GetWindowThreadProcessId(ptr(win), c.byref(owner))
            if owner.value == pid:
                return win
        pump(0.02)
    raise AssertionError(f"test window {cls} missing")


def choose(pid, button, remember=False):
    box = get_window(pid, "#32770")
    pump(0.1)
    try:
        mode = read("Theme")
    except FileNotFoundError:
        mode = 0
    check_colors(box, system_dark() if mode == 0 else mode == 2, False)
    if remember:
        send(child(box,203), 0xf5, 0, 0)
        assert send(child(box,203), 0xf0,0,0)==1
    post(child(box,button), 0xf5, 0, 0)
    pump(0.2)


def start(exe, name):
    si = Startup(size=c.sizeof(Startup), desktop=name)
    proc = Process()
    assert launch(str(exe), None, None, None, False, 0, None, None, c.byref(si), c.byref(proc))
    return proc


def system_dark():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER,
                            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") as key:
            return winreg.QueryValueEx(key, "AppsUseLightTheme")[0] == 0
    except FileNotFoundError:
        return False


def check_colors(hwnd, dark, settings=True):
    """Read only the test window's client area, using an offscreen DC."""
    g = c.WinDLL("gdi32")
    dpi = u.GetDpiForWindow(ptr(hwnd))
    dc = bind(u, "GetDC", ptr, ptr)(hwnd)
    dst = bind(g, "CreateCompatibleDC", ptr, ptr)(dc)
    bmp = bind(g, "CreateCompatibleBitmap", ptr, ptr, c.c_int, c.c_int)(dc, dpi*6, dpi*8)
    select = bind(g, "SelectObject", ptr, ptr, ptr)
    old = select(dst, bmp)
    try:
        assert u.PrintWindow(ptr(hwnd), ptr(dst), 3)
        def pixel(x, y):
            return g.GetPixel(ptr(dst), round(x*dpi/96), round(y*dpi/96))
        bg = pixel(4,4)
        assert (max(bg & 255, (bg >> 8) & 255, (bg >> 16) & 255) < 100) == dark, (hex(bg), dark)
        if settings:
            surface = pixel(190, 50)
            assert surface == pixel(240, 102), ("slider color stale", hex(surface), hex(pixel(240,102)))
    finally:
        select(dst, old)
        g.DeleteObject(ptr(bmp))
        g.DeleteDC(ptr(dst))
        u.ReleaseDC(ptr(hwnd), ptr(dc))


def confirm_duplicate(pid):
    warning = get_window(pid, "#32770")
    pump(0.1)
    title = c.create_unicode_buffer(100)
    send(warning, 0xD, len(title), c.addressof(title))
    assert "중복 실행" in title.value
    capture(warning, "duplicate")
    check_colors(warning, system_dark(), False)
    button = bind(u, "FindWindowExW", ptr, ptr, ptr, c.c_wchar_p, c.c_wchar_p)(warning, None, "Button", None)
    assert button and u.IsWindowVisible(ptr(warning)), (button, u.IsWindowVisible(ptr(warning)))
    post(button, 0xf5, 0, 0)


def simultaneous(exe):
    name = f"WindowSnapLaunch-{os.getpid()}"
    desk = desktop(name, None, None, 0, 0x01ff, None)
    assert desk and attach(desk)
    procs = []
    try:
        for _ in range(2):
            procs.append(start(exe, name))
        pump(0.45)
        root = get_window(procs[0].pid)
        assert u.IsWindowVisible(ptr(root))
        confirm_duplicate(procs[1].pid)
        assert wait(procs[1].handle, 1000) == 0
        assert wait(procs[0].handle, 0) != 0 and u.IsWindowVisible(ptr(root))
        print("back-to-back launches: first still active, second exited after warning")
        post(root, 0x10, 0, 0)
        choose(procs[0].pid, 202)
        assert wait(procs[0].handle, 1000) == 0
    finally:
        for p in procs:
            if wait(p.handle, 0) != 0:
                k.TerminateProcess(ptr(p.handle), 1)
                wait(p.handle, 1000)


def remembered(exe):
    name = f"WindowSnapPreferences-{os.getpid()}"
    desk = desktop(name, None, None, 0, 0x01ff, None)
    assert desk and attach(desk)
    proc = start(exe, name)
    try:
        root = get_window(proc.pid)
        pump(0.25)
        edit, slider = child(root, 101), child(root, 102)
        system, light, dark = [child(root, i) for i in (108, 109, 110)]
        assert system and light and dark, "missing theme controls"
        check_colors(root, system_dark())
        for button, theme in [(dark,2), (light,1), (system,0), (dark,2)]:
            send(button, 0xf5, 0, 0)
            pump(0.1)
            assert read("Theme") == theme
            capture(root, ["system", "light", "dark"][theme])
            check_colors(root, system_dark() if theme == 0 else theme == 2)
        def cancel_dialog():
            post(root, 0x10, 0, 0)
            box = get_window(proc.pid, "#32770")
            pump(0.08)
            post(box, 0x111, 2, 0)
            pump(0.07)
        cancel_dialog()
        before = u.GetGuiResources(ptr(proc.handle), 0)
        for _ in range(5):
            cancel_dialog()
        after = u.GetGuiResources(ptr(proc.handle), 0)
        print("GDI objects before/after five more dialogs", before, after)
        assert 0 < before and after <= before + 2
        send(slider, 1029, 1, 42)
        send(root, 0x114, 0, slider)
        pump(0.5)
        assert read("DistancePx") == 42
        for px in (0, 7, 100):
            value = c.create_unicode_buffer(str(px))
            send(edit, 0xC, 0, c.addressof(value))
            assert send(slider, 0x400, 0, 0) == px
        post(root, 0x10, 0, 0)
        choose(proc.pid, 202, True)
        assert wait(proc.handle, 1500) == 0
        assert read("CloseAction") == 2 and read("DistancePx") == 100
        print("slider, numeric entry and remember-exit checkbox passed")
        proc = start(exe, name)
        root = get_window(proc.pid)
        pump(0.3)
        assert send(child(root, 102), 0x400, 0, 0) == 100
        assert read("Theme") == 2
        check_colors(root, True)
        print("first launch, manual theme changes, system setting and restart passed")
        capture(root, "dark-restored")
        post(root, 0x112, 0xf020, 0)
        assert wait(proc.handle, 1500) == 0, "minimize did not use saved exit action"
        print("distance and saved close action restored on next launch")
    finally:
        if wait(proc.handle, 0) != 0:
            k.TerminateProcess(ptr(proc.handle), 1)
            wait(proc.handle, 1000)


def idle_usage(p):
    class Counters(c.Structure):
        _fields_ = [("size", w.DWORD), ("page_faults", w.DWORD),
                    ("peak_set", c.c_size_t), ("working_set", c.c_size_t),
                    ("other", c.c_size_t * 6), ("private", c.c_size_t)]

    handle = ptr(int(p._handle))

    def cpu_time():
        start, end, kernel, user = (c.c_ulonglong() for _ in range(4))
        assert k.GetProcessTimes(handle, c.byref(start), c.byref(end), c.byref(kernel), c.byref(user))
        return (kernel.value + user.value) / 10000

    start = cpu_time()
    time.sleep(3)
    elapsed = cpu_time() - start
    mem = Counters(size=c.sizeof(Counters))
    assert k.K32GetProcessMemoryInfo(handle, c.byref(mem), mem.size)
    print(f"Idle for 3s: CPU {elapsed:.2f} ms, working set {mem.working_set/1048576:.2f} MiB, "
          f"private {mem.private/1048576:.2f} MiB")


def tray(exe):
    assert not find("WindowSnapRust.Main", None), "close current WindowSnap before tray test"
    p = subprocess.Popen([str(exe), "--tray"], creationflags=subprocess.CREATE_NO_WINDOW)
    try:
        root = get_window(p.pid)
        time.sleep(0.8)
        assert not u.IsWindowVisible(ptr(root)) and p.poll() is None, "tray startup failed"
        idle_usage(p)
        post(root, 0x8001, 1, 0x400)
        pump(0.3)
        assert u.IsWindowVisible(ptr(root))
        post(root, 0x112, 0xf020, 0)
        choose(p.pid, 201, True)
        assert not u.IsWindowVisible(ptr(root)) and read("CloseAction") == 1
        second = subprocess.Popen([str(exe)], creationflags=subprocess.CREATE_NO_WINDOW)
        try:
            confirm_duplicate(second.pid)
            assert second.wait(2) == 0
        finally:
            if second.poll() is None:
                second.terminate()
                second.wait(2)
        assert p.poll() is None and not u.IsWindowVisible(ptr(root))
        post(root, 0x8001, 1, 0x400)
        pump(0.25)
        assert u.IsWindowVisible(ptr(root))
        post(root, 0x10, 0, 0)
        pump(0.3)
        assert not u.IsWindowVisible(ptr(root)) and p.poll() is None
        print("tray launch, open, minimize, remember-tray, duplicate warning and close-to-tray passed")
    finally:
        if p.poll() is None:
            if 'root' in locals():
                send(root, 0x16, 1, 0)  # WM_ENDSESSION removes this test icon.
            p.terminate()
            p.wait(2)


if __name__ == "__main__":
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY):
            raise RuntimeError("Test requires an unused WindowSnap registry key")
    except FileNotFoundError:
        pass
    try:
        test = tray if "--tray" in sys.argv else simultaneous if "--duplicate" in sys.argv else remembered
        test(Path(sys.argv[1]).resolve())
    finally:
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY, 0,
                                winreg.KEY_QUERY_VALUE | winreg.KEY_SET_VALUE) as key:
                for name, allowed in [("CloseAction", (1, 2)), ("DistancePx", (0, 7, 42, 100)), ("Theme", (0,1,2))]:
                    try:
                        if winreg.QueryValueEx(key, name)[0] in allowed:
                            winreg.DeleteValue(key, name)
                    except FileNotFoundError:
                        pass
                empty = winreg.QueryInfoKey(key)[:2] == (0, 0)
            if empty:
                winreg.DeleteKey(winreg.HKEY_CURRENT_USER, KEY)
        except FileNotFoundError:
            pass
