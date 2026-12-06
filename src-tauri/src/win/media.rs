//! What's playing right now (any app that reports to Windows' media
//! controls: Spotify, browsers, players), with album art. Event-driven:
//! Windows tells us when the track or play state changes.

use std::sync::{Mutex, OnceLock};

use serde::Serialize;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

use super::encode;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// The app that plays it (its AppUserModelID).
    pub app: String,
    /// Album art as a data URL.
    pub art: Option<String>,
}

type Listener = Box<dyn Fn(Option<&MediaInfo>) + Send + Sync>;

static LISTENER: OnceLock<Listener> = OnceLock::new();
static CURRENT: Mutex<Option<MediaInfo>> = Mutex::new(None);
/// Art is read once per track: (title + artist, art).
static ART_CACHE: Mutex<Option<(String, Option<String>)>> = Mutex::new(None);

pub fn current() -> Option<MediaInfo> {
    CURRENT.lock().ok().and_then(|current| current.clone())
}

fn read_art(properties: &Properties) -> Option<String> {
    let reference = properties.Thumbnail().ok()?;
    let stream = reference.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 4_000_000 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let mime = stream
        .ContentType()
        .map(|c| c.to_string())
        .ok()
        .filter(|c| c.starts_with("image/"))
        .unwrap_or_else(|| "image/png".to_string());
    Some(encode::data_url(&mime, &bytes))
}

fn read(manager: &Manager) -> Option<MediaInfo> {
    let session = manager.GetCurrentSession().ok()?;
    let properties = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let title = properties.Title().ok()?.to_string();
    if title.trim().is_empty() {
        return None;
    }
    let artist = properties.Artist().map(|a| a.to_string()).unwrap_or_default();
    let playing = session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .map(|status| status == Status::Playing)
        .unwrap_or(false);
    let app = session.SourceAppUserModelId().map(|id| id.to_string()).unwrap_or_default();

    let key = format!("{title}\u{1}{artist}");
    let cached = ART_CACHE
        .lock()
        .ok()
        .and_then(|cache| cache.as_ref().filter(|(k, _)| *k == key).map(|(_, art)| art.clone()));
    let art = match cached {
        Some(art) => art,
        None => {
            let art = read_art(&properties);
            if let Ok(mut cache) = ART_CACHE.lock() {
                *cache = Some((key, art.clone()));
            }
            art
        }
    };
    Some(MediaInfo { title, artist, playing, app, art })
}

fn refresh(manager: &Manager) {
    let next = read(manager);
    let changed = match CURRENT.lock() {
        Ok(mut current) => {
            if *current == next {
                false
            } else {
                *current = next.clone();
                true
            }
        }
        Err(_) => false,
    };
    if changed {
        if let Some(listener) = LISTENER.get() {
            listener(next.as_ref());
        }
    }
}

/// Listen to the current session's track and play/pause changes.
fn watch_session(manager: &Manager) {
    let Ok(session) = manager.GetCurrentSession() else { return };
    let on_properties = manager.clone();
    let _ = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
        refresh(&on_properties);
        Ok(())
    }));
    let on_playback = manager.clone();
    let _ = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
        refresh(&on_playback);
        Ok(())
    }));
}

/// Starts watching on a background thread.
pub fn start(listener: Listener) {
    let _ = LISTENER.set(listener);
    std::thread::spawn(|| {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let Ok(request) = Manager::RequestAsync() else { return };
        let Ok(manager) = request.join() else { return };
        watch_session(&manager);
        refresh(&manager);
        let on_switch = manager.clone();
        let _ = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            watch_session(&on_switch);
            refresh(&on_switch);
            Ok(())
        }));
        // Keep the manager (and its event subscriptions) alive.
        loop {
            std::thread::park();
        }
    });
}
