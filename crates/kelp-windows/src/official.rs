//! Spotify's own app as the player, for people without Premium. Spotify lets only
//! Premium accounts stream inside other apps, so here its app does all the playing,
//! with its ads and limits. Kelpline shows what it plays and presses its buttons
//! through the media controls that Windows has for every player.

use std::{
    collections::BTreeMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::volume::{self, Whose};
use kelp_spotify::soloist::protocol::{
    Command, Cover, Decorations, Entity, Event, Identity, Options, PlaybackInfo, PlaybackState,
    Position, Related, RepeatMode, Status, VisualIdentity,
};
use windows::{
    Foundation::TypedEventHandler,
    Media::{
        Control::{
            GlobalSystemMediaTransportControlsSession as Session,
            GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
        },
        MediaPlaybackAutoRepeatMode as Repeat,
    },
    Storage::Streams::DataReader,
    Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNOACTIVATE},
    core::{HSTRING, Result, w},
};

/// What starts the address of a song that is only known by its name.
pub const BY_NAME: &str = "app:";

pub enum Heard {
    Event(Event),
    /// A song's picture as Spotify's app gave it to Windows, and its address.
    Cover(String, Vec<u8>),
}

/// How often commands are looked for. Changes are announced by Windows.
const TURN: Duration = Duration::from_millis(200);
/// How often everything is read again, in case an announcement was missed.
const REFRESH: Duration = Duration::from_secs(4);
/// Pictures larger than this aren't covers.
const MOST_BYTES: u64 = 8 * 1024 * 1024;

/// Whether Spotify's app is on this PC.
pub fn is_installed() -> bool {
    #[cfg(feature = "screen-check")]
    if let Ok(answer) = std::env::var("KELPLINE_CHECK_INSTALLED") {
        return answer == "yes";
    }
    windows_registry::CURRENT_USER
        .open("Software\\Classes\\spotify")
        .or_else(|_| windows_registry::CLASSES_ROOT.open("spotify"))
        .is_ok()
}

/// The names that Windows has for Spotify's app: from its site and from the Store.
fn is_spotify(id: &str) -> bool {
    let id = id.to_lowercase();
    #[cfg(feature = "screen-check")]
    if let Ok(stand_in) = std::env::var("KELPLINE_CHECK_APP") {
        return id == stand_in.to_lowercase();
    }
    id == "spotify.exe" || id.starts_with("spotifyab.spotifymusic")
}

fn find(manager: &Manager) -> Option<Session> {
    let sessions = manager.GetSessions().ok()?;
    sessions.into_iter().find(|s| {
        s.SourceAppUserModelId()
            .is_ok_and(|id| is_spotify(&id.to_string()))
    })
}

/// Tells what Spotify's app does until `cancel` is set or nobody listens any more.
/// This stays on the thread that calls it.
pub fn run(
    commands: Receiver<Command>,
    cancel: &AtomicBool,
    mut tell: impl FnMut(Heard) -> bool,
) -> std::result::Result<(), String> {
    let manager = Manager::RequestAsync()
        .and_then(|m| m.join())
        .map_err(|e| format!("Windows' media controls don't answer: {}", e.message()))?;
    let changed = Arc::new(AtomicBool::new(true));
    let note = changed.clone();
    let _ = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        note.store(true, Ordering::Relaxed);
        Ok(())
    }));

    let mut watched: Option<Watched> = None;
    let mut last: Option<PlaybackState> = None;
    let mut there: Option<bool> = None;
    // The song whose cover was passed on. It often comes a little after the name.
    let mut covered: Option<String> = None;
    let mut read = Instant::now();
    while !cancel.load(Ordering::Relaxed) {
        match commands.recv_timeout(TURN) {
            Ok(command) => {
                let session = watched.as_ref().map(|w| &w.session);
                if let Err(problem) = obey(&command, session) {
                    let event = Event::Error { message: problem };
                    if !tell(Heard::Event(event)) {
                        return Ok(());
                    }
                }
                changed.store(true, Ordering::Relaxed);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
        // The length of a song can come late, and without an announcement.
        let whole = last.as_ref().is_none_or(|s| s.position.is_some());
        let wait = if whole { REFRESH } else { REFRESH / 4 };
        if !changed.swap(false, Ordering::Relaxed) && read.elapsed() < wait {
            continue;
        }
        read = Instant::now();
        let found = find(&manager);
        if found.is_none() {
            watched = None;
        } else if let Some(session) = found {
            let same = watched.as_ref().is_some_and(|w| w.session == session);
            if !same {
                watched = Some(Watched::new(session, &changed));
            }
        }
        if there != Some(watched.is_some()) {
            there = Some(watched.is_some());
            last = None;
            let event = Event::AuthState {
                logged_in: watched.is_some(),
                is_active: watched.is_some(),
                device_name: String::new(),
            };
            if !tell(Heard::Event(event)) {
                return Ok(());
            }
        }
        // While one song makes way for the next, Windows has nothing for a moment.
        let Some(state) = watched.as_ref().and_then(|w| state_of(&w.session).ok()) else {
            continue;
        };
        let song = state.item.as_ref().map(|i| i.uri.clone());
        if let (Some(uri), Some(w)) = (song.filter(|uri| covered.as_ref() != Some(uri)), &watched)
            && let Some(bytes) = cover_of(&w.session)
        {
            covered = Some(uri.clone());
            if !tell(Heard::Cover(uri, bytes)) {
                return Ok(());
            }
        }
        if last.as_ref() == Some(&state) {
            continue;
        }
        last = Some(state.clone());
        if !tell(Heard::Event(Event::PlaybackState(Box::new(state)))) {
            return Ok(());
        }
    }
    Ok(())
}

/// The app's controls, with a note made of each change until this is dropped.
struct Watched {
    session: Session,
    tokens: [Option<i64>; 3],
}

impl Watched {
    fn new(session: Session, changed: &Arc<AtomicBool>) -> Self {
        macro_rules! note {
            ($listen:ident) => {{
                let changed = changed.clone();
                let handler = TypedEventHandler::new(move |_, _| {
                    changed.store(true, Ordering::Relaxed);
                    Ok(())
                });
                session.$listen(&handler).ok()
            }};
        }
        let tokens = [
            note!(MediaPropertiesChanged),
            note!(PlaybackInfoChanged),
            note!(TimelinePropertiesChanged),
        ];
        Self { session, tokens }
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        let [song, playback, timeline] = self.tokens;
        if let Some(token) = song {
            let _ = self.session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = playback {
            let _ = self.session.RemovePlaybackInfoChanged(token);
        }
        if let Some(token) = timeline {
            let _ = self.session.RemoveTimelinePropertiesChanged(token);
        }
    }
}

fn state_of(session: &Session) -> Result<PlaybackState> {
    let song = session.TryGetMediaPropertiesAsync()?.join()?;
    let info = session.GetPlaybackInfo()?;
    let status = match info.PlaybackStatus()? {
        Playback::Playing => Status::Playing,
        Playback::Paused | Playback::Stopped => Status::Paused,
        Playback::Changing | Playback::Opened => Status::Buffering,
        _ => Status::Idle,
    };
    let (title, artist) = (song.Title()?.to_string(), song.Artist()?.to_string());
    let album = song.AlbumTitle()?.to_string();
    let line = session.GetTimelineProperties()?;
    let ms = |ticks: i64| ticks as f64 / 10_000.0;
    let duration = ms(line.EndTime()?.Duration - line.StartTime()?.Duration);
    let position = (duration > 0.0).then_some(Position {
        position_ms: ms(line.Position()?.Duration),
        timestamp_ms: since_1970(line.LastUpdatedTime()?.UniversalTime),
        speed: f64::from(u8::from(status == Status::Playing)),
    });
    let can = info.Controls()?;
    let volume = volume::read(Whose::SpotifysApp);
    let actions = [
        ("play", can.IsPlayEnabled()?),
        ("pause", can.IsPauseEnabled()?),
        ("skip_next", can.IsNextEnabled()?),
        ("skip_prev", can.IsPreviousEnabled()?),
        ("seek", can.IsPlaybackPositionEnabled()? && duration > 0.0),
        ("shuffle", can.IsShuffleEnabled()?),
        ("set_repeat", can.IsRepeatEnabled()?),
        ("set_volume", volume.is_some()),
    ];
    let actions = actions.into_iter().filter(|(_, enabled)| *enabled);
    let repeat = match info.AutoRepeatMode().and_then(|m| m.Value()) {
        Ok(Repeat::Track) => RepeatMode::Track,
        Ok(Repeat::List) => RepeatMode::Context,
        _ => RepeatMode::Off,
    };
    Ok(PlaybackState {
        status,
        audio_quality: None,
        item: (!title.is_empty()).then(|| entity(&title, &artist, &album, duration)),
        context: None,
        position,
        volume,
        is_active: true,
        options: Some(Options {
            shuffle: info
                .IsShuffleActive()
                .and_then(|s| s.Value())
                .unwrap_or(false),
            repeat,
        }),
        available_actions: actions
            .map(|(name, _)| (name.to_owned(), Default::default()))
            .collect::<BTreeMap<_, _>>(),
    })
}

/// Windows counts in tenths of a microsecond since 1601.
fn since_1970(ticks: i64) -> f64 {
    const BETWEEN_MS: f64 = 11_644_473_600_000.0;
    let ms = ticks as f64 / 10_000.0 - BETWEEN_MS;
    if ms > 0.0 {
        return ms;
    }
    // Some players leave it out.
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0.0, |d| d.as_millis() as f64)
}

/// A song that is known only by its name gets an address made from that.
fn entity(title: &str, artist: &str, album: &str, duration_ms: f64) -> Entity {
    let mut hash = DefaultHasher::new();
    (title, artist, album).hash(&mut hash);
    let uri = format!("{BY_NAME}{:016x}", hash.finish());
    let named = |name: &str| Related {
        entity: Entity {
            decorations: Decorations {
                identity: Some(Identity {
                    name: Some(name.to_owned()),
                }),
                ..Decorations::default()
            },
            ..Entity::default()
        },
    };
    Entity {
        decorations: Decorations {
            identity: Some(Identity {
                name: Some(title.to_owned()),
            }),
            visual_identity: Some(VisualIdentity {
                cover: vec![Cover {
                    url: uri.clone(),
                    size: String::new(),
                }],
            }),
            parent: (!album.is_empty()).then(|| Box::new(named(album))),
            creators: (!artist.is_empty())
                .then(|| named(artist))
                .into_iter()
                .collect(),
            playback: Some(PlaybackInfo {
                duration_ms: (duration_ms > 0.0).then_some(duration_ms),
                content_ratings: Vec::new(),
            }),
        },
        uri,
        entity_type: "track".to_owned(),
    }
}

fn cover_of(session: &Session) -> Option<Vec<u8>> {
    let read = || -> Result<Vec<u8>> {
        let song = session.TryGetMediaPropertiesAsync()?.join()?;
        let stream = song.Thumbnail()?.OpenReadAsync()?.join()?;
        let size = stream.Size()?;
        if size > MOST_BYTES {
            return Ok(Vec::new());
        }
        let reader = DataReader::CreateDataReader(&stream)?;
        let loaded = reader.LoadAsync(size as u32)?.join()?;
        let mut bytes = vec![0; loaded as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(bytes)
    };
    read().ok().filter(|bytes| !bytes.is_empty())
}

/// Presses the button that belongs to a command. The queue and choosing what comes
/// next belong to Premium, so those only say so.
fn obey(command: &Command, session: Option<&Session>) -> std::result::Result<(), String> {
    if let Command::Play { uri: Some(uri) } = command {
        return open(uri);
    }
    let asked = match command {
        Command::AddToQueue { .. } => {
            return Err("Adding to the queue from outside its app needs Premium.".into());
        }
        Command::SetVolume { volume } => {
            volume::set(Whose::SpotifysApp, volume.percent());
            return Ok(());
        }
        Command::GetAuthState
        | Command::GetState
        | Command::GetQueue { .. }
        | Command::Activate
        | Command::Deactivate
        // Choosing one kind of repeat always comes with switching off the other.
        | Command::SetRepeatContext { enabled: false } => return Ok(()),
        _ => session.ok_or("Spotify's app isn't open.")?,
    };
    let done = match command {
        Command::Play { .. } => asked.TryPlayAsync(),
        Command::Pause => asked.TryPauseAsync(),
        Command::SkipNext => asked.TrySkipNextAsync(),
        Command::SkipPrev => asked.TrySkipPreviousAsync(),
        Command::Seek { position_ms } => {
            asked.TryChangePlaybackPositionAsync(*position_ms as i64 * 10_000)
        }
        Command::SetShuffle { enabled } => asked.TryChangeShuffleActiveAsync(*enabled),
        Command::SetRepeatTrack { enabled } => asked.TryChangeAutoRepeatModeAsync(match enabled {
            true => Repeat::Track,
            false => Repeat::None,
        }),
        Command::SetRepeatContext { .. } => asked.TryChangeAutoRepeatModeAsync(Repeat::List),
        _ => return Ok(()),
    };
    match done.and_then(|d| d.join()) {
        Ok(true) => Ok(()),
        // Free accounts have a limit on skipping, among others.
        Ok(false) => Err("Spotify's app didn't allow that.".into()),
        Err(e) => Err(format!("Spotify's app didn't answer: {}", e.message())),
    }
}

/// Opens a song, album or playlist in Spotify's app, or only the app.
pub fn open(uri: &str) -> std::result::Result<(), String> {
    // Only ever Spotify's own addresses, never a file or a website.
    let plain = |c: char| c.is_ascii_alphanumeric() || c == ':';
    if !uri.starts_with("spotify:") || !uri.chars().all(plain) {
        return Err("That can't be opened in Spotify's app.".into());
    }
    #[cfg(feature = "screen-check")]
    if let Ok(log) = std::env::var("KELPLINE_CHECK_OPENED") {
        let old = std::fs::read_to_string(&log).unwrap_or_default();
        return std::fs::write(log, format!("{old}{uri}\n")).map_err(|e| e.to_string());
    }
    // SAFETY: every text ends with a zero and outlives the call.
    let answer = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(uri),
            None,
            None,
            SW_SHOWNOACTIVATE,
        )
    };
    // Anything up to 32 is an error code.
    match answer.0 as usize {
        0..=32 => Err("Spotify's app isn't on this PC.".into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_spotifys_own_app_is_followed() {
        assert!(is_spotify("Spotify.exe"));
        assert!(is_spotify("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        for other in ["kelpline.exe", "chrome.exe", "NotSpotify.exe", ""] {
            assert!(!is_spotify(other), "{other}");
        }
    }

    #[test]
    fn only_spotify_addresses_are_opened() {
        for bad in [
            "C:\\Windows\\notepad.exe",
            "https://example.com",
            "spotify:track:a\" & calc",
        ] {
            assert!(open(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_song_keeps_its_address_and_two_songs_never_share_one() {
        let song = |title: &str| entity(title, "Someone", "", 1000.0);
        assert_eq!(song("A").uri, song("A").uri);
        assert_ne!(song("A").uri, song("B").uri);
        assert_eq!(song("A").name(), Some("A"));
        assert_eq!(song("A").creators().next().unwrap().name(), Some("Someone"));
    }

    #[test]
    fn windows_time_becomes_the_usual_one() {
        assert_eq!(since_1970(116_444_736_010_000_000), 1000.0);
        assert!(since_1970(0) > 1.7e12);
    }

    #[test]
    fn what_needs_premium_says_so() {
        let command = Command::AddToQueue {
            uri: "spotify:track:a".into(),
        };
        assert!(obey(&command, None).unwrap_err().contains("Premium"));
        assert!(
            obey(&Command::Pause, None)
                .unwrap_err()
                .contains("isn't open")
        );
        assert!(obey(&Command::GetState, None).is_ok());
    }
}
