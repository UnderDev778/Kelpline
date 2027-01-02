//! The main window's state: the account, the player, the colours and what is open.

mod artist;
mod auto;
mod bar;
mod bring;
mod browse;
mod collection;
mod files;
mod glide;
mod home;
mod keepsake;
mod looks;
mod lyrics;
mod menu;
mod mini;
mod options;
mod playback;
mod quality;
mod queue;
mod renew;
mod scene;
mod scroll;
mod search;
mod small;
mod speakers;
mod stage;
mod terms;
mod tuner;
mod view;
mod visit;
mod welcome;
mod widgets;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use gpui::{
    AnyWindowHandle, Bounds, Context, Entity as Handle, Focusable, ListAlignment, ListState,
    PathPromptOptions, Pixels, RenderImage, SharedString, Window, prelude::*,
};
use kelp_embed::Errand;
use kelp_sound::{Booster, Shaping};
use kelp_spotify::{
    account::{self, ConnectError, Connection},
    api::{ApiError, Profile, Start},
    auth::{AuthError, ClientId, PendingSignIn},
    soloist::{
        client::{DEVICE_NAME, Player, PlayerError, Voice, default_data_dir, save_key},
        own,
        protocol::{Command, Entity as Song, Event},
    },
};
use kelp_windows::official::{self, Heard};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::{
    apo,
    install::{self, Spots},
    media::Media,
    outside,
    palette::{Fade, Tones},
    pictures::{self, Pictures},
    player::{NowPlaying, now_ms},
    settings::{Last, Movement, Output, Settings, jot},
    shape::{Shape, set_shape, shape},
    text_input::{Changed, TextInput},
    theme::Theme,
};
use auto::Auto;
use bring::Draft;
use browse::Place;
use files::Files;
use home::Home;
use lyrics::Verses;
use menu::Menu;
use options::Section;
use playback::{Sleep, voice_of};
use renew::Renewal;
use scene::Turns;
use scroll::Scroll;
use search::Search;
use small::Small;
use speakers::Speakers;
pub use stage::Stage;
use tuner::Tuner;
use view::{Measured, Panes, Slides, cover_of};
use visit::Visit;
use welcome::{Assist, Step};

gpui::actions!(
    kelpline,
    [
        FocusSearch,
        GoBack,
        GoHome,
        OpenOptions,
        OpenQueue,
        OpenLyrics,
        TogglePlay,
        NextSong,
        PreviousSong,
        Forward,
        Backward,
        Louder,
        Quieter,
        Mute,
        Shuffle,
        Repeat,
        Like,
        MiniPlayer,
        Equaliser,
        Escape,
        Quit
    ]
);

/// Where Spotify itself shows which plan someone has.
const PLAN_URL: &str = "https://www.spotify.com/account/overview/";
const DASHBOARD_URL: &str = "https://developer.spotify.com/dashboard";
/// Opens Spotify's own app, if this PC has it.
/// Where people make an entry of their own.
const CREATE_URL: &str = "https://developer.spotify.com/dashboard/create";
const SPOTIFY_APP: &str = "spotify:";
const SOLOIST_URL: &str = "https://developer.spotify.com/documentation/soloist";

/// Long enough to find a password and a code sent by email.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(900);
const PLAYER_START_TIMEOUT: Duration = Duration::from_secs(15);
/// How long Soloist gets to sign in again before the user is asked to help.
const SIGN_BACK_IN: Duration = Duration::from_secs(20);
/// How long the small player's browser may take to close at the end.
const SMALL_ENDS: Duration = Duration::from_millis(1500);
const NOTICE_TIME: Duration = Duration::from_secs(8);
/// Settings are written once they have been left alone for this long.
const SAVE_PAUSE: Duration = Duration::from_millis(700);
/// A device that has just signed in takes a moment to reach Spotify's list.
const DEVICE_TRIES: u32 = 8;
/// How often a click is tried before only its song is played.
const USUAL_TRIES: u32 = 2;
/// How many songs follow one that Spotify wouldn't start inside its list.
const FOLLOWING: usize = 30;
const DEVICE_PAUSE: Duration = Duration::from_secs(1);

enum Account {
    Restoring,
    SignedOut {
        problem: Option<SharedString>,
    },
    Waiting {
        cancel: Arc<AtomicBool>,
        /// Spotify's page, in case the browser didn't show it.
        page: String,
    },
    Connected(Connection),
}

/// The connection to Soloist, which lives on its own thread.
enum Link {
    Off {
        problem: Option<SharedString>,
    },
    On {
        ready: bool,
        commands: mpsc::Sender<Command>,
        cancel: Arc<AtomicBool>,
        thread: JoinHandle<()>,
    },
}

enum FromPlayer {
    Ready,
    Event(Event),
    /// The player is in another place now.
    Moved(PathBuf),
    /// What another device plays.
    Elsewhere(Event),
    /// Signing in for the small player is done.
    SignedIn,
    /// The user has made an entry of their own with Spotify, with this client ID.
    Made(String),
    /// It only plays half a minute.
    Preview,
    /// A link in it, to a page of Spotify's website.
    Link(String),
    /// The small player can't be shown.
    Failed(String),
    /// The cover that Spotify's app has for a song, in each size.
    Cover(String, Vec<(pictures::Size, Option<Arc<RenderImage>>)>),
    Ended(Option<PlayerError>),
}

pub struct Shell {
    account: Account,
    /// Who is signed in, once Spotify has said so.
    profile: Option<Profile>,
    settings: Settings,
    save_turn: u64,
    link: Link,
    /// Tells the messages of the player in use from those of an earlier one.
    link_turn: u64,
    /// Whether the player is being downloaded.
    fetching: bool,
    /// Whether there is no player that works, because it is gone or expired.
    outdated: bool,
    /// Whether an expired player was replaced already, so that this can't go on
    /// and on.
    renewed: bool,
    /// When Soloist last became ready, or was last signed in.
    link_since: Instant,
    /// The options Soloist was started with.
    voice: Voice,
    small: Small,
    /// One of Spotify's own pages, while it is open.
    visit: Option<Visit>,
    speakers: Speakers,
    /// The song that was pressed in the queue, until the player is there.
    jump: Option<String>,
    verses: Verses,
    /// Whether Kelpline is closing.
    ending: bool,
    /// Kelpline's window, as Windows knows it.
    handle: Option<isize>,
    /// A song that Spotify's app only gave the name of, and what Spotify knows about it.
    known: Option<(String, Option<Song>)>,
    /// What to go on with once Soloist is back.
    resume: Option<Last>,
    booster: Option<Booster>,
    /// While Equalizer APO is being set up.
    setting_up: bool,
    /// Whether Spotify keeps the choice of the quality for this account itself.
    quality_kept: bool,
    /// Its installer, if Kelpline came with one.
    installer: Option<PathBuf>,
    shaping: Option<Shaping>,
    /// How often in a row it couldn't be changed.
    shape_tries: u32,
    outputs: Vec<Output>,
    media: Option<Media>,
    now: NowPlaying,
    /// What the player that isn't on last reported.
    aside: NowPlaying,
    files: Files,
    /// Whether files play, and not Spotify.
    on_files: bool,
    ticking: bool,
    /// The playing song, and whether the user likes it.
    liked: Option<(String, bool)>,
    /// The volume to go back to.
    muted: Option<u16>,
    sleep: Option<Sleep>,
    /// How many songs in a row were passed over.
    skips: u32,
    /// Whether Spotify is being asked to start a song, and what to start next.
    starting: bool,
    queued: Option<(Start, u64)>,
    /// Something to tell the user in the player bar for a few seconds.
    notice: Option<SharedString>,
    notice_turn: u64,
    /// Whether the terms are unfolded.
    reading: bool,
    /// Whether the other ways to music are unfolded.
    more_ways: bool,
    /// Where the welcome is, while it shows.
    welcome: Option<Step>,
    /// Kelpline setting itself up, while it does.
    auto: Option<Auto>,
    /// The guided setup of Spotify, while it is going on.
    assist: Option<Assist>,
    /// Whether the program that runs is the one in the Start menu.
    installed: bool,
    /// Where Kelpline is to be opened from, as chosen in the welcome or the settings.
    spots: Spots,

    colours: Fade,
    tones: Tones,
    /// The cover the current colours came from.
    painted: Option<String>,

    panes: Panes,
    home: Home,
    /// The newer version of Kelpline, if there is one.
    renewal: Renewal,
    menu: Option<Menu>,
    mini: Option<AnyWindowHandle>,
    section: Section,
    /// Counts the sections shown, so that each comes in anew.
    section_turn: u64,
    tuner: Tuner,
    /// The setting that was looked for, which stands out on its page.
    sought: Option<&'static str>,
    /// The library and the card on their way open or closed.
    slides: Slides,
    /// The switch that was pressed last, and a count of the presses.
    flipped: Option<(&'static str, u64)>,
    /// Where each slider is, and the one that is being dragged.
    sliders: RefCell<HashMap<&'static str, Measured>>,
    held: Rc<Cell<Option<&'static str>>>,
    /// A value that is applied once its slider is let go.
    pending: Option<(&'static str, f32)>,

    place: Place,
    /// Earlier pages, the most recent last.
    back: Vec<Place>,
    page_id: u64,
    search_box: Handle<TextInput>,
    /// Looks inside the open playlist or album.
    find_box: Handle<TextInput>,
    /// Looks for a setting.
    seek_box: Handle<TextInput>,
    /// Names a new playlist or a saved look.
    name_box: Handle<TextInput>,
    draft: Draft,
    search: Option<Search>,
    search_turn: u64,
    results_list: ListState,
    line_place: Measured,
    scroll: Scroll,
    /// The open page: its size in the design's units, and where it is.
    page_width: f32,
    page_height: f32,
    page_place: Measured,
    /// Where the playing song's row is on screen. Only stage.rs draws there.
    beat_places: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    /// Where the record or the tape of the card is, and whether it can be seen.
    turns: Rc<Cell<Turns>>,
    turns_shown: Cell<bool>,
    volume_place: Measured,
    /// How many of the screen's pixels one of the design's is wide.
    dots: f32,
    /// Drawing only borrows the window, but has to note which pictures it used.
    pictures: RefCell<Pictures>,
}

/// Whether starting a song could work in a moment. Right after signing in, Spotify
/// answers in several ways that all mean it hasn't noticed the device yet.
fn worth_another_try(result: &Result<(), ApiError>, patient: bool) -> bool {
    match result {
        Err(ApiError::DeviceMissing | ApiError::Status(500..) | ApiError::Network(_)) => true,
        Err(ApiError::PlayRefused | ApiError::NotFound) => patient,
        _ => false,
    }
}

/// Another second of the song has passed. Only what shows a clock is drawn again.
struct Second;

impl gpui::EventEmitter<Second> for Shell {}

/// The words of the song have moved on a little. Only their page is drawn again.
struct Frame;

impl gpui::EventEmitter<Frame> for Shell {}

impl Shell {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async { account::restore() }).await;
            this.update(cx, |this, cx| this.settle(result, cx)).ok();
        })
        .detach();
        // Closing the window ends the shell before the app quits, and quitting
        // doesn't wait for other threads. Without this, Soloist would play on.
        cx.on_release(|this, _| this.finish()).detach();
        cx.on_app_quit(|this, _| {
            this.finish();
            async {}
        })
        .detach();

        let settings = Settings::load();
        set_shape(Shape::from(&settings.look));
        cx.set_reduce_motion(settings.look.movement == Movement::Off);
        let tones = Tones::default();
        let palette = tones.palette(&settings.look);
        let theme = Theme::from(palette);
        let search_box = cx.new(|cx| TextInput::new("Search for music", theme, cx));
        cx.subscribe(&search_box, |this, _, Changed(text), cx| {
            this.search_changed(text, cx)
        })
        .detach();
        let find_box = cx.new(|cx| TextInput::new("Find in this list", theme, cx));
        cx.subscribe(&find_box, |this, _, Changed(text), cx| {
            this.find_changed(text, cx)
        })
        .detach();
        let seek_box = cx.new(|cx| TextInput::new("Find a setting", theme, cx));
        cx.subscribe(&seek_box, |_, _, _: &Changed, cx| cx.notify())
            .detach();
        let name_box = cx.new(|cx| TextInput::new("Give it a name", theme, cx));
        let mut shell = Self {
            account: Account::Restoring,
            voice: voice_of(&settings.sound),
            settings,
            save_turn: 0,
            link: Link::Off { problem: None },
            link_turn: 0,
            link_since: Instant::now(),
            fetching: false,
            outdated: false,
            renewed: false,
            small: Small::default(),
            speakers: Speakers::default(),
            jump: None,
            verses: Verses::default(),
            ending: false,
            handle: None,
            known: None,
            resume: None,
            booster: None,
            setting_up: false,
            quality_kept: false,
            installer: apo::installer(),
            shaping: None,
            shape_tries: 0,
            outputs: Vec::new(),
            media: None,
            now: NowPlaying::default(),
            aside: NowPlaying::default(),
            files: Files::default(),
            on_files: false,
            ticking: false,
            liked: None,
            muted: None,
            sleep: None,
            skips: 0,
            starting: false,
            queued: None,
            notice: None,
            notice_turn: 0,
            reading: false,
            more_ways: false,
            visit: None,
            welcome: None,
            auto: None,
            assist: None,
            installed: install::spots().any(),
            spots: match install::spots() {
                now if now.any() => now,
                _ => Spots::USUAL,
            },
            colours: Fade::new(palette),
            tones,
            painted: None,
            panes: Panes::new(cx),
            home: Home::default(),
            renewal: Renewal::default(),
            menu: None,
            mini: None,
            section: Section::default(),
            section_turn: 0,
            tuner: Tuner::default(),
            sought: None,
            slides: Slides::default(),
            profile: None,
            flipped: None,
            sliders: RefCell::default(),
            held: Rc::default(),
            pending: None,
            place: Place::Home,
            back: Vec::new(),
            page_id: 0,
            search_box,
            find_box,
            seek_box,
            name_box,
            draft: Draft::default(),
            search: None,
            search_turn: 0,
            results_list: ListState::new(0, ListAlignment::Top, gpui::px(240.0)),
            line_place: Measured::default(),
            scroll: Scroll::default(),
            page_width: 800.0,
            page_height: 600.0,
            page_place: Measured::default(),
            beat_places: Rc::default(),
            turns: Rc::default(),
            turns_shown: Cell::default(),
            volume_place: Measured::default(),
            pictures: RefCell::default(),
            dots: 1.0,
        };
        if !shell.settings.music.is_empty() {
            shell.read_files(cx);
        }
        if shell.is_new() {
            shell.welcome(cx);
        }
        shell.look_by_itself(cx);
        shell.look_for_booster();
        // Undoes a boost that a crash may have left behind.
        shell.shape_sound(cx);
        if shell.settings.through_app {
            shell.follow_app(cx);
        } else if shell.settings.small_player {
            // It needs the window, which comes with `attach`.
        } else if let Some(exe) = shell.settings.soloist.clone() {
            shell.start_player(exe, cx);
        }
        shell
    }

    /// Connects the media keys, which belong to a window.
    fn attach(&mut self, window: &Window, cx: &mut Context<Self>) {
        let handle = HasWindowHandle::window_handle(window).map(|h| h.as_raw());
        if let Ok(RawWindowHandle::Win32(handle)) = handle {
            self.handle = Some(handle.hwnd.get());
        }
        if self.settings.small_player {
            self.follow_small(cx);
        }
        let (heard, keys) = async_channel::unbounded();
        self.media = Media::new(window, move |event| {
            let _ = heard.send_blocking(event);
        });
        cx.spawn(async move |this, cx| {
            while let Ok(event) = keys.recv().await {
                if this
                    .update(cx, |this, cx| this.media_key(event, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
    }

    /// Leaves nothing playing, boosted or unsaved. Doing it twice is harmless.
    fn finish(&mut self) {
        self.ending = true;
        self.remember_moment();
        self.stop_player();
        self.rest_sound();
        self.save_settings();
    }

    /// Shows and saves whatever the user has just changed.
    fn settings_changed(&mut self, cx: &mut Context<Self>) {
        let look = &self.settings.look;
        let wanted = Shape::from(look);
        cx.set_reduce_motion(look.movement == Movement::Off);
        let palette = self.tones.palette(look);
        // A slider that is being dragged should be followed at once.
        if self.held.get().is_some() {
            self.colours.jump_to(palette);
        } else {
            self.colours.go_to(palette, Instant::now());
        }
        if wanted != shape() {
            set_shape(wanted);
            self.remeasure();
        }
        self.adopt_voice(cx);
        self.files.even(self.settings.habits.even);
        self.shape_sound(cx);
        self.save_soon(cx);
        cx.notify();
    }

    /// Lists remember how tall their rows were.
    fn remeasure(&mut self) {
        self.results_list.remeasure();
        self.home.remeasure();
        for place in self.places_mut() {
            match place {
                Place::Collection(c) => c.remeasure(),
                Place::Artist(a) => a.remeasure(),
                _ => {}
            }
        }
    }

    fn save_soon(&mut self, cx: &mut Context<Self>) {
        self.save_turn += 1;
        let turn = self.save_turn;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_PAUSE).await;
            this.update(cx, |this, _| {
                if this.save_turn == turn {
                    this.save_settings();
                }
            })
            .ok();
        })
        .detach();
    }

    fn choose_player(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose soloist.exe".into()),
        };
        cx.spawn(async move |this, cx| {
            let chosen = outside::choose(options, cx).await;
            let Some(path) = chosen.into_iter().next() else {
                return;
            };
            this.update(cx, |this, cx| this.use_player(path, cx)).ok();
        })
        .detach();
    }

    fn use_player(&mut self, exe: PathBuf, cx: &mut Context<Self>) {
        let is_soloist = exe
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("soloist.exe"));
        if !is_soloist {
            self.link = Link::Off {
                problem: Some("Choose the file named soloist.exe.".into()),
            };
            return cx.notify();
        }
        self.settings.soloist = Some(exe.clone());
        (self.settings.through_app, self.settings.small_player) = (false, false);
        self.save_settings();
        self.stop_player();
        self.start_player(exe, cx);
    }

    /// Starts the player again after something about it was put right.
    fn retry_player(&mut self, cx: &mut Context<Self>) {
        if let Some(exe) = self.settings.soloist.clone() {
            self.stop_player();
            self.start_player(exe, cx);
        }
    }

    /// Downloads the player from Spotify and starts it. Whatever plays until then goes on, and
    /// stays if this fails.
    fn fetch_player(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = own::folder().filter(|_| !self.fetching) else {
            return;
        };
        if !self.is_borrowed() {
            // Its file couldn't be replaced while it runs.
            self.stop_player();
        }
        if let Some(assist) = &mut self.assist {
            assist.problem = None;
        }
        self.fetching = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_spawn(async move { own::fetch(&folder) })
                .await;
            this.update(cx, |this, cx| {
                this.fetching = false;
                match fetched {
                    Ok(exe) => {
                        this.stop_player();
                        this.now = NowPlaying::default();
                        (this.settings.through_app, this.settings.small_player) = (false, false);
                        this.settings.soloist = Some(exe.clone());
                        this.save_settings();
                        this.start_player(exe, cx);
                    }
                    Err(e) => this.keep_player(&e.to_string(), cx),
                }
            })
            .ok();
        })
        .detach();
    }

    /// Goes on with what there was, as the player couldn't be downloaded.
    fn keep_player(&mut self, problem: &str, cx: &mut Context<Self>) {
        jot(&format!("getting the player: {problem}"));
        let problem = SharedString::from(problem.to_owned());
        let old = self.settings.soloist.clone().filter(|exe| exe.exists());
        match (self.is_borrowed(), old) {
            (true, _) => {}
            (false, Some(exe)) => self.start_player(exe, cx),
            (false, None) => {
                self.link = Link::Off {
                    problem: Some(problem.clone()),
                };
            }
        }
        match &mut self.assist {
            Some(assist) => assist.problem = Some(problem),
            None => self.announce(problem, cx),
        }
        cx.notify();
    }

    /// Hands the copied key to Soloist and starts it. Kelpline doesn't keep it.
    fn paste_key(&mut self, cx: &mut Context<Self>) {
        let (Some(exe), Some(data_dir)) = (self.settings.soloist.clone(), default_data_dir())
        else {
            return;
        };
        let copied = outside::copied(cx).unwrap_or_default();
        let key = match key_in(&copied) {
            Ok(key) => key.to_owned(),
            Err(problem) => return self.announce(problem, cx),
        };
        self.stop_player();
        cx.spawn(async move |this, cx| {
            let saved = cx
                .background_spawn(async move { save_key(&exe, &data_dir, &key) })
                .await;
            this.update(cx, |this, cx| match saved {
                Ok(()) => {
                    // It opens the user's own player, so it shouldn't lie around.
                    outside::copy(String::new(), cx);
                    this.announce("The player has its key. Starting it.", cx);
                    this.retry_player(cx);
                }
                Err(e) => {
                    this.link = Link::Off {
                        problem: Some(e.to_string().into()),
                    };
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn start_player(&mut self, exe: PathBuf, cx: &mut Context<Self>) {
        if matches!(self.link, Link::On { .. }) {
            return;
        }
        let Some(data_dir) = default_data_dir() else {
            self.link = Link::Off {
                problem: Some("Windows didn't report a local data folder.".into()),
            };
            return cx.notify();
        };
        self.voice = voice_of(&self.settings.sound);
        let voice = Voice {
            volume: self.settings.sound.volume,
            ..self.voice.clone()
        };
        self.begin(
            move |inbox, outbox, cancel| {
                // Kelpline looks after its own copy, wherever this one came from.
                let moved = own::folder().and_then(|folder| own::adopt(&exe, &folder).ok());
                let exe = match moved {
                    Some(own) if own != exe => {
                        let _ = outbox.send_blocking(FromPlayer::Moved(own.clone()));
                        own
                    }
                    _ => exe,
                };
                // One that an earlier Kelpline has left behind is joined, and ends with this one.
                if own::is_own(&exe) {
                    kelp_windows::tied::take_over(&exe);
                }
                let opened = Player::open(&exe, &data_dir, &voice, PLAYER_START_TIMEOUT, cancel);
                let result = opened.and_then(|player| {
                    // It would play on if Kelpline was ended from outside.
                    if let Some(process) = player.process() {
                        kelp_windows::tied::tie(process);
                    }
                    let _ = outbox.send_blocking(FromPlayer::Ready);
                    player.run(inbox, |event| {
                        outbox.send_blocking(FromPlayer::Event(event)).is_ok()
                    })
                });
                let _ = outbox.send_blocking(FromPlayer::Ended(result.err()));
            },
            cx,
        );
    }

    /// Lets Spotify's own app play, and shows and controls that.
    fn follow_app(&mut self, cx: &mut Context<Self>) {
        self.begin(
            |inbox, outbox, cancel| {
                let _ = outbox.send_blocking(FromPlayer::Ready);
                let ended = official::run(inbox, cancel, |heard| {
                    let message = match heard {
                        Heard::Event(event) => FromPlayer::Event(event),
                        Heard::Cover(song, bytes) => {
                            use pictures::Size;
                            let sizes = [Size::Small, Size::Medium, Size::Usual, Size::Large];
                            let covers = sizes.map(|size| (size, pictures::open(&bytes, size)));
                            FromPlayer::Cover(song, covers.into())
                        }
                    };
                    outbox.send_blocking(message).is_ok()
                });
                if let Err(problem) = ended {
                    let event = Event::Error { message: problem };
                    let _ = outbox.send_blocking(FromPlayer::Event(event));
                }
            },
            cx,
        );
    }

    /// Changes who plays: Spotify's own app, or Kelpline's player.
    fn play_through_app(&mut self, on: bool, cx: &mut Context<Self>) {
        self.stop_player();
        self.now = NowPlaying::default();
        (self.resume, self.known) = (None, None);
        (self.settings.through_app, self.settings.small_player) = (on, false);
        self.save_settings();
        // Nothing stays boosted while nobody plays.
        self.shape_sound(cx);
        match self.settings.soloist.clone() {
            _ if on => self.follow_app(cx),
            Some(exe) => self.start_player(exe, cx),
            None => {}
        }
        self.use_open(cx);
        cx.notify();
    }

    /// Runs whatever plays on a thread of its own, and listens to it.
    fn begin(
        &mut self,
        work: impl FnOnce(mpsc::Receiver<Command>, async_channel::Sender<FromPlayer>, &AtomicBool)
        + Send
        + 'static,
        cx: &mut Context<Self>,
    ) {
        let (commands, inbox) = mpsc::channel();
        let (outbox, messages) = async_channel::unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        self.link_turn += 1;
        let turn = self.link_turn;
        let thread = thread::spawn({
            let cancel = cancel.clone();
            move || work(inbox, outbox, &cancel)
        });
        self.link = Link::On {
            ready: false,
            commands,
            cancel,
            thread,
        };
        cx.spawn(async move |this, cx| {
            while let Ok(message) = messages.recv().await {
                let heard = this.update(cx, |this, cx| {
                    let current = this.link_turn == turn;
                    if current {
                        this.hear(message, cx);
                    }
                    current
                });
                if !matches!(heard, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// Hears what plays Spotify, which may not be what is on.
    fn hear(&mut self, message: FromPlayer, cx: &mut Context<Self>) {
        let aside = self.on_files;
        if aside {
            std::mem::swap(&mut self.now, &mut self.aside);
        }
        let (before, was_in) = (self.moment_before(), self.now.logged_in);
        self.take_in(message, cx);
        match (was_in, self.now.logged_in) {
            _ if self.is_borrowed() => {}
            (false, true) if !self.settings.linked => {
                self.settings.linked = true;
                self.save_settings();
                self.announce("Linked. You don't need the Spotify app any more.", cx);
            }
            (true, false) => self.wait_for_link(cx),
            _ => {}
        }
        if aside {
            let started = !before.1 && self.now.is_playing();
            std::mem::swap(&mut self.now, &mut self.aside);
            if started {
                // Someone pressed play in Spotify, on a phone for example.
                self.use_files(false, cx);
            }
            return cx.notify();
        }
        self.after_hearing(before, cx);
    }

    fn take_in(&mut self, message: FromPlayer, cx: &mut Context<Self>) {
        match message {
            FromPlayer::Ready => {
                if let Link::On { ready, .. } = &mut self.link {
                    *ready = true;
                }
                self.wait_for_link(cx);
            }
            FromPlayer::Elsewhere(event) => self.now.apply(event),
            FromPlayer::Event(event) if !self.is_from_here(&event) => {}
            FromPlayer::Event(event) => {
                let event = self.recognise(event);
                self.now.apply(event);
                self.look_up_song(cx);
            }
            FromPlayer::Cover(song, covers) => {
                let mut pictures = self.pictures.borrow_mut();
                for (size, cover) in covers {
                    pictures.put((song.clone(), size), cover, cx);
                }
                drop(pictures);
                // Its colours were missing until now.
                self.painted = None;
            }
            FromPlayer::SignedIn => self.signed_in(cx),
            FromPlayer::Made(id) => self.made_app(&id, cx),
            FromPlayer::Preview => self.only_preview(cx),
            FromPlayer::Link(address) => outside::open(&address, cx),
            FromPlayer::Failed(problem) => {
                self.now = NowPlaying::default();
                self.link = Link::Off {
                    problem: Some(problem.into()),
                };
            }
            FromPlayer::Moved(exe) => {
                self.settings.soloist = Some(exe);
                self.save_settings();
            }
            FromPlayer::Ended(problem) => {
                self.now = NowPlaying::default();
                if let Some(problem) = &problem {
                    jot(&format!("the player ended: {problem}"));
                }
                let expired = matches!(problem, Some(PlayerError::Expired));
                self.outdated = expired || matches!(problem, Some(PlayerError::NotInstalled(_)));
                self.link = Link::Off {
                    problem: problem.map(|p| p.to_string().into()),
                };
                // Spotify gives each version 90 days. Its own copy is Kelpline's to
                // look after.
                let own = self.settings.soloist.as_deref().is_some_and(own::is_own);
                if expired && own && !self.renewed {
                    self.renewed = true;
                    self.fetch_player(cx);
                }
            }
        }
    }

    /// The song, and whether it plays, to compare with after something was heard.
    fn moment_before(&self) -> (Option<String>, bool) {
        let song = self.now.item().map(|i| i.uri.clone());
        (song, self.now.is_playing())
    }

    /// Does what follows from a change of what is on.
    fn after_hearing(&mut self, before: (Option<String>, bool), cx: &mut Context<Self>) {
        let (song, played) = before;
        if self.moment_before().0 != song {
            self.new_song(cx);
        }
        if played && !self.now.is_playing() {
            self.remember_moment();
            self.save_soon(cx);
        }
        self.resume_if_ready(cx);
        let own = self.on_files || !self.is_borrowed();
        if own || self.settings.small_player {
            self.remember_volume(cx);
        }
        self.note_heard(cx);
        self.shape_sound(cx);
        // Spotify's app has its own place in Windows' media controls.
        let shown = own || self.now.item().is_none();
        if let Some(media) = self.media.as_mut().filter(|_| shown) {
            media.show(&self.now, self.now.item().and_then(cover_of));
        }
        self.take_colours(cx);
        self.keep_time(cx);
        self.look_for_lyrics(cx);
        self.run_lyrics(cx);
        cx.notify();
    }

    /// Gives Soloist time to sign in by itself, and looks again after that.
    fn wait_for_link(&mut self, cx: &mut Context<Self>) {
        self.link_since = Instant::now();
        if self.settings.linked {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SIGN_BACK_IN).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
    }

    /// Whether the user has to pick Kelpline in Spotify's app, which Soloist only
    /// needs the first time.
    fn needs_link(&self) -> bool {
        let waiting = matches!(self.link, Link::On { ready: true, .. }) && !self.now.logged_in;
        waiting
            && !self.is_borrowed()
            && !(self.settings.linked && self.link_since.elapsed() < SIGN_BACK_IN)
    }

    fn paint_with(&mut self, tones: Tones) {
        let palette = tones.palette(&self.settings.look);
        self.tones = tones;
        self.colours.go_to(palette, Instant::now());
    }

    /// Fades to the colours of the playing song's cover once it has loaded.
    fn take_colours(&mut self, cx: &mut Context<Self>) {
        let cover = self.now.item().and_then(cover_of).map(str::to_owned);
        if cover == self.painted {
            return;
        }
        let Some(address) = cover else {
            self.painted = None;
            self.paint_with(Tones::default());
            return;
        };
        let size = pictures::Size::Usual;
        let image = self.pictures.borrow_mut().get(&address, size);
        let Some(image) = image else {
            // This runs again when the download ends, whether or not it worked.
            if self.pictures.borrow().has_failed(&address, size) {
                self.painted = Some(address);
                self.paint_with(Tones::default());
            } else {
                self.fetch_pictures(cx);
            }
            return;
        };
        self.painted = Some(address.clone());
        cx.spawn(async move |this, cx| {
            let tones = cx
                .background_spawn(async move { Tones::from_cover(&image) })
                .await
                .unwrap_or_default();
            this.update(cx, |this, cx| {
                // The song may have changed while this was being worked out.
                if this.painted.as_ref() == Some(&address) {
                    this.paint_with(tones);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Says once a second that time has passed while something plays, for the clocks.
    fn keep_time(&mut self, cx: &mut Context<Self>) {
        if self.ticking || !self.now.is_playing() {
            return;
        }
        self.ticking = true;
        cx.spawn(async move |this, cx| {
            while let Ok(Some(wait)) = this.update(cx, |this, cx| {
                cx.emit(Second);
                if matches!((&this.sleep, &this.place), (Some(_), Place::Options(_))) {
                    // The settings show how long there is until the music stops.
                    cx.notify();
                }
                this.check_sleep(cx);
                this.ticking = this.now.is_playing();
                this.ticking.then(|| this.next_second())
            }) {
                cx.background_executor().timer(wait).await;
            }
        })
        .detach();
    }

    /// How long until the song's clock shows another second.
    fn next_second(&self) -> Duration {
        let left = match self.now.progress(now_ms()) {
            Some((at, length)) if at < length => 1000.0 - at % 1000.0,
            _ => 1000.0,
        };
        Duration::from_millis(left as u64 + 5)
    }

    fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.account, Account::Connected(_)) {
            let focus = self.search_box.focus_handle(cx);
            window.focus(&focus, cx);
            self.search_box.update(cx, |input, cx| input.select_all(cx));
        }
    }

    /// Hands something to whatever is on.
    fn tell(&self, command: Command) {
        match self.on_files {
            true => self.files.tell(command),
            false => self.tell_spotify(command),
        }
    }

    /// Notes why nothing can be played, if there is no player.
    fn has_player(&mut self, cx: &mut Context<Self>) -> bool {
        if self.on_files {
            return true;
        }
        if let Link::Off { problem } = &mut self.link {
            *problem = Some("Log in with Spotify to hear music.".into());
            cx.notify();
            return false;
        }
        true
    }

    /// Plays a song and then what follows it. Soloist can't start in the middle
    /// of a list, so Spotify is asked to do it on this device.
    fn start(&mut self, start: Start, cx: &mut Context<Self>) {
        self.start_from(start, 0, false, cx);
    }

    /// Starts `from_ms` into the song. A `patient` start waits for Spotify to
    /// notice this device, which takes a moment after signing in.
    fn start_from(&mut self, start: Start, from_ms: u64, patient: bool, cx: &mut Context<Self>) {
        if let Some(uri) = start.first().filter(|uri| kelp_files::is_song(uri)) {
            return self.play_file(uri, None, from_ms, cx);
        }
        let Some(client) = self.client().filter(|_| start.first().is_some()) else {
            return;
        };
        self.use_files(false, cx);
        if !self.has_player(cx) {
            return;
        }
        if self.settings.small_player {
            return self.start_small(&start, cx);
        }
        if self.settings.through_app {
            self.tell(Command::Play {
                uri: start.first().map(str::to_owned),
            });
            return self.announce("Opened in Spotify's app.", cx);
        }
        if client.open().is_some() {
            // Starting in the middle of a list needs an account, but not the songs.
            self.tell(Command::Play {
                uri: start.first().map(str::to_owned),
            });
            let after = self.songs_after(&start);
            return self.send_to_queue(after, cx);
        }
        if self.starting {
            // Spotify doesn't promise to keep requests in order, so they take
            // turns. Only the last song clicked matters.
            self.queued = Some((start, from_ms));
            return;
        }
        self.starting = true;
        let there = self
            .speakers
            .elsewhere
            .as_ref()
            .map(|there| there.id.clone());
        self.speakers.look_soon();
        cx.spawn(async move |this, cx| {
            let mut tries = if patient { DEVICE_TRIES } else { USUAL_TRIES };
            let result = loop {
                let (client, start, there) = (client.clone(), start.clone(), there.clone());
                let result = cx
                    .background_spawn(async move {
                        let result = match (&there, client.account()) {
                            (Some(there), Some(account)) => {
                                account.start_there(there, &start, from_ms)
                            }
                            _ => client.start(DEVICE_NAME, &start, from_ms),
                        };
                        if let Err(problem) = &result {
                            let said = client.last_refusal().unwrap_or_default();
                            jot(&format!("starting a song: {problem} {said}"));
                        }
                        result
                    })
                    .await;
                tries -= 1;
                if tries == 0 || !worth_another_try(&result, patient) {
                    break result;
                }
                cx.background_executor().timer(DEVICE_PAUSE).await;
            };
            this.update(cx, |this, cx| {
                this.starting = false;
                if let Some((next, from_ms)) = this.queued.take() {
                    return this.start_from(next, from_ms, false, cx);
                }
                let Err(problem) = result else { return };
                // The song itself can still be played, and what follows it queued.
                this.tell(Command::Play {
                    uri: start.first().map(str::to_owned),
                });
                let after = this.songs_after(&start);
                let said = match after.is_empty() {
                    true => format!("Playing only this song. {problem}"),
                    false => format!("Playing this and the next {} songs. {problem}", after.len()),
                };
                this.send_to_queue(after, cx);
                match problem {
                    ApiError::Unauthorized => this.fail(problem.to_string(), cx),
                    _ => this.announce(said, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    fn announce(&mut self, notice: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notice = Some(notice.into());
        self.notice_turn += 1;
        let turn = self.notice_turn;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NOTICE_TIME).await;
            this.update(cx, |this, cx| {
                if this.notice_turn == turn {
                    this.notice = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn stop_player(&mut self) {
        let link = std::mem::replace(&mut self.link, Link::Off { problem: None });
        if let Link::On {
            commands,
            cancel,
            thread,
            ..
        } = link
        {
            cancel.store(true, Ordering::Relaxed);
            drop(commands);
            if self.small.is_on() {
                // Its windows are inside this one, so waiting here could be forever. When
                // Kelpline ends it gets a moment to close the browser.
                let end = Instant::now() + SMALL_ENDS;
                while self.ending && !thread.is_finished() && Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(10));
                }
                self.small = Small::default();
            } else {
                let _ = thread.join();
            }
        }
    }

    fn save_settings(&self) {
        if let Err(e) = self.settings.save() {
            eprintln!("Couldn't save settings: {e}");
        }
    }

    fn settle(&mut self, result: Result<Option<Connection>, ConnectError>, cx: &mut Context<Self>) {
        self.home = Home::default();
        let agreed = self.end_visit(cx) && matches!(result, Ok(Some(_)));
        let problem = match &result {
            Ok(_) | Err(ConnectError::Auth(AuthError::Cancelled)) => None,
            Err(e) => Some(e.to_string()),
        };
        self.account = match result {
            Ok(Some(connection)) => Account::Connected(connection),
            Ok(None) | Err(ConnectError::Auth(AuthError::Cancelled)) => {
                Account::SignedOut { problem: None }
            }
            Err(e) => Account::SignedOut {
                problem: Some(e.to_string().into()),
            },
        };
        self.use_open(cx);
        if let Some(problem) = problem.filter(|_| self.has_open()) {
            self.announce(problem, cx);
        }
        if agreed {
            self.announce("Your playlists and liked songs are here now.", cx);
        }
        self.load_profile(cx);
        self.load_home(cx);
        self.resume_if_ready(cx);
        self.find_elsewhere(cx);
        if let Some(uri) = self.now.item().map(|i| i.uri.clone()) {
            self.look_up_like(uri, cx);
        }
        cx.notify();
    }

    /// Asks who is signed in. Without an answer the window just shows no name.
    fn load_profile(&mut self, cx: &mut Context<Self>) {
        self.profile = None;
        let Some(client) = self.client() else { return };
        cx.spawn(async move |this, cx| {
            let profile = cx.background_spawn(async move { client.profile() }).await;
            this.update(cx, |this, cx| {
                if matches!(this.account, Account::Connected(_)) {
                    this.profile = profile.ok().filter(|you| !you.name.is_empty());
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn fail(&mut self, problem: impl Into<SharedString>, cx: &mut Context<Self>) {
        let problem = problem.into();
        self.account = Account::SignedOut {
            problem: Some(problem.clone()),
        };
        self.use_open(cx);
        if self.has_open() {
            self.announce(problem, cx);
        }
        cx.notify();
    }

    fn sign_in(&mut self, cx: &mut Context<Self>) {
        let Some(copied) = outside::copied(cx) else {
            return self.fail(
                "Copy your app's client ID first, then press this again.",
                cx,
            );
        };
        match ClientId::parse(&copied) {
            Ok(id) => self.sign_in_to(id, cx),
            Err(e) => self.fail(e.to_string(), cx),
        }
    }

    /// Connects the account again after it was disconnected or its session ended. The
    /// user only has to agree on Spotify's page.
    fn connect_again(&mut self, cx: &mut Context<Self>) {
        self.announce("Connecting to Spotify.", cx);
        cx.spawn(async move |this, cx| {
            // It may only have been offline before.
            let saved = cx.background_spawn(async { account::restore() }).await;
            this.update(cx, |this, cx| match (saved, account::known_app()) {
                (Ok(Some(saved)), _) => this.settle(Ok(Some(saved)), cx),
                (_, Some(app)) => this.sign_in_to(app, cx),
                (_, None) => this.visit(Errand::MakeApp, cx),
            })
            .ok();
        })
        .detach();
    }

    /// Asks the user on Spotify's page whether Kelpline may show their playlists.
    fn sign_in_to(&mut self, client_id: ClientId, cx: &mut Context<Self>) {
        let pending = match PendingSignIn::start(client_id.clone()) {
            Ok(pending) => pending,
            Err(e) => return self.fail(e.to_string(), cx),
        };

        let page = pending.browser_url();
        let cancel = Arc::new(AtomicBool::new(false));
        self.account = Account::Waiting {
            cancel: cancel.clone(),
            page: page.clone(),
        };
        // Whoever made the entry in their own browser is signed in there.
        match self.assist.as_ref().is_some_and(|assist| assist.outside) {
            true => outside::open(&page, cx),
            false => self.visit(Errand::Agree(page), cx),
        }
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    account::connect(client_id, pending, SIGN_IN_TIMEOUT, &cancel)
                })
                .await;
            this.update(cx, |this, cx| this.settle(result.map(Some), cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn cancel_sign_in(&mut self) {
        if let Account::Waiting { cancel, .. } = &self.account {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    fn disconnect(&mut self, cx: &mut Context<Self>) {
        let Account::Connected(connection) = &self.account else {
            return;
        };
        let Some(account) = connection.client.account() else {
            return;
        };
        match account::disconnect(account.id()) {
            Ok(()) => {
                self.account = Account::SignedOut { problem: None };
                self.profile = None;
                self.place = Place::Home;
                self.back.clear();
                self.search = None;
                self.draft = Draft::default();
                self.queued = None;
                self.home = Home::default();
                self.liked = None;
                self.settings.last = None;
                self.save_settings();
                self.pictures.borrow_mut().clear(cx);
                self.use_open(cx);
                cx.notify();
            }
            Err(e) => self.fail(e.to_string(), cx),
        }
    }
}

/// The Soloist key in a copied text, or what is wrong with it.
fn key_in(text: &str) -> Result<&str, &'static str> {
    let key = text.trim();
    if ClientId::parse(key).is_ok() {
        return Err("That's your app's client ID. Copy the Soloist API key instead.");
    }
    let plain = key.bytes().all(|b| b.is_ascii_graphic());
    if !plain || !(20..=400).contains(&key.len()) {
        return Err("Copy the whole Soloist API key first, then press this again.");
    }
    Ok(key)
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.cancel_sign_in();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_something_like_a_key_is_handed_to_soloist() {
        assert_eq!(
            key_in("  made-up_key.0123456789 \r\n"),
            Ok("made-up_key.0123456789")
        );
        assert!(key_in(&"0123456789abcdef".repeat(2)).is_err_and(|e| e.contains("client ID")));
        for bad in [
            "",
            "short",
            "two words that are long enough",
            "https://a.b/\nline two is here",
        ] {
            assert!(key_in(bad).is_err(), "{bad}");
        }
    }
}
