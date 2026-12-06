//! The set of bar windows: a top bar and a dock on every monitor (or only
//! the primary one), rebuilt when monitors or settings change.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorInfo, GetCursorPos, SetWindowPos, CURSORINFO, CURSOR_SHOWING, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, KillTimer, SetTimer, ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE,
};

use super::appbar::{self, Edge, Layout};
use super::{fullscreen, monitors, to_hwnd, window_style};
use crate::config::{self, BarEdge, Config, Material, MonitorMode};

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Top,
    Dock,
}

/// What a bar window needs to know about itself.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub kind: Kind,
    pub monitor: String,
    pub primary: bool,
}

struct Bar {
    label: String,
    kind: Kind,
    monitor: String,
    /// 0 until the window exists.
    hwnd: isize,
    dock_width: f64,
    fullscreen_hidden: bool,
    /// The dock stepped aside (its hide mode: covered by a window, or always).
    auto_hidden: bool,
    /// Brought back over whatever hid it, because the mouse came to its edge.
    revealed: bool,
    /// Brought back for a live activity: kept until then, mouse or not.
    peek_until: Option<Instant>,
    /// What the window currently is.
    shown: bool,
}

impl Bar {
    fn concealed(&self) -> bool {
        self.fullscreen_hidden || self.auto_hidden
    }
    fn should_show(&self) -> bool {
        !self.concealed() || self.revealed
    }
}

static APP: OnceLock<AppHandle> = OnceLock::new();
/// Bars sliding out: (timer, window, label). Hidden when the timer fires.
static PENDING_HIDES: Mutex<Vec<(usize, isize, String)>> = Mutex::new(Vec::new());
/// How long the slide-out plays before the window is hidden (styles.css).
const HIDE_ANIMATION_MS: u32 = 200;
static BARS: Mutex<Vec<Bar>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU32 = AtomicU32::new(0);
static DISPLAY_TIMER: AtomicUsize = AtomicUsize::new(0);
static ACRYLIC_ON: AtomicBool = AtomicBool::new(false);
/// Watches the mouse while bars are hidden for a full-screen app.
static REVEAL_TIMER: AtomicUsize = AtomicUsize::new(0);
/// Checks whether a window covers the dock (hide mode "overlap").
static OVERLAP_TIMER: AtomicUsize = AtomicUsize::new(0);
const OVERLAP_TICK_MS: u32 = 250;
static EDGE_TICKS: AtomicU32 = AtomicU32::new(0);
static AWAY_TICKS: AtomicU32 = AtomicU32::new(0);
const REVEAL_TICK_MS: u32 = 100;
/// Rest the mouse at the edge this long (ticks) before the bars come up.
const REVEAL_AFTER: u32 = 3;
/// Away from the bars this long (ticks) and they go again.
const HIDE_AFTER: u32 = 6;

pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

fn edge(position: BarEdge) -> Edge {
    match position {
        BarEdge::Top => Edge::Top,
        BarEdge::Bottom => Edge::Bottom,
    }
}

/// Where a bar goes. When both bars share an edge, the bar sits at the
/// screen edge and reserves room for both; the dock stacks just inside it.
/// Which bar takes over Windows' taskbar space in "keep desktop" mode:
/// the one on that edge (the full top bar when it sits under the dock).
fn native_owner(cfg: &Config, native_bottom: bool) -> Option<Kind> {
    let native_edge = if native_bottom { BarEdge::Bottom } else { BarEdge::Top };
    let dock_there = cfg.dock.enabled && cfg.dock.position == native_edge;
    let top_there = cfg.top_bar.enabled && cfg.top_bar.position == native_edge;
    if top_there && dock_there && !cfg.collapsed() {
        Some(Kind::Top)
    } else if dock_there {
        Some(Kind::Dock)
    } else if top_there {
        Some(Kind::Top)
    } else {
        None
    }
}

fn layout(kind: Kind, monitor: &str, dock_width: f64, cfg: &Config) -> Layout {
    let stacked = cfg.stacked();
    let collapsed = cfg.collapsed();
    // "Keep desktop": reserve exactly the space Windows' own taskbar had on
    // this monitor, no more, no less. The desktop's work area then stays
    // what it was, and Windows keeps every desktop icon where it was.
    let keep = cfg.keep_desktop;
    let native = if keep { super::native_taskbar::space_for(monitor) } else { None };
    let scale = monitors::find(monitor).map(|m| m.scale).unwrap_or(1.0);
    let native_reserve = native
        .filter(|(bottom, _)| native_owner(cfg, *bottom) == Some(kind))
        .map(|(_, px)| px as f64 / scale);
    let native_edge = native.map(|(bottom, _)| if bottom { BarEdge::Bottom } else { BarEdge::Top });
    match kind {
        // A small handle that reserves nothing: windows and desktop icons
        // keep the whole screen. With the dock on the same edge, it sits
        // just past the dock.
        Kind::Top if collapsed => Layout {
            monitor: monitor.to_string(),
            edge: edge(cfg.top_bar.position),
            bar_height: config::HANDLE_HEIGHT,
            // Alone on its edge it hangs from it, an island with curved
            // shoulders; past the dock it floats with a little room.
            margin: if stacked { config::HANDLE_MARGIN } else { 0.0 },
            // The handle reports its width as its items change.
            width: Some(if dock_width >= 40.0 && dock_width <= 900.0 { dock_width } else { config::HANDLE_WIDTH }),
            offset: if stacked { cfg.dock_thickness() } else { 0.0 },
            reserve: native_reserve,
        },
        Kind::Top => Layout {
            monitor: monitor.to_string(),
            edge: edge(cfg.top_bar.position),
            bar_height: cfg.top_bar.height,
            margin: cfg.top_bar.margin,
            width: None,
            offset: 0.0,
            reserve: if !keep {
                Some(if stacked { cfg.bar_thickness() + dock_room(cfg) } else { cfg.bar_thickness() })
            } else if native_reserve.is_some() {
                native_reserve
            } else if native_edge == Some(cfg.top_bar.position) {
                None // the dock holds Windows' space on this edge
            } else {
                // An edge Windows never reserved: windows need the room,
                // so this one does move the desktop's work area.
                Some(cfg.bar_thickness())
            },
        },
        Kind::Dock => {
            let above_bar = stacked && !collapsed;
            Layout {
                monitor: monitor.to_string(),
                edge: edge(cfg.dock.position),
                bar_height: cfg.dock_window_height(),
                margin: cfg.dock.margin,
                width: Some(dock_width),
                offset: if above_bar { cfg.bar_thickness() } else { 0.0 },
                reserve: if keep {
                    native_reserve
                } else if above_bar {
                    None
                } else {
                    Some(dock_room(cfg)).filter(|room| *room > 0.0)
                },
            }
        }
    }
}

/// Room maximized windows leave for the dock. A dock that is always shown
/// gets its whole panel, so nothing hides behind it (like Windows' taskbar).
/// A dock that hides (always, or when a window covers it) leaves the whole
/// screen to windows and slides in from the edge, like auto-hide.
fn dock_room(cfg: &Config) -> f64 {
    match cfg.dock.hide_mode {
        config::DockHideMode::Never => cfg.dock_reserve(),
        _ => 0.0,
    }
}

/// The bars that should exist right now: (kind, monitor device).
fn wanted() -> Vec<(Kind, String)> {
    let cfg = config::current();
    let mut list = Vec::new();
    for monitor in monitors::list() {
        if cfg.monitors == MonitorMode::Primary && !monitor.primary {
            continue;
        }
        if cfg.top_bar.enabled {
            list.push((Kind::Top, monitor.device.clone()));
        }
        if cfg.dock.enabled {
            list.push((Kind::Dock, monitor.device));
        }
    }
    list
}

/// Create missing bars and remove extra ones. Call on the main thread.
pub fn reconcile() {
    let Some(app) = APP.get() else { return };
    let want = wanted();
    let mut remove: Vec<(String, isize)> = Vec::new();
    let mut create: Vec<String> = Vec::new();
    if let Ok(mut bars) = BARS.lock() {
        bars.retain(|bar| {
            let keep = want.iter().any(|(kind, monitor)| *kind == bar.kind && *monitor == bar.monitor);
            if !keep {
                remove.push((bar.label.clone(), bar.hwnd));
            }
            keep
        });
        for (kind, monitor) in &want {
            if bars.iter().any(|bar| bar.kind == *kind && bar.monitor == *monitor) {
                continue;
            }
            let prefix = match kind {
                Kind::Top => "topbar",
                Kind::Dock => "dock",
            };
            let label = format!("{prefix}-{}", NEXT_ID.fetch_add(1, Ordering::SeqCst));
            bars.push(Bar {
                label: label.clone(),
                kind: *kind,
                monitor: monitor.clone(),
                hwnd: 0,
                dock_width: if *kind == Kind::Top { 0.0 } else { 480.0 },
                fullscreen_hidden: false,
                auto_hidden: false,
                revealed: false,
                peek_until: None,
                shown: true,
            });
            create.push(label);
        }
    }
    for (label, hwnd) in remove {
        if hwnd != 0 {
            appbar::remove(to_hwnd(hwnd));
        }
        if let Some(window) = app.get_webview_window(&label) {
            let _ = window.destroy();
        }
    }
    for label in create {
        // Building a window waits for the event loop, so never on the main
        // thread; the native setup then goes back to the main thread.
        let app = app.clone();
        std::thread::spawn(move || build(app, label));
    }
}

fn build(app: AppHandle, label: String) {
    let built = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("index.html".into()))
        .additional_browser_args(super::BROWSER_ARGS)
        .title("Dockline")
        .inner_size(400.0, 40.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .closable(false)
        .shadow(false)
        .focused(false)
        .visible(false)
        // Windows: without this, HTML5 drag and drop (edit mode, dock) is blocked.
        .disable_drag_drop_handler()
        .build();
    match built {
        Ok(window) => {
            let _ = app.run_on_main_thread(move || setup(window));
        }
        Err(_) => {
            if let Ok(mut bars) = BARS.lock() {
                bars.retain(|bar| bar.label != label);
            }
        }
    }
}

/// Native setup of a freshly built bar window. Main thread only.
fn setup(window: WebviewWindow) {
    let Ok(handle) = window.hwnd() else { return };
    let raw = handle.0 as isize;
    let hwnd = to_hwnd(raw);
    let cfg = config::current();

    let found = BARS.lock().ok().and_then(|mut bars| {
        bars.iter_mut().find(|bar| bar.label == window.label()).map(|bar| {
            bar.hwnd = raw;
            (bar.kind, bar.monitor.clone(), bar.dock_width)
        })
    });
    let Some((kind, monitor, dock_width)) = found else {
        // Removed while it was being built.
        let _ = window.destroy();
        return;
    };

    window_style::hide_from_alt_tab(hwnd);
    if kind == Kind::Top {
        apply_material(&window, &cfg);
    }
    if kind == Kind::Dock {
        if let Some(app) = APP.get() {
            super::webview_drop::attach(&window, app.clone());
        }
    }
    appbar::apply(hwnd, layout(kind, &monitor, dock_width, &cfg));
    appbar::install_subclass(hwnd);
    // A new bar can change how the others stack: place everyone again.
    relayout_all();

    let hidden = fullscreen::is_fullscreen(&monitor);
    let auto_hidden = hide_mode(kind, &cfg) == config::DockHideMode::Always;
    if let Ok(mut bars) = BARS.lock() {
        if let Some(bar) = bars.iter_mut().find(|bar| bar.hwnd == raw) {
            bar.fullscreen_hidden = hidden;
            bar.auto_hidden = auto_hidden;
            bar.shown = !(hidden || auto_hidden);
        }
    }
    if !(hidden || auto_hidden) {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
    update_reveal_watch();
}

fn apply_material(window: &WebviewWindow, cfg: &Config) {
    // Islands float apart: the blur would fill the gaps between them, so
    // that style draws its own surfaces.
    // The collapsed handle is an island too: its curved shoulders reach
    // past its body, which blur (filling the whole window) can't follow.
    let islands = cfg.top_bar.style == config::BarStyle::Islands || cfg.collapsed();
    let material = if islands { &Material::Solid } else { &cfg.theme.material };
    // Windows' own rounding would clip the island's shoulders; the page
    // draws every shape itself then.
    if let Ok(handle) = window.hwnd() {
        window_style::set_round_corners(to_hwnd(handle.0 as isize), !cfg.collapsed());
    }
    let on = match material {
        Material::Acrylic => {
            let tint = if super::is_light(cfg) { (246, 245, 250, 150) } else { (16, 17, 20, 110) };
            window_vibrancy::apply_acrylic(window, Some(tint)).is_ok()
        }
        Material::Solid => {
            let _ = window_vibrancy::clear_acrylic(window);
            false
        }
    };
    ACRYLIC_ON.store(on, Ordering::SeqCst);
}

/// Send an event to every window of the app.
pub fn emit_all<S: serde::Serialize + Clone>(event: &str, payload: S) {
    if let Some(app) = APP.get() {
        use tauri::Emitter;
        let _ = app.emit(event, payload);
    }
}

/// Send an event to the dock on `monitor` (or, without one there, the first
/// dock).
pub fn emit_to_dock<S: serde::Serialize + Clone>(monitor: &str, event: &str, payload: S) {
    let label = BARS
        .lock()
        .ok()
        .and_then(|bars| {
            let docks: Vec<&Bar> = bars.iter().filter(|b| b.kind == Kind::Dock && b.hwnd != 0).collect();
            docks
                .iter()
                .find(|b| b.monitor == monitor)
                .or_else(|| docks.first())
                .map(|b| b.label.clone())
        });
    if let (Some(app), Some(label)) = (APP.get(), label) {
        use tauri::Emitter;
        let _ = app.emit_to(label.as_str(), event, payload);
    }
}

/// Light/dark changed: the acrylic tint behind the bars and pop-ups
/// follows. Main thread.
pub fn reapply_materials() {
    let cfg = config::current();
    if let Some(app) = APP.get() {
        let tops: Vec<String> = BARS
            .lock()
            .map(|bars| bars.iter().filter(|b| b.kind == Kind::Top).map(|b| b.label.clone()).collect())
            .unwrap_or_default();
        for label in tops {
            if let Some(window) = app.get_webview_window(&label) {
                apply_material(&window, &cfg);
            }
        }
    }
    super::popup::apply_material(&cfg);
}

/// "acrylic" when Windows blur is active behind the top bars.
pub fn material() -> &'static str {
    if ACRYLIC_ON.load(Ordering::SeqCst) {
        "acrylic"
    } else {
        "solid"
    }
}

/// Re-place every bar (sizes or monitors changed). Main thread.
pub fn relayout_all() {
    let cfg = config::current();
    let placed: Vec<(isize, Layout)> = BARS
        .lock()
        .map(|bars| {
            bars.iter()
                .filter(|bar| bar.hwnd != 0)
                .map(|bar| (bar.hwnd, layout(bar.kind, &bar.monitor, bar.dock_width, &cfg)))
                .collect()
        })
        .unwrap_or_default();
    for (raw, layout) in placed {
        appbar::apply(to_hwnd(raw), layout);
    }
    // The strip beside the dock follows the room the bars keep.
    super::shelf::sync_soon();
}

/// Does the dock on this monitor show right now (not stepped aside, not
/// under a full-screen app)?
pub fn dock_visible(device: &str) -> bool {
    BARS.lock()
        .map(|bars| bars.iter().any(|bar| bar.kind == Kind::Dock && bar.monitor == device && bar.hwnd != 0 && bar.shown))
        .unwrap_or(false)
}

/// Settings changed. Main thread.
pub fn on_config_changed(previous: &Config, next: &Config) {
    super::hotkeys::sync();
    if previous.dock.hide_mode != next.dock.hide_mode
        || previous.top_bar.hide_mode != next.top_bar.hide_mode
        || previous.top_bar.mode != next.top_bar.mode
    {
        update_auto_hide();
    }
    // Bar size, position or monitors changed: the reserved room changes,
    // and Explorer moves desktop icons. Keep them where they were.
    let reserves_change = previous.top_bar != next.top_bar
        || previous.dock != next.dock
        || previous.monitors != next.monitors
        || previous.keep_desktop != next.keep_desktop;
    if reserves_change {
        super::desktop_icons::remember();
    }
    if previous.keep_desktop != next.keep_desktop {
        super::native_taskbar::set_keep_space(next.keep_desktop, super::was_autohide());
    }
    reconcile();
    relayout_all();
    if reserves_change {
        super::desktop_icons::restore_soon();
    }
    if previous.theme.material != next.theme.material {
        super::popup::apply_material(next);
    }
    if previous.theme.appearance != next.theme.appearance {
        super::popup::apply_material(next);
    }
    let material_changed = previous.theme.material != next.theme.material
        || previous.theme.appearance != next.theme.appearance
        || previous.top_bar.style != next.top_bar.style
        || previous.top_bar.mode != next.top_bar.mode;
    if material_changed {
        if let Some(app) = APP.get() {
            let tops: Vec<String> = BARS
                .lock()
                .map(|bars| bars.iter().filter(|b| b.kind == Kind::Top).map(|b| b.label.clone()).collect())
                .unwrap_or_default();
            for label in tops {
                if let Some(window) = app.get_webview_window(&label) {
                    apply_material(&window, next);
                }
            }
        }
    }
}

pub fn identity(label: &str) -> Option<Identity> {
    let (kind, monitor) = BARS
        .lock()
        .ok()?
        .iter()
        .find(|bar| bar.label == label)
        .map(|bar| (bar.kind, bar.monitor.clone()))?;
    let primary = monitors::find(&monitor).map(|m| m.primary).unwrap_or(false);
    Some(Identity { kind, monitor, primary })
}

/// Where a bar window is: its rect, its monitor's rect, scale, and edge.
pub fn bar_geometry(label: &str) -> Option<(RECT, RECT, f64, BarEdge)> {
    let (raw, kind) = BARS.lock().ok()?.iter().find(|bar| bar.label == label).map(|bar| (bar.hwnd, bar.kind))?;
    if raw == 0 {
        return None;
    }
    let hwnd = to_hwnd(raw);
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect).ok()? };
    let monitor = monitors::of_window(hwnd)?;
    let cfg = config::current();
    let edge = match kind {
        Kind::Top => cfg.top_bar.position,
        Kind::Dock => cfg.dock.position,
    };
    Some((rect, monitor.rect, monitor.scale, edge))
}

/// The dock reports how wide its content is; we re-center its window.
pub fn set_dock_width(label: &str, width: f64) {
    let hwnd = BARS.lock().ok().and_then(|mut bars| {
        bars.iter_mut().find(|bar| bar.label == label).map(|bar| {
            bar.dock_width = width;
            bar.hwnd
        })
    });
    if let Some(raw) = hwnd.filter(|raw| *raw != 0) {
        appbar::set_width(to_hwnd(raw), width);
    }
}

/// A live activity in a collapsed top bar that stepped aside for a window:
/// bring it back over the window for `ms`, then let it go as usual. Never
/// over a full-screen app. Main thread.
pub fn peek(label: &str, ms: u64) {
    let until = Instant::now() + Duration::from_millis(ms.min(10_000));
    let changed = BARS
        .lock()
        .map(|mut bars| {
            let Some(bar) = bars.iter_mut().find(|bar| bar.label == label && bar.kind == Kind::Top && bar.hwnd != 0) else {
                return false;
            };
            if bar.fullscreen_hidden || !bar.auto_hidden {
                return false;
            }
            bar.peek_until = Some(until);
            let was = bar.revealed;
            bar.revealed = true;
            !was
        })
        .unwrap_or(false);
    if changed {
        sync_visibility();
    }
}

fn peeking(bars: &[Bar]) -> bool {
    let now = Instant::now();
    bars.iter().any(|bar| bar.revealed && bar.peek_until.is_some_and(|until| until > now))
}

/// Hide the bars on every monitor that shows a full-screen window; show the
/// rest. A hidden bar still comes up when the mouse rests on its edge.
pub fn set_fullscreen_monitors(devices: Vec<String>) {
    if let Ok(mut bars) = BARS.lock() {
        for bar in bars.iter_mut().filter(|bar| bar.hwnd != 0) {
            let hide = devices.iter().any(|device| *device == bar.monitor);
            if hide != bar.fullscreen_hidden {
                bar.fullscreen_hidden = hide;
                bar.revealed = false;
            }
        }
    }
    sync_visibility();
}

/// Bring every bar window in line with its state (shown, hidden, or
/// revealed over what hid it).
fn sync_visibility() {
    let changes: Vec<(isize, String, bool, bool)> = BARS
        .lock()
        .map(|mut bars| {
            bars.iter_mut()
                .filter(|bar| bar.hwnd != 0)
                .filter_map(|bar| {
                    let show = bar.should_show();
                    (show != bar.shown).then(|| {
                        bar.shown = show;
                        (bar.hwnd, bar.label.clone(), show, bar.revealed)
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    for (raw, label, show, revealed) in changes {
        set_shown(raw, &label, show);
        if show && revealed {
            unsafe {
                // Above the app that covers this spot.
                let _ = SetWindowPos(
                    to_hwnd(raw),
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }
    update_reveal_watch();
    super::shelf::sync();
}

/// When a bar steps aside. The full top bar reserves its own room, so no
/// window can be under it: it never hides.
fn hide_mode(kind: Kind, cfg: &Config) -> config::DockHideMode {
    match kind {
        Kind::Dock => cfg.dock.hide_mode,
        Kind::Top if cfg.collapsed() => cfg.top_bar.hide_mode,
        Kind::Top => config::DockHideMode::Never,
    }
}

/// A hide mode changed, or bars were rebuilt.
pub fn update_auto_hide() {
    let cfg = config::current();
    if let Ok(mut bars) = BARS.lock() {
        for bar in bars.iter_mut() {
            let mode = hide_mode(bar.kind, &cfg);
            if mode != config::DockHideMode::Overlap {
                let hidden = mode == config::DockHideMode::Always;
                if hidden != bar.auto_hidden {
                    bar.auto_hidden = hidden;
                    bar.revealed = false;
                }
            }
        }
    }
    let running = OVERLAP_TIMER.load(Ordering::SeqCst);
    let needed = [Kind::Dock, Kind::Top].iter().any(|k| hide_mode(*k, &cfg) == config::DockHideMode::Overlap);
    unsafe {
        if needed && running == 0 {
            let id = SetTimer(None, 0, OVERLAP_TICK_MS, Some(on_overlap_tick));
            OVERLAP_TIMER.store(id, Ordering::SeqCst);
        } else if !needed && running != 0 {
            let _ = KillTimer(None, running);
            OVERLAP_TIMER.store(0, Ordering::SeqCst);
        }
    }
    if needed {
        check_overlap();
    }
    sync_visibility();
}

/// The dock's visible panel (the window also has room above it for icons
/// that grow on hover).
fn dock_panel(raw: isize, cfg: &Config, scale: f64) -> Option<RECT> {
    let window = rect_of(raw)?;
    let height = ((cfg.dock.icon_size + 20.0) * scale).round() as i32;
    Some(match cfg.dock.position {
        BarEdge::Bottom => RECT { top: window.bottom - height, ..window },
        BarEdge::Top => RECT { bottom: window.top + height, ..window },
    })
}

/// Is a real window over (a good part of) this dock?
fn covered(raw: isize, device: &str, cfg: &Config) -> bool {
    let Some(monitor) = monitors::find(device) else { return false };
    let Some(panel) = dock_panel(raw, cfg, monitor.scale) else { return false };
    let panel_height = panel.bottom - panel.top;
    super::windows_tracker::current().windows.iter().any(|w| {
        if w.minimized || w.monitor != device {
            return false;
        }
        let Some(r) = rect_of(w.hwnd) else { return false };
        let overlap_x = r.right.min(panel.right) - r.left.max(panel.left);
        let overlap_y = r.bottom.min(panel.bottom) - r.top.max(panel.top);
        // A maximized window only grazes the dock's top; that's not "covering".
        overlap_x > 0 && overlap_y * 10 > panel_height * 4
    })
}

/// Is a real window under the collapsed handle? It reserves no room, so any
/// window that reaches the top of the screen (a maximized one always does)
/// has its title bar right under it.
fn handle_covered(raw: isize, device: &str) -> bool {
    let Some(handle) = super::slide::home_of(raw).or_else(|| rect_of(raw)) else { return false };
    super::windows_tracker::current().windows.iter().any(|w| {
        if w.minimized || w.monitor != device {
            return false;
        }
        let Some(r) = rect_of(w.hwnd) else { return false };
        r.right.min(handle.right) > r.left.max(handle.left) && r.bottom.min(handle.bottom) > r.top.max(handle.top)
    })
}

/// Bars in "when a window is under it" mode: step aside or come back.
/// Main thread.
pub fn check_overlap() {
    let cfg = config::current();
    let watched: Vec<(isize, Kind, String)> = BARS
        .lock()
        .map(|bars| {
            bars.iter()
                .filter(|b| b.hwnd != 0 && hide_mode(b.kind, &cfg) == config::DockHideMode::Overlap)
                .map(|b| (b.hwnd, b.kind, b.monitor.clone()))
                .collect()
        })
        .unwrap_or_default();
    if watched.is_empty() {
        return;
    }
    let states: Vec<(isize, bool)> = watched
        .iter()
        .map(|(raw, kind, device)| {
            let hide = match kind {
                Kind::Dock => covered(*raw, device, &cfg),
                Kind::Top => handle_covered(*raw, device),
            };
            (*raw, hide)
        })
        .collect();
    let mut changed = false;
    if let Ok(mut bars) = BARS.lock() {
        for (raw, hide) in states {
            if let Some(bar) = bars.iter_mut().find(|b| b.hwnd == raw) {
                if bar.auto_hidden != hide {
                    bar.auto_hidden = hide;
                    changed = true;
                }
            }
        }
    }
    if changed {
        sync_visibility();
    }
}

unsafe extern "system" fn on_overlap_tick(_hwnd: HWND, _msg: u32, _id: usize, _time: u32) {
    check_overlap();
}

/// Show (waking its web view first) or hide (then letting it rest).
/// Show or hide a bar. The page slides it out (or in) toward its screen
/// edge; the window itself is hidden once that has played.
fn set_shown(raw: isize, label: &str, show: bool) {
    let window = APP.get().and_then(|app| app.get_webview_window(label));
    // The top bar's glass is the window itself: the window slides.
    if let Some((home, monitor, toward_top, round)) = slide_plan(raw) {
        if show {
            if let Some(window) = &window {
                super::webview_power::wake(window);
            }
        }
        super::slide::start(raw, home, monitor, toward_top, round, !show, finish_hide_by_hwnd);
        return;
    }
    if show {
        if let Some(window) = &window {
            super::webview_power::wake(window);
        }
        unsafe {
            let _ = ShowWindow(to_hwnd(raw), SW_SHOWNOACTIVATE);
        }
        emit_shown(label, true);
        return;
    }
    emit_shown(label, false);
    let timer = unsafe { SetTimer(None, 0, HIDE_ANIMATION_MS, Some(on_hide_timer)) };
    if timer != 0 {
        if let Ok(mut pending) = PENDING_HIDES.lock() {
            pending.push((timer, raw, label.to_string()));
            return;
        }
    }
    finish_hide(raw, label);
}

/// For a top bar: (home, monitor, slides toward the top, corner diameter).
fn slide_plan(raw: isize) -> Option<(RECT, RECT, bool, i32)> {
    let (kind, device) = BARS.lock().ok()?.iter().find(|b| b.hwnd == raw).map(|b| (b.kind, b.monitor.clone()))?;
    if kind != Kind::Top {
        return None;
    }
    let monitor = monitors::find(&device)?;
    let home = super::slide::home_of(raw).or_else(|| rect_of(raw))?;
    let cfg = config::current();
    // The handle draws its own shape (transparent around it); the full bar
    // has Windows' rounded corners.
    let round = if cfg.collapsed() { 0 } else { (16.0 * monitor.scale).round() as i32 };
    Some((home, monitor.rect, cfg.top_bar.position == BarEdge::Top, round))
}

fn finish_hide_by_hwnd(raw: isize) {
    let label = BARS.lock().ok().and_then(|bars| bars.iter().find(|b| b.hwnd == raw).map(|b| b.label.clone()));
    if let Some(label) = label {
        finish_hide(raw, &label);
    }
}

fn emit_shown(label: &str, shown: bool) {
    if let Some(app) = APP.get() {
        use tauri::Emitter;
        let _ = app.emit_to(label, "bar-shown", shown);
    }
}

fn finish_hide(raw: isize, label: &str) {
    // Shown again while it was sliding out: leave it.
    let still_hidden = BARS.lock().map(|bars| bars.iter().any(|b| b.hwnd == raw && !b.shown)).unwrap_or(false);
    if !still_hidden {
        return;
    }
    unsafe {
        let _ = ShowWindow(to_hwnd(raw), SW_HIDE);
    }
    if let Some(window) = APP.get().and_then(|app| app.get_webview_window(label)) {
        super::webview_power::rest(&window);
    }
}

unsafe extern "system" fn on_hide_timer(_hwnd: HWND, _msg: u32, id: usize, _time: u32) {
    unsafe {
        let _ = KillTimer(None, id);
    }
    let due = PENDING_HIDES.lock().ok().and_then(|mut pending| {
        let at = pending.iter().position(|(timer, _, _)| *timer == id)?;
        Some(pending.remove(at))
    });
    if let Some((_, raw, label)) = due {
        finish_hide(raw, &label);
    }
}

/// The mouse watch runs only while some bar is hidden.
fn update_reveal_watch() {
    let needed = BARS.lock().map(|bars| bars.iter().any(|b| b.concealed())).unwrap_or(false);
    let running = REVEAL_TIMER.load(Ordering::SeqCst);
    unsafe {
        if needed && running == 0 {
            let id = SetTimer(None, 0, REVEAL_TICK_MS, Some(on_reveal_tick));
            REVEAL_TIMER.store(id, Ordering::SeqCst);
        } else if !needed && running != 0 {
            let _ = KillTimer(None, running);
            REVEAL_TIMER.store(0, Ordering::SeqCst);
        }
    }
    EDGE_TICKS.store(0, Ordering::SeqCst);
    AWAY_TICKS.store(0, Ordering::SeqCst);
}

fn rect_of(raw: isize) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(to_hwnd(raw), &mut rect).ok()? };
    Some(rect)
}

fn inside(rect: &RECT, p: &POINT, margin: i32) -> bool {
    p.x >= rect.left - margin && p.x < rect.right + margin && p.y >= rect.top - margin && p.y < rect.bottom + margin
}

/// Where resting the mouse brings a hidden bar back: the screen edge next
/// to it. An island that floats past the dock doesn't touch that edge (the
/// dock does), so for it its own spot and the dock below it count too, and
/// the mouse keeps it there. Over a full-screen app only the edge counts.
fn reveal_zone(bar: &RECT, edge: BarEdge, floats: bool, monitor: &RECT) -> RECT {
    let left = (bar.left - 80).max(monitor.left);
    let right = (bar.right + 80).min(monitor.right);
    match (edge, floats) {
        (BarEdge::Bottom, false) => RECT { left, right, top: monitor.bottom - 2, bottom: monitor.bottom },
        (BarEdge::Top, false) => RECT { left, right, top: monitor.top, bottom: monitor.top + 2 },
        (BarEdge::Bottom, true) => RECT { left, right, top: bar.top, bottom: monitor.bottom },
        (BarEdge::Top, true) => RECT { left, right, top: monitor.top, bottom: bar.bottom },
    }
}

/// A hidden bar's reveal zone, from its place at rest (not mid-slide).
fn zone_of(raw: isize, kind: Kind, device: &str, fullscreen: bool, cfg: &Config) -> Option<RECT> {
    let monitor = monitors::find(device)?;
    let bar = super::slide::home_of(raw).or_else(|| rect_of(raw))?;
    let edge = match kind {
        Kind::Top => cfg.top_bar.position,
        Kind::Dock => cfg.dock.position,
    };
    let floats = kind == Kind::Top && cfg.collapsed() && cfg.stacked() && !fullscreen;
    Some(reveal_zone(&bar, edge, floats, &monitor.rect))
}

/// While a full-screen app hides the bars: resting the mouse on the
/// screen edge next to a bar brings it up over the app (like Windows'
/// auto-hide taskbar); moving away hides it again. Not when the app hides
/// the cursor (games), so play is never interrupted.
unsafe extern "system" fn on_reveal_tick(_hwnd: HWND, _msg: u32, _id: usize, _time: u32) {
    let mut cursor = POINT::default();
    if unsafe { GetCursorPos(&mut cursor) }.is_err() {
        return;
    }
    let mut info = CURSORINFO { cbSize: std::mem::size_of::<CURSORINFO>() as u32, ..Default::default() };
    let cursor_visible = unsafe { GetCursorInfo(&mut info) }.is_ok() && info.flags.0 & CURSOR_SHOWING.0 != 0;
    let cfg = config::current();

    let bars: Vec<(isize, String, Kind, String, bool, bool)> = BARS
        .lock()
        .map(|bars| {
            bars.iter()
                .filter(|b| b.concealed() && b.hwnd != 0)
                .map(|b| (b.hwnd, b.label.clone(), b.kind, b.monitor.clone(), b.revealed, b.fullscreen_hidden))
                .collect()
        })
        .unwrap_or_default();
    if bars.is_empty() {
        return;
    }

    // Revealed: keep them while the mouse is on them (or a pop-up is open).
    let revealed: Vec<&(isize, String, Kind, String, bool, bool)> = bars.iter().filter(|b| b.4).collect();
    if !revealed.is_empty() {
        let near = revealed.iter().any(|b| {
            rect_of(b.0).is_some_and(|r| inside(&r, &cursor, 24))
                || zone_of(b.0, b.2, &b.3, b.5, &cfg).is_some_and(|zone| inside(&zone, &cursor, 0))
        });
        let held = BARS.lock().map(|all| peeking(&all)).unwrap_or(false);
        if near || held || super::popup::is_open() {
            AWAY_TICKS.store(0, Ordering::SeqCst);
            return;
        }
        if AWAY_TICKS.fetch_add(1, Ordering::SeqCst) + 1 < HIDE_AFTER {
            return;
        }
        AWAY_TICKS.store(0, Ordering::SeqCst);
        if let Ok(mut all) = BARS.lock() {
            for bar in all.iter_mut().filter(|b| b.revealed) {
                bar.revealed = false;
                bar.peek_until = None;
            }
        }
        sync_visibility();
        return;
    }

    // Hidden: is the mouse resting on the edge right next to one of them?
    let hit: Vec<&(isize, String, Kind, String, bool, bool)> = bars
        .iter()
        .filter(|(raw, _, kind, device, _, fullscreen)| {
            zone_of(*raw, *kind, device, *fullscreen, &cfg).is_some_and(|zone| inside(&zone, &cursor, 0))
        })
        .collect();
    if hit.is_empty() || !cursor_visible {
        EDGE_TICKS.store(0, Ordering::SeqCst);
        return;
    }
    if EDGE_TICKS.fetch_add(1, Ordering::SeqCst) + 1 < REVEAL_AFTER {
        return;
    }
    EDGE_TICKS.store(0, Ordering::SeqCst);
    if let Ok(mut all) = BARS.lock() {
        for bar in all.iter_mut().filter(|b| hit.iter().any(|h| h.0 == b.hwnd)) {
            bar.revealed = true;
        }
    }
    sync_visibility();
}

unsafe extern "system" fn on_display_timer(_hwnd: HWND, _msg: u32, _id: usize, _time: u32) {
    let id = DISPLAY_TIMER.swap(0, Ordering::SeqCst);
    if id != 0 {
        unsafe {
            let _ = KillTimer(None, id);
        }
    }
    reconcile();
    relayout_all();
    fullscreen::evaluate();
    super::desktop_icons::on_display_change();
}

/// Monitors changed. Every bar gets the message, so wait for the burst to
/// end and rebuild once.
pub fn schedule_display_refresh() {
    if DISPLAY_TIMER.load(Ordering::SeqCst) == 0 {
        let id = unsafe { SetTimer(None, 0, 400, Some(on_display_timer)) };
        DISPLAY_TIMER.store(id, Ordering::SeqCst);
    }
}

/// Unregister every bar (the windows close with the app).
pub fn remove_all() {
    let hwnds: Vec<isize> = BARS
        .lock()
        .map(|bars| bars.iter().map(|bar| bar.hwnd).filter(|raw| *raw != 0).collect())
        .unwrap_or_default();
    for raw in hwnds {
        appbar::remove(to_hwnd(raw));
    }
}

#[cfg(test)]
mod tests {
    use super::reveal_zone;
    use crate::config::BarEdge;
    use windows::Win32::Foundation::RECT;

    #[test]
    fn a_floating_island_comes_back_from_its_spot_and_the_dock() {
        let monitor = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let island = RECT { left: 779, top: 958, right: 1141, bottom: 988 };
        let edge = reveal_zone(&island, BarEdge::Bottom, false, &monitor);
        assert_eq!((edge.top, edge.bottom), (1078, 1080));
        let floating = reveal_zone(&island, BarEdge::Bottom, true, &monitor);
        assert_eq!((floating.left, floating.top, floating.right, floating.bottom), (699, 958, 1221, 1080));
        let top = reveal_zone(&RECT { left: 0, top: 92, right: 300, bottom: 122 }, BarEdge::Top, true, &monitor);
        assert_eq!((top.left, top.top, top.bottom), (0, 0, 122));
    }
}
