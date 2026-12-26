//! What the player last reported. Nothing here is guessed from button presses.

use std::time::{SystemTime, UNIX_EPOCH};

use kelp_spotify::soloist::protocol::{
    Entity, Event, PlaybackState, Position, QualityTier, QueueEntry, RepeatMode, Status,
};

#[derive(Default)]
pub struct NowPlaying {
    state: Option<PlaybackState>,
    pub upcoming: Vec<QueueEntry>,
    pub logged_in: bool,
    /// The player's latest refusal, cleared by the next state change.
    pub problem: Option<String>,
}

pub fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_millis() as f64)
}

impl NowPlaying {
    pub fn apply(&mut self, event: Event) {
        match event {
            Event::AuthState { logged_in, .. } => {
                self.logged_in = logged_in;
                if !logged_in {
                    self.state = None;
                    self.upcoming.clear();
                }
            }
            Event::PlaybackState(state) => {
                self.logged_in = true;
                self.problem = None;
                self.state = Some(*state);
            }
            Event::QueueChanged { upcoming, .. } => self.upcoming = upcoming,
            Event::Error { message } => self.problem = Some(message),
            other => {
                // Partial updates only make sense on top of a full state.
                let Some(state) = &mut self.state else { return };
                match other {
                    Event::TrackChanged { item } => {
                        // The old anchor belongs to the previous track.
                        if state.item.as_ref().map(|i| &i.uri) != Some(&item.uri) {
                            state.position = None;
                        }
                        state.item = Some(item);
                    }
                    Event::PlaybackChanged { status } => state.status = status,
                    Event::VolumeChanged { volume } => state.volume = Some(volume),
                    Event::DeviceChanged { is_active, .. } => state.is_active = is_active,
                    Event::ContextChanged { context } => state.context = Some(context),
                    Event::OptionsChanged { options } => state.options = Some(options),
                    Event::PositionSync { position } => state.position = Some(position),
                    _ => {}
                }
            }
        }
    }

    pub fn item(&self) -> Option<&Entity> {
        self.state.as_ref()?.item.as_ref().filter(|i| !i.is_empty())
    }

    /// Puts what is known about the song in place of the little that was reported,
    /// without touching where it is.
    pub fn identify(&mut self, song: Entity) {
        if let Some(state) = &mut self.state {
            state.item = Some(song);
        }
    }

    /// How good the sound is right now, as Soloist reports it.
    pub fn quality(&self) -> Option<String> {
        let quality = self.state.as_ref()?.audio_quality.as_ref()?;
        Some(match (quality.tier, quality.source_bit_depth) {
            (QualityTier::Lossless, Some(bits)) => format!("Lossless, {bits}-bit"),
            (QualityTier::Lossless, None) => "Lossless".to_owned(),
            (QualityTier::VeryHigh, _) => "Very high".to_owned(),
            (QualityTier::High, _) => "High".to_owned(),
            (QualityTier::Normal, _) => "Normal".to_owned(),
            (QualityTier::Low, _) => "Low".to_owned(),
            (QualityTier::Unknown, _) => return None,
        })
    }

    /// The playlist, album or artist that the song is played from.
    pub fn context(&self) -> Option<&str> {
        let context = self.state.as_ref()?.context.as_ref()?;
        (!context.is_empty()).then_some(context.uri.as_str())
    }

    pub fn is_playing(&self) -> bool {
        self.state
            .as_ref()
            .is_some_and(|s| s.status == Status::Playing)
    }

    pub fn allows(&self, action: &str) -> bool {
        self.state.as_ref().is_some_and(|s| s.allows(action))
    }

    pub fn volume(&self) -> Option<u8> {
        let volume = self.state.as_ref()?.volume?;
        Some(volume.round().clamp(0.0, 100.0) as u8)
    }

    pub fn shuffle(&self) -> bool {
        self.options().is_some_and(|(shuffle, _)| shuffle)
    }

    pub fn repeat(&self) -> RepeatMode {
        self.options().map_or(RepeatMode::Off, |(_, repeat)| repeat)
    }

    fn options(&self) -> Option<(bool, RepeatMode)> {
        let options = self.state.as_ref()?.options.as_ref()?;
        Some((options.shuffle, options.repeat))
    }

    /// Position and length in milliseconds, when the player has reported both.
    pub fn progress(&self, now_ms: f64) -> Option<(f64, f64)> {
        let duration = self.item()?.duration_ms().filter(|d| *d > 0.0)?;
        let position: Position = self.state.as_ref()?.position?;
        Some((position.at(now_ms, Some(duration)), duration))
    }
}

/// `3:07`, or `1:02:09` for anything an hour or longer.
pub fn clock(ms: f64) -> String {
    let seconds = (ms.max(0.0) / 1000.0) as u64;
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(json: &str) -> Event {
        Event::from_frame(json).unwrap()
    }

    fn playing() -> NowPlaying {
        let mut now = NowPlaying::default();
        now.apply(event(
            r#"{"type":"playback_state","status":"playing","volume":39.6,
                "item":{"uri":"a","decorations":{"playback":{"duration_ms":10000}}},
                "position":{"position_ms":1000,"timestamp_ms":0,"speed":1.0},
                "available_actions":{"pause":{}}}"#,
        ));
        now
    }

    #[test]
    fn partial_updates_wait_for_a_full_state() {
        let mut now = NowPlaying::default();
        now.apply(event(r#"{"type":"playback_changed","status":"playing"}"#));
        assert!(!now.is_playing());
        assert!(playing().is_playing());
    }

    #[test]
    fn progress_follows_the_reported_position() {
        let now = playing();
        assert_eq!(now.progress(2_000.0), Some((3_000.0, 10_000.0)));
        assert_eq!(now.volume(), Some(40));
        assert!(now.allows("pause") && !now.allows("seek"));
    }

    #[test]
    fn the_quality_is_named_only_when_it_is_known() {
        let mut now = playing();
        assert_eq!(now.quality(), None);
        now.apply(event(
            r#"{"type":"playback_state","status":"playing",
                "audio_quality":{"tier":"lossless","source_bit_depth":24}}"#,
        ));
        assert_eq!(now.quality().as_deref(), Some("Lossless, 24-bit"));
    }

    #[test]
    fn a_new_track_does_not_inherit_the_old_position() {
        let mut now = playing();
        now.apply(event(
            r#"{"type":"track_changed","item":{"uri":"b","decorations":{"playback":{"duration_ms":5000}}}}"#,
        ));
        assert_eq!(now.progress(2_000.0), None);
    }

    #[test]
    fn signing_out_clears_the_track() {
        let mut now = playing();
        now.apply(event(r#"{"type":"auth_state","logged_in":false}"#));
        assert!(now.item().is_none() && !now.is_playing());
    }

    #[test]
    fn clock_reads_naturally() {
        assert_eq!(clock(187_900.0), "3:07");
        assert_eq!(clock(3_729_000.0), "1:02:09");
        assert_eq!(clock(-5.0), "0:00");
    }
}
