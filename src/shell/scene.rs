//! What can be drawn behind the panels and beside the cover, besides the drifting light:
//! stars, a horizon, rays, waves and dots, and a record or a tape that turn while music
//! plays. It is all simple shapes, drawn again for each frame.
//!
//! Text lies on top of the backdrops. They only use the colours of the light, which the
//! palette keeps from being too bright to read on. The stars are brighter, but too small
//! to be in the way of a letter.

use std::f32::consts::{PI, TAU};

use gpui::{
    Bounds, ContentMask, Hsla, PathBuilder, Pixels, Point, Window, canvas, fill, point, prelude::*,
    size,
};

use crate::{palette::Palette, settings::Backdrop, theme::Theme};

/// A number between 0 and 1 that is always the same for the same place in a row.
pub(super) fn chance(seed: u32) -> f32 {
    let mut n = seed.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    n = (n ^ (n >> 15)).wrapping_mul(0x85eb_ca6b);
    n = (n ^ (n >> 13)).wrapping_mul(0xc2b2_ae35);
    f64::from(n ^ (n >> 16)) as f32 / u32::MAX as f32
}

/// The room something is drawn in, with places in it as parts of its size.
#[derive(Clone, Copy)]
struct Room {
    at: Point<Pixels>,
    w: f32,
    h: f32,
}

impl Room {
    fn of(bounds: Bounds<Pixels>) -> Self {
        Self {
            at: bounds.origin,
            w: bounds.size.width.into(),
            h: bounds.size.height.into(),
        }
    }

    fn point(self, x: f32, y: f32) -> Point<Pixels> {
        self.at + point(gpui::px(x), gpui::px(y))
    }
}

fn disc(window: &mut Window, centre: Point<Pixels>, radius: f32, color: Hsla) {
    let r = gpui::px(radius);
    let bounds = Bounds::new(centre - point(r, r), size(r * 2.0, r * 2.0));
    window.paint_quad(fill(bounds, color).corner_radii(r));
}

fn ring(window: &mut Window, centre: Point<Pixels>, radius: f32, line: f32, color: Hsla) {
    let r = gpui::px(radius);
    let bounds = Bounds::new(centre - point(r, r), size(r * 2.0, r * 2.0));
    let ring = fill(bounds, gpui::transparent_black())
        .corner_radii(r)
        .border_widths(gpui::px(line))
        .border_color(color);
    window.paint_quad(ring);
}

fn shape(window: &mut Window, corners: &[Point<Pixels>], color: Hsla) {
    let mut path = PathBuilder::fill();
    path.add_polygon(corners, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn stars(window: &mut Window, room: Room, p: &Palette, drift: f32) {
    const STARS: u32 = 130;
    for i in 0..STARS {
        let (x, y) = (chance(i * 3), chance(i * 3 + 1));
        let near = chance(i * 3 + 2);
        // The near ones move a little faster, and each has its own rhythm.
        let x = (x + drift * 0.0016 * (0.3 + near)).fract();
        let bright = 0.55 + 0.45 * (drift * (0.5 + near) + near * 40.0).sin();
        let side = room.w.max(room.h) / 1280.0;
        let color = p.lights[(i % 4) as usize];
        let color = Hsla {
            l: (color.l + 0.3).min(if p.light { 0.5 } else { 0.85 }),
            a: (0.25 + 0.6 * near) * bright,
            ..color
        };
        let at = room.point(x * room.w, y * room.h);
        disc(
            window,
            at,
            (0.7 + 1.3 * near * near) * side.max(0.35),
            color,
        );
    }
}

/// How far down the lines of the ground are, from 0 at the horizon to 1. They come closer.
fn ground_lines(drift: f32) -> impl Iterator<Item = f32> {
    const LINES: usize = 13;
    let on = (drift * 0.35).fract();
    (0..LINES).map(move |i| ((i as f32 + on) / LINES as f32).powf(2.4))
}

fn horizon(window: &mut Window, room: Room, p: &Palette, drift: f32) {
    let Room { w, h, .. } = room;
    let level = h * 0.6;
    let sun = h * 0.27;
    let middle = room.point(w * 0.5, level - sun * 0.35);
    disc(window, middle, sun, p.lights[0].opacity(0.95));
    // The sun is cut into slices that get thicker further down.
    for i in 0..6 {
        let part = i as f32 / 6.0;
        let y = level - sun * 0.75 * (1.0 - part);
        let slice = Bounds::new(
            room.point(w * 0.5 - sun, y),
            size(gpui::px(sun * 2.0), gpui::px(sun * (0.02 + 0.05 * part))),
        );
        window.paint_quad(fill(slice, p.ground));
    }
    let ground = Bounds::new(
        room.point(0.0, level),
        size(gpui::px(w), gpui::px(h - level)),
    );
    window.paint_quad(fill(ground, p.ground));
    let color = p.lights[1];
    let line = (h / 700.0).clamp(0.5, 2.0);
    for part in ground_lines(drift) {
        let y = level + (h - level) * part;
        let bounds = Bounds::new(room.point(0.0, y), size(gpui::px(w), gpui::px(line)));
        window.paint_quad(fill(bounds, color.opacity(0.35 + 0.6 * part)));
    }
    let mut path = PathBuilder::stroke(gpui::px(line));
    for i in -14..=14 {
        let i = i as f32;
        path.move_to(room.point(w * 0.5 + i * w * 0.028, level));
        path.line_to(room.point(w * 0.5 + i * w * 0.16, h));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color.opacity(0.7));
    }
}

fn rays(window: &mut Window, room: Room, p: &Palette, drift: f32) {
    const RAYS: usize = 12;
    let Room { w, h, .. } = room;
    let far = w.hypot(h) * 1.2;
    let (x, y) = (w * 0.5, h * 1.04);
    let step = TAU / RAYS as f32;
    for i in 0..RAYS {
        let from = i as f32 * step + drift * 0.02;
        let end = |angle: f32| room.point(x + angle.cos() * far, y + angle.sin() * far);
        let color = p.lights[i % 2 * 2].opacity(0.55);
        let corners = [room.point(x, y), end(from), end(from + step * 0.5)];
        shape(window, &corners, color);
    }
}

/// How high a wave is at a place along it, around 0 and at most 1.
fn swell(layer: usize, along: f32, drift: f32) -> f32 {
    let layer = layer as f32;
    let slow = drift * (0.16 + 0.05 * layer);
    let one = (along * TAU * (1.1 + 0.35 * layer) + slow + layer * 1.9).sin();
    let two = (along * TAU * (2.3 - 0.3 * layer) - slow * 1.4 + layer).sin();
    0.65 * one + 0.35 * two
}

fn waves(window: &mut Window, room: Room, p: &Palette, drift: f32) {
    const STEPS: usize = 36;
    let Room { w, h, .. } = room;
    for (layer, color) in p.lights.into_iter().enumerate() {
        let level = h * (0.46 + 0.14 * layer as f32);
        let mut path = PathBuilder::fill();
        path.move_to(room.point(0.0, h));
        for i in 0..=STEPS {
            let along = i as f32 / STEPS as f32;
            let y = level + swell(layer, along, drift) * h * 0.055;
            path.line_to(room.point(along * w, y));
        }
        path.line_to(room.point(w, h));
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, color.opacity(0.6));
        }
    }
}

fn dots(window: &mut Window, room: Room, p: &Palette, drift: f32) {
    // As many whatever the window's size, so that a large one isn't more work.
    const ACROSS: f32 = 34.0;
    let step = room.w / ACROSS;
    let down = (room.h / step).ceil() as usize + 1;
    for row in 0..down {
        for column in 0..=ACROSS as usize {
            let x = (column as f32 + if row % 2 == 0 { 0.0 } else { 0.5 }) * step;
            let y = row as f32 * step;
            // They grow towards a corner, and a slow wave goes through them.
            let part = (x / room.w * 0.45 + y / room.h * 0.55).min(1.0);
            let wave = 0.5 + 0.5 * (part * 9.0 - drift * 0.5).sin();
            let radius = step * (0.05 + 0.3 * part * (0.6 + 0.4 * wave));
            let color = p.lights[(row + column) % 3];
            disc(window, room.point(x, y), radius, color.opacity(0.7));
        }
    }
}

/// What is behind the panels, as large as what it is put in. `None` when the light alone
/// is wanted.
pub(super) fn backdrop(which: Backdrop, p: Palette, drift: f32) -> Option<impl IntoElement> {
    let draw = match which {
        Backdrop::Light => return None,
        Backdrop::Stars => stars,
        Backdrop::Horizon => horizon,
        Backdrop::Rays => rays,
        Backdrop::Waves => waves,
        Backdrop::Dots => dots,
    };
    let scene = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                window.paint_layer(|window| draw(window, Room::of(bounds), &p, drift));
            });
        },
    );
    Some(scene.absolute().size_full())
}

/// Where a record or a tape is, noted by the card so that it can be drawn while it turns.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Turns {
    #[default]
    Nothing,
    /// The room beside the cover, out of which the record looks.
    Record(Bounds<Pixels>),
    /// The window of a tape.
    Tape(Bounds<Pixels>),
}

/// The part of the record that looks out from behind the cover. `cover` is its left edge.
fn record(window: &mut Window, seen: Bounds<Pixels>, t: Theme, drift: f32) {
    let tall = f32::from(seen.size.height);
    let radius = tall * 0.475;
    let centre = point(
        seen.right() - gpui::px(radius),
        seen.top() + seen.size.height / 2.0,
    );
    window.with_content_mask(Some(ContentMask { bounds: seen }), |window| {
        window.paint_layer(|window| {
            let black = gpui::hsla(t.signal.h, 0.12, 0.055, 1.0);
            disc(window, centre, radius, black);
            for i in 0..9 {
                let part = 0.97 - i as f32 * 0.058;
                let strength = if i % 4 == 0 { 0.16 } else { 0.07 };
                ring(
                    window,
                    centre,
                    radius * part,
                    1.0,
                    gpui::white().opacity(strength),
                );
            }
            // Light on the grooves shows that it turns.
            for (turn, wide, strength) in
                [(0.0, 0.17, 0.2), (PI, 0.12, 0.13), (PI * 0.6, 0.05, 0.1)]
            {
                let angle = drift * 1.9 + turn;
                let end = |angle: f32| {
                    let r = radius * 0.985;
                    centre + point(gpui::px(angle.cos() * r), gpui::px(angle.sin() * r))
                };
                let steps: Vec<Point<Pixels>> = std::iter::once(centre)
                    .chain((0..=4).map(|i| end(angle - wide + wide * 0.5 * i as f32)))
                    .collect();
                shape(window, &steps, gpui::white().opacity(strength));
            }
            disc(window, centre, radius * 0.34, t.signal);
        });
    });
}

/// How much tape is on each reel, from 0 to 1, by how much was played.
fn reels(played: f32) -> [f32; 2] {
    // What is wound on a reel is an area, so it grows more slowly the more there is.
    [(1.0 - played).max(0.0).sqrt(), played.max(0.0).sqrt()]
}

fn tape(window: &mut Window, seen: Bounds<Pixels>, t: Theme, drift: f32, played: f32) {
    let tall = f32::from(seen.size.height);
    let hub = tall * 0.24;
    let most = tall * 0.62;
    window.with_content_mask(Some(ContentMask { bounds: seen }), |window| {
        window.paint_layer(|window| {
            for (i, full) in reels(played).into_iter().enumerate() {
                let x = seen.left() + seen.size.width * if i == 0 { 0.24 } else { 0.76 };
                let centre = point(x, seen.top() + seen.size.height / 2.0);
                let brown = gpui::hsla(0.06, 0.3, 0.13, 1.0);
                disc(window, centre, hub + (most - hub) * full, brown);
                disc(window, centre, hub, gpui::hsla(0.1, 0.1, 0.9, 1.0));
                for tooth in 0..6 {
                    let angle = drift * 1.7 + tooth as f32 * TAU / 6.0;
                    let r = hub * 0.66;
                    let at = centre + point(gpui::px(angle.cos() * r), gpui::px(angle.sin() * r));
                    disc(window, at, hub * 0.17, t.ink);
                }
                disc(window, centre, hub * 0.3, t.ink);
            }
        });
    });
}

/// Draws what turns, a little further on than the last time.
pub(super) fn turn(window: &mut Window, what: Turns, t: Theme, drift: f32, played: f32) {
    match what {
        Turns::Nothing => {}
        Turns::Record(seen) => record(window, seen, t, drift),
        Turns::Tape(seen) => tape(window, seen, t, drift, played),
    }
}

/// How tall each bar of a song's line is, from 0 to 1. It is made up from the song's
/// address, so a song always has the same one. Nobody measures the song for it.
pub(super) fn outline(uri: &str, bars: usize) -> impl Iterator<Item = f32> {
    let seed = uri
        .bytes()
        .fold(7u32, |seed, b| seed.wrapping_mul(31).wrapping_add(b.into()));
    // Loud and quiet stretches, with a little of everything in between.
    let at = move |place: f32, salt: u32| {
        let (low, part) = (place.floor(), place.fract());
        let of = |i: f32| chance(seed.wrapping_add(salt).wrapping_add(i as u32));
        of(low) + (of(low + 1.0) - of(low)) * part
    };
    (0..bars).map(move |i| {
        let along = i as f32 / bars.max(1) as f32;
        let whole = at(along * 9.0, 0) * 0.55 + at(along * 47.0, 1000) * 0.25;
        let ends = (along * 14.0).min((1.0 - along) * 14.0).min(1.0);
        ((whole + chance(seed.wrapping_add(5000 + i as u32)) * 0.35) * (0.35 + 0.65 * ends))
            .clamp(0.12, 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_keeps_its_outline_and_others_have_their_own() {
        let of = |uri: &str| outline(uri, 90).collect::<Vec<_>>();
        let one = of("spotify:track:made1");
        assert_eq!(one, of("spotify:track:made1"));
        assert_ne!(one, of("spotify:track:made2"));
        assert!(one.iter().all(|tall| (0.12..=1.0).contains(tall)));
        // It goes up and down enough to be seen.
        let (low, high) = one
            .iter()
            .fold((1.0f32, 0.0f32), |(l, h), v| (l.min(*v), h.max(*v)));
        assert!(high - low > 0.35, "{low} {high}");
        assert_eq!(outline("", 0).count(), 0);
    }

    #[test]
    fn the_tape_goes_from_one_reel_to_the_other() {
        assert_eq!(reels(0.0), [1.0, 0.0]);
        assert_eq!(reels(1.0), [0.0, 1.0]);
        let [left, right] = reels(0.5);
        assert!((left - right).abs() < 1e-6 && left > 0.7);
        // A place past the end does no harm.
        assert_eq!(reels(1.2)[0], 0.0);
    }

    #[test]
    fn what_moves_stays_where_it_belongs() {
        for drift in [0.0, 3.7, 1200.0, 90_000.0] {
            let lines: Vec<f32> = ground_lines(drift).collect();
            assert!(lines.iter().all(|part| (0.0..=1.0).contains(part)));
            assert!(lines.is_sorted());
            for layer in 0..4 {
                for along in 0..=20 {
                    let high = swell(layer, along as f32 / 20.0, drift);
                    assert!(high.abs() <= 1.0);
                }
            }
        }
        assert!((0..500).all(|i| (0.0..=1.0).contains(&chance(i))));
    }
}
