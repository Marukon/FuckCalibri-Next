use crate::constants;
use crate::models::{PatchStateInfo, PatchStatus};

pub const DEFAULT_WIDTH: f32 = 580.0;
pub const DEFAULT_HEIGHT: f32 = 680.0;
pub const MIN_WIDTH: f32 = 500.0;
pub const MIN_HEIGHT: f32 = 580.0;

pub const TITLEBAR_HEIGHT: f32 = 36.0;
pub const BOTTOM_BAR_HEIGHT: f32 = 30.0;
pub const CAPTION_BTN_WIDTH: f32 = 46.0;

#[derive(Debug, Clone, Copy, Default)]
pub struct RectF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl RectF {
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn from_xywh(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    }

    pub fn width(&self) -> f32 {
        (self.right - self.left).max(0.0)
    }

    pub fn height(&self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitTarget {
    None,
    TitleMin,
    TitleMax,
    TitleClose,
    BtnRescan,
    BtnLaunch,
    CardAutoStart,
    CardMinimize,
    ScrollbarThumb,
    ScrollbarTrack,
}

impl HitTarget {
    pub fn is_clickable_hand(self) -> bool {
        matches!(
            self,
            Self::BtnRescan
                | Self::BtnLaunch
                | Self::CardAutoStart
                | Self::CardMinimize
        )
    }
}

#[derive(Debug, Clone, Copy)]
pub enum TextStyle {
    Regular11,
    Medium11,
    SemiBold11,
    Bold11,
    Regular115,
    SemiBold115,
    Medium12,
    SemiBold12,
    Medium13,
    Bold135,
    Bold145,
    Emoji28,
}

pub trait TextMeasurer {
    fn measure_line(&self, text: &str, style: TextStyle) -> (f32, f32);
    fn measure_wrapped(&self, text: &str, style: TextStyle, max_width: f32) -> (f32, f32);
}

#[derive(Debug, Clone)]
pub struct UiViewModel {
    pub patch_state: PatchStateInfo,
    pub auto_start: bool,
    pub minimize_to_tray: bool,
    pub working_set_mb: f64,
    pub is_maximized: bool,
}

impl UiViewModel {
    pub fn realtime_tag_text(&self) -> &'static str {
        match self.patch_state.status {
            PatchStatus::Patched => "✔ 实时拦截已就绪",
            PatchStatus::NotRunning | PatchStatus::WaitingModule => "⚪ 等待 OneNote 启动",
            PatchStatus::Unsupported => "⚠️ 特征不匹配",
            PatchStatus::Patching => "⏳ 正在注入拦截",
            PatchStatus::AccessDenied | PatchStatus::Error => "❌ 检测异常",
        }
    }

    pub fn status_emoji(&self) -> &'static str {
        match self.patch_state.status {
            PatchStatus::Patched => "✅",
            PatchStatus::NotRunning => "⚪",
            PatchStatus::WaitingModule | PatchStatus::Patching => "⏳",
            PatchStatus::Unsupported => "⚠️",
            PatchStatus::AccessDenied | PatchStatus::Error => "❌",
        }
    }

    pub fn status_title(&self) -> &'static str {
        match self.patch_state.status {
            PatchStatus::Patched => "已生效",
            PatchStatus::NotRunning => "OneNote 未运行",
            PatchStatus::WaitingModule => "正在初始化",
            PatchStatus::Patching => "正在修补",
            PatchStatus::Unsupported => "未匹配到特征码 (未生效)",
            PatchStatus::AccessDenied | PatchStatus::Error => "异常状态",
        }
    }

    pub fn status_pill_text(&self) -> Option<String> {
        match self.patch_state.status {
            PatchStatus::Patched => Some(format!("有效保护 {} 处特征码", self.patch_state.patched_count)),
            PatchStatus::Unsupported => Some("特征不匹配".to_string()),
            _ => None,
        }
    }

    pub fn status_subtitle(&self) -> String {
        match self.patch_state.status {
            PatchStatus::Patched => "OneNote 内部强制 Calibri 字体回退逻辑已被精准拦截。".to_string(),
            PatchStatus::NotRunning => {
                "OneNote 尚未启动。本程序在后台实时守候，将在启动瞬间毫秒级自动拦截。".to_string()
            }
            PatchStatus::WaitingModule | PatchStatus::Patching => self.patch_state.message.clone(),
            PatchStatus::Unsupported => format!(
                "在模块 {} 中未找到已知特征码，版本可能不受支持或特征码发生变更。",
                self.patch_state.module_name.as_deref().unwrap_or("onmain.dll")
            ),
            PatchStatus::AccessDenied | PatchStatus::Error => self.patch_state.message.clone(),
        }
    }

    pub fn pid_tag_text(&self) -> String {
        match self.patch_state.status {
            PatchStatus::Patched => {
                let arch = if self.patch_state.is_64bit { "64位" } else { "32位" };
                format!("PID: {} ({arch})", self.patch_state.process_id)
            }
            PatchStatus::NotRunning => "未运行".to_string(),
            _ if self.patch_state.process_id > 0 => format!("PID: {}", self.patch_state.process_id),
            _ => "未运行".to_string(),
        }
    }

    pub fn metric_process_text(&self) -> String {
        match self.patch_state.status {
            PatchStatus::NotRunning => "未运行 (等待 OneNote 启动)".to_string(),
            _ if self.patch_state.process_id > 0 => {
                format!("ONENOTE.EXE (PID: {})", self.patch_state.process_id)
            }
            _ => "ONENOTE.EXE".to_string(),
        }
    }

    pub fn metric_module_text(&self) -> String {
        match self.patch_state.status {
            PatchStatus::NotRunning => "尚未加载".to_string(),
            PatchStatus::WaitingModule => "模块加载中...".to_string(),
            _ => self
                .patch_state
                .module_name
                .clone()
                .unwrap_or_else(|| "onmain.dll".to_string()),
        }
    }

    pub fn metric_patched_text(&self) -> String {
        match self.patch_state.status {
            PatchStatus::Patched => {
                format!("{} 处特征已修补拦截 (0x300 / 0x101)", self.patch_state.patched_count)
            }
            PatchStatus::NotRunning => "待机中 (0 处)".to_string(),
            PatchStatus::WaitingModule => "等待核心模块".to_string(),
            PatchStatus::Patching => "正在写入补丁...".to_string(),
            PatchStatus::Unsupported => "0 处匹配 (未生效)".to_string(),
            PatchStatus::AccessDenied | PatchStatus::Error => "错误".to_string(),
        }
    }

    pub fn bottom_status_text(&self) -> String {
        match self.patch_state.status {
            PatchStatus::Patched => {
                format!("守护就绪  OneNote 桌面版已受保护 (PID: {})", self.patch_state.process_id)
            }
            PatchStatus::NotRunning => "待机中  等待 OneNote 启动".to_string(),
            PatchStatus::WaitingModule => "正在检测  OneNote 正在加载 onmain.dll...".to_string(),
            PatchStatus::Patching => "正在检测  正在写入补丁...".to_string(),
            PatchStatus::Unsupported => "未生效  未匹配到 OneNote 字体回退特征码".to_string(),
            PatchStatus::AccessDenied | PatchStatus::Error => {
                format!("错误  {}", self.patch_state.message)
            }
        }
    }

    pub fn active_mode_pill_text(&self) -> &'static str {
        "⚡ 窗口事件监听 · 无轮询"
    }
}

pub const CHANGELOG_BULLETS: [&str; 5] = [
    "• 修复已知问题：重构双状态内存特征扫描器，精准判定已生效/未生效，杜绝原版在特征不匹配时的误判。",
    "• 架构优化：放弃 OneNote for Windows 10 (UWP) 支持，专精 OneNote 桌面版 (x64)。",
    "• 监控升级：采用纯 Win32 ShellHook 窗口事件监听，窗口创建或激活时即时触发检测，无后台定时轮询。",
    "• 启动顺序解耦：支持任意启动时序，可随时在本程序内启动/唤醒 OneNote。",
    "• 轻量常驻：窗口隐藏后仅更新托盘状态，再次打开时刷新界面。",
];

pub const LAUNCH_ARG_BULLETS: [&str; 2] = [
    "• /show   : 程序启动时直接显示主窗口界面。",
    "• /silent : 静默模式常驻托盘，开机自启或重复运行时不弹出主窗体。",
];

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct ComputedLayout {
    pub width: f32,
    pub height: f32,

    pub titlebar_rect: RectF,
    pub title_icon_rect: RectF,
    pub title_text_rect: RectF,
    pub btn_min_rect: RectF,
    pub btn_max_rect: RectF,
    pub btn_close_rect: RectF,

    pub viewport_rect: RectF,
    pub content_height: f32,
    pub max_scroll: f32,
    pub scrollbar_track_rect: Option<RectF>,

    // Module 1: Status card
    pub mod1_card: RectF,
    pub mod1_heading_rect: RectF,
    pub mod1_realtime_pill: RectF,
    pub btn_rescan: RectF,
    pub btn_launch: RectF,
    pub mod1_inner_box: RectF,
    pub mod1_emoji_rect: RectF,
    pub mod1_title_rect: RectF,
    pub mod1_badge_pill: Option<RectF>,
    pub mod1_subtitle_rect: RectF,
    pub mod1_metrics_left_rect: RectF,
    pub mod1_pid_tag_rect: RectF,

    // Module 2: Preferences card
    pub mod2_card: RectF,
    pub mod2_mode_pill: RectF,
    pub pref_heading_rect: RectF,
    pub card_auto_start: RectF,
    pub chk_auto_start_rect: RectF,
    pub auto_start_title_rect: RectF,
    pub auto_start_sub_rect: RectF,
    pub auto_start_pill: RectF,
    pub card_minimize: RectF,
    pub chk_minimize_rect: RectF,
    pub minimize_title_rect: RectF,
    pub minimize_sub_rect: RectF,
    pub minimize_pill: RectF,

    // Module 3: Changelog card
    pub mod3_card: RectF,
    pub mod3_heading_rect: RectF,
    pub mod3_inner_box: RectF,
    pub mod3_orig_url_rect: RectF,
    pub mod3_rust_info_rect: RectF,
    pub mod3_div1_y: f32,
    pub mod3_bullets_title_rect: RectF,
    pub mod3_bullet_rects: Vec<RectF>,
    pub mod3_div2_y: f32,
    pub mod3_args_title_rect: RectF,
    pub mod3_arg_rects: Vec<RectF>,

    // Bottom bar
    pub bottom_bar_rect: RectF,
    pub bottom_dot_center: (f32, f32),
    pub bottom_status_rect: RectF,
    pub bottom_mem_rect: RectF,
    pub bottom_ver_rect: RectF,
}

impl ComputedLayout {
    pub fn scrollbar_thumb_rect(&self, scroll_y: f32) -> Option<RectF> {
        let track = self.scrollbar_track_rect?;
        if self.max_scroll <= 0.5 || self.content_height <= 0.0 {
            return None;
        }
        let view_h = self.viewport_rect.height();
        let thumb_h = (view_h * (view_h / self.content_height)).clamp(28.0, track.height());
        let ratio = (scroll_y / self.max_scroll).clamp(0.0, 1.0);
        let thumb_y = track.top + ratio * (track.height() - thumb_h);
        Some(RectF::from_xywh(track.left + 1.0, thumb_y, 5.0, thumb_h))
    }

    pub fn hit_test(&self, x: f32, y: f32, scroll_y: f32) -> HitTarget {
        if self.btn_close_rect.contains(x, y) {
            return HitTarget::TitleClose;
        }
        if self.btn_max_rect.contains(x, y) {
            return HitTarget::TitleMax;
        }
        if self.btn_min_rect.contains(x, y) {
            return HitTarget::TitleMin;
        }

        if let Some(thumb) = self.scrollbar_thumb_rect(scroll_y)
            && thumb.contains(x, y)
        {
            return HitTarget::ScrollbarThumb;
        }
        if let Some(track) = self.scrollbar_track_rect
            && track.contains(x, y)
        {
            return HitTarget::ScrollbarTrack;
        }

        if self.viewport_rect.contains(x, y) {
            let cy = y - self.viewport_rect.top + scroll_y;
            if self.btn_rescan.contains(x, cy) {
                return HitTarget::BtnRescan;
            }
            if self.btn_launch.contains(x, cy) {
                return HitTarget::BtnLaunch;
            }
            if self.card_auto_start.contains(x, cy) {
                return HitTarget::CardAutoStart;
            }
            if self.card_minimize.contains(x, cy) {
                return HitTarget::CardMinimize;
            }
        }

        HitTarget::None
    }
}

pub fn compute_layout(
    width: f32,
    height: f32,
    vm: &UiViewModel,
    measurer: &dyn TextMeasurer,
) -> ComputedLayout {
    let w = width.max(360.0);
    let h = height.max(300.0);

    // TitleBar
    let titlebar_rect = RectF::from_xywh(0.0, 0.0, w, TITLEBAR_HEIGHT);
    let btn_close_rect = RectF::from_xywh(w - CAPTION_BTN_WIDTH, 0.0, CAPTION_BTN_WIDTH, TITLEBAR_HEIGHT);
    let btn_max_rect = RectF::from_xywh(w - CAPTION_BTN_WIDTH * 2.0, 0.0, CAPTION_BTN_WIDTH, TITLEBAR_HEIGHT);
    let btn_min_rect = RectF::from_xywh(w - CAPTION_BTN_WIDTH * 3.0, 0.0, CAPTION_BTN_WIDTH, TITLEBAR_HEIGHT);
    let title_icon_rect = RectF::from_xywh(12.0, (TITLEBAR_HEIGHT - 16.0) * 0.5, 16.0, 16.0);
    let title_text_rect = RectF::new(36.0, 0.0, btn_min_rect.left - 8.0, TITLEBAR_HEIGHT);

    // Viewport & BottomBar
    let bottom_bar_rect = RectF::from_xywh(0.0, h - BOTTOM_BAR_HEIGHT, w, BOTTOM_BAR_HEIGHT);
    let viewport_rect = RectF::new(0.0, TITLEBAR_HEIGHT, w, bottom_bar_rect.top);

    let card_x = 16.0;
    let card_w = (w - 32.0).max(200.0);
    let mut y = 4.0;

    // --- Module 1 ---
    let mod1_top = y;
    let m1_inner_x = card_x + 14.0;
    let m1_inner_w = card_w - 28.0;
    let mut m1_y = mod1_top + 14.0;

    let (hd_w, hd_h) = measurer.measure_line("当前状态：", TextStyle::Bold135);
    let (rt_w, rt_h) = measurer.measure_line(vm.realtime_tag_text(), TextStyle::SemiBold11);
    let rt_pill_w = rt_w + 16.0;
    let rt_pill_h = (rt_h + 4.0).max(20.0);

    let (rescan_w, rescan_h) = measurer.measure_line("🔄 检测", TextStyle::Medium12);
    let (launch_w, launch_h) = measurer.measure_line("🚀 启动 OneNote", TextStyle::SemiBold12);
    let btn_rescan_w = rescan_w + 20.0;
    let btn_rescan_h = (rescan_h + 8.0).max(26.0);
    let btn_launch_w = launch_w + 24.0;
    let btn_launch_h = (launch_h + 8.0).max(26.0);
    let m1_header_h = hd_h.max(rt_pill_h).max(btn_rescan_h).max(btn_launch_h);

    let mod1_heading_rect = RectF::from_xywh(
        m1_inner_x,
        m1_y + (m1_header_h - hd_h) * 0.5,
        hd_w,
        hd_h,
    );
    let mod1_realtime_pill = RectF::from_xywh(
        mod1_heading_rect.right + 6.0,
        m1_y + (m1_header_h - rt_pill_h) * 0.5,
        rt_pill_w,
        rt_pill_h,
    );
    let btn_launch = RectF::from_xywh(
        m1_inner_x + m1_inner_w - btn_launch_w,
        m1_y + (m1_header_h - btn_launch_h) * 0.5,
        btn_launch_w,
        btn_launch_h,
    );
    let btn_rescan = RectF::from_xywh(
        btn_launch.left - 6.0 - btn_rescan_w,
        m1_y + (m1_header_h - btn_rescan_h) * 0.5,
        btn_rescan_w,
        btn_rescan_h,
    );

    m1_y += m1_header_h + 10.0;

    // Inner status box
    let inner_box_top = m1_y;
    let (emoji_w, emoji_h) = measurer.measure_line(vm.status_emoji(), TextStyle::Emoji28);
    let emoji_col_w = emoji_w.max(32.0);
    let text_col_x = m1_inner_x + 12.0 + emoji_col_w + 12.0;
    let text_col_w = (m1_inner_x + m1_inner_w - 12.0 - text_col_x).max(80.0);

    let (title_w, title_h) = measurer.measure_line(vm.status_title(), TextStyle::Bold145);
    let pill_info = vm.status_pill_text().map(|t| {
        let (pw, ph) = measurer.measure_line(&t, TextStyle::Bold11);
        (pw + 12.0, (ph + 4.0).max(19.0))
    });
    let title_row_h = pill_info.map_or(title_h, |(_, ph)| title_h.max(ph));

    let subtitle_text = vm.status_subtitle();
    let (_, sub_h) = measurer.measure_wrapped(&subtitle_text, TextStyle::Regular115, text_col_w);
    let right_col_h = title_row_h + 3.0 + sub_h;
    let inner_content_h = right_col_h.max(emoji_h);
    let inner_box_h = inner_content_h + 20.0;
    let mod1_inner_box = RectF::from_xywh(m1_inner_x, inner_box_top, m1_inner_w, inner_box_h);

    let mod1_emoji_rect = RectF::from_xywh(
        m1_inner_x + 12.0,
        inner_box_top + (inner_box_h - emoji_h) * 0.5,
        emoji_col_w,
        emoji_h,
    );
    let text_col_top = inner_box_top + (inner_box_h - right_col_h) * 0.5;
    let mod1_title_rect = RectF::from_xywh(
        text_col_x,
        text_col_top + (title_row_h - title_h) * 0.5,
        title_w.min(text_col_w),
        title_h,
    );
    let mod1_badge_pill = pill_info.map(|(pw, ph)| {
        RectF::from_xywh(
            mod1_title_rect.right + 8.0,
            text_col_top + (title_row_h - ph) * 0.5,
            pw,
            ph,
        )
    });
    let mod1_subtitle_rect = RectF::from_xywh(
        text_col_x,
        text_col_top + title_row_h + 3.0,
        text_col_w,
        sub_h,
    );

    m1_y += inner_box_h + 8.0;

    // Metrics row (allow wrap if narrow)
    let pid_tag = vm.pid_tag_text();
    let (pid_w, pid_h) = measurer.measure_line(&pid_tag, TextStyle::Regular11);
    let metrics_left_w = (m1_inner_w - pid_w - 8.0).max(120.0);
    let full_metrics_str = format!(
        "目标：{}  模块：{}  {}",
        vm.metric_process_text(),
        vm.metric_module_text(),
        vm.metric_patched_text()
    );
    let (_, metrics_h) = measurer.measure_wrapped(&full_metrics_str, TextStyle::Regular115, metrics_left_w);
    let metrics_row_h = metrics_h.max(pid_h);

    let mod1_metrics_left_rect = RectF::from_xywh(m1_inner_x, m1_y, metrics_left_w, metrics_row_h);
    let mod1_pid_tag_rect = RectF::from_xywh(
        m1_inner_x + m1_inner_w - pid_w,
        m1_y + (metrics_row_h - pid_h) * 0.5,
        pid_w,
        pid_h,
    );

    m1_y += metrics_row_h + 14.0;
    let mod1_card = RectF::new(card_x, mod1_top, card_x + card_w, m1_y);
    y = m1_y + 10.0;

    // --- Module 2 ---
    let mod2_top = y;
    let m2_inner_x = card_x + 14.0;
    let m2_inner_w = card_w - 28.0;
    let mut m2_y = mod2_top + 14.0;

    let (pref_w, pref_h) = measurer.measure_line("常驻与启动偏好", TextStyle::Bold135);
    let (mode_pill_tw, mode_pill_th) = measurer.measure_line(vm.active_mode_pill_text(), TextStyle::SemiBold11);
    let mode_pill_w = mode_pill_tw + 12.0;
    let mode_pill_h = (mode_pill_th + 4.0).max(20.0);
    let m2_header_h = pref_h.max(mode_pill_h);

    let pref_heading_rect = RectF::from_xywh(
        m2_inner_x,
        m2_y + (m2_header_h - pref_h) * 0.5,
        pref_w,
        pref_h,
    );
    let mod2_mode_pill = RectF::from_xywh(
        m2_inner_x + m2_inner_w - mode_pill_w,
        m2_y + (m2_header_h - mode_pill_h) * 0.5,
        mode_pill_w,
        mode_pill_h,
    );
    m2_y += m2_header_h + 8.0;

    // Setting 1: AutoStart
    let (as_pill_tw, as_pill_th) = measurer.measure_line("✔ 已开启", TextStyle::SemiBold115);
    let (off_pill_tw, _) = measurer.measure_line("⚪ 已关闭", TextStyle::SemiBold115);
    let pref_pill_w = as_pill_tw.max(off_pill_tw) + 16.0;
    let pref_pill_h = (as_pill_th + 6.0).max(22.0);
    let pref_text_x = m2_inner_x + 10.0 + 18.0 + 8.0;
    let pref_text_w = (m2_inner_x + m2_inner_w - 10.0 - pref_pill_w - 8.0 - pref_text_x).max(100.0);

    let (_, as_t_h) = measurer.measure_line("开机自动启动 (后台常驻)", TextStyle::Medium13);
    let (_, as_s_h) = measurer.measure_line("Windows 登录后自动静默常驻系统托盘", TextStyle::Regular11);
    let as_card_h = (as_t_h + 2.0 + as_s_h + 16.0).max(pref_pill_h + 16.0);
    let card_auto_start = RectF::from_xywh(m2_inner_x, m2_y, m2_inner_w, as_card_h);
    let chk_auto_start_rect = RectF::from_xywh(
        m2_inner_x + 10.0,
        m2_y + (as_card_h - 17.0) * 0.5,
        17.0,
        17.0,
    );
    let auto_start_title_rect = RectF::from_xywh(pref_text_x, m2_y + 8.0, pref_text_w, as_t_h);
    let auto_start_sub_rect = RectF::from_xywh(pref_text_x, m2_y + 8.0 + as_t_h + 2.0, pref_text_w, as_s_h);
    let auto_start_pill = RectF::from_xywh(
        m2_inner_x + m2_inner_w - 10.0 - pref_pill_w,
        m2_y + (as_card_h - pref_pill_h) * 0.5,
        pref_pill_w,
        pref_pill_h,
    );
    m2_y += as_card_h + 6.0;

    // Setting 2: MinimizeToTray
    let (_, mt_t_h) = measurer.measure_line("关闭窗口时最小化到系统托盘", TextStyle::Medium13);
    let (_, mt_s_h) = measurer.measure_line("点击右上角关闭时不退出，在托盘保持拦截", TextStyle::Regular11);
    let mt_card_h = (mt_t_h + 2.0 + mt_s_h + 16.0).max(pref_pill_h + 16.0);
    let card_minimize = RectF::from_xywh(m2_inner_x, m2_y, m2_inner_w, mt_card_h);
    let chk_minimize_rect = RectF::from_xywh(
        m2_inner_x + 10.0,
        m2_y + (mt_card_h - 17.0) * 0.5,
        17.0,
        17.0,
    );
    let minimize_title_rect = RectF::from_xywh(pref_text_x, m2_y + 8.0, pref_text_w, mt_t_h);
    let minimize_sub_rect = RectF::from_xywh(pref_text_x, m2_y + 8.0 + mt_t_h + 2.0, pref_text_w, mt_s_h);
    let minimize_pill = RectF::from_xywh(
        m2_inner_x + m2_inner_w - 10.0 - pref_pill_w,
        m2_y + (mt_card_h - pref_pill_h) * 0.5,
        pref_pill_w,
        pref_pill_h,
    );
    m2_y += mt_card_h + 14.0;

    let mod2_card = RectF::new(card_x, mod2_top, card_x + card_w, m2_y);
    y = m2_y + 10.0;

    // --- Module 3 ---
    let mod3_top = y;
    let m3_inner_x = card_x + 14.0;
    let m3_inner_w = card_w - 28.0;
    let mut m3_y = mod3_top + 14.0;

    let (m3_hd_w, m3_hd_h) = measurer.measure_line("说明与更新日志：", TextStyle::Bold135);
    let mod3_heading_rect = RectF::from_xywh(m3_inner_x, m3_y, m3_hd_w, m3_hd_h);
    m3_y += m3_hd_h + 8.0;

    let box_top = m3_y;
    let box_tx = m3_inner_x + 12.0;
    let box_tw = m3_inner_w - 24.0;
    let mut by = box_top + 10.0;

    let (_, u_h) = measurer.measure_line("原项目：https://github.com/zhmjx/FuckCalibri", TextStyle::Regular115);
    let mod3_orig_url_rect = RectF::from_xywh(box_tx, by, box_tw, u_h);
    by += u_h + 2.0;

    let (_, r_h) = measurer.measure_line("本项目：Rust (win-x64) 原生独立单文件版 v3.0", TextStyle::SemiBold115);
    let mod3_rust_info_rect = RectF::from_xywh(box_tx, by, box_tw, r_h);
    by += r_h + 8.0;

    let mod3_div1_y = by;
    by += 7.0;

    let (_, bt_h) = measurer.measure_line("主要改进与修复记录：", TextStyle::SemiBold115);
    let mod3_bullets_title_rect = RectF::from_xywh(box_tx, by, box_tw, bt_h);
    by += bt_h + 4.0;

    let mut mod3_bullet_rects = Vec::with_capacity(CHANGELOG_BULLETS.len());
    for (idx, bullet) in CHANGELOG_BULLETS.iter().enumerate() {
        let (_, bh) = measurer.measure_wrapped(bullet, TextStyle::Regular11, box_tw);
        mod3_bullet_rects.push(RectF::from_xywh(box_tx, by, box_tw, bh));
        by += bh + if idx + 1 == CHANGELOG_BULLETS.len() { 8.0 } else { 3.0 };
    }

    let mod3_div2_y = by;
    by += 7.0;

    let (_, at_h) = measurer.measure_line("支持启动参数：", TextStyle::SemiBold115);
    let mod3_args_title_rect = RectF::from_xywh(box_tx, by, box_tw, at_h);
    by += at_h + 3.0;

    let mut mod3_arg_rects = Vec::with_capacity(LAUNCH_ARG_BULLETS.len());
    for (idx, arg) in LAUNCH_ARG_BULLETS.iter().enumerate() {
        let (_, ah) = measurer.measure_wrapped(arg, TextStyle::Regular11, box_tw);
        mod3_arg_rects.push(RectF::from_xywh(box_tx, by, box_tw, ah));
        by += ah + if idx + 1 == LAUNCH_ARG_BULLETS.len() { 0.0 } else { 2.0 };
    }

    by += 10.0;
    let mod3_inner_box = RectF::new(m3_inner_x, box_top, m3_inner_x + m3_inner_w, by);
    let mod3_card = RectF::new(card_x, mod3_top, card_x + card_w, by + 14.0);
    let content_height = mod3_card.bottom + 14.0;

    let max_scroll = (content_height - viewport_rect.height()).max(0.0);
    let scrollbar_track_rect = if max_scroll > 0.5 {
        Some(RectF::new(
            w - 9.0,
            viewport_rect.top + 4.0,
            w - 2.0,
            viewport_rect.bottom - 4.0,
        ))
    } else {
        None
    };

    // Bottom bar
    let mem_str = format!("工作集: {:.1} MB", vm.working_set_mb);
    let ver_str = format!("{} v{}", constants::FOOTER_APP_NAME, constants::APP_VERSION);
    let (mem_w, mem_h) = measurer.measure_line(&mem_str, TextStyle::Regular11);
    let (ver_w, ver_h) = measurer.measure_line(&ver_str, TextStyle::Regular11);
    let (_, bot_h) = measurer.measure_line("守护就绪", TextStyle::Regular115);

    let bottom_ver_rect = RectF::from_xywh(
        w - 16.0 - ver_w,
        bottom_bar_rect.top + (BOTTOM_BAR_HEIGHT - ver_h) * 0.5,
        ver_w,
        ver_h,
    );
    let bottom_mem_rect = RectF::from_xywh(
        bottom_ver_rect.left - 10.0 - mem_w,
        bottom_bar_rect.top + (BOTTOM_BAR_HEIGHT - mem_h) * 0.5,
        mem_w,
        mem_h,
    );
    let bottom_dot_center = (16.0 + 3.5, bottom_bar_rect.top + BOTTOM_BAR_HEIGHT * 0.5);
    let bottom_status_rect = RectF::from_xywh(
        16.0 + 7.0 + 6.0,
        bottom_bar_rect.top + (BOTTOM_BAR_HEIGHT - bot_h) * 0.5,
        (bottom_mem_rect.left - 10.0 - (16.0 + 13.0)).max(60.0),
        bot_h,
    );

    ComputedLayout {
        width: w,
        height: h,
        titlebar_rect,
        title_icon_rect,
        title_text_rect,
        btn_min_rect,
        btn_max_rect,
        btn_close_rect,
        viewport_rect,
        content_height,
        max_scroll,
        scrollbar_track_rect,
        mod1_card,
        mod1_heading_rect,
        mod1_realtime_pill,
        btn_rescan,
        btn_launch,
        mod1_inner_box,
        mod1_emoji_rect,
        mod1_title_rect,
        mod1_badge_pill,
        mod1_subtitle_rect,
        mod1_metrics_left_rect,
        mod1_pid_tag_rect,
        mod2_card,
        mod2_mode_pill,
        pref_heading_rect,
        card_auto_start,
        chk_auto_start_rect,
        auto_start_title_rect,
        auto_start_sub_rect,
        auto_start_pill,
        card_minimize,
        chk_minimize_rect,
        minimize_title_rect,
        minimize_sub_rect,
        minimize_pill,
        mod3_card,
        mod3_heading_rect,
        mod3_inner_box,
        mod3_orig_url_rect,
        mod3_rust_info_rect,
        mod3_div1_y,
        mod3_bullets_title_rect,
        mod3_bullet_rects,
        mod3_div2_y,
        mod3_args_title_rect,
        mod3_arg_rects,
        bottom_bar_rect,
        bottom_dot_center,
        bottom_status_rect,
        bottom_mem_rect,
        bottom_ver_rect,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockMeasurer;
    impl TextMeasurer for MockMeasurer {
        fn measure_line(&self, text: &str, style: TextStyle) -> (f32, f32) {
            let size = match style {
                TextStyle::Emoji28 => 28.0,
                TextStyle::Bold145 => 14.5,
                TextStyle::Bold135 => 13.5,
                TextStyle::Medium13 => 13.0,
                _ => 11.5,
            };
            (text.chars().count() as f32 * size * 0.7, size * 1.35)
        }

        fn measure_wrapped(&self, text: &str, style: TextStyle, max_width: f32) -> (f32, f32) {
            let (w, h) = self.measure_line(text, style);
            let lines = (w / max_width.max(40.0)).ceil().max(1.0);
            (w.min(max_width), lines * h)
        }
    }

    #[test]
    fn layout_preserves_monotonic_sections_and_hit_testing() {
        let vm = UiViewModel {
            patch_state: PatchStateInfo {
                status: PatchStatus::Patched,
                process_id: 20332,
                is_64bit: true,
                module_name: Some("onmain.dll".to_string()),
                patched_count: 9,
                ..Default::default()
            },
            auto_start: true,
            minimize_to_tray: true,
            working_set_mb: 3.4,
            is_maximized: false,
        };

        let layout = compute_layout(DEFAULT_WIDTH, DEFAULT_HEIGHT, &vm, &MockMeasurer);
        assert!(layout.mod1_card.bottom < layout.mod2_card.top);
        assert!(layout.mod2_card.bottom < layout.mod3_card.top);
        assert!(layout.card_auto_start.bottom < layout.card_minimize.top);
        assert!(layout.btn_rescan.right < layout.btn_launch.left);

        let rx = (layout.btn_rescan.left + layout.btn_rescan.right) * 0.5;
        let ry = layout.viewport_rect.top + (layout.btn_rescan.top + layout.btn_rescan.bottom) * 0.5;
        assert_eq!(layout.hit_test(rx, ry, 0.0), HitTarget::BtnRescan);

        let cx = (layout.btn_close_rect.left + layout.btn_close_rect.right) * 0.5;
        let cy = (layout.btn_close_rect.top + layout.btn_close_rect.bottom) * 0.5;
        assert_eq!(layout.hit_test(cx, cy, 0.0), HitTarget::TitleClose);
    }
}
