pub mod layout;
pub mod renderer;

use std::ffi::c_void;
use std::sync::Arc;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, HDC, InvalidateRect, PAINTSTRUCT, ScreenToClient,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilter, CreateWindowExW, DefWindowProcW, DeregisterShellHookWindow,
    DestroyIcon, DispatchMessageW, GWLP_USERDATA, GetClientRect, GetMessageW, GetSystemMetrics,
    GetWindowLongPtrW, GetWindowRect, HCURSOR, HICON, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT,
    HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, HWND_NOTOPMOST,
    HWND_TOPMOST, IDC_ARROW, IDC_HAND, IMAGE_ICON, IsIconic, IsWindowVisible, IsZoomed, KillTimer,
    LR_DEFAULTCOLOR, LoadCursorW, LoadImageW, MB_ICONWARNING, MB_OK, MINMAXINFO, MSG,
    MSGFLT_ADD, MessageBoxW, NCCALCSIZE_PARAMS, PostQuitMessage, RegisterClassExW,
    RegisterShellHookWindow, RegisterWindowMessageW, SIZE_MINIMIZED, SM_CXFRAME, SM_CXPADDEDBORDER,
    SM_CXSCREEN, SM_CXSMICON, SM_CYFRAME, SM_CYSCREEN, SM_CYSMICON, SPI_GETWORKAREA, SW_HIDE,
    SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOOWNERZORDER,
    SWP_NOSIZE, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    SystemParametersInfoW, TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_CREATE,
    WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST,
    WM_NCPAINT, WM_PAINT, WM_PRINT, WM_PRINTCLIENT, WM_RBUTTONUP, WM_SETCURSOR, WM_SIZE, WM_TIMER,
    WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{HSTRING, PCWSTR};

use crate::constants;
use crate::launcher;
use crate::models::{PatchStateInfo, PatchStatus, TrayColor};
use crate::patcher::{PatcherController, is_process_alive};
use crate::settings;
use crate::single_instance::SingleInstanceGuard;
use crate::tray::{TrayCommand, TrayManager};
use crate::ui::layout::{
    ComputedLayout, DEFAULT_HEIGHT, DEFAULT_WIDTH, HitTarget, MIN_HEIGHT, MIN_WIDTH,
    TITLEBAR_HEIGHT, UiViewModel, compute_layout,
};
use crate::ui::renderer::{InteractionState, Renderer};

const TIMER_TRAY_RETRY: usize = 1;
const TIMER_MEMORY_REFRESH: usize = 2;

fn query_working_set_mb() -> f64 {
    let mut pmc = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) };
    if ok.is_ok() {
        pmc.WorkingSetSize as f64 / (1024.0 * 1024.0)
    } else {
        0.0
    }
}

fn load_icon_res(hinstance: HINSTANCE, id: u16, cx: i32, cy: i32) -> HICON {
    match unsafe {
        LoadImageW(
            Some(hinstance),
            PCWSTR(id as usize as *const u16),
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR,
        )
    } {
        Ok(h) => HICON(h.0),
        Err(_) => HICON::default(),
    }
}

struct WindowState {
    hwnd: HWND,
    dpi: f32,
    single_instance: SingleInstanceGuard,
    patcher: Arc<PatcherController>,
    tray: TrayManager,
    renderer: Renderer,
    vm: UiViewModel,
    ix: InteractionState,
    layout: Option<ComputedLayout>,
    pending_state: bool,
    is_explicit_exit: bool,
    tracking_mouse: bool,
    scrollbar_drag: Option<(f32, f32)>,
    tray_retry_count: u32,
    shell_hook_msg: u32,
    taskbar_created_msg: u32,
    last_alerted_failure_pid: u32,
    last_alerted_failure_status: PatchStatus,
}

impl WindowState {
    fn dip_to_px(&self, dip: f32) -> i32 {
        (dip * self.dpi / 96.0).round() as i32
    }

    fn px_to_dip(&self, px: i32) -> f32 {
        px as f32 * 96.0 / self.dpi
    }

    fn ensure_layout(&mut self) -> &ComputedLayout {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let w_dip = self.px_to_dip(rc.right - rc.left);
        let h_dip = self.px_to_dip(rc.bottom - rc.top);
        self.vm.is_maximized = unsafe { IsZoomed(self.hwnd).as_bool() };
        let layout = compute_layout(w_dip, h_dip, &self.vm, &self.renderer);
        self.ix.scroll_y = self.ix.scroll_y.clamp(0.0, layout.max_scroll);
        self.layout = Some(layout);
        self.layout.as_ref().unwrap()
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn bring_to_front(&mut self) {
        let was_visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        if !was_visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
            }
        } else if unsafe { IsIconic(self.hwnd).as_bool() } {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
            }
        }
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
            );
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_NOTOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
            );
        }

        if self.pending_state {
            self.vm.patch_state = self.patcher.current_state();
            self.pending_state = false;
        }
        self.vm.auto_start = settings::is_auto_start_enabled();
        self.vm.working_set_mb = query_working_set_mb();
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_MEMORY_REFRESH, 3000, None);
        }
        self.layout = None;
        self.invalidate();
    }

    fn hide_window(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_MEMORY_REFRESH);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.ix.hovered = HitTarget::None;
        self.ix.pressed = HitTarget::None;
        self.scrollbar_drag = None;
        self.renderer.drop_render_target();
    }

    fn on_patch_state_updated(&mut self) {
        let state = self.patcher.current_state();
        let (color, tooltip) = match state.status {
            PatchStatus::Patched => (
                TrayColor::Green,
                format!("FuckCalibri.net - 已生效 (保护 {} 处特征)", state.patched_count),
            ),
            PatchStatus::NotRunning => (
                TrayColor::Gray,
                "FuckCalibri.net - OneNote 未运行 (守候中)".to_string(),
            ),
            PatchStatus::WaitingModule | PatchStatus::Patching => (
                TrayColor::Gray,
                "FuckCalibri.net - 正在等待 OneNote 核心模块加载...".to_string(),
            ),
            PatchStatus::Unsupported => (
                TrayColor::Blue,
                "FuckCalibri.net - 未匹配到特征码 (未生效)".to_string(),
            ),
            PatchStatus::AccessDenied | PatchStatus::Error => {
                (TrayColor::Blue, "FuckCalibri.net - 检测遇到错误".to_string())
            }
        };

        self.tray.update(color, &tooltip);
        self.vm.patch_state = state.clone();

        if unsafe { IsWindowVisible(self.hwnd).as_bool() } {
            self.vm.working_set_mb = query_working_set_mb();
            self.pending_state = false;
            self.layout = None;
            self.invalidate();
        } else {
            self.pending_state = true;
        }

        self.check_and_alert_failure(&state);
    }

    fn check_and_alert_failure(&mut self, state: &PatchStateInfo) {
        if state.status == PatchStatus::Patched {
            self.last_alerted_failure_pid = 0;
            self.last_alerted_failure_status = PatchStatus::NotRunning;
            return;
        }

        if matches!(
            state.status,
            PatchStatus::NotRunning | PatchStatus::WaitingModule | PatchStatus::Patching
        ) {
            return;
        }

        if state.process_id > 0
            && (state.process_id != self.last_alerted_failure_pid
                || state.status != self.last_alerted_failure_status)
        {
            if !is_process_alive(state.process_id) {
                return;
            }

            self.last_alerted_failure_pid = state.process_id;
            self.last_alerted_failure_status = state.status;

            let title = "FuckCalibri.net - 注入拦截失败提醒";
            let content = match state.status {
                PatchStatus::Unsupported => format!(
                    "【OneNote 字体拦截失败】\n\n\
                    已检测到 OneNote 正在运行 (PID: {})，但在其模块 ({}) 中未匹配到已知的 Calibri 回退特征码。\n\n\
                    可能原因：\n\
                    1. 当前使用的 OneNote 版本较新或为未适配的分支版本；\n\
                    2. 内部排版代码段发生变动，特征码发生偏移。\n\n\
                    当前未能成功注入拦截，输入时可能仍会出现字体跳回 Calibri 的现象。",
                    state.process_id,
                    state.module_name.as_deref().unwrap_or("onmain.dll")
                ),
                PatchStatus::AccessDenied => format!(
                    "【OneNote 内存访问权限不足】\n\n\
                    已检测到 OneNote 进程 (PID: {})，但本程序权限不足，无法访问其进程内存 (Access Denied)。\n\n\
                    建议解决方案：\n\
                    请尝试以“管理员身份运行” FuckCalibri.net。",
                    state.process_id
                ),
                _ => format!(
                    "【OneNote 注入拦截异常】\n\n\
                    目标进程：ONENOTE.EXE (PID: {})\n\
                    异常信息：{}\n\n\
                    请检查 OneNote 是否卡死或尝试重新检测。",
                    state.process_id, state.message
                ),
            };

            let title_w = HSTRING::from(title);
            let content_w = HSTRING::from(content);
            unsafe {
                let _ = MessageBoxW(Some(self.hwnd), &content_w, &title_w, MB_OK | MB_ICONWARNING);
            }
            self.bring_to_front();
        }
    }

    fn handle_click(&mut self, target: HitTarget) {
        match target {
            HitTarget::TitleMin => unsafe {
                let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
            },
            HitTarget::TitleMax => unsafe {
                if IsZoomed(self.hwnd).as_bool() {
                    let _ = ShowWindow(self.hwnd, SW_RESTORE);
                } else {
                    let _ = ShowWindow(self.hwnd, SW_MAXIMIZE);
                }
            },
            HitTarget::TitleClose => unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    Some(self.hwnd),
                    WM_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                );
            },
            HitTarget::BtnRescan => {
                self.patcher.trigger_rescan();
            }
            HitTarget::BtnLaunch => {
                let _ = launcher::launch_or_activate();
                self.patcher.trigger_rescan();
            }
            HitTarget::CardAutoStart => {
                let new_val = !self.vm.auto_start;
                if settings::set_auto_start(new_val) {
                    self.vm.auto_start = new_val;
                    self.invalidate();
                }
            }
            HitTarget::CardMinimize => {
                let new_val = !self.vm.minimize_to_tray;
                self.vm.minimize_to_tray = new_val;
                settings::set_minimize_to_tray(new_val);
                self.invalidate();
            }
            _ => {}
        }
    }

    fn handle_tray_command(&mut self, cmd: TrayCommand) {
        match cmd {
            TrayCommand::ShowMainWindow => self.bring_to_front(),
            TrayCommand::LaunchOneNote => {
                let _ = launcher::launch_or_activate();
                self.patcher.trigger_rescan();
            }
            TrayCommand::Rescan => self.patcher.trigger_rescan(),
            TrayCommand::ToggleAutoStart => {
                let new_val = !settings::is_auto_start_enabled();
                if settings::set_auto_start(new_val) {
                    self.vm.auto_start = new_val;
                    if unsafe { IsWindowVisible(self.hwnd).as_bool() } {
                        self.invalidate();
                    }
                }
            }
            TrayCommand::Exit => {
                self.is_explicit_exit = true;
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.hwnd);
                }
            }
        }
    }
}

pub fn run(silent: bool, show: bool, single_instance: SingleInstanceGuard) {
    let hmodule = unsafe { GetModuleHandleW(None) }.expect("GetModuleHandleW failed");
    let hinstance = HINSTANCE(hmodule.0);

    let big_icon = load_icon_res(hinstance, constants::ICON_APP, 32, 32);
    let sm_cx = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let sm_cy = unsafe { GetSystemMetrics(SM_CYSMICON) }.max(16);
    let small_icon = load_icon_res(hinstance, constants::ICON_APP, sm_cx, sm_cy);
    let arrow_cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or(HCURSOR::default());

    let class_name = HSTRING::from("FuckCalibriRustMainWindow");
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance,
        hIcon: big_icon,
        hIconSm: small_icon,
        hCursor: arrow_cursor,
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };

    unsafe {
        RegisterClassExW(&wc);
    }

    let mut work_rect = RECT::default();
    let has_work_area = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut work_rect as *mut RECT).cast::<c_void>()),
            Default::default(),
        )
        .is_ok()
    };

    let init_w = DEFAULT_WIDTH as i32;
    let init_h = DEFAULT_HEIGHT as i32;
    let (x, y) = if has_work_area {
        (
            work_rect.left + ((work_rect.right - work_rect.left) - init_w) / 2,
            work_rect.top + ((work_rect.bottom - work_rect.top) - init_h) / 2,
        )
    } else {
        let sx = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let sy = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        ((sx - init_w) / 2, (sy - init_h) / 2)
    };

    let win_title = HSTRING::from(constants::APP_NAME);
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            &class_name,
            &win_title,
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            init_w,
            init_h,
            None,
            None,
            Some(hinstance),
            None,
        )
    }
    .expect("CreateWindowExW failed");

    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    let scaled_w = (DEFAULT_WIDTH * dpi / 96.0).round() as i32;
    let scaled_h = (DEFAULT_HEIGHT * dpi / 96.0).round() as i32;
    let (cx, cy) = if has_work_area {
        (
            work_rect.left + ((work_rect.right - work_rect.left) - scaled_w) / 2,
            work_rect.top + ((work_rect.bottom - work_rect.top) - scaled_h) / 2,
        )
    } else {
        (x, y)
    };
    unsafe {
        let _ = SetWindowPos(hwnd, None, cx, cy, scaled_w, scaled_h, SWP_FRAMECHANGED | SWP_NOOWNERZORDER);
    }

    // DWM rounded corners & subtle shadow
    unsafe {
        let corner_pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner_pref).cast::<c_void>(),
            std::mem::size_of_val(&corner_pref) as u32,
        );
        let margins = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 0,
            cyBottomHeight: 1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }

    // Register Shell Hook & TaskbarCreated
    let shell_hook_msg = unsafe {
        let _ = RegisterShellHookWindow(hwnd);
        let msg = RegisterWindowMessageW(&HSTRING::from("SHELLHOOK"));
        if msg > 0 {
            let _ = ChangeWindowMessageFilter(msg, MSGFLT_ADD);
        }
        msg
    };
    let taskbar_created_msg = unsafe {
        let msg = RegisterWindowMessageW(&HSTRING::from("TaskbarCreated"));
        if msg > 0 {
            let _ = ChangeWindowMessageFilter(msg, MSGFLT_ADD);
        }
        msg
    };

    let patcher = PatcherController::new();
    patcher.set_ui_hwnd(hwnd);

    let mut tray = TrayManager::new(hwnd, hinstance);
    tray.ensure_created();
    if !tray.is_created() {
        unsafe {
            SetTimer(Some(hwnd), TIMER_TRAY_RETRY, 1500, None);
        }
    }

    let renderer = Renderer::new(small_icon).expect("Failed to initialize Direct2D/DirectWrite");
    let vm = UiViewModel {
        patch_state: patcher.current_state(),
        auto_start: settings::is_auto_start_enabled(),
        minimize_to_tray: settings::get_minimize_to_tray(),
        working_set_mb: query_working_set_mb(),
        is_maximized: false,
    };

    let state = Box::new(WindowState {
        hwnd,
        dpi,
        single_instance,
        patcher,
        tray,
        renderer,
        vm,
        ix: InteractionState {
            hovered: HitTarget::None,
            pressed: HitTarget::None,
            scroll_y: 0.0,
        },
        layout: None,
        pending_state: false,
        is_explicit_exit: false,
        tracking_mouse: false,
        scrollbar_drag: None,
        tray_retry_count: 0,
        shell_hook_msg,
        taskbar_created_msg,
        last_alerted_failure_pid: 0,
        last_alerted_failure_status: PatchStatus::NotRunning,
    });

    let state_ptr = Box::into_raw(state);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
    }

    if !silent || show {
        unsafe {
            (*state_ptr).bring_to_front();
        }
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState;
        if !ptr.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
        }
        if !big_icon.is_invalid() {
            let _ = DestroyIcon(big_icon);
        }
        if !small_icon.is_invalid() {
            let _ = DestroyIcon(small_icon);
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;

    if msg == WM_CREATE {
        return LRESULT(0);
    }

    if msg == WM_NCCALCSIZE {
        if wparam.0 != 0 && unsafe { IsZoomed(hwnd).as_bool() } {
            let params = unsafe { &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS) };
            let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
            let fx = unsafe { GetSystemMetricsForDpi(SM_CXFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) };
            let fy = unsafe { GetSystemMetricsForDpi(SM_CYFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) };
            params.rgrc[0].left += fx;
            params.rgrc[0].top += fy;
            params.rgrc[0].right -= fx;
            params.rgrc[0].bottom -= fy;
        }
        return LRESULT(0);
    }

    if msg == WM_NCACTIVATE {
        return LRESULT(1);
    }

    if msg == WM_NCPAINT {
        return LRESULT(0);
    }

    if msg == WM_GETMINMAXINFO {
        let mmi = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        mmi.ptMinTrackSize.x = (MIN_WIDTH * dpi / 96.0).round() as i32;
        mmi.ptMinTrackSize.y = (MIN_HEIGHT * dpi / 96.0).round() as i32;
        return LRESULT(0);
    }

    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let state = unsafe { &mut *ptr };

    if state.single_instance.is_mutex_message(msg) {
        state.bring_to_front();
        return LRESULT(0);
    }

    if state.taskbar_created_msg > 0 && msg == state.taskbar_created_msg {
        state.tray.on_taskbar_created();
        return LRESULT(0);
    }

    if state.shell_hook_msg > 0 && msg == state.shell_hook_msg {
        state
            .patcher
            .notify_window_changed(wparam.0, HWND(lparam.0 as *mut c_void));
        return LRESULT(0);
    }

    match msg {
        constants::WM_APP_PATCH_STATE => {
            state.on_patch_state_updated();
            LRESULT(0)
        }
        constants::WM_APP_TRAY => {
            let tray_evt = (lparam.0 & 0xFFFF) as u32;
            match tray_evt {
                WM_LBUTTONDOWN => {
                    if unsafe { IsWindowVisible(hwnd).as_bool() } {
                        state.hide_window();
                    } else {
                        state.bring_to_front();
                    }
                }
                WM_LBUTTONDBLCLK => {
                    state.bring_to_front();
                }
                WM_RBUTTONUP => {
                    let auto_enabled = settings::is_auto_start_enabled();
                    if let Some(cmd) = state.tray.show_context_menu(auto_enabled) {
                        state.handle_tray_command(cmd);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut wr = RECT::default();
            unsafe {
                let _ = GetWindowRect(hwnd, &mut wr);
            }
            let border = state.dip_to_px(6.0);
            if unsafe { !IsZoomed(hwnd).as_bool() } {
                let left = sx < wr.left + border;
                let right = sx >= wr.right - border;
                let top = sy < wr.top + border;
                let bottom = sy >= wr.bottom - border;
                if top && left {
                    return LRESULT(HTTOPLEFT as isize);
                }
                if top && right {
                    return LRESULT(HTTOPRIGHT as isize);
                }
                if bottom && left {
                    return LRESULT(HTBOTTOMLEFT as isize);
                }
                if bottom && right {
                    return LRESULT(HTBOTTOMRIGHT as isize);
                }
                if left {
                    return LRESULT(HTLEFT as isize);
                }
                if right {
                    return LRESULT(HTRIGHT as isize);
                }
                if top {
                    return LRESULT(HTTOP as isize);
                }
                if bottom {
                    return LRESULT(HTBOTTOM as isize);
                }
            }

            let mut pt = POINT { x: sx, y: sy };
            unsafe {
                let _ = ScreenToClient(hwnd, &mut pt);
            }
            let cx = state.px_to_dip(pt.x);
            let cy = state.px_to_dip(pt.y);
            if (0.0..TITLEBAR_HEIGHT).contains(&cy) {
                let scroll_y = state.ix.scroll_y;
                let hit = {
                    let layout = state.ensure_layout();
                    layout.hit_test(cx, cy, scroll_y)
                };
                if matches!(hit, HitTarget::TitleMin | HitTarget::TitleMax | HitTarget::TitleClose) {
                    return LRESULT(HTCLIENT as isize);
                }
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let dpi = state.dpi;
            let _ = state.ensure_layout();
            if let Some(layout) = state.layout.as_ref() {
                state
                    .renderer
                    .render_to_paint_dc(hwnd, hdc, dpi, &state.vm, layout, &state.ix);
            }
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_PRINT | WM_PRINTCLIENT => {
            let hdc = HDC(wparam.0 as *mut c_void);
            let dpi = state.dpi;
            let _ = state.ensure_layout();
            if let Some(layout) = state.layout.as_ref() {
                state
                    .renderer
                    .render_to_paint_dc(hwnd, hdc, dpi, &state.vm, layout, &state.ix);
            }
            LRESULT(0)
        }
        WM_SIZE => {
            if wparam.0 as u32 == SIZE_MINIMIZED && state.vm.minimize_to_tray {
                state.hide_window();
            } else {
                state.layout = None;
                state.invalidate();
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            state.dpi = ((wparam.0 & 0xFFFF) as u32).max(96) as f32;
            let suggested = unsafe { &*(lparam.0 as *const RECT) };
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOOWNERZORDER,
                );
            }
            state.layout = None;
            state.invalidate();
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !state.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
                state.tracking_mouse = true;
            }
            let x = state.px_to_dip((lparam.0 & 0xFFFF) as i16 as i32);
            let y = state.px_to_dip(((lparam.0 >> 16) & 0xFFFF) as i16 as i32);

            if let Some((start_y, start_scroll)) = state.scrollbar_drag {
                let layout = state.ensure_layout().clone();
                if let (Some(track), Some(thumb)) = (
                    layout.scrollbar_track_rect,
                    layout.scrollbar_thumb_rect(start_scroll),
                ) {
                    let travel = (track.height() - thumb.height()).max(1.0);
                    let dy = y - start_y;
                    let new_scroll = (start_scroll + dy * layout.max_scroll / travel)
                        .clamp(0.0, layout.max_scroll);
                    if (new_scroll - state.ix.scroll_y).abs() > 0.1 {
                        state.ix.scroll_y = new_scroll;
                        state.invalidate();
                    }
                }
                return LRESULT(0);
            }

            let scroll_y = state.ix.scroll_y;
            let new_hover = {
                let layout = state.ensure_layout();
                layout.hit_test(x, y, scroll_y)
            };
            if state.ix.hovered != new_hover {
                state.ix.hovered = new_hover;
                state.invalidate();
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            state.tracking_mouse = false;
            if state.ix.hovered != HitTarget::None {
                state.ix.hovered = HitTarget::None;
                state.invalidate();
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                let cursor_id = if state.ix.hovered.is_clickable_hand() {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                if let Ok(cur) = unsafe { LoadCursorW(None, cursor_id) } {
                    unsafe {
                        windows::Win32::UI::WindowsAndMessaging::SetCursor(Some(cur));
                    }
                }
                return LRESULT(1);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONDOWN => {
            let x = state.px_to_dip((lparam.0 & 0xFFFF) as i16 as i32);
            let y = state.px_to_dip(((lparam.0 >> 16) & 0xFFFF) as i16 as i32);
            let scroll_y = state.ix.scroll_y;
            let layout = state.ensure_layout().clone();
            let hit = layout.hit_test(x, y, scroll_y);
            state.ix.pressed = hit;

            if hit == HitTarget::ScrollbarThumb {
                state.scrollbar_drag = Some((y, scroll_y));
                unsafe {
                    SetCapture(hwnd);
                }
            } else if hit == HitTarget::ScrollbarTrack
                && let Some(track) = layout.scrollbar_track_rect
            {
                let ratio = ((y - track.top) / track.height().max(1.0)).clamp(0.0, 1.0);
                state.ix.scroll_y = ratio * layout.max_scroll;
            }
            state.invalidate();
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if state.scrollbar_drag.is_some() {
                state.scrollbar_drag = None;
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
            let x = state.px_to_dip((lparam.0 & 0xFFFF) as i16 as i32);
            let y = state.px_to_dip(((lparam.0 >> 16) & 0xFFFF) as i16 as i32);
            let scroll_y = state.ix.scroll_y;
            let hit = {
                let layout = state.ensure_layout();
                layout.hit_test(x, y, scroll_y)
            };
            let pressed = state.ix.pressed;
            state.ix.pressed = HitTarget::None;
            if pressed != HitTarget::None && pressed == hit {
                state.handle_click(hit);
            }
            state.invalidate();
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let max_scroll = state.ensure_layout().max_scroll;
            if max_scroll > 0.5 {
                let step = -(delta / 120.0) * 48.0;
                let new_scroll = (state.ix.scroll_y + step).clamp(0.0, max_scroll);
                if (new_scroll - state.ix.scroll_y).abs() > 0.1 {
                    state.ix.scroll_y = new_scroll;
                    state.invalidate();
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_TRAY_RETRY => {
                    state.tray_retry_count += 1;
                    state.tray.ensure_created();
                    if state.tray.is_created() || state.tray_retry_count >= 8 {
                        unsafe {
                            let _ = KillTimer(Some(hwnd), TIMER_TRAY_RETRY);
                        }
                    }
                }
                TIMER_MEMORY_REFRESH if unsafe { IsWindowVisible(hwnd).as_bool() } => {
                    let mb = query_working_set_mb();
                    if (mb - state.vm.working_set_mb).abs() >= 0.05 {
                        state.vm.working_set_mb = mb;
                        state.layout = None;
                        state.invalidate();
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if !state.is_explicit_exit && state.vm.minimize_to_tray {
                state.hide_window();
                LRESULT(0)
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        WM_DESTROY => {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_TRAY_RETRY);
                let _ = KillTimer(Some(hwnd), TIMER_MEMORY_REFRESH);
                let _ = DeregisterShellHookWindow(hwnd);
            }
            state.tray.remove();
            state.patcher.stop();
            unsafe {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => {
            let _ = WM_APP;
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}
