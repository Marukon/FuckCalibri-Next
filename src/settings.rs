use std::env;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE,
    REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW,
};
use windows::core::HSTRING;

use crate::constants;

const REG_SUBKEY: &str = "Software\\FuckCalibri";
const KEY_MINIMIZE_TO_TRAY: &str = "MinimizeToTray";

const RUN_KEY_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const APP_RUN_NAME: &str = "FuckCalibri";

fn read_hkcu_dword(subkey: &str, name: &str) -> Option<u32> {
    let subkey_w = HSTRING::from(subkey);
    let name_w = HSTRING::from(name);
    let mut hkey = HKEY::default();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &subkey_w, Some(0), KEY_READ, &mut hkey) };
    if status != ERROR_SUCCESS {
        return None;
    }

    let mut val_type = REG_VALUE_TYPE::default();
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let q_status = unsafe {
        RegQueryValueExW(
            hkey,
            &name_w,
            None,
            Some(&mut val_type),
            Some((&mut data as *mut u32).cast::<u8>()),
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }

    if q_status == ERROR_SUCCESS && val_type == REG_DWORD && size == 4 {
        Some(data)
    } else {
        None
    }
}

fn write_hkcu_dword(subkey: &str, name: &str, value: u32) {
    let subkey_w = HSTRING::from(subkey);
    let name_w = HSTRING::from(name);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &subkey_w,
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if status != ERROR_SUCCESS {
        return;
    }

    let bytes = value.to_le_bytes();
    unsafe {
        let _ = RegSetValueExW(hkey, &name_w, Some(0), REG_DWORD, Some(&bytes));
        let _ = RegCloseKey(hkey);
    }
}

pub fn get_minimize_to_tray() -> bool {
    read_hkcu_dword(REG_SUBKEY, KEY_MINIMIZE_TO_TRAY)
        .map(|v| v != 0)
        .unwrap_or(true)
}

pub fn set_minimize_to_tray(enabled: bool) {
    write_hkcu_dword(REG_SUBKEY, KEY_MINIMIZE_TO_TRAY, u32::from(enabled));
}

pub fn is_auto_start_enabled() -> bool {
    let subkey_w = HSTRING::from(RUN_KEY_PATH);
    let name_w = HSTRING::from(APP_RUN_NAME);
    let mut hkey = HKEY::default();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &subkey_w, Some(0), KEY_READ, &mut hkey) };
    if status != ERROR_SUCCESS {
        return false;
    }

    let q_status = unsafe { RegQueryValueExW(hkey, &name_w, None, None, None, None) };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    q_status == ERROR_SUCCESS
}

pub fn set_auto_start(enable: bool) -> bool {
    let subkey_w = HSTRING::from(RUN_KEY_PATH);
    let name_w = HSTRING::from(APP_RUN_NAME);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &subkey_w,
            Some(0),
            KEY_READ | KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS {
        return false;
    }

    let result = if enable {
        if let Ok(exe_path) = env::current_exe() {
            let cmd = format!("\"{}\" {}", exe_path.display(), constants::ARG_SILENT);
            let mut wide: Vec<u16> = cmd.encode_utf16().collect();
            wide.push(0);
            let byte_slice = unsafe {
                std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2)
            };
            unsafe { RegSetValueExW(hkey, &name_w, Some(0), REG_SZ, Some(byte_slice)) == ERROR_SUCCESS }
        } else {
            false
        }
    } else {
        let exists = unsafe { RegQueryValueExW(hkey, &name_w, None, None, None, None) == ERROR_SUCCESS };
        if exists {
            unsafe { RegDeleteValueW(hkey, &name_w) == ERROR_SUCCESS }
        } else {
            true
        }
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }
    result
}
