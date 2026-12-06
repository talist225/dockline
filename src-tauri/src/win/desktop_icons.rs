//! Keeps desktop icons where you put them.
//!
//! Reserving room for the bars shrinks the desktop's work area, and Explorer
//! then pushes and re-flows the icons. So: before every change we make, we
//! remember where each icon is; after Explorer has finished moving them, we
//! put them back. On exit, icons you didn't touch go back to exactly where
//! they were before the taskbar started.
//!
//! Talks to the desktop through its shell view (IFolderView), the same
//! interface Explorer uses, on a background thread of its own.

use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::core::Interface;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IServiceProvider, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use serde::Serialize;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN};

use super::desktop_layouts::{self as layouts, Snapshot};
use windows::Win32::UI::Shell::{
    IEnumIDList, IFolderView, IFolderView2, IShellBrowser, IShellWindows, ILGetSize, SID_STopLevelBrowser,
    ShellWindows, FWF_AUTOARRANGE, SVGIO_ALLVIEW, SVSI_POSITIONITEM, SWC_DESKTOP, SWFO_NEEDDISPATCH,
};

/// An icon's identity (its ID list, as bytes) and where it sits.
type Layout = HashMap<Vec<u8>, (i32, i32)>;

/// Explorer re-flows icons some time after the work area changes: quickly
/// on an idle machine, seconds later while Windows is starting up. So we
/// keep watching for a while and put back anything it moves.
const WATCH_FOR: Duration = Duration::from_secs(12);
const WATCH_EXIT_FOR: Duration = Duration::from_millis(2500);
const POLL: Duration = Duration::from_millis(400);

enum Job {
    /// Remember positions now, then reply.
    Remember(Sender<()>),
    /// Put remembered positions back while Explorer moves icons.
    RestoreSoon,
    /// Before exit: work out where each icon goes back to, then reply.
    PrepareExit(Sender<()>),
    /// After exit cleanup: put them there, then reply.
    Finish(Sender<()>),
    /// Save the arrangement to the file (auto: skipped during games).
    Save { auto: bool, reply: Option<Sender<Result<usize, String>>> },
    /// Put a saved arrangement back.
    RestoreSaved { index: usize, reply: Sender<Result<usize, String>> },
    /// The screen size changed (a game, a monitor): restore the saved
    /// arrangement for the new size, if there is one.
    DisplayChanged,
}

struct State {
    /// Before the taskbar changed anything.
    original: Layout,
    /// Right before the latest change.
    before_change: Layout,
    /// Where we last placed each icon (to tell which ones you moved since).
    placed: Layout,
}

static JOBS: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
/// A new change is coming: stop the current watch (it would fight it).
static INTERRUPT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static LOG: OnceLock<std::path::PathBuf> = OnceLock::new();
static LAYOUTS_FILE: OnceLock<std::path::PathBuf> = OnceLock::new();
static SNAPSHOTS: Mutex<Vec<Snapshot>> = Mutex::new(Vec::new());
/// How often the arrangement is backed up (only when it changed).
const BACKUP_EVERY: Duration = Duration::from_secs(30 * 60);

/// A short log next to config.json (desktop-icons.log), to see what
/// happened if icons still move. Kept small: rewritten when it grows.
fn log(line: &str) {
    let Some(path) = LOG.get() else { return };
    use std::io::Write;
    let too_big = std::fs::metadata(path).map(|m| m.len() > 64 * 1024).unwrap_or(false);
    let file = if too_big {
        std::fs::File::create(path)
    } else {
        std::fs::OpenOptions::new().create(true).append(true).open(path)
    };
    if let Ok(mut file) = file {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "{secs} {line}");
    }
}

pub fn set_log_folder(dir: &std::path::Path) {
    let _ = LOG.set(dir.join("desktop-icons.log"));
    // v2: arrangements saved before the work area was kept exact may hold
    // icons Windows had already moved; those are not restored.
    let file = dir.join("desktop-layouts-v2.txt");
    if let Ok(text) = std::fs::read_to_string(&file) {
        if let Ok(mut snapshots) = SNAPSHOTS.lock() {
            *snapshots = layouts::parse(&text);
        }
    }
    let _ = LAYOUTS_FILE.set(file);
    // A backup shortly after start, then every half hour if it changed.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(25));
        loop {
            send(Job::Save { auto: true, reply: None });
            std::thread::sleep(BACKUP_EVERY);
        }
    });
}

fn screen_size() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn write_snapshots(snapshots: &[Snapshot]) {
    if let Some(path) = LAYOUTS_FILE.get() {
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, layouts::format(snapshots)).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

fn save(auto: bool) -> Result<usize, String> {
    if auto && super::fullscreen::current().is_some() {
        return Ok(0);
    }
    let view = desktop_view().ok_or("שולחן העבודה לא זמין כרגע")?;
    let icons = read(&view);
    if icons.is_empty() {
        return Err("לא נמצאו סמלים בשולחן העבודה".into());
    }
    let count = icons.len();
    let (width, height) = screen_size();
    let snapshot = Snapshot { saved_at: now_secs(), width, height, icons };
    let mut snapshots = SNAPSHOTS.lock().map_err(|_| "שגיאה פנימית")?;
    if layouts::add(&mut snapshots, snapshot) {
        write_snapshots(&snapshots);
        log(&format!("saved arrangement: {count} icons, {width}x{height}{}", if auto { " (auto)" } else { "" }));
    }
    Ok(count)
}

fn restore_saved(index: usize) -> Result<usize, String> {
    let snapshot = SNAPSHOTS.lock().ok().and_then(|s| s.get(index).cloned()).ok_or("הגיבוי לא נמצא")?;
    if (snapshot.width, snapshot.height) != screen_size() {
        return Err("הגיבוי נשמר בגודל מסך אחר".into());
    }
    let view = desktop_view().ok_or("שולחן העבודה לא זמין כרגע")?;
    if auto_arranged(&view) {
        return Err("ב-Windows מופעל \"סידור אוטומטי של סמלים\". צריך לכבות אותו (קליק ימני על שולחן העבודה ← תצוגה)".into());
    }
    let (moved, _) = hold(&snapshot.icons, Duration::from_millis(2500));
    log(&format!("restored saved arrangement: {moved} moves"));
    Ok(moved)
}

/// For the settings window: the saved arrangements, newest first.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SavedLayout {
    pub index: usize,
    pub saved_at: u64,
    pub width: i32,
    pub height: i32,
    pub icons: usize,
    /// Saved at the current screen size (so it can be restored now).
    pub fits_screen: bool,
}

pub fn saved() -> Vec<SavedLayout> {
    let screen = screen_size();
    SNAPSHOTS
        .lock()
        .map(|snapshots| {
            snapshots
                .iter()
                .enumerate()
                .rev()
                .map(|(index, s)| SavedLayout {
                    index,
                    saved_at: s.saved_at,
                    width: s.width,
                    height: s.height,
                    icons: s.icons.len(),
                    fits_screen: (s.width, s.height) == screen,
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn save_now() -> Result<usize, String> {
    let (reply, wait) = channel();
    send(Job::Save { auto: false, reply: Some(reply) });
    wait.recv_timeout(Duration::from_secs(8)).unwrap_or_else(|_| Err("לא הספקתי לשמור. נסו שוב".into()))
}

pub fn restore_now(index: usize) -> Result<usize, String> {
    let (reply, wait) = channel();
    send(Job::RestoreSaved { index, reply });
    wait.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| Err("לא הספקתי לשחזר. נסו שוב".into()))
}

/// Called after the screen size or monitors changed.
pub fn on_display_change() {
    send(Job::DisplayChanged);
}

fn mouse_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    (unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } as u16 & 0x8000) != 0
}

/// For `duration`, put back every icon that moved away from `target`.
/// Skips while the mouse button is down (you may be dragging an icon).
/// Returns how many moves it made, and whether a new change cut it short.
fn hold(target: &Layout, duration: Duration) -> (usize, bool) {
    let started = std::time::Instant::now();
    let mut moved = 0;
    while started.elapsed() < duration {
        std::thread::sleep(POLL);
        if INTERRUPT.load(std::sync::atomic::Ordering::SeqCst) {
            return (moved, true);
        }
        if mouse_down() {
            continue;
        }
        let Some(view) = desktop_view() else {
            log("hold: desktop view not available");
            break;
        };
        if auto_arranged(&view) {
            log("hold: auto-arrange is on, leaving icons to Windows");
            break;
        }
        let count = place(&view, target);
        if count > 0 {
            log(&format!("hold: put back {count} icons at {}ms", started.elapsed().as_millis()));
        }
        moved += count;
    }
    (moved, false)
}

fn desktop_view() -> Option<IFolderView> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER).ok()?;
        let mut hwnd = 0i32;
        // CSIDL_DESKTOP = 0.
        let location = VARIANT::from(0i32);
        let root = VARIANT::default();
        let dispatch = windows.FindWindowSW(&location, &root, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH).ok()?;
        let provider: IServiceProvider = dispatch.cast().ok()?;
        let browser: IShellBrowser = provider.QueryService(&SID_STopLevelBrowser).ok()?;
        let view = browser.QueryActiveShellView().ok()?;
        view.cast().ok()
    }
}

/// With "Auto arrange icons" on, Windows owns the positions; leave them be.
fn auto_arranged(view: &IFolderView) -> bool {
    view.cast::<IFolderView2>()
        .ok()
        .and_then(|v| unsafe { v.GetCurrentFolderFlags().ok() })
        .map(|flags| flags & FWF_AUTOARRANGE.0 as u32 != 0)
        .unwrap_or(false)
}

fn read(view: &IFolderView) -> Layout {
    let mut layout = Layout::new();
    unsafe {
        let Ok(items) = view.Items::<IEnumIDList>(SVGIO_ALLVIEW) else { return layout };
        loop {
            let mut item = [std::ptr::null_mut::<ITEMIDLIST>(); 1];
            let mut fetched = 0u32;
            if items.Next(&mut item, Some(&mut fetched)).is_err() || fetched == 0 || item[0].is_null() {
                break;
            }
            let pidl = item[0];
            let size = ILGetSize(Some(pidl)) as usize;
            if size > 0 {
                let bytes = std::slice::from_raw_parts(pidl as *const u8, size).to_vec();
                if let Ok(point) = view.GetItemPosition(pidl) {
                    layout.insert(bytes, (point.x, point.y));
                }
            }
            windows::Win32::System::Com::CoTaskMemFree(Some(pidl as *const core::ffi::c_void));
        }
    }
    layout
}

/// Move icons to `target`, only those that aren't already there.
/// Returns how many it moved.
fn place(view: &IFolderView, target: &Layout) -> usize {
    let current = read(view);
    let mut moved = 0;
    for (id, &(x, y)) in target {
        match current.get(id) {
            Some(&now) if now != (x, y) => unsafe {
                let pidl = id.as_ptr() as *const ITEMIDLIST;
                let point = POINT { x, y };
                if view.SelectAndPositionItems(1, &pidl, Some(&point), SVSI_POSITIONITEM.0 as u32).is_ok() {
                    moved += 1;
                }
            },
            _ => {}
        }
    }
    moved
}

fn worker(jobs: std::sync::mpsc::Receiver<Job>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let mut state: Option<State> = None;
    let mut home: Layout = Layout::new();
    // Set when a watch was cut short: icons may be mid-move, so the next
    // change keeps that watch's target instead of reading them now.
    let mut unfinished: Option<Layout> = None;
    while let Ok(job) = jobs.recv() {
        INTERRUPT.store(false, std::sync::atomic::Ordering::SeqCst);
        match job {
            Job::Remember(done) if unfinished.is_some() && state.is_some() => {
                if let (Some(state), Some(target)) = (state.as_mut(), unfinished.take()) {
                    state.before_change = target;
                }
                let _ = done.send(());
            }
            Job::Remember(done) => {
                match desktop_view() {
                    Some(view) => {
                        let now = read(&view);
                        log(&format!("remember: {} icons, auto-arrange {}", now.len(), auto_arranged(&view)));
                        match state.as_mut() {
                            Some(state) => state.before_change = now,
                            None => {
                                state = Some(State { original: now.clone(), before_change: now.clone(), placed: now })
                            }
                        }
                    }
                    None => log("remember: desktop view not available"),
                }
                let _ = done.send(());
            }
            Job::RestoreSoon => {
                let Some(state) = state.as_mut() else { continue };
                let target = state.before_change.clone();
                let (moved, interrupted) = hold(&target, WATCH_FOR);
                log(&format!("restore: {moved} moves{}", if interrupted { ", cut short" } else { "" }));
                if interrupted {
                    state.placed = target.clone();
                    unfinished = Some(target);
                    continue;
                }
                if let Some(view) = desktop_view() {
                    // Explorer may snap them to its grid; remember where they really are.
                    state.placed = read(&view);
                }
            }
            Job::PrepareExit(done) => {
                unfinished = None;
                home.clear();
                if let (Some(state), Some(view)) = (state.as_ref(), desktop_view()) {
                    let now = read(&view);
                    // Icons still where we placed them go home; ones you
                    // moved yourself stay where you moved them.
                    home = state
                        .original
                        .iter()
                        .filter(|(id, _)| now.get(*id).is_some() && now.get(*id) == state.placed.get(*id))
                        .map(|(id, point)| (id.clone(), *point))
                        .chain(
                            now.iter()
                                .filter(|(id, point)| state.placed.get(*id) != Some(point) || !state.original.contains_key(*id))
                                .map(|(id, point)| (id.clone(), *point)),
                        )
                        .collect();
                }
                let _ = done.send(());
            }
            Job::Save { auto, reply } => {
                let result = save(auto);
                if let Some(reply) = reply {
                    let _ = reply.send(result);
                }
            }
            Job::RestoreSaved { index, reply } => {
                let _ = reply.send(restore_saved(index));
            }
            Job::DisplayChanged => {
                // Let Windows finish switching, and Explorer re-lay out.
                std::thread::sleep(Duration::from_millis(2500));
                if super::fullscreen::current().is_some() {
                    continue; // still in the game: wait for the next change
                }
                let (width, height) = screen_size();
                let target = SNAPSHOTS.lock().ok().and_then(|s| layouts::latest_for(&s, width, height).map(|s| s.icons.clone()));
                if let Some(target) = target {
                    let (moved, _) = hold(&target, Duration::from_secs(8));
                    log(&format!("screen {width}x{height}: put back {moved} icons"));
                }
            }
            Job::Finish(done) => {
                if !home.is_empty() {
                    let (moved, _) = hold(&home, WATCH_EXIT_FOR);
                    log(&format!("exit: {moved} moves"));
                }
                state = None;
                let _ = done.send(());
            }
        }
    }
}

fn send(job: Job) {
    // Changes we make stop a running watch; background saves don't.
    if matches!(job, Job::Remember(_) | Job::PrepareExit(_) | Job::Finish(_) | Job::RestoreSaved { .. }) {
        INTERRUPT.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    let jobs = JOBS.get_or_init(|| {
        let (tx, rx) = channel();
        std::thread::spawn(move || worker(rx));
        Mutex::new(tx)
    });
    if let Ok(jobs) = jobs.lock() {
        let _ = jobs.send(job);
    }
}

/// Call right before something that changes the work area. Waits (briefly)
/// until the positions are saved.
pub fn remember() {
    let (done, wait) = channel();
    send(Job::Remember(done));
    let _ = wait.recv_timeout(Duration::from_millis(1500));
}

/// Call right after the change.
pub fn restore_soon() {
    send(Job::RestoreSoon);
}

/// On exit, before the bars go away.
pub fn prepare_exit() {
    let (done, wait) = channel();
    send(Job::PrepareExit(done));
    let _ = wait.recv_timeout(Duration::from_millis(1500));
}

/// On exit, after the native taskbar is back.
pub fn finish() {
    let (done, wait) = channel();
    send(Job::Finish(done));
    let _ = wait.recv_timeout(WATCH_EXIT_FOR + Duration::from_millis(800));
}
