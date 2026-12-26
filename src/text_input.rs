//! A one-line text box with selection, clipboard and input-method support.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementInputHandler, EntityInputHandler,
    EventEmitter, FocusHandle, Focusable, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent,
    Pixels, Point, Render, ShapedLine, SharedString, TextRun, UTF16Selection, UnderlineStyle,
    Window, actions, canvas, div, fill, point, prelude::*, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::{shape::px, theme::Theme};

actions!(
    text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        SelectHome,
        SelectEnd,
        Paste,
        Cut,
        Copy,
        Clear,
        Submit
    ]
);

pub fn bind_keys(cx: &mut App) {
    let here = Some("TextInput");
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, here),
        KeyBinding::new("delete", Delete, here),
        KeyBinding::new("left", Left, here),
        KeyBinding::new("right", Right, here),
        KeyBinding::new("shift-left", SelectLeft, here),
        KeyBinding::new("shift-right", SelectRight, here),
        KeyBinding::new("home", Home, here),
        KeyBinding::new("end", End, here),
        KeyBinding::new("shift-home", SelectHome, here),
        KeyBinding::new("shift-end", SelectEnd, here),
        KeyBinding::new("ctrl-a", SelectAll, here),
        KeyBinding::new("ctrl-v", Paste, here),
        KeyBinding::new("ctrl-x", Cut, here),
        KeyBinding::new("ctrl-c", Copy, here),
        KeyBinding::new("escape", Clear, here),
        KeyBinding::new("enter", Submit, here),
    ]);
}

/// The text and selection, kept apart from the window so they can be tested.
/// Offsets are bytes and always fall between whole characters.
#[derive(Default)]
struct Editor {
    text: String,
    anchor: usize,
    head: usize,
    /// Text an input method is still composing.
    marked: Option<Range<usize>>,
}

impl Editor {
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    fn move_to(&mut self, offset: usize, extend: bool) {
        self.head = offset;
        if !extend {
            self.anchor = offset;
        }
    }

    fn before(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .take_while(|i| *i < offset)
            .last()
            .unwrap_or(0)
    }

    fn after(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .find(|i| *i > offset)
            .unwrap_or(self.text.len())
    }

    fn step(&mut self, forward: bool, extend: bool) {
        let selection = self.selection();
        let target = match (extend || selection.is_empty(), forward) {
            (true, true) => self.after(self.head),
            (true, false) => self.before(self.head),
            (false, true) => selection.end,
            (false, false) => selection.start,
        };
        self.move_to(target, extend);
    }

    /// Replaces `range`, or the composing text, or the selection.
    fn replace(&mut self, range: Option<Range<usize>>, new: &str) -> Range<usize> {
        let range = range
            .or_else(|| self.marked.take())
            .unwrap_or_else(|| self.selection());
        let new = new.replace(['\r', '\n'], " ");
        self.text.replace_range(range.clone(), &new);
        self.marked = None;
        let end = range.start + new.len();
        self.move_to(end, false);
        range.start..end
    }

    fn erase(&mut self, forward: bool) {
        if self.selection().is_empty() {
            self.step(forward, true);
        }
        let range = self.selection();
        self.replace(Some(range), "");
    }

    fn to_utf16(&self, offset: usize) -> usize {
        self.text[..offset].encode_utf16().count()
    }

    fn offset_at_utf16(&self, offset: usize) -> usize {
        let mut units = 0;
        for (i, c) in self.text.char_indices() {
            if units >= offset {
                return i;
            }
            units += c.len_utf16();
        }
        self.text.len()
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.to_utf16(range.start)..self.to_utf16(range.end)
    }

    fn range_at_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_at_utf16(range.start)..self.offset_at_utf16(range.end)
    }
}

/// Sent when the text changes.
pub struct Changed(pub String);

pub struct TextInput {
    focus: FocusHandle,
    editor: Editor,
    placeholder: SharedString,
    pub theme: Theme,
    layout: Option<ShapedLine>,
    bounds: Option<Bounds<Pixels>>,
    /// How far long text is shifted left to keep the cursor in view.
    shift: Pixels,
    dragging: bool,
}

impl EventEmitter<Changed> for TextInput {}

impl TextInput {
    pub fn new(placeholder: &'static str, theme: Theme, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            editor: Editor::default(),
            placeholder: placeholder.into(),
            theme,
            layout: None,
            bounds: None,
            shift: px(0.0),
            dragging: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.editor.text
    }

    pub fn is_empty(&self) -> bool {
        self.editor.text.is_empty()
    }

    /// Puts other text in the box without reporting it as a change.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.editor.text != text {
            self.editor = Editor::default();
            self.editor.replace(None, text);
            self.shift = px(0.0);
            cx.notify();
        }
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.editor.anchor = 0;
        self.editor.head = self.editor.text.len();
        cx.notify();
    }

    fn edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Editor),
    ) {
        let before = self.editor.text.clone();
        change(&mut self.editor);
        if self.editor.text != before {
            window.notify_text_input_changed(&self.focus);
            cx.emit(Changed(self.editor.text.clone()));
        } else {
            window.notify_text_selection_changed(&self.focus);
        }
        cx.notify();
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let selection = self.editor.selection();
        if !selection.is_empty() {
            let text = self.editor.text[selection].to_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn index_at(&self, position: Point<Pixels>) -> usize {
        match (&self.layout, &self.bounds) {
            // The placeholder is laid out when there is no text to point at.
            (Some(line), Some(bounds)) if !self.editor.text.is_empty() => {
                line.closest_index_for_x(position.x - bounds.left() + self.shift)
            }
            _ => 0,
        }
    }

    fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.dragging = true;
        let at = self.index_at(e.position);
        self.edit(window, cx, |t| t.move_to(at, e.modifiers.shift));
        cx.emit(Changed(self.editor.text.clone()));
    }

    fn mouse_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.dragging {
            let at = self.index_at(e.position);
            self.edit(window, cx, |t| t.move_to(at, true));
        }
    }

    fn shape(&self, window: &Window) -> ShapedLine {
        let style = window.text_style();
        let empty = self.editor.text.is_empty();
        let (text, color) = if empty {
            (self.placeholder.clone(), self.theme.muted)
        } else {
            (self.editor.text.clone().into(), self.theme.text)
        };
        let run = |len: usize, underlined: bool| TextRun {
            len,
            font: style.font(),
            color,
            background_color: None,
            underline: underlined.then(|| UnderlineStyle {
                color: Some(color),
                thickness: px(1.0),
                wavy: false,
            }),
            strikethrough: None,
        };
        let runs: Vec<TextRun> = match &self.editor.marked {
            Some(m) if !empty => [
                run(m.start, false),
                run(m.len(), true),
                run(text.len() - m.end, false),
            ]
            .into_iter()
            .filter(|r| r.len > 0)
            .collect(),
            _ => vec![run(text.len(), false)],
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        window
            .text_system()
            .shape_line(text, font_size, &runs, None)
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let line = self.shape(window);
        let cursor = line.x_for_index(if self.editor.text.is_empty() {
            0
        } else {
            self.editor.head
        });
        let room = bounds.size.width - px(2.0);
        if cursor - self.shift > room {
            self.shift = cursor - room;
        } else if cursor < self.shift {
            self.shift = cursor;
        }
        let origin = point(bounds.left() - self.shift, bounds.top());

        let focused = self.focus.is_focused(window);
        let selection = self.editor.selection();
        if focused && !selection.is_empty() {
            let left = line.x_for_index(selection.start);
            let width = line.x_for_index(selection.end) - left;
            window.paint_quad(fill(
                Bounds::new(
                    point(origin.x + left, origin.y),
                    size(width, bounds.size.height),
                ),
                self.theme.ring.opacity(0.35),
            ));
        }
        let height = window.line_height();
        let _ = line.paint(origin, height, gpui::TextAlign::Left, None, window, cx);
        if focused && selection.is_empty() {
            window.paint_quad(fill(
                Bounds::new(
                    point(origin.x + cursor, origin.y),
                    size(px(1.5), bounds.size.height),
                ),
                self.theme.signal,
            ));
        }
        self.layout = Some(line);
        self.bounds = Some(bounds);
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.editor.range_at_utf16(&range);
        actual.replace(self.editor.range_to_utf16(&range));
        Some(self.editor.text[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.editor.range_to_utf16(&self.editor.selection()),
            reversed: self.editor.head < self.editor.anchor,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let marked = self.editor.marked.as_ref()?;
        Some(self.editor.range_to_utf16(marked))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.editor.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit(window, cx, |t| {
            let range = range.map(|r| t.range_at_utf16(&r));
            t.replace(range, new);
        });
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit(window, cx, |t| {
            let range = range.map(|r| t.range_at_utf16(&r));
            let written = t.replace(range, new);
            if let Some(selected) = selected {
                let base = t.to_utf16(written.start);
                t.anchor = t.offset_at_utf16(base + selected.start).min(written.end);
                t.head = t.offset_at_utf16(base + selected.end).min(written.end);
            }
            t.marked = (!written.is_empty()).then_some(written);
        });
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = self.layout.as_ref()?;
        let range = self.editor.range_at_utf16(&range);
        let x = |i| bounds.left() - self.shift + line.x_for_index(i);
        Some(Bounds::from_corners(
            point(x(range.start), bounds.top()),
            point(x(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.editor.to_utf16(self.index_at(point)))
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        div()
            .key_context("TextInput")
            .track_focus(&self.focus)
            .w_full()
            .cursor(CursorStyle::IBeam)
            .overflow_hidden()
            .on_action(
                cx.listener(|this, _: &Backspace, w, cx| this.edit(w, cx, |t| t.erase(false))),
            )
            .on_action(cx.listener(|this, _: &Delete, w, cx| this.edit(w, cx, |t| t.erase(true))))
            .on_action(
                cx.listener(|this, _: &Left, w, cx| this.edit(w, cx, |t| t.step(false, false))),
            )
            .on_action(
                cx.listener(|this, _: &Right, w, cx| this.edit(w, cx, |t| t.step(true, false))),
            )
            .on_action(
                cx.listener(|this, _: &SelectLeft, w, cx| {
                    this.edit(w, cx, |t| t.step(false, true))
                }),
            )
            .on_action(
                cx.listener(|this, _: &SelectRight, w, cx| {
                    this.edit(w, cx, |t| t.step(true, true))
                }),
            )
            .on_action(
                cx.listener(|this, _: &Home, w, cx| this.edit(w, cx, |t| t.move_to(0, false))),
            )
            .on_action(cx.listener(|this, _: &End, w, cx| {
                this.edit(w, cx, |t| t.move_to(t.text.len(), false))
            }))
            .on_action(
                cx.listener(|this, _: &SelectHome, w, cx| this.edit(w, cx, |t| t.move_to(0, true))),
            )
            .on_action(cx.listener(|this, _: &SelectEnd, w, cx| {
                this.edit(w, cx, |t| t.move_to(t.text.len(), true))
            }))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
            .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &Cut, w, cx| {
                this.copy(cx);
                this.edit(w, cx, |t| {
                    t.replace(None, "");
                });
            }))
            .on_action(cx.listener(|this, _: &Paste, w, cx| {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    this.edit(w, cx, |t| {
                        t.replace(None, &text);
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &Submit, _, cx| {
                cx.emit(Changed(this.editor.text.clone()));
            }))
            .on_action(cx.listener(|this, _: &Clear, w, cx| {
                this.edit(w, cx, |t| {
                    t.replace(Some(0..t.text.len()), "");
                })
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        let focus = this.read(cx).focus.clone();
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, this.clone()),
                            cx,
                        );
                        this.update(cx, |this, cx| this.paint(bounds, window, cx));
                    },
                )
                .w_full()
                .h(window.line_height()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(text: &str) -> Editor {
        let mut e = Editor::default();
        e.replace(None, text);
        e
    }

    #[test]
    fn erasing_removes_whole_characters() {
        // The last character is one symbol made of several code points.
        let mut e = editor("ab👩‍🚀");
        e.erase(false);
        assert_eq!(e.text, "ab");
        e.move_to(0, false);
        e.erase(true);
        assert_eq!(e.text, "b");
        e.move_to(0, false);
        e.erase(false);
        assert_eq!(e.text, "b");
    }

    #[test]
    fn arrows_leave_a_selection_at_its_edge() {
        let mut e = editor("hello");
        e.move_to(1, false);
        e.move_to(3, true);
        assert_eq!(e.selection(), 1..3);
        e.step(false, false);
        assert_eq!(e.selection(), 1..1);
        e.step(true, true);
        assert_eq!(e.selection(), 1..2);
    }

    #[test]
    fn typing_replaces_the_selection_and_drops_line_breaks() {
        let mut e = editor("one two");
        e.move_to(0, false);
        e.move_to(3, true);
        e.replace(None, "a\nb");
        assert_eq!(e.text, "a b two");
        assert_eq!(e.selection(), 3..3);
    }

    #[test]
    fn windows_offsets_convert_both_ways() {
        let e = editor("é🙂z");
        assert_eq!(e.to_utf16(e.text.len()), 4);
        assert_eq!(e.offset_at_utf16(3), 6);
        assert_eq!(e.range_at_utf16(&(1..3)), 2..6);
        assert_eq!(e.offset_at_utf16(99), e.text.len());
    }
}
