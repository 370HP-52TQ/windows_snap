use crate::geometry::MAX_DISTANCE;
use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::Path, ptr::null_mut};
use windows_sys::{
    Win32::{Foundation::*, System::Registry::*},
    core::{PCWSTR, w},
};

const KEY: PCWSTR = w!("Software\\WindowSnapRust");
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const APP: PCWSTR = w!("WindowSnapRust");
pub const DISTANCE: PCWSTR = w!("DistancePx");
pub const BEHAVIOR: PCWSTR = w!("CloseAction");
pub const THEME: PCWSTR = w!("Theme");

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Theme {
    System,
    Light,
    Dark,
}

impl Theme {
    pub fn from_value(value: Option<u32>) -> Self {
        match value {
            Some(1) => Self::Light,
            Some(2) => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn load() -> Self {
        Self::from_value(read(THEME))
    }

    fn resolve(self, apps_light: Option<u32>) -> bool {
        match self {
            Self::System => apps_light == Some(0),
            Self::Light => false,
            Self::Dark => true,
        }
    }

    pub fn dark(self) -> bool {
        const PERSONALIZE: PCWSTR =
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let light = if self == Self::System {
            dword(PERSONALIZE, w!("AppsUseLightTheme"))
        } else {
            None
        };
        self.resolve(light)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Action {
    Ask,
    Tray,
    Exit,
}

fn read(name: PCWSTR) -> Option<u32> {
    dword(KEY, name)
}

fn dword(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut len = size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut len,
        )
    };
    (result == ERROR_SUCCESS && len == 4).then_some(value)
}

pub fn distance() -> u32 {
    read(DISTANCE).filter(|&d| d <= MAX_DISTANCE).unwrap_or(12)
}

pub fn behavior() -> Action {
    match read(BEHAVIOR) {
        Some(1) => Action::Tray,
        Some(2) => Action::Exit,
        _ => Action::Ask,
    }
}

pub fn save(name: PCWSTR, value: u32) -> bool {
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            KEY,
            name,
            REG_DWORD,
            (&raw const value).cast(),
            size_of::<u32>() as u32,
        ) == ERROR_SUCCESS
    }
}

fn command(path: &OsStr) -> Option<Vec<u16>> {
    let units: Vec<_> = path.encode_wide().collect();
    if !Path::new(path).is_absolute() || units.contains(&0) || units.contains(&34) {
        return None;
    }
    let cmd: Vec<_> = std::iter::once(34)
        .chain(units)
        .chain("\" --tray\0".encode_utf16())
        .collect();
    (cmd.len() <= 261).then_some(cmd)
}

fn startup_command() -> Option<Vec<u16>> {
    command(std::env::current_exe().ok()?.as_os_str())
}

pub fn startup_enabled() -> bool {
    registered(RUN)
}

fn registered(key: PCWSTR) -> bool {
    let Some(expected) = startup_command() else {
        return false;
    };
    let mut buffer = [0u16; 261];
    let mut len = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            APP,
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut len,
        )
    };
    result == ERROR_SUCCESS
        && len as usize == expected.len() * 2
        && buffer[..expected.len()] == expected
}

pub fn set_startup(enable: bool) -> bool {
    register(RUN, enable)
}

fn register(key: PCWSTR, enable: bool) -> bool {
    if enable {
        let Some(cmd) = startup_command() else {
            return false;
        };
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                APP,
                REG_SZ,
                cmd.as_ptr().cast(),
                (cmd.len() * 2) as u32,
            ) == ERROR_SUCCESS
        }
    } else {
        // Do not remove another copy's registration if the path changed.
        !registered(key)
            || matches!(
                unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, APP) },
                ERROR_SUCCESS | ERROR_FILE_NOT_FOUND
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_run_tracks_windows_app_theme_and_falls_back_to_light() {
        let mode = Theme::from_value(None);
        assert!(mode.resolve(Some(0)));
        assert!(!mode.resolve(Some(1)));
        assert!(!mode.resolve(None));
        assert!(Theme::from_value(Some(99)).resolve(Some(0)));
    }

    #[test]
    fn manual_theme_overrides_windows_and_auto_resumes_tracking() {
        assert!(!Theme::from_value(Some(1)).resolve(Some(0)));
        assert!(Theme::from_value(Some(2)).resolve(Some(1)));
        assert!(Theme::from_value(Some(0)).resolve(Some(0)));
        assert!(!Theme::from_value(Some(0)).resolve(Some(1)));
    }

    #[test]
    fn startup_roundtrip_in_a_disposable_non_startup_key() {
        // Exercise the actual Win32 registry helpers without enabling sign-in startup.
        let test = crate::wide(&format!("Software\\WindowSnapTest-{}", std::process::id()));
        let key = test.as_ptr();
        assert!(!registered(key));
        assert!(register(key, true));
        assert!(registered(key));
        assert!(register(key, false));
        assert!(!registered(key));
        assert_eq!(
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, key) },
            ERROR_SUCCESS
        );
    }

    #[test]
    fn login_invokes_only_the_exact_quoted_executable_in_tray_mode() {
        let cmd = command(OsStr::new(r"C:\앱 폴더\Window Snap.exe"));
        assert_eq!(
            cmd.as_deref().map(String::from_utf16_lossy),
            Some("\"C:\\앱 폴더\\Window Snap.exe\" --tray\0".into())
        );
    }

    #[test]
    fn invalid_or_unusable_startup_paths_are_never_registered() {
        for path in [
            "",
            "relative.exe",
            "C:\\a\0b.exe",
            "C:\\a\"b.exe",
            &format!("C:\\{}.exe", "a".repeat(255)),
        ] {
            assert!(command(OsStr::new(path)).is_none());
        }
    }
}
