//! The settings for how the app looks: whole themes to start from, and then every part
//! of them, by what it is about.

use gpui::{
    BoxShadow, Context, Div, FontWeight, Stateful, div, hsla, linear_color_stop, linear_gradient,
    prelude::*,
};

use super::{
    Shell,
    browse::tip,
    scene,
    view::{actions, button, icon_button, label},
    widgets::{Slider, group, pill, setting},
};
use crate::{
    assets::icon,
    palette::{Palette, Tones},
    settings::{
        Backdrop, Blend, Card, Colours, Font, Frames, Ink, Line, Look, Mode, Movement, Player,
        Rail, Rows, SavedLook, Shadow, Skin, Stand, Surface, Titles,
    },
    shape::{corner, font_of, px, surface_of},
    theme::Theme,
};

macro_rules! slider {
    ($name:ident, $id:literal, $field:ident, $from:literal to $to:literal by $step:literal, $late:literal, $show:expr) => {
        pub(super) static $name: Slider = Slider {
            id: $id,
            from: $from,
            to: $to,
            step: $step,
            which: 0,
            upright: false,
            on_release: $late,
            read: |s, _| f32::from(s.look.$field),
            write: |s, _, v| s.look.$field = v as u16,
            show: $show,
        };
    };
}

slider!(HUE, "hue", hue, 0.0 to 355.0 by 5.0, false, |v| format!("{v}°"));
slider!(SPREAD, "spread", spread, 0.0 to 90.0 by 5.0, false, |v| format!("{v}°"));
slider!(STRENGTH, "strength", strength, 0.0 to 160.0 by 5.0, false, |v| format!("{v}%"));
slider!(GLOW, "glow", glow, 0.0 to 100.0 by 5.0, false, |v| format!("{v}%"));
slider!(BLUR, "blur", blur, 0.0 to 150.0 by 5.0, false, |v| format!("{v}%"));
slider!(TINT, "tint", tint, 0.0 to 100.0 by 5.0, false, |v| format!("{v}%"));
slider!(CORNERS, "corners", corners, 0.0 to 150.0 by 10.0, false, |v| format!("{v}%"));
slider!(BORDER, "border", border, 0.0 to 40.0 by 5.0, false, |v| format!("{} px", v / 10.0));
slider!(GAP, "gap", gap, 0.0 to 28.0 by 1.0, true, |v| format!("{v} px"));
slider!(SIZE, "size", size, 80.0 to 140.0 by 5.0, true, |v| format!("{v}%"));

#[cfg(test)]
pub(super) const SLIDERS: [&Slider; 10] = [
    &HUE, &SPREAD, &STRENGTH, &GLOW, &BLUR, &TINT, &CORNERS, &BORDER, &GAP, &SIZE,
];

/// Accents to pick with one press, as degrees around the colour wheel.
const HUES: [u16; 10] = [0, 25, 45, 85, 130, 165, 195, 225, 270, 320];

const FONTS: [(&str, Font); 6] = [
    ("Sofia", Font::Sofia),
    ("Segoe", Font::Segoe),
    ("Bahnschrift", Font::Bahnschrift),
    ("Verdana", Font::Verdana),
    ("Georgia", Font::Georgia),
    ("Consolas", Font::Consolas),
];

pub(super) fn name_and_words(skin: Skin) -> (&'static str, &'static str) {
    match skin {
        Skin::Kelp => ("Kelp", "Frosted glass, song colours"),
        Skin::Drift => ("Drift", "Covers first, floating player"),
        Skin::Aurora => ("Aurora", "Wide and round, northern light"),
        Skin::Poster => ("Poster", "Bold blocks, heavy lines"),
        Skin::Paper => ("Paper", "Light, like a printed page"),
        Skin::Ledger => ("Ledger", "Dense lists, player on top"),
        Skin::Black => ("Black", "Pure black, no panels"),
        Skin::Terminal => ("Terminal", "Amber type on black"),
        Skin::Sunset => ("Sunset", "Orange melting into pink"),
        Skin::Ocean => ("Ocean", "Deep blue glass, compact lists"),
        Skin::Nebula => ("Nebula", "Violet clouds, floating player"),
        Skin::Vapor => ("Vapor", "Pink and blue, neon lines"),
        Skin::Ember => ("Ember", "Glowing red, player on top"),
        Skin::Midnight => ("Midnight", "Quiet navy, covers only"),
        Skin::Arcade => ("Arcade", "Bright blocks, pixel shadows"),
        Skin::Mono => ("Mono", "Only greys, nothing moves"),
        Skin::Meadow => ("Meadow", "Light and green, very round"),
        Skin::Sakura => ("Sakura", "Light pink, big and soft"),
        Skin::Halo => ("Halo", "Aurora in the song's colours"),
        Skin::Prism => ("Prism", "Every colour, led by the song"),
        Skin::Duet => ("Duet", "Two opposite colours"),
        Skin::Velvet => ("Velvet", "One deep colour, soft and calm"),
        Skin::Neon => ("Neon", "Bright lines on black"),
        Skin::Cassette => ("Cassette", "One colour, chunky and retro"),
        Skin::Bloom => ("Bloom", "Light, in the song's colours"),
        Skin::Turntable => ("Turntable", "A record turns behind the cover"),
        Skin::Mixtape => ("Mixtape", "A tape that winds with the song"),
        Skin::Snapshot => ("Snapshot", "Covers framed like photos"),
        Skin::Outrun => ("Outrun", "A neon sun over a moving grid"),
        Skin::Observatory => ("Observatory", "Stars, a record, no panels"),
        Skin::Sunburst => ("Sunburst", "Turning rays, wide gaps"),
        Skin::Tide => ("Tide", "Waves behind clear glass"),
        Skin::Halftone => ("Halftone", "Comic dots and thick lines"),
    }
}

/// The parts of the look. Each can be put back by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Colour,
    Backdrop,
    Shapes,
    Text,
    Motion,
    Layout,
    Player,
    Lists,
}

impl Part {
    #[cfg(test)]
    pub const ALL: [Part; 8] = [
        Part::Colour,
        Part::Backdrop,
        Part::Shapes,
        Part::Text,
        Part::Motion,
        Part::Layout,
        Part::Player,
        Part::Lists,
    ];

    fn name(self) -> &'static str {
        match self {
            Part::Colour => "Colour",
            Part::Backdrop => "Background",
            Part::Shapes => "Panels",
            Part::Text => "Text",
            Part::Motion => "Motion",
            Part::Layout => "Window",
            Part::Player => "Player",
            Part::Lists => "Lists of songs",
        }
    }

    /// Copies this part's settings from another look.
    fn copy(self, from: &Look, to: &mut Look) {
        macro_rules! take {
            ($($field:ident)*) => {{ $(to.$field = from.$field;)* }};
        }
        match self {
            Part::Layout => take!(rail card big_card stand up_next gap),
            Part::Player => take!(player line),
            Part::Lists => take!(rows row_covers row_lines album_column added_column),
            Part::Shapes => take!(surface blur tint corners border shadow),
            Part::Text => take!(font title_font titles ink),
            Part::Colour => take!(mode colours blend hue spread strength),
            Part::Backdrop => take!(backdrop glow),
            Part::Motion => take!(movement frames always_drift),
        }
    }

    /// Whether the user changed anything in it since choosing the theme.
    fn is_changed(self, look: &Look) -> bool {
        let mut fresh = look.clone();
        fresh.wear(look.skin);
        let mut same = look.clone();
        self.copy(&fresh, &mut same);
        same != *look
    }
}

impl Shell {
    /// One part of the look, with a way back once something in it was changed.
    fn part(&self, part: Part, t: Theme, cx: &Context<Self>) -> Div {
        let body = match part {
            Part::Layout => self.layout_part(t, cx),
            Part::Player => self.player_part(t, cx),
            Part::Lists => self.lists_part(t, cx),
            Part::Shapes => self.shapes_part(t, cx),
            Part::Text => self.text_part(t, cx),
            Part::Colour => self.colour_part(t, cx),
            Part::Backdrop => self.backdrop_part(t, cx),
            Part::Motion => self.motion_part(t, cx),
        };
        let changed = part.is_changed(&self.settings.look);
        group(part.name(), t).child(body).when(changed, |g| {
            g.child(actions().pt(px(2.0)).pb(px(12.0)).child(button(
                ("reset-part", part as usize),
                "Undo changes here",
                false,
                t,
                cx.listener(move |this, _, _, cx| {
                    let look = &mut this.settings.look;
                    let mut fresh = look.clone();
                    fresh.wear(look.skin);
                    part.copy(&fresh, look);
                    this.settings_changed(cx);
                }),
            )))
        })
    }

    /// Colours, what panels and the background are made of, text and motion.
    pub(super) fn style_options(&self, t: Theme, cx: &Context<Self>) -> Vec<Div> {
        [
            Part::Colour,
            Part::Backdrop,
            Part::Shapes,
            Part::Text,
            Part::Motion,
        ]
        .map(|part| self.part(part, t, cx))
        .into()
    }

    /// Where everything is.
    pub(super) fn layout_options(&self, t: Theme, cx: &Context<Self>) -> Vec<Div> {
        [Part::Layout, Part::Player, Part::Lists]
            .map(|part| self.part(part, t, cx))
            .into()
    }

    pub(super) fn theme_options(&self, wide: f32, t: Theme, cx: &Context<Self>) -> Vec<Div> {
        let look = &self.settings.look;
        // What is left inside the frame of a group.
        let wide = wide - 2.0 * super::widgets::INSET;
        let columns = (wide / 190.0).floor().max(2.0);
        let width = wide / columns - 12.0;
        let tile_of = |skin: Skin| {
            let (name, words) = name_and_words(skin);
            let chosen = look.skin == skin;
            tile(
                ("skin", skin as usize),
                &Look::of(skin),
                &self.tones,
                chosen,
                width,
                t,
            )
            .child(tile_name(name, words, t))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings.look.wear(skin);
                this.settings_changed(cx);
            }))
        };
        let family = |of: fn(&Look) -> bool| {
            let skins = Skin::ALL.into_iter().filter(move |s| of(&Look::of(*s)));
            div()
                .flex()
                .flex_wrap()
                .gap(px(12.0))
                .pt(px(8.0))
                .pb(px(14.0))
                .children(skins.map(&tile_of))
        };
        let undo = look.is_changed().then(|| {
            let (name, _) = name_and_words(look.skin);
            group("Your changes", t).child(setting(
                format!("You changed {name}"),
                "This puts everything back the way the theme had it. Save it first under Your looks to keep it.",
                button(
                    "undo-look",
                    "Undo all changes",
                    false,
                    t,
                    cx.listener(|this, _, _, cx| {
                        let skin = this.settings.look.skin;
                        this.settings.look.wear(skin);
                        this.settings_changed(cx);
                    }),
                ),
                t,
            ))
        });
        let themes = [
            group("Built differently", t)
                .child(label(
                    "Records, tapes, stars and other shapes, with a layout of their own.",
                    t.muted,
                ))
                .child(family(Look::is_built_differently)),
            group("In the colours of the song", t).child(family(|l| {
                !l.is_built_differently() && l.mode == Mode::Dark && l.colours == Colours::Song
            })),
            group("With colours of their own", t).child(family(|l| {
                !l.is_built_differently() && l.mode == Mode::Dark && l.colours == Colours::Own
            })),
            group("Light", t).child(family(|l| {
                !l.is_built_differently() && l.mode == Mode::Light
            })),
        ];
        let saved = self.saved_options(width, t, cx);
        undo.into_iter().chain(themes).chain([saved]).collect()
    }

    /// The accent: the song's, or one of a few to pick with one press.
    fn hues(&self, t: Theme, cx: &Context<Self>) -> Div {
        let look = &self.settings.look;
        let own = (look.colours == Colours::Own).then_some(look.hue);
        let song = pill("hue-song", "The song", own.is_none(), t).on_click(cx.listener(
            |this, _, _, cx| {
                this.settings.look.colours = Colours::Song;
                this.settings_changed(cx);
            },
        ));
        let hues = HUES.map(|hue| {
            let chosen = own == Some(hue);
            div()
                .id(("accent", hue as usize))
                .tab_index(0)
                .size(px(32.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_2()
                .border_color(if chosen { t.text } else { t.text.opacity(0.0) })
                .cursor_pointer()
                .hover(|s| s.border_color(t.muted))
                .focus_visible(|s| s.border_color(t.ring))
                .tooltip(tip(format!("Hue {hue}°"), t))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let look = &mut this.settings.look;
                    (look.colours, look.hue) = (Colours::Own, hue);
                    this.settings_changed(cx);
                }))
                .child(div().size(px(22.0)).rounded_full().bg(hsla(
                    f32::from(hue) / 360.0,
                    0.62,
                    0.58,
                    1.0,
                )))
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.0))
            .child(song)
            .children(hues)
    }

    fn layout_part(&self, t: Theme, cx: &Context<Self>) -> Div {
        let look = &self.settings.look;
        div()
            .child(setting(
                "Library",
                "Covers alone leave more room for the page.",
                self.choice(
                    "rail",
                    &[("Names", Rail::Names), ("Covers", Rail::Covers)],
                    look.rail,
                    |s, v| s.look.rail = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Now playing card",
                "It also closes by itself in a narrow window.",
                self.choice(
                    "card",
                    &[
                        ("Left", Card::Left),
                        ("Right", Card::Right),
                        ("Hidden", Card::Hidden),
                    ],
                    look.card,
                    |s, v| s.look.card = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Size of the card",
                "Wide has a larger cover, in a window with room for it.",
                self.choice(
                    "big-card",
                    &[("Normal", false), ("Wide", true)],
                    look.big_card,
                    |s, v| s.look.big_card = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Cover on the card",
                "The record turns and the tape winds while music plays.",
                self.choice(
                    "stand",
                    &[
                        ("Plain", Stand::Plain),
                        ("Record", Stand::Record),
                        ("Photo", Stand::Frame),
                        ("Tape", Stand::Tape),
                    ],
                    look.stand,
                    |s, v| s.look.stand = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Show what plays next on the card",
                "",
                self.switch("up-next", look.up_next, |s, v| s.look.up_next = v, t, cx),
                t,
            ))
            .child(setting(
                "Space between panels",
                "",
                self.slider_row(&GAP, t, cx),
                t,
            ))
    }

    fn player_part(&self, t: Theme, cx: &Context<Self>) -> Div {
        let look = &self.settings.look;
        div()
            .child(setting(
                "Place",
                "Floating sits inside the page, which leaves the full height to the rest.",
                self.choice(
                    "player-place",
                    &[
                        ("Bottom", Player::Docked),
                        ("Floating", Player::Floating),
                        ("Top", Player::Top),
                    ],
                    look.player,
                    |s, v| s.look.player = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Line of the song",
                "The wave is different for each song. It is made up, not measured.",
                self.choice(
                    "line-style",
                    &[
                        ("Bar", Line::Bar),
                        ("Wave", Line::Wave),
                        ("Blocks", Line::Blocks),
                        ("Thin", Line::Thin),
                    ],
                    look.line,
                    |s, v| s.look.line = v,
                    t,
                    cx,
                ),
                t,
            ))
    }

    fn lists_part(&self, t: Theme, cx: &Context<Self>) -> Div {
        let look = &self.settings.look;
        div()
            .child(setting(
                "Height of rows",
                "Slim rows have one line, so twice as many fit.",
                self.choice(
                    "rows",
                    &[
                        ("Slim", Rows::Slim),
                        ("Compact", Rows::Compact),
                        ("Normal", Rows::Normal),
                        ("Roomy", Rows::Roomy),
                    ],
                    look.rows,
                    |s, v| s.look.rows = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Covers",
                "",
                self.switch(
                    "row-covers",
                    look.row_covers,
                    |s, v| s.look.row_covers = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Lines between songs",
                "",
                self.switch(
                    "row-lines",
                    look.row_lines,
                    |s, v| s.look.row_lines = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Album",
                "",
                self.switch(
                    "album-column",
                    look.album_column,
                    |s, v| s.look.album_column = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Day it was added",
                "In a wide enough window.",
                self.switch(
                    "added-column",
                    look.added_column,
                    |s, v| s.look.added_column = v,
                    t,
                    cx,
                ),
                t,
            ))
    }

    fn shapes_part(&self, t: Theme, cx: &Context<Self>) -> Div {
        let look = &self.settings.look;
        let glass = look.surface == Surface::Glass;
        div()
            .child(setting(
                "Panels",
                "",
                self.choice(
                    "surface",
                    &[
                        ("Glass", Surface::Glass),
                        ("Solid", Surface::Solid),
                        ("None", Surface::Bare),
                    ],
                    look.surface,
                    |s, v| {
                        s.look.surface = v;
                        // Glass needs some blur to be glass.
                        if v == Surface::Glass && s.look.blur == 0 {
                            s.look.blur = 100;
                        }
                    },
                    t,
                    cx,
                ),
                t,
            ))
            .when(glass, |part| {
                part.child(setting(
                    "Blur",
                    "Less is easier on the graphics card.",
                    self.slider_row(&BLUR, t, cx),
                    t,
                ))
            })
            .when(look.surface != Surface::Bare, |part| {
                part.child(setting(
                    "How much the panels cover",
                    "",
                    self.slider_row(&TINT, t, cx),
                    t,
                ))
            })
            .child(setting(
                "Round corners",
                "Covers keep the corners Spotify asks for.",
                self.slider_row(&CORNERS, t, cx),
                t,
            ))
            .child(setting(
                "Line around panels",
                "",
                self.slider_row(&BORDER, t, cx),
                t,
            ))
            .child(setting(
                "Shadow",
                "",
                self.choice(
                    "shadow",
                    &[
                        ("Soft", Shadow::Soft),
                        ("Hard", Shadow::Hard),
                        ("None", Shadow::None),
                    ],
                    look.shadow,
                    |s, v| s.look.shadow = v,
                    t,
                    cx,
                ),
                t,
            ))
    }

    fn text_part(&self, t: Theme, cx: &Context<Self>) -> Div {
        let look = &self.settings.look;
        div()
            .child(setting(
                "Size of everything",
                "",
                self.slider_row(&SIZE, t, cx),
                t,
            ))
            .child(setting(
                "Font",
                "",
                self.choice("font", &FONTS, look.font, |s, v| s.look.font = v, t, cx),
                t,
            ))
            .child(setting(
                "Font of titles",
                "",
                self.choice(
                    "title-font",
                    &FONTS,
                    look.title_font,
                    |s, v| s.look.title_font = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Titles",
                "",
                self.choice(
                    "titles",
                    &[
                        ("Small", Titles::Small),
                        ("Normal", Titles::Normal),
                        ("Large", Titles::Large),
                    ],
                    look.titles,
                    |s, v| s.look.titles = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Colour of text",
                "",
                self.choice(
                    "ink",
                    &[("Neutral", Ink::Plain), ("Like the accent", Ink::Tinted)],
                    look.ink,
                    |s, v| s.look.ink = v,
                    t,
                    cx,
                ),
                t,
            ))
    }

    fn colour_part(&self, t: Theme, cx: &Context<Self>) -> Div {
        let look = &self.settings.look;
        div()
            .child(setting(
                "Accent",
                "From the cover of the song that plays, or one you like.",
                self.hues(t, cx),
                t,
            ))
            .child(setting(
                "Dark or light",
                "",
                self.choice(
                    "mode",
                    &[("Dark", Mode::Dark), ("Light", Mode::Light)],
                    look.mode,
                    |s, v| s.look.mode = v,
                    t,
                    cx,
                ),
                t,
            ))
            .when(look.colours == Colours::Own, |part| {
                part.child(setting("Exact colour", "", self.slider_row(&HUE, t, cx), t))
                    .child(setting(
                        "Gradient",
                        "How far apart the colours of the light are.",
                        self.slider_row(&SPREAD, t, cx),
                        t,
                    ))
            })
            .when(look.colours == Colours::Song, |part| {
                part.child(setting(
                    "Colours of the song",
                    "All that are on the cover, or its strongest one with others that suit it.",
                    self.choice(
                        "blend",
                        &[
                            ("The cover's", Blend::Cover),
                            ("Only one", Blend::Single),
                            ("Opposites", Blend::Contrast),
                            ("All around", Blend::Prism),
                        ],
                        look.blend,
                        |s, v| s.look.blend = v,
                        t,
                        cx,
                    ),
                    t,
                ))
            })
            .child(setting(
                "Strength",
                "From grey to vivid.",
                self.slider_row(&STRENGTH, t, cx),
                t,
            ))
    }

    fn backdrop_part(&self, t: Theme, cx: &Context<Self>) -> Div {
        let look = &self.settings.look;
        let solid = look.backdrop != Backdrop::Light && look.surface == Surface::Solid;
        let about = match solid {
            true => "Solid panels cover most of it. Glass or no panels show more.",
            false => "It moves while music plays, unless animations are calm or off.",
        };
        div()
            .child(setting(
                "Behind everything",
                about,
                self.choice(
                    "backdrop",
                    &[
                        ("Light", Backdrop::Light),
                        ("Stars", Backdrop::Stars),
                        ("Horizon", Backdrop::Horizon),
                        ("Rays", Backdrop::Rays),
                        ("Waves", Backdrop::Waves),
                        ("Dots", Backdrop::Dots),
                    ],
                    look.backdrop,
                    |s, v| s.look.backdrop = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Glow",
                "How bright it is. Text stays readable at any setting.",
                self.slider_row(&GLOW, t, cx),
                t,
            ))
    }

    fn motion_part(&self, t: Theme, cx: &Context<Self>) -> Div {
        let look = &self.settings.look;
        div()
            .child(setting(
                "Animations",
                "Calm stops the drifting light but keeps fades and gliding.",
                self.choice(
                    "movement",
                    &[
                        ("Full", Movement::Full),
                        ("Calm", Movement::Calm),
                        ("Off", Movement::Off),
                    ],
                    look.movement,
                    |s, v| s.look.movement = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Frames a second for the light",
                "Fewer use less of your graphics card. Scrolling always uses all your screen has.",
                self.choice(
                    "frames",
                    &[
                        ("60", Frames::UpTo60),
                        ("120", Frames::UpTo120),
                        ("Every one", Frames::Screen),
                    ],
                    look.frames,
                    |s, v| s.look.frames = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Keep the light moving without music",
                "Only while Kelpline is the window in front.",
                self.switch(
                    "always-drift",
                    look.always_drift,
                    |s, v| s.look.always_drift = v,
                    t,
                    cx,
                ),
                t,
            ))
    }

    fn saved_options(&self, width: f32, t: Theme, cx: &Context<Self>) -> Div {
        let saved = self.settings.saved_looks.iter().enumerate();
        let tiles = saved.map(|(i, kept)| {
            let look = kept.look.clone();
            let chosen = look == self.settings.look;
            let gone = icon_button(("drop-look", i), icon::close, "Delete this look", t)
                .size(px(28.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if i < this.settings.saved_looks.len() {
                        this.settings.saved_looks.remove(i);
                    }
                    this.settings_changed(cx);
                }));
            let (from, _) = name_and_words(look.skin);
            tile(("saved", i), &look, &self.tones, chosen, width, t)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(tile_name(&kept.name, &format!("From {from}"), t).flex_1())
                        .child(gone),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.look = look.clone();
                    this.settings_changed(cx);
                }))
        });
        let name = div()
            .w(px(240.0))
            .h(px(40.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .rounded(corner(14.0))
            .bg(t.well(0.25))
            .border_1()
            .border_color(t.rule)
            .text_size(px(15.0))
            .line_height(px(20.0))
            .child(self.name_box.clone());
        group("Your looks", t)
            .child(label(
                "Keep the look you have now, or share it as text. It holds nothing personal.",
                t.muted,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(12.0))
                    .pt(px(12.0))
                    .children(tiles),
            )
            .child(
                actions()
                    .pt(px(10.0))
                    .pb(px(12.0))
                    .items_center()
                    .child(name)
                    .child(button(
                        "save-look",
                        "Save this look",
                        true,
                        t,
                        cx.listener(|this, _, _, cx| this.save_look(cx)),
                    ))
                    .child(button(
                        "copy-look",
                        "Copy as text",
                        false,
                        t,
                        cx.listener(|this, _, _, cx| {
                            let text = this.settings.look.to_text();
                            crate::outside::copy(text, cx);
                            this.announce("Look copied.", cx);
                        }),
                    ))
                    .child(button(
                        "paste-look",
                        "Paste a look",
                        false,
                        t,
                        cx.listener(|this, _, _, cx| this.paste_look(cx)),
                    )),
            )
    }

    fn save_look(&mut self, cx: &mut Context<Self>) {
        let name = self.name_box.read(cx).text().trim().to_owned();
        let looks = &mut self.settings.saved_looks;
        let name = match name.is_empty() {
            true => format!("My look {}", looks.len() + 1),
            false => name,
        };
        let look = self.settings.look.clone();
        // Saving under the same name again replaces it.
        match looks.iter_mut().find(|l| l.name == name) {
            Some(old) => old.look = look,
            None => looks.push(SavedLook { name, look }),
        }
        self.name_box.update(cx, |input, cx| input.set_text("", cx));
        self.settings_changed(cx);
    }

    fn paste_look(&mut self, cx: &mut Context<Self>) {
        let text = crate::outside::copied(cx);
        match text.as_deref().and_then(Look::from_text) {
            Some(look) => {
                self.settings.look = look;
                self.settings_changed(cx);
            }
            None => self.announce("Copy a Kelpline look first, then press this again.", cx),
        }
    }
}

pub(super) fn tile_name(name: &str, words: &str, t: Theme) -> Div {
    div()
        .mt(px(6.0))
        .px(px(4.0))
        .min_w_0()
        .child(
            label(name.to_owned(), t.text)
                .truncate()
                .font_weight(FontWeight::BOLD),
        )
        .child(
            label(words.to_owned(), t.muted)
                .truncate()
                .text_size(px(14.0)),
        )
}

/// A look as a small picture of the app wearing it.
pub(super) fn tile(
    id: impl Into<gpui::ElementId>,
    look: &Look,
    song: &Tones,
    chosen: bool,
    width: f32,
    t: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .tab_index(0)
        .w(px(width))
        .p(px(5.0))
        .rounded(corner(14.0))
        .border_2()
        .border_color(if chosen {
            t.signal
        } else {
            t.rule.opacity(0.0)
        })
        .cursor_pointer()
        .hover(|s| s.bg(t.raised))
        .focus_visible(|s| s.border_color(t.ring))
        .child(picture(look, song.palette(look), width - 14.0))
}

/// The cover of the card in a small picture, the way the look shows it.
fn small_stand(stand: Stand, wide: f32, t: Theme) -> Div {
    let cover = |side: f32| {
        div()
            .size(px(side))
            .flex_none()
            .rounded(px(2.0))
            .bg(t.signal.opacity(0.75))
    };
    let dark = hsla(t.signal.h, 0.12, 0.07, 1.0);
    match stand {
        Stand::Plain => cover(wide),
        Stand::Record => {
            let side = wide * 0.8;
            div()
                .relative()
                .h(px(side))
                .child(
                    div()
                        .absolute()
                        .right(px(0.0))
                        .size(px(side * 0.95))
                        .top(px(side * 0.025))
                        .rounded_full()
                        .border_1()
                        .border_color(gpui::white().opacity(0.25))
                        .bg(dark),
                )
                .child(cover(side).bg(t.signal).absolute())
        }
        Stand::Frame => div()
            .p(px(3.0))
            .pb(px(8.0))
            .rounded(px(1.0))
            .bg(hsla(0.11, 0.3, 0.96, 1.0))
            .child(cover(wide - 6.0)),
        Stand::Tape => {
            let reel = || div().size(px(5.0)).rounded_full().bg(gpui::white());
            div().child(cover(wide)).child(
                div()
                    .mt(px(4.0))
                    .h(px(13.0))
                    .w(px(wide))
                    .rounded(px(2.0))
                    .bg(dark)
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(wide * 0.22))
                    .child(reel())
                    .child(reel()),
            )
        }
    }
}

/// The song's line in a small picture.
fn small_line(line: Line, width: f32, t: Theme) -> Div {
    let played = width * 0.18;
    let row = div().flex_1().flex().items_center().overflow_hidden();
    let (wide, apart, bars) = match line {
        Line::Bar | Line::Thin => {
            let tall = if line == Line::Bar { 2.0 } else { 1.0 };
            let done = div().h_full().w(px(played)).bg(t.flow(90.0));
            return row.child(
                div()
                    .h(px(tall))
                    .w_full()
                    .rounded_full()
                    .bg(t.wash(0.25))
                    .child(done),
            );
        }
        Line::Wave => (1.5, 1.5, 120),
        Line::Blocks => (5.0, 1.5, 60),
    };
    let heights: Vec<f32> = match line {
        Line::Wave => scene::outline("a small one", bars).collect(),
        _ => vec![0.45; bars],
    };
    row.gap(px(apart))
        .children(heights.into_iter().enumerate().map(|(i, tall)| {
            let on = i as f32 * (wide + apart) < played;
            div()
                .w(px(wide))
                .h(px((tall * 9.0).max(1.5)))
                .flex_none()
                .bg(if on { t.signal } else { t.wash(0.25) })
        }))
}

/// The app's own layout, drawn small.
pub(super) fn picture(look: &Look, p: Palette, width: f32) -> Div {
    let t = Theme::from(p);
    let height = if width > 300.0 { width * 0.58 } else { 118.0 };
    let gap = 2.0 + f32::from(look.gap) / 6.0;
    let line = f32::from(look.border) / 10.0;
    let round = f32::from(look.corners) / 100.0 * 7.0;
    let sheet = || {
        let mut shadows = Vec::new();
        if look.shadow == Shadow::Hard {
            shadows.push(BoxShadow::new(px(2.0), px(2.0), t.signal));
        }
        div()
            .rounded(px(round))
            .overflow_hidden()
            .border(px((line * 0.6).min(1.6)))
            .border_color(if line > 1.5 { t.text } else { t.wash(0.16) })
            .shadow(shadows)
            .map(|s| match surface_of(look) {
                Surface::Glass => s.bg(t.wash(0.09)),
                Surface::Solid => s.bg(t.sheet),
                Surface::Bare => s,
            })
    };
    let bar = |width: f32, height: f32, color| {
        div()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .rounded(px(height / 2.0))
            .bg(color)
    };
    let names = look.rail == Rail::Names;
    let card_wide = width * if look.big_card { 0.27 } else { 0.21 };
    let library = sheet()
        .w(px(if names { width * 0.21 } else { 14.0 }))
        .h_full()
        .flex_none()
        .p(px(4.0))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .children((0..7).map(|i| {
            if names {
                bar(
                    width * 0.13,
                    3.0,
                    if i == 0 {
                        t.signal
                    } else {
                        t.muted.opacity(0.6)
                    },
                )
            } else {
                div()
                    .size(px(6.0))
                    .flex_none()
                    .rounded(px(1.0))
                    .bg(t.muted.opacity(0.6))
            }
        }));
    let (tall, mark) = match look.rows {
        Rows::Slim => (6.0, 3.0),
        Rows::Compact => (9.0, 5.0),
        Rows::Normal => (11.0, 6.0),
        Rows::Roomy => (14.0, 9.0),
    };
    let rows = (0..12).map(|i| {
        div()
            .h(px(tall))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(3.0))
            .when(look.row_lines, |row| row.border_b_1().border_color(t.rule))
            .when(look.row_covers, |row| {
                row.child(
                    div()
                        .size(px(mark))
                        .flex_none()
                        .rounded(px(1.0))
                        .bg(t.muted),
                )
            })
            .child(bar(
                width * [0.18, 0.13, 0.21, 0.15][i % 4],
                2.5,
                t.text.opacity(0.8),
            ))
    });
    let floats = look.player == Player::Floating;
    let player = || {
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(5.0))
            .child(div().size(px(7.0)).rounded_full().flex_none().bg(t.signal))
            .child(small_line(look.line, width, t))
    };
    let size = match look.titles {
        Titles::Small => 11.0,
        Titles::Normal => 15.0,
        Titles::Large => 21.0,
    };
    let page = sheet()
        .relative()
        .flex_1()
        .h_full()
        .px(px(6.0))
        .py(px(3.0))
        .child(
            div()
                .font_family(font_of(look.title_font))
                .text_size(px(size))
                .line_height(px(size * 1.2))
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(t.text)
                .mb(px(2.0))
                .child("Music"),
        )
        .children(rows)
        .when(floats, |page| {
            page.child(
                player()
                    .absolute()
                    .bottom(px(4.0))
                    .left(px(4.0))
                    .right(px(4.0))
                    .h(px(15.0))
                    .rounded(px(round))
                    .bg(t.sheet),
            )
        });
    let card = (look.card != Card::Hidden).then(|| {
        sheet()
            .w(px(card_wide))
            .h_full()
            .flex_none()
            .p(px(4.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(small_stand(look.stand, card_wide - 10.0, t))
            .child(bar(width * 0.14, 3.0, t.text))
            .child(bar(width * 0.1, 3.0, t.muted.opacity(0.7)))
    });
    let (left, right) = match look.card {
        Card::Left => (card, None),
        _ => (None, card),
    };
    let strip = sheet()
        .h(px(11.0))
        .flex_none()
        .flex()
        .items_center()
        .px(px(4.0))
        .child(bar(width * 0.35, 4.0, t.well(0.5)));
    let dock = || sheet().h(px(16.0)).flex_none().child(player().size_full());
    let middle = div()
        .flex_1()
        .min_h_0()
        .flex()
        .gap(px(gap))
        .child(library)
        .children(left)
        .child(page)
        .children(right);
    div()
        .relative()
        .h(px(height))
        .overflow_hidden()
        .rounded(px(8.0))
        .bg(p.ground)
        .child(div().absolute().size_full().bg(linear_gradient(
            115.0,
            linear_color_stop(p.lights[0].opacity(0.85), 0.0),
            linear_color_stop(p.lights[2].opacity(0.7), 1.0),
        )))
        .children(scene::backdrop(look.backdrop, p, 0.0))
        .child(
            div()
                .absolute()
                .size_full()
                .p(px(gap))
                .flex()
                .flex_col()
                .gap(px(gap))
                .child(strip)
                .when(look.player == Player::Top, |d| d.child(dock()))
                .child(middle)
                .when(look.player == Player::Docked, |d| d.child(dock())),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A setting that belongs to no part could never be marked or undone.
    #[test]
    fn the_parts_together_cover_the_whole_look() {
        let mut look = Look::of(Skin::Kelp);
        for part in Part::ALL {
            assert!(!part.is_changed(&look), "{part:?}");
        }
        let other = Look::of(Skin::Terminal);
        for part in Part::ALL {
            part.copy(&other, &mut look);
        }
        // The skin itself is what the parts are compared with.
        assert_eq!(
            Look {
                skin: Skin::Terminal,
                ..look
            },
            other
        );
    }

    #[test]
    fn a_change_is_marked_only_where_it_was_made() {
        let look = Look {
            corners: 10,
            ..Look::default()
        };
        let changed: Vec<Part> = Part::ALL
            .into_iter()
            .filter(|part| part.is_changed(&look))
            .collect();
        assert_eq!(changed, [Part::Shapes]);
    }
}
