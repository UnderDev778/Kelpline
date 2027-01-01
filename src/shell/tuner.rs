//! The equaliser, which opens from the player: ready-made curves, and a slider
//! for each band. See kelp-sound for who really changes the sound.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use gpui::{AnyElement, Context, Div, FontWeight, deferred, div, prelude::*};
use kelp_sound::{EQUALIZER_APO_URL, setup::VERSION};

use super::{
    Shell,
    view::{
        DOCK, FLOAT, Layout, STRIP, actions, appear, button, heading, icon_button, label, overlay,
    },
    widgets::{Slider, pill, setting},
};
use crate::{
    apo::{self, Done},
    assets::icon,
    settings::{BANDS, Player, Settings},
    shape::{corner, px, shape},
    theme::Theme,
};

macro_rules! bands {
    ($($which:literal $id:literal),*) => {
        pub(super) static EQUALISER: [Slider; BANDS] = [$(Slider {
            id: $id,
            from: -12.0,
            to: 12.0,
            step: 1.0,
            which: $which,
            upright: true,
            on_release: false,
            read: |s, i| f32::from(s.sound.bands[i]),
            write: |s, i, v| s.sound.bands[i] = v as i8,
            show: |v| format!("{v:+} dB"),
        }),*];
    };
}

bands!(0 "band-0", 1 "band-1", 2 "band-2", 3 "band-3", 4 "band-4",
       5 "band-5", 6 "band-6", 7 "band-7", 8 "band-8", 9 "band-9");

/// Decibels at 31, 62, 125, 250, 500, 1k, 2k, 4k, 8k and 16k hertz.
const CURVES: [(&str, [i8; BANDS]); 16] = [
    ("Flat", [0; BANDS]),
    // Raising 125 and 250 Hz as well muffles voices, so these stay below that and
    // give the voices a little back.
    ("Bass boost", [6, 5, 2, -1, -1, 0, 1, 2, 2, 1]),
    ("Extra bass", [10, 9, 4, -1, -2, 0, 2, 3, 3, 2]),
    ("Less bass", [-6, -5, -4, -2, 0, 0, 0, 0, 0, 0]),
    ("Treble boost", [0, 0, 0, 0, 0, 1, 2, 4, 5, 6]),
    ("Vocals", [-3, -2, -1, 1, 3, 4, 4, 2, 0, -1]),
    ("Pop", [-1, 0, 2, 3, 4, 3, 1, 0, -1, -1]),
    ("Rock", [5, 4, 3, 1, -1, -1, 1, 3, 4, 4]),
    ("Hip-hop", [6, 5, 2, 3, -1, -1, 1, 0, 2, 3]),
    ("Electronic", [5, 4, 1, 0, -2, 2, 1, 1, 4, 5]),
    ("Phonk", [9, 8, 4, 0, -2, -1, 2, 3, 4, 3]),
    ("Acoustic", [4, 4, 3, 1, 1, 1, 3, 3, 3, 2]),
    ("Jazz", [3, 2, 1, 2, -1, -1, 0, 1, 2, 3]),
    ("Classical", [4, 3, 2, 1, -1, -1, 0, 2, 3, 4]),
    ("Late night", [-4, -2, 0, 1, 2, 2, 2, 1, 0, -1]),
    ("Small speakers", [-6, 2, 4, 3, 1, 0, 1, 2, 3, 2]),
];

const WIDTH: f32 = 600.0;
/// A press on the button first closes the panel, being outside it. The same press
/// must not open it again.
const SAME_PRESS: Duration = Duration::from_millis(300);

/// Whether the equaliser is open, or when it was closed.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Tuner {
    #[default]
    Closed,
    Open(Instant),
    ClosedAt(Instant),
}

impl Tuner {
    pub fn is_open(self) -> bool {
        matches!(self, Self::Open(_))
    }
}

pub(super) fn set_most(settings: &mut Settings, most: u16) {
    settings.sound.most = most;
    settings.sound.boost = settings.sound.boost.min(most);
}

impl Shell {
    pub(super) fn tuner_open(&self) -> bool {
        matches!(self.tuner, Tuner::Open(_))
    }

    pub(super) fn toggle_tuner(&mut self, cx: &mut Context<Self>) {
        self.tuner = match self.tuner {
            Tuner::Open(_) => Tuner::ClosedAt(Instant::now()),
            Tuner::ClosedAt(when) if when.elapsed() < SAME_PRESS => Tuner::Closed,
            _ => {
                // It may have been installed since.
                self.look_for_booster();
                self.shape_sound(cx);
                Tuner::Open(Instant::now())
            }
        };
        cx.notify();
    }

    /// Returns whether it was open.
    pub(super) fn close_tuner(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.tuner_open();
        if open {
            self.tuner = Tuner::ClosedAt(Instant::now());
            cx.notify();
        }
        open
    }

    fn choose_curve(&mut self, curve: [i8; BANDS], cx: &mut Context<Self>) {
        self.settings.sound.bands = curve;
        self.settings.sound.equaliser = true;
        self.settings_changed(cx);
    }

    fn curves(&self, t: Theme, cx: &Context<Self>) -> Div {
        let sound = &self.settings.sound;
        let on = sound.equaliser;
        div()
            .flex()
            .flex_wrap()
            .gap(px(4.0))
            .children(CURVES.iter().enumerate().map(|(i, (name, curve))| {
                let curve = *curve;
                pill(("curve", i), *name, on && curve == sound.bands, t)
                    .bg(match on && curve == sound.bands {
                        true => t.signal,
                        false => t.well(0.25),
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.choose_curve(curve, cx)))
            }))
    }

    fn bands(&self, t: Theme, cx: &Context<Self>) -> Div {
        let bands = self.settings.sound.bands;
        let columns = EQUALISER
            .iter()
            .zip(kelp_sound::BANDS)
            .map(|(band, pitch)| {
                let gain = bands[band.which];
                let name = match pitch {
                    1000.. => format!("{}k", pitch / 1000),
                    _ => pitch.to_string(),
                };
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .child(label(format!("{gain:+}"), t.muted).text_size(px(14.0)))
                    .child(
                        self.slider(band, t, cx)
                            .h(px(132.0))
                            .px(px(6.0))
                            .py(px(9.0)),
                    )
                    .child(label(name, t.text).text_size(px(14.0)))
            });
        div().flex().children(columns)
    }

    /// How far past the usual maximum the volume line goes.
    fn louder(&self, t: Theme, cx: &Context<Self>) -> Div {
        div()
            .mt(px(14.0))
            .pt(px(6.0))
            .border_t_1()
            .border_color(t.rule)
            .child(setting(
                "Volume up to",
                "Drag the volume line past its mark for more. High settings sound denser, and loud music harms your hearing.",
                self.choice(
                    "tuner-most",
                    &[
                        ("100%", 100),
                        ("150%", 150),
                        ("200%", 200),
                        ("300%", 300),
                        ("400%", 400),
                    ],
                    self.settings.sound.most,
                    set_most,
                    t,
                    cx,
                ),
                t,
            ))
    }

    /// Sets Equalizer APO up from the installer that came with Kelpline.
    fn set_up_booster(&mut self, installer: PathBuf, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.setting_up, true) {
            return;
        }
        let chosen = self.settings.sound.output.as_ref().map(|o| o.name.clone());
        let work = cx.background_executor().spawn(async move {
            // What Windows uses is ticked as well, for when the chosen one is gone.
            let mut outputs: Vec<String> = chosen.into_iter().collect();
            outputs.extend(kelp_sound::usual_output().filter(|usual| !outputs.contains(usual)));
            apo::set_up(&installer, &outputs)
        });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            this.update(cx, |this, cx| {
                this.setting_up = false;
                this.look_for_booster();
                this.shape_sound(cx);
                this.announce(
                    match done {
                        Done::Ready => "The equaliser is ready for everything you play.",
                        Done::LeftToUser => "Equalizer APO is installed. If you hear no difference, open its Device Selector and tick your headphones or speakers.",
                        Done::Refused => "Nothing was changed.",
                        Done::Failed => "Equalizer APO couldn't be installed. Restarting the PC and trying again can help.",
                    },
                    cx,
                );
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// One press, for those who have Kelpline from its setup.
    fn set_up_offer(&self, installer: PathBuf, t: Theme, cx: &Context<Self>) -> Div {
        let words = match self.setting_up {
            true => {
                "Say yes when Windows asks. A small window opens for a moment, in which your output is ticked for you. If it stays open, tick your headphones or speakers there and press OK. The sound stops for a moment at the end."
            }
            false => {
                "Spotify doesn't let apps change its sound, so Windows has to do it. Equalizer APO adds this to Windows and came with Kelpline. One press sets it up, and Windows asks once if that's all right. Your own files don't need it."
            }
        };
        let press = match self.setting_up {
            true => button("set-up-apo", "Setting it up…", false, t, |_, _, _| {}).opacity(0.6),
            false => button(
                "set-up-apo",
                "Set it up",
                true,
                t,
                cx.listener(move |this, _, _, cx| this.set_up_booster(installer.clone(), cx)),
            ),
        };
        div().child(label(words, t.muted)).child(
            actions()
                .pt(px(12.0))
                .items_center()
                .child(press)
                .child(label(
                    format!("Equalizer APO {VERSION}, by Jonas Dahlinger, free under the GPL 2"),
                    t.muted,
                )),
        )
    }

    /// The same for those who only have the program.
    fn get_offer(&self, t: Theme, cx: &Context<Self>) -> Div {
        div()
            .child(label(
                "Spotify doesn't let apps change its sound, so Windows has to do it. Equalizer APO is a free part that adds this to Windows. Once it is there, everything is done from here. Your own files don't need it.",
                t.muted,
            ))
            .child(
                actions()
                    .pt(px(12.0))
                    .child(button("get-apo", "Get Equalizer APO", true, t, |_, _, cx| {
                        crate::outside::open(EQUALIZER_APO_URL, cx)
                    }))
                    .child(button(
                        "check-apo",
                        "I've installed it",
                        false,
                        t,
                        cx.listener(|this, _, _, cx| {
                            this.look_for_booster();
                            match this.booster {
                                Some(_) => this.shape_sound(cx),
                                None => this.announce("Equalizer APO isn't installed yet.", cx),
                            }
                            cx.notify();
                        }),
                    )),
            )
    }

    /// What to do while nothing on this PC can change the sound.
    fn tuner_help(&self, t: Theme, cx: &Context<Self>) -> Div {
        div()
            .p(px(14.0))
            .rounded(corner(14.0))
            .bg(t.wash(0.08))
            .child(
                label("Not active yet", t.text)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(16.0)),
            )
            .child(match &self.installer {
                Some(installer) => self.set_up_offer(installer.clone(), t, cx),
                None => self.get_offer(t, cx),
            })
            .child(
                label(
                    "Without installing anything: Windows has a simple bass boost of its own. Double-click your headphones or speakers there, open Enhancements and tick Bass Boost.",
                    t.muted,
                )
                .mt(px(14.0)),
            )
            .child(
                actions().pt(px(10.0)).child(button(
                    "windows-sound",
                    "Open Windows' sound settings",
                    false,
                    t,
                    cx.listener(|this, _, _, cx| this.open_windows_sound(cx)),
                )),
            )
    }

    fn open_windows_sound(&mut self, cx: &mut Context<Self>) {
        let opened = std::process::Command::new("control.exe")
            .arg("mmsys.cpl,,0")
            .spawn();
        if opened.is_err() {
            self.announce("Windows' sound settings couldn't be opened.", cx);
        }
    }

    /// The panel over the page, next to the player.
    pub(super) fn tuner_view(
        &self,
        layout: Layout,
        (width, height): (f32, f32),
        t: Theme,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let Tuner::Open(since) = self.tuner else {
            return None;
        };
        let live = self.can_shape();
        let on = self.settings.sound.equaliser;
        let head = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .mb(px(12.0))
            .child(heading("Equaliser", t).flex_1())
            .when(live, |head| {
                head.child(self.switch("equaliser", on, |s, v| s.sound.equaliser = v, t, cx))
            })
            .child(
                icon_button("close-tuner", icon::close, "Close (Escape)", t)
                    .size(px(32.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_tuner(cx);
                    })),
            );
        let body = div()
            .child(head)
            .when(!live, |body| body.child(self.tuner_help(t, cx)))
            .child(match live {
                true => self.curves(t, cx),
                // Only to see what there will be.
                false => div()
                    .mt(px(16.0))
                    .child(label("Ready-made sounds to choose from then:", t.muted).mb(px(8.0)))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_x(px(14.0))
                            .opacity(0.7)
                            .children(CURVES.map(|(name, _)| label(name, t.text))),
                    ),
            })
            .when(live, |body| {
                body.child(
                    div()
                        .mt(px(16.0))
                        .when(!on, |bands| bands.opacity(0.5))
                        .child(self.bands(t, cx)),
                )
                .child(self.louder(t, cx))
            });
        let gap = layout.gap;
        let panel = overlay(t)
            .w(px(WIDTH.min(width - 2.0 * gap)))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.close_tuner(cx);
            }))
            .child(
                // In a low window it scrolls instead of covering the player.
                div()
                    .id("tuner")
                    .relative()
                    .max_h(px((height - STRIP - DOCK - 4.0 * gap - 24.0).max(240.0)))
                    .overflow_y_scroll()
                    .p(px(20.0))
                    .child(body),
            );
        let key = format!("tuner {since:?}");
        let place = div().absolute().right(px(gap + 8.0));
        let place = match shape().player {
            Player::Docked => place.bottom(px(DOCK + gap + 8.0)),
            Player::Floating => place.bottom(px(FLOAT + 24.0 + gap)),
            Player::Top => place.top(px(STRIP + DOCK + 3.0 * gap + 8.0)),
        };
        let placed = place.child(appear(div().child(panel), key));
        Some(deferred(placed).with_priority(1).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_curve_is_its_own_and_within_the_sliders() {
        for (i, (name, curve)) in CURVES.iter().enumerate() {
            assert!(curve.iter().all(|gain| (-12..=12).contains(gain)), "{name}");
            let same = CURVES.iter().filter(|(n, c)| c == curve || n == name);
            assert_eq!(same.count(), 1, "{name}");
            assert_eq!(i == 0, curve.iter().all(|gain| *gain == 0), "{name}");
        }
    }
}
