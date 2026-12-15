# Yandex Music — Listen Together (Desktop & Android)

> Independent native Yandex Music client in **Rust** built around **real-time Listen Together rooms for up to 32 participants** across Windows, Android, and Linux.

[![Release](https://img.shields.io/github/v/release/pupsikozz03-dot/yandex-music-listen-together?label=Latest%20Release&color=ffd60a&labelColor=141416)](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/pupsikozz03-dot/yandex-music-listen-together/total?label=Downloads&color=242428&labelColor=141416)](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases)
[![Support](https://img.shields.io/badge/Support-GitHub%20Issues-242428?labelColor=141416)](https://github.com/pupsikozz03-dot/yandex-music-listen-together/issues)

**[Download for Windows (.exe)](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs.exe)** · **[Download for Android (.apk)](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs-arm64-v8a.apk)** · **[iOS (.ipa)](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs-ios.ipa)** · **[macOS (.dmg)](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs-macos-arm64.dmg)** · **[Русская версия](README.md)**

---

## Listen Together

Designed for **synchronized music listening with friends** across desktop and mobile (PC ↔ Phone, PC ↔ PC, Phone ↔ Phone):

- **Up to 32 participants per room:** the host can configure the room capacity (8 by default, up to 32). All room traffic is encrypted using a key derived from the room code.
- **Roles & granular permissions:**
  - **Host** — controls room capacity, global listener permissions, and member roles.
  - **DJ** — full playback control regardless of listener restrictions.
  - **Listener** — obeys room permissions; the host can independently allow or restrict **track switching**, **seeking**, and **play/pause**. Attempting a restricted action shows a clear notice.
- **Responsive playback sync:** continuous latency estimation with post-start verification after track changes and resuming from pause.
- **Frictionless room joining:** automatic `XXXX-XXXX-XXXX` dash formatting, uppercase input, and keyboard-safe layout on Android.
- **Android background playback:** keeps audio playing and synced when switching to other apps.

---

## Core Client Features

- **Full Yandex Music experience:** My Wave with tuning, search, collection, playlists, albums, artists, podcasts, and audiobooks.
- **Audio & lyrics:** synced lyrics, built-in 10-band equalizer with presets, mini player.
- **Offline downloads:** save tracks as MP3 or FLAC (when available) with cover art and tags organized into `Artist/Album` folders.
- **Customizable UI:** modern and classic themes (light/dark/system), plus a lightweight mode without animations.
- **Desktop integration:** media keys support and Discord Rich Presence ("Listening to …").
- **Lightweight native footprint:** Rust + Slint UI with no Electron or embedded browser (~60–100 MB RAM, single portable executable).

---

## Installation & Getting Started

> Unofficial client, not affiliated with Yandex. Requires your Yandex account (and Yandex Plus for full-length tracks). Credentials/tokens stay locally on your device.

### Windows (10 / 11)
1. Download [`yamusic-rs.exe`](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs.exe) into any folder (no installer required).
2. On first launch, Windows SmartScreen may warn about an unsigned binary — click **More info → Run anyway**.
3. Sign in via [ya.ru/device](https://ya.ru/device) using the code shown in the app.
4. Open **“···” → Listen Together** or the room icon in the player to host or join a room.

### Android (8.0+, arm64-v8a)
1. Download [`yamusic-rs-arm64-v8a.apk`](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs-arm64-v8a.apk) and install it.
2. Updates from **v1.2.6+** can be downloaded and installed right inside **Profile → Check for updates** with live download percentage. *(If you previously had a build older than `v1.2.6` with the legacy package ID, uninstall it once before installing).*

### Linux, macOS & iOS
- **macOS (Apple Silicon, arm64):** [`yamusic-rs-macos-arm64.dmg`](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs-macos-arm64.dmg) is published in releases. Since it is unsigned, right-click → **Open** on first launch (or run `xattr -cr "/Applications/Яндекс Музыка RS.app"`). *Compiled and unit-tested on `macos-latest` CI, not yet tested on physical Mac hardware.*
- **iPhone / iOS (14+, arm64):** [`yamusic-rs-ios.ipa`](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs-ios.ipa) can be sideloaded with **Sideloadly**, **AltStore**, **SideStore**, or **TrollStore**. Includes background playback (`AVAudioSession`) and lock screen controls.
- **Linux (x86_64 / ARM64):** `.deb`, `.rpm`, and `AppImage` packages are built on CI.

---

## Platform Compatibility

| Platform | Package | Status | Notes |
| :--- | :--- | :--- | :--- |
| **Windows 10/11** | `.exe` | Verified | One-click auto-update, tray, Discord RPC, media keys |
| **Android 8.0+** | `.apk` | Verified | Background service, lock screen controls, live-progress updater |
| **iPhone (iOS 14+)** | `.ipa` | Built, testing | Background audio (`AVAudioSession`), lock screen controls, Sideloadly/AltStore |
| **macOS 11+ (arm64)** | `.dmg` | CI tested | Built & tested on `macos-latest` CI, pending real-device check |
| **Linux** | `.deb` / `.rpm` / `AppImage` | CI tested | x86_64 & aarch64, MPRIS support |

> **Yandex Plus requirement:** just like the official app, an active **Yandex Plus** subscription on your account is required for full-length tracks.

---

## Building from Source

Requires Rust (`rust-version = 1.95`):

```powershell
cargo lint
cargo tests
cargo build --release

# Signed Android APK (requires Android SDK / NDK / Java 17)
.\android\build.ps1 -Abi arm64-v8a
```

---

## Support & License

- **Bug reports & feature requests:** [GitHub Issues](https://github.com/pupsikozz03-dot/yandex-music-listen-together/issues) (also linked from the in-app support button).
- **Support development:** [CloudTips](https://pay.cloudtips.ru/p/d737d8b7).
- **License:** **GPL-3.0-only** ([LICENSE](LICENSE)), based on open-source [yamusic-rs](https://github.com/SpolzerMod/yamusic-rs).
