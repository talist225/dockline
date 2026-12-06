# Changelog

All notable changes to Dockline. Versions follow [Semantic Versioning](https://semver.org).

## 0.14.1

### Fixed
- A window in full screen (F11 in a browser, a video, a game) now hides the dock and the top bar on its monitor even when it doesn't have focus, and also when it went full screen without a change of focus (F11). Resting the mouse on the screen edge brings the bar up over it, as before.

### Changed
- Every version is now published on the Releases page as soon as it is built, instead of waiting as a draft.

## 0.14.0

### Changed
- Sharper icons everywhere: each icon is cut from the app's biggest frame at exactly the screen pixels it is drawn at (icon size x hover growth x Windows scale), and small sizes use the app's own small frames. Icons are cached on disk, so later starts don't ask Windows again.
- The hovered dock icon really grows instead of being stretched, and settles on whole pixels. The soft drop shadow under icons is gone.
- Borders and dividers are one screen pixel at any Windows scale, and the dock's width keeps it centered on whole pixels.
- Settings: cards, the menu and the controls get the bars' glass edges, and the Dock page shows a live preview of the dock with your pinned apps.

### Added
- CI builds the UI, runs the Rust tests and builds the installer on every push.

## 0.13.0

First public release.

### Added
- Setup file (`Dockline_x.y.z_x64-setup.exe`): installs per user without admin rights, in Hebrew or English, closes Dockline cleanly before installing and uninstalling, and puts the Windows taskbar back on uninstall.
- Update check in Settings → General, against GitHub releases.
- Store, packaged and web apps (PWAs) are grouped by their AppUserModelID, with their real name and icon, and can be pinned.
- `Win+1` … `Win+0` open dock apps in order (`Shift` for a new window); holding `Win` shows the numbers.
- Drag files from Explorer onto a dock icon to open them with that app; resting on a running app brings its window forward.
- Drag a program or shortcut between dock icons to pin it there.
- The collapsed top handle slides into the screen edge when a window reaches the top, and back on hover. New setting: hide never, when a window is under it, or always.
- The dock slides and fades when it hides.

### Changed
- The project is now called Dockline, with a new icon.
- Maximized windows stop above the dock instead of under it, so no buttons are covered. Keeping Windows' exact taskbar space is now optional.
- "Start with Windows" survives upgrades and follows the app when it moves.
