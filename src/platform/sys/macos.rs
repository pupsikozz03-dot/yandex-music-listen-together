//! macOS: окно через winit, системные папки Apple, один экземпляр через unix-сокет, диалоги Finder/osascript.

use slint::winit_030::{winit, WinitWindowAccessor};
use std::io::Read;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;

const APP_ID: &str = "io.github.pupsikozz03dot.yamusicrs";

pub fn created(w: &slint::Window) -> bool {
    w.with_winit_window(|_| ()).is_some()
}

pub fn prepare(w: &slint::Window) {
    let Ok(img) = image::load_from_memory(include_bytes!("../../../packaging/icons/256.png")) else { return };
    let img = img.to_rgba8();
    let (iw, ih) = img.dimensions();
    if let Ok(icon) = winit::window::Icon::from_rgba(img.into_raw(), iw, ih) {
        w.with_winit_window(|w| w.set_window_icon(Some(icon)));
    }
}

pub fn minimize(w: &slint::Window) {
    w.set_minimized(false);
    w.set_minimized(true);
}

pub fn raise(w: &slint::Window) {
    w.set_minimized(false);
    w.with_winit_window(|w| w.focus_window());
}

pub fn scale(w: &slint::Window) -> f32 {
    w.with_winit_window(|w| w.scale_factor() as f32).unwrap_or(1.0)
}

pub fn wheel_px(_horizontal: bool) -> Option<f32> {
    None
}

pub fn work_area(w: &slint::Window) -> (i32, i32, i32, i32) {
    w.with_winit_window(|w| {
        let m = w.current_monitor()?;
        let (p, s) = (m.position(), m.size());
        Some((p.x, p.y, p.x + s.width as i32, p.y + s.height as i32))
    })
    .flatten()
    .unwrap_or_else(|| {
        let s = w.size();
        (0, 0, s.width as i32, s.height as i32)
    })
}

fn run_osascript(script: &str) -> Option<String> {
    let out = Command::new("osascript").args(["-e", script]).stderr(Stdio::null()).output().ok()?;
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !path.is_empty()).then_some(path)
}

fn escape_applescript(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn pick_image(_: &slint::Window, title: &str) -> Option<String> {
    let t = escape_applescript(title);
    run_osascript(&format!(
        r#"POSIX path of (choose file with prompt "{t}" of type {{"public.jpeg", "public.png"}})"#
    ))
}

pub fn pick_audio(_: &slint::Window, title: &str) -> Vec<String> {
    let t = escape_applescript(title);
    let script = format!(
        r#"set fs to (choose file with prompt "{t}" of type {{"public.audio", "public.mp3", "org.xiph.flac"}} with multiple selections allowed)
set out to ""
repeat with f in fs
    set out to out & POSIX path of f & linefeed
end repeat
return out"#
    );
    run_osascript(&script)
        .map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect())
        .unwrap_or_default()
}

pub fn pick_folder(_: &slint::Window, title: &str, start: &str) -> Option<String> {
    let t = escape_applescript(title);
    let p = escape_applescript(start);
    let script = if start.is_empty() {
        format!(r#"POSIX path of (choose folder with prompt "{t}")"#)
    } else {
        format!(r#"POSIX path of (choose folder with prompt "{t}" default location POSIX file "{p}")"#)
    };
    run_osascript(&script)
}

pub fn open_url(url: &str) {
    if let Ok(mut child) = Command::new("open").arg(url).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        std::thread::spawn(move || child.wait());
    }
}

pub fn reveal_file(path: &str) {
    if let Ok(mut child) = Command::new("open").args(["-R", path]).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        std::thread::spawn(move || child.wait());
    }
}

#[allow(dead_code)]
pub fn trim_memory() {}

pub fn release_memory() {}

pub fn system_light_theme() -> bool {
    let out = Command::new("defaults").args(["read", "-g", "AppleInterfaceStyle"]).stderr(Stdio::null()).output();
    !matches!(out, Ok(o) if o.status.success() && String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("Dark"))
}

pub fn preferred_languages() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(o) = Command::new("defaults").args(["read", "-g", "AppleLanguages"]).stderr(Stdio::null()).output() {
        if o.status.success() {
            for line in String::from_utf8_lossy(&o.stdout).lines() {
                let s = line.trim().trim_matches(|c| c == '"' || c == ',' || c == '(' || c == ')').trim();
                if !s.is_empty() {
                    out.push(s.to_string());
                }
            }
        }
    }
    if out.is_empty() {
        if let Some(v) = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty()) {
            out.push(v);
        }
    }
    out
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

pub fn music_dir() -> PathBuf {
    home().join("Music")
}

pub fn hostname() -> Option<String> {
    let out = Command::new("scutil").args(["--get", "LocalHostName"]).stderr(Stdio::null()).output().ok()?;
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && !name.is_empty() {
        return Some(name);
    }
    let out = Command::new("hostname").stderr(Stdio::null()).output().ok()?;
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !name.is_empty()).then_some(name)
}

thread_local! {
    static CLIPBOARD: std::cell::RefCell<Option<arboard::Clipboard>> = const { std::cell::RefCell::new(None) };
}

pub fn copy_text(text: &str) {
    CLIPBOARD.with(|c| {
        let mut c = c.borrow_mut();
        if c.is_none() {
            *c = arboard::Clipboard::new().ok();
        }
        if let Some(c) = c.as_mut() {
            let _ = c.set_text(text);
        }
    });
}

pub fn copy_image(width: u32, height: u32, rgba: &[u8]) {
    CLIPBOARD.with(|c| {
        let mut c = c.borrow_mut();
        if c.is_none() {
            *c = arboard::Clipboard::new().ok();
        }
        if let Some(c) = c.as_mut() {
            let image = arboard::ImageData { width: width as usize, height: height as usize, bytes: rgba.into() };
            let _ = c.set_image(image);
        }
    });
}

fn autostart_file() -> PathBuf {
    home().join("Library").join("LaunchAgents").join(format!("{APP_ID}.plist"))
}

pub fn autostart_enabled() -> bool {
    autostart_file().exists()
}

pub fn set_autostart(on: bool) -> bool {
    let file = autostart_file();
    if !on {
        return std::fs::remove_file(&file).is_ok() || !file.exists();
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{APP_ID}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
"#,
        exe.display()
    );
    file.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&file, plist).is_ok()
}

pub fn refresh_autostart() {
    if autostart_enabled() {
        set_autostart(true);
    }
}

fn socket_path() -> PathBuf {
    std::env::temp_dir().join(format!("yamusic-rs-{}.sock", std::env::var("USER").unwrap_or_default()))
}

static LISTENER: Mutex<Option<UnixListener>> = Mutex::new(None);

pub fn claim_instance() -> bool {
    let path = socket_path();
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            if UnixStream::connect(&path).is_ok() {
                return false;
            }
            let _ = std::fs::remove_file(&path);
            match UnixListener::bind(&path) {
                Ok(l) => l,
                Err(_) => return true,
            }
        }
        Err(_) => return true,
    };
    *LISTENER.lock().unwrap() = Some(listener);
    true
}

pub fn wake_existing() {
    use std::io::Write;
    if let Ok(mut s) = UnixStream::connect(socket_path()) {
        let _ = s.write_all(b"show");
    }
}

pub fn on_wake(f: impl Fn() + Send + 'static) {
    let Some(listener) = LISTENER.lock().unwrap().take() else { return };
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let mut buf = [0u8; 4];
            if s.read(&mut buf).is_ok_and(|n| n > 0) {
                f();
            }
        }
    });
}

pub fn cleanup() {
    let _ = std::fs::remove_file(socket_path());
}
