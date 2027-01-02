//! The settings: a list of pages at the side with a search box above it, and the open one
//! next to it. Every change shows at once and is saved by itself.

use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, Div, FontWeight, SharedString, div, point, prelude::*};

use super::{
    Link, PLAN_URL, SOLOIST_URL, SPOTIFY_APP, Shell,
    browse::{Place, clickable, tip},
    playback::Sleep,
    tuner::set_most,
    view::{
        END_ROOM, actions, arrive, button, emblem, glyph, heading, icon_button, label, title,
        web_address,
    },
    widgets::{Slider, bring_sought, group, page_scroll, pill, set_sought, setting},
};
use crate::{
    assets::icon,
    settings::{Loudness, OnClose, Output},
    shape::{corner, px, title_font},
    theme::Theme,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Section {
    #[default]
    Themes,
    Style,
    Layout,
    Sound,
    Playing,
    Music,
    App,
    Keys,
    About,
}

impl Section {
    const ALL: [Section; 9] = [
        Section::Themes,
        Section::Style,
        Section::Layout,
        Section::Sound,
        Section::Playing,
        Section::Music,
        Section::App,
        Section::Keys,
        Section::About,
    ];

    fn name(self) -> &'static str {
        match self {
            Section::Themes => "Themes",
            Section::Style => "Colours and style",
            Section::Layout => "Layout",
            Section::Sound => "Sound",
            Section::Playing => "Playing",
            Section::Music => "Music and account",
            Section::App => "Window and start",
            Section::Keys => "Shortcuts",
            Section::About => "About",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Section::Themes => icon::themes,
            Section::Style => icon::drop,
            Section::Layout => icon::card,
            Section::Sound => icon::loudspeaker,
            Section::Playing => icon::play,
            Section::Music => icon::person,
            Section::App => icon::computer,
            Section::Keys => icon::keyboard,
            Section::About => icon::about,
        }
    }

    /// Whether a line goes above it in the list, where something else begins.
    fn begins(self) -> bool {
        matches!(self, Section::Sound | Section::App)
    }
}

/// Every setting that can be looked for: what it is called on its page, other words for
/// it, and where it is.
const FINDER: [(&str, &str, Section); 71] = [
    (
        "Built differently",
        "theme skin record tape stars",
        Section::Themes,
    ),
    ("In the colours of the song", "theme skin", Section::Themes),
    ("With colours of their own", "theme skin", Section::Themes),
    ("Light", "theme skin white bright", Section::Themes),
    ("Your looks", "save share copy paste theme", Section::Themes),
    ("Accent", "colour color hue", Section::Style),
    ("Exact colour", "hue rainbow", Section::Style),
    ("Gradient", "spread second colour", Section::Style),
    ("Dark or light", "mode theme night white", Section::Style),
    ("Colours of the song", "cover blend", Section::Style),
    ("Strength", "vivid grey saturation colour", Section::Style),
    (
        "Behind everything",
        "background backdrop stars waves",
        Section::Style,
    ),
    ("Glow", "brightness background light", Section::Style),
    ("Panels", "glass solid transparent blur", Section::Style),
    (
        "How much the panels cover",
        "tint glass opacity",
        Section::Style,
    ),
    ("Blur", "frosted glass", Section::Style),
    ("Round corners", "radius", Section::Style),
    ("Line around panels", "border", Section::Style),
    ("Shadow", "", Section::Style),
    (
        "Size of everything",
        "zoom scale larger smaller text",
        Section::Style,
    ),
    ("Font", "text letters type", Section::Style),
    ("Font of titles", "text letters type", Section::Style),
    ("Titles", "size text", Section::Style),
    ("Colour of text", "ink", Section::Style),
    ("Animations", "motion movement reduce off", Section::Style),
    (
        "Frames a second for the light",
        "fps graphics speed",
        Section::Style,
    ),
    (
        "Keep the light moving without music",
        "drift still animation",
        Section::Style,
    ),
    ("Library", "names covers playlists list", Section::Layout),
    ("Now playing card", "side left right hide", Section::Layout),
    ("Size of the card", "wide large cover", Section::Layout),
    (
        "Cover on the card",
        "record vinyl tape cassette photo",
        Section::Layout,
    ),
    (
        "Show what plays next on the card",
        "up next queue",
        Section::Layout,
    ),
    ("Space between panels", "gap", Section::Layout),
    ("Place", "player floating top bottom", Section::Layout),
    (
        "Line of the song",
        "progress wave seek bar",
        Section::Layout,
    ),
    (
        "Height of rows",
        "compact slim dense list songs",
        Section::Layout,
    ),
    ("Lines between songs", "rows list", Section::Layout),
    ("Covers", "pictures rows list", Section::Layout),
    ("Album", "column list", Section::Layout),
    ("Day it was added", "date column list", Section::Layout),
    (
        "Quality now",
        "lossless hifi flac bitrate 24-bit",
        Section::Sound,
    ),
    (
        "Streaming quality",
        "lossless hifi flac bitrate 24-bit very high",
        Section::Sound,
    ),
    ("Equaliser", "equalizer eq bass treble apo", Section::Sound),
    ("Highest volume", "louder boost loud 100%", Section::Sound),
    (
        "Even out songs",
        "loudness normalisation normalization",
        Section::Sound,
    ),
    (
        "Your files as loud as each other",
        "replaygain loudness normalise level even",
        Section::Sound,
    ),
    ("Volume step", "wheel keys", Section::Sound),
    ("Output", "device headphones speakers", Section::Sound),
    ("Use the output alone", "exclusive mixer", Section::Sound),
    ("Sleep timer", "stop pause night", Section::Playing),
    ("Play a song with", "double click", Section::Playing),
    ("Skip explicit songs", "clean", Section::Playing),
    ("Media keys", "keyboard headset", Section::Playing),
    ("Never play", "block blocked artist", Section::Playing),
    ("Your plan", "premium free account profile", Section::Music),
    ("Your page", "profile picture name", Section::Music),
    (
        "Spotify",
        "account log in sign out disconnect playlists",
        Section::Music,
    ),
    (
        "Signed in for playing",
        "small player log out",
        Section::Music,
    ),
    (
        "Your folders",
        "files local mp3 flac music pc",
        Section::Music,
    ),
    (
        "Who plays",
        "player premium small app soloist",
        Section::Music,
    ),
    (
        "Open Kelpline from",
        "start menu desktop autostart windows",
        Section::App,
    ),
    ("Closing the window", "quit minimise minimize", Section::App),
    ("Mini player", "small window on top", Section::App),
    ("Welcome", "first steps again", Section::App),
    ("Keyboard shortcuts", "keys", Section::Keys),
    (
        "Save everything",
        "backup export import restore move phone",
        Section::App,
    ),
    (
        "One file with all that is yours",
        "backup export import restore bring back",
        Section::App,
    ),
    ("Version", "about uninstall remove", Section::About),
    (
        "Look for new versions",
        "update upgrade download newer",
        Section::About,
    ),
    ("Newest version", "update upgrade look now", Section::About),
    ("Terms and privacy", "data", Section::About),
];

/// Whether every word that was typed is in the name of a setting or in its other words.
fn fits(name: &str, others: &str, typed: &str) -> bool {
    // Both ways of writing it are right.
    let plain = |text: &str| text.to_lowercase().replace("colour", "color");
    let all = plain(&format!("{name} {others}"));
    let mut words = typed.split_whitespace().map(plain);
    words.all(|word| all.contains(&word))
}

/// The list at the side, and how it is when there is little room.
const LIST: f32 = 214.0;
const LIST_SLIM: f32 = 52.0;
/// The least the open page needs beside the whole list.
const PAGE_FROM: f32 = 420.0;
/// Wider than this, a setting's name is far from its control.
const PAGE_MOST: f32 = 920.0;
const EDGE: f32 = 20.0;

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

const KEYS: [(&str, &str); 23] = [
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
    ("Ctrl + J", "Lyrics"),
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
pub(super) enum Who {
    Own,
    Small,
    App,
}

impl Shell {
    pub(super) fn who(&self) -> Who {
        match (self.settings.through_app, self.settings.small_player) {
            (true, _) => Who::App,
            (_, true) => Who::Small,
            _ => Who::Own,
        }
    }

    /// Whether the player for lossless is set up and in use.
    fn has_lossless(&self) -> bool {
        self.who() == Who::Own && self.settings.soloist.is_some()
    }

    /// The setting itself, or the one that brings it if it isn't shown just now.
    fn there_now(&self, name: &'static str) -> &'static str {
        match name {
            "Exact colour" if self.settings.look.colours != crate::settings::Colours::Own => {
                "Accent"
            }
            "Even out songs" | "Output" | "Use the output alone" | "Quality now"
                if !self.has_lossless() =>
            {
                "Streaming quality"
            }
            "Highest volume" if !self.can_shape() => "Equaliser",
            name => name,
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
        self.sought = None;
        page_scroll().set_offset(point(gpui::px(0.0), gpui::px(0.0)));
        self.seek_box.update(cx, |input, cx| input.set_text("", cx));
        self.section_turn += 1;
        if section == Section::Sound {
            // It may have been installed, or headphones plugged in, since.
            self.look_for_booster();
            self.look_for_quality();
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

    /// The settings that fit what was typed. Each leads to its page and stands out there.
    fn found_settings(&self, typed: &str, t: Theme, cx: &Context<Self>) -> Vec<Div> {
        let found = FINDER
            .iter()
            .filter(|(name, others, _)| fits(name, others, typed));
        let rows: Vec<_> = found
            .enumerate()
            .map(|(i, (name, _, section))| {
                let row = div()
                    .id(("found-setting", i))
                    .mx(px(-10.0))
                    .px(px(10.0))
                    .py(px(9.0))
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .rounded(corner(12.0))
                    .child(glyph(section.icon(), 20.0, t.signal))
                    .child(
                        label(*name, t.text)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::BOLD),
                    )
                    .child(label(section.name(), t.muted));
                clickable(row, t).on_click(cx.listener(move |this, _, _, cx| {
                    this.show_section(*section, cx);
                    this.sought = Some(this.there_now(name));
                    bring_sought();
                }))
            })
            .collect();
        let none = rows.is_empty().then(|| {
            label(
                "No setting is called that. Another word may find it.",
                t.muted,
            )
            .py(px(8.0))
        });
        vec![group("Found", t).children(rows).children(none).pb(px(12.0))]
    }

    /// The pages of the settings, with the open one marked.
    fn section_list(
        &self,
        open: Option<Section>,
        whole: bool,
        t: Theme,
        cx: &Context<Self>,
    ) -> Div {
        let short = self.is_short();
        let rows = Section::ALL.map(|section| {
            let here = open == Some(section);
            let row = div()
                .id(("section", section as usize))
                .h(px(if short { 32.0 } else { 38.0 }))
                .px(px(12.0))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(12.0))
                .rounded(corner(12.0))
                .when(!whole, |row| row.px(px(0.0)).justify_center())
                .when(here, |row| row.bg(t.wash(0.14)))
                .child(glyph(
                    section.icon(),
                    20.0,
                    if here { t.signal } else { t.muted },
                ))
                .map(|row| match whole {
                    true => row.child(
                        label(section.name(), t.text)
                            .min_w_0()
                            .truncate()
                            .when(here, |name| name.font_weight(FontWeight::BOLD)),
                    ),
                    false => row.tooltip(tip(section.name(), t)),
                });
            let row = clickable(row, t)
                .on_click(cx.listener(move |this, _, _, cx| this.show_section(section, cx)));
            div()
                .when(section.begins(), |d| {
                    d.child(div().h(px(1.0)).my(px(6.0)).mx(px(8.0)).bg(t.rule))
                })
                .child(row)
        });
        let seek = whole.then(|| {
            let filled = !self.seek_box.read(cx).is_empty();
            div()
                .h(px(36.0))
                .mt(px(12.0))
                .mb(px(10.0))
                .px(px(10.0))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(9.0))
                .rounded(corner(13.0))
                .bg(t.well(0.28))
                .border_1()
                .border_color(t.rule)
                .child(glyph(icon::search, 17.0, t.muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(15.0))
                        .line_height(px(20.0))
                        .child(self.seek_box.clone()),
                )
                .when(filled, |b| {
                    b.child(
                        icon_button("clear-seek", icon::close, "Clear", t)
                            .size(px(26.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.seek_box.update(cx, |input, cx| input.set_text("", cx));
                            })),
                    )
                })
        });
        div()
            .w(px(if whole { LIST } else { LIST_SLIM }))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .when(whole, |list| {
                list.child(
                    div()
                        .pl(px(6.0))
                        .font_family(title_font())
                        .text_size(px(26.0))
                        .line_height(px(32.0))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .child("Settings"),
                )
            })
            .children(seek)
            .child(
                div()
                    .id("sections")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows),
            )
    }

    pub(super) fn options_page(
        &self,
        section: Section,
        t: Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let whole = self.page_width >= LIST + PAGE_FROM + 3.0 * EDGE;
        let list = if whole { LIST } else { LIST_SLIM };
        let wide = (self.page_width - list - 3.0 * EDGE).min(PAGE_MOST);
        let typed = self.seek_box.read(cx).text().trim().to_owned();
        let seeking = whole && !typed.is_empty();
        set_sought(self.sought);
        let groups = match section {
            _ if seeking => self.found_settings(&typed, t, cx),
            Section::Themes => self.theme_options(wide, t, cx),
            Section::Style => self.style_options(t, cx),
            Section::Layout => self.layout_options(t, cx),
            Section::Sound => self.sound_options(t, cx),
            Section::Playing => self.playing_options(t, cx),
            Section::Music => self.music_options(t, cx),
            Section::App => self.app_options(t, cx),
            Section::Keys => vec![key_list(t)],
            Section::About => self.about_options(t, cx),
        };
        set_sought(None);
        // Each group comes in just after the one above it.
        let turn = self.section_turn;
        let body = groups.into_iter().enumerate().map(|(i, group)| {
            let key = match seeking {
                true => "seeking".to_owned(),
                false => format!("section {turn} {i}"),
            };
            arrive(group, key, i)
        });
        let name = if seeking { "Search" } else { section.name() };
        let open = (!seeking).then_some(section);
        div()
            .size_full()
            .flex()
            .gap(px(EDGE))
            .pl(px(EDGE))
            .pt(px(EDGE))
            .child(self.section_list(open, whole, t, cx).pb(px(8.0)))
            .child(
                div()
                    .id(("options", section as usize))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .track_scroll(&page_scroll())
                    .pr(px(EDGE))
                    .pb(px(END_ROOM))
                    .child(
                        div()
                            .max_w(px(PAGE_MOST))
                            .child(heading(name, t).pl(px(2.0)).mb(px(12.0)).h(px(32.0)))
                            .children(body),
                    ),
            )
            .into_any_element()
    }

    fn sound_options(&self, t: Theme, cx: &Context<Self>) -> Vec<Div> {
        let sound = &self.settings.sound;
        let can_shape = self.can_shape();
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

        // The other players have no such settings.
        let own = self.has_lossless();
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
        louder = match can_shape {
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
                        match self.on_files {
                            true => "Kelpline does this itself for your own files. Other programs stay as they are.",
                            false => "Windows does this for the whole sound output, so other programs get louder too. Kelpline switches it off when the music stops or you close the app.",
                        },
                        t.muted,
                    )
                    .pb(px(12.0)),
                ),
            false => louder.child(
                label(
                    match own {
                        true => "Spotify's player stops at 100%. The Loud setting below is the loudest it gets by itself; the equaliser shows how to go further.",
                        false => "Spotify's player stops at 100%. The equaliser shows how to go further.",
                    },
                    t.muted,
                )
                .pb(px(12.0)),
            ),
        };

        vec![
            self.quality_group(t, cx),
            louder,
                group("Loudness", t)
                    .when(own, |group| group.child(setting(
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
                    )))
                    .child(setting(
                        "Your files as loud as each other",
                        "Many music files say how loud they are. Those that are louder than usual are turned down.",
                        self.switch(
                            "even",
                            self.settings.habits.even,
                            |s, v| s.habits.even = v,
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
                div().when(own, |page| page.child(group("Output", t)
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
                    )))),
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

    fn playing_options(&self, t: Theme, cx: &Context<Self>) -> Vec<Div> {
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

    fn app_options(&self, t: Theme, cx: &Context<Self>) -> Vec<Div> {
        let habits = &self.settings.habits;
        vec![
            group("Start", t)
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
                )),
            group("Window", t)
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
            self.keepsake_group(t, cx),
        ]
    }

    fn about_options(&self, t: Theme, cx: &Context<Self>) -> Vec<Div> {
        let updates = self.renew_options(t, cx);
        let rest = vec![
            group("Kelpline", t)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(18.0))
                        .py(px(10.0))
                        .child(emblem(64.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    label(concat!("Version ", env!("CARGO_PKG_VERSION")), t.text)
                                        .font_weight(FontWeight::BOLD),
                                )
                                .child(label(
                                    "Music, names and covers come from Spotify. Kelpline is not made or approved by Spotify.",
                                    t.muted,
                                )),
                        ),
                )
                .child(
                    label(
                        "To remove Kelpline, use Apps in Windows' settings. Its settings and sign-in go with it.",
                        t.muted,
                    )
                    .pb(px(12.0)),
                ),
            group("What others made", t).child(
                label(
                    "Soloist, the player for lossless, is Spotify's. Equalizer APO, which changes the sound of Windows, is by Jonas Dahlinger and free under the GPL 2. Both are programs of their own, and are only here if you set them up.",
                    t.muted,
                )
                .pb(px(12.0)),
            ),
            group("Terms and privacy", t).child(self.terms(t, cx).mt(px(0.0)).pb(px(12.0))),
        ];
        updates.into_iter().chain(rest).collect()
    }

    /// What is known about the user's plan, in a word and in a sentence. Spotify
    /// doesn't tell apps, but its player only works with Premium.
    pub(super) fn plan(&self) -> (&'static str, &'static str) {
        if !self.is_borrowed() && (self.settings.linked || self.now.logged_in) {
            (
                "Spotify Premium",
                "The player for lossless only works with Premium, and it is linked to your account.",
            )
        } else {
            (
                "Connected to Spotify",
                "Spotify doesn't tell apps which plan you have. Its own page does.",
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
                        crate::outside::open(PLAN_URL, cx)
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
                            move |_, _, cx| crate::outside::open(&address, cx)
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

    fn music_options(&self, t: Theme, cx: &Context<Self>) -> Vec<Div> {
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
        // Its own player is only there for those who set up lossless.
        let has_player = self.settings.soloist.is_some();
        let own = has_player && self.who() == Who::Own;
        let missing = !has_player && self.who() == Who::Own;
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
                    "Your liked songs, playlists and history are kept on this PC. With Premium, those of your Spotify account can be here too."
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
                    .when(self.has_open(), |d| {
                        d.child(button(
                            "connect",
                            "Bring my playlists",
                            self.misses_account(),
                            t,
                            cx.listener(|this, _, _, cx| this.bring_playlists(cx)),
                        ))
                    }),
                t,
            )),
            self.music_group(t, cx),
            group("Player", t)
                .child(setting(
                    "Who plays",
                    match has_player {
                        true => "The player for lossless needs Premium. Spotify's small player and its app also play for Free accounts, with ads.",
                        false => "The small player is built into Kelpline. Spotify's app is a program of its own, which Kelpline then shows and controls.",
                    },
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(4.0))
                        .children(
                            [(Who::Small, "Small player"), (Who::App, "Spotify's app"), (Who::Own, "Lossless player")]
                                .into_iter()
                                .take(if has_player { 3 } else { 2 })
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
                                "Log in with Spotify",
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
                        Who::Own if missing => "Nothing plays yet",
                        Who::Own => "The player for lossless",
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
                                crate::outside::open(SPOTIFY_APP, cx)
                            }))
                        })
                        .when(missing && !self.fetching, |row| {
                            row.child(button(
                                "log-in",
                                "Log in with Spotify",
                                true,
                                t,
                                cx.listener(|this, _, _, cx| this.log_in(cx)),
                            ))
                        })
                        .when(own && !self.fetching, |row| {
                            row.child(button(
                                "fetch-again",
                                "Get it again",
                                false,
                                t,
                                cx.listener(|this, _, _, cx| this.fetch_player(cx)),
                            ))
                        }),
                    t,
                ))
                .when(own, |group| {
                    group
                        .child(
                            label(
                                "Spotify makes this player, which is called Soloist, and gives each version 90 days. Kelpline keeps it in its own folder and gets the newer one by itself.",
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
                                .child(button(
                                    "soloist-site",
                                    "About Soloist",
                                    false,
                                    t,
                                    |_, _, cx| crate::outside::open(SOLOIST_URL, cx),
                                )),
                        )
                }),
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

    /// A setting that has another name than the search knows would never stand out, and
    /// one that is missing there would never be found.
    #[test]
    fn the_search_knows_every_setting_by_its_name() {
        // The list itself is in this file as well, so its own part is left out.
        let own = include_str!("options.rs");
        let (before, after) = own.split_once("const FINDER").unwrap();
        let (_, after) = after.split_once("\n];").unwrap();
        let (after, _) = after.split_once("mod tests").unwrap();
        let others = [
            include_str!("looks.rs"),
            include_str!("quality.rs"),
            include_str!("renew.rs"),
            include_str!("keepsake.rs"),
        ];
        let others = others.concat();
        let pages = [&others, before, after].concat();
        for (name, ..) in FINDER {
            assert!(pages.contains(&format!("\"{name}")), "{name}");
        }
        // `setting(` is followed by the name in the same or the next line.
        let named = pages.split("setting(").skip(1).filter_map(|rest| {
            let rest = rest.trim_start().strip_prefix('"')?;
            rest.split_once('"').map(|(name, _)| name)
        });
        for name in named {
            assert!(FINDER.iter().any(|(known, ..)| *known == name), "{name}");
        }
    }

    #[test]
    fn a_setting_is_found_by_other_words_for_it() {
        let found = |typed: &str| -> Vec<&str> {
            let all = FINDER
                .iter()
                .filter(|(name, others, _)| fits(name, others, typed));
            all.map(|(name, ..)| *name).collect()
        };
        assert_eq!(found("vinyl"), ["Cover on the card"]);
        assert!(found("EQ").contains(&"Equaliser"));
        assert!(found("start menu") == ["Open Kelpline from"]);
        assert!(found("no such thing").is_empty());
    }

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
