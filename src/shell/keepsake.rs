//! Everything that is only on this PC, in one file: liked songs and playlists that need no
//! account, looks, the equaliser and habits. The phone app reads and writes the same file.
//! The sign-in is never in it.

use std::{fs, path::Path, sync::Arc};

use gpui::{Context, Div, PathPromptOptions, SharedString, div, prelude::*};
use kelp_spotify::{account, source::Source};
use serde_json::{Map, Value, json};

use super::{
    Shell,
    view::button,
    widgets::{group, setting},
};
use crate::{
    settings::{BANDS, Blocked, Look, SavedLook, Settings, beside_settings},
    shape::px,
    theme::Theme,
};

/// Thousands of songs need a few megabytes.
const MOST: u64 = 64 * 1024 * 1024;

/// What the user has set, in the words that both apps use.
fn taken(settings: &Settings) -> Value {
    let (sound, habits) = (&settings.sound, &settings.habits);
    let looks = settings.saved_looks.iter();
    let never = habits.blocked.iter();
    json!({
        "kelpline": 1,
        "look": settings.look,
        "looks": looks.map(|l| json!({ "name": l.name, "look": l.look })).collect::<Value>(),
        "sound": { "equaliser": sound.equaliser, "bands": sound.bands },
        "never": never.map(|b| (b.uri.clone(), json!(b.name))).collect::<Map<_, _>>(),
        "skip_explicit": habits.skip_explicit,
        "words_early": habits.words_early_ms,
        "even": habits.even,
    })
}

/// Takes it from such a file. What isn't in it, or can't be right, stays as it is.
fn take(settings: &mut Settings, all: &Value) {
    let look_in = |value: &Value| -> Option<Look> {
        let look: Look = serde_json::from_value(value.clone()).ok()?;
        // The same way that a look comes in as text, which keeps its numbers within reason.
        Look::from_text(&look.to_text())
    };
    if let Some(look) = look_in(&all["look"]) {
        settings.look = look;
    }
    for saved in all["looks"].as_array().into_iter().flatten() {
        let (Some(name), Some(look)) = (saved["name"].as_str(), look_in(&saved["look"])) else {
            continue;
        };
        settings.saved_looks.retain(|l| l.name != name);
        let name = name.to_owned();
        settings.saved_looks.push(SavedLook { name, look });
    }
    let sound = &all["sound"];
    if let Ok(bands) = serde_json::from_value::<[i8; BANDS]>(sound["bands"].clone()) {
        settings.sound.bands = bands.map(|b| b.clamp(-12, 12));
        settings.sound.equaliser = sound["equaliser"].as_bool().unwrap_or_default();
    }
    let habits = &mut settings.habits;
    for (uri, name) in all["never"].as_object().into_iter().flatten() {
        if !habits.blocked.iter().any(|b| b.uri == *uri) {
            let name = name.as_str().unwrap_or_default().to_owned();
            habits.blocked.push(Blocked {
                uri: uri.clone(),
                name,
            });
        }
    }
    if let Some(skip) = all["skip_explicit"].as_bool() {
        habits.skip_explicit = skip;
    }
    if let Some(even) = all["even"].as_bool() {
        habits.even = even;
    }
    if let Some(early) = all["words_early"].as_i64() {
        habits.words_early_ms = early.clamp(-3000, 3000) as i32;
    }
}

fn read(file: &Path) -> Result<Value, String> {
    let size = fs::metadata(file).map_err(|e| format!("The file can't be read: {e}"))?;
    let all = match size.len() <= MOST {
        true => fs::read(file).ok(),
        false => None,
    };
    let all = all.and_then(|all| serde_json::from_slice::<Value>(&all).ok());
    all.filter(|all| all["kelpline"].as_u64().is_some_and(|n| n > 0))
        .ok_or("This isn't a file that Kelpline has saved.".to_owned())
}

/// What has come, in words.
fn came(songs: usize, lists: usize) -> String {
    let many = |n: usize, what: &str| match n {
        1 => format!("one {what}"),
        n => format!("{n} {what}s"),
    };
    match songs + lists {
        0 => "Your settings are back. All of your music was here already.".to_owned(),
        _ => format!(
            "Your settings are back, with {} and {}.",
            many(songs, "liked song"),
            many(lists, "playlist"),
        ),
    }
}

impl Shell {
    /// The library that needs no account, which may not be the one that is open.
    fn own_library(&self) -> Option<Arc<Source>> {
        let open = self.client().filter(|c| c.open().is_some());
        open.or_else(|| Some(account::without(beside_settings("library.json")?).client))
    }

    fn save_everything(&mut self, cx: &mut Context<Self>) {
        let mut all = taken(&self.settings);
        if let Some(library) = self.own_library() {
            all["library"] = library
                .open()
                .map(|open| open.library())
                .unwrap_or_default();
        }
        cx.spawn(async move |this, cx| {
            let place = crate::outside::place_for("Kelpline.json".to_owned(), cx).await;
            let Some(place) = place else { return };
            let done = cx.background_spawn(async move { fs::write(place, all.to_string()) });
            let done = done.await;
            this.update(cx, |this, cx| match done {
                Ok(()) => this.announce("Everything is in that file now.", cx),
                Err(e) => this.announce(format!("The file can't be written: {e}"), cx),
            })
            .ok();
        })
        .detach();
    }

    fn bring_everything(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose the file that Kelpline has saved".into()),
        };
        cx.spawn(async move |this, cx| {
            let chosen = crate::outside::choose(options, cx).await;
            let Some(file) = chosen.into_iter().next() else {
                return;
            };
            let all = cx.background_spawn(async move { read(&file) }).await;
            this.update(cx, |this, cx| match all {
                Ok(all) => this.take_everything(all, cx),
                Err(problem) => this.announce(problem, cx),
            })
            .ok();
        })
        .detach();
    }

    fn take_everything(&mut self, mut all: Value, cx: &mut Context<Self>) {
        take(&mut self.settings, &all);
        self.settings_changed(cx);
        self.shape_sound(cx);
        let library = self.own_library();
        let library = library.as_ref().and_then(|l| l.open());
        // Files have other addresses on every device.
        let fits = |uri: &str| !uri.starts_with("content:") && !uri.starts_with("file:");
        let done = match (library, all["library"].take()) {
            (Some(open), kept) if kept.is_object() => open.take_in(kept, fits),
            _ => Ok((0, 0)),
        };
        match done {
            Ok((songs, lists)) => self.announce(came(songs, lists), cx),
            Err(problem) => self.announce(problem.to_string(), cx),
        }
        if self.has_open() {
            self.reload_library(cx);
        }
    }

    pub(super) fn keepsake_group(&self, t: Theme, cx: &Context<Self>) -> Div {
        let pair = |id: &'static str,
                    name: &'static str,
                    main: bool,
                    press: fn(&mut Self, &mut Context<Self>)| {
            let press = cx.listener(move |this, _, _, cx| press(this, cx));
            button(id, SharedString::from(name), main, t, press)
        };
        group("Save everything", t).child(setting(
            "One file with all that is yours",
            "Playlists and liked songs in Kelpline, looks, the equaliser and habits, for another PC or your phone. Your sign-in is never in it. Songs and playlists that are here stay, and the settings become those of the file.",
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.0))
                .child(pair("keep-save", "Save to a file", true, Self::save_everything))
                .child(pair("keep-bring", "Bring back", false, Self::bring_everything)),
            t,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_set_goes_into_a_file_and_back() {
        let mut old = Settings::default();
        old.look.corners = 33;
        old.saved_looks = vec![SavedLook {
            name: "Mine".into(),
            look: old.look.clone(),
        }];
        old.sound.equaliser = true;
        old.sound.bands[2] = 7;
        old.habits.blocked = vec![Blocked {
            uri: "spotify:track:x".into(),
            name: "Bad".into(),
        }];
        old.habits.words_early_ms = -400;
        let all: Value = serde_json::from_str(&taken(&old).to_string()).unwrap();
        let mut new = Settings::default();
        new.habits.blocked = vec![Blocked {
            uri: "spotify:track:y".into(),
            name: "Other".into(),
        }];
        for _ in 0..2 {
            // Twice changes nothing more.
            take(&mut new, &all);
        }
        assert_eq!((new.look.corners, new.saved_looks.len()), (33, 1));
        assert_eq!((new.sound.bands[2], new.sound.equaliser), (7, true));
        assert_eq!(
            (new.habits.blocked.len(), new.habits.words_early_ms),
            (2, -400)
        );
    }

    #[test]
    fn a_file_of_the_phone_with_odd_things_in_it_harms_nothing() {
        let mut settings = Settings::default();
        let odd = json!({
            "kelpline": 1, "look": { "skin": "neon", "corners": 9000, "player": "nowhere" }, "looks": [{ "name": 3 }],
            "sound": { "bands": [1, 2] }, "never": [], "words_early": 999_999,
        });
        take(&mut settings, &odd);
        assert_eq!(settings.sound, Settings::default().sound);
        assert_eq!(settings.habits.words_early_ms, 3000);
        assert!(settings.look.corners <= 150);
    }

    #[test]
    fn other_files_are_refused() {
        let file = std::env::temp_dir().join(format!("kelp-keepsake-{}.json", std::process::id()));
        for wrong in ["", "{}", "[1]", r#"{"kelpline":0}"#] {
            fs::write(&file, wrong).unwrap();
            assert!(read(&file).is_err(), "{wrong}");
        }
        fs::write(&file, r#"{"kelpline":1}"#).unwrap();
        assert!(read(&file).is_ok());
        fs::remove_file(file).unwrap();
        assert_eq!(
            came(1, 2),
            "Your settings are back, with one liked song and 2 playlists."
        );
    }
}
