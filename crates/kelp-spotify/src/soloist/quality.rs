//! How finely Soloist streams. It has no option for this. It reads it from its own
//! folder when it starts, as Spotify's other programs do, unless Spotify has taken the
//! choice over for the account. Then only Spotify's phone app can change it.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// What Soloist can be asked for. Spotify still sends less if a song, the account or the
/// connection has no more to give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// Whatever Spotify chooses.
    Spotifys,
    High,
    VeryHigh,
    Lossless,
}

/// For connections that are paid by how much they carry, and for all others.
const ASKED: [&str; 2] = [
    "audio.play_bitrate_enumeration",
    "audio.play_bitrate_non_metered_enumeration",
];
/// Without this, Soloist works the second one out from the first.
const APART: &str = "audio.play_bitrate_non_metered_migrated";
/// Soloist notes this for an account once Spotify keeps the choice itself.
const TAKEN_OVER: &str = "audio.non_metered_quality_migrated_to_playback_settings";

impl Quality {
    fn number(self) -> Option<u8> {
        match self {
            Quality::Spotifys => None,
            Quality::High => Some(3),
            Quality::VeryHigh => Some(4),
            Quality::Lossless => Some(5),
        }
    }
}

/// The settings of each account that has signed in here.
fn accounts(data_dir: &Path) -> Vec<PathBuf> {
    let Ok(folders) = fs::read_dir(data_dir.join("settings").join("Users")) else {
        return Vec::new();
    };
    folders
        .flatten()
        .map(|folder| folder.path().join("prefs"))
        .filter(|file| file.is_file())
        .collect()
}

/// Whether Spotify keeps the choice itself, so that nothing written here counts.
pub fn is_spotifys(data_dir: &Path) -> bool {
    accounts(data_dir).iter().any(|file| {
        fs::read_to_string(file).is_ok_and(|text| {
            text.lines()
                .any(|line| line.split_once('=') == Some((TAKEN_OVER, "true")))
        })
    })
}

/// Puts the choice into a file's text, and leaves every other line as it is.
fn with_choice(text: &str, quality: Quality) -> String {
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let ours = |line: &&str| {
        let name = line.split('=').next().unwrap_or_default();
        !(ASKED.contains(&name) || (quality.number().is_some() && name == APART))
    };
    let mut lines: Vec<String> = text.lines().filter(ours).map(str::to_owned).collect();
    if let Some(number) = quality.number() {
        lines.extend(ASKED.map(|name| format!("{name}={number}")));
        lines.push(format!("{APART}=true"));
    }
    lines.iter().flat_map(|line| [line.as_str(), end]).collect()
}

/// Asks for this quality from the next start on. Soloist must not be running.
pub fn ask_for(data_dir: &Path, quality: Quality) -> io::Result<()> {
    let general = data_dir.join("settings").join("prefs");
    // What is noted for an account counts more than what is noted for all.
    for file in accounts(data_dir).into_iter().chain([general]) {
        let before = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        let after = with_choice(&before, quality);
        if after == before {
            continue;
        }
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        // Whole or not at all, because Soloist keeps more than this in there.
        let part = file.with_extension("kelpline");
        fs::write(&part, after)?;
        fs::rename(part, &file)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let name = format!("kelp-quality-{name}-{}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn account(&self, name: &str, text: &str) -> PathBuf {
            let folder = self.0.join("settings").join("Users").join(name);
            fs::create_dir_all(&folder).unwrap();
            let file = folder.join("prefs");
            fs::write(&file, text).unwrap();
            file
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_choice_is_noted_for_every_account_and_the_rest_stays() {
        let dir = TempDir::new("noted");
        let one = dir.account(
            "one-user",
            "a.b=\"x=y\"\naudio.play_bitrate_enumeration=2\n",
        );
        let two = dir.account("two-user", "c=1\r\n");
        ask_for(&dir.0, Quality::Lossless).unwrap();
        let asked = "audio.play_bitrate_enumeration=5\n\
                     audio.play_bitrate_non_metered_enumeration=5\n\
                     audio.play_bitrate_non_metered_migrated=true\n";
        let read = |file: &Path| fs::read_to_string(file).unwrap();
        assert_eq!(read(&one), format!("a.b=\"x=y\"\n{asked}"));
        let windows = asked.replace('\n', "\r\n");
        assert_eq!(read(&two), format!("c=1\r\n{windows}"));
        // An account that signs in later has no file of its own yet.
        assert_eq!(read(&dir.0.join("settings").join("prefs")), asked);

        ask_for(&dir.0, Quality::VeryHigh).unwrap();
        assert_eq!(read(&one).matches("enumeration=4").count(), 2);
        assert_eq!(read(&one).lines().count(), 4);
    }

    #[test]
    fn going_back_to_spotifys_choice_takes_out_what_was_asked() {
        let dir = TempDir::new("back");
        let one = dir.account("one-user", "a=1\n");
        ask_for(&dir.0, Quality::High).unwrap();
        ask_for(&dir.0, Quality::Spotifys).unwrap();
        let text = fs::read_to_string(&one).unwrap();
        // The last one is Soloist's own note, and says nothing without the others.
        assert_eq!(text, format!("a=1\n{APART}=true\n"));
        let left = fs::read_dir(one.parent().unwrap()).unwrap().count();
        assert_eq!(left, 1);
    }

    #[test]
    fn it_is_known_when_spotify_keeps_the_choice() {
        let dir = TempDir::new("kept");
        assert!(!is_spotifys(&dir.0));
        dir.account("one-user", &format!("{TAKEN_OVER}=false\n"));
        assert!(!is_spotifys(&dir.0));
        dir.account("two-user", &format!("a=1\n{TAKEN_OVER}=true\n"));
        assert!(is_spotifys(&dir.0));
    }
}
