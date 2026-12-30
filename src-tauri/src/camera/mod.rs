use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use nokhwa::pixel_format::RgbFormat;
use nokhwa::utils::{
    ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType,
    Resolution,
};
use nokhwa::Camera;
use serde::Serialize;

use crate::error::DoomScrollError;

pub const MOTION_GRID_W: usize = 32;
pub const MOTION_GRID_H: usize = 24;
pub const MOTION_GRID_LEN: usize = MOTION_GRID_W * MOTION_GRID_H;

#[derive(Debug, Clone, Serialize)]
pub struct CameraDeviceInfo {
    pub index: u32,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct FormatBenchmarkConfig {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub preferred_format: Option<FrameFormat>,
}

impl Default for FormatBenchmarkConfig {
    fn default() -> Self {
        Self {
            width: 640,
            height: 480,
            fps: 30,
            preferred_format: None,
        }
    }
}

/// Lists available Windows Media Foundation cameras.
pub fn list_cameras() -> Result<Vec<CameraDeviceInfo>, DoomScrollError> {
    let infos = nokhwa::query(ApiBackend::MediaFoundation)
        .map_err(|e| DoomScrollError::Camera(format!("query MSMF cameras: {e}")))?;

    Ok(infos
        .into_iter()
        .enumerate()
        .map(|(fallback_idx, info)| {
            let index = match info.index() {
                CameraIndex::Index(i) => *i,
                CameraIndex::String(_) => fallback_idx as u32,
            };
            CameraDeviceInfo {
                index,
                name: info.human_name().to_string(),
                description: info.description().to_string(),
            }
        })
        .collect())
}

/// Picks the best real camera format from `compatible_camera_formats()` so we never
/// silently downgrade to a broken 1 FPS mode.
pub fn select_best_format(formats: &[CameraFormat], cfg: &FormatBenchmarkConfig) -> Option<CameraFormat> {
    let target_pixels = (cfg.width as i64) * (cfg.height as i64);
    formats
        .iter()
        .copied()
        .filter(|f| {
            cfg.preferred_format
                .map_or(true, |pf| f.format() == pf)
        })
        .min_by_key(|f| {
            let low_fps_penalty = if f.frame_rate() < 15 { 1u8 } else { 0u8 };
            let res_exact_penalty = if f.width() == cfg.width && f.height() == cfg.height {
                0u8
            } else {
                1u8
            };
            let px_dist = ((f.width() as i64) * (f.height() as i64) - target_pixels).unsigned_abs();
            let fps_dist = (f.frame_rate() as i32 - cfg.fps as i32).unsigned_abs();
            let fmt_rank = match f.format() {
                FrameFormat::MJPEG => 0u8,
                FrameFormat::NV12 => 1u8,
                FrameFormat::YUYV => 2u8,
                _ => 3u8,
            };
            (low_fps_penalty, res_exact_penalty, px_dist, fps_dist, fmt_rank)
        })
}

/// Low-overhead 32×24 luma motion gate to skip AI inference when idle scene is static.
pub struct MotionGate {
    prev_luma: [u8; MOTION_GRID_LEN],
    initialized: bool,
    pub threshold: f32,
}

impl MotionGate {
    pub fn new(threshold: f32) -> Self {
        Self {
            prev_luma: [0u8; MOTION_GRID_LEN],
            initialized: false,
            threshold,
        }
    }

    pub fn reset(&mut self) {
        self.initialized = false;
    }

    /// Computes mean absolute luma difference inside normalized ROI `[x1, y1, x2, y2]`.
    /// Returns `(has_motion, mean_abs_diff)`.
    pub fn update(&mut self, rgb: &[u8], width: u32, height: u32, roi: [f32; 4]) -> (bool, f32) {
        let w = width as usize;
        let h = height as usize;
        if w == 0 || h == 0 || rgb.len() < w * h * 3 {
            return (false, 0.0);
        }

        let x1 = (roi[0].clamp(0.0, 0.99) * w as f32) as usize;
        let y1 = (roi[1].clamp(0.0, 0.99) * h as f32) as usize;
        let x2 = (roi[2].clamp(roi[0] + 0.01, 1.0) * w as f32).min(w as f32) as usize;
        let y2 = (roi[3].clamp(roi[1] + 0.01, 1.0) * h as f32).min(h as f32) as usize;
        let rw = (x2 - x1).max(1);
        let rh = (y2 - y1).max(1);

        let mut sum_diff = 0u64;
        for gy in 0..MOTION_GRID_H {
            let py = y1 + (gy * rh) / MOTION_GRID_H;
            for gx in 0..MOTION_GRID_W {
                let px = x1 + (gx * rw) / MOTION_GRID_W;
                let idx = (py * w + px) * 3;
                let luma = ((rgb[idx] as u32 * 77
                    + rgb[idx + 1] as u32 * 150
                    + rgb[idx + 2] as u32 * 29)
                    >> 8) as u8;
                let gidx = gy * MOTION_GRID_W + gx;
                if self.initialized {
                    sum_diff += luma.abs_diff(self.prev_luma[gidx]) as u64;
                }
                self.prev_luma[gidx] = luma;
            }
        }

        if !self.initialized {
            self.initialized = true;
            return (true, 255.0);
        }

        let mean_diff = sum_diff as f32 / MOTION_GRID_LEN as f32;
        (mean_diff >= self.threshold, mean_diff)
    }
}

pub struct FrameSlotData {
    pub rgb: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub sequence: u64,
    pub timestamp: Instant,
    pub decode_ms: f32,
}

/// Capacity-1 overwrite slot that drops stale frames so latency never accumulates.
pub struct LatestFrameSlot {
    inner: Mutex<FrameSlotData>,
    cvar: Condvar,
}

impl LatestFrameSlot {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(FrameSlotData {
                rgb: Vec::new(),
                width: 0,
                height: 0,
                sequence: 0,
                timestamp: Instant::now(),
                decode_ms: 0.0,
            }),
            cvar: Condvar::new(),
        })
    }

    pub fn publish(&self, width: u32, height: u32, src: &[u8], decode_ms: f32) {
        let mut guard = self.inner.lock().expect("frame slot lock");
        if guard.rgb.len() != src.len() {
            guard.rgb.resize(src.len(), 0);
        }
        guard.rgb.copy_from_slice(src);
        guard.width = width;
        guard.height = height;
        guard.sequence += 1;
        guard.timestamp = Instant::now();
        guard.decode_ms = decode_ms;
        self.cvar.notify_all();
    }

    /// Waits for a frame newer than `last_seq` up to `timeout`, copying into `dst` (reusable).
    pub fn take_newer(
        &self,
        last_seq: u64,
        timeout: Duration,
        dst: &mut Vec<u8>,
    ) -> Option<(u64, u32, u32, f32, Instant)> {
        let guard = self.inner.lock().expect("frame slot lock");
        let (guard, _) = self
            .cvar
            .wait_timeout_while(guard, timeout, |s| s.sequence <= last_seq)
            .expect("frame slot wait");
        if guard.sequence <= last_seq || guard.width == 0 || guard.height == 0 {
            return None;
        }
        if dst.len() != guard.rgb.len() {
            dst.resize(guard.rgb.len(), 0);
        }
        dst.copy_from_slice(&guard.rgb);
        Some((
            guard.sequence,
            guard.width,
            guard.height,
            guard.decode_ms,
            guard.timestamp,
        ))
    }
}

fn friendly_camera_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("busy")
        || lower.contains("in use")
        || lower.contains("0xc00d3704")
        || lower.contains("0x800700aa")
        || lower.contains("access is denied")
    {
        format!("Kamera sedang dipakai aplikasi lain ({raw})")
    } else {
        raw.to_string()
    }
}

/// Opens a camera preferring real high-FPS formats from `compatible_camera_formats()`
/// before falling back to `AbsoluteHighestFrameRate` and `None`.
pub fn open_camera_with_fallback(
    camera_index: u32,
    cfg: &FormatBenchmarkConfig,
) -> Result<(Camera, CameraFormat), DoomScrollError> {
    let idx = CameraIndex::Index(camera_index);
    let mut attempts: Vec<RequestedFormatType> = Vec::new();

    if let Ok(mut probe) = Camera::new(
        idx.clone(),
        RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate),
    ) {
        if let Ok(fmts) = probe.compatible_camera_formats() {
            if let Some(best) = select_best_format(&fmts, cfg) {
                attempts.push(RequestedFormatType::Exact(best));
            }
            if cfg.preferred_format.is_some() {
                let any_cfg = FormatBenchmarkConfig {
                    preferred_format: None,
                    ..cfg.clone()
                };
                if let Some(best_any) = select_best_format(&fmts, &any_cfg) {
                    attempts.push(RequestedFormatType::Exact(best_any));
                }
            }
        }
    }

    attempts.push(RequestedFormatType::AbsoluteHighestFrameRate);
    if let Some(ff) = cfg.preferred_format {
        attempts.push(RequestedFormatType::Exact(CameraFormat::new(
            Resolution::new(cfg.width, cfg.height),
            ff,
            cfg.fps,
        )));
    }
    attempts.push(RequestedFormatType::None);

    let mut last_err = String::from("tidak ada format kamera yang berhasil dibuka");
    for req_type in attempts {
        let requested = RequestedFormat::new::<RgbFormat>(req_type);
        match Camera::new(idx.clone(), requested) {
            Ok(mut cam) => match cam.open_stream() {
                Ok(()) => {
                    let fmt = cam.camera_format();
                    tracing::info!(
                        width = fmt.width(),
                        height = fmt.height(),
                        fps = fmt.frame_rate(),
                        format = ?fmt.format(),
                        "Kamera MSMF aktif"
                    );
                    return Ok((cam, fmt));
                }
                Err(err) => {
                    last_err = format!("open_stream({req_type:?}): {err}");
                    tracing::warn!(%last_err, "Fallback format kamera");
                }
            },
            Err(err) => {
                last_err = format!("Camera::new({req_type:?}): {err}");
                tracing::warn!(%last_err, "Fallback format kamera");
            }
        }
    }

    Err(DoomScrollError::Camera(friendly_camera_error(&last_err)))
}

/// Dedicated MSMF capture thread with deadlock-safe atomic stop lifecycle.
pub struct CameraWorker {
    stop_flag: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<()>>,
    pub active_format: CameraFormat,
    pub slot: Arc<LatestFrameSlot>,
    pub last_error: Arc<Mutex<Option<String>>>,
}

impl CameraWorker {
    pub fn start(camera_index: u32, cfg: FormatBenchmarkConfig) -> Result<Self, DoomScrollError> {
        let slot = LatestFrameSlot::new();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let last_error = Arc::new(Mutex::new(None));

        let (ready_tx, ready_rx) = crossbeam_channel::bounded(1);
        let thread_slot = Arc::clone(&slot);
        let thread_stop = Arc::clone(&stop_flag);
        let thread_err = Arc::clone(&last_error);

        let handle = thread::Builder::new()
            .name("doomscroll-camera".into())
            .spawn(move || {
                let (mut camera, active_format) =
                    match open_camera_with_fallback(camera_index, &cfg) {
                        Ok(pair) => pair,
                        Err(err) => {
                            let _ = ready_tx.send(Err(err));
                            return;
                        }
                    };
                let _ = ready_tx.send(Ok(active_format));

                let mut rgb_buf: Vec<u8> = Vec::with_capacity(
                    (active_format.width() * active_format.height() * 3) as usize,
                );
                let mut logged_decode_err = false;

                while !thread_stop.load(Ordering::Acquire) {
                    let frame = match camera.frame() {
                        Ok(f) => f,
                        Err(err) => {
                            if thread_stop.load(Ordering::Acquire) {
                                break;
                            }
                            let msg = friendly_camera_error(&err.to_string());
                            *thread_err.lock().expect("err lock") = Some(msg.clone());
                            tracing::warn!(error = %msg, "Gagal membaca frame kamera");
                            thread::sleep(Duration::from_millis(20));
                            continue;
                        }
                    };

                    let res = frame.resolution();
                    let needed = (res.width() * res.height() * 3) as usize;
                    if rgb_buf.len() != needed {
                        rgb_buf.resize(needed, 0);
                    }

                    let t0 = Instant::now();
                    let decode_res = frame.decode_image_to_buffer::<RgbFormat>(&mut rgb_buf);
                    if let Err(err) = decode_res {
                        match frame.decode_image::<RgbFormat>() {
                            Ok(img) => {
                                let raw = img.into_raw();
                                if rgb_buf.len() != raw.len() {
                                    rgb_buf.resize(raw.len(), 0);
                                }
                                rgb_buf.copy_from_slice(&raw);
                            }
                            Err(err2) => {
                                if !logged_decode_err {
                                    logged_decode_err = true;
                                    let msg = format!(
                                        "decode {:?} gagal: {err} / fallback: {err2}",
                                        frame.source_frame_format()
                                    );
                                    *thread_err.lock().expect("err lock") = Some(msg.clone());
                                    tracing::warn!(error = %msg);
                                }
                                continue;
                            }
                        }
                    }
                    let decode_ms = t0.elapsed().as_secs_f32() * 1000.0;
                    thread_slot.publish(res.width(), res.height(), &rgb_buf, decode_ms);
                }

                // MSMF deadlock-safe teardown: stop_stream() runs INSIDE the capture thread
                // only after the blocking loop exits via `stop_flag`.
                let _ = camera.stop_stream();
                drop(camera);
                tracing::info!("Kamera MSMF ditutup bersih (atomic stop)");
            })
            .map_err(|e| DoomScrollError::Camera(format!("spawn camera thread: {e}")))?;

        let active_format = ready_rx
            .recv()
            .map_err(|_| DoomScrollError::Camera("camera thread exited unexpectedly".into()))??;

        Ok(Self {
            stop_flag,
            join_handle: Some(handle),
            active_format,
            slot,
            last_error,
        })
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.lock().expect("err lock").clone()
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for CameraWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_best_format_prefers_high_fps_over_one_fps() {
        let fmts = [
            CameraFormat::new(Resolution::new(640, 480), FrameFormat::YUYV, 1),
            CameraFormat::new(Resolution::new(640, 480), FrameFormat::YUYV, 30),
            CameraFormat::new(Resolution::new(1280, 720), FrameFormat::MJPEG, 30),
        ];
        let cfg = FormatBenchmarkConfig {
            width: 640,
            height: 480,
            fps: 30,
            preferred_format: Some(FrameFormat::YUYV),
        };
        let picked = select_best_format(&fmts, &cfg).expect("format picked");
        assert_eq!(picked.frame_rate(), 30);
        assert_eq!(picked.format(), FrameFormat::YUYV);
    }

    #[test]
    fn motion_gate_detects_static_vs_moving_frames() {
        let mut gate = MotionGate::new(4.0);
        let w = 64u32;
        let h = 48u32;
        let frame_a = vec![40u8; (w * h * 3) as usize];
        let mut frame_b = frame_a.clone();
        for y in 12..36 {
            for x in 16..48 {
                let i = (y * w as usize + x) * 3;
                frame_b[i] = 220;
                frame_b[i + 1] = 220;
                frame_b[i + 2] = 220;
            }
        }

        let (first, _) = gate.update(&frame_a, w, h, [0.0, 0.0, 1.0, 1.0]);
        assert!(first, "first frame should always trigger");

        let (same, diff_same) = gate.update(&frame_a, w, h, [0.0, 0.0, 1.0, 1.0]);
        assert!(!same, "identical frame must skip inference");
        assert!(diff_same < 0.01);

        let (moved, diff_moved) = gate.update(&frame_b, w, h, [0.0, 0.0, 1.0, 1.0]);
        assert!(moved, "shifted frame must wake inference");
        assert!(diff_moved > 20.0);
    }

    #[test]
    fn latest_frame_slot_overwrites_stale_frames() {
        let slot = LatestFrameSlot::new();
        slot.publish(2, 2, &[1u8; 12], 0.5);
        slot.publish(2, 2, &[2u8; 12], 0.7);
        let mut dst = Vec::new();
        let got = slot.take_newer(0, Duration::from_millis(50), &mut dst);
        let (seq, w, h, decode_ms, _) = got.expect("frame available");
        assert_eq!(seq, 2);
        assert_eq!((w, h), (2, 2));
        assert!((decode_ms - 0.7).abs() < 1e-4);
        assert!(dst.iter().all(|&b| b == 2));
    }
}
