//! What the play controls, the keys and the media keys do.

use std::time::{Duration, Instant};

use gpui::{Context, SharedString, prelude::*};
use kelp_files::tone::Tone;
use kelp_sound::{Booster, Shaping, decibels};
use kelp_spotify::{
    api::{ApiError, Start, Track, id_in},
    soloist::{
        client::Voice,
        protocol::{Command, Entity, Event, RepeatMode, Volume},
        quality::Quality as Asked,
    },
};
use kelp_windows::official::BY_NAME;
use souvlaki::{MediaControlEvent, SeekDirection};

use super::{Account, Link, Shell, view::title_of};
use crate::{
    player::now_ms,
    settings::{Blocked, Last, Loudness, Quality, Sound, jot},
};

/// Gives up on a list in which nothing may be played.
const MOST_SKIPS: u32 = 25;
const SEEK_STEP: Duration = Duration::from_secs(10);

/// When the music should stop by itself.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Sleep {
    At(Instant),
    /// When this song has ended.
    After(String),
}

/// The options Soloist has to be started with.
pub(super) fn voice_of(sound: &Sound) -> Voice {
    Voice {
        loudness: Some(match sound.loudness {
            Loudness::Normal => "normal",
            Loudness::Quiet => "quiet",
            Loudness::Loud => "loud",
            Loudness::Off => "off",
        }),
        output: sound.output.as_ref().map(|o| o.id.clone()),
        exclusive: sound.exclusive,
        quality: sound.quality.map(|quality| match quality {
            Quality::Spotifys => Asked::Spotifys,
            Quality::High => Asked::High,
            Quality::VeryHigh => Asked::VeryHigh,
            Quality::Lossless => Asked::Lossless,
        }),
        // It changes all the time, and is no reason to start Soloist again.
        volume: None,
    }
}

/// Equalizer APO's folder, if there is one. Checks bring a folder of their own, and
/// never change the sound of the PC they run on.
fn find_booster() -> Option<Booster> {
    if cfg!(feature = "screen-check") {
        let folder = std::env::var("KELPLINE_CHECK_BOOST").ok()?;
        return Booster::at(std::path::Path::new(&folder));
    }
    Booster::find()
}

/// Why this song should be passed over, if the user asked for that.
fn reason_to_skip(item: &Entity, blocked: &[Blocked], skip_explicit: bool) -> Option<String> {
    let name = item.name().unwrap_or("a song");
    let uris = item.creators().map(|c| &c.uri).chain([&item.uri]);
    let listed = uris
        .into_iter()
        .any(|u| blocked.iter().any(|b| b.uri == *u));
    if listed {
        return Some(format!("Skipped {name}, which you blocked."));
    }
    let ratings = item
        .decorations
        .playback
        .iter()
        .flat_map(|p| &p.content_ratings);
    let explicit = ratings.into_iter().any(|r| r == "explicit");
    (skip_explicit && explicit).then(|| format!("Skipped {name}, which is explicit."))
}

/// How often a change of the sound is tried before the user hears about it.
const SHAPE_TRIES: u32 = 8;

impl Shell {
    pub(super) fn toggle_play(&mut self, cx: &mut Context<Self>) {
        if self.now.is_playing() {
            self.tell(Command::Pause);
        } else if self.now.item().is_some() {
            self.tell(Command::Play { uri: None });
        } else {
            self.play_last(cx);
        }
    }

    /// Picks up what was playing when Kelpline was last used.
    pub(super) fn play_last(&mut self, cx: &mut Context<Self>) {
        let Some(last) = self.settings.last.clone() else {
            return;
        };
        if kelp_files::is_song(&last.track) {
            let context = last.context.as_deref();
            return self.play_file(&last.track, context, last.position_ms, cx);
        }
        if matches!(self.account, Account::Restoring) {
            // Pressed before the sign-in was back. It plays as soon as that is.
            self.resume = Some(last);
            return self.announce("Just a moment, then it plays.", cx);
        }
        self.start_from(Self::start_of(&last), last.position_ms, false, cx);
    }

    fn start_of(last: &Last) -> Start {
        // Spotify only takes a starting song for albums and playlists.
        let list = last
            .context
            .as_ref()
            .filter(|c| id_in(c, "album").or(id_in(c, "playlist")).is_some());
        match list {
            Some(context) => Start::In {
                context: context.clone(),
                track: last.track.clone(),
            },
            None => Start::List(vec![last.track.clone()]),
        }
    }

    /// The song, list and position of this moment.
    fn moment(&self) -> Option<Last> {
        let item = self.now.item()?;
        Some(Last {
            context: self.now.context().map(str::to_owned),
            track: item.uri.clone(),
            name: item.name().unwrap_or_default().to_owned(),
            position_ms: self.now.progress(now_ms()).map_or(0, |(at, _)| at as u64),
        })
    }

    pub(super) fn remember_moment(&mut self) {
        // Advertisements and the like have nothing to come back to.
        let real = |uri: &str| id_in(uri, "track").is_some() || kelp_files::is_song(uri);
        if let Some(moment) = self.moment().filter(|m| real(&m.track)) {
            self.settings.last = Some(moment);
        }
    }

    pub(super) fn skip(&mut self, forward: bool) {
        self.tell(if forward {
            Command::SkipNext
        } else {
            Command::SkipPrev
        });
    }

    pub(super) fn seek_by(&mut self, forward: bool, by: Duration) {
        let Some((at, length)) = self.now.progress(now_ms()) else {
            return;
        };
        let by = by.as_millis() as f64;
        let to = if forward { at + by } else { at - by };
        self.tell(Command::Seek {
            position_ms: to.clamp(0.0, length) as u64,
        });
    }

    pub(super) fn seek_step(&mut self, forward: bool) {
        self.seek_by(forward, SEEK_STEP);
    }

    pub(super) fn toggle_shuffle(&mut self) {
        self.tell(Command::SetShuffle {
            enabled: !self.now.shuffle(),
        });
    }

    pub(super) fn next_repeat(&mut self) {
        let next = match self.now.repeat() {
            RepeatMode::Off => RepeatMode::Context,
            RepeatMode::Context => RepeatMode::Track,
            RepeatMode::Track | RepeatMode::Unknown => RepeatMode::Off,
        };
        for command in Command::repeat(next).into_iter().flatten() {
            self.tell(command);
        }
    }

    /// Whether the sound of what is on can be shaped. Kelpline does that itself for
    /// files. Spotify's sound is only within reach of Equalizer APO.
    pub(super) fn can_shape(&self) -> bool {
        self.on_files || self.booster.is_some()
    }

    /// Looks for Equalizer APO. The first time the sound can be shaped, the volume line
    /// gets room past 100%, but nothing gets louder until the user moves it.
    pub(super) fn look_for_booster(&mut self) {
        self.booster = find_booster();
        let can_shape = self.can_shape();
        let sound = &mut self.settings.sound;
        if can_shape && !sound.offered {
            sound.offered = true;
            sound.most = sound.most.max(200);
        }
    }

    /// How far the volume can go on this PC.
    pub(super) fn most(&self) -> u16 {
        match self.can_shape() {
            true => self.settings.sound.most,
            false => 100,
        }
    }

    /// The volume in percent, which is past 100 while the sound is boosted.
    pub(super) fn level(&self) -> Option<u16> {
        let volume = u16::from(self.now.volume()?);
        let boost = self.settings.sound.boost.min(self.most());
        Some(if volume == 100 { boost } else { volume })
    }

    pub(super) fn set_level(&mut self, level: u16, cx: &mut Context<Self>) {
        let level = level.min(self.most());
        self.muted = None;
        let volume = Volume::new(level.min(100) as u8);
        if self.now.volume() != Some(volume.percent()) {
            self.tell(Command::SetVolume { volume });
        }
        let boost = level.max(100);
        if self.settings.sound.boost != boost {
            self.settings.sound.boost = boost;
            self.shape_sound(cx);
            self.save_soon(cx);
            cx.notify();
        }
    }

    /// Keeps the volume for the next start. Silence is what muting looks like, and
    /// nobody wants to begin with that.
    pub(super) fn remember_volume(&mut self, cx: &mut Context<Self>) {
        let volume = self.now.volume().filter(|v| *v > 0);
        if volume.is_some() && volume != self.settings.sound.volume {
            self.settings.sound.volume = volume;
            if volume < Some(100) {
                // Otherwise the old boost would be back at once when the volume is
                // turned up elsewhere, such as on a phone.
                self.settings.sound.boost = 100;
            }
            self.save_soon(cx);
        }
    }

    pub(super) fn change_level(&mut self, louder: bool, cx: &mut Context<Self>) {
        let Some(level) = self.level() else { return };
        let step = self.settings.sound.step;
        let level = if louder {
            level.saturating_add(step)
        } else {
            level.saturating_sub(step)
        };
        self.set_level(level, cx);
    }

    pub(super) fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        match (self.muted.take(), self.level()) {
            (Some(before), _) => self.set_level(before, cx),
            (None, Some(level)) if level > 0 => {
                self.set_level(0, cx);
                self.muted = Some(level);
            }
            _ => {}
        }
    }

    /// Equalizer APO may be installed while Kelpline is open. Nobody should have to start
    /// Kelpline again for that, or find a button.
    pub(super) fn notice_booster(&mut self, cx: &mut Context<Self>) {
        if self.booster.is_none() {
            self.look_for_booster();
            if self.booster.is_some() {
                self.shape_sound(cx);
                cx.notify();
            }
        }
    }

    /// Puts the boost and equaliser in place while music plays, and takes them
    /// away when it doesn't, because they change every program's sound.
    pub(super) fn shape_sound(&mut self, cx: &mut Context<Self>) {
        self.shape_files();
        let Some(booster) = &self.booster else { return };
        let sound = &self.settings.sound;
        let boost = if self.now.volume() == Some(100) {
            sound.boost.min(sound.most)
        } else {
            100
        };
        let here = !self.on_files && self.speakers.elsewhere.is_none();
        let shaping = if self.now.is_playing() && here {
            Shaping {
                decibels: decibels(boost),
                bands: sound.equaliser.then_some(sound.bands),
            }
        } else {
            Shaping::default()
        };
        if self.shaping == Some(shaping) {
            return;
        }
        let result = booster.apply(shaping);
        self.shaping = result.is_ok().then_some(shaping);
        let Err(problem) = result else {
            self.shape_tries = 0;
            return;
        };
        // Equalizer APO may only have been reading its settings just then.
        self.shape_tries += 1;
        if self.shape_tries > SHAPE_TRIES {
            self.shape_tries = 0;
            return self.announce(
                format!("The equaliser and extra volume can't be changed just now: {problem}"),
                cx,
            );
        }
        let wait = Duration::from_millis(150) * self.shape_tries;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| this.shape_sound(cx)).ok();
        })
        .detach();
    }

    /// The same for files, which only Kelpline itself plays.
    pub(super) fn shape_files(&mut self) {
        let sound = &self.settings.sound;
        let full = self.now.volume() == Some(100);
        let boost = sound.boost.min(sound.most);
        self.files.shape(Tone {
            decibels: if full { decibels(boost) } else { 0.0 },
            bands: match sound.equaliser {
                true => sound.bands,
                false => Default::default(),
            },
        });
    }

    /// Never leaves other programs boosted after Kelpline has closed.
    pub(super) fn rest_sound(&mut self) {
        if let Some(booster) = &self.booster {
            for _ in 0..12 {
                if booster.apply(Shaping::default()).is_ok() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        }
    }

    /// Starts Soloist again with the new options, and goes on with the song.
    pub(super) fn adopt_voice(&mut self, cx: &mut Context<Self>) {
        let wanted = voice_of(&self.settings.sound);
        if self.is_borrowed() || self.voice == wanted || !matches!(self.link, Link::On { .. }) {
            return;
        }
        let Some(exe) = self.settings.soloist.clone() else {
            return;
        };
        if self.now.is_playing() {
            self.resume = self.moment();
        }
        self.stop_player();
        self.start_player(exe, cx);
    }

    /// Goes on with the song that a restart of Soloist interrupted.
    pub(super) fn resume_if_ready(&mut self, cx: &mut Context<Self>) {
        let linked = matches!(self.link, Link::On { ready: true, .. }) && self.now.logged_in;
        if linked
            && self.client().is_some()
            && let Some(last) = self.resume.take()
        {
            self.start_from(Self::start_of(&last), last.position_ms, true, cx);
        }
    }

    /// Fills in what is known about a song that Spotify's app only gave the name of.
    pub(super) fn recognise(&self, event: Event) -> Event {
        match (event, &self.known) {
            (Event::PlaybackState(mut state), Some((named, Some(song))))
                if state.item.as_ref().is_some_and(|i| i.uri == *named) =>
            {
                state.item = Some(song.clone());
                Event::PlaybackState(state)
            }
            (event, _) => event,
        }
    }

    /// Looks for the playing song by its name, so that it can be liked and leads to its
    /// album and artist.
    pub(super) fn look_up_song(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self.now.item().filter(|i| i.uri.starts_with(BY_NAME)) else {
            return;
        };
        let asked = self.known.as_ref().is_some_and(|(uri, _)| *uri == item.uri);
        let (Some(client), Some(title)) = (self.client().filter(|_| !asked), item.name()) else {
            return;
        };
        let (named, title) = (item.uri.clone(), title.to_owned());
        let artist = item
            .creators()
            .next()
            .and_then(|a| a.name())
            .unwrap_or_default();
        let artist = artist.to_owned();
        self.known = Some((named.clone(), None));
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move {
                    let songs = client.match_song(&artist, &title).ok()?;
                    songs.into_iter().find(|s| is_that_song(s, &title, &artist))
                })
                .await;
            this.update(cx, |this, cx| {
                let current = this.now.item().is_some_and(|i| i.uri == named);
                let Some(song) = found.filter(|_| current) else {
                    return;
                };
                let uri = song.uri.clone();
                let song = song.to_entity();
                this.known = Some((named, Some(song.clone())));
                this.now.identify(song);
                this.look_up_like(uri, cx);
                this.take_colours(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Runs whenever another song comes up.
    pub(super) fn new_song(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self.now.item().cloned() else {
            self.liked = None;
            return;
        };
        if let Some(target) = &self.jump {
            if *target != item.uri {
                // Only on the way to the song that was pressed.
                return;
            }
            self.jump = None;
        }
        if let Some(Sleep::After(uri)) = &self.sleep
            && *uri != item.uri
        {
            self.fall_asleep(cx);
        }
        let habits = &self.settings.habits;
        match reason_to_skip(&item, &habits.blocked, habits.skip_explicit) {
            Some(why) if self.skips < MOST_SKIPS => {
                self.skips += 1;
                self.tell(Command::SkipNext);
                self.announce(why, cx);
                return;
            }
            Some(_) => {
                self.tell(Command::Pause);
                self.announce("Nothing here may be played, so the music was paused.", cx);
            }
            None => self.skips = 0,
        }
        self.remember_moment();
        self.save_soon(cx);
        self.look_up_like(item.uri, cx);
    }

    fn fall_asleep(&mut self, cx: &mut Context<Self>) {
        self.sleep = None;
        self.tell(Command::Pause);
        self.announce("The sleep timer paused the music.", cx);
    }

    pub(super) fn check_sleep(&mut self, cx: &mut Context<Self>) {
        if matches!(self.sleep, Some(Sleep::At(when)) if Instant::now() >= when) {
            self.fall_asleep(cx);
        }
    }

    pub(super) fn look_up_like(&mut self, uri: String, cx: &mut Context<Self>) {
        self.liked = None;
        let Some(client) = self.client().filter(|_| id_in(&uri, "track").is_some()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let asked = uri.clone();
            let answer = cx
                .background_spawn(async move { client.is_liked(&asked) })
                .await;
            this.update(cx, |this, cx| {
                // The heart stays away when Spotify doesn't say.
                if let Ok(liked) = answer
                    && this.now.item().is_some_and(|i| i.uri == uri)
                {
                    this.liked = Some((uri, liked));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Adds a song to the user's liked songs or removes it. Only ever called for
    /// a click or a key.
    pub(super) fn like(&mut self, uri: String, liked: bool, cx: &mut Context<Self>) {
        let Some(client) = self.client() else { return };
        cx.spawn(async move |this, cx| {
            let asked = uri.clone();
            let answer = cx
                .background_spawn(async move { client.like(&asked, liked) })
                .await;
            this.update(cx, |this, cx| match answer {
                Ok(()) => {
                    if this.now.item().is_some_and(|i| i.uri == uri) {
                        this.liked = Some((uri, liked));
                    }
                    let done = if liked {
                        "Added to your liked songs."
                    } else {
                        "Removed from your liked songs."
                    };
                    this.announce(done, cx);
                }
                Err(e) => this.report(e, cx),
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn toggle_like(&mut self, cx: &mut Context<Self>) {
        if let Some((uri, liked)) = self.liked.clone() {
            self.like(uri, !liked, cx);
        }
    }

    /// Tells the user about a problem. A session that has ended needs a sign-in.
    pub(super) fn report(&mut self, problem: ApiError, cx: &mut Context<Self>) {
        jot(&format!("{problem:?}"));
        match problem {
            ApiError::Unauthorized => self.fail(problem.to_string(), cx),
            _ => self.announce(problem.to_string(), cx),
        }
    }

    pub(super) fn is_blocked(&self, uri: &str) -> bool {
        self.settings.habits.blocked.iter().any(|b| b.uri == uri)
    }

    pub(super) fn unblock(&mut self, uri: &str, name: &str, cx: &mut Context<Self>) {
        self.settings.habits.blocked.retain(|b| b.uri != uri);
        self.save_soon(cx);
        self.announce(format!("{name} is played again."), cx);
    }

    /// Never plays this song or artist again, until it is unblocked in settings.
    pub(super) fn block(&mut self, uri: String, name: String, cx: &mut Context<Self>) {
        let blocked = &mut self.settings.habits.blocked;
        if !blocked.iter().any(|b| b.uri == uri) {
            blocked.push(Blocked {
                uri,
                name: name.clone(),
            });
        }
        self.save_soon(cx);
        self.announce(
            format!("{name} won't be played. Undo this in Settings."),
            cx,
        );
        self.new_song(cx);
    }

    /// Answers the media keys and Windows' own playback controls.
    pub(super) fn media_key(&mut self, event: MediaControlEvent, cx: &mut Context<Self>) {
        if !self.settings.habits.media_keys {
            return;
        }
        match event {
            MediaControlEvent::Play if !self.now.is_playing() => self.toggle_play(cx),
            MediaControlEvent::Pause | MediaControlEvent::Stop => self.tell(Command::Pause),
            MediaControlEvent::Toggle => self.toggle_play(cx),
            MediaControlEvent::Next => self.skip(true),
            MediaControlEvent::Previous => self.skip(false),
            MediaControlEvent::Seek(way) => self.seek_step(way == SeekDirection::Forward),
            MediaControlEvent::SeekBy(way, by) => {
                self.seek_by(way == SeekDirection::Forward, by);
            }
            MediaControlEvent::SetPosition(at) => self.tell(Command::Seek {
                position_ms: at.0.as_millis() as u64,
            }),
            _ => {}
        }
    }

    /// What the play button would pick up, when nothing is loaded.
    pub(super) fn waiting_song(&self) -> Option<SharedString> {
        let connected = matches!(self.account, Account::Connected(_));
        let last = self.settings.last.as_ref().filter(|_| connected)?;
        (self.now.item().is_none() && self.now.logged_in).then(|| last.name.clone().into())
    }

    pub(super) fn now_title(&self) -> Option<SharedString> {
        self.now.item().map(title_of)
    }
}

/// Whether a search found the very song that was named, and not a cover of it.
fn is_that_song(song: &Track, title: &str, artist: &str) -> bool {
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    // Several artists come as one text.
    let by = |name: &str| artist.to_lowercase().contains(&name.to_lowercase());
    same(&song.name, title) && song.artists.iter().any(|a| by(&a.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_is_only_recognised_when_name_and_artist_fit() {
        let mut song = crate::shell::browse::test_song("a", true);
        let artist = "Low Balcony".to_owned();
        song.artists = vec![kelp_spotify::api::Link {
            name: artist.clone(),
            uri: None,
        }];
        let title = song.name.clone();
        assert!(is_that_song(
            &song,
            &title.to_uppercase(),
            &format!("{artist}, Someone")
        ));
        assert!(!is_that_song(&song, &title, "Someone"));
        assert!(!is_that_song(&song, "Another", &artist));
        let entity = song.to_entity();
        assert_eq!(entity.name(), Some(title.as_str()));
        assert_eq!(entity.uri, "a");
        assert_eq!(
            entity.creators().next().unwrap().name(),
            Some("Low Balcony")
        );
    }
    use crate::settings::Output;
    use serde_json::json;

    fn song(explicit: bool) -> Entity {
        let ratings = if explicit { vec!["explicit"] } else { vec![] };
        serde_json::from_value(json!({
            "uri": "spotify:track:a",
            "decorations": {
                "identity": {"name": "Song"},
                "creators": [{"entity": {"uri": "spotify:artist:x"}}],
                "playback": {"content_ratings": ratings}
            }
        }))
        .unwrap()
    }

    fn block(uri: &str) -> Vec<Blocked> {
        vec![Blocked {
            uri: uri.into(),
            name: String::new(),
        }]
    }

    #[test]
    fn blocked_songs_artists_and_explicit_songs_are_passed_over() {
        assert_eq!(reason_to_skip(&song(true), &[], false), None);
        assert_eq!(reason_to_skip(&song(false), &[], true), None);
        assert!(reason_to_skip(&song(true), &[], true).is_some());
        for uri in ["spotify:track:a", "spotify:artist:x"] {
            assert!(reason_to_skip(&song(false), &block(uri), false).is_some());
        }
        assert_eq!(
            reason_to_skip(&song(false), &block("spotify:track:b"), false),
            None
        );
    }

    #[test]
    fn a_song_is_picked_up_inside_its_list_when_spotify_allows() {
        let last = |context: Option<&str>| Last {
            context: context.map(str::to_owned),
            track: "spotify:track:a".into(),
            ..Last::default()
        };
        let list = Some("spotify:playlist:p1");
        assert!(matches!(Shell::start_of(&last(list)), Start::In { .. }));
        // Liked songs and artists can't be started at a song.
        for context in [
            None,
            Some("spotify:artist:x"),
            Some("spotify:user:me:collection"),
        ] {
            assert_eq!(
                Shell::start_of(&last(context)),
                Start::List(vec!["spotify:track:a".into()])
            );
        }
    }

    #[test]
    fn soloist_is_told_about_the_chosen_sound() {
        assert_eq!(voice_of(&Sound::default()).loudness, Some("normal"));
        // Nothing is asked for until the user chooses something.
        assert_eq!(voice_of(&Sound::default()).quality, None);
        let sound = Sound {
            loudness: Loudness::Off,
            quality: Some(Quality::Lossless),
            output: Some(Output {
                id: "id".into(),
                name: "Speakers".into(),
            }),
            ..Sound::default()
        };
        let voice = voice_of(&sound);
        assert_eq!(
            (voice.loudness, voice.output.as_deref()),
            (Some("off"), Some("id"))
        );
        assert_eq!(voice.quality, Some(Asked::Lossless));
    }
}
