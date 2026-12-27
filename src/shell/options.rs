//! The settings page. Every change shows at once and is saved by itself.

use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, Div, FontWeight, SharedString, div, prelude::*};

use super::{
    DASHBOARD_URL, Link, PLAN_URL, SOLOIST_URL, SPOTIFY_APP, Shell,
    browse::{Place, clickable},
    playback::Sleep,
    tuner::set_most,
    view::{END_ROOM, actions, arrive, button, emblem, glyph, label, title, web_address},
    widgets::{Slider, group, pill, setting},
};
use crate::{
    assets::icon,
    settings::{Loudness, OnClose, Output},
    shape::{corner, px},
    theme::Theme,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Section {
    #[default]
    Look,
    Sound,
    Everyday,
    Keys,
    Profile,
}

const SECTIONS: [(&str, Section); 5] = [
    ("Look", Section::Look),
    ("Sound", Section::Sound),
    ("Everyday", Section::Everyday),
    ("Shortcuts", Section::Keys),
    ("Profile", Section::Profile),
];

static STEP: Slider = Slider {
    id: "step",
    from: 1.0,
    to: 20.0,
    step: 1.0,
    which: 0,
    upright: false,
    on_release: false,
    read: |s, _| f32::from(s.sound.step),
    write: |s, _, v| s.sound.step = v as u16,
    show: |v| format!("{v}%"),
};

const KEYS: [(&str, &str); 22] = [
    ("Space", "Play or pause"),
    ("Ctrl + Right", "Next song"),
    ("Ctrl + Left", "Previous song"),
    ("Shift + Right", "Forward 10 seconds"),
    ("Shift + Left", "Back 10 seconds"),
    ("Ctrl + Up", "Louder"),
    ("Ctrl + Down", "Quieter"),
    ("Ctrl + M", "Mute or unmute"),
    ("Ctrl + S", "Shuffle"),
    ("Ctrl + R", "Repeat"),
    ("Ctrl + L", "Like the song that is playing"),
    ("Ctrl + F or Ctrl + K", "Search"),
    ("Ctrl + U", "Queue"),
    ("Middle click", "Add a song, album or playlist to the queue"),
    ("Q", "Add the song chosen with Tab to the queue"),
    ("Ctrl + E", "Equaliser"),
    ("Ctrl + Shift + M", "Mini player"),
    ("Ctrl + ,", "Settings"),
    ("Alt + Home", "Home"),
    ("Alt + Left", "Back"),
    ("Escape", "Close a menu or the equaliser"),
    ("Ctrl + Q", "Quit Kelpline"),
];

/// Who plays what comes from Spotify.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Who {
    Own,
    Small,
    App,
}

impl Shell {
    fn who(&self) -> Who {
        match (self.settings.through_app, self.settings.small_player) {
            (true, _) => Who::App,
            (_, true) => Who::Small,
            _ => Who::Own,
        }
    }

    pub(super) fn open_options(&mut self, cx: &mut Context<Self>) {
        if matches!(self.place, Place::Options(_)) {
            return self.go_back(cx);
        }
        self.show_section(self.section, cx);
    }

    pub(super) fn show_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        self.section_turn += 1;
        if section == Section::Sound {
            // It may have been installed, or headphones plugged in, since.
            self.look_for_booster();
            self.find_outputs(cx);
        }
        if let Place::Options(open) = &mut self.place {
            *open = section;
            cx.notify();
        } else {
            self.go_to(Place::Options(section), cx);
        }
    }

    fn find_outputs(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let found = cx.background_spawn(async { kelp_sound::outputs() }).await;
            this.update(cx, |this, cx| {
                this.outputs = found
                    .unwrap_or_default()
                    .into_iter()
                    .map(|o| Output {
                        id: o.id,
                        name: o.name,
                    })
                    .collect();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn options_page(
        &self,
        section: Section,
        t: Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let tabs = div()
            .flex()
            .flex_wrap()
            .gap(px(6.0))
            .mt(px(10.0))
            .mb(px(20.0))
            .children(SECTIONS.map(|(name, to)| {
                pill(("section", to as usize), name, to == section, t)
                    .h(px(38.0))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_section(to, cx)))
            }));
        let groups = match section {
            Section::Look => self.look_options(t, cx),
            Section::Sound => self.sound_options(t, cx),
            Section::Everyday => self.everyday_options(t, cx),
            Section::Keys => vec![key_list(t)],
            Section::Profile => self.profile_options(t, cx),
        };
        // Each group comes in just after the one above it.
        let turn = self.section_turn;
        let body = groups
            .into_iter()
            .enumerate()
            .map(|(i, group)| arrive(group, format!("section {turn} {i}"), i));
        div()
            .id(("options", section as usize))
            .size_full()
            .overflow_y_scroll()
            .px(px(24.0))
            .pt(px(24.0))
            .pb(px(END_ROOM))
            .child(
                // Wider than this, a setting's name is far from its control.
                div()
                    .max_w(px(1100.0))
                    .child(title("Settings"))
                    .child(tabs)
                    .children(body),
            )
            .into_any_element()
    }

    fn sound_options(&self, t: Theme, cx: &Context<Self>) -> Vec<Div> {
        let sound = &self.settings.sound;
        let has_booster = self.booster.is_some();
        let mut outputs = vec![(SharedString::from("Whatever Windows uses"), None)];
        outputs.extend(
            self.outputs
                .iter()
                .map(|o| (SharedString::from(o.name.clone()), Some(o.clone()))),
        );
        // A chosen output that is unplugged stays listed, so it can be changed.
        if let Some(chosen) = &sound.output
            && !self.outputs.contains(chosen)
        {
            let name = format!("{} (not connected)", chosen.name);
            outputs.push((name.into(), Some(chosen.clone())));
        }

        let mut louder = group("Louder and equaliser", t).child(setting(
            "Equaliser",
            "Bass boost and other ready-made sounds. It is in the player as well.",
            button(
                "open-tuner",
                "Open the equaliser",
                false,
                t,
                cx.listener(|this, _, _, cx| this.toggle_tuner(cx)),
            ),
            t,
        ));
        louder = match has_booster {
            true => louder
                .child(setting(
                    "Highest volume",
                    "Past 100% the volume line turns to the accent colour. Loud songs can distort, and loud music can harm your hearing.",
                    self.choice(
                        "most",
                        &[
                            ("100%", 100),
                            ("150%", 150),
                            ("200%", 200),
                            ("300%", 300),
                            ("400%", 400),
                        ],
                        sound.most,
                        set_most,
                        t,
                        cx,
                    ),
                    t,
                ))
                .child(
                    label(
                        "Windows does this for the whole sound output, so other programs get louder too. Kelpline switches it off when the music stops or you close the app.",
                        t.muted,
                    )
                    .pb(px(12.0)),
                ),
            false => louder.child(
                label(
                    "Spotify's player stops at 100%. The Loud setting above is the loudest it gets by itself; the equaliser shows how to go further.",
                    t.muted,
                )
                .pb(px(12.0)),
            ),
        };

        vec![
                group("Loudness", t)
                    .child(setting(
                        "Even out songs",
                        "Loud and Off are both louder than Spotify's own setting, which is Normal. Changing this restarts the player for a moment.",
                        self.choice(
                            "loudness",
                            &[
                                ("Quiet", Loudness::Quiet),
                                ("Normal", Loudness::Normal),
                                ("Loud", Loudness::Loud),
                                ("Off", Loudness::Off),
                            ],
                            sound.loudness,
                            |s, v| s.sound.loudness = v,
                            t,
                            cx,
                        ),
                        t,
                    ))
                    .child(setting(
                        "Volume step",
                        "For each key press or turn of the wheel.",
                        self.slider_row(&STEP, t, cx),
                        t,
                    )),
            louder,
                group("Output", t)
                    .children(outputs.into_iter().enumerate().map(|(i, (name, output))| {
                        let chosen = sound.output == output;
                        let row = div()
                            .id(("output", i))
                            .h(px(44.0))
                            .px(px(12.0))
                            .mx(px(-12.0))
                            .flex()
                            .items_center()
                            .gap(px(14.0))
                            .rounded(corner(12.0))
                            .child(radio(chosen, t))
                            .child(label(name, t.text).truncate());
                        clickable(row, t).on_click(cx.listener(move |this, _, _, cx| {
                            this.settings.sound.output = output.clone();
                            this.settings_changed(cx);
                        }))
                    }))
                    .child(setting(
                        "Use the output alone",
                        "Skips Windows' mixer for untouched sound. Other programs go silent, and extra volume stops working.",
                        self.switch(
                            "exclusive",
                            sound.exclusive,
                            |s, v| s.sound.exclusive = v,
                            t,
                            cx,
                        ),
                        t,
                    )),
        ]
    }

    /// Puts Kelpline where it is wanted on this PC.
    pub(super) fn install(&mut self, cx: &mut Context<Self>) {
        let wanted = self.spots;
        cx.spawn(async move |this, cx| {
            let done = cx.background_spawn(async move { crate::install::install(wanted) });
            let done = done.await;
            this.update(cx, |this, cx| {
                this.installed = done.is_ok() && wanted.any();
                match done {
                    Ok(()) if wanted.any() => {
                        this.announce("Done. You can delete the file you downloaded.", cx)
                    }
                    Ok(()) => this.announce("Done.", cx),
                    Err(problem) => this.announce(problem, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    /// The places that Kelpline can be opened from, each to be ticked. `at_once` is for
    /// the settings, while the welcome waits until its end.
    pub(super) fn spot_pills(&self, at_once: bool, t: Theme, cx: &Context<Self>) -> Div {
        let shown = !at_once || self.installed;
        let spots = [
            ("Start menu", self.spots.menu),
            ("Desktop", self.spots.desktop),
            ("With Windows", self.spots.with_windows),
        ];
        let pills = spots.into_iter().enumerate().map(|(i, (name, on))| {
            let on = on && shown;
            let mark = if on { icon::check } else { icon::add };
            let color = if on { t.on_signal } else { t.muted };
            pill(("spot", i), name, on, t)
                .gap(px(7.0))
                .child(glyph(mark, 15.0, color))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !shown {
                        // Nothing is ticked yet, so this one is the only one.
                        this.spots = crate::install::Spots {
                            menu: false,
                            desktop: false,
                            with_windows: false,
                        };
                    }
                    let spot = match i {
                        0 => &mut this.spots.menu,
                        1 => &mut this.spots.desktop,
                        _ => &mut this.spots.with_windows,
                    };
                    *spot = !on;
                    if at_once {
                        this.install(cx);
                    }
                    cx.notify();
                }))
        });
        div().flex().flex_wrap().gap(px(6.0)).children(pills)
    }

    fn everyday_options(&self, t: Theme, cx: &Context<Self>) -> Vec<Div> {
        let habits = &self.settings.habits;
        let sleeping: SharedString = match &self.sleep {
            None => "Pauses the music by itself.".into(),
            Some(Sleep::After(_)) => "The music stops after this song.".into(),
            Some(Sleep::At(when)) => {
                let left = when.saturating_duration_since(Instant::now()).as_secs();
                match left.div_ceil(60) {
                    1 => "The music stops in a minute.".into(),
                    n => format!("The music stops in {n} minutes.").into(),
                }
            }
        };
        let times = [15, 30, 45, 60, 90].map(|minutes: u64| {
            pill(
                ("sleep", minutes as usize),
                format!("{minutes} min"),
                false,
                t,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let wait = Duration::from_secs(minutes * 60);
                this.sleep = Some(Sleep::At(Instant::now() + wait));
                cx.notify();
            }))
        });
        let after = self.now.item().map(|i| i.uri.clone()).map(|uri| {
            pill("sleep-song", "After this song", false, t).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.sleep = Some(Sleep::After(uri.clone()));
                    cx.notify();
                },
            ))
        });
        let off = self.sleep.is_some().then(|| {
            pill("sleep-off", "Turn off", true, t).on_click(cx.listener(|this, _, _, cx| {
                this.sleep = None;
                cx.notify();
            }))
        });
        let blocked = habits.blocked.iter().enumerate().map(|(i, entry)| {
            let uri = entry.uri.clone();
            div()
                .py(px(6.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(label(entry.name.clone(), t.text).truncate())
                .child(button(
                    ("unblock", i),
                    "Allow again",
                    false,
                    t,
                    cx.listener(move |this, _, _, cx| {
                        this.settings.habits.blocked.retain(|b| b.uri != uri);
                        this.settings_changed(cx);
                    }),
                ))
        });

        vec![
                group("Playing", t)
                    .child(setting(
                        "Sleep timer",
                        sleeping,
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(4.0))
                            .p(px(4.0))
                            .rounded(corner(18.0))
                            .bg(t.well(0.25))
                            .children(times)
                            .children(after)
                            .children(off),
                        t,
                    ))
                    .child(setting(
                        "Play a song with",
                        "",
                        self.choice(
                            "clicks",
                            &[("One click", false), ("A double click", true)],
                            habits.double_click,
                            |s, v| s.habits.double_click = v,
                            t,
                            cx,
                        ),
                        t,
                    ))
                    .child(setting(
                        "Skip explicit songs",
                        "",
                        self.switch(
                            "explicit",
                            habits.skip_explicit,
                            |s, v| s.habits.skip_explicit = v,
                            t,
                            cx,
                        ),
                        t,
                    )),
                group("Window and keys", t)
                .child(setting(
                    "Welcome",
                    "The first steps again: look, layout and where your music is.",
                    button(
                        "welcome-again",
                        "Show it",
                        false,
                        t,
                        cx.listener(|this, _, _, cx| this.welcome(cx)),
                    ),
                    t,
                ))
                .child(setting(
                    "Open Kelpline from",
                    match self.installed {
                        true => "With Windows opens it minimised when you turn on the PC. To remove Kelpline, use Apps in Windows' settings.",
                        false => "It runs from the file you opened. Choose one, and Kelpline is copied to your programs folder.",
                    },
                    self.spot_pills(true, t, cx),
                    t,
                ))
                    .child(setting(
                        "Closing the window",
                        "Minimise keeps the music on. Ctrl+Q always quits.",
                        self.choice(
                            "on-close",
                            &[("Quits", OnClose::Quit), ("Minimises", OnClose::Minimise)],
                            habits.on_close,
                            |s, v| s.habits.on_close = v,
                            t,
                            cx,
                        ),
                        t,
                    ))
                    .child(setting(
                        "Media keys",
                        "Play, pause and skip from your keyboard or headset in any program.",
                        self.switch(
                            "media-keys",
                            habits.media_keys,
                            |s, v| s.habits.media_keys = v,
                            t,
                            cx,
                        ),
                        t,
                    ))
                    .child(setting(
                        "Mini player",
                        "A small window that stays on top of others.",
                        button(
                            "mini",
                            "Open or close it",
                            false,
                            t,
                            cx.listener(|this, _, _, cx| this.toggle_mini(cx)),
                        ),
                        t,
                    )),
                group("Never play", t)
                    .child(
                        label(
                            "Songs and artists you block are skipped. To block one, click a song with the right mouse button.",
                            t.muted,
                        )
                        .pb(px(12.0)),
                    )
                    .children(blocked),
        ]
    }

    /// What is known about the user's plan, in a word and in a sentence. Spotify
    /// doesn't tell apps, but its player only works with Premium.
    pub(super) fn plan(&self) -> (&'static str, &'static str) {
        if self.is_borrowed() {
            (
                "Connected to Spotify",
                "Spotify doesn't tell apps which plan you have. Its own page does.",
            )
        } else if self.settings.linked || self.now.logged_in {
            (
                "Spotify Premium",
                "Kelpline's player only works with Premium, and it is linked to your account.",
            )
        } else {
            (
                "Connected to Spotify",
                "Your plan shows here once the player is linked, because that needs Premium.",
            )
        }
    }

    fn profile_group(&self, t: Theme) -> Div {
        let (plan, why) = self.plan();
        let premium = plan == "Spotify Premium";
        let you = self.profile.as_ref();
        let nobody = match self.has_open() {
            true => "On this PC",
            false => "Not connected",
        };
        let name = you.map_or(nobody, |you| you.name.as_str());
        let page = you.and_then(|you| web_address(you.uri.as_deref()?));
        let badge = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .h(px(26.0))
            .rounded_full()
            .text_size(px(14.0))
            .font_weight(FontWeight::BOLD)
            .map(|badge| match premium {
                true => badge.bg(t.flow(90.0)).text_color(t.on_signal).child(glyph(
                    icon::star,
                    15.0,
                    t.on_signal,
                )),
                false => badge.bg(t.raised),
            })
            .child(plan);
        let who = div()
            .flex()
            .items_center()
            .gap(px(22.0))
            .py(px(10.0))
            .child(self.face(96.0, t))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(6.0))
                    .child(title(name.to_owned()).max_w_full())
                    .when(you.is_some(), |d| d.child(badge)),
            );
        group("You", t)
            .child(who)
            .when(you.is_some(), |g| {
                g.child(setting(
                    "Your plan",
                    why,
                    button("plan", "See it on Spotify", false, t, |_, _, cx| {
                        cx.open_url(PLAN_URL)
                    }),
                    t,
                ))
                .child(
                    label(
                        "Whether it is Family, Duo, Student or Individual is something Spotify doesn't tell apps. Its own page does, and lists the people in a Family plan.",
                        t.muted,
                    )
                    .pb(px(12.0)),
                )
                .children(page.map(|address| {
                    setting(
                        "Your page",
                        "Your picture and name come from there, and are changed there.",
                        button("your-page", "Open it on Spotify", false, t, {
                            move |_, _, cx| cx.open_url(&address)
                        }),
                        t,
                    )
                }))
            })
    }

    /// The folders with the user's own music.
    fn music_group(&self, t: Theme, cx: &Context<Self>) -> Div {
        let count = self.files.library.songs().len();
        let about: SharedString = match (self.files.reading, self.settings.music.is_empty(), count)
        {
            (true, ..) => "Looking through your folders.".into(),
            (_, true, _) => "Kelpline plays MP3, FLAC, M4A, OGG and WAV files.".into(),
            (.., 1) => "One song.".into(),
            (.., n) => format!("{n} songs.").into(),
        };
        let folders = self.settings.music.iter().enumerate().map(|(i, folder)| {
            let gone = folder.clone();
            setting(
                folder.display().to_string(),
                "",
                button(
                    ("forget-folder", i),
                    "Take out",
                    false,
                    t,
                    cx.listener(move |this, _, _, cx| this.forget_music(&gone, cx)),
                ),
                t,
            )
        });
        group("Music on this PC", t)
            .child(setting(
                "Your folders",
                about,
                div()
                    .flex()
                    .gap(px(8.0))
                    .when(!self.settings.music.is_empty(), |row| {
                        row.child(button(
                            "read-again",
                            "Look again",
                            false,
                            t,
                            cx.listener(|this, _, _, cx| this.read_files(cx)),
                        ))
                    })
                    .child(button(
                        "add-folder",
                        "Add a folder",
                        self.settings.music.is_empty(),
                        t,
                        cx.listener(|this, _, _, cx| this.choose_music(cx)),
                    )),
                t,
            ))
            .children(folders)
    }

    fn profile_options(&self, t: Theme, cx: &Context<Self>) -> Vec<Div> {
        let connected = self.has_account();
        let player: SharedString = match (&self.link, self.now.logged_in) {
            (Link::On { .. }, true) if self.settings.small_player => {
                "It plays in the card at the side, with Spotify's ads for Free accounts.".into()
            }
            (Link::On { .. }, true) if self.settings.through_app => {
                "Spotify's app plays, and Kelpline shows and controls it.".into()
            }
            (Link::On { ready: true, .. }, true) => {
                "Linked. It plays on its own, without Spotify's app.".into()
            }
            _ => self.status(),
        };
        let has_player = self.settings.soloist.is_some();
        vec![
            self.profile_group(t),
            group("Spotify", t).child(setting(
                if connected {
                    "Connected"
                } else if self.has_open() {
                    "No account connected"
                } else {
                    "Not connected"
                },
                if connected {
                    "Disconnecting removes the sign-in from this PC. You can connect again with one press."
                } else if self.has_open() {
                    "Your liked songs, playlists and history are kept on this PC. Kelpline needs no code or key for that."
                } else {
                    "Go back to connect your account."
                },
                div()
                    .when(connected, |d| {
                        d.child(button(
                            "disconnect",
                            "Disconnect Spotify",
                            false,
                            t,
                            cx.listener(|this, _, _, cx| this.disconnect(cx)),
                        ))
                    })
                    .when(self.misses_account(), |d| {
                        d.child(button(
                            "connect",
                            "Connect again",
                            true,
                            t,
                            cx.listener(|this, _, _, cx| this.connect_again(cx)),
                        ))
                    }),
                t,
            )),
            self.music_group(t, cx),
            group("Player", t)
                .child(setting(
                    "Who plays",
                    "Kelpline's own player needs Premium and uses the least memory. Spotify's small player and its app also play for Free accounts, with ads.",
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(4.0))
                        .children(
                            [(Who::Own, "Kelpline"), (Who::Small, "Small player"), (Who::App, "Spotify's app")]
                                .map(|(who, name)| {
                                    let chosen = self.who() == who;
                                    pill(("who-plays", who as usize), name, chosen, t).on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            if this.who() == who {
                                                return;
                                            }
                                            match who {
                                                Who::Own => this.play_through_app(false, cx),
                                                Who::Small => this.use_small(cx),
                                                Who::App => this.play_through_app(true, cx),
                                            }
                                        }),
                                    )
                                }),
                        ),
                    t,
                ))
                .when(self.settings.small_player, |group| {
                    group.child(setting(
                        "Signed in for playing",
                        "Spotify's player needs to know you once, and keeps that on this PC. Signing out removes it.",
                        match self.settings.signed_in {
                            true => button(
                                "forget-site",
                                "Sign out",
                                false,
                                t,
                                cx.listener(|this, _, _, cx| this.forget_site(cx)),
                            ),
                            false => button(
                                "sign-in-site",
                                "Sign in",
                                true,
                                t,
                                cx.listener(|this, _, _, cx| this.sign_in_small(cx)),
                            ),
                        },
                        t,
                    ))
                })
                .child(setting(
                    match self.who() {
                        Who::Own => "Kelpline's player",
                        Who::Small => "Spotify's small player",
                        Who::App => "Spotify's app",
                    },
                    player,
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .when(self.needs_link(), |row| {
                            row.child(button("app", "Open Spotify", true, t, |_, _, cx| {
                                cx.open_url(SPOTIFY_APP)
                            }))
                        })
                        .when(!self.fetching, |row| {
                            let name = match has_player {
                                true => "Get it again",
                                false => "Set up the player",
                            };
                            row.child(button(
                                "fetch-again",
                                name,
                                !has_player,
                                t,
                                cx.listener(|this, _, _, cx| this.fetch_player(cx)),
                            ))
                        }),
                    t,
                ))
                .child(setting(
                    "Its key",
                    "Open your app's page, go to Soloist API Key and copy it. Kelpline hands it to the player and doesn't keep it.",
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(button("key-page", "Open the page", false, t, |_, _, cx| {
                            cx.open_url(DASHBOARD_URL)
                        }))
                        .child(button(
                            "paste-key",
                            "Paste its key",
                            false,
                            t,
                            cx.listener(|this, _, _, cx| this.paste_key(cx)),
                        )),
                    t,
                ))
                .child(
                    label(
                        "Spotify makes the player, which is called Soloist, and gives each version 90 days. Kelpline keeps it in its own folder and gets the newer one by itself.",
                        t.muted,
                    )
                    .pb(px(12.0)),
                )
                .child(
                    actions()
                        .pt(px(0.0))
                        .pb(px(12.0))
                        .child(button(
                            "choose-soloist-again",
                            "Use a copy I have",
                            false,
                            t,
                            cx.listener(|this, _, _, cx| this.choose_player(cx)),
                        ))
                        .child(button("soloist-site", "About Soloist", false, t, |_, _, cx| {
                            cx.open_url(SOLOIST_URL)
                        })),
                ),
            group("About", t).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(18.0))
                    .py(px(8.0))
                    .child(emblem(56.0))
                    .child(
                        label(
                            concat!(
                                "Kelpline ",
                                env!("CARGO_PKG_VERSION"),
                                ". Music, names and covers come from Spotify. Kelpline is not made or approved by Spotify."
                            ),
                            t.muted,
                        )
                        .flex_1()
                        .min_w_0(),
                    ),
            ),
        ]
    }
}

fn radio(chosen: bool, t: Theme) -> Div {
    div()
        .size(px(20.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(if chosen { t.signal } else { t.muted })
        .when(chosen, |r| {
            r.child(div().size(px(10.0)).rounded_full().bg(t.signal))
        })
}

fn key_list(t: Theme) -> Div {
    let rows = KEYS.iter().map(|(keys, what)| {
        div()
            .py(px(7.0))
            .flex()
            .items_center()
            .gap(px(16.0))
            .child(
                div().w(px(210.0)).flex_none().flex().child(
                    div()
                        .px(px(10.0))
                        .py(px(3.0))
                        .rounded(corner(8.0))
                        .bg(t.raised)
                        .child(label(*keys, t.text).font_weight(FontWeight::BOLD)),
                ),
            )
            .child(label(*what, t.text))
    });
    group("Keyboard shortcuts", t)
        .children(rows)
        .child(
            label(
                "Tab moves between controls. Space or Enter presses them, and the arrow keys move sliders.",
                t.muted,
            )
            .py(px(12.0)),
        )
}

#[cfg(test)]
mod tests {
    use super::super::looks::SLIDERS;
    use super::{super::tuner::EQUALISER, *};
    use crate::settings::Settings;

    #[test]
    fn every_slider_starts_inside_its_range() {
        let settings = Settings::default();
        for slider in SLIDERS.into_iter().chain([&STEP]).chain(&EQUALISER) {
            let value = (slider.read)(&settings, slider.which);
            assert!((slider.from..=slider.to).contains(&value), "{}", slider.id);
            let mut changed = settings.clone();
            (slider.write)(&mut changed, slider.which, slider.to);
            assert_eq!((slider.read)(&changed, slider.which), slider.to);
        }
    }
}
