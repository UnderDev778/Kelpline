//! The player: the song's line with its times, the play controls, the song and
//! the volume. It has a strip of its own or floats over the page, as the look says.

use gpui::{
    ClickEvent, Context, Div, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    ScrollDelta, ScrollEvent, SharedString, Stateful, canvas, div, prelude::*, relative,
};
use kelp_spotify::soloist::protocol::{Command, RepeatMode};

use super::{
    Link, SPOTIFY_APP, Shell,
    browse::{Place, tip, two_lines},
    options::Section,
    speakers::picture_of,
    view::{Measured, artists_of, button, glyph, label, title_of},
};
use crate::{
    assets::icon,
    player::{clock, now_ms},
    settings::{Card, Line},
    shape::{px, shape},
    theme::Theme,
};

/// The least the player needs for each of these to be shown, besides the cover. The song's
/// name keeps enough room to be read.
const HEART_FROM: f32 = 470.0;
const VOLUME_FROM: f32 = 640.0;
const TUNER_FROM: f32 = 680.0;
const QUEUE_FROM: f32 = 730.0;
const CARD_FROM: f32 = 790.0;
const QUALITY_FROM: f32 = 930.0;
const COVER: f32 = 54.0;

const LINK_TITLE: &str = "One last step, only this once";
pub(super) const LINK_STEP: &str =
    "In the Spotify app on this PC, click the devices icon at the bottom right and pick Kelpline.";

/// A line that can be clicked. Its place on screen is noted for that.
/// `tall` is the height of the line itself, and 0 leaves all of it to stage.rs.
fn track_line(t: Theme, place: Measured, tall: f32, filled: impl IntoElement) -> Div {
    div()
        .relative()
        .w_full()
        .h(px(24.0))
        .flex()
        .items_center()
        .child(
            canvas(move |bounds, _, _| place.set(bounds), |_, _, _, _| {})
                .absolute()
                .size_full(),
        )
        .child(
            div()
                .relative()
                .h(px(tall))
                .w_full()
                .rounded_full()
                .when(tall > 0.0, |line| line.bg(t.wash(0.16)))
                .child(filled),
        )
}

fn part_at(place: &Measured, x: Pixels) -> f32 {
    let bounds = place.get();
    ((x - bounds.left()) / bounds.size.width.max(gpui::px(1.0))).clamp(0.0, 1.0)
}

/// `Volume 65%`, or how far past the usual maximum it is.
fn level_text(level: u16) -> String {
    if level > 100 {
        let more = kelp_sound::decibels(level);
        format!("Volume {level}%, {more:.1} dB past the normal maximum")
    } else {
        format!("Volume {level}%")
    }
}

/// The volume at a place along its line. The usual maximum and the end hold on to
/// the pointer a little, because a single pixel is hard to hit.
fn level_at(part: f32, most: u16) -> u16 {
    const HOLD: f32 = 0.025;
    let mark = 100.0 / f32::from(most);
    if part > 1.0 - HOLD {
        most
    } else if (part - mark).abs() < HOLD {
        100
    } else {
        (part * f32::from(most)).round() as u16
    }
}

impl Shell {
    pub(super) fn status(&self) -> SharedString {
        match &self.link {
            _ if self.on_files || self.plays_only_files() => "Pick a song to play.".into(),
            _ if self.is_blank() => "Choose where your music is, and it plays here.".into(),
            _ if self.fetching => "Getting the player from Spotify. This takes a moment.".into(),
            Link::Off { problem: Some(p) } => p.clone(),
            Link::Off { problem: None } => "Log in with Spotify to hear music.".into(),
            Link::On { .. } if self.settings.through_app && !self.now.logged_in => {
                "Open Spotify's app and play something there.".into()
            }
            Link::On { ready: false, .. } => "Starting the player.".into(),
            Link::On { .. } if self.needs_link() => LINK_STEP.into(),
            Link::On { .. } if !self.now.logged_in => "Connecting to Spotify.".into(),
            Link::On { .. } => match &self.now.problem {
                Some(problem) if self.is_borrowed() => problem.clone().into(),
                None if self.settings.small_player => "Search for something and press it.".into(),
                Some(problem) => format!("Spotify's player says: {problem}").into(),
                None => "Ready to play.".into(),
            },
        }
    }

    /// A round button that is grey while there is nothing for it to do. One that
    /// is switched on has the accent colour and a dot, so colour isn't the only
    /// sign of it.
    fn control(
        id: &'static str,
        path: &'static str,
        about: &'static str,
        side: f32,
        enabled: bool,
        lit: bool,
        t: Theme,
    ) -> Stateful<Div> {
        let color = match (enabled, lit) {
            (false, _) => t.muted.opacity(0.4),
            (true, true) => t.signal,
            (true, false) => t.text,
        };
        Self::round(
            id,
            glyph(path, (side * 0.6).min(24.0), color),
            side,
            enabled,
            lit,
            t,
        )
        .tooltip(tip(about, t))
        .when(enabled, |b| b.hover(|s| s.bg(t.raised)))
    }

    /// A round button with this icon, without its tip and what happens under the
    /// pointer.
    fn round(
        id: &'static str,
        icon: impl IntoElement,
        side: f32,
        enabled: bool,
        lit: bool,
        t: Theme,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .relative()
            .size(px(side))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(t.ring.opacity(0.0))
            .child(icon)
            .when(lit, |b| {
                b.bg(t.signal.opacity(0.18)).child(
                    div()
                        .absolute()
                        .bottom(px(1.0))
                        .size(px(4.0))
                        .rounded_full()
                        .bg(t.signal),
                )
            })
            .when(enabled, |b| {
                b.tab_index(0)
                    .cursor_pointer()
                    .active(|s| s.opacity(0.7))
                    .focus_visible(|s| s.border_color(t.ring))
            })
    }

    fn drag_volume(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let level = level_at(part_at(&self.volume_place, x), self.most());
        self.set_level(level, cx);
    }

    fn volume(&self, level: u16, t: Theme, cx: &Context<Self>) -> impl IntoElement {
        let most = f32::from(self.most());
        let (at, normal) = (f32::from(level) / most, 100.0 / most);
        let filled = div()
            .absolute()
            .size_full()
            .child(
                div()
                    .absolute()
                    .h_full()
                    .w(relative(at.min(normal)))
                    .rounded_full()
                    .bg(t.flow(90.0)),
            )
            // Past the mark, the line takes the accent colour.
            .when(most > 100.0, |line| {
                line.child(
                    div()
                        .absolute()
                        .h_full()
                        .left(relative(normal))
                        .w(relative((at - normal).max(0.0)))
                        .rounded_full()
                        .bg(t.signal),
                )
                .child(
                    div()
                        .absolute()
                        .left(relative(normal))
                        .top(px(-4.0))
                        .h(px(14.0))
                        .w(px(2.0))
                        .bg(t.muted),
                )
            })
            .child(
                div()
                    .absolute()
                    .left(relative(at))
                    .ml(px(-6.0))
                    .top(px(-3.0))
                    .size(px(12.0))
                    .rounded_full()
                    .bg(t.text),
            );
        div().w(px(108.0)).flex_none().mr(px(8.0)).child(
            track_line(t, self.volume_place.clone(), 6.0, filled)
                .id("volume")
                .cursor_pointer()
                .tooltip(tip(level_text(level), t))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &MouseDownEvent, _, cx| {
                        this.drag_volume(e.position.x, cx)
                    }),
                )
                .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.drag_volume(e.position.x, cx)
                    }
                }))
                .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                    let up = match e.delta {
                        ScrollDelta::Lines(lines) => lines.y,
                        ScrollDelta::Pixels(by) => f32::from(by.y),
                    };
                    if up != 0.0 {
                        cx.stop_propagation();
                        this.change_level(up > 0.0, cx);
                    }
                })),
        )
    }

    fn toggle_card(&mut self, cx: &mut Context<Self>) {
        let look = &mut self.settings.look;
        look.card = match look.card {
            Card::Hidden => Card::Right,
            Card::Left | Card::Right => Card::Hidden,
        };
        self.settings_changed(cx);
    }

    /// Everything in the player, for a place this wide. The song's cover is only
    /// needed while the now-playing card isn't there.
    pub(super) fn player(
        &self,
        width: f32,
        with_cover: bool,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let width = if with_cover { width - COVER } else { width };
        let now = &self.now;
        let unlinked = self.needs_link() && !self.on_files;
        let no_app = self.settings.through_app && !self.now.logged_in && !self.on_files;
        // Nobody who plays files has to hear about Spotify's player.
        let files = self.on_files || self.plays_only_files();
        let off = !files && (unlinked || no_app || matches!(self.link, Link::Off { .. }));
        let waiting = self.waiting_song();
        let (main_icon, can_play) = if now.is_playing() {
            (icon::pause, now.allows("pause"))
        } else {
            (icon::play, now.allows("play") || waiting.is_some())
        };
        let progress = now.progress(now_ms());
        let (first, second): (SharedString, Option<SharedString>) = match (now.item(), waiting) {
            (Some(item), _) => (
                title_of(item),
                Some(match &now.problem {
                    Some(_) => self.status(),
                    None => artists_of(item),
                }),
            ),
            (None, Some(name)) => (name, Some("Press play to pick this up again".into())),
            (None, None) if unlinked => (LINK_TITLE.into(), Some(LINK_STEP.into())),
            (None, None) => (self.status(), None),
        };

        let tall = match shape().line {
            Line::Bar => 6.0,
            Line::Thin => 2.0,
            Line::Wave | Line::Blocks => 0.0,
        };
        let line = track_line(t, self.line_place.clone(), tall, div())
            .id("line")
            .flex_1()
            .when(progress.is_some() && now.allows("seek"), |line| {
                line.cursor_pointer()
                    .on_click(cx.listener(|this, event: &ClickEvent, _, _| {
                        if let Some((_, length)) = this.now.progress(now_ms()) {
                            let part = part_at(&this.line_place, event.position().x);
                            this.tell(Command::Seek {
                                position_ms: (f64::from(part) * length) as u64,
                            });
                        }
                    }))
            });
        let time = |ms: Option<f64>| {
            label(ms.map(clock).unwrap_or_default(), t.muted)
                .w(px(46.0))
                .flex_none()
                .text_size(px(14.0))
        };

        let previous = Self::control(
            "previous",
            icon::previous,
            "Previous (Ctrl+Left)",
            38.0,
            now.allows("skip_prev"),
            false,
            t,
        )
        .on_click(cx.listener(|this, _, _, _| this.skip(false)));
        let next = Self::control(
            "next",
            icon::next,
            "Next (Ctrl+Right)",
            38.0,
            now.allows("skip_next"),
            false,
            t,
        )
        .on_click(cx.listener(|this, _, _, _| this.skip(true)));
        let (fill, on_fill) = match can_play {
            true => (t.signal, t.on_signal),
            false => (t.raised, t.muted.opacity(0.4)),
        };
        let play = Self::round(
            "play",
            glyph(main_icon, 24.0, on_fill),
            46.0,
            can_play,
            false,
            t,
        )
        .bg(fill)
        // A little towards white, as if it lit up.
        .when(can_play, |b| b.hover(|s| s.bg(t.lit())))
        .tooltip(tip("Play or pause (Space)", t))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_play(cx)));

        let heart = self.liked.as_ref().map(|(_, liked)| {
            let (path, about) = if *liked {
                (icon::heart_full, "Remove from liked songs (Ctrl+L)")
            } else {
                (icon::heart, "Add to liked songs (Ctrl+L)")
            };
            Self::control("like", path, about, 36.0, true, *liked, t)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_like(cx)))
        });
        let shuffle = Self::control(
            "shuffle",
            icon::shuffle,
            "Shuffle (Ctrl+S)",
            36.0,
            now.allows("shuffle"),
            now.shuffle(),
            t,
        )
        .on_click(cx.listener(|this, _, _, _| this.toggle_shuffle()));
        let (repeat_icon, repeat_text) = match now.repeat() {
            RepeatMode::Track => (icon::repeat_one, "Repeating this song (Ctrl+R)"),
            RepeatMode::Context => (icon::repeat, "Repeating the list (Ctrl+R)"),
            _ => (icon::repeat, "Repeat (Ctrl+R)"),
        };
        let repeat = Self::control(
            "repeat",
            repeat_icon,
            repeat_text,
            36.0,
            now.allows("set_repeat"),
            now.repeat() != RepeatMode::Off,
            t,
        )
        .on_click(cx.listener(|this, _, _, _| this.next_repeat()));
        let queue_open = matches!(self.place, Place::Queue);
        let queue = Self::control(
            "queue-page",
            icon::queue,
            "Queue (Ctrl+U)",
            36.0,
            true,
            queue_open,
            t,
        )
        .on_click(cx.listener(|this, _, _, cx| this.open_queue(cx)));
        let lyrics = Self::control(
            "lyrics-page",
            icon::lyrics,
            "Lyrics (Ctrl+J)",
            36.0,
            true,
            matches!(self.place, Place::Lyrics),
            t,
        )
        .on_click(cx.listener(|this, _, _, cx| this.open_lyrics(cx)));
        let tuned = self.can_shape() && self.settings.sound.equaliser;
        let tuner = Self::control(
            "tuner-button",
            icon::equaliser,
            "Equaliser (Ctrl+E)",
            36.0,
            true,
            tuned || self.tuner_open(),
            t,
        )
        .on_click(cx.listener(|this, _, _, cx| this.toggle_tuner(cx)));
        let level = self.level().filter(|_| width >= VOLUME_FROM);
        let speaker = level.map(|level| {
            let (path, about) = if level == 0 {
                (icon::muted, "Unmute (Ctrl+M)")
            } else {
                (icon::speaker, "Mute (Ctrl+M)")
            };
            Self::control("mute", path, about, 36.0, true, false, t)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_mute(cx)))
        });
        let there = self.speakers.elsewhere.as_ref();
        let open = self.has_speaker_menu();
        let picture = there.map_or(icon::devices, |there| picture_of(there.kind));
        let lit = there.is_some() || open;
        let color = if lit { t.signal } else { t.text };
        let icon = glyph(picture, 36.0 * 0.6, color);
        let speakers = Self::round("speakers", icon, 36.0, true, lit, t)
            .hover(|s| s.bg(t.raised))
            // It would lie over the list.
            .when(!open, |b| b.tooltip(tip("Play on another device", t)))
            .on_click(
                cx.listener(|this, e: &ClickEvent, _, cx| this.open_speakers(e.position(), cx)),
            );
        let speakers = self.has_speakers().then_some(speakers);
        let shown = self.settings.look.card != Card::Hidden;
        let card = Self::control("card", icon::card, "Now playing card", 36.0, true, shown, t)
            .on_click(cx.listener(|this, _, _, cx| this.toggle_card(cx)));
        let place = there.map(|there| format!("On {}", there.name));
        let place_color = if there.is_some() { t.signal } else { t.muted };
        let elsewhere = there.is_some();
        let quality = place
            .or_else(|| now.quality())
            .filter(|_| width >= QUALITY_FROM && now.item().is_some())
            .map(|quality| {
                label(quality, place_color)
                    .id("quality")
                    .max_w(px(180.0))
                    .truncate()
                    .flex_none()
                    .px(px(8.0))
                    .border_1()
                    .border_color(t.rule)
                    .rounded(px(6.0))
                    .text_size(px(13.0))
                    .when(!elsewhere, |tag| {
                        tag.cursor_pointer()
                            .hover(|s| s.bg(t.raised))
                            .tooltip(tip("Sound quality", t))
                            .on_click(
                                cx.listener(|this, _, _, cx| this.show_section(Section::Sound, cx)),
                            )
                    })
            });
        let cover = now
            .item()
            .filter(|_| with_cover)
            .map(|item| self.song_art(item, 44.0, t));

        let song = div()
            .id("player-song")
            .flex_1()
            .min_w_0()
            .child(match second {
                Some(second) => two_lines(first, second, t).into_any_element(),
                None => label(first, t.muted).into_any_element(),
            });
        let extras = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .child(shuffle)
            .child(repeat)
            .when(width >= TUNER_FROM, |row| row.child(tuner))
            .when(width >= QUEUE_FROM, |row| row.child(lyrics).child(queue))
            .when(width >= CARD_FROM, |row| row.child(card))
            .children(speakers.filter(|_| width >= HEART_FROM))
            .children(speaker)
            .children(level.map(|level| self.volume(level, t, cx)));
        div()
            .size_full()
            .px(px(16.0))
            .pt(px(5.0))
            .pb(px(8.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(10.0))
                    .child(time(progress.map(|(at, _)| at)))
                    .child(line)
                    .child(time(progress.map(|(_, length)| length)).text_right()),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    // Without a player there is nothing for these to do.
                    .when(!off, |row| {
                        row.child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap(px(6.0))
                                .child(previous)
                                .child(play)
                                .child(next),
                        )
                    })
                    .children(cover)
                    .child(song)
                    .children(heart.filter(|_| width >= HEART_FROM))
                    .children(quality)
                    .when(!off, |row| row.child(extras))
                    .when(unlinked || no_app, |row| {
                        row.child(button("open-app", "Open Spotify", true, t, |_, _, cx| {
                            crate::outside::open(SPOTIFY_APP, cx)
                        }))
                    })
                    .when(
                        off && !unlinked && !no_app && !self.fetching && !self.is_blank(),
                        |row| {
                            let log_in = |main| {
                                button(
                                    "log-in",
                                    "Log in with Spotify",
                                    main,
                                    t,
                                    cx.listener(|this, _, _, cx| this.log_in(cx)),
                                )
                            };
                            match (&self.settings.soloist, self.outdated) {
                                (None, _) => row.child(log_in(true)),
                                (Some(_), true) => row.child(button(
                                    "fetch-player",
                                    "Get the newer player",
                                    true,
                                    t,
                                    cx.listener(|this, _, _, cx| this.fetch_player(cx)),
                                )),
                                (Some(_), false) => row
                                    .child(button(
                                        "retry-soloist",
                                        "Try again",
                                        true,
                                        t,
                                        cx.listener(|this, _, _, cx| this.retry_player(cx)),
                                    ))
                                    .child(log_in(false)),
                            }
                        },
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_volume_line_holds_on_to_its_mark_and_its_end() {
        assert_eq!([0.0, 0.5, 0.99].map(|p| level_at(p, 100)), [0, 50, 100]);
        assert_eq!([0.48, 0.5, 0.52].map(|p| level_at(p, 200)), [100; 3]);
        assert_eq!([0.25, 0.6, 0.98].map(|p| level_at(p, 200)), [50, 120, 200]);
    }

    #[test]
    fn the_volume_says_when_it_is_past_normal() {
        assert_eq!(level_text(65), "Volume 65%");
        assert_eq!(
            level_text(200),
            "Volume 200%, 6.0 dB past the normal maximum"
        );
    }
}
