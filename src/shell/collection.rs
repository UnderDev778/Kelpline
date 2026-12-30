//! Playlist, album and liked songs pages: a header, then every song. They can be
//! sorted and searched here, without asking Spotify again.

use std::cell::Cell;

use gpui::{
    AnyElement, Context, FontWeight, ListAlignment, ListState, SharedString, div, list, prelude::*,
};
use kelp_files::ALBUM;
use kelp_spotify::{
    about::is_playable,
    api::{Album, ApiError, Card, Link as Name, Page, Start, Track, id_in},
    soloist::protocol::Command,
};

use super::{
    Shell,
    browse::{EXTRA, Place, Seat, end_space, full_width},
    files::{FILES, is_files},
    queue::playable,
    scroll::Extent,
    view::{END_ROOM, appear, button, glyph, heading, icon_button, label, title, web_address},
};
use crate::{
    assets::icon,
    player::now_ms,
    shape::{corner, px, shape},
    theme::Theme,
};

/// Stands for the liked songs, which have no address of their own.
pub(super) const LIKED: &str = "kelpline:liked";
const LIKED_PAGE: &str = "https://open.spotify.com/collection/tracks";
/// The most songs handed to Spotify at once when a list has no address.
const MOST_AT_ONCE: usize = 100;
/// How close to the end of the loaded songs the next page is requested.
const LOOK_AHEAD: usize = 15;
/// How many songs Spotify sends at once.
const PAGE: usize = 50;
const PAGES_AT_ONCE: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Order {
    /// As the playlist or album has them.
    #[default]
    Own,
    Title,
    Artist,
    Album,
    Added,
    Length,
}

pub(super) struct Collection {
    id: u64,
    pub card: Card,
    is_album: bool,
    artists: Vec<Name>,
    songs: Vec<Track>,
    /// Whether an album has more than one disc.
    discs: bool,
    total: usize,
    /// Counts what Spotify sent, because unavailable songs are left out.
    offset: usize,
    loading: bool,
    problem: Option<SharedString>,
    order: Order,
    backwards: bool,
    /// What the user is looking for in this list, in lower case.
    wanted: String,
    /// The songs to show, as places in `songs`.
    shown: Vec<usize>,
    /// How many empty rows stand for songs that Spotify hasn't sent yet.
    waiting: usize,
    list: ListState,
    /// How tall the header was when it was last drawn.
    header: Cell<f32>,
}

enum Loaded {
    Album(Album),
    Songs(Page<Track>),
}

impl Collection {
    fn new(id: u64, card: Card) -> Self {
        Self {
            id,
            is_album: id_in(&card.uri, "album").is_some() || card.uri.starts_with(ALBUM),
            card,
            artists: Vec::new(),
            songs: Vec::new(),
            discs: false,
            // Unknown until the first page arrives; one is enough to ask for it.
            total: 1,
            offset: 0,
            loading: false,
            problem: None,
            order: Order::Own,
            backwards: false,
            wanted: String::new(),
            shown: Vec::new(),
            waiting: 0,
            header: Cell::new(f32::from(px(240.0))),
            list: ListState::new(EXTRA, ListAlignment::Top, gpui::px(240.0)),
        }
    }

    /// Whether these are files on this PC.
    pub fn is_files(&self) -> bool {
        is_files(&self.card.uri)
    }

    /// Starts over with these songs, in the order and with the search that are set.
    pub fn refill(&mut self, page: Page<Track>) {
        if let Some(song) = page.items.first().filter(|_| self.is_album) {
            self.card.image = song.image.clone();
            self.card.small = song.small.clone();
            self.card.detail = song.artist_names();
        }
        self.songs = page.items;
        self.discs = self.songs.iter().any(|s| s.disc > 1);
        (self.total, self.offset) = (page.total, page.total);
        self.loading = false;
        self.arrange();
    }

    fn is_liked(&self) -> bool {
        self.card.uri == LIKED
    }

    pub fn list(&self) -> &ListState {
        &self.list
    }

    pub fn extent(&self) -> Extent {
        if let Some(header) = self.list.bounds_for_item(0) {
            self.header.set(header.size.height.into());
        }
        Extent {
            header: self.header.get(),
            row: px(shape().row_height()).into(),
            rows: self.shown.len() + self.waiting,
            end: px(END_ROOM).into(),
            view: self.list.viewport_bounds().size.height.into(),
        }
    }

    pub fn remeasure(&self) {
        self.list.remeasure();
    }

    /// Whether the list is as Spotify has it.
    fn is_plain(&self) -> bool {
        self.order == Order::Own && !self.backwards && self.wanted.is_empty()
    }

    /// The `n`th song that is shown, and then what follows it here.
    fn start_at(&self, n: usize) -> Option<Start> {
        let song = self.songs.get(*self.shown.get(n)?)?;
        if self.is_plain() && !self.is_liked() {
            return Some(Start::In {
                context: self.card.uri.clone(),
                track: song.uri.clone(),
            });
        }
        // Spotify knows nothing of this order, so it gets the songs themselves.
        let after = self.shown.iter().skip(n).map(|i| &self.songs[*i]);
        let uris = after.filter(|s| s.playable).map(|s| s.uri.clone());
        Some(Start::List(uris.take(MOST_AT_ONCE).collect()))
    }

    pub fn songs(&self) -> &[Track] {
        &self.songs
    }

    /// The playable songs as they are shown.
    pub fn in_order(&self) -> Vec<Track> {
        let shown = self.shown.iter().map(|i| &self.songs[*i]);
        shown.filter(|s| s.playable).cloned().collect()
    }

    /// The playable songs shown after this one.
    pub fn after(&self, track: &str) -> Vec<String> {
        let shown = self.shown.iter().map(|i| &self.songs[*i]);
        playable(shown.skip_while(|s| s.uri != track).skip(1))
    }

    /// Where the next pages start, to get as far as this row. Several are asked for
    /// at once when that is far ahead, or when every song is needed.
    fn next_pages(&self, row: usize) -> Vec<usize> {
        let ahead = match self.is_plain() {
            true => (row + LOOK_AHEAD).saturating_sub(self.songs.len()),
            false => usize::MAX,
        };
        // The first one says how many songs there are.
        let most = if self.offset == 0 { 1 } else { PAGES_AT_ONCE };
        (0..most.min(ahead / PAGE + 1))
            .map(|n| self.offset + n * PAGE)
            .filter(|from| *from < self.total)
            .collect()
    }

    fn has_more(&self) -> bool {
        !self.loading && self.problem.is_none() && self.offset < self.total
    }

    fn add(&mut self, page: Page<Track>) {
        self.total = page.total;
        // An empty page would otherwise be asked for again and again.
        self.offset = match page.taken {
            0 => page.total,
            taken => self.offset + taken,
        };
        let from = self.songs.len();
        self.discs |= page.items.iter().any(|s| s.disc > 1);
        self.songs.extend(page.items);
        if self.is_plain() {
            // The songs take the places that were kept for them, and what is on
            // screen stays where it is.
            let (seen, first) = (self.list.logical_scroll_top(), self.shown.len() + 1);
            let kept = first..first + self.waiting;
            self.waiting = self.total.saturating_sub(self.offset);
            let new = self.songs.len() - from;
            self.list.splice(kept, new + self.waiting);
            self.shown.extend(from..self.songs.len());
            if seen.item_ix >= first {
                self.list.scroll_to(seen);
            }
        } else {
            self.arrange();
        }
    }

    fn matches(&self, song: &Track) -> bool {
        let has = |text: &str| text.to_lowercase().contains(&self.wanted);
        self.wanted.is_empty()
            || has(&song.name)
            || song.artists.iter().any(|a| has(&a.name))
            || song.album.as_ref().is_some_and(|a| has(&a.name))
    }

    /// Works out which songs to show, and in what order.
    fn arrange(&mut self) {
        let mut shown: Vec<usize> = (0..self.songs.len())
            .filter(|i| self.matches(&self.songs[*i]))
            .collect();
        let songs = &self.songs;
        let text = |i: &usize| songs[*i].name.to_lowercase();
        let album = |i: &usize| songs[*i].album.as_ref().map(|a| a.name.to_lowercase());
        match self.order {
            Order::Own => {}
            Order::Title => shown.sort_by_key(text),
            Order::Artist => shown.sort_by_key(|i| songs[*i].artist_names().to_lowercase()),
            Order::Album => shown.sort_by_key(album),
            Order::Added => shown.sort_by(|a, b| songs[*a].added.cmp(&songs[*b].added)),
            Order::Length => shown.sort_by_key(|i| songs[*i].duration_ms),
        }
        if self.backwards {
            shown.reverse();
        }
        self.shown = shown;
        self.waiting = match self.is_plain() && self.offset > 0 {
            true => self.total.saturating_sub(self.offset),
            false => 0,
        };
        self.list.reset(self.shown.len() + self.waiting + EXTRA);
    }

    /// Sorts by this, or turns the order around when it already does.
    fn sort_by(&mut self, order: Order) {
        if self.order == order {
            self.backwards = !self.backwards;
        } else {
            self.order = order;
            // The newest additions are what people look for.
            self.backwards = order == Order::Added;
        }
        self.arrange();
    }

    pub fn wanted(&self) -> &str {
        &self.wanted
    }

    pub fn find(&mut self, text: &str) {
        let wanted = text.trim().to_lowercase();
        if wanted != self.wanted {
            self.wanted = wanted;
            self.arrange();
        }
    }

    /// The song's place in its album, with the disc when there are several.
    fn number(&self, song: &Track) -> Option<String> {
        self.is_album.then(|| match self.discs {
            true => format!("{}-{}", song.disc, song.number),
            false => song.number.to_string(),
        })
    }

    fn facts(&self) -> String {
        let mut facts = Vec::new();
        if !self.card.year.is_empty() {
            facts.push(self.card.year.clone());
        }
        if self.offset > 0 {
            facts.push(match self.total {
                1 => "1 song".to_owned(),
                n => format!("{n} songs"),
            });
            // Only honest once every song has been counted.
            if self.offset >= self.total && !self.songs.is_empty() {
                facts.push(length_of(self.songs.iter().map(|s| s.duration_ms).sum()));
            }
        }
        facts.join(", ")
    }
}

/// Asks for each page on a thread of its own, and gives them back in order.
fn all_at_once(
    pages: Vec<usize>,
    load: impl Fn(usize) -> Result<Loaded, ApiError> + Sync,
) -> Vec<(usize, Result<Loaded, ApiError>)> {
    let load = &load;
    std::thread::scope(|scope| {
        let asked: Vec<_> = pages
            .into_iter()
            .map(|from| (from, scope.spawn(move || load(from))))
            .collect();
        asked
            .into_iter()
            .filter_map(|(from, answer)| Some((from, answer.join().ok()?)))
            .collect()
    })
}

/// `48 min` or `2 hr 5 min`.
fn length_of(ms: u64) -> String {
    let minutes = (ms / 60_000).max(1);
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} hr"),
        (h, m) => format!("{h} hr {m} min"),
    }
}

/// Whose a list is. Some only say where they are.
pub(super) fn made_by(detail: &str) -> String {
    match detail.starts_with("On ") {
        true => detail.to_owned(),
        false => format!("By {detail}"),
    }
}

impl Shell {
    pub(super) fn open_collection(&mut self, card: Card, cx: &mut Context<Self>) {
        let id = self.next_page_id();
        self.go_to(Place::Collection(Collection::new(id, card)), cx);
        self.load_songs(id, 0, cx);
    }

    fn collection_mut(&mut self, id: u64) -> Option<&mut Collection> {
        self.places_mut().find_map(|place| match place {
            Place::Collection(c) if c.id == id => Some(c),
            _ => None,
        })
    }

    /// Loads more songs, up to the one in this row if that is needed.
    fn load_songs(&mut self, id: u64, row: usize, cx: &mut Context<Self>) {
        let files = self
            .collection_mut(id)
            .map(|open| open.card.uri.clone())
            .filter(|uri| is_files(uri));
        if let Some(uri) = files {
            let page = self.files.page(&uri);
            if let Some(open) = self.collection_mut(id).filter(|open| open.offset == 0) {
                open.refill(page);
            }
            return;
        }
        let Some(client) = self.client() else { return };
        let Some(open) = self.collection_mut(id).filter(|c| c.has_more()) else {
            return;
        };
        open.loading = true;
        let (uri, is_album, is_liked) = (open.card.uri.clone(), open.is_album, open.is_liked());
        let pages = open.next_pages(row);
        cx.spawn(async move |this, cx| {
            let load = move |from: usize| match (is_album, from) {
                // The album itself brings its cover, year and first songs.
                (true, 0) => client.album(&uri).map(Loaded::Album),
                (true, _) => client.album_tracks(&uri, from).map(Loaded::Songs),
                _ if is_liked => client.liked(from).map(Loaded::Songs),
                (false, _) => client.playlist_tracks(&uri, from).map(Loaded::Songs),
            };
            let results = cx
                .background_spawn(async move { all_at_once(pages, load) })
                .await;
            this.update(cx, |this, cx| {
                if (results.iter()).any(|(_, r)| matches!(r, Err(ApiError::Unauthorized))) {
                    return this.fail(ApiError::Unauthorized.to_string(), cx);
                }
                let Some(open) = this.collection_mut(id) else {
                    return;
                };
                open.loading = false;
                for (from, result) in results {
                    if from != open.offset {
                        // The page before it was shorter than expected.
                        break;
                    }
                    match result {
                        Ok(Loaded::Album(album)) => {
                            open.card = album.card;
                            open.artists = album.artists;
                            open.add(album.tracks);
                        }
                        Ok(Loaded::Songs(page)) => open.add(page),
                        Err(e) => {
                            open.problem = Some(e.to_string().into());
                            break;
                        }
                    }
                }
                // Sorting and searching need every song.
                let needs_all = !open.is_plain();
                if needs_all {
                    this.load_songs(id, 0, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Runs a change on the open list, and loads the rest of it if it needs that.
    fn rearrange(&mut self, change: impl FnOnce(&mut Collection), cx: &mut Context<Self>) {
        let Place::Collection(open) = &mut self.place else {
            return;
        };
        change(open);
        let (id, needs_all) = (open.id, !open.is_plain());
        if needs_all {
            self.load_songs(id, 0, cx);
        }
        cx.notify();
    }

    pub(super) fn find_changed(&mut self, text: &str, cx: &mut Context<Self>) {
        self.rearrange(|open| open.find(text), cx);
    }

    fn remove_song(&mut self, playlist: String, song: Track, cx: &mut Context<Self>) {
        let Some(client) = self.client() else { return };
        cx.spawn(async move |this, cx| {
            let (list, uri) = (playlist.clone(), song.uri.clone());
            let answer = cx
                .background_spawn(async move { client.remove_from_playlist(&list, &uri) })
                .await;
            this.update(cx, |this, cx| match answer {
                Ok(()) => {
                    for place in this.places_mut() {
                        if let Place::Collection(open) = place
                            && open.card.uri == playlist
                        {
                            let before = open.songs.len();
                            open.songs.retain(|s| s.uri != song.uri);
                            let gone = before - open.songs.len();
                            open.total = open.total.saturating_sub(gone);
                            open.offset = open.offset.saturating_sub(gone);
                            open.arrange();
                        }
                    }
                    this.announce(format!("Removed {} from the playlist.", song.name), cx);
                }
                Err(e) => this.report(e, cx),
            })
            .ok();
        })
        .detach();
    }

    /// Takes the song out of the playlist that is open, if it can be.
    pub(super) fn remove_from_open(&mut self, song: Track, cx: &mut Context<Self>) {
        if let Some(uri) = self.open_playlist() {
            self.remove_song(uri, song, cx);
        }
    }

    /// The address of the playlist on screen, but not of an album or liked songs.
    pub(super) fn open_playlist(&self) -> Option<String> {
        match &self.place {
            Place::Collection(c) if id_in(&c.card.uri, "playlist").is_some() => {
                Some(c.card.uri.clone())
            }
            _ => None,
        }
    }

    pub(super) fn collection_page(
        &self,
        open: &Collection,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let build = cx.processor(move |this: &mut Self, i: usize, _, cx| {
            let Place::Collection(open) = &this.place else {
                return div().into_any_element();
            };
            let id = open.id;
            // Files are all here at once.
            let near_end = i + LOOK_AHEAD >= open.songs.len() && !open.is_files();
            let row = i.checked_sub(1);
            let song = row.and_then(|n| open.songs.get(*open.shown.get(n)?));
            let item = match (i, song) {
                (0, _) => this.collection_header(open, t, cx),
                (_, Some(song)) => {
                    let play = move |this: &mut Self, cx: &mut Context<Self>| {
                        let Place::Collection(open) = &this.place else {
                            return;
                        };
                        if open.is_files() {
                            return this.play_open_files(i - 1, cx);
                        }
                        if let Some(start) = open.start_at(i - 1) {
                            this.start(start, cx);
                        }
                    };
                    let seat = Seat {
                        number: Some(open.number(song).unwrap_or_else(|| i.to_string())),
                        in_album: open.is_album,
                    };
                    this.song_row(i, song, seat, play, t, cx)
                }
                (_, None) if i <= open.shown.len() + open.waiting => this.empty_row(open, i, t),
                (_, None) => end_space(),
            };
            if near_end {
                this.load_songs(id, i, cx);
            }
            this.fetch_pictures(cx);
            full_width(item)
        });
        div()
            .relative()
            .size_full()
            .child(list(open.list.clone(), build).size_full())
            .children(self.scroll_handle(t, cx))
            .into_any_element()
    }

    /// Keeps the place of a song that is on its way.
    fn empty_row(&self, open: &Collection, number: usize, t: Theme) -> AnyElement {
        let columns = self.columns(true, open.is_album);
        let bar = |width: f32| {
            div()
                .h(px(10.0))
                .w(px(width))
                .rounded_full()
                .bg(t.wash(0.1))
        };
        div()
            .h(px(shape().row_height()))
            .mx(px(12.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .when(columns.number > 0.0, |row| {
                row.child(
                    label(number.to_string(), t.muted)
                        .w(px(columns.number))
                        .flex_none()
                        .text_center(),
                )
            })
            .when(columns.cover > 0.0, |row| {
                row.child(
                    div()
                        .size(px(columns.cover))
                        .flex_none()
                        .rounded(corner(6.0))
                        .bg(t.wash(0.1)),
                )
            })
            // Not all the same, as titles aren't either.
            .child(bar(120.0 + (number * 37 % 90) as f32))
            .into_any_element()
    }

    /// Plays the files on the open page in the order shown, from this one on.
    fn play_open_files(&mut self, first: usize, cx: &mut Context<Self>) {
        let Place::Collection(open) = &self.place else {
            return;
        };
        let uris: Vec<String> = open
            .shown
            .iter()
            .map(|i| open.songs[*i].uri.clone())
            .collect();
        let context = open.card.uri.clone();
        if let Some(uri) = uris.get(first).cloned() {
            self.play_files(&uris, &uri, &context, 0, cx);
        }
    }

    /// Adds what the open page shows to the queue.
    fn queue_page_songs(&mut self, cx: &mut Context<Self>) {
        let Place::Collection(open) = &self.place else {
            return;
        };
        if open.is_plain() && open.offset < open.total {
            // Not all of it is here yet.
            let card = open.card.clone();
            return self.queue_card(&card, cx);
        }
        let shown = open.shown.iter().map(|i| &open.songs[*i]);
        let (uris, name) = (playable(shown), open.card.name.clone());
        self.queue_songs(uris, &name, cx);
    }

    /// Plays the open page from its first song, or in a random order.
    fn play_page(&mut self, mixed: bool, cx: &mut Context<Self>) {
        if let Place::Collection(open) = &self.place
            && open.is_files()
        {
            // Any of them can be the first when they are mixed.
            let first = match (mixed, open.shown.len()) {
                (true, n) if n > 0 => now_ms() as usize % n,
                _ => 0,
            };
            self.play_open_files(first, cx);
            return self.files.tell(Command::SetShuffle { enabled: mixed });
        }
        self.leave_files(None, cx);
        if self.settings.small_player
            && let Place::Collection(open) = &self.place
        {
            // Its own way through a list is always from the first song on.
            if is_playable(&open.card.uri) && (!mixed || open.songs.is_empty()) {
                let card = open.card.clone();
                return self.play_small(&card, cx);
            }
            let first = match (mixed, open.shown.len()) {
                (true, n) if n > 0 => now_ms() as usize % n,
                _ => 0,
            };
            let start = open.start_at(first);
            self.tell(Command::SetShuffle { enabled: mixed });
            if let Some(start) = start {
                self.start(start, cx);
            }
            return;
        }
        if !self.has_player(cx) {
            return;
        }
        let Place::Collection(open) = &self.place else {
            return;
        };
        let has_address =
            open.is_plain() && !open.is_liked() && !open.card.uri.starts_with("open:");
        let (uri, first) = (open.card.uri.clone(), open.start_at(0));
        self.tell(Command::SetShuffle { enabled: mixed });
        if has_address {
            self.tell(Command::Play { uri: Some(uri) });
        } else if let Some(start) = first {
            self.start(start, cx);
        }
    }

    fn collection_header(&self, open: &Collection, t: Theme, cx: &Context<Self>) -> AnyElement {
        let note: Option<SharedString> = match &open.problem {
            Some(problem) => Some(problem.clone()),
            None if open.loading && open.songs.is_empty() => Some("Loading songs.".into()),
            None if open.is_files() && self.files.reading && open.songs.is_empty() => {
                Some("Looking through your folders.".into())
            }
            None if open.is_files() && open.songs.is_empty() => {
                Some("No music was found. Kelpline plays MP3, FLAC, M4A, OGG and WAV files.".into())
            }
            None if open.songs.is_empty() && open.offset >= open.total => {
                Some("There are no songs to show here.".into())
            }
            None if open.shown.is_empty() && !open.wanted.is_empty() => {
                Some("Nothing in this list matches.".into())
            }
            None => None,
        };
        let by = if open.is_album {
            self.names(("album-artist", 0), &open.artists, t, cx)
        } else if open.card.detail.is_empty() {
            div()
        } else {
            div().child(SharedString::from(made_by(&open.card.detail)))
        };
        let play_text = if open.is_album {
            "Play album"
        } else if open.is_liked() || open.is_files() {
            "Play all"
        } else {
            "Play playlist"
        };
        let address = if open.is_liked() {
            // Without an account this is a list of its own, which Spotify doesn't have.
            self.has_account().then(|| LIKED_PAGE.to_owned())
        } else {
            web_address(&open.card.uri)
        };
        let short = self.is_short();
        // Spotify's small player shows its songs, and only goes through them in their order.
        let unknown = self.settings.small_player && !open.loading && open.songs.is_empty();
        let find = div()
            .flex_1()
            .min_w(px(120.0))
            .max_w(px(210.0))
            .h(px(40.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .rounded(corner(20.0))
            .bg(t.well(0.25))
            .border_1()
            .border_color(t.rule)
            .text_size(px(15.0))
            .line_height(px(20.0))
            .child(glyph(icon::search, 16.0, t.muted))
            .child(div().flex_1().child(self.find_box.clone()));
        let buttons = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.0))
            .mt(px(if short { 4.0 } else { 10.0 }))
            .child(button(
                "play-all",
                play_text,
                true,
                t,
                cx.listener(|this, _, _, cx| this.play_page(false, cx)),
            ))
            .when(!unknown, |row| {
                row.child(button(
                    "play-mixed",
                    "Shuffle",
                    false,
                    t,
                    cx.listener(|this, _, _, cx| this.play_page(true, cx)),
                ))
            })
            .child(
                icon_button("queue-all", icon::enqueue, "Add all to the queue", t)
                    .on_click(cx.listener(|this, _, _, cx| this.queue_page_songs(cx))),
            )
            .children(address.map(|address| {
                icon_button("open-all", icon::out, "Open in Spotify", t)
                    .on_click(move |_, _, cx| crate::outside::open(&address, cx))
            }))
            .child(find);
        // In a low window the songs need the room more than the cover does.
        let (side, above) = if short { (72.0, 12.0) } else { (136.0, 24.0) };
        let header = div()
            .flex()
            .items_center()
            .gap(px(22.0))
            .child(if open.is_liked() {
                Self::badge(icon::heart_full, side, t)
            } else if open.card.uri == FILES {
                Self::badge(icon::files, side, t)
            } else {
                match (&open.card.image, open.songs.first()) {
                    // A list that was made here has the cover of its first song.
                    (None, Some(first)) => {
                        self.art(first.image.as_deref(), first.small.as_deref(), side, t)
                    }
                    _ => self.card_art(&open.card, side, t),
                }
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .map(|text| match short {
                        true => text.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .child(heading(open.card.name.clone(), t).truncate())
                                .child(label(open.facts(), t.muted).flex_none()),
                        ),
                        false => text
                            .child(title(open.card.name.clone()))
                            .child(by.text_size(px(16.0)).line_height(px(22.0)))
                            .child(label(open.facts(), t.muted)),
                    })
                    .child(buttons),
            );
        div()
            .pt(px(above))
            .child(
                div()
                    .px(px(24.0))
                    .pb(px(12.0))
                    .child(appear(header, format!("page {}", open.id)))
                    .children(note.map(|note| label(note, t.muted).mt(px(16.0))))
                    .when(
                        open.card.uri == FILES && open.songs.is_empty() && !self.files.reading,
                        |d| {
                            d.child(div().flex().mt(px(16.0)).child(button(
                                "choose-music",
                                "Choose a folder",
                                true,
                                t,
                                cx.listener(|this, _, _, cx| this.choose_music(cx)),
                            )))
                        },
                    ),
            )
            .when(!open.songs.is_empty(), |d| {
                d.child(self.column_names(open, t, cx))
            })
            .into_any_element()
    }

    /// The names over the columns, which sort by them when pressed. They have the
    /// same widths as the parts of a row in browse.rs.
    fn column_names(&self, open: &Collection, t: Theme, cx: &Context<Self>) -> AnyElement {
        let name =
            |text: &'static str, order: Order| {
                let on = open.order == order && (order != Order::Own || open.backwards);
                let mark = match (on, open.backwards) {
                    (false, _) => "",
                    (true, false) => " ↑",
                    (true, true) => " ↓",
                };
                div()
                    .id(text)
                    .tab_index(0)
                    .cursor_pointer()
                    .rounded(px(4.0))
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if on { t.signal } else { t.muted })
                    .hover(|s| s.text_color(t.text))
                    .focus_visible(|s| s.bg(t.raised))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.rearrange(|open| open.sort_by(order), cx)
                    }))
                    .child(SharedString::from(format!("{text}{mark}")))
            };
        let columns = self.columns(true, open.is_album);
        div()
            .h(px(34.0))
            .mx(px(12.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .border_b_1()
            .border_color(t.rule)
            .when(columns.number > 0.0, |row| {
                let number = name("#", Order::Own);
                row.child(number.w(px(columns.number)).flex_none().text_center())
            })
            .when(columns.cover > 0.0, |row| {
                row.child(div().w(px(columns.cover)).flex_none())
            })
            .child(match columns.artist > 0.0 {
                true => name("Title", Order::Title).flex_1().into_any_element(),
                // The artists are under the title, so their name is beside it.
                false => div()
                    .flex_1()
                    .flex()
                    .gap(px(14.0))
                    .child(name("Title", Order::Title))
                    .child(name("Artist", Order::Artist))
                    .into_any_element(),
            })
            .when(columns.artist > 0.0, |row| {
                let artist = name("Artist", Order::Artist);
                row.child(artist.w(px(columns.artist)).flex_none())
            })
            .when(columns.album > 0.0, |row| {
                row.child(name("Album", Order::Album).w(px(columns.album)).flex_none())
            })
            .when(columns.added > 0.0, |row| {
                row.child(name("Added", Order::Added).w(px(columns.added)).flex_none())
            })
            .when(columns.beat > 0.0, |row| {
                row.child(div().w(px(columns.beat)).flex_none())
            })
            .child(
                name("Time", Order::Length)
                    .w(px(50.0))
                    .flex_none()
                    .text_right(),
            )
            .child(div().w(px(columns.tools)).flex_none())
            .when(shape().row_lines, |row| row.border_color(t.muted))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::super::browse::test_song;
    use super::*;

    fn album() -> Collection {
        let card = Card {
            uri: "spotify:album:a".into(),
            year: "2019".into(),
            ..Card::default()
        };
        Collection::new(1, card)
    }

    fn page(uris: &[&str], total: usize, taken: usize) -> Page<Track> {
        Page {
            items: uris.iter().map(|u| test_song(u, true)).collect(),
            total,
            taken,
        }
    }

    fn names(c: &Collection) -> Vec<&str> {
        c.shown.iter().map(|i| c.songs[*i].name.as_str()).collect()
    }

    #[test]
    fn pages_continue_after_everything_spotify_sent() {
        let mut c = album();
        assert!(c.has_more() && c.is_album);
        // One of the first three songs was unavailable.
        c.add(page(&["a", "b"], 4, 3));
        assert_eq!((c.offset, c.songs.len()), (3, 2));
        assert_eq!(c.facts(), "2019, 4 songs");
        c.add(page(&["d"], 4, 1));
        assert!(!c.has_more());
        assert_eq!(c.facts(), "2019, 4 songs, 3 min");
        assert_eq!(c.list.item_count(), 3 + EXTRA);
    }

    #[test]
    fn songs_that_are_on_their_way_have_places() {
        let mut c = album();
        assert_eq!(c.next_pages(0), [0]);
        c.add(page(&["a", "b"], 400, 50));
        // 350 more, of which two were unavailable in the first page.
        assert_eq!((c.waiting, c.list.item_count()), (350, 2 + 350 + EXTRA));
        assert_eq!(c.extent().rows, 352);
        // Only the next page is needed, until the user goes far ahead.
        assert_eq!(c.next_pages(1), [50]);
        let there = gpui::ListOffset {
            item_ix: 300,
            offset_in_item: gpui::px(7.0),
        };
        c.list.scroll_to(there);
        assert_eq!(c.next_pages(300), [50, 100, 150, 200]);
        c.add(page(&["c"], 400, 50));
        assert_eq!(c.list.logical_scroll_top(), there);
        // Sorting needs every song, and shows only what is here.
        c.sort_by(Order::Title);
        assert_eq!((c.waiting, c.list.item_count()), (0, 3 + EXTRA));
        assert_eq!(c.next_pages(0), [100, 150, 200, 250]);
    }

    #[test]
    fn liked_songs_are_played_as_a_list_of_their_own() {
        let mut c = album();
        c.add(page(&["a", "b", "c"], 3, 3));
        assert!(matches!(c.start_at(1), Some(Start::In { .. })));
        c.card.uri = LIKED.into();
        let expected = Start::List(vec!["b".into(), "c".into()]);
        assert_eq!(c.start_at(1), Some(expected));
        assert_eq!(c.start_at(9), None);
    }

    #[test]
    fn sorting_turns_around_and_songs_play_in_the_order_shown() {
        let mut c = album();
        c.add(page(&["b", "C", "a"], 4, 3));
        c.sort_by(Order::Title);
        assert_eq!(names(&c), ["a", "b", "C"]);
        c.sort_by(Order::Title);
        assert_eq!(names(&c), ["C", "b", "a"]);
        let expected = Start::List(vec!["b".into(), "a".into()]);
        assert_eq!(c.start_at(1), Some(expected));
        // A page that arrives later finds its place.
        c.add(page(&["bb"], 4, 1));
        assert_eq!(names(&c), ["C", "bb", "b", "a"]);
        c.sort_by(Order::Own);
        assert!(c.is_plain());
        assert_eq!(names(&c), ["b", "C", "a", "bb"]);
    }

    #[test]
    fn finding_looks_at_names_and_artists() {
        let mut c = album();
        c.add(page(&["Night Bus", "Morning"], 2, 2));
        c.songs[1].artists = vec![Name {
            name: "The Night Clerks".into(),
            uri: None,
        }];
        c.find("  NIGHT ");
        assert_eq!(names(&c), ["Night Bus", "Morning"]);
        c.find("bus");
        assert_eq!(names(&c), ["Night Bus"]);
        assert_eq!(c.list.item_count(), 1 + EXTRA);
        c.find("");
        assert_eq!(c.shown.len(), 2);
    }

    #[test]
    fn an_empty_page_ends_the_list() {
        let mut c = album();
        c.add(page(&[], 9, 0));
        assert!(!c.has_more());
    }

    #[test]
    fn discs_are_only_shown_when_there_are_several() {
        let mut c = album();
        c.add(page(&["a", "b"], 2, 2));
        assert_eq!(c.number(&c.songs[0]).as_deref(), Some("1"));
        let mut last = page(&["c"], 3, 1);
        last.items[0].disc = 2;
        c.add(last);
        assert_eq!(c.number(&c.songs[2]).as_deref(), Some("2-1"));
    }

    #[test]
    fn lengths_read_naturally() {
        assert_eq!(length_of(30_000), "1 min");
        assert_eq!(length_of(48 * 60_000), "48 min");
        assert_eq!(length_of(125 * 60_000), "2 hr 5 min");
        assert_eq!(length_of(120 * 60_000), "2 hr");
    }
}
