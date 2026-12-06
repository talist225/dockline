# Changelog

All notable changes to Dockline. Versions follow [Semantic Versioning](https://semver.org).

## 0.18.2

### Fixed
- On a monitor with a different Windows scale from the main one (300% next to 100%, for example), the fade beside the dock came out three times too big and only its faint top showed. It's now put back to the strip's exact size after Windows rescales it.

## 0.18.1

### Fixed
- The fade beside the dock sometimes never appeared after starting (more likely with several monitors): it looked for the room the dock keeps only once, before Windows had finished setting it aside. It now fills in as soon as Windows reports that room, and keeps looking for a few seconds as a backup.

## 0.18.0

### Added
- The active window gets a thin outline in the accent colour, so it's clear which window you're working in. It hugs the window's rounded corners (square when the window is snapped to the screen's edges), follows it as it moves and resizes, and steps aside for minimized, maximized and full-screen windows. It sits just outside the window, so it never covers it or anything above it, and takes no clicks.
- Settings › Look › "The active window": turn the outline on or off and set its thickness (1–6 px).

## 0.17.1

### Fixed
- An island on the dock's edge floats just above the dock, so any maximized window was under it and it stepped aside, and the only way back was the very screen edge, under the dock. Now resting the mouse on its spot, or on the dock below it, brings it back, and it stays while the mouse is there. Over a full-screen app only the screen edge brings it up, as before.

## 0.17.0

### Added
- Per-app volume from the dock: Ctrl + mouse wheel over an app's icon raises or lowers that app's volume only, as in Windows' Volume Mixer, and its name and level show above the icon. It covers every output device and the helper processes an app plays sound from (browsers, the new Teams and other WebView2 apps).
- Right-clicking an app that is playing sound offers "Mute" (with its current level) or "Unmute".

## 0.16.0

### Added
- Live activity in the island, like the iPhone's Dynamic Island: for a moment it shows what just happened instead of its items, then goes back.
  - A green dot while an app uses the camera and an orange one for the microphone, as on a Mac, with the app's name when it starts. Read from Windows' own privacy record.
  - "Copied" with the kind of thing (text, image or files). What was copied is never read, and copies from password managers aren't shown.
  - Charging started or stopped, with the battery level.
  - A volume bar while you scroll over the island.
- When the island stepped aside for a window, it comes back for a moment to show the activity (never over a full-screen app).
- Settings › Top bar › "Live activity": turn each of these on or off.

## 0.15.2

### Changed
- The strip beside the dock is now one clean fade: dark at the screen edge, fully clear where the windows end, with no blur, glow or line. "Blur" is gone from Settings; setups that had it get the fade.

## 0.15.1

### Changed
- The strip beside the dock fades deeper, and "blur" is now blur and fade together: Windows' frosted glass with a lighter tint, the fade from the screen edge on top, a stronger accent glow under the dock, and a faint line where the strip meets the windows that fades out to the sides.

## 0.15.0

### Added
- AI plan usage, like Muelle's usage island: the island shows Claude's and Codex's logo, the share of the plan used and a ring; the panel shows a card per plan with the 5-hour window, a usage bar, when it starts over, and the week below it, plus a refresh button. It reads the sign-in Claude Code and Codex already saved on this PC (read only, every 5 minutes) and asks their own usage pages through Windows (system proxy).
- The strip the dock keeps across the screen edge no longer shows as an empty gap beside it: a soft fade from the edge with a faint glow under the dock fills it, or frosted glass. Settings › Dock › "The strip beside the dock": fade, blur or none. It takes no clicks and steps aside with the dock.
- Settings › AI usage: choose the plans and their order, whether the island shows them, and whether it shows the 5-hour or the weekly figure. Existing setups get the island item once; turning it off sticks.

### Changed
- The collapsed top bar is now a dark island that hangs from the screen edge with curved shoulders, inspired by Muelle's menu bar. Values are bold, and processor, memory and battery each get a small usage ring. With the dock on the same edge it floats past it as a capsule.
- The panel that opens from it follows Muelle's usage cards: a header with pill buttons, and a processor card with an icon tile, a big figure, a usage bar and a memory line (plus a battery card on laptops).
- The whole app moves from a purple tint to neutral graphite.

### Fixed
- A long track name in the panel pushed its columns wider than the window, so the panel was cut off on one side. Long names now end in "…" and the panel always fits.
- Apps without a big icon (Cursor, for example) showed as a speck in a dark square in the dock. Their small icon is now cut out of the empty canvas Windows draws it on, and fills the tile.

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
