use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilter, HWND_BROADCAST, MSGFLT_ADD, PostMessageW, RegisterWindowMessageW,
};
use windows::core::HSTRING;

use crate::constants;

pub struct SingleInstanceGuard {
    mutex: Option<HANDLE>,
    mutex_message: u32,
    is_single: bool,
}

impl SingleInstanceGuard {
    pub fn acquire() -> Self {
        let guid = std::env::var("FUCKCALIBRI_INSTANCE_ID")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| constants::SINGLE_INSTANCE_GUID.to_string());
        let mutex_name = format!("Global\\{guid}");

        let guid_wide = HSTRING::from(guid);
        let mutex_wide = HSTRING::from(mutex_name);

        let mutex_message = unsafe { RegisterWindowMessageW(&guid_wide) };
        if mutex_message > 0 {
            unsafe {
                let _ = ChangeWindowMessageFilter(mutex_message, MSGFLT_ADD);
            }
        }

        let mutex_res = unsafe { CreateMutexW(None, true, &mutex_wide) };
        match mutex_res {
            Ok(handle) => {
                let last_err = unsafe { GetLastError() };
                let is_single = last_err != ERROR_ALREADY_EXISTS;
                Self {
                    mutex: Some(handle),
                    mutex_message,
                    is_single,
                }
            }
            Err(_) => Self {
                mutex: None,
                mutex_message,
                is_single: false,
            },
        }
    }

    pub fn is_single_instance(&self) -> bool {
        self.is_single
    }

    pub fn is_mutex_message(&self, msg: u32) -> bool {
        self.mutex_message > 0 && msg == self.mutex_message
    }

    pub fn notify(&self) {
        if self.mutex_message > 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND_BROADCAST), self.mutex_message, WPARAM(0), LPARAM(0));
            }
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if let Some(handle) = self.mutex.take() {
            unsafe {
                if self.is_single {
                    let _ = ReleaseMutex(handle);
                }
                let _ = CloseHandle(handle);
            }
        }
    }
}
