//! The words of the song, which glow as they are sung. Only the line that is sung moves,
//! and only while the page is looked at, so this costs little.

use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, Hsla, ScrollEvent, SharedString,
    StyledText, WrapBoundary, canvas, div, linear_color_stop, linear_gradient, point, prelude::*,
};
use kelp_spotify::{
    lyrics::{self, Line, Lyrics},
    soloist::protocol::Command,
};

use super::{
    Frame, Shell,
    browse::{Place, tip},
    search::lyrics_of,
    view::{actions, artists_of, button, label, title, title_of},
};
use crate::{
    player::now_ms,
    settings::Movement,
    shape::{corner, px, title_font},
    theme::Theme,
};

const SIZE: f32 = 31.0;
const TALL: f32 = 40.0;
const GAP: f32 = 9.0;
/// How far down the page the sung line is.
const FOCUS: f32 = 0.4;
/// Time between two drawings while the words light up, and while nobody looks.
const FRAME: Duration = Duration::from_millis(16);
const FRAME_AWAY: Duration = Duration::from_millis(500);
/// How long the page stays where the user has scrolled it to.
const LEFT_ALONE: Duration = Duration::from_secs(4);
/// The page goes to a line a little early, as people read ahead. The words wait for their
/// time.
const EARLY_MS: f64 = 260.0;
/// How far out of sight lines are still laid out.
const SPARE: f32 = 120.0;
/// How long a line takes to go dark after it was sung, and a word to calm down.
const FADE_MS: f64 = 700.0;
const CALM_MS: f64 = 900.0;
/// The glow is the text itself, drawn faintly this many times around its place, up to this
/// far away.
const COPIES: u32 = 42;
const FARTHEST: f32 = 15.0;
/// How strong the copies in the middle are.
const GLOW: f32 = 0.2;
/// One press on the timing, and the furthest it goes.
const STEP_MS: i32 = 100;
const MOST_MS: i32 = 3000;
/// A pause that is long enough to be shown.
const PAUSE_MS: f64 = 2500.0;
const DOTS: &str = "\u{2022}  \u{2022}  \u{2022}";

#[derive(Default)]
enum Found {
    #[default]
    Nothing,
    Loading,
    Timed(Vec<Line>),
    Plain(Vec<SharedString>),
    Silent(SharedString),
}

#[derive(Default)]
pub(super) struct Verses {
    /// The song that these are for.
    song: String,
    found: Found,
    /// How tall each line is, as long ones take two rows.
    heights: Rc<RefCell<Vec<f32>>>,
    room: Rc<Cell<f32>>,
    /// How wide the page is, and how wide it was when all lines were measured.
    wide: Rc<Cell<f32>>,
    measured: Rc<Cell<f32>>,
    /// The place in the text that is at the focus.
    at: f32,
    /// The place in the song in milliseconds. It follows what the player says, without its
    /// small jumps.
    clock: f64,
    drawn: Option<Instant>,
    /// When the user last scrolled.
    scrolled: Option<Instant>,
    running: bool,
}

/// From 0 to 1 without a hard start or end.
fn ease(part: f32) -> f32 {
    let part = part.clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// The line that is sung at this time.
fn line_at(lines: &[Line], ms: f64) -> Option<usize> {
    lines
        .partition_point(|line| line.at_ms as f64 <= ms)
        .checked_sub(1)
}

/// How far a part of a line is lit, from 0 to 1, and how strongly it glows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lit {
    len: usize,
    light: f32,
    glow: f32,
}

/// The light on a line at this time. It goes through each word letter by letter, for as
/// long as the word is sung.
fn light_on(line: &Line, ms: f64) -> Vec<Lit> {
    let mut parts: Vec<Lit> = Vec::new();
    let mut add = |len: usize, light: f32, glow: f32| match parts.last_mut() {
        Some(last) if last.light == light && last.glow == glow => last.len += len,
        _ => parts.push(Lit { len, light, glow }),
    };
    for word in &line.words {
        let (from, to) = (word.from_ms as f64, word.to_ms as f64);
        if ms <= from {
            add(word.at.len(), 0.0, 0.0);
            continue;
        }
        if ms >= to {
            // A word that was just sung glows the most.
            let calm = ease(((ms - to) / CALM_MS) as f32);
            add(word.at.len(), 1.0, 1.0 - 0.45 * calm);
            continue;
        }
        let part = ((ms - from) / (to - from)) as f32;
        let text = &line.text[word.at.clone()];
        let letters = text.chars().count() as f32;
        for (i, letter) in text.chars().enumerate() {
            let light = ease((part * (letters + 1.5) - i as f32) / 1.5);
            add(letter.len_utf8(), light, light);
        }
    }
    parts
}

/// Where a copy for the glow goes, and how strong it is. They lie on a spiral like the
/// seeds of a sunflower, as rings would show as stripes.
fn copy_at(n: u32) -> (f32, f32, f32) {
    const TURN: f32 = 2.399_963;
    let far = FARTHEST * ((n as f32 + 0.5) / COPIES as f32).powf(0.75);
    let (y, x) = (n as f32 * TURN).sin_cos();
    (far * x, far * y, GLOW * (-(far / 6.5).powf(1.5)).exp())
}

/// How strongly the letter at this place of the text glows.
fn glow_at(lit: &[Lit], place: usize) -> f32 {
    let mut end = 0;
    let part = lit.iter().find(|part| {
        end += part.len;
        place < end
    });
    part.map_or(0.0, |part| part.glow)
}

/// The glow around the lit words, behind the text itself. Letters without any aren't drawn.
fn halo(text: SharedString, lit: Vec<Lit>, color: Hsla, strength: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let style = window.text_style();
            let size = style.font_size.to_pixels(window.rem_size());
            let tall = style.line_height_in_pixels(window.rem_size());
            let dots = window.scale_factor();
            let run = style.to_run(text.len());
            let width = Some(bounds.size.width);
            let shaped = window
                .text_system()
                .shape_text(text, size, &[run], width, None);
            let Ok(lines) = shaped else { return };
            // The text is a single line, which may be broken into several.
            let mut letters = Vec::new();
            for line in &lines {
                let layout = &line.unwrapped_layout;
                let base = (tall - layout.ascent - layout.descent) / 2.0 + layout.ascent;
                let (mut from, mut y) = (gpui::px(0.0), bounds.origin.y + base);
                let mut breaks = line.wrap_boundaries().iter().peekable();
                for (run_ix, run) in line.runs().iter().enumerate() {
                    for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
                        let here = |b: &&WrapBoundary| b.run_ix == run_ix && b.glyph_ix == glyph_ix;
                        if breaks.next_if(here).is_some() {
                            (from, y) = (glyph.position.x, y + tall);
                        }
                        let glow = glow_at(&lit, glyph.index);
                        if glow > 0.02 && !glyph.is_emoji {
                            let at = point(bounds.origin.x + glyph.position.x - from, y);
                            letters.push((at, run.font_id, glyph.id, glow));
                        }
                    }
                }
            }
            for (x, y, alpha) in (0..COPIES).map(copy_at) {
                // On whole dots the letters that are already drawn are used again.
                let on_dot = |v: f32| gpui::px((v * dots).round() / dots);
                let away = point(on_dot(x), on_dot(y));
                for (at, font, letter, glow) in &letters {
                    let color = color.opacity((glow * alpha * strength).min(1.0));
                    let _ = window.paint_glyph(*at + away, *font, *letter, size, color);
                }
            }
        },
    )
}

pub(super) fn between(from: Hsla, to: Hsla, part: f32) -> Hsla {
    let (a, b) = (gpui::Rgba::from(from), gpui::Rgba::from(to));
    let mix = |a: f32, b: f32| a + (b - a) * part;
    gpui::Rgba {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: mix(a.a, b.a),
    }
    .into()
}

impl Verses {
    fn top_of(&self, line: usize) -> f32 {
        self.heights.borrow().iter().take(line).sum()
    }

    /// The lines that can be seen when the text begins at `top`, with a few more around
    /// them. The heights before and after them stand in for the others.
    fn in_view(&self, top: f32) -> (Range<usize>, f32, f32) {
        let heights = self.heights.borrow();
        let room = self.room.get();
        let (mut at, mut first, mut last) = (top, heights.len(), 0);
        let (mut before, mut after) = (0.0, 0.0);
        for (i, height) in heights.iter().enumerate() {
            let bottom = at + height;
            if bottom < -SPARE {
                before += height;
            } else if at > room + SPARE {
                after += height;
            } else {
                (first, last) = (first.min(i), i + 1);
            }
            at = bottom;
        }
        (first.min(last)..last, before, after)
    }

    /// Goes on by the time that passed. Players tell their place now and then, and each time
    /// it is off by a little, so it is only drawn towards that.
    fn keep_time(&mut self, told: f64, passed_ms: f64) {
        let expected = self.clock + passed_ms;
        let off = told - expected;
        self.clock = match off.abs() > 200.0 {
            true => told,
            false => expected + off * 0.08,
        };
    }

    /// Glides towards the sung line, unless the user is reading elsewhere.
    fn glide(&mut self, sung: Option<usize>, passed: f32, smoothly: bool) {
        if self.scrolled.is_some_and(|at| at.elapsed() < LEFT_ALONE) {
            return;
        }
        let line = sung.unwrap_or(0);
        let height = self.heights.borrow().get(line).copied().unwrap_or(TALL);
        let target = self.top_of(line) + height / 2.0;
        self.at = match smoothly {
            true => self.at + (target - self.at) * (1.0 - (-6.5 * passed.min(0.2)).exp()),
            false => target,
        };
    }
}

impl Shell {
    pub(super) fn open_lyrics(&mut self, cx: &mut Context<Self>) {
        if matches!(self.place, Place::Lyrics) {
            return self.go_back(cx);
        }
        self.go_to(Place::Lyrics, cx);
        self.look_for_lyrics(cx);
        self.run_lyrics(cx);
    }

    /// Looks for the words of the song that plays, but only while their page is open.
    pub(super) fn look_for_lyrics(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.place, Place::Lyrics) {
            return;
        }
        let Some(item) = self.now.item() else { return };
        if self.verses.song == item.uri {
            return;
        }
        let (song, name) = (item.uri.clone(), title_of(item).to_string());
        let artist = artists_of(item).to_string();
        let album = item.decorations.parent.as_ref();
        let album = album
            .and_then(|p| p.entity.name())
            .unwrap_or_default()
            .to_owned();
        let length = Duration::from_millis(item.duration_ms().unwrap_or(0.0) as u64);
        self.verses = Verses {
            song: song.clone(),
            found: Found::Loading,
            room: self.verses.room.clone(),
            wide: self.verses.wide.clone(),
            running: self.verses.running,
            ..Verses::default()
        };
        // What lies with the user's own file is what they want to see.
        let file = self.files.library.song(&song).map(|s| s.path.clone());
        cx.spawn(async move |this, cx| {
            let look = async move {
                let own = file.and_then(|file| kelp_files::words_of(&file));
                match own.and_then(|own| lyrics::from_text(&own)) {
                    Some(own) => Ok(Some(own)),
                    None => lyrics::find(&artist, &name, &album, length),
                }
            };
            let found = cx.background_spawn(look).await;
            this.update(cx, |this, cx| {
                if this.verses.song != song {
                    return;
                }
                this.verses.found = match found {
                    Ok(Some(Lyrics::Timed(lines))) => {
                        *this.verses.heights.borrow_mut() = vec![TALL + 2.0 * GAP; lines.len()];
                        Found::Timed(lines)
                    }
                    Ok(Some(Lyrics::Plain(lines))) => {
                        Found::Plain(lines.into_iter().map(SharedString::from).collect())
                    }
                    Ok(Some(Lyrics::Instrumental)) => {
                        Found::Silent("Nobody sings in this song.".into())
                    }
                    Ok(None) => Found::Silent("Nobody has written down this song yet.".into()),
                    Err(problem) => Found::Silent(problem.into()),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Draws the page again and again while something is sung and the page is open.
    pub(super) fn run_lyrics(&mut self, cx: &mut Context<Self>) {
        if self.verses.running || !matches!(self.place, Place::Lyrics) {
            return;
        }
        self.verses.running = true;
        cx.spawn(async move |this, cx| {
            while let Ok(Some(wait)) = this.update(cx, |this, cx| this.next_verse(cx)) {
                cx.background_executor().timer(wait).await;
            }
        })
        .detach();
    }

    fn next_verse(&mut self, cx: &mut Context<Self>) -> Option<Duration> {
        let open = matches!(self.place, Place::Lyrics);
        let reading = self
            .verses
            .scrolled
            .is_some_and(|at| at.elapsed() < LEFT_ALONE);
        self.verses.running = open && (self.now.is_playing() || reading);
        let now = Instant::now();
        let last = self.verses.drawn.replace(now);
        let passed = last.map_or(1.0, |last| (now - last).as_secs_f32());
        if let Some((told, _)) = self.now.progress(now_ms()) {
            let moving = if self.now.is_playing() { 1000.0 } else { 0.0 };
            self.verses.keep_time(told, f64::from(passed) * moving);
        }
        if !self.verses.running {
            cx.emit(Frame);
            return None;
        }
        let gently = self.settings.look.movement != Movement::Off;
        let sung = self.sung();
        self.verses.glide(sung, passed, gently);
        cx.emit(Frame);
        Some(match (self.speakers.away, gently) {
            (true, _) => FRAME_AWAY,
            (false, false) => FRAME_AWAY / 4,
            (false, true) => FRAME,
        })
    }

    /// The place in the song that the words are for, with what the user has set.
    fn sung_at(&self) -> f64 {
        self.verses.clock + f64::from(self.settings.habits.words_early_ms)
    }

    /// The line that is sung now.
    fn sung(&self) -> Option<usize> {
        let Found::Timed(lines) = &self.verses.found else {
            return None;
        };
        line_at(lines, self.sung_at() + EARLY_MS)
    }

    fn verse(
        &self,
        i: usize,
        lines: &[Line],
        now: Option<usize>,
        t: Theme,
        cx: &Context<Self>,
    ) -> Div {
        let (line, ms) = (&lines[i], self.sung_at());
        // The line before is still glowing when the page goes on to the next.
        let left = now
            .and_then(|now| lines.get(now))
            .map_or(0.0, |line| (ms + EARLY_MS - line.at_ms as f64) / FADE_MS);
        let hold = match now {
            Some(now) if now == i => 1.0,
            Some(now) if now == i + 1 => 1.0 - ease(left as f32),
            _ => 0.0,
        };
        let ahead = now.is_none_or(|now| i > now);
        let far = now.map_or(i, |now| i.abs_diff(now)) as f32;
        // The further away, the darker, so that the eye stays where it belongs.
        let dim = (if ahead { 0.42 } else { 0.5 }) - (far * 0.035).min(0.24);
        let quiet = t.text.opacity(dim);
        let bright = t.lit();
        let text: SharedString = match line.text.is_empty() {
            true => DOTS.into(),
            false => line.text.clone().into(),
        };
        let mut lit = if hold > 0.0 {
            light_on(line, ms)
        } else {
            Vec::new()
        };
        for part in &mut lit {
            part.light *= hold;
            part.glow *= hold;
        }
        let mut from = 0;
        let highlights: Vec<_> = lit
            .iter()
            .map(|part| {
                let range = from..from + part.len;
                from = range.end;
                let style = HighlightStyle {
                    color: Some(between(quiet, bright, part.light)),
                    ..HighlightStyle::default()
                };
                (range, style)
            })
            .collect();
        let strength = f32::from(self.settings.look.glow.min(100)) / 100.0;
        let glows = strength > 0.0 && lit.iter().any(|part| part.glow > 0.0);
        let halo = glows.then(|| {
            let color = t.signal;
            halo(text.clone(), lit, color, 0.35 + 0.65 * strength)
        });
        let words = StyledText::new(text).with_highlights(highlights);
        let heights = self.verses.heights.clone();
        let measure = canvas(
            move |bounds, _, _| {
                if let Some(height) = heights.borrow_mut().get_mut(i) {
                    *height = f32::from(bounds.size.height);
                }
            },
            |_, _, _, _| {},
        );
        // A light behind the line that comes and goes with it.
        let arrives = if now == Some(i) {
            ease(left as f32 * 2.5)
        } else {
            hold
        };
        let light = (arrives > 0.0 && hold > 0.0).then(|| {
            div()
                .absolute()
                .inset_0()
                .rounded(corner(18.0))
                .bg(linear_gradient(
                    90.0,
                    linear_color_stop(t.signal.opacity(0.13 * arrives), 0.0),
                    linear_color_stop(t.signal.opacity(0.0), 0.8),
                ))
        });
        let at = line.at_ms;
        div()
            .relative()
            .w_full()
            .flex_none()
            .child(measure.absolute().size_full())
            .children(light)
            .child(
                div()
                    .id(("verse", i))
                    .px(px(20.0))
                    .py(px(GAP))
                    .text_color(quiet)
                    .cursor_pointer()
                    // On the sung line, the words to come would outshine the sung ones.
                    .when(now != Some(i), |line| line.hover(|s| s.text_color(t.text)))
                    .on_click(cx.listener(move |this, _, _, _| {
                        this.verses.scrolled = None;
                        this.tell(Command::Seek { position_ms: at });
                    }))
                    .child(
                        div()
                            .relative()
                            .children(halo.map(|halo| div().absolute().inset_0().child(halo)))
                            .child(words),
                    ),
            )
    }

    fn shift_words(&mut self, by: i32, cx: &mut Context<Self>) {
        let early = &mut self.settings.habits.words_early_ms;
        *early = (*early + by).clamp(-MOST_MS, MOST_MS);
        self.save_soon(cx);
        self.run_lyrics(cx);
        cx.notify();
    }

    /// Headphones without a cable can be late, and then the words are early.
    fn timing(&self, t: Theme, cx: &Context<Self>) -> impl IntoElement {
        let early = self.settings.habits.words_early_ms;
        let shown = match early {
            0 => "Timing".to_owned(),
            ms => format!("{:+.1} s", f64::from(ms) / 1000.0),
        };
        let press = |id, sign: &'static str, about, by: i32| {
            div()
                .id(id)
                .tab_index(0)
                .size(px(30.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .hover(|s| s.bg(t.raised))
                .focus_visible(|s| s.bg(t.raised))
                .tooltip(tip(about, t))
                .on_click(cx.listener(move |this, _, _, cx| this.shift_words(by, cx)))
                .child(label(sign, t.text))
        };
        div()
            .id("timing")
            .absolute()
            .top(px(12.0))
            .right(px(16.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(4.0))
            .rounded_full()
            .bg(t.sheet.opacity(0.55))
            .opacity(0.6)
            .hover(|s| s.opacity(1.0))
            .child(press(
                "words-later",
                "\u{2212}",
                "The words come too early",
                -STEP_MS,
            ))
            .child(label(shown, t.muted).min_w(px(48.0)).text_center())
            .child(press(
                "words-earlier",
                "+",
                "The words come too late",
                STEP_MS,
            ))
    }

    pub(super) fn lyrics_page(&self, t: Theme, cx: &Context<Self>) -> AnyElement {
        let song = self.now.item();
        let name = song.map_or("Lyrics".into(), title_of);
        let elsewhere = song.and_then(|song| lyrics_of(&title_of(song), &artists_of(song)));
        let page = |body: Div| div().size_full().px(px(28.0)).pt(px(24.0)).child(body);
        let quiet = |said: SharedString| {
            let look = elsewhere.clone().map(|address| {
                button(
                    "lyrics-elsewhere",
                    "Look on Genius",
                    false,
                    t,
                    move |_, _, cx| {
                        crate::outside::open(&address, cx);
                    },
                )
            });
            div()
                .child(title(name.clone()))
                .child(label(said, t.muted))
                .child(actions().children(look))
        };
        match (&self.verses.found, song) {
            (_, None) => page(
                div()
                    .child(title("Lyrics"))
                    .child(label("Play a song, and its words appear here.", t.muted)),
            )
            .into_any_element(),
            (Found::Nothing | Found::Loading, _) => page(
                div()
                    .child(title(name))
                    .child(label("Looking for the words.", t.muted)),
            )
            .into_any_element(),
            (Found::Silent(said), _) => page(quiet(said.clone())).into_any_element(),
            (Found::Plain(lines), _) => {
                let lines = lines.iter().map(|line| {
                    div()
                        .min_h(px(16.0))
                        .text_size(px(21.0))
                        .line_height(px(32.0))
                        .child(line.clone())
                });
                div()
                    .id("plain-lyrics")
                    .size_full()
                    .overflow_y_scroll()
                    .px(px(28.0))
                    .py(px(24.0))
                    .child(label(
                        "Nobody has noted the times of these words yet.",
                        t.muted,
                    ))
                    .child(div().mt(px(14.0)).children(lines))
                    .child(label("From LRCLIB", t.muted).mt(px(20.0)))
                    .into_any_element()
            }
            (Found::Timed(lines), _) => {
                let sung = self.sung();
                let long_pause = |i: usize| {
                    let end = lines.get(i + 1).map_or(f64::MAX, |l| l.at_ms as f64);
                    end - lines[i].at_ms as f64 >= PAUSE_MS
                };
                let top = self.verses.room.get() * FOCUS - self.verses.at;
                // Every line has to be measured once for each width of the page.
                let (wide, measured) = (self.verses.wide.clone(), self.verses.measured.clone());
                let all = measured.get() == 0.0 || measured.get() != wide.get();
                let (shown, before, after) = match all {
                    true => (0..lines.len(), 0.0, 0.0),
                    false => self.verses.in_view(top),
                };
                let gap = |height: f32| div().w_full().flex_none().h(gpui::px(height));
                let verses = shown.map(|i| {
                    if lines[i].text.is_empty() && !long_pause(i) {
                        // Too short to be worth a row. It takes no room either.
                        if let Some(height) = self.verses.heights.borrow_mut().get_mut(i) {
                            *height = 0.0;
                        }
                        return div();
                    }
                    self.verse(i, lines, sung, t, cx)
                });
                let room = self.verses.room.clone();
                div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                        let by = f32::from(e.delta.pixel_delta(gpui::px(TALL)).y);
                        let end = this.verses.top_of(usize::MAX);
                        this.verses.at = (this.verses.at - by).clamp(0.0, end);
                        this.verses.scrolled = Some(Instant::now());
                        this.run_lyrics(cx);
                        cx.stop_propagation();
                        cx.emit(Frame);
                    }))
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                room.set(f32::from(bounds.size.height));
                                wide.set(f32::from(bounds.size.width));
                                if all {
                                    measured.set(wide.get());
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(gpui::px(top))
                            .left_0()
                            .right_0()
                            .pl(px(18.0))
                            // The setting for their time is in that corner.
                            .pr(px(112.0))
                            .flex()
                            .flex_col()
                            .font_family(title_font())
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_size(px(SIZE))
                            .line_height(px(TALL))
                            .child(gap(before))
                            .children(verses)
                            .child(gap(after))
                            .child(label("From LRCLIB", t.muted).px(px(20.0)).mt(px(24.0))),
                    )
                    .child(self.timing(t, cx))
                    .into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kelp_spotify::lyrics::Word;

    #[test]
    fn the_sung_line_is_found() {
        let line = |at_ms| Line {
            at_ms,
            text: "la".to_owned(),
            words: Vec::new(),
        };
        let lines = [line(1000), line(2000), line(5000)];
        let at = |ms| line_at(&lines, ms);
        assert_eq!(
            (at(0.0), at(1000.0), at(4999.0), at(9e9)),
            (None, Some(0), Some(1), Some(2))
        );
        assert_eq!(line_at(&[], 5.0), None);
    }

    fn sung() -> Line {
        let word = |at, from_ms, to_ms| Word { at, from_ms, to_ms };
        Line {
            at_ms: 1000,
            text: "ăi la".to_owned(),
            words: vec![word(0..4, 1000, 1400), word(4..6, 2000, 2200)],
        }
    }

    #[test]
    fn words_light_up_when_they_are_sung() {
        let line = sung();
        let lights = |ms| light_on(&line, ms);
        assert_eq!(
            lights(900.0),
            [Lit {
                len: 6,
                light: 0.0,
                glow: 0.0
            }]
        );
        // Between the two words nothing moves on.
        let between = lights(1400.0);
        assert_eq!(
            (between.len(), between[0].light, between[1].light),
            (2, 1.0, 0.0)
        );
        let done = lights(9000.0);
        assert!(done.iter().all(|part| part.light == 1.0 && part.glow < 1.0));
        // Every part ends where a letter does, or drawing it would fail.
        for ms in (900..2400).step_by(7) {
            let mut at = 0;
            for part in lights(f64::from(ms)) {
                at += part.len;
                assert!(line.text.is_char_boundary(at));
            }
            assert_eq!(at, line.text.len());
        }
    }

    #[test]
    fn letters_glow_with_their_part_of_the_line() {
        let part = |len, glow| Lit {
            len,
            light: 1.0,
            glow,
        };
        let lit = [part(4, 0.5), part(2, 1.0)];
        let glows: Vec<f32> = [0, 3, 4, 5, 6].map(|at| glow_at(&lit, at)).into();
        assert_eq!(glows, [0.5, 0.5, 1.0, 1.0, 0.0]);
    }

    #[test]
    fn the_glow_is_even_on_all_sides_and_fades_outwards() {
        let copies: Vec<_> = (0..COPIES).map(copy_at).collect();
        let pull = copies.iter().fold((0.0, 0.0), |sum, (x, y, alpha)| {
            (sum.0 + x * alpha, sum.1 + y * alpha)
        });
        assert!(pull.0.abs() < 0.6 && pull.1.abs() < 0.6, "{pull:?}");
        assert!(copies.windows(2).all(|two| two[0].2 > two[1].2));
        assert!(copies.iter().all(|(x, y, _)| x.hypot(*y) <= FARTHEST));
    }

    #[test]
    fn small_corrections_do_not_make_the_words_jump() {
        let mut verses = Verses {
            clock: 1000.0,
            ..Verses::default()
        };
        verses.keep_time(1096.0, 16.0);
        assert!((1016.0..1030.0).contains(&verses.clock));
        // Someone jumped in the song.
        verses.keep_time(60_000.0, 16.0);
        assert_eq!(verses.clock, 60_000.0);
    }

    #[test]
    fn only_lines_in_view_are_laid_out() {
        let verses = Verses {
            heights: Rc::new(RefCell::new(vec![100.0; 50])),
            room: Rc::new(Cell::new(400.0)),
            ..Verses::default()
        };
        let (shown, before, after) = verses.in_view(-1000.0);
        assert_eq!((shown.clone(), before, after), (8..16, 800.0, 3400.0));
        assert_eq!(before + after + shown.len() as f32 * 100.0, 5000.0);
        assert_eq!(verses.in_view(160.0).0, 0..4);
        assert_eq!(Verses::default().in_view(0.0).0, 0..0);
    }
}
