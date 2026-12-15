use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::OnceLock;

use windows::core::{s, w, BOOL, HRESULT, Interface};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL};
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Device, ID3D11DeviceContext, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_MODE_DESC, DXGI_RATIONAL, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGISwapChain, DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC, DXGI_SWAP_EFFECT_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

type D3d11CreateDeviceAndSwapChainFn = unsafe extern "system" fn(
    p_adapter: *mut c_void,
    driver_type: i32,
    software: HMODULE,
    flags: u32,
    p_feature_levels: *const D3D_FEATURE_LEVEL,
    feature_levels: u32,
    sdk_version: u32,
    p_swap_chain_desc: *const DXGI_SWAP_CHAIN_DESC,
    pp_swap_chain: *mut *mut c_void,
    pp_device: *mut *mut c_void,
    p_feature_level: *mut D3D_FEATURE_LEVEL,
    pp_immediate_context: *mut *mut c_void,
) -> HRESULT;

static D3D11_CREATE_FN: OnceLock<Option<D3d11CreateDeviceAndSwapChainFn>> = OnceLock::new();

fn resolve_d3d11_create() -> Option<D3d11CreateDeviceAndSwapChainFn> {
    *D3D11_CREATE_FN.get_or_init(|| unsafe {
        let module = LoadLibraryW(w!("d3d11.dll")).ok()?;
        let proc = GetProcAddress(module, s!("D3D11CreateDeviceAndSwapChain"))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            D3d11CreateDeviceAndSwapChainFn,
        >(proc))
    })
}

/// Holds the 1x1 Direct3D 11 device, context, and DXGI swap chain.
/// Field declaration order ensures `swap_chain` is dropped before `_context` and `_device`.
pub struct D3dHost {
    swap_chain: IDXGISwapChain,
    _context: ID3D11DeviceContext,
    _device: ID3D11Device,
}

impl D3dHost {
    /// Dynamically loads `d3d11.dll` and creates a 1x1 windowed device and swap chain.
    pub fn new(output_window: HWND) -> Result<Self, String> {
        let create_fn = resolve_d3d11_create()
            .ok_or_else(|| "无法加载 d3d11.dll 或定位 D3D11CreateDeviceAndSwapChain".to_string())?;

        let desc = DXGI_SWAP_CHAIN_DESC {
            BufferDesc: DXGI_MODE_DESC {
                Width: 1,
                Height: 1,
                RefreshRate: DXGI_RATIONAL {
                    Numerator: 60,
                    Denominator: 1,
                },
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                ..Default::default()
            },
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 1,
            OutputWindow: output_window,
            Windowed: BOOL(1),
            SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
            Flags: 0,
        };

        let mut raw_swap_chain: *mut c_void = null_mut();
        let mut raw_device: *mut c_void = null_mut();
        let mut raw_context: *mut c_void = null_mut();
        let mut feature_level = D3D_FEATURE_LEVEL(0);

        let hr = unsafe {
            create_fn(
                null_mut(),
                D3D_DRIVER_TYPE_HARDWARE.0,
                HMODULE::default(),
                0,
                std::ptr::null(),
                0,
                D3D11_SDK_VERSION,
                &desc,
                &mut raw_swap_chain,
                &mut raw_device,
                &mut feature_level,
                &mut raw_context,
            )
        };

        if hr.is_err() {
            unsafe {
                if !raw_swap_chain.is_null() {
                    drop(IDXGISwapChain::from_raw(raw_swap_chain));
                }
                if !raw_context.is_null() {
                    drop(ID3D11DeviceContext::from_raw(raw_context));
                }
                if !raw_device.is_null() {
                    drop(ID3D11Device::from_raw(raw_device));
                }
            }
            return Err(format!("HRESULT 0x{:08X}", hr.0 as u32));
        }

        if raw_swap_chain.is_null() || raw_device.is_null() || raw_context.is_null() {
            return Err("D3D11 未返回有效的 COM 接口".to_string());
        }

        let swap_chain = unsafe { IDXGISwapChain::from_raw(raw_swap_chain) };
        let device = unsafe { ID3D11Device::from_raw(raw_device) };
        let context = unsafe { ID3D11DeviceContext::from_raw(raw_context) };

        Ok(Self {
            swap_chain,
            _context: context,
            _device: device,
        })
    }

    /// Presents a frame through the COM vtable so late-attaching hooks observe regular activity.
    pub fn present(&self) {
        let _ = unsafe { self.swap_chain.Present(1, DXGI_PRESENT(0)) };
    }
}
