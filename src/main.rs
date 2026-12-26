#![windows_subsystem = "windows"]

mod admin;
mod desktop;
mod geometry;
mod instance;
mod magnet;
mod settings;
mod theme;
mod tray;
mod ui;

use std::{
    cell::OnceCell,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::*,
        UI::{Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

thread_local! {
    static APP: OnceCell<ui::App> = const { OnceCell::new() };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_DESTROY {
        APP.with(|a| {
            if let Some(app) = a.get() {
                app.shutdown();
            }
        });
        unsafe {
            PostQuitMessage(0);
        }
        return 0;
    }
    let result = APP.with(|cell| cell.get().and_then(|app| app.message(msg, wp, lp)));
    result.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) })
}

fn main() {
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
        let arg = std::env::args_os().nth(1);
        let background = arg.as_ref().is_some_and(|s| s == "--tray");
        let handoff = arg.as_ref().is_some_and(|s| s == "--admin-relaunch") && admin::elevated();
        let Some(_instance) = instance::enter(handoff) else {
            return;
        };
        let class = w!("WindowSnapRust.Main");
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES | ICC_STANDARD_CLASSES,
        });
        let instance = GetModuleHandleW(null());
        let icon = LoadIconW(instance, 1usize as _);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let hwnd = CreateWindowExW(
            0,
            class,
            w!("창맞춤"),
            ui::STYLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            540,
            600,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let Some(app) = ui::App::new(hwnd, instance, icon) else {
            MessageBoxW(
                hwnd,
                w!("설정창을 만들 수 없습니다."),
                w!("창맞춤"),
                MB_ICONERROR,
            );
            DestroyWindow(hwnd);
            return;
        };
        let hook = magnet::watch();
        APP.with(|cell| {
            let app = cell.get_or_init(|| app);
            app.start(background, hook.is_some());
        });
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN
                && APP.with(|cell| cell.get().is_some_and(|a| a.key(msg.wParam as u16)))
            {
                continue;
            }
            if msg.message == WM_KEYDOWN
                && msg.wParam == VK_TAB as usize
                && IsDialogMessageW(hwnd, &msg) != 0
            {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        drop(hook);
    }
}
