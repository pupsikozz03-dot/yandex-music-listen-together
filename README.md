<div align="center">

<img src="docs/logo.png" width="112" height="112" alt="">

# Яндекс Музыка: Слушать вместе (RS)

Лёгкий клиент Яндекс Музыки на Rust для Windows и Android с **совместным прослушиванием**, ролями участников и синхронизацией в реальном времени.

**Русский** · [English](README.en.md)

[![Релиз](https://img.shields.io/github/v/release/pupsikozz03-dot/yandex-music-listen-together?label=%D1%80%D0%B5%D0%BB%D0%B8%D0%B7&color=ffd60a&labelColor=1c1c1f)](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest)
[![Скачиваний](https://img.shields.io/github/downloads/pupsikozz03-dot/yandex-music-listen-together/total?label=%D1%81%D0%BA%D0%B0%D1%87%D0%B8%D0%B2%D0%B0%D0%BD%D0%B8%D0%B9&color=2b2b30&labelColor=1c1c1f)](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases)
[![Звёзды](https://img.shields.io/github/stars/pupsikozz03-dot/yandex-music-listen-together?label=%D0%B7%D0%B2%D1%91%D0%B7%D0%B4&color=2b2b30&labelColor=1c1c1f)](https://github.com/pupsikozz03-dot/yandex-music-listen-together/stargazers)

<a href="https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs.exe"><img height="40" alt="Скачать для Windows" src="https://img.shields.io/badge/Windows-%D1%81%D0%BA%D0%B0%D1%87%D0%B0%D1%82%D1%8C%20.exe-ffd60a?style=for-the-badge&logo=windows&logoColor=white&labelColor=1c1c1f"></a>&nbsp;
<a href="https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs-arm64-v8a.apk"><img height="40" alt="Скачать для Android" src="https://img.shields.io/badge/Android-%D1%81%D0%BA%D0%B0%D1%87%D0%B0%D1%82%D1%8C%20.apk-ffd60a?style=for-the-badge&logo=android&logoColor=white&labelColor=1c1c1f"></a>

</div>

---

## Что добавлено и изменено в этом проекте

Проект развивает лёгкий нативный клиент на Rust, делая главный упор на **совместное прослушивание музыки с друзьями между ПК и телефоном**:

- **Комнаты «Слушать вместе» до 8 человек** (Windows ↔ Android, Windows ↔ Windows, Android ↔ Android) со сквозным шифрованием.
- **Роли и права доступа:** создатель комнаты может назначать **Диджеев** и **Слушателей**, а также отдельно разрешать или запрещать переключение треков, перемотку и паузу. При попытке ограниченного действия у слушателя показывается понятное уведомление.
- **Синхронизация воспроизведения:** учёт сетевой задержки и контрольная подстройка позиции после старта трека и снятия с паузы.
- **Удобный вход в комнату:** автоматическая подстановка тире (`XXXX-XXXX-XXXX`), авто-верхний регистр и адаптация под экранную клавиатуру на Android.
- **Работа в фоне на Android:** приложение не выгружается и продолжает играть и синхронизироваться при переключении в другие программы.
- **Встроенное автообновление:** проверка новых релизов и установка обновлений прямо из приложения с отображением прогресса загрузки (`.exe` на Windows и `.apk` на Android).

## Основные возможности клиента

- «Моя волна», поиск, коллекция, подкасты и аудиокниги, тексты песен, эквалайзер и мини-плеер.
- Скачивание треков в локальные файлы с обложками и тегами.
- Классическая и современная темы оформления, лёгкий режим без анимаций.
- Статус «Слушает …» в Discord (на ПК).
- Малое потребление памяти (~64 МБ ОЗУ и ~34 МБ один `.exe` на Windows; ~11 МБ `.apk` на Android).

> Проект неофициальный и не связан с Яндексом. Для входа нужен ваш аккаунт Яндекса и подписка Плюс для полных треков.

## Установка

### Windows
1. Скачайте [`yamusic-rs.exe`](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs.exe) в любую папку — установщик не нужен, всё работает из одного файла.
2. Запустите и войдите через [ya.ru/device](https://ya.ru/device) по коду с экрана.
3. Чтобы создать комнату или подключиться к другу, откройте меню трека («···» → **Слушать вместе**) или кнопку комнаты в плеере.

### Android
1. Скачайте [`yamusic-rs-arm64-v8a.apk`](https://github.com/pupsikozz03-dot/yandex-music-listen-together/releases/latest/download/yamusic-rs-arm64-v8a.apk) и установите на телефон.
2. Последующие обновления можно устанавливать прямо из раздела **Профиль → Настройки / О приложении → Проверить обновления**.

## Сборка из исходников

Нужен стабильный Rust (`rust-version = 1.95`) и окружение под целевую платформу:

```powershell
# Windows (проверка, тесты и релиз)
cargo lint
cargo tests
cargo build --release

# Android (arm64-v8a)
.\android\build.ps1 -Abi arm64-v8a
```

## Поддержка и обратная связь

- Нашли баг или есть идея? Создайте обращение в [GitHub Issues](https://github.com/pupsikozz03-dot/yandex-music-listen-together/issues) (кнопка поддержки в приложении ведёт туда же).
- Поддержать развитие проекта: [CloudTips](https://pay.cloudtips.ru/p/d737d8b7).

## Лицензия

Распространяется по лицензии **GPL-3.0-only** ([LICENSE](LICENSE)). Основано на открытом проекте [yamusic-rs](https://github.com/SpolzerMod/yamusic-rs).
