//! Moving between pages, and the rows and texts that every page shares.
//! Searching is in search.rs.

use std::{rc::Rc, sync::Arc};

use gpui::{
    AnyElement, AnyView, App, ClickEvent, Context, Div, FontWeight, KeyDownEvent, MouseButton,
    MouseDownEvent, ObjectFit, Pixels, Render, SharedString, Stateful, TextRun, Window, canvas,
    div, img, prelude::*,
};
use kelp_spotify::{
    api::{Card, Link as Name, Start, Track, id_in},
    artwork,
    soloist::protocol::Entity,
    source::Source,
};

use super::{
    Account, Shell,
    artist::Artist,
    collection::Collection,
    files::is_files,
    options::Section,
    view::{END_ROOM, Measured, cover_for, glyph, heading, label},
};
use crate::{
    assets::icon,
    pictures,
    player::clock,
    settings::Rows,
    shape::{corner, font, px, shape},
    theme::Theme,
};

const HEADING: f32 = 48.0;
/// The width of a button at the end of a song's row.
const TOOL: f32 = 32.0;
/// Lists hold a header and an end space besides their rows.
pub(super) const EXTRA: usize = 2;
/// How many pages the back button remembers.
const REMEMBERED: usize = 12;

/// What the main panel shows. Pages keep their songs and scroll position, so
/// going back to one is immediate and asks Spotify for nothing.
pub(super) enum Place {
    Home,
    Search,
    Collection(Collection),
    Artist(Artist),
    Queue,
    /// Spotify's page for signing in.
    SignIn,
    /// The words of the song.
    Lyrics,
    /// Making a playlist, with or without a list from somewhere else.
    New,
    Options(Section),
}

/// The song at `from` and every playable one after it.
pub(super) fn from_here_on(songs: &[Track], from: usize) -> Start {
    let rest = songs.iter().skip(from).filter(|s| s.playable);
    Start::List(rest.map(|s| s.uri.clone()).collect())
}

/// What a song's row shows besides the song.
#[derive(Default)]
pub(super) struct Seat {
    /// Its place in the list it is in.
    pub number: Option<String>,
    /// Whether every row is from one album, whose name and cover are above.
    pub in_album: bool,
}

/// The widths of a row's parts, which the names over a list share. Zero means
/// the part is left out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Columns {
    pub number: f32,
    pub cover: f32,
    /// Only slim rows have the artists beside the title instead of under it.
    pub artist: f32,
    pub album: f32,
    pub added: f32,
    /// Where the bars move beside the playing song.
    pub beat: f32,
    /// The buttons at the end.
    pub tools: f32,
}

impl Columns {
    fn of(page: f32, numbered: bool, in_album: bool) -> Self {
        let shape = shape();
        let slim = shape.rows == Rows::Slim;
        let cover: f32 = match shape.rows {
            _ if in_album || !shape.row_covers => 0.0,
            Rows::Slim => 24.0,
            Rows::Compact => 34.0,
            Rows::Normal => 40.0,
            Rows::Roomy => 52.0,
        };
        let when = |wanted: bool, width: f32| if wanted { width } else { 0.0 };
        let narrow = page < 460.0;
        // Slim rows need room for one more column.
        let more = if slim { 180.0 } else { 0.0 };
        let (album, added) = (page >= 620.0 + more, page >= 800.0 + more);
        Self {
            number: when(numbered && !narrow, 32.0),
            cover: if narrow { cover.min(34.0) } else { cover },
            artist: when(slim && page >= 560.0, page * 0.18),
            album: when(shape.album_column && !in_album && album, page * 0.21),
            added: when(shape.added_column && numbered && !in_album && added, 104.0),
            beat: when(!narrow, 28.0),
            tools: if narrow { TOOL } else { 2.0 * TOOL },
        }
    }

    /// What is left for the title in a page this wide.
    fn title(&self, page: f32) -> f32 {
        let parts = [
            self.number,
            self.cover,
            self.artist,
            self.album,
            self.added,
            self.beat,
        ];
        // The length, the buttons and the space at both ends, and then the gaps
        // between all of them.
        let gaps = 2 + parts.iter().filter(|p| **p > 0.0).count();
        page - 50.0 - self.tools - 48.0 - gaps as f32 * 14.0 - parts.iter().sum::<f32>()
    }
}

/// A line of text and the room it has, to tell whether it is cut off.
struct Cut {
    text: SharedString,
    size: f32,
    weight: FontWeight,
    room: Pixels,
}

impl Cut {
    fn is_cut(&self, window: &Window) -> bool {
        let run = TextRun {
            len: self.text.len(),
            font: gpui::Font {
                weight: self.weight,
                ..gpui::font(font())
            },
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = self.text.clone();
        let line = window
            .text_system()
            .shape_line(text, px(self.size), &[run], None);
        line.width() > self.room + gpui::px(0.5)
    }
}

/// Shows text in full. Without text there is nothing to see.
struct Tip {
    text: SharedString,
    theme: Theme,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.text.is_empty() {
            return div();
        }
        // The empty edge keeps it beside the pointer, off the button it is about.
        div().pt(px(24.0)).pb(px(18.0)).child(
            div()
                .max_w(px(420.0))
                .px(px(12.0))
                .py(px(8.0))
                .rounded(corner(10.0))
                .border_1()
                .border_color(self.theme.rule)
                .bg(self.theme.sheet)
                .font_family(font())
                .text_size(px(15.0))
                .text_color(self.theme.text)
                .child(self.text.clone()),
        )
    }
}

pub(super) fn tip(
    text: impl Into<SharedString>,
    theme: Theme,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| {
        let text = text.clone();
        cx.new(|_| Tip { text, theme }).into()
    }
}

/// Covers the element it is in, and shows these texts in full if any of them is
/// cut off there. They are only looked at when the pointer rests on it. Being a
/// part of its own, it goes away together with its tip when the element is drawn
/// without one. A `note` is always shown.
fn tip_area(
    note: &'static str,
    cuts: impl Fn() -> Vec<Cut> + 'static,
    theme: Theme,
) -> Stateful<Div> {
    div()
        .id("tip")
        .absolute()
        .inset_0()
        .tooltip(move |window, cx| {
            let cuts = cuts();
            let mut lines: Vec<&str> = match cuts.iter().any(|c| c.is_cut(window)) {
                true => cuts.iter().map(|c| c.text.as_ref()).collect(),
                false => Vec::new(),
            };
            if !note.is_empty() {
                lines.push(note);
            }
            let text = SharedString::from(lines.join("\n"));
            cx.new(|_| Tip { text, theme }).into()
        })
}

/// A bold line over a quiet one, both cut off rather than wrapped. What it is in
/// needs an id, because hovering a cut line shows all of it.
pub(super) fn two_lines(
    first: impl Into<SharedString>,
    second: impl Into<SharedString>,
    t: Theme,
) -> Div {
    let (first, second): (SharedString, SharedString) = (first.into(), second.into());
    let place = Measured::default();
    let lines = div()
        .relative()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .truncate()
                .text_size(px(16.0))
                .line_height(px(20.0))
                .font_weight(FontWeight::BOLD)
                .child(first.clone()),
        )
        .when(!second.is_empty(), |lines| {
            lines.child(
                div()
                    .truncate()
                    .text_size(px(14.0))
                    .line_height(px(18.0))
                    .text_color(t.muted)
                    .child(second.clone()),
            )
        });
    let measured = place.clone();
    let measure = canvas(move |bounds, _, _| measured.set(bounds), |_, _, _, _| {});
    let cuts = move || {
        let room = place.get().size.width;
        let cut = |text: &SharedString, size, weight| Cut {
            text: text.clone(),
            size,
            weight,
            room,
        };
        let mut cuts = vec![cut(&first, 16.0, FontWeight::BOLD)];
        if !second.is_empty() {
            cuts.push(cut(&second, 14.0, FontWeight::NORMAL));
        }
        cuts
    };
    lines
        .child(measure.absolute().size_full())
        .child(tip_area("", cuts, t))
}

/// `25 Dec 2026` from `2026-12-25`, or the text itself if it isn't a date.
fn day(date: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut parts = date.split('-');
    let (year, month, day) = (parts.next(), parts.next(), parts.next());
    let month = month
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| MONTHS.get(m.checked_sub(1)?));
    match (year, month, day) {
        (Some(year), Some(month), Some(day)) => {
            format!("{} {month} {year}", day.trim_start_matches('0'))
        }
        _ => date.to_owned(),
    }
}

impl Shell {
    pub(super) fn client(&self) -> Option<Arc<Source>> {
        match &self.account {
            Account::Connected(c) => Some(c.client.clone()),
            _ => None,
        }
    }

    /// Whether this playlist, album or artist is the page on screen.
    pub(super) fn is_open(&self, uri: &str) -> bool {
        match &self.place {
            Place::Collection(c) => c.card.uri == uri,
            Place::Artist(a) => a.card.uri == uri,
            _ => false,
        }
    }

    pub(super) fn go_to(&mut self, place: Place, cx: &mut Context<Self>) {
        let left = std::mem::replace(&mut self.place, place);
        self.back.push(left);
        if self.back.len() > REMEMBERED {
            self.back.remove(0);
        }
        self.match_boxes(cx);
        cx.notify();
    }

    pub(super) fn go_home(&mut self, cx: &mut Context<Self>) {
        self.load_home(cx);
        if !matches!(self.place, Place::Home) {
            self.go_to(Place::Home, cx);
        }
    }

    /// A search that was cleared since has nothing to go back to.
    fn still_there(&self, place: &Place) -> bool {
        !matches!(place, Place::Search) || self.search.is_some()
    }

    pub(super) fn can_go_back(&self) -> bool {
        self.back.iter().any(|place| self.still_there(place))
    }

    pub(super) fn go_back(&mut self, cx: &mut Context<Self>) {
        while let Some(place) = self.back.pop() {
            if self.still_there(&place) {
                self.place = place;
                self.match_boxes(cx);
                return cx.notify();
            }
        }
    }

    /// The text boxes show what the page on screen was asked for, and nothing
    /// that belongs to another one.
    fn match_boxes(&mut self, cx: &mut Context<Self>) {
        let query = match (&self.place, &self.search) {
            (Place::Search, Some(search)) => search.query().to_owned(),
            _ => String::new(),
        };
        self.search_box
            .update(cx, |input, cx| input.set_text(&query, cx));
        let wanted = match &self.place {
            Place::Collection(open) => open.wanted().to_owned(),
            _ => String::new(),
        };
        self.find_box
            .update(cx, |input, cx| input.set_text(&wanted, cx));
    }

    /// The songs on every remembered page.
    pub(super) fn songs_shown(&self) -> impl Iterator<Item = &Track> {
        let places = self.back.iter().chain([&self.place]);
        let pages = places.flat_map(|place| match place {
            Place::Collection(open) => open.songs(),
            Place::Artist(artist) => artist.songs(),
            _ => &[],
        });
        let found = self.search.as_ref().map_or(&[][..], |s| s.songs());
        pages.chain(found).chain(self.home.songs())
    }

    /// The songs of an open list, in the order shown.
    pub(super) fn songs_of(&self, uri: &str) -> Vec<Track> {
        let mut places = self.back.iter().chain([&self.place]);
        let list = places.find_map(|place| match place {
            Place::Collection(open) if open.card.uri == uri => Some(open),
            _ => None,
        });
        list.map(|open| open.in_order()).unwrap_or_default()
    }

    /// Every remembered page, so an answer can reach one that is not on screen.
    pub(super) fn places_mut(&mut self) -> impl Iterator<Item = &mut Place> {
        self.back.iter_mut().chain([&mut self.place])
    }

    pub(super) fn next_page_id(&mut self) -> u64 {
        self.page_id += 1;
        self.page_id
    }

    /// Opens the page for a playlist, album or artist.
    pub(super) fn open(&mut self, card: Card, cx: &mut Context<Self>) {
        if self.is_open(&card.uri) {
            return;
        }
        if id_in(&card.uri, "artist").is_some() {
            self.open_artist(card, cx);
        } else {
            self.open_collection(card, cx);
        }
    }

    pub(super) fn open_name(&mut self, name: &Name, cx: &mut Context<Self>) {
        if let Some(uri) = &name.uri {
            let card = Card {
                uri: uri.clone(),
                name: name.name.clone(),
                ..Card::default()
            };
            self.open(card, cx);
        }
    }

    /// Starts any downloads that drawing asked for.
    pub(super) fn fetch_pictures(&self, cx: &mut Context<Self>) {
        loop {
            let Some(key) = self.pictures.borrow_mut().next() else {
                return;
            };
            let library = self.files.library.clone();
            cx.spawn(async move |this, cx| {
                let (key, picture) = cx
                    .background_spawn(async move {
                        let bytes = match key.0.starts_with(kelp_files::COVER) {
                            true => library.cover(&key.0),
                            false => artwork::download(&key.0),
                        };
                        let picture = bytes.and_then(|b| pictures::open(&b, key.1));
                        (key, picture)
                    })
                    .await;
                this.update(cx, |this, cx| {
                    this.pictures.borrow_mut().store(key, picture, cx);
                    this.take_colours(cx);
                    this.fetch_pictures(cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    /// Cover art, whole and with nothing over it. An empty frame holds its place.
    /// `small` is the same picture for lists, if there is one.
    pub(super) fn art(
        &self,
        address: Option<&str>,
        small: Option<&str>,
        side: f32,
        t: Theme,
    ) -> AnyElement {
        let size = pictures::Size::for_width(side * self.dots);
        let address = match size {
            pictures::Size::Small => small.or(address),
            _ => address,
        };
        let image = address.and_then(|a| self.pictures.borrow_mut().get(a, size));
        // Spotify asks for these corners, so they don't follow the settings.
        let round = px(if side > 200.0 { 8.0 } else { 4.0 });
        match image {
            Some(image) => img(image)
                .size(px(side))
                .flex_none()
                .rounded(round)
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .size(px(side))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(round)
                .bg(t.raised)
                .when(address.is_none() && side >= 32.0, |empty| {
                    empty.child(glyph(icon::disc, side * 0.42, t.muted.opacity(0.7)))
                })
                .into_any_element(),
        }
    }

    pub(super) fn track_art(&self, song: &Track, side: f32, t: Theme) -> AnyElement {
        self.art(song.image.as_deref(), song.small.as_deref(), side, t)
    }

    pub(super) fn card_art(&self, card: &Card, side: f32, t: Theme) -> AnyElement {
        self.art(card.image.as_deref(), card.small.as_deref(), side, t)
    }

    /// The cover of a song that the player told about.
    pub(super) fn song_art(&self, item: &Entity, side: f32, t: Theme) -> AnyElement {
        let address = cover_for(item, side * self.dots);
        self.art(address, None, side, t)
    }

    /// Names in a row, each leading to its own page when it has one.
    pub(super) fn names(
        &self,
        id: (&'static str, usize),
        names: &[Name],
        t: Theme,
        cx: &Context<Self>,
    ) -> Div {
        let last = names.len().saturating_sub(1);
        div()
            .flex()
            .gap(px(4.0))
            .min_w_0()
            .children(names.iter().enumerate().map(|(i, name)| {
                let text = format!("{}{}", name.name, if i < last { "," } else { "" });
                let shown = div()
                    .id((id.0, id.1 * 32 + i))
                    .min_w_0()
                    .truncate()
                    .child(SharedString::from(text));
                let opens = name.uri.as_deref().is_some_and(|u| {
                    id_in(u, "artist").or(id_in(u, "album")).is_some() || is_files(u)
                });
                if !opens {
                    return shown;
                }
                let name = name.clone();
                shown
                    .cursor_pointer()
                    .hover(|s| s.text_color(t.text).underline())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // The row under the name would play the song as well.
                        cx.stop_propagation();
                        this.open_name(&name, cx);
                    }))
            }))
    }

    /// Room for the four bars that move while this song plays. See stage.rs.
    fn beat(&self) -> impl IntoElement {
        let places = self.beat_places.clone();
        canvas(
            move |bounds, _, _| places.borrow_mut().push(bounds),
            |_, _, _, _| {},
        )
        .w(px(25.0))
        .h(px(18.0))
    }

    pub(super) fn columns(&self, numbered: bool, in_album: bool) -> Columns {
        Columns::of(self.page_width, numbered, in_album)
    }

    pub(super) fn song_row(
        &self,
        id: usize,
        song: &Track,
        seat: Seat,
        play: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        t: Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let current = self.now.item().is_some_and(|i| i.uri == song.uri);
        let columns = self.columns(seat.number.is_some(), seat.in_album);
        let shape = shape();
        let slim = shape.rows == Rows::Slim;

        let title = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(16.0))
                    .line_height(px(20.0))
                    .font_weight(FontWeight::BOLD)
                    .when(current, |d| d.text_color(t.signal))
                    .child(SharedString::from(song.name.clone())),
            )
            .when(!song.playable && columns.beat == 0.0, |line| {
                line.child(glyph(icon::block, 16.0, t.muted))
            })
            .when(song.explicit, |line| line.child(tag("E", t)));
        let by = || {
            self.names(("song-artist", id), &song.artists, t, cx)
                .text_size(px(14.0))
                .line_height(px(18.0))
                .text_color(t.muted)
        };
        let lines = div()
            .flex_1()
            .min_w_0()
            .child(title)
            .when(columns.artist == 0.0 && !song.artists.is_empty(), |lines| {
                lines.child(by())
            });
        let beside = (columns.artist > 0.0).then(|| by().w(px(columns.artist)).flex_none());
        let album = (columns.album > 0.0).then(|| {
            self.names(("song-album", id), song.album.as_slice(), t, cx)
                .w(px(columns.album))
                .flex_none()
                .text_size(px(15.0))
                .line_height(px(20.0))
                .text_color(t.muted)
        });
        let added = (columns.added > 0.0).then(|| {
            let when = song.added.as_deref().map(day).unwrap_or_default();
            label(when, t.muted).w(px(columns.added)).flex_none()
        });

        let twice = self.settings.habits.double_click;
        let whole = Rc::new(song.clone());
        let (pressed, dotted) = (whole.clone(), whole.clone());
        let (wheeled, typed, added_song) = (whole.clone(), whole.clone(), whole.clone());
        let playable = song.playable;
        let title_room = columns.title(self.page_width);
        let note = match song.playable {
            true => "",
            false => "Spotify can't play this one here",
        };
        let enqueue = div()
            .id(("song-queue", id))
            .tab_index(0)
            .size(px(TOOL))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(corner(10.0))
            // It would be a wall of pluses if every row showed its own.
            .opacity(0.0)
            .group_hover("song", |s| s.opacity(1.0))
            .focus_visible(|s| s.opacity(1.0).bg(t.raised))
            .cursor_pointer()
            .hover(|s| s.bg(t.raised))
            .tooltip(tip("Add to the queue (middle click or Q)", t))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.add_to_queue(added_song.uri.clone(), &added_song.name, cx);
            }))
            .child(glyph(icon::enqueue, 20.0, t.text));
        let dots = div()
            .id(("song-menu", id))
            .size(px(TOOL))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(corner(10.0))
            .opacity(0.8)
            .group_hover("song", |s| s.opacity(1.0))
            .cursor_pointer()
            .hover(|s| s.bg(t.raised))
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.open_menu((*dotted).clone(), e.position(), cx);
            }))
            .child(glyph(icon::dots, 20.0, t.text));
        let row = div()
            .id(("row", id))
            .relative()
            .h(px(shape.row_height()))
            .mx(px(12.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .rounded(corner(if slim { 6.0 } else { 14.0 }))
            .group("song")
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.open_menu((*pressed).clone(), e.position, cx);
                }),
            )
            .when(playable, |row| {
                row.on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _, _, cx| {
                        this.add_to_queue(wheeled.uri.clone(), &wheeled.name, cx);
                    }),
                )
                .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                    if e.keystroke.key == "q" && !e.keystroke.modifiers.modified() {
                        cx.stop_propagation();
                        this.add_to_queue(typed.uri.clone(), &typed.name, cx);
                    }
                }))
            })
            .when(shape.row_lines, |row| {
                row.rounded_none().border_b_1().border_color(t.rule)
            })
            .when(current, |row| row.bg(t.wash(0.14)))
            .when(columns.number > 0.0, |row| {
                let number = seat.number.unwrap_or_default();
                row.child(
                    label(number, t.muted)
                        .w(px(columns.number))
                        .flex_none()
                        .text_center(),
                )
            })
            .when(columns.cover > 0.0, |row| {
                row.child(self.track_art(song, columns.cover, t))
            })
            .child(lines)
            .children(beside)
            .children(album)
            .children(added)
            .when(self.menu.is_none(), |row| {
                row.child(tip_area(
                    note,
                    move || cuts_of(&whole, columns, title_room),
                    t,
                ))
            })
            .when(columns.beat > 0.0, |row| {
                let slot = div().w(px(columns.beat)).flex_none().flex().justify_end();
                row.child(match (current, song.playable) {
                    (true, _) => slot.child(self.beat()),
                    (_, false) => slot.child(glyph(icon::block, 18.0, t.muted)),
                    _ => slot,
                })
            })
            .child(
                label(clock(song.duration_ms as f64), t.text)
                    .w(px(50.0))
                    .flex_none()
                    .text_right(),
            )
            .child(
                div()
                    .w(px(columns.tools))
                    .flex()
                    .flex_none()
                    .justify_end()
                    .when(playable && columns.tools > TOOL, |tools| {
                        tools.child(enqueue)
                    })
                    .child(dots),
            );
        match song.playable {
            false => row.text_color(t.muted).into_any_element(),
            true => clickable(row, t)
                .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                    // Enter and Space play it whatever the mouse needs.
                    if !twice || e.click_count() >= 2 || e.is_keyboard() {
                        play(this, cx)
                    }
                }))
                .into_any_element(),
        }
    }
}

/// The texts in a song's row, with the room that each has.
fn cuts_of(song: &Track, columns: Columns, title: f32) -> Vec<Cut> {
    // The tags beside a title take some of its room.
    let tags = if song.explicit { 28.0 } else { 0.0 };
    let cut = |text: String, size, weight, room: f32| Cut {
        text: text.into(),
        size,
        weight,
        room: px(room),
    };
    let artists = match columns.artist > 0.0 {
        true => columns.artist,
        false => title,
    };
    let mut cuts = vec![
        cut(song.name.clone(), 16.0, FontWeight::BOLD, title - tags),
        cut(song.artist_names(), 14.0, FontWeight::NORMAL, artists),
    ];
    if let Some(album) = song.album.as_ref().filter(|_| columns.album > 0.0) {
        let name = album.name.clone();
        cuts.push(cut(name, 15.0, FontWeight::NORMAL, columns.album));
    }
    cuts
}

/// A word in a small frame, such as the mark of an explicit song.
pub(super) fn tag(text: &'static str, t: Theme) -> Div {
    div()
        .flex_none()
        .px(px(5.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(t.muted.opacity(0.6))
        .text_size(px(12.0))
        .line_height(px(15.0))
        .font_weight(FontWeight::BOLD)
        .text_color(t.muted)
        .child(text)
}

pub(super) fn heading_row(title: &'static str, t: Theme) -> AnyElement {
    div()
        .h(px(HEADING))
        .px(px(24.0))
        .pb(px(8.0))
        .flex()
        .items_end()
        .child(heading(title, t))
        .into_any_element()
}

/// List items are only as wide as their content unless they are told otherwise.
pub(super) fn full_width(item: AnyElement) -> AnyElement {
    div().w_full().child(item).into_any_element()
}

/// A little room after the last row.
pub(super) fn end_space() -> AnyElement {
    div().h(px(END_ROOM)).into_any_element()
}

pub(super) fn clickable(row: Stateful<Div>, t: Theme) -> Stateful<Div> {
    row.tab_index(0)
        .cursor_pointer()
        .hover(|s| s.bg(t.raised))
        .active(|s| s.opacity(0.75))
        .focus_visible(|s| s.bg(t.raised))
}

#[cfg(test)]
pub(super) fn test_song(uri: &str, playable: bool) -> Track {
    Track {
        uri: uri.into(),
        name: uri.into(),
        artists: Vec::new(),
        album: None,
        duration_ms: 60_000,
        explicit: false,
        image: None,
        small: None,
        playable,
        disc: 1,
        number: 1,
        added: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        settings::{Look, Skin},
        shape::{Shape, set_shape},
    };

    #[test]
    fn a_found_song_is_followed_by_the_playable_ones_after_it() {
        let songs = [("a", true), ("b", true), ("c", false), ("d", true)]
            .map(|(uri, playable)| test_song(uri, playable));
        let expected = Start::List(vec!["b".into(), "d".into()]);
        assert_eq!(from_here_on(&songs, 1), expected);
        assert_eq!(from_here_on(&songs, 9), Start::List(Vec::new()));
    }

    #[test]
    fn dates_read_naturally() {
        assert_eq!(day("2026-12-05"), "5 Dec 2026");
        assert_eq!(day("2026-13-05"), "2026-13-05");
        assert_eq!(day(""), "");
    }

    #[test]
    fn a_song_always_keeps_room_for_its_name() {
        for skin in Skin::ALL {
            set_shape(Shape::from(&Look::of(skin)));
            for page in (350..2400).step_by(10) {
                for (numbered, in_album) in [(true, false), (true, true), (false, false)] {
                    let c = Columns::of(page as f32, numbered, in_album);
                    let left = c.title(page as f32);
                    assert!(left >= 100.0, "{left} left of {page} in {skin:?}: {c:?}");
                }
            }
        }
        set_shape(Shape::from(&Look::default()));
    }
}
