//! Draws the window around the open page: the strip at the top, the library, and
//! the card with the playing song. The player is in bar.rs and what moves in
//! stage.rs. How it all looks and where it goes is up to the user's look.

use std::{
    cell::Cell,
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt, AnyElement, AnyView, App, Bounds, BoxShadow, ClickEvent, Context, Div,
    Entity as Handle, FontWeight, Hsla, IntoElement, MouseButton, MouseDownEvent,
    NavigationDirection, ObjectFit, Pixels, Render, SharedString, Stateful, StyleRefinement,
    WeakEntity, Window, WindowControlArea, canvas, div, ease_out_quint, hsla, img,
    linear_color_stop, linear_gradient, point, prelude::*, svg, uniform_list,
};
use kelp_spotify::{
    api::{Card, Link as Name},
    soloist::protocol::Entity,
};

use super::{
    Account, Frame, Second, Shell,
    browse::{Place, tip, two_lines},
    collection::LIKED,
    files::FILES,
    scene::Turns,
    small,
};
use crate::{
    assets::{SPOTIFY_LOGO, icon, logo},
    pictures::Size,
    player::{clock, now_ms},
    settings::{Card as Side, Movement, Player, Rail, Rows, Shadow, Stand, Surface},
    shape::{corner, makes_room, px, shape, title_font},
    theme::Theme,
};

/// The height of the strip with the search box and the window's buttons.
pub(super) const STRIP: f32 = 52.0;
/// The player's height when it has a strip of its own, and when it floats.
pub(super) const DOCK: f32 = 86.0;
pub(super) const FLOAT: f32 = 96.0;
const COVERS: f32 = 76.0;
const NAMES: f32 = 236.0;
/// The least the open page needs before the card or the names get any room.
const PAGE_MIN: f32 = 560.0;

const APPEAR: std::time::Duration = std::time::Duration::from_millis(420);

pub(super) type Measured = Rc<Cell<Bounds<Pixels>>>;

/// Where everything is in a window of some width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Layout {
    pub gap: f32,
    pub library: f32,
    pub names: bool,
    /// `None` when the card is turned off or doesn't fit.
    pub card: Option<Side>,
    /// The width inside the open page's panel.
    pub page: f32,
}

/// A width on its way to another one, such as the library's when it folds.
#[derive(Clone, Copy, Debug)]
pub(super) struct Slide {
    from: f32,
    to: f32,
    since: Instant,
}

impl Slide {
    const TIME: Duration = Duration::from_millis(340);

    pub fn at(width: f32) -> Self {
        Self {
            from: width,
            to: width,
            since: Instant::now(),
        }
    }

    /// Heads for this width from wherever it is, or takes it at once.
    fn aim(&mut self, to: f32, gently: bool, now: Instant) {
        if to != self.to {
            self.from = if gently { self.width(now) } else { to };
            self.to = to;
            self.since = now;
        }
    }

    pub fn width(&self, now: Instant) -> f32 {
        let part = now.saturating_duration_since(self.since).as_secs_f32();
        let part = (part / Self::TIME.as_secs_f32()).min(1.0);
        // Fast at first, and settling at the end.
        let eased = 1.0 - (1.0 - part).powi(4);
        self.from + (self.to - self.from) * eased
    }

    fn moves(&self, now: Instant) -> bool {
        self.from != self.to && now.saturating_duration_since(self.since) < Self::TIME
    }
}

/// The library, the card, and where the card is while it slides shut.
#[derive(Clone, Copy, Debug)]
pub(super) struct Slides {
    library: Slide,
    card: Slide,
    side: Side,
    /// Nothing slides when the window first opens.
    ready: bool,
}

impl Default for Slides {
    fn default() -> Self {
        Self {
            library: Slide::at(0.0),
            card: Slide::at(0.0),
            side: Side::Right,
            ready: false,
        }
    }
}

impl Slides {
    fn aim(&mut self, layout: Layout, gently: bool, now: Instant) {
        let gently = gently && self.ready;
        self.ready = true;
        self.library.aim(layout.library, gently, now);
        let card = layout.card.map_or(0.0, |_| shape().card_width());
        self.card.aim(card, gently, now);
        if let Some(side) = layout.card {
            self.side = side;
        }
    }

    fn moves(&self, now: Instant) -> bool {
        self.library.moves(now) || self.card.moves(now)
    }
}

impl Layout {
    /// The same with the library as wide as it is at this moment.
    fn sliding(self, slides: &Slides, now: Instant) -> Self {
        let library = slides.library.width(now);
        Self {
            library,
            // The names stay until there is no room for them.
            names: library > (NAMES + COVERS) / 2.0,
            ..self
        }
    }

    pub fn of(width: f32) -> Self {
        let shape = shape();
        let gap = shape.gap;
        let around = 3.0 * gap + 2.0 * shape.border;
        // Names go first when it gets narrow, and then the card.
        let wants_card = shape.card != Side::Hidden;
        let left_for = |library: f32, card: bool| {
            width - around - library - if card { shape.card_width() + gap } else { 0.0 }
        };
        let wants_names = shape.rail == Rail::Names && !makes_room();
        let names = wants_names && left_for(NAMES, false) >= PAGE_MIN;
        let library = if names { NAMES } else { COVERS };
        let card = wants_card && left_for(library, true) >= PAGE_MIN;
        Self {
            gap,
            library,
            names,
            card: card.then_some(shape.card),
            page: left_for(library, card),
        }
    }
}

/// The space a page leaves at its end.
pub(super) const END_ROOM: f32 = 24.0;

/// A surface in the user's look. The renderer draws an inset shadow with a
/// negative radius as a live blur; see vendor/gpui_renderer_d3d11.
fn surface(blur: f32, tint: Hsla, solid: Hsla, radius: f32, t: Theme) -> Div {
    let shape = shape();
    let mut shadows = Vec::new();
    match shape.shadow {
        Shadow::Soft if shape.surface != Surface::Bare => shadows.push(
            BoxShadow::new(px(0.0), px(10.0), hsla(0.0, 0.0, 0.0, 0.24)).blur_radius(px(18.0)),
        ),
        Shadow::Hard => shadows.push(BoxShadow::new(px(6.0), px(6.0), t.signal)),
        _ => {}
    }
    let glass = shape.surface == Surface::Glass;
    if glass {
        shadows.push(
            BoxShadow::new(px(0.0), px(0.0), tint)
                .blur_radius(px(-blur * shape.blur))
                .inset(),
        );
        // The top edge catches the light.
        shadows.push(BoxShadow::new(px(0.0), px(1.0), t.wash(0.16)).inset());
    }
    // Fine lines are quiet, and heavy ones are meant to be seen.
    let line = if shape.border > 1.5 {
        t.text
    } else {
        t.wash(0.1)
    };
    div()
        .rounded(corner(radius))
        .border(px(shape.border))
        .border_color(line)
        .overflow_hidden()
        .occlude()
        .when(shape.surface == Surface::Solid, |s| s.bg(solid))
        .shadow(shadows)
}

pub(super) fn panel(t: Theme) -> Div {
    let tint = shape().tint;
    let (dark, solid) = if t.light {
        (hsla(0.11, 0.4, 0.99, 0.35 + tint * 0.6), t.sheet)
    } else {
        // A solid panel mixes the ground with a little of its own colour.
        let lift = hsla(t.ink.h, t.ink.s, t.ink.l + 0.05 * (1.0 - tint), 1.0);
        (hsla(0.7, 0.3, 0.06, tint), lift)
    };
    surface(90.0, dark, solid, 22.0, t)
}

/// Songs scroll under a floating player, so it can never be see-through.
pub(super) fn floating(t: Theme) -> Div {
    let bare = shape().surface == Surface::Bare;
    surface(52.0, t.wash(0.1), t.sheet, 22.0, t).when(bare, |s| s.bg(t.sheet))
}

/// What opens over the page: the same glass and light as the rest of the window, but
/// dense enough to read on, whatever is behind it.
pub(super) fn overlay(t: Theme) -> Div {
    let glass = shape().surface == Surface::Glass;
    let dense = Hsla { a: 0.78, ..t.sheet };
    let [one, two] = t.lights;
    let light = linear_gradient(
        135.0,
        linear_color_stop(one.opacity(0.6), 0.0),
        linear_color_stop(two.opacity(0.25), 1.0),
    );
    surface(70.0, dense, t.sheet, 20.0, t)
        .when(!glass, |s| s.bg(t.sheet))
        .child(div().absolute().inset_0().bg(light))
}

pub(super) fn glyph(path: &'static str, side: f32, color: Hsla) -> impl IntoElement {
    svg()
        .path(path)
        .size(px(side))
        .flex_none()
        .text_color(color)
}

/// Says that what is next to it comes from Spotify.
pub(super) fn from_spotify(t: Theme) -> impl IntoElement {
    let color = if t.light {
        gpui::black()
    } else {
        gpui::white()
    };
    svg()
        .path(SPOTIFY_LOGO)
        .w(px(110.0))
        .h(px(30.0))
        .flex_none()
        .text_color(color)
}

pub(super) fn label(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .text_size(px(15.0))
        .line_height(px(20.0))
        .text_color(color)
        .child(text.into())
}

pub(super) fn heading(text: impl Into<SharedString>, t: Theme) -> Div {
    div()
        .font_family(title_font())
        .text_size(px(20.0))
        .line_height(px(26.0))
        .font_weight(FontWeight::BOLD)
        .text_color(t.text)
        .child(text.into())
}

/// The name of a whole page.
pub(super) fn title(text: impl Into<SharedString>) -> Div {
    let size = shape().title_size();
    div()
        .font_family(title_font())
        .truncate()
        .text_size(px(size))
        .line_height(px(size * 1.2))
        .font_weight(FontWeight::EXTRA_BOLD)
        .child(text.into())
}

pub(super) fn button(
    id: impl Into<gpui::ElementId>,
    text: impl Into<SharedString>,
    primary: bool,
    t: Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (background, foreground) = if primary {
        (t.signal, t.on_signal)
    } else {
        (t.raised, t.text)
    };
    div()
        .id(id)
        .tab_index(0)
        .h(px(40.0))
        .px(px(20.0))
        .flex()
        .flex_none()
        .items_center()
        .rounded(corner(20.0))
        .border_1()
        .border_color(t.ring.opacity(0.0))
        .bg(background)
        .text_size(px(15.0))
        .font_weight(FontWeight::BOLD)
        .text_color(foreground)
        .cursor_pointer()
        .hover(|s| s.border_color(t.ring.opacity(0.6)))
        .active(|s| s.opacity(0.8))
        .focus_visible(|s| s.border_color(t.ring))
        .on_click(on_click)
        .child(text.into())
}

/// A picture to press, with a tip that names it.
pub(super) fn icon_button(
    id: impl Into<gpui::ElementId>,
    path: &'static str,
    about: impl Into<SharedString>,
    t: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(40.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(corner(14.0))
        .tab_index(0)
        .cursor_pointer()
        .hover(|s| s.bg(t.raised))
        .active(|s| s.opacity(0.7))
        .focus_visible(|s| s.bg(t.raised))
        .tooltip(tip(about, t))
        .child(glyph(path, 20.0, t.text))
}

/// Rises and fades in once each time `key` changes.
pub(super) fn appear(content: Div, key: impl Into<SharedString>) -> AnyElement {
    content
        .with_animation(
            gpui::ElementId::Name(key.into()),
            Animation::new(APPEAR).with_easing(ease_out_quint()),
            |content, part| content.opacity(part).pt(px((1.0 - part) * 18.0)),
        )
        .into_any_element()
}

/// Time between the parts of a page that come in one after another.
const STAGGER: f32 = 0.06;

/// Like `appear`, but later for each part further down. It moves without pushing
/// what is below it.
pub(super) fn arrive(content: Div, key: impl Into<SharedString>, order: usize) -> AnyElement {
    let wait = order.min(8) as f32 * STAGGER;
    let whole = APPEAR.as_secs_f32() + wait;
    let ease = ease_out_quint();
    content
        .relative()
        .with_animation(
            gpui::ElementId::Name(key.into()),
            Animation::new(Duration::from_secs_f32(whole)),
            move |content, part| {
                let own = ((part * whole - wait) / APPEAR.as_secs_f32()).clamp(0.0, 1.0);
                let own = ease(own);
                content.opacity(own).top(px((1.0 - own) * 26.0))
            },
        )
        .into_any_element()
}

/// Kelpline's own picture.
pub(super) fn emblem(side: f32) -> impl IntoElement {
    img(logo()).size(px(side)).flex_none()
}

fn plain_page(heading: &'static str, intro: impl Into<SharedString>, t: Theme) -> Div {
    div()
        .max_w(px(660.0))
        .flex()
        .flex_col()
        .child(div().mb(px(18.0)).child(emblem(72.0)))
        .child(title(heading))
        .child(
            div()
                .mt(px(8.0))
                .mb(px(24.0))
                .text_size(px(17.0))
                .line_height(px(24.0))
                .text_color(t.muted)
                .child(intro.into()),
        )
}

/// Says what went wrong, where it can't be missed.
pub(super) fn fault(problem: SharedString, t: Theme) -> Div {
    div()
        .my(px(12.0))
        .px(px(16.0))
        .py(px(12.0))
        .rounded(corner(14.0))
        .bg(t.fault.opacity(0.16))
        .child(label(problem, t.text))
}

pub(super) fn actions() -> Div {
    div().flex().flex_wrap().gap(px(12.0)).pt(px(20.0))
}

impl Shell {
    /// Whether there is so little height that lists need all of it.
    pub(super) fn is_short(&self) -> bool {
        self.page_height < 440.0
    }

    /// A place in the library, named when there is room for it.
    #[expect(clippy::too_many_arguments, reason = "each is a plain part of the row")]
    fn library_place(
        &self,
        id: &'static str,
        path: &'static str,
        name: &'static str,
        keys: &'static str,
        open: bool,
        names: bool,
        t: Theme,
    ) -> Stateful<Div> {
        let about = if keys.is_empty() {
            name.to_owned()
        } else {
            format!("{name} ({keys})")
        };
        div()
            .id(id)
            .tab_index(0)
            .h(px(if self.is_short() { 36.0 } else { 42.0 }))
            .mx(px(8.0))
            .px(px(12.0))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(14.0))
            .when(!names, |b| b.justify_center())
            .rounded(corner(14.0))
            .cursor_pointer()
            .when(open, |b| b.bg(t.wash(0.16)))
            .hover(|s| s.bg(t.raised))
            .focus_visible(|s| s.bg(t.raised))
            .child(glyph(path, 22.0, if open { t.signal } else { t.text }))
            .when(names, |b| {
                b.child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(FontWeight::BOLD)
                        .child(name),
                )
            })
            .when(!names, |b| b.tooltip(tip(about, t)))
    }

    /// A drawn picture for places that have no cover, such as liked songs.
    pub(super) fn badge(path: &'static str, side: f32, t: Theme) -> AnyElement {
        div()
            .size(px(side))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(if side > 100.0 { 8.0 } else { 4.0 }))
            .bg(t.raised)
            .child(glyph(path, side * 0.48, t.signal))
            .into_any_element()
    }

    fn library(&self, layout: Layout, t: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let (count, connected) = match &self.account {
            Account::Connected(c) => (c.playlists.items.len(), true),
            _ => (0, false),
        };
        let names = layout.names;
        let slim = shape().rows == Rows::Slim;
        let (tall, cover) = match (names, slim) {
            (true, true) => (32.0, 0.0),
            (true, false) => (54.0, 40.0),
            (false, _) => (62.0, 48.0),
        };
        let list = uniform_list(
            "playlists",
            count,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                let Account::Connected(c) = &this.account else {
                    return Vec::new();
                };
                let rows = range
                    .filter_map(|i| Some((i, c.playlists.items.get(i)?)))
                    .map(|(i, playlist)| {
                        let card = playlist.clone();
                        let (asked, queued) = (playlist.clone(), playlist.clone());
                        let open = this.is_open(&playlist.uri);
                        let line = div()
                            .size_full()
                            .px(px(8.0))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .rounded(corner(12.0))
                            .when(open, |b| b.bg(t.wash(0.16)))
                            .group_hover("playlist", |s| s.bg(t.raised))
                            .when(!names, |b| b.justify_center())
                            .when(cover > 0.0, |b| b.child(this.card_art(playlist, cover, t)))
                            .when(names, |b| {
                                let owner = if slim { "" } else { playlist.detail.as_str() };
                                b.child(two_lines(playlist.name.clone(), owner.to_owned(), t))
                            });
                        div()
                            .id(("playlist", i))
                            .h(px(tall))
                            .w_full()
                            .px(px(8.0))
                            .py(px(if slim { 0.0 } else { 1.0 }))
                            .tab_index(0)
                            .rounded(corner(12.0))
                            .cursor_pointer()
                            .group("playlist")
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                                    this.open_card_menu(asked.clone(), e.position, cx)
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Middle,
                                cx.listener(move |this, _, _, cx| this.queue_card(&queued, cx)),
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.open(card.clone(), cx)),
                            )
                            .when(!names && !open, |b| {
                                b.tooltip(tip(playlist.name.clone(), t))
                            })
                            .focus_visible(|s| s.bg(t.raised))
                            .child(line)
                    })
                    .collect();
                this.fetch_pictures(cx);
                rows
            }),
        )
        .w_full()
        .flex_1();

        let between = if self.is_short() { 3.0 } else { 8.0 };
        let rule = || {
            div()
                .h(px(1.0))
                .mx(px(16.0))
                .my(px(between))
                .flex_none()
                .bg(t.rule)
        };
        let place =
            |id, path, name, keys, open| self.library_place(id, path, name, keys, open, names, t);
        let new = icon_button("new-playlist", icon::add, "New or imported playlist", t)
            .on_click(cx.listener(|this, _, _, cx| this.open_new(cx)));
        panel(t)
            .w(px(layout.library))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .py(px(8.0))
            .child(
                place(
                    "home",
                    icon::home,
                    "Home",
                    "Alt+Home",
                    matches!(self.place, Place::Home),
                )
                .on_click(cx.listener(|this, _, _, cx| this.go_home(cx))),
            )
            .when(!self.settings.music.is_empty(), |list| {
                list.child(
                    place("files", icon::files, "On this PC", "", self.is_open(FILES))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|this, e: &MouseDownEvent, _, cx| {
                                this.open_card_menu(all_files(), e.position, cx)
                            }),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.open(all_files(), cx))),
                )
            })
            .when(connected, |list| {
                list.child(
                    place(
                        "liked",
                        icon::heart_full,
                        "Liked songs",
                        "",
                        self.is_open(LIKED),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, e: &MouseDownEvent, _, cx| {
                            this.open_card_menu(liked(), e.position, cx)
                        }),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.open(liked(), cx))),
                )
                .child(
                    place(
                        "queue",
                        icon::queue,
                        "Queue",
                        "Ctrl+U",
                        matches!(self.place, Place::Queue),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.open_queue(cx))),
                )
            })
            .child(rule())
            .when(connected, |list| {
                list.child(
                    div()
                        .h(px(40.0))
                        .pl(px(if names { 20.0 } else { 0.0 }))
                        .pr(px(if names { 8.0 } else { 0.0 }))
                        .flex()
                        .flex_none()
                        .items_center()
                        .map(|row| match names {
                            true => row
                                .justify_between()
                                .child(label("Playlists", t.muted).font_weight(FontWeight::BOLD)),
                            false => row.justify_center(),
                        })
                        .child(new),
                )
            })
            .child(list)
            .child(rule())
            .child(
                place(
                    "settings",
                    icon::settings,
                    "Settings",
                    "Ctrl+,",
                    matches!(self.place, Place::Options(_)),
                )
                .on_click(cx.listener(|this, _, _, cx| this.open_options(cx))),
            )
    }

    /// The cover the way the user's look shows it, with the song's name, and how tall the
    /// cover's part of it is. What turns there is drawn in stage.rs, at the place noted
    /// here. Spotify's covers have to stay whole, so everything is around them.
    fn on_stand(&self, item: &Entity, name: Div, wide: f32, most: f32, t: Theme) -> (Div, f32) {
        const TAPE: f32 = 78.0;
        let note = |of: fn(Bounds<Pixels>) -> Turns| {
            let turns = self.turns.clone();
            canvas(move |bounds, _, _| turns.set(of(bounds)), |_, _, _, _| {})
        };
        let whole = wide.min(most.max(150.0));
        let stand = match shape().stand {
            // A tape without room for it would push the names out of the card.
            Stand::Tape if most < wide + TAPE + 14.0 => Stand::Plain,
            other => other,
        };
        if !matches!(stand, Stand::Record | Stand::Tape) {
            self.turns.set(Turns::Nothing);
        }
        match stand {
            Stand::Plain => (
                div().child(self.song_art(item, whole, t)).child(name),
                whole,
            ),
            Stand::Record => {
                let side = (wide * 0.8).min(whole);
                let row = div()
                    .flex()
                    .child(self.song_art(item, side, t))
                    .child(note(Turns::Record).w(px(side * 0.25)).h(px(side)));
                (div().child(row).child(name), side)
            }
            Stand::Frame => {
                const EDGE: f32 = 12.0;
                let photo = div()
                    .w(px(whole))
                    .p(px(EDGE))
                    .rounded(px(3.0))
                    .bg(hsla(0.11, 0.3, 0.96, 1.0))
                    .text_color(hsla(0.08, 0.3, 0.13, 1.0))
                    .shadow(vec![
                        BoxShadow::new(px(0.0), px(6.0), hsla(0.0, 0.0, 0.0, 0.3))
                            .blur_radius(px(14.0)),
                    ])
                    .child(self.song_art(item, whole - 2.0 * EDGE, t))
                    .child(name.mt(px(12.0)).mb(px(4.0)));
                (div().child(photo).mb(px(6.0)), whole + 10.0)
            }
            Stand::Tape => {
                let tape = div()
                    .mt(px(14.0))
                    .h(px(TAPE))
                    .w(px(whole))
                    .p(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .rounded(px(8.0))
                    .bg(hsla(t.signal.h, 0.1, 0.17, 1.0))
                    .child(
                        div()
                            .h(px(12.0))
                            .flex_none()
                            .rounded(px(3.0))
                            .bg(t.flow(90.0)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .mx(px(whole * 0.14))
                            .rounded(px(6.0))
                            .bg(hsla(t.signal.h, 0.1, 0.09, 1.0))
                            .child(note(Turns::Tape).size_full()),
                    );
                let side = whole.min(most - TAPE - 14.0);
                (
                    div()
                        .child(self.song_art(item, side, t))
                        .child(tape)
                        .child(name),
                    side + TAPE + 14.0,
                )
            }
        }
    }

    fn now_playing(&self, height: f32, t: Theme, cx: &Context<Self>) -> impl IntoElement {
        let wide = shape().card_width();
        let card = panel(t)
            .w(px(wide))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .p(px(18.0));
        let small = self.small_in_card(t);
        let taken = small.as_ref().map_or(0.0, |_| small::TALL + 16.0);
        let Some(item) = self.now.item() else {
            return card
                .child(heading("Now playing", t))
                .child(label("Nothing is playing yet.", t.muted).mt(px(6.0)))
                .children(small);
        };
        let artists: Vec<Name> = item.creators().filter_map(name_of).collect();
        let album = item.decorations.parent.as_ref();
        let album: Vec<Name> = album.and_then(|p| name_of(&p.entity)).into_iter().collect();
        let words = icon_button("lyrics", icon::lyrics, "Lyrics (Ctrl+J)", t)
            .on_click(cx.listener(|this, _, _, cx| this.open_lyrics(cx)));
        let link = web_address(&item.uri).map(|address| {
            icon_button("open-spotify", icon::out, "Open in Spotify", t)
                .on_click(move |_, _, cx| crate::outside::open(&address, cx))
        });
        let name = div()
            .mt(px(14.0))
            .font_family(title_font())
            .text_size(px(23.0))
            .line_height(px(27.0))
            .font_weight(FontWeight::EXTRA_BOLD)
            .line_clamp(2)
            .text_ellipsis()
            .child(title_of(item));
        // The names and what is below them need this much.
        let (art, art_tall) = self.on_stand(item, name, wide - 36.0, height - 150.0 - taken, t);
        let song = div().flex().flex_col().child(art).child(
            div()
                .mt(px(4.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            self.names(("now-artist", 0), &artists, t, cx)
                                .text_size(px(16.0))
                                .line_height(px(21.0)),
                        )
                        .child(
                            self.names(("now-album", 0), &album, t, cx)
                                .text_size(px(15.0))
                                .line_height(px(20.0))
                                .text_color(t.muted),
                        ),
                )
                .child(words)
                .children(link),
        );
        let song = appear(song, format!("song {}", item.uri));
        if !self.settings.look.up_next {
            return card.child(song).children(small);
        }

        // Only as many as fit, so the list is never cut through a row.
        let room = ((height - 222.0 - art_tall - taken) / 48.0).clamp(0.0, 12.0) as usize;
        let mut wait = self
            .now
            .progress(now_ms())
            .map(|(position, length)| length - position);
        let next: Vec<_> = self
            .now
            .upcoming
            .iter()
            .take(room)
            .enumerate()
            .map(|(i, entry)| {
                let starts = wait;
                wait = wait.zip(entry.item.duration_ms()).map(|(w, d)| w + d);
                let row = div()
                    .id(("next-song", i))
                    // The light under the pointer goes a little past the texts.
                    .mx(px(-8.0))
                    .px(px(8.0))
                    .rounded(corner(10.0));
                self.plays_from_queue(row, i, t, cx)
                    .h(px(48.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(self.song_art(&entry.item, 36.0, t))
                    .child(two_lines(title_of(&entry.item), artists_of(&entry.item), t))
                    .children(starts.map(|ms| label(format!("in {}", clock(ms)), t.muted)))
            })
            .collect();
        card.child(song)
            .children(small)
            .when(!next.is_empty(), |card| {
                card.child(div().mt(px(20.0)).mb(px(4.0)).child(heading("Up next", t)))
                    .children(next)
            })
    }

    fn content(&self, t: Theme, cx: &mut Context<Self>) -> AnyElement {
        if let Place::Options(section) = &self.place {
            return self.options_page(*section, t, cx);
        }
        // These need no account.
        match &self.place {
            Place::Collection(open) if open.is_files() => return self.collection_page(open, t, cx),
            Place::Queue if self.on_files => return self.queue_page(t, cx),
            Place::SignIn => return self.visit_page(t, cx),
            Place::Lyrics => return self.lyrics_page(t, cx),
            _ => {}
        }
        let guide = matches!(self.place, Place::Home).then(|| self.assist_page(t, cx));
        let (key, body) = match &self.account {
            _ if matches!(guide, Some(Some(_))) => ("guide", guide.flatten().unwrap_or_else(div)),
            Account::Connected(_) => {
                return match &self.place {
                    Place::Search => self.search_page(t, cx),
                    Place::Collection(open) => self.collection_page(open, t, cx),
                    Place::Artist(open) => self.artist_page(open, t, cx),
                    Place::Queue => self.queue_page(t, cx),
                    Place::New => self.new_page(t, cx),
                    Place::Home | Place::Options(_) | Place::SignIn | Place::Lyrics => {
                        self.home_page(t, cx)
                    }
                };
            }
            Account::Restoring => (
                "restoring",
                plain_page(
                    "Opening Kelpline",
                    "Checking for a saved Spotify session.",
                    t,
                ),
            ),
            Account::Waiting { page: address, .. } => {
                let address = address.clone();
                let again = button(
                    "open-again",
                    "Open the page again",
                    true,
                    t,
                    move |_, _, cx| crate::outside::open(&address, cx),
                );
                let cancel = button(
                    "cancel",
                    "Cancel sign-in",
                    false,
                    t,
                    cx.listener(|this, _, _, _| this.cancel_sign_in()),
                );
                let intro = "Press Agree on Spotify's page there. Kelpline waits for 15 minutes.";
                (
                    "waiting",
                    plain_page("Finish in your browser", intro, t)
                        .child(actions().child(again).child(cancel)),
                )
            }
            Account::SignedOut { problem } => match self.settings.through_app {
                true => ("through-app", self.app_page(problem.clone(), t, cx)),
                false => ("setup", self.setup(problem.clone(), t, cx)),
            },
        };
        div()
            .id("content")
            .size_full()
            .overflow_y_scroll()
            .px(px(28.0))
            .pt(px(28.0))
            .pb(px(END_ROOM))
            .child(appear(body, key))
            .into_any_element()
    }

    /// For people who play through Spotify's app and have no account connected here.
    fn app_page(&self, problem: Option<SharedString>, t: Theme, cx: &mut Context<Self>) -> Div {
        let intro = "Kelpline shows the song, takes its colours, and has the controls below. Choose music in Spotify's app.";
        plain_page("Playing through Spotify's app", intro, t)
            .child(
                actions()
                    .child(button("open-spotify", "Open Spotify", true, t, |_, _, cx| {
                        crate::outside::open(super::SPOTIFY_APP, cx)
                    }))
                    .child(button(
                        "log-in",
                        "Play in Kelpline instead",
                        false,
                        t,
                        cx.listener(|this, _, _, cx| this.log_in(cx)),
                    )),
            )
            .child(div().mt(px(34.0)).child(heading("Your playlists and search here", t)))
            .child(label(
                "With Premium, Kelpline can show them as well. Spotify wants a form for that, which is filled in for you.",
                t.muted,
            ))
            .children(problem.map(|problem| fault(problem, t)))
            .child(actions().child(button(
                "bring",
                "Bring them here",
                false,
                t,
                cx.listener(|this, _, _, cx| this.bring_playlists(cx)),
            )))
            .child(self.terms(t, cx))
    }

    /// The home page while no account is connected.
    fn setup(&self, problem: Option<SharedString>, t: Theme, cx: &mut Context<Self>) -> Div {
        self.sources(t, cx)
            .children(problem.map(|problem| fault(problem, t).mt(px(18.0))))
    }

    /// The strip along the top. The window's own buttons are on their own at its
    /// end, well away from the search box.
    pub(super) fn strip(&self, layout: Layout, t: Theme, cx: &Context<Self>) -> impl IntoElement {
        let control = |id: &'static str, path: &'static str, area: WindowControlArea| {
            div()
                .id(id)
                .w(px(46.0))
                .h(px(STRIP - 12.0))
                .rounded(corner(12.0))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .hover(|s| s.bg(t.raised))
                .window_control_area(area)
                .child(glyph(path, 20.0, t.text))
        };
        let connected = matches!(self.account, Account::Connected(_));
        let (path, about) = if layout.names {
            (icon::fold, "Show only covers")
        } else {
            (icon::unfold, "Show playlist names")
        };
        // The settings have a list of their own beside the library, which is folded then.
        let fold = match makes_room() {
            true => icon_button("fold", path, "Leave the settings to unfold it", t).opacity(0.4),
            false => icon_button("fold", path, about, t)
                .on_click(cx.listener(|this, _, _, cx| this.fold_library(cx))),
        };
        let back = icon_button("back", icon::back, "Back (Alt+Left)", t)
            .on_click(cx.listener(|this, _, _, cx| this.go_back(cx)));
        let filled = !self.search_box.read(cx).is_empty();
        let search = div()
            .flex_1()
            .max_w(px(560.0))
            .h(px(STRIP - 12.0))
            .pl(px(14.0))
            .pr(px(4.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .rounded(corner(16.0))
            .bg(t.well(0.28))
            .border_1()
            .border_color(t.rule)
            .child(glyph(icon::search, 19.0, t.muted))
            .child(
                div()
                    .flex_1()
                    .text_size(px(16.0))
                    .line_height(px(22.0))
                    .child(self.search_box.clone()),
            )
            .when(filled, |b| {
                b.child(
                    icon_button("clear-search", icon::close, "Clear the search", t)
                        .size(px(32.0))
                        .on_click(cx.listener(|this, _, _, cx| this.clear_search(cx))),
                )
            });
        panel(t)
            .size_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .child(fold)
            .when(self.can_go_back(), |strip| strip.child(back))
            .when(connected, |strip| strip.child(search))
            .child(
                div()
                    .flex_1()
                    .min_w(px(24.0))
                    .h_full()
                    .flex()
                    .items_center()
                    .window_control_area(WindowControlArea::Drag)
                    .when(!connected, |d| d.child(heading("Kelpline", t))),
            )
            .children(self.profile_button(t, cx))
            .child(control("minimize", icon::minimize, WindowControlArea::Min))
            .child(control("maximize", icon::maximize, WindowControlArea::Max))
            .child(control("close", icon::close, WindowControlArea::Close))
    }

    /// The user's picture, or the first letter of their name.
    pub(super) fn face(&self, side: f32, t: Theme) -> AnyElement {
        let you = self.profile.as_ref();
        let size = Size::for_width(side * self.dots);
        let picture = you.and_then(|you| {
            let address = match size {
                Size::Small => you.small.as_deref().or(you.image.as_deref()),
                _ => you.image.as_deref(),
            };
            self.pictures.borrow_mut().get(address?, size)
        });
        if let Some(picture) = picture {
            return img(picture)
                .size(px(side))
                .flex_none()
                .rounded_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element();
        }
        let letter = you.and_then(|you| you.name.trim().chars().next());
        let letter = letter.map(|c| SharedString::from(c.to_uppercase().to_string()));
        div()
            .size(px(side))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(t.flow(135.0))
            .text_color(t.on_signal)
            .text_size(px(side * 0.46))
            .font_weight(FontWeight::EXTRA_BOLD)
            .children(letter)
            .into_any_element()
    }

    /// Who is signed in, with a menu.
    fn profile_button(&self, t: Theme, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let you = self.profile.as_ref()?;
        let named = self.page_width >= 620.0;
        let button = div()
            .id("profile")
            .tab_index(0)
            .h(px(STRIP - 12.0))
            .pl(px(5.0))
            .pr(px(if named { 14.0 } else { 5.0 }))
            .mr(px(6.0))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .rounded_full()
            .cursor_pointer()
            .hover(|s| s.bg(t.raised))
            .focus_visible(|s| s.bg(t.raised))
            .on_click(cx.listener(|this, e: &ClickEvent, window, cx| {
                // Below the strip, whatever part of the button was pressed.
                let edge = window.viewport_size().width - px(150.0);
                let at = point(e.position().x.min(edge), px(STRIP + shape().gap + 8.0));
                this.open_profile_menu(at, cx);
            }))
            .child(self.face(30.0, t));
        Some(match named {
            true => button.child(
                div()
                    .max_w(px(150.0))
                    .truncate()
                    .text_size(px(15.0))
                    .font_weight(FontWeight::BOLD)
                    .child(SharedString::from(you.name.clone())),
            ),
            false => button.tooltip(tip(you.name.clone(), t)),
        })
    }

    /// Switches between names and covers in the library.
    fn fold_library(&mut self, cx: &mut Context<Self>) {
        let rail = &mut self.settings.look.rail;
        *rail = match rail {
            Rail::Names => Rail::Covers,
            Rail::Covers => Rail::Names,
        };
        self.settings_changed(cx);
    }

    /// A short message near the bottom of the page.
    fn notice(&self, t: Theme) -> Option<AnyElement> {
        let text = self.notice.clone()?;
        let above = match shape().player {
            Player::Floating => FLOAT + 28.0,
            _ => 16.0,
        };
        let strip = div()
            .absolute()
            .left(px(16.0))
            .right(px(16.0))
            .bottom(px(above))
            .flex()
            .justify_center()
            .child(
                overlay(t)
                    .rounded(corner(16.0))
                    .px(px(18.0))
                    .py(px(10.0))
                    .child(label(text, t.text).relative()),
            );
        Some(appear(strip, format!("notice {}", self.notice_turn)))
    }
}

/// The parts of the window that change by themselves. Each is a view that GPUI
/// draws again only when something in it changed, so scrolling a list costs
/// nothing in the others. They can't be inside one another or inside another
/// reused view: GPUI reuses nothing within a view that it draws again.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Library,
    Page,
    Card,
    Player,
}

pub(super) struct Pane {
    shell: WeakEntity<Shell>,
    part: Part,
}

pub(super) struct Panes {
    library: Handle<Pane>,
    page: Handle<Pane>,
    card: Handle<Pane>,
    player: Handle<Pane>,
}

impl Panes {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        let shell = cx.entity();
        let mut pane = |part| {
            cx.new(|cx| {
                cx.observe(&shell, |_, _, cx| cx.notify()).detach();
                if matches!(part, Part::Page) {
                    cx.subscribe(&shell, |_, _, _: &Frame, cx| cx.notify())
                        .detach();
                }
                if matches!(part, Part::Card | Part::Player) {
                    cx.subscribe(&shell, |_, _, _: &Second, cx| cx.notify())
                        .detach();
                }
                Pane {
                    shell: shell.downgrade(),
                    part,
                }
            })
        };
        Self {
            library: pane(Part::Library),
            page: pane(Part::Page),
            card: pane(Part::Card),
            player: pane(Part::Player),
        }
    }
}

/// A window's size in the design's own units, whatever size the user chose.
fn design_size(window: &Window) -> (f32, f32) {
    let size = window.viewport_size();
    let scale = shape().scale;
    (
        f32::from(size.width) / scale,
        f32::from(size.height) / scale,
    )
}

impl Render for Pane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let part = self.part;
        let (width, height) = design_size(window);
        let layout = Layout::of(width);
        let drawn = self.shell.update(cx, |shell, cx| {
            let t = Theme::from(shell.colours.at(Instant::now()).0);
            let floats = shape().player == Player::Floating;
            let drawn = match part {
                Part::Library => {
                    let layout = layout.sliding(&shell.slides, Instant::now());
                    shell.library(layout, t, cx).into_any_element()
                }
                Part::Page => shell.page(t, cx).into_any_element(),
                Part::Card => {
                    let dock = if floats { 0.0 } else { DOCK + layout.gap };
                    let taken = STRIP + 3.0 * layout.gap + dock;
                    shell.now_playing(height - taken, t, cx).into_any_element()
                }
                Part::Player => {
                    let width = match floats {
                        true => layout.page - 32.0,
                        false => width - 2.0 * layout.gap,
                    };
                    let with_cover = layout.card.is_none();
                    shell.player(width, with_cover, t, cx).into_any_element()
                }
            };
            shell.fetch_pictures(cx);
            drawn
        });
        drawn.unwrap_or_else(|_| div().into_any_element())
    }
}

impl Shell {
    fn page(&mut self, t: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        self.beat_places.borrow_mut().clear();
        let floats = shape().player == Player::Floating;
        let place = self.page_place.clone();
        panel(t)
            .relative()
            .size_full()
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, _, cx| this.go_back(cx)),
            )
            .child(
                canvas(move |bounds, _, _| place.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(
                // Lists end above a floating player, so that it never cuts
                // through a row.
                div()
                    .size_full()
                    .when(floats, |d| d.pb(px(16.0 + FLOAT + 6.0)))
                    .child(self.content(t, cx)),
            )
    }
}

/// A pane with a size that doesn't depend on what is in it, which lets GPUI use
/// the last drawing of it again.
fn fixed(
    pane: &Handle<Pane>,
    size: impl FnOnce(StyleRefinement) -> StyleRefinement,
) -> gpui::ViewElement<AnyView> {
    AnyView::from(pane.clone()).cached(size(StyleRefinement::default()))
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (palette, fading) = self.colours.at(Instant::now());
        if fading {
            window.request_animation_frame();
        }
        let t = Theme::from(palette);
        let (width, height) = design_size(window);
        let layout = Layout::of(width);
        for input in [
            &self.search_box,
            &self.find_box,
            &self.seek_box,
            &self.name_box,
        ] {
            input.update(cx, |input, _| input.theme = t);
        }
        self.page_width = layout.page;
        self.dots = window.scale_factor() * shape().scale;
        self.fit_covers(layout.page);

        let gap = px(layout.gap);
        let floats = shape().player == Player::Floating;
        let player = if floats {
            FLOAT + 22.0
        } else {
            DOCK + layout.gap
        };
        self.page_height = height - STRIP - 3.0 * layout.gap - player;
        let now = Instant::now();
        let gently = self.settings.look.movement != Movement::Off;
        self.slides.aim(layout, gently, now);
        let slides = self.slides.moves(now);
        if slides {
            window.request_animation_frame();
        }
        self.tend_small(layout.card.is_some(), !slides, !fading, t);
        let (library, shown) = (self.slides.library.width(now), self.slides.card.width(now));
        let wide = shape().card_width();
        self.turns_shown
            .set(self.welcome.is_none() && shown >= wide);
        let card = (shown > 0.5).then(|| {
            // The card keeps its width while the room for it opens or closes.
            let whole = shown >= wide;
            let card = fixed(&self.panes.card, |s| s.w(px(wide)).h_full().flex_none());
            let room = div()
                .w(px(shown))
                .h_full()
                .flex_none()
                .when(!whole, |d| d.overflow_hidden().opacity(shown / wide))
                .child(card);
            // The gap beside it goes along, or the page would jump at the end.
            let gone = px(layout.gap * (shown / wide - 1.0));
            let side = self.slides.side;
            let room = match side {
                Side::Left => room.mr(gone),
                _ => room.ml(gone),
            };
            (side, room)
        });
        let (left, right) = match card {
            Some((Side::Right, card)) => (None, Some(card)),
            other => (other.map(|(_, card)| card), None),
        };
        let row = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .gap(gap)
            .child(fixed(&self.panes.library, |s| {
                s.w(px(library)).h_full().flex_none()
            }))
            .children(left)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(fixed(&self.panes.page, |s| s.size_full()))
                    .when(floats, |page| {
                        page.child(
                            floating(t)
                                .absolute()
                                .bottom(px(16.0))
                                .left(px(16.0))
                                .right(px(16.0))
                                .h(px(FLOAT))
                                .child(fixed(&self.panes.player, |s| s.size_full())),
                        )
                    })
                    .children(
                        layout
                            .card
                            .is_none()
                            .then(|| self.small_over_page(t))
                            .flatten(),
                    )
                    .children(self.notice(t)),
            )
            .children(right);
        let dock = (!floats).then(|| {
            panel(t)
                .w_full()
                .h(px(DOCK))
                .flex_none()
                .child(fixed(&self.panes.player, |s| s.size_full()))
        });
        let (above, below) = match shape().player {
            Player::Top => (dock, None),
            _ => (None, dock),
        };
        let body = div()
            .absolute()
            .size_full()
            .px(gap)
            .pb(gap)
            // The strip itself is drawn in stage.rs.
            .pt(px(STRIP + 2.0 * layout.gap))
            .flex()
            .flex_col()
            .gap(gap);
        if let Some(step) = self.welcome {
            return div()
                .size_full()
                .child(body.child(self.welcome_view(step, t, cx)));
        }
        div()
            .size_full()
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.take_keyboard()))
            .child(body.children(above).child(row).children(below))
            .children(self.tuner_view(layout, (width, height), t, cx))
            .children(self.menu_view(t, cx))
    }
}

/// The cover the player has for a place this many screen pixels wide. Its large
/// one takes a hundred times the memory of its small one.
pub(super) fn cover_for(item: &Entity, pixels: f32) -> Option<&str> {
    let covers = &item.decorations.visual_identity.as_ref()?.cover;
    let named = |name: &str| covers.iter().find(|c| c.size == name);
    let sizes = [("small", 76.0), ("default", 360.0), ("large", f32::MAX)];
    let sizes = sizes.into_iter().filter(|(_, most)| pixels <= *most);
    sizes
        .into_iter()
        .find_map(|(name, _)| named(name))
        .or(covers.first())
        .map(|c| c.url.as_str())
}

/// The cover for the card, which the colours and Windows use as well.
pub(super) fn cover_of(item: &Entity) -> Option<&str> {
    cover_for(item, 300.0)
}

/// The music files, as something that can be opened.
pub(super) fn all_files() -> Card {
    Card {
        uri: FILES.into(),
        name: "On this PC".into(),
        ..Card::default()
    }
}

/// The liked songs, as something that can be opened.
fn liked() -> Card {
    Card {
        uri: LIKED.into(),
        name: "Liked songs".into(),
        ..Card::default()
    }
}

/// An artist or album the player mentioned, with its page if it has one.
pub(super) fn name_of(entity: &Entity) -> Option<Name> {
    Some(Name {
        name: entity.name()?.to_owned(),
        uri: (!entity.is_empty()).then(|| entity.uri.clone()),
    })
}

pub(super) fn title_of(item: &Entity) -> SharedString {
    item.name().unwrap_or("Untitled").to_owned().into()
}

pub(super) fn artists_of(item: &Entity) -> SharedString {
    item.creators()
        .filter_map(Entity::name)
        .collect::<Vec<_>>()
        .join(", ")
        .into()
}

/// The public page for a Spotify URI, for the required link back to Spotify.
pub(super) fn web_address(uri: &str) -> Option<String> {
    let mut parts = uri.split(':');
    let (scheme, kind, id) = (parts.next()?, parts.next()?, parts.next()?);
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric());
    (scheme == "spotify" && plain(kind) && plain(id) && parts.next().is_none())
        .then(|| format!("https://open.spotify.com/{kind}/{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        settings::{Look, Skin},
        shape::{Shape, set_shape},
    };

    #[test]
    fn only_plain_spotify_addresses_become_links() {
        assert_eq!(
            web_address("spotify:track:abc123").as_deref(),
            Some("https://open.spotify.com/track/abc123")
        );
        for bad in [
            "",
            "spotify:track",
            "other:track:a",
            "spotify:track:a/../b",
            LIKED,
        ] {
            assert_eq!(web_address(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_folding_library_starts_where_it_is_and_arrives() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let mut slide = Slide::at(NAMES);
        slide.aim(COVERS, true, start);
        assert_eq!(slide.width(start), NAMES);
        let half = slide.width(after(100));
        assert!(half < NAMES && half > COVERS && slide.moves(after(100)));
        // Turned around on the way, it doesn't jump.
        slide.aim(NAMES, true, after(100));
        assert!((slide.width(after(100)) - half).abs() < 0.01);
        assert_eq!(slide.width(after(600)), NAMES);
        assert!(!slide.moves(after(600)));
        slide.aim(COVERS, false, after(700));
        assert_eq!(slide.width(after(700)), COVERS);
    }

    #[test]
    fn the_open_page_always_keeps_room() {
        for skin in Skin::ALL {
            for card in [Side::Left, Side::Right, Side::Hidden] {
                let look = Look {
                    card,
                    ..Look::of(skin)
                };
                set_shape(Shape::from(&look));
                // The smallest window at the largest interface size.
                for width in (514..2600).step_by(14) {
                    let layout = Layout::of(width as f32);
                    let least = if width >= 720 { PAGE_MIN } else { 350.0 };
                    assert!(layout.page >= least, "{layout:?} at {width} in {skin:?}");
                    assert!(layout.card.is_none() || layout.card == Some(card));
                }
            }
        }
        set_shape(Shape::from(&Look::default()));
        let usual = Layout::of(1280.0);
        assert!(usual.names && usual.card == Some(Side::Right));
        // The names go before the page gets cramped.
        assert!(!Layout::of(820.0).names);
    }
}
