//! A small player that stays on top of other windows.

use std::time::Instant;

use gpui::{
    Bounds, Context, Entity as Handle, IntoElement, Render, Window, WindowBounds,
    WindowControlArea, WindowKind, WindowOptions, div, point, prelude::*, relative, size,
};

use super::{
    Second, Shell,
    browse::two_lines,
    view::{artists_of, glyph, title_of},
};
use crate::{
    assets::icon,
    player::now_ms,
    shape::{font, px, shape},
    theme::Theme,
};

const WIDTH: f32 = 390.0;
const HEIGHT: f32 = 92.0;
/// How far from the corner of the screen it opens.
const MARGIN: f32 = 24.0;

struct Mini {
    shell: Handle<Shell>,
}

impl Shell {
    pub(super) fn toggle_mini(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.mini.take() {
            // A window that is already gone has nothing to close.
            if open
                .update(cx, |_, window, _| window.remove_window())
                .is_ok()
            {
                return;
            }
        }
        let scale = shape().scale;
        let (width, height) = (gpui::px(WIDTH * scale), gpui::px(HEIGHT * scale));
        let screen = cx.primary_display().map(|d| d.bounds());
        let corner = screen.map_or(point(gpui::px(80.0), gpui::px(80.0)), |s| {
            // Clear of the taskbar as well.
            point(
                s.right() - width - gpui::px(MARGIN),
                s.bottom() - height - gpui::px(MARGIN + 48.0),
            )
        });
        let shell = cx.entity();
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    corner,
                    size(width, height),
                ))),
                titlebar: None,
                kind: WindowKind::PopUp,
                is_resizable: false,
                is_minimizable: false,
                focus: false,
                ..Default::default()
            },
            |_, cx| {
                cx.new(|cx| {
                    cx.observe(&shell, |_, _, cx| cx.notify()).detach();
                    cx.subscribe(&shell, |_, _, _: &Second, cx| cx.notify())
                        .detach();
                    Mini { shell }
                })
            },
        );
        cx.spawn(async move |this, cx| {
            let opened = opened.await;
            this.update(cx, |this, cx| match opened {
                Ok(window) => this.mini = Some(window.into()),
                Err(_) => this.announce("The mini player couldn't be opened.", cx),
            })
            .ok();
        })
        .detach();
    }
}

impl Render for Mini {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = self.shell.read(cx);
        let (palette, fading) = shell.colours.at(Instant::now());
        if fading {
            window.request_animation_frame();
        }
        let t = Theme::from(palette);
        let item = shell.now.item();
        let played = shell
            .now
            .progress(now_ms())
            .map_or(0.0, |(at, length)| (at / length).clamp(0.0, 1.0) as f32);
        let words = match item {
            Some(item) => two_lines(title_of(item), artists_of(item), t),
            None => two_lines("Kelpline", shell.status(), t),
        };
        let cover = match item {
            Some(item) => shell.song_art(item, 60.0, t),
            None => shell.art(None, None, 60.0, t),
        };
        let play_icon = if shell.now.is_playing() {
            icon::pause
        } else {
            icon::play
        };
        let press =
            |id: &'static str, path: &'static str, run: fn(&mut Shell, &mut Context<Shell>)| {
                let shell = self.shell.clone();
                div()
                    .id(id)
                    .size(px(34.0))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|s| s.bg(t.raised))
                    .active(|s| s.opacity(0.7))
                    .on_click(move |_, _, cx| shell.update(cx, run))
                    .child(glyph(path, 20.0, t.text))
            };
        let shell = self.shell.clone();
        let close = press("mini-close", icon::close, |s, _| s.mini = None).on_click(
            move |_, window, cx| {
                shell.update(cx, |shell, _| shell.mini = None);
                window.remove_window();
            },
        );
        let row = div()
            .id("mini")
            .size_full()
            .px(px(14.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(cover)
            .child(words)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .child(press("mini-previous", icon::previous, |s, _| s.skip(false)))
                    .child(press("mini-play", play_icon, Shell::toggle_play))
                    .child(press("mini-next", icon::next, |s, _| s.skip(true)))
                    .child(close),
            );
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(t.sheet)
            .border_1()
            .border_color(t.rule)
            .font_family(font())
            .text_color(t.text)
            .child(
                div()
                    .absolute()
                    .size_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(row)
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .h(px(3.0))
                    .w(relative(played))
                    .bg(t.signal),
            )
    }
}
