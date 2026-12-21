use std::ffi::c_void;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
    RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
};

pub const GAIN_MIN_PCT: u32 = 10;
pub const GAIN_MAX_PCT: u32 = 200;
pub const GAIN_STEP_PCT: u32 = 5;
pub const GAIN_DEFAULT_PCT: u32 = 100;
pub const CONFIG_FILE_NAME: &str = "xdshost.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XdsConfig {
    pub grip_pct: u32,
    pub trigger_pct: u32,
}

impl Default for XdsConfig {
    fn default() -> Self {
        Self {
            grip_pct: GAIN_DEFAULT_PCT,
            trigger_pct: GAIN_DEFAULT_PCT,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ConfigError {
    PermissionDenied,
    Io(String),
}

impl From<std::io::Error> for ConfigError {
    fn from(err: std::io::Error) -> Self {
        if err.kind() == ErrorKind::PermissionDenied {
            Self::PermissionDenied
        } else {
            Self::Io(err.to_string())
        }
    }
}

struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { RegCloseKey(self.0) };
        }
    }
}

/// Clamps an intensity percentage to 10..=200 and snaps it to the nearest multiple of 5.
pub fn snap_gain_pct(pct: i32) -> u32 {
    let clamped = pct.clamp(GAIN_MIN_PCT as i32, GAIN_MAX_PCT as i32);
    let step = GAIN_STEP_PCT as i32;
    let snapped = ((clamped + step / 2) / step) * step;
    snapped.clamp(GAIN_MIN_PCT as i32, GAIN_MAX_PCT as i32) as u32
}

/// Formats an integer percentage as a clean decimal ratio (e.g. `100` -> `"1"`, `125` -> `"1.25"`).
pub fn format_gain(pct: u32) -> String {
    let whole = pct / 100;
    let frac = pct % 100;
    if frac == 0 {
        format!("{whole}")
    } else if frac % 10 == 0 {
        format!("{whole}.{}", frac / 10)
    } else {
        format!("{whole}.{frac:02}")
    }
}

/// Returns the filename of the currently running executable, falling back to `"XdsHost.exe"`.
pub fn current_exe_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "XdsHost.exe".to_string())
}

/// Parses a Windows service `ImagePath` pointing to `xds-broker.exe` into `<root>\config\games`.
pub fn parse_image_path_to_games_dir(image_path: &str) -> Option<PathBuf> {
    let trimmed = image_path.trim();
    if trimmed.is_empty() {
        return None;
    }

    let exe_str = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next()?
    } else {
        let lower = trimmed.to_ascii_lowercase();
        let idx = lower.find(".exe")?;
        &trimmed[..idx + 4]
    };

    let exe_path = Path::new(exe_str.trim());
    // <xHapticsEngine>\XDualSense\xds-broker.exe -> <xHapticsEngine>\config\games
    let engine_dir = exe_path.parent()?.parent()?;
    Some(engine_dir.join("config").join("games"))
}

fn read_reg_string(hkey: HKEY, value_name: PCWSTR) -> Option<String> {
    let mut size: u32 = 0;
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ;

    let status = unsafe {
        RegGetValueW(hkey, None, value_name, flags, None, None, Some(&mut size))
    };
    if status != ERROR_SUCCESS || size < 2 {
        return None;
    }

    let mut buf = vec![0u16; (size as usize + 1) / 2];
    let status = unsafe {
        RegGetValueW(
            hkey,
            None,
            value_name,
            flags,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }

    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

fn find_games_dir_via_service() -> Option<PathBuf> {
    let mut raw_key = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            w!("SYSTEM\\CurrentControlSet\\Services\\xHapticsXdsBroker"),
            Some(0),
            KEY_READ,
            &mut raw_key,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let _guard = RegKeyGuard(raw_key);

    let image_path = read_reg_string(raw_key, w!("ImagePath"))?;
    let games_dir = parse_image_path_to_games_dir(&image_path)?;
    games_dir.is_dir().then_some(games_dir)
}

fn find_games_dir_via_uninstall_root(root_subkey: PCWSTR) -> Option<PathBuf> {
    let mut root_raw = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(HKEY_LOCAL_MACHINE, root_subkey, Some(0), KEY_READ, &mut root_raw)
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let _root_guard = RegKeyGuard(root_raw);

    let mut name_buf = [0u16; 256];
    let mut index: u32 = 0;

    loop {
        let mut name_len = name_buf.len() as u32;
        let enum_status = unsafe {
            RegEnumKeyExW(
                root_raw,
                index,
                Some(PWSTR(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                None,
                None,
            )
        };
        if enum_status != ERROR_SUCCESS {
            break;
        }
        index += 1;

        let mut sub_raw = HKEY::default();
        let open_status = unsafe {
            RegOpenKeyExW(
                root_raw,
                PCWSTR(name_buf.as_ptr()),
                Some(0),
                KEY_READ,
                &mut sub_raw,
            )
        };
        if open_status != ERROR_SUCCESS {
            continue;
        }
        let _sub_guard = RegKeyGuard(sub_raw);

        if let Some(display_name) = read_reg_string(sub_raw, w!("DisplayName")) {
            if display_name.to_ascii_lowercase().contains("xhaptics engine") {
                if let Some(install_loc) = read_reg_string(sub_raw, w!("InstallLocation")) {
                    let games_dir = PathBuf::from(install_loc.trim())
                        .join("config")
                        .join("games");
                    if games_dir.is_dir() {
                        return Some(games_dir);
                    }
                }
            }
        }
    }

    None
}

/// Locates `<xHapticsEngine>\config\games` dynamically via service registry, uninstall keys, or defaults.
pub fn find_games_config_dir() -> Option<PathBuf> {
    if let Some(dir) = find_games_dir_via_service() {
        return Some(dir);
    }

    if let Some(dir) = find_games_dir_via_uninstall_root(w!(
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall"
    )) {
        return Some(dir);
    }

    if let Some(dir) = find_games_dir_via_uninstall_root(w!(
        "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall"
    )) {
        return Some(dir);
    }

    if let Some(pf) = std::env::var_os("ProgramFiles") {
        let candidate = PathBuf::from(pf)
            .join("Flydigi")
            .join("xHapticsEngine")
            .join("config")
            .join("games");
        if candidate.is_dir() {
            return Some(candidate);
        }
    }

    let fallback = PathBuf::from(r"C:\Program Files\Flydigi\xHapticsEngine\config\games");
    fallback.is_dir().then_some(fallback)
}

fn extract_json_number(json: &str, key: &str) -> Option<f64> {
    let needle = format!("\"{key}\"");
    let start = json.find(&needle)? + needle.len();
    let rest = json[start..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let end = rest
        .find(|c: char| !matches!(c, '0'..='9' | '.' | '-' | '+'))
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    rest[..end].parse::<f64>().ok()
}

/// Parses `gripGain` and `triggerGain` from an `xdshost.json` payload.
pub fn parse_config_json(content: &str) -> XdsConfig {
    let grip_pct = extract_json_number(content, "gripGain")
        .map(|v| snap_gain_pct((v * 100.0).round() as i32))
        .unwrap_or(GAIN_DEFAULT_PCT);
    let trigger_pct = extract_json_number(content, "triggerGain")
        .map(|v| snap_gain_pct((v * 100.0).round() as i32))
        .unwrap_or(GAIN_DEFAULT_PCT);
    XdsConfig {
        grip_pct,
        trigger_pct,
    }
}

/// Reads existing `xdshost.json` from `games_dir` without modifying anything.
pub fn read_config(games_dir: &Path) -> Option<XdsConfig> {
    let path = games_dir.join(CONFIG_FILE_NAME);
    let content = fs::read_to_string(path).ok()?;
    Some(parse_config_json(&content))
}

fn escape_json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

/// Builds a schemaVersion 4 `xdshost.json` matching Flydigi xHapticsEngine's format.
pub fn build_config_json(exe_name: &str, grip_pct: u32, trigger_pct: u32) -> String {
    let grip = format_gain(snap_gain_pct(grip_pct as i32));
    let trigger = format_gain(snap_gain_pct(trigger_pct as i32));
    let escaped_exe = escape_json_string(exe_name);

    format!(
        "{{\n  \"gameId\": \"xdshost\",\n  \"modeOptions\": {{\n    \"xds\": {{\n      \"gripGain\": {grip},\n      \"schemaVersion\": 1,\n      \"triggerGain\": {trigger},\n      \"triggerMode\": \"grip\"\n    }}\n  }},\n  \"name\": \"XDS Host\",\n  \"recognition\": {{\n    \"executables\": [\n      \"{escaped_exe}\"\n    ]\n  }},\n  \"schemaVersion\": 4,\n  \"selectedMode\": \"xds\"\n}}\n"
    )
}

/// Writes `xdshost.json` into `games_dir` using UTF-8 without BOM.
pub fn write_config(
    games_dir: &Path,
    exe_name: &str,
    grip_pct: u32,
    trigger_pct: u32,
) -> Result<(), ConfigError> {
    let path = games_dir.join(CONFIG_FILE_NAME);
    let content = build_config_json(exe_name, grip_pct, trigger_pct);
    fs::write(path, content.as_bytes()).map_err(ConfigError::from)
}

/// Removes `xdshost.json` from `games_dir`. Returns `Ok(true)` if removed, `Ok(false)` if absent.
pub fn remove_config(games_dir: &Path) -> Result<bool, ConfigError> {
    let path = games_dir.join(CONFIG_FILE_NAME);
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(err) => Err(ConfigError::from(err)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_gain_clamps_and_steps_by_five() {
        assert_eq!(snap_gain_pct(0), 10);
        assert_eq!(snap_gain_pct(12), 10);
        assert_eq!(snap_gain_pct(13), 15);
        assert_eq!(snap_gain_pct(100), 100);
        assert_eq!(snap_gain_pct(124), 125);
        assert_eq!(snap_gain_pct(250), 200);
    }

    #[test]
    fn format_gain_outputs_clean_numbers() {
        assert_eq!(format_gain(10), "0.1");
        assert_eq!(format_gain(100), "1");
        assert_eq!(format_gain(105), "1.05");
        assert_eq!(format_gain(125), "1.25");
        assert_eq!(format_gain(150), "1.5");
        assert_eq!(format_gain(200), "2");
    }

    #[test]
    fn parses_service_image_path() {
        let quoted = r#""C:\Program Files\Flydigi\xHapticsEngine\XDualSense\xds-broker.exe" --service"#;
        assert_eq!(
            parse_image_path_to_games_dir(quoted),
            Some(PathBuf::from(
                r"C:\Program Files\Flydigi\xHapticsEngine\config\games"
            ))
        );

        let unquoted = r"D:\Apps\Flydigi\xHapticsEngine\XDualSense\xds-broker.exe --service";
        assert_eq!(
            parse_image_path_to_games_dir(unquoted),
            Some(PathBuf::from(
                r"D:\Apps\Flydigi\xHapticsEngine\config\games"
            ))
        );
    }

    #[test]
    fn config_json_round_trips_gains_and_escapes_exe() {
        let json = build_config_json("XdsHost.exe", 125, 85);
        assert!(json.contains("\"schemaVersion\": 4"));
        assert!(json.contains("\"selectedMode\": \"xds\""));
        assert!(json.contains("\"XdsHost.exe\""));
        assert!(json.contains("\"gripGain\": 1.25"));
        assert!(json.contains("\"triggerGain\": 0.85"));

        let parsed = parse_config_json(&json);
        assert_eq!(
            parsed,
            XdsConfig {
                grip_pct: 125,
                trigger_pct: 85,
            }
        );

        let escaped = build_config_json("a\"b\\c.exe", 200, 10);
        assert!(escaped.contains("\"a\\\"b\\\\c.exe\""));
    }
}
