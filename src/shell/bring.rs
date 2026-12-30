//! The page that makes a playlist, empty or from a list copied somewhere else.

use std::{ops::Range, time::Duration};

use gpui::{AnyElement, Context, SharedString, div, prelude::*, uniform_list};
use kelp_spotify::api::{ApiError, Card, Track};

use super::{
    Account, Shell,
    browse::{Place, two_lines},
    search::at_youtube,
    view::{END_ROOM, actions, button, glyph, icon_button, label, title},
};
use crate::{
    assets::icon,
    shape::{corner, px},
    songlist::{self, MOST_LINES, Wanted},
    theme::Theme,
};

/// Between lookups, so a long list doesn't use up what Spotify allows.
const PAUSE: Duration = Duration::from_millis(120);
/// Waiting longer than this for Spotify is not worth it.
const LONGEST_WAIT: u64 = 60;
const ROW: f32 = 56.0;

enum State {
    Waiting,
    Found { song: Box<Track>, sure: bool },
    Nothing,
}

struct Line {
    wanted: Wanted,
    state: State,
}

/// The playlist that is being made.
#[derive(Default)]
pub(super) struct Draft {
    /// Tells the answers for this draft from those for an earlier one.
    turn: u64,
    lines: Vec<Line>,
    saving: bool,
    problem: Option<SharedString>,
}

impl Draft {
    fn songs(&self) -> impl Iterator<Item = &Track> {
        self.lines.iter().filter_map(|line| match &line.state {
            State::Found { song, .. } => Some(&**song),
            _ => None,
        })
    }

    /// The user says that this is the right song.
    fn accept(&mut self, wanted: &Wanted) {
        if let Some(line) = self.lines.iter_mut().find(|l| l.wanted == *wanted)
            && let State::Found { sure, .. } = &mut line.state
        {
            *sure = true;
        }
    }

    fn waiting(&self) -> usize {
        let waits = |line: &&Line| matches!(line.state, State::Waiting);
        self.lines.iter().filter(waits).count()
    }

    /// The songs to add, each once and in the order of the list.
    fn uris(&self) -> Vec<String> {
        let mut uris: Vec<String> = Vec::new();
        for song in self.songs() {
            if !uris.contains(&song.uri) {
                uris.push(song.uri.clone());
            }
        }
        uris
    }

    fn note(&self) -> String {
        let (all, waiting) = (self.lines.len(), self.waiting());
        let doubts = |line: &&Line| matches!(line.state, State::Found { sure: false, .. });
        let missing = |line: &&Line| matches!(line.state, State::Nothing);
        let doubts = self.lines.iter().filter(doubts).count();
        let missing = self.lines.iter().filter(missing).count();
        if all == 0 {
            return String::new();
        }
        if waiting > 0 {
            return format!(
                "Looking for each song on Spotify, {} of {all}.",
                all - waiting
            );
        }
        let mut parts = vec![format!("{} of {all} found on Spotify", all - missing)];
        if doubts > 0 {
            parts.push(format!("{doubts} to check"));
        }
        if missing > 0 {
            parts.push(format!("{missing} not found"));
        }
        parts.join(", ")
    }
}

impl Shell {
    pub(super) fn open_new(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.place, Place::New) {
            self.go_to(Place::New, cx);
        }
    }

    /// Starts a playlist with this song in it.
    pub(super) fn open_new_with(&mut self, song: Track, cx: &mut Context<Self>) {
        let wanted = Wanted {
            title: song.name.clone(),
            artist: song.artist_names(),
        };
        self.draft.turn += 1;
        self.draft.lines = vec![Line {
            wanted,
            state: State::Found {
                song: Box::new(song),
                sure: true,
            },
        }];
        self.open_new(cx);
    }

    fn paste_list(&mut self, cx: &mut Context<Self>) {
        let wanted = songlist::read(&crate::outside::copied(cx).unwrap_or_default());
        if wanted.is_empty() {
            return self.announce("Copy a list of songs first, then press this again.", cx);
        }
        self.draft.turn += 1;
        self.draft.problem = None;
        // Pasting twice adds to the list, for playlists copied in parts.
        for wanted in wanted {
            let known = self.draft.lines.iter().any(|l| l.wanted == wanted);
            if !known && self.draft.lines.len() < MOST_LINES {
                self.draft.lines.push(Line {
                    wanted,
                    state: State::Waiting,
                });
            }
        }
        self.look_up(cx);
        cx.notify();
    }

    /// Looks for the waiting lines on Spotify, one after the other.
    fn look_up(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client() else { return };
        let turn = self.draft.turn;
        cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |this, _| {
                    let waits = |line: &&Line| matches!(line.state, State::Waiting);
                    let line = this.draft.lines.iter().find(waits)?;
                    (this.draft.turn == turn).then(|| line.wanted.clone())
                });
                let Ok(Some(wanted)) = next else { return };
                let found = cx
                    .background_spawn({
                        let (client, wanted) = (client.clone(), wanted.clone());
                        async move {
                            let ask = |artist: &str| client.match_song(artist, &wanted.title);
                            let first = songlist::choose(&wanted, ask(&wanted.artist)?);
                            // An uploader's name can hide a song.
                            if first.is_none() && !wanted.artist.is_empty() {
                                return Ok(songlist::choose(&wanted, ask("")?));
                            }
                            Ok(first)
                        }
                    })
                    .await;
                let state = match found {
                    Ok(Some((song, sure))) => State::Found {
                        song: Box::new(song),
                        sure,
                    },
                    Ok(None) => State::Nothing,
                    Err(ApiError::RateLimited(seconds)) if seconds <= LONGEST_WAIT => {
                        let wait = Duration::from_secs(seconds + 1);
                        cx.background_executor().timer(wait).await;
                        continue;
                    }
                    Err(e) => {
                        this.update(cx, |this, cx| {
                            if this.draft.turn == turn {
                                this.draft.turn += 1;
                                this.draft.problem = Some(e.to_string().into());
                            }
                            cx.notify();
                        })
                        .ok();
                        return;
                    }
                };
                this.update(cx, |this, cx| {
                    let lines = &mut this.draft.lines;
                    if let Some(line) = lines.iter_mut().find(|l| l.wanted == wanted) {
                        line.state = state;
                    }
                    cx.notify();
                })
                .ok();
                cx.background_executor().timer(PAUSE).await;
            }
        })
        .detach();
    }

    fn create_playlist(&mut self, cx: &mut Context<Self>) {
        let name = self.name_box.read(cx).text().trim().to_owned();
        if name.is_empty() {
            self.draft.problem = Some("Give the playlist a name first.".into());
            return cx.notify();
        }
        let Some(client) = self.client().filter(|_| !self.draft.saving) else {
            return;
        };
        self.draft.saving = true;
        self.draft.problem = None;
        // Lines that are still waiting are left out, so nothing arrives later.
        self.draft.turn += 1;
        let uris = self.draft.uris();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let answer = cx
                .background_spawn(async move {
                    let card = client.create_playlist(&name)?;
                    let added = client.add_to_playlist(&card.uri, &uris);
                    Ok::<(Card, Result<(), ApiError>), ApiError>((card, added))
                })
                .await;
            this.update(cx, |this, cx| {
                this.draft.saving = false;
                match answer {
                    Ok((card, added)) => {
                        this.draft = Draft {
                            turn: this.draft.turn + 1,
                            ..Draft::default()
                        };
                        this.name_box.update(cx, |input, cx| input.set_text("", cx));
                        if let Account::Connected(c) = &mut this.account {
                            c.playlists.items.insert(0, card.clone());
                        }
                        if matches!(this.place, Place::New) {
                            this.go_back(cx);
                        }
                        this.open(card, cx);
                        if let Err(e) = added {
                            this.report(e, cx);
                        }
                    }
                    Err(e) => {
                        this.draft.problem = Some(e.to_string().into());
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn new_page(&self, t: Theme, cx: &mut Context<Self>) -> AnyElement {
        let draft = &self.draft;
        let count = draft.uris().len();
        let create = match (draft.saving, count) {
            (true, _) => "Making it".to_owned(),
            (_, 0) => "Create an empty playlist".to_owned(),
            (_, 1) => "Create it with 1 song".to_owned(),
            (_, n) => format!("Create it with {n} songs"),
        };
        let name = div()
            .mt(px(16.0))
            .max_w(px(480.0))
            .h(px(46.0))
            .px(px(16.0))
            .flex()
            .items_center()
            .rounded(corner(16.0))
            .bg(t.well(0.25))
            .border_1()
            .border_color(t.rule)
            .text_size(px(17.0))
            .line_height(px(24.0))
            .child(self.name_box.clone());
        let head = div()
            .px(px(24.0))
            .pt(px(24.0))
            .pb(px(14.0))
            .flex_none()
            .child(title("New playlist"))
            .child(
                label(
                    "To bring one in, open it on YouTube, SoundCloud or anywhere else and scroll to its end. Press Ctrl+A and Ctrl+C there, then Paste a list here. Kelpline finds the songs in it and looks for each one on Spotify.",
                    t.muted,
                )
                .max_w(px(660.0)),
            )
            .child(name)
            .child(
                actions()
                    .pt(px(14.0))
                    .child(button(
                        "create",
                        create,
                        true,
                        t,
                        cx.listener(|this, _, _, cx| this.create_playlist(cx)),
                    ))
                    .child(button(
                        "paste-list",
                        "Paste a list",
                        false,
                        t,
                        cx.listener(|this, _, _, cx| this.paste_list(cx)),
                    ))
                    .when(!draft.lines.is_empty(), |row| {
                        row.child(button(
                            "clear-list",
                            "Clear the list",
                            false,
                            t,
                            cx.listener(|this, _, _, cx| {
                                this.draft.turn += 1;
                                this.draft.lines.clear();
                                this.draft.problem = None;
                                cx.notify();
                            }),
                        ))
                    }),
            )
            .child(
                label(draft.note(), t.muted)
                    .mt(px(14.0))
                    .when(draft.lines.is_empty(), |d| d.hidden()),
            )
            .children(draft.problem.clone().map(|p| label(p, t.fault).mt(px(8.0))));
        let empty = (END_ROOM / ROW).ceil() as usize;
        let rows = uniform_list(
            "wanted",
            draft.lines.len() + empty,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                let rows = range
                    .map(|i| match this.draft.lines.get(i) {
                        Some(line) => this.wanted_row(i, line, t, cx),
                        None => div().h(px(ROW)).into_any_element(),
                    })
                    .collect::<Vec<_>>();
                this.fetch_pictures(cx);
                rows
            }),
        )
        .w_full()
        .flex_1();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .child(rows)
            .into_any_element()
    }

    fn wanted_row(&self, i: usize, line: &Line, t: Theme, cx: &Context<Self>) -> AnyElement {
        let asked = line.wanted.text();
        let row = div()
            .id(("wanted", i))
            .h(px(ROW))
            .w_full()
            .px(px(24.0))
            .flex()
            .items_center()
            .gap(px(14.0));
        let row = match &line.state {
            State::Waiting => row
                .child(self.art(None, None, 40.0, t))
                .child(two_lines(asked, "Waiting", t)),
            State::Found { song, sure } => row
                .child(self.track_art(song, 40.0, t))
                .child(two_lines(song.name.clone(), song.artist_names(), t))
                .child(
                    label(
                        match sure {
                            true => asked,
                            false => format!("Is this {asked}?"),
                        },
                        t.muted,
                    )
                    .w(px((self.page_width * 0.3).min(320.0)))
                    .flex_none()
                    .truncate(),
                )
                .child(match sure {
                    true => glyph(icon::check, 18.0, t.signal).into_any_element(),
                    false => button(
                        ("keep", i),
                        "Yes, keep it",
                        false,
                        t,
                        cx.listener({
                            let wanted = line.wanted.clone();
                            move |this, _, _, cx| {
                                this.draft.accept(&wanted);
                                cx.notify();
                            }
                        }),
                    )
                    .h(px(34.0))
                    .into_any_element(),
                }),
            State::Nothing => {
                let address = at_youtube(&asked);
                row.child(self.art(None, None, 40.0, t))
                    .child(two_lines(asked, "Not found on Spotify", t))
                    .children(address.map(|address| {
                        button(("line-youtube", i), "Look on YouTube", false, t, {
                            move |_, _, cx| crate::outside::open(&address, cx)
                        })
                        .h(px(34.0))
                    }))
            }
        };
        let wanted = line.wanted.clone();
        row.child(
            icon_button(("leave-out", i), icon::close, "Leave this one out", t)
                .size(px(32.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.draft.lines.retain(|l| l.wanted != wanted);
                    cx.notify();
                })),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::super::browse::test_song;
    use super::*;

    fn line(state: State) -> Line {
        Line {
            wanted: Wanted::default(),
            state,
        }
    }

    #[test]
    fn a_draft_says_how_far_it_is_and_adds_each_song_once() {
        let found = |uri: &str, sure| {
            line(State::Found {
                song: Box::new(test_song(uri, true)),
                sure,
            })
        };
        let mut draft = Draft::default();
        assert_eq!(draft.note(), "");
        draft.lines = vec![found("a", true), found("a", true), line(State::Waiting)];
        assert_eq!(draft.note(), "Looking for each song on Spotify, 2 of 3.");
        assert_eq!(draft.uris(), ["a"]);
        draft.lines[2].state = State::Nothing;
        draft.lines.push(found("b", false));
        assert_eq!(
            draft.note(),
            "3 of 4 found on Spotify, 1 to check, 1 not found"
        );
        draft.lines[3].wanted.title = "b".into();
        draft.accept(&draft.lines[3].wanted.clone());
        assert_eq!(draft.note(), "3 of 4 found on Spotify, 1 not found");
    }
}
