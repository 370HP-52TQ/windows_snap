use super::*;
pub(super) mod dialogs;

pub(super) struct Fonts {
    heading: HFONT,
    pub body: HFONT,
    label: HFONT,
    small: HFONT,
    pub number: HFONT,
    symbol: HFONT,
}
impl Fonts {
    pub fn new(dpi: u32) -> Self {
        let create = |size: i32, weight, name| unsafe {
            CreateFontW(
                -((size * dpi as i32 + 48) / 96),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                name,
            )
        };
        let face = w!("Malgun Gothic");
        Self {
            heading: create(18, 700, face),
            body: create(14, 400, face),
            label: create(14, 700, face),
            small: create(13, 400, face),
            number: create(18, 600, w!("Segoe UI")),
            symbol: create(15, 400, w!("Segoe MDL2 Assets")),
        }
    }
}
impl Drop for Fonts {
    fn drop(&mut self) {
        for font in [
            self.heading,
            self.body,
            self.label,
            self.small,
            self.number,
            self.symbol,
        ] {
            unsafe {
                DeleteObject(font);
            }
        }
    }
}

struct Canvas {
    dc: HDC,
    dpi: u32,
    saved: i32,
}

impl Canvas {
    fn new(dpi: u32, dc: HDC) -> Self {
        unsafe {
            let saved = SaveDC(dc);
            SetBkMode(dc, TRANSPARENT as i32);
            SelectObject(dc, GetStockObject(DC_BRUSH));
            SelectObject(dc, GetStockObject(DC_PEN));
            Self { dc, dpi, saved }
        }
    }

    fn px(&self, n: i32) -> i32 {
        (n * self.dpi as i32 + 48) / 96
    }

    fn rect(&self, (x, y, w, h): (i32, i32, i32, i32)) -> RECT {
        RECT {
            left: self.px(x),
            top: self.px(y),
            right: self.px(x + w),
            bottom: self.px(y + h),
        }
    }

    fn fill(&self, area: (i32, i32, i32, i32), color: u32) {
        unsafe {
            SetDCBrushColor(self.dc, color);
            FillRect(self.dc, &self.rect(area), GetStockObject(DC_BRUSH));
        }
    }

    fn panel(&self, area: (i32, i32, i32, i32), radius: i32, color: u32, border: u32) {
        let r = self.rect(area);
        let curve = self.px(radius * 2);
        unsafe {
            SetDCBrushColor(self.dc, color);
            SetDCPenColor(self.dc, border);
            RoundRect(self.dc, r.left, r.top, r.right, r.bottom, curve, curve);
        }
    }

    fn text(&self, area: (i32, i32, i32, i32), s: &str, font: HFONT, color: u32, align: u32) {
        let text = wide(s);
        unsafe {
            SelectObject(self.dc, font);
            SetTextColor(self.dc, color);
            DrawTextW(
                self.dc,
                text.as_ptr(),
                -1,
                &mut self.rect(area),
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX | align,
            );
        }
    }

    fn target(&self, x: i32, y: i32, color: u32, bg: u32) {
        self.panel((x + 2, y + 2, 16, 16), 8, color, color);
        self.panel((x + 4, y + 4, 12, 12), 6, bg, bg);
        self.fill((x + 9, y, 2, 5), color);
        self.fill((x + 9, y + 15, 2, 5), color);
        self.fill((x, y + 9, 5, 2), color);
        self.fill((x + 15, y + 9, 5, 2), color);
        self.panel((x + 8, y + 8, 4, 4), 2, color, color);
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            RestoreDC(self.dc, self.saved);
        }
    }
}

impl App {
    pub(super) fn paint(&self, provided: HDC) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dst = if provided.is_null() {
                BeginPaint(self.hwnd, &mut ps)
            } else {
                provided
            };
            let mut bounds = RECT::default();
            GetClientRect(self.hwnd, &mut bounds);
            let buffer = CreateCompatibleDC(dst);
            let bmp = CreateCompatibleBitmap(dst, bounds.right, bounds.bottom);
            if !buffer.is_null() && !bmp.is_null() {
                let old = SelectObject(buffer, bmp);
                self.background(buffer);
                BitBlt(
                    dst,
                    0,
                    0,
                    bounds.right,
                    bounds.bottom,
                    buffer,
                    0,
                    0,
                    SRCCOPY,
                );
                SelectObject(buffer, old);
            } else {
                self.background(dst);
            }
            DeleteObject(bmp);
            DeleteDC(buffer);
            if provided.is_null() {
                EndPaint(self.hwnd, &ps);
            }
        }
    }

    fn background(&self, dc: HDC) {
        let c = Canvas::new(self.dpi.get(), dc);
        let f = self.fonts.borrow();
        let end = self.list_bottom();
        let p = theme::colors(self.dark.get());
        c.fill((0, 0, WIDTH + 2, end + 132), p.bg);
        c.panel((16, 16, 504, 150), 14, p.surface, p.line);
        c.panel((36, 32, 36, 36), 9, p.tint, p.tint);
        // Magnet
        c.panel((45, 40, 18, 20), 9, p.blue, p.blue);
        c.fill((45, 40, 18, 10), p.blue);
        c.panel((49, 41, 10, 15), 5, p.tint, p.tint);
        c.fill((49, 39, 10, 11), p.tint);
        c.fill((44, 44, 20, 2), p.tint);
        c.text((83, 32, 285, 35), "자석 정렬", f.heading, p.ink, DT_LEFT);
        let (label, bg, color) = if !self.hooking.get() {
            ("연결 실패", p.red_bg, p.red)
        } else if self.distance.get() == 0 {
            ("꺼짐", p.bg, p.muted)
        } else {
            ("켜짐", p.green_bg, p.green)
        };
        c.panel((416, 36, 81, 27), 14, bg, bg);
        c.panel((428, 46, 7, 7), 4, color, color);
        c.text((436, 35, 55, 28), label, f.small, color, DT_CENTER);
        c.text(
            (36, 71, 462, 22),
            "다른 창이나 화면 가장자리에 가까워지면 자석처럼 붙습니다.",
            f.body,
            p.muted,
            DT_LEFT,
        );
        let outline = if self.invalid.get() {
            p.red
        } else if unsafe { GetFocus() } == self.edit {
            p.blue
        } else {
            p.border
        };
        c.panel((409, 95, 88, 37), 8, p.surface, outline);
        c.text((465, 94, 28, 38), "px", f.body, p.muted, DT_LEFT);
        c.text((36, 126, 122, 24), "0  (끄기)", f.small, p.muted, DT_LEFT);
        c.text((283, 126, 105, 24), "100 px", f.small, p.muted, DT_RIGHT);
        if self.invalid.get() {
            c.text((395, 132, 110, 23), "0~100 입력", f.small, p.red, DT_CENTER);
        }
        c.panel((16, 178, 504, end + 35 - 178), 14, p.surface, p.line);
        c.panel((36, 195, 36, 36), 9, p.tint, p.tint);
        c.target(44, 203, p.blue, p.tint);
        c.text(
            (83, 195, 200, 35),
            "창 위치 초기화",
            f.heading,
            p.ink,
            DT_LEFT,
        );
        c.text(
            (36, 232, 468, 24),
            "창을 클릭하면 해당 모니터의 정중앙으로 이동합니다.",
            f.body,
            p.muted,
            DT_LEFT,
        );
        c.fill((36, LIST_Y - 1, 461, 1), p.line);
        let n = self.entries.borrow().len();
        if n == 0 {
            c.text(
                (36, LIST_Y, 461, end - LIST_Y),
                "이동할 수 있는 창이 없습니다.",
                f.body,
                p.muted,
                DT_CENTER,
            );
        }
        c.fill((36, end, 461, 1), p.line);
        let status = self.status.get();
        let hint = if status.is_empty() {
            "창 위에 마우스를 올리면 실행 경로가 표시됩니다."
        } else {
            status
        };
        c.text(
            (36, end + 1, 418, 32),
            hint,
            f.small,
            if status.is_empty() { p.muted } else { p.blue },
            DT_LEFT,
        );
        c.text(
            (445, end + 1, 52, 32),
            &format!("{n}개"),
            f.small,
            p.muted,
            DT_RIGHT,
        );
    }

    pub(super) fn control_color(&self, dc: HDC, h: HWND) -> isize {
        let p = theme::colors(self.dark.get());
        let bg = if h == self.startup || h == self.admin {
            p.bg
        } else {
            p.surface
        };
        unsafe {
            SetTextColor(dc, p.ink);
            SetBkColor(dc, bg);
            SetDCBrushColor(dc, bg);
            GetStockObject(DC_BRUSH) as isize
        }
    }

    pub(super) fn draw_item(&self, item: &DRAWITEMSTRUCT) {
        let c = Canvas::new(self.dpi.get(), item.hDC);
        let p = theme::colors(self.dark.get());
        let f = self.fonts.borrow();
        let r = item.rcItem;
        let w = ((r.right - r.left) * 96 + self.dpi.get() as i32 / 2) / self.dpi.get() as i32;
        unsafe {
            SetViewportOrgEx(item.hDC, r.left, r.top, null_mut());
        }
        let pressed = item.itemState & ODS_SELECTED != 0;
        match item.CtlID {
            LIST => {
                let index = item.itemID as usize;
                let entries = self.entries.borrow();
                let Some(e) = entries.get(index) else {
                    return;
                };
                let hot = self.hover.get() == Some(index) || pressed;
                let bg = if hot { p.hover } else { p.surface };
                c.fill((0, 0, w + 1, ROW), bg);
                let palette = &p.tiles;
                let idx = e
                    .name
                    .bytes()
                    .fold(0usize, |x, y| (x + y as usize) % palette.len());
                let (tint, accent) = palette[idx];
                c.panel((10, 13, 34, 34), 9, tint, tint);
                let initial = e
                    .name
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_uppercase()
                    .to_string();
                c.text((10, 12, 34, 34), &initial, f.number, accent, DT_CENTER);
                c.text((57, 7, w - 114, 22), &e.title, f.label, p.ink, DT_LEFT);
                c.text(
                    (57, 29, w - 114, 22),
                    &format!("{}   ·   PID {}", e.name, e.window.pid),
                    f.small,
                    p.muted,
                    DT_LEFT,
                );
                c.target(w - 38, 20, if hot { p.blue } else { p.icon }, bg);
                c.fill((57, ROW - 1, w - 67, 1), p.line);
            }
            REFRESH => {
                c.fill((0, 0, w, 34), p.surface);
                c.panel(
                    (0, 0, w, 34),
                    8,
                    if pressed { p.tint } else { p.surface },
                    p.border,
                );
                c.text((10, 0, 21, 34), "\u{e72c}", f.symbol, p.blue, DT_CENTER);
                c.text((32, 0, w - 39, 34), "새로 고침", f.small, p.ink, DT_CENTER);
            }
            BEHAVIOR => {
                c.fill((0, 0, w, 34), p.bg);
                c.panel(
                    (0, 0, w, 34),
                    8,
                    if pressed { p.tint } else { p.surface },
                    p.border,
                );
                c.text((9, 0, 87, 34), "닫기·최소화", f.small, p.muted, DT_LEFT);
                let label = match self.action.get() {
                    Action::Ask => "매번 묻기",
                    Action::Tray => "트레이로 이동",
                    Action::Exit => "프로그램 종료",
                };
                c.text((94, 0, w - 123, 34), label, f.small, p.ink, DT_RIGHT);
                c.text(
                    (w - 26, 0, 21, 34),
                    "\u{e70d}",
                    f.symbol,
                    p.muted,
                    DT_CENTER,
                );
            }
            AUTO..=DARK_MODE => {
                let i = (item.CtlID - AUTO) as usize;
                let selected = i == self.mode.get() as usize;
                c.fill((0, 0, w, 32), p.bg);
                c.panel(
                    (0, 0, w, 32),
                    7,
                    if selected || pressed {
                        p.tint
                    } else {
                        p.surface
                    },
                    if selected { p.blue } else { p.border },
                );
                c.text(
                    (0, 0, w, 32),
                    ["Windows 자동", "일반", "다크"][i],
                    f.small,
                    if selected { p.blue } else { p.muted },
                    DT_CENTER,
                );
            }
            _ => return,
        }
        if item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS {
            let focus = RECT {
                left: 2,
                top: 2,
                right: r.right - r.left - 2,
                bottom: r.bottom - r.top - 2,
            };
            unsafe {
                DrawFocusRect(item.hDC, &focus);
            }
        }
    }
}

fn draw_check(
    c: &Canvas,
    h: HWND,
    fonts: &Fonts,
    p: &theme::Palette,
    label: &str,
    w: i32,
    height: i32,
) {
    let on = unsafe { SendMessageW(h, BM_GETCHECK, 0, 0) == BST_CHECKED as isize };
    let enabled = unsafe { IsWindowEnabled(h) != 0 };
    let accent = if enabled { p.blue } else { p.icon };
    let top = (height - 16) / 2;
    c.fill((0, 0, w + 1, height + 1), p.bg);
    c.panel(
        (0, top, 16, 16),
        4,
        if on { accent } else { p.surface },
        if on { accent } else { p.icon },
    );
    if on {
        c.text(
            (0, 0, 16, height),
            "\u{e73e}",
            fonts.symbol,
            p.bg,
            DT_CENTER,
        );
    }
    c.text(
        (24, 0, w - 24, height),
        label,
        fonts.body,
        if enabled { p.ink } else { p.muted },
        DT_LEFT,
    );
    if unsafe { GetFocus() } == h {
        unsafe {
            DrawFocusRect(c.dc, &c.rect((21, 1, w - 23, height - 2)));
        }
    }
}

impl App {
    fn draw_control(&self, h: HWND, dc: HDC) {
        let c = Canvas::new(self.dpi.get(), dc);
        let p = theme::colors(self.dark.get());
        if h == self.slider {
            let mut r = RECT::default();
            unsafe {
                SendMessageW(h, TBM_GETTHUMBRECT, 0, (&raw mut r) as isize);
            }
            let cx = (((r.left + r.right) * 48 + c.dpi as i32 / 2) / c.dpi as i32).clamp(8, 359);
            c.fill((0, 0, 368, 27), p.surface);
            c.panel((8, 11, 351, 4), 2, p.border, p.border);
            if cx > 8 {
                c.panel((8, 11, cx - 8, 4), 2, p.blue, p.blue);
            }
            if unsafe { GetFocus() } == h {
                c.panel((cx - 10, 3, 20, 20), 10, p.tint, p.tint);
            }
            c.panel((cx - 8, 5, 16, 16), 8, p.blue, p.blue);
            c.panel((cx - 4, 9, 8, 8), 4, p.surface, p.surface);
        } else {
            let mut buf = [0u16; 64];
            let count = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
            let label = String::from_utf16_lossy(&buf[..count as usize]);
            let mut r = RECT::default();
            unsafe {
                GetClientRect(h, &mut r);
            }
            let width = (r.right * 96 + self.dpi.get() as i32 / 2) / self.dpi.get() as i32;
            let height = (r.bottom * 96 + self.dpi.get() as i32 / 2) / self.dpi.get() as i32;
            draw_check(&c, h, &self.fonts.borrow(), p, &label, width, height);
        }
    }
}

// Keep native checkbox/trackbar input and accessibility, painting only their faces.
pub(super) unsafe extern "system" fn control_proc(
    h: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    _: usize,
    _: usize,
) -> isize {
    unsafe {
        if msg == WM_ERASEBKGND {
            return 1;
        }
        if msg == WM_PAINT || (msg == WM_PRINTCLIENT && wp != 0) {
            let painted = crate::APP.with(|app| {
                let Some(app) = app.get() else {
                    return false;
                };
                let mut ps = PAINTSTRUCT::default();
                let dc = if msg == WM_PAINT {
                    BeginPaint(h, &mut ps)
                } else {
                    wp as HDC
                };
                app.draw_control(h, dc);
                if msg == WM_PAINT {
                    EndPaint(h, &ps);
                }
                true
            });
            if painted {
                return 0;
            }
        }
        let result = DefSubclassProc(h, msg, wp, lp);
        if matches!(
            msg,
            WM_ENABLE
                | WM_SETFOCUS
                | WM_KILLFOCUS
                | BM_SETCHECK
                | TBM_SETPOS
                | WM_LBUTTONUP
                | WM_KEYUP
        ) {
            InvalidateRect(h, null(), 0);
        }
        result
    }
}
