//! The controls that settings are changed with: sliders, choices and switches.
//! Each works with the mouse, with Tab and with the arrow keys.

use std::{cell::Cell, time::Duration};

use gpui::{
    Animation, AnimationExt, AnyElement, Context, Div, FontWeight, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollHandle,
    SharedString, Stateful, canvas, div, ease_out_quint, prelude::*, relative,
};

use super::{
    Shell,
    view::{glyph, heading, label},
};
use crate::{
    assets::icon,
    settings::Settings,
    shape::{corner, px},
    theme::Theme,
};

/// A number the user sets by dragging. They are all constants, so a drag only
/// has to remember which one it belongs to.
pub(super) struct Slider {
    pub id: &'static str,
    pub from: f32,
    pub to: f32,
    pub step: f32,
    /// Which of several like it this is, such as an equaliser band.
    pub which: usize,
    pub upright: bool,
    /// Waits until the slider is let go, because the change would move the
    /// slider itself from under the pointer.
    pub on_release: bool,
    pub read: fn(&Settings, usize) -> f32,
    pub write: fn(&mut Settings, usize, f32),
    pub show: fn(f32) -> String,
}

impl Slider {
    fn part(&self, value: f32) -> f32 {
        ((value - self.from) / (self.to - self.from)).clamp(0.0, 1.0)
    }

    /// The nearest allowed value to a place along the slider.
    fn value(&self, part: f32) -> f32 {
        let raw = self.from + part.clamp(0.0, 1.0) * (self.to - self.from);
        self.nearest(raw)
    }

    fn nearest(&self, raw: f32) -> f32 {
        let steps = ((raw - self.from) / self.step).round();
        (self.from + steps * self.step).clamp(self.from, self.to)
    }
}

thread_local! {
    static SOUGHT: Cell<Option<&'static str>> = const { Cell::new(None) };
    /// How far the open page of the settings is scrolled.
    static PAGE: ScrollHandle = ScrollHandle::new();
    /// Whether it still has to be scrolled to what was looked for.
    static BRING: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn page_scroll() -> ScrollHandle {
    PAGE.with(ScrollHandle::clone)
}

/// Scrolls to the setting that stands out, once it is drawn.
pub(super) fn bring_sought() {
    BRING.set(true);
}

/// Lies on what stands out, and scrolls the page if that isn't in sight.
fn bringer() -> impl IntoElement {
    canvas(
        |bounds, window, _| {
            if !BRING.replace(false) {
                return;
            }
            let page = page_scroll();
            let view = page.bounds();
            if bounds.top() < view.top() || bounds.bottom() > view.bottom() {
                let mut offset = page.offset();
                offset.y -= bounds.top() - view.top() - view.size.height * 0.3;
                offset.y = offset.y.min(gpui::px(0.0));
                page.set_offset(offset);
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// Lets the setting or group with this name stand out in what is drawn from here on.
pub(super) fn set_sought(name: Option<&'static str>) {
    SOUGHT.set(name);
}

fn is_sought(name: &str) -> bool {
    SOUGHT.get() == Some(name)
}

/// The space between the edge of a group and what is in it.
pub(super) const INSET: f32 = 18.0;

/// A setting's name and explanation, with its control on the right.
pub(super) fn setting(
    name: impl Into<SharedString>,
    about: impl Into<SharedString>,
    control: impl IntoElement,
    t: Theme,
) -> Div {
    let (name, about): (SharedString, SharedString) = (name.into(), about.into());
    let sought = is_sought(&name);
    div()
        .py(px(12.0))
        .when(sought, |row| {
            let row = row.mx(px(-10.0)).px(px(10.0)).rounded(corner(12.0));
            row.relative().bg(t.signal.opacity(0.16)).child(bringer())
        })
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w(px(220.0))
                .child(
                    div()
                        .text_size(px(16.0))
                        .line_height(px(22.0))
                        .font_weight(FontWeight::BOLD)
                        .child(name),
                )
                .when(!about.is_empty(), |d| d.child(label(about, t.muted))),
        )
        .child(control)
}

/// Settings that belong together, under one heading.
pub(super) fn group(title: impl Into<SharedString>, t: Theme) -> Div {
    let title: SharedString = title.into();
    let sought = is_sought(&title);
    div()
        .mb(px(14.0))
        .px(px(INSET))
        .pt(px(12.0))
        .pb(px(4.0))
        .rounded(corner(18.0))
        .border_1()
        .border_color(if sought { t.signal } else { t.wash(0.07) })
        .bg(t.wash(0.045))
        .when(sought, |group| group.relative().child(bringer()))
        .child(heading(title, t).mb(px(4.0)))
}

impl Shell {
    fn slide_to(&mut self, slider: &'static Slider, at: Point<Pixels>, cx: &mut Context<Self>) {
        let place = self.sliders.borrow().get(slider.id).map(|p| p.get());
        let Some(place) = place else { return };
        let part = if slider.upright {
            (place.bottom() - at.y) / place.size.height.max(gpui::px(1.0))
        } else {
            (at.x - place.left()) / place.size.width.max(gpui::px(1.0))
        };
        self.set_slider(slider, slider.value(part), cx);
    }

    fn set_slider(&mut self, slider: &'static Slider, value: f32, cx: &mut Context<Self>) {
        if slider.on_release && self.held.get().is_some() {
            self.pending = Some((slider.id, value));
            return cx.notify();
        }
        if (slider.read)(&self.settings, slider.which) != value {
            (slider.write)(&mut self.settings, slider.which, value);
            self.settings_changed(cx);
        }
    }

    fn let_go(&mut self, slider: &'static Slider, cx: &mut Context<Self>) {
        self.held.set(None);
        if let Some((id, value)) = self.pending.take()
            && id == slider.id
        {
            self.set_slider(slider, value, cx);
        }
    }

    /// The value to show, which may still be waiting to be applied.
    fn slider_value(&self, slider: &Slider) -> f32 {
        match self.pending {
            Some((id, value)) if id == slider.id => value,
            _ => (slider.read)(&self.settings, slider.which),
        }
    }

    fn slider_key(
        &mut self,
        slider: &'static Slider,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) {
        let now = (slider.read)(&self.settings, slider.which);
        let value = match event.keystroke.key.as_str() {
            "left" | "down" => now - slider.step,
            "right" | "up" => now + slider.step,
            "home" => slider.from,
            "end" => slider.to,
            _ => return,
        };
        cx.stop_propagation();
        self.set_slider(slider, slider.nearest(value), cx);
    }

    pub(super) fn slider(
        &self,
        slider: &'static Slider,
        t: Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let value = self.slider_value(slider);
        let part = slider.part(value);
        let place = self
            .sliders
            .borrow_mut()
            .entry(slider.id)
            .or_default()
            .clone();
        let (held, shell) = (self.held.clone(), cx.weak_entity());
        // Dragging goes on outside the slider, until the button is let go.
        let follow = canvas(
            move |bounds, _, _| place.set(bounds),
            move |_, _, window, _| {
                window.on_mouse_event({
                    let (held, shell) = (held.clone(), shell.clone());
                    move |e: &MouseMoveEvent, phase, _, cx| {
                        if phase != gpui::DispatchPhase::Capture || held.get() != Some(slider.id) {
                            return;
                        }
                        if e.pressed_button == Some(MouseButton::Left) {
                            shell
                                .update(cx, |this, cx| this.slide_to(slider, e.position, cx))
                                .ok();
                        } else {
                            shell.update(cx, |this, cx| this.let_go(slider, cx)).ok();
                        }
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                    if held.get() == Some(slider.id) {
                        shell.update(cx, |this, cx| this.let_go(slider, cx)).ok();
                    }
                });
            },
        )
        .absolute()
        .size_full();
        let knob = div()
            .absolute()
            .size(px(18.0))
            .rounded_full()
            .bg(t.text)
            .border_1()
            .border_color(t.ink.opacity(0.4));
        let body = if slider.upright {
            div()
                .relative()
                .h_full()
                .w(px(18.0))
                .flex()
                .justify_center()
                .child(follow)
                .child(
                    div()
                        .w(px(6.0))
                        .h_full()
                        .rounded_full()
                        .bg(t.raised)
                        .flex()
                        .flex_col()
                        .justify_end()
                        .child(div().h(relative(part)).rounded_full().bg(t.flow(0.0))),
                )
                .child(knob.bottom(relative(part)).mb(px(-9.0)))
        } else {
            div()
                .relative()
                .w_full()
                .h(px(18.0))
                .flex()
                .items_center()
                .child(follow)
                .child(
                    div().h(px(6.0)).w_full().rounded_full().bg(t.raised).child(
                        div()
                            .h_full()
                            .w(relative(part))
                            .rounded_full()
                            .bg(t.flow(90.0)),
                    ),
                )
                .child(knob.left(relative(part)).ml(px(-9.0)))
        };
        div()
            .id(slider.id)
            .tab_index(0)
            .cursor_pointer()
            .rounded(corner(10.0))
            .border_1()
            .border_color(t.ring.opacity(0.0))
            .focus_visible(|s| s.border_color(t.ring))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.held.set(Some(slider.id));
                    this.slide_to(slider, e.position, cx);
                }),
            )
            .on_key_down(
                cx.listener(move |this, e: &KeyDownEvent, _, cx| this.slider_key(slider, e, cx)),
            )
            .child(body)
    }

    /// A slider with its value written beside it.
    pub(super) fn slider_row(&self, slider: &'static Slider, t: Theme, cx: &Context<Self>) -> Div {
        let value = self.slider_value(slider);
        div()
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(
                self.slider(slider, t, cx)
                    .w(px(220.0))
                    .px(px(9.0))
                    .py(px(7.0)),
            )
            .child(
                label((slider.show)(value), t.text)
                    .w(px(64.0))
                    .flex_none()
                    .text_right(),
            )
    }

    /// Two or more answers side by side, one of them chosen.
    pub(super) fn choice<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        options: &[(&'static str, T)],
        chosen: T,
        write: fn(&mut Settings, T),
        t: Theme,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_wrap()
            .gap(px(4.0))
            .p(px(4.0))
            .rounded(corner(18.0))
            .bg(t.well(0.25))
            .children(options.iter().enumerate().map(|(i, (name, value))| {
                let value = *value;
                pill((id, i), *name, value == chosen, t).on_click(cx.listener(
                    move |this, _, _, cx| {
                        write(&mut this.settings, value);
                        this.settings_changed(cx);
                    },
                ))
            }))
    }

    pub(super) fn switch(
        &self,
        id: &'static str,
        on: bool,
        write: fn(&mut Settings, bool),
        t: Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .tab_index(0)
            .w(px(52.0))
            .h(px(30.0))
            .flex_none()
            .p(px(3.0))
            .flex()
            .items_center()
            .when(on, |s| s.justify_end())
            .rounded_full()
            .border_1()
            .border_color(t.rule)
            .bg(if on { t.signal } else { t.well(0.3) })
            .cursor_pointer()
            .hover(|s| s.border_color(t.ring.opacity(0.6)))
            .focus_visible(|s| s.border_color(t.ring))
            .on_click(cx.listener(move |this, _, _, cx| {
                write(&mut this.settings, !on);
                this.flipped = Some((id, this.flipped.map_or(0, |(_, turn)| turn + 1)));
                this.settings_changed(cx);
            }))
            .child(slide_over(
                self.flipped,
                id,
                on,
                // The tick says it too, for anyone who can't tell the colours apart.
                div()
                    .size(px(22.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(if on { t.on_signal } else { t.muted })
                    .when(on, |knob| knob.child(glyph(icon::check, 16.0, t.signal))),
            ))
    }
}

/// Lets the knob of the switch that was just pressed slide over to its new side.
fn slide_over(
    flipped: Option<(&'static str, u64)>,
    id: &'static str,
    on: bool,
    knob: Div,
) -> AnyElement {
    /// How far apart the two sides are.
    const APART: f32 = 22.0;
    let Some((_, turn)) = flipped.filter(|(pressed, _)| *pressed == id) else {
        return knob.into_any_element();
    };
    knob.with_animation(
        ("knob", turn),
        Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
        move |knob, moved| {
            let left = px((1.0 - moved) * APART);
            if on { knob.mr(left) } else { knob.ml(left) }
        },
    )
    .into_any_element()
}

/// One answer of a choice, or one tab.
pub(super) fn pill(
    id: impl Into<gpui::ElementId>,
    name: impl Into<SharedString>,
    chosen: bool,
    t: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .tab_index(0)
        .h(px(32.0))
        .px(px(14.0))
        .flex()
        .flex_none()
        .items_center()
        .rounded(corner(14.0))
        .border_1()
        .border_color(t.ring.opacity(0.0))
        .text_size(px(15.0))
        .font_weight(FontWeight::BOLD)
        .cursor_pointer()
        .map(|pill| match chosen {
            true => pill.bg(t.signal).text_color(t.on_signal),
            false => pill.text_color(t.text).hover(|s| s.bg(t.raised)),
        })
        .focus_visible(|s| s.border_color(t.ring))
        .child(name.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    static STEPPED: Slider = Slider {
        id: "test",
        from: 80.0,
        to: 140.0,
        step: 5.0,
        which: 0,
        upright: false,
        on_release: false,
        read: |_, _| 0.0,
        write: |_, _, _| {},
        show: |v| format!("{v}"),
    };

    #[test]
    fn sliders_stop_at_their_steps_and_ends() {
        assert_eq!(STEPPED.value(0.0), 80.0);
        assert_eq!(STEPPED.value(0.51), 110.0);
        assert_eq!(STEPPED.value(9.0), 140.0);
        assert_eq!(STEPPED.nearest(83.0), 85.0);
        assert_eq!(STEPPED.nearest(-50.0), 80.0);
        assert_eq!(STEPPED.part(110.0), 0.5);
    }
}
