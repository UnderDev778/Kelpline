//! Spotify's own small player, which is made for websites and also plays whole songs for
//! Free accounts. It is a page of Spotify's that is shown unchanged, in a web view that
//! comes with Windows. Which song comes next is decided here, unless a whole playlist of
//! Spotify's is in the player.
//!
//! It is not put inside a page of Kelpline's: the browser would then hold back Spotify's
//! cookies as those of another site, and the player would think that nobody is signed in
//! and only give previews. `listen.js` passes on what it says.
//!
//! Signing in happens on Spotify's own page, in a second web view that is there only for
//! that. The same one shows the page for making the user's own entry with Spotify, which
//! `fill_in.js` fills in, and the page for agreeing to it. Everything here lives on one
//! thread with a message loop, because web views do.

mod window;

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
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
    auth::REGISTERED_REDIRECT,
    line_up::LineUp,
    soloist::protocol::{
        Command, Entity, Event, Options, PlaybackState, Position, QueueEntry, QueueSource,
        RepeatMode, Status,
    },
};
use kelp_windows::volume::{self, Whose};
use serde::Deserialize;
use wry::{
    MemoryUsageLevel, NewWindowResponse, WebContext, WebView, WebViewBuilder, WebViewExtWindows,
};

pub use window::Place;
use window::{Host, Turn};

const LISTEN: &str = include_str!("listen.js");
const FILL_IN: &str = include_str!("fill_in.js");
const EMPTY: &str = "about:blank";
const SIGN_IN: &str =
    "https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F";
const WEBSITE: &str = "https://open.spotify.com/";
/// Where people make an entry of their own, and where all of theirs are listed.
const DASHBOARD: &str = "https://developer.spotify.com/dashboard";
const PRESS_PLAY: &str = "Spotify's player didn't start. Press play in it, under the song.";
/// How long a song may take to start.
const PATIENCE_MS: f64 = 9000.0;
/// Previews are half a minute at most, and hardly any song is that short.
const PREVIEW_MS: f64 = 31_000.0;
/// A song that stops this close to its end is over.
const END_MS: f64 = 2500.0;
/// Going back this far into a song starts it again instead.
const AGAIN_MS: f64 = 4000.0;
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
    /// Leaves out this many of the songs that follow, and plays the one after them.
    Jump(usize),
    /// Puts a whole playlist or album of Spotify's in the player, which goes through it
    /// by itself.
    Open(String),
    /// Opens the page of Spotify's that is for this.
    Visit(Errand),
    /// Closes it.
    Leave,
    /// Loads what is in the player once more, as after signing in.
    Again,
    /// The colour around the player, as `#rrggbb`.
    Colour(String),
    /// Whether nobody looks at the window. The player then gets by with less memory.
    Rest(bool),
    /// Takes the keyboard back from the web views.
    Focus,
    /// Signs out of Spotify's website and removes all it has stored.
    Forget,
}

/// What someone does on one of Spotify's own pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Errand {
    /// Signing in to its website, for whole songs.
    SignIn,
    /// Making an entry of their own, which Spotify asks for before it shows playlists.
    MakeApp,
    /// Agreeing, at this address, to what Kelpline may do.
    Agree(String),
}

pub enum Heard {
    Event(Event),
    /// Only half a minute of a song is played, as for people who aren't signed in.
    Preview,
    SignedIn,
    /// The user's own entry is there, and this is its client ID.
    Made(String),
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

/// What the player says.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Word {
    Ready {
        page: String,
    },
    /// These two come from the web views and not from the page.
    #[serde(skip)]
    Link(String),
    #[serde(skip)]
    SignedIn,
    Update {
        page: String,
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

/// One of Spotify's pages that someone does something on.
struct Site {
    view: WebView,
    host: Host,
    errand: Errand,
    /// Whether they were sent on to the empty form since they last signed in.
    led: Rc<Cell<bool>>,
}

/// What was asked about, and what Spotify said.
type Answer = (String, Option<About>);

struct Player<'a> {
    parent: isize,
    context: WebContext,
    small: Option<(WebView, Host)>,
    site: Option<Site>,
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
    /// Where that is noted.
    note: PathBuf,
    /// Whether the song should start as soon as the player is there.
    starts: bool,
    /// Since when it should be playing.
    pressed: Option<f64>,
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
        note: folder.with_extension("volume"),
        starts: false,
        pressed: None,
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
        let _ = fs::remove_file(&player.note);
    }
    ended
}

/// The volume that Windows had for web views before Kelpline changed it. It is noted in a
/// file until it is put back: if Kelpline was ended by force the last time, what Windows
/// says `now` is only what Kelpline had set.
fn volume_before(note: &Path, now: f64) -> f64 {
    let noted = fs::read_to_string(note).ok();
    if let Some(before) = noted.and_then(|n| n.trim().parse().ok()) {
        return before;
    }
    let _ = fs::write(note, format!("{now:.0}"));
    now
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
        let Some(now) = volume::read(Whose::ChildOf(browser)) else {
            return true;
        };
        self.old_volume = Some(volume_before(&self.note, now));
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
            Ask::Site(place) => self.site.iter().for_each(|site| site.host.put(place)),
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
            Ask::Jump(over) => {
                self.line.pass_over(over);
                return Ok(self.go_on_to_next());
            }
            Ask::Queue(song) => {
                self.line.push(song);
                if self.wanted.is_none() {
                    let song = self.line.forward();
                    return Ok(self.play(song));
                }
                return Ok(self.say_upcoming());
            }
            Ask::Visit(errand) => self.make_site(errand)?,
            Ask::Leave => self.site = None,
            Ask::Again => {
                if let Some(uri) = self.wanted.clone() {
                    self.put(uri);
                }
            }
            Ask::Colour(colour) => {
                self.colour = colour;
                if let Some((small, _)) = &self.small {
                    let _ = small.set_background_color(rgba(&self.colour));
                }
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
            Command::Pause => self.press("pause"),
            Command::Seek { position_ms } => self.seek(position_ms / 1000),
            Command::SetVolume { volume } => {
                if let Some(browser) = self.browser() {
                    volume::set(Whose::ChildOf(browser), volume.percent());
                }
                return self.say_state();
            }
            Command::Play { uri: None } if self.now.is_some() => self.press("resume"),
            Command::Play { uri: None } => {
                if let Some(uri) = self.wanted.clone() {
                    self.put(uri);
                }
            }
            Command::SkipNext => return self.go_on_to_next(),
            Command::SkipPrev => {
                let far = self
                    .now
                    .as_ref()
                    .is_some_and(|now| now.where_at(clock_ms()) > AGAIN_MS);
                if far {
                    self.seek(0);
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

    /// Puts this in the player, which starts it when it is ready.
    fn put(&mut self, uri: String) {
        (self.now, self.pressed, self.starts) = (None, None, true);
        if let Some((small, _)) = &self.small {
            let _ = small.load_url(&player_of(&uri));
        }
        self.wanted = Some(uri);
    }

    /// Whether this page of the player is the one with what belongs in it now.
    fn is_for(&self, page: &str) -> bool {
        let wanted = self.wanted.as_deref().map(player_of);
        wanted.is_some_and(|address| address.ends_with(page))
    }

    fn play(&mut self, song: Option<Track>) -> bool {
        let Some(song) = song else {
            return self.say_state() && self.say_upcoming();
        };
        let uri = song.uri.clone();
        if song.name.is_empty() {
            self.look_up(&uri);
        }
        self.song = Some(song);
        if is_playable(&uri) {
            self.put(uri);
        }
        self.say_state() && self.say_upcoming()
    }

    fn go_on_to_next(&mut self) -> bool {
        let song = self.line.forward();
        if song.is_none() {
            // The end of the list. It waits at its first song.
            self.press("pause");
            self.song = self.line.current().or(self.song.take());
            self.wanted = self.song.as_ref().map(|song| song.uri.clone());
            // The next press on play begins the list again.
            self.now = None;
        }
        self.play(song)
    }

    fn forget(&mut self) -> Result<(), String> {
        (self.site, self.wanted, self.song) = (None, None, None);
        self.line.set(Vec::new(), 0);
        if self.small.is_none() {
            self.make_small()?;
        }
        if let Some((small, _)) = &self.small {
            small.clear_all_browsing_data().map_err(browser_problem)?;
            let _ = small.load_url(EMPTY);
        }
        self.now = None;
        Ok(())
    }

    /// Gives the player one of the commands of Spotify's iFrame API.
    fn tell_player(&self, command: &str) {
        if let Some((small, _)) = &self.small {
            let _ = small.evaluate_script(&format!("postMessage({command}, location.origin)"));
        }
    }

    fn press(&self, what: &str) {
        self.tell_player(&format!("{{ command: '{what}' }}"));
    }

    fn seek(&self, seconds: u64) {
        self.tell_player(&format!("{{ command: 'seek', timestamp: {seconds} }}"));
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
            .with_initialization_script(LISTEN)
            .with_background_color(rgba(&self.colour))
            .with_url(self.wanted.as_deref().map_or(EMPTY.to_owned(), player_of))
            .with_navigation_handler(|url| url == EMPTY || url.starts_with(&player_of("")))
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

    fn make_site(&mut self, errand: Errand) -> Result<(), String> {
        self.site = None;
        let host = Host::new(self.parent)?;
        let words = self.words.clone();
        let led = Rc::new(Cell::new(true));
        let signs_in = led.clone();
        let (first, signing_in) = (page_for(&errand), errand == Errand::SignIn);
        let agreeing = matches!(errand, Errand::Agree(_));
        let mut site = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_url(first)
            .with_navigation_handler(move |url| {
                let address = real(url.clone());
                if signing_in && is_signed_in(&address) {
                    // Nothing of the website itself is needed.
                    words.borrow_mut().push(Word::SignedIn);
                    return false;
                }
                if address.starts_with("https://accounts.spotify.com/") {
                    signs_in.set(false);
                }
                // The answer comes back to Kelpline, which listens on this PC.
                let local = agreeing || cfg!(feature = "screen-check");
                url.starts_with("https://")
                    || url == EMPTY
                    || (local && url.starts_with("http://127.0.0.1:"))
            })
            // Signing in with another account opens a small window for it.
            .with_new_window_req_handler(|url, _| match is_sign_in(&url) {
                true => NewWindowResponse::Allow,
                false => NewWindowResponse::Deny,
            });
        if errand == Errand::MakeApp {
            site = site.with_initialization_script(form_filler());
        }
        self.site = Some(Site {
            view: site.build(&host).map_err(browser_problem)?,
            host,
            errand,
            led,
        });
        Ok(())
    }

    /// Looks where the page for making an entry has got to. It changes its address without
    /// loading anything, so it has to be asked.
    fn follow_making(&mut self) -> bool {
        let Some(site) = self.site.as_ref().filter(|s| s.errand == Errand::MakeApp) else {
            return true;
        };
        let address = real(site.view.url().unwrap_or_default());
        if let Some(id) = made_at(&address) {
            let id = id.to_owned();
            // It is told once. Kelpline goes on to the next page by itself.
            self.site = None;
            return (self.tell)(Heard::Made(id));
        }
        // After signing in Spotify shows the list of entries, and not the form. Whoever
        // goes back to the list from there wants one that they have already.
        if is_list(&address) && !site.led.replace(true) {
            let _ = site.view.load_url(&page_for(&Errand::MakeApp));
        }
        true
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
        if tick && self.pressed.is_some_and(|at| clock_ms() - at > PATIENCE_MS) {
            self.pressed = None;
            let message = PRESS_PLAY.to_owned();
            if !(self.tell)(Heard::Event(Event::Error { message })) {
                return false;
            }
        }
        !tick || (self.follow_making() && self.meet_volume())
    }

    fn hear(&mut self, word: Word) -> bool {
        match word {
            Word::SignedIn => (self.tell)(Heard::SignedIn),
            Word::Ready { page } => {
                if self.is_for(&page) && std::mem::take(&mut self.starts) {
                    self.press("play");
                    self.pressed = Some(clock_ms());
                }
                true
            }
            Word::Link(address) => (self.tell)(Heard::Link(address)),
            // The page of the song before says a last word while the next one loads.
            Word::Update { page, .. } if !self.is_for(&page) => true,
            Word::Update {
                uri,
                position,
                duration,
                paused,
                buffering,
                ..
            } => {
                let playing = uri.or_else(|| self.wanted.clone()).unwrap_or_default();
                // Spotify may play the same song from another record, with another address.
                let uri = match &self.song {
                    Some(song) if !is_ad(&playing) => song.uri.clone(),
                    _ => playing,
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
        if !new.paused {
            self.pressed = None;
        }
        let over = self.song.is_some() && self.now.as_ref().is_some_and(|old| is_over(old, &new));
        if over {
            if self.line.repeat() == RepeatMode::Track {
                self.seek(0);
                self.press("resume");
                return true;
            }
            return self.go_on_to_next();
        }
        if self.song.is_none() && !is_ad(&new.uri) {
            self.look_up(&new.uri);
        }
        let short = new.duration <= PREVIEW_MS && !is_ad(&new.uri) && !new.paused;
        let warn = short && self.warned.as_ref() != Some(&new.uri);
        let song = new.uri.clone();
        self.now = Some(new);
        if !self.say_state() {
            return false;
        }
        if !warn {
            return true;
        }
        self.warned = Some(song);
        (self.tell)(Heard::Preview)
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

    /// Fills in the name and cover of a song that was only known by its address.
    fn with_name(&self, song: Track) -> Track {
        match self.known.get(&song.uri).filter(|_| song.name.is_empty()) {
            Some(about) => Track {
                name: about.name.clone(),
                image: about.image.clone(),
                ..song
            },
            None => song,
        }
    }

    fn say_state(&mut self) -> bool {
        let Some(wanted) = &self.wanted else {
            return true;
        };
        if let Some(browser) = self.browser() {
            self.volume = volume::read(Whose::ChildOf(browser)).or(self.volume);
        }
        let now = self.now.as_ref();
        let ad = now.filter(|now| is_ad(&now.uri)).map(|now| Track {
            uri: now.uri.clone(),
            name: "Advertisement".to_owned(),
            ..Track::default()
        });
        let listed = self.song.is_some();
        let seeks = now.is_some() && ad.is_none();
        let song = self.song.clone().map(|song| self.with_name(song));
        let track = ad.or(song).or_else(|| {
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
        let can = [
            ("pause", playing),
            ("play", !playing),
            ("seek", seeks),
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

/// Where an errand begins. Checks have a website of their own, so that nothing real is
/// touched.
fn page_for(errand: &Errand) -> String {
    #[cfg(feature = "screen-check")]
    if let Ok(site) = std::env::var("KELPLINE_CHECK_SITE") {
        return match errand {
            Errand::SignIn => site + "/login",
            Errand::MakeApp => site + "/dashboard/create",
            Errand::Agree(address) => address.replace(
                "https://accounts.spotify.com/authorize",
                &(site + "/authorize"),
            ),
        };
    }
    match errand {
        Errand::SignIn => SIGN_IN.to_owned(),
        Errand::MakeApp => format!("{DASHBOARD}/create"),
        Errand::Agree(address) => address.clone(),
    }
}

/// What fills in the form for an entry. Spotify's terms and the button stay the user's.
fn form_filler() -> String {
    let form = page_for(&Errand::MakeApp);
    let words = serde_json::json!({
        "form": form,
        "name": "Kelpline",
        "description": "Shows my playlists in Kelpline on my PC.",
        "redirect": REGISTERED_REDIRECT,
    });
    format!("({FILL_IN})({words});")
}

/// The client ID in the address of someone's own entry. Nothing else is one.
fn made_at(address: &str) -> Option<&str> {
    let rest = address.strip_prefix(DASHBOARD)?.strip_prefix('/')?;
    let id = rest.split(['/', '?', '#']).next()?;
    let plain = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
    (id.len() == 32 && id.bytes().all(plain)).then_some(id)
}

fn is_list(address: &str) -> bool {
    let rest = address.strip_prefix(DASHBOARD);
    rest.is_some_and(|rest| matches!(rest.split(['?', '#']).next(), Some("" | "/")))
}

/// Spotify's player with this in it. Without anything it is what all of them begin with.
fn player_of(uri: &str) -> String {
    let mut site = "https://open.spotify.com".to_owned();
    #[cfg(feature = "screen-check")]
    if let Ok(stand_in) = std::env::var("KELPLINE_CHECK_SITE") {
        site = stand_in;
    }
    let path = uri
        .strip_prefix("spotify:")
        .unwrap_or(uri)
        .replace(':', "/");
    site.push_str("/embed/");
    site + &path
}

/// A colour written as `#rrggbb`.
fn rgba(colour: &str) -> (u8, u8, u8, u8) {
    let part = |from: usize| {
        let digits = colour.get(from..from + 2);
        digits
            .and_then(|d| u8::from_str_radix(d, 16).ok())
            .unwrap_or(0)
    };
    (part(1), part(3), part(5), 255)
}

/// Free accounts hear advertisements between songs, which come from Spotify's player.
fn is_ad(uri: &str) -> bool {
    uri.starts_with("spotify:ad:")
}

fn real(address: String) -> String {
    #[cfg(feature = "screen-check")]
    if let Ok(site) = std::env::var("KELPLINE_CHECK_SITE") {
        let sign_in = address.replace(
            &format!("{site}/login"),
            "https://accounts.spotify.com/login",
        );
        let dashboard = sign_in.replace(&format!("{site}/dashboard"), DASHBOARD);
        return dashboard.replace(&site, "https://open.spotify.com");
    }
    address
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

fn clock_ms() -> f64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0.0, |d| d.as_millis() as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_volume_before_survives_an_end_by_force() {
        let note = std::env::temp_dir().join(format!("kelp-volume-{}", std::process::id()));
        let _ = fs::remove_file(&note);
        assert_eq!(volume_before(&note, 100.0), 100.0);
        // Kelpline had set 30 and was killed.
        assert_eq!(volume_before(&note, 30.0), 100.0);
        fs::remove_file(&note).unwrap();
        assert_eq!(volume_before(&note, 45.0), 45.0);
        fs::remove_file(&note).unwrap();
    }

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
    fn a_made_entry_is_known_by_its_address() {
        let id = "0123456789abcdef0123456789abcdef";
        for page in ["", "/", "/settings", "?new=1"] {
            assert_eq!(made_at(&format!("{DASHBOARD}/{id}{page}")), Some(id));
        }
        for other in [
            DASHBOARD.to_owned(),
            format!("{DASHBOARD}/create"),
            format!("{DASHBOARD}/{id}0"),
            format!("{DASHBOARD}/{}", id.to_uppercase()),
            format!("https://developer.spotify.com.example.com/dashboard/{id}"),
            format!("https://example.com/{DASHBOARD}/{id}"),
        ] {
            assert_eq!(made_at(&other), None, "{other}");
        }
        assert!(is_list(DASHBOARD) && is_list(&format!("{DASHBOARD}/?from=login")));
        assert!(!is_list(&format!("{DASHBOARD}/create")));
    }

    #[test]
    fn the_form_is_filled_in_only_where_it_is() {
        let script = form_filler();
        assert!(script.contains(REGISTERED_REDIRECT));
        assert!(script.contains("https://developer.spotify.com/dashboard/create"));
        // Agreeing and saving stay with the user.
        assert!(!script.contains("submit"));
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
    fn the_player_and_its_words_are_understood() {
        let word = r#"{"kind":"update","page":"/embed/track/a","uri":"spotify:track:a","position":1.5,"duration":2,"paused":false,"buffering":false}"#;
        let understood = serde_json::from_str(word);
        assert!(matches!(understood, Ok(Word::Update { paused: false, .. })));
        for kind in ["ready", "update"] {
            assert!(LISTEN.contains(&format!("kind: '{kind}'")), "{kind}");
        }
        assert_eq!(
            player_of("spotify:track:a"),
            "https://open.spotify.com/embed/track/a"
        );
        assert!("https://open.spotify.com/embed/track/a".starts_with(&player_of("")));
        assert_eq!(rgba("#10ff08"), (16, 255, 8, 255));
        assert!(is_ad("spotify:ad:x") && !is_ad("spotify:track:ad"));
    }

    #[test]
    fn popups_are_only_for_signing_in() {
        assert!(is_sign_in("https://accounts.google.com/o/oauth2"));
        assert!(!is_sign_in("https://accounts.google.com.example.com/"));
        assert!(!is_sign_in("https://example.com/accounts.google.com/"));
    }
}
