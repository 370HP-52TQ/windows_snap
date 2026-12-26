use crate::geometry::{self, Rect};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::Threading::*,
    UI::WindowsAndMessaging::*,
};

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Rect(r.left, r.top, r.right, r.bottom)
    }
}

pub fn screen(hwnd: HWND) -> Option<MONITORINFO> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        (GetMonitorInfoW(monitor, &mut info) != 0).then_some(info)
    }
}

pub fn raw_rect(hwnd: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    (unsafe { GetWindowRect(hwnd, &mut r) } != 0 && r.right > r.left && r.bottom > r.top)
        .then(|| r.into())
}

pub fn visible_rect(hwnd: HWND, raw: Rect) -> Rect {
    let mut r = RECT::default();
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&raw mut r).cast(),
            size_of::<RECT>() as u32,
        )
    };
    // DWM may still report the previous frame while the window is moving.
    if hr == 0
        && r.left >= raw.0
        && r.top >= raw.1
        && r.right <= raw.2
        && r.bottom <= raw.3
        && r.left < r.right
        && r.top < r.bottom
    {
        r.into()
    } else {
        raw
    }
}

fn cloaked(hwnd: HWND) -> bool {
    let mut mask = 0u32;
    unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&raw mut mask).cast(), 4) == 0
            && mask != 0
    }
}

#[derive(Copy, Clone, Eq, PartialEq)]
pub struct Window {
    pub hwnd: HWND,
    pub pid: u32,
    pub thread: u32,
}

impl Window {
    pub fn identify(hwnd: HWND) -> Option<Self> {
        let mut pid = 0;
        unsafe {
            let thread = GetWindowThreadProcessId(hwnd, &mut pid);
            if thread == 0
                || pid == 0
                || pid == GetCurrentProcessId()
                || IsWindowVisible(hwnd) == 0
                || GetAncestor(hwnd, GA_ROOT) != hwnd
                || hwnd == GetShellWindow()
                || hwnd == GetDesktopWindow()
            {
                return None;
            }
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0
                || GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CHILD != 0
                || cloaked(hwnd)
            {
                return None;
            }
            let mut name = [0u16; 64];
            let n = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32);
            if matches!(
                String::from_utf16_lossy(&name[..n as usize]).as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "MultitaskingViewFrame"
            ) {
                return None;
            }
            Some(Window { hwnd, pid, thread })
        }
    }

    pub fn valid(self) -> bool {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(self.hwnd, &mut pid) == self.thread
                && pid == self.pid
                && IsWindowVisible(self.hwnd) != 0
        }
    }

    pub fn normal(self) -> bool {
        unsafe { IsIconic(self.hwnd) == 0 && IsZoomed(self.hwnd) == 0 }
    }

    pub fn position(self, x: i32, y: i32) -> bool {
        self.valid()
            && unsafe {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    x,
                    y,
                    0,
                    0,
                    SWP_ASYNCWINDOWPOS
                        | SWP_NOSIZE
                        | SWP_NOACTIVATE
                        | SWP_NOZORDER
                        | SWP_NOOWNERZORDER,
                ) != 0
            }
    }
}

fn windows() -> Vec<Window> {
    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> i32 {
        if let Some(window) = Window::identify(hwnd) {
            // EnumWindows calls this synchronously, on the enumerating thread.
            unsafe { (&mut *(data as *mut Vec<Window>)).push(window) };
        }
        1
    }
    let mut items = Vec::<Window>::new();
    unsafe { EnumWindows(Some(collect), (&raw mut items) as LPARAM) };
    items
}

pub fn neighbors(moving: Window) -> Vec<Rect> {
    let mut out = Vec::new();
    let mut covers = Vec::new();
    // EnumWindows visits the foreground first. A maximized window also
    // covers windows behind it, but only the screen contributes snap edges.
    for w in windows() {
        if w == moving || unsafe { IsIconic(w.hwnd) } != 0 {
            continue;
        }
        let Some(raw) = raw_rect(w.hwnd) else {
            continue;
        };
        let rect = visible_rect(w.hwnd, raw);
        if covers
            .iter()
            .any(|&Rect(l, t, r, b)| l <= rect.0 && t <= rect.1 && r >= rect.2 && b >= rect.3)
        {
            continue;
        }
        covers.push(rect);
        if w.normal() {
            out.push(rect);
        }
    }
    out
}

pub struct Entry {
    pub window: Window,
    pub title: String,
    pub name: String,
}

impl Entry {
    pub fn current_path(&self) -> Option<String> {
        let w = self.window;
        if Window::identify(w.hwnd) != Some(w) {
            return None;
        }
        let path = executable(w.pid);
        w.valid().then(|| match path {
            Some(path) => display_text(&path),
            None => "실행 경로를 확인할 수 없습니다.".to_owned(),
        })
    }
}

fn executable(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 512];
        let mut n = buf.len() as u32;
        let mut ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut n);
        if ok == 0 && GetLastError() == ERROR_INSUFFICIENT_BUFFER {
            buf.resize(32768, 0);
            n = buf.len() as u32;
            ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut n);
        }
        CloseHandle(handle);
        if ok == 0 || n == 0 {
            return None;
        }
        String::from_utf16(&buf[..n as usize]).ok()
    }
}

fn display_text(text: &str) -> String {
    use std::fmt::Write;
    // Titles and file names are supplied by other applications. Show control
    // characters explicitly instead of letting them change the label layout.
    let mut result = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_control()
            || matches!(ch, '\u{061c}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
        {
            let _ = write!(result, "[U+{:04X}]", ch as u32);
        } else {
            result.push(ch);
        }
    }
    result
}

pub fn entries() -> Vec<Entry> {
    let mut result = Vec::new();
    for window in windows() {
        let mut buf = [0u16; 1024];
        let count = unsafe { GetWindowTextW(window.hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        let title = display_text(String::from_utf16_lossy(&buf[..count as usize]).trim());
        if title.is_empty()
            && unsafe { GetWindowLongW(window.hwnd, GWL_STYLE) as u32 & WS_CAPTION } == 0
        {
            continue;
        }
        let name = match executable(window.pid) {
            Some(path) => display_text(path.rsplit('\\').next().unwrap_or(&path)),
            None => "프로세스 이름 확인 불가".into(),
        };
        let title = if title.is_empty() {
            "제목 없는 창".into()
        } else {
            title
        };
        result.push(Entry {
            window,
            title,
            name,
        });
    }
    // Keep the order stable as windows gain focus.
    result.sort_by(|a, b| {
        (&a.name, a.window.pid, a.window.hwnd).cmp(&(&b.name, b.window.pid, b.window.hwnd))
    });
    result
}

#[cfg(test)]
mod tests {
    use super::display_text;

    #[test]
    fn display_exposes_format_controls_without_reordering_names() {
        assert_eq!(
            display_text("문서\u{202e}A\u{2069}\nB"),
            "문서[U+202E]A[U+2069][U+000A]B"
        );
    }

    #[test]
    fn normal_process_paths_and_localized_titles_are_preserved() {
        let normal = r"C:\사용자 폴더\앱 & 문서\メモ.exe";
        assert_eq!(display_text(normal), normal);
    }
}

// Restoration and positioning may complete on a different GUI thread.
// Confirm the visible position without waiting synchronously for that thread.
pub struct Center {
    pub window: Window,
    monitor: Rect,
    ticks: u32,
    restores: u32,
    last_request: Option<(i32, i32)>,
}

impl Center {
    pub fn new(window: Window) -> Option<Self> {
        if Window::identify(window.hwnd) != Some(window) {
            return None;
        }
        let monitor = screen(window.hwnd)?.rcMonitor.into();
        Some(Self {
            window,
            monitor,
            ticks: 0,
            restores: 0,
            last_request: None,
        })
    }

    pub fn step(&mut self) -> Result<bool, ()> {
        self.ticks += 1;
        let w = self.window;
        if self.ticks > 32 || !w.valid() {
            return Err(());
        }
        if !w.normal() {
            // A minimized maximized window needs a second restore.
            if self.restores < 2 && (self.restores == 0 || self.ticks >= 5) {
                if unsafe { ShowWindowAsync(w.hwnd, SW_RESTORE) } == 0 {
                    return Err(());
                }
                self.restores += 1;
            }
            return Ok(false);
        }
        let raw = raw_rect(w.hwnd).ok_or(())?;
        let view = visible_rect(w.hwnd, raw);
        let dest = geometry::center(raw, view, self.monitor);
        if (raw.0, raw.1) == dest {
            return Ok(true);
        }
        if self.last_request != Some(dest) {
            if !w.position(dest.0, dest.1) {
                return Err(());
            }
            self.last_request = Some(dest);
        }
        Ok(false)
    }
}
