//! Фоновое воспроизведение на iOS (AVAudioSession) и управление с экрана блокировки
//! (MPNowPlayingInfoCenter + MPRemoteCommandCenter).

use std::ffi::CString;
use std::os::raw::{c_char, c_double, c_int};
use std::sync::{Condvar, Mutex, OnceLock};
use yamusic_core::player::{Cmd, Player};

extern "C" {
    fn ym_ios_media_init();
    fn ym_ios_media_update(
        title: *const c_char,
        artist: *const c_char,
        album: *const c_char,
        duration: c_double,
        position: c_double,
        playing: bool,
        art_ptr: *const u8,
        art_len: usize,
    );
    fn ym_ios_media_clear();
}

static PLAYER: OnceLock<Player> = OnceLock::new();
static WAKE: OnceLock<(Mutex<bool>, Condvar)> = OnceLock::new();
static COVER_CACHE: Mutex<(String, Vec<u8>)> = Mutex::new((String::new(), Vec::new()));

pub fn changed() {
    if let Some((lock, cv)) = WAKE.get() {
        *lock.lock().unwrap() = true;
        cv.notify_one();
    }
}

pub fn start(player: Player) {
    let _ = PLAYER.set(player.clone());
    let pair = WAKE.get_or_init(|| (Mutex::new(true), Condvar::new()));
    unsafe { ym_ios_media_init() };
    std::thread::Builder::new()
        .name("ios-media".into())
        .spawn(move || loop {
            {
                let mut dirty = pair.0.lock().unwrap();
                while !*dirty {
                    let (g, _) = pair.1.wait_timeout(dirty, std::time::Duration::from_secs(5)).unwrap();
                    dirty = g;
                    if !*dirty {
                        break;
                    }
                }
                *dirty = false;
            }
            push(&player);
        })
        .ok();
}

fn download_cover(url: &str) -> Vec<u8> {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(6))
        .build()
        .ok()
        .and_then(|c| c.get(url).send().ok())
        .filter(|r| r.status().is_success())
        .and_then(|r| r.bytes().ok())
        .map(|b| b.to_vec())
        .unwrap_or_default()
}

fn push(player: &Player) {
    let st = player.state();
    let Some(track) = st.track else {
        unsafe { ym_ios_media_clear() };
        return;
    };
    let title = CString::new(track.title.as_str()).unwrap_or_default();
    let artist = CString::new(track.artists.as_str()).unwrap_or_default();
    let album = CString::new(track.album.as_str()).unwrap_or_default();
    let pos = if st.playing {
        let dt = st.position_at.map(|t| t.elapsed().as_secs_f32()).unwrap_or(0.0).max(0.0);
        (st.position + dt).min(st.duration.max(0.0))
    } else {
        st.position
    };
    let art = {
        let mut cache = COVER_CACHE.lock().unwrap();
        if cache.0 != track.id {
            let bytes = track.cover_url(400).map(|u| download_cover(&u)).unwrap_or_default();
            *cache = (track.id.clone(), bytes);
        }
        cache.1.clone()
    };
    let (ptr, len) = if art.is_empty() { (std::ptr::null(), 0) } else { (art.as_ptr(), art.len()) };
    unsafe {
        ym_ios_media_update(
            title.as_ptr(),
            artist.as_ptr(),
            album.as_ptr(),
            f64::from(st.duration),
            f64::from(pos),
            st.playing,
            ptr,
            len,
        );
    }
}

/// Коллбэк от MPRemoteCommandCenter (1=Play, 2=Pause, 3=PlayPause, 4=Next, 5=Prev).
#[no_mangle]
pub extern "C" fn ym_ios_on_action(code: c_int) {
    let Some(player) = PLAYER.get() else { return };
    match code {
        1 => {
            let st = player.state();
            if !st.playing {
                if st.paused { player.send(Cmd::Resume); } else { player.send(Cmd::PlayPause); }
            }
        }
        2 => {
            if player.state().playing {
                player.send(Cmd::PlayPause);
            }
        }
        3 => player.send(Cmd::PlayPause),
        4 => player.send(Cmd::Next),
        5 => player.send(Cmd::Prev),
        _ => {}
    }
}

#[no_mangle]
pub extern "C" fn ym_ios_on_seek(seconds: c_double) {
    let Some(player) = PLAYER.get() else { return };
    let _ = player.seek(seconds.max(0.0) as f32);
}
