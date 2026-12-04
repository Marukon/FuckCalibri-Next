use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_BAD_LENGTH, GetLastError, HANDLE, HWND, LPARAM,
    STILL_ACTIVE, WPARAM,
};
use windows::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, PROCESSENTRY32W,
    Process32FirstW, Process32NextW, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, IsWow64Process, OpenProcess, PROCESS_QUERY_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
    QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, HSHELL_WINDOWACTIVATED, HSHELL_WINDOWCREATED,
    HSHELL_WINDOWDESTROYED, PostMessageW,
};
use windows::core::PWSTR;

use crate::constants;
use crate::models::{PatchStateInfo, PatchStatus};

const HSHELL_RUDEAPPACTIVATED: i32 = 0x8004;

struct HandleGuard(HANDLE);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub fn scan_module_buffer(buffer: &[u8]) -> (Vec<usize>, usize) {
    let mut unpatched_offsets = Vec::new();
    let mut already_patched_count = 0usize;

    let limit = buffer.len().saturating_sub(5);
    for i in 0..limit {
        let b = buffer[i];
        if b == constants::OPCODE_MOV_ECX || b == constants::OPCODE_PUSH {
            let val32 = i32::from_le_bytes([buffer[i + 1], buffer[i + 2], buffer[i + 3], buffer[i + 4]]);
            if val32 == constants::UNPATCHED_VAL1
                || (val32 == constants::UNPATCHED_VAL2 && buffer[i + 5] == constants::OPCODE_JMP_REL)
            {
                unpatched_offsets.push(i);
            } else if val32 == constants::PATCHED_VAL1
                || (val32 == constants::PATCHED_VAL2 && buffer[i + 5] == constants::OPCODE_JMP_REL)
            {
                already_patched_count += 1;
            }
        }
    }

    (unpatched_offsets, already_patched_count)
}

pub fn apply_patch_byte(buffer: &mut [u8], offset: usize) -> [u8; 6] {
    buffer[offset + 1] &= 0xfd;
    [
        buffer[offset],
        buffer[offset + 1],
        buffer[offset + 2],
        buffer[offset + 3],
        buffer[offset + 4],
        buffer[offset + 5],
    ]
}

fn wide_z_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

pub fn find_onenote_pids() -> Vec<u32> {
    let mut pids = Vec::new();
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return pids;
    };
    let _guard = HandleGuard(snap);

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
        loop {
            let exe = wide_z_to_string(&entry.szExeFile);
            if exe.eq_ignore_ascii_case(constants::TARGET_PROCESS_EXE) {
                pids.push(entry.th32ProcessID);
            }
            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }

    pids
}

pub fn is_pid_onenote(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    if let Ok(handle) = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        let _guard = HandleGuard(handle);
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        if unsafe {
            QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
        }
        .is_ok()
        {
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            if let Some(name) = full.rsplit(['\\', '/']).next() {
                return name.eq_ignore_ascii_case(constants::TARGET_PROCESS_EXE);
            }
        }
    }
    find_onenote_pids().contains(&pid)
}

pub fn is_process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return false;
    };
    let _guard = HandleGuard(handle);
    let mut exit_code: u32 = 0;
    if unsafe { GetExitCodeProcess(handle, &mut exit_code) }.is_ok() {
        exit_code == STILL_ACTIVE.0 as u32
    } else {
        false
    }
}

fn is_process_terminating_or_exited(pid: u32) -> bool {
    if !is_process_alive(pid) {
        return true;
    }
    thread::sleep(Duration::from_millis(50));
    if !is_process_alive(pid) {
        return true;
    }
    !find_onenote_pids().contains(&pid)
}

fn detect_is_64bit(handle: HANDLE) -> bool {
    let mut is_wow64 = windows::core::BOOL(0);
    if unsafe { IsWow64Process(handle, &mut is_wow64) }.is_ok() {
        !is_wow64.as_bool()
    } else {
        true
    }
}

fn find_target_module(pid: u32) -> Result<Option<(String, usize, usize)>, u32> {
    let mut snap_res = Err(0u32);
    for _ in 0..5 {
        match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid) } {
            Ok(snap) => {
                snap_res = Ok(snap);
                break;
            }
            Err(_) => {
                let err = unsafe { GetLastError() }.0;
                if err == ERROR_BAD_LENGTH.0 {
                    thread::sleep(Duration::from_millis(10));
                    continue;
                }
                snap_res = Err(err);
                break;
            }
        }
    }

    let snap = snap_res?;
    let _guard = HandleGuard(snap);

    let mut me = MODULEENTRY32W {
        dwSize: std::mem::size_of::<MODULEENTRY32W>() as u32,
        ..Default::default()
    };

    if unsafe { Module32FirstW(snap, &mut me) }.is_ok() {
        loop {
            let mod_name = wide_z_to_string(&me.szModule);
            if constants::TARGET_MODULE_NAMES
                .iter()
                .any(|target| mod_name.eq_ignore_ascii_case(target))
            {
                return Ok(Some((
                    mod_name,
                    me.modBaseAddr as usize,
                    me.modBaseSize as usize,
                )));
            }
            if unsafe { Module32NextW(snap, &mut me) }.is_err() {
                break;
            }
        }
    }

    Ok(None)
}

struct SharedState {
    current_state: PatchStateInfo,
    last_patched_pid: u32,
    pending_force_rescan: bool,
    state_revision: u64,
    stopped: bool,
}

pub struct PatcherController {
    shared: Arc<(Mutex<SharedState>, Condvar)>,
    ui_hwnd: Arc<AtomicIsize>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl PatcherController {
    pub fn new() -> Arc<Self> {
        let controller = Arc::new(Self {
            shared: Arc::new((
                Mutex::new(SharedState {
                    current_state: PatchStateInfo::default(),
                    last_patched_pid: 0,
                    pending_force_rescan: false,
                    state_revision: 0,
                    stopped: false,
                }),
                Condvar::new(),
            )),
            ui_hwnd: Arc::new(AtomicIsize::new(0)),
            worker: Mutex::new(None),
        });

        let cloned = Arc::clone(&controller);
        let handle = thread::Builder::new()
            .name("patcher-worker".to_string())
            .spawn(move || cloned.worker_loop())
            .expect("failed to spawn patcher worker thread");
        *controller.worker.lock().unwrap() = Some(handle);

        controller
    }

    pub fn set_ui_hwnd(&self, hwnd: HWND) {
        self.ui_hwnd.store(hwnd.0 as isize, Ordering::Release);
    }

    pub fn current_state(&self) -> PatchStateInfo {
        self.shared.0.lock().unwrap().current_state.clone()
    }

    pub fn trigger_rescan(&self) {
        let (lock, cvar) = &*self.shared;
        let mut guard = lock.lock().unwrap();
        guard.pending_force_rescan = true;
        cvar.notify_all();
    }

    pub fn notify_window_changed(&self, event_type: usize, target_hwnd: HWND) {
        let evt = event_type as i32;
        if evt == HSHELL_WINDOWCREATED as i32
            || evt == HSHELL_WINDOWACTIVATED as i32
            || evt == HSHELL_RUDEAPPACTIVATED
        {
            if !target_hwnd.is_invalid() {
                let mut pid: u32 = 0;
                unsafe {
                    GetWindowThreadProcessId(target_hwnd, Some(&mut pid));
                }
                if pid > 0 {
                    {
                        let guard = self.shared.0.lock().unwrap();
                        if pid == guard.last_patched_pid
                            && guard.current_state.status == PatchStatus::Patched
                        {
                            return;
                        }
                    }
                    if is_pid_onenote(pid) {
                        self.trigger_rescan();
                    }
                }
            }
        } else if evt == HSHELL_WINDOWDESTROYED as i32 {
            let is_patched = {
                let guard = self.shared.0.lock().unwrap();
                guard.current_state.status == PatchStatus::Patched
            };
            if is_patched {
                if find_onenote_pids().is_empty() {
                    self.trigger_rescan();
                } else {
                    let shared = Arc::clone(&self.shared);
                    thread::spawn(move || {
                        thread::sleep(Duration::from_millis(300));
                        if find_onenote_pids().is_empty() {
                            let (lock, cvar) = &*shared;
                            let mut guard = lock.lock().unwrap();
                            if !guard.stopped {
                                guard.pending_force_rescan = true;
                                cvar.notify_all();
                            }
                        }
                    });
                }
            }
        }
    }

    pub fn stop(&self) {
        {
            let (lock, cvar) = &*self.shared;
            let mut guard = lock.lock().unwrap();
            guard.stopped = true;
            cvar.notify_all();
        }
        if let Some(handle) = self.worker.lock().unwrap().take() {
            let _ = handle.join();
        }
    }

    fn post_state(&self, state: PatchStateInfo, last_patched_pid: Option<u32>) {
        {
            let mut guard = self.shared.0.lock().unwrap();
            if let Some(pid) = last_patched_pid {
                guard.last_patched_pid = pid;
            }
            guard.current_state = state;
            guard.state_revision = guard.state_revision.wrapping_add(1);
        }
        let raw_hwnd = self.ui_hwnd.load(Ordering::Acquire);
        if raw_hwnd != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(raw_hwnd as *mut c_void)),
                    constants::WM_APP_PATCH_STATE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }

    fn worker_loop(&self) {
        let mut force = false;
        let mut waiting_retries = 0u32;
        loop {
            self.scan_and_patch(force);

            let (lock, cvar) = &*self.shared;
            let mut guard = lock.lock().unwrap();
            if guard.stopped {
                break;
            }
            if guard.pending_force_rescan {
                guard.pending_force_rescan = false;
                waiting_retries = 0;
                force = true;
                continue;
            }

            if guard.current_state.status == PatchStatus::WaitingModule && waiting_retries < 10 {
                waiting_retries += 1;
                let (after, _) = cvar.wait_timeout(guard, Duration::from_millis(300)).unwrap();
                guard = after;
            } else {
                waiting_retries = 0;
                guard = cvar.wait(guard).unwrap();
            }

            if guard.stopped {
                break;
            }
            force = guard.pending_force_rescan;
            guard.pending_force_rescan = false;
            if force {
                waiting_retries = 0;
            }
        }
    }

    fn scan_and_patch(&self, force_rescan: bool) {
        let pids = find_onenote_pids();
        if pids.is_empty() {
            self.post_state(
                PatchStateInfo {
                    status: PatchStatus::NotRunning,
                    process_name: constants::TARGET_PROCESS_NAME.to_string(),
                    message: "OneNote 未运行".to_string(),
                    ..Default::default()
                },
                Some(0),
            );
            return;
        }

        let pid = pids[0];
        if !force_rescan {
            let guard = self.shared.0.lock().unwrap();
            if guard.last_patched_pid == pid && guard.current_state.status == PatchStatus::Patched {
                return;
            }
        }

        let (module_name, module_base, module_size) = match find_target_module(pid) {
            Ok(Some(info)) => info,
            Ok(None) => {
                self.post_state(
                    PatchStateInfo {
                        status: PatchStatus::WaitingModule,
                        process_id: pid,
                        message: "已找到 OneNote 进程，正在等待 onmain.dll 加载...".to_string(),
                        ..Default::default()
                    },
                    None,
                );
                return;
            }
            Err(err) => {
                if err == ERROR_ACCESS_DENIED.0 && !is_process_terminating_or_exited(pid) {
                    self.post_state(
                        PatchStateInfo {
                            status: PatchStatus::AccessDenied,
                            process_id: pid,
                            message: "权限不足：无法访问 OneNote 进程内存，请尝试以管理员身份运行本程序。"
                                .to_string(),
                            ..Default::default()
                        },
                        None,
                    );
                } else if is_process_terminating_or_exited(pid) {
                    self.post_state(
                        PatchStateInfo {
                            status: PatchStatus::NotRunning,
                            process_name: constants::TARGET_PROCESS_NAME.to_string(),
                            message: "OneNote 未运行".to_string(),
                            ..Default::default()
                        },
                        Some(0),
                    );
                } else {
                    self.post_state(
                        PatchStateInfo {
                            status: PatchStatus::WaitingModule,
                            process_id: pid,
                            message: "OneNote 正在启动，等待核心模块载入...".to_string(),
                            ..Default::default()
                        },
                        None,
                    );
                }
                return;
            }
        };

        let Ok(process_handle) = (unsafe {
            OpenProcess(
                PROCESS_QUERY_INFORMATION
                    | PROCESS_VM_READ
                    | PROCESS_VM_WRITE
                    | PROCESS_VM_OPERATION,
                false,
                pid,
            )
        }) else {
            let err = unsafe { GetLastError() }.0;
            if is_process_terminating_or_exited(pid) {
                self.post_state(
                    PatchStateInfo {
                        status: PatchStatus::NotRunning,
                        process_name: constants::TARGET_PROCESS_NAME.to_string(),
                        message: "OneNote 未运行".to_string(),
                        ..Default::default()
                    },
                    Some(0),
                );
                return;
            }

            let access_denied = err == ERROR_ACCESS_DENIED.0;
            self.post_state(
                PatchStateInfo {
                    status: if access_denied {
                        PatchStatus::AccessDenied
                    } else {
                        PatchStatus::Error
                    },
                    process_id: pid,
                    module_name: Some(module_name),
                    message: if access_denied {
                        "权限不足：无法访问 OneNote 进程内存，请尝试以管理员身份运行本程序。"
                            .to_string()
                    } else {
                        format!("打开 OneNote 进程失败 (Win32Error: {err})。")
                    },
                    ..Default::default()
                },
                None,
            );
            return;
        };
        let _handle_guard = HandleGuard(process_handle);
        let is_64bit = detect_is_64bit(process_handle);

        let mut buffer = vec![0u8; module_size];
        let mut bytes_read: usize = 0;
        let read_res = unsafe {
            ReadProcessMemory(
                process_handle,
                module_base as *const c_void,
                buffer.as_mut_ptr().cast::<c_void>(),
                module_size,
                Some(&mut bytes_read),
            )
        };

        if read_res.is_err() || bytes_read == 0 {
            let err = unsafe { GetLastError() }.0;
            if is_process_terminating_or_exited(pid) {
                self.post_state(
                    PatchStateInfo {
                        status: PatchStatus::NotRunning,
                        process_name: constants::TARGET_PROCESS_NAME.to_string(),
                        message: "OneNote 未运行".to_string(),
                        ..Default::default()
                    },
                    Some(0),
                );
                return;
            }

            self.post_state(
                PatchStateInfo {
                    status: PatchStatus::Error,
                    process_id: pid,
                    is_64bit,
                    module_name: Some(module_name),
                    message: format!("读取 OneNote 内存失败 (Win32Error: {err})。"),
                    ..Default::default()
                },
                None,
            );
            return;
        }

        let (unpatched_offsets, already_patched_count) = scan_module_buffer(&buffer[..bytes_read]);

        if !unpatched_offsets.is_empty() {
            let mut newly_patched = 0usize;
            for &offset in &unpatched_offsets {
                let patch_chunk = apply_patch_byte(&mut buffer, offset);
                let mut bytes_written: usize = 0;
                let write_ok = unsafe {
                    WriteProcessMemory(
                        process_handle,
                        (module_base + offset) as *const c_void,
                        patch_chunk.as_ptr().cast::<c_void>(),
                        patch_chunk.len(),
                        Some(&mut bytes_written),
                    )
                };
                if write_ok.is_ok() {
                    newly_patched += 1;
                }
            }

            let total_effective = already_patched_count + newly_patched;
            if total_effective > 0 {
                self.post_state(
                    PatchStateInfo {
                        status: PatchStatus::Patched,
                        process_id: pid,
                        is_64bit,
                        process_name: constants::TARGET_PROCESS_NAME.to_string(),
                        module_name: Some(module_name),
                        module_base,
                        module_size,
                        patched_count: total_effective,
                        unpatched_count: unpatched_offsets.len().saturating_sub(newly_patched),
                        newly_patched_count: newly_patched,
                        message: format!("已覆盖内存区域，成功保护 {total_effective} 处特征点。"),
                    },
                    Some(pid),
                );
            } else {
                self.post_state(
                    PatchStateInfo {
                        status: PatchStatus::Error,
                        process_id: pid,
                        is_64bit,
                        process_name: constants::TARGET_PROCESS_NAME.to_string(),
                        module_name: Some(module_name),
                        module_base,
                        module_size,
                        unpatched_count: unpatched_offsets.len(),
                        message: "检测到特征码但写入补丁失败，请检查权限设置。".to_string(),
                        ..Default::default()
                    },
                    None,
                );
            }
        } else if already_patched_count > 0 {
            self.post_state(
                PatchStateInfo {
                    status: PatchStatus::Patched,
                    process_id: pid,
                    is_64bit,
                    process_name: constants::TARGET_PROCESS_NAME.to_string(),
                    module_name: Some(module_name),
                    module_base,
                    module_size,
                    patched_count: already_patched_count,
                    message: format!(
                        "已生效（检测到 {already_patched_count} 处特征码已处于保护状态，已成功拦截 Calibri）。"
                    ),
                    ..Default::default()
                },
                Some(pid),
            );
        } else if is_process_terminating_or_exited(pid) {
            self.post_state(
                PatchStateInfo {
                    status: PatchStatus::NotRunning,
                    process_name: constants::TARGET_PROCESS_NAME.to_string(),
                    message: "OneNote 未运行".to_string(),
                    ..Default::default()
                },
                Some(0),
            );
        } else {
            self.post_state(
                PatchStateInfo {
                    status: PatchStatus::Unsupported,
                    process_id: pid,
                    is_64bit,
                    process_name: constants::TARGET_PROCESS_NAME.to_string(),
                    module_name: Some(module_name),
                    module_base,
                    module_size,
                    message: "未匹配到特征码（未生效，当前 OneNote 版本可能不受支持或特征码已变更）。"
                        .to_string(),
                    ..Default::default()
                },
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_detects_unpatched_and_patched_variants() {
        let mut buf = vec![0x90u8; 64];

        // mov ecx, 0x302 (offset 2)
        buf[2] = 0xb9;
        buf[3..7].copy_from_slice(&0x302i32.to_le_bytes());

        // push 0x103 followed by jmp rel32 (offset 12)
        buf[12] = 0x68;
        buf[13..17].copy_from_slice(&0x103i32.to_le_bytes());
        buf[17] = 0xe9;

        // push 0x103 NOT followed by 0xe9 (offset 24) -> should NOT match
        buf[24] = 0x68;
        buf[25..29].copy_from_slice(&0x103i32.to_le_bytes());
        buf[29] = 0x90;

        // already patched mov ecx, 0x300 (offset 34)
        buf[34] = 0xb9;
        buf[35..39].copy_from_slice(&0x300i32.to_le_bytes());

        // already patched push 0x101 + jmp (offset 44)
        buf[44] = 0x68;
        buf[45..49].copy_from_slice(&0x101i32.to_le_bytes());
        buf[49] = 0xe9;

        let (unpatched, patched) = scan_module_buffer(&buf);
        assert_eq!(unpatched, vec![2, 12]);
        assert_eq!(patched, 2);

        let chunk1 = apply_patch_byte(&mut buf, 2);
        assert_eq!(chunk1[0], 0xb9);
        assert_eq!(i32::from_le_bytes([chunk1[1], chunk1[2], chunk1[3], chunk1[4]]), 0x300);

        let chunk2 = apply_patch_byte(&mut buf, 12);
        assert_eq!(chunk2[0], 0x68);
        assert_eq!(i32::from_le_bytes([chunk2[1], chunk2[2], chunk2[3], chunk2[4]]), 0x101);
        assert_eq!(chunk2[5], 0xe9);

        let (unpatched_after, patched_after) = scan_module_buffer(&buf);
        assert!(unpatched_after.is_empty());
        assert_eq!(patched_after, 4);
    }

    #[test]
    fn scan_handles_short_buffers_safely() {
        assert_eq!(scan_module_buffer(&[]), (vec![], 0));
        assert_eq!(scan_module_buffer(&[0xb9, 0x02, 0x03, 0x00, 0x00]), (vec![], 0));
    }
}
