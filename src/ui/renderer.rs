use windows_numerics::{Matrix3x2, Vector2};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
    D2D1CreateFactory, ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget,
    ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, HDC, SRCCOPY, SelectObject,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
    IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, HICON};
use windows::core::{HSTRING, HRESULT};

use crate::constants;
use crate::models::PatchStatus;
use crate::ui::layout::{
    CHANGELOG_BULLETS, ComputedLayout, HitTarget, LAUNCH_ARG_BULLETS, RectF, TextMeasurer,
    TextStyle, UiViewModel,
};

const D2DERR_RECREATE_TARGET: HRESULT = HRESULT(0x8899000Cu32 as i32);

const fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

fn to_rounded(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

pub struct InteractionState {
    pub hovered: HitTarget,
    pub pressed: HitTarget,
    pub scroll_y: f32,
}

struct TextFormats {
    regular_11: IDWriteTextFormat,
    medium_11: IDWriteTextFormat,
    semibold_11: IDWriteTextFormat,
    bold_11: IDWriteTextFormat,
    regular_115: IDWriteTextFormat,
    semibold_115: IDWriteTextFormat,
    medium_12: IDWriteTextFormat,
    semibold_12: IDWriteTextFormat,
    medium_13: IDWriteTextFormat,
    bold_135: IDWriteTextFormat,
    bold_145: IDWriteTextFormat,
    emoji_28: IDWriteTextFormat,
    caption_symbol: IDWriteTextFormat,
}

impl TextFormats {
    fn new(dwrite: &IDWriteFactory) -> windows::core::Result<Self> {
        let make = |family: &str,
                    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
                    size: f32| {
            let fam = HSTRING::from(family);
            let loc = HSTRING::from("zh-CN");
            unsafe {
                dwrite.CreateTextFormat(
                    &fam,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    &loc,
                )
            }
        };

        Ok(Self {
            regular_11: make("Microsoft YaHei UI", DWRITE_FONT_WEIGHT_NORMAL, 11.0)?,
            medium_11: make("Microsoft YaHei UI", DWRITE_FONT_WEIGHT_MEDIUM, 11.0)?,
            semibold_11: make("Microsoft YaHei UI", DWRITE_FONT_WEIGHT_SEMI_BOLD, 11.0)?,
            bold_11: make("Microsoft YaHei UI", DWRITE_FONT_WEIGHT_BOLD, 11.0)?,
            regular_115: make("Microsoft YaHei UI", DWRITE_FONT_WEIGHT_NORMAL, 11.5)?,
            semibold_115: make("Microsoft YaHei UI", DWRITE_FONT_WEIGHT_SEMI_BOLD, 11.5)?,
            medium_12: make("Microsoft YaHei UI", DWRITE_FONT_WEIGHT_MEDIUM, 12.0)?,
            semibold_12: make("Microsoft YaHei UI", DWRITE_FONT_WEIGHT_SEMI_BOLD, 12.0)?,
            medium_13: make("Microsoft YaHei UI", DWRITE_FONT_WEIGHT_MEDIUM, 13.0)?,
            bold_135: make("Microsoft YaHei UI", DWRITE_FONT_WEIGHT_BOLD, 13.5)?,
            bold_145: make("Microsoft YaHei UI", DWRITE_FONT_WEIGHT_BOLD, 14.5)?,
            emoji_28: make("Segoe UI Emoji", DWRITE_FONT_WEIGHT_NORMAL, 28.0)?,
            caption_symbol: make("Segoe MDL2 Assets", DWRITE_FONT_WEIGHT_NORMAL, 10.0)?,
        })
    }

    fn get(&self, style: TextStyle) -> &IDWriteTextFormat {
        match style {
            TextStyle::Regular11 => &self.regular_11,
            TextStyle::Medium11 => &self.medium_11,
            TextStyle::SemiBold11 => &self.semibold_11,
            TextStyle::Bold11 => &self.bold_11,
            TextStyle::Regular115 => &self.regular_115,
            TextStyle::SemiBold115 => &self.semibold_115,
            TextStyle::Medium12 => &self.medium_12,
            TextStyle::SemiBold12 => &self.semibold_12,
            TextStyle::Medium13 => &self.medium_13,
            TextStyle::Bold135 => &self.bold_135,
            TextStyle::Bold145 => &self.bold_145,
            TextStyle::Emoji28 => &self.emoji_28,
        }
    }
}

pub struct Renderer {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    wic: Option<IWICImagingFactory>,
    formats: TextFormats,
    dc_rt: Option<ID2D1DCRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    app_icon_bitmap: Option<ID2D1Bitmap>,
    app_hicon: HICON,
}

impl Renderer {
    pub fn new(app_hicon: HICON) -> windows::core::Result<Self> {
        let d2d: ID2D1Factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }?;
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }?;
        let wic = unsafe {
            CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
        }
        .ok();
        let formats = TextFormats::new(&dwrite)?;

        Ok(Self {
            d2d,
            dwrite,
            wic,
            formats,
            dc_rt: None,
            brush: None,
            app_icon_bitmap: None,
            app_hicon,
        })
    }

    pub fn drop_render_target(&mut self) {
        self.app_icon_bitmap = None;
        self.brush = None;
        self.dc_rt = None;
    }

    fn make_text_layout(
        &self,
        text: &str,
        style: TextStyle,
        max_width: f32,
        wrap: bool,
    ) -> Option<IDWriteTextLayout> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let fmt = self.formats.get(style);
        let layout = unsafe {
            self.dwrite
                .CreateTextLayout(&wide, fmt, max_width.max(1.0), 4096.0)
        }
        .ok()?;
        unsafe {
            let _ = layout.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
        }
        Some(layout)
    }

    fn ensure_dc_target(&mut self, dpi: f32) -> windows::core::Result<()> {
        if let Some(dc_rt) = &self.dc_rt {
            unsafe {
                dc_rt.SetDpi(dpi, dpi);
            }
            return Ok(());
        }

        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: dpi,
            dpiY: dpi,
            ..Default::default()
        };
        let dc_rt = unsafe { self.d2d.CreateDCRenderTarget(&rt_props) }?;
        unsafe {
            dc_rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            dc_rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
        }
        let brush = unsafe { dc_rt.CreateSolidColorBrush(&rgb(0, 0, 0), None) }?;
        let app_icon_bitmap = self.create_icon_bitmap(&dc_rt);

        self.dc_rt = Some(dc_rt);
        self.brush = Some(brush);
        self.app_icon_bitmap = app_icon_bitmap;
        Ok(())
    }

    fn create_icon_bitmap(&self, rt: &ID2D1RenderTarget) -> Option<ID2D1Bitmap> {
        if self.app_hicon.is_invalid() {
            return None;
        }
        let wic = self.wic.as_ref()?;
        let wic_bmp = unsafe { wic.CreateBitmapFromHICON(self.app_hicon) }.ok()?;
        let converter = unsafe { wic.CreateFormatConverter() }.ok()?;
        unsafe {
            converter
                .Initialize(
                    &wic_bmp,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeMedianCut,
                )
                .ok()?;
            rt.CreateBitmapFromWicBitmap(&converter, None).ok()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text_at(
        &self,
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        text: &str,
        style: TextStyle,
        rect: RectF,
        color: D2D1_COLOR_F,
        wrap: bool,
    ) {
        if let Some(layout) = self.make_text_layout(text, style, rect.width(), wrap) {
            unsafe {
                brush.SetColor(&color);
                rt.DrawTextLayout(
                    Vector2 {
                        X: rect.left,
                        Y: rect.top,
                    },
                    &layout,
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_centered_pill(
        &self,
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        radius: f32,
        bg: D2D1_COLOR_F,
        fg: D2D1_COLOR_F,
        text: &str,
        style: TextStyle,
    ) {
        unsafe {
            brush.SetColor(&bg);
            rt.FillRoundedRectangle(&to_rounded(rect, radius), brush);
        }
        let (tw, th) = self.measure_line(text, style);
        let tx = rect.left + (rect.width() - tw) * 0.5;
        let ty = rect.top + (rect.height() - th) * 0.5;
        self.draw_text_at(
            rt,
            brush,
            text,
            style,
            RectF::from_xywh(tx, ty, tw + 4.0, th + 2.0),
            fg,
            false,
        );
    }

    pub fn render_to_dc(
        &mut self,
        hwnd: HWND,
        hdc: HDC,
        dpi: f32,
        vm: &UiViewModel,
        layout: &ComputedLayout,
        ix: &InteractionState,
    ) -> windows::core::Result<()> {
        let mut rc = RECT::default();
        if !hwnd.is_invalid() {
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
        } else {
            rc = RECT {
                left: 0,
                top: 0,
                right: 580,
                bottom: 680,
            };
        }
        if rc.right <= rc.left || rc.bottom <= rc.top {
            return Ok(());
        }
        self.ensure_dc_target(dpi)?;
        let Some(dc_rt) = self.dc_rt.as_ref() else {
            return Ok(());
        };
        let Some(brush) = self.brush.as_ref() else {
            return Ok(());
        };
        unsafe { dc_rt.BindDC(hdc, &rc) }?;
        let res = self.draw_scene(dc_rt, brush, self.app_icon_bitmap.as_ref(), vm, layout, ix);
        if let Err(ref err) = res
            && err.code() == D2DERR_RECREATE_TARGET
        {
            self.drop_render_target();
        }
        res
    }

    pub fn render_to_paint_dc(
        &mut self,
        hwnd: HWND,
        paint_hdc: HDC,
        dpi: f32,
        vm: &UiViewModel,
        layout: &ComputedLayout,
        ix: &InteractionState,
    ) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w <= 0 || h <= 0 {
            return;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mem_dc = unsafe { CreateCompatibleDC(Some(paint_hdc)) };
        if mem_dc.is_invalid() {
            return;
        }
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let Ok(hbmp) = (unsafe {
            CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
        }) else {
            unsafe {
                let _ = DeleteDC(mem_dc);
            }
            return;
        };

        let old = unsafe { SelectObject(mem_dc, hbmp.into()) };
        if self.render_to_dc(hwnd, mem_dc, dpi, vm, layout, ix).is_ok() {
            unsafe {
                let _ = BitBlt(paint_hdc, 0, 0, w, h, Some(mem_dc), 0, 0, SRCCOPY);
            }
        }
        unsafe {
            SelectObject(mem_dc, old);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(mem_dc);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_scene(
        &self,
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        app_icon: Option<&ID2D1Bitmap>,
        vm: &UiViewModel,
        layout: &ComputedLayout,
        ix: &InteractionState,
    ) -> windows::core::Result<()> {
        unsafe {
            rt.BeginDraw();
            rt.SetTransform(&Matrix3x2::identity());
            rt.Clear(Some(&rgb(0xF1, 0xF5, 0xF9)));
        }

        // 1. Custom Fluent TitleBar
        self.draw_titlebar(rt, brush, app_icon, vm, layout, ix);

        // 2. Scrollable Viewport
        unsafe {
            rt.PushAxisAlignedClip(
                &to_d2d_rect(layout.viewport_rect),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
            rt.SetTransform(&Matrix3x2::translation(
                0.0,
                layout.viewport_rect.top - ix.scroll_y,
            ));
        }

        self.draw_module1(rt, brush, vm, layout, ix);
        self.draw_module2(rt, brush, vm, layout, ix);
        self.draw_module3(rt, brush, layout);

        unsafe {
            rt.SetTransform(&Matrix3x2::identity());
            rt.PopAxisAlignedClip();
        }

        // Scrollbar Thumb (if needed)
        if let Some(thumb) = layout.scrollbar_thumb_rect(ix.scroll_y) {
            let color = if ix.hovered == HitTarget::ScrollbarThumb || ix.pressed == HitTarget::ScrollbarThumb {
                rgba(0x64, 0x74, 0x8B, 0.75)
            } else {
                rgba(0x94, 0xA3, 0xB8, 0.55)
            };
            unsafe {
                brush.SetColor(&color);
                rt.FillRoundedRectangle(&to_rounded(thumb, 2.5), brush);
            }
        }

        // 3. Bottom Bar
        self.draw_bottom_bar(rt, brush, vm, layout);

        unsafe { rt.EndDraw(None, None) }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_titlebar(
        &self,
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        app_icon: Option<&ID2D1Bitmap>,
        vm: &UiViewModel,
        layout: &ComputedLayout,
        ix: &InteractionState,
    ) {
        if let Some(bmp) = app_icon {
            unsafe {
                rt.DrawBitmap(
                    bmp,
                    Some(&to_d2d_rect(layout.title_icon_rect)),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
        }

        let (_, th) = self.measure_line(constants::APP_NAME, TextStyle::Regular115);
        let ty = (layout.titlebar_rect.height() - th) * 0.5;
        self.draw_text_at(
            rt,
            brush,
            constants::APP_NAME,
            TextStyle::Regular115,
            RectF::from_xywh(layout.title_text_rect.left, ty, layout.title_text_rect.width(), th),
            rgb(0x1E, 0x29, 0x3B),
            false,
        );

        let cap_btns = [
            (HitTarget::TitleMin, layout.btn_min_rect, "\u{E921}", false),
            (
                HitTarget::TitleMax,
                layout.btn_max_rect,
                if vm.is_maximized { "\u{E923}" } else { "\u{E922}" },
                false,
            ),
            (HitTarget::TitleClose, layout.btn_close_rect, "\u{E8BB}", true),
        ];

        for (target, rect, glyph, is_close) in cap_btns {
            let hovered = ix.hovered == target;
            let pressed = ix.pressed == target;
            if is_close && (hovered || pressed) {
                let bg = if pressed { rgb(0xB3, 0x24, 0x18) } else { rgb(0xC4, 0x2B, 0x1C) };
                unsafe {
                    brush.SetColor(&bg);
                    rt.FillRectangle(&to_d2d_rect(rect), brush);
                }
            } else if hovered || pressed {
                let bg = if pressed { rgba(0x00, 0x00, 0x00, 0.08) } else { rgba(0x00, 0x00, 0x00, 0.05) };
                unsafe {
                    brush.SetColor(&bg);
                    rt.FillRectangle(&to_d2d_rect(rect), brush);
                }
            }

            let fg = if is_close && (hovered || pressed) {
                rgb(0xFF, 0xFF, 0xFF)
            } else {
                rgb(0x33, 0x41, 0x55)
            };

            let wide: Vec<u16> = glyph.encode_utf16().collect();
            if let Ok(tl) = unsafe {
                self.dwrite
                    .CreateTextLayout(&wide, &self.formats.caption_symbol, rect.width(), rect.height())
            } {
                let mut m = DWRITE_TEXT_METRICS::default();
                if unsafe { tl.GetMetrics(&mut m) }.is_ok() {
                    let gx = rect.left + (rect.width() - m.width) * 0.5;
                    let gy = rect.top + (rect.height() - m.height) * 0.5;
                    unsafe {
                        brush.SetColor(&fg);
                        rt.DrawTextLayout(
                            Vector2 { X: gx, Y: gy },
                            &tl,
                            brush,
                            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                        );
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_card(
        &self,
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        radius: f32,
        bg: D2D1_COLOR_F,
        border: D2D1_COLOR_F,
        border_width: f32,
    ) {
        let rr = to_rounded(rect, radius);
        unsafe {
            brush.SetColor(&bg);
            rt.FillRoundedRectangle(&rr, brush);
            brush.SetColor(&border);
            rt.DrawRoundedRectangle(&rr, brush, border_width, None);
        }
    }

    fn draw_module1(
        &self,
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        vm: &UiViewModel,
        layout: &ComputedLayout,
        ix: &InteractionState,
    ) {
        self.draw_card(rt, brush, layout.mod1_card, 8.0, rgb(0xFF, 0xFF, 0xFF), rgb(0xE2, 0xE8, 0xF0), 1.0);

        self.draw_text_at(
            rt,
            brush,
            "当前状态：",
            TextStyle::Bold135,
            layout.mod1_heading_rect,
            rgb(0x33, 0x41, 0x55),
            false,
        );

        let (rt_bg, rt_fg) = match vm.patch_state.status {
            PatchStatus::Patched => (rgb(0xDC, 0xFC, 0xE7), rgb(0x15, 0x80, 0x3D)),
            PatchStatus::NotRunning | PatchStatus::WaitingModule | PatchStatus::Patching => {
                (rgb(0xF1, 0xF5, 0xF9), rgb(0x64, 0x74, 0x8B))
            }
            PatchStatus::Unsupported => (rgb(0xFE, 0xF3, 0xC7), rgb(0xB4, 0x53, 0x09)),
            PatchStatus::AccessDenied | PatchStatus::Error => (rgb(0xFE, 0xE2, 0xE2), rgb(0xDC, 0x26, 0x26)),
        };
        self.draw_centered_pill(
            rt,
            brush,
            layout.mod1_realtime_pill,
            5.0,
            rt_bg,
            rt_fg,
            vm.realtime_tag_text(),
            TextStyle::Medium11,
        );

        // Button: 检测
        let rescan_bg = if ix.pressed == HitTarget::BtnRescan {
            rgb(0xE2, 0xE8, 0xF0)
        } else if ix.hovered == HitTarget::BtnRescan {
            rgb(0xF1, 0xF5, 0xF9)
        } else {
            rgb(0xF8, 0xFA, 0xFC)
        };
        self.draw_card(rt, brush, layout.btn_rescan, 5.0, rescan_bg, rgb(0xCB, 0xD5, 0xE1), 1.0);
        self.draw_centered_pill(
            rt,
            brush,
            layout.btn_rescan,
            5.0,
            rgba(0, 0, 0, 0.0),
            rgb(0x0F, 0x17, 0x2A),
            "🔄 检测",
            TextStyle::Medium12,
        );

        // Button: 启动 OneNote
        let launch_bg = if ix.pressed == HitTarget::BtnLaunch {
            rgb(0x00, 0x4E, 0x9E)
        } else if ix.hovered == HitTarget::BtnLaunch {
            rgb(0x00, 0x59, 0xB3)
        } else {
            rgb(0x00, 0x66, 0xCC)
        };
        self.draw_centered_pill(
            rt,
            brush,
            layout.btn_launch,
            5.0,
            launch_bg,
            rgb(0xFF, 0xFF, 0xFF),
            "🚀 启动 OneNote",
            TextStyle::SemiBold12,
        );

        // Inner status box
        self.draw_card(rt, brush, layout.mod1_inner_box, 6.0, rgb(0xF8, 0xFA, 0xFC), rgb(0xE2, 0xE8, 0xF0), 1.0);

        self.draw_text_at(
            rt,
            brush,
            vm.status_emoji(),
            TextStyle::Emoji28,
            layout.mod1_emoji_rect,
            rgb(0x0F, 0x17, 0x2A),
            false,
        );

        let title_fg = match vm.patch_state.status {
            PatchStatus::Patched | PatchStatus::WaitingModule | PatchStatus::Patching => rgb(0x0F, 0x17, 0x2A),
            PatchStatus::NotRunning => rgb(0x64, 0x74, 0x8B),
            PatchStatus::Unsupported => rgb(0xB4, 0x53, 0x09),
            PatchStatus::AccessDenied | PatchStatus::Error => rgb(0xDC, 0x26, 0x26),
        };
        self.draw_text_at(
            rt,
            brush,
            vm.status_title(),
            TextStyle::Bold145,
            layout.mod1_title_rect,
            title_fg,
            false,
        );

        if let (Some(pill_rect), Some(pill_text)) = (layout.mod1_badge_pill, vm.status_pill_text()) {
            let (p_bg, p_fg) = if vm.patch_state.status == PatchStatus::Unsupported {
                (rgb(0xFE, 0xF3, 0xC7), rgb(0xB4, 0x53, 0x09))
            } else {
                (rgb(0xDC, 0xFC, 0xE7), rgb(0x15, 0x80, 0x3D))
            };
            self.draw_centered_pill(rt, brush, pill_rect, 8.0, p_bg, p_fg, &pill_text, TextStyle::Bold11);
        }

        self.draw_text_at(
            rt,
            brush,
            &vm.status_subtitle(),
            TextStyle::Regular115,
            layout.mod1_subtitle_rect,
            rgb(0x47, 0x55, 0x69),
            true,
        );

        // Metrics row
        let patched_fg = match vm.patch_state.status {
            PatchStatus::Patched => rgb(0x15, 0x80, 0x3D),
            PatchStatus::NotRunning => rgb(0x64, 0x74, 0x8B),
            PatchStatus::WaitingModule | PatchStatus::Patching => rgb(0xD9, 0x77, 0x06),
            PatchStatus::Unsupported => rgb(0xB4, 0x53, 0x09),
            PatchStatus::AccessDenied | PatchStatus::Error => rgb(0xDC, 0x26, 0x26),
        };

        let proc_val = vm.metric_process_text();
        let mod_val = vm.metric_module_text();
        let patched_val = vm.metric_patched_text();
        let segments = [
            ("目标：", TextStyle::Regular115, rgb(0x64, 0x74, 0x8B), 0.0f32),
            (&proc_val, TextStyle::SemiBold115, rgb(0x33, 0x41, 0x55), 8.0),
            ("模块：", TextStyle::Regular115, rgb(0x64, 0x74, 0x8B), 0.0),
            (&mod_val, TextStyle::SemiBold115, rgb(0x33, 0x41, 0x55), 8.0),
            (&patched_val, TextStyle::SemiBold115, patched_fg, 0.0),
        ];

        let mut sx = layout.mod1_metrics_left_rect.left;
        let mut sy = layout.mod1_metrics_left_rect.top;
        let max_right = layout.mod1_metrics_left_rect.right;
        let (_, line_h) = self.measure_line("目标", TextStyle::Regular115);

        for (seg_text, style, color, gap_after) in segments {
            let (sw, sh) = self.measure_line(seg_text, style);
            if sx > layout.mod1_metrics_left_rect.left && sx + sw > max_right {
                sx = layout.mod1_metrics_left_rect.left;
                sy += line_h + 2.0;
            }
            self.draw_text_at(
                rt,
                brush,
                seg_text,
                style,
                RectF::from_xywh(sx, sy, (max_right - sx).max(sw), sh),
                color,
                false,
            );
            sx += sw + gap_after;
        }

        self.draw_text_at(
            rt,
            brush,
            &vm.pid_tag_text(),
            TextStyle::Regular11,
            layout.mod1_pid_tag_rect,
            rgb(0x94, 0xA3, 0xB8),
            false,
        );
    }

    fn draw_checkbox(&self, rt: &ID2D1RenderTarget, brush: &ID2D1SolidColorBrush, rect: RectF, checked: bool) {
        if checked {
            self.draw_card(rt, brush, rect, 3.5, rgb(0x25, 0x63, 0xEB), rgb(0x25, 0x63, 0xEB), 1.0);
            let p1 = Vector2 {
                X: rect.left + 4.0,
                Y: rect.top + 8.8,
            };
            let p2 = Vector2 {
                X: rect.left + 7.2,
                Y: rect.top + 12.0,
            };
            let p3 = Vector2 {
                X: rect.left + 13.0,
                Y: rect.top + 5.2,
            };
            unsafe {
                brush.SetColor(&rgb(0xFF, 0xFF, 0xFF));
                rt.DrawLine(p1, p2, brush, 1.8, None);
                rt.DrawLine(p2, p3, brush, 1.8, None);
            }
        } else {
            self.draw_card(rt, brush, rect, 3.5, rgb(0xFF, 0xFF, 0xFF), rgb(0x94, 0xA3, 0xB8), 1.5);
        }
    }

    fn draw_module2(
        &self,
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        vm: &UiViewModel,
        layout: &ComputedLayout,
        ix: &InteractionState,
    ) {
        self.draw_card(rt, brush, layout.mod2_card, 8.0, rgb(0xFF, 0xFF, 0xFF), rgb(0xE2, 0xE8, 0xF0), 1.0);

        self.draw_text_at(
            rt,
            brush,
            "常驻与启动偏好",
            TextStyle::Bold135,
            layout.pref_heading_rect,
            rgb(0x33, 0x41, 0x55),
            false,
        );
        self.draw_centered_pill(
            rt,
            brush,
            layout.mod2_mode_pill,
            4.0,
            rgb(0xEF, 0xF6, 0xFF),
            rgb(0x1D, 0x4E, 0xD8),
            vm.active_mode_pill_text(),
            TextStyle::SemiBold11,
        );

        // AutoStart
        let as_bg = if ix.hovered == HitTarget::CardAutoStart {
            rgb(0xF1, 0xF5, 0xF9)
        } else {
            rgb(0xF8, 0xFA, 0xFC)
        };
        self.draw_card(rt, brush, layout.card_auto_start, 6.0, as_bg, rgb(0xE2, 0xE8, 0xF0), 1.0);
        self.draw_checkbox(rt, brush, layout.chk_auto_start_rect, vm.auto_start);
        self.draw_text_at(
            rt,
            brush,
            "开机自动启动 (后台常驻)",
            TextStyle::Medium13,
            layout.auto_start_title_rect,
            rgb(0x0F, 0x17, 0x2A),
            false,
        );
        self.draw_text_at(
            rt,
            brush,
            "Windows 登录后自动静默常驻系统托盘",
            TextStyle::Regular11,
            layout.auto_start_sub_rect,
            rgb(0x64, 0x74, 0x8B),
            false,
        );
        self.draw_centered_pill(
            rt,
            brush,
            layout.auto_start_pill,
            5.0,
            if vm.auto_start { rgb(0xDC, 0xFC, 0xE7) } else { rgb(0xF1, 0xF5, 0xF9) },
            if vm.auto_start { rgb(0x15, 0x80, 0x3D) } else { rgb(0x64, 0x74, 0x8B) },
            if vm.auto_start { "✔ 已开启" } else { "⚪ 已关闭" },
            TextStyle::SemiBold115,
        );

        // MinimizeToTray
        let mt_bg = if ix.hovered == HitTarget::CardMinimize {
            rgb(0xF1, 0xF5, 0xF9)
        } else {
            rgb(0xF8, 0xFA, 0xFC)
        };
        self.draw_card(rt, brush, layout.card_minimize, 6.0, mt_bg, rgb(0xE2, 0xE8, 0xF0), 1.0);
        self.draw_checkbox(rt, brush, layout.chk_minimize_rect, vm.minimize_to_tray);
        self.draw_text_at(
            rt,
            brush,
            "关闭窗口时最小化到系统托盘",
            TextStyle::Medium13,
            layout.minimize_title_rect,
            rgb(0x0F, 0x17, 0x2A),
            false,
        );
        self.draw_text_at(
            rt,
            brush,
            "点击右上角关闭时不退出，在托盘保持拦截",
            TextStyle::Regular11,
            layout.minimize_sub_rect,
            rgb(0x64, 0x74, 0x8B),
            false,
        );
        self.draw_centered_pill(
            rt,
            brush,
            layout.minimize_pill,
            5.0,
            if vm.minimize_to_tray { rgb(0xDC, 0xFC, 0xE7) } else { rgb(0xF1, 0xF5, 0xF9) },
            if vm.minimize_to_tray { rgb(0x15, 0x80, 0x3D) } else { rgb(0x64, 0x74, 0x8B) },
            if vm.minimize_to_tray { "✔ 已开启" } else { "⚪ 已关闭" },
            TextStyle::SemiBold115,
        );
    }

    fn draw_module3(
        &self,
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        layout: &ComputedLayout,
    ) {
        self.draw_card(rt, brush, layout.mod3_card, 8.0, rgb(0xFF, 0xFF, 0xFF), rgb(0xE2, 0xE8, 0xF0), 1.0);
        self.draw_text_at(
            rt,
            brush,
            "说明与更新日志：",
            TextStyle::Bold135,
            layout.mod3_heading_rect,
            rgb(0x33, 0x41, 0x55),
            false,
        );

        self.draw_card(rt, brush, layout.mod3_inner_box, 6.0, rgb(0xF8, 0xFA, 0xFC), rgb(0xE2, 0xE8, 0xF0), 1.0);

        self.draw_text_at(
            rt,
            brush,
            "原项目：https://github.com/zhmjx/FuckCalibri",
            TextStyle::Regular115,
            layout.mod3_orig_url_rect,
            rgb(0x64, 0x74, 0x8B),
            false,
        );
        self.draw_text_at(
            rt,
            brush,
            "本项目：Rust (win-x64) 原生独立单文件版 v3.0",
            TextStyle::SemiBold115,
            layout.mod3_rust_info_rect,
            rgb(0x33, 0x41, 0x55),
            false,
        );

        unsafe {
            brush.SetColor(&rgb(0xE2, 0xE8, 0xF0));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: layout.mod3_orig_url_rect.left,
                    top: layout.mod3_div1_y,
                    right: layout.mod3_orig_url_rect.right,
                    bottom: layout.mod3_div1_y + 1.0,
                },
                brush,
            );
        }

        self.draw_text_at(
            rt,
            brush,
            "主要改进与修复记录：",
            TextStyle::SemiBold115,
            layout.mod3_bullets_title_rect,
            rgb(0x33, 0x41, 0x55),
            false,
        );

        for (bullet, &rect) in CHANGELOG_BULLETS.iter().zip(layout.mod3_bullet_rects.iter()) {
            self.draw_text_at(rt, brush, bullet, TextStyle::Regular11, rect, rgb(0x47, 0x55, 0x69), true);
        }

        unsafe {
            brush.SetColor(&rgb(0xE2, 0xE8, 0xF0));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: layout.mod3_orig_url_rect.left,
                    top: layout.mod3_div2_y,
                    right: layout.mod3_orig_url_rect.right,
                    bottom: layout.mod3_div2_y + 1.0,
                },
                brush,
            );
        }

        self.draw_text_at(
            rt,
            brush,
            "支持启动参数：",
            TextStyle::SemiBold115,
            layout.mod3_args_title_rect,
            rgb(0x33, 0x41, 0x55),
            false,
        );

        for (arg, &rect) in LAUNCH_ARG_BULLETS.iter().zip(layout.mod3_arg_rects.iter()) {
            self.draw_text_at(rt, brush, arg, TextStyle::Regular11, rect, rgb(0x64, 0x74, 0x8B), true);
        }
    }

    fn draw_bottom_bar(
        &self,
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        vm: &UiViewModel,
        layout: &ComputedLayout,
    ) {
        unsafe {
            brush.SetColor(&rgb(0xFF, 0xFF, 0xFF));
            rt.FillRectangle(&to_d2d_rect(layout.bottom_bar_rect), brush);
            brush.SetColor(&rgb(0xE2, 0xE8, 0xF0));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: layout.bottom_bar_rect.left,
                    top: layout.bottom_bar_rect.top,
                    right: layout.bottom_bar_rect.right,
                    bottom: layout.bottom_bar_rect.top + 1.0,
                },
                brush,
            );
        }

        let dot_color = match vm.patch_state.status {
            PatchStatus::Patched => rgb(0x10, 0xB9, 0x81),
            PatchStatus::NotRunning => rgb(0x94, 0xA3, 0xB8),
            PatchStatus::WaitingModule | PatchStatus::Patching | PatchStatus::Unsupported => {
                rgb(0xF5, 0x9E, 0x0B)
            }
            PatchStatus::AccessDenied | PatchStatus::Error => rgb(0xEF, 0x44, 0x44),
        };
        unsafe {
            brush.SetColor(&dot_color);
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 {
                        X: layout.bottom_dot_center.0,
                        Y: layout.bottom_dot_center.1,
                    },
                    radiusX: 3.5,
                    radiusY: 3.5,
                },
                brush,
            );
        }

        self.draw_text_at(
            rt,
            brush,
            &vm.bottom_status_text(),
            TextStyle::Regular115,
            layout.bottom_status_rect,
            rgb(0x33, 0x41, 0x55),
            false,
        );

        let mem_str = format!("工作集: {:.1} MB", vm.working_set_mb);
        self.draw_text_at(
            rt,
            brush,
            &mem_str,
            TextStyle::Regular11,
            layout.bottom_mem_rect,
            rgb(0x64, 0x74, 0x8B),
            false,
        );

        let ver_str = format!("{} v{}", constants::FOOTER_APP_NAME, constants::APP_VERSION);
        self.draw_text_at(
            rt,
            brush,
            &ver_str,
            TextStyle::Regular11,
            layout.bottom_ver_rect,
            rgb(0x94, 0xA3, 0xB8),
            false,
        );
    }
}

impl TextMeasurer for Renderer {
    fn measure_line(&self, text: &str, style: TextStyle) -> (f32, f32) {
        let Some(layout) = self.make_text_layout(text, style, 4096.0, false) else {
            return (0.0, 16.0);
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if unsafe { layout.GetMetrics(&mut metrics) }.is_ok() {
            (metrics.widthIncludingTrailingWhitespace.ceil(), metrics.height.ceil())
        } else {
            (0.0, 16.0)
        }
    }

    fn measure_wrapped(&self, text: &str, style: TextStyle, max_width: f32) -> (f32, f32) {
        let Some(layout) = self.make_text_layout(text, style, max_width, true) else {
            return (max_width, 16.0);
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if unsafe { layout.GetMetrics(&mut metrics) }.is_ok() {
            (metrics.widthIncludingTrailingWhitespace.ceil(), metrics.height.ceil())
        } else {
            (max_width, 16.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::PatchStateInfo;
    use crate::ui::layout::{DEFAULT_HEIGHT, DEFAULT_WIDTH, compute_layout};
    use windows::Win32::Graphics::Gdi::CreateCompatibleDC;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    #[test]
    fn renders_offscreen_dc_without_error() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut renderer = Renderer::new(HICON::default()).expect("Renderer::new failed");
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
            working_set_mb: 12.3,
            is_maximized: false,
        };
        let layout = compute_layout(DEFAULT_WIDTH, DEFAULT_HEIGHT, &vm, &renderer);
        let ix = InteractionState {
            hovered: HitTarget::None,
            pressed: HitTarget::None,
            scroll_y: 0.0,
        };

        let w = 580i32;
        let h = 680i32;
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let hdc = unsafe { CreateCompatibleDC(None) };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let hbmp = unsafe { CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }
            .expect("CreateDIBSection failed");
        let old = unsafe { SelectObject(hdc, hbmp.into()) };

        renderer
            .render_to_dc(HWND::default(), hdc, 96.0, &vm, &layout, &ix)
            .expect("render_to_dc failed");

        let slice = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize) };
        // Pixel (10, 10) is window background #F1F5F9 => BGR = F9, F5, F1
        let idx = ((10 * w + 10) * 4) as usize;
        assert_eq!((slice[idx + 2], slice[idx + 1], slice[idx]), (0xF1, 0xF5, 0xF9));

        unsafe {
            SelectObject(hdc, old);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc);
        }
    }
}
