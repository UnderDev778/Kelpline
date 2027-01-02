//! Plays files. It takes the same commands as Spotify's player and reports in the same
//! words, so the window treats both alike.

use std::{
    collections::BTreeMap,
    fs::File,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use kelp_spotify::{
    line_up::LineUp,
    soloist::protocol::{
        Command, Entity, Event, Options, PlaybackState, Position, QueueEntry, RepeatMode, Status,
    },
};
#[cfg(any(test, feature = "screen-check"))]
use rodio::Source;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

use crate::{
    FileSong,
    tone::{Shaped, Tone, Wish},
};

pub enum Ask {
    Command(Command),
    /// Plays these, from the one at `first`, `at_ms` into it.
    Play {
        songs: Vec<Arc<FileSong>>,
        first: usize,
        at_ms: u64,
        /// The list they are from.
        context: String,
    },
    /// Plays this one before going on with the list.
    Queue(Arc<FileSong>),
    /// Leaves out this many of the songs that follow, and plays the one after them.
    Jump(usize),
    /// How it should sound, from now on.
    Tone(Tone),
    /// Whether songs that say how loud they are play as loud as each other.
    Even(bool),
}

/// How often the end of a song is looked for while it plays.
const TURN: Duration = Duration::from_millis(60);
/// The sound card is let go of when nothing has played for this long.
const LET_GO: Duration = Duration::from_secs(4);
/// Going back this far into a song starts it again instead.
const AGAIN: Duration = Duration::from_secs(4);
const UPCOMING: usize = 50;

/// Where the sound goes, only while there is any.
struct Output {
    player: Player,
    /// Dropping this ends the sound. Checks have none.
    _device: Option<MixerDeviceSink>,
}

impl Output {
    fn open(lost: Arc<AtomicBool>) -> Result<Self, String> {
        #[cfg(any(test, feature = "screen-check"))]
        if cfg!(test) || std::env::var_os("KELPLINE_CHECK_SILENT").is_some() {
            return Ok(Self::silent());
        }
        let device = DeviceSinkBuilder::from_default_device()
            .map_err(|e| e.to_string())?
            .with_error_callback(move |_| lost.store(true, Ordering::Relaxed))
            .open_stream();
        let mut device = device.map_err(|e| e.to_string())?;
        device.log_on_drop(false);
        Ok(Self {
            player: Player::connect_new(device.mixer()),
            _device: Some(device),
        })
    }

    /// Plays in real time to nobody.
    #[cfg(any(test, feature = "screen-check"))]
    fn silent() -> Self {
        let (player, mut out) = Player::new();
        std::thread::spawn(move || {
            let mut due = Instant::now();
            loop {
                let each = f64::from(out.sample_rate().get()) * f64::from(out.channels().get());
                let count = (each / 100.0) as usize;
                for _ in 0..count.max(1) {
                    if out.next().is_none() {
                        return;
                    }
                }
                due += Duration::from_millis(10);
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
            }
        });
        Self {
            player,
            _device: None,
        }
    }
}

struct Playing {
    line: LineUp<Arc<FileSong>>,
    context: String,
    song: Option<Arc<FileSong>>,
    output: Option<Output>,
    /// Where the song is while there is no output.
    held_at: Duration,
    paused: bool,
    rested: Option<Instant>,
    volume: u8,
    even: bool,
    /// How much the current song is turned down for that.
    level: f32,
    tone: Arc<Wish>,
    lost: Arc<AtomicBool>,
}

/// Runs until `cancel` is set or nobody asks or listens any more.
pub fn run(
    volume: u8,
    shuffle: bool,
    asks: Receiver<Ask>,
    cancel: &AtomicBool,
    mut tell: impl FnMut(Event) -> bool,
) {
    let mut now = Playing {
        line: LineUp::new(shuffle, clock_ms() as u64),
        context: String::new(),
        song: None,
        output: None,
        held_at: Duration::ZERO,
        paused: true,
        rested: None,
        volume,
        even: false,
        level: 1.0,
        tone: Arc::default(),
        lost: Arc::default(),
    };
    while !cancel.load(Ordering::Relaxed) {
        let wait = if now.paused {
            Duration::from_millis(250)
        } else {
            TURN
        };
        let done = match asks.recv_timeout(wait) {
            Ok(ask) => Some(now.obey(ask)),
            Err(RecvTimeoutError::Timeout) => now.go_on(),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let Some(done) = done else { continue };
        let mut events = vec![now.state(), now.upcoming()];
        if let Err(message) = done {
            events.push(Event::Error { message });
        }
        if !events.into_iter().all(&mut tell) {
            return;
        }
    }
}

impl Playing {
    fn obey(&mut self, ask: Ask) -> Result<(), String> {
        match ask {
            Ask::Play {
                songs,
                first,
                at_ms,
                context,
            } => {
                self.line.set(songs, first);
                self.context = context;
                self.begin(self.line.current(), Duration::from_millis(at_ms))
            }
            Ask::Queue(song) => {
                self.line.push(song);
                if self.song.is_none() {
                    self.next(true)
                } else {
                    Ok(())
                }
            }
            Ask::Jump(over) => {
                self.line.pass_over(over);
                self.next(true)
            }
            Ask::Tone(tone) => {
                self.tone.set(tone);
                Ok(())
            }
            Ask::Even(even) => {
                self.even = even;
                self.find_level();
                self.set_volume();
                Ok(())
            }
            Ask::Command(command) => self.command(command),
        }
    }

    fn command(&mut self, command: Command) -> Result<(), String> {
        self.line.obey(&command);
        match command {
            Command::Play { uri: None } => {
                if self.song.is_none() {
                    return Ok(());
                }
                self.paused = false;
                self.rested = None;
                match &self.output {
                    Some(output) => output.player.play(),
                    None => return self.load(self.held_at),
                }
            }
            Command::Pause => {
                self.paused = true;
                self.rested = Some(Instant::now());
                if let Some(output) = &self.output {
                    output.player.pause();
                }
            }
            Command::SkipNext => return self.next(true),
            Command::SkipPrev => {
                let song = match self.position() < AGAIN {
                    true => self.line.back(),
                    false => self.song.clone(),
                };
                return self.begin(song, Duration::ZERO);
            }
            Command::Seek { position_ms } => {
                let to = Duration::from_millis(position_ms);
                self.held_at = to;
                if let Some(output) = &self.output
                    && output.player.try_seek(to).is_err()
                {
                    // Some files can only be read from the start.
                    return self.load(to);
                }
            }
            Command::SetVolume { volume } => {
                self.volume = volume.percent();
                self.set_volume();
            }
            _ => {}
        }
        Ok(())
    }

    fn set_volume(&self) {
        if let Some(output) = &self.output {
            output.player.set_volume(loudness(self.volume) * self.level);
        }
    }

    fn find_level(&mut self) {
        let song = self.song.as_ref().filter(|_| self.even);
        self.level = song.map_or(1.0, |song| crate::level_of(&song.path));
    }

    fn begin(&mut self, song: Option<Arc<FileSong>>, at: Duration) -> Result<(), String> {
        if song.is_none() {
            return Ok(());
        }
        self.song = song;
        self.paused = false;
        self.find_level();
        self.load(at)
    }

    /// Goes to the song that follows. `asked` is false when the last one just ended.
    fn next(&mut self, asked: bool) -> Result<(), String> {
        if !asked && self.line.repeat() == RepeatMode::Track {
            return self.load(Duration::ZERO);
        }
        // Files may have been moved or be broken, and those are passed over.
        let mut problem = None;
        for _ in 0..=self.line.len() {
            let Some(song) = self.line.forward() else {
                // The end of the list. It waits at its first song.
                self.output = None;
                self.paused = true;
                self.held_at = Duration::ZERO;
                self.song = self.line.current();
                break;
            };
            let result = self.begin(Some(song), Duration::ZERO);
            match result {
                Ok(()) => return Ok(()),
                Err(e) => problem = Some(e),
            }
        }
        problem.map_or(Ok(()), Err)
    }

    /// Opens the current song and starts it at this point.
    fn load(&mut self, at: Duration) -> Result<(), String> {
        let Some(song) = self.song.clone() else {
            return Ok(());
        };
        self.held_at = at;
        self.output = None;
        let name = &song.track.name;
        let file = File::open(&song.path).map_err(|_| format!("{name} isn't where it was."))?;
        let sound = Decoder::try_from(file).map_err(|_| format!("{name} can't be played."))?;
        self.lost.store(false, Ordering::Relaxed);
        let output = Output::open(self.lost.clone())
            .map_err(|_| "There is no sound output to play to.".to_owned())?;
        output.player.set_volume(loudness(self.volume) * self.level);
        // Held until it is at its place, or the start would be heard.
        output.player.pause();
        output.player.append(Shaped::new(sound, self.tone.clone()));
        if !at.is_zero() {
            let _ = output.player.try_seek(at);
        }
        if !self.paused {
            output.player.play();
        }
        self.rested = self.paused.then(Instant::now);
        self.output = Some(output);
        Ok(())
    }

    /// Looks whether something happened by itself. `None` when nothing did.
    fn go_on(&mut self) -> Option<Result<(), String>> {
        if self.lost.swap(false, Ordering::Relaxed) {
            // The headphones were pulled out, or another output was chosen.
            let at = self.position();
            return Some(self.load(at));
        }
        if self.paused {
            if self.output.is_some() && self.rested.is_some_and(|r| r.elapsed() > LET_GO) {
                self.held_at = self.position();
                self.output = None;
            }
            return None;
        }
        self.output
            .as_ref()?
            .player
            .empty()
            .then(|| self.next(false))
    }

    fn position(&self) -> Duration {
        match &self.output {
            Some(output) if !output.player.empty() => output.player.get_pos(),
            _ => self.held_at,
        }
    }

    fn state(&self) -> Event {
        let playing = self.song.is_some() && !self.paused;
        let names = [
            "play",
            "pause",
            "skip_next",
            "skip_prev",
            "seek",
            "shuffle",
            "set_repeat",
            "set_volume",
        ];
        let can = names.iter().filter(|_| self.song.is_some());
        Event::PlaybackState(Box::new(PlaybackState {
            status: match (&self.song, playing) {
                (None, _) => Status::Idle,
                (_, true) => Status::Playing,
                (_, false) => Status::Paused,
            },
            audio_quality: None,
            item: self.song.as_ref().map(|s| s.track.to_entity()),
            context: (!self.context.is_empty()).then(|| Entity {
                uri: self.context.clone(),
                ..Entity::default()
            }),
            position: Some(Position {
                position_ms: self.position().as_millis() as f64,
                timestamp_ms: clock_ms(),
                speed: f64::from(u8::from(playing)),
            }),
            volume: Some(f64::from(self.volume)),
            is_active: true,
            options: Some(Options {
                shuffle: self.line.shuffle(),
                repeat: self.line.repeat(),
            }),
            available_actions: can
                .map(|name| ((*name).to_owned(), Default::default()))
                .collect::<BTreeMap<_, _>>(),
        }))
    }

    fn upcoming(&self) -> Event {
        let entry = |(song, source): (&Arc<FileSong>, _)| QueueEntry {
            uid: song.track.uri.clone(),
            source,
            item: song.track.to_entity(),
        };
        Event::QueueChanged {
            previous: Vec::new(),
            upcoming: self.line.upcoming().take(UPCOMING).map(entry).collect(),
        }
    }
}

/// Half way on the line should sound half as loud, and hearing isn't even.
fn loudness(percent: u8) -> f32 {
    (f32::from(percent.min(100)) / 100.0).powi(2)
}

fn clock_ms() -> f64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0.0, |d| d.as_millis() as f64)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Sender};

    use super::*;
    use crate::{Library, tests::Folder};

    struct Running {
        asks: Option<Sender<Ask>>,
        events: Receiver<Event>,
        songs: Vec<Arc<FileSong>>,
        _dir: Folder,
    }

    impl Running {
        fn new(name: &str, lengths: &[u32]) -> Self {
            let dir = Folder::new(name);
            for (i, ms) in lengths.iter().enumerate() {
                dir.hum(&format!("A - Song {i}.wav"), *ms);
            }
            let library = Library::read(std::slice::from_ref(&dir.0), &dir.0.join("files.json"));
            let (asks, inbox) = mpsc::channel();
            let (outbox, events) = mpsc::channel();
            std::thread::spawn(move || {
                run(50, false, inbox, &AtomicBool::new(false), |e| {
                    outbox.send(e).is_ok()
                });
            });
            Self {
                asks: Some(asks),
                events,
                songs: library.songs().to_vec(),
                _dir: dir,
            }
        }

        fn ask(&self, ask: Ask) {
            self.asks.as_ref().unwrap().send(ask).unwrap();
        }

        fn play(&self, first: usize) {
            self.ask(Ask::Play {
                songs: self.songs.clone(),
                first,
                at_ms: 0,
                context: "file:all".into(),
            });
        }

        /// Waits for a state like this.
        fn until(&self, what: &str, holds: impl Fn(&PlaybackState) -> bool) -> PlaybackState {
            let end = Instant::now() + Duration::from_secs(5);
            while let Ok(event) = self
                .events
                .recv_timeout(end.saturating_duration_since(Instant::now()))
            {
                if let Event::PlaybackState(state) = event
                    && holds(&state)
                {
                    return *state;
                }
            }
            panic!("never {what}");
        }
    }

    fn name(state: &PlaybackState) -> &str {
        state.item.as_ref().and_then(|i| i.name()).unwrap_or("")
    }

    #[test]
    fn one_song_follows_another_until_the_list_ends() {
        let running = Running::new("follow", &[250, 250]);
        running.play(0);
        running.until("the first", |s| {
            name(s) == "Song 0" && s.status == Status::Playing
        });
        running.until("the second", |s| {
            name(s) == "Song 1" && s.status == Status::Playing
        });
        running.until("the end", |s| {
            name(s) == "Song 0" && s.status == Status::Paused
        });
    }

    #[test]
    fn it_pauses_seeks_and_goes_on() {
        let running = Running::new("pause", &[60_000]);
        running.play(0);
        running.until("playing", |s| s.status == Status::Playing);
        running.ask(Ask::Command(Command::Seek {
            position_ms: 30_000,
        }));
        let state = running.until("half way", |s| s.position.unwrap().position_ms >= 29_900.0);
        assert!(state.position.unwrap().position_ms < 31_000.0);
        running.ask(Ask::Command(Command::Pause));
        let state = running.until("paused", |s| s.status == Status::Paused);
        assert_eq!(state.position.unwrap().speed, 0.0);
        // Long enough for the sound card to be let go of.
        std::thread::sleep(LET_GO + Duration::from_millis(600));
        running.ask(Ask::Command(Command::Play { uri: None }));
        let state = running.until("playing again", |s| s.status == Status::Playing);
        let at = state.position.unwrap().position_ms;
        assert!((29_900.0..32_000.0).contains(&at), "{at}");
    }

    #[test]
    fn queued_songs_come_first_and_broken_ones_are_passed_over() {
        let mut running = Running::new("queue", &[60_000, 60_000, 60_000, 60_000]);
        std::fs::remove_file(&running.songs[1].path).unwrap();
        running.play(0);
        running.ask(Ask::Queue(running.songs[3].clone()));
        running.ask(Ask::Command(Command::SkipNext));
        running.until("the queued one", |s| name(s) == "Song 3");
        // Song 1 is gone, so the one after it comes.
        running.ask(Ask::Command(Command::SkipNext));
        running.until("the third", |s| {
            name(s) == "Song 2" && s.status == Status::Playing
        });
        running.asks = None;
        assert!(running.events.iter().count() < 100);
    }

    #[test]
    fn mixing_keeps_the_song_that_plays_and_loses_none() {
        let running = Running::new("mix", &[60_000; 6]);
        running.play(2);
        running.until("playing", |s| name(s) == "Song 2");
        running.ask(Ask::Command(Command::SetShuffle { enabled: true }));
        running.until("mixed", |s| {
            name(s) == "Song 2" && s.options.as_ref().unwrap().shuffle
        });
        let upcoming = running.events.recv_timeout(Duration::from_secs(1)).unwrap();
        let Event::QueueChanged { upcoming, .. } = upcoming else {
            panic!()
        };
        let mut names: Vec<_> = upcoming.iter().filter_map(|e| e.item.name()).collect();
        names.sort_unstable();
        assert_eq!(names, ["Song 0", "Song 1", "Song 3", "Song 4", "Song 5"]);
    }

    #[test]
    fn half_way_on_the_line_is_a_quarter_of_the_power() {
        assert_eq!([0, 50, 100, 200].map(loudness), [0.0, 0.25, 1.0, 1.0]);
    }
}

#[cfg(test)]
mod formats {
    use super::*;

    /// Real files made elsewhere, for example with ffmpeg: each nine seconds of a tone,
    /// tagged "Tide" by "Kelp". `KELPLINE_FORMATS` names their folder.
    #[test]
    #[ignore = "needs files that aren't part of the project"]
    fn every_kind_is_read_played_and_jumped_in() {
        let folder = std::path::PathBuf::from(std::env::var_os("KELPLINE_FORMATS").unwrap());
        let memory = std::env::temp_dir().join("kelp-formats.json");
        let _ = std::fs::remove_file(&memory);
        let library = crate::Library::read(&[folder], &memory);
        for song in library.songs() {
            let file = song
                .path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let track = &song.track;
            let album = track.album.as_ref().map(|a| a.name.as_str());
            println!(
                "{file}: \"{}\" by {} on {album:?}, place {}, {} ms, cover {:?}",
                track.name,
                track.artist_names(),
                track.number,
                track.duration_ms,
                library
                    .cover(track.image.as_deref().unwrap())
                    .map(|c| c.len())
            );
            assert_eq!(track.name, "Tide", "{file}");
            // WAV files have no usual place for it.
            assert!(track.number == 3 || file.ends_with(".wav"), "{file}");
            assert!(track.duration_ms.abs_diff(9000) < 150, "{file}");
            let mut sound = Decoder::try_from(File::open(&song.path).unwrap()).unwrap();
            let loudest = sound
                .by_ref()
                .take(20_000)
                .fold(0f32, |most, v| most.max(v.abs()));
            assert!(loudest > 0.05, "{file} is silent");
            let output = Output::silent();
            output
                .player
                .append(Decoder::try_from(File::open(&song.path).unwrap()).unwrap());
            output
                .player
                .try_seek(Duration::from_secs(8))
                .unwrap_or_else(|e| panic!("{file}: {e}"));
            std::thread::sleep(Duration::from_millis(1600));
            assert!(output.player.empty(), "{file} went on for too long");
        }
        assert_eq!(library.songs().len(), 6);
    }
}
