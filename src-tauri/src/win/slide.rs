//! The top bar slides into (and out of) its screen edge.
//!
//! Its glass is Windows' own backdrop, which belongs to the window, so the
//! page can't move it: the window itself moves toward the edge, and a window
//! region trims whatever has passed the edge (it never shows up on a monitor
//! beyond it). Thirteen small steps over 180 ms, on the UI thread.

use std::sync::Mutex;
use std::time::Instant;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, HGDIOBJ, RGN_AND};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, SetTimer, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE, SW_SHOWNOACTIVATE,
};

const STEP_MS: u32 = 14;
const DURATION_MS: f64 = 180.0;

struct Slide {
    timer: usize,
    raw: isize,
    /// Where the window sits when fully shown.
    home: RECT,
    monitor: RECT,
    toward_top: bool,
    /// Corner diameter, to keep the shape round while it moves.
    round: i32,
    out: bool,
    started: Instant,
    /// Called when a slide out has finished (hide the window there).
    done: fn(isize),
}

static SLIDES: Mutex<Vec<Slide>> = Mutex::new(Vec::new());

fn to_hwnd(raw: isize) -> HWND {
    HWND(raw as *mut core::ffi::c_void)
}

/// Slide a window out of view (`done` hides it) or back in (it is shown
/// first). `home` is its normal place; ignored when a slide is already
/// running for it (that one knows the real home). Main thread.
pub fn start(raw: isize, home: RECT, monitor: RECT, toward_top: bool, round: i32, out: bool, done: fn(isize)) {
    // Reversing mid-way: start from where it is, keep the true home.
    let mut home = home;
    let mut from = if out { 0.0 } else { 1.0 };
    if let Ok(mut slides) = SLIDES.lock() {
        if let Some(at) = slides.iter().position(|s| s.raw == raw) {
            let old = slides.remove(at);
            unsafe {
                let _ = KillTimer(None, old.timer);
            }
            home = old.home;
            from = progress(&old);
        }
    }
    if !out {
        place(raw, home, monitor, toward_top, round, from);
        unsafe {
            let _ = ShowWindow(to_hwnd(raw), SW_SHOWNOACTIVATE);
        }
    }
    let timer = unsafe { SetTimer(None, 0, STEP_MS, Some(on_step)) };
    if timer == 0 {
        finish(raw, home, out, done);
        return;
    }
    // Start part-way when reversing, so it doesn't jump.
    let skip = if out { from } else { 1.0 - from };
    let started = Instant::now() - std::time::Duration::from_secs_f64(skip.clamp(0.0, 1.0) * DURATION_MS / 1000.0);
    if let Ok(mut slides) = SLIDES.lock() {
        slides.push(Slide { timer, raw, home, monitor, toward_top, round, out, started, done });
    }
}

/// How far out of view (0 shown, 1 gone).
fn progress(slide: &Slide) -> f64 {
    let t = (slide.started.elapsed().as_secs_f64() * 1000.0 / DURATION_MS).clamp(0.0, 1.0);
    if slide.out {
        t * t * t // speeds up as it leaves
    } else {
        let e = 1.0 - (1.0 - t).powi(3); // settles as it arrives
        1.0 - e
    }
}

/// Put the window `away` (0..1) of the way out, trimmed at the screen edge.
fn place(raw: isize, home: RECT, monitor: RECT, toward_top: bool, round: i32, away: f64) {
    let width = home.right - home.left;
    let height = home.bottom - home.top;
    let gap = if toward_top { home.top - monitor.top } else { monitor.bottom - home.bottom };
    let travel = height + gap.max(0) + 2;
    let d = (away * travel as f64).round() as i32;
    let top = if toward_top { home.top - d } else { home.top + d };
    // The part of the window still on this screen, in window coordinates.
    let (visible_top, visible_bottom) = if toward_top {
        ((monitor.top - top).max(0), height)
    } else {
        (0, (monitor.bottom - top).min(height))
    };
    unsafe {
        let shape = CreateRoundRectRgn(0, 0, width + 1, height + 1, round, round);
        let clip = CreateRectRgn(0, visible_top, width, visible_bottom.max(visible_top));
        let _ = CombineRgn(Some(shape), Some(shape), Some(clip), RGN_AND);
        let _ = DeleteObject(HGDIOBJ(clip.0));
        // The window owns the region from here on.
        let _ = SetWindowRgn(to_hwnd(raw), Some(shape), true);
        let _ = SetWindowPos(to_hwnd(raw), Some(HWND_TOPMOST), home.left, top, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

fn finish(raw: isize, home: RECT, out: bool, done: fn(isize)) {
    if out {
        done(raw);
    }
    unsafe {
        let _ = SetWindowRgn(to_hwnd(raw), None, true);
        let _ = SetWindowPos(to_hwnd(raw), Some(HWND_TOPMOST), home.left, home.top, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

unsafe extern "system" fn on_step(_hwnd: HWND, _msg: u32, id: usize, _time: u32) {
    let step = SLIDES.lock().ok().and_then(|slides| {
        slides.iter().find(|s| s.timer == id).map(|s| {
            let elapsed = s.started.elapsed().as_secs_f64() * 1000.0;
            (s.raw, s.home, s.monitor, s.toward_top, s.round, s.out, s.done, progress(s), elapsed >= DURATION_MS)
        })
    });
    let Some((raw, home, monitor, toward_top, round, out, done, away, over)) = step else {
        unsafe {
            let _ = KillTimer(None, id);
        }
        return;
    };
    if !over {
        place(raw, home, monitor, toward_top, round, away);
        return;
    }
    unsafe {
        let _ = KillTimer(None, id);
    }
    if let Ok(mut slides) = SLIDES.lock() {
        slides.retain(|s| s.timer != id);
    }
    finish(raw, home, out, done);
}

/// Is this window part-way through a slide? (Its rectangle isn't its home.)
pub fn home_of(raw: isize) -> Option<RECT> {
    SLIDES.lock().ok()?.iter().find(|s| s.raw == raw).map(|s| s.home)
}
