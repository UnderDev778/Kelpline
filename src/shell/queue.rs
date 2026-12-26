//! What plays next: adding songs, albums and playlists to the queue, and the page
//! that shows it. Soloist can only add songs, one at a time and at the end.

use std::{ops::Range, time::Duration};

use gpui::{AnyElement, Context, div, prelude::*, uniform_list};
use kelp_spotify::{
    about::is_playable,
    api::{ApiError, Card, Page, Start, Track, id_in},
    soloist::protocol::{Command, QueueSource},
    source::Source,
};

use super::{
    FOLLOWING, Shell,
    browse::{Place, two_lines},
    collection::LIKED,
    files::is_files,
    view::{END_ROOM, artists_of, label, title, title_of},
};
use crate::{
    player::clock,
    shape::{px, shape},
    theme::Theme,
};

/// The most songs one press adds.
const MOST: usize = 100;
/// Time between songs, so that Soloist isn't handed a hundred at once.
const PACE: Duration = Duration::from_millis(40);

/// One page of a playlist, an album or the liked songs.
fn songs_from(client: &Source, uri: &str, offset: usize) -> Result<Page<Track>, ApiError> {
    if uri == LIKED {
        return client.liked(offset);
    }
    match (id_in(uri, "album"), offset) {
        (Some(_), 0) => client.album(uri).map(|album| album.tracks),
        (Some(_), _) => client.album_tracks(uri, offset),
        (None, _) => client.playlist_tracks(uri, offset),
    }
}

/// The first songs of a list that can be played, at most `MOST`.
fn first_songs(client: &Source, uri: &str) -> Result<Vec<String>, ApiError> {
    let (mut uris, mut offset) = (Vec::new(), 0);
    loop {
        let page = songs_from(client, uri, offset)?;
        offset += page.taken;
        uris.extend(playable(&page.items));
        if page.taken == 0 || offset >= page.total || uris.len() >= MOST {
            uris.truncate(MOST);
            return Ok(uris);
        }
    }
}

pub(super) fn playable<'a>(songs: impl IntoIterator<Item = &'a Track>) -> Vec<String> {
    let songs = songs.into_iter().filter(|s| s.playable);
    songs.map(|s| s.uri.clone()).collect()
}

/// Whether this can be put in the queue as a whole.
pub(super) fn can_queue(card: &Card) -> bool {
    card.uri == LIKED
        || is_files(&card.uri)
        || id_in(&card.uri, "album")
            .or(id_in(&card.uri, "playlist"))
            .is_some()
}

impl Shell {
    pub(super) fn add_to_queue(&mut self, uri: String, name: &str, cx: &mut Context<Self>) {
        self.queue_songs(vec![uri], name, cx);
    }

    /// Adds these songs to the queue, or plays them if nothing is loaded, because
    /// Soloist has no queue then.
    pub(super) fn queue_songs(&mut self, uris: Vec<String>, name: &str, cx: &mut Context<Self>) {
        if uris.first().is_some_and(|uri| kelp_files::is_song(uri)) {
            return self.queue_files(&uris, name, cx);
        }
        if self.on_files {
            return self.announce(
                "Your files are playing. Start a Spotify song first, then more can follow it.",
                cx,
            );
        }
        if !self.has_player(cx) {
            return;
        }
        let count = uris.len().min(MOST);
        if self.now.item().is_none() && count > 0 {
            self.start(Start::List(uris), cx);
            return self.announce(format!("Playing {name}, as the queue was empty."), cx);
        }
        let said = match count {
            0 => format!("Nothing in {name} can be played."),
            1 => format!("Added {name} to the queue."),
            _ => format!("Added {count} songs from {name} to the queue."),
        };
        self.send_to_queue(uris, cx);
        self.announce(said, cx);
    }

    /// Hands songs to Soloist without a word about it.
    pub(super) fn send_to_queue(&mut self, uris: Vec<String>, cx: &mut Context<Self>) {
        if self.settings.small_player {
            return self.queue_small(&uris[..uris.len().min(MOST)]);
        }
        let mut uris = uris.into_iter().take(MOST);
        let Some(first) = uris.next() else { return };
        self.tell(Command::AddToQueue { uri: first });
        cx.spawn(async move |this, cx| {
            for uri in uris {
                cx.background_executor().timer(PACE).await;
                let told = this.update(cx, |this, _| this.tell(Command::AddToQueue { uri }));
                if told.is_err() {
                    return;
                }
            }
            this.update(cx, |this, _| this.tell(Command::GetQueue { limit: None }))
                .ok();
        })
        .detach();
    }

    /// Adds an album, a playlist or the liked songs.
    pub(super) fn queue_card(&mut self, card: &Card, cx: &mut Context<Self>) {
        if is_files(&card.uri) {
            let page = self.files.page(&card.uri);
            return self.queue_songs(playable(&page.items), &card.name, cx);
        }
        let Some(client) = self.client().filter(|_| can_queue(card)) else {
            return;
        };
        if !self.has_player(cx) {
            return;
        }
        let (uri, name) = (card.uri.clone(), card.name.clone());
        cx.spawn(async move |this, cx| {
            let songs = cx
                .background_spawn(async move { first_songs(&client, &uri) })
                .await;
            this.update(cx, |this, cx| match songs {
                Ok(uris) => this.queue_songs(uris, &name, cx),
                Err(e) => this.report(e, cx),
            })
            .ok();
        })
        .detach();
    }

    /// Plays an album, a playlist or an artist from the start.
    pub(super) fn play_card(&mut self, card: &Card, cx: &mut Context<Self>) {
        if is_files(&card.uri) {
            let page = self.files.page(&card.uri);
            if let Some(first) = page.items.first() {
                self.play_file(&first.uri, Some(&card.uri), 0, cx);
            }
            return;
        }
        self.leave_files(None, cx);
        let small = self.settings.small_player;
        if small && is_playable(&card.uri) {
            return self.play_small(card, cx);
        }
        let own = card.uri.starts_with("open:");
        if card.uri == LIKED || small || own {
            let uri = card.uri.clone();
            let Some(client) = self.client() else { return };
            cx.spawn(async move |this, cx| {
                let songs = cx
                    .background_spawn(async move { first_songs(&client, &uri) })
                    .await;
                this.update(cx, |this, cx| match songs {
                    Ok(uris) => this.start(Start::List(uris), cx),
                    Err(e) => this.report(e, cx),
                })
                .ok();
            })
            .detach();
        } else if self.has_player(cx) {
            self.tell(Command::Play {
                uri: Some(card.uri.clone()),
            });
        }
    }

    /// The songs that should follow the first one of a start, as far as they are
    /// known here.
    pub(super) fn songs_after(&mut self, start: &Start) -> Vec<String> {
        let mut after = match start {
            Start::List(uris) => uris.iter().skip(1).cloned().collect(),
            Start::In { context, track } => {
                let open = self.places_mut().find_map(|place| match place {
                    Place::Collection(open) if open.card.uri == *context => Some(open),
                    _ => None,
                });
                open.map(|open| open.after(track)).unwrap_or_default()
            }
        };
        after.truncate(FOLLOWING);
        after
    }

    pub(super) fn open_queue(&mut self, cx: &mut Context<Self>) {
        if matches!(self.place, Place::Queue) {
            return self.go_back(cx);
        }
        // Soloist sends only the next ten by itself.
        self.tell(Command::GetQueue { limit: None });
        self.go_to(Place::Queue, cx);
    }

    pub(super) fn queue_page(&self, t: Theme, cx: &mut Context<Self>) -> AnyElement {
        let count = self.now.upcoming.len();
        let yours = (self.now.upcoming.iter())
            .filter(|e| e.source == QueueSource::Queue)
            .count();
        let note = match (count, yours, self.now_title()) {
            (0, ..) => "Nothing is waiting.".to_owned(),
            (_, 0, Some(now)) => format!("After {now}"),
            (_, 1, Some(now)) => format!("After {now}. One song was added by you."),
            (_, n, Some(now)) => format!("After {now}. {n} songs were added by you."),
            (_, _, None) => String::new(),
        };
        let row_height = shape().row_height();
        // Empty rows let the last song scroll clear of a floating player.
        let empty = (END_ROOM / row_height).ceil() as usize;
        let rows = uniform_list(
            "queue-rows",
            count + empty,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                let rows = range
                    .map(|i| {
                        let row = div().id(("queued", i)).h(px(row_height)).w_full();
                        let Some(entry) = this.now.upcoming.get(i) else {
                            return row;
                        };
                        let (from, color) = match entry.source {
                            QueueSource::Queue => ("Added by you", t.signal),
                            QueueSource::Autoplay => ("Spotify's pick", t.muted),
                            QueueSource::Context | QueueSource::Unknown => ("", t.muted),
                        };
                        let length = entry.item.duration_ms().map(clock).unwrap_or_default();
                        row.px(px(24.0))
                            .flex()
                            .items_center()
                            .gap(px(16.0))
                            .child(label((i + 1).to_string(), t.muted).w(px(28.0)).flex_none())
                            .child(this.song_art(&entry.item, row_height.min(56.0) - 12.0, t))
                            .child(two_lines(title_of(&entry.item), artists_of(&entry.item), t))
                            .child(label(from, color))
                            .child(label(length, t.text))
                    })
                    .collect();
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
            .pt(px(24.0))
            .child(
                div()
                    .px(px(24.0))
                    .pb(px(12.0))
                    .child(title("Queue"))
                    .child(label(note, t.muted))
                    .child(label(
                        "Add a song with the plus in its row, a middle click or Q. Right-click an album or playlist to add all of it.",
                        t.muted,
                    )),
            )
            .child(rows)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{super::browse::test_song, *};

    #[test]
    fn songs_that_cant_be_played_stay_out_of_the_queue() {
        let songs = [
            test_song("a", true),
            test_song("b", false),
            test_song("c", true),
        ];
        assert_eq!(playable(&songs), ["a", "c"]);
    }

    #[test]
    fn only_lists_of_songs_can_be_queued_whole() {
        let card = |uri: &str| Card {
            uri: uri.into(),
            ..Card::default()
        };
        for good in ["spotify:album:a", "spotify:playlist:p", LIKED] {
            assert!(can_queue(&card(good)), "{good}");
        }
        assert!(!can_queue(&card("spotify:artist:x")));
    }
}
