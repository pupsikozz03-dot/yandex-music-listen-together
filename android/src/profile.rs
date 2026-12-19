//! Профиль и настройки.

use crate::{original, sys, App, Prof, T};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedPixelBuffer, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use yamusic_core::api::{self, Api};
use yamusic_core::audio::eq;
use yamusic_core::config::{log, Config};
use yamusic_core::player::{Cmd, Player};
use yamusic_core::update::{self, AppInfo, Release};
use sha2::{Digest, Sha256};

const APP: AppInfo<'static> = AppInfo {
    name: "yamusic-rs",
    version: env!("CARGO_PKG_VERSION"),
    repository: env!("CARGO_PKG_REPOSITORY"),
};

const SUPPORT_CHAT: &str = "https://github.com/pupsikozz03-dot/yandex-music-listen-together/issues";

thread_local! {
    static API: RefCell<Option<Arc<Api>>> = const { RefCell::new(None) };
    static LATEST: RefCell<Option<Release>> = const { RefCell::new(None) };
    static UPDATING: RefCell<bool> = const { RefCell::new(false) };
}

/// Картинки тем из APK оригинала.
pub fn load_pictures(ui: &App) {
    let Some(mut apk) = original::Apk::open_density_split() else {
        log("сплит с картинками оригинала не найден");
        return;
    };
    let mut picture = |name: &str| {
        let img = image::load_from_memory(&apk.raster(name)?).ok()?.into_rgba8();
        Some(Image::from_rgba8(SharedPixelBuffer::clone_from_slice(img.as_raw(), img.width(), img.height())))
    };
    let p = ui.global::<Prof>();
    p.set_theme_system(picture("system_theme").unwrap_or_default());
    p.set_theme_light(picture("light_theme").unwrap_or_default());
    p.set_theme_dark(picture("dark_theme").unwrap_or_default());
}

/// Настройки из config.json в интерфейс и плеер, кнопки экранов настроек.
pub fn bind(ui: &App, player: &Player) {
    let c = Config::load();
    let p = ui.global::<Prof>();
    p.set_theme(match c.theme.as_str() {
        "light" => 1,
        "dark" => 2,
        _ => 0,
    });
    apply_theme(ui);
    p.set_kids(!c.allow_explicit);
    p.set_to_end(c.add_to_end);
    p.set_wave_motion(c.wave_motion);
    p.set_crossfade(c.crossfade_secs > 0);
    p.set_updates(c.check_updates);
    p.set_eq_on(c.eq_on);
    p.set_eq_preset(c.eq_preset.min(eq::PRESETS.len() - 1) as i32);
    p.set_eq_gains(gains_model(&c.eq_gains));
    let names: Vec<SharedString> = eq::PRESETS.iter().map(|(n, _)| (*n).into()).collect();
    p.set_eq_presets(ModelRc::from(Rc::new(VecModel::from(names))));
    p.set_version(env!("CARGO_PKG_VERSION").into());
    api::ALLOW_EXPLICIT.store(c.allow_explicit, Relaxed);
    api::ADD_TO_END.store(c.add_to_end, Relaxed);
    player.send(Cmd::AllowExplicit(c.allow_explicit));
    player.send(Cmd::Crossfade(c.crossfade()));
    player.eq.set(c.eq_on, c.eq_preamp, &c.eq_gains);
    if c.check_updates {
        check_updates(ui);
    }

    let weak = ui.as_weak();
    let pl = player.clone();
    p.on_changed(move || {
        let Some(ui) = weak.upgrade() else { return };
        let p = ui.global::<Prof>();
        let mut c = Config::load();
        c.theme = ["system", "light", "dark"][p.get_theme().clamp(0, 2) as usize].into();
        apply_theme(&ui);
        let allow = !p.get_kids();
        if allow != c.allow_explicit {
            api::ALLOW_EXPLICIT.store(allow, Relaxed);
            pl.send(Cmd::AllowExplicit(allow));
        }
        c.allow_explicit = allow;
        c.add_to_end = p.get_to_end();
        c.wave_motion = p.get_wave_motion();
        let crossfade = if p.get_crossfade() { c.crossfade_len() } else { 0 };
        if crossfade != c.crossfade_secs {
            c.crossfade_secs = crossfade;
            pl.send(Cmd::Crossfade(c.crossfade()));
        }
        api::ADD_TO_END.store(c.add_to_end, Relaxed);
        if p.get_updates() && !c.check_updates {
            check_updates(&ui);
        }
        c.check_updates = p.get_updates();
        c.save();
    });

    let weak = ui.as_weak();
    p.on_less_ai_changed(move || {
        let Some(ui) = weak.upgrade() else { return };
        let on = ui.global::<Prof>().get_less_ai();
        api::LESS_AI.store(on, Relaxed);
        let Some(api) = API.with(|a| a.borrow().clone()) else { return };
        std::thread::spawn(move || {
            if let Err(e) = api.set_account_setting("aiContentReductionEnabled", if on { "true" } else { "false" }) {
                log(format!("меньше ИИ: {e}"));
            }
        });
    });

    let (weak, pl) = (ui.as_weak(), player.clone());
    p.on_eq_changed(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut c = Config::load();
        c.eq_on = ui.global::<Prof>().get_eq_on();
        pl.eq.set(c.eq_on, c.eq_preamp, &c.eq_gains);
        c.save();
    });

    let (weak, pl) = (ui.as_weak(), player.clone());
    p.on_eq_band(move |i, v| {
        let Some(ui) = weak.upgrade() else { return };
        let mut c = Config::load();
        let Some(g) = c.eq_gains.get_mut(i.max(0) as usize) else { return };
        *g = (v * 2.0).round() / 2.0;
        c.eq_preset = 0;
        let p = ui.global::<Prof>();
        p.get_eq_gains().set_row_data(i as usize, *g);
        p.set_eq_preset(0);
        pl.eq.set(c.eq_on, c.eq_preamp, &c.eq_gains);
        c.save();
    });

    let (weak, pl) = (ui.as_weak(), player.clone());
    p.on_eq_pick(move |i| {
        let Some(ui) = weak.upgrade() else { return };
        let i = (i.max(0) as usize).min(eq::PRESETS.len() - 1);
        let mut c = Config::load();
        c.eq_preset = i;
        // «Своя настройка» оставляет то, что накручено руками.
        if i > 0 {
            c.eq_gains = eq::PRESETS[i].1;
        }
        let p = ui.global::<Prof>();
        p.set_eq_preset(i as i32);
        p.set_eq_gains(gains_model(&c.eq_gains));
        pl.eq.set(c.eq_on, c.eq_preamp, &c.eq_gains);
        c.save();
    });

    let weak = ui.as_weak();
    p.on_link(move |id| {
        let url = match id.as_str() {
            "plus" => "https://plus.yandex.ru/my".to_string(),
            "support" => SUPPORT_CHAT.into(),
            "account" => "https://id.yandex.ru/personal".into(),
            "help" => "https://yandex.ru/support/music-app-android/".into(),
            "donate" => "https://pay.cloudtips.ru/p/d737d8b7".into(),
            "terms" => "https://yandex.ru/legal/music_mobile_agreement/".into(),
            "privacy" => "https://yandex.ru/legal/confidential/".into(),
            "recommendations" => "https://music.yandex.ru/legal/recommendations/ru/#music".into(),
            "components" => env!("CARGO_PKG_REPOSITORY").into(),
            "update" => {
                if let Some(ui) = weak.upgrade() {
                    start_update(&ui);
                }
                return;
            }
            "check-update" => {
                if let Some(ui) = weak.upgrade() {
                    check_updates_manual(&ui);
                }
                return;
            }
            _ => return,
        };
        if !url.is_empty() {
            sys::open_url(&url);
        }
    });
}

/// Имя, логин, аватар и «Меньше ИИ» вошедшего аккаунта.
pub fn start(ui: &App, api: Arc<Api>) {
    API.with(|a| *a.borrow_mut() = Some(api.clone()));
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let about = api.about();
        let login = api.account().map(|a| a.login).unwrap_or_default();
        let less_ai = api.account_settings().ok().and_then(|v| v.get("aiContentReductionEnabled").and_then(|b| b.as_bool()));
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else { return };
            let p = ui.global::<Prof>();
            p.set_login(login.into());
            if let Some(on) = less_ai {
                api::LESS_AI.store(on, Relaxed);
                p.set_less_ai(on);
            }
            match about {
                Ok((name, avatar)) => {
                    p.set_name(name.into());
                    if let Some(url) = avatar {
                        let url = url.replace("islands-retina-50", "islands-200");
                        let weak = ui.as_weak();
                        crate::IMAGES.with(|i| {
                            i.get(&url, 160, move |img| {
                                if let Some(ui) = weak.upgrade() {
                                    ui.global::<Prof>().set_avatar(img.clone());
                                }
                            })
                        });
                    }
                }
                Err(e) => log(format!("профиль: {e}")),
            }
        });
    });
}

/// Забыть аккаунт: профиль пустой до следующего входа.
pub fn clear(ui: &App) {
    API.with(|a| *a.borrow_mut() = None);
    let p = ui.global::<Prof>();
    p.set_screen(0);
    p.set_name("".into());
    p.set_login("".into());
    p.set_avatar(Image::default());
}

fn apply_theme(ui: &App) {
    let dark = match ui.global::<Prof>().get_theme() {
        1 => false,
        2 => true,
        _ => sys::night_mode(),
    };
    ui.global::<T>().set_dark(dark);
}

fn check_updates(ui: &App) {
    let weak = ui.as_weak();
    std::thread::spawn(move || match update::check(APP) {
        Ok(Some(r)) => {
            let _ = slint::invoke_from_event_loop(move || {
                let ver = r.version.clone();
                let notes = r.notes.clone();
                LATEST.with(|p| *p.borrow_mut() = Some(r));
                if let Some(ui) = weak.upgrade() {
                    let p = ui.global::<Prof>();
                    p.set_update(ver.into());
                    p.set_update_notes(notes.into());
                    p.set_check_status("".into());
                }
            });
        }
        Ok(None) => {}
        Err(e) => log(format!("обновления: {e}")),
    });
}

fn check_updates_manual(ui: &App) {
    let p = ui.global::<Prof>();
    if p.get_check_status() == "Проверяем…" {
        return;
    }
    p.set_check_status("Проверяем…".into());
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let res = update::check(APP);
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else { return };
            let p = ui.global::<Prof>();
            match res {
                Ok(Some(r)) => {
                    let ver = r.version.clone();
                    let notes = r.notes.clone();
                    LATEST.with(|l| *l.borrow_mut() = Some(r));
                    p.set_update(ver.into());
                    p.set_update_notes(notes.into());
                    p.set_check_status("".into());
                }
                Ok(None) => {
                    p.set_check_status("У вас установлена последняя версия".into());
                }
                Err(e) => {
                    log(format!("обновления: {e}"));
                    p.set_check_status(format!("Ошибка проверки: {e}").into());
                }
            }
        });
    });
}

fn start_update(ui: &App) {
    let Some(rel) = LATEST.with(|p| p.borrow().clone()) else { return };
    let Some((url, size, sha)) = rel.apk else {
        sys::open_url(&rel.page);
        return;
    };
    let busy = UPDATING.with(|u| {
        let mut u = u.borrow_mut();
        if *u { true } else { *u = true; false }
    });
    if busy {
        crate::toast("Обновление уже скачивается…");
        return;
    }
    ui.global::<Prof>().set_update_progress("Скачивание: 0%".into());
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        use std::io::Read;
        let res = (|| -> Result<(), String> {
            let mut resp = update::http_client(APP)?
                .get(&url)
                .timeout(std::time::Duration::from_secs(600))
                .send()
                .and_then(|r| r.error_for_status())
                .map_err(|e| format!("загрузка: {}", yamusic_core::config::chain(&e)))?;
            let total = resp.content_length().unwrap_or(size).max(1);
            let mut bytes = Vec::with_capacity(total as usize);
            let mut buf = [0u8; 65536];
            let mut last_pct = 0u64;
            loop {
                let n = resp.read(&mut buf).map_err(|e| format!("загрузка: {e}"))?;
                if n == 0 {
                    break;
                }
                bytes.extend_from_slice(&buf[..n]);
                let pct = ((bytes.len() as u64) * 100 / total).min(100);
                if pct >= last_pct + 2 || pct == 100 {
                    last_pct = pct;
                    let weak = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = weak.upgrade() {
                            ui.global::<Prof>().set_update_progress(format!("Скачивание: {pct}%").into());
                        }
                    });
                }
            }
            if bytes.len() as u64 != size {
                return Err("файл скачался не целиком".into());
            }
            let got: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
            if got != sha {
                return Err("контрольная сумма не совпала".into());
            }
            let dir = yamusic_core::config::cache_dir();
            let _ = std::fs::create_dir_all(&dir);
            std::fs::write(dir.join("update.apk"), &bytes).map_err(|e| e.to_string())?;
            if !sys::install_apk() {
                return Err("не удалось открыть установщик".into());
            }
            Ok(())
        })();
        let _ = slint::invoke_from_event_loop(move || {
            UPDATING.with(|u| *u.borrow_mut() = false);
            if let Some(ui) = weak.upgrade() {
                ui.global::<Prof>().set_update_progress("".into());
            }
            if let Err(e) = res {
                log(format!("обновление apk: {e}"));
                crate::toast(format!("Ошибка обновления: {e}"));
            }
        });
    });
}

fn gains_model(g: &[f32; 10]) -> ModelRc<f32> {
    ModelRc::from(Rc::new(VecModel::from(g.to_vec())))
}
