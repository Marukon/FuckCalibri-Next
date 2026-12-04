use std::path::PathBuf;
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
    RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible, SW_RESTORE,
    SW_SHOWNORMAL, SetForegroundWindow, ShowWindowAsync,
};
use windows::core::{BOOL, HSTRING, PCWSTR};

use crate::patcher::find_onenote_pids;

const COMMON_PATHS: [&str; 6] = [
    r"C:\Program Files\Microsoft Office\root\Office16\ONENOTE.EXE",
    r"C:\Program Files (x86)\Microsoft Office\root\Office16\ONENOTE.EXE",
    r"C:\Program Files\Microsoft Office\Office16\ONENOTE.EXE",
    r"C:\Program Files (x86)\Microsoft Office\Office16\ONENOTE.EXE",
    r"C:\Program Files\Microsoft Office\Office15\ONENOTE.EXE",
    r"C:\Program Files (x86)\Microsoft Office\Office15\ONENOTE.EXE",
];

fn read_app_path_from_hive(root: HKEY) -> Option<String> {
    let subkey = HSTRING::from(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\onenote.exe");
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(root, &subkey, Some(0), KEY_READ, &mut hkey) } != ERROR_SUCCESS {
        return None;
    }

    let mut val_type = REG_VALUE_TYPE::default();
    let mut size: u32 = 0;
    let first = unsafe { RegQueryValueExW(hkey, PCWSTR::null(), None, Some(&mut val_type), None, Some(&mut size)) };
    if first != ERROR_SUCCESS || size < 2 || val_type != REG_SZ {
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        return None;
    }

    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let second = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR::null(),
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr().cast::<u8>()),
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if second != ERROR_SUCCESS {
        return None;
    }

    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let raw = String::from_utf16_lossy(&buf[..len]).trim().trim_matches('"').to_string();
    if raw.is_empty() { None } else { Some(raw) }
}

pub fn find_onenote_executable_path() -> Option<PathBuf> {
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        if let Some(val) = read_app_path_from_hive(root) {
            let p = PathBuf::from(&val);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    for path_str in COMMON_PATHS {
        let p = PathBuf::from(path_str);
        if p.is_file() {
            return Some(p);
        }
    }

    None
}

struct FindMainWindowCtx {
    target_pid: u32,
    found_hwnd: Option<HWND>,
}

unsafe extern "system" fn enum_windows_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = unsafe { &mut *(lparam.0 as *mut FindMainWindowCtx) };
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid != ctx.target_pid {
        return BOOL(1);
    }
    let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
    let owner = unsafe { GetWindow(hwnd, GW_OWNER) }.ok();
    if visible && owner.is_none() {
        ctx.found_hwnd = Some(hwnd);
        return BOOL(0);
    }
    BOOL(1)
}

fn find_main_window_for_pid(pid: u32) -> Option<HWND> {
    let mut ctx = FindMainWindowCtx {
        target_pid: pid,
        found_hwnd: None,
    };
    unsafe {
        let _ = EnumWindows(Some(enum_windows_cb), LPARAM(&raw mut ctx as isize));
    }
    ctx.found_hwnd
}

pub fn launch_or_activate() -> (bool, String) {
    let pids = find_onenote_pids();
    if let Some(&pid) = pids.first() {
        if let Some(hwnd) = find_main_window_for_pid(pid) {
            unsafe {
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
            return (true, format!("OneNote (PID: {pid}) 已在运行，已唤醒至前台。"));
        }
        return (true, format!("OneNote (PID: {pid}) 正在运行中。"));
    }

    let verb = HSTRING::from("open");
    if let Some(exe_path) = find_onenote_executable_path() {
        let file_w = HSTRING::from(exe_path.as_os_str());
        let hinst = unsafe { ShellExecuteW(None, &verb, &file_w, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        if (hinst.0 as isize) > 32 {
            return (true, "已成功启动 OneNote。".to_string());
        }
        return (false, format!("启动 OneNote 失败 (ShellExecute: {})", hinst.0 as isize));
    }

    let proto = HSTRING::from("onenote:");
    let hinst = unsafe { ShellExecuteW(None, &verb, &proto, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    if (hinst.0 as isize) > 32 {
        (true, "已通过系统协议拉起 OneNote。".to_string())
    } else {
        (false, format!("启动 OneNote 失败 (ShellExecute: {})", hinst.0 as isize))
    }
}
