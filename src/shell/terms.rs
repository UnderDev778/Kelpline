//! The terms and the privacy notes, which Spotify wants people to see before they
//! connect. They are the same files as on the project's page.

use gpui::{Context, Div, FontWeight, SharedString, div, prelude::*};

use super::{
    Shell,
    view::{button, label},
};
use crate::{shape::px, theme::Theme};

const TERMS: &str = include_str!("../../docs/TERMS.md");
const PRIVACY: &str = include_str!("../../docs/PRIVACY.md");

#[derive(Debug, PartialEq)]
enum Piece {
    Heading(String),
    Text(String),
}

/// The words of a simple Markdown page, without its marks.
fn words_of(page: &str) -> Vec<Piece> {
    let plain = |text: &str| {
        let mut text = text.replace("**", "").replace('`', "");
        // `[name](address)` leaves the name.
        while let Some(open) = text.find("](") {
            let close = text[open..].find(')').map_or(text.len(), |n| open + n + 1);
            text.replace_range(open..close, "");
            if let Some(start) = text[..open].rfind('[') {
                text.remove(start);
            }
        }
        text
    };
    let mut pieces = Vec::new();
    for block in page.split("\n\n") {
        let block = block.trim();
        if let Some(heading) = block.strip_prefix("# ") {
            pieces.push(Piece::Heading(plain(heading)));
        } else if block.starts_with('|') {
            // Each row of a table is a line of its own, below its two headings.
            let rows = block.lines().skip(2).map(|row| {
                let cells: Vec<_> = row.trim_matches('|').split(" | ").map(str::trim).collect();
                Piece::Text(plain(&cells.join(": ")))
            });
            pieces.extend(rows);
        } else {
            let mut text = String::new();
            for line in block.lines() {
                let numbered = line.starts_with(|c: char| c.is_ascii_digit());
                if numbered && !text.is_empty() {
                    pieces.push(Piece::Text(plain(&std::mem::take(&mut text))));
                }
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(line.trim());
            }
            pieces.push(Piece::Text(plain(&text)));
        }
    }
    pieces
}

impl Shell {
    /// Says what connecting means, and shows all of it when asked.
    pub(super) fn terms(&self, t: Theme, cx: &Context<Self>) -> Div {
        let read = button(
            "terms",
            if self.reading {
                "Close them"
            } else {
                "Read them"
            },
            false,
            t,
            cx.listener(|this, _, _, cx| {
                this.reading = !this.reading;
                cx.notify();
            }),
        );
        let pages = self.reading.then(|| {
            let pieces = [TERMS, PRIVACY].into_iter().flat_map(words_of);
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .pt(px(12.0))
                .children(pieces.map(|piece| {
                    match piece {
                        Piece::Heading(text) => label(SharedString::from(text), t.text)
                            .pt(px(10.0))
                            .font_weight(FontWeight::BOLD),
                        Piece::Text(text) => label(SharedString::from(text), t.muted),
                    }
                }))
        });
        div()
            .mt(px(24.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .child(
                        label(
                            "By connecting you accept Kelpline's terms of use and privacy notes. Nothing about you is collected.",
                            t.muted,
                        )
                        .flex_1()
                        .min_w_0(),
                    )
                    .child(read),
            )
            .children(pages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_read_as_plain_words() {
        let page =
            "# A [b](c.md)\n\n1. One\n   more.\n2. **Two**\n\n| x | y |\n|---|---|\n| `k` | v |";
        let text = |t: &str| Piece::Text(t.into());
        let wanted = [
            Piece::Heading("A b".into()),
            text("1. One more."),
            text("2. Two"),
            text("k: v"),
        ];
        assert_eq!(words_of(page), wanted);
    }

    #[test]
    fn nothing_of_the_marks_is_left() {
        for piece in [TERMS, PRIVACY].into_iter().flat_map(words_of) {
            let (Piece::Heading(text) | Piece::Text(text)) = piece;
            let marks = ["**", "`", "](", "|"];
            assert!(
                !text.is_empty() && !marks.iter().any(|m| text.contains(m)),
                "{text}"
            );
        }
    }
}
