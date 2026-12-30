//! Artist pages: a few songs, then albums and singles as covers.

use gpui::{AnyElement, Context, ListAlignment, ListState, SharedString, div, list, prelude::*};

use kelp_spotify::api::{ApiError, Card, Page, Release, Track};

use super::{
    Shell,
    browse::{EXTRA, Place, Seat, end_space, from_here_on, full_width, heading_row},
    home::columns_in,
    view::{appear, button, label, title, web_address},
};
use crate::{
    shape::{px, shape},
    theme::Theme,
};

/// Spotify asks apps to show at most 20 items in a set and link to the rest.
const MOST_RELEASES: usize = 20;

pub(super) struct Artist {
    id: u64,
    pub card: Card,
    songs: Vec<Track>,
    albums: Vec<Card>,
    singles: Vec<Card>,
    /// Whether Spotify has more releases than are shown here.
    more: bool,
    loading: bool,
    problem: Option<SharedString>,
    columns: usize,
    cover: f32,
    rows: Vec<Row>,
    list: ListState,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    Heading(&'static str),
    Song(usize),
    /// One line of covers, starting at this release.
    Covers(Release, usize),
}

fn rows_of(songs: usize, albums: usize, singles: usize, columns: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    if songs > 0 {
        rows.push(Row::Heading("Songs"));
        rows.extend((0..songs).map(Row::Song));
    }
    for (title, kind, count) in [
        ("Albums", Release::Album, albums),
        ("Singles and EPs", Release::Single, singles),
    ] {
        if count > 0 {
            rows.push(Row::Heading(title));
            rows.extend((0..count).step_by(columns).map(|n| Row::Covers(kind, n)));
        }
    }
    rows
}

impl Artist {
    pub fn songs(&self) -> &[Track] {
        &self.songs
    }

    fn new(id: u64, card: Card) -> Self {
        Self {
            id,
            card,
            songs: Vec::new(),
            albums: Vec::new(),
            singles: Vec::new(),
            more: false,
            loading: true,
            problem: None,
            columns: 4,
            cover: 160.0,
            rows: Vec::new(),
            list: ListState::new(EXTRA, ListAlignment::Top, gpui::px(240.0)),
        }
    }

    fn releases(&self, kind: Release) -> &Vec<Card> {
        match kind {
            Release::Album => &self.albums,
            Release::Single => &self.singles,
        }
    }

    /// Adds a page and returns where the next one starts, if another is wanted.
    fn add(&mut self, kind: Release, offset: usize, page: Page<Card>) -> Option<usize> {
        let list = match kind {
            Release::Album => &mut self.albums,
            Release::Single => &mut self.singles,
        };
        for card in page.items {
            // The same release can be listed twice.
            if list.len() < MOST_RELEASES && !list.iter().any(|c| c.uri == card.uri) {
                list.push(card);
            }
        }
        let next = offset + page.taken;
        let ended = page.taken == 0 || next >= page.total;
        let full = list.len() >= MOST_RELEASES;
        self.more |= full && !ended;
        self.lay_out();
        (!ended && !full).then_some(next)
    }

    fn lay_out(&mut self) {
        let rows = rows_of(
            self.songs.len(),
            self.albums.len(),
            self.singles.len(),
            self.columns,
        );
        // Keeps the scroll position when rows were only added at the end.
        let same = self.rows.iter().zip(&rows).take_while(|(a, b)| a == b);
        let kept = same.count();
        self.list
            .splice(kept + 1..self.rows.len() + 1, rows.len() - kept);
        self.rows = rows;
    }

    /// Fits as many covers side by side as the panel has room for.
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

impl Shell {
    pub(super) fn open_artist(&mut self, card: Card, cx: &mut Context<Self>) {
        let Some(client) = self.client() else { return };
        let id = self.next_page_id();
        let uri = card.uri.clone();
        self.go_to(Place::Artist(Artist::new(id, card)), cx);
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn({
                    let (client, uri) = (client.clone(), uri.clone());
                    async move {
                        let card = client.artist(&uri)?;
                        let songs = client.songs_by(&card.name, &uri)?;
                        Ok((card, songs))
                    }
                })
                .await;
            let go_on = this.update(cx, |this, cx| {
                this.artist_answer(id, found, cx, |artist, (card, songs)| {
                    artist.card = card;
                    artist.songs = songs;
                    artist.lay_out();
                })
            });
            if !matches!(go_on, Ok(Some(()))) {
                return;
            }
            for kind in [Release::Album, Release::Single] {
                let mut offset = Some(0);
                while let Some(from) = offset {
                    let (client, uri) = (client.clone(), uri.clone());
                    let page = cx
                        .background_spawn(async move { client.releases(&uri, kind, from) })
                        .await;
                    let next = this.update(cx, |this, cx| {
                        this.artist_answer(id, page, cx, |artist, page| {
                            artist.add(kind, from, page)
                        })
                    });
                    let Ok(Some(next)) = next else { return };
                    offset = next;
                }
            }
            this.update(cx, |this, cx| {
                if let Some(artist) = this.artist_mut(id) {
                    artist.loading = false;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn artist_mut(&mut self, id: u64) -> Option<&mut Artist> {
        self.places_mut().find_map(|place| match place {
            Place::Artist(a) if a.id == id => Some(a),
            _ => None,
        })
    }

    /// Hands an answer to its page. `None` means loading should stop, because it
    /// failed or the page is gone.
    fn artist_answer<T, R>(
        &mut self,
        id: u64,
        answer: Result<T, ApiError>,
        cx: &mut Context<Self>,
        use_it: impl FnOnce(&mut Artist, T) -> R,
    ) -> Option<R> {
        if matches!(answer, Err(ApiError::Unauthorized)) {
            self.fail(ApiError::Unauthorized.to_string(), cx);
            return None;
        }
        let artist = self.artist_mut(id)?;
        cx.notify();
        match answer {
            Ok(answer) => Some(use_it(artist, answer)),
            Err(e) => {
                artist.loading = false;
                artist.problem = Some(e.to_string().into());
                None
            }
        }
    }

    fn play_by_artist(&mut self, n: usize, cx: &mut Context<Self>) {
        if let Place::Artist(artist) = &self.place {
            let start = from_here_on(&artist.songs, n);
            self.start(start, cx);
        }
    }

    pub(super) fn artist_page(
        &self,
        open: &Artist,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let build = cx.processor(move |this: &mut Self, i: usize, _, cx| {
            let Place::Artist(open) = &this.place else {
                return div().into_any_element();
            };
            let item = match (i, i.checked_sub(1).and_then(|n| open.rows.get(n))) {
                (0, _) => this.artist_header(open, t, cx),
                (_, Some(Row::Heading(title))) => heading_row(title, t),
                (_, Some(&Row::Song(n))) => match open.songs.get(n) {
                    Some(song) => {
                        let play =
                            move |this: &mut Self, cx: &mut Context<Self>| this.play_by_artist(n, cx);
                        this.song_row(i, song, Seat::default(), play, t, cx)
                    }
                    None => div().into_any_element(),
                },
                (_, Some(&Row::Covers(kind, from))) => {
                    let group = match kind {
                        Release::Album => "album",
                        Release::Single => "single",
                    };
                    let cards = open.releases(kind);
                    this.cover_row(group, cards, from, open.columns, open.cover, t, cx)
                }
                (_, None) => div()
                    .when(open.more, |end| {
                        end.px(px(24.0)).pt(px(16.0)).child(label(
                            "Only the first 20 of each are shown. Open the artist in Spotify for the rest.",
                            t.muted,
                        ))
                    })
                    .child(end_space())
                    .into_any_element(),
            };
            this.fetch_pictures(cx);
            full_width(item)
        });
        list(open.list.clone(), build)
            .size_full()
            .into_any_element()
    }

    fn artist_header(&self, open: &Artist, t: Theme, cx: &Context<Self>) -> AnyElement {
        let note: Option<SharedString> = match &open.problem {
            Some(problem) => Some(problem.clone()),
            None if open.loading && open.rows.is_empty() => Some("Loading from Spotify.".into()),
            None if !open.loading && open.rows.is_empty() => {
                Some("Spotify has nothing to show for this artist.".into())
            }
            None => None,
        };
        // An artist's picture and name are larger than those of a list.
        let (side, name) = match self.is_short() {
            true => (96.0, 32.0),
            false => (208.0, shape().title_size() * 1.45),
        };
        let header = div()
            .flex()
            .items_center()
            .gap(px(24.0))
            .child(self.card_art(&open.card, side, t))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        title(open.card.name.clone())
                            .text_size(px(name))
                            .line_height(px(name * 1.15)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(10.0))
                            .when(!open.songs.is_empty(), |row| {
                                row.child(button(
                                    "play-artist",
                                    "Play songs",
                                    true,
                                    t,
                                    cx.listener(|this, _, _, cx| this.play_by_artist(0, cx)),
                                ))
                            })
                            .children(web_address(&open.card.uri).map(|address| {
                                button(
                                    "open-artist",
                                    "Open in Spotify",
                                    false,
                                    t,
                                    move |_, _, cx| crate::outside::open(&address, cx),
                                )
                            })),
                    ),
            );
        div()
            .pt(px(24.0))
            .pb(px(8.0))
            .px(px(24.0))
            .child(appear(header, format!("page {}", open.id)))
            .children(note.map(|note| label(note, t.muted).mt(px(16.0))))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::super::browse::test_song;
    use super::*;

    fn page(range: std::ops::Range<usize>, total: usize) -> Page<Card> {
        let items: Vec<Card> = range
            .map(|n| Card {
                uri: format!("spotify:album:{n}"),
                ..Card::default()
            })
            .collect();
        Page {
            taken: items.len(),
            items,
            total,
        }
    }

    fn artist() -> Artist {
        Artist::new(1, Card::default())
    }

    #[test]
    fn releases_stop_at_the_limit_and_say_there_are_more() {
        let mut a = artist();
        assert_eq!(a.add(Release::Album, 0, page(0..10, 57)), Some(10));
        assert!(!a.more);
        assert_eq!(a.add(Release::Album, 10, page(10..20, 57)), None);
        assert!(a.more);
        assert_eq!(a.albums.len(), MOST_RELEASES);
    }

    #[test]
    fn repeated_releases_are_shown_once_and_empty_pages_end_it() {
        let mut a = artist();
        assert_eq!(a.add(Release::Single, 0, page(0..3, 6)), Some(3));
        assert_eq!(a.add(Release::Single, 3, page(1..4, 6)), None);
        assert_eq!(a.singles.len(), 4);
        assert_eq!(a.add(Release::Album, 0, page(0..0, 9)), None);
        assert!(!a.more);
    }

    #[test]
    fn covers_fill_rows_and_the_list_keeps_count() {
        let mut a = artist();
        a.songs = vec![test_song("a", true), test_song("b", true)];
        a.add(Release::Album, 0, page(0..5, 5));
        assert_eq!(
            a.rows,
            [
                Row::Heading("Songs"),
                Row::Song(0),
                Row::Song(1),
                Row::Heading("Albums"),
                Row::Covers(Release::Album, 0),
                Row::Covers(Release::Album, 4),
            ]
        );
        assert_eq!(a.list.item_count(), 6 + EXTRA);

        a.fit(1000.0);
        assert_eq!((a.columns, a.cover), (5, 193.6));
        assert_eq!(a.list.item_count(), 5 + EXTRA);
        a.fit(100.0);
        assert_eq!(a.columns, 2);
    }
}
