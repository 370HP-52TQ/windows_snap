"""Win32 integration test, 64-bit CPython, no packages required.

Run with python tests/desktop.py path/to/window-snap.exe.
All test windows run on a private, non-interactive desktop.
"""
import ctypes as c
from ctypes import wintypes as w
from pathlib import Path
import os
import struct
import sys
import time
import threading

u = c.WinDLL("user32", use_last_error=True)
k = c.WinDLL("kernel32", use_last_error=True)
dwm = c.WinDLL("dwmapi")
ptr, string, number = c.c_void_p, c.c_wchar_p, c.c_ssize_t


def bind(lib, name, result, *args):
    f = getattr(lib, name)
    f.argtypes, f.restype = args, result
    return f


desktop = bind(u, "CreateDesktopW", ptr, string, ptr, ptr, w.DWORD, w.DWORD, ptr)
attach = bind(u, "SetThreadDesktop", w.BOOL, ptr)
create = bind(u, "CreateWindowExW", ptr, w.DWORD, string, string, w.DWORD,
              c.c_int, c.c_int, c.c_int, c.c_int, ptr, ptr, ptr, ptr)
find = bind(u, "FindWindowW", ptr, string, string)
child = bind(u, "GetDlgItem", ptr, ptr, c.c_int)
send = bind(u, "SendMessageW", number, ptr, w.UINT, number, number)
post = bind(u, "PostMessageW", w.BOOL, ptr, w.UINT, number, number)
notify = bind(u, "NotifyWinEvent", None, w.DWORD, ptr, w.LONG, w.LONG)
move = bind(u, "SetWindowPos", w.BOOL, ptr, ptr, c.c_int, c.c_int, c.c_int, c.c_int, w.UINT)
show = bind(u, "ShowWindow", w.BOOL, ptr, c.c_int)
rect = bind(u, "GetWindowRect", w.BOOL, ptr, ptr)
read_frame = bind(dwm, "DwmGetWindowAttribute", c.c_long, ptr, w.DWORD, ptr, w.DWORD)
launch = bind(k, "CreateProcessW", w.BOOL, string, ptr, ptr, ptr, w.BOOL, w.DWORD,
              ptr, ptr, ptr, ptr)
wait = bind(k, "WaitForSingleObject", w.DWORD, ptr, w.DWORD)
peek = bind(u, "PeekMessageW", w.BOOL, ptr, ptr, w.UINT, w.UINT, w.UINT)
dispatch = bind(u, "DispatchMessageW", number, ptr)


class Startup(c.Structure):
    _fields_ = [("size", w.DWORD), ("reserved", ptr), ("desktop", string), ("title", ptr),
                ("numbers", w.DWORD * 8), ("flags", w.WORD * 2), ("handles", ptr * 4)]


class Process(c.Structure):
    _fields_ = [("handle", ptr), ("thread", ptr), ("pid", w.DWORD), ("tid", w.DWORD)]


def pump(seconds=0.15):
    end = time.monotonic() + seconds
    msg = w.MSG()
    while time.monotonic() < end:
        while peek(c.byref(msg), None, 0, 0, 1):
            dispatch(c.byref(msg))
        time.sleep(0.004)


def bounds(hwnd, visible=True):
    r = w.RECT()
    if not visible or read_frame(hwnd, 9, c.byref(r), c.sizeof(r)) != 0:
        assert rect(hwnd, c.byref(r))
    return r.left, r.top, r.right, r.bottom


def capture(hwnd, stem):
    if "--capture" not in sys.argv:
        return
    l, t, r, b = bounds(hwnd, False)
    width, height = r-l, b-t
    g = c.WinDLL("gdi32")
    dc = bind(u, "GetDC", ptr, ptr)(hwnd)
    dst = bind(g, "CreateCompatibleDC", ptr, ptr)(dc)
    bmp = bind(g, "CreateCompatibleBitmap", ptr, ptr, c.c_int, c.c_int)(dc, width, height)
    select = bind(g, "SelectObject", ptr, ptr, ptr)
    old = select(dst, bmp)
    assert u.PrintWindow(ptr(hwnd), ptr(dst), 2)
    select(dst, old)
    info = struct.pack("<IiiHH6I", 40, width, height, 1, 32, 0, 0, 0, 0, 0, 0)
    buf = c.create_string_buffer(width * height * 4)
    assert g.GetDIBits(ptr(dst), ptr(bmp), 0, height, buf, info, 0)
    header = struct.pack("<2sIHHI", b"BM", 54+len(buf), 0, 0, 54)
    Path("target", stem + ".bmp").write_bytes(header + info + buf.raw)
    g.DeleteObject(ptr(bmp))
    g.DeleteDC(ptr(dst))
    u.ReleaseDC(ptr(hwnd), ptr(dc))


def drag(hwnd, x, y, resize=False):
    a, b, r, s = bounds(hwnd, False)
    l, t, _, _ = bounds(hwnd)
    notify(0xA, hwnd, 0, 0)
    pump(0.05)
    assert move(hwnd, None, x + a - l, y + b - t, r - a + int(resize) * 10, s - b, 0x14)
    pump(0.12)
    during = bounds(hwnd)[:2]
    notify(0xB, hwnd, 0, 0)
    pump()
    return during, bounds(hwnd)[:2]


def keyboard_move(hwnd):
    """Ask Windows to run its own move loop on a test window."""
    def keys():
        time.sleep(0.12)
        post(hwnd, 0x100, 0x25, 1)  # WM_KEYDOWN / left
        time.sleep(0.12)
        post(hwnd, 0x100, 0x0D, 1)
        post(hwnd, 0x202, 0, 0)
        time.sleep(0.1)
        post(hwnd, 0x1F, 0, 0)  # end any unfinished modal operation

    u.SetForegroundWindow(ptr(hwnd))
    pump(0.1)
    start = bounds(hwnd)
    worker = threading.Thread(target=keys)
    worker.start()
    send(hwnd, 0x112, 0xf010, 0)
    worker.join()
    pump()
    finish = bounds(hwnd)
    assert finish[:2] == (0, start[1]), (start, finish)
    print("Windows move loop", start, finish)


def test(exe):
    assert c.sizeof(ptr) == 8
    u.SetThreadDpiAwarenessContext(c.c_void_p(-4))
    name = f"WindowSnapTests-{os.getpid()}"
    desk = desktop(name, None, None, 0, 0x01ff, None)
    if not desk or not attach(desk):
        raise c.WinError(c.get_last_error())
    a, b = [create(0, "STATIC", text, 0x10cf0000, x, 90, 350, 220, None, None, None, None)
            for text, x in [("프로젝트 회의록", 90), ("두 번째 창", 510)]]
    assert a and b
    pump()
    info, proc = Startup(size=c.sizeof(Startup), desktop=name), Process()
    if not launch(str(exe.resolve()), None, None, None, False, 0, None, None,
                  c.byref(info), c.byref(proc)):
        raise c.WinError(c.get_last_error())
    root = None
    try:
        for _ in range(60):
            pump(0.05)
            root = find("WindowSnapRust.Main", None)
            if (root and child(root, 103)) or wait(proc.handle, 0) == 0:
                break
        assert root, "settings window missing"
        pump()
        edit, listing = child(root, 101), child(root, 103)
        assert edit and listing, "missing pixel input or window list"
        assert child(root, 105), "Windows sign-in checkbox missing"
        assert child(root, 107), "administrator checkbox missing"
        value = c.create_unicode_buffer(20)
        send(edit, 0xD, len(value), c.addressof(value))
        distance = int(value.value)
        assert 0 <= distance <= 100
        assert send(listing, 0x18B, 0, 0) == 2, "expected two distinct rows"
        row = send(listing, 0x1A1, 0, 0)
        assert row > 0
        print(f"settings, two same-process windows, distance {distance} px")
        capture(root, "settings")
        if distance:
            x = bounds(a)[2]
            assert drag(b, x + distance, 150) == ((x, 150), (x, 150)), "peer snap"
            assert drag(b, distance, 270) == ((0, 270), (0, 270)), "edge snap"
            assert drag(b, distance + 1, 270)[1][0] == distance + 1, "out of range"
            assert drag(b, distance, 280, True)[1][0] == distance, "resize moved"
            print("peer, edge, threshold and resize passed")
            if distance == 12:
                keyboard_move(b)
            # The desktop behind a maximized window must not act as a magnet.
            cover = create(0, "STATIC", "가림 창", 0x10cf0000, 50, 50, 640, 480, None, None, None, None)
            assert cover
            show(cover, 3)
            assert move(b, None, 620, 150, 0, 0, 0x11)
            pump()
            covered = drag(b, x + distance, 150)
            u.DestroyWindow(ptr(cover))
            assert covered[1][0] == x + distance, ("hidden peer attracted window", covered)
            print("covered peer ignored")
        old = bounds(a), bounds(b)
        label = c.create_unicode_buffer(send(listing, 0x18A, 0, 0) + 1)
        send(listing, 0x189, 0, c.addressof(label))
        assert "프로젝트 회의록" in label.value or "두 번째 창" in label.value
        expected = a if "프로젝트 회의록" in label.value else b
        pos = 30 | ((row // 2) << 16)
        send(listing, 0x200, 0, pos)
        # A non-input desktop has no actual cursor. Deliver the Windows hover notification.
        pump(0.35)
        send(listing, 0x2A1, 0, pos)
        tips = set()
        more = bind(u, "FindWindowExW", ptr, ptr, ptr, string, string)
        for _ in range(50):
            pump(0.01)
            tip = None
            while (tip := more(None, tip, "tooltips_class32", None)):
                text = c.create_unicode_buffer(1024)
                send(tip, 0xD, len(text), c.addressof(text))
                tips.add((u.IsWindowVisible(ptr(tip)), text.value))
        print("hover shows the executable path", any(v and s for v, s in tips))
        tooltip_ok = any(v and sys.executable.casefold() in s.casefold() for v, s in tips)
        send(listing, 0x2A3, 0, 0)  # leave
        pump(0.1)
        assert not u.IsWindowVisible(ptr(find("tooltips_class32", None)))
        def has_previous_path():
            tip = None
            while (tip := more(None, tip, "tooltips_class32", None)):
                text = c.create_unicode_buffer(1024)
                send(tip, 0xD, len(text), c.addressof(text))
                if sys.executable.casefold() in text.value.casefold():
                    return True
            return False
        retained = has_previous_path()
        for state in [1, 2, 3]:
            if state != 1:
                show(chosen, state)
                pump(0.25)
            send(listing, 0x201, 1, pos)
            send(listing, 0x202, 0, pos)
            pump(0.7)
            if state == 1:
                changes = [h for h, before in zip((a, b), old) if bounds(h) != before]
                assert len(changes) == 1, "expected just the clicked window to move"
                chosen = changes[0]
                assert chosen == expected
                initial = old[(a, b).index(chosen)]
            l, t, r, bottom = bounds(chosen)
            assert abs(l + r - u.GetSystemMetrics(0)) <= 1, (state, l, r)
            assert abs(t + bottom - u.GetSystemMetrics(1)) <= 1, (state, t, bottom)
            assert (r-l, bottom-t) == (initial[2]-initial[0], initial[3]-initial[1])
        print("single-click center for normal, minimized and maximized windows passed")
        for msg, code in [(0x112, 0xf020), (0x10, 0)]:
            post(root, msg, code, 0)
            pump(0.3)
            dialog = find("#32770", "창맞춤")
            if dialog:
                capture(dialog, "choice")
            assert dialog, "choice dialog missing"
            post(dialog, 0x111, 2, 0)  # Cancel
            pump(0.25)
            assert wait(proc.handle, 0) != 0 and not find("#32770", "창맞춤")
        print("minimize/close both prompt, cancel keeps settings open")
        assert u.DestroyWindow(ptr(chosen))
        pump(0.1)
        send(listing, 0x2A1, 0, pos)
        pump(0.1)
        stale = has_previous_path()
        assert not retained and not stale, ("tooltip data after leave or close", retained, stale)
        print("previous path cleared on leave and stale row ignored")
        assert tooltip_ok, "missing process path"
    finally:
        if root:
            dialog = find("#32770", "창맞춤")
            if dialog:
                post(child(dialog, 202), 0xf5, 0, 0)
            post(root, 0x10, 0, 0)
            pump(0.22)
            dialog = find("#32770", "창맞춤")
            if dialog:
                post(child(dialog, 202), 0xf5, 0, 0)
        if wait(proc.handle, 1500) != 0:
            k.TerminateProcess(ptr(proc.handle), 1)
            raise RuntimeError("test instance did not exit cleanly")


if __name__ == "__main__":
    test(Path(sys.argv[1]))
