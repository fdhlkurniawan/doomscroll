use std::path::Path;

use windows::core::PWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
};

use crate::config::AppProfile;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForegroundInfo {
    pub hwnd_raw: isize,
    pub process_name: String,
    pub window_title: String,
}

/// Queries the currently focused Windows window process name and title.
pub fn query_foreground_window() -> Option<ForegroundInfo> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }

        let mut title_buf = [0u16; 512];
        let title_len = GetWindowTextW(hwnd, &mut title_buf);
        let window_title = if title_len > 0 {
            String::from_utf16_lossy(&title_buf[..title_len as usize])
        } else {
            String::new()
        };

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }

        let process_name = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(handle) => {
                let mut path_buf = [0u16; 512];
                let mut size = path_buf.len() as u32;
                let res = QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_WIN32,
                    PWSTR(path_buf.as_mut_ptr()),
                    &mut size,
                );
                let _ = CloseHandle(handle);
                if res.is_ok() && size > 0 {
                    let full = String::from_utf16_lossy(&path_buf[..size as usize]);
                    Path::new(&full)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase()
                } else {
                    String::new()
                }
            }
            Err(_) => String::new(),
        };

        Some(ForegroundInfo {
            hwnd_raw: hwnd.0 as isize,
            process_name,
            window_title,
        })
    }
}

/// Maps a foreground process name and title to the most comfortable `AppProfile`.
/// Returns `None` for DoomScroll itself or empty titles so profile won't flicker.
pub fn classify_window(process_name: &str, window_title: &str) -> Option<AppProfile> {
    let proc = process_name.to_ascii_lowercase();
    let title = window_title.to_ascii_lowercase();

    if proc.contains("doomscroll") {
        return None;
    }

    // Short-form vertical video (discrete Up/Down)
    if proc.contains("tiktok")
        || title.contains("tiktok")
        || title.contains("instagram") && title.contains("reel")
        || title.contains("youtube shorts")
        || title.contains("/shorts")
    {
        return Some(AppProfile::ShortVideo);
    }

    // Presentations (discrete Left/Right)
    if proc == "powerpnt.exe"
        || proc == "soffice.bin" && title.contains("impress")
        || title.contains("google slides")
        || title.contains("powerpoint")
    {
        return Some(AppProfile::Presentation);
    }

    // Media players (discrete Next/Prev)
    if matches!(
        proc.as_str(),
        "spotify.exe" | "vlc.exe" | "mpv.exe" | "potplayermini64.exe" | "wmplayer.exe" | "music.ui.exe"
    ) {
        return Some(AppProfile::MediaPlayer);
    }

    // Standard YouTube (smooth scroll + video)
    if title.contains("youtube") {
        return Some(AppProfile::YouTube);
    }

    // PDF readers, documents, notes, webtoons, browsers (smooth reading scroll)
    if matches!(
        proc.as_str(),
        "acrobat.exe"
            | "acrord32.exe"
            | "sumatrapdf.exe"
            | "foxitpdfreader.exe"
            | "winword.exe"
            | "obsidian.exe"
            | "notion.exe"
            | "code.exe"
            | "chrome.exe"
            | "msedge.exe"
            | "firefox.exe"
            | "brave.exe"
            | "opera.exe"
            | "vivaldi.exe"
    ) || title.contains(".pdf")
        || title.contains("webtoon")
        || title.contains("google docs")
    {
        return Some(AppProfile::Reading);
    }

    None
}

/// Debounces automatic profile switching (~400 ms stability) and honors manual overrides
/// for the current window until the user switches to a different window.
pub struct ProfileAutoDetector {
    debounce_ms: f64,
    candidate_profile: Option<AppProfile>,
    candidate_since_ms: f64,
    manual_override_hwnd: Option<isize>,
    last_hwnd: Option<isize>,
}

impl Default for ProfileAutoDetector {
    fn default() -> Self {
        Self::new(400.0)
    }
}

impl ProfileAutoDetector {
    pub fn new(debounce_ms: f64) -> Self {
        Self {
            debounce_ms,
            candidate_profile: None,
            candidate_since_ms: 0.0,
            manual_override_hwnd: None,
            last_hwnd: None,
        }
    }

    pub fn mark_manual_override(&mut self, hwnd_raw: Option<isize>) {
        self.manual_override_hwnd = hwnd_raw.or(self.last_hwnd);
        self.candidate_profile = None;
    }

    pub fn clear_override(&mut self) {
        self.manual_override_hwnd = None;
    }

    /// Evaluates the current foreground window and returns `Some(new_profile)` only when
    /// a stable switch away from `current_profile` should occur.
    pub fn update(
        &mut self,
        info: Option<&ForegroundInfo>,
        current_profile: AppProfile,
        now_ms: f64,
    ) -> Option<AppProfile> {
        let info = info?;
        if self.last_hwnd != Some(info.hwnd_raw) {
            self.last_hwnd = Some(info.hwnd_raw);
            if self.manual_override_hwnd.is_some()
                && self.manual_override_hwnd != Some(info.hwnd_raw)
            {
                self.manual_override_hwnd = None;
            }
        }

        if self.manual_override_hwnd == Some(info.hwnd_raw) {
            return None;
        }

        let detected = classify_window(&info.process_name, &info.window_title)?;
        if detected == current_profile {
            self.candidate_profile = None;
            return None;
        }

        if self.candidate_profile == Some(detected) {
            if now_ms - self.candidate_since_ms >= self.debounce_ms {
                self.candidate_profile = None;
                return Some(detected);
            }
        } else {
            self.candidate_profile = Some(detected);
            self.candidate_since_ms = now_ms;
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_common_windows_accurately() {
        assert_eq!(
            classify_window("chrome.exe", "TikTok - Make Your Day"),
            Some(AppProfile::ShortVideo)
        );
        assert_eq!(
            classify_window("msedge.exe", "Instagram Reels - Chrome"),
            Some(AppProfile::ShortVideo)
        );
        assert_eq!(
            classify_window("chrome.exe", "YouTube Shorts - Funny"),
            Some(AppProfile::ShortVideo)
        );
        assert_eq!(
            classify_window("chrome.exe", "Rust Tutorial - YouTube"),
            Some(AppProfile::YouTube)
        );
        assert_eq!(
            classify_window("SumatraPDF.exe", "paper.pdf"),
            Some(AppProfile::Reading)
        );
        assert_eq!(
            classify_window("POWERPNT.EXE", "Deck.pptx - PowerPoint"),
            Some(AppProfile::Presentation)
        );
        assert_eq!(
            classify_window("Spotify.exe", "Lo-Fi Beats"),
            Some(AppProfile::MediaPlayer)
        );
        assert_eq!(classify_window("doomscroll.exe", "DoomScroll"), None);
    }

    #[test]
    fn debounces_switches_and_respects_manual_override_per_window() {
        let mut det = ProfileAutoDetector::new(400.0);
        let tt = ForegroundInfo {
            hwnd_raw: 101,
            process_name: "chrome.exe".into(),
            window_title: "TikTok - Chrome".into(),
        };
        let pdf = ForegroundInfo {
            hwnd_raw: 202,
            process_name: "SumatraPDF.exe".into(),
            window_title: "book.pdf".into(),
        };

        assert_eq!(det.update(Some(&tt), AppProfile::Reading, 0.0), None);
        assert_eq!(det.update(Some(&tt), AppProfile::Reading, 300.0), None);
        assert_eq!(
            det.update(Some(&tt), AppProfile::Reading, 450.0),
            Some(AppProfile::ShortVideo)
        );

        // User manually overrides back to Reading while staying on hwnd 101
        det.mark_manual_override(Some(101));
        assert_eq!(det.update(Some(&tt), AppProfile::Reading, 1000.0), None);

        // Switching to hwnd 202 clears override
        assert_eq!(det.update(Some(&pdf), AppProfile::ShortVideo, 1100.0), None);
        assert_eq!(
            det.update(Some(&pdf), AppProfile::ShortVideo, 1600.0),
            Some(AppProfile::Reading)
        );
    }
}
