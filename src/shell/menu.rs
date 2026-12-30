//! The menus for songs, albums and playlists, opened with the right mouse button
//! or a song's dots.

use gpui::{
    Anchor, AnyElement, Context, Pixels, Point, SharedString, anchored, deferred, div, point,
    prelude::*,
};
use kelp_spotify::{
    about::is_playable,
    api::{Card, Track, id_in},
};

use super::{
    Account, Shell,
    browse::two_lines,
    options::Section,
    queue::can_queue,
    search::{at_soundcloud, at_youtube, lyrics_of},
    view::{glyph, overlay, web_address},
};
use crate::{
    assets::icon,
    shape::{corner, px},
    theme::Theme,
};

#[derive(Clone)]
enum About {
    Song(Track),
    /// An album, a playlist, an artist or the liked songs.
    Card(Card),
    /// Whoever is signed in.
    You,
    /// The devices to play on.
    Speakers,
}

#[derive(Clone)]
pub(super) struct Menu {
    at: Point<Pixels>,
    about: About,
    /// Not known until Spotify has answered.
    liked: Option<bool>,
    page: Page,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Main,
    /// Choosing a playlist to add the song to.
    Playlists,
    /// Choosing where else to look for the song.
    Elsewhere,
    /// Asking whether a playlist should really go.
    Sure,
}

fn divider(t: Theme) -> AnyElement {
    div()
        .h(px(1.0))
        .mx(px(8.0))
        .my(px(5.0))
        .flex_none()
        .bg(t.rule)
        .into_any_element()
}

impl Shell {
    pub(super) fn open_menu(&mut self, song: Track, at: Point<Pixels>, cx: &mut Context<Self>) {
        let uri = song.uri.clone();
        self.menu = Some(Menu {
            at,
            about: About::Song(song),
            liked: None,
            page: Page::Main,
        });
        cx.notify();
        let Some(client) = self.client().filter(|_| id_in(&uri, "track").is_some()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let asked = uri.clone();
            let answer = cx
                .background_spawn(async move { client.is_liked(&asked) })
                .await;
            this.update(cx, |this, cx| {
                if let Some(menu) = &mut this.menu
                    && matches!(&menu.about, About::Song(song) if song.uri == uri)
                {
                    menu.liked = answer.ok();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn open_card_menu(&mut self, card: Card, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.menu = Some(Menu {
            at,
            about: About::Card(card),
            liked: None,
            page: Page::Main,
        });
        cx.notify();
    }

    pub(super) fn open_profile_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.menu = Some(Menu {
            at,
            about: About::You,
            liked: None,
            page: Page::Main,
        });
        cx.notify();
    }

    pub(super) fn open_speaker_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.menu = Some(Menu {
            at,
            about: About::Speakers,
            liked: None,
            page: Page::Main,
        });
        cx.notify();
    }

    pub(super) fn has_speaker_menu(&self) -> bool {
        let about = self.menu.as_ref().map(|menu| &menu.about);
        matches!(about, Some(About::Speakers))
    }

    /// Returns whether there was a menu to close.
    pub(super) fn close_menu(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.menu.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    fn add_to_playlist(&mut self, playlist: Card, song: Track, cx: &mut Context<Self>) {
        let Some(client) = self.client() else { return };
        let cover = (song.image.clone(), song.small.clone());
        cx.spawn(async move |this, cx| {
            let to = playlist.uri.clone();
            let answer = cx
                .background_spawn(async move { client.add_to_playlist(&to, &[song.uri]) })
                .await;
            this.update(cx, |this, cx| match answer {
                Ok(()) => {
                    // A list that had no cover has the one of its first song now.
                    if let super::Account::Connected(connection) = &mut this.account {
                        let mut lists = connection.playlists.items.iter_mut();
                        let list = lists.find(|c| c.uri == playlist.uri && c.image.is_none());
                        if let Some(card) = list {
                            (card.image, card.small) = cover;
                        }
                    }
                    this.announce(format!("Added to {}.", playlist.name), cx);
                }
                Err(e) => this.report(e, cx),
            })
            .ok();
        })
        .detach();
    }

    fn menu_item(
        &self,
        id: impl Into<gpui::ElementId>,
        path: &'static str,
        name: impl Into<SharedString>,
        t: Theme,
        cx: &Context<Self>,
        run: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        div()
            .id(id)
            .tab_index(0)
            .h(px(34.0))
            .px(px(12.0))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .rounded(corner(10.0))
            .text_size(px(15.0))
            .cursor_pointer()
            .hover(|s| s.bg(t.raised))
            .focus_visible(|s| s.bg(t.raised))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.close_menu(cx);
                run(this, cx);
            }))
            .child(glyph(path, 18.0, t.muted))
            .child(div().truncate().child(name.into()))
            .into_any_element()
    }

    /// Opens another page of the same menu.
    fn turn_menu(&self, page: Page) -> impl Fn(&mut Self, &mut Context<Self>) + 'static {
        let menu = self.menu.clone();
        move |this, cx| {
            this.menu = menu.clone().map(|menu| Menu { page, ..menu });
            cx.notify();
        }
    }

    fn card_items(&self, card: &Card, t: Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut items = Vec::new();
        let play = card.clone();
        items.push(
            self.menu_item("card-play", icon::play, "Play", t, cx, move |this, cx| {
                this.play_card(&play, cx)
            }),
        );
        if can_queue(card) {
            let all = card.clone();
            items.push(self.menu_item(
                "card-queue",
                icon::enqueue,
                "Add all to the queue",
                t,
                cx,
                move |this, cx| this.queue_card(&all, cx),
            ));
        }
        let open = card.clone();
        items.push(
            self.menu_item("card-open", icon::onward, "Open", t, cx, move |this, cx| {
                this.open(open.clone(), cx)
            }),
        );
        let kept = self
            .client()
            .is_some_and(|c| c.open().is_some_and(|o| o.keeps(&card.uri)));
        if kept {
            let gone = card.clone();
            // A list of Spotify's can be added again, but the user's own is gone.
            items.push(match is_playable(&card.uri) {
                true => self.menu_item(
                    "card-drop",
                    icon::minus,
                    "Take it out of the library",
                    t,
                    cx,
                    move |this, cx| this.drop_playlist(&gone, cx),
                ),
                false => self.menu_item(
                    "card-drop",
                    icon::minus,
                    "Delete this playlist",
                    t,
                    cx,
                    self.turn_menu(Page::Sure),
                ),
            });
        }
        if let Some(address) = web_address(&card.uri) {
            items.push(divider(t));
            items.extend(self.link_items(address, t, cx));
        }
        items
    }

    fn profile_items(&self, t: Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        let name = self.profile.as_ref().map(|you| you.name.clone());
        let head = div()
            .id("menu-you")
            .p(px(10.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(self.face(46.0, t))
            .child(two_lines(name.unwrap_or_default(), self.plan().0, t));
        let mut items = vec![head.into_any_element(), divider(t)];
        let page = self.profile.as_ref().and_then(|you| you.uri.as_deref());
        if let Some(address) = page.and_then(web_address) {
            items.push(self.menu_item(
                "you-page",
                icon::person,
                "Your page on Spotify",
                t,
                cx,
                move |_, cx| crate::outside::open(&address, cx),
            ));
        }
        items.push(self.menu_item(
            "you-plan",
            icon::star,
            "Profile and plan",
            t,
            cx,
            |this, cx| this.show_section(Section::Music, cx),
        ));
        items.push(self.menu_item(
            "you-settings",
            icon::settings,
            "Settings",
            t,
            cx,
            |this, cx| this.show_section(Section::Themes, cx),
        ));
        items.push(divider(t));
        items.push(self.menu_item(
            "you-leave",
            icon::leave,
            "Disconnect Spotify",
            t,
            cx,
            |this, cx| this.disconnect(cx),
        ));
        items
    }

    fn link_items(&self, address: String, t: Theme, cx: &Context<Self>) -> [AnyElement; 2] {
        let link = address.clone();
        [
            self.menu_item(
                "menu-copy",
                icon::link,
                "Copy the link",
                t,
                cx,
                move |this, cx| {
                    crate::outside::copy(link.clone(), cx);
                    this.announce("Link copied.", cx);
                },
            ),
            self.menu_item(
                "menu-open",
                icon::out,
                "Open in Spotify",
                t,
                cx,
                move |_, cx| crate::outside::open(&address, cx),
            ),
        ]
    }

    pub(super) fn menu_view(&self, t: Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let items = match &menu.about {
            About::Song(song) => self.song_items(menu, song, t, cx)?,
            About::Card(card) if menu.page == Page::Sure => {
                let gone = card.clone();
                let drop = move |this: &mut Self, cx: &mut Context<Self>| {
                    this.drop_playlist(&gone, cx);
                };
                let name = format!("Yes, delete {}", card.name);
                vec![
                    self.menu_item("card-sure", icon::minus, name, t, cx, drop),
                    self.menu_item("card-stay", icon::back, "No, keep it", t, cx, |_, _| {}),
                ]
            }
            About::Card(card) => self.card_items(card, t, cx),
            About::You => self.profile_items(t, cx),
            About::Speakers => self.speaker_items(t, cx),
        };
        let list = div()
            .id("menu")
            .max_h(px(480.0))
            .overflow_y_scroll()
            .p(px(6.0))
            .flex()
            .flex_col()
            .children(items);
        let sheet = overlay(t)
            .w(px(match menu.about {
                About::Speakers => 320.0,
                _ => 270.0,
            }))
            .rounded(corner(16.0))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.close_menu(cx);
            }))
            .child(list);
        let placed = match menu.about {
            // Above the player, so that nothing in it is covered.
            About::Speakers => anchored()
                .anchor(Anchor::BottomRight)
                .position(menu.at + point(px(130.0), px(-60.0))),
            _ => anchored().position(menu.at),
        };
        let placed = placed.snap_to_window_with_margin(px(12.0)).child(sheet);
        Some(deferred(placed).with_priority(1).into_any_element())
    }

    fn song_items(
        &self,
        menu: &Menu,
        song: &Track,
        t: Theme,
        cx: &Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        let mut items = Vec::new();
        if menu.page == Page::Elsewhere {
            let words = format!("{} {}", song.artist_names(), song.name);
            let places = [
                ("menu-youtube", "Find on YouTube", at_youtube(&words)),
                (
                    "menu-soundcloud",
                    "Find on SoundCloud",
                    at_soundcloud(&words),
                ),
            ];
            for (id, name, address) in places {
                if let Some(address) = address {
                    items.push(self.menu_item(id, icon::out, name, t, cx, move |_, cx| {
                        crate::outside::open(&address, cx)
                    }));
                }
            }
        } else if menu.page == Page::Playlists {
            let Account::Connected(c) = &self.account else {
                return None;
            };
            let first = song.clone();
            items.push(
                self.menu_item("menu-new", icon::add, "New playlist", t, cx, {
                    move |this, cx| this.open_new_with(first.clone(), cx)
                }),
            );
            items.push(divider(t));
            for (i, playlist) in c.playlists.items.iter().enumerate() {
                let (list, song) = (playlist.clone(), song.clone());
                items.push(self.menu_item(
                    ("menu-list", i),
                    icon::queue,
                    playlist.name.clone(),
                    t,
                    cx,
                    move |this, cx| this.add_to_playlist(list.clone(), song.clone(), cx),
                ));
            }
        } else {
            let (uri, name) = (song.uri.clone(), song.name.clone());
            items.push(
                self.menu_item("menu-queue", icon::enqueue, "Add to the queue", t, cx, {
                    let (uri, name) = (uri.clone(), name.clone());
                    move |this, cx| this.add_to_queue(uri.clone(), &name, cx)
                }),
            );
            if let Some(liked) = menu.liked {
                let (path, text) = if liked {
                    (icon::heart_full, "Remove from liked songs")
                } else {
                    (icon::heart, "Add to liked songs")
                };
                let uri = uri.clone();
                items.push(
                    self.menu_item("menu-like", path, text, t, cx, move |this, cx| {
                        this.like(uri.clone(), !liked, cx)
                    }),
                );
            }
            if id_in(&uri, "track").is_some() {
                items.push(self.menu_item(
                    "menu-add",
                    icon::add,
                    "Add to a playlist",
                    t,
                    cx,
                    self.turn_menu(Page::Playlists),
                ));
            }
            if self.open_playlist().is_some() {
                let gone = song.clone();
                items.push(self.menu_item(
                    "menu-remove",
                    icon::minus,
                    "Remove from this playlist",
                    t,
                    cx,
                    move |this, cx| this.remove_from_open(gone.clone(), cx),
                ));
            }
            items.push(divider(t));
            for (i, artist) in song.artists.iter().take(3).enumerate() {
                if artist.uri.is_some() {
                    let to = artist.clone();
                    let text = format!("Go to {}", artist.name);
                    let id = ("menu-artist", i);
                    items.push(
                        self.menu_item(id, icon::person, text, t, cx, move |this, cx| {
                            this.open_name(&to, cx)
                        }),
                    );
                }
            }
            if let Some(album) = song.album.clone().filter(|a| a.uri.is_some()) {
                items.push(self.menu_item(
                    "menu-album",
                    icon::disc,
                    "Go to the album",
                    t,
                    cx,
                    move |this, cx| this.open_name(&album, cx),
                ));
            }
            if let Some(address) = lyrics_of(&song.name, &song.artist_names()) {
                items.push(self.menu_item(
                    "menu-lyrics",
                    icon::lyrics,
                    "Lyrics on Genius",
                    t,
                    cx,
                    move |_, cx| crate::outside::open(&address, cx),
                ));
            }
            items.push(self.menu_item(
                "menu-elsewhere",
                icon::search,
                "Find it elsewhere",
                t,
                cx,
                self.turn_menu(Page::Elsewhere),
            ));
            if let Some(address) = web_address(&uri) {
                items.extend(self.link_items(address, t, cx));
            }
            items.push(divider(t));
            let blocked = self.is_blocked(&uri);
            items.push(self.menu_item(
                "menu-block",
                icon::block,
                match blocked {
                    true => "Play this song again",
                    false => "Never play this song",
                },
                t,
                cx,
                move |this, cx| match blocked {
                    true => this.unblock(&uri, &name, cx),
                    false => this.block(uri.clone(), name.clone(), cx),
                },
            ));
            if let Some(artist) = song.artists.first().cloned()
                && let Some(uri) = artist.uri.clone()
            {
                let blocked = self.is_blocked(&uri);
                items.push(self.menu_item(
                    "menu-block-artist",
                    icon::block,
                    match blocked {
                        true => format!("Play {} again", artist.name),
                        false => format!("Never play {}", artist.name),
                    },
                    t,
                    cx,
                    move |this, cx| match blocked {
                        true => this.unblock(&uri, &artist.name, cx),
                        false => this.block(uri.clone(), artist.name.clone(), cx),
                    },
                ));
            }
        }
        Some(items)
    }
}
