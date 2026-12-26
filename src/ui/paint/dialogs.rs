use super::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

const TRAY: i32 = 201;
const EXIT: i32 = 202;
const REMEMBER: i32 = 203;
const CHECKED: isize = 0x10000;

fn run(owner: HWND, resource: usize, dark: bool) -> isize {
    unsafe {
        DialogBoxParamW(
            GetModuleHandleW(null()),
            resource as PCWSTR,
            owner,
            Some(dialog_proc),
            dark as isize,
        )
    }
}

pub(crate) fn choice(owner: HWND, dark: bool) -> Option<(Action, bool)> {
    let result = run(owner, 11, dark);
    let saved = result & CHECKED != 0;
    match (result & 0xffff) as i32 {
        TRAY => Some((Action::Tray, saved)),
        EXIT => Some((Action::Exit, saved)),
        _ => None,
    }
}

pub fn duplicate_warning() -> bool {
    run(null_mut(), 12, Theme::load().dark()) != -1
}

fn init(h: HWND, dark: bool) {
    unsafe {
        SetWindowLongPtrW(h, GWLP_USERDATA, dark as isize);
        let remember = GetDlgItem(h, REMEMBER);
        if !remember.is_null() {
            SetWindowTextW(h, w!("창맞춤"));
            SetDlgItemTextW(h, 210, w!("창맞춤을 어떻게 할까요?"));
            SetDlgItemTextW(h, TRAY, w!("트레이로 이동"));
            SetDlgItemTextW(h, EXIT, w!("프로그램 종료"));
            SetDlgItemTextW(h, REMEMBER, w!("선택 저장 후 다음부터 묻지 않기"));
            SetWindowSubclass(remember, Some(control_proc), 2, 0);
            SendMessageW(h, DM_SETDEFID, TRAY as usize, 0);
            let owner = GetWindow(h, GW_OWNER);
            if let (Some(parent), Some(dialog), Some(screen)) = (
                desktop::raw_rect(owner),
                desktop::raw_rect(h),
                desktop::screen(owner),
            ) {
                let (x, y) = crate::geometry::center(dialog, dialog, parent);
                let work = screen.rcWork;
                let x = x.min(work.right - (dialog.2 - dialog.0)).max(work.left);
                let y = y.min(work.bottom - (dialog.3 - dialog.1)).max(work.top);
                SetWindowPos(
                    h,
                    null_mut(),
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        } else {
            SetWindowTextW(h, w!("창맞춤 · 중복 실행"));
            SetDlgItemTextW(
                h,
                211,
                w!(
                    "창맞춤이 이미 실행 중입니다. 기존 창맞춤은 계속 실행되고 새로 실행한 프로그램만 종료됩니다."
                ),
            );
            SetDlgItemTextW(h, IDOK, w!("확인"));
            SendMessageW(h, DM_SETDEFID, IDOK as usize, 0);
        }
        theme::frame(h, dark);
    }
}

fn draw(h: HWND, item: &DRAWITEMSTRUCT, p: &theme::Palette) {
    let dpi = unsafe { GetDpiForWindow(h) }.max(96);
    let f = Fonts::new(dpi);
    // Restore the original objects in the device context before freeing fonts.
    let c = Canvas::new(dpi, item.hDC);
    let r = item.rcItem;
    let w = ((r.right - r.left) * 96 + dpi as i32 / 2) / dpi as i32;
    let height = ((r.bottom - r.top) * 96 + dpi as i32 / 2) / dpi as i32;
    let id = item.CtlID as i32;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let focus = item.itemState & ODS_FOCUS != 0;
    c.fill((0, 0, w + 1, height + 1), p.bg);
    match id {
        210 | 211 => {
            let y = if id == 210 { (height - 32) / 2 } else { 4 };
            let icon = unsafe { LoadIconW(GetModuleHandleW(null()), 1usize as _) };
            unsafe {
                DrawIconEx(
                    c.dc,
                    0,
                    c.px(y),
                    icon,
                    c.px(32),
                    c.px(32),
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
            }
            let label = if id == 210 {
                "창맞춤을 어떻게 할까요?"
            } else {
                "창맞춤이 이미 실행 중입니다."
            };
            c.text((43, y, w - 43, 32), label, f.heading, p.ink, DT_LEFT);
            if id == 211 {
                c.text(
                    (0, 43, w, 22),
                    "확인을 누르면 방금 실행한 프로그램만 종료됩니다.",
                    f.body,
                    p.muted,
                    DT_LEFT,
                );
                c.text(
                    (0, 65, w, 22),
                    "기존 창맞춤은 계속 실행됩니다.",
                    f.body,
                    p.muted,
                    DT_LEFT,
                );
            }
        }
        TRAY | EXIT => {
            let (icon, label, detail) = if id == TRAY {
                (
                    "\u{e896}",
                    "트레이로 이동",
                    "설정창을 숨기고 계속 실행합니다.",
                )
            } else {
                ("\u{e7e8}", "프로그램 종료", "창맞춤을 완전히 종료합니다.")
            };
            c.panel(
                (0, 0, w, height),
                9,
                if pressed { p.tint } else { p.surface },
                if focus { p.blue } else { p.border },
            );
            c.text((10, 0, 27, height), icon, f.symbol, p.blue, DT_CENTER);
            c.text(
                (46, height / 2 - 23, w - 53, 22),
                label,
                f.label,
                p.ink,
                DT_LEFT,
            );
            c.text(
                (46, height / 2, w - 53, 22),
                detail,
                f.small,
                p.muted,
                DT_LEFT,
            );
        }
        IDOK => {
            c.panel(
                (0, 0, w, height),
                8,
                if pressed { p.hover } else { p.tint },
                p.blue,
            );
            c.text((0, 0, w, height), "확인", f.label, p.blue, DT_CENTER);
        }
        _ => {}
    }
}

unsafe extern "system" fn dialog_proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        let p = theme::colors(GetWindowLongPtrW(h, GWLP_USERDATA) == 1);
        match msg {
            WM_INITDIALOG => init(h, lp != 0),
            WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                SetTextColor(wp as HDC, p.ink);
                SetBkColor(wp as HDC, p.bg);
                SetDCBrushColor(wp as HDC, p.bg);
                return GetStockObject(DC_BRUSH) as isize;
            }
            WM_DRAWITEM if lp != 0 => draw(h, &*(lp as *const DRAWITEMSTRUCT), p),
            WM_CLOSE => {
                EndDialog(h, IDCANCEL as isize);
            }
            WM_COMMAND => {
                let mut id = (wp & 0xffff) as i32;
                if id == IDOK && !GetDlgItem(h, TRAY).is_null() {
                    id = if GetFocus() == GetDlgItem(h, EXIT) {
                        EXIT
                    } else {
                        TRAY
                    };
                }
                match id {
                    TRAY | EXIT => {
                        let checked = IsDlgButtonChecked(h, REMEMBER) == BST_CHECKED;
                        EndDialog(h, id as isize | if checked { CHECKED } else { 0 });
                    }
                    IDOK | IDCANCEL => {
                        EndDialog(h, id as isize);
                    }
                    _ => return 0,
                }
            }
            _ => return 0,
        }
        1
    }
}
