#![windows_subsystem = "windows"]

mod audio;
mod d3d;
mod flydigi;
mod hid;
mod theme;

use std::mem::size_of;
use std::path::PathBuf;
use std::sync::OnceLock;

use windows::core::{s, w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, InvalidateRect,
    LineTo, MoveToEx, RoundRect, ScreenToClient, SelectObject, SetBkMode, SetTextColor,
    UpdateWindow, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_BOLD,
    FW_NORMAL, HBRUSH, HDC, HFONT, HGDIOBJ, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, SRCCOPY,
    TRANSPARENT,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_SELECTED};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::Input::XboxController::XINPUT_STATE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos,
    GetMessageW, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, KillTimer, LoadCursorW,
    LoadIconW, LoadImageW, MoveWindow, PostQuitMessage, RegisterClassExW, SetCursor, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, BN_CLICKED, BS_OWNERDRAW,
    CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HICON, HMENU, IDC_ARROW, IDC_HAND,
    IDI_SHIELD, IMAGE_ICON, LR_DEFAULTCOLOR, MSG, SC_MINIMIZE, SM_CXICON, SM_CXSCREEN,
    SM_CXSMICON, SM_CYICON, SM_CYSCREEN, SM_CYSMICON, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOW,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_CAPTURECHANGED, WM_COMMAND, WM_DESTROY, WM_DPICHANGED,
    WM_DRAWITEM, WM_ERASEBKGND, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR, WM_SETTINGCHANGE, WM_SYSCOMMAND, WM_THEMECHANGED,
    WM_TIMER, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_APPWINDOW,
    WS_EX_CONTROLPARENT, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use audio::SilentAudio;
use d3d::D3dHost;
use flydigi::{
    current_exe_name, find_games_config_dir, read_config, remove_config, snap_gain_pct,
    write_config, ConfigError, GAIN_DEFAULT_PCT, GAIN_MAX_PCT, GAIN_MIN_PCT, GAIN_STEP_PCT,
};
use theme::{apply_titlebar_theme, is_system_dark_mode, ThemePalette};

const BASE_CLIENT_W: i32 = 408;
const BASE_CLIENT_H: i32 = 238;
const IDC_EXIT_BTN: i32 = 1001;
const IDC_REINIT_BTN: i32 = 1002;
const IDC_WRITE_CFG_BTN: i32 = 1003;
const IDC_REMOVE_CFG_BTN: i32 = 1004;
const TIMER_HEARTBEAT: usize = 1;
const HEARTBEAT_INTERVAL_MS: u32 = 500;

type XInputGetStateFn =
    unsafe extern "system" fn(dw_user_index: u32, p_state: *mut XINPUT_STATE) -> u32;
static XINPUT_GET_STATE_FN: OnceLock<Option<XInputGetStateFn>> = OnceLock::new();

fn resolve_xinput_get_state() -> Option<XInputGetStateFn> {
    *XINPUT_GET_STATE_FN.get_or_init(|| unsafe {
        let candidates = [w!("xinput1_4.dll"), w!("xinput1_3.dll"), w!("xinput9_1_0.dll")];
        for dll in candidates {
            if let Ok(module) = LoadLibraryW(dll) {
                if let Some(proc) = GetProcAddress(module, s!("XInputGetState")) {
                    return Some(std::mem::transmute::<
                        unsafe extern "system" fn() -> isize,
                        XInputGetStateFn,
                    >(proc));
                }
            }
        }
        None
    })
}

fn poll_xinput() {
    if let Some(get_state) = resolve_xinput_get_state() {
        let mut state = XINPUT_STATE::default();
        let _ = unsafe { get_state(0, &mut state) };
    }
}

struct ComGuard {
    initialized: bool,
}

impl ComGuard {
    fn init_sta() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self {
            initialized: hr.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.initialized {
            unsafe { CoUninitialize() };
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SliderId {
    Grip,
    Trigger,
}

struct SliderLayout {
    label_rc: RECT,
    value_rc: RECT,
    track_left: i32,
    track_right: i32,
    center_y: i32,
    hit_rc: RECT,
}

fn slider_layout(id: SliderId, dpi: u32) -> SliderLayout {
    let (left, right) = match id {
        SliderId::Grip => (18, 194),
        SliderId::Trigger => (214, 390),
    };
    let mid = (left + right) / 2;
    SliderLayout {
        label_rc: RECT {
            left: scale_dpi(left, dpi),
            top: scale_dpi(74, dpi),
            right: scale_dpi(mid, dpi),
            bottom: scale_dpi(92, dpi),
        },
        value_rc: RECT {
            left: scale_dpi(mid, dpi),
            top: scale_dpi(74, dpi),
            right: scale_dpi(right, dpi),
            bottom: scale_dpi(92, dpi),
        },
        track_left: scale_dpi(left + 6, dpi),
        track_right: scale_dpi(right - 6, dpi),
        center_y: scale_dpi(107, dpi),
        hit_rc: RECT {
            left: scale_dpi(left, dpi),
            top: scale_dpi(92, dpi),
            right: scale_dpi(right, dpi),
            bottom: scale_dpi(120, dpi),
        },
    }
}

fn point_in_rect(rc: &RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

fn hit_test_slider(x: i32, y: i32, dpi: u32) -> Option<SliderId> {
    if point_in_rect(&slider_layout(SliderId::Grip, dpi).hit_rc, x, y) {
        Some(SliderId::Grip)
    } else if point_in_rect(&slider_layout(SliderId::Trigger, dpi).hit_rc, x, y) {
        Some(SliderId::Trigger)
    } else {
        None
    }
}

fn x_to_gain_pct(x: i32, track_left: i32, track_right: i32) -> u32 {
    let span = (track_right - track_left).max(1) as f64;
    let t = ((x - track_left) as f64 / span).clamp(0.0, 1.0);
    let raw = GAIN_MIN_PCT as f64 + t * (GAIN_MAX_PCT - GAIN_MIN_PCT) as f64;
    snap_gain_pct(raw.round() as i32)
}

fn gain_pct_to_x(pct: u32, track_left: i32, track_right: i32) -> i32 {
    let span = (track_right - track_left).max(1) as f64;
    let clamped = pct.clamp(GAIN_MIN_PCT, GAIN_MAX_PCT);
    let t = (clamped - GAIN_MIN_PCT) as f64 / (GAIN_MAX_PCT - GAIN_MIN_PCT) as f64;
    track_left + (t * span).round() as i32
}

enum HostStatus {
    Ready,
    Partial(String),
    Error(String),
}

impl HostStatus {
    fn headline(&self, dualsense_connected: bool) -> &'static str {
        match self {
            Self::Ready if dualsense_connected => "● 已检测到 DualSense 虚拟手柄",
            Self::Ready => "● DX11 与音频已就绪 · 等待 xHaptics 连接",
            Self::Partial(_) => "▲ DX11 已激活，但无声音频启动失败",
            Self::Error(_) => "✕ DX11 初始化失败，虚拟手柄可能无法激活",
        }
    }

    fn headline_color(&self, palette: &ThemePalette, dualsense_connected: bool) -> COLORREF {
        match self {
            Self::Ready if dualsense_connected => palette.text_ok,
            Self::Ready => palette.text_wait,
            Self::Partial(_) => palette.text_warn,
            Self::Error(_) => palette.text_err,
        }
    }
}

struct AppState {
    dpi: u32,
    palette: ThemePalette,
    bg_brush: HBRUSH,
    font_bold: HFONT,
    font_regular: HFONT,
    render_anchor: HWND,
    write_cfg_btn: HWND,
    remove_cfg_btn: HWND,
    reinit_btn: HWND,
    exit_btn: HWND,
    hovered_btn: Option<i32>,
    dragging_slider: Option<SliderId>,
    hover_slider: Option<SliderId>,
    exe_name: String,
    games_dir: Option<PathBuf>,
    config_installed: bool,
    grip_pct: u32,
    trigger_pct: u32,
    saved_grip_pct: u32,
    saved_trigger_pct: u32,
    feedback: Option<(String, bool)>,
    dualsense_connected: bool,
    status: HostStatus,
    _audio: Option<SilentAudio>,
    d3d: Option<D3dHost>,
}

impl AppState {
    fn set_slider_pct(&mut self, id: SliderId, pct: u32) -> bool {
        let snapped = snap_gain_pct(pct as i32);
        match id {
            SliderId::Grip => {
                if self.grip_pct != snapped {
                    self.grip_pct = snapped;
                    true
                } else {
                    false
                }
            }
            SliderId::Trigger => {
                if self.trigger_pct != snapped {
                    self.trigger_pct = snapped;
                    true
                } else {
                    false
                }
            }
        }
    }

    fn get_slider_pct(&self, id: SliderId) -> u32 {
        match id {
            SliderId::Grip => self.grip_pct,
            SliderId::Trigger => self.trigger_pct,
        }
    }

    fn subtitle(&self) -> (&str, COLORREF) {
        if let Some((msg, is_err)) = &self.feedback {
            let color = if *is_err {
                self.palette.text_err
            } else {
                self.palette.text_sub
            };
            return (msg.as_str(), color);
        }

        match &self.status {
            HostStatus::Ready if self.dualsense_connected => (
                "直接启动游戏覆盖此窗口即可，切勿最小化",
                self.palette.text_sub,
            ),
            HostStatus::Ready if self.games_dir.is_none() => (
                "未检测到新版飞智空间站，旧版 3.2 Beta 请使用 v2.0.0",
                self.palette.text_err,
            ),
            HostStatus::Ready if !self.config_installed => (
                "请先点击下方“写入配置”，再按需点击“重新握手”",
                self.palette.text_sub,
            ),
            HostStatus::Ready => (
                "已加载空间站配置，等待空间站响应或点“重新握手”",
                self.palette.text_sub,
            ),
            HostStatus::Partial(err) | HostStatus::Error(err) => {
                (err.as_str(), self.palette.text_sub)
            }
        }
    }
}

impl Drop for AppState {
    fn drop(&mut self) {
        unsafe {
            if !self.bg_brush.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(self.bg_brush.0));
            }
            if !self.font_bold.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(self.font_bold.0));
            }
            if !self.font_regular.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(self.font_regular.0));
            }
        }
    }
}

fn scale_dpi(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn create_ui_font(dpi: u32, pt_size: i32, bold: bool) -> HFONT {
    let height = -((pt_size * dpi as i32 + 36) / 72);
    let weight = if bold { FW_BOLD.0 } else { FW_NORMAL.0 } as i32;
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            w!("Microsoft YaHei UI"),
        )
    }
}

fn layout_buttons(state: &AppState) {
    let d = state.dpi;
    let r1_y = scale_dpi(148, d);
    let r1_h = scale_dpi(32, d);
    let r2_y = scale_dpi(188, d);
    let r2_h = scale_dpi(34, d);
    unsafe {
        let _ = MoveWindow(
            state.write_cfg_btn,
            scale_dpi(18, d),
            r1_y,
            scale_dpi(118, d),
            r1_h,
            true,
        );
        let _ = MoveWindow(
            state.remove_cfg_btn,
            scale_dpi(145, d),
            r1_y,
            scale_dpi(118, d),
            r1_h,
            true,
        );
        let _ = MoveWindow(
            state.reinit_btn,
            scale_dpi(272, d),
            r1_y,
            scale_dpi(118, d),
            r1_h,
            true,
        );
        let _ = MoveWindow(
            state.exit_btn,
            scale_dpi(18, d),
            r2_y,
            scale_dpi(372, d),
            r2_h,
            true,
        );
    }
}

fn calc_window_size(dpi: u32, style: WINDOW_STYLE, ex_style: WINDOW_EX_STYLE) -> (i32, i32) {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: scale_dpi(BASE_CLIENT_W, dpi),
        bottom: scale_dpi(BASE_CLIENT_H, dpi),
    };
    let _ = unsafe { AdjustWindowRectExForDpi(&mut rc, style, false, ex_style, dpi) };
    (rc.right - rc.left, rc.bottom - rc.top)
}

fn is_cursor_over_hwnd(hwnd: HWND) -> bool {
    let mut pt = POINT::default();
    let mut rc = RECT::default();
    unsafe {
        if GetCursorPos(&mut pt).is_ok() && GetWindowRect(hwnd, &mut rc).is_ok() {
            pt.x >= rc.left && pt.x < rc.right && pt.y >= rc.top && pt.y < rc.bottom
        } else {
            false
        }
    }
}

fn button_hwnd_by_id(state: &AppState, id: i32) -> Option<HWND> {
    match id {
        IDC_WRITE_CFG_BTN => Some(state.write_cfg_btn),
        IDC_REMOVE_CFG_BTN => Some(state.remove_cfg_btn),
        IDC_REINIT_BTN => Some(state.reinit_btn),
        IDC_EXIT_BTN => Some(state.exit_btn),
        _ => None,
    }
}

fn button_id_by_hwnd(state: &AppState, hwnd: HWND) -> Option<i32> {
    if hwnd == state.write_cfg_btn {
        Some(IDC_WRITE_CFG_BTN)
    } else if hwnd == state.remove_cfg_btn {
        Some(IDC_REMOVE_CFG_BTN)
    } else if hwnd == state.reinit_btn {
        Some(IDC_REINIT_BTN)
    } else if hwnd == state.exit_btn {
        Some(IDC_EXIT_BTN)
    } else {
        None
    }
}

unsafe fn get_state<'a>(hwnd: HWND) -> Option<&'a mut AppState> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

fn init_host_subsystems(hwnd: HWND, state: &mut AppState) {
    state.d3d = None;
    state._audio = None;

    poll_xinput();
    let audio_res = SilentAudio::start();
    let d3d_res = D3dHost::new(state.render_anchor);

    match (d3d_res, audio_res) {
        (Ok(d), Ok(a)) => {
            d.present();
            state.d3d = Some(d);
            state._audio = Some(a);
            state.status = HostStatus::Ready;
        }
        (Ok(d), Err(err)) => {
            d.present();
            state.d3d = Some(d);
            state.status = HostStatus::Partial(err);
        }
        (Err(err), a) => {
            state._audio = a.ok();
            state.status = HostStatus::Error(err);
        }
    }

    state.dualsense_connected = hid::is_dualsense_connected();

    unsafe {
        let _ = SetTimer(Some(hwnd), TIMER_HEARTBEAT, HEARTBEAT_INTERVAL_MS, None);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn handle_write_config(hwnd: HWND, state: &mut AppState) {
    if state.games_dir.is_none() {
        state.games_dir = find_games_config_dir();
    }
    let Some(dir) = state.games_dir.clone() else {
        state.feedback = Some((
            "✕ 未检测到新版飞智空间站 (xHapticsEngine)".to_string(),
            true,
        ));
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        return;
    };

    match write_config(&dir, &state.exe_name, state.grip_pct, state.trigger_pct) {
        Ok(()) => {
            state.config_installed = true;
            state.saved_grip_pct = state.grip_pct;
            state.saved_trigger_pct = state.trigger_pct;
            state.feedback = Some((
                format!(
                    "✓ 已写入空间站配置 (握把 {}% · 扳机 {}%)",
                    state.grip_pct, state.trigger_pct
                ),
                false,
            ));
            if let Some(d3d) = &state.d3d {
                d3d.present();
            }
            poll_xinput();
        }
        Err(ConfigError::PermissionDenied) => {
            state.feedback = Some((
                "✕ 无权修改空间站配置，请右键以管理员身份运行一次".to_string(),
                true,
            ));
        }
        Err(ConfigError::Io(err)) => {
            state.feedback = Some((format!("✕ 写入失败: {err}"), true));
        }
    }
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn handle_remove_config(hwnd: HWND, state: &mut AppState) {
    if state.games_dir.is_none() {
        state.games_dir = find_games_config_dir();
    }
    let Some(dir) = state.games_dir.clone() else {
        state.feedback = Some((
            "✕ 未检测到新版飞智空间站 (xHapticsEngine)".to_string(),
            true,
        ));
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        return;
    };

    match remove_config(&dir) {
        Ok(true) => {
            state.config_installed = false;
            state.feedback = Some(("✓ 已移除空间站配置 (xdshost.json)".to_string(), false));
        }
        Ok(false) => {
            state.config_installed = false;
            state.feedback = Some(("空间站配置本就不存在，无需移除".to_string(), false));
        }
        Err(ConfigError::PermissionDenied) => {
            state.feedback = Some((
                "✕ 无权删除空间站配置，请右键以管理员身份运行一次".to_string(),
                true,
            ));
        }
        Err(ConfigError::Io(err)) => {
            state.feedback = Some((format!("✕ 移除失败: {err}"), true));
        }
    }
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn paint_slider(hdc: HDC, state: &AppState, id: SliderId, label: &str) {
    let layout = slider_layout(id, state.dpi);
    let pct = state.get_slider_pct(id);
    let active = state.dragging_slider == Some(id) || state.hover_slider == Some(id);

    let mut label_rc = layout.label_rc;
    let mut value_rc = layout.value_rc;
    let mut label_w = to_wide(label);
    let mut value_w = to_wide(&format!("{pct}%"));

    unsafe {
        SelectObject(hdc, HGDIOBJ(state.font_regular.0));
        SetTextColor(hdc, state.palette.text_sub);
        DrawTextW(hdc, &mut label_w, &mut label_rc, DT_LEFT | DT_SINGLELINE);

        SelectObject(hdc, HGDIOBJ(state.font_bold.0));
        SetTextColor(hdc, state.palette.text_main);
        DrawTextW(hdc, &mut value_w, &mut value_rc, DT_RIGHT | DT_SINGLELINE);

        let track_h = scale_dpi(6, state.dpi).max(4);
        let track_top = layout.center_y - track_h / 2;
        let track_bottom = track_top + track_h;
        let track_radius = track_h;
        let thumb_x = gain_pct_to_x(pct, layout.track_left, layout.track_right);

        // Background track
        let track_brush = CreateSolidBrush(state.palette.slider_track);
        let track_pen = CreatePen(PS_SOLID, 1, state.palette.slider_track);
        let old_brush = SelectObject(hdc, HGDIOBJ(track_brush.0));
        let old_pen = SelectObject(hdc, HGDIOBJ(track_pen.0));
        let _ = RoundRect(
            hdc,
            layout.track_left,
            track_top,
            layout.track_right,
            track_bottom,
            track_radius,
            track_radius,
        );
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        let _ = DeleteObject(HGDIOBJ(track_pen.0));
        let _ = DeleteObject(HGDIOBJ(track_brush.0));

        // Active fill bar
        if thumb_x > layout.track_left {
            let fill_brush = CreateSolidBrush(state.palette.slider_fill);
            let fill_pen = CreatePen(PS_SOLID, 1, state.palette.slider_fill);
            let old_brush = SelectObject(hdc, HGDIOBJ(fill_brush.0));
            let old_pen = SelectObject(hdc, HGDIOBJ(fill_pen.0));
            let _ = RoundRect(
                hdc,
                layout.track_left,
                track_top,
                thumb_x.max(layout.track_left + track_h),
                track_bottom,
                track_radius,
                track_radius,
            );
            SelectObject(hdc, old_pen);
            SelectObject(hdc, old_brush);
            let _ = DeleteObject(HGDIOBJ(fill_pen.0));
            let _ = DeleteObject(HGDIOBJ(fill_brush.0));
        }

        // Thumb pill
        let thumb_w = scale_dpi(if active { 14 } else { 12 }, state.dpi);
        let thumb_h = scale_dpi(if active { 20 } else { 18 }, state.dpi);
        let thumb_border_w = scale_dpi(2, state.dpi).max(2);
        let thumb_radius = scale_dpi(5, state.dpi).max(3);
        let thumb_brush = CreateSolidBrush(state.palette.slider_thumb_bg);
        let thumb_pen = CreatePen(PS_SOLID, thumb_border_w, state.palette.slider_thumb_border);
        let old_brush = SelectObject(hdc, HGDIOBJ(thumb_brush.0));
        let old_pen = SelectObject(hdc, HGDIOBJ(thumb_pen.0));
        let _ = RoundRect(
            hdc,
            thumb_x - thumb_w / 2,
            layout.center_y - thumb_h / 2,
            thumb_x + thumb_w / 2,
            layout.center_y + thumb_h / 2,
            thumb_radius,
            thumb_radius,
        );
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        let _ = DeleteObject(HGDIOBJ(thumb_pen.0));
        let _ = DeleteObject(HGDIOBJ(thumb_brush.0));
    }
}

fn paint_main(hwnd: HWND, state: &AppState) {
    let mut ps = PAINTSTRUCT::default();
    let screen_dc = unsafe { BeginPaint(hwnd, &mut ps) };
    if screen_dc.is_invalid() {
        return;
    }

    let mut client = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut client) };
    let w = (client.right - client.left).max(1);
    let h = (client.bottom - client.top).max(1);

    let mem_dc = unsafe { CreateCompatibleDC(Some(screen_dc)) };
    let mem_bmp = unsafe { CreateCompatibleBitmap(screen_dc, w, h) };
    let use_buf = !mem_dc.is_invalid() && !mem_bmp.is_invalid();
    let old_bmp = if use_buf {
        unsafe { SelectObject(mem_dc, HGDIOBJ(mem_bmp.0)) }
    } else {
        HGDIOBJ::default()
    };
    let hdc = if use_buf { mem_dc } else { screen_dc };

    unsafe {
        FillRect(hdc, &client, state.bg_brush);
        SetBkMode(hdc, TRANSPARENT);
    }

    let d = state.dpi;
    let pad_x = scale_dpi(18, d);
    let right_x = (client.right - pad_x).max(pad_x + 1);

    let mut title_rc = RECT {
        left: pad_x,
        top: scale_dpi(14, d),
        right: right_x,
        bottom: scale_dpi(38, d),
    };
    let mut sub_rc = RECT {
        left: pad_x,
        top: scale_dpi(38, d),
        right: right_x,
        bottom: scale_dpi(58, d),
    };

    let mut title_wide = to_wide(state.status.headline(state.dualsense_connected));
    let (sub_text, sub_color) = state.subtitle();
    let mut sub_wide = to_wide(sub_text);

    unsafe {
        let old_font = SelectObject(hdc, HGDIOBJ(state.font_bold.0));
        SetTextColor(
            hdc,
            state
                .status
                .headline_color(&state.palette, state.dualsense_connected),
        );
        DrawTextW(
            hdc,
            &mut title_wide,
            &mut title_rc,
            DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        SelectObject(hdc, HGDIOBJ(state.font_regular.0));
        SetTextColor(hdc, sub_color);
        DrawTextW(
            hdc,
            &mut sub_wide,
            &mut sub_rc,
            DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        // Divider line
        let div_pen = CreatePen(PS_SOLID, 1, state.palette.divider);
        let old_pen = SelectObject(hdc, HGDIOBJ(div_pen.0));
        let div_y = scale_dpi(66, d);
        let _ = MoveToEx(hdc, pad_x, div_y, None);
        let _ = LineTo(hdc, right_x, div_y);
        SelectObject(hdc, old_pen);
        let _ = DeleteObject(HGDIOBJ(div_pen.0));

        // Sliders
        paint_slider(hdc, state, SliderId::Grip, "握把强度");
        paint_slider(hdc, state, SliderId::Trigger, "扳机强度");

        // Config status line
        let (cfg_text, cfg_color) = if state.games_dir.is_none() {
            (
                "空间站状态：未检测到新版飞智空间站 (仅支持新版)".to_string(),
                state.palette.text_err,
            )
        } else if state.config_installed {
            if state.grip_pct == state.saved_grip_pct && state.trigger_pct == state.saved_trigger_pct
            {
                (
                    format!(
                        "空间站配置：已写入 (握把 {}% / 扳机 {}%)",
                        state.saved_grip_pct, state.saved_trigger_pct
                    ),
                    state.palette.text_ok,
                )
            } else {
                (
                    "空间站配置：已修改，请点击“写入配置”保存生效".to_string(),
                    state.palette.text_warn,
                )
            }
        } else {
            (
                "空间站配置：未写入（点击“写入配置”即可热生效）".to_string(),
                state.palette.text_sub,
            )
        };

        let mut cfg_rc = RECT {
            left: pad_x,
            top: scale_dpi(124, d),
            right: right_x,
            bottom: scale_dpi(142, d),
        };
        let mut cfg_wide = to_wide(&cfg_text);
        SelectObject(hdc, HGDIOBJ(state.font_regular.0));
        SetTextColor(hdc, cfg_color);
        DrawTextW(
            hdc,
            &mut cfg_wide,
            &mut cfg_rc,
            DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        SelectObject(hdc, old_font);

        if use_buf {
            let _ = BitBlt(screen_dc, 0, 0, w, h, Some(mem_dc), 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(HGDIOBJ(mem_bmp.0));
            let _ = DeleteDC(mem_dc);
        }

        let _ = EndPaint(hwnd, &ps);
    }
}

struct ButtonColors {
    bg: COLORREF,
    hover: COLORREF,
    pressed: COLORREF,
    border: COLORREF,
    text: COLORREF,
}

fn draw_styled_button(
    dis: &DRAWITEMSTRUCT,
    state: &AppState,
    label: &str,
    hovered: bool,
    bold: bool,
    colors: ButtonColors,
) {
    let hdc: HDC = dis.hDC;
    let rc = dis.rcItem;

    unsafe {
        FillRect(hdc, &rc, state.bg_brush);
    }

    let is_pressed = (dis.itemState.0 & ODS_SELECTED.0) != 0;
    let fill_color = if is_pressed {
        colors.pressed
    } else if hovered {
        colors.hover
    } else {
        colors.bg
    };

    let radius = scale_dpi(6, state.dpi);

    unsafe {
        let brush = CreateSolidBrush(fill_color);
        let pen = CreatePen(PS_SOLID, 1, colors.border);
        let old_brush = SelectObject(hdc, HGDIOBJ(brush.0));
        let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));

        let _ = RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);

        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        let _ = DeleteObject(HGDIOBJ(pen.0));
        let _ = DeleteObject(HGDIOBJ(brush.0));

        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, colors.text);
        let font = if bold {
            state.font_bold
        } else {
            state.font_regular
        };
        let old_font = SelectObject(hdc, HGDIOBJ(font.0));

        let mut text = to_wide(label);
        let mut text_rc = rc;
        if is_pressed {
            text_rc.top += 1;
            text_rc.bottom += 1;
        }
        DrawTextW(
            hdc,
            &mut text,
            &mut text_rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(hdc, old_font);
    }
}

fn refresh_theme(hwnd: HWND, state: &mut AppState) {
    let dark = is_system_dark_mode();
    state.palette = ThemePalette::for_mode(dark);
    apply_titlebar_theme(hwnd, dark);

    unsafe {
        if !state.bg_brush.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(state.bg_brush.0));
        }
        state.bg_brush = CreateSolidBrush(state.palette.bg);
        let _ = InvalidateRect(Some(hwnd), None, false);
        for btn in [
            state.write_cfg_btn,
            state.remove_cfg_btn,
            state.reinit_btn,
            state.exit_btn,
        ] {
            let _ = InvalidateRect(Some(btn), None, false);
        }
    }
}

fn update_slider_from_x(hwnd: HWND, state: &mut AppState, id: SliderId, x: i32) {
    let layout = slider_layout(id, state.dpi);
    let pct = x_to_gain_pct(x, layout.track_left, layout.track_right);
    if state.set_slider_pct(id, pct) {
        let top = scale_dpi(72, state.dpi);
        let bottom = scale_dpi(144, state.dpi);
        let rc = RECT {
            left: 0,
            top,
            right: scale_dpi(BASE_CLIENT_W, state.dpi),
            bottom,
        };
        unsafe {
            let _ = InvalidateRect(Some(hwnd), Some(&rc), false);
        }
    }
}

fn set_hovered_button(state: &mut AppState, next: Option<i32>) {
    if state.hovered_btn == next {
        return;
    }
    let prev = state.hovered_btn;
    state.hovered_btn = next;
    unsafe {
        if let Some(id) = prev {
            if let Some(btn) = button_hwnd_by_id(state, id) {
                let _ = InvalidateRect(Some(btn), None, false);
            }
        }
        if let Some(id) = next {
            if let Some(btn) = button_hwnd_by_id(state, id) {
                let _ = InvalidateRect(Some(btn), None, false);
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SYSCOMMAND => {
            if (wparam.0 & 0xFFF0) == SC_MINIMIZE as usize {
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            if let Some(state) = get_state(hwnd) {
                paint_main(hwnd, state);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONDOWN => {
            if let Some(state) = get_state(hwnd) {
                let x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                if let Some(id) = hit_test_slider(x, y, state.dpi) {
                    state.dragging_slider = Some(id);
                    state.hover_slider = Some(id);
                    SetCapture(hwnd);
                    update_slider_from_x(hwnd, state, id, x);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONDBLCLK => {
            if let Some(state) = get_state(hwnd) {
                let x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                if let Some(id) = hit_test_slider(x, y, state.dpi) {
                    if state.set_slider_pct(id, GAIN_DEFAULT_PCT) {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            if let Some(state) = get_state(hwnd) {
                let x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                if let Some(id) = state.dragging_slider {
                    update_slider_from_x(hwnd, state, id, x);
                    return LRESULT(0);
                }
                let hovered = hit_test_slider(x, y, state.dpi);
                if hovered != state.hover_slider {
                    state.hover_slider = hovered;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONUP => {
            if let Some(state) = get_state(hwnd) {
                if state.dragging_slider.take().is_some() {
                    let _ = ReleaseCapture();
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CAPTURECHANGED => {
            if let Some(state) = get_state(hwnd) {
                if state.dragging_slider.take().is_some() {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if let Some(state) = get_state(hwnd) {
                let mut pt = POINT {
                    x: (lparam.0 & 0xFFFF) as u16 as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32,
                };
                if ScreenToClient(hwnd, &mut pt).as_bool() {
                    if let Some(id) = hit_test_slider(pt.x, pt.y, state.dpi) {
                        let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
                        let step = if delta > 0 {
                            GAIN_STEP_PCT as i32
                        } else if delta < 0 {
                            -(GAIN_STEP_PCT as i32)
                        } else {
                            0
                        };
                        let next = state.get_slider_pct(id) as i32 + step;
                        if state.set_slider_pct(id, snap_gain_pct(next)) {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                        return LRESULT(0);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DRAWITEM => {
            if lparam.0 != 0 {
                if let Some(state) = get_state(hwnd) {
                    let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
                    let id = wparam.0 as i32;
                    let hovered = state.hovered_btn == Some(id);
                    match id {
                        IDC_WRITE_CFG_BTN => {
                            draw_styled_button(
                                dis,
                                state,
                                "写入配置",
                                hovered,
                                true,
                                ButtonColors {
                                    bg: state.palette.pri_btn_bg,
                                    hover: state.palette.pri_btn_hover,
                                    pressed: state.palette.pri_btn_pressed,
                                    border: state.palette.pri_btn_border,
                                    text: state.palette.pri_btn_text,
                                },
                            );
                            return LRESULT(1);
                        }
                        IDC_REMOVE_CFG_BTN => {
                            draw_styled_button(
                                dis,
                                state,
                                "移除配置",
                                hovered,
                                false,
                                ButtonColors {
                                    bg: state.palette.sec_btn_bg,
                                    hover: state.palette.sec_btn_hover,
                                    pressed: state.palette.sec_btn_pressed,
                                    border: state.palette.sec_btn_border,
                                    text: state.palette.sec_btn_text,
                                },
                            );
                            return LRESULT(1);
                        }
                        IDC_REINIT_BTN => {
                            draw_styled_button(
                                dis,
                                state,
                                "重新握手",
                                hovered,
                                false,
                                ButtonColors {
                                    bg: state.palette.sec_btn_bg,
                                    hover: state.palette.sec_btn_hover,
                                    pressed: state.palette.sec_btn_pressed,
                                    border: state.palette.sec_btn_border,
                                    text: state.palette.sec_btn_text,
                                },
                            );
                            return LRESULT(1);
                        }
                        IDC_EXIT_BTN => {
                            draw_styled_button(
                                dis,
                                state,
                                "退出并卸载虚拟手柄",
                                hovered,
                                true,
                                ButtonColors {
                                    bg: state.palette.btn_bg,
                                    hover: state.palette.btn_hover,
                                    pressed: state.palette.btn_pressed,
                                    border: state.palette.btn_border,
                                    text: state.palette.btn_text,
                                },
                            );
                            return LRESULT(1);
                        }
                        _ => {}
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SETCURSOR => {
            if let Some(state) = get_state(hwnd) {
                let target = HWND(wparam.0 as *mut _);
                let btn_id = button_id_by_hwnd(state, target);
                set_hovered_button(state, btn_id);

                let over_slider = if target == hwnd {
                    let mut pt = POINT::default();
                    if GetCursorPos(&mut pt).is_ok() && ScreenToClient(hwnd, &mut pt).as_bool() {
                        hit_test_slider(pt.x, pt.y, state.dpi).is_some()
                    } else {
                        false
                    }
                } else {
                    false
                };

                if btn_id.is_some() || over_slider || state.dragging_slider.is_some() {
                    if let Ok(cursor) = LoadCursorW(None, IDC_HAND) {
                        SetCursor(Some(cursor));
                    }
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            let ctrl_id = (wparam.0 & 0xFFFF) as i32;
            let notify_code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if notify_code == BN_CLICKED {
                if ctrl_id == IDC_EXIT_BTN {
                    let _ = DestroyWindow(hwnd);
                    return LRESULT(0);
                }
                if let Some(state) = get_state(hwnd) {
                    match ctrl_id {
                        IDC_WRITE_CFG_BTN => {
                            handle_write_config(hwnd, state);
                            return LRESULT(0);
                        }
                        IDC_REMOVE_CFG_BTN => {
                            handle_remove_config(hwnd, state);
                            return LRESULT(0);
                        }
                        IDC_REINIT_BTN => {
                            state.feedback = None;
                            init_host_subsystems(hwnd, state);
                            return LRESULT(0);
                        }
                        _ => {}
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_HEARTBEAT {
                if let Some(state) = get_state(hwnd) {
                    if let Some(d3d) = &state.d3d {
                        d3d.present();
                    }
                    poll_xinput();

                    let connected = hid::is_dualsense_connected();
                    if connected != state.dualsense_connected {
                        state.dualsense_connected = connected;
                        state.feedback = None;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }

                    if let Some(id) = state.hovered_btn {
                        if let Some(btn) = button_hwnd_by_id(state, id) {
                            if !is_cursor_over_hwnd(btn) {
                                set_hovered_button(state, None);
                            }
                        }
                    }

                    if state.hover_slider.is_some() && state.dragging_slider.is_none() {
                        let mut pt = POINT::default();
                        if GetCursorPos(&mut pt).is_ok() && ScreenToClient(hwnd, &mut pt).as_bool()
                        {
                            if hit_test_slider(pt.x, pt.y, state.dpi).is_none() {
                                state.hover_slider = None;
                                let _ = InvalidateRect(Some(hwnd), None, false);
                            }
                        }
                    }
                }
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED => {
            if let Some(state) = get_state(hwnd) {
                refresh_theme(hwnd, state);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if let Some(state) = get_state(hwnd) {
                let new_dpi = (wparam.0 & 0xFFFF) as u32;
                if new_dpi > 0 {
                    state.dpi = new_dpi;
                    if !state.font_bold.is_invalid() {
                        let _ = DeleteObject(HGDIOBJ(state.font_bold.0));
                    }
                    if !state.font_regular.is_invalid() {
                        let _ = DeleteObject(HGDIOBJ(state.font_regular.0));
                    }
                    state.font_bold = create_ui_font(new_dpi, 9, true);
                    state.font_regular = create_ui_font(new_dpi, 9, false);
                    layout_buttons(state);

                    if lparam.0 != 0 {
                        let suggested = &*(lparam.0 as *const RECT);
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            suggested.left,
                            suggested.top,
                            suggested.right - suggested.left,
                            suggested.bottom - suggested.top,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    for btn in [
                        state.write_cfg_btn,
                        state.remove_cfg_btn,
                        state.reinit_btn,
                        state.exit_btn,
                    ] {
                        let _ = InvalidateRect(Some(btn), None, false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), TIMER_HEARTBEAT);
            let ptr = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut AppState;
            if !ptr.is_null() {
                drop(Box::from_raw(ptr));
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn anchor_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn create_owner_draw_btn(
    parent: HWND,
    hinstance: HINSTANCE,
    id: i32,
    label: windows::core::PCWSTR,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> Option<HWND> {
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("BUTTON"),
            label,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
            x,
            y,
            w,
            h,
            Some(parent),
            Some(HMENU(id as isize as *mut _)),
            Some(hinstance),
            None,
        )
        .ok()
    }
}

fn main() {
    let _com = ComGuard::init_sta();

    let hmodule = match unsafe { GetModuleHandleW(None) } {
        Ok(m) => m,
        Err(_) => return,
    };
    let hinstance: HINSTANCE = hmodule.into();

    let anchor_class = w!("XdsRenderAnchorClass");
    let anchor_wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(anchor_wnd_proc),
        hInstance: hinstance,
        lpszClassName: anchor_class,
        ..Default::default()
    };
    if unsafe { RegisterClassExW(&anchor_wc) } == 0 {
        return;
    }

    let load_app_icon = |cx_metric, cy_metric| -> Option<HICON> {
        unsafe {
            let cx = GetSystemMetrics(cx_metric);
            let cy = GetSystemMetrics(cy_metric);
            LoadImageW(
                Some(hinstance),
                PCWSTR(1 as *const u16),
                IMAGE_ICON,
                cx,
                cy,
                LR_DEFAULTCOLOR,
            )
            .ok()
            .map(|h| HICON(h.0))
        }
    };
    let hicon_large = load_app_icon(SM_CXICON, SM_CYICON)
        .or_else(|| unsafe { LoadIconW(None, IDI_SHIELD).ok() })
        .unwrap_or_default();
    let hicon_small = load_app_icon(SM_CXSMICON, SM_CYSMICON).unwrap_or(hicon_large);

    let class_name = w!("XdsHostWindowClass");
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance,
        hIcon: hicon_large,
        hIconSm: hicon_small,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: class_name,
        ..Default::default()
    };

    if unsafe { RegisterClassExW(&wc) } == 0 {
        return;
    }

    let window_style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let window_ex_style = WS_EX_APPWINDOW | WS_EX_CONTROLPARENT;
    let hwnd = match unsafe {
        CreateWindowExW(
            window_ex_style,
            class_name,
            w!("XDS Host (请勿最小化，直接留在后台)"),
            window_style,
            0,
            0,
            BASE_CLIENT_W,
            BASE_CLIENT_H,
            None,
            None,
            Some(hinstance),
            None,
        )
    } {
        Ok(h) => h,
        Err(_) => return,
    };

    let dpi = match unsafe { GetDpiForWindow(hwnd) } {
        0 => 96,
        d => d,
    };
    let (win_w, win_h) = calc_window_size(dpi, window_style, window_ex_style);
    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let pos_x = ((screen_w - win_w) / 2).max(0);
    let pos_y = ((screen_h - win_h) / 2).max(0);
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            None,
            pos_x,
            pos_y,
            win_w,
            win_h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };

    let render_anchor = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            anchor_class,
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
            0,
            0,
            1,
            1,
            Some(hwnd),
            None,
            Some(hinstance),
            None,
        )
    }
    .unwrap_or(hwnd);

    let r1_y = scale_dpi(148, dpi);
    let r1_h = scale_dpi(32, dpi);
    let r2_y = scale_dpi(188, dpi);
    let r2_h = scale_dpi(34, dpi);

    let Some(write_cfg_btn) = create_owner_draw_btn(
        hwnd,
        hinstance,
        IDC_WRITE_CFG_BTN,
        w!("写入配置"),
        scale_dpi(18, dpi),
        r1_y,
        scale_dpi(118, dpi),
        r1_h,
    ) else {
        return;
    };
    let Some(remove_cfg_btn) = create_owner_draw_btn(
        hwnd,
        hinstance,
        IDC_REMOVE_CFG_BTN,
        w!("移除配置"),
        scale_dpi(145, dpi),
        r1_y,
        scale_dpi(118, dpi),
        r1_h,
    ) else {
        return;
    };
    let Some(reinit_btn) = create_owner_draw_btn(
        hwnd,
        hinstance,
        IDC_REINIT_BTN,
        w!("重新握手"),
        scale_dpi(272, dpi),
        r1_y,
        scale_dpi(118, dpi),
        r1_h,
    ) else {
        return;
    };
    let Some(exit_btn) = create_owner_draw_btn(
        hwnd,
        hinstance,
        IDC_EXIT_BTN,
        w!("退出并卸载虚拟手柄"),
        scale_dpi(18, dpi),
        r2_y,
        scale_dpi(372, dpi),
        r2_h,
    ) else {
        return;
    };

    // Read-only startup inspection (Option C: never write xdshost.json automatically).
    let games_dir = find_games_config_dir();
    let existing = games_dir.as_deref().and_then(read_config);
    let (config_installed, grip_pct, trigger_pct) = match existing {
        Some(cfg) => (true, cfg.grip_pct, cfg.trigger_pct),
        None => (false, GAIN_DEFAULT_PCT, GAIN_DEFAULT_PCT),
    };

    let dark = is_system_dark_mode();
    let palette = ThemePalette::for_mode(dark);
    apply_titlebar_theme(hwnd, dark);

    let state = Box::new(AppState {
        dpi,
        palette,
        bg_brush: unsafe { CreateSolidBrush(palette.bg) },
        font_bold: create_ui_font(dpi, 9, true),
        font_regular: create_ui_font(dpi, 9, false),
        render_anchor,
        write_cfg_btn,
        remove_cfg_btn,
        reinit_btn,
        exit_btn,
        hovered_btn: None,
        dragging_slider: None,
        hover_slider: None,
        exe_name: current_exe_name(),
        games_dir,
        config_installed,
        grip_pct,
        trigger_pct,
        saved_grip_pct: grip_pct,
        saved_trigger_pct: trigger_pct,
        feedback: None,
        dualsense_connected: false,
        status: HostStatus::Ready,
        _audio: None,
        d3d: None,
    });

    unsafe {
        let raw_state = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_state as isize);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
        init_host_subsystems(hwnd, &mut *raw_state);
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_coordinate_mapping_clamps_and_steps() {
        assert_eq!(x_to_gain_pct(0, 100, 300), GAIN_MIN_PCT);
        assert_eq!(x_to_gain_pct(100, 100, 300), GAIN_MIN_PCT);
        assert_eq!(x_to_gain_pct(300, 100, 300), GAIN_MAX_PCT);
        assert_eq!(x_to_gain_pct(500, 100, 300), GAIN_MAX_PCT);

        let mid_x = gain_pct_to_x(105, 100, 300);
        assert_eq!(x_to_gain_pct(mid_x, 100, 300), 105);
    }
}
