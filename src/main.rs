#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod apo;
mod assets;
mod install;
mod media;
mod outside;
mod palette;
mod pictures;
mod player;
mod settings;
mod shape;
mod shell;
mod songlist;
mod text_input;
mod theme;

use gpui::{
    App, Bounds, Pixels, Size, TitlebarOptions, WindowBounds, WindowOptions, point, prelude::*, px,
    size,
};

const MIN_SIZE: (f32, f32) = (720.0, 520.0);

/// Reads `--size 1280x720`, which the visual checks use. Anything invalid or
/// below the minimum is ignored.
fn window_size(args: impl Iterator<Item = String>) -> Option<Size<Pixels>> {
    let mut args = args.skip_while(|a| a != "--size").skip(1);
    let requested = args.next().and_then(|value| {
        let (w, h) = value.split_once('x')?;
        Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
    });
    let (w, h) = requested.filter(|(w, h)| *w >= MIN_SIZE.0 && *h >= MIN_SIZE.1)?;
    Some(size(px(w), px(h)))
}

/// The old version that this one takes the place of, if it was started by one.
fn after(args: impl Iterator<Item = String>) -> Option<u32> {
    args.skip_while(|a| a != install::AFTER)
        .nth(1)?
        .parse()
        .ok()
}

/// Where the window was last time, if that is still on a screen.
fn remembered(cx: &App) -> Option<WindowBounds> {
    let spot = settings::Settings::load().window?;
    let bounds = Bounds::new(
        point(px(spot.x), px(spot.y)),
        size(
            px(spot.width.max(MIN_SIZE.0)),
            px(spot.height.max(MIN_SIZE.1)),
        ),
    );
    // Its top has to be in reach, or it could never be moved back.
    let handle = point(bounds.center().x, bounds.top() + px(30.0));
    let seen = cx.displays().iter().any(|d| d.bounds().contains(&handle));
    seen.then_some(if spot.maximised {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    })
}

fn bind_keys(cx: &mut App) {
    use gpui::KeyBinding;
    // Keys that also type or edit something are left to the search box.
    let away_from_text = Some("Kelpline && !TextInput");
    cx.bind_keys([
        KeyBinding::new("ctrl-f", shell::FocusSearch, None),
        KeyBinding::new("ctrl-k", shell::FocusSearch, None),
        KeyBinding::new("alt-left", shell::GoBack, None),
        KeyBinding::new("alt-home", shell::GoHome, None),
        KeyBinding::new("ctrl-,", shell::OpenOptions, None),
        KeyBinding::new("ctrl-u", shell::OpenQueue, None),
        KeyBinding::new("ctrl-j", shell::OpenLyrics, None),
        KeyBinding::new("ctrl-m", shell::Mute, None),
        KeyBinding::new("ctrl-s", shell::Shuffle, None),
        KeyBinding::new("ctrl-r", shell::Repeat, None),
        KeyBinding::new("ctrl-l", shell::Like, None),
        KeyBinding::new("ctrl-up", shell::Louder, None),
        KeyBinding::new("ctrl-down", shell::Quieter, None),
        KeyBinding::new("ctrl-shift-m", shell::MiniPlayer, None),
        KeyBinding::new("ctrl-e", shell::Equaliser, None),
        KeyBinding::new("ctrl-q", shell::Quit, None),
        KeyBinding::new("space", shell::TogglePlay, away_from_text),
        KeyBinding::new("ctrl-right", shell::NextSong, away_from_text),
        KeyBinding::new("ctrl-left", shell::PreviousSong, away_from_text),
        KeyBinding::new("shift-right", shell::Forward, away_from_text),
        KeyBinding::new("shift-left", shell::Backward, away_from_text),
        KeyBinding::new("escape", shell::Escape, away_from_text),
    ]);
}

fn main() {
    // Windows' settings ask for this when someone removes Kelpline there.
    if std::env::args().nth(1).as_deref() == Some("--uninstall") {
        let quiet = std::env::args().any(|a| a == "--quiet");
        if let Err(problem) = install::remove(quiet) {
            eprintln!("Kelpline couldn't be removed completely: {problem}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some(apo::SET_UP) {
        std::process::exit(apo::run(std::env::args().skip(2)));
    }
    // Every check says more than that. Without it, somebody found this copy by accident.
    if cfg!(feature = "screen-check") && std::env::args().len() == 1 {
        return kelp_windows::running::tell(
            "Kelpline",
            "This copy of Kelpline is only for tests, and parts of it, such as the equaliser, don't work here. Please open the real one.",
        );
    }
    let old = after(std::env::args());
    if let Some(old) = old {
        // It still writes down its settings.
        kelp_windows::running::wait_for(old, std::time::Duration::from_secs(20));
    }
    std::thread::spawn(move || install::tidy(old.is_some()));
    let requested = window_size(std::env::args());
    let with_windows = std::env::args().any(|a| a == install::WITH_WINDOWS);
    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| {
            let font = include_bytes!("../assets/fonts/SofiaSans.ttf");
            if let Err(e) = cx.text_system().add_fonts(vec![font.as_slice().into()]) {
                eprintln!("Couldn't load the font: {e}");
            }
            text_input::bind_keys(cx);
            bind_keys(cx);

            let window_bounds = match requested {
                Some(size) => WindowBounds::Windowed(Bounds::centered(None, size, cx)),
                None => remembered(cx).unwrap_or_else(|| {
                    let usual = size(px(1280.0), px(800.0));
                    WindowBounds::Windowed(Bounds::centered(None, usual, cx))
                }),
            };
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(window_bounds),
                    window_min_size: Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Kelpline".into()),
                        appears_transparent: true,
                        traffic_light_position: None,
                    }),
                    app_id: Some("Kelpline".into()),
                    ..Default::default()
                },
                move |window, cx| {
                    // The mini player doesn't keep Kelpline open by itself.
                    let main = window.window_handle().window_id();
                    cx.on_window_closed(move |cx, closed| {
                        if closed == main {
                            cx.quit();
                        }
                    })
                    .detach();
                    if with_windows {
                        // Nobody asked for it just now.
                        window.minimize_window();
                    }
                    cx.new(|cx| shell::Stage::new(window, cx))
                },
            )
            .detach_and_log_err(cx);
            if !with_windows {
                cx.activate(true);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Option<Size<Pixels>> {
        window_size(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn a_new_version_knows_which_one_it_waits_for() {
        let given = |args: &[&str]| after(args.iter().map(|a| a.to_string()));
        assert_eq!(given(&["app", "--after", "42"]), Some(42));
        assert_eq!(given(&["app", "--after"]), None);
        assert_eq!(given(&["app", "42"]), None);
    }

    #[test]
    fn size_argument_is_validated() {
        assert_eq!(
            parse(&["app", "--size", "1366x768"]),
            Some(size(px(1366.0), px(768.0)))
        );
        for ignored in [
            &["app"][..],
            &["app", "--size", "10x10"],
            &["app", "--size", "wide"],
            &["app", "--size"],
        ] {
            assert_eq!(parse(ignored), None);
        }
    }
}
