//! The handle beside a long list, which can be dragged to any place in it. Places
//! are worked out from the height of a row, because most rows are never drawn.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, Context, DispatchPhase, ListOffset, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, SharedString, canvas, div, prelude::*,
};

use super::{Shell, browse::Place, view::Measured};
use crate::{shape::px, theme::Theme};

/// Short enough to show how long a list is, and long enough to take hold of.
const SHORTEST: f32 = 48.0;

/// The heights of a list's parts on screen: a header, rows of one height, and the
/// space at the end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Extent {
    pub header: f32,
    pub row: f32,
    pub rows: usize,
    pub end: f32,
    /// How much of it can be seen at once.
    pub view: f32,
}

impl Extent {
    fn whole(&self) -> f32 {
        self.header + self.row * self.rows as f32 + self.end
    }

    /// How far it can be scrolled.
    fn most(&self) -> f32 {
        (self.whole() - self.view).max(0.0)
    }

    pub fn above(&self, at: ListOffset) -> f32 {
        let before = match at.item_ix {
            0 => 0.0,
            n => self.header + self.row * (n - 1).min(self.rows) as f32,
        };
        before + f32::from(at.offset_in_item)
    }

    fn place(&self, from_top: f32) -> ListOffset {
        if from_top < self.header {
            return ListOffset {
                item_ix: 0,
                offset_in_item: gpui::px(from_top.max(0.0)),
            };
        }
        let rows = (from_top - self.header) / self.row;
        ListOffset {
            item_ix: 1 + rows as usize,
            offset_in_item: gpui::px(rows.fract() * self.row),
        }
    }

    /// The row in the middle of what can be seen, counted from 1.
    fn middle(&self, from_top: f32) -> usize {
        let row = (from_top + self.view / 2.0 - self.header) / self.row;
        (row.max(0.0) as usize + 1).min(self.rows.max(1))
    }

    /// How long the handle is on a line of this length.
    fn handle(&self, line: f32, shortest: f32) -> f32 {
        (line * self.view / self.whole()).max(shortest).min(line)
    }
}

#[derive(Default)]
pub(super) struct Scroll {
    line: Measured,
    /// Where on the handle the pointer took hold of it.
    held: Rc<Cell<Option<f32>>>,
}

impl Shell {
    fn list_extent(&self) -> Option<(&gpui::ListState, Extent)> {
        match &self.place {
            Place::Collection(open) => Some((open.list(), open.extent())),
            _ => None,
        }
    }

    /// Goes to the place that the pointer has dragged the handle to.
    fn drag_list(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let (Some((list, extent)), Some(held)) = (self.list_extent(), self.scroll.held.get())
        else {
            return;
        };
        let line = self.scroll.line.get();
        let length = f32::from(line.size.height);
        let room = length - extent.handle(length, f32::from(px(SHORTEST)));
        let part = ((f32::from(y - line.top()) - held) / room.max(1.0)).clamp(0.0, 1.0);
        list.scroll_to(extent.place(part * extent.most()));
        cx.notify();
    }

    /// Takes hold of the handle, or brings it to the pointer when that is beside it.
    fn hold_list(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let Some((list, extent)) = self.list_extent() else {
            return;
        };
        let line = self.scroll.line.get();
        let length = f32::from(line.size.height);
        let handle = extent.handle(length, f32::from(px(SHORTEST)));
        let part = extent.above(list.logical_scroll_top()) / extent.most().max(1.0);
        let on_it = f32::from(y - line.top()) - part.min(1.0) * (length - handle);
        let held = match (0.0..=handle).contains(&on_it) {
            true => on_it,
            false => handle / 2.0,
        };
        self.scroll.held.set(Some(held));
        self.drag_list(y, cx);
    }

    /// The handle for the open list. Lists that nearly fit have none.
    pub(super) fn scroll_handle(&self, t: Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let (list, extent) = self.list_extent()?;
        if extent.most() < extent.view * 0.25 {
            return None;
        }
        let length = match f32::from(self.scroll.line.get().size.height) {
            // Not drawn yet.
            0.0 => extent.view,
            length => length,
        };
        let handle = extent.handle(length, f32::from(px(SHORTEST)));
        let from_top = extent.above(list.logical_scroll_top());
        let at = (from_top / extent.most()).min(1.0) * (length - handle);
        let held = self.scroll.held.get().is_some();

        let (line, holding, shell) = (
            self.scroll.line.clone(),
            self.scroll.held.clone(),
            cx.weak_entity(),
        );
        // Dragging goes on beside the line, until the button is let go.
        let follow = canvas(
            move |bounds, _, _| line.set(bounds),
            move |_, _, window, _| {
                window.on_mouse_event({
                    let (holding, shell) = (holding.clone(), shell.clone());
                    move |e: &MouseMoveEvent, phase, _, cx| {
                        if phase != DispatchPhase::Capture || holding.get().is_none() {
                            return;
                        }
                        cx.stop_propagation();
                        let pressed = e.pressed_button == Some(MouseButton::Left);
                        shell
                            .update(cx, |this, cx| match pressed {
                                true => this.drag_list(e.position.y, cx),
                                false => {
                                    this.scroll.held.set(None);
                                    cx.notify();
                                }
                            })
                            .ok();
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                    if holding.take().is_some() {
                        shell.update(cx, |_, cx| cx.notify()).ok();
                    }
                });
            },
        )
        .absolute()
        .size_full();
        let (width, colour) = match held {
            true => (10.0, t.signal),
            false => (6.0, t.wash(0.34)),
        };
        let bubble = held.then(|| {
            let text = format!("{} of {}", extent.middle(from_top), extent.rows);
            div()
                .absolute()
                .top(gpui::px(at + handle / 2.0) - px(17.0))
                .right(px(24.0))
                .h(px(34.0))
                .px(px(14.0))
                .flex()
                .items_center()
                .rounded_full()
                .bg(t.signal)
                .text_color(t.on_signal)
                .text_size(px(15.0))
                .font_weight(gpui::FontWeight::BOLD)
                .whitespace_nowrap()
                .child(SharedString::from(text))
        });
        let line = div()
            .id("scroll-line")
            .absolute()
            .top(px(4.0))
            .bottom(px(4.0))
            .right(px(1.0))
            .w(px(18.0))
            .block_mouse_except_scroll()
            .cursor_pointer()
            .group("scroll-line")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.hold_list(e.position.y, cx);
                }),
            )
            .child(follow)
            .child(
                div()
                    .absolute()
                    .top(gpui::px(at))
                    .right(px(4.0))
                    .h(gpui::px(handle))
                    .w(px(width))
                    .rounded_full()
                    .bg(colour)
                    .group_hover("scroll-line", |s| s.w(px(10.0)).bg(t.signal)),
            )
            .children(bubble);
        Some(line.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Extent = Extent {
        header: 200.0,
        row: 50.0,
        rows: 1000,
        end: 24.0,
        view: 600.0,
    };

    #[test]
    fn a_place_in_the_list_and_back() {
        for from_top in [0.0, 150.0, 200.0, 225.0, 12_345.0, LONG.most()] {
            let there = LONG.place(from_top);
            assert!((LONG.above(there) - from_top).abs() < 0.1, "{from_top}");
        }
        assert_eq!(LONG.place(-5.0), LONG.place(0.0));
        assert_eq!(LONG.place(251.0).item_ix, 2);
    }

    #[test]
    fn the_end_shows_the_last_song() {
        let last = LONG.place(LONG.most());
        // The view holds 11.5 rows and the end space.
        assert_eq!(last.item_ix, 989);
        assert_eq!(LONG.middle(0.0), 3);
        assert_eq!(LONG.middle(LONG.most()), 995);
        assert_eq!(LONG.middle(1e9), 1000);
    }

    #[test]
    fn the_handle_shows_how_long_the_list_is() {
        let short = Extent { rows: 20, ..LONG };
        assert!(short.handle(500.0, 40.0) > 240.0);
        assert_eq!(LONG.handle(500.0, 40.0), 40.0);
        assert_eq!(Extent { rows: 1, ..LONG }.most(), 0.0);
    }
}
