import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type WindowInfo = {
  hwnd: number;
  title: string;
  /** Full exe path. Windows of the same app share it. Empty if unreadable. */
  exe: string;
  minimized: boolean;
  /** Device name of the monitor the window is on. */
  monitor: string;
  /** The app flashed its button to ask for attention. */
  attention: boolean;
};

export type Snapshot = {
  /** Most recently used first. */
  windows: WindowInfo[];
  /** The last app window the user focused. */
  active: number | null;
};

export type AppMeta = { exe: string; name: string; icon: string | null };

export type MediaInfo = {
  title: string;
  artist: string;
  playing: boolean;
  /** The playing app's AppUserModelID. */
  app: string;
  /** Album art as a data URL. */
  art: string | null;
};

/** One quota window of an AI plan (5 hours, a week...). */
export type AiUsageWindow = {
  minutes: number;
  usedPercent: number;
  /** RFC 3339 (Claude) or Unix seconds (Codex). */
  resetsAt: string | null;
  resetsAtUnix: number | null;
};

export type AiUsageState = "loading" | "ready" | "signIn" | "unavailable";

export type AiProviderUsage = {
  id: string;
  state: AiUsageState;
  windows: AiUsageWindow[];
  /** Unix ms of the last good reading. */
  fetchedAt: number | null;
};

export type AiUsageSnapshot = { providers: AiProviderUsage[] };

export type SystemStatus = {
  cpu: number;
  ram: number;
  ramUsedGb: number;
  ramTotalGb: number;
  /** 0-100, null without an output device. */
  volume: number | null;
  muted: boolean;
  battery: { percent: number; charging: boolean } | null;
  network: { connected: boolean; kind: "wifi" | "ethernet" | "none"; name: string | null; signal: number | null };
};

/** An app using the camera or the microphone. */
export type ActivityUser = { exe: string | null; package: string | null };

export type Activity = {
  camera: ActivityUser[];
  microphone: ActivityUser[];
  /** Goes up by one for every copy. */
  copies: number;
  /** What the last copy was. */
  copied: "text" | "image" | "files" | "other" | null;
};

/** One app's volume, as in Windows' Volume Mixer. */
export type AppVolume = { level: number; muted: boolean };

export type TrayIcon = {
  /** For clicks, this session only. */
  id: string;
  /** The same across restarts: used for "always show on the bar". */
  key: string;
  exe: string;
  tip: string;
  icon: string | null;
};

export type TrayButton = "left" | "right" | "double" | "middle";

export type AppInfo = { version: string; autostart: boolean; autostartHere: boolean; sourceDir: string | null };

export type SystemColors = {
  /** Windows' shell is in light mode. */
  light: boolean;
  /** Windows' accent, a shade for dark surfaces and one for light ones. */
  accentOnDark: string;
  accentOnLight: string;
};

export type SavedLayout = {
  index: number;
  /** Seconds since 1970. */
  savedAt: number;
  width: number;
  height: number;
  icons: number;
  /** Saved at the current screen size, so it can be restored now. */
  fitsScreen: boolean;
};

export type MediaAction = "playPause" | "next" | "previous";
export type SettingsPage = "network-wifi" | "network" | "bluetooth" | "sound" | "batterysaver" | "display";

/** Thin typed wrappers around the Rust commands. */
export const native = {
  snapshot: () => invoke<Snapshot>("windows_snapshot"),
  appMeta: (exe: string) => invoke<AppMeta>("app_meta", { exe }),
  /** The icon at exactly `px` device pixels, or null when there is none. */
  appIcon: (exe: string, px: number) => invoke<string | null>("app_icon", { exe, px }),
  toggleWindow: (hwnd: number) => invoke<void>("toggle_window", { hwnd }),
  focusWindow: (hwnd: number) => invoke<void>("focus_window", { hwnd }),
  closeWindow: (hwnd: number) => invoke<void>("close_window", { hwnd }),
  launch: (exe: string) => invoke<void>("launch_app", { exe }),
  openStart: () => invoke<void>("open_start"),
  openSearch: () => invoke<void>("open_search"),
  setDockWidth: (width: number) => invoke<void>("set_dock_width", { width }),
  getPinned: () => invoke<unknown[]>("get_pinned"),
  setPinned: (pinned: unknown[]) => invoke<void>("set_pinned", { pinned }),
  popupPreviews: (anchorX: number, hwnds: number[]) => invoke<void>("popup_previews", { anchorX, hwnds }),
  popupFolder: (anchorX: number, folder: unknown) => invoke<void>("popup_folder", { anchorX, folder }),
  popupHide: () => invoke<void>("popup_hide"),
  popupHideSoon: () => invoke<void>("popup_hide_soon"),
  popupKeep: () => invoke<void>("popup_keep"),
  popupLabel: (anchorX: number, text: string) => invoke<void>("popup_label", { anchorX, text }),
  topPanel: (anchorX: number) => invoke<void>("top_panel", { anchorX }),
  popupFit: (height: number) => invoke<void>("popup_fit", { height }),
  controlCenter: (anchorX: number) => invoke<void>("control_center", { anchorX }),
  getMedia: () => invoke<MediaInfo | null>("get_media"),
  mediaControl: (action: MediaAction) => invoke<void>("media_control", { action }),
  getSystemStatus: () => invoke<SystemStatus>("get_system_status"),
  getAiUsage: () => invoke<AiUsageSnapshot>("get_ai_usage"),
  refreshAiUsage: () => invoke<void>("refresh_ai_usage"),
  getActivity: () => invoke<Activity>("get_activity"),
  /** null while the app plays nothing. */
  appVolume: (exe: string, hwnds: number[]) => invoke<AppVolume | null>("app_volume", { exe, hwnds }),
  nudgeAppVolume: (exe: string, hwnds: number[], delta: number) =>
    invoke<AppVolume | null>("nudge_app_volume", { exe, hwnds, delta }),
  setAppMute: (exe: string, hwnds: number[], muted: boolean) =>
    invoke<AppVolume | null>("set_app_mute", { exe, hwnds, muted }),
  /** Bring the island back for `ms` if it stepped aside for a window. */
  islandPeek: (ms: number) => invoke<void>("island_peek", { ms }),
  setVolume: (level: number) => invoke<void>("set_volume", { level }),
  setMute: (muted: boolean) => invoke<void>("set_mute", { muted }),
  openWindowsSettings: (page: SettingsPage) => invoke<void>("open_windows_settings", { page }),
  openQuickSettings: () => invoke<void>("open_quick_settings"),
  openNotifications: () => invoke<void>("open_notifications"),
  getTray: () => invoke<TrayIcon[]>("get_tray"),
  trayClick: (id: string, button: TrayButton, x: number, y: number) => invoke<void>("tray_click", { id, button, x, y }),
  trayOverflow: (anchorX: number, pinned: string[]) => invoke<void>("tray_overflow", { anchorX, pinned }),
  appInfo: () => invoke<AppInfo>("app_info"),
  getSystemColors: () => invoke<SystemColors>("get_system_colors"),
  desktopLayouts: () => invoke<SavedLayout[]>("desktop_layouts"),
  saveDesktopLayout: () => invoke<number>("save_desktop_layout"),
  restoreDesktopLayout: (index: number) => invoke<number>("restore_desktop_layout", { index }),
  setAutostart: (on: boolean) => invoke<void>("set_autostart", { on }),
  runUpdate: () => invoke<void>("run_update"),
  quit: () => invoke<void>("quit"),
  onWindowsChanged: (callback: (snapshot: Snapshot) => void): Promise<UnlistenFn> =>
    listen<Snapshot>("windows-changed", (event) => callback(event.payload)),
};
