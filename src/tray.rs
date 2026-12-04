use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, GetSystemMetrics, HICON,
    IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
    PostMessageW, SM_CXSMICON, SM_CYSMICON, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_NULL,
};
use windows::core::{HSTRING, PCWSTR};

use crate::constants;
use crate::models::TrayColor;

const TRAY_UID: u32 = 1;

const IDM_SHOW: u32 = 1001;
const IDM_LAUNCH_ONENOTE: u32 = 1002;
const IDM_RESCAN: u32 = 1003;
const IDM_AUTO_START: u32 = 1004;
const IDM_EXIT: u32 = 1005;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ShowMainWindow,
    LaunchOneNote,
    Rescan,
    ToggleAutoStart,
    Exit,
}

pub struct TrayManager {
    hwnd: HWND,
    is_created: bool,
    current_color: TrayColor,
    current_tooltip: String,
    icon_gray: HICON,
    icon_green: HICON,
    icon_blue: HICON,
}

fn load_small_icon(hinstance: HINSTANCE, id: u16) -> HICON {
    let cx = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let cy = unsafe { GetSystemMetrics(SM_CYSMICON) }.max(16);
    let res = unsafe {
        LoadImageW(
            Some(hinstance),
            PCWSTR(id as usize as *const u16),
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR,
        )
    };
    match res {
        Ok(handle) => HICON(handle.0),
        Err(_) => HICON::default(),
    }
}

fn copy_tip(dst: &mut [u16; 128], text: &str) {
    dst.fill(0);
    for (i, ch) in text.encode_utf16().take(127).enumerate() {
        dst[i] = ch;
    }
}

impl TrayManager {
    pub fn new(hwnd: HWND, hinstance: HINSTANCE) -> Self {
        Self {
            hwnd,
            is_created: false,
            current_color: TrayColor::Gray,
            current_tooltip: format!("{} - OneNote Calibri 拦截工具", constants::APP_NAME),
            icon_gray: load_small_icon(hinstance, constants::ICON_GRAY),
            icon_green: load_small_icon(hinstance, constants::ICON_GREEN),
            icon_blue: load_small_icon(hinstance, constants::ICON_BLUE),
        }
    }

    pub fn is_created(&self) -> bool {
        self.is_created
    }

    fn icon_for(&self, color: TrayColor) -> HICON {
        match color {
            TrayColor::Gray => self.icon_gray,
            TrayColor::Green => self.icon_green,
            TrayColor::Blue => self.icon_blue,
        }
    }

    fn build_nid(&self) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_UID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: constants::WM_APP_TRAY,
            hIcon: self.icon_for(self.current_color),
            ..Default::default()
        };
        copy_tip(&mut nid.szTip, &self.current_tooltip);
        nid
    }

    pub fn ensure_created(&mut self) -> bool {
        if self.is_created {
            return true;
        }
        let nid = self.build_nid();
        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool();
        if ok {
            self.is_created = true;
        }
        ok
    }

    pub fn on_taskbar_created(&mut self) {
        self.is_created = false;
        let _ = self.ensure_created();
    }

    pub fn update(&mut self, color: TrayColor, tooltip: &str) {
        let changed = self.current_color != color || self.current_tooltip != tooltip;
        self.current_color = color;
        self.current_tooltip = tooltip.to_string();

        if !self.is_created {
            let _ = self.ensure_created();
            return;
        }

        if changed {
            let nid = self.build_nid();
            if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) }.as_bool() {
                self.is_created = false;
                let _ = self.ensure_created();
            }
        }
    }

    pub fn show_context_menu(&self, auto_start_enabled: bool) -> Option<TrayCommand> {
        let Ok(hmenu) = (unsafe { CreatePopupMenu() }) else {
            return None;
        };

        let items = [
            (MF_STRING, IDM_SHOW as usize, Some("显示主界面")),
            (MF_STRING, IDM_LAUNCH_ONENOTE as usize, Some("启动 / 唤醒 OneNote")),
            (MF_STRING, IDM_RESCAN as usize, Some("重新检测补丁")),
            (MF_SEPARATOR, 0, None),
            (
                if auto_start_enabled {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING | MF_UNCHECKED
                },
                IDM_AUTO_START as usize,
                Some("开机自启动"),
            ),
            (MF_SEPARATOR, 0, None),
            (MF_STRING, IDM_EXIT as usize, Some("退出程序")),
        ];

        for (flags, id, label) in items {
            if let Some(text) = label {
                let w = HSTRING::from(text);
                unsafe {
                    let _ = AppendMenuW(hmenu, flags, id, &w);
                }
            } else {
                unsafe {
                    let _ = AppendMenuW(hmenu, flags, id, PCWSTR::null());
                }
            }
        }

        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
        }

        let cmd_id = unsafe {
            TrackPopupMenuEx(
                hmenu,
                (TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_LEFTALIGN | TPM_RETURNCMD).0,
                pt.x,
                pt.y,
                self.hwnd,
                None,
            )
        };

        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(hmenu);
        }

        match cmd_id.0 as u32 {
            IDM_SHOW => Some(TrayCommand::ShowMainWindow),
            IDM_LAUNCH_ONENOTE => Some(TrayCommand::LaunchOneNote),
            IDM_RESCAN => Some(TrayCommand::Rescan),
            IDM_AUTO_START => Some(TrayCommand::ToggleAutoStart),
            IDM_EXIT => Some(TrayCommand::Exit),
            _ => None,
        }
    }

    pub fn remove(&mut self) {
        if self.is_created {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_UID,
                ..Default::default()
            };
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.is_created = false;
        }
    }
}

impl Drop for TrayManager {
    fn drop(&mut self) {
        self.remove();
        for icon in [self.icon_gray, self.icon_green, self.icon_blue] {
            if !icon.is_invalid() {
                unsafe {
                    let _ = DestroyIcon(icon);
                }
            }
        }
    }
}
