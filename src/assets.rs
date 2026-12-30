//! Icons drawn for Kelpline, compiled into the program.
//!
//! Every icon uses a 20 px box, 1.5 px strokes and square caps.

use std::{
    borrow::Cow,
    sync::{Arc, LazyLock},
};

use gpui::{AssetSource, Image, ImageFormat, Result, SharedString};

macro_rules! icons {
    ($($name:ident = $body:literal;)*) => {
        #[allow(non_upper_case_globals)]
        pub mod icon {
            $(pub const $name: &str = concat!("icons/", stringify!($name), ".svg");)*
        }

        const ICONS: &[(&str, &str)] = &[
            $((icon::$name, concat!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="square">"##,
                $body,
                "</svg>"
            )),)*
        ];
    };
}

icons! {
    files = r#"<path d="M3.5 15.5v-11h4.6l1.6 2h6.8v9zM8.4 13.4a1.2 1.2 0 1 0 0-.01M9.6 13.2V9.4l2.8-.6"/>"#;
    themes = r#"<path d="M10 3a7 7 0 1 0 0 14c1.2 0 1.6-.8 1.3-1.7-.4-1.1.2-2 1.5-2H15a2 2 0 0 0 2-2A7 7 0 0 0 10 3zM6.6 10.2v.1M8 6.8v.1M12 6.8v.1"/>"#;
    drop = r#"<path d="M10 3.2c2.6 3 4.6 5.4 4.6 8.2a4.6 4.6 0 0 1-9.2 0c0-2.8 2-5.2 4.6-8.2zM7.8 11.6a2.3 2.3 0 0 0 2 2.2"/>"#;
    keyboard = r#"<path d="M2.5 5.5h15v9h-15zM5.5 8.4h.01M8.5 8.4h.01M11.5 8.4h.01M14.5 8.4h.01M6.5 11.6h7"/>"#;
    about = r#"<path d="M10 3a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM10 9.2v4.2M10 6.5v.1"/>"#;
    home = r#"<path d="M3.5 9.5L10 4l6.5 5.5M5.5 8.5V16h3.2v-4.2h2.6V16h3.2V8.5"/>"#;
    fold = r#"<path d="M3.5 4.5h13v11h-13zM8 4.5v11M13.5 8l-2 2 2 2"/>"#;
    unfold = r#"<path d="M3.5 4.5h13v11h-13zM8 4.5v11M11.5 8l2 2-2 2"/>"#;
    devices = r#"<path d="M3 4.5h9.5v7H3zM2 14.5h8M13 8.5h4v8h-4zM15 14.2v.1"/>"#;
    computer = r#"<path d="M3 4.5h14v9H3zM7.5 16.5h5M10 13.5v3"/>"#;
    phone = r#"<path d="M6 3h8v14H6zM9.5 14.8h1"/>"#;
    television = r#"<path d="M2.5 5.5h15v9.5h-15zM6.5 17.5h7M7 2.5l3 3 3-3"/>"#;
    loudspeaker = r#"<path d="M5 2.5h10v15H5zM10 9.3a2.7 2.7 0 1 0 0 5.4 2.7 2.7 0 0 0 0-5.4zM10 5.6v.1"/>"#;
    card = r#"<path d="M3.5 4.5h13v11h-13zM11.5 4.5v11M13.7 8h.6M13.7 11h.6"/>"#;
    speaker = r#"<path d="M3.5 8v4h2.7l4 3.3V4.7L6.2 8zM13 7.6a3.6 3.6 0 0 1 0 4.8M15.2 5.4a6.6 6.6 0 0 1 0 9.2"/>"#;
    muted = r#"<path d="M3.5 8v4h2.7l4 3.3V4.7L6.2 8zM13.5 8.2l3.6 3.6M17.1 8.2l-3.6 3.6"/>"#;
    down = r#"<path d="M5.5 8l4.5 4.5L14.5 8"/>"#;
    onward = r#"<path d="M8 5.5l4.5 4.5L8 14.5"/>"#;
    check = r#"<path d="M4.5 10.5l3.4 3.4 7.6-7.8"/>"#;
    lyrics = r#"<path d="M4 5h12M4 8.5h7M4 12h12M4 15.5h5"/>"#;
    minus = r#"<path d="M10 3a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM6.8 10h6.4"/>"#;
    play = r#"<path d="M6 4v12l9-6z"/>"#;
    pause = r#"<path d="M6.5 4.5v11M13.5 4.5v11"/>"#;
    shuffle = r#"<path d="M3 6h3l7 8h3M3 14h3l2-2.3M11 8.3L13 6h3M14.5 4L17 6l-2.5 2M14.5 12l2.5 2-2.5 2"/>"#;
    repeat = r#"<path d="M4 11V6h11M13 3.5L15.5 6 13 8.5M16 9v5H5M7 11.5L4.5 14 7 16.5"/>"#;
    repeat_one = r#"<path d="M4 11V6h11M13 3.5L15.5 6 13 8.5M16 9v5H5M7 11.5L4.5 14 7 16.5M10 9v2.5"/>"#;
    previous = r#"<path d="M4.5 4.5v11M15 5v10l-7-5z"/>"#;
    next = r#"<path d="M15.5 4.5v11M5 5v10l7-5z"/>"#;
    search = r#"<path d="M8.5 3a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11zM12.7 12.7L17 17"/>"#;
    back = r#"<path d="M12 4.5L6.5 10l5.5 5.5"/>"#;
    minimize = r#"<path d="M5 10h10"/>"#;
    settings = r#"<path d="M4 6h5M13 6h3M4 14h3M11 14h5M11 4v4M9 12v4"/>"#;
    queue = r#"<path d="M4 5.5h12M4 10h7M4 14.5h5M14 9.5v7l3.5-3.5z"/>"#;
    heart = r#"<path d="M10 16.5L3.8 10.2a3.8 3.8 0 0 1 5.4-5.4l.8.9.8-.9a3.8 3.8 0 0 1 5.4 5.4z"/>"#;
    heart_full = r##"<path fill="#000" d="M10 16.5L3.8 10.2a3.8 3.8 0 0 1 5.4-5.4l.8.9.8-.9a3.8 3.8 0 0 1 5.4 5.4z"/>"##;
    dots = r#"<path stroke-width="2.4" stroke-linecap="round" d="M4.5 10h.01M10 10h.01M15.5 10h.01"/>"#;
    add = r#"<path d="M10 4.5v11M4.5 10h11"/>"#;
    person = r#"<path d="M10 3.5a3.2 3.2 0 1 0 0 6.4 3.2 3.2 0 0 0 0-6.4zM4 16.5c.6-3 3-4.4 6-4.4s5.4 1.4 6 4.4"/>"#;
    disc = r#"<path d="M10 3a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM10 8.4a1.6 1.6 0 1 0 0 3.2 1.6 1.6 0 0 0 0-3.2z"/>"#;
    link = r#"<path d="M8.5 11.5l3-3M9 6l1.8-1.8a3.5 3.5 0 0 1 5 5L14 11M11 14l-1.8 1.8a3.5 3.5 0 0 1-5-5L6 9"/>"#;
    enqueue = r#"<path d="M4 5.5h12M4 10h6M4 14.5h5M14 9.5v7M10.5 13h7"/>"#;
    equaliser = r#"<path d="M5 3.5v5M5 12.5v4M10 3.5v8M10 15.5v1M15 3.5v2M15 9.5v7M3.2 10.5h3.6M8.2 13.5h3.6M13.2 7.5h3.6"/>"#;
    star = r#"<path d="M10 3.2l2 4.4 4.8.5-3.6 3.2 1 4.7L10 13.6 5.8 16l1-4.7L3.2 8.1 8 7.6z"/>"#;
    leave = r#"<path d="M8.5 4H4v12h4.5M8.5 10H16M13 7l3 3-3 3"/>"#;
    out = r#"<path d="M11 4h5v5M16 4l-7 7M13 11.5V16H4V7h4.5"/>"#;
    block = r#"<path d="M10 3a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM5.2 5.2l9.6 9.6"/>"#;
    maximize = r#"<path d="M5.5 5.5h9v9h-9z"/>"#;
    close = r#"<path d="M5.5 5.5l9 9M14.5 5.5l-9 9"/>"#;
}

/// Spotify's full logo, exactly as its design guidelines give it. They ask for it
/// next to anything that comes from Spotify, in white or black on other colours,
/// at least 70 px wide.
pub const SPOTIFY_LOGO: &str = "brands/spotify.svg";
const SPOTIFY_LOGO_SVG: &[u8] = include_bytes!("../assets/spotify-logo.svg");

/// The logo in colour. It is drawn by tools/make-icon.
pub fn logo() -> Arc<Image> {
    static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
        let bytes = include_bytes!("../assets/logo.png").to_vec();
        Arc::new(Image::from_bytes(ImageFormat::Png, bytes))
    });
    LOGO.clone()
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == SPOTIFY_LOGO {
            return Ok(Some(Cow::Borrowed(SPOTIFY_LOGO_SVG)));
        }
        Ok(ICONS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, svg)| Cow::Borrowed(svg.as_bytes())))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}
