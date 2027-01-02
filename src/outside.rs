//! What reaches out of Kelpline's window: pages in the browser, the clipboard and Windows'
//! window for choosing files. The checks bring files for all of them, so that every button
//! can be pressed without anything of the user's being touched.

use std::path::PathBuf;

use gpui::{App, AsyncApp, ClipboardItem, PathPromptOptions};

/// The file that a check has given for this.
fn file_for(_what: &str) -> Option<PathBuf> {
    #[cfg(feature = "screen-check")]
    return std::env::var_os(format!("KELPLINE_CHECK_{_what}")).map(PathBuf::from);
    #[cfg(not(feature = "screen-check"))]
    None
}

/// Opens a page in the user's browser, or Spotify's app for an address of its own.
pub fn open(address: &str, cx: &App) {
    let Some(log) = file_for("OPENED") else {
        return cx.open_url(address);
    };
    let old = std::fs::read_to_string(&log).unwrap_or_default();
    let _ = std::fs::write(log, format!("{old}{address}\n"));
}

/// What the user copied.
pub fn copied(cx: &App) -> Option<String> {
    match file_for("PASTE") {
        Some(file) => std::fs::read_to_string(file).ok(),
        None => cx.read_from_clipboard()?.text(),
    }
}

pub fn copy(text: String, cx: &App) {
    match file_for("COPIED") {
        Some(file) => drop(std::fs::write(file, text)),
        None if file_for("PASTE").is_some() => {}
        None => cx.write_to_clipboard(ClipboardItem::new_string(text)),
    }
}

/// Asks where a new file should go, in Windows' own window.
pub async fn place_for(name: String, cx: &mut AsyncApp) -> Option<PathBuf> {
    if let Some(place) = file_for("SAVED") {
        return Some(place);
    }
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let documents = home.unwrap_or_default().join("Documents");
    let asked = cx.update(|cx| cx.prompt_for_new_path(&documents, Some(&name)));
    asked.await.ok()?.ok()?
}

/// Asks for files or folders in Windows' own window.
pub async fn choose(options: PathPromptOptions, cx: &mut AsyncApp) -> Vec<PathBuf> {
    if let Some(chosen) = file_for("CHOSEN") {
        return vec![chosen];
    }
    let asked = cx.update(|cx| cx.prompt_for_paths(options));
    match asked.await {
        Ok(Ok(Some(chosen))) => chosen,
        _ => Vec::new(),
    }
}
