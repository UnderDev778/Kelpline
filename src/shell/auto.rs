//! "Set it all up for me": looks at what is on this PC and arranges Kelpline around it,
//! one step after the other, so that it can be followed.

use std::{path::PathBuf, time::Duration};

use gpui::{AnyElement, Context, Div, SharedString, div, prelude::*};

use super::{
    Shell,
    view::{all_files, button, glyph, heading, label, title},
    welcome::Step,
};
use crate::{
    assets::icon,
    install::{self, Spots},
    settings::{Look, Skin},
    shape::px,
    theme::Theme,
};

/// Long enough for each step to be read.
const PACE: Duration = Duration::from_millis(650);

const STEPS: [&str; 4] = [
    "Dark or light, as your Windows is",
    "Music on this PC",
    "Spotify",
    "A place on this PC",
];

#[derive(Default)]
pub(super) struct Auto {
    /// What came of each step that is done, and whether it found something.
    done: Vec<(SharedString, bool)>,
}

impl Auto {
    fn is_finished(&self) -> bool {
        self.done.len() == STEPS.len()
    }
}

/// Whether Windows is set to light windows.
fn windows_is_light() -> bool {
    windows_registry::CURRENT_USER
        .open("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize")
        .and_then(|key| key.get_u32("AppsUseLightTheme"))
        .is_ok_and(|light| light == 1)
}

/// Where Windows keeps music, which people can move elsewhere, and where downloads end.
pub(super) fn usual_folders() -> Vec<PathBuf> {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let moved = || {
        let key = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders";
        let key = windows_registry::CURRENT_USER.open(key).ok()?;
        key.get_string("My Music").ok().map(PathBuf::from)
    };
    // Checks have a home of their own, which the registry knows nothing of.
    let music = match cfg!(feature = "screen-check") {
        true => None,
        false => moved(),
    };
    let music = music.or_else(|| Some(home.as_ref()?.join("Music")));
    music
        .into_iter()
        .chain(home.map(|h| h.join("Downloads")))
        .collect()
}

/// Where Kelpline is now, in words.
fn said_of(spots: Spots) -> &'static str {
    match (spots.menu, spots.desktop) {
        (true, true) => "Kelpline is in the Start menu and on the desktop.",
        (true, false) => "Kelpline is in the Start menu.",
        (false, true) => "Kelpline is on the desktop.",
        (false, false) if spots.with_windows => "Kelpline opens with Windows.",
        (false, false) => "Kelpline stays the file you opened.",
    }
}

impl Shell {
    pub(super) fn set_up_for_me(&mut self, cx: &mut Context<Self>) {
        self.welcome = Some(Step::Auto);
        self.auto = Some(Auto::default());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PACE).await;
            let light = cx.background_spawn(async { windows_is_light() }).await;
            this.update(cx, |this, cx| this.take_shade(light, cx))
                .ok()?;
            cx.background_executor().timer(PACE).await;
            let found = cx
                .background_spawn(async {
                    let folders = usual_folders().into_iter();
                    let folders = folders.map(|f| (kelp_files::count(&f), f));
                    folders.filter(|(songs, _)| *songs > 0).collect::<Vec<_>>()
                })
                .await;
            this.update(cx, |this, cx| this.take_folders(found, cx))
                .ok()?;
            cx.background_executor().timer(PACE).await;
            this.update(cx, |this, cx| this.take_spotify(cx)).ok()?;
            cx.background_executor().timer(PACE).await;
            let (wanted, there) = this
                .read_with(cx, |this, _| (this.spots, this.installed))
                .ok()?;
            // Whoever wants it nowhere keeps the file that they opened, and nothing else.
            let menu = cx.background_spawn(async move {
                match wanted.any() || there {
                    true => install::install(wanted),
                    false => Ok(()),
                }
            });
            let menu = menu.await;
            this.update(cx, |this, cx| {
                this.installed = menu.is_ok() && wanted.any();
                match menu {
                    Ok(()) => this.step_done(said_of(wanted), true, cx),
                    Err(problem) => this.step_done(problem, false, cx),
                }
            })
            .ok()
        })
        .detach();
    }

    fn step_done(&mut self, said: impl Into<SharedString>, good: bool, cx: &mut Context<Self>) {
        if let Some(auto) = &mut self.auto {
            auto.done.push((said.into(), good));
        }
        cx.notify();
    }

    fn take_shade(&mut self, light: bool, cx: &mut Context<Self>) {
        // Someone who has chosen a look already keeps it.
        let fresh = self.settings.look == Look::default();
        if fresh && light {
            self.settings.look.wear(Skin::Bloom);
            self.settings_changed(cx);
        }
        let said = match (fresh, light) {
            (false, _) => "You have a look already, so it stays.",
            (true, true) => "Light, with the theme Bloom.",
            (true, false) => "Dark, with the theme Kelp.",
        };
        self.step_done(said, true, cx);
    }

    fn take_folders(&mut self, found: Vec<(usize, PathBuf)>, cx: &mut Context<Self>) {
        let songs: usize = found.iter().map(|(songs, _)| songs).sum();
        for (_, folder) in found {
            self.add_music_folder(folder, cx);
        }
        let said = match songs {
            0 => "No music files here. You can add a folder at any time.".to_owned(),
            1 => "Found one song.".to_owned(),
            n => format!("Found {n} songs."),
        };
        self.step_done(said, songs > 0, cx);
    }

    fn take_spotify(&mut self, cx: &mut Context<Self>) {
        if self.settings.soloist.is_some() {
            return self.step_done("Kelpline's own player is set up already.", true, cx);
        }
        // Someone who listens through the app already keeps that.
        if !self.is_borrowed() {
            self.use_small(cx);
        }
        self.step_done(
            "Ready. You log in once, and a Free account is enough.",
            true,
            cx,
        );
    }

    pub(super) fn auto_page(&self, auto: &Auto, t: Theme, cx: &Context<Self>) -> Div {
        let steps = STEPS.iter().enumerate().map(|(i, name)| {
            let done = auto.done.get(i);
            let mark = match done {
                Some((_, true)) => glyph(icon::check, 20.0, t.on_signal).into_any_element(),
                Some((_, false)) => glyph(icon::minus, 20.0, t.muted).into_any_element(),
                None => div().into_any_element(),
            };
            let good = done.is_some_and(|(_, good)| *good);
            div()
                .flex()
                .items_center()
                .gap(px(18.0))
                .py(px(12.0))
                .when(done.is_none() && i != auto.done.len(), |d| d.opacity(0.45))
                .child(
                    div()
                        .size(px(38.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(if good { t.signal } else { t.raised })
                        .child(mark),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(heading(*name, t))
                        .child(label(
                            done.map_or("One moment.".into(), |(said, _)| said.clone()),
                            t.muted,
                        )),
                )
        });
        let ready = auto.is_finished();
        let plays = !self.settings.music.is_empty()
            || self.is_borrowed()
            || self.settings.soloist.is_some();
        div()
            .child(title(match (ready, plays) {
                (false, _) => "Setting everything up",
                (true, true) => "All set",
                (true, false) => "Almost there",
            }))
            .child(label(
                match (ready, plays) {
                    (false, _) => "You don't have to do anything.",
                    (true, true) => "You can change all of it later in the settings.",
                    (true, false) => "Kelpline found no music yet. Pick where yours is.",
                },
                t.muted,
            ))
            .child(div().mt(px(16.0)).children(steps))
            .when(ready, |page| {
                page.child(div().flex().mt(px(22.0)).child(self.auto_end(plays, t, cx)))
            })
    }

    fn auto_end(&self, plays: bool, t: Theme, cx: &Context<Self>) -> AnyElement {
        let logs_in = self.settings.small_player && !self.settings.signed_in;
        let has_files = !self.settings.music.is_empty();
        let listen = cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
            this.auto = None;
            if !plays {
                this.welcome = Some(Step::Music);
                return cx.notify();
            }
            this.end_welcome(cx);
            if !this.settings.music.is_empty() {
                this.open(all_files(), cx);
            } else {
                this.go_home(cx);
            }
        });
        let log_in = button(
            "auto-log-in",
            "Log in with Spotify",
            true,
            t,
            cx.listener(|this, _, _, cx| {
                this.auto = None;
                this.end_welcome(cx);
                this.log_in(cx);
            }),
        );
        let name = match (plays, logs_in, has_files) {
            (false, _, _) => "Choose",
            // With music of their own, people can listen at once and log in later.
            (true, true, true) => "Play my own music",
            (true, true, false) => "Later",
            (true, false, _) => "Start listening",
        };
        div()
            .flex()
            .gap(px(12.0))
            .children(logs_in.then_some(log_in))
            .child(button("auto-end", name, !logs_in, t, listen))
            .into_any_element()
    }
}
