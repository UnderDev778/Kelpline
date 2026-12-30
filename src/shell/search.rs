//! The search page: the best result, then songs, artists, albums and playlists.
//! One kind at a time goes on for as long as Spotify has more.

use std::time::Duration;

use gpui::{AnyElement, Context, Div, FontWeight, SharedString, div, list, prelude::*};
use kelp_spotify::api::{ApiError, Card, Kind, Results, SEARCH_LIMIT, Track};
use url::Url;

use super::{
    Shell,
    browse::{
        EXTRA, Place, Seat, clickable, end_space, from_here_on, full_width, heading_row, tip,
        two_lines,
    },
    home::columns_in,
    view::{button, from_spotify, glyph, heading, icon_button, label},
    widgets::pill,
};
use crate::{
    assets::icon,
    shape::{corner, px, title_font},
    theme::Theme,
};

/// Long enough to skip most half-typed words, short enough to feel immediate.
const TYPING_PAUSE: Duration = Duration::from_millis(300);
/// The open catalogue only takes about twenty searches a minute.
const OPEN_PAUSE: Duration = Duration::from_millis(600);
/// How many songs are shown while the other kinds are shown too.
const FIRST_SONGS: usize = 5;
/// How close to the end of the results the next page is requested.
const LOOK_AHEAD: usize = 8;

const KINDS: [(&str, Option<Kind>); 5] = [
    ("All", None),
    ("Songs", Some(Kind::Song)),
    ("Artists", Some(Kind::Artist)),
    ("Albums", Some(Kind::Album)),
    ("Playlists", Some(Kind::Playlist)),
];

enum Found {
    Loading,
    Ready(Results),
    Failed(SharedString),
}

/// How far the results of one kind go.
#[derive(Clone, Copy, Default)]
struct Reach {
    asked: usize,
    ended: bool,
}

pub(super) struct Search {
    query: String,
    found: Found,
    /// The only kind to show, if the user chose one.
    kind: Option<Kind>,
    reach: [Reach; 4],
    loading: bool,
    columns: usize,
    cover: f32,
    rows: Vec<Row>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    Top,
    Heading(&'static str),
    Song(usize),
    /// One line of covers, starting at this one.
    Covers(Kind, usize),
}

/// The result people most likely meant.
#[derive(Clone, Debug, PartialEq)]
enum Top {
    Page(Card, &'static str),
    /// The first song.
    Song,
}

fn top_of(results: &Results, query: &str) -> Option<Top> {
    let same = |card: &&Card| card.name.to_lowercase() == query.to_lowercase();
    if let Some(artist) = results.artists.iter().find(same) {
        return Some(Top::Page(artist.clone(), "Artist"));
    }
    if results.tracks.first().is_some_and(|t| t.playable) {
        return Some(Top::Song);
    }
    let first = |cards: &[Card], kind| cards.first().map(|c| Top::Page(c.clone(), kind));
    first(&results.artists, "Artist")
        .or_else(|| first(&results.albums, "Album"))
        .or_else(|| first(&results.playlists, "Playlist"))
}

fn cards_of(results: &Results, kind: Kind) -> &[Card] {
    match kind {
        Kind::Song => &[],
        Kind::Artist => &results.artists,
        Kind::Album => &results.albums,
        Kind::Playlist => &results.playlists,
    }
}

fn rows_of(results: &Results, kind: Option<Kind>, columns: usize) -> Vec<Row> {
    let covers = |kind: Kind, most: usize| {
        let count = cards_of(results, kind).len().min(most);
        (0..count)
            .step_by(columns)
            .map(move |n| Row::Covers(kind, n))
    };
    match kind {
        Some(Kind::Song) => (0..results.tracks.len()).map(Row::Song).collect(),
        Some(kind) => covers(kind, usize::MAX).collect(),
        None if results.is_empty() => Vec::new(),
        None => {
            let mut rows = vec![Row::Top];
            let mut add = |name, part: Vec<Row>| {
                if !part.is_empty() {
                    rows.push(Row::Heading(name));
                    rows.extend(part);
                }
            };
            let songs = results.tracks.len().min(FIRST_SONGS);
            add("Songs", (0..songs).map(Row::Song).collect());
            add("Artists", covers(Kind::Artist, columns).collect());
            add("Albums", covers(Kind::Album, columns).collect());
            add("Playlists", covers(Kind::Playlist, columns).collect());
            rows
        }
    }
}

/// Another site's own search page, to be opened in the browser.
pub(super) fn search_at(site: &str, name: &str, text: &str) -> Option<String> {
    Some(Url::parse_with_params(site, [(name, text)]).ok()?.into())
}

pub(super) fn at_youtube(text: &str) -> Option<String> {
    search_at("https://www.youtube.com/results", "search_query", text)
}

/// For songs that aren't found without a key. A link copied there works in the search.
fn at_spotify(text: &str) -> Option<String> {
    let mut page = Url::parse("https://open.spotify.com/search").ok()?;
    page.path_segments_mut().ok()?.push(text);
    Some(page.into())
}

pub(super) fn at_soundcloud(text: &str) -> Option<String> {
    search_at("https://soundcloud.com/search", "q", text)
}

/// The other sites, each with its own search for the same words.
fn sites(query: &str, open: bool) -> impl Iterator<Item = (usize, &'static str, String)> {
    let sites = [
        ("Spotify", at_spotify(query).filter(|_| open)),
        ("YouTube", at_youtube(query)),
        ("SoundCloud", at_soundcloud(query)),
    ];
    let sites = sites.into_iter().enumerate();
    sites.filter_map(|(id, (name, address))| Some((id, name, address?)))
}

pub(super) fn lyrics_of(song: &str, artist: &str) -> Option<String> {
    search_at(
        "https://genius.com/search",
        "q",
        &format!("{artist} {song}"),
    )
}

impl Search {
    fn new(query: String, kind: Option<Kind>) -> Self {
        Self {
            query,
            found: Found::Loading,
            kind,
            reach: [Reach::default(); 4],
            loading: false,
            columns: 4,
            cover: 160.0,
            rows: Vec::new(),
        }
    }

    pub fn songs(&self) -> &[Track] {
        match &self.found {
            Found::Ready(results) => &results.tracks,
            _ => &[],
        }
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    fn lay_out(&mut self) {
        self.rows = match &self.found {
            Found::Ready(results) => rows_of(results, self.kind, self.columns),
            _ => Vec::new(),
        };
    }

    /// Returns whether the rows changed.
    fn fit(&mut self, panel: f32) -> bool {
        let (columns, cover) = columns_in(panel);
        self.cover = cover;
        let changed = columns != self.columns;
        if changed {
            self.columns = columns;
            self.lay_out();
        }
        changed
    }
}

impl Shell {
    pub(super) fn search_changed(&mut self, text: &str, cx: &mut Context<Self>) {
        let query = text.trim().to_owned();
        let shown = self.search.as_ref().map_or("", |s| &s.query);
        let searching = matches!(self.place, Place::Search);
        // Clicking the empty box on another page asks for nothing yet.
        if shown == query || (query.is_empty() && !searching) {
            return;
        }
        // Any answer still on its way is for older text and will be ignored.
        self.search_turn += 1;
        let turn = self.search_turn;
        cx.notify();
        let Some(client) = self.client().filter(|_| !query.is_empty()) else {
            self.search = None;
            self.place = Place::Home;
            return self.load_home(cx);
        };
        let kind = self.search.as_ref().and_then(|s| s.kind);
        self.search = Some(Search::new(query.clone(), kind.filter(|_| searching)));
        if !searching {
            self.go_to(Place::Search, cx);
        }
        self.results_list.reset(EXTRA);
        cx.spawn(async move |this, cx| {
            let pause = match client.open() {
                Some(_) => OPEN_PAUSE,
                None => TYPING_PAUSE,
            };
            cx.background_executor().timer(pause).await;
            let current = this.update(cx, |this, _| this.search_turn == turn);
            if !matches!(current, Ok(true)) {
                return;
            }
            let result = cx
                .background_spawn(async move { client.search(&query) })
                .await;
            this.update(cx, |this, cx| {
                if this.search_turn != turn {
                    return;
                }
                let found = match result {
                    Ok(results) => Found::Ready(results),
                    Err(ApiError::Unauthorized) => {
                        return this.fail(ApiError::Unauthorized.to_string(), cx);
                    }
                    Err(e) => Found::Failed(e.to_string().into()),
                };
                if let Some(search) = &mut this.search {
                    search.found = found;
                    search.reach = [Reach {
                        asked: SEARCH_LIMIT,
                        ended: false,
                    }; 4];
                    search.lay_out();
                    this.results_list.reset(search.rows.len() + EXTRA);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn clear_search(&mut self, cx: &mut Context<Self>) {
        self.search_box
            .update(cx, |input, cx| input.set_text("", cx));
        self.search_changed("", cx);
        cx.notify();
    }

    pub(super) fn fit_search(&mut self, panel: f32) {
        if let Some(search) = &mut self.search
            && search.fit(panel)
        {
            self.results_list.reset(search.rows.len() + EXTRA);
        }
    }

    fn show_kind(&mut self, kind: Option<Kind>, cx: &mut Context<Self>) {
        if let Some(search) = &mut self.search {
            search.kind = kind;
            search.lay_out();
            self.results_list.reset(search.rows.len() + EXTRA);
            cx.notify();
        }
    }

    /// Asks for the next page of the chosen kind.
    fn more_results(&mut self, cx: &mut Context<Self>) {
        let (Some(client), turn) = (self.client(), self.search_turn) else {
            return;
        };
        let Some(search) = &mut self.search else {
            return;
        };
        let Some(kind) = search.kind else { return };
        let reach = search.reach[kind as usize];
        if search.loading || reach.ended || !matches!(search.found, Found::Ready(_)) {
            return;
        }
        search.loading = true;
        let query = search.query.clone();
        cx.spawn(async move |this, cx| {
            let answer = cx
                .background_spawn(async move { client.search_more(&query, kind, reach.asked) })
                .await;
            this.update(cx, |this, cx| {
                if this.search_turn != turn {
                    return;
                }
                let Some(search) = &mut this.search else {
                    return;
                };
                search.loading = false;
                let reach = &mut search.reach[kind as usize];
                reach.asked += SEARCH_LIMIT;
                // What is there already is worth more than a message about this.
                reach.ended = !matches!(answer, Ok((_, true)));
                if let (Ok((more, _)), Found::Ready(results)) = (answer, &mut search.found) {
                    results.add(more);
                    let before = search.rows.len();
                    search.lay_out();
                    if search.kind == Some(kind) {
                        // Later rows go before the end space, so the place the
                        // user has scrolled to stays where it is.
                        let last = before.saturating_sub(1);
                        this.results_list
                            .splice(last + 1..before + 1, search.rows.len() - last);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Plays a found song and then the ones listed after it.
    fn play_found(&mut self, n: usize, cx: &mut Context<Self>) {
        if let Some(Search {
            found: Found::Ready(results),
            ..
        }) = &self.search
        {
            let start = from_here_on(&results.tracks, n);
            self.start(start, cx);
        }
    }

    fn top_result(
        &self,
        results: &Results,
        query: &str,
        t: Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(top) = top_of(results, query) else {
            return div().into_any_element();
        };
        let (image, small, name, detail) = match &top {
            Top::Page(card, kind) => {
                let detail = match card.detail.is_empty() {
                    true => (*kind).to_owned(),
                    false => match card.detail.strip_prefix("On ") {
                        Some(place) => format!("{kind} on {place}"),
                        None => format!("{kind} by {}", card.detail),
                    },
                };
                (
                    card.image.clone(),
                    card.small.clone(),
                    card.name.clone(),
                    detail,
                )
            }
            Top::Song => {
                let song = &results.tracks[0];
                let detail = format!("Song by {}", song.artist_names());
                (
                    song.image.clone(),
                    song.small.clone(),
                    song.name.clone(),
                    detail,
                )
            }
        };
        let action = match top {
            Top::Song => "Play",
            Top::Page(..) => "Open",
        };
        let first = matches!(top, Top::Song).then(|| {
            let (uri, name) = (
                results.tracks[0].uri.clone(),
                results.tracks[0].name.clone(),
            );
            icon_button("queue-top", icon::enqueue, "Add to the queue", t).on_click(cx.listener(
                move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.add_to_queue(uri.clone(), &name, cx);
                },
            ))
        });
        let sheet = div()
            .id("top-result")
            .mx(px(24.0))
            .p(px(14.0))
            .flex()
            .items_center()
            .gap(px(18.0))
            .rounded(corner(18.0))
            .bg(t.wash(0.07))
            .child(self.art(image.as_deref(), small.as_deref(), 92.0, t))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(label("Top result", t.muted))
                    .child(
                        div()
                            .truncate()
                            .font_family(title_font())
                            .text_size(px(28.0))
                            .line_height(px(36.0))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .child(SharedString::from(name)),
                    )
                    .child(label(detail, t.muted).truncate()),
            )
            .children(first)
            .child(
                div()
                    .px(px(20.0))
                    .py(px(9.0))
                    .rounded(corner(20.0))
                    .bg(t.signal)
                    .text_color(t.on_signal)
                    .font_weight(FontWeight::BOLD)
                    .child(action),
            );
        clickable(sheet, t)
            .on_click(cx.listener(move |this, _, _, cx| match &top {
                Top::Page(card, _) => this.open(card.clone(), cx),
                Top::Song => this.play_found(0, cx),
            }))
            .into_any_element()
    }

    fn search_header(&self, search: &Search, t: Theme, cx: &Context<Self>) -> AnyElement {
        let open = self.has_open();
        let note: SharedString = match &search.found {
            Found::Loading if open => "Searching.".into(),
            Found::Loading => "Searching Spotify.".into(),
            Found::Failed(problem) => problem.clone(),
            Found::Ready(results) if results.is_empty() => {
                "Nothing found. Check the spelling or try fewer words.".into()
            }
            Found::Ready(_) if search.rows.is_empty() => "Nothing of this kind was found.".into(),
            Found::Ready(_) => SharedString::default(),
        };
        let found = !search.rows.is_empty();
        // Without an account there are only the user's own playlists to find.
        let kinds = KINDS
            .iter()
            .filter(|(_, kind)| !open || *kind != Some(Kind::Playlist));
        let kinds = kinds.enumerate().map(|(i, (name, kind))| {
            let kind = *kind;
            pill(("kind", i), *name, kind == search.kind, t)
                .on_click(cx.listener(move |this, _, _, cx| this.show_kind(kind, cx)))
        });
        let quick = sites(&search.query, open).map(|(id, name, address)| {
            pill(("quick", id), name, false, t)
                .gap(px(6.0))
                .child(glyph(icon::out, 15.0, t.muted))
                .tooltip(tip(format!("Search {name} in your browser"), t))
                .on_click(move |_, _, cx| crate::outside::open(&address, cx))
        });
        div()
            .pt(px(22.0))
            .pb(px(14.0))
            .px(px(24.0))
            .child(heading(format!("Results for {}", search.query), t).truncate())
            .when(!note.is_empty(), |head| head.child(label(note, t.muted)))
            .child(
                div()
                    .mt(px(12.0))
                    .flex()
                    .flex_wrap()
                    .gap(px(4.0))
                    .children(kinds)
                    .child(div().flex_1())
                    .children(quick),
            )
            .when(found, |head| {
                head.child(div().mt(px(20.0)).map(|by| match open {
                    true => by.child(label(
                        "Found with Apple's search and ListenBrainz. Played by Spotify.",
                        t.muted,
                    )),
                    false => by.child(from_spotify(t)),
                }))
            })
            .into_any_element()
    }

    /// The same search on other sites, each in a part of its own below Spotify's.
    /// They open in the browser: Spotify doesn't let an app that shows its music
    /// show another service's as well.
    fn elsewhere(&self, query: &str, t: Theme) -> Div {
        let parts = sites(query, self.has_open()).map(|(id, name, address)| {
            let row = div()
                .id(("site", id))
                .mx(px(24.0))
                .px(px(18.0))
                .h(px(64.0))
                .flex()
                .items_center()
                .gap(px(14.0))
                .rounded(corner(18.0))
                .bg(t.wash(0.07))
                .child(glyph(icon::search, 20.0, t.muted))
                .child(two_lines(
                    format!("Search {name} for {query}"),
                    "Opens in your browser",
                    t,
                ))
                .child(glyph(icon::out, 18.0, t.muted));
            let row =
                clickable(row, t).on_click(move |_, _, cx| crate::outside::open(&address, cx));
            div().child(heading_row(name, t)).child(row)
        });
        div().children(parts)
    }

    fn search_item(&self, i: usize, t: Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let search = self.search.as_ref()?;
        if i == 0 {
            return Some(self.search_header(search, t, cx));
        }
        let results = match &search.found {
            Found::Ready(results) => results,
            Found::Loading => return Some(end_space()),
            Found::Failed(_) => {
                let rest = self.elsewhere(&search.query, t).child(end_space());
                return Some(rest.into_any_element());
            }
        };
        let Some(row) = search.rows.get(i - 1).copied() else {
            // Every kind has more than the few that are shown at first.
            let more = search.kind.is_none() && results.tracks.len() > FIRST_SONGS;
            return Some(
                div()
                    .when(more, |end| {
                        let all = button(
                            "all-songs",
                            "Show all songs",
                            false,
                            t,
                            cx.listener(|this, _, _, cx| this.show_kind(Some(Kind::Song), cx)),
                        );
                        end.child(div().px(px(24.0)).pt(px(16.0)).flex().child(all))
                    })
                    .child(self.elsewhere(&search.query, t))
                    .child(end_space())
                    .into_any_element(),
            );
        };
        Some(match row {
            Row::Top => self.top_result(results, &search.query, t, cx),
            Row::Heading(title) => heading_row(title, t),
            Row::Song(n) => {
                let play = move |this: &mut Self, cx: &mut Context<Self>| this.play_found(n, cx);
                self.song_row(i, results.tracks.get(n)?, Seat::default(), play, t, cx)
            }
            Row::Covers(kind, from) => {
                let group = match kind {
                    Kind::Artist => "found-artist",
                    Kind::Album => "found-album",
                    _ => "found-playlist",
                };
                let cards = cards_of(results, kind);
                self.cover_row(group, cards, from, search.columns, search.cover, t, cx)
            }
        })
    }

    pub(super) fn search_page(&self, t: Theme, cx: &mut Context<Self>) -> AnyElement {
        let build = cx.processor(move |this: &mut Self, i: usize, _, cx| {
            let item = this.search_item(i, t, cx);
            let rows = this.search.as_ref().map_or(0, |s| s.rows.len());
            if i + LOOK_AHEAD >= rows {
                this.more_results(cx);
            }
            this.fetch_pictures(cx);
            full_width(item.unwrap_or_else(|| div().into_any_element()))
        });
        list(self.results_list.clone(), build)
            .size_full()
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::super::browse::test_song;
    use super::*;

    fn named(name: &str) -> Card {
        Card {
            name: name.into(),
            ..Card::default()
        }
    }

    #[test]
    fn everything_starts_with_a_little_of_each_kind() {
        let results = Results {
            tracks: (0..10).map(|_| test_song("a", true)).collect(),
            albums: vec![Card::default(); 10],
            ..Default::default()
        };
        let rows = rows_of(&results, None, 4);
        assert_eq!(rows[..2], [Row::Top, Row::Heading("Songs")]);
        assert_eq!(
            rows[2 + FIRST_SONGS..],
            [Row::Heading("Albums"), Row::Covers(Kind::Album, 0)]
        );
        assert_eq!(rows_of(&results, Some(Kind::Song), 4).len(), 10);
        let albums = rows_of(&results, Some(Kind::Album), 4);
        assert_eq!(albums.last(), Some(&Row::Covers(Kind::Album, 8)));
        assert!(rows_of(&Results::default(), None, 4).is_empty());
    }

    #[test]
    fn an_artist_with_exactly_that_name_comes_first() {
        let mut results = Results {
            tracks: vec![test_song("a", true)],
            artists: vec![named("Someone"), named("Night Bus")],
            ..Default::default()
        };
        let top = top_of(&results, "night bus");
        assert_eq!(top, Some(Top::Page(named("Night Bus"), "Artist")));
        assert_eq!(top_of(&results, "night"), Some(Top::Song));
        results.tracks.clear();
        let top = top_of(&results, "night");
        assert_eq!(top, Some(Top::Page(named("Someone"), "Artist")));
        assert_eq!(top_of(&Results::default(), "x"), None);
    }

    #[test]
    fn searches_elsewhere_are_written_safely() {
        assert_eq!(
            at_youtube("a&b=c d").as_deref(),
            Some("https://www.youtube.com/results?search_query=a%26b%3Dc+d")
        );
        assert_eq!(
            lyrics_of("Søng", "One").as_deref(),
            Some("https://genius.com/search?q=One+S%C3%B8ng")
        );
    }
}
