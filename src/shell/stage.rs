//! What moves with the music: the light, the line and the beat. They are drawn up
//! to 120 times a second, around panes that GPUI reuses until they change.

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    App, Bounds, BoxShadow, ContentMask, Context, Div, Entity as Handle, FocusHandle, IntoElement,
    KeyDownEvent, MouseDownEvent, Render, Window, WindowBounds, WindowControlArea, canvas, div,
    fill, point, prelude::*, size,
};

use kelp_windows::memory;

use super::{
    Backward, Equaliser, Escape, FocusSearch, Forward, GoBack, GoHome, Like, Louder, MiniPlayer,
    Mute, NextSong, OpenLyrics, OpenOptions, OpenQueue, PreviousSong, Quieter, Quit, Repeat, Shell,
    Shuffle, TogglePlay,
    browse::Place,
    glide::{Glide, smooth_wheel},
    lyrics::between,
    scene::{self, outline, turn},
    view::{FLOAT, Layout, STRIP},
};
use crate::{
    palette::Palette,
    player::now_ms,
    settings::{Frames, Line, Movement, OnClose, Player, Spot},
    shape::{corner as corner_of, font, make_room, px, shape},
    theme::Theme,
};
/// How fast each bar of the beat moves, and where it starts.
const BEAT: [(f32, f32); 4] = [(2.1, 0.2), (3.3, 1.7), (2.7, 3.1), (3.9, 4.4)];

/// The least time between two drawings. Faster screens skip a fixed number of
/// refreshes, so the drawings stay evenly spaced.
fn least_gap(frames: Frames) -> f32 {
    match frames {
        Frames::UpTo60 => 1.0 / 60.0,
        Frames::UpTo120 => 1.0 / 120.0,
        Frames::Screen => 0.0,
    }
}

/// Counts the screen's refreshes and says which ones to draw on.
struct Pulse {
    /// Seconds between refreshes, averaged.
    refresh: f32,
    last: Option<Instant>,
    skipped: u32,
    /// Whether the next refresh is already being waited for.
    waiting: bool,
}

impl Default for Pulse {
    fn default() -> Self {
        Self {
            refresh: 1.0 / 60.0,
            last: None,
            skipped: 0,
            waiting: false,
        }
    }
}

impl Pulse {
    /// Notes a refresh. Returns whether to draw on it.
    fn beat(&mut self, now: Instant, least_gap: f32) -> bool {
        if let Some(last) = self.last.replace(now) {
            let passed = (now - last).as_secs_f32();
            // Anything longer is a pause, not a refresh.
            if passed < 0.05 {
                self.refresh += (passed - self.refresh) * 0.05;
            }
        }
        let every = (least_gap / self.refresh - 0.1).ceil().max(1.0) as u32;
        self.skipped += 1;
        let draw = self.skipped >= every;
        if draw {
            self.skipped = 0;
        }
        draw
    }
}

#[derive(Default)]
struct Motion {
    /// Seconds of music that the light has drifted for.
    drift: f32,
    /// From 0 at rest to 1 at full speed, so motion starts and stops gently.
    pace: f32,
    last: Option<Instant>,
}

impl Motion {
    /// Moves everything on to `now`. Returns whether another frame is needed.
    fn advance(&mut self, moving: bool, now: Instant) -> bool {
        // After a rest, motion picks up where it was instead of jumping ahead.
        let passed = self
            .last
            .map_or(0.0, |last| (now - last).as_secs_f32().min(0.1));
        let target = if moving { 1.0 } else { 0.0 };
        self.pace += (target - self.pace) * (1.0 - (-6.0 * passed).exp());
        if (self.pace - target).abs() < 0.01 {
            self.pace = target;
        }
        self.drift += self.pace * passed;
        let again = moving || self.pace > 0.0;
        self.last = again.then_some(now);
        again
    }
}

pub struct Stage {
    /// Whether the user is in another window.
    away: bool,
    shell: Handle<Shell>,
    motion: Motion,
    pulse: Pulse,
    glide: Rc<RefCell<Glide>>,
    /// Whether the user is moving between controls with Tab, so that Space
    /// presses the control instead of pausing the music.
    tabbing: bool,
    /// Holds the keyboard whenever no control does. Without it, shortcuts would
    /// only work after something was clicked.
    focus: FocusHandle,
}

/// How often leftovers in memory are looked for.
const LOOK: Duration = Duration::from_secs(4);
const AFTER_START: Duration = Duration::from_secs(5);
/// What is handed back may be written to the disk, so it has to be worth it: how much
/// has come together, and how long the last time is ago.
const LEFT_OVER: (usize, Duration) = (3 << 20, Duration::from_secs(20));
/// The same while the user is in another window.
const LEFT_OVER_AWAY: (usize, Duration) = (2 << 20, Duration::from_secs(10));
/// What the least is on one page says nothing about the next, so it is found out again.
const FORGOTTEN: Duration = Duration::from_secs(45);
/// How many looks at Kelpline there are for one at the players it started.
const FAMILY_LOOK: u32 = 2;
/// Nobody should notice it, so not while the user is doing something here.
const UNTOUCHED: Duration = Duration::from_secs(3);

/// Gives memory back to Windows whenever leftovers have come together, such as those of
/// pages that were looked at.
async fn tidy(this: gpui::WeakEntity<Stage>, cx: &mut gpui::AsyncApp) {
    // Starting up takes more memory than running does.
    cx.background_executor().timer(AFTER_START).await;
    let (mut least, mut last) = (0, None::<Instant>);
    let (mut family, mut turn) = (memory::Family::default(), 0u32);
    let mut was_away = false;
    while let Ok(away) = this.read_with(cx, |this, _| this.away) {
        let left = away && !was_away;
        was_away = away;
        if left {
            (least, last) = (0, None);
        } else if last.is_some_and(|last| last.elapsed() > FORGOTTEN) {
            least = 0;
        }
        let (enough, pause) = if away { LEFT_OVER_AWAY } else { LEFT_OVER };
        let due = last.is_none_or(|last| last.elapsed() > pause);
        let calm = away || memory::untouched() > UNTOUCHED;
        if due && calm && memory::in_use() > least + enough {
            cx.background_spawn(async { memory::rest() }).await;
            // What is in constant use comes back at once, and is the least there can be.
            cx.background_executor().timer(LOOK).await;
            (least, last) = (memory::in_use(), Some(Instant::now()));
        }
        // The covers that came since the last look are on the graphics card by now.
        let done = this.update(cx, |this, cx| {
            this.shell.read(cx).pictures.borrow_mut().rest();
            this.shell.update(cx, |shell, cx| shell.notice_booster(cx));
        });
        if done.is_err() {
            return;
        }
        turn += 1;
        if turn.is_multiple_of(FAMILY_LOOK) {
            // Spotify's players take most of the memory and never give any back.
            let tidied = cx.background_spawn(async move {
                family.tidy(away);
                family
            });
            family = tidied.await;
        }
        cx.background_executor().timer(LOOK).await;
    }
}

impl Stage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let shell = cx.new(Shell::new);
        shell.update(cx, |shell, cx| shell.attach(window, cx));
        cx.spawn(async move |this, cx| tidy(this, cx).await)
            .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            this.away = !window.is_window_active();
            let away = this.away;
            this.shell.update(cx, |shell, _| {
                shell.small_rests(away);
                shell.speakers.away = away;
            });
        })
        .detach();
        cx.observe_window_bounds(window, |this, window, cx| {
            let (bounds, maximised) = match window.window_bounds() {
                WindowBounds::Windowed(b) => (b, false),
                WindowBounds::Maximized(b) => (b, true),
                WindowBounds::Fullscreen(_) => return,
            };
            let spot = Spot {
                x: bounds.origin.x.into(),
                y: bounds.origin.y.into(),
                width: bounds.size.width.into(),
                height: bounds.size.height.into(),
                maximised,
            };
            this.shell.update(cx, |shell, cx| {
                shell.settings.window = Some(spot);
                shell.save_soon(cx);
            });
        })
        .detach();
        let closing = shell.clone();
        window.on_window_should_close(cx, move |window, cx| {
            match closing.read(cx).settings.habits.on_close {
                OnClose::Quit => true,
                OnClose::Minimise => {
                    window.minimize_window();
                    false
                }
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.on_focus_lost(window, |this, window, cx| {
            window.focus(&this.focus, cx);
        })
        .detach();
        Self {
            shell,
            away: false,
            motion: Motion::default(),
            pulse: Pulse::default(),
            glide: Rc::default(),
            tabbing: false,
            focus,
        }
    }

    /// Draws again on the next refresh that is due.
    fn draw_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pulse.waiting {
            return;
        }
        self.pulse.waiting = true;
        cx.on_next_frame(window, |this, window, cx| {
            this.pulse.waiting = false;
            let gap = least_gap(this.shell.read(cx).settings.look.frames);
            if this.pulse.beat(Instant::now(), gap) {
                cx.notify();
            } else {
                this.draw_again(window, cx);
            }
        });
    }

    /// Soft light in the song's colours.
    fn lights(&self, p: Palette, w: f32, h: f32) -> impl Iterator<Item = Div> {
        let drift = self.motion.drift;
        [
            (0.12, 0.10, 0.44, 0.031, 0.80),
            (0.36, 0.86, 0.46, 0.023, 0.75),
            (0.88, 0.08, 0.50, 0.019, 0.85),
            (0.90, 0.90, 0.36, 0.027, 0.60),
        ]
        .into_iter()
        .zip(p.lights)
        .map(move |((x, y, side, speed, strength), color)| {
            let turn = drift * speed * std::f32::consts::TAU + x * 9.0;
            let side = side * w.max(h);
            div()
                .absolute()
                .left(px(x * w - side / 2.0 + turn.sin() * w * 0.07))
                .top(px(y * h - side / 2.0 + turn.cos() * h * 0.08))
                .size(px(side))
                .rounded_full()
                .shadow(vec![
                    BoxShadow::new(px(0.0), px(0.0), color.opacity(strength))
                        .blur_radius(px(side * 0.2)),
                ])
        })
    }

    /// The played part of the line and the beat, at the places the page noted.
    fn marks(&self, t: Theme, cx: &App) -> impl IntoElement {
        let shell = self.shell.read(cx);
        let played = shell
            .now
            .progress(now_ms())
            .map_or(0.0, |(at, length)| (at / length).clamp(0.0, 1.0) as f32);
        // The welcome covers all of it.
        let hidden = shell.welcome.is_some();
        let line = shell.line_place.clone();
        let beats = shell.beat_places.clone();
        let turns = shell.turns.clone();
        let turning = shell.turns_shown.get() && !hidden;
        let song = shell.now.item().map(|item| item.uri.clone());
        let page = shell.page_place.clone();
        let Motion { drift, pace, .. } = self.motion;
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                if hidden {
                    return;
                }
                if turning {
                    turn(window, turns.get(), t, drift, played);
                }
                // The beat scrolls out of the page like the rest of its row, and
                // under a player that floats over it.
                let mut bounds = page.get();
                if shape().player == Player::Floating {
                    bounds.size.height -= px(FLOAT + 22.0);
                }
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    for place in beats.borrow().iter() {
                        for (i, (speed, start)) in BEAT.into_iter().enumerate() {
                            let tall = 5.0 + pace * (6.0 + 6.0 * (drift * speed + start).sin());
                            let corner =
                                point(place.left() + px(i as f32 * 7.0), place.bottom() - px(tall));
                            let bar = Bounds::new(corner, size(px(4.0), px(tall)));
                            window.paint_quad(fill(bar, t.signal).corner_radii(px(2.0)));
                        }
                    }
                });
                let place = line.get();
                let width = place.size.width * played;
                let (tall, side) = match shape().line {
                    Line::Bar => (px(6.0), px(12.0)),
                    Line::Thin => (px(2.0), px(8.0)),
                    Line::Wave => {
                        return bars(window, place, played, song.as_deref(), t);
                    }
                    Line::Blocks => return bars(window, place, played, None, t),
                };
                let corner = point(place.left(), place.center().y - tall / 2.0);
                let done = Bounds::new(corner, size(width, tall));
                let round = (tall / 2.0).min(width / 2.0);
                window.paint_quad(fill(done, t.flow(90.0)).corner_radii(round));
                if place.size.width > gpui::px(0.0) && played > 0.0 {
                    let corner = point(
                        place.left() + width - side / 2.0,
                        place.center().y - side / 2.0,
                    );
                    let knob = Bounds::new(corner, size(side, side));
                    window.paint_quad(fill(knob, t.signal).corner_radii(side / 2.0));
                }
            },
        )
        .absolute()
        .size_full()
    }
}

/// The song's line as many small bars. With a song they have the heights that belong to
/// it, and without one they are blocks of the same size.
fn bars(
    window: &mut Window,
    place: Bounds<gpui::Pixels>,
    played: f32,
    song: Option<&str>,
    t: Theme,
) {
    let blocks = song.is_none() && shape().line == Line::Blocks;
    let (wide, apart, most) = match blocks {
        true => (10.0, 3.0, 10.0),
        false => (3.0, 2.0, 22.0),
    };
    let step = px(wide + apart);
    let count = (place.size.width / step).floor() as usize;
    let mut heights = outline(song.unwrap_or_default(), count);
    for i in 0..count {
        // Without a song it is a flat line of dots.
        let part = match (blocks, song, heights.next()) {
            (true, ..) => 1.0,
            (_, Some(_), Some(part)) => part,
            _ => 0.14,
        };
        let along = (i as f32 + 0.5) / count as f32;
        let color = match along <= played {
            true => between(t.second, t.signal, along / played.max(0.01)),
            false => t.wash(0.2),
        };
        let tall = px((most * part).max(3.0));
        let corner = point(
            place.left() + step * i as f32,
            place.center().y - tall / 2.0,
        );
        let bar = Bounds::new(corner, size(px(wide), tall));
        let round = if blocks { corner_of(2.0) } else { px(1.5) };
        window.paint_quad(fill(bar, color).corner_radii(round));
    }
}

/// Where the wheel changes the volume instead of scrolling.
fn shell_volume_place(shell: &Handle<Shell>, cx: &App) -> super::view::Measured {
    shell.read(cx).volume_place.clone()
}

impl Render for Stage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let shell = self.shell.read(cx);
        make_room(matches!(shell.place, Place::Options(_)));
        let backdrop = shell.settings.look.backdrop;
        let (palette, fading) = shell.colours.at(now);
        let look = &shell.settings.look;
        let wanted = shell.now.is_playing() || look.always_drift;
        let moving = wanted && look.movement == Movement::Full && window.is_window_active();
        if fading {
            window.request_animation_frame();
        }
        if self.motion.advance(moving, now) {
            self.draw_again(window, cx);
        }
        let t = Theme::from(palette);
        let view = window.viewport_size();
        let scale = shape().scale;
        let (width, height) = (
            f32::from(view.width) / scale,
            f32::from(view.height) / scale,
        );
        let layout = Layout::of(width);
        let volume_place = shell_volume_place(&self.shell, cx);
        let strip = self.shell.update(cx, |shell, cx| {
            shell.strip(layout, t, cx).into_any_element()
        });

        macro_rules! on {
            ($root:expr, $($action:ident => |$shell:ident, $cx:ident| $run:expr;)*) => {
                $root$(.on_action(cx.listener(|this, _: &$action, _, cx| {
                    this.shell.update(cx, |$shell, $cx| $run);
                })))*
            };
        }
        let root = div()
            .key_context("Kelpline")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                let held = e.keystroke.modifiers;
                if e.keystroke.key != "tab" || held.control || held.alt {
                    return;
                }
                this.tabbing = true;
                match held.shift {
                    true => window.focus_prev(cx),
                    false => window.focus_next(cx),
                }
                cx.stop_propagation();
            }))
            .capture_any_mouse_down(
                cx.listener(|this, _: &MouseDownEvent, _, _| this.tabbing = false),
            )
            .on_action(cx.listener(|this, _: &TogglePlay, window, cx| {
                // Space presses what was chosen with Tab.
                let chosen = window.focused(cx).is_some_and(|focus| focus != this.focus);
                if this.tabbing && chosen {
                    return cx.propagate();
                }
                this.shell.update(cx, |shell, cx| shell.toggle_play(cx));
            }))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                this.shell
                    .update(cx, |shell, cx| shell.focus_search(window, cx))
            }))
            .on_action(cx.listener(|_, _: &Quit, _, cx| cx.quit()));
        let root = on!(root,
            GoBack => |shell, cx| shell.go_back(cx);
            GoHome => |shell, cx| shell.go_home(cx);
            OpenOptions => |shell, cx| shell.open_options(cx);
            OpenQueue => |shell, cx| shell.open_queue(cx);
            OpenLyrics => |shell, cx| shell.open_lyrics(cx);
            NextSong => |shell, _cx| shell.skip(true);
            PreviousSong => |shell, _cx| shell.skip(false);
            Forward => |shell, _cx| shell.seek_step(true);
            Backward => |shell, _cx| shell.seek_step(false);
            Louder => |shell, cx| shell.change_level(true, cx);
            Quieter => |shell, cx| shell.change_level(false, cx);
            Mute => |shell, cx| shell.toggle_mute(cx);
            Shuffle => |shell, _cx| shell.toggle_shuffle();
            Repeat => |shell, _cx| shell.next_repeat();
            Like => |shell, cx| shell.toggle_like(cx);
            MiniPlayer => |shell, cx| shell.toggle_mini(cx);
            Equaliser => |shell, cx| shell.toggle_tuner(cx);
            Escape => |shell, cx| shell.close_menu(cx) || shell.close_tuner(cx);
        );
        root.relative()
            .size_full()
            .overflow_hidden()
            .bg(t.ink)
            .text_color(t.text)
            .font_family(font())
            .children(self.lights(palette, width, height))
            .children(scene::backdrop(backdrop, palette, self.motion.drift))
            // Reused views drop their window buttons and drag areas, so those
            // belong here and in the strip at the top.
            .child(
                div()
                    .absolute()
                    .size_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(self.shell.clone())
            .child(self.marks(t, cx))
            .child(smooth_wheel(&self.glide, volume_place))
            .child(
                div()
                    .absolute()
                    .top(px(layout.gap))
                    .left(px(layout.gap))
                    .right(px(layout.gap))
                    .h(px(STRIP))
                    .child(strip),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs for `seconds` at a frame rate, and returns the last answer.
    fn run(motion: &mut Motion, clock: &mut Instant, moving: bool, fps: u32, seconds: f32) -> bool {
        let mut again = false;
        for _ in 0..(fps as f32 * seconds) as u32 {
            *clock += Duration::from_secs(1) / fps;
            again = motion.advance(moving, *clock);
        }
        again
    }

    #[test]
    fn motion_is_the_same_at_any_frame_rate_and_ends() {
        let drifts = [60, 120, 180].map(|fps| {
            let mut motion = Motion::default();
            let mut clock = Instant::now();
            assert!(run(&mut motion, &mut clock, true, fps, 4.0));
            assert!(!run(&mut motion, &mut clock, false, fps, 2.0));
            motion.drift
        });
        assert!(drifts[0] > 3.5);
        assert!((drifts[0] - drifts[2]).abs() < 0.05, "{drifts:?}");
    }

    #[test]
    fn fast_screens_are_drawn_on_evenly_and_at_most_120_times_a_second() {
        for (screen, drawn) in [(60, 60), (120, 120), (144, 72), (180, 90), (240, 120)] {
            let (mut pulse, gap) = (Pulse::default(), least_gap(Frames::UpTo120));
            let start = Instant::now();
            // Refreshes are noticed up to half a millisecond late.
            let mut beat = |i: u32| {
                let late = Duration::from_micros(u64::from(i * 7919 % 500));
                pulse.beat(start + Duration::from_secs(1) * i / screen + late, gap)
            };
            (0..screen).for_each(|i| {
                beat(i);
            });
            let second: Vec<bool> = (screen..2 * screen).map(&mut beat).collect();
            assert_eq!(second.iter().filter(|d| **d).count(), drawn, "{screen} Hz");
            let every = screen as usize / drawn;
            assert!(
                second.windows(every).all(|w| w.contains(&true)),
                "{screen} Hz"
            );
        }
    }
}
