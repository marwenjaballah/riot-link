#[cfg(windows)]
use winreg::enums::*;
#[cfg(windows)]
use winreg::RegKey;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP_KEY_NAME: &str = "RiotLink";

/// Check if Riot Link is registered to start automatically with Windows.
pub fn is_autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey_with_flags(RUN_KEY, KEY_READ) {
            if let Ok(val) = key.get_value::<String, _>(APP_KEY_NAME) {
                return !val.trim().is_empty();
            }
        }
    }
    false
}

/// Check if the autostart entry is configured to start minimized.
pub fn is_autostart_minimized() -> bool {
    #[cfg(windows)]
    {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey_with_flags(RUN_KEY, KEY_READ) {
            if let Ok(val) = key.get_value::<String, _>(APP_KEY_NAME) {
                return val.contains("--minimized");
            }
        }
    }
    false
}

/// Register or unregister Riot Link from starting on Windows boot.
pub fn set_autostart(enabled: bool, minimized: bool) -> bool {
    #[cfg(windows)]
    {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE) {
            if enabled {
                if let Ok(exe) = std::env::current_exe() {
                    let flag = if minimized { " --minimized" } else { "" };
                    let cmd = format!("\"{}\"{}", exe.display(), flag);
                    return key.set_value(APP_KEY_NAME, &cmd).is_ok();
                }
                return false;
            } else {
                let _ = key.delete_value(APP_KEY_NAME);
                return true;
            }
        }
    }
    false
}
