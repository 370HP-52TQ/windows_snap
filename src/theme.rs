use windows_sys::Win32::{Foundation::HWND, Graphics::Dwm::*};

const fn rgb(hex: u32) -> u32 {
    (hex & 0xff) << 16 | (hex & 0xff00) | hex >> 16
}

pub struct Palette {
    pub bg: u32,
    pub surface: u32,
    pub ink: u32,
    pub muted: u32,
    pub line: u32,
    pub blue: u32,
    pub tint: u32,
    pub green: u32,
    pub green_bg: u32,
    pub red: u32,
    pub red_bg: u32,
    pub border: u32,
    pub icon: u32,
    pub hover: u32,
    pub tiles: [(u32, u32); 4],
}

pub const LIGHT: Palette = Palette {
    bg: rgb(0xf3f6fa),
    surface: rgb(0xffffff),
    ink: rgb(0x17253a),
    muted: rgb(0x52647d),
    line: rgb(0xe1e7ef),
    blue: rgb(0x1b60cd),
    tint: rgb(0xe8f1ff),
    green: rgb(0x08795e),
    green_bg: rgb(0xe2f7ef),
    red: rgb(0xb53632),
    red_bg: rgb(0xffeeee),
    border: rgb(0xc5d1e1),
    icon: rgb(0x7e91ab),
    hover: rgb(0xedf5ff),
    tiles: [
        (rgb(0xe5efff), rgb(0x205cb5)),
        (rgb(0xe6f5ef), rgb(0x15745d)),
        (rgb(0xeeeafe), rgb(0x6a47b5)),
        (rgb(0xffefde), rgb(0xab541b)),
    ],
};

pub const DARK: Palette = Palette {
    bg: rgb(0x10151e),
    surface: rgb(0x1b2330),
    ink: rgb(0xf0f4fa),
    muted: rgb(0xb0c0d5),
    line: rgb(0x303e52),
    blue: rgb(0x87baff),
    tint: rgb(0x203e63),
    green: rgb(0x70e4ba),
    green_bg: rgb(0x143e36),
    red: rgb(0xff9b98),
    red_bg: rgb(0x512a33),
    border: rgb(0x455771),
    icon: rgb(0x91a7c5),
    hover: rgb(0x263c58),
    tiles: [
        (rgb(0x233f63), rgb(0x99c7ff)),
        (rgb(0x173e37), rgb(0x83e1bf)),
        (rgb(0x3c325c), rgb(0xcbb2ff)),
        (rgb(0x503524), rgb(0xffbf86)),
    ],
};

pub fn colors(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

pub fn frame(hwnd: HWND, dark: bool) {
    let p = colors(dark);
    // Unsupported attributes fail harmlessly on older Windows builds.
    for (attribute, value) in [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, dark as u32),
        (DWMWA_CAPTION_COLOR, p.bg),
        (DWMWA_TEXT_COLOR, p.ink),
    ] {
        unsafe {
            DwmSetWindowAttribute(hwnd, attribute as u32, (&raw const value).cast(), 4);
        }
    }
}
