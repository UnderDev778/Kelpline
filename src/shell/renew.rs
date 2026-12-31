//! Newer versions of Kelpline: looking for them, downloading them, and putting them in place
//! of this one.

use std::{
    sync::{Arc, atomic::Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use gpui::{Context, Div, SharedString, div, prelude::*};
use kelp_update::{Release, STOPPED, Shop, Way};

use super::{
    Shell,
    view::{button, label},
    widgets::{group, setting},
};
use crate::{
    install::{self, NEW_VERSIONS, Renews},
    settings::beside_settings,
    shape::{corner, px},
    theme::Theme,
};

const OWN: &str = env!("CARGO_PKG_VERSION");
/// It is looked for once a day, in seconds.
const DAY: u64 = 20 * 60 * 60;
/// The start has enough to do without it.
const AFTER_START: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    #[default]
    Idle,
    Looking,
    Coming,
}

#[derive(Default)]
pub(super) struct Renewal {
    step: Step,
    new: Option<Release>,
    way: Arc<Way>,
    problem: Option<SharedString>,
    /// Whether it was looked for just now, and there is nothing newer.
    newest: bool,
    /// Whether all of what is written about it is shown.
    whole: bool,
}

fn shop() -> Shop {
    #[cfg(feature = "screen-check")]
    if let Some(own) = std::env::var("KELPLINE_CHECK_UPDATE")
        .ok()
        .and_then(|site| Shop::pretend(&site))
    {
        return own;
    }
    Shop::of("UnderDev778/Kelpline")
}

/// Whether something can be asked at all. Checks only ask their own made-up GitHub.
fn may_ask() -> bool {
    !cfg!(feature = "screen-check") || std::env::var_os("KELPLINE_CHECK_UPDATE").is_some()
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| now.as_secs())
}

/// What is written about a version, without the signs that are only there for GitHub. True
/// marks a heading.
fn lines_of(notes: &str) -> Vec<(bool, String)> {
    let lines = notes.lines().map(str::trim).filter(|line| !line.is_empty());
    let plain = |line: &str| {
        let mut text = line.replace("**", "").replace('`', "");
        // A link keeps its words.
        while let Some((before, rest)) = text.split_once('[')
            && let Some((words, rest)) = rest.split_once("](")
            && let Some((_, after)) = rest.split_once(')')
        {
            text = format!("{before}{words}{after}");
        }
        text
    };
    let read = |line: &str| match line.strip_prefix('#') {
        Some(heading) => (true, plain(heading.trim_start_matches('#').trim())),
        None => match line.strip_prefix("- ").or(line.strip_prefix("* ")) {
            Some(point) => (false, format!("•  {}", plain(point))),
            None => (false, plain(line)),
        },
    };
    lines.map(read).collect()
}

impl Shell {
    /// Draws the card anew. The home page has to look again how tall its top is.
    fn renewal_changed(&mut self, cx: &mut Context<Self>) {
        self.remeasure();
        cx.notify();
    }

    /// Looks for a newer version a while after the start, if that is wanted and was long ago.
    pub(super) fn look_by_itself(&mut self, cx: &mut Context<Self>) {
        let passed = now().checked_sub(self.settings.renewed.looked);
        let due = passed.is_none_or(|passed| passed > DAY);
        if !self.settings.habits.updates || !due || !may_ask() {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AFTER_START).await;
            this.update(cx, |this, cx| this.look_for_new(false, cx))
                .ok();
        })
        .detach();
    }

    fn look_for_new(&mut self, by_hand: bool, cx: &mut Context<Self>) {
        if self.renewal.step != Step::Idle {
            return;
        }
        self.renewal.step = Step::Looking;
        self.renewal.problem = None;
        self.renewal.newest = false;
        self.renewal_changed(cx);
        cx.spawn(async move |this, cx| {
            let ending = Renews::find().ending();
            let found = cx.background_spawn(async move { shop().newer(OWN, ending) });
            let found = found.await;
            this.update(cx, |this, cx| {
                this.renewal.step = Step::Idle;
                match found {
                    Ok(new) => {
                        this.renewal.newest = new.is_none();
                        this.renewal.new = new;
                        this.settings.renewed.looked = now();
                        this.save_settings();
                    }
                    // Nobody asked for it, so nobody has to hear that it didn't work.
                    Err(problem) if by_hand => this.renewal.problem = Some(problem.into()),
                    Err(_) => {}
                }
                this.renewal_changed(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Downloads the new version, puts it in place of this one, and ends.
    fn get_new(&mut self, cx: &mut Context<Self>) {
        let (Some(new), Some(folder)) = (self.renewal.new.clone(), beside_settings(NEW_VERSIONS))
        else {
            return;
        };
        if self.renewal.step != Step::Idle {
            return;
        }
        self.renewal.step = Step::Coming;
        self.renewal.problem = None;
        self.renewal.way = Arc::default();
        let (way, mine) = (self.renewal.way.clone(), self.renewal.way.clone());
        self.renewal_changed(cx);
        let told = new.clone();
        cx.spawn(async move |this, cx| {
            let file = cx.background_spawn(async move { shop().fetch(&new, &folder, &way) });
            let file = file.await;
            this.update(cx, |this, cx| {
                // It was stopped, and maybe begun once more since.
                if !Arc::ptr_eq(&this.renewal.way, &mine) {
                    return;
                }
                this.renewal.step = Step::Idle;
                let done = file.and_then(|file| {
                    // Its notes are shown once it runs.
                    this.settings.renewed.version = told.version;
                    this.settings.renewed.notes = told.notes;
                    install::renew(&file, Renews::find())
                });
                match done {
                    // This writes down the settings and the place in the song.
                    Ok(()) => return cx.quit(),
                    Err(problem) if problem == STOPPED => {}
                    Err(problem) => this.renewal.problem = Some(problem.into()),
                }
                this.renewal_changed(cx);
            })
            .ok();
        })
        .detach();
        // How far it is.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                let coming = this.update(cx, |this, cx| {
                    cx.notify();
                    this.renewal.step == Step::Coming
                });
                if !coming.unwrap_or_default() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Stops at once. A connection that hangs would only notice it much later.
    fn stop_renewal(&mut self, cx: &mut Context<Self>) {
        self.renewal.way.stop.store(true, Ordering::Relaxed);
        self.renewal.way = Arc::default();
        self.renewal.step = Step::Idle;
        self.renewal_changed(cx);
    }

    fn notes(&self, notes: &str, most: usize, t: Theme, cx: &Context<Self>) -> Div {
        let lines = lines_of(notes);
        let more = !self.renewal.whole && lines.len() > most;
        let shown = if more { most } else { lines.len() };
        let line = |(heading, text): (bool, String)| match heading {
            true => label(text, t.text)
                .pt(px(6.0))
                .font_weight(gpui::FontWeight::BOLD),
            false => label(text, t.muted),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(lines.into_iter().take(shown).map(line))
            .when(more, |notes| {
                notes.child(div().flex().pt(px(6.0)).child(button(
                    "renew-notes",
                    "Read all of it",
                    false,
                    t,
                    cx.listener(|this, _, _, cx| {
                        this.renewal.whole = true;
                        this.renewal_changed(cx);
                    }),
                )))
            })
    }

    /// The newer version with the one button for all of it, or what came with this one. On the
    /// home page it can be put off.
    pub(super) fn renew_card(&self, on_home: bool, t: Theme, cx: &Context<Self>) -> Option<Div> {
        let renewed = &self.settings.renewed;
        let Some(new) = &self.renewal.new else {
            if !on_home || renewed.version != OWN {
                return None;
            }
            let close = cx.listener(|this, _, _, cx| {
                this.settings.renewed.version = String::new();
                this.save_settings();
                this.renewal_changed(cx);
            });
            let row = div().flex().pb(px(14.0));
            return Some(
                group(format!("This is Kelpline {OWN} now"), t)
                    .child(self.notes(&renewed.notes, 4, t, cx).pb(px(12.0)))
                    .child(row.child(button("renew-close", "Close", false, t, close))),
            );
        };
        if on_home && renewed.later == new.version {
            return None;
        }
        let coming = self.renewal.step == Step::Coming;
        let got = self.renewal.way.done.load(Ordering::Relaxed) as f32 / new.size.max(1) as f32;
        let buttons = div().flex().flex_wrap().gap(px(10.0)).pb(px(14.0));
        let size = new.size as f64 / 1e6;
        let later = new.version.clone();
        let page = new.page.clone();
        let buttons = match coming {
            true => buttons.child(button(
                "renew-stop",
                "Stop",
                false,
                t,
                cx.listener(|this, _, _, cx| this.stop_renewal(cx)),
            )),
            false => buttons
                .child(button(
                    "renew-get",
                    format!("Update, {size:.1} MB"),
                    true,
                    t,
                    cx.listener(|this, _, _, cx| this.get_new(cx)),
                ))
                .when(on_home, |row| {
                    row.child(button(
                        "renew-later",
                        "Not now",
                        false,
                        t,
                        cx.listener(move |this, _, _, cx| {
                            this.settings.renewed.later = later.clone();
                            this.save_settings();
                            this.renewal_changed(cx);
                        }),
                    ))
                })
                .when(self.renewal.problem.is_some(), |row| {
                    row.child(button(
                        "renew-page",
                        "Its page",
                        false,
                        t,
                        move |_, _, cx| crate::outside::open(&page, cx),
                    ))
                }),
        };
        let bar = coming.then(|| {
            let part = got.clamp(0.0, 1.0);
            div()
                .pb(px(12.0))
                .child(label(
                    format!("Downloading, {:.0} %", part * 100.0),
                    t.muted,
                ))
                .child(
                    div()
                        .mt(px(6.0))
                        .h(px(5.0))
                        .rounded(corner(3.0))
                        .bg(t.wash(0.12))
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(part))
                                .rounded(corner(3.0))
                                .bg(t.signal),
                        ),
                )
        });
        let problem = self.renewal.problem.clone();
        Some(
            group(format!("Kelpline {} is here", new.version), t)
                .child(self.notes(&new.notes, 4, t, cx).pb(px(12.0)))
                .children(bar)
                .children(problem.map(|problem| label(problem, t.fault).pb(px(12.0))))
                .child(buttons)
                .child(
                    label(
                        "Kelpline closes for a moment, and opens again as the new version.",
                        t.muted,
                    )
                    .pb(px(12.0)),
                ),
        )
    }

    /// The settings for it.
    pub(super) fn renew_options(&self, t: Theme, cx: &Context<Self>) -> Vec<Div> {
        let looking = self.renewal.step == Step::Looking;
        let said: SharedString = match (&self.renewal.problem, self.renewal.newest) {
            (Some(problem), _) if self.renewal.new.is_none() => problem.clone(),
            (_, true) => "You have the newest version.".into(),
            _ => "Asks GitHub, where Kelpline comes from.".into(),
        };
        let look = cx.listener(|this, _, _, cx| this.look_for_new(true, cx));
        let word = if looking { "Looking…" } else { "Look now" };
        let settings = group("Updates", t)
            .child(setting(
                "Look for new versions",
                "Once a day, after the start. GitHub is told nothing about you.",
                self.switch(
                    "updates",
                    self.settings.habits.updates,
                    |s, v| s.habits.updates = v,
                    t,
                    cx,
                ),
                t,
            ))
            .child(setting(
                "Newest version",
                said,
                button("renew-look", word, false, t, look),
                t,
            ));
        self.renew_card(false, t, cx)
            .into_iter()
            .chain([settings])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_lose_the_signs_that_are_only_for_github() {
        let notes = "One **login** button.\n\n### New\n- `Tab` works, see [the guide](https://x.y/z) now.\n* Two";
        let read = lines_of(notes);
        let line = |heading: bool, text: &str| (heading, text.to_owned());
        assert_eq!(
            read,
            [
                line(false, "One login button."),
                line(true, "New"),
                line(false, "•  Tab works, see the guide now."),
                line(false, "•  Two"),
            ]
        );
    }
}
