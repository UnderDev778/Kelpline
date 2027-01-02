//! Music from files on this PC, beside whatever plays Spotify. Both have what they
//! last reported (`NowPlaying`), and only the one that is on shows in the window.

use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool, mpsc},
    thread,
};

use gpui::{Context, PathPromptOptions, prelude::*};
use kelp_files::{
    ALBUM, FileSong, Library, is_song,
    player::{self, Ask},
    tone::Tone,
};
use kelp_spotify::{
    api::{Page, Track},
    soloist::protocol::{Command, Event},
};

use super::{Link, Shell, browse::Place};
use crate::settings::beside_settings;

/// Stands for all of them, as a list that can be opened.
pub(super) const FILES: &str = "file:all";

#[derive(Default)]
pub(super) struct Files {
    pub library: Arc<Library>,
    /// Whether the folders are being looked through.
    pub reading: bool,
    /// Tells the newest look from one that began earlier.
    turn: u64,
    player: Option<mpsc::Sender<Ask>>,
    /// How the player was last told to sound, and whether songs are as loud as each other.
    tone: Tone,
    even: bool,
}

/// Whether this list is made of files.
pub(super) fn is_files(uri: &str) -> bool {
    uri == FILES || uri.starts_with(ALBUM)
}

impl Files {
    pub fn tell(&self, command: Command) {
        self.ask(Ask::Command(command));
    }

    /// Plays the song at this place of the queue.
    pub fn jump(&self, to: usize) {
        self.ask(Ask::Jump(to));
    }

    fn ask(&self, ask: Ask) {
        if let Some(player) = &self.player {
            let _ = player.send(ask);
        }
    }

    pub fn even(&mut self, even: bool) {
        if self.player.is_some() && self.even != even {
            self.even = even;
            self.ask(Ask::Even(even));
        }
    }

    pub fn shape(&mut self, tone: Tone) {
        if self.player.is_some() && self.tone != tone {
            self.tone = tone;
            self.ask(Ask::Tone(tone));
        }
    }

    /// The songs of a list, as one page.
    pub fn page(&self, uri: &str) -> Page<Track> {
        let items: Vec<Track> = match uri == FILES {
            true => self
                .library
                .songs()
                .iter()
                .map(|s| s.track.clone())
                .collect(),
            false => self.library.album(uri),
        };
        Page {
            total: items.len(),
            taken: items.len(),
            items,
        }
    }

    fn songs(&self, uris: &[String]) -> Vec<Arc<FileSong>> {
        let song = |uri: &String| self.library.song(uri).cloned();
        uris.iter().filter_map(song).collect()
    }
}

impl Shell {
    /// Whether music files are all there is, with Spotify never set up.
    pub(super) fn plays_only_files(&self) -> bool {
        let s = &self.settings;
        !s.music.is_empty() && s.soloist.is_none() && !self.is_borrowed() && self.assist.is_none()
    }

    /// Whether no source of music was chosen yet.
    pub(super) fn is_blank(&self) -> bool {
        let s = &self.settings;
        let nothing = s.music.is_empty() && s.soloist.is_none() && !self.is_borrowed();
        nothing && !self.fetching && !self.has_account()
    }

    /// Looks through the music folders again, away from the window's thread.
    pub(super) fn read_files(&mut self, cx: &mut Context<Self>) {
        let folders = self.settings.music.clone();
        let Some(memory) = beside_settings("files.json") else {
            return;
        };
        self.files.turn += 1;
        let turn = self.files.turn;
        self.files.reading = true;
        cx.spawn(async move |this, cx| {
            let library = cx
                .background_spawn(async move { Library::read(&folders, &memory) })
                .await;
            this.update(cx, |this, cx| {
                if this.files.turn != turn {
                    return;
                }
                this.files.library = Arc::new(library);
                this.files.reading = false;
                this.refill_files();
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Brings the open lists of files up to date.
    fn refill_files(&mut self) {
        let library = self.files.library.clone();
        let files = Files {
            library,
            ..Files::default()
        };
        for place in self.places_mut() {
            if let Place::Collection(open) = place
                && is_files(&open.card.uri)
            {
                let page = files.page(&open.card.uri);
                open.refill(page);
            }
        }
    }

    pub(super) fn add_music_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        if !self.settings.music.contains(&folder) {
            self.settings.music.push(folder);
            self.save_settings();
        }
        self.read_files(cx);
    }

    pub(super) fn choose_music(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Choose your music folder".into()),
        };
        cx.spawn(async move |this, cx| {
            let folders = crate::outside::choose(options, cx).await;
            this.update(cx, |this, cx| {
                for folder in folders {
                    this.add_music_folder(folder, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn forget_music(&mut self, folder: &PathBuf, cx: &mut Context<Self>) {
        self.settings.music.retain(|f| f != folder);
        self.save_settings();
        self.read_files(cx);
    }

    /// Changes which of the two plays. The other one is paused.
    pub(super) fn use_files(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.on_files == on {
            return;
        }
        if self.now.is_playing() {
            self.tell(Command::Pause);
        }
        self.on_files = on;
        std::mem::swap(&mut self.now, &mut self.aside);
        self.painted = None;
        self.take_colours(cx);
        cx.notify();
    }

    /// Starts the player for files the first time it is needed.
    fn wake_files(&mut self, cx: &mut Context<Self>) {
        if self.files.player.is_some() {
            return;
        }
        let (asks, inbox) = mpsc::channel();
        let (outbox, events) = async_channel::unbounded();
        let volume = self
            .now
            .volume()
            .or(self.settings.sound.volume)
            .unwrap_or(60);
        let shuffle = self.now.shuffle();
        thread::spawn(move || {
            // It ends when the window lets go of its end of the line.
            player::run(volume, shuffle, inbox, &AtomicBool::new(false), |event| {
                outbox.send_blocking(event).is_ok()
            });
        });
        self.files.player = Some(asks);
        self.files.even(self.settings.habits.even);
        cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this
                    .update(cx, |this, cx| this.hear_files(event, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
    }

    fn hear_files(&mut self, event: Event, cx: &mut Context<Self>) {
        if !self.on_files {
            return self.aside.apply(event);
        }
        let before = self.moment_before();
        self.now.apply(event);
        if let Some(problem) = self.now.problem.take() {
            self.announce(problem, cx);
        }
        self.after_hearing(before, cx);
    }

    /// Plays these files, from one of them on.
    pub(super) fn play_files(
        &mut self,
        uris: &[String],
        first: &str,
        context: &str,
        at_ms: u64,
        cx: &mut Context<Self>,
    ) {
        let songs = self.files.songs(uris);
        let Some(first) = songs.iter().position(|s| s.track.uri == first) else {
            let why = match self.files.reading {
                true => "Kelpline is still looking through your music.",
                false => "That song isn't in your music folders any more.",
            };
            return self.announce(why, cx);
        };
        self.wake_files(cx);
        self.use_files(true, cx);
        // Before the first moment of the song is heard.
        self.look_for_booster();
        self.shape_files();
        self.files.ask(Ask::Play {
            songs,
            first,
            at_ms,
            context: context.to_owned(),
        });
    }

    /// Plays one song and then what follows it in its list.
    pub(super) fn play_file(
        &mut self,
        uri: &str,
        context: Option<&str>,
        at_ms: u64,
        cx: &mut Context<Self>,
    ) {
        let context = context.filter(|c| is_files(c)).unwrap_or(FILES).to_owned();
        let page = self.files.page(&context);
        let uris: Vec<String> = page.items.into_iter().map(|s| s.uri).collect();
        self.play_files(&uris, uri, &context, at_ms, cx);
    }

    /// Adds files to what comes next, or plays them if nothing does.
    pub(super) fn queue_files(&mut self, uris: &[String], name: &str, cx: &mut Context<Self>) {
        let songs = self.files.songs(uris);
        let Some(first) = songs.first().map(|s| s.track.uri.clone()) else {
            return self.announce(format!("Nothing in {name} can be played."), cx);
        };
        if self.now.item().is_none() {
            self.play_files(uris, &first, "", 0, cx);
            return self.announce(format!("Playing {name}, as the queue was empty."), cx);
        }
        if !self.on_files {
            return self.announce(
                "Spotify's queue only takes its own songs. Play one of your files first.",
                cx,
            );
        }
        let said = match songs.len() {
            1 => format!("Added {name} to the queue."),
            n => format!("Added {n} songs from {name} to the queue."),
        };
        for song in songs {
            self.files.ask(Ask::Queue(song));
        }
        self.announce(said, cx);
    }

    /// Hands something to whatever plays Spotify, also while files are on.
    pub(super) fn tell_spotify(&self, command: Command) {
        if self.steer(&command) {
            return;
        }
        // A failed send means the player ended, which reports itself.
        if let Link::On { commands, .. } = &self.link {
            let _ = commands.send(command);
        }
    }

    /// Makes way for a Spotify song. Files and Spotify never play at once.
    pub(super) fn leave_files(&mut self, uri: Option<&str>, cx: &mut Context<Self>) {
        if !uri.is_some_and(is_song) {
            self.use_files(false, cx);
        }
    }
}
