use std::f32::consts::{FRAC_PI_2, PI};
use std::path::Path;

use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::TensorRef;

use crate::error::DoomScrollError;
use crate::inference::palm::{ModelIoInfo, PalmDetection};

pub const HAND_INPUT_SIZE: usize = 224;
pub const HAND_MODEL_FILENAME: &str = "handpose_estimation_mediapipe_2023feb.onnx";
const TWO_PI: f32 = 2.0 * PI;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point3D {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandRoi {
    pub center: (f32, f32),
    pub box_size: f32,
    pub rotation_rad: f32,
}

#[derive(Debug, Clone)]
pub struct HandLandmarks {
    pub landmarks: [Point3D; 21],
    pub world_landmarks: [Point3D; 21],
    pub score: f32,
    /// `0.0` = left, `1.0` = right (per OpenCV Zoo `mp_handpose.py`).
    pub handedness: f32,
    pub palm_scale: f32,
}

fn dist2d(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Computes upright hand rotation angle in radians matching `mp_handpose.py`.
pub fn compute_hand_rotation(p1_wrist: (f32, f32), p2_middle_mcp: (f32, f32)) -> f32 {
    let mut rad = FRAC_PI_2 - (-(p2_middle_mcp.1 - p1_wrist.1)).atan2(p2_middle_mcp.0 - p1_wrist.0);
    rad -= TWO_PI * ((rad + PI) / TWO_PI).floor();
    rad
}

/// Computes `s = max(d(0, 9), k * d(5, 17))` with `s >= 1.0` pixel guard.
pub fn palm_scale(lm: &[Point3D; 21], k_ratio: f32) -> f32 {
    let d09 = dist2d((lm[0].x, lm[0].y), (lm[9].x, lm[9].y));
    let d517 = dist2d((lm[5].x, lm[5].y), (lm[17].x, lm[17].y));
    d09.max(k_ratio * d517).max(1.0)
}

/// Converts a palm detection into an aligned square `HandRoi` matching `mp_handpose.py`:
/// shift `[0, -0.4] * wh` in rotated frame and enlarge `3.0×`.
pub fn roi_from_palm(det: &PalmDetection) -> HandRoi {
    let rad = compute_hand_rotation(det.keypoints[0], det.keypoints[2]);
    let alpha = rad.cos();
    let beta = rad.sin();
    let pivot = (
        (det.bbox[0] + det.bbox[2]) * 0.5,
        (det.bbox[1] + det.bbox[3]) * 0.5,
    );

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for kp in det.keypoints {
        let dx = kp.0 - pivot.0;
        let dy = kp.1 - pivot.1;
        let rx = alpha * dx + beta * dy;
        let ry = -beta * dx + alpha * dy;
        min_x = min_x.min(rx);
        min_y = min_y.min(ry);
        max_x = max_x.max(rx);
        max_y = max_y.max(ry);
    }

    let bw = (max_x - min_x).max(1.0);
    let bh = (max_y - min_y).max(1.0);
    let rot_cx = (min_x + max_x) * 0.5;
    let rot_cy = (min_y + max_y) * 0.5 - 0.4 * bh;

    let center = (
        pivot.0 + alpha * rot_cx - beta * rot_cy,
        pivot.1 + beta * rot_cx + alpha * rot_cy,
    );
    HandRoi {
        center,
        box_size: (bw.max(bh) * 3.0).max(1.0),
        rotation_rad: rad,
    }
}

/// Builds next-frame `HandRoi` from previous 21 landmarks (avoids running palm detector).
pub fn roi_from_landmarks(lm: &[Point3D; 21]) -> HandRoi {
    let rad = compute_hand_rotation((lm[0].x, lm[0].y), (lm[9].x, lm[9].y));
    let alpha = rad.cos();
    let beta = rad.sin();

    let mut sx = 0.0f32;
    let mut sy = 0.0f32;
    for p in lm {
        sx += p.x;
        sy += p.y;
    }
    let pivot = (sx / 21.0, sy / 21.0);

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for p in lm {
        let dx = p.x - pivot.0;
        let dy = p.y - pivot.1;
        let rx = alpha * dx + beta * dy;
        let ry = -beta * dx + alpha * dy;
        min_x = min_x.min(rx);
        min_y = min_y.min(ry);
        max_x = max_x.max(rx);
        max_y = max_y.max(ry);
    }

    let bw = (max_x - min_x).max(1.0);
    let bh = (max_y - min_y).max(1.0);
    let rot_cx = (min_x + max_x) * 0.5;
    let rot_cy = (min_y + max_y) * 0.5 - 0.1 * bh;

    let center = (
        pivot.0 + alpha * rot_cx - beta * rot_cy,
        pivot.1 + beta * rot_cx + alpha * rot_cy,
    );
    HandRoi {
        center,
        box_size: (bw.max(bh) * 1.8).max(1.0),
        rotation_rad: rad,
    }
}

/// Projects a crop coordinate `(lx, ly)` in `0..224` back to original frame pixels.
pub fn unproject_point(roi: &HandRoi, lx: f32, ly: f32) -> (f32, f32) {
    let half = HAND_INPUT_SIZE as f32 * 0.5;
    let scale = roi.box_size / HAND_INPUT_SIZE as f32;
    let rx = (lx - half) * scale;
    let ry = (ly - half) * scale;
    let alpha = roi.rotation_rad.cos();
    let beta = roi.rotation_rad.sin();
    (
        roi.center.0 + alpha * rx - beta * ry,
        roi.center.1 + beta * rx + alpha * ry,
    )
}

/// Inverse-maps an original frame pixel `(px, py)` into crop coordinates `0..224`.
pub fn project_point(roi: &HandRoi, px: f32, py: f32) -> (f32, f32) {
    let half = HAND_INPUT_SIZE as f32 * 0.5;
    let inv_scale = HAND_INPUT_SIZE as f32 / roi.box_size;
    let dx = px - roi.center.0;
    let dy = py - roi.center.1;
    let alpha = roi.rotation_rad.cos();
    let beta = roi.rotation_rad.sin();
    let rx = alpha * dx + beta * dy;
    let ry = -beta * dx + alpha * dy;
    (rx * inv_scale + half, ry * inv_scale + half)
}

/// Single-pass pure-Rust bilinear inverse affine warp-crop into `dst` (NHWC `[0, 1]`).
pub fn warp_crop_bilinear(
    rgb: &[u8],
    width: u32,
    height: u32,
    roi: &HandRoi,
    dst: &mut [f32],
) {
    let w = width as usize;
    let h = height as usize;
    let max_x = (width as f32) - 1.0;
    let max_y = (height as f32) - 1.0;
    let half = HAND_INPUT_SIZE as f32 * 0.5;
    let scale = roi.box_size / HAND_INPUT_SIZE as f32;
    let alpha = roi.rotation_rad.cos();
    let beta = roi.rotation_rad.sin();
    let inv255 = 1.0f32 / 255.0f32;

    for dy in 0..HAND_INPUT_SIZE {
        let ry = (dy as f32 + 0.5 - half) * scale;
        let row_base = dy * HAND_INPUT_SIZE * 3;
        for dx in 0..HAND_INPUT_SIZE {
            let rx = (dx as f32 + 0.5 - half) * scale;
            let sx = roi.center.0 + alpha * rx - beta * ry;
            let sy = roi.center.1 + beta * rx + alpha * ry;
            let out_idx = row_base + dx * 3;

            if sx < 0.0 || sy < 0.0 || sx > max_x || sy > max_y {
                dst[out_idx] = 0.0;
                dst[out_idx + 1] = 0.0;
                dst[out_idx + 2] = 0.0;
                continue;
            }

            let x0 = sx.floor() as usize;
            let y0 = sy.floor() as usize;
            let x1 = (x0 + 1).min(w - 1);
            let y1 = (y0 + 1).min(h - 1);
            let fx = sx - x0 as f32;
            let fy = sy - y0 as f32;

            let i00 = (y0 * w + x0) * 3;
            let i10 = (y0 * w + x1) * 3;
            let i01 = (y1 * w + x0) * 3;
            let i11 = (y1 * w + x1) * 3;

            let w00 = (1.0 - fx) * (1.0 - fy) * inv255;
            let w10 = fx * (1.0 - fy) * inv255;
            let w01 = (1.0 - fx) * fy * inv255;
            let w11 = fx * fy * inv255;

            for c in 0..3 {
                dst[out_idx + c] = rgb[i00 + c] as f32 * w00
                    + rgb[i10 + c] as f32 * w10
                    + rgb[i01 + c] as f32 * w01
                    + rgb[i11 + c] as f32 * w11;
            }
        }
    }
}

pub struct HandLandmarkModel {
    session: Session,
    lm_idx: usize,
    conf_idx: usize,
    hand_idx: usize,
    world_idx: usize,
    /// Pre-allocated NHWC `[1, 224, 224, 3]` f32 tensor buffer.
    input_buf: Vec<f32>,
}

impl HandLandmarkModel {
    pub fn new(env: &Environment, model_path: &Path) -> Result<Self, DoomScrollError> {
        let session = Session::builder(env)
            .map_err(|e| DoomScrollError::Inference(format!("landmark builder: {e}")))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| DoomScrollError::Inference(format!("landmark opt level: {e}")))?
            .with_intra_threads(2)
            .map_err(|e| DoomScrollError::Inference(format!("landmark intra threads: {e}")))?
            .with_inter_threads(1)
            .map_err(|e| DoomScrollError::Inference(format!("landmark inter threads: {e}")))?
            .with_memory_pattern(true)
            .map_err(|e| DoomScrollError::Inference(format!("landmark mem pattern: {e}")))?
            .with_config_entry("session.memory.enable_memory_arena_shrinkage", "cpu:0")
            .map_err(|e| DoomScrollError::Inference(format!("landmark arena shrinkage: {e}")))?
            .commit_from_file(model_path)
            .map_err(|e| {
                DoomScrollError::Inference(format!(
                    "landmark load {}: {e}",
                    model_path.display()
                ))
            })?;

        // Resolve output indices defensively using name/shape conventions from OpenCV Zoo
        let mut vec63 = Vec::new();
        let mut vec1 = Vec::new();
        for (i, out) in session.outputs().iter().enumerate() {
            if let Some(shape) = out.dtype().tensor_shape() {
                match shape.last().copied() {
                    Some(63) => vec63.push((i, out.name().to_string())),
                    Some(1) => vec1.push((i, out.name().to_string())),
                    _ => {}
                }
            }
        }
        let lm_idx = vec63
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case("Identity"))
            .or_else(|| vec63.first())
            .map(|(i, _)| *i)
            .unwrap_or(0);
        let world_idx = vec63
            .iter()
            .find(|(i, _)| *i != lm_idx)
            .map(|(i, _)| *i)
            .unwrap_or(3);
        let conf_idx = vec1
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case("Identity_1"))
            .or_else(|| vec1.first())
            .map(|(i, _)| *i)
            .unwrap_or(1);
        let hand_idx = vec1
            .iter()
            .find(|(i, _)| *i != conf_idx)
            .map(|(i, _)| *i)
            .unwrap_or(2);

        Ok(Self {
            session,
            lm_idx,
            conf_idx,
            hand_idx,
            world_idx,
            input_buf: vec![0.0f32; HAND_INPUT_SIZE * HAND_INPUT_SIZE * 3],
        })
    }

    pub fn io_info(&self) -> ModelIoInfo {
        ModelIoInfo {
            inputs: self
                .session
                .inputs()
                .iter()
                .map(|i| format!("{}: {:?}", i.name(), i.dtype()))
                .collect(),
            outputs: self
                .session
                .outputs()
                .iter()
                .map(|o| format!("{}: {:?}", o.name(), o.dtype()))
                .collect(),
        }
    }

    pub fn infer(
        &mut self,
        rgb: &[u8],
        width: u32,
        height: u32,
        roi: &HandRoi,
    ) -> Result<HandLandmarks, DoomScrollError> {
        warp_crop_bilinear(rgb, width, height, roi, &mut self.input_buf);

        let tensor = TensorRef::from_array_view((
            [1usize, HAND_INPUT_SIZE, HAND_INPUT_SIZE, 3],
            self.input_buf.as_slice(),
        ))
        .map_err(|e| DoomScrollError::Inference(format!("landmark input tensor: {e}")))?;

        let outputs = self
            .session
            .run(ort::inputs![tensor])
            .map_err(|e| DoomScrollError::Inference(format!("landmark run: {e}")))?;

        let (_, lm_raw) = outputs[self.lm_idx]
            .try_extract_tensor::<f32>()
            .map_err(|e| DoomScrollError::Inference(format!("landmark extract lm: {e}")))?;
        let (_, conf_raw) = outputs[self.conf_idx]
            .try_extract_tensor::<f32>()
            .map_err(|e| DoomScrollError::Inference(format!("landmark extract conf: {e}")))?;
        let (_, hand_raw) = outputs[self.hand_idx]
            .try_extract_tensor::<f32>()
            .map_err(|e| DoomScrollError::Inference(format!("landmark extract hand: {e}")))?;
        let (_, world_raw) = outputs[self.world_idx]
            .try_extract_tensor::<f32>()
            .map_err(|e| DoomScrollError::Inference(format!("landmark extract world: {e}")))?;

        let score = conf_raw.first().copied().unwrap_or(0.0);
        let handedness = hand_raw.first().copied().unwrap_or(0.5);
        let scale_factor = roi.box_size / HAND_INPUT_SIZE as f32;
        let alpha = roi.rotation_rad.cos();
        let beta = roi.rotation_rad.sin();

        let mut landmarks = [Point3D {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }; 21];
        let mut world_landmarks = [Point3D {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }; 21];

        for i in 0..21 {
            let base = i * 3;
            let (px, py) = unproject_point(roi, lm_raw[base], lm_raw[base + 1]);
            landmarks[i] = Point3D {
                x: px,
                y: py,
                z: lm_raw[base + 2] * scale_factor,
            };

            let wx = world_raw[base];
            let wy = world_raw[base + 1];
            world_landmarks[i] = Point3D {
                x: alpha * wx - beta * wy,
                y: beta * wx + alpha * wy,
                z: world_raw[base + 2],
            };
        }

        let ps = palm_scale(&landmarks, 1.2);
        Ok(HandLandmarks {
            landmarks,
            world_landmarks,
            score,
            handedness,
            palm_scale: ps,
        })
    }
}
