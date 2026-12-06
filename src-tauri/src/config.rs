//! config.json: every user setting in one file.
//! Missing keys fall back to defaults, out-of-range values are clamped,
//! and a broken file never breaks the bars (the last good config stays).

use std::path::Path;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Material {
    Acrylic,
    Solid,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum MonitorMode {
    All,
    Primary,
}

/// Which screen edge a bar sits on.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum BarEdge {
    Top,
    Bottom,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum WindowsFrom {
    All,
    Monitor,
}

/// The look's family: lit glass, flat and quiet, or dense and square.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeStyle {
    #[default]
    Glass,
    Minimal,
    Pro,
}

/// Dark, light, or following Windows.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    Dark,
    Light,
    Auto,
}

/// The accent you picked, or Windows' (which can follow the wallpaper).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum AccentSource {
    #[default]
    Custom,
    Windows,
}

/// The full top bar as one strip, or as separate floating "islands".
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarStyle {
    #[default]
    Strip,
    Islands,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Theme {
    pub style: ThemeStyle,
    pub appearance: Appearance,
    pub accent_source: AccentSource,
    pub accent: String,
    pub font: String,
    pub mono_font: String,
    /// Corner radius of the dock (and of the top bar when it is solid).
    pub radius: f64,
    pub material: Material,
    /// 0..1, how opaque the top bar tint is.
    pub bar_opacity: f64,
    /// 0..1, how opaque the dock is.
    pub dock_opacity: f64,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            style: ThemeStyle::Glass,
            appearance: Appearance::Dark,
            accent_source: AccentSource::Custom,
            accent: "#A99BFF".into(),
            font: "Segoe UI Variable Text".into(),
            mono_font: "Cascadia Mono".into(),
            radius: 22.0,
            material: Material::Acrylic,
            bar_opacity: 0.18,
            dock_opacity: 0.86,
        }
    }
}

/// Current settings format. Older files are upgraded on load.
pub const VERSION: u32 = 5;

/// One widget placed in a zone.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WidgetRef {
    /// Unique per placement, so the same widget can appear twice.
    pub id: String,
    /// Which widget: "start", "search", "activeWindow", "clock", "divider".
    pub widget: String,
    #[serde(default)]
    pub options: Map<String, Value>,
}

fn widget(id: &str, kind: &str) -> WidgetRef {
    WidgetRef { id: id.into(), widget: kind.into(), options: Map::new() }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TopZones {
    pub start: Vec<WidgetRef>,
    pub center: Vec<WidgetRef>,
    pub end: Vec<WidgetRef>,
}

impl Default for TopZones {
    fn default() -> Self {
        let mut clock = widget("clock-1", "clock");
        clock.options.insert("showDate".into(), json!(true));
        Self {
            start: vec![
                widget("start-1", "start"),
                widget("search-1", "search"),
                widget("divider-1", "divider"),
                widget("active-1", "activeWindow"),
            ],
            center: vec![clock],
            end: default_end_widgets(),
        }
    }
}

/// System widgets added in version 2: media, status icons, notifications.
fn default_end_widgets() -> Vec<WidgetRef> {
    vec![
        widget("media-1", "media"),
        widget("tray-1", "tray"),
        widget("status-1", "systemStatus"),
        widget("notifications-1", "notifications"),
    ]
}

fn has_widget(config: &Config, kind: &str) -> bool {
    let top = &config.top_bar.zones;
    let dock = &config.dock.zones;
    [&top.start, &top.center, &top.end, &dock.start, &dock.end].iter().any(|zone| zone.iter().any(|w| w.widget == kind))
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DockZones {
    pub start: Vec<WidgetRef>,
    pub end: Vec<WidgetRef>,
}

/// The top bar as a full strip, or as a small handle that opens a panel
/// on hover (it then takes no room from the screen edge).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub enum TopBarMode {
    #[default]
    Bar,
    Collapsed,
}

/// What the collapsed handle can show.
pub const HANDLE_ITEMS: [&str; 7] = ["clock", "date", "media", "status", "performance", "notifications", "ai"];

/// The AI plans we know how to read.
pub const AI_PROVIDERS: [&str; 2] = ["claude", "codex"];

/// AI plan usage (Claude Code, Codex) in the top bar.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AiUsageConfig {
    /// Which plans to follow, in the order they show ("claude", "codex").
    pub providers: Vec<String>,
    /// What the island shows for each: the short window ("short", 5 hours)
    /// or the week ("week").
    pub island_window: String,
}

impl Default for AiUsageConfig {
    fn default() -> Self {
        Self { providers: vec!["claude".into()], island_window: "short".into() }
    }
}

/// A thin accent-coloured outline around the active window.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct FocusFrameConfig {
    pub enabled: bool,
    /// Logical px.
    pub thickness: f64,
}

impl Default for FocusFrameConfig {
    fn default() -> Self {
        Self { enabled: true, thickness: 2.0 }
    }
}

/// What the island shows as it happens ("live activity").
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LiveConfig {
    /// A dot while an app uses the camera or the microphone.
    pub privacy: bool,
    /// Charging started or stopped.
    pub power: bool,
    /// Something was copied.
    pub copy: bool,
    /// The volume while it changes from the island.
    pub volume: bool,
    /// Bring the island back for a moment when it stepped aside for a window.
    pub peek: bool,
}

impl Default for LiveConfig {
    fn default() -> Self {
        Self { privacy: true, power: true, copy: true, volume: true, peek: true }
    }
}

/// Size of the collapsed handle (logical px).
pub const HANDLE_WIDTH: f64 = 116.0;
/// Tall enough for the island's bold values and gauges.
pub const HANDLE_HEIGHT: f64 = 30.0;
pub const HANDLE_MARGIN: f64 = 4.0;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TopBarConfig {
    pub enabled: bool,
    pub mode: TopBarMode,
    /// What the collapsed handle shows, in order (see HANDLE_ITEMS).
    pub handle_items: Vec<String>,
    /// When the collapsed handle steps aside: never, when a window is under
    /// it, or always (back when the mouse rests on the screen edge).
    pub hide_mode: DockHideMode,
    pub style: BarStyle,
    pub position: BarEdge,
    pub height: f64,
    pub margin: f64,
    pub zones: TopZones,
    pub live: LiveConfig,
}

impl Default for TopBarConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: TopBarMode::Bar,
            handle_items: vec!["clock".into()],
            hide_mode: DockHideMode::Overlap,
            style: BarStyle::Strip,
            position: BarEdge::Top,
            height: 38.0,
            margin: 8.0,
            zones: TopZones::default(),
            live: LiveConfig::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct DockConfig {
    pub enabled: bool,
    /// When the dock steps aside: never, when a window covers it, or
    /// always (back when the mouse rests on the screen edge).
    pub hide_mode: DockHideMode,
    pub position: BarEdge,
    pub icon_size: f64,
    pub hover_scale: f64,
    pub margin: f64,
    pub windows_from: WindowsFrom,
    /// Win+1..9 and Win+0 open the dock's apps, like the Windows taskbar.
    pub shortcuts: bool,
    /// What fills the strip the dock keeps at the screen edge, beside it.
    pub shelf: ShelfStyle,
    pub zones: DockZones,
}

/// The strip beside the dock: a fade, or nothing.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ShelfStyle {
    Off,
    #[default]
    Fade,
    /// From 0.15.0-0.15.1; now the fade (sanitized() turns it into Fade).
    Blur,
}

/// Seelen's and macOS's dock hide modes.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum DockHideMode {
    #[default]
    Never,
    Overlap,
    Always,
}

impl Default for DockConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            hide_mode: DockHideMode::Never,
            position: BarEdge::Bottom,
            icon_size: 44.0,
            hover_scale: 1.27,
            margin: 6.0,
            windows_from: WindowsFrom::All,
            shortcuts: true,
            shelf: ShelfStyle::Fade,
            zones: DockZones::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub version: u32,
    pub monitors: MonitorMode,
    /// Leave the screen space Windows' own taskbar reserved exactly as it
    /// was (the bars live inside it), so the desktop's work area never
    /// changes and Explorer never moves desktop icons.
    pub keep_desktop: bool,
    pub theme: Theme,
    pub top_bar: TopBarConfig,
    pub dock: DockConfig,
    pub ai_usage: AiUsageConfig,
    pub focus_frame: FocusFrameConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: VERSION,
            monitors: MonitorMode::All,
            keep_desktop: false,
            theme: Theme::default(),
            top_bar: TopBarConfig::default(),
            dock: DockConfig::default(),
            ai_usage: AiUsageConfig::default(),
            focus_frame: FocusFrameConfig::default(),
        }
    }
}

impl Config {
    /// Bring an older settings file up to date without losing anything.
    pub fn migrated(mut self) -> Self {
        if self.version < 2 {
            // Version 2 added system widgets. Put them in the empty end zone
            // so they show up; anyone who arranged that zone keeps their layout.
            if self.top_bar.zones.end.is_empty() {
                self.top_bar.zones.end = default_end_widgets();
            }
        }
        if self.version < 3 && !has_widget(&self, "tray") {
            // Version 3 added tray icons: next to the status icons, like Windows.
            let end = &mut self.top_bar.zones.end;
            let at = end.iter().position(|w| w.widget == "systemStatus").unwrap_or(0);
            end.insert(at, widget("tray-1", "tray"));
        }
        if self.version < 4 {
            // Version 4: windows stop above the dock by default (the dock
            // reserves its own height). Keeping Windows' exact space, where
            // the dock may cover window bottoms, is now opt-in.
            self.keep_desktop = false;
        }
        if self.version < 5 && !self.top_bar.handle_items.iter().any(|item| item == "ai") {
            // Version 5 added AI plan usage: show it in the island once;
            // Settings › AI usage turns it off.
            self.top_bar.handle_items.push("ai".into());
        }
        self.version = VERSION;
        self
    }

    /// Keep every number inside a range that still produces a usable bar.
    pub fn sanitized(mut self) -> Self {
        let mut items: Vec<String> = Vec::new();
        for item in &self.top_bar.handle_items {
            if HANDLE_ITEMS.contains(&item.as_str()) && !items.contains(item) {
                items.push(item.clone());
            }
        }
        if items.is_empty() {
            items.push("clock".into());
        }
        self.top_bar.handle_items = items;
        self.focus_frame.thickness = if self.focus_frame.thickness.is_finite() {
            self.focus_frame.thickness.clamp(1.0, 6.0)
        } else {
            2.0
        };
        let mut providers: Vec<String> = Vec::new();
        for provider in &self.ai_usage.providers {
            if AI_PROVIDERS.contains(&provider.as_str()) && !providers.contains(provider) {
                providers.push(provider.clone());
            }
        }
        self.ai_usage.providers = providers;
        if self.dock.shelf == ShelfStyle::Blur {
            self.dock.shelf = ShelfStyle::Fade;
        }
        if self.ai_usage.island_window != "week" {
            self.ai_usage.island_window = "short".into();
        }
        let t = &mut self.theme;
        t.radius = t.radius.clamp(0.0, 32.0);
        t.bar_opacity = t.bar_opacity.clamp(0.0, 1.0);
        t.dock_opacity = t.dock_opacity.clamp(0.2, 1.0);
        if !is_hex_color(&t.accent) {
            t.accent = Theme::default().accent;
        }
        if t.font.trim().is_empty() {
            t.font = Theme::default().font;
        }
        if t.mono_font.trim().is_empty() {
            t.mono_font = Theme::default().mono_font;
        }
        let b = &mut self.top_bar;
        b.height = b.height.clamp(28.0, 64.0);
        b.margin = b.margin.clamp(0.0, 24.0);
        let d = &mut self.dock;
        d.icon_size = d.icon_size.clamp(28.0, 72.0);
        d.hover_scale = d.hover_scale.clamp(1.0, 1.6);
        d.margin = d.margin.clamp(0.0, 24.0);
        if !self.top_bar.enabled && !self.dock.enabled {
            // Never leave the user with no bar at all.
            self.dock.enabled = true;
        }
        self
    }

    /// Space the top bar takes from the screen edge (bar + margins).
    pub fn bar_thickness(&self) -> f64 {
        self.top_bar.height + self.top_bar.margin * 2.0
    }

    /// Room windows leave for the dock: its visible panel plus the margin
    /// under it. (Icons that grow on hover may overlap a little above.)
    pub fn dock_reserve(&self) -> f64 {
        self.dock.icon_size + 20.0 + self.dock.margin + 2.0
    }

    /// Space the dock takes from the screen edge (window + margins).
    pub fn dock_thickness(&self) -> f64 {
        self.dock_window_height() + self.dock.margin * 2.0
    }

    pub fn collapsed(&self) -> bool {
        self.top_bar.mode == TopBarMode::Collapsed
    }

    /// Both bars on the same edge: the bar sits at the edge, the dock above it.
    pub fn stacked(&self) -> bool {
        self.top_bar.enabled && self.dock.enabled && self.top_bar.position == self.dock.position
    }

    /// Height of the dock window: room for a hovered icon plus its indicator.
    pub fn dock_window_height(&self) -> f64 {
        // +20: indicator and padding below (16) and the small lift on hover (4).
        let hovered = (self.dock.icon_size * self.dock.hover_scale).ceil() + 20.0;
        let panel = self.dock.icon_size + 20.0;
        hovered.max(panel)
    }
}

fn is_hex_color(text: &str) -> bool {
    let hex = text.strip_prefix('#').unwrap_or("");
    (hex.len() == 6 || hex.len() == 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

static CURRENT: RwLock<Option<Config>> = RwLock::new(None);

pub fn current() -> Config {
    CURRENT.read().ok().and_then(|c| c.clone()).unwrap_or_default()
}

/// Stores `config` as current. Returns false when nothing changed.
pub fn set_current(config: Config) -> bool {
    match CURRENT.write() {
        Ok(mut slot) => {
            if slot.as_ref() == Some(&config) {
                false
            } else {
                *slot = Some(config);
                true
            }
        }
        Err(_) => false,
    }
}

/// Reads the file. A missing file is created with the defaults.
pub fn load(path: &Path) -> Result<Config, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let parsed = serde_json::from_str::<Config>(&text).map_err(|e| format!("config.json: {e}"))?;
            let upgraded = parsed.clone().migrated().sanitized();
            if upgraded.version != parsed.version {
                // Save the upgrade once, so the file shows the new widgets too.
                save(path, &upgraded)?;
            }
            Ok(upgraded)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let config = Config::default();
            save(path, &config)?;
            Ok(config)
        }
        Err(e) => Err(e.to_string()),
    }
}

pub fn save(path: &Path, config: &Config) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    // Write to a temp file and rename, so a crash never leaves half a file.
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_object_gives_defaults() {
        let parsed: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(parsed, Config::default());
    }

    #[test]
    fn version_5_adds_ai_usage_to_the_island_once() {
        let v4: Config = serde_json::from_str(r#"{"version":4,"topBar":{"handleItems":["clock","date"]}}"#).unwrap();
        let up = v4.migrated().sanitized();
        assert_eq!(up.top_bar.handle_items, ["clock", "date", "ai"]);
        assert_eq!(up.ai_usage.providers, ["claude"]);
        // Turned off later, it stays off.
        let mut off = up.clone();
        off.top_bar.handle_items.retain(|item| item != "ai");
        assert_eq!(off.clone().migrated().top_bar.handle_items, ["clock", "date"]);
    }

    #[test]
    fn ai_usage_settings_are_cleaned() {
        let c: Config =
            serde_json::from_str(r#"{"aiUsage":{"providers":["codex","nope","codex","claude"],"islandWindow":"x"}}"#).unwrap();
        let c = c.sanitized();
        assert_eq!(c.ai_usage.providers, ["codex", "claude"]);
        assert_eq!(c.ai_usage.island_window, "short");
    }

    #[test]
    fn live_activity_is_on_for_older_settings() {
        let c: Config = serde_json::from_str(r#"{"topBar":{"enabled":true}}"#).unwrap();
        assert_eq!(c.top_bar.live, LiveConfig::default());
        let off: Config = serde_json::from_str(r#"{"topBar":{"live":{"copy":false}}}"#).unwrap();
        assert!(!off.top_bar.live.copy && off.top_bar.live.privacy);
    }

    #[test]
    fn focus_frame_is_on_and_kept_in_range() {
        let c: Config = serde_json::from_str("{}").unwrap();
        assert!(c.focus_frame.enabled);
        let wide: Config = serde_json::from_str(r#"{"focusFrame":{"thickness":40}}"#).unwrap();
        assert_eq!(wide.sanitized().focus_frame.thickness, 6.0);
    }

    #[test]
    fn old_blur_shelf_becomes_the_fade() {
        let c: Config = serde_json::from_str(r#"{"dock":{"shelf":"blur"}}"#).unwrap();
        assert_eq!(c.sanitized().dock.shelf, ShelfStyle::Fade);
        let off: Config = serde_json::from_str(r#"{"dock":{"shelf":"off"}}"#).unwrap();
        assert_eq!(off.sanitized().dock.shelf, ShelfStyle::Off);
    }

    #[test]
    fn version_1_gets_system_widgets_once() {
        let v1: Config = serde_json::from_str(r#"{"version":1,"topBar":{"zones":{"end":[]}}}"#).unwrap();
        let up = v1.migrated();
        assert_eq!(up.version, VERSION);
        let names: Vec<_> = up.top_bar.zones.end.iter().map(|w| w.widget.as_str()).collect();
        assert_eq!(names, ["media", "tray", "systemStatus", "notifications"]);

        // A user who already arranged the end zone keeps it as it was.
        let mut custom = Config::default();
        custom.version = 1;
        custom.top_bar.zones.end = vec![widget("clock-9", "clock")];
        // ...plus the tray, added in version 3.
        let names: Vec<_> = custom.migrated().top_bar.zones.end.iter().map(|w| w.widget.clone()).collect();
        assert_eq!(names, ["tray", "clock"]);
    }

    #[test]
    fn version_2_gets_tray_before_status() {
        let mut v2 = Config::default();
        v2.version = 2;
        v2.top_bar.zones.end = vec![widget("media-1", "media"), widget("status-1", "systemStatus")];
        let names: Vec<_> = v2.migrated().top_bar.zones.end.iter().map(|w| w.widget.clone()).collect();
        assert_eq!(names, ["media", "tray", "systemStatus"]);

        // Already has one (anywhere): left alone.
        let mut has = Config::default();
        has.version = 2;
        has.top_bar.zones.end = vec![];
        has.top_bar.zones.start.push(widget("tray-9", "tray"));
        assert!(has.migrated().top_bar.zones.end.is_empty());
    }

    #[test]
    fn upgrade_is_written_to_disk() {
        let dir = std::env::temp_dir().join(format!("taskbar-up-{}", std::process::id()));
        let path = dir.join("config.json");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, r#"{"version":1}"#).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.version, VERSION);
        let on_disk = std::fs::read_to_string(&path).unwrap();
        assert!(on_disk.contains("systemStatus"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        let parsed: Config = serde_json::from_str(r##"{"theme":{"accent":"#FF0000"},"dock":{"iconSize":50}}"##).unwrap();
        assert_eq!(parsed.theme.accent, "#FF0000");
        assert_eq!(parsed.theme.font, Theme::default().font);
        assert_eq!(parsed.dock.icon_size, 50.0);
        assert_eq!(parsed.top_bar, TopBarConfig::default());
    }

    #[test]
    fn sanitize_clamps_and_fixes() {
        let mut c = Config::default();
        c.dock.icon_size = 500.0;
        c.theme.accent = "purple".into();
        c.top_bar.enabled = false;
        c.dock.enabled = false;
        let s = c.sanitized();
        assert_eq!(s.dock.icon_size, 72.0);
        assert_eq!(s.theme.accent, Theme::default().accent);
        assert!(s.dock.enabled);
    }

    #[test]
    fn round_trip_uses_camel_case() {
        let text = serde_json::to_string(&Config::default()).unwrap();
        assert!(text.contains("\"topBar\"") && text.contains("\"iconSize\"") && text.contains("\"acrylic\""));
        let back: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(back, Config::default());
    }

    #[test]
    fn handle_items_are_cleaned_and_never_empty() {
        let c: Config = serde_json::from_str(r#"{"topBar":{"handleItems":["date","bogus","clock","date"]}}"#).unwrap();
        assert_eq!(c.sanitized().top_bar.handle_items, ["date", "clock"]);
        let empty: Config = serde_json::from_str(r#"{"topBar":{"handleItems":[]}}"#).unwrap();
        assert_eq!(empty.sanitized().top_bar.handle_items, ["clock"]);
        assert_eq!(Config::default().top_bar.handle_items, ["clock"]);
    }

    #[test]
    fn dock_hide_mode_defaults_to_always_visible() {
        let old: Config = serde_json::from_str(r#"{"dock":{"iconSize":40}}"#).unwrap();
        assert_eq!(old.dock.hide_mode, DockHideMode::Never);
        let overlap: Config = serde_json::from_str(r#"{"dock":{"hideMode":"overlap"}}"#).unwrap();
        assert_eq!(overlap.dock.hide_mode, DockHideMode::Overlap);
    }

    #[test]
    fn appearance_defaults_keep_the_dark_custom_look() {
        let old: Config = serde_json::from_str(r##"{"theme":{"accent":"#FF9F7A"}}"##).unwrap();
        assert_eq!(old.theme.appearance, Appearance::Dark);
        assert_eq!(old.theme.accent_source, AccentSource::Custom);
        let auto: Config = serde_json::from_str(r#"{"theme":{"appearance":"auto","accentSource":"windows"}}"#).unwrap();
        assert_eq!(auto.theme.appearance, Appearance::Auto);
        assert_eq!(auto.theme.accent_source, AccentSource::Windows);
    }

    #[test]
    fn windows_stop_above_the_dock_by_default() {
        assert!(!Config::default().keep_desktop);
        // A version 3 file that kept Windows' space moves to the new default once...
        let v3: Config = serde_json::from_str(r#"{"version":3,"keepDesktop":true}"#).unwrap();
        assert!(!v3.migrated().keep_desktop);
        // ...and turning it back on afterwards sticks.
        let v4: Config = serde_json::from_str(r#"{"version":4,"keepDesktop":true}"#).unwrap();
        assert!(v4.migrated().keep_desktop);
        let c = Config::default();
        assert_eq!(c.dock_reserve(), 44.0 + 20.0 + c.dock.margin + 2.0);
        assert!(c.dock_reserve() < c.dock_thickness());
    }

    #[test]
    fn new_look_fields_keep_old_files_as_they_were() {
        // A file from before the redesign: collapsed bar, dock at the bottom.
        let old: Config =
            serde_json::from_str(r##"{"topBar":{"mode":"collapsed"},"dock":{"position":"bottom"},"theme":{"accent":"#FF9F7A"}}"##)
                .unwrap();
        assert!(old.collapsed());
        assert_eq!(old.dock.position, BarEdge::Bottom);
        assert_eq!(old.theme.accent, "#FF9F7A");
        assert_eq!(old.theme.style, ThemeStyle::Glass);
        assert_eq!(old.top_bar.style, BarStyle::Strip);
        let pro: Config = serde_json::from_str(r#"{"theme":{"style":"pro"},"topBar":{"style":"islands"}}"#).unwrap();
        assert_eq!(pro.theme.style, ThemeStyle::Pro);
        assert_eq!(pro.top_bar.style, BarStyle::Islands);
    }

    #[test]
    fn collapsed_mode_reads_and_defaults() {
        assert!(!Config::default().collapsed());
        let c: Config = serde_json::from_str(r#"{"topBar":{"mode":"collapsed"}}"#).unwrap();
        assert!(c.collapsed());
        assert!(serde_json::to_string(&c).unwrap().contains("\"mode\":\"collapsed\""));
        // Older files without "mode" keep the full bar.
        let old: Config = serde_json::from_str(r#"{"topBar":{"height":40}}"#).unwrap();
        assert_eq!(old.top_bar.mode, TopBarMode::Bar);
    }

    #[test]
    fn positions_and_stacking() {
        let mut c = Config::default();
        assert!(!c.stacked());
        c.top_bar.position = BarEdge::Bottom;
        assert!(c.stacked());
        let text = serde_json::to_string(&c).unwrap();
        assert!(text.contains("\"position\":\"bottom\""));
        assert_eq!(c.bar_thickness(), 38.0 + 16.0);
    }

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("taskbar-test-{}", std::process::id()));
        let path = dir.join("config.json");
        let _ = std::fs::remove_dir_all(&dir);
        let first = load(&path).unwrap();
        assert_eq!(first, Config::default());
        let mut changed = first.clone();
        changed.dock.icon_size = 40.0;
        save(&path, &changed).unwrap();
        assert_eq!(load(&path).unwrap(), changed);
        std::fs::write(&path, "{ broken").unwrap();
        assert!(load(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
