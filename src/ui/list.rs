use super::*;
use crate::APP;

impl App {
    pub(super) fn reload(&self) {
        self.clear_hover();
        self.pressed.set(None);
        let items = desktop::entries();
        let labels: Vec<_> = items
            .iter()
            .map(|item| {
                wide(&format!(
                    "{}  ·  {}  ·  PID {}",
                    item.title, item.name, item.window.pid
                ))
            })
            .collect();
        unsafe {
            let top = SendMessageW(self.list, LB_GETTOPINDEX, 0, 0);
            let selected = SendMessageW(self.list, LB_GETCURSEL, 0, 0);
            let before = self
                .entries
                .borrow()
                .get(selected as usize)
                .map(|e| e.window);
            SendMessageW(self.list, WM_SETREDRAW, 0, 0);
            SendMessageW(self.list, LB_RESETCONTENT, 0, 0);
            self.entries.replace(items);
            for (i, label) in labels.iter().enumerate() {
                if SendMessageW(self.list, LB_ADDSTRING, 0, label.as_ptr() as isize) != i as isize {
                    self.entries.borrow_mut().truncate(i);
                    break;
                }
            }
            let selected = self
                .entries
                .borrow()
                .iter()
                .position(|e| Some(e.window) == before);
            if let Some(i) = selected {
                SendMessageW(self.list, LB_SETCURSEL, i, 0);
            }
            SendMessageW(self.list, LB_SETTOPINDEX, top.max(0) as usize, 0);
            SendMessageW(self.list, WM_SETREDRAW, 1, 0);
            ShowWindow(
                self.list,
                if self.entries.borrow().is_empty() {
                    SW_HIDE
                } else {
                    SW_SHOWNA
                },
            );
            InvalidateRect(self.list, null(), 1);
            self.redraw();
        }
    }

    pub(super) fn center(&self, index: usize) {
        self.clear_hover();
        let target = self.entries.borrow().get(index).map(|e| e.window);
        let Some(request) = target.and_then(Center::new) else {
            self.note("이미 닫혔거나 이동할 수 없는 창입니다.");
            self.reload();
            return;
        };
        self.pending.set(Some(request));
        self.note("창을 가운데로 이동하고 있습니다.");
        self.poll_center();
    }

    pub(super) fn poll_center(&self) {
        let Some(mut pending) = self.pending.take() else {
            return;
        };
        unsafe {
            match pending.step() {
                Ok(false) if SetTimer(self.hwnd, CENTER, 40, None) != 0 => {
                    self.pending.set(Some(pending));
                    return;
                }
                Ok(true) => {
                    self.note("선택한 창을 모니터 중앙으로 옮겼습니다.");
                    if pending.window.valid() {
                        SetForegroundWindow(pending.window.hwnd);
                    }
                }
                _ => self.note("이동할 수 없습니다. 대상 창의 권한과 상태를 확인하세요."),
            }
            KillTimer(self.hwnd, CENTER);
        }
    }

    fn tool(&self) -> TTTOOLINFOW {
        TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_TRACK | TTF_ABSOLUTE | TTF_TRANSPARENT,
            hwnd: self.list,
            uId: 1,
            ..Default::default()
        }
    }

    pub(super) fn init_tooltip(&self) {
        let mut tool = self.tool();
        tool.lpszText = w!(" ").cast_mut();
        unsafe {
            SendMessageW(self.tip, TTM_ADDTOOLW, 0, (&raw const tool) as isize);
        }
    }

    pub(super) fn clear_hover(&self) {
        if self.hover.take().is_some() {
            let mut tool = self.tool();
            unsafe {
                SendMessageW(self.tip, TTM_TRACKACTIVATE, 0, (&raw const tool) as isize);
                if !self.tip_text.borrow().is_empty() {
                    tool.lpszText = w!(" ").cast_mut();
                    SendMessageW(self.tip, TTM_UPDATETIPTEXTW, 0, (&raw const tool) as isize);
                    self.tip_text.take();
                }
                InvalidateRect(self.list, null(), 0);
            }
        }
    }

    fn hit(&self, point: isize) -> Option<usize> {
        unsafe {
            let hit = SendMessageW(self.list, LB_ITEMFROMPOINT, 0, point);
            if hit >> 16 != 0 {
                return None;
            }
            let index = hit as usize;
            let y = (point >> 16) as i16 as i32;
            let mut r = RECT::default();
            let valid = SendMessageW(self.list, LB_GETITEMRECT, index, (&raw mut r) as isize)
                != LB_ERR as isize;
            (valid && y >= r.top && y < r.bottom && index < self.entries.borrow().len())
                .then_some(index)
        }
    }

    fn track(&self, point: isize) {
        let index = self.hit(point);
        if self.hover.get() == index {
            return;
        }
        self.clear_hover();
        if index.is_some() {
            self.hover.set(index);
            let mut tracking = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE | TME_HOVER,
                hwndTrack: self.list,
                dwHoverTime: 300,
            };
            unsafe {
                TrackMouseEvent(&mut tracking);
                InvalidateRect(self.list, null(), 0);
            }
        }
    }

    fn show_tip(&self, point: isize) {
        let Some(index) = self.hit(point) else {
            return;
        };
        self.hover.set(Some(index));
        let path = self
            .entries
            .borrow()
            .get(index)
            .and_then(Entry::current_path);
        let Some(path) = path else {
            self.clear_hover();
            return;
        };
        let text = wide(&path);
        let mut tool = self.tool();
        tool.lpszText = text.as_ptr().cast_mut();
        unsafe {
            let mut cursor = POINT {
                x: point as i16 as i32,
                y: (point >> 16) as i16 as i32,
            };
            ClientToScreen(self.list, &mut cursor);
            let pos = (cursor.x.saturating_add(self.px(12)) as u16 as usize)
                | ((cursor.y.saturating_add(self.px(20)) as u16 as usize) << 16);
            let info = (&raw const tool) as isize;
            SendMessageW(self.tip, TTM_UPDATETIPTEXTW, 0, info);
            self.tip_text.replace(text);
            SendMessageW(self.tip, TTM_TRACKPOSITION, 0, pos as isize);
            SendMessageW(self.tip, TTM_TRACKACTIVATE, 1, info);
        }
    }
}

pub(super) unsafe extern "system" fn list_proc(
    hwnd: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    _: usize,
    _: usize,
) -> isize {
    let click = APP.with(|cell| {
        let app = cell.get()?;
        match msg {
            WM_MOUSEMOVE if wp & 1 == 0 => app.track(lp),
            WM_MOUSEHOVER => app.show_tip(lp),
            WM_MOUSELEAVE | WM_VSCROLL | WM_MOUSEWHEEL | WM_KEYDOWN | WM_KILLFOCUS => {
                app.clear_hover()
            }
            WM_LBUTTONDOWN => {
                app.clear_hover();
                app.pressed.set(app.hit(lp));
            }
            WM_LBUTTONUP => {
                let index = app.pressed.take()?;
                if app.hit(lp) == Some(index) {
                    return Some(index);
                }
            }
            _ => {}
        }
        None
    });
    if msg == WM_SETCURSOR && lp as u16 as u32 == HTCLIENT {
        unsafe {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
        }
        return 1;
    }
    let result = unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
    if let Some(index) = click {
        APP.with(|cell| {
            if let Some(app) = cell.get() {
                app.center(index);
            }
        });
    }
    result
}
