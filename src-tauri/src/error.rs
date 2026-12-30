use thiserror::Error;

#[derive(Debug, Error)]
pub enum DoomScrollError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Tauri error: {0}")]
    Tauri(#[from] tauri::Error),

    #[error("Inference error: {0}")]
    Inference(String),

    #[error("Camera error: {0}")]
    Camera(String),
}
