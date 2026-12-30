//! The parts of the look that every element needs: size, surfaces and corners.
//!
//! They are kept here for the window's thread, so that a `px` in the drawing code
//! follows the interface size without each function being handed the settings.

use std::cell::Cell;

use gpui::Pixels;

use crate::settings::{Card, Font, Line, Look, Player, Rail, Rows, Shadow, Stand, Surface, Titles};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub scale: f32,
    pub surface: Surface,
    /// 1 is the design's own blur, and 0 leaves the glass clear.
    pub blur: f32,
    /// How much of the light a panel holds back, from 0 to 1.
    pub tint: f32,
    pub corners: f32,
    pub border: f32,
    pub shadow: Shadow,
    pub gap: f32,
    pub rows: Rows,
    pub row_covers: bool,
    pub row_lines: bool,
    pub album_column: bool,
    pub added_column: bool,
    pub font: Font,
    pub title_font: Font,
    pub titles: Titles,
    pub player: Player,
    pub card: Card,
    pub big_card: bool,
    pub stand: Stand,
    pub line: Line,
    pub rail: Rail,
}

/// What panels are really made of. Clear glass would let the light show through
/// unevenly, and a hard shadow would shine through any glass.
pub fn surface_of(look: &Look) -> Surface {
    match look.surface {
        Surface::Glass if look.blur == 0 || look.shadow == Shadow::Hard => Surface::Solid,
        other => other,
    }
}

impl From<&Look> for Shape {
    fn from(look: &Look) -> Self {
        let part = |percent: u16| f32::from(percent) / 100.0;
        Self {
            scale: part(look.size),
            surface: surface_of(look),
            blur: part(look.blur),
            tint: part(look.tint),
            corners: part(look.corners),
            border: f32::from(look.border) / 10.0,
            shadow: look.shadow,
            gap: f32::from(look.gap),
            rows: look.rows,
            row_covers: look.row_covers,
            row_lines: look.row_lines,
            album_column: look.album_column,
            added_column: look.added_column,
            font: look.font,
            title_font: look.title_font,
            titles: look.titles,
            player: look.player,
            card: look.card,
            big_card: look.big_card,
            stand: look.stand,
            line: look.line,
            rail: look.rail,
        }
    }
}

impl Shape {
    pub fn row_height(&self) -> f32 {
        match self.rows {
            Rows::Slim => 32.0,
            Rows::Compact => 46.0,
            Rows::Normal => 56.0,
            Rows::Roomy => 68.0,
        }
    }

    /// How wide the card with the playing song is.
    pub fn card_width(&self) -> f32 {
        if self.big_card { 364.0 } else { 284.0 }
    }

    /// The size of a page's title.
    pub fn title_size(&self) -> f32 {
        match self.titles {
            Titles::Small => 26.0,
            Titles::Normal => 36.0,
            Titles::Large => 50.0,
        }
    }
}

thread_local! {
    static SHAPE: Cell<Shape> = Cell::new(Shape::from(&Look::default()));
    static ROOM: Cell<bool> = const { Cell::new(false) };
}

/// Whether the library makes room for a page that has a list of its own.
pub fn makes_room() -> bool {
    ROOM.get()
}

pub fn make_room(wanted: bool) {
    ROOM.set(wanted);
}

pub fn shape() -> Shape {
    SHAPE.get()
}

pub fn set_shape(shape: Shape) {
    SHAPE.set(shape);
}

/// A length in the design, at the size the user chose.
pub fn px(length: f32) -> Pixels {
    gpui::px(length * SHAPE.get().scale)
}

/// A corner's radius.
pub fn corner(radius: f32) -> Pixels {
    px(radius * SHAPE.get().corners)
}

/// The name Windows or Kelpline has a font under.
pub fn font_of(font: Font) -> &'static str {
    match font {
        Font::Sofia => "Sofia Sans",
        Font::Segoe => "Segoe UI",
        Font::Bahnschrift => "Bahnschrift",
        Font::Verdana => "Verdana",
        Font::Georgia => "Georgia",
        Font::Consolas => "Consolas",
    }
}

pub fn font() -> &'static str {
    font_of(SHAPE.get().font)
}

pub fn title_font() -> &'static str {
    font_of(SHAPE.get().title_font)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_follow_the_interface_size() {
        let look = Look {
            size: 125,
            corners: 50,
            ..Look::default()
        };
        set_shape(Shape::from(&look));
        assert_eq!(px(16.0), gpui::px(20.0));
        assert_eq!(corner(16.0), gpui::px(10.0));
        set_shape(Shape::from(&Look::default()));
        assert_eq!(px(16.0), gpui::px(16.0));
    }

    #[test]
    fn glass_that_could_not_be_read_on_becomes_solid() {
        let look = Look {
            blur: 0,
            ..Look::default()
        };
        assert_eq!(Shape::from(&look).surface, Surface::Solid);
        let look = Look {
            shadow: Shadow::Hard,
            ..Look::default()
        };
        assert_eq!(Shape::from(&look).surface, Surface::Solid);
    }
}
