use crate::{settings::Action, wide};
use std::ptr::null_mut;
use windows_sys::{
    Win32::{
        Foundation::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

pub const TRAY_EVENT: u32 = WM_APP + 1;
pub const REOPEN: u32 = WM_APP + 2;
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

fn data(owner: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: owner,
        uID: 1,
        ..Default::default()
    }
}

pub fn add(owner: HWND, icon: HICON) -> bool {
    let mut n = data(owner);
    n.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP;
    n.hIcon = icon;
    n.uCallbackMessage = TRAY_EVENT;
    let tip = wide("창맞춤 · 클릭하여 설정 열기");
    n.szTip[..tip.len()].copy_from_slice(&tip);
    unsafe {
        if Shell_NotifyIconW(NIM_ADD, &n) == 0 && Shell_NotifyIconW(NIM_MODIFY, &n) == 0 {
            return false;
        }
        n.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &n);
    }
    true
}

pub fn remove(owner: HWND) {
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &data(owner));
    }
}

pub fn menu(owner: HWND, event: u32) {
    unsafe {
        match event {
            WM_LBUTTONUP | NIN_SELECT | NIN_KEYSELECT => {
                PostMessageW(owner, REOPEN, 0, 0);
            }
            WM_CONTEXTMENU | WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                if menu.is_null() {
                    return;
                }
                AppendMenuW(menu, MF_STRING, 1, w!("설정 열기"));
                AppendMenuW(menu, MF_STRING, 2, w!("프로그램 종료"));
                let mut p = POINT::default();
                GetCursorPos(&mut p);
                SetForegroundWindow(owner);
                let action = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    p.x,
                    p.y,
                    0,
                    owner,
                    null_mut(),
                );
                DestroyMenu(menu);
                PostMessageW(owner, WM_NULL, 0, 0);
                match action {
                    1 => {
                        PostMessageW(owner, REOPEN, 0, 0);
                    }
                    2 => {
                        DestroyWindow(owner);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

pub fn choose_behavior(owner: HWND, button: HWND, current: Action) -> Option<Action> {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (action, label) in [
            (Action::Ask, w!("매번 묻기")),
            (Action::Tray, w!("트레이로 이동")),
            (Action::Exit, w!("프로그램 종료")),
        ] {
            let flags = if current == action {
                MF_CHECKED
            } else {
                MF_STRING
            };
            AppendMenuW(menu, flags, action as usize + 1, label);
        }
        let mut r = RECT::default();
        GetWindowRect(button, &mut r);
        let picked = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTALIGN | TPM_BOTTOMALIGN,
            r.right,
            r.top,
            0,
            owner,
            null_mut(),
        );
        DestroyMenu(menu);
        match picked {
            1 => Some(Action::Ask),
            2 => Some(Action::Tray),
            3 => Some(Action::Exit),
            _ => None,
        }
    }
}
