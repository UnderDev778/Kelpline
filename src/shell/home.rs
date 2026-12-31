//! The home page: what was heard lately, what the user plays most, and for people without
//! a connected account what they may like.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, Div, ListAlignment, ListState, MouseButton, MouseDownEvent, SharedString,
    Stateful, div, list, prelude::*,
};
use kelp_spotify::{
    api::{ApiError, Card, Track},
    open::Picks,
};

use super::{
    Shell,
    browse::{
        EXTRA, Place, Seat, clickable, end_space, from_here_on, full_width, heading_row, two_lines,
    },
    view::{appear, button, glyph, label, title},
};
use crate::{
    assets::icon,
    settings::jot,
    shape::{corner, px},
    theme::Theme,
};

const NARROWEST_COVER: f32 = 164.0;
const SIDE_SPACE: f32 = 16.0;
/// Spotify asks apps to show at most 20 items in a set.
const MOST_COVERS: usize = 14;
const MOST_SONGS: usize = 10;
/// How old the page may get before it is asked for again.
const FRESH: Duration = Duration::from_secs(600);

/// How many covers fit side by side in a panel, and how wide each may be.
pub(super) fn columns_in(panel: f32) -> (usize, f32) {
    let room = panel - 2.0 * SIDE_SPACE;
    let columns = ((room / NARROWEST_COVER) as usize).clamp(2, 8);
    (columns, room / columns as f32)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    Heading(&'static str),
    Album(usize),
    Song(usize),
    Artist(usize),
    /// Covers of songs, which play when they are pressed.
    Pick(Pick, usize),
    PopularAlbum(usize),
    LikelyArtist(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pick {
    ForYou,
    Popular,
}

pub(super) struct Home {
    /// The albums that the latest songs are from.
    albums: Vec<Card>,
    songs: Vec<Track>,
    artists: Vec<Card>,
    picks: Picks,
    picking: bool,
    asked: Option<Instant>,
    loading: bool,
    problem: Option<SharedString>,
    columns: usize,
    cover: f32,
    rows: Vec<Row>,
    list: ListState,
}

impl Default for Home {
    fn default() -> Self {
        Self {
            albums: Vec::new(),
            songs: Vec::new(),
            artists: Vec::new(),
            picks: Picks::default(),
            picking: false,
            asked: None,
            loading: false,
            problem: None,
            columns: 4,
            cover: NARROWEST_COVER,
            rows: Vec::new(),
            list: ListState::new(EXTRA, ListAlignment::Top, gpui::px(240.0)),
        }
    }
}

/// The albums of these songs, each once, with the cover the song came with.
fn albums_of(songs: &[Track]) -> Vec<Card> {
    let mut albums: Vec<Card> = Vec::new();
    for song in songs {
        let Some(album) = &song.album else { continue };
        let Some(uri) = &album.uri else { continue };
        if albums.len() < MOST_COVERS && !albums.iter().any(|a| a.uri == *uri) {
            albums.push(Card {
                uri: uri.clone(),
                name: album.name.clone(),
                detail: song.artist_names(),
                year: String::new(),
                image: song.image.clone(),
                small: song.small.clone(),
            });
        }
    }
    albums
}

impl Home {
    pub fn songs(&self) -> &[Track] {
        &self.songs
    }

    fn picked(&self, pick: Pick) -> &[Track] {
        match pick {
            Pick::ForYou => &self.picks.for_you,
            Pick::Popular => &self.picks.popular,
        }
    }

    /// Covers in lines, under a heading of their own.
    fn lines(
        &self,
        rows: &mut Vec<Row>,
        heading: &'static str,
        count: usize,
        most_lines: usize,
        row: impl Fn(usize) -> Row,
    ) {
        if count > 0 {
            rows.push(Row::Heading(heading));
            let shown = count.min(most_lines * self.columns);
            rows.extend((0..shown).step_by(self.columns).map(row));
        }
    }

    fn lay_out(&mut self) {
        let mut rows = Vec::new();
        let for_you = self.picks.for_you.len();
        self.lines(&mut rows, "Made for you", for_you, 2, |n| {
            Row::Pick(Pick::ForYou, n)
        });
        // Two lines at most, so what is below is never far away.
        let lines = if for_you > 0 { 1 } else { 2 };
        self.lines(
            &mut rows,
            "Heard lately",
            self.albums.len(),
            lines,
            Row::Album,
        );
        let popular = self.picks.popular.len();
        self.lines(&mut rows, "Popular right now", popular, 2, |n| {
            Row::Pick(Pick::Popular, n)
        });
        let artists = match for_you {
            0 => "Popular artists",
            _ => "Artists you may like",
        };
        self.lines(
            &mut rows,
            artists,
            self.picks.artists.len(),
            1,
            Row::LikelyArtist,
        );
        self.lines(
            &mut rows,
            "Popular albums",
            self.picks.albums.len(),
            2,
            Row::PopularAlbum,
        );
        if !self.songs.is_empty() {
            rows.push(Row::Heading("Your most played songs this month"));
            rows.extend((0..self.songs.len()).map(Row::Song));
        }
        let most_played = "Your most played artists this month";
        self.lines(&mut rows, most_played, self.artists.len(), 2, Row::Artist);
        if rows != self.rows {
            self.rows = rows;
            self.list.reset(self.rows.len() + EXTRA);
        }
    }

    /// Shows these picks, but keeps what was made for the user until there is more of it.
    fn take(&mut self, mut picks: Picks) {
        if picks.for_you.is_empty() {
            picks.for_you = std::mem::take(&mut self.picks.for_you);
        }
        self.picks = picks;
        self.lay_out();
    }

    pub fn fit(&mut self, panel: f32) {
        let (columns, cover) = columns_in(panel);
        self.cover = cover;
        if columns != self.columns {
            self.columns = columns;
            self.lay_out();
        }
    }

    pub fn remeasure(&self) {
        self.list.remeasure();
    }
}

fn cover_tile(id: (&'static str, usize), width: f32) -> Stateful<Div> {
    div()
        .id(id)
        .group("cover")
        .relative()
        .w(px(width))
        .flex_none()
        .p(px(8.0))
        .rounded(corner(16.0))
}

/// The sign on a song's cover that pressing it plays it.
fn play_mark(playing: bool, width: f32, t: Theme) -> Div {
    const SIDE: f32 = 40.0;
    let at = width - 16.0 - SIDE;
    div()
        .absolute()
        .left(px(at))
        .top(px(at))
        .size(px(SIDE))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(t.signal)
        .opacity(if playing { 1.0 } else { 0.0 })
        .group_hover("cover", |s| s.opacity(1.0))
        .child(glyph(icon::play, 20.0, t.on_signal))
}

impl Shell {
    /// Asks Spotify for the home page, unless that was done a moment ago.
    pub(super) fn load_home(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client() else { return };
        let fresh = self.home.asked.is_some_and(|at| at.elapsed() < FRESH);
        if self.home.loading || fresh {
            return;
        }
        self.home.loading = true;
        self.home.asked = Some(Instant::now());
        self.load_picks(cx);
        cx.spawn(async move |this, cx| {
            let (recent, songs, artists) = cx
                .background_spawn(async move {
                    (
                        client.recent(),
                        client.top_songs(MOST_SONGS),
                        client.top_artists(MOST_COVERS),
                    )
                })
                .await;
            this.update(cx, |this, cx| {
                let problems = [
                    recent.as_ref().err(),
                    songs.as_ref().err(),
                    artists.as_ref().err(),
                ];
                if problems.contains(&Some(&ApiError::Unauthorized)) {
                    return this.fail(ApiError::Unauthorized.to_string(), cx);
                }
                let home = &mut this.home;
                home.loading = false;
                // Each part can do without the others.
                home.problem = problems
                    .into_iter()
                    .flatten()
                    .next()
                    .map(|e| e.to_string().into());
                if home.problem.is_some() {
                    home.asked = None;
                }
                if let Ok(recent) = &recent {
                    home.albums = albums_of(recent);
                }
                if let Ok(songs) = songs {
                    home.songs = songs;
                }
                if let Ok(artists) = artists {
                    home.artists = artists;
                }
                home.lay_out();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Looks for music that the user may like. Accounts have what Spotify knows of them.
    fn load_picks(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client().filter(|c| c.open().is_some()) else {
            self.home.picks = Picks::default();
            return;
        };
        if self.home.picking {
            return;
        }
        self.home.picking = true;
        cx.spawn(async move |this, cx| {
            let (say, said) = async_channel::unbounded();
            let look = cx.background_spawn(async move {
                let Some(open) = client.open() else { return };
                let (kept, renew) = open.kept_picks();
                let _ = say.try_send(kept);
                if !renew {
                    return;
                }
                let country = kelp_windows::country().unwrap_or_default();
                let first = |picks: &Picks| drop(say.try_send(picks.clone()));
                match open.new_picks(&country, first) {
                    Ok(picks) => drop(say.try_send(picks)),
                    // The page can do without them.
                    Err(problem) => jot(&format!("looking for music to suggest: {problem}")),
                }
            });
            while let Ok(picks) = said.recv().await {
                let told = this.update(cx, |this, cx| {
                    if this.has_open() {
                        this.home.take(picks);
                        cx.notify();
                    }
                });
                if told.is_err() {
                    return;
                }
            }
            look.await;
            this.update(cx, |this, cx| {
                this.home.picking = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Fits the covers of whichever page has them to the panel's width.
    pub(super) fn fit_covers(&mut self, panel: f32) {
        self.home.fit(panel);
        self.fit_search(panel);
        if let Place::Artist(artist) = &mut self.place {
            artist.fit(panel);
        }
    }

    pub(super) fn home_page(&self, t: Theme, cx: &mut Context<Self>) -> AnyElement {
        let build = cx.processor(move |this: &mut Self, i: usize, _, cx| {
            let row = i
                .checked_sub(1)
                .and_then(|n| this.home.rows.get(n))
                .copied();
            let home = &this.home;
            let item = match (i, row) {
                (0, _) => this.home_header(t, cx),
                (_, Some(Row::Heading(title))) => heading_row(title, t),
                (_, Some(Row::Album(from))) => this.cover_row(
                    "recent",
                    &home.albums,
                    from,
                    home.columns,
                    home.cover,
                    t,
                    cx,
                ),
                (_, Some(Row::Artist(from))) => {
                    this.cover_row("most", &home.artists, from, home.columns, home.cover, t, cx)
                }
                (_, Some(Row::PopularAlbum(from))) => {
                    let albums = &home.picks.albums;
                    this.cover_row("popular", albums, from, home.columns, home.cover, t, cx)
                }
                (_, Some(Row::LikelyArtist(from))) => {
                    let artists = &home.picks.artists;
                    this.cover_row("likely", artists, from, home.columns, home.cover, t, cx)
                }
                (_, Some(Row::Pick(pick, from))) => this.pick_row(pick, from, t, cx),
                (_, Some(Row::Song(n))) => match home.songs.get(n) {
                    Some(song) => {
                        let play = move |this: &mut Self, cx: &mut Context<Self>| {
                            let start = from_here_on(&this.home.songs, n);
                            this.start(start, cx);
                        };
                        this.song_row(i, song, Seat::default(), play, t, cx)
                    }
                    None => div().into_any_element(),
                },
                (_, None) => end_space(),
            };
            this.fetch_pictures(cx);
            full_width(item)
        });
        list(self.home.list.clone(), build)
            .size_full()
            .into_any_element()
    }

    /// Only there when it has something to say; otherwise the music comes first.
    fn home_header(&self, t: Theme, cx: &Context<Self>) -> AnyElement {
        let empty = self.home.rows.is_empty();
        let open = self.has_open();
        let note: Option<SharedString> = match &self.home.problem {
            Some(problem) => Some(problem.clone()),
            None if self.home.loading && empty => Some("Loading what you played.".into()),
            None if self.home.picking && empty => Some("Looking for music you may like.".into()),
            None if empty && open => Some(
                "Search above for a song, an album or an artist. You can also paste a link from Spotify there.".into(),
            ),
            None if empty => Some("Choose a playlist on the left, or search above.".into()),
            None => None,
        };
        let resume = self.waiting_song().map(|name| {
            div().flex().child(button(
                "resume",
                format!("Go on with {name}"),
                true,
                t,
                cx.listener(|this, _, _, cx| this.play_last(cx)),
            ))
        });
        let signs_in = open && self.settings.small_player && !self.settings.signed_in;
        let ask = |text: &'static str, button: gpui::Stateful<gpui::Div>| {
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(label(text, t.text))
                .child(div().flex().child(button))
        };
        let sign_in = match (signs_in, self.misses_account()) {
            (true, _) => {
                let go = cx.listener(|this, _, _, cx| this.sign_in_small(cx));
                Some(ask(
                    "Log in once to hear whole songs. A Free account is enough.",
                    button("home-sign-in", "Log in with Spotify", true, t, go),
                ))
            }
            (_, true) => {
                let go = cx.listener(|this, _, _, cx| this.connect_again(cx));
                Some(ask(
                    "Your player works, but your Spotify account isn't connected. Connect it to see your playlists and liked songs.",
                    button("home-connect", "Connect again", true, t, go),
                ))
            }
            _ => None,
        };
        let newer = self.renew_card(true, t, cx);
        let tall = empty || sign_in.is_some() || newer.is_some();
        let head = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .children(newer)
            .when(empty, |head| head.child(title("Home")))
            .children(sign_in)
            .children(note.map(|note| label(note, t.muted)))
            .children(resume);
        div()
            .pt(px(if tall { 24.0 } else { 14.0 }))
            .px(px(24.0))
            .child(appear(head, "home"))
            .into_any_element()
    }

    /// One line of songs as covers. Pressing one plays it and then the ones after it.
    fn pick_row(&self, pick: Pick, from: usize, t: Theme, cx: &Context<Self>) -> AnyElement {
        let (columns, width) = (self.home.columns, self.home.cover);
        let songs = self.home.picked(pick);
        let shown = songs.iter().enumerate().skip(from).take(columns);
        let group = match pick {
            Pick::ForYou => "for-you",
            Pick::Popular => "popular-song",
        };
        let current = self.now.item().map(|item| item.uri.as_str());
        div()
            .flex()
            .px(px(SIDE_SPACE))
            .children(shown.map(|(i, song)| {
                let art = self.art(
                    song.image.as_deref(),
                    song.small.as_deref(),
                    width - 16.0,
                    t,
                );
                let playing = current == Some(song.uri.as_str());
                let lines = two_lines(song.name.clone(), song.artist_names(), t);
                let (asked, queued) = (song.clone(), song.clone());
                let cover = cover_tile((group, i), width)
                    .child(art)
                    .child(
                        lines
                            .mt(px(10.0))
                            .when(playing, |lines| lines.text_color(t.signal)),
                    )
                    .child(play_mark(playing, width, t));
                clickable(cover, t)
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                            this.open_menu(asked.clone(), e.position, cx)
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, _, cx| {
                            this.add_to_queue(queued.uri.clone(), &queued.name, cx)
                        }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let start = from_here_on(this.home.picked(pick), i);
                        this.start(start, cx);
                    }))
            }))
            .into_any_element()
    }

    /// One line of covers, each leading to its own page.
    #[expect(clippy::too_many_arguments, reason = "each is a plain part of the row")]
    pub(super) fn cover_row(
        &self,
        group: &'static str,
        cards: &[Card],
        from: usize,
        columns: usize,
        width: f32,
        t: Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let shown = cards.iter().enumerate().skip(from).take(columns);
        div()
            .flex()
            .px(px(SIDE_SPACE))
            .children(shown.map(|(i, card)| {
                let to = card.clone();
                // An artist's own page doesn't repeat the artist's name.
                let below = match (card.year.as_str(), card.detail.as_str()) {
                    ("", detail) => detail.to_owned(),
                    (year, "") => year.to_owned(),
                    (year, detail) if group.starts_with("found") => format!("{detail}, {year}"),
                    (year, _) => year.to_owned(),
                };
                let cover = cover_tile((group, i), width)
                    .child(self.card_art(card, width - 16.0, t))
                    .child(two_lines(card.name.clone(), below, t).mt(px(10.0)));
                let (asked, queued) = (card.clone(), card.clone());
                clickable(cover, t)
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                            this.open_card_menu(asked.clone(), e.position, cx)
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, _, cx| this.queue_card(&queued, cx)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.open(to.clone(), cx)))
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::super::browse::test_song;
    use super::*;
    use kelp_spotify::api::Link as Name;

    fn song(album: &str) -> Track {
        Track {
            album: Some(Name {
                name: album.into(),
                uri: Some(format!("spotify:album:{album}")),
            }),
            image: Some("cover".into()),
            ..test_song("a", true)
        }
    }

    #[test]
    fn albums_are_listed_once_in_the_order_they_were_heard() {
        let songs = [song("x"), song("y"), song("x"), test_song("no-album", true)];
        let names: Vec<_> = albums_of(&songs).into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["x", "y"]);
        let many: Vec<Track> = (0..40).map(|i| song(&i.to_string())).collect();
        assert_eq!(albums_of(&many).len(), MOST_COVERS);
    }

    #[test]
    fn empty_parts_leave_no_heading_behind() {
        let mut home = Home::default();
        home.lay_out();
        assert!(home.rows.is_empty());
        home.songs = vec![test_song("a", true)];
        home.albums = (0..14).map(|_| Card::default()).collect();
        home.fit(1000.0);
        assert_eq!(home.columns, 5);
        assert_eq!(
            home.rows[..4],
            [
                Row::Heading("Heard lately"),
                Row::Album(0),
                Row::Album(5),
                Row::Heading("Your most played songs this month"),
            ]
        );
        assert_eq!(home.list.item_count(), home.rows.len() + EXTRA);
    }

    #[test]
    fn covers_always_fill_the_panel() {
        assert_eq!(columns_in(1000.0), (5, 193.6));
        assert_eq!(columns_in(300.0).0, 2);
        assert_eq!(columns_in(4000.0).0, 8);
    }
}
