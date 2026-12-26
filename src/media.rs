//! Shows the song in Windows' own playback controls and hears the media keys.

use std::{ffi::c_void, time::Duration};

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};

use crate::player::{NowPlaying, now_ms};

pub struct Media {
    controls: MediaControls,
    /// What Windows was last told, so it only hears about changes.
    song: Option<String>,
    state: Option<(bool, Option<u64>)>,
}

impl Media {
    /// `None` when Windows doesn't offer the controls. Playing works without.
    pub fn new(
        window: &Window,
        heard: impl Fn(MediaControlEvent) + Send + 'static,
    ) -> Option<Self> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return None;
        };
        let mut controls = MediaControls::new(PlatformConfig {
            display_name: "Kelpline",
            dbus_name: "kelpline",
            hwnd: Some(handle.hwnd.get() as *mut c_void),
        })
        .ok()?;
        controls.attach(heard).ok()?;
        Some(Self {
            controls,
            song: None,
            state: None,
        })
    }

    pub fn show(&mut self, now: &NowPlaying, cover: Option<&str>) {
        let song = now.item().map(|i| i.uri.clone());
        if song != self.song {
            let creators: Vec<&str> = now
                .item()
                .into_iter()
                .flat_map(|i| i.creators())
                .filter_map(|c| c.name())
                .collect();
            let artist = creators.join(", ");
            let album = now
                .item()
                .and_then(|i| i.decorations.parent.as_ref()?.entity.name());
            let told = self.controls.set_metadata(MediaMetadata {
                title: now.item().and_then(|i| i.name()),
                artist: Some(&artist),
                album,
                cover_url: cover,
                duration: now
                    .item()
                    .and_then(|i| i.duration_ms())
                    .map(|ms| Duration::from_millis(ms as u64)),
            });
            if told.is_ok() {
                self.song = song;
            }
        }
        // Where the song would have started, which only moves after a seek.
        let at = now.progress(now_ms()).map(|(at, _)| at as u64);
        let began = at.map(|at| (now_ms() as u64).saturating_sub(at) / 1500);
        let state = (now.is_playing(), began);
        let still = !state.0 && self.state.is_some_and(|s| !s.0);
        if self.state == Some(state) || (still && now.item().is_none()) {
            return;
        }
        let progress = at.map(|at| MediaPosition(Duration::from_millis(at)));
        let playback = match (now.item().is_some(), state.0) {
            (false, _) => MediaPlayback::Stopped,
            (true, true) => MediaPlayback::Playing { progress },
            (true, false) => MediaPlayback::Paused { progress },
        };
        if self.controls.set_playback(playback).is_ok() {
            self.state = Some(state);
        }
    }
}
