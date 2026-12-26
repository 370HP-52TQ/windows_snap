use crate::{
    desktop::{self, Window},
    geometry::{self, Rect},
};
use std::{cell::Cell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Accessibility::*, HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};

// Out-of-context callbacks run on the installing thread, in its message loop.
// No process injection or global keyboard/mouse hook is needed.
thread_local! {
    static DISTANCE: Cell<u32> = const { Cell::new(0) };
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
}

pub struct Hook(HWINEVENTHOOK);

impl Hook {
    fn new(first: u32, last: u32, pid: u32, thread: u32) -> Option<Self> {
        let handle = unsafe {
            SetWinEventHook(
                first,
                last,
                null_mut(),
                Some(event),
                pid,
                thread,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        (!handle.is_null()).then(|| Self(handle))
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            UnhookWinEvent(self.0);
        }
    }
}

pub fn watch() -> Option<Hook> {
    Hook::new(EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND, 0, 0)
}

pub fn configure(distance: u32) {
    DISTANCE.set(distance);
    if distance == 0 {
        DRAG.set(None);
    }
}

struct Drag {
    window: Window,
    origin: Rect,
    frame: Rect,
    dpi: u32,
    peers: Vec<Rect>,
    location: Option<Hook>,
    last: Option<(i32, i32)>,
}

impl Drag {
    fn start(hwnd: HWND, thread: u32) -> Option<Self> {
        let window = Window::identify(hwnd)?;
        if thread != window.thread || !window.normal() {
            return None;
        }
        let origin = desktop::raw_rect(hwnd)?;
        let frame = desktop::visible_rect(hwnd, origin);
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let location = Hook::new(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            window.pid,
            thread,
        );
        let peers = desktop::neighbors(window);
        Some(Self {
            window,
            origin,
            frame,
            dpi,
            peers,
            location,
            last: None,
        })
    }

    fn update(&mut self, distance: u32) -> Option<()> {
        let w = self.window;
        if !w.valid() || !w.normal() {
            return None;
        }
        let raw = desktop::raw_rect(w.hwnd)?;
        let orig = self.origin;
        let dpi = unsafe { GetDpiForWindow(w.hwnd) };
        if dpi != self.dpi {
            self.dpi = dpi;
            self.origin = raw;
            self.frame = desktop::visible_rect(w.hwnd, raw);
            self.last = None;
            return Some(());
        }
        // MOVESIZE also covers resizing. Leave the entire resize operation alone.
        if raw.2.abs_diff(raw.0) != orig.2.abs_diff(orig.0)
            || raw.3.abs_diff(raw.1) != orig.3.abs_diff(orig.1)
        {
            return None;
        }
        if raw == orig || self.last == Some((raw.0, raw.1)) {
            return Some(());
        }
        let f = self.frame;
        let view = Rect(
            raw.0.saturating_add(f.0 - orig.0),
            raw.1.saturating_add(f.1 - orig.1),
            raw.2.saturating_sub(orig.2 - f.2),
            raw.3.saturating_sub(orig.3 - f.3),
        );
        let work = desktop::screen(w.hwnd)?.rcWork.into();
        let (dx, dy) = geometry::snap(view, work, &self.peers, distance);
        self.last = None;
        if (dx, dy) != (0, 0) {
            let dest = (raw.0.saturating_add(dx), raw.1.saturating_add(dy));
            if !w.position(dest.0, dest.1) {
                return None;
            }
            self.last = Some(dest);
        }
        Some(())
    }
}

unsafe extern "system" fn event(
    hook: HWINEVENTHOOK,
    kind: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    thread: u32,
    _: u32,
) {
    let distance = DISTANCE.get();
    if hwnd.is_null() || object != OBJID_WINDOW || child != 0 || distance == 0 {
        return;
    }
    if kind == EVENT_SYSTEM_MOVESIZESTART {
        DRAG.set(Drag::start(hwnd, thread));
        return;
    }
    let Some(mut drag) = DRAG.take() else {
        return;
    };
    if drag.window.hwnd != hwnd
        || drag.window.thread != thread
        || (kind == EVENT_OBJECT_LOCATIONCHANGE
            && drag.location.as_ref().is_none_or(|h| h.0 != hook))
    {
        DRAG.set(Some(drag));
        return;
    }
    if drag.update(distance).is_some() && kind != EVENT_SYSTEM_MOVESIZEEND {
        DRAG.set(Some(drag));
    }
}
