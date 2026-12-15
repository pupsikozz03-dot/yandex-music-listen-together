<div align="center">

<img src="docs/logo.png" width="112" height="112" alt="">

# Yandex Music: Listen Together (RS)

Lightweight Yandex Music client in Rust for Windows and Android featuring **real-time Listen Together rooms**, member roles, and cross-platform playback sync.

[Русский](README.md) · **English**

[![Release](https://img.shields.io/github/v/release/pupsikozz03-dot/yandex-music-listen-together?color=ffd60a&labelColor=1c1c1f)](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/pupsikozz03-dot/yandex-music-listen-together/total?color=2b2b30&labelColor=1c1c1f)](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases)
[![Stars](https://img.shields.io/github/stars/pupsikozz03-dot/yandex-music-listen-together?color=2b2b30&labelColor=1c1c1f)](https://github.com/pupsikozz03-dot/yandex-music-listen-together/stargazers)

<a href="https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs.exe"><img height="40" alt="Download for Windows" src="https://img.shields.io/badge/Windows-download%20.exe-ffd60a?style=for-the-badge&logo=windows&logoColor=white&labelColor=1c1c1f"></a>&nbsp;
<a href="https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs-arm64-v8a.apk"><img height="40" alt="Download for Android" src="https://img.shields.io/badge/Android-download%20.apk-ffd60a?style=for-the-badge&logo=android&logoColor=white&labelColor=1c1c1f"></a>

</div>

---

## Key Features of This Edition

Built on top of a lightweight native Rust client with a focus on **Listen Together** across desktop and mobile:

- **Listen Together rooms for up to 8 participants** (Windows ↔ Android, Windows ↔ Windows, Android ↔ Android) with encrypted room traffic.
- **Roles & granular permissions:** room hosts can assign **DJ** and **Listener** roles and toggle permissions for track switching, seeking, and pausing. Restricted actions show a clear notice to listeners.
- **Playback synchronization:** latency estimation plus post-start verification after track loads and resume from pause.
- **Smooth room joining:** automatic `XXXX-XXXX-XXXX` code formatting, uppercase input, and mobile keyboard-safe layout on Android.
- **Background playback on Android:** keeps playing and staying in sync when switching to other apps.
- **Built-in updater:** check for updates and install `.exe` / `.apk` directly from the app with download progress.

## Core Client Features

- My Wave, search, collection, podcasts & audiobooks, synced lyrics, equalizer, and mini player.
- Offline track downloads with cover art and metadata tags.
- Light/dark themes and lightweight mode without animations.
- Discord Rich Presence ("Listening to …") on desktop.

> Unofficial client, not affiliated with Yandex. Requires your Yandex account (and Yandex Plus for full-length tracks).

## Support & License

- Bug reports & feature requests: [GitHub Issues](https://github.com/pupsikozz03-dot/yandex-music-listen-together/issues).
- Support the project: [CloudTips](https://pay.cloudtips.ru/p/d737d8b7).
- Licensed under **GPL-3.0-only** ([LICENSE](LICENSE)), based on [yamusic-rs](https://github.com/SpolzerMod/yamusic-rs).
