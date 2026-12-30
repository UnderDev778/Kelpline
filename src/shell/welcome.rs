//! What someone sees who opens Kelpline for the first time: a hello, how it should
//! look, and where their music is. Every choice shows at once in the whole window.

use std::path::PathBuf;

use gpui::{AnyElement, Context, Div, FontWeight, SharedString, div, prelude::*};
use kelp_embed::Errand;
use kelp_windows::official;

use super::{
    Account, Link, SPOTIFY_APP, Shell,
    auto::usual_folders,
    looks::{SIZE, name_and_words, picture, tile, tile_name},
    view::{actions, all_files, appear, button, emblem, glyph, heading, label, panel, title},
    widgets::pill,
};
use crate::{
    assets::icon,
    palette::Tones,
    settings::{Card, Look, Mode, Player, Rail, Rows, Skin},
    shape::{corner, px},
    theme::Theme,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Step {
    #[default]
    Hello,
    Look,
    Layout,
    Music,
    /// Kelpline does it all by itself. See auto.rs.
    Auto,
}

const STEPS: [Step; 4] = [Step::Hello, Step::Look, Step::Layout, Step::Music];

/// How bright the window is, which is the first thing people care about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shade {
    Dark,
    Night,
    Light,
}

impl Shade {
    const ALL: [(Shade, &'static str); 3] = [
        (Shade::Dark, "Dark"),
        (Shade::Night, "Night"),
        (Shade::Light, "Light"),
    ];

    fn of(look: &Look) -> Self {
        match (look.mode, look.glow) {
            (Mode::Light, _) => Self::Light,
            (Mode::Dark, 0..=12) => Self::Night,
            _ => Self::Dark,
        }
    }

    /// A few themes to begin with. The settings have all of them.
    fn skins(self) -> &'static [Skin] {
        match self {
            Self::Dark => &[
                Skin::Kelp,
                Skin::Halo,
                Skin::Prism,
                Skin::Drift,
                Skin::Aurora,
                Skin::Velvet,
                Skin::Ocean,
                Skin::Midnight,
            ],
            Self::Night => &[Skin::Black, Skin::Neon, Skin::Terminal],
            Self::Light => &[Skin::Bloom, Skin::Paper, Skin::Meadow, Skin::Sakura],
        }
    }
}

/// Windows' own folder for music, if there may be some in it.
fn usual_folder() -> Option<PathBuf> {
    let folder = usual_folders().into_iter().next()?;
    kelp_files::is_worth_a_look(&folder).then_some(folder)
}

impl Shell {
    /// Whether the welcome wasn't seen to its end. What is set up by then doesn't count:
    /// "Set it all up for me" saves folders and a player before its last button.
    pub(super) fn is_new(&self) -> bool {
        !self.settings.welcomed
    }

    pub(super) fn welcome(&mut self, cx: &mut Context<Self>) {
        self.welcome = Some(Step::Hello);
        if self.now.item().is_none() {
            // Themes in the colours of a song need some to show.
            self.paint_with(Tones::sample());
        }
        cx.notify();
    }

    pub(super) fn end_welcome(&mut self, cx: &mut Context<Self>) {
        // Kelpline has done this already if it set itself up.
        let first = self.welcome.is_some() && !self.settings.welcomed;
        if first && !self.installed && self.spots.any() {
            self.install(cx);
        }
        self.welcome = None;
        self.settings.welcomed = true;
        self.painted = Some(String::new());
        self.take_colours(cx);
        self.save_settings();
        cx.notify();
    }

    pub(super) fn welcome_view(&self, step: Step, t: Theme, cx: &Context<Self>) -> AnyElement {
        let body = match step {
            Step::Hello => self.hello(t, cx),
            Step::Look => self.first_look(t, cx),
            Step::Layout => self.first_layout(t, cx),
            Step::Music => self.sources(t, cx),
            Step::Auto => match &self.auto {
                Some(auto) => self.auto_page(auto, t, cx),
                None => self.sources(t, cx),
            },
        };
        let at = STEPS.iter().position(|s| *s == step).unwrap_or(0);
        let dots = STEPS.iter().enumerate().map(|(i, _)| {
            div()
                .h(px(8.0))
                .w(px(if i == at { 26.0 } else { 8.0 }))
                .rounded_full()
                .bg(if i == at { t.signal } else { t.wash(0.22) })
        });
        let go = |to: usize| {
            cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                this.welcome = Some(STEPS[to]);
                cx.notify();
            })
        };
        let last = at + 1 == STEPS.len();
        let foot = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .pt(px(18.0))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap(px(7.0))
                    .children(dots),
            )
            .when(at > 0, |foot| {
                foot.child(button("welcome-back", "Back", false, t, go(at - 1)))
            })
            .map(|foot| match last {
                true => foot.child(button(
                    "welcome-later",
                    // Whoever looks at it again has music already.
                    match self.is_blank() {
                        true => "Decide later",
                        false => "Done",
                    },
                    false,
                    t,
                    cx.listener(|this, _, _, cx| this.end_welcome(cx)),
                )),
                false => foot.child(button("welcome-next", "Next", at > 0, t, go(at + 1))),
            });
        panel(t)
            .size_full()
            .flex()
            .justify_center()
            .p(px(28.0))
            .child(
                div()
                    .w_full()
                    .max_w(px(1000.0))
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("welcome")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(appear(body, format!("welcome {at}"))),
                    )
                    .when(step != Step::Auto, |page| page.child(foot)),
            )
            .into_any_element()
    }

    fn hello(&self, t: Theme, cx: &Context<Self>) -> Div {
        div()
            .h(px(440.0))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(14.0))
            .child(emblem(120.0))
            .child(title("Welcome to Kelpline").mt(px(12.0)))
            .child(
                div()
                    .max_w(px(560.0))
                    .text_size(px(19.0))
                    .line_height(px(28.0))
                    .text_color(t.muted)
                    .child("A small, fast music player that looks the way you want. Let it set itself up, or choose everything yourself with Next."),
            )
            .child(
                div().flex().mt(px(14.0)).child(button(
                    "set-up-for-me",
                    "Set it all up for me",
                    true,
                    t,
                    cx.listener(|this, _, _, cx| this.set_up_for_me(cx)),
                )),
            )
            .child(
                div()
                    .mt(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .child(label("Open it later from", t.muted))
                    .child(self.spot_pills(false, t, cx)),
            )
    }

    fn first_look(&self, t: Theme, cx: &Context<Self>) -> Div {
        let look = &self.settings.look;
        let shade = Shade::of(look);
        let shades = Shade::ALL.map(|(other, name)| {
            pill(("shade", other as usize), name, other == shade, t).on_click(cx.listener(
                move |this, _, _, cx| {
                    if Shade::of(&this.settings.look) != other {
                        this.settings.look.wear(other.skins()[0]);
                        this.settings_changed(cx);
                    }
                },
            ))
        });
        let tiles = shade.skins().iter().map(|skin| {
            let (skin, (name, words)) = (*skin, name_and_words(*skin));
            let id = ("welcome-skin", skin as usize);
            tile(
                id,
                &Look::of(skin),
                &self.tones,
                look.skin == skin,
                226.0,
                t,
            )
            .child(tile_name(name, words, t))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings.look.wear(skin);
                this.settings_changed(cx);
            }))
        });
        div()
            .child(title("Pick a look"))
            .child(label(
                "Press one and the whole window changes. Most take their colours from the song that plays.",
                t.muted,
            ))
            .child(
                div()
                    .flex()
                    .my(px(18.0))
                    .child(
                        div()
                            .flex()
                            .gap(px(4.0))
                            .p(px(4.0))
                            .rounded(corner(18.0))
                            .bg(t.well(0.25))
                            .children(shades),
                    ),
            )
            .child(div().flex().flex_wrap().gap(px(12.0)).children(tiles))
    }

    fn first_layout(&self, t: Theme, cx: &Context<Self>) -> Div {
        let look = &self.settings.look;
        let part = |name: &'static str, control: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(label(name, t.text).font_weight(FontWeight::BOLD))
                .child(div().flex().child(control))
        };
        let rows = [
            ("Slim", Rows::Slim),
            ("Compact", Rows::Compact),
            ("Normal", Rows::Normal),
            ("Roomy", Rows::Roomy),
        ];
        let rails = [("With names", Rail::Names), ("Only covers", Rail::Covers)];
        let players = [
            ("Bottom", Player::Docked),
            ("Floating", Player::Floating),
            ("Top", Player::Top),
        ];
        let cards = [
            ("Right", Card::Right),
            ("Left", Card::Left),
            ("Hidden", Card::Hidden),
        ];
        let choices = div()
            .w(px(430.0))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(20.0))
            // It moves everything below it, so nothing should be above it.
            .child(part(
                "Size of everything",
                self.slider_row(&SIZE, t, cx).into_any_element(),
            ))
            .child(part(
                "Songs in lists",
                self.choice("rows", &rows, look.rows, |s, v| s.look.rows = v, t, cx)
                    .into_any_element(),
            ))
            .child(part(
                "Your playlists",
                self.choice("rail", &rails, look.rail, |s, v| s.look.rail = v, t, cx)
                    .into_any_element(),
            ))
            .child(part(
                "Play controls",
                self.choice(
                    "player",
                    &players,
                    look.player,
                    |s, v| s.look.player = v,
                    t,
                    cx,
                )
                .into_any_element(),
            ))
            .child(part(
                "The song that plays",
                self.choice("card", &cards, look.card, |s, v| s.look.card = v, t, cx)
                    .into_any_element(),
            ));
        // It doesn't grow with everything else, or it would no longer fit beside the choices.
        let wide = 480.0 * 100.0 / f32::from(look.size.max(100));
        div()
            .child(title("Make it yours"))
            .child(label("The small window shows what you get.", t.muted))
            .child(
                div()
                    .mt(px(22.0))
                    .flex()
                    .gap(px(44.0))
                    .child(choices)
                    .child(div().w(px(wide)).flex_none().child(picture(
                        look,
                        self.tones.palette(look),
                        wide,
                    ))),
            )
    }

    /// Where music can come from. Also the home page while nothing is connected.
    pub(super) fn sources(&self, t: Theme, cx: &Context<Self>) -> Div {
        let source = |path: &'static str,
                      name: &'static str,
                      badge: &'static str,
                      about: &'static str,
                      act: Vec<AnyElement>| {
            div()
                .p(px(18.0))
                .flex()
                .items_center()
                .gap(px(18.0))
                .rounded(corner(18.0))
                .bg(t.wash(0.07))
                .child(
                    div()
                        .size(px(52.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(corner(14.0))
                        .bg(t.signal.opacity(0.18))
                        .child(glyph(path, 28.0, t.signal)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(10.0))
                                .child(heading(name, t))
                                .child(
                                    div()
                                        .px(px(9.0))
                                        .rounded_full()
                                        .bg(t.wash(0.12))
                                        .text_size(px(13.0))
                                        .line_height(px(22.0))
                                        .child(badge),
                                ),
                        )
                        .child(label(about, t.muted)),
                )
                .child(div().flex().flex_none().gap(px(8.0)).children(act))
        };
        let app = match official::is_installed() {
            true => button(
                "source-app",
                "Use it",
                false,
                t,
                cx.listener(|this, _, _, cx| {
                    this.end_welcome(cx);
                    this.play_through_app(true, cx);
                    this.go_home(cx);
                    let _ = official::open(SPOTIFY_APP);
                }),
            ),
            false => button("get-spotify", "Get Spotify's app", false, t, |_, _, cx| {
                crate::outside::open("https://www.spotify.com/download/windows/", cx)
            }),
        };
        let mut files = Vec::new();
        if let Some(folder) = usual_folder() {
            files.push(
                button(
                    "source-music",
                    "Use my Music folder",
                    false,
                    t,
                    cx.listener(move |this, _, _, cx| {
                        this.end_welcome(cx);
                        this.add_music_folder(folder.clone(), cx);
                        this.open(all_files(), cx);
                    }),
                )
                .into_any_element(),
            );
        }
        files.push(
            button(
                "source-folder",
                "Choose a folder",
                false,
                t,
                cx.listener(|this, _, _, cx| {
                    this.end_welcome(cx);
                    this.choose_music(cx);
                    this.open(all_files(), cx);
                }),
            )
            .into_any_element(),
        );
        let playlists = button(
            "source-playlists",
            "Bring them here",
            false,
            t,
            cx.listener(|this, _, _, cx| {
                this.end_welcome(cx);
                if !this.settings.small_player {
                    this.use_small(cx);
                }
                this.bring_playlists(cx);
            }),
        );
        let ways = self.more_ways.then(|| {
            [
                source(
                    icon::heart,
                    "Spotify, with my playlists",
                    "Premium",
                    "Shows your playlists and liked songs in Kelpline. Spotify wants a form for that, which is filled in for you.",
                    vec![playlists.into_any_element()],
                ),
                source(
                    icon::out,
                    "Spotify, through its app",
                    "Free is enough",
                    "Spotify's app plays, and Kelpline shows the song and controls it.",
                    vec![app.into_any_element()],
                ),
            ]
        });
        let unfold = div().flex().child(
            div()
                .id("more-ways")
                .tab_index(0)
                .h(px(40.0))
                .px(px(14.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .rounded(corner(20.0))
                .border_1()
                .border_color(t.ring.opacity(0.0))
                .cursor_pointer()
                .hover(|s| s.bg(t.wash(0.08)))
                .focus_visible(|s| s.border_color(t.ring))
                .child(label("More ways", t.text).font_weight(FontWeight::BOLD))
                .child(glyph(
                    if self.more_ways {
                        icon::down
                    } else {
                        icon::onward
                    },
                    18.0,
                    t.muted,
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.more_ways = !this.more_ways;
                    cx.notify();
                })),
        );
        div()
            .child(title("Get your music"))
            .child(label("You can add the other one later.", t.muted))
            .child(
                div()
                    .mt(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(self.main_way(t, cx))
                    .child(source(
                        icon::files,
                        "Music on this PC",
                        "Works right away",
                        "Plays your own MP3, FLAC, M4A, OGG and WAV files.",
                        files,
                    ))
                    .child(unfold)
                    .children(ways.into_iter().flatten()),
            )
    }

    /// The way for nearly everybody, which is one press and Spotify's own page.
    fn main_way(&self, t: Theme, cx: &Context<Self>) -> Div {
        div()
            .px(px(26.0))
            .py(px(24.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .rounded(corner(22.0))
            .bg(t.signal.opacity(0.16))
            .child(
                div().child(heading("Every song on Spotify", t)).child(label(
                    "One login on Spotify's own page, with a Free or Premium account. No code, no key, and its app isn't needed.",
                    t.muted,
                )),
            )
            .child(
                div().flex().child(
                    button(
                        "source-small",
                        "Log in with Spotify",
                        true,
                        t,
                        cx.listener(|this, _, _, cx| {
                            this.end_welcome(cx);
                            this.log_in(cx);
                        }),
                    )
                    .h(px(52.0))
                    .px(px(30.0))
                    .rounded(corner(26.0))
                    .text_size(px(18.0)),
                ),
            )
    }
}

/// How far the guided setup of Spotify has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Account,
    Player,
    Key,
    Pick,
}

/// The guided setup of the playlists in one's own browser, and of lossless. It watches what
/// the user copies, so that nothing has to be pasted.
#[derive(Default)]
pub(super) struct Assist {
    /// What was copied before the current step, which can't be meant for it.
    seen: String,
    /// Whether something that looks like the key was copied since.
    key_ready: bool,
    /// Whether the user does it in their own browser, and not in Kelpline's window.
    pub outside: bool,
    /// Whether it goes on to the player with lossless, which wants a key. Bringing the
    /// playlists ends with the account.
    pub lossless: bool,
    /// Why the player couldn't be downloaded.
    pub problem: Option<SharedString>,
}

/// Exactly what Spotify's client IDs look like, so that nothing else is taken for one.
fn is_client_id(text: &str) -> bool {
    let text = text.trim();
    text.len() == 32 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

const WATCH: std::time::Duration = std::time::Duration::from_millis(600);

impl Shell {
    pub(super) fn begin_assist(&mut self, lossless: bool, cx: &mut Context<Self>) {
        let watching = self.assist.is_some();
        self.assist = Some(Assist {
            seen: crate::outside::copied(cx).unwrap_or_default(),
            key_ready: false,
            outside: false,
            lossless,
            problem: None,
        });
        self.go_home(cx);
        if !watching {
            cx.spawn(async move |this, cx| {
                while this
                    .update(cx, |this, cx| this.watch_copied(cx))
                    .unwrap_or(false)
                {
                    cx.background_executor().timer(WATCH).await;
                }
            })
            .detach();
        }
        cx.notify();
    }

    pub(super) fn end_assist(&mut self, cx: &mut Context<Self>) {
        self.assist = None;
        cx.notify();
    }

    fn assist_stage(&self) -> Stage {
        match (self.has_account(), &self.link) {
            (true, _) if self.settings.soloist.is_none() || self.fetching => Stage::Player,
            (true, Link::On { ready: true, .. }) => Stage::Pick,
            (true, Link::On { .. }) => Stage::Player,
            (true, Link::Off { .. }) => Stage::Key,
            (false, _) => Stage::Account,
        }
    }

    /// Looks at what was copied, and goes on by itself when a step is done. Returns
    /// whether there is still something to watch for.
    fn watch_copied(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(assist) = &self.assist else {
            return false;
        };
        // The small player says that it is signed in as well, but it isn't what is set up.
        let plays = self.now.logged_in && !self.on_files && !self.is_borrowed();
        if self.has_account() && (plays || !assist.lossless) {
            let done = match assist.lossless {
                true => "All set. Pick something to play.",
                false => "Your playlists are here.",
            };
            self.end_assist(cx);
            self.announce(done, cx);
            return false;
        }
        let stage = self.assist_stage();
        if stage == Stage::Player && self.settings.soloist.is_none() && !self.fetching {
            // Asked for with "Set it up", which says so.
            if self.assist.as_ref().is_some_and(|a| a.problem.is_none()) {
                self.fetch_player(cx);
            }
        }
        if !matches!(stage, Stage::Account | Stage::Key) {
            return true;
        }
        let copied = crate::outside::copied(cx).unwrap_or_default();
        let Some(assist) = self.assist.as_mut().filter(|a| a.seen != copied) else {
            return true;
        };
        let waiting = matches!(self.account, Account::Waiting { .. });
        if stage == Stage::Account && is_client_id(&copied) && !waiting {
            assist.seen = copied;
            self.sign_in(cx);
        } else if stage == Stage::Key {
            // A key can't be told from a password for sure, so the user says yes to it.
            let ready = super::key_in(&copied).is_ok();
            if assist.key_ready != ready {
                assist.key_ready = ready;
                cx.notify();
            }
        }
        true
    }

    /// The page that leads through it. `None` while the browser is being waited for,
    /// which has a page of its own.
    pub(super) fn assist_page(&self, t: Theme, cx: &Context<Self>) -> Option<Div> {
        let assist = self.assist.as_ref()?;
        if matches!(self.account, Account::Waiting { .. } | Account::Restoring) {
            return None;
        }
        let stage = self.assist_stage();
        let problem = match (&self.account, &self.link) {
            (Account::SignedOut { problem }, _) => problem.clone(),
            _ if stage == Stage::Player && assist.problem.is_some() => assist.problem.clone(),
            (_, Link::Off { problem }) if stage == Stage::Pick => problem.clone(),
            _ => None,
        };
        let mut account = vec![button(
            "assist-create",
            "Open Spotify's page",
            true,
            t,
            cx.listener(|this, _, _, cx| {
                if let Some(assist) = &mut this.assist {
                    assist.outside = false;
                }
                this.visit(Errand::MakeApp, cx);
            }),
        )];
        if assist.outside {
            account.push(button(
                "sign-in",
                "I copied the Client ID",
                false,
                t,
                cx.listener(|this, _, _, cx| this.sign_in(cx)),
            ));
        }
        let key = vec![
            button(
                "assist-key",
                "Open my app's page",
                !assist.key_ready,
                t,
                cx.listener(|this, _, _, cx| {
                    // Straight to the user's own app, past the list of them.
                    let app = this
                        .client()
                        .and_then(|c| Some(c.account()?.id().as_str().to_owned()));
                    let app = app.unwrap_or_default();
                    crate::outside::open(&format!("{}/{app}", super::DASHBOARD_URL), cx);
                }),
            ),
            button(
                "paste-key",
                "Use the key I copied",
                assist.key_ready,
                t,
                cx.listener(|this, _, _, cx| this.paste_key(cx)),
            ),
        ];
        let pick = vec![button("open-app", "Open Spotify", true, t, |_, _, cx| {
            crate::outside::open(SPOTIFY_APP, cx)
        })];
        let retry = vec![button(
            "assist-again",
            "Try again",
            true,
            t,
            cx.listener(|this, _, _, cx| this.fetch_player(cx)),
        )];
        type Part = (
            Stage,
            &'static str,
            &'static [&'static str],
            Vec<gpui::Stateful<Div>>,
        );
        let steps: [Part; 4] = [
            (
                Stage::Account,
                "Make your entry with Spotify",
                match assist.outside {
                    true => &[
                        "In your browser, choose any name. Press Ctrl+V in the box \"Redirect URIs\" and then Add.",
                        "Tick \"Web API\" and Spotify's terms, and press Save.",
                        "Copy the \"Client ID\", and Kelpline goes on by itself.",
                    ],
                    false => &[
                        "Press the button and log in with your usual Spotify account.",
                        "Kelpline fills in the form. Read and tick Spotify's terms, then press Save.",
                        "Press Agree on the page after that. The rest happens by itself.",
                    ],
                },
                account,
            ),
            (
                Stage::Player,
                "Kelpline gets Spotify's player",
                &["This happens by itself and takes a moment."],
                if problem.is_some() { retry } else { Vec::new() },
            ),
            (
                Stage::Key,
                "Copy the key for the player",
                &[
                    "On your app's page, open \"Soloist API Key\", make a key and copy it.",
                    "Come back and press the button. The key only goes to the player.",
                ],
                key,
            ),
            (
                Stage::Pick,
                "Choose Kelpline once in Spotify",
                &[
                    "Open Spotify on this PC or your phone and play anything.",
                    "Press the devices icon at the bottom and choose Kelpline. After this it always plays by itself.",
                ],
                pick,
            ),
        ];
        let (name, about, many) = match assist.lossless {
            true => (
                "Set up lossless",
                "Only for lossless, with Premium, and only once. Everything else in Kelpline works without this.",
                steps.len(),
            ),
            false => (
                "Bring your playlists",
                "Only once. Spotify wants this before it shows them in Kelpline.",
                1,
            ),
        };
        let steps = steps
            .into_iter()
            .take(many)
            .enumerate()
            .map(|(i, (own, what, lines, act))| {
                let (done, open) = ((own as usize) < stage as usize, own == stage);
                let mark = match done {
                    true => glyph(icon::check, 20.0, t.on_signal).into_any_element(),
                    false => SharedString::from((i + 1).to_string()).into_any_element(),
                };
                div()
                    .flex()
                    .gap(px(18.0))
                    .py(px(12.0))
                    .when(!open && !done, |d| d.opacity(0.55))
                    .child(
                        div()
                            .size(px(36.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(if done { t.signal } else { t.raised })
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if done { t.on_signal } else { t.signal })
                            .child(mark),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .pt(px(5.0))
                            .child(heading(what, t))
                            .when(open, |d| {
                                d.children(lines.iter().map(|line| {
                                    div()
                                        .flex()
                                        .gap(px(10.0))
                                        .mt(px(6.0))
                                        .child(label("•", t.signal))
                                        .child(label(*line, t.muted).flex_1().min_w_0())
                                }))
                                .children(problem.clone().map(|p| super::view::fault(p, t)))
                                .when(!act.is_empty(), |d| {
                                    d.child(actions().pt(px(14.0)).children(act))
                                })
                            }),
                    )
            });
        Some(
            div()
                .max_w(px(720.0))
                .child(title(name))
                .child(label(about, t.muted))
                .child(div().mt(px(14.0)).children(steps))
                .child(actions().child(button(
                    "assist-stop",
                    "Stop here",
                    false,
                    t,
                    cx.listener(|this, _, _, cx| this.end_assist(cx)),
                )))
                .when(stage == Stage::Account, |page| {
                    page.child(self.terms(t, cx))
                }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_offered_first_has_the_brightness_it_is_under() {
        for (shade, _) in Shade::ALL {
            for skin in shade.skins() {
                assert_eq!(Shade::of(&Look::of(*skin)), shade, "{skin:?}");
            }
        }
    }

    #[test]
    fn only_a_client_id_is_taken_without_asking() {
        assert!(is_client_id(" 0123456789abcdef0123456789abcdef\r\n"));
        for other in [
            "",
            "hunter2",
            "0123456789ABCDEF0123456789abcdef",
            "0123456789abcdef0123456789abcdeg",
        ] {
            assert!(!is_client_id(other), "{other}");
        }
    }
}
