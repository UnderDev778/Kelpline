//! Turns each step of the mouse wheel into a short glide. The step is caught
//! before anything sees it, and handed on as small moves, one for each refresh of
//! the screen. Touchpads already send small moves, which pass through untouched.

use std::{cell::RefCell, rc::Rc, time::Instant};

use gpui::{
    DispatchPhase, IntoElement, MouseDownEvent, PlatformInput, ScrollDelta, ScrollEvent,
    ScrollSource, TouchPhase, Window, canvas, point, prelude::*, px,
};

use super::view::Measured;

/// How far one line of the wheel goes. Windows sends three lines for each step
/// unless the user chose otherwise, which makes a step 100 pixels.
const LINE: f32 = 100.0 / 3.0;
/// Four fifths of the way takes a tenth of a second.
const EASE: f32 = 16.0;

#[derive(Default)]
pub(super) struct Glide {
    /// How far there is still to go.
    left: f32,
    /// What has been covered but not handed on, always less than a pixel.
    owed: f32,
    /// When it last moved, or `None` at rest.
    last: Option<Instant>,
}

impl Glide {
    /// Adds to the way ahead. Returns whether this sets it off.
    fn push(&mut self, distance: f32, now: Instant) -> bool {
        // Turning the wheel back takes effect at once.
        if self.left * distance < 0.0 {
            self.stop();
        }
        self.left += distance;
        let resting = self.last.is_none();
        self.last.get_or_insert(now);
        resting
    }

    fn stop(&mut self) {
        self.left = 0.0;
        self.owed = 0.0;
    }

    /// How far to move by now, or `None` when it has arrived. Moves are whole
    /// multiples of `pixel`, which keeps text sharp.
    fn step(&mut self, now: Instant, pixel: f32) -> Option<f32> {
        if self.left == 0.0 {
            self.last = None;
            return None;
        }
        let last = self.last.replace(now).unwrap_or(now);
        let passed = (now - last).as_secs_f32().min(0.05);
        let mut part = self.left * (1.0 - (-EASE * passed).exp());
        if (self.left - part).abs() < pixel / 2.0 {
            part = self.left;
        }
        self.left -= part;
        self.owed += part;
        let by = (self.owed / pixel).round() * pixel;
        self.owed -= by;
        Some(by)
    }
}

/// Listens for the wheel over the whole window.
pub(super) fn smooth_wheel(
    glide: &Rc<RefCell<Glide>>,
    volume: Measured,
) -> impl IntoElement + use<> {
    let glide = glide.clone();
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            // A click lands on what is under the pointer, so everything holds still.
            window.on_mouse_event({
                let glide = glide.clone();
                move |_: &MouseDownEvent, phase, _, _| {
                    if phase == DispatchPhase::Capture {
                        glide.borrow_mut().stop();
                    }
                }
            });
            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                let ScrollDelta::Lines(lines) = event.delta else {
                    return;
                };
                let vertical = lines.x == 0.0 && lines.y != 0.0;
                let on_volume = volume.get().contains(&event.position);
                let plain = !vertical || on_volume || cx.reduce_motion();
                if phase != DispatchPhase::Capture || plain {
                    return;
                }
                cx.stop_propagation();
                let set_off = glide.borrow_mut().push(lines.y * LINE, Instant::now());
                if set_off {
                    follow(glide.clone(), window);
                }
            });
        },
    )
    .absolute()
}

/// Moves on with every refresh of the screen until the glide has arrived.
fn follow(glide: Rc<RefCell<Glide>>, window: &Window) {
    window.on_next_frame(move |window, cx| {
        let pixel = 1.0 / window.scale_factor();
        let step = glide.borrow_mut().step(Instant::now(), pixel);
        let Some(by) = step else { return };
        if by != 0.0 {
            let event = ScrollEvent {
                position: window.mouse_position(),
                delta: ScrollDelta::Pixels(point(px(0.0), px(by))),
                modifiers: window.modifiers(),
                touch_phase: TouchPhase::Moved,
                source: ScrollSource::Pointer,
            };
            window.dispatch_event(PlatformInput::Scroll(event), cx);
        }
        follow(glide, window);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Every move until it arrives, on a screen of this rate.
    fn moves(glide: &mut Glide, start: Instant, rate: u32, pixel: f32) -> Vec<f32> {
        (1..)
            .map_while(|i| glide.step(start + Duration::from_secs(1) * i / rate, pixel))
            .collect()
    }

    #[test]
    fn a_step_glides_the_whole_way_in_whole_pixels() {
        for (rate, pixel) in [(60, 1.0), (180, 1.0), (120, 1.0 / 1.5)] {
            let (mut glide, start) = (Glide::default(), Instant::now());
            assert!(glide.push(-60.0, start));
            let moves = moves(&mut glide, start, rate, pixel);
            let far: f32 = moves.iter().sum();
            assert!((far + 60.0).abs() < 0.01, "{far} at {rate} Hz");
            assert!(moves.iter().all(|m| *m <= 0.0));
            let whole = |m: &f32| (m / pixel - (m / pixel).round()).abs() < 0.001;
            assert!(moves.iter().all(whole), "{moves:?}");
            let took = moves.len() as f32 / rate as f32;
            assert!((0.15..0.4).contains(&took), "{took} s at {rate} Hz");
        }
    }

    #[test]
    fn steps_add_up_and_turning_back_is_immediate() {
        let (mut glide, start) = (Glide::default(), Instant::now());
        assert!(glide.push(-60.0, start));
        assert!(!glide.push(-60.0, start), "it is already on its way");
        assert!(!glide.push(20.0, start));
        let far: f32 = moves(&mut glide, start, 60, 1.0).iter().sum();
        assert_eq!(far, 20.0);
        // Having arrived, the next step sets it off again.
        assert!(glide.push(-60.0, start));
        glide.stop();
        assert_eq!(glide.step(start, 1.0), None);
    }
}
