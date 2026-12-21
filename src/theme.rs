use std::ffi::c_void;
use std::mem::size_of;

use windows::core::{w, BOOL};
use windows::Win32::Foundation::{COLORREF, ERROR_SUCCESS, HWND};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

/// Converts 8-bit RGB channels into a Win32 `COLORREF` (0x00BBGGRR).
pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

/// Queries Windows Personalize registry setting to check if Dark Mode is active for apps.
pub fn is_system_dark_mode() -> bool {
    let mut value: u32 = 1;
    let mut size: u32 = size_of::<u32>() as u32;

    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };

    if status == ERROR_SUCCESS {
        value == 0
    } else {
        false
    }
}

/// Synchronizes the native DWM title bar appearance with the current system theme.
pub fn apply_titlebar_theme(hwnd: HWND, dark: bool) {
    let dark_flag = BOOL::from(dark);
    let size = size_of::<BOOL>() as u32;
    let ptr = &dark_flag as *const BOOL as *const c_void;

    unsafe {
        if DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, ptr, size).is_err() {
            // Fallback for older Windows 10 builds (1903/1909) using undocumented attribute 19.
            let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(19), ptr, size);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemePalette {
    pub bg: COLORREF,
    pub divider: COLORREF,
    pub text_main: COLORREF,
    pub text_ok: COLORREF,
    pub text_wait: COLORREF,
    pub text_warn: COLORREF,
    pub text_err: COLORREF,
    pub text_sub: COLORREF,
    pub slider_track: COLORREF,
    pub slider_fill: COLORREF,
    pub slider_thumb_bg: COLORREF,
    pub slider_thumb_border: COLORREF,
    pub pri_btn_bg: COLORREF,
    pub pri_btn_hover: COLORREF,
    pub pri_btn_pressed: COLORREF,
    pub pri_btn_text: COLORREF,
    pub pri_btn_border: COLORREF,
    pub btn_bg: COLORREF,
    pub btn_hover: COLORREF,
    pub btn_pressed: COLORREF,
    pub btn_text: COLORREF,
    pub btn_border: COLORREF,
    pub sec_btn_bg: COLORREF,
    pub sec_btn_hover: COLORREF,
    pub sec_btn_pressed: COLORREF,
    pub sec_btn_text: COLORREF,
    pub sec_btn_border: COLORREF,
}

impl ThemePalette {
    /// Returns a Windows 11-aligned palette for dark or light mode.
    pub const fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                bg: rgb(32, 32, 32),
                divider: rgb(56, 56, 62),
                text_main: rgb(243, 243, 243),
                text_ok: rgb(108, 203, 95),
                text_wait: rgb(96, 205, 255),
                text_warn: rgb(252, 225, 0),
                text_err: rgb(255, 153, 164),
                text_sub: rgb(204, 204, 204),
                slider_track: rgb(64, 68, 78),
                slider_fill: rgb(59, 130, 246),
                slider_thumb_bg: rgb(245, 247, 250),
                slider_thumb_border: rgb(59, 130, 246),
                pri_btn_bg: rgb(37, 99, 235),
                pri_btn_hover: rgb(29, 78, 216),
                pri_btn_pressed: rgb(30, 64, 175),
                pri_btn_text: rgb(255, 255, 255),
                pri_btn_border: rgb(59, 130, 246),
                btn_bg: rgb(196, 43, 28),
                btn_hover: rgb(178, 39, 25),
                btn_pressed: rgb(154, 32, 20),
                btn_text: rgb(255, 255, 255),
                btn_border: rgb(178, 39, 25),
                sec_btn_bg: rgb(52, 52, 56),
                sec_btn_hover: rgb(66, 66, 72),
                sec_btn_pressed: rgb(44, 44, 48),
                sec_btn_text: rgb(240, 240, 240),
                sec_btn_border: rgb(78, 78, 84),
            }
        } else {
            Self {
                bg: rgb(243, 243, 243),
                divider: rgb(218, 218, 224),
                text_main: rgb(26, 26, 26),
                text_ok: rgb(15, 123, 15),
                text_wait: rgb(0, 103, 192),
                text_warn: rgb(157, 93, 0),
                text_err: rgb(196, 43, 28),
                text_sub: rgb(96, 96, 96),
                slider_track: rgb(206, 210, 218),
                slider_fill: rgb(37, 99, 235),
                slider_thumb_bg: rgb(255, 255, 255),
                slider_thumb_border: rgb(37, 99, 235),
                pri_btn_bg: rgb(0, 103, 192),
                pri_btn_hover: rgb(0, 90, 168),
                pri_btn_pressed: rgb(0, 76, 144),
                pri_btn_text: rgb(255, 255, 255),
                pri_btn_border: rgb(0, 90, 168),
                btn_bg: rgb(196, 43, 28),
                btn_hover: rgb(178, 39, 25),
                btn_pressed: rgb(154, 32, 20),
                btn_text: rgb(255, 255, 255),
                btn_border: rgb(162, 35, 22),
                sec_btn_bg: rgb(251, 251, 251),
                sec_btn_hover: rgb(240, 240, 240),
                sec_btn_pressed: rgb(229, 229, 229),
                sec_btn_text: rgb(26, 26, 26),
                sec_btn_border: rgb(204, 204, 204),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_packs_colorref_bytes() {
        assert_eq!(rgb(0x12, 0x34, 0x56), COLORREF(0x0056_3412));
    }

    #[test]
    fn palettes_differ_between_light_and_dark() {
        let dark = ThemePalette::for_mode(true);
        let light = ThemePalette::for_mode(false);
        assert_ne!(dark.bg, light.bg);
        assert_ne!(dark.text_ok, light.text_ok);
        assert_ne!(dark.text_wait, light.text_wait);
        assert_ne!(dark.sec_btn_bg, light.sec_btn_bg);
        assert_ne!(dark.slider_track, light.slider_track);
        assert_ne!(dark.pri_btn_bg, light.pri_btn_bg);
    }
}
