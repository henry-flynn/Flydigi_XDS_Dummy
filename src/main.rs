#![windows_subsystem = "windows"]

mod audio;
mod d3d;
mod hid;
mod theme;

use std::mem::size_of;
use std::sync::OnceLock;

use windows::core::{s, w};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint,
    FillRect, InvalidateRect, RoundRect, SelectObject, SetBkMode, SetTextColor, UpdateWindow,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_BOLD, FW_NORMAL, HBRUSH,
    HDC, HFONT, HGDIOBJ, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_SELECTED};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::XboxController::XINPUT_STATE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos,
    GetMessageW, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, KillTimer, LoadCursorW,
    LoadIconW, MoveWindow, PostQuitMessage, RegisterClassExW, SetCursor, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, BN_CLICKED, BS_OWNERDRAW,
    CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HMENU, IDC_ARROW, IDC_HAND, IDI_SHIELD, MSG,
    SC_MINIMIZE, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOW, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_COMMAND, WM_DESTROY, WM_DPICHANGED, WM_DRAWITEM, WM_ERASEBKGND, WM_PAINT,
    WM_SETCURSOR, WM_SETTINGCHANGE, WM_SYSCOMMAND, WM_THEMECHANGED, WM_TIMER, WNDCLASSEXW,
    WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_APPWINDOW, WS_EX_CONTROLPARENT,
    WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use audio::SilentAudio;
use d3d::D3dHost;
use theme::{apply_titlebar_theme, is_system_dark_mode, ThemePalette};

const BASE_CLIENT_W: i32 = 340;
const BASE_CLIENT_H: i32 = 124;
const IDC_EXIT_BTN: i32 = 1001;
const IDC_REINIT_BTN: i32 = 1002;
const TIMER_HEARTBEAT: usize = 1;
const HEARTBEAT_INTERVAL_MS: u32 = 500;

type XInputGetStateFn = unsafe extern "system" fn(dw_user_index: u32, p_state: *mut XINPUT_STATE) -> u32;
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

enum HostStatus {
    Ready,
    Partial(String),
    Error(String),
}

impl HostStatus {
    fn headline(&self, dualsense_connected: bool) -> &'static str {
        match self {
            Self::Ready if dualsense_connected => "● 已检测到 DualSense 虚拟手柄 (0% 占用)",
            Self::Ready => "● DX11 与音频已就绪 · 等待 xHaptics 连接",
            Self::Partial(_) => "▲ DX11 已激活，但无声音频启动失败",
            Self::Error(_) => "✕ DX11 初始化失败，虚拟手柄可能无法激活",
        }
    }

    fn subtitle(&self, dualsense_connected: bool) -> &str {
        match self {
            Self::Ready if dualsense_connected => "直接启动游戏覆盖此窗口即可，切勿最小化",
            Self::Ready => "若未自动识别，请先启动 xHaptics 后点“重新握手”",
            Self::Partial(err) | Self::Error(err) => err.as_str(),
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
    reinit_btn: HWND,
    exit_btn: HWND,
    reinit_hovered: bool,
    exit_hovered: bool,
    dualsense_connected: bool,
    status: HostStatus,
    _audio: Option<SilentAudio>,
    d3d: Option<D3dHost>,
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

fn layout_buttons(reinit_btn: HWND, exit_btn: HWND, dpi: u32) {
    let y = scale_dpi(70, dpi);
    let h = scale_dpi(36, dpi);
    unsafe {
        let _ = MoveWindow(reinit_btn, scale_dpi(18, dpi), y, scale_dpi(104, dpi), h, true);
        let _ = MoveWindow(exit_btn, scale_dpi(130, dpi), y, scale_dpi(192, dpi), h, true);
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
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

fn paint_main(hwnd: HWND, state: &AppState) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if hdc.is_invalid() {
        return;
    }

    let mut client = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut client) };

    unsafe {
        FillRect(hdc, &ps.rcPaint, state.bg_brush);
        SetBkMode(hdc, TRANSPARENT);
    }

    let pad_x = scale_dpi(18, state.dpi);
    let top_y = scale_dpi(16, state.dpi);
    let sub_y = scale_dpi(40, state.dpi);
    let right_x = (client.right - pad_x).max(pad_x + 1);

    let mut title_rc = RECT {
        left: pad_x,
        top: top_y,
        right: right_x,
        bottom: sub_y,
    };
    let mut sub_rc = RECT {
        left: pad_x,
        top: sub_y,
        right: right_x,
        bottom: scale_dpi(66, state.dpi),
    };

    let mut title_wide = to_wide(state.status.headline(state.dualsense_connected));
    let mut sub_wide = to_wide(state.status.subtitle(state.dualsense_connected));

    unsafe {
        let old_font = SelectObject(hdc, HGDIOBJ(state.font_bold.0));
        SetTextColor(
            hdc,
            state.status.headline_color(&state.palette, state.dualsense_connected),
        );
        DrawTextW(
            hdc,
            &mut title_wide,
            &mut title_rc,
            DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        SelectObject(hdc, HGDIOBJ(state.font_regular.0));
        SetTextColor(hdc, state.palette.text_sub);
        DrawTextW(
            hdc,
            &mut sub_wide,
            &mut sub_rc,
            DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        SelectObject(hdc, old_font);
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
        let font = if bold { state.font_bold } else { state.font_regular };
        let old_font = SelectObject(hdc, HGDIOBJ(font.0));

        let mut text = to_wide(label);
        let mut text_rc = rc;
        if is_pressed {
            text_rc.top += 1;
            text_rc.bottom += 1;
        }
        DrawTextW(hdc, &mut text, &mut text_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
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
        let _ = InvalidateRect(Some(hwnd), None, true);
        let _ = InvalidateRect(Some(state.reinit_btn), None, true);
        let _ = InvalidateRect(Some(state.exit_btn), None, true);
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
        WM_ERASEBKGND => {
            if let Some(state) = get_state(hwnd) {
                let hdc = HDC(wparam.0 as *mut _);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                FillRect(hdc, &rc, state.bg_brush);
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_PAINT => {
            if let Some(state) = get_state(hwnd) {
                paint_main(hwnd, state);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DRAWITEM => {
            if lparam.0 != 0 {
                if let Some(state) = get_state(hwnd) {
                    let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
                    if wparam.0 == IDC_EXIT_BTN as usize {
                        draw_styled_button(
                            dis,
                            state,
                            "退出并卸载虚拟手柄",
                            state.exit_hovered,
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
                    if wparam.0 == IDC_REINIT_BTN as usize {
                        draw_styled_button(
                            dis,
                            state,
                            "重新握手",
                            state.reinit_hovered,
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
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SETCURSOR => {
            if let Some(state) = get_state(hwnd) {
                let target = HWND(wparam.0 as *mut _);
                let over_exit = target == state.exit_btn;
                let over_reinit = target == state.reinit_btn;

                if over_exit != state.exit_hovered {
                    state.exit_hovered = over_exit;
                    let _ = InvalidateRect(Some(state.exit_btn), None, false);
                }
                if over_reinit != state.reinit_hovered {
                    state.reinit_hovered = over_reinit;
                    let _ = InvalidateRect(Some(state.reinit_btn), None, false);
                }
                if over_exit || over_reinit {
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
                if ctrl_id == IDC_REINIT_BTN {
                    if let Some(state) = get_state(hwnd) {
                        init_host_subsystems(hwnd, state);
                    }
                    return LRESULT(0);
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
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }

                    if state.exit_hovered && !is_cursor_over_hwnd(state.exit_btn) {
                        state.exit_hovered = false;
                        let _ = InvalidateRect(Some(state.exit_btn), None, false);
                    }
                    if state.reinit_hovered && !is_cursor_over_hwnd(state.reinit_btn) {
                        state.reinit_hovered = false;
                        let _ = InvalidateRect(Some(state.reinit_btn), None, false);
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
                    layout_buttons(state.reinit_btn, state.exit_btn, new_dpi);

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
                    let _ = InvalidateRect(Some(hwnd), None, true);
                    let _ = InvalidateRect(Some(state.reinit_btn), None, true);
                    let _ = InvalidateRect(Some(state.exit_btn), None, true);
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

    let class_name = w!("XdsHostWindowClass");
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance,
        hIcon: unsafe { LoadIconW(None, IDI_SHIELD).unwrap_or_default() },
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

    let reinit_btn = match unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("BUTTON"),
            w!("重新握手"),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
            scale_dpi(18, dpi),
            scale_dpi(70, dpi),
            scale_dpi(104, dpi),
            scale_dpi(36, dpi),
            Some(hwnd),
            Some(HMENU(IDC_REINIT_BTN as isize as *mut _)),
            Some(hinstance),
            None,
        )
    } {
        Ok(b) => b,
        Err(_) => return,
    };

    let exit_btn = match unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("BUTTON"),
            w!("退出并卸载虚拟手柄"),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
            scale_dpi(130, dpi),
            scale_dpi(70, dpi),
            scale_dpi(192, dpi),
            scale_dpi(36, dpi),
            Some(hwnd),
            Some(HMENU(IDC_EXIT_BTN as isize as *mut _)),
            Some(hinstance),
            None,
        )
    } {
        Ok(b) => b,
        Err(_) => return,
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
        reinit_btn,
        exit_btn,
        reinit_hovered: false,
        exit_hovered: false,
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
