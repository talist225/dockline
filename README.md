<div align="center">
<img src="docs/icon.png" width="96" alt="">

# Dockline

A glass dock and top bar for Windows 11.

English · [עברית](README.he.md)

[![Release](https://img.shields.io/github/v/release/talist225/dockline?include_prereleases&label=download)](https://github.com/talist225/dockline/releases/latest)
[![Build](https://github.com/talist225/dockline/actions/workflows/ci.yml/badge.svg)](https://github.com/talist225/dockline/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

</div>

![Dockline on a dark desktop](docs/screenshots/desktop-dark.png)

Dockline replaces the Windows taskbar with two pieces: a dock for your apps at the bottom and a slim bar at the top. It runs natively on every monitor, gets out of the way of full-screen games, and puts the Windows taskbar back the moment it exits.

## Features

**Dock**
- Pinned and running apps, with live window previews on hover
- Folders: drop one pinned app onto another
- Store, packaged and web apps (PWAs) get their real name and icon, like on the Windows taskbar
- `Win+1` … `Win+0` open apps in dock order; hold `Win` to see the numbers
- Drop files on an icon to open them with that app; drop a program or shortcut between icons to pin it
- Hide modes: never, when a window covers it, or always (it slides back when you touch the screen edge)
- Maximized windows stop above the dock, so no buttons hide behind it

**Top bar**
- A full bar with widgets you arrange by drag and drop, or a small handle that opens a panel on hover
- Clock and calendar, media controls, Wi‑Fi, Bluetooth, volume, CPU and memory, notifications
- The tray icons of your apps, with an overflow panel
- The handle slides into the screen edge when a window reaches the top, and back when you need it

**Everywhere**
- Glass, minimal and pro styles; dark, light, or follow Windows; Windows' own accent color
- Both monitors, each with its own bars
- Hides for full-screen games and videos, and rests to near-zero CPU and memory while you play
- Start with Windows; restores the Windows taskbar on exit, even after a crash

<table>
<tr>
<td><img src="docs/screenshots/panel.png" alt="Top bar panel"></td>
<td><img src="docs/screenshots/desktop-light.png" alt="Light mode"></td>
</tr>
</table>

> The interface is in Hebrew for now. English is planned.

## Install

1. Download `Dockline_x.y.z_x64-setup.exe` from the [latest release](https://github.com/talist225/dockline/releases/latest).
2. Run it. No administrator rights are needed: Dockline installs for your account only.
3. Dockline starts at the end of setup and hides the Windows taskbar.

The installer isn't code-signed yet, so Windows SmartScreen may warn you: choose **More info → Run anyway**.

**Update:** Dockline settings → General shows when a new version is out. Run the new setup file; your settings stay.
**Uninstall:** Windows Settings → Apps → Dockline → Uninstall. The Windows taskbar comes back on its own.

If the Windows taskbar ever stays hidden, run `restore-taskbar.cmd` from this repository, or restart Windows Explorer from Task Manager.

## Build from source

Requirements: Windows 11, [Node.js](https://nodejs.org) 20+, [Rust](https://rustup.rs) (stable, MSVC), and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) (WebView2 ships with Windows 11).

```sh
npm install
npm run tauri dev     # run with live reload
npm run tauri build   # installer in src-tauri/target/release/bundle/nsis
```

`update.cmd` builds the installer and installs it silently, which is handy while developing.

### Releasing

Bump the version in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`, then push a tag:

```sh
git tag v0.14.0
git push origin v0.14.0
```

GitHub Actions builds the installer and publishes the release with it attached, so it shows on the Releases page and in Dockline's update check a few minutes later.

## How it works

Dockline is a [Tauri 2](https://tauri.app) app: Rust for everything that talks to Windows, React for what you see. Each bar is its own window, registered as an AppBar so maximized windows respect it. Windows' taskbar is hidden, not removed, and a watchdog process brings it back if Dockline ever stops unexpectedly.

| Path | What it does |
| --- | --- |
| `src-tauri/src/win/bars.rs` | The bars on each monitor, hide modes, reveal at the screen edge |
| `src-tauri/src/win/appbar.rs` | Reserves screen space so maximized windows stop at the bars |
| `src-tauri/src/win/native_taskbar.rs` | Hides and restores the Windows taskbar |
| `src-tauri/src/win/windows_tracker.rs` | Open windows, from Windows events (no polling) |
| `src-tauri/src/win/app_ids.rs` | Store, packaged and web apps by AppUserModelID |
| `src-tauri/src/win/tray_host.rs` | Receives tray icons and forwards them to Explorer |
| `src-tauri/src/win/hotkeys.rs` | `Win+number` |
| `src-tauri/src/win/fullscreen.rs` | Steps aside for full-screen apps |
| `src-tauri/src/config.rs` | Settings schema, defaults and migrations |
| `src-tauri/windows/hooks.nsh` | Installer: closes Dockline cleanly before install and uninstall |
| `src/dock`, `src/bars`, `src/popup`, `src/settings` | The interface |

Settings live in `%APPDATA%\com.tal.taskbar\config.json` (the folder keeps the project's original name so existing settings carry over). Edit it by hand and the bars update live.

## Contributing

Bug reports and ideas are welcome in [Issues](https://github.com/talist225/dockline/issues). See [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

## License

[MIT](LICENSE) © 2026 talist225
