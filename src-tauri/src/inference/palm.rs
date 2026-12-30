use std::path::Path;

use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::TensorRef;

use crate::error::DoomScrollError;

pub const PALM_INPUT_SIZE: usize = 192;
pub const PALM_ANCHOR_COUNT: usize = 2016;
pub const PALM_MODEL_FILENAME: &str = "palm_detection_mediapipe_2023feb.onnx";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct PalmDetection {
    /// Bounding box in original image pixels: `[x1, y1, x2, y2]`.
    pub bbox: [f32; 4],
    /// 7 MediaPipe palm keypoints (0 = wrist, 2 = middle MCP) in image pixels.
    pub keypoints: [(f32, f32); 7],
    /// Sigmoid confidence score in `[0.0, 1.0]`.
    pub score: f32,
}

#[derive(Debug, Clone)]
pub struct ModelIoInfo {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
}

/// Generates the exact 2,016 SSD anchors used by OpenCV Zoo `mp_palmdet.py`:
/// - 24×24 grid × 2 anchors/cell = 1,152
/// - 12×12 grid × 6 anchors/cell = 864
pub fn generate_palm_anchors() -> Vec<Anchor> {
    let mut anchors = Vec::with_capacity(PALM_ANCHOR_COUNT);
    for (grid, per_cell) in [(24usize, 2usize), (12usize, 6usize)] {
        let g = grid as f32;
        for y in 0..grid {
            let ay = (y as f32 + 0.5) / g;
            for x in 0..grid {
                let ax = (x as f32 + 0.5) / g;
                for _ in 0..per_cell {
                    anchors.push(Anchor { x: ax, y: ay });
                }
            }
        }
    }
    anchors
}

pub fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

fn iou(a: [f32; 4], b: [f32; 4]) -> f32 {
    let x1 = a[0].max(b[0]);
    let y1 = a[1].max(b[1]);
    let x2 = a[2].min(b[2]);
    let y2 = a[3].min(b[3]);
    let inter_w = (x2 - x1).max(0.0);
    let inter_h = (y2 - y1).max(0.0);
    let inter = inter_w * inter_h;
    if inter <= 0.0 {
        return 0.0;
    }
    let area_a = (a[2] - a[0]).max(0.0) * (a[3] - a[1]).max(0.0);
    let area_b = (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0);
    let union = area_a + area_b - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

fn nms(mut candidates: Vec<PalmDetection>, iou_threshold: f32) -> Vec<PalmDetection> {
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<PalmDetection> = Vec::new();
    for cand in candidates {
        if kept.iter().all(|k| iou(k.bbox, cand.bbox) <= iou_threshold) {
            kept.push(cand);
        }
    }
    kept
}

pub struct PalmDetector {
    session: Session,
    anchors: Vec<Anchor>,
    score_threshold: f32,
    nms_threshold: f32,
    regress_idx: usize,
    score_idx: usize,
    resizer: Resizer,
    resize_buf: Image<'static>,
    resize_w: u32,
    resize_h: u32,
    /// Pre-allocated NHWC `[1, 192, 192, 3]` f32 tensor buffer.
    input_buf: Vec<f32>,
}

impl PalmDetector {
    pub fn new(env: &Environment, model_path: &Path) -> Result<Self, DoomScrollError> {
        let session = Session::builder(env)
            .map_err(|e| DoomScrollError::Inference(format!("palm builder: {e}")))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| DoomScrollError::Inference(format!("palm opt level: {e}")))?
            .with_intra_threads(2)
            .map_err(|e| DoomScrollError::Inference(format!("palm intra threads: {e}")))?
            .with_inter_threads(1)
            .map_err(|e| DoomScrollError::Inference(format!("palm inter threads: {e}")))?
            .with_memory_pattern(true)
            .map_err(|e| DoomScrollError::Inference(format!("palm mem pattern: {e}")))?
            .with_config_entry("session.memory.enable_memory_arena_shrinkage", "cpu:0")
            .map_err(|e| DoomScrollError::Inference(format!("palm arena shrinkage: {e}")))?
            .commit_from_file(model_path)
            .map_err(|e| {
                DoomScrollError::Inference(format!(
                    "palm load {}: {e}",
                    model_path.display()
                ))
            })?;

        // Detect output tensor order by last dimension (18 = regressors, 1 = logits)
        let mut regress_idx = 0usize;
        let mut score_idx = 1usize;
        for (i, out) in session.outputs().iter().enumerate() {
            if let Some(shape) = out.dtype().tensor_shape() {
                if let Some(&last) = shape.last() {
                    if last == 18 {
                        regress_idx = i;
                    } else if last == 1 {
                        score_idx = i;
                    }
                }
            }
        }

        let s = PALM_INPUT_SIZE as u32;
        Ok(Self {
            session,
            anchors: generate_palm_anchors(),
            score_threshold: 0.5,
            nms_threshold: 0.3,
            regress_idx,
            score_idx,
            resizer: Resizer::new(),
            resize_buf: Image::new(s, s, PixelType::U8x3),
            resize_w: s,
            resize_h: s,
            input_buf: vec![0.0f32; PALM_INPUT_SIZE * PALM_INPUT_SIZE * 3],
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

    /// Letterbox-resizes an RGB888 frame into the reusable `192×192×3` NHWC `[0, 1]` buffer.
    /// Returns `(pad_bias_x, pad_bias_y)` in original image pixels.
    fn preprocess(&mut self, rgb: &[u8], width: u32, height: u32) -> Result<(f32, f32), DoomScrollError> {
        let target = PALM_INPUT_SIZE as f32;
        let ratio = (target / width as f32).min(target / height as f32);
        let new_w = ((width as f32 * ratio).floor() as u32).clamp(1, PALM_INPUT_SIZE as u32);
        let new_h = ((height as f32 * ratio).floor() as u32).clamp(1, PALM_INPUT_SIZE as u32);
        let pad_left = (PALM_INPUT_SIZE as u32 - new_w) / 2;
        let pad_top = (PALM_INPUT_SIZE as u32 - new_h) / 2;

        if self.resize_w != new_w || self.resize_h != new_h {
            self.resize_buf = Image::new(new_w, new_h, PixelType::U8x3);
            self.resize_w = new_w;
            self.resize_h = new_h;
        }

        let src = ImageRef::new(width, height, rgb, PixelType::U8x3)
            .map_err(|e| DoomScrollError::Inference(format!("palm src image: {e}")))?;
        let opts = ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));
        self.resizer
            .resize(&src, &mut self.resize_buf, &opts)
            .map_err(|e| DoomScrollError::Inference(format!("palm resize: {e}")))?;

        self.input_buf.fill(0.0);
        let resized = self.resize_buf.buffer();
        let inv255 = 1.0f32 / 255.0f32;
        let nw = new_w as usize;
        let nh = new_h as usize;
        let pl = pad_left as usize;
        let pt = pad_top as usize;

        for y in 0..nh {
            let src_row = y * nw * 3;
            let dst_row = ((y + pt) * PALM_INPUT_SIZE + pl) * 3;
            for i in 0..(nw * 3) {
                self.input_buf[dst_row + i] = resized[src_row + i] as f32 * inv255;
            }
        }

        Ok((pad_left as f32 / ratio, pad_top as f32 / ratio))
    }

    pub fn detect(
        &mut self,
        rgb: &[u8],
        width: u32,
        height: u32,
    ) -> Result<Vec<PalmDetection>, DoomScrollError> {
        let (pad_bias_x, pad_bias_y) = self.preprocess(rgb, width, height)?;
        let scale = width.max(height) as f32;
        let input_size = PALM_INPUT_SIZE as f32;

        let tensor = TensorRef::from_array_view((
            [1usize, PALM_INPUT_SIZE, PALM_INPUT_SIZE, 3],
            self.input_buf.as_slice(),
        ))
        .map_err(|e| DoomScrollError::Inference(format!("palm input tensor: {e}")))?;

        let outputs = self
            .session
            .run(ort::inputs![tensor])
            .map_err(|e| DoomScrollError::Inference(format!("palm run: {e}")))?;

        let (_, reg_data) = outputs[self.regress_idx]
            .try_extract_tensor::<f32>()
            .map_err(|e| DoomScrollError::Inference(format!("palm extract regress: {e}")))?;
        let (_, score_data) = outputs[self.score_idx]
            .try_extract_tensor::<f32>()
            .map_err(|e| DoomScrollError::Inference(format!("palm extract score: {e}")))?;

        let count = self.anchors.len().min(score_data.len()).min(reg_data.len() / 18);
        let mut candidates = Vec::new();
        for i in 0..count {
            let s = sigmoid(score_data[i]);
            if s < self.score_threshold {
                continue;
            }
            let a = self.anchors[i];
            let r = &reg_data[i * 18..i * 18 + 18];

            let cx = r[0] / input_size + a.x;
            let cy = r[1] / input_size + a.y;
            let bw = r[2] / input_size;
            let bh = r[3] / input_size;

            let bbox = [
                (cx - bw * 0.5) * scale - pad_bias_x,
                (cy - bh * 0.5) * scale - pad_bias_y,
                (cx + bw * 0.5) * scale - pad_bias_x,
                (cy + bh * 0.5) * scale - pad_bias_y,
            ];

            let mut keypoints = [(0.0f32, 0.0f32); 7];
            for k in 0..7 {
                keypoints[k] = (
                    (r[4 + k * 2] / input_size + a.x) * scale - pad_bias_x,
                    (r[4 + k * 2 + 1] / input_size + a.y) * scale - pad_bias_y,
                );
            }

            candidates.push(PalmDetection {
                bbox,
                keypoints,
                score: s,
            });
        }

        Ok(nms(candidates, self.nms_threshold))
    }
}
