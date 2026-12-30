pub mod landmark;
pub mod palm;

use std::path::{Path, PathBuf};

use ort::environment::Environment;

use crate::error::DoomScrollError;
use crate::inference::landmark::{
    roi_from_landmarks, roi_from_palm, HandLandmarkModel, HandLandmarks, HandRoi,
    HAND_MODEL_FILENAME,
};
use crate::inference::palm::{PalmDetector, PALM_MODEL_FILENAME};

pub const MIN_HAND_SCORE: f32 = 0.5;

/// Resolves the `resources/models` folder beside the executable or inside `CARGO_MANIFEST_DIR`.
pub fn resolve_models_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("resources").join("models");
            if candidate.exists() {
                return candidate;
            }
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("models")
}

pub fn models_available(models_dir: &Path) -> bool {
    models_dir.join(PALM_MODEL_FILENAME).exists()
        && models_dir.join(HAND_MODEL_FILENAME).exists()
}

pub fn create_ort_env() -> Result<Environment, DoomScrollError> {
    ort::init()
        .with_name("doomscroll")
        .build()
        .map_err(|e| DoomScrollError::Inference(format!("ort init: {e}")))
}

pub struct HandTracker {
    env: Option<Environment>,
    models_dir: PathBuf,
    palm: Option<PalmDetector>,
    landmark: Option<HandLandmarkModel>,
    prev_roi: Option<HandRoi>,
}

impl HandTracker {
    pub fn new(models_dir: PathBuf) -> Self {
        Self {
            env: None,
            models_dir,
            palm: None,
            landmark: None,
            prev_roi: None,
        }
    }

    pub fn is_loaded(&self) -> bool {
        self.palm.is_some() && self.landmark.is_some()
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    pub fn ensure_loaded(&mut self) -> Result<(), DoomScrollError> {
        if self.is_loaded() {
            return Ok(());
        }
        let env = match self.env.as_ref() {
            Some(e) => e.clone(),
            None => {
                let e = create_ort_env()?;
                self.env = Some(e.clone());
                e
            }
        };
        let palm_path = self.models_dir.join(PALM_MODEL_FILENAME);
        let hand_path = self.models_dir.join(HAND_MODEL_FILENAME);
        self.palm = Some(PalmDetector::new(&env, &palm_path)?);
        self.landmark = Some(HandLandmarkModel::new(&env, &hand_path)?);
        tracing::info!(dir = %self.models_dir.display(), "Model ONNX DoomScroll dimuat (CPU)");
        Ok(())
    }

    /// Drops both ONNX sessions & cached ROI to reclaim memory during hotkey lock / long idle.
    pub fn unload(&mut self) {
        self.palm = None;
        self.landmark = None;
        self.prev_roi = None;
        tracing::info!("Sesi ONNX DoomScroll dilepas (lazy drop)");
    }

    pub fn palm_mut(&mut self) -> Option<&mut PalmDetector> {
        self.palm.as_mut()
    }

    pub fn landmark_mut(&mut self) -> Option<&mut HandLandmarkModel> {
        self.landmark.as_mut()
    }

    /// Runs palm detection only when no previous ROI is cached; otherwise tracks directly.
    pub fn track(
        &mut self,
        rgb: &[u8],
        width: u32,
        height: u32,
    ) -> Result<Option<HandLandmarks>, DoomScrollError> {
        self.ensure_loaded()?;

        let roi = if let Some(cached) = self.prev_roi {
            cached
        } else {
            let palm = self.palm.as_mut().expect("palm loaded");
            let dets = palm.detect(rgb, width, height)?;
            let Some(best) = dets.first() else {
                return Ok(None);
            };
            roi_from_palm(best)
        };

        let lm_model = self.landmark.as_mut().expect("landmark loaded");
        let result = lm_model.infer(rgb, width, height, &roi)?;
        if result.score < MIN_HAND_SCORE {
            self.prev_roi = None;
            return Ok(None);
        }

        self.prev_roi = Some(roi_from_landmarks(&result.landmarks));
        Ok(Some(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inference::landmark::{
        project_point, unproject_point, warp_crop_bilinear, Point3D, HAND_INPUT_SIZE,
    };
    use crate::inference::palm::{generate_palm_anchors, PALM_ANCHOR_COUNT};

    #[test]
    fn palm_anchors_match_opencv_zoo_layout() {
        let anchors = generate_palm_anchors();
        assert_eq!(anchors.len(), PALM_ANCHOR_COUNT);
        // First cell of 24×24 grid (2 anchors)
        assert!((anchors[0].x - 0.5 / 24.0).abs() < 1e-6);
        assert!((anchors[0].y - 0.5 / 24.0).abs() < 1e-6);
        assert!((anchors[1].x - 0.5 / 24.0).abs() < 1e-6);
        assert!((anchors[2].x - 1.5 / 24.0).abs() < 1e-6);
        // Last cell of 24×24 grid
        assert!((anchors[1151].x - 23.5 / 24.0).abs() < 1e-6);
        assert!((anchors[1151].y - 23.5 / 24.0).abs() < 1e-6);
        // First cell of 12×12 grid (6 anchors)
        assert!((anchors[1152].x - 0.5 / 12.0).abs() < 1e-6);
        assert!((anchors[1152].y - 0.5 / 12.0).abs() < 1e-6);
        // Last cell of 12×12 grid
        assert!((anchors[2015].x - 11.5 / 12.0).abs() < 1e-6);
        assert!((anchors[2015].y - 11.5 / 12.0).abs() < 1e-6);
    }

    #[test]
    fn affine_projection_round_trips_under_rotation() {
        let roi = HandRoi {
            center: (312.5, 248.2),
            box_size: 260.0,
            rotation_rad: 0.73,
        };
        for &(px, py) in &[(312.5, 248.2), (240.0, 190.0), (405.0, 310.0), (350.0, 150.0)] {
            let (lx, ly) = project_point(&roi, px, py);
            let (rx, ry) = unproject_point(&roi, lx, ly);
            assert!((px - rx).abs() < 1e-3, "x mismatch: {px} vs {rx}");
            assert!((py - ry).abs() < 1e-3, "y mismatch: {py} vs {ry}");
        }
    }

    #[test]
    fn bilinear_warp_identity_preserves_solid_color() {
        let w = 224u32;
        let h = 224u32;
        let mut rgb = vec![0u8; (w * h * 3) as usize];
        for px in rgb.chunks_exact_mut(3) {
            px[0] = 255;
            px[1] = 128;
            px[2] = 0;
        }
        let roi = HandRoi {
            center: (112.0, 112.0),
            box_size: 224.0,
            rotation_rad: 0.0,
        };
        let mut dst = vec![0.0f32; HAND_INPUT_SIZE * HAND_INPUT_SIZE * 3];
        warp_crop_bilinear(&rgb, w, h, &roi, &mut dst);
        let mid = (112 * HAND_INPUT_SIZE + 112) * 3;
        assert!((dst[mid] - 1.0).abs() < 1e-3);
        assert!((dst[mid + 1] - 128.0 / 255.0).abs() < 1e-3);
        assert!(dst[mid + 2].abs() < 1e-3);
    }

    #[test]
    fn roi_from_landmarks_produces_positive_box_and_upright_angle() {
        let mut lm = [Point3D {
            x: 320.0,
            y: 260.0,
            z: 0.0,
        }; 21];
        lm[0] = Point3D { x: 320.0, y: 340.0, z: 0.0 }; // wrist
        lm[5] = Point3D { x: 280.0, y: 240.0, z: 0.0 };
        lm[9] = Point3D { x: 320.0, y: 220.0, z: 0.0 }; // middle MCP straight above wrist
        lm[17] = Point3D { x: 360.0, y: 245.0, z: 0.0 };
        lm[12] = Point3D { x: 320.0, y: 150.0, z: 0.0 };

        let roi = roi_from_landmarks(&lm);
        assert!(roi.rotation_rad.abs() < 1e-3, "upright hand should have ~0 rad rotation");
        assert!(roi.box_size > 180.0);
        assert!(roi.center.1 < 260.0, "shift should move ROI slightly upward toward fingertips");
    }
}
