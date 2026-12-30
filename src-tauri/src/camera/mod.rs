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
                // Integer BT.601 luma approximation: (77*R + 150*G + 29*B) >> 8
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
        Some((guard.sequence, guard.width, guard.height, guard.decode_ms, guard.timestamp))
    }
}

/// Opens a camera with graceful MSMF format fallbacks.
pub fn open_camera_with_fallback(
    camera_index: u32,
    cfg: &FormatBenchmarkConfig,
) -> Result<(Camera, CameraFormat), DoomScrollError> {
    let idx = CameraIndex::Index(camera_index);
    let mut attempts: Vec<RequestedFormatType> = Vec::new();

    if let Some(ff) = cfg.preferred_format {
        attempts.push(RequestedFormatType::Exact(CameraFormat::new(
            Resolution::new(cfg.width, cfg.height),
            ff,
            cfg.fps,
        )));
    }
    attempts.push(RequestedFormatType::Closest(CameraFormat::new(
        Resolution::new(cfg.width, cfg.height),
        cfg.preferred_format.unwrap_or(FrameFormat::MJPEG),
        cfg.fps,
    )));
    attempts.push(RequestedFormatType::AbsoluteHighestFrameRate);
    attempts.push(RequestedFormatType::None);

    let mut last_err = String::from("no formats attempted");
    for req_type in attempts {
        let requested = RequestedFormat::new::<RgbFormat>(req_type);
        match Camera::new(idx.clone(), requested) {
            Ok(mut cam) => match cam.open_stream() {
                Ok(()) => {
                    let fmt = cam.camera_format();
                    return Ok((cam, fmt));
                }
                Err(err) => {
                    last_err = format!("open_stream({req_type:?}): {err}");
                }
            },
            Err(err) => {
                last_err = format!("Camera::new({req_type:?}): {err}");
            }
        }
    }

    Err(DoomScrollError::Camera(last_err))
}

/// Dedicated MSMF capture thread with deadlock-safe atomic stop lifecycle.
pub struct CameraWorker {
    stop_flag: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<()>>,
    pub active_format: CameraFormat,
    pub slot: Arc<LatestFrameSlot>,
}

impl CameraWorker {
    pub fn start(camera_index: u32, cfg: FormatBenchmarkConfig) -> Result<Self, DoomScrollError> {
        let slot = LatestFrameSlot::new();
        let stop_flag = Arc::new(AtomicBool::new(false));

        let (ready_tx, ready_rx) = crossbeam_channel::bounded(1);
        let thread_slot = Arc::clone(&slot);
        let thread_stop = Arc::clone(&stop_flag);

        let handle = thread::Builder::new()
            .name("doomscroll-camera".into())
            .spawn(move || {
                let (mut camera, active_format) = match open_camera_with_fallback(camera_index, &cfg) {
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

                while !thread_stop.load(Ordering::Acquire) {
                    let frame = match camera.frame() {
                        Ok(f) => f,
                        Err(err) => {
                            if thread_stop.load(Ordering::Acquire) {
                                break;
                            }
                            tracing::warn!(%err, "Gagal membaca frame kamera");
                            thread::sleep(Duration::from_millis(10));
                            continue;
                        }
                    };

                    let res = frame.resolution();
                    let needed = (res.width() * res.height() * 3) as usize;
                    if rgb_buf.len() != needed {
                        rgb_buf.resize(needed, 0);
                    }

                    let t0 = Instant::now();
                    if let Err(err) = frame.decode_image_to_buffer::<RgbFormat>(&mut rgb_buf) {
                        tracing::warn!(%err, "decode_image_to_buffer gagal");
                        continue;
                    }
                    let decode_ms = t0.elapsed().as_secs_f32() * 1000.0;
                    thread_slot.publish(res.width(), res.height(), &rgb_buf, decode_ms);
                }

                // MSMF deadlock-safe teardown: stop_stream() runs INSIDE the capture thread
                // only after the blocking loop has exited via `stop_flag`.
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
        })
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
    fn motion_gate_detects_static_vs_moving_frames() {
        let mut gate = MotionGate::new(4.0);
        let w = 64u32;
        let h = 48u32;
        let frame_a = vec![40u8; (w * h * 3) as usize];
        let mut frame_b = frame_a.clone();
        // Change a sizable patch inside ROI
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
