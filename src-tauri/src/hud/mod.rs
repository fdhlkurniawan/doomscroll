use std::ffi::OsStr;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, RecvTimeoutError, Sender};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GdiFlush,
    GetDC, ReleaseDC, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER,
    ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetSystemMetrics,
    PeekMessageW, RegisterClassExW, ShowWindow, TranslateMessage, UpdateLayeredWindow, CS_HREDRAW,
    CS_VREDRAW, MSG, PM_REMOVE, SM_CXSCREEN, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WNDCLASSEXW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::config::AppProfile;

pub const HUD_WIDTH: i32 = 312;
pub const HUD_HEIGHT: i32 = 44;
pub const HUD_TOP_MARGIN: i32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudAccent {
    Purple,
    Blue,
    Emerald,
    Amber,
    Red,
}

impl HudAccent {
    fn rgb(self) -> (u8, u8, u8) {
        match self {
            HudAccent::Purple => (168, 85, 247),
            HudAccent::Blue => (59, 130, 246),
            HudAccent::Emerald => (16, 185, 129),
            HudAccent::Amber => (245, 158, 11),
            HudAccent::Red => (239, 68, 68),
        }
    }

    pub fn for_profile(profile: AppProfile) -> Self {
        match profile {
            AppProfile::ShortVideo => HudAccent::Purple,
            AppProfile::Reading => HudAccent::Blue,
            AppProfile::YouTube => HudAccent::Red,
            AppProfile::MediaPlayer => HudAccent::Emerald,
            AppProfile::Presentation => HudAccent::Amber,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HudMessage {
    pub title: String,
    pub subtitle: String,
    pub accent: HudAccent,
    pub duration_ms: u64,
}

enum HudCommand {
    Show(HudMessage),
    Hide,
    Shutdown,
}

/// Pure-Rust premultiplied BGRA rounded-pill rasterizer (`0` WebView2, ~55 KB RGBA buffer).
/// Renders an anti-aliased Obsidian pill (`#16181F`), subtle `1 px` rim highlight, and accent dot.
pub fn render_pill_bgra(width: usize, height: usize, accent: HudAccent) -> Vec<u8> {
    let mut buf = vec![0u8; width * height * 4];
    let hw = width as f32 * 0.5;
    let hh = height as f32 * 0.5;
    let radius = hh - 1.0;
    let inner_hw = hw - radius - 1.0;
    let (ar, ag, ab) = accent.rgb();
    let dot_cx = 22.0f32;
    let dot_cy = hh;
    let dot_r = 4.6f32;

    for y in 0..height {
        let py = y as f32 + 0.5;
        let dy = (py - hh).abs();
        for x in 0..width {
            let px = x as f32 + 0.5;
            let dx = (px - hw).abs() - inner_hw;
            let qx = dx.max(0.0);
            let sd = qx.hypot(dy) + dx.min(0.0) - radius;

            let coverage = (0.5 - sd).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                continue;
            }

            // Base Obsidian fill (#16181F, alpha ~0.92) + subtle 1 px rim highlight
            let rim = (1.0 - (sd + 0.6).abs()).clamp(0.0, 1.0) * 0.17;
            let mut r = 22.0 * (1.0 - rim) + 255.0 * rim;
            let mut g = 24.0 * (1.0 - rim) + 255.0 * rim;
            let mut b = 31.0 * (1.0 - rim) + 255.0 * rim;
            let a = (0.93 + rim * 0.07).min(1.0) * coverage;

            // Soft accent dot on left side
            let dot_sd = (px - dot_cx).hypot(py - dot_cy) - dot_r;
            let dot_cov = (0.5 - dot_sd).clamp(0.0, 1.0);
            if dot_cov > 0.0 {
                r = r * (1.0 - dot_cov) + ar as f32 * dot_cov;
                g = g * (1.0 - dot_cov) + ag as f32 * dot_cov;
                b = b * (1.0 - dot_cov) + ab as f32 * dot_cov;
            }

            // Premultiplied BGRA
            let i = (y * width + x) * 4;
            buf[i] = (b * a).round().clamp(0.0, 255.0) as u8;
            buf[i + 1] = (g * a).round().clamp(0.0, 255.0) as u8;
            buf[i + 2] = (r * a).round().clamp(0.0, 255.0) as u8;
            buf[i + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    buf
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

unsafe fn blend_gdi_text_into_bgra(
    dst: &mut [u8],
    width: i32,
    height: i32,
    text: &str,
    font_px: i32,
    weight: i32,
    rect: RECT,
    color_rgb: (u8, u8, u8),
) {
    let screen_dc = GetDC(None);
    let mem_dc = CreateCompatibleDC(Some(screen_dc));
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut core::ffi::c_void = null_mut();
    let Ok(hbm) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
    else {
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        return;
    };
    let old_bm = SelectObject(mem_dc, hbm.into());

    let face = to_wide("Segoe UI");
    let hfont = CreateFontW(
        -font_px,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        ANTIALIASED_QUALITY,
        (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
        PCWSTR(face.as_ptr()),
    );
    let old_font = SelectObject(mem_dc, hfont.into());

    let _ = SetBkMode(mem_dc, TRANSPARENT);
    let _ = SetTextColor(mem_dc, COLORREF(0x00FFFFFF));
    let mut wide = to_wide(text);
    let wide_len = wide.len().saturating_sub(1);
    let mut draw_rect = rect;
    let _ = DrawTextW(
        mem_dc,
        &mut wide[..wide_len],
        &mut draw_rect,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    let _ = GdiFlush();

    let count = (width * height) as usize;
    let scratch = std::slice::from_raw_parts(bits_ptr as *const u8, count * 4);
    let (cr, cg, cb) = color_rgb;

    for idx in 0..count {
        let lum = scratch[idx * 4]; // white text on black scratch DIB
        if lum == 0 {
            continue;
        }
        let ta = lum as f32 / 255.0;
        let i = idx * 4;
        let db = dst[i] as f32;
        let dg = dst[i + 1] as f32;
        let dr = dst[i + 2] as f32;
        let da = dst[i + 3] as f32 / 255.0;

        let out_a = ta + da * (1.0 - ta);
        dst[i] = (cb as f32 * ta + db * (1.0 - ta)).round().clamp(0.0, 255.0) as u8;
        dst[i + 1] = (cg as f32 * ta + dg * (1.0 - ta)).round().clamp(0.0, 255.0) as u8;
        dst[i + 2] = (cr as f32 * ta + dr * (1.0 - ta)).round().clamp(0.0, 255.0) as u8;
        dst[i + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    let _ = SelectObject(mem_dc, old_font);
    let _ = DeleteObject(hfont.into());
    let _ = SelectObject(mem_dc, old_bm);
    let _ = DeleteObject(hbm.into());
    let _ = DeleteDC(mem_dc);
    ReleaseDC(None, screen_dc);
}

unsafe fn push_layered_surface(hwnd: HWND, bgra: &[u8], width: i32, height: i32, alpha: u8) {
    let screen_w = GetSystemMetrics(SM_CXSCREEN).max(width);
    let x = (screen_w - width) / 2;
    let y = HUD_TOP_MARGIN;

    let screen_dc = GetDC(None);
    let mem_dc = CreateCompatibleDC(Some(screen_dc));
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut core::ffi::c_void = null_mut();
    let Ok(hbm) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
    else {
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        return;
    };
    let dst = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, bgra.len());
    dst.copy_from_slice(bgra);
    let old_bm = SelectObject(mem_dc, hbm.into());

    let pt_dst = POINT { x, y };
    let pt_src = POINT { x: 0, y: 0 };
    let sz = SIZE {
        cx: width,
        cy: height,
    };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };

    let _ = UpdateLayeredWindow(
        hwnd,
        Some(screen_dc),
        Some(&pt_dst),
        Some(&sz),
        Some(mem_dc),
        Some(&pt_src),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    );

    let _ = SelectObject(mem_dc, old_bm);
    let _ = DeleteObject(hbm.into());
    let _ = DeleteDC(mem_dc);
    ReleaseDC(None, screen_dc);
}

unsafe extern "system" fn hud_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn drain_messages() {
    let mut msg = MSG::default();
    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

fn run_hud_thread(rx: crossbeam_channel::Receiver<HudCommand>) {
    let hwnd = unsafe {
        let hmodule = match GetModuleHandleW(None) {
            Ok(h) => h,
            Err(_) => return,
        };
        let hinstance = HINSTANCE(hmodule.0);
        let class_name = to_wide("DoomScrollTopCenterHud");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(hud_wnd_proc),
            hInstance: hinstance,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);

        let title = to_wide("DoomScroll HUD");
        let screen_w = GetSystemMetrics(SM_CXSCREEN).max(HUD_WIDTH);
        let x = (screen_w - HUD_WIDTH) / 2;

        match CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP,
            x,
            HUD_TOP_MARGIN,
            HUD_WIDTH,
            HUD_HEIGHT,
            None,
            None,
            Some(hinstance),
            None,
        ) {
            Ok(h) => h,
            Err(err) => {
                tracing::warn!(%err, "Gagal membuat Native Win32 HUD");
                return;
            }
        }
    };

    let mut active_buf: Vec<u8> = Vec::new();
    let mut anim_start: Option<Instant> = None;
    let mut hold_ms: u64 = 1500;
    let fade_in_ms: f32 = 150.0;
    let fade_out_ms: f32 = 240.0;

    let render_msg = |msg: &HudMessage| -> Vec<u8> {
        let mut buf = render_pill_bgra(HUD_WIDTH as usize, HUD_HEIGHT as usize, msg.accent);
        let line = if msg.subtitle.is_empty() {
            msg.title.clone()
        } else {
            format!("{}  ·  {}", msg.title, msg.subtitle)
        };
        unsafe {
            blend_gdi_text_into_bgra(
                &mut buf,
                HUD_WIDTH,
                HUD_HEIGHT,
                &msg.title,
                13,
                FW_SEMIBOLD.0 as i32,
                RECT {
                    left: 36,
                    top: 0,
                    right: HUD_WIDTH - 14,
                    bottom: HUD_HEIGHT,
                },
                (250, 250, 250),
            );
            if !msg.subtitle.is_empty() {
                // Measure rough title placement using clean two-zone alignment on the right
                let est_title_w = (msg.title.chars().count() as i32 * 7 + 14).min(130);
                let sep_x = (36 + est_title_w).min(HUD_WIDTH - 145);
                let _ = line;
                blend_gdi_text_into_bgra(
                    &mut buf,
                    HUD_WIDTH,
                    HUD_HEIGHT,
                    &format!("·  {}", msg.subtitle),
                    12,
                    FW_NORMAL.0 as i32,
                    RECT {
                        left: sep_x,
                        top: 0,
                        right: HUD_WIDTH - 14,
                        bottom: HUD_HEIGHT,
                    },
                    (176, 182, 194),
                );
            }
        }
        buf
    };

    loop {
        unsafe { drain_messages() };

        if anim_start.is_none() {
            // Sleep completely at 0% CPU when hidden
            match rx.recv() {
                Ok(HudCommand::Show(msg)) => {
                    active_buf = render_msg(&msg);
                    hold_ms = msg.duration_ms.max(400);
                    anim_start = Some(Instant::now());
                    unsafe {
                        push_layered_surface(hwnd, &active_buf, HUD_WIDTH, HUD_HEIGHT, 16);
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    }
                }
                Ok(HudCommand::Hide) => {}
                Ok(HudCommand::Shutdown) | Err(_) => break,
            }
            continue;
        }

        // Active fade animation loop (~60 Hz only during the ~1.9 s toast lifetime)
        match rx.recv_timeout(Duration::from_millis(16)) {
            Ok(HudCommand::Show(msg)) => {
                active_buf = render_msg(&msg);
                hold_ms = msg.duration_ms.max(400);
                anim_start = Some(Instant::now());
                unsafe {
                    push_layered_surface(hwnd, &active_buf, HUD_WIDTH, HUD_HEIGHT, 24);
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
            }
            Ok(HudCommand::Hide) => {
                anim_start = None;
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
            Ok(HudCommand::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                if let Some(start) = anim_start {
                    let elapsed = start.elapsed().as_secs_f32() * 1000.0;
                    let total = fade_in_ms + hold_ms as f32 + fade_out_ms;
                    if elapsed >= total {
                        anim_start = None;
                        unsafe {
                            let _ = ShowWindow(hwnd, SW_HIDE);
                        }
                    } else {
                        let alpha_f = if elapsed < fade_in_ms {
                            elapsed / fade_in_ms
                        } else if elapsed < fade_in_ms + hold_ms as f32 {
                            1.0
                        } else {
                            1.0 - (elapsed - fade_in_ms - hold_ms as f32) / fade_out_ms
                        };
                        let alpha = (alpha_f.clamp(0.0, 1.0) * 255.0).round() as u8;
                        unsafe {
                            push_layered_surface(hwnd, &active_buf, HUD_WIDTH, HUD_HEIGHT, alpha);
                        }
                    }
                }
            }
        }
    }

    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
        let _ = DestroyWindow(hwnd);
        let _ = null::<u8>();
    }
}

/// Top-Center Native Win32 Layered HUD controller (0 WebView2, click-through, no-focus).
pub struct TopCenterHud {
    tx: Option<Sender<HudCommand>>,
    handle: Option<JoinHandle<()>>,
}

impl Default for TopCenterHud {
    fn default() -> Self {
        Self::new()
    }
}

impl TopCenterHud {
    pub fn new() -> Self {
        let (tx, rx) = bounded(8);
        let handle = thread::Builder::new()
            .name("doomscroll-hud".into())
            .spawn(move || run_hud_thread(rx))
            .ok();
        Self {
            tx: Some(tx),
            handle,
        }
    }

    #[cfg(test)]
    pub fn disabled() -> Self {
        Self {
            tx: None,
            handle: None,
        }
    }

    pub fn show(&self, title: impl Into<String>, subtitle: impl Into<String>, accent: HudAccent) {
        if let Some(tx) = &self.tx {
            let _ = tx.try_send(HudCommand::Show(HudMessage {
                title: title.into(),
                subtitle: subtitle.into(),
                accent,
                duration_ms: 1500,
            }));
        }
    }

    pub fn notify_profile(&self, profile: AppProfile) {
        let (title, sub) = profile.hud_summary();
        self.show(title, sub, HudAccent::for_profile(profile));
    }

    pub fn hide(&self) {
        if let Some(tx) = &self.tx {
            let _ = tx.try_send(HudCommand::Hide);
        }
    }

    pub fn shutdown(&mut self) {
        if let Some(tx) = self.tx.take() {
            let _ = tx.try_send(HudCommand::Shutdown);
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for TopCenterHud {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_rasterizer_has_transparent_corners_opaque_center_and_premultiplied_alpha() {
        let w = HUD_WIDTH as usize;
        let h = HUD_HEIGHT as usize;
        let buf = render_pill_bgra(w, h, HudAccent::Purple);
        assert_eq!(buf.len(), w * h * 4);

        // Top-left corner outside rounded capsule must be completely transparent
        assert_eq!(buf[3], 0);
        // Center pixel inside pill must be mostly opaque
        let center_idx = ((h / 2) * w + (w / 2)) * 4;
        assert!(buf[center_idx + 3] > 200);
        // Dot pixel at x=22, y=22 must carry strong purple accent
        let dot_idx = ((h / 2) * w + 22) * 4;
        assert!(buf[dot_idx + 2] > buf[dot_idx + 1], "purple dot red > green");
        // Premultiplied invariant: color channels <= alpha everywhere
        for px in buf.chunks_exact(4) {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
        }
    }
}
