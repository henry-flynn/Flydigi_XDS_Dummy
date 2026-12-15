

use std::sync::OnceLock;

use windows::core::{s, w, BOOL, PCWSTR};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Media::Audio::{SND_ASYNC, SND_LOOP, SND_MEMORY, SND_NODEFAULT};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

const SILENT_PCM_BYTES: usize = 8000;
const WAV_HEADER_BYTES: usize = 44;
const WAV_TOTAL_BYTES: usize = WAV_HEADER_BYTES + SILENT_PCM_BYTES;

type PlaySoundWFn = unsafe extern "system" fn(
    psz_sound: PCWSTR,
    hmod: HMODULE,
    fdw_sound: u32,
) -> BOOL;

static PLAY_SOUND_FN: OnceLock<Option<PlaySoundWFn>> = OnceLock::new();

fn resolve_play_sound() -> Option<PlaySoundWFn> {
    *PLAY_SOUND_FN.get_or_init(|| unsafe {
        let module = LoadLibraryW(w!("winmm.dll")).ok()?;
        let proc = GetProcAddress(module, s!("PlaySoundW"))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            PlaySoundWFn,
        >(proc))
    })
}

/// Builds an 8044-byte 8kHz 8-bit mono unsigned PCM WAV containing 1 second of silence (0x80).
pub fn build_silent_wav() -> Box<[u8]> {
    #[rustfmt::skip]
    const HEADER: [u8; WAV_HEADER_BYTES] = [
        0x52, 0x49, 0x46, 0x46, 0x64, 0x1F, 0x00, 0x00, 0x57, 0x41, 0x56, 0x45,
        0x66, 0x6D, 0x74, 0x20, 0x10, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00,
        0x40, 0x1F, 0x00, 0x00, 0x40, 0x1F, 0x00, 0x00, 0x01, 0x00, 0x08, 0x00,
        0x64, 0x61, 0x74, 0x61, 0x40, 0x1F, 0x00, 0x00,
    ];

    let mut wav = vec![0x80u8; WAV_TOTAL_BYTES];
    wav[..WAV_HEADER_BYTES].copy_from_slice(&HEADER);
    wav.into_boxed_slice()
}

/// Keeps a looping silent WinMM audio session active while alive.
pub struct SilentAudio {
    _wav: Box<[u8]>,
}

impl SilentAudio {
    /// Dynamically loads `winmm.dll` and starts looping silent playback via `PlaySoundW`.
    pub fn start() -> Result<Self, String> {
        let play_sound = resolve_play_sound()
            .ok_or_else(|| "无法加载 winmm.dll 或定位 PlaySoundW".to_string())?;

        let wav = build_silent_wav();
        let flags = (SND_MEMORY | SND_ASYNC | SND_LOOP | SND_NODEFAULT).0;
        let ok = unsafe {
            play_sound(
                PCWSTR(wav.as_ptr() as *const u16),
                HMODULE::default(),
                flags,
            )
        };

        if ok.as_bool() {
            Ok(Self { _wav: wav })
        } else {
            Err("PlaySoundW 返回 FALSE".to_string())
        }
    }
}

impl Drop for SilentAudio {
    fn drop(&mut self) {
        // Stop playback before `_wav` is freed so WinMM no longer reads the memory buffer.
        if let Some(play_sound) = resolve_play_sound() {
            let _ = unsafe { play_sound(PCWSTR::null(), HMODULE::default(), 0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_wav_has_expected_structure() {
        let wav = build_silent_wav();
        assert_eq!(wav.len(), 8044);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        assert!(wav[44..].iter().all(|&b| b == 0x80));
    }
}
