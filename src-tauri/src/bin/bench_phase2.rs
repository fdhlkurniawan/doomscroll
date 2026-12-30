use std::time::{Duration, Instant};

use doomscroll_lib::camera::{
    list_cameras, CameraWorker, FormatBenchmarkConfig, MotionGate,
};
use doomscroll_lib::inference::landmark::HandRoi;
use doomscroll_lib::inference::{resolve_models_dir, HandTracker};
use nokhwa::pixel_format::RgbFormat;
use nokhwa::utils::{CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType};
use nokhwa::Camera;

fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f32 - 1.0) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

/// Queries current process WorkingSet & PrivateUsage (MB) on Windows via PowerShell Get-Process fallback-free.
fn query_self_memory_mb() -> (f64, f64) {
    let pid = std::process::id();
    let script = format!(
        "$p = Get-Process -Id {pid}; '{{0:F2}} {{1:F2}}' -f ($p.WorkingSet64/1MB), ($p.PrivateMemorySize64/1MB)"
    );
    if let Ok(out) = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            let mut parts = s.split_whitespace();
            if let (Some(ws), Some(pm)) = (parts.next(), parts.next()) {
                if let (Ok(ws_f), Ok(pm_f)) = (ws.parse::<f64>(), pm.parse::<f64>()) {
                    return (ws_f, pm_f);
                }
            }
        }
    }
    (0.0, 0.0)
}

fn load_input_image() -> (Vec<u8>, u32, u32, String) {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--image") {
        if let Some(path) = args.get(pos + 1) {
            let img = image::open(path)
                .unwrap_or_else(|e| panic!("Gagal membuka gambar {path}: {e}"))
                .to_rgb8();
            let (w, h) = img.dimensions();
            return (img.into_raw(), w, h, format!("file:{path} ({w}x{h})"));
        }
    }
    let w = 640u32;
    let h = 480u32;
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 3) as usize;
            rgb[i] = ((x * 255) / w) as u8;
            rgb[i + 1] = ((y * 255) / h) as u8;
            rgb[i + 2] = 128;
        }
    }
    (rgb, w, h, "synthetic-gradient (640x480)".into())
}

fn discover_camera_formats(index: u32) -> Vec<CameraFormat> {
    let req = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate);
    let Ok(mut cam) = Camera::new(CameraIndex::Index(index), req) else {
        return Vec::new();
    };
    let fmts = cam.compatible_camera_formats().unwrap_or_default();
    drop(cam);
    fmts
}

fn main() {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_max_level(tracing::Level::DEBUG)
        .try_init();

    println!("=== DoomScroll Fase 2 Benchmark ===");
    let (ws0, pm0) = query_self_memory_mb();
    println!("RAM awal (sebelum load ONNX): WorkingSet={ws0:.2} MB | Private={pm0:.2} MB");

    let (rgb, w, h, src_label) = load_input_image();
    println!("Input frame: {src_label}");

    let models_dir = resolve_models_dir();
    println!("Models dir: {}", models_dir.display());
    let mut tracker = HandTracker::new(models_dir);
    tracker.ensure_loaded().expect("Gagal memuat model ONNX");

    if let Some(palm) = tracker.palm_mut() {
        let info = palm.io_info();
        println!("Palm inputs : {:?}", info.inputs);
        println!("Palm outputs: {:?}", info.outputs);
    }
    if let Some(lm) = tracker.landmark_mut() {
        let info = lm.io_info();
        println!("Hand inputs : {:?}", info.inputs);
        println!("Hand outputs: {:?}", info.outputs);
    }

    let (ws_loaded, pm_loaded) = query_self_memory_mb();
    println!("RAM setelah load ONNX (idle): WorkingSet={ws_loaded:.2} MB | Private={pm_loaded:.2} MB");

    // Static check if real image supplied
    if src_label.starts_with("file:") {
        match tracker.track(&rgb, w, h) {
            Ok(Some(res)) => {
                println!(
                    "Static hand detected: score={:.3} handedness={:.3} palm_scale={:.1}px wrist=({:.1},{:.1}) idx_tip=({:.1},{:.1})",
                    res.score,
                    res.handedness,
                    res.palm_scale,
                    res.landmarks[0].x,
                    res.landmarks[0].y,
                    res.landmarks[8].x,
                    res.landmarks[8].y,
                );
            }
            Ok(None) => println!("Static hand detected: NONE"),
            Err(e) => println!("Static track error: {e}"),
        }
    }

    // Warm-up + timed iterations: Palm (10 warm-up + 100 timed)
    let mut palm_times = Vec::with_capacity(100);
    if let Some(palm) = tracker.palm_mut() {
        for _ in 0..10 {
            let _ = palm.detect(&rgb, w, h).expect("palm warmup");
        }
        for _ in 0..100 {
            let t0 = Instant::now();
            let _ = palm.detect(&rgb, w, h).expect("palm timed");
            palm_times.push(t0.elapsed().as_secs_f32() * 1000.0);
        }
    }
    palm_times.sort_by(f32::total_cmp);
    println!(
        "PalmDetector (192x192, 100 runs): p50={:.2} ms | p95={:.2} ms | p99={:.2} ms",
        percentile(&palm_times, 0.50),
        percentile(&palm_times, 0.95),
        percentile(&palm_times, 0.99),
    );

    // Warm-up + timed iterations: Landmark (10 warm-up + 100 timed)
    let dummy_roi = HandRoi {
        center: (w as f32 * 0.5, h as f32 * 0.5),
        box_size: (h as f32 * 0.65).max(120.0),
        rotation_rad: 0.0,
    };
    let mut lm_times = Vec::with_capacity(100);
    if let Some(lm) = tracker.landmark_mut() {
        for _ in 0..10 {
            let _ = lm.infer(&rgb, w, h, &dummy_roi).expect("landmark warmup");
        }
        for _ in 0..100 {
            let t0 = Instant::now();
            let _ = lm.infer(&rgb, w, h, &dummy_roi).expect("landmark timed");
            lm_times.push(t0.elapsed().as_secs_f32() * 1000.0);
        }
    }
    lm_times.sort_by(f32::total_cmp);
    println!(
        "HandLandmark (224x224, 100 runs): p50={:.2} ms | p95={:.2} ms | p99={:.2} ms",
        percentile(&lm_times, 0.50),
        percentile(&lm_times, 0.95),
        percentile(&lm_times, 0.99),
    );

    let (ws_peak, pm_peak) = query_self_memory_mb();
    println!("RAM setelah 100x inferensi : WorkingSet={ws_peak:.2} MB | Private={pm_peak:.2} MB");

    // MotionGate sanity timing
    let mut gate = MotionGate::new(4.0);
    let t_mg = Instant::now();
    for _ in 0..100 {
        let _ = gate.update(&rgb, w, h, [0.0, 0.0, 1.0, 1.0]);
    }
    println!(
        "MotionGate (32x24 luma): avg={:.3} ms/frame",
        t_mg.elapsed().as_secs_f32() * 1000.0 / 100.0
    );

    // Camera benchmark (MSMF format comparison near 640x480)
    println!("\n=== Camera MSMF Benchmark ===");
    match list_cameras() {
        Ok(cams) if !cams.is_empty() => {
            for c in &cams {
                println!("Kamera [{}]: {} ({})", c.index, c.name, c.description);
            }
            let cam_idx = cams[0].index;
            let all_fmts = discover_camera_formats(cam_idx);
            println!("Total compatible formats: {}", all_fmts.len());
            for f in all_fmts.iter().take(20) {
                println!("  - {}x{}@{} {:?}", f.width(), f.height(), f.frame_rate(), f.format());
            }
            let mut candidates: Vec<FrameFormat> = Vec::new();
            for target_ff in [FrameFormat::YUYV, FrameFormat::NV12, FrameFormat::MJPEG] {
                if all_fmts
                    .iter()
                    .any(|f| f.format() == target_ff && f.width() == 640 && f.height() == 480)
                {
                    candidates.push(target_ff);
                }
            }
            if candidates.is_empty() {
                if let Some(first) = all_fmts.first() {
                    candidates.push(first.format());
                }
            }
            println!("Format 640x480 tersedia: {:?}", candidates);

            for ff in candidates {
                let cfg = FormatBenchmarkConfig {
                    width: 640,
                    height: 480,
                    fps: 30,
                    preferred_format: Some(ff),
                };
                match CameraWorker::start(cam_idx, cfg) {
                    Ok(mut worker) => {
                        let af = worker.active_format;
                        let mut buf = Vec::new();
                        let mut seq = 0u64;
                        let mut decode_ms = Vec::new();
                        let mut track_ms = Vec::new();
                        let start = Instant::now();
                        let target_frames = 60usize;
                        let deadline = start + Duration::from_secs(10);

                        while decode_ms.len() < target_frames && Instant::now() < deadline {
                            if let Some((nseq, fw, fh, dms, _ts)) =
                                worker.slot.take_newer(seq, Duration::from_millis(200), &mut buf)
                            {
                                seq = nseq;
                                decode_ms.push(dms);
                                let t0 = Instant::now();
                                let _ = tracker.track(&buf, fw, fh);
                                track_ms.push(t0.elapsed().as_secs_f32() * 1000.0);
                            }
                        }
                        let elapsed_s = start.elapsed().as_secs_f32().max(0.001);
                        let actual_fps = decode_ms.len() as f32 / elapsed_s;
                        let (ws_cam, pm_cam) = query_self_memory_mb();
                        decode_ms.sort_by(f32::total_cmp);
                        track_ms.sort_by(f32::total_cmp);

                        let t_stop = Instant::now();
                        worker.stop();
                        let stop_ms = t_stop.elapsed().as_secs_f32() * 1000.0;

                        println!(
                            "Format {:?} (actual {}x{}@{} {:?}): {} frames, {:.1} FPS | decode p95={:.2} ms | track p95={:.2} ms | RAM WS={:.2} MB / Priv={:.2} MB | atomic_stop={:.1} ms",
                            ff,
                            af.width(),
                            af.height(),
                            af.frame_rate(),
                            af.format(),
                            decode_ms.len(),
                            actual_fps,
                            percentile(&decode_ms, 0.95),
                            percentile(&track_ms, 0.95),
                            ws_cam,
                            pm_cam,
                            stop_ms,
                        );
                    }
                    Err(e) => {
                        println!("Format {:?} gagal dibuka (mungkin kamera sedang dipakai): {e}", ff);
                    }
                }
            }
        }
        Ok(_) => println!("Tidak ada kamera MSMF terdeteksi."),
        Err(e) => println!("Gagal query kamera MSMF: {e}"),
    }

    // Verify lazy drop
    tracker.unload();
    let (ws_drop, pm_drop) = query_self_memory_mb();
    println!("RAM setelah unload() ONNX  : WorkingSet={ws_drop:.2} MB | Private={pm_drop:.2} MB");
}
