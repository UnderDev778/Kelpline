//! Spotify's own small player, which is made for websites and also plays whole songs for
//! Free accounts. It is shown unchanged on a page of Kelpline's own, in a web view that
//! comes with Windows. Which song comes next is decided here, unless a whole playlist of
//! Spotify's is in the player.
//!
//! When a program presses play, Spotify may give only a preview. That is noticed, and then
//! the listener is asked to press it.
//!
//! Signing in happens on Spotify's own page, in a second web view that is there only for
//! that. Everything here lives on one thread with a message loop, because web views do.

mod window;

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    path::Path,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use kelp_spotify::{
    about::{self, About, is_playable},
    api::Track,
    line_up::LineUp,
    soloist::protocol::{
        Command, Entity, Event, Options, PlaybackState, Position, QueueEntry, QueueSource,
        RepeatMode, Status,
    },
};
use kelp_windows::volume::{self, Whose};
use serde::Deserialize;
use wry::{
    MemoryUsageLevel, NewWindowResponse, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows, http::Response,
};

pub use window::Place;
use window::{Host, Turn};

const PAGE: &str = include_str!("player.html");
const HOME: &str = "https://kelpline.localhost/";
const SIGN_IN: &str =
    "https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F";
const WEBSITE: &str = "https://open.spotify.com/";
const PRESS_PLAY: &str = "Press play in Spotify's player. It gives whole songs only that way.";
/// Previews are half a minute at most, and hardly any song is that short.
const PREVIEW_MS: f64 = 31_000.0;
/// A song that stops this close to its end is over.
const END_MS: f64 = 2500.0;
/// Going back this far into a song starts it again instead.
const AGAIN_MS: f64 = 4000.0;
/// How often Kelpline tries to press play itself after that gave a preview.
const MOST_TRIES: u8 = 2;
const UPCOMING: usize = 50;
/// How far off the expected place counts as a jump.
const JUMP_MS: f64 = 1500.0;

pub enum Ask {
    Command(Command),
    /// Where the small player goes, in pixels of the window. `None` hides it.
    Player(Option<Place>),
    /// The same for Spotify's page for signing in.
    Site(Option<Place>),
    /// Plays these songs, from the one at `first`.
    Play {
        songs: Vec<Track>,
        first: usize,
        /// The list they are from.
        context: String,
    },
    /// Plays this one before going on with the list.
    Queue(Track),
    /// Puts a whole playlist or album of Spotify's in the player, which goes through it
    /// by itself.
    Open(String),
    /// Opens Spotify's page for signing in.
    SignIn,
    /// Closes it.
    Leave,
    /// The colour around the player, as `#rrggbb`.
    Colour(String),
    /// Whether nobody looks at the window. The player then gets by with less memory.
    Rest(bool),
    /// Takes the keyboard back from the web views.
    Focus,
    /// Signs out of Spotify's website and removes all it has stored.
    Forget,
}

pub enum Heard {
    Event(Event),
    SignedIn,
    /// A link in the player was pressed, to this page of Spotify's website.
    Link(String),
}

/// The way to the thread that the web views are on.
#[derive(Clone)]
pub struct Line {
    asks: Sender<Ask>,
    thread: Arc<AtomicU32>,
}

pub struct End {
    asks: Receiver<Ask>,
    thread: Arc<AtomicU32>,
}

pub fn line() -> (Line, End) {
    let (sender, asks) = mpsc::channel();
    let thread = Arc::new(AtomicU32::new(0));
    let line = Line {
        asks: sender,
        thread: thread.clone(),
    };
    (line, End { asks, thread })
}

impl Line {
    pub fn ask(&self, ask: Ask) {
        let _ = self.asks.send(ask);
        window::wake(self.thread.load(Ordering::Acquire));
    }
}

/// What the player's page says.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Word {
    Here,
    Ready,
    /// These two come from the web views and not from the page.
    #[serde(skip)]
    Link(String),
    #[serde(skip)]
    SignedIn,
    Started {
        uri: Option<String>,
    },
    Update {
        uri: Option<String>,
        position: f64,
        duration: f64,
        paused: bool,
        #[serde(default)]
        buffering: bool,
    },
}

/// The song in the player as it was last told.
#[derive(Clone, Debug, PartialEq)]
struct Now {
    uri: String,
    duration: f64,
    paused: bool,
    position: f64,
    at: f64,
}

/// What was asked about, and what Spotify said.
type Answer = (String, Option<About>);

struct Player<'a> {
    parent: isize,
    context: WebContext,
    small: Option<(WebView, Host)>,
    site: Option<(WebView, Host)>,
    words: Rc<RefCell<Vec<Word>>>,
    /// What belongs in the player, also after its page is loaded again.
    wanted: Option<String>,
    /// The songs that Kelpline goes through. There are none while a playlist of Spotify's
    /// is in the player.
    line: LineUp<Track>,
    song: Option<Track>,
    /// The list they are from.
    list: String,
    colour: String,
    now: Option<Now>,
    known: HashMap<String, About>,
    found: (Sender<Answer>, Receiver<Answer>),
    thread: u32,
    warned: Option<String>,
    volume: Option<f64>,
    first_volume: Option<u8>,
    /// What Windows' mixer had before. It keeps that for the web views of every program,
    /// so it is put back in the end.
    old_volume: Option<f64>,
    /// The whole song that last played, so one that the listener has started.
    heard: Option<String>,
    /// Whether it was Kelpline that last pressed play.
    pushed: bool,
    /// How often that gave a preview.
    failed: u8,
    /// Whether the listener has to press play now.
    by_hand: bool,
    tell: &'a mut dyn FnMut(Heard) -> bool,
}

/// Runs until `cancel` is set or nobody listens any more. `parent` is Kelpline's window,
/// what the browser keeps, such as being signed in, goes in `folder`, and `volume` in
/// percent is for when the sound starts.
pub fn run(
    parent: isize,
    folder: &Path,
    volume: Option<u8>,
    shuffle: bool,
    end: End,
    cancel: &AtomicBool,
    mut tell: impl FnMut(Heard) -> bool,
) -> Result<(), String> {
    let thread = window::begin();
    end.thread.store(thread, Ordering::Release);
    let mut player = Player {
        parent,
        context: WebContext::new(Some(folder.to_owned())),
        small: None,
        site: None,
        words: Rc::default(),
        wanted: None,
        line: LineUp::new(shuffle, clock_ms() as u64),
        song: None,
        list: String::new(),
        colour: "#101418".to_owned(),
        now: None,
        known: HashMap::new(),
        found: mpsc::channel(),
        thread,
        warned: None,
        volume: None,
        first_volume: volume,
        old_volume: None,
        heard: None,
        pushed: false,
        failed: 0,
        by_hand: false,
        tell: &mut tell,
    };
    let there = Event::AuthState {
        logged_in: true,
        is_active: true,
        device_name: String::new(),
    };
    if !(player.tell)(Heard::Event(there)) {
        return Ok(());
    }
    let ended = player.go_on(&end.asks, cancel);
    if let (Some(browser), Some(old)) = (player.browser(), player.old_volume) {
        volume::set(Whose::ChildOf(browser), old.round() as u8);
    }
    ended
}

impl Player<'_> {
    fn go_on(&mut self, asks: &Receiver<Ask>, cancel: &AtomicBool) -> Result<(), String> {
        while !cancel.load(Ordering::Relaxed) {
            let turn = window::wait();
            if turn == Turn::Quit {
                break;
            }
            while let Ok(ask) = asks.try_recv() {
                if !self.obey(ask)? {
                    return Ok(());
                }
            }
            if !self.listen(turn == Turn::Tick) {
                break;
            }
        }
        Ok(())
    }

    /// Windows' mixer only knows the player once there is sound.
    fn meet_volume(&mut self) -> bool {
        let playing = self.now.as_ref().is_some_and(|now| !now.paused);
        if self.old_volume.is_some() || !playing {
            return true;
        }
        let Some(browser) = self.browser() else {
            return true;
        };
        self.old_volume = volume::read(Whose::ChildOf(browser));
        if self.old_volume.is_none() {
            return true;
        }
        if let Some(first) = self.first_volume {
            volume::set(Whose::ChildOf(browser), first);
        }
        self.say_state()
    }

    fn obey(&mut self, ask: Ask) -> Result<bool, String> {
        match ask {
            Ask::Player(place) => {
                if let Some((_, host)) = &self.small {
                    host.put(place);
                } else if place.is_some() && self.wanted.is_some() {
                    self.make_small()?;
                    self.small.iter().for_each(|(_, host)| host.put(place));
                }
            }
            Ask::Site(place) => self.site.iter().for_each(|(_, host)| host.put(place)),
            Ask::Open(uri) => {
                if is_playable(&uri) {
                    self.line.set(Vec::new(), 0);
                    (self.song, self.list) = (None, uri.clone());
                    self.put(uri);
                }
                return Ok(self.say_state() && self.say_upcoming());
            }
            Ask::Play {
                songs,
                first,
                context,
            } => {
                self.line.set(songs, first);
                self.list = context;
                let song = self.line.current();
                return Ok(self.play(song));
            }
            Ask::Queue(song) => {
                self.line.push(song);
                if self.wanted.is_none() {
                    let song = self.line.forward();
                    return Ok(self.play(song));
                }
                return Ok(self.say_upcoming());
            }
            Ask::SignIn => self.make_site()?,
            Ask::Leave => {
                self.site = None;
                // Someone may have signed in there, which the player notices on loading.
                // A whole song means that it knows already, and it may be playing.
                if let Some((small, _)) = &self.small
                    && self.heard.is_none()
                {
                    let _ = small.load_url(HOME);
                }
            }
            Ask::Colour(colour) => {
                self.script(&format!("window.kelpline?.colour({})", quoted(&colour)));
                self.colour = colour;
            }
            Ask::Rest(rests) => {
                if let Some((small, _)) = &self.small {
                    let level = match rests {
                        true => MemoryUsageLevel::Low,
                        false => MemoryUsageLevel::Normal,
                    };
                    let _ = small.set_memory_usage_level(level);
                }
            }
            Ask::Focus => window::take_focus(self.parent),
            Ask::Forget => self.forget()?,
            Ask::Command(command) => return Ok(self.command(command)),
        }
        Ok(true)
    }

    fn command(&mut self, command: Command) -> bool {
        self.line.obey(&command);
        match command {
            Command::Pause => self.script("window.kelpline?.pause()"),
            Command::Seek { position_ms } => {
                self.script(&format!("window.kelpline?.seek({})", position_ms / 1000));
            }
            Command::SetVolume { volume } => {
                if let Some(browser) = self.browser() {
                    volume::set(Whose::ChildOf(browser), volume.percent());
                }
                return self.say_state();
            }
            Command::Play { uri: None } if self.can_push() => {
                self.pushed = true;
                match self.now {
                    Some(_) => self.script("window.kelpline?.resume()"),
                    None => {
                        let song = self.song.clone();
                        return self.play(song);
                    }
                }
            }
            Command::Play { uri: None } if self.wanted.is_some() => return self.ask_for_play(),
            Command::SkipNext => return self.go_on_to_next(),
            Command::SkipPrev => {
                let far = self
                    .now
                    .as_ref()
                    .is_some_and(|now| now.where_at(clock_ms()) > AGAIN_MS);
                if far {
                    self.script("window.kelpline?.seek(0)");
                    return true;
                }
                let song = self.line.back();
                return self.play(song);
            }
            Command::SetShuffle { .. }
            | Command::SetRepeatTrack { .. }
            | Command::SetRepeatContext { .. } => {
                return self.say_state() && self.say_upcoming();
            }
            _ => {}
        }
        true
    }

    /// Puts this in the player. Kelpline presses play, unless that only gives previews.
    fn put(&mut self, uri: String) {
        (self.now, self.heard) = (None, None);
        self.pushed = !self.by_hand;
        self.script(&format!(
            "window.kelpline?.open({}, {})",
            quoted(&uri),
            self.pushed
        ));
        self.wanted = Some(uri);
    }

    fn play(&mut self, song: Option<Track>) -> bool {
        let Some(song) = song else {
            return self.say_state() && self.say_upcoming();
        };
        let uri = song.uri.clone();
        self.song = Some(song);
        if is_playable(&uri) {
            self.put(uri);
        }
        let told = self.say_state() && self.say_upcoming();
        told && (!self.by_hand || self.ask_for_play())
    }

    fn go_on_to_next(&mut self) -> bool {
        let song = self.line.forward();
        if song.is_none() {
            // The end of the list. It waits at its first song.
            self.script("window.kelpline?.pause()");
            self.song = self.line.current().or(self.song.take());
            if let Some(now) = &mut self.now {
                now.paused = true;
            }
        }
        self.play(song)
    }

    fn ask_for_play(&mut self) -> bool {
        let message = PRESS_PLAY.to_owned();
        (self.tell)(Heard::Event(Event::Error { message }))
    }

    /// Whether pressing play from here gives whole songs, as far as is known.
    fn can_push(&self) -> bool {
        let paused = self.now.as_ref().is_none_or(|now| now.paused);
        !self.by_hand && paused && self.wanted.is_some()
    }

    fn forget(&mut self) -> Result<(), String> {
        (self.site, self.wanted, self.song) = (None, None, None);
        self.line.set(Vec::new(), 0);
        (self.by_hand, self.failed) = (false, 0);
        if self.small.is_none() {
            self.make_small()?;
        }
        if let Some((small, _)) = &self.small {
            small.clear_all_browsing_data().map_err(browser_problem)?;
            let _ = small.load_url(HOME);
        }
        self.now = None;
        Ok(())
    }

    fn script(&self, script: &str) {
        if let Some((small, _)) = &self.small {
            let _ = small.evaluate_script(script);
        }
    }

    /// The browser behind the web views, whose helpers make the sound.
    fn browser(&self) -> Option<u32> {
        let (small, _) = self.small.as_ref()?;
        let mut process = 0;
        // SAFETY: a plain question to an object that is held here.
        unsafe {
            let core = small.controller().CoreWebView2().ok()?;
            core.BrowserProcessId(&mut process).ok()?;
        }
        Some(process)
    }

    fn make_small(&mut self) -> Result<(), String> {
        let host = Host::new(self.parent)?;
        let (words, links) = (self.words.clone(), self.words.clone());
        let small = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_https_scheme(true)
            .with_custom_protocol("kelpline".into(), |_, _| page())
            .with_url("kelpline://localhost/")
            .with_navigation_handler(|url| url.starts_with(HOME) || url.starts_with("kelpline:"))
            // The artist's name, for example, leads to Spotify's website.
            .with_new_window_req_handler(move |url, _| {
                if is_sign_in(&url) {
                    return NewWindowResponse::Allow;
                }
                if url.starts_with(WEBSITE) {
                    links.borrow_mut().push(Word::Link(url));
                }
                NewWindowResponse::Deny
            })
            .with_ipc_handler(move |message| {
                if let Ok(word) = serde_json::from_str(message.body()) {
                    words.borrow_mut().push(word);
                }
            })
            .build(&host)
            .map_err(browser_problem)?;
        self.small = Some((small, host));
        Ok(())
    }

    fn make_site(&mut self) -> Result<(), String> {
        self.site = None;
        let host = Host::new(self.parent)?;
        let words = self.words.clone();
        let site = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_url(stand_in(SIGN_IN))
            .with_navigation_handler(move |url| {
                if is_signed_in(&real(url.clone())) {
                    // Nothing of the website itself is needed.
                    words.borrow_mut().push(Word::SignedIn);
                    return false;
                }
                let local = cfg!(feature = "screen-check") && url.starts_with("http://127.0.0.1");
                url.starts_with("https://") || url == "about:blank" || local
            })
            // Signing in with another account opens a small window for it.
            .with_new_window_req_handler(|url, _| match is_sign_in(&url) {
                true => NewWindowResponse::Allow,
                false => NewWindowResponse::Deny,
            })
            .build(&host)
            .map_err(browser_problem)?;
        self.site = Some((site, host));
        Ok(())
    }

    /// Passes on what happened since the last time.
    fn listen(&mut self, tick: bool) -> bool {
        let words = std::mem::take(&mut *self.words.borrow_mut());
        for word in words {
            if !self.hear(word) {
                return false;
            }
        }
        while let Ok((uri, about)) = self.found.1.try_recv() {
            if let Some(about) = about {
                self.known.insert(uri, about);
                if !self.say_state() {
                    return false;
                }
            }
        }
        !tick || self.meet_volume()
    }

    fn hear(&mut self, word: Word) -> bool {
        match word {
            Word::Here => {
                let (colour, uri) = (quoted(&self.colour), self.wanted.clone());
                self.script(&format!("window.kelpline.colour({colour})"));
                if let Some(uri) = uri {
                    self.put(uri);
                }
                true
            }
            Word::SignedIn => {
                (self.by_hand, self.failed) = (false, 0);
                (self.tell)(Heard::SignedIn)
            }
            Word::Ready | Word::Started { .. } => true,
            Word::Link(address) => (self.tell)(Heard::Link(address)),
            Word::Update {
                uri,
                position,
                duration,
                paused,
                buffering,
            } => {
                // Spotify may play the same song from another record, with another address.
                let uri = match &self.song {
                    Some(song) => song.uri.clone(),
                    None => uri.or_else(|| self.wanted.clone()).unwrap_or_default(),
                };
                if uri.is_empty() || duration <= 0.0 || self.wanted.is_none() {
                    return true;
                }
                self.update(Now {
                    paused: paused || buffering,
                    uri,
                    duration,
                    position,
                    at: clock_ms(),
                })
            }
        }
    }

    fn update(&mut self, new: Now) -> bool {
        if self.now.as_ref().is_some_and(|old| !differs(old, &new)) {
            return true;
        }
        let whole = new.duration > PREVIEW_MS;
        if !new.paused && !whole && std::mem::take(&mut self.pushed) {
            // Pressing play from here only gave a preview, so the listener has to.
            self.failed += 1;
            self.by_hand = true;
            if let Some(uri) = self.wanted.clone() {
                self.put(uri);
            }
            return self.say_state() && self.ask_for_play();
        }
        if !new.paused && whole {
            self.heard = Some(new.uri.clone());
            if !std::mem::take(&mut self.pushed) && self.failed < MOST_TRIES {
                // It may work now that the listener has pressed it once.
                self.by_hand = false;
            }
        }
        let over = self.song.is_some() && self.now.as_ref().is_some_and(|old| is_over(old, &new));
        if over {
            if self.line.repeat() == RepeatMode::Track && !self.by_hand {
                self.script("window.kelpline?.again()");
                return true;
            }
            return self.go_on_to_next();
        }
        if self.song.is_none() {
            self.look_up(&new.uri);
        }
        let warn = !new.paused && !whole && self.warned.as_ref() != Some(&new.uri);
        let song = new.uri.clone();
        self.now = Some(new);
        if !self.say_state() {
            return false;
        }
        if !warn {
            return true;
        }
        self.warned = Some(song);
        let message = "This is only a preview. Sign in to Spotify to hear whole songs.".to_owned();
        (self.tell)(Heard::Event(Event::Error { message }))
    }

    /// Asks Spotify for the name and cover of a song, away from this thread.
    fn look_up(&mut self, uri: &str) {
        if self.known.contains_key(uri) || self.now.as_ref().is_some_and(|n| n.uri == uri) {
            return;
        }
        let (uri, found, thread) = (uri.to_owned(), self.found.0.clone(), self.thread);
        std::thread::spawn(move || {
            let about = about::ask(&uri);
            let _ = found.send((uri, about));
            window::wake(thread);
        });
    }

    fn say_state(&mut self) -> bool {
        let Some(wanted) = &self.wanted else {
            return true;
        };
        if let Some(browser) = self.browser() {
            self.volume = volume::read(Whose::ChildOf(browser)).or(self.volume);
        }
        let now = self.now.as_ref();
        let track = self.song.clone().or_else(|| {
            let uri = now.map(|now| &now.uri).unwrap_or(wanted);
            let about = self.known.get(uri);
            Some(Track {
                uri: uri.clone(),
                name: about.map_or("Spotify", |a| a.name.as_str()).to_owned(),
                image: about.and_then(|a| a.image.clone()),
                playable: true,
                ..Track::default()
            })
        });
        let track = track.map(|track| Track {
            duration_ms: now.map_or(track.duration_ms, |now| now.duration as u64),
            ..track
        });
        let playing = now.is_some_and(|now| !now.paused);
        let listed = self.song.is_some();
        let can = [
            ("pause", playing),
            ("play", !playing),
            ("seek", now.is_some()),
            ("set_volume", self.volume.is_some()),
            ("skip_next", listed),
            ("skip_prev", listed),
            ("shuffle", listed),
            ("set_repeat", listed),
        ];
        let state = PlaybackState {
            status: if playing {
                Status::Playing
            } else {
                Status::Paused
            },
            audio_quality: None,
            item: track.map(|track| track.to_entity()),
            context: (!self.list.is_empty()).then(|| Entity {
                uri: self.list.clone(),
                ..Entity::default()
            }),
            position: Some(Position {
                position_ms: now.map_or(0.0, |now| now.position),
                timestamp_ms: now.map_or_else(clock_ms, |now| now.at),
                speed: f64::from(u8::from(playing)),
            }),
            volume: self.volume,
            is_active: true,
            options: Some(Options {
                shuffle: self.line.shuffle(),
                repeat: self.line.repeat(),
            }),
            available_actions: can
                .into_iter()
                .filter(|(_, can)| *can)
                .map(|(name, _)| (name.to_owned(), Default::default()))
                .collect::<BTreeMap<_, _>>(),
        };
        (self.tell)(Heard::Event(Event::PlaybackState(Box::new(state))))
    }

    fn say_upcoming(&mut self) -> bool {
        let entry = |(song, source): (&Track, QueueSource)| QueueEntry {
            uid: song.uri.clone(),
            source,
            item: song.to_entity(),
        };
        let upcoming = self.line.upcoming().take(UPCOMING).map(entry).collect();
        (self.tell)(Heard::Event(Event::QueueChanged {
            previous: Vec::new(),
            upcoming,
        }))
    }
}

/// Checks have a website of their own, so that nothing real is touched.
fn stand_in(page: &str) -> String {
    #[cfg(feature = "screen-check")]
    if let Ok(site) = std::env::var("KELPLINE_CHECK_SITE") {
        return site + "/login";
    }
    page.to_owned()
}

fn real(address: String) -> String {
    #[cfg(feature = "screen-check")]
    if let Ok(site) = std::env::var("KELPLINE_CHECK_SITE") {
        let sign_in = address.replace(
            &format!("{site}/login"),
            "https://accounts.spotify.com/login",
        );
        return sign_in.replace(&site, "https://open.spotify.com");
    }
    address
}

fn page() -> Response<std::borrow::Cow<'static, [u8]>> {
    let mut page = PAGE.to_owned();
    #[cfg(feature = "screen-check")]
    if let Ok(stand_in) = std::env::var("KELPLINE_CHECK_EMBED") {
        page = page.replace("https://open.spotify.com/embed/iframe-api/v1", &stand_in);
    }
    #[cfg(not(feature = "screen-check"))]
    let _ = &mut page;
    Response::builder()
        .header("Content-Type", "text/html; charset=utf-8")
        .body(page.into_bytes().into())
        .expect("a page like this can always be made")
}

fn browser_problem(problem: wry::Error) -> String {
    format!(
        "Windows' web view can't be opened. Installing Microsoft Edge's WebView2 helps. ({problem})"
    )
}

impl Now {
    /// Where the song should be by now.
    fn where_at(&self, clock: f64) -> f64 {
        let run = if self.paused { 0.0 } else { clock - self.at };
        (self.position + run).min(self.duration)
    }
}

/// Whether a song that played has come to its end, and wasn't paused before that.
fn is_over(old: &Now, new: &Now) -> bool {
    let near = |at: f64| at >= old.duration - END_MS;
    let stopped = new.paused && (near(new.position) || new.position < 1000.0);
    old.uri == new.uri && !old.paused && stopped && near(old.where_at(new.at))
}

/// Whether something happened that the clock doesn't tell by itself.
fn differs(old: &Now, new: &Now) -> bool {
    let run = if old.paused { 0.0 } else { new.at - old.at };
    old.uri != new.uri
        || old.paused != new.paused
        || (old.duration - new.duration).abs() > 1.0
        || (old.position + run - new.position).abs() > JUMP_MS
}

fn is_sign_in(address: &str) -> bool {
    [
        "accounts.google.com",
        "www.facebook.com",
        "appleid.apple.com",
        "accounts.spotify.com",
    ]
    .iter()
    .any(|host| {
        address
            .strip_prefix("https://")
            .is_some_and(|a| a.starts_with(&format!("{host}/")))
    })
}

/// Spotify leads away from its page for signing in once that is done.
fn is_signed_in(address: &str) -> bool {
    let done = |page: &str| address.starts_with(page);
    done(WEBSITE)
        || done("https://accounts.spotify.com/") && address.contains("/status")
        || done("https://www.spotify.com/") && address.contains("/account")
}

fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_owned())
}

fn clock_ms() -> f64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0.0, |d| d.as_millis() as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signing_in_is_over_when_spotify_leads_away_from_it() {
        assert!(is_signed_in("https://open.spotify.com/"));
        assert!(is_signed_in("https://accounts.spotify.com/en/status"));
        for still in [
            SIGN_IN,
            "https://www.spotify.com/us/signup?forward_url=https%3A%2F%2Fopen.spotify.com",
            "https://accounts.google.com/o/oauth2",
            "https://open.spotify.com.example.com/",
        ] {
            assert!(!is_signed_in(still), "{still}");
        }
    }

    #[test]
    fn a_song_is_over_only_at_its_end() {
        let old = Now {
            uri: "a".into(),
            duration: 200_000.0,
            paused: false,
            position: 197_000.0,
            at: 0.0,
        };
        let stopped = |position, at| Now {
            paused: true,
            position,
            at,
            ..old.clone()
        };
        assert!(is_over(&old, &stopped(0.0, 3000.0)));
        assert!(is_over(&old, &stopped(200_000.0, 3000.0)));
        assert!(!is_over(&old, &stopped(197_100.0, 100.0)));
        assert!(!is_over(
            &Now {
                paused: true,
                ..old.clone()
            },
            &stopped(200_000.0, 9.0)
        ));
        let middle = Now {
            position: 50_000.0,
            ..old.clone()
        };
        assert!(!is_over(&middle, &stopped(0.0, 3000.0)));
    }

    #[test]
    fn only_what_the_clock_cant_tell_is_passed_on() {
        let old = Now {
            uri: "a".into(),
            duration: 200_000.0,
            paused: false,
            position: 10_000.0,
            at: 0.0,
        };
        let later = |position, at| Now {
            position,
            at,
            ..old.clone()
        };
        assert!(!differs(&old, &later(12_100.0, 2000.0)));
        assert!(differs(&old, &later(60_000.0, 2000.0)));
        let paused = Now {
            paused: true,
            ..later(12_000.0, 2000.0)
        };
        assert!(differs(&old, &paused));
    }

    #[test]
    fn the_page_and_its_words_understand_each_other() {
        let word = r#"{"kind":"update","uri":"spotify:track:a","position":1.5,"duration":2,"paused":false,"buffering":false}"#;
        assert!(matches!(
            serde_json::from_str(word),
            Ok(Word::Update { paused: false, .. })
        ));
        for kind in ["here", "ready", "started", "update"] {
            assert!(PAGE.contains(&format!("kind: '{kind}'")), "{kind}");
        }
        assert_eq!(quoted("a\"</script>"), r#""a\"</script>""#);
    }

    #[test]
    fn popups_are_only_for_signing_in() {
        assert!(is_sign_in("https://accounts.google.com/o/oauth2"));
        assert!(!is_sign_in("https://accounts.google.com.example.com/"));
        assert!(!is_sign_in("https://example.com/accounts.google.com/"));
    }
}
