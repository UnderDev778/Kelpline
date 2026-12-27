//! Lyrics with the time of every line, from LRCLIB, an open collection that needs no key.
//! Spotify has none for apps. Calls here block.

use std::{sync::LazyLock, time::Duration};

use serde::Deserialize;

const LRCLIB: &str = "https://lrclib.net";
/// How much longer or shorter another recording may be to fit this one.
const CLOSE: f64 = 4.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub at_ms: u64,
    /// Empty while nobody sings.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lyrics {
    Timed(Vec<Line>),
    /// Nobody has added the times yet.
    Plain(Vec<String>),
    Instrumental,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Entry {
    duration: f64,
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .user_agent("Kelpline")
        .build()
        .into()
});

fn base() -> String {
    #[cfg(feature = "screen-check")]
    if let Ok(site) = std::env::var("KELPLINE_CHECK_LYRICS") {
        return site;
    }
    LRCLIB.to_owned()
}

/// `Ok(None)` when nobody has written them down.
pub fn find(
    artist: &str,
    title: &str,
    album: &str,
    length: Duration,
) -> Result<Option<Lyrics>, String> {
    let seconds = length.as_secs_f64();
    let whole = seconds.round().to_string();
    let exact = [
        ("artist_name", artist),
        ("track_name", title),
        ("album_name", album),
        ("duration", &whole),
    ];
    if let Some(text) = ask("get", &exact)?
        && let Ok(entry) = serde_json::from_str::<Entry>(&text)
        && let Some(lyrics @ (Lyrics::Timed(_) | Lyrics::Instrumental)) = entry.into_lyrics()
    {
        return Ok(Some(lyrics));
    }
    // Under another name of the album, or without the guests in the title.
    let title = title.split(['(', '[']).next().unwrap_or(title).trim();
    let artist = artist.split([',', '&']).next().unwrap_or(artist).trim();
    let Some(text) = ask("search", &[("artist_name", artist), ("track_name", title)])? else {
        return Ok(None);
    };
    let found: Vec<Entry> = serde_json::from_str(&text).unwrap_or_default();
    Ok(best(found, seconds))
}

/// The one that fits this recording, those with times first.
fn best(found: Vec<Entry>, seconds: f64) -> Option<Lyrics> {
    let off = |entry: &Entry| (entry.duration - seconds).abs();
    let mut fits: Vec<Entry> = found.into_iter().filter(|e| off(e) <= CLOSE).collect();
    fits.sort_by(|a, b| {
        let timed = |e: &Entry| e.synced_lyrics.is_none();
        timed(a).cmp(&timed(b)).then(off(a).total_cmp(&off(b)))
    });
    fits.into_iter().find_map(Entry::into_lyrics)
}

fn ask(what: &str, query: &[(&str, &str)]) -> Result<Option<String>, String> {
    let offline =
        |_: ureq::Error| "The words can't be loaded. Check your internet connection.".to_owned();
    let mut request = AGENT.get(format!("{}/api/{what}", base()));
    for (name, value) in query {
        request = request.query(name, value);
    }
    let mut reply = request.call().map_err(offline)?;
    match reply.status().as_u16() {
        200 => {}
        404 => return Ok(None),
        other => return Err(format!("The lyrics can't be loaded just now ({other}).")),
    }
    let text = reply.body_mut().with_config().limit(4 * 1024 * 1024);
    text.read_to_string().map(Some).map_err(offline)
}

impl Entry {
    fn into_lyrics(self) -> Option<Lyrics> {
        if self.instrumental {
            return Some(Lyrics::Instrumental);
        }
        let timed = self.synced_lyrics.as_deref().map(read).unwrap_or_default();
        if timed.iter().any(|line| !line.text.is_empty()) {
            return Some(Lyrics::Timed(timed));
        }
        let plain = self.plain_lyrics?;
        let lines: Vec<String> = plain.lines().map(|l| l.trim().to_owned()).collect();
        lines
            .iter()
            .any(|l| !l.is_empty())
            .then_some(Lyrics::Plain(lines))
    }
}

/// Lines such as `[01:02.34] Words`. One can have several times, for a chorus.
fn read(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let (mut rest, mut times) = (line.trim(), Vec::new());
        while let Some((time, after)) = rest.strip_prefix('[').and_then(|l| l.split_once(']')) {
            // Others hold the artist or who wrote it down.
            let Some(at) = time_of(time) else { break };
            times.push(at);
            rest = after.trim();
        }
        lines.extend(times.into_iter().map(|at_ms| Line {
            at_ms,
            text: rest.to_owned(),
        }));
    }
    lines.sort_by_key(|line| line.at_ms);
    lines
}

fn time_of(text: &str) -> Option<u64> {
    let (minutes, seconds) = text.split_once(':')?;
    let seconds: f64 = seconds.parse().ok().filter(|s| (0.0..60.0).contains(s))?;
    let minutes: u64 = minutes.parse().ok()?;
    Some(minutes * 60_000 + (seconds * 1000.0).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_words_are_read() {
        let text = "[ar:Someone]\n[00:12.50] Made up words\n[00:20.00]\n[01:02.3][00:30.10] Again\nno time";
        let lines = read(text);
        let times: Vec<_> = lines.iter().map(|l| l.at_ms).collect();
        assert_eq!(times, [12_500, 20_000, 30_100, 62_300]);
        assert_eq!(
            (lines[0].text.as_str(), lines[1].text.as_str()),
            ("Made up words", "")
        );
        assert_eq!(lines[2].text, lines[3].text);
        assert!(read("[99:99.99] no such time").is_empty());
    }

    #[test]
    fn the_recording_that_fits_is_taken() {
        let entry = |duration, synced: Option<&str>| Entry {
            duration,
            synced_lyrics: synced.map(str::to_owned),
            plain_lyrics: Some("plain".to_owned()),
            ..Entry::default()
        };
        let live = || entry(260.0, Some("[00:01.00] live"));
        let found = best(
            vec![
                live(),
                entry(200.0, None),
                entry(203.0, Some("[00:01.00] ours")),
            ],
            200.0,
        );
        assert!(matches!(found, Some(Lyrics::Timed(lines)) if lines[0].text == "ours"));
        assert_eq!(best(vec![live()], 200.0), None);
        let plain = best(vec![entry(200.0, None)], 200.0);
        assert_eq!(plain, Some(Lyrics::Plain(vec!["plain".to_owned()])));
        let silent = Entry {
            duration: 200.0,
            instrumental: true,
            ..Entry::default()
        };
        assert_eq!(best(vec![silent], 200.0), Some(Lyrics::Instrumental));
    }
}
