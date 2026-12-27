//! The words of the song, lit up as they are sung. Only the line that is sung moves, and
//! only while the page is looked at, so this costs little.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, Hsla, ScrollEvent, SharedString,
    StyledText, canvas, div, linear_color_stop, linear_gradient, prelude::*,
};
use kelp_spotify::{
    lyrics::{self, Line, Lyrics},
    soloist::protocol::Command,
};

use super::{
    Frame, Shell,
    browse::Place,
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
/// A line is lit a little early, as people read ahead.
const EARLY_MS: f64 = 180.0;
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
    /// The place in the text that is at the focus.
    at: f32,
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

/// How far each word of a line is lit, as its place in the text and a part of 1. Nobody
/// has noted the times of single words, so long ones take longer.
fn words_lit(text: &str, part: f32) -> Vec<(std::ops::Range<usize>, f32)> {
    let mut words = Vec::new();
    let mut from = 0;
    for piece in text.split_inclusive(' ') {
        words.push(from..from + piece.len());
        from += piece.len();
    }
    let total = text.len().max(1) as f32;
    let lit = |word: &std::ops::Range<usize>| {
        let (start, long) = (word.start as f32 / total, word.len() as f32 / total);
        // Each word begins to glow while the one before it still does.
        ease((part - start + 0.05) / (long + 0.06))
    };
    let words = words.into_iter();
    words.map(|word| (word.clone(), lit(&word))).collect()
}

fn between(from: Hsla, to: Hsla, part: f32) -> Hsla {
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

    /// Glides towards the sung line, unless the user is reading elsewhere.
    fn glide(&mut self, sung: Option<usize>, smoothly: bool) {
        let now = Instant::now();
        let passed = self
            .drawn
            .replace(now)
            .map_or(1.0, |last| (now - last).as_secs_f32());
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
            running: self.verses.running,
            ..Verses::default()
        };
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move { lyrics::find(&artist, &name, &album, length) })
                .await;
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
        if !self.verses.running {
            return None;
        }
        let gently = self.settings.look.movement != Movement::Off;
        let sung = self.sung().map(|(line, _)| line);
        self.verses.glide(sung, gently);
        cx.emit(Frame);
        Some(match (self.speakers.away, gently) {
            (true, _) => FRAME_AWAY,
            (false, false) => FRAME_AWAY / 4,
            (false, true) => FRAME,
        })
    }

    /// The line that is sung now, and how much of it is over.
    fn sung(&self) -> Option<(usize, f32)> {
        let Found::Timed(lines) = &self.verses.found else {
            return None;
        };
        let (at, length) = self.now.progress(now_ms())?;
        let at = at + EARLY_MS;
        let line = line_at(lines, at)?;
        let start = lines[line].at_ms as f64;
        let end = lines.get(line + 1).map_or(length, |next| next.at_ms as f64);
        // Most lines are over a little before the next one begins.
        let sung = ((end - start) * 0.9).clamp(300.0, 9000.0);
        Some((line, ((at - start) / sung) as f32))
    }

    fn verse(
        &self,
        i: usize,
        line: &Line,
        sung: Option<(usize, f32)>,
        t: Theme,
        cx: &Context<Self>,
    ) -> Div {
        let now = sung.map(|(line, _)| line);
        let part = sung.filter(|(line, _)| *line == i).map(|(_, part)| part);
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
        let words = match part {
            Some(part) => {
                let words = words_lit(&text, part).into_iter().map(|(range, lit)| {
                    let color = between(t.text.opacity(0.42), bright, lit);
                    let style = HighlightStyle {
                        color: Some(color),
                        ..HighlightStyle::default()
                    };
                    (range, style)
                });
                StyledText::new(text).with_highlights(words.collect::<Vec<_>>())
            }
            None => StyledText::new(text),
        };
        let heights = self.verses.heights.clone();
        let measure = canvas(
            move |bounds, _, _| {
                if let Some(height) = heights.borrow_mut().get_mut(i) {
                    *height = f32::from(bounds.size.height);
                }
            },
            |_, _, _, _| {},
        );
        // A light behind the line that comes up with it.
        let glow = part.map(|part| {
            let strength = 0.2 * ease(part * 4.0);
            div()
                .absolute()
                .inset_0()
                .rounded(corner(18.0))
                .bg(linear_gradient(
                    90.0,
                    linear_color_stop(t.signal.opacity(strength), 0.0),
                    linear_color_stop(t.signal.opacity(0.0), 0.8),
                ))
        });
        let at = line.at_ms;
        div()
            .relative()
            .w_full()
            .flex_none()
            .child(measure.absolute().size_full())
            .children(glow)
            .child(
                div()
                    .id(("verse", i))
                    .px(px(20.0))
                    .py(px(GAP))
                    .text_color(quiet)
                    .cursor_pointer()
                    .hover(|s| s.text_color(t.text))
                    .on_click(cx.listener(move |this, _, _, _| {
                        this.verses.scrolled = None;
                        this.tell(Command::Seek { position_ms: at });
                    }))
                    .child(words),
            )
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
                        cx.open_url(&address);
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
                let verses = lines.iter().enumerate().map(|(i, line)| {
                    if line.text.is_empty() && !long_pause(i) {
                        // Too short to be worth a row. It takes no room either.
                        if let Some(height) = self.verses.heights.borrow_mut().get_mut(i) {
                            *height = 0.0;
                        }
                        return div();
                    }
                    self.verse(i, line, sung, t, cx)
                });
                let room = self.verses.room.clone();
                let top = room.get() * FOCUS - self.verses.at;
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
                            move |bounds, _, _| room.set(f32::from(bounds.size.height)),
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
                            .px(px(18.0))
                            .flex()
                            .flex_col()
                            .font_family(title_font())
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_size(px(SIZE))
                            .line_height(px(TALL))
                            .children(verses)
                            .child(label("From LRCLIB", t.muted).px(px(20.0)).mt(px(24.0))),
                    )
                    .into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sung_line_is_found() {
        let line = |at_ms| Line {
            at_ms,
            text: "la".to_owned(),
        };
        let lines = [line(1000), line(2000), line(5000)];
        let at = |ms| line_at(&lines, ms);
        assert_eq!(
            (at(0.0), at(1000.0), at(4999.0), at(9e9)),
            (None, Some(0), Some(1), Some(2))
        );
        assert_eq!(line_at(&[], 5.0), None);
    }

    #[test]
    fn words_light_up_one_after_the_other() {
        let text = "one little word";
        let lit = |part| {
            words_lit(text, part)
                .into_iter()
                .map(|(_, lit)| lit)
                .collect::<Vec<_>>()
        };
        assert!(lit(-1.0).iter().all(|l| *l == 0.0));
        assert!(lit(1.1).iter().all(|l| *l == 1.0));
        let half = lit(0.5);
        assert!(
            half[0] == 1.0 && half[1] > 0.0 && half[1] < 1.0 && half[2] == 0.0,
            "{half:?}"
        );
        let ranges: Vec<_> = words_lit("ăi ţa", 0.0)
            .into_iter()
            .map(|(r, _)| r)
            .collect();
        assert!(ranges.iter().all(|r| "ăi ţa".get(r.clone()).is_some()));
    }
}
