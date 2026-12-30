use std::fs;
use std::path::PathBuf;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

use crate::config::app_data_dir;

/// Kept alive inside Tauri managed state so buffered log lines flush cleanly.
pub struct LogGuard(#[allow(dead_code)] pub WorkerGuard);

pub fn init_logging() -> (PathBuf, Option<LogGuard>) {
    let log_dir = app_data_dir().join("logs");
    let _ = fs::create_dir_all(&log_dir);

    let file_appender = tracing_appender::rolling::daily(&log_dir, "doomscroll.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("doomscroll=info,doomscroll_lib=info,info"));

    let init_res = tracing_subscriber::fmt()
        .with_writer(non_blocking)
        .with_ansi(false)
        .with_env_filter(filter)
        .try_init();

    let log_guard = if init_res.is_ok() {
        Some(LogGuard(guard))
    } else {
        None
    };

    tracing::info!(?log_dir, "Logger DoomScroll aktif (tanpa data gambar/frame)");
    (log_dir, log_guard)
}
