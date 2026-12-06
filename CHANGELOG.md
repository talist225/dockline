# Changelog

All notable changes to Dockline. Versions follow [Semantic Versioning](https://semver.org).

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
