use crate::constants;

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchStatus {
    NotRunning,
    WaitingModule,
    Patching,
    Patched,
    Unsupported,
    AccessDenied,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayColor {
    Gray,
    Green,
    Blue,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct PatchStateInfo {
    pub status: PatchStatus,
    pub process_id: u32,
    pub is_64bit: bool,
    pub process_name: String,
    pub module_name: Option<String>,
    pub module_base: usize,
    pub module_size: usize,
    pub patched_count: usize,
    pub unpatched_count: usize,
    pub newly_patched_count: usize,
    pub message: String,
}

impl Default for PatchStateInfo {
    fn default() -> Self {
        Self {
            status: PatchStatus::NotRunning,
            process_id: 0,
            is_64bit: true,
            process_name: constants::TARGET_PROCESS_NAME.to_string(),
            module_name: None,
            module_base: 0,
            module_size: 0,
            patched_count: 0,
            unpatched_count: 0,
            newly_patched_count: 0,
            message: "等待 OneNote 启动...".to_string(),
        }
    }
}
