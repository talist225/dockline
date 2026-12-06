//! How much of your AI plans you have used (Claude Code, Codex), like
//! Muelle's usage island (MIT, github.com/crafter-station/Muelle).
//!
//! Read-only: we read the sign-in each tool already saved on this PC and
//! ask its own usage endpoint. We never refresh, rewrite or log a token,
//! a response body or an account. A token that expired comes back the next
//! time you use the tool itself.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;

use crate::config::{self, Config};

/// Plans move slowly; Muelle asks every 5 minutes too.
const REFRESH_EVERY: Duration = Duration::from_secs(5 * 60);
/// A "refresh" click never asks more often than this.
const MIN_GAP: Duration = Duration::from_secs(20);
/// How often the worker looks at the settings between refreshes.
const TICK: Duration = Duration::from_secs(30);
const MAX_JSON_BYTES: usize = 1024 * 1024;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Loading,
    Ready,
    /// No sign-in on this PC, or it expired.
    SignIn,
    /// Offline, blocked, or the plan has no quota to show.
    Unavailable,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
    /// Length of the window: 300 = 5 hours, 10080 = a week.
    pub minutes: i64,
    pub used_percent: u8,
    /// When it starts over: RFC 3339 text (Claude) or Unix seconds (Codex).
    pub resets_at: Option<String>,
    pub resets_at_unix: Option<i64>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUsage {
    pub id: String,
    pub state: State,
    pub windows: Vec<UsageWindow>,
    /// Unix milliseconds of the last good reading.
    pub fetched_at: Option<u64>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub providers: Vec<ProviderUsage>,
}

static SNAPSHOT: Mutex<Snapshot> = Mutex::new(Snapshot { providers: Vec::new() });
static WAKE: OnceLock<Mutex<Sender<()>>> = OnceLock::new();

pub fn current() -> Snapshot {
    SNAPSHOT.lock().map(|s| s.clone()).unwrap_or_default()
}

/// Ask for fresh numbers now (the panel's refresh button, or new settings).
pub fn refresh() {
    if let Some(sender) = WAKE.get().and_then(|s| s.lock().ok()) {
        let _ = sender.send(());
    }
}

fn wanted(cfg: &Config) -> Vec<String> {
    if !cfg.top_bar.enabled {
        return Vec::new();
    }
    cfg.ai_usage.providers.iter().filter(|p| config::AI_PROVIDERS.contains(&p.as_str())).cloned().collect()
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Start the worker. `publish` gets every new snapshot.
pub fn start(publish: Box<dyn Fn(Snapshot) + Send>) {
    let (sender, receiver) = mpsc::channel();
    if WAKE.set(Mutex::new(sender)).is_err() {
        return;
    }
    std::thread::spawn(move || run(receiver, publish));
}

fn run(wake: Receiver<()>, publish: Box<dyn Fn(Snapshot) + Send>) {
    let mut last: Option<(Instant, Vec<String>)> = None;
    let mut asked = false;
    loop {
        let providers = wanted(&config::current());
        let due = match &last {
            None => true,
            Some((at, list)) => {
                *list != providers || at.elapsed() >= REFRESH_EVERY || (asked && at.elapsed() >= MIN_GAP)
            }
        };
        if due {
            if providers.is_empty() {
                set_and_publish(Snapshot::default(), &*publish);
            } else {
                // Show "loading" for plans we have no reading of yet.
                let previous = current();
                let loading = Snapshot {
                    providers: providers
                        .iter()
                        .map(|id| {
                            previous.providers.iter().find(|p| &p.id == id).cloned().unwrap_or(ProviderUsage {
                                id: id.clone(),
                                state: State::Loading,
                                windows: Vec::new(),
                                fetched_at: None,
                            })
                        })
                        .collect(),
                };
                set_and_publish(loading, &*publish);
                let fresh = Snapshot {
                    providers: providers
                        .iter()
                        .map(|id| {
                            let reading = fetch(id);
                            // Keep the last good numbers through a short outage.
                            match previous.providers.iter().find(|p| &p.id == id) {
                                Some(old) if reading.state == State::Unavailable && old.state == State::Ready => old.clone(),
                                _ => reading,
                            }
                        })
                        .collect(),
                };
                set_and_publish(fresh, &*publish);
            }
            last = Some((Instant::now(), providers));
            asked = false;
        }
        match wake.recv_timeout(TICK) {
            Ok(()) => asked = true,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn set_and_publish(next: Snapshot, publish: &dyn Fn(Snapshot)) {
    let changed = SNAPSHOT
        .lock()
        .map(|mut s| {
            if *s == next {
                false
            } else {
                *s = next.clone();
                true
            }
        })
        .unwrap_or(false);
    if changed {
        publish(next);
    }
}

fn fetch(id: &str) -> ProviderUsage {
    let (state, windows) = match id {
        "claude" => fetch_claude(),
        "codex" => fetch_codex(),
        _ => (State::Unavailable, Vec::new()),
    };
    let fetched_at = (state == State::Ready).then(now_ms);
    ProviderUsage { id: id.to_string(), state, windows, fetched_at }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn read_json(path: PathBuf) -> Result<Value, State> {
    let bytes = std::fs::read(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { State::SignIn } else { State::Unavailable }
    })?;
    if bytes.len() > MAX_JSON_BYTES {
        return Err(State::Unavailable);
    }
    serde_json::from_slice(&bytes).map_err(|_| State::Unavailable)
}

fn status_state(status: u16) -> State {
    if status == 401 { State::SignIn } else { State::Unavailable }
}

fn fetch_claude() -> (State, Vec<UsageWindow>) {
    let root = std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".claude")));
    let Some(root) = root else { return (State::SignIn, Vec::new()) };
    let credentials = match read_json(root.join(".credentials.json")) {
        Ok(value) => value,
        Err(state) => return (state, Vec::new()),
    };
    let Some(token) = credentials.pointer("/claudeAiOauth/accessToken").and_then(Value::as_str).filter(|t| !t.is_empty())
    else {
        return (State::SignIn, Vec::new());
    };
    let headers = format!("Authorization: Bearer {token}\r\nanthropic-beta: oauth-2025-04-20\r\nAccept: application/json\r\n");
    match http::get("api.anthropic.com", "/api/oauth/usage", &headers) {
        Ok((200, body)) => match serde_json::from_slice::<Value>(&body) {
            Ok(value) => {
                let windows = parse_claude(&value);
                if windows.is_empty() { (State::Unavailable, windows) } else { (State::Ready, windows) }
            }
            Err(_) => (State::Unavailable, Vec::new()),
        },
        Ok((status, _)) => (status_state(status), Vec::new()),
        Err(()) => (State::Unavailable, Vec::new()),
    }
}

fn fetch_codex() -> (State, Vec<UsageWindow>) {
    let root = std::env::var_os("CODEX_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".codex")));
    let Some(root) = root else { return (State::SignIn, Vec::new()) };
    let credentials = match read_json(root.join("auth.json")) {
        Ok(value) => value,
        Err(state) => return (state, Vec::new()),
    };
    let Some(token) = credentials.pointer("/tokens/access_token").and_then(Value::as_str).filter(|t| !t.is_empty())
    else {
        return (State::SignIn, Vec::new());
    };
    let mut headers = format!("Authorization: Bearer {token}\r\nAccept: application/json\r\n");
    if let Some(account) = credentials.pointer("/tokens/account_id").and_then(Value::as_str).filter(|a| !a.is_empty()) {
        // Header values never carry line breaks.
        if !account.contains(['\r', '\n']) {
            headers.push_str(&format!("ChatGPT-Account-ID: {account}\r\n"));
        }
    }
    match http::get("chatgpt.com", "/backend-api/wham/usage", &headers) {
        Ok((200, body)) => match serde_json::from_slice::<Value>(&body) {
            Ok(value) => {
                let windows = parse_codex(&value);
                if windows.is_empty() { (State::Unavailable, windows) } else { (State::Ready, windows) }
            }
            Err(_) => (State::Unavailable, Vec::new()),
        },
        Ok((403, _)) => (State::SignIn, Vec::new()),
        Ok((status, _)) => (status_state(status), Vec::new()),
        Err(()) => (State::Unavailable, Vec::new()),
    }
}

fn percent(value: &Value) -> Option<u8> {
    let number = value.as_f64()?;
    (number.is_finite() && (0.0..=100.0).contains(&number)).then(|| number.round() as u8)
}

pub(crate) fn parse_claude(value: &Value) -> Vec<UsageWindow> {
    [("five_hour", 300), ("seven_day", 10_080)]
        .into_iter()
        .filter_map(|(key, minutes)| {
            let entry = value.get(key)?;
            let used_percent = percent(entry.get("utilization")?)?;
            let resets_at = entry.get("resets_at").and_then(Value::as_str).map(str::to_string);
            Some(UsageWindow { minutes, used_percent, resets_at, resets_at_unix: None })
        })
        .collect()
}

pub(crate) fn parse_codex(value: &Value) -> Vec<UsageWindow> {
    ["primary_window", "secondary_window"]
        .into_iter()
        .filter_map(|key| {
            let entry = value.get("rate_limit")?.get(key)?;
            let used_percent = percent(entry.get("used_percent")?)?;
            let minutes = entry.get("limit_window_seconds")?.as_i64()? / 60;
            let resets_at_unix = entry.get("reset_at").and_then(Value::as_i64);
            Some(UsageWindow { minutes, used_percent, resets_at: None, resets_at_unix })
        })
        .collect()
}

/// A plain HTTPS GET through WinHTTP: the system's proxy and certificates,
/// no extra library.
mod http {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Networking::WinHttp::{
        WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
        INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
        WINHTTP_ADDREQ_FLAG_REPLACE, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    };

    /// Closes a WinHTTP handle when dropped.
    struct Handle(*mut core::ffi::c_void);

    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// (status code, body). The body stops at 1 MB.
    pub fn get(host: &str, path: &str, headers: &str) -> Result<(u16, Vec<u8>), ()> {
        let host = wide(host);
        let path = wide(path);
        let headers: Vec<u16> = headers.encode_utf16().collect();
        unsafe {
            let session = Handle(WinHttpOpen(w!("Dockline"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
            if session.0.is_null() {
                return Err(());
            }
            let _ = WinHttpSetTimeouts(session.0, 6000, 6000, 6000, 8000);
            let connection = Handle(WinHttpConnect(session.0, PCWSTR(host.as_ptr()), INTERNET_DEFAULT_HTTPS_PORT, 0));
            if connection.0.is_null() {
                return Err(());
            }
            let request = Handle(WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                PCWSTR(path.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            ));
            if request.0.is_null() {
                return Err(());
            }
            WinHttpAddRequestHeaders(request.0, &headers, WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE)
                .map_err(|_| ())?;
            WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|_| ())?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|_| ())?;

            let mut status = 0u32;
            let mut size = std::mem::size_of::<u32>() as u32;
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut status as *mut u32 as *mut core::ffi::c_void),
                &mut size,
                std::ptr::null_mut(),
            )
            .map_err(|_| ())?;

            let mut body = Vec::new();
            let mut chunk = vec![0u8; 16 * 1024];
            loop {
                let mut read = 0u32;
                WinHttpReadData(request.0, chunk.as_mut_ptr() as *mut core::ffi::c_void, chunk.len() as u32, &mut read)
                    .map_err(|_| ())?;
                if read == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..read as usize]);
                if body.len() > super::MAX_JSON_BYTES {
                    return Err(());
                }
            }
            Ok((status as u16, body))
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn reads_claude_windows() {
        let value = json!({
            "five_hour": { "utilization": 49.0, "resets_at": "2026-11-15T17:10:00+00:00" },
            "seven_day": { "utilization": 35.4, "resets_at": null },
            "seven_day_opus": null
        });
        let windows = super::parse_claude(&value);
        assert_eq!(windows.len(), 2);
        assert_eq!((windows[0].minutes, windows[0].used_percent), (300, 49));
        assert_eq!(windows[0].resets_at.as_deref(), Some("2026-11-15T17:10:00+00:00"));
        assert_eq!((windows[1].minutes, windows[1].used_percent), (10_080, 35));
        assert_eq!(windows[1].resets_at, None);
    }

    #[test]
    fn reads_codex_windows() {
        let value = json!({ "rate_limit": {
            "primary_window": { "used_percent": 87, "limit_window_seconds": 18000, "reset_at": 1763225760 },
            "secondary_window": { "used_percent": 14, "limit_window_seconds": 604800, "reset_at": 1763801820 }
        }});
        let windows = super::parse_codex(&value);
        assert_eq!(windows.len(), 2);
        assert_eq!((windows[0].minutes, windows[0].used_percent, windows[0].resets_at_unix), (300, 87, Some(1763225760)));
        assert_eq!((windows[1].minutes, windows[1].used_percent), (10_080, 14));
    }

    #[test]
    fn ignores_values_out_of_range() {
        let value = json!({ "five_hour": { "utilization": 140.0 }, "seven_day": { "utilization": "x" } });
        assert!(super::parse_claude(&value).is_empty());
    }
}
