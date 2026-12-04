use windows::Win32::UI::WindowsAndMessaging::WM_APP;

pub const APP_NAME: &str = "FuckCalibri.net";
pub const FOOTER_APP_NAME: &str = "FuckCalibri";
pub const APP_VERSION: &str = "3.0";

pub const SINGLE_INSTANCE_GUID: &str = "FuckCalibri_WPF_Net10_AppInstance_Guid_2026";

pub const ARG_SILENT: &str = "/silent";
pub const ARG_SHOW: &str = "/show";

pub const TARGET_PROCESS_EXE: &str = "ONENOTE.EXE";
pub const TARGET_PROCESS_NAME: &str = "ONENOTE";
pub const TARGET_MODULE_NAMES: [&str; 2] = ["onmain.dll", "onmainw32.dll"];

pub const OPCODE_MOV_ECX: u8 = 0xb9;
pub const OPCODE_PUSH: u8 = 0x68;
pub const OPCODE_JMP_REL: u8 = 0xe9;

pub const UNPATCHED_VAL1: i32 = 0x302;
pub const UNPATCHED_VAL2: i32 = 0x103;
pub const PATCHED_VAL1: i32 = 0x300;
pub const PATCHED_VAL2: i32 = 0x101;

pub const ICON_APP: u16 = 1;
pub const ICON_GRAY: u16 = 101;
pub const ICON_GREEN: u16 = 102;
pub const ICON_BLUE: u16 = 103;

pub const WM_APP_TRAY: u32 = WM_APP + 1;
pub const WM_APP_PATCH_STATE: u32 = WM_APP + 2;
