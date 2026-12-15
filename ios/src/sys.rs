//! Системный слой iOS: пути песочницы, UIKit-вызовы, безопасные отступы (safe area) и тема.

use std::ffi::{c_char, CStr, CString};
use std::path::PathBuf;

extern "C" {
    fn ym_ios_open_url(url: *const c_char);
    fn ym_ios_share(text: *const c_char);
    fn ym_ios_hostname() -> *const c_char;
    fn ym_ios_night_mode() -> bool;
    fn ym_ios_status_bar_height() -> f32;
    fn ym_ios_output_sample_rate() -> u32;
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
}

pub fn config_base() -> PathBuf {
    home().join("Library").join("Application Support")
}

pub fn cache_base() -> PathBuf {
    home().join("Library").join("Caches")
}

pub fn output_sample_rate() -> Option<u32> {
    let rate = unsafe { ym_ios_output_sample_rate() };
    (rate > 0).then_some(rate)
}

pub fn hostname() -> Option<String> {
    let ptr = unsafe { ym_ios_hostname() };
    if ptr.is_null() {
        return None;
    }
    let s = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().trim().to_string();
    (!s.is_empty()).then_some(s)
}

pub fn open_url(url: &str) {
    if let Ok(c) = CString::new(url) {
        unsafe { ym_ios_open_url(c.as_ptr()) };
    }
}

/// На iOS установка `.ipa` изнутри приложения невозможна — обновление открывает страницу релиза.
pub fn install_apk() -> bool {
    false
}

pub fn share(text: &str) {
    if let Ok(c) = CString::new(text) {
        unsafe { ym_ios_share(c.as_ptr()) };
    }
}

pub fn package_path(_package: &str) -> Option<PathBuf> {
    None
}

pub fn music_dir() -> Option<PathBuf> {
    Some(home().join("Documents").join("Music"))
}

pub fn scan_file(_path: &std::path::Path) {}

pub fn storage_permission() -> bool {
    true
}

pub fn night_mode() -> bool {
    unsafe { ym_ios_night_mode() }
}

pub fn set_light_bars(_light: bool) {}

pub fn status_bar_height() -> Option<f32> {
    let h = unsafe { ym_ios_status_bar_height() };
    (h > 0.0).then_some(h)
}
