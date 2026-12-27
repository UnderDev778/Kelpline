//! Spotify's own small player inside Kelpline, for every account and without the app or
//! a key. The crate kelp-embed has the player itself. It is a window of its own on top of
//! Kelpline's, so this keeps a place free for it and says where that is. Everything else
//! looks and works as it does with Premium.

use std::{cell::Cell, rc::Rc};

use gpui::{AnyElement, Context, Div, Hsla, Rgba, canvas, div, prelude::*};
use kelp_embed::{Ask, Heard, Line, Place as Spot};
use kelp_spotify::{
    about::is_playable,
    account,
    api::{Card, Start, Track, id_in},
    soloist::protocol::Command,
};

use super::{
    Account, FromPlayer, Shell,
    browse::Place,
    home::Home,
    view::{button, heading, label},
};
use crate::{
    player::NowPlaying,
    settings::{beside_settings, jot},
    shape::{corner, px},
    theme::Theme,
};

/// The height that Spotify gives its player without a large cover.
pub(super) const TALL: f32 = 152.0;

/// The place of a web view. It is found while the window is drawn, and the web view is
/// only there while nothing of Kelpline's would lie under it.
struct Spotted {
    ask: fn(Option<Spot>) -> Ask,
    line: Option<Line>,
    at: Cell<Option<Spot>>,
    shown: Cell<bool>,
    told: Cell<Option<Spot>>,
}

impl Spotted {
    fn new(line: Option<Line>, ask: fn(Option<Spot>) -> Ask) -> Rc<Self> {
        Rc::new(Self {
            ask,
            line,
            at: Cell::default(),
            shown: Cell::default(),
            told: Cell::default(),
        })
    }

    fn show(&self, shown: bool) {
        self.shown.set(shown);
        self.tell();
    }

    fn put(&self, spot: Spot) {
        self.at.set(Some(spot));
        self.tell();
    }

    fn tell(&self) {
        let wanted = self.at.get().filter(|_| self.shown.get());
        if self.told.replace(wanted) != wanted
            && let Some(line) = &self.line
        {
            line.ask((self.ask)(wanted));
        }
    }

    /// Something that fills its place and tells where that is.
    fn hold(self: &Rc<Self>) -> impl IntoElement + use<> {
        let this = self.clone();
        canvas(
            move |bounds, window, _| {
                let dots = window.scale_factor();
                let at = |v: gpui::Pixels| (f32::from(v) * dots).round() as i32;
                this.put(Spot {
                    x: at(bounds.left()),
                    y: at(bounds.top()),
                    width: at(bounds.size.width),
                    height: at(bounds.size.height),
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }
}

pub(super) struct Small {
    line: Option<Line>,
    /// What is in the player.
    pub wanted: bool,
    /// Whether Spotify's page for signing in is open.
    signing_in: bool,
    player: Rc<Spotted>,
    site: Rc<Spotted>,
    /// Whether the player is in the card, and not over the page.
    in_card: bool,
    colour: String,
    /// The song that was last noted as heard.
    noted: String,
    /// What was started last.
    started: Option<Start>,
    /// What to play once the user has signed in, or doesn't want to.
    pending: Option<Start>,
    /// Whether the user was asked to sign in since Kelpline was opened.
    asked: bool,
}

impl Default for Small {
    fn default() -> Self {
        Self::on(None)
    }
}

impl Small {
    fn on(line: Option<Line>) -> Self {
        Self {
            wanted: false,
            signing_in: false,
            player: Spotted::new(line.clone(), Ask::Player),
            site: Spotted::new(line.clone(), Ask::Site),
            in_card: true,
            colour: String::new(),
            noted: String::new(),
            started: None,
            pending: None,
            asked: false,
            line,
        }
    }

    pub fn is_on(&self) -> bool {
        self.line.is_some()
    }

    /// Plays the song at this place of the queue.
    pub fn jump(&self, to: usize) {
        self.ask(Ask::Jump(to));
    }

    fn ask(&self, ask: Ask) {
        if let Some(line) = &self.line {
            line.ask(ask);
        }
    }
}

fn hex(colour: Hsla) -> String {
    let c = Rgba::from(colour);
    let part = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", part(c.r), part(c.g), part(c.b))
}

impl Shell {
    /// Whether something plays Spotify that isn't Kelpline's own player.
    pub(super) fn is_borrowed(&self) -> bool {
        self.settings.through_app || self.settings.small_player
    }

    /// Whether Kelpline's own player is on, but the account with the playlists isn't.
    pub(super) fn misses_account(&self) -> bool {
        self.has_open() && !self.is_borrowed()
    }

    /// Whether an account is connected, and not only the open catalogue.
    pub(super) fn has_account(&self) -> bool {
        self.client().is_some_and(|c| c.account().is_some())
    }

    /// Whether the open catalogue stands in for an account.
    pub(super) fn has_open(&self) -> bool {
        self.client().is_some_and(|c| c.open().is_some())
    }

    /// Without an account, the catalogue and library that need none take its place.
    pub(super) fn use_open(&mut self, cx: &mut Context<Self>) {
        let free = matches!(self.account, Account::Restoring | Account::SignedOut { .. });
        let open = self.has_open();
        // Kelpline's own player can play songs without the account as well.
        let linked = self.settings.soloist.is_some() && self.settings.linked;
        match self.is_borrowed() || linked {
            true if free => {
                let Some(library) = beside_settings("library.json") else {
                    return;
                };
                self.account = Account::Connected(account::without(library));
            }
            // Nothing could play what is found.
            false if open => {
                self.account = Account::SignedOut { problem: None };
                self.place = Place::Home;
                self.back.clear();
            }
            _ => return,
        }
        self.home = Home::default();
        self.load_home(cx);
        cx.notify();
    }

    /// Starts the thread that the small player is on.
    pub(super) fn follow_small(&mut self, cx: &mut Context<Self>) {
        let (Some(parent), Some(folder)) = (self.handle, beside_settings("browser")) else {
            return;
        };
        let (line, end) = kelp_embed::line();
        self.small = Small::on(Some(line.clone()));
        let (volume, shuffle) = (self.settings.sound.volume, self.now.shuffle());
        self.begin(
            move |inbox, outbox, cancel| {
                let _ = outbox.send_blocking(FromPlayer::Ready);
                // Ends when the window lets go of its end.
                std::thread::spawn(move || {
                    while let Ok(command) = inbox.recv() {
                        line.ask(Ask::Command(command));
                    }
                });
                let ended =
                    kelp_embed::run(parent, &folder, volume, shuffle, end, cancel, |heard| {
                        let message = match heard {
                            Heard::Event(event) => FromPlayer::Event(event),
                            Heard::SignedIn => FromPlayer::SignedIn,
                            Heard::Preview => FromPlayer::Preview,
                            Heard::Link(address) => FromPlayer::Link(address),
                        };
                        outbox.send_blocking(message).is_ok()
                    });
                if let Err(problem) = ended {
                    jot(&format!("the small player: {problem}"));
                    let _ = outbox.send_blocking(FromPlayer::Failed(problem));
                }
            },
            cx,
        );
    }

    pub(super) fn use_small(&mut self, cx: &mut Context<Self>) {
        self.stop_player();
        self.now = NowPlaying::default();
        (self.resume, self.known) = (None, None);
        (self.settings.through_app, self.settings.small_player) = (false, true);
        self.save_settings();
        self.shape_sound(cx);
        self.follow_small(cx);
        self.use_open(cx);
        cx.notify();
    }

    /// What the pages know about a song, for a player that only gets its address.
    fn track_at(&mut self, uri: &str) -> Track {
        let open = self.client();
        let open = open.as_ref().and_then(|c| c.open()?.known(uri));
        let shown = || self.songs_shown().find(|s| s.uri == uri).cloned();
        open.or_else(shown).unwrap_or_else(|| Track {
            uri: uri.to_owned(),
            // The player asks Spotify for it.
            name: String::new(),
            playable: true,
            ..Track::default()
        })
    }

    /// Plays these songs in the small player, one after the other.
    pub(super) fn start_small(&mut self, start: &Start, cx: &mut Context<Self>) {
        if !self.settings.signed_in && !std::mem::replace(&mut self.small.asked, true) {
            // Without this there would only be previews.
            self.small.pending = Some(start.clone());
            return self.sign_in_small(cx);
        }
        self.small.started = Some(start.clone());
        let (songs, first, context) = match start {
            Start::In { context, track } => {
                let songs = self.songs_of(context);
                match songs.iter().position(|s| s.uri == *track) {
                    Some(first) => (songs, first, context.clone()),
                    None => (vec![self.track_at(track)], 0, context.clone()),
                }
            }
            Start::List(uris) => {
                let songs = uris.iter().map(|uri| self.track_at(uri)).collect();
                (songs, 0, String::new())
            }
        };
        self.small.wanted = true;
        self.small.ask(Ask::Play {
            songs,
            first,
            context,
        });
        cx.notify();
    }

    /// Plays a whole playlist or album of Spotify's, which its player goes through by
    /// itself.
    pub(super) fn play_small(&mut self, card: &Card, cx: &mut Context<Self>) {
        if !is_playable(&card.uri) {
            return self.announce("Spotify's small player can't show that.", cx);
        }
        self.use_files(false, cx);
        self.small.wanted = true;
        self.small.started = None;
        self.small.ask(Ask::Open(card.uri.clone()));
        self.keep(card.clone(), cx);
        cx.notify();
    }

    /// Puts a playlist from a link in the library, where it is found again.
    pub(super) fn keep(&mut self, card: Card, cx: &mut Context<Self>) {
        let Account::Connected(connection) = &mut self.account else {
            return;
        };
        let Some(open) = connection.client.open().filter(|o| !o.keeps(&card.uri)) else {
            return;
        };
        let lists = ["playlist", "album", "show"];
        if card.name.is_empty() || !lists.iter().any(|kind| id_in(&card.uri, kind).is_some()) {
            return;
        }
        match open.keep(card.clone()) {
            Ok(()) => {
                let said = format!("{} is in your library now.", card.name);
                connection.playlists.items.insert(0, card);
                self.announce(said, cx);
            }
            Err(problem) => self.report(problem, cx),
        }
    }

    /// Takes a playlist out of the library on this PC.
    pub(super) fn drop_playlist(&mut self, card: &Card, cx: &mut Context<Self>) {
        let Account::Connected(connection) = &mut self.account else {
            return;
        };
        let Some(open) = connection.client.open() else {
            return;
        };
        if let Err(problem) = open.drop_playlist(&card.uri) {
            return self.report(problem, cx);
        }
        connection.playlists.items.retain(|c| c.uri != card.uri);
        if self.is_open(&card.uri) {
            self.go_home(cx);
        }
        self.announce(format!("{} is gone.", card.name), cx);
    }

    pub(super) fn queue_small(&mut self, uris: &[String]) {
        for uri in uris {
            let song = self.track_at(uri);
            self.small.ask(Ask::Queue(song));
        }
        self.small.wanted = true;
    }

    /// Notes a song that is really playing, for "Heard lately" and the favourites.
    pub(super) fn note_heard(&mut self, cx: &mut Context<Self>) {
        let whole = |ms: f64| ms > 31_000.0;
        let Some(item) = self
            .now
            .item()
            .filter(|i| i.duration_ms().is_some_and(whole))
        else {
            return;
        };
        if !self.now.is_playing() || item.uri == self.small.noted {
            return;
        }
        self.small.noted.clone_from(&item.uri);
        let Some(client) = self.client() else { return };
        let Some(song) = client.open().and_then(|open| open.known(&item.uri)) else {
            return;
        };
        cx.background_spawn(async move { client.open().map(|open| open.heard(song)) })
            .detach();
    }

    pub(super) fn sign_in_small(&mut self, cx: &mut Context<Self>) {
        self.small.signing_in = true;
        self.small.ask(Ask::SignIn);
        // The window that was told before is gone.
        self.small.site = Spotted::new(self.small.line.clone(), Ask::Site);
        if !matches!(self.place, Place::SignIn) {
            self.go_to(Place::SignIn, cx);
        }
        cx.notify();
    }

    /// Spotify only gives half a minute to people it doesn't know.
    pub(super) fn only_preview(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.small.asked, true) {
            let said =
                "This is only a preview. Spotify gives whole songs to people who are signed in.";
            return self.announce(said, cx);
        }
        self.tell(Command::Pause);
        self.settings.signed_in = false;
        self.save_settings();
        self.small.pending = self.small.started.clone();
        self.sign_in_small(cx);
    }

    pub(super) fn signed_in(&mut self, cx: &mut Context<Self>) {
        self.settings.signed_in = true;
        self.save_settings();
        if matches!(self.place, Place::SignIn) {
            self.go_back(cx);
            self.back.retain(|place| !matches!(place, Place::SignIn));
        }
        match self.small.pending.take() {
            Some(start) => self.start_small(&start, cx),
            None => {
                self.small.ask(Ask::Again);
                self.announce("You're signed in.", cx);
            }
        }
    }

    /// Every press on something of Kelpline's takes the keyboard back from the player.
    pub(super) fn take_keyboard(&self) {
        self.small.ask(Ask::Focus);
    }

    /// The player needs less memory while nobody looks at it.
    pub(super) fn small_rests(&self, rests: bool) {
        self.small.ask(Ask::Rest(rests));
    }

    pub(super) fn forget_site(&mut self, cx: &mut Context<Self>) {
        self.small.wanted = false;
        self.small.ask(Ask::Forget);
        self.now = NowPlaying::default();
        self.now.logged_in = true;
        self.settings.signed_in = false;
        self.save_settings();
        self.announce(
            "Signed out of Spotify, and its data is gone from this PC.",
            cx,
        );
    }

    /// Runs with every drawing of the window: closes what isn't looked at, and hides the
    /// player when something of Kelpline's would lie under it or while the card slides.
    pub(super) fn tend_small(&mut self, in_card: bool, still: bool, calm: bool, t: Theme) {
        if !self.settings.small_player {
            return;
        }
        if self.small.signing_in && !matches!(self.place, Place::SignIn) {
            self.small.signing_in = false;
            self.small.site.show(false);
            self.small.ask(Ask::Leave);
        }
        self.small.in_card = in_card;
        let covered = self.menu.is_some() || self.tuner.is_open() || self.welcome.is_some();
        // Without the card it is over the page, unless someone is signing in there.
        let nowhere = !in_card && matches!(self.place, Place::SignIn);
        let on = self.small.wanted && !self.on_files;
        self.small.player.show(on && still && !covered && !nowhere);
        self.small.site.show(self.small.signing_in && !covered);
        let colour = hex(t.sheet);
        if calm && colour != self.small.colour {
            self.small.ask(Ask::Colour(colour.clone()));
            self.small.colour = colour;
        }
    }

    /// Whether the player needs a place now.
    fn small_is_shown(&self) -> bool {
        self.settings.small_player && !self.on_files && self.small.wanted
    }

    fn small_place(&self, t: Theme) -> Div {
        div()
            .relative()
            .w_full()
            .h(px(TALL))
            .flex_none()
            .rounded(corner(12.0))
            .bg(t.wash(0.06))
            .child(self.small.player.hold())
    }

    /// The player under the song in the card. While the card closes, the player is over
    /// the page already.
    pub(super) fn small_in_card(&self, t: Theme) -> Option<Div> {
        self.small_is_shown().then(|| {
            let place = match self.small.in_card {
                true => self.small_place(t),
                false => div().h(px(TALL)),
            };
            place.mt(px(16.0))
        })
    }

    /// The player over the page, for looks and windows without the card.
    pub(super) fn small_over_page(&self, t: Theme) -> Option<Div> {
        let shown = self.small_is_shown() && !matches!(self.place, Place::SignIn);
        shown.then(|| {
            div()
                .absolute()
                .right(px(16.0))
                .bottom(px(16.0))
                .w(px(330.0))
                .child(self.small_place(t))
        })
    }

    /// Spotify's own page for signing in, which closes when that is done.
    pub(super) fn sign_in_page(&self, t: Theme, cx: &Context<Self>) -> AnyElement {
        let cancel = cx.listener(|this, _, _, cx| {
            this.small.asked = true;
            this.go_back(cx);
            if let Some(start) = this.small.pending.take() {
                this.start_small(&start, cx);
            }
        });
        let row = div()
            .px(px(24.0))
            .pt(px(20.0))
            .pb(px(14.0))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(16.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(heading("Sign in to Spotify", t))
                    .child(label(
                        "Once, with a Free or Premium account. This is Spotify's own page, so Kelpline never sees your password.",
                        t.muted,
                    )),
            )
            .child(button("sign-in-cancel", "Later", false, t, cancel));
        let site = div()
            .relative()
            .flex_1()
            .min_h_0()
            .mx(px(12.0))
            .mb(px(12.0))
            .child(
                label("Opening Spotify's page.", t.muted)
                    .absolute()
                    .top(px(20.0))
                    .left(px(12.0)),
            )
            .child(self.small.site.hold());
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(row)
            .child(site)
            .into_any_element()
    }
}
