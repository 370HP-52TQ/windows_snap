mod list;
mod paint;
pub use paint::dialogs::duplicate_warning;

use crate::{
    admin,
    desktop::{self, Center, Entry},
    geometry, magnet,
    settings::{self, Action, Theme},
    theme, tray, wide,
};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

pub const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
const EDIT: u32 = 101;
const SLIDER: u32 = 102;
const LIST: u32 = 103;
const REFRESH: u32 = 104;
const STARTUP: u32 = 105;
const BEHAVIOR: u32 = 106;
const ADMIN: u32 = 107;
const AUTO: u32 = 108;
const LIGHT_MODE: u32 = 109;
const DARK_MODE: u32 = 110;
const SAVE: usize = 1;
const CENTER: usize = 2;
const MINIMIZED: u32 = WM_APP + 3;
const TBM_GETPOS: u32 = WM_USER;
const ROW: i32 = 60;
const WIDTH: i32 = 536;
const LIST_Y: i32 = 264;
const BASE: i32 = 394;

pub struct App {
    hwnd: HWND,
    icon: HICON,
    edit: HWND,
    slider: HWND,
    list: HWND,
    refresh: HWND,
    startup: HWND,
    behavior: HWND,
    admin: HWND,
    modes: [HWND; 3],
    mode: Cell<Theme>,
    dark: Cell<bool>,
    tip: HWND,
    taskbar_created: u32,
    dpi: Cell<u32>,
    rows: Cell<i32>,
    fonts: RefCell<paint::Fonts>,
    distance: Cell<u32>,
    saved: Cell<u32>,
    action: Cell<Action>,
    hooking: Cell<bool>,
    hidden: Cell<bool>,
    busy: Cell<bool>,
    editing: Cell<bool>,
    invalid: Cell<bool>,
    entries: RefCell<Vec<Entry>>,
    hover: Cell<Option<usize>>,
    pressed: Cell<Option<usize>>,
    tip_text: RefCell<Vec<u16>>,
    pending: Cell<Option<Center>>,
    status: Cell<&'static str>,
}

impl App {
    pub fn new(hwnd: HWND, instance: HINSTANCE, icon: HICON) -> Option<Self> {
        let control = |id: u32, class: PCWSTR, label: PCWSTR, style: u32| {
            let h = unsafe {
                CreateWindowExW(
                    0,
                    class,
                    label,
                    WS_VISIBLE | WS_CHILD | WS_TABSTOP | style,
                    0,
                    0,
                    10,
                    10,
                    hwnd,
                    id as usize as HMENU,
                    instance,
                    null(),
                )
            };
            (!h.is_null()).then_some(h)
        };
        let distance = settings::distance();
        unsafe {
            let slider = control(SLIDER, TRACKBAR_CLASSW, w!("자석 거리"), TBS_NOTICKS)?;
            let edit = control(EDIT, w!("EDIT"), null(), (ES_NUMBER | ES_CENTER) as u32)?;
            let refresh = control(REFRESH, w!("BUTTON"), w!("새로 고침"), BS_OWNERDRAW as u32)?;
            let list = control(
                LIST,
                w!("LISTBOX"),
                null(),
                WS_VSCROLL | (LBS_HASSTRINGS | LBS_OWNERDRAWFIXED | LBS_NOINTEGRALHEIGHT) as u32,
            )?;
            let startup = control(
                STARTUP,
                w!("BUTTON"),
                w!("Windows 시작 시 자동 실행"),
                BS_AUTOCHECKBOX as u32,
            )?;
            let admin = control(
                ADMIN,
                w!("BUTTON"),
                w!("관리자 권한으로 실행 (이번만)"),
                BS_AUTOCHECKBOX as u32,
            )?;
            let behavior = control(
                BEHAVIOR,
                w!("BUTTON"),
                w!("닫기 및 최소화 동작"),
                BS_OWNERDRAW as u32,
            )?;
            let modes = [
                control(
                    AUTO,
                    w!("BUTTON"),
                    w!("Windows 설정 따르기"),
                    BS_OWNERDRAW as u32,
                )?,
                control(
                    LIGHT_MODE,
                    w!("BUTTON"),
                    w!("일반 모드"),
                    BS_OWNERDRAW as u32,
                )?,
                control(
                    DARK_MODE,
                    w!("BUTTON"),
                    w!("다크 모드"),
                    BS_OWNERDRAW as u32,
                )?,
            ];
            let tip = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                TOOLTIPS_CLASSW,
                null(),
                WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP | TTS_NOANIMATE,
                0,
                0,
                0,
                0,
                hwnd,
                null_mut(),
                instance,
                null(),
            );
            if tip.is_null() || SetWindowSubclass(list, Some(list::list_proc), 1, 0) == 0 {
                return None;
            }
            for control in [slider, startup, admin] {
                if SetWindowSubclass(control, Some(paint::control_proc), 1, 0) == 0 {
                    return None;
                }
            }
            SendMessageW(edit, EM_SETLIMITTEXT, 3, 0);
            SendMessageW(slider, TBM_SETRANGEMAX, 0, geometry::MAX_DISTANCE as isize);
            SendMessageW(slider, TBM_SETPAGESIZE, 0, 5);
            SendMessageW(slider, TBM_SETPOS, 1, distance as isize);
            let elevated = admin::elevated();
            SendMessageW(admin, BM_SETCHECK, elevated as usize, 0);
            if elevated {
                SetWindowTextW(admin, w!("관리자 권한으로 실행 중"));
                EnableWindow(admin, 0);
            }
            let dpi = GetDpiForWindow(hwnd).max(96);
            Some(Self {
                hwnd,
                icon,
                edit,
                slider,
                refresh,
                list,
                startup,
                behavior,
                admin,
                modes,
                mode: Cell::new(Theme::load()),
                dark: Cell::new(false),
                tip,
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                dpi: Cell::new(dpi),
                rows: Cell::new(4),
                fonts: RefCell::new(paint::Fonts::new(dpi)),
                distance: Cell::new(distance),
                saved: Cell::new(distance),
                action: Cell::new(settings::behavior()),
                hidden: Cell::new(false),
                busy: Cell::new(false),
                editing: Cell::new(false),
                invalid: Cell::new(false),
                hooking: Cell::new(false),
                entries: RefCell::default(),
                hover: Cell::default(),
                pressed: Cell::default(),
                tip_text: RefCell::default(),
                pending: Cell::default(),
                status: Cell::new(""),
            })
        }
    }

    pub fn start(&self, background: bool, hooking: bool) {
        self.hooking.set(hooking);
        magnet::configure(self.distance.get());
        self.init_tooltip();
        self.apply_theme();
        self.sync_edit();
        self.layout(None);
        if !background || !hooking || !self.hide() {
            self.open();
        }
    }

    fn px(&self, n: i32) -> i32 {
        (n * self.dpi.get() as i32 + 48) / 96
    }
    fn list_bottom(&self) -> i32 {
        LIST_Y + self.rows.get() * ROW
    }

    fn layout(&self, suggested: Option<RECT>) {
        let Some(monitor) = desktop::screen(self.hwnd) else {
            return;
        };
        let work = monitor.rcWork;
        let dpi = self.dpi.get();
        let mut border = RECT::default();
        unsafe {
            AdjustWindowRectExForDpi(&mut border, STYLE, 0, 0, dpi);
            let frame_height = border.bottom - border.top;
            let available = (work.bottom - work.top - frame_height) * 96 / dpi as i32;
            self.rows.set(((available - BASE) / ROW).clamp(1, 5));
            let width = self.px(WIDTH) + border.right - border.left;
            let height = self.px(BASE + ROW * self.rows.get()) + frame_height;
            let (x, y) = suggested.map(|r| (r.left, r.top)).unwrap_or((
                work.left + ((work.right - work.left - width) / 2).max(0),
                work.top + ((work.bottom - work.top - height) / 2).max(0),
            ));
            SetWindowPos(
                self.hwnd,
                null_mut(),
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let fonts = paint::Fonts::new(dpi);
            for h in [
                self.list,
                self.startup,
                self.admin,
                self.behavior,
                self.refresh,
                self.tip,
            ] {
                SendMessageW(h, WM_SETFONT, fonts.body as usize, 0);
            }
            SendMessageW(self.edit, WM_SETFONT, fonts.number as usize, 0);
            self.fonts.replace(fonts);
            let place = |h, x, y, w, height| {
                MoveWindow(h, self.px(x), self.px(y), self.px(w), self.px(height), 1);
            };
            place(self.slider, 29, 100, 367, 26);
            place(self.edit, 418, 101, 45, 26);
            place(self.refresh, 394, 197, 103, 34);
            let bottom = self.list_bottom();
            place(self.list, 28, LIST_Y, WIDTH - 56, bottom - LIST_Y);
            SendMessageW(self.list, LB_SETITEMHEIGHT, 0, self.px(ROW) as isize);
            place(self.startup, 24, bottom + 50, 238, 25);
            place(self.admin, 24, bottom + 89, 238, 25);
            place(self.behavior, 272, bottom + 45, 240, 34);
            place(self.modes[0], 272, bottom + 85, 132, 32);
            place(self.modes[1], 409, bottom + 85, 49, 32);
            place(self.modes[2], 463, bottom + 85, 49, 32);
            SendMessageW(
                self.tip,
                TTM_SETMAXTIPWIDTH,
                0,
                self.px(650).min(work.right - work.left - 40) as isize,
            );
            self.redraw();
        }
    }

    fn redraw(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    fn apply_theme(&self) {
        let dark = self.mode.get().dark();
        self.dark.set(dark);
        let p = theme::colors(dark);
        theme::frame(self.hwnd, dark);
        self.clear_hover();
        unsafe {
            let theme_name = if dark { w!("") } else { null() };
            SetWindowTheme(self.tip, theme_name, theme_name);
            SetWindowTheme(
                self.list,
                if dark {
                    w!("DarkMode_Explorer")
                } else {
                    null()
                },
                null(),
            );
            SendMessageW(self.tip, TTM_SETTIPBKCOLOR, p.surface as usize, 0);
            SendMessageW(self.tip, TTM_SETTIPTEXTCOLOR, p.ink as usize, 0);
            RedrawWindow(
                self.hwnd,
                null(),
                null_mut(),
                RDW_FRAME | RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
            );
        }
    }

    fn note(&self, message: &'static str) {
        self.status.set(message);
        self.redraw();
    }

    fn open(&self) {
        if self.mode.get().dark() != self.dark.get() {
            self.apply_theme();
        }
        unsafe {
            if self.hidden.replace(false) {
                tray::remove(self.hwnd);
            }
            SendMessageW(
                self.startup,
                BM_SETCHECK,
                settings::startup_enabled() as usize,
                0,
            );
            self.reload();
            ShowWindow(self.hwnd, SW_RESTORE);
            SetForegroundWindow(self.hwnd);
        }
    }

    fn hide(&self) -> bool {
        if !tray::add(self.hwnd, self.icon) {
            self.note("트레이에 아이콘을 추가할 수 없습니다.");
            return false;
        }
        self.hidden.set(true);
        self.clear_hover();
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
            SendMessageW(self.list, LB_RESETCONTENT, 0, 0);
        }
        self.entries.borrow_mut().clear();
        true
    }

    fn save_behavior(&self, action: Action) {
        if settings::save(settings::BEHAVIOR, action as u32) {
            self.action.set(action);
            unsafe {
                InvalidateRect(self.behavior, null(), 0);
            }
        } else {
            self.note("닫기 및 최소화 설정을 저장하지 못했습니다.");
        }
    }

    fn close_or_hide(&self) {
        if self.busy.replace(true) {
            return;
        }
        self.clear_hover();
        self.sync_edit();
        self.flush_distance();
        let choice = match self.action.get() {
            Action::Ask => paint::dialogs::choice(self.hwnd, self.dark.get()),
            other => Some((other, false)),
        };
        if let Some((action, remember)) = choice {
            if action == Action::Exit || (action == Action::Tray && self.hide()) {
                if remember {
                    self.save_behavior(action);
                }
                if action == Action::Exit {
                    unsafe {
                        DestroyWindow(self.hwnd);
                    }
                }
            }
        }
        self.busy.set(false);
    }

    pub fn shutdown(&self) {
        magnet::configure(0);
        if self.hidden.replace(false) {
            tray::remove(self.hwnd);
        }
        self.flush_distance();
    }

    fn change_distance(&self, n: u32) {
        self.invalid.set(false);
        if self.distance.replace(n) != n {
            magnet::configure(n);
            unsafe {
                SetTimer(self.hwnd, SAVE, 350, None);
            }
        }
        unsafe {
            InvalidateRect(self.slider, null(), 0);
        }
        self.redraw();
    }

    fn sync_edit(&self) {
        self.editing.set(true);
        self.invalid.set(false);
        unsafe {
            SetWindowTextW(self.edit, wide(&self.distance.get().to_string()).as_ptr());
        }
        self.editing.set(false);
        self.redraw();
    }

    fn flush_distance(&self) {
        unsafe {
            KillTimer(self.hwnd, SAVE);
        }
        let px = self.distance.get();
        if self.saved.get() != px {
            if settings::save(settings::DISTANCE, px) {
                self.saved.set(px);
            } else {
                self.note("자석 거리를 저장하지 못했습니다.");
            }
        }
    }

    fn command(&self, id: u32, event: u32, source: HWND) {
        unsafe {
            match (id, event) {
                (EDIT, EN_CHANGE) if source == self.edit && !self.editing.get() => {
                    let mut value = [0u16; 8];
                    let n = GetWindowTextW(self.edit, value.as_mut_ptr(), value.len() as i32);
                    let value = String::from_utf16_lossy(&value[..n as usize]);
                    if let Some(px) = geometry::parse_distance(&value) {
                        self.change_distance(px);
                        SendMessageW(self.slider, TBM_SETPOS, 1, px as isize);
                    } else {
                        self.invalid.set(true);
                        self.redraw();
                    }
                }
                (EDIT, EN_KILLFOCUS) => self.sync_edit(),
                (EDIT, EN_SETFOCUS) => self.redraw(),
                (REFRESH, 0) if source == self.refresh => {
                    self.note("");
                    self.reload();
                }
                (STARTUP, 0) if source == self.startup => {
                    let enable =
                        SendMessageW(self.startup, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                    if !settings::set_startup(enable) || settings::startup_enabled() != enable {
                        SendMessageW(
                            self.startup,
                            BM_SETCHECK,
                            settings::startup_enabled() as usize,
                            0,
                        );
                        self.note(
                            "자동 실행 설정을 저장하지 못했습니다. 경로와 권한을 확인하세요.",
                        );
                    } else if enable {
                        self.note("다음 로그인부터 트레이에서 시작합니다.");
                    } else {
                        self.note("Windows 자동 실행을 껐습니다.");
                    }
                }
                (ADMIN, 0) if source == self.admin && !admin::elevated() && !self.busy.get() => {
                    if SendMessageW(self.admin, BM_GETCHECK, 0, 0) != BST_CHECKED as isize {
                        return;
                    }
                    self.busy.set(true);
                    self.flush_distance();
                    match admin::restart(self.hwnd) {
                        Ok(true) => {
                            DestroyWindow(self.hwnd);
                        }
                        Ok(false) => self.note("관리자 권한 요청을 취소했습니다."),
                        Err(()) => self.note("관리자 권한으로 다시 시작할 수 없습니다."),
                    }
                    self.busy.set(false);
                    if IsWindow(self.admin) != 0 {
                        SendMessageW(self.admin, BM_SETCHECK, 0, 0);
                    }
                }
                (BEHAVIOR, 0) if source == self.behavior => {
                    if let Some(action) =
                        tray::choose_behavior(self.hwnd, self.behavior, self.action.get())
                    {
                        self.save_behavior(action);
                    }
                }
                (AUTO..=DARK_MODE, 0) if self.modes[(id - AUTO) as usize] == source => {
                    let mode = Theme::from_value(Some(id - AUTO));
                    self.mode.set(mode);
                    self.apply_theme();
                    if !settings::save(settings::THEME, mode as u32) {
                        self.note("화면 모드를 저장하지 못했습니다.");
                    }
                }
                _ => {}
            }
        }
    }

    pub fn key(&self, key: u16) -> bool {
        unsafe {
            match key {
                VK_F5 => {
                    self.note("");
                    self.reload();
                }
                VK_RETURN | VK_SPACE if GetFocus() == self.list => {
                    let index = SendMessageW(self.list, LB_GETCURSEL, 0, 0);
                    if index >= 0 {
                        self.center(index as usize);
                    }
                }
                VK_RETURN | VK_ESCAPE if GetFocus() == self.edit => {
                    self.sync_edit();
                    SetFocus(self.slider);
                }
                _ => return false,
            }
        }
        true
    }

    pub fn message(&self, msg: u32, wp: usize, lp: isize) -> Option<isize> {
        unsafe {
            match msg {
                WM_COMMAND => self.command((wp & 0xffff) as u32, (wp >> 16) as u32, lp as HWND),
                WM_HSCROLL if lp as HWND == self.slider => {
                    self.change_distance(SendMessageW(self.slider, TBM_GETPOS, 0, 0) as u32);
                    self.sync_edit();
                }
                WM_TIMER => match wp {
                    SAVE => self.flush_distance(),
                    CENTER => self.poll_center(),
                    _ => return None,
                },
                WM_ERASEBKGND => return Some(1),
                WM_SETTINGCHANGE | WM_THEMECHANGED if self.mode.get() == Theme::System => {
                    if self.mode.get().dark() != self.dark.get() {
                        self.apply_theme();
                    }
                    return None;
                }
                WM_PAINT => self.paint(null_mut()),
                WM_PRINTCLIENT => self.paint(wp as HDC),
                WM_DRAWITEM if lp != 0 => {
                    self.draw_item(&*(lp as *const DRAWITEMSTRUCT));
                    return Some(1);
                }
                WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                    return Some(self.control_color(wp as HDC, lp as HWND));
                }
                WM_DPICHANGED if lp != 0 => {
                    self.dpi.set((wp & 0xffff) as u32);
                    self.layout(Some(*(lp as *const RECT)));
                }
                WM_ACTIVATE if wp & 0xffff == WA_INACTIVE as usize => self.clear_hover(),
                WM_ACTIVATE
                    if wp & 0xffff == WA_ACTIVE as usize
                        && !self.busy.get()
                        && !self.hidden.get() =>
                {
                    self.reload();
                }
                WM_SYSCOMMAND if wp as u32 & 0xfff0 == SC_MINIMIZE => self.close_or_hide(),
                WM_SIZE if wp as u32 == SIZE_MINIMIZED && !self.busy.get() => {
                    PostMessageW(self.hwnd, MINIMIZED, 0, 0);
                }
                MINIMIZED if IsIconic(self.hwnd) != 0 => {
                    ShowWindow(self.hwnd, SW_RESTORE);
                    self.close_or_hide();
                }
                WM_CLOSE => self.close_or_hide(),
                WM_QUERYENDSESSION => return Some(1),
                WM_ENDSESSION if wp != 0 => self.shutdown(),
                tray::REOPEN if !self.busy.get() => self.open(),
                tray::TRAY_EVENT if self.hidden.get() => tray::menu(self.hwnd, lp as u32 & 0xffff),
                m if m != 0 && m == self.taskbar_created && self.hidden.get() => {
                    if !tray::add(self.hwnd, self.icon) {
                        self.open();
                    }
                }
                _ => return None,
            }
        }
        Some(0)
    }
}
