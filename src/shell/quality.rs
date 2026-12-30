//! How good the sound is: what really plays now, and how to get lossless. What is shown
//! comes from the player, so nothing here claims more than what is heard.

use gpui::{Context, Div, FontWeight, SharedString, div, prelude::*};
use kelp_spotify::soloist::{client::default_data_dir, quality};

use super::{
    Link, SPOTIFY_APP, Shell,
    options::Who,
    view::{button, label},
    widgets::{group, setting},
};
use crate::{
    settings::Quality,
    shape::{corner, px},
    theme::Theme,
};

/// What lossless takes. Nothing else in Kelpline needs a key, so this is the only place
/// that leads to one.
const LOSSLESS: &str = "Lossless needs Premium, a player of its own, and a key that you make on Spotify's page once. Kelpline shows each step. Nothing else needs this.";

/// The way that Spotify's help describes for devices that aren't its own.
const STEPS: [&str; 4] = [
    "Play a Spotify song here, and open Spotify on your phone with the same account.",
    "Tap the device icon there, and choose Kelpline.",
    "Tap \"Change quality settings\".",
    "Choose Lossless. Spotify keeps that for Kelpline.",
];

fn steps(t: Theme) -> Div {
    let rows = STEPS.into_iter().enumerate().map(|(i, words)| {
        let number = label(format!("{}", i + 1), t.text)
            .font_weight(FontWeight::BOLD)
            .w(px(12.0))
            .flex_none();
        div()
            .flex()
            .gap(px(10.0))
            .child(number)
            .child(label(words, t.text).flex_1().min_w_0())
    });
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .p(px(14.0))
        .mb(px(12.0))
        .rounded(corner(12.0))
        .bg(t.wash(0.08))
        .children(rows)
}

impl Shell {
    /// Finds out whether Spotify keeps the choice for this account itself.
    pub(super) fn look_for_quality(&mut self) {
        self.quality_kept = default_data_dir().is_some_and(|dir| quality::is_spotifys(&dir));
    }

    /// The quality of what is heard on this PC, if it is known.
    fn quality_now(&self) -> Option<String> {
        self.now.item().and_then(|_| self.now.quality())
    }

    fn quality_line(&self, t: Theme) -> Div {
        let now = self.quality_now();
        let lossless = now.as_ref().is_some_and(|q| q.starts_with("Lossless"));
        let (about, words, color): (_, SharedString, _) = match now {
            Some(quality) if self.now.is_playing() => (
                "What the player reports for this song.",
                quality.into(),
                if lossless { t.signal } else { t.text },
            ),
            Some(quality) => ("The last song had this.", quality.into(), t.muted),
            None => (
                "Shown here while a Spotify song plays.",
                "Nothing yet".into(),
                t.muted,
            ),
        };
        let words = label(words, color).font_weight(FontWeight::BOLD);
        setting("Quality now", about, words, t)
    }

    /// What can be done about the quality, whoever plays.
    pub(super) fn quality_group(&self, t: Theme, cx: &Context<Self>) -> Div {
        const NAME: &str = "Streaming quality";
        let card = group("Sound quality", t);
        if self.on_files {
            return card.child(setting(
                NAME,
                "Your own files play just as they are, so FLAC and WAV are lossless.",
                div(),
                t,
            ));
        }
        match self.who() {
            Who::App => card.child(setting(
                NAME,
                "Spotify's app plays, so its own setting counts. It is under Settings and privacy, Media quality. Lossless needs Premium.",
                button("quality-app", "Open Spotify", false, t, |_, _, _| {
                    let _ = kelp_windows::official::open(SPOTIFY_APP);
                }),
                t,
            )),
            Who::Small => card.child(setting(
                NAME,
                LOSSLESS,
                self.own_player_button(t, cx),
                t,
            )),
            Who::Own if self.lacks_own() => card.child(setting(
                NAME,
                LOSSLESS,
                self.own_player_button(t, cx),
                t,
            )),
            Who::Own if self.quality_kept => card
                .child(self.quality_line(t))
                .child(setting(
                    NAME,
                    "Spotify keeps this choice for your account, and only its phone app can change it. It takes a minute, once. Lossless needs Premium.",
                    div(),
                    t,
                ))
                .child(steps(t)),
            Who::Own => {
                let chosen = self.settings.sound.quality.unwrap_or_default();
                let less = self
                    .quality_now()
                    .is_some_and(|now| !now.starts_with("Lossless"));
                card.child(self.quality_line(t))
                    .child(setting(
                        NAME,
                        "Lossless needs Premium and a connection of 2 Mbps. Changing this restarts the player for a moment.",
                        self.choice(
                            "quality",
                            &[
                                ("Spotify's choice", Quality::Spotifys),
                                ("High", Quality::High),
                                ("Very high", Quality::VeryHigh),
                                ("Lossless", Quality::Lossless),
                            ],
                            chosen,
                            |s, v| s.sound.quality = Some(v),
                            t,
                            cx,
                        ),
                        t,
                    ))
                    .when(chosen == Quality::Lossless && less, |card| {
                        card.child(
                            label(
                                "This song isn't lossless. A song that you heard before can stay as it was for a while, and a few have no lossless version. If it stays like this, Spotify's phone app can switch it:",
                                t.muted,
                            )
                            .pb(px(10.0)),
                        )
                        .child(steps(t))
                    })
            }
        }
    }

    /// Whether Kelpline's own player is missing or doesn't run, as without its key.
    fn lacks_own(&self) -> bool {
        self.settings.soloist.is_none() || matches!(self.link, Link::Off { .. })
    }

    fn own_player_button(&self, t: Theme, cx: &Context<Self>) -> impl IntoElement + use<> {
        let set_up = self.settings.soloist.is_some() && self.who() != Who::Own;
        button(
            "quality-own",
            if set_up { "Use it" } else { "Set it up" },
            false,
            t,
            cx.listener(move |this, _, _, cx| match set_up {
                true => this.play_through_app(false, cx),
                false => this.begin_assist(true, cx),
            }),
        )
    }
}
