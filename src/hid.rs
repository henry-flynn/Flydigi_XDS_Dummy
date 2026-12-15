use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::UI::Input::{
    GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RIDI_DEVICEINFO,
    RID_DEVICE_INFO, RIM_TYPEHID,
};

const SONY_VID: u32 = 0x054C;
const DUALSENSE_PID: u32 = 0x0CE6;
const DUALSENSE_EDGE_PID: u32 = 0x0DF2;

/// Checks whether a HID vendor/product ID pair matches a Sony DualSense controller.
pub const fn is_dualsense_vid_pid(vid: u32, pid: u32) -> bool {
    vid == SONY_VID && (pid == DUALSENSE_PID || pid == DUALSENSE_EDGE_PID)
}

/// Queries Windows Raw Input HID devices to see if a DualSense controller is currently mounted.
pub fn is_dualsense_connected() -> bool {
    let mut count: u32 = 0;
    let entry_size = size_of::<RAWINPUTDEVICELIST>() as u32;

    let res = unsafe { GetRawInputDeviceList(None, &mut count, entry_size) };
    if res == u32::MAX || count == 0 {
        return false;
    }

    let mut devices = vec![RAWINPUTDEVICELIST::default(); count as usize];
    let filled = unsafe { GetRawInputDeviceList(Some(devices.as_mut_ptr()), &mut count, entry_size) };
    if filled == u32::MAX {
        return false;
    }

    let actual_len = (filled as usize).min(devices.len());
    for dev in &devices[..actual_len] {
        if dev.dwType != RIM_TYPEHID {
            continue;
        }

        let mut info = RID_DEVICE_INFO {
            cbSize: size_of::<RID_DEVICE_INFO>() as u32,
            ..Default::default()
        };
        let mut info_size = size_of::<RID_DEVICE_INFO>() as u32;

        let got = unsafe {
            GetRawInputDeviceInfoW(
                Some(dev.hDevice),
                RIDI_DEVICEINFO,
                Some(&mut info as *mut RID_DEVICE_INFO as *mut c_void),
                &mut info_size,
            )
        };

        if got != u32::MAX {
            let hid = unsafe { info.Anonymous.hid };
            if is_dualsense_vid_pid(hid.dwVendorId, hid.dwProductId) {
                return true;
            }
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_dualsense_and_edge_ids() {
        assert!(is_dualsense_vid_pid(0x054C, 0x0CE6));
        assert!(is_dualsense_vid_pid(0x054C, 0x0DF2));
        assert!(!is_dualsense_vid_pid(0x045E, 0x028E));
        assert!(!is_dualsense_vid_pid(0x054C, 0x09CC));
    }
}
