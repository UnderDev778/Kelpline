//! A test window for live blur. It is not part of the app.
//!
//! `glass [--still] [--no-blur]`: moving light and a scrolling list behind glass.

use std::time::Instant;

use gpui::{
    App, Bounds, BoxShadow, Context, FontWeight, Hsla, Render, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, hsla, prelude::*, px, rgb, size,
};

struct Glass {
    started: Instant,
    moving: bool,
    blur: bool,
}

const COVERS: [u32; 6] = [0xF2A900, 0x3355FF, 0xFF6B9A, 0x12B5A6, 0xE63946, 0xA8D83A];

impl Glass {
    /// A negative inset radius is the renderer's marker for glass.
    fn panel(&self, radius: f32, tint: Hsla) -> gpui::Div {
        let panel = div()
            .absolute()
            .rounded(px(28.0))
            .border_1()
            .border_color(hsla(0.0, 0.0, 1.0, 0.45))
            .overflow_hidden();
        if self.blur {
            panel.shadow(vec![
                BoxShadow::new(px(0.0), px(0.0), tint)
                    .blur_radius(px(-radius))
                    .inset(),
            ])
        } else {
            panel.bg(tint)
        }
    }
}

impl Render for Glass {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let time = if self.moving {
            window.request_animation_frame();
            self.started.elapsed().as_secs_f32()
        } else {
            0.0
        };
        let lights = [
            (0xF2A900, -80.0, -60.0, 520.0, 0.21),
            (0xE2401B, 260.0, 360.0, 560.0, 0.17),
            (0x3A2BC4, 820.0, -120.0, 620.0, 0.13),
            (0x12B5A6, 900.0, 480.0, 420.0, 0.24),
        ];
        let field = lights.map(|(color, x, y, side, speed)| {
            let turn = time * speed * std::f32::consts::TAU;
            div()
                .absolute()
                .left(px(x + turn.sin() * 90.0))
                .top(px(y + turn.cos() * 70.0))
                .size(px(side))
                .rounded_full()
                .shadow(vec![
                    BoxShadow::new(px(0.0), px(0.0), rgb(color).into()).blur_radius(px(80.0)),
                ])
        });
        let scroll = (time * 60.0) % 56.0;
        let rows = (0..17).map(|i| {
            let step = i + (time * 60.0 / 56.0) as usize;
            div()
                .h(px(56.0))
                .flex()
                .items_center()
                .gap(px(16.0))
                .px(px(28.0))
                .child(
                    div()
                        .size(px(40.0))
                        .rounded(px(4.0))
                        .bg(rgb(COVERS[step % COVERS.len()])),
                )
                .child(div().flex_1().child(format!("Made-up Track {step}")))
                .child("3:24")
        });
        let dark = hsla(0.7, 0.67, 0.12, 0.46);
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(rgb(0x1B1250))
            .text_color(rgb(0xFFF8EA))
            .font_family("Segoe UI")
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(15.0))
            .children(field)
            .child(
                self.panel(48.0, dark)
                    .left(px(20.0))
                    .top(px(20.0))
                    .w(px(380.0))
                    .bottom(px(20.0))
                    .p(px(24.0))
                    .child(div().size(px(330.0)).rounded(px(8.0)).bg(rgb(0xF2A900)))
                    .child(div().mt(px(20.0)).text_size(px(40.0)).child("Live blur")),
            )
            .child(
                self.panel(48.0, dark)
                    .left(px(416.0))
                    .top(px(20.0))
                    .right(px(20.0))
                    .bottom(px(20.0))
                    .child(div().mt(px(-scroll)).children(rows)),
            )
            .child(
                self.panel(28.0, hsla(0.72, 0.6, 0.2, 0.36))
                    .left(px(432.0))
                    .right(px(36.0))
                    .top(px(36.0))
                    .h(px(56.0))
                    .p(px(16.0))
                    .child("Search"),
            )
            .child(
                self.panel(28.0, hsla(0.72, 0.6, 0.2, 0.36))
                    .left(px(432.0))
                    .right(px(36.0))
                    .bottom(px(36.0))
                    .h(px(96.0))
                    .p(px(24.0))
                    .child(div().size(px(48.0)).rounded_full().bg(rgb(0xFFC233))),
            )
    }
}

fn main() {
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    let (moving, blur) = (!has("--still"), !has("--no-blur"));
    gpui_platform::application().run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Kelpline".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                ..Default::default()
            },
            move |_, cx| {
                cx.new(|_| Glass {
                    started: Instant::now(),
                    moving,
                    blur,
                })
            },
        )
        .detach_and_log_err(cx);
    });
}
