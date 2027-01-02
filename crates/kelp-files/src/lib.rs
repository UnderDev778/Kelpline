//! The music files on this PC: finding them, what their tags say, their covers, and
//! playing them (player.rs). They are described in the same words as Spotify's songs,
//! so that lists and the player bar don't care where a song comes from.

pub mod player;
pub mod tone;

use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use kelp_spotify::api::{Link, Track};
use lofty::{
    config::ParseOptions,
    file::{AudioFile, TaggedFileExt},
    picture::PictureType,
    probe::Probe,
    tag::Accessor,
};
use serde::{Deserialize, Serialize};

/// What the addresses of songs, albums and covers from files start with.
pub const SONG: &str = "file:song:";
pub const ALBUM: &str = "file:album:";
pub const COVER: &str = "file:cover:";

/// Everything that can be played. Windows' own WMA can't.
const KINDS: [&str; 7] = ["mp3", "flac", "m4a", "ogg", "oga", "wav", "mp4a"];
/// Deeper than anyone sorts music, and an end to links that lead in circles.
const DEEPEST: usize = 12;
const READERS: usize = 4;
const COVER_TRIES: usize = 4;
/// Pictures larger than this aren't covers.
const MOST_BYTES: u64 = 16 * 1024 * 1024;

/// What was read from a file. It is kept, so that starting doesn't mean opening
/// every file again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    size: u64,
    /// When it was last changed, in seconds since 1970.
    changed: u64,
    title: String,
    artist: String,
    album: String,
    /// The artist that a whole album is by, which keeps compilations together.
    album_artist: String,
    duration_ms: u64,
    disc: u32,
    number: u32,
}

#[derive(Debug)]
pub struct FileSong {
    pub track: Track,
    pub path: PathBuf,
}

/// Every song that was found, sorted by artist, album and place in the album.
#[derive(Debug, Default)]
pub struct Library {
    songs: Vec<Arc<FileSong>>,
    places: HashMap<String, usize>,
}

/// The same for the same text on every start, unlike Rust's own.
fn mark(text: &str) -> String {
    let mark = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |mark, byte| {
        (mark ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{mark:016x}")
}

/// The tags of a file as they are now, without its cover.
fn tags_of(path: &Path) -> Option<lofty::file::TaggedFile> {
    let options = ParseOptions::new()
        .read_cover_art(false)
        .read_properties(false);
    Probe::open(path).ok()?.options(options).read().ok()
}

/// How much quieter this file has to be so that it is as loud as others, from 0 to 1. Most
/// programs that rip or sell music write that into its tags. Songs are only turned down, as
/// turning them up could distort them.
pub fn level_of(path: &Path) -> f32 {
    let file = tags_of(path);
    let tags = file.iter().flat_map(|file| file.tags());
    let told = tags
        .filter_map(|tag| tag.get_string(lofty::tag::ItemKey::ReplayGainTrackGain))
        .next();
    told.and_then(gain_in)
        .map_or(1.0, |gain| 10f32.powf(gain / 20.0).clamp(0.1, 1.0))
}

/// The decibels in a text such as `-7.25 dB`.
fn gain_in(text: &str) -> Option<f32> {
    let number = text
        .trim()
        .trim_end_matches(|c: char| c.is_ascii_alphabetic());
    number
        .trim()
        .parse()
        .ok()
        .filter(|gain: &f32| gain.is_finite())
}

/// The words of a song that lie beside its file, with the ending `.lrc`, or are in its tags.
pub fn words_of(path: &Path) -> Option<String> {
    const MOST: u64 = 1024 * 1024;
    let beside = path.with_extension("lrc");
    if fs::metadata(&beside).is_ok_and(|file| file.len() <= MOST) {
        let bytes = fs::read(beside).ok()?;
        // Some are written by old programs that know no other letters.
        let text = String::from_utf8(bytes)
            .unwrap_or_else(|e| e.into_bytes().iter().map(|b| char::from(*b)).collect());
        return Some(text.trim_start_matches('\u{feff}').to_owned());
    }
    let file = tags_of(path)?;
    let keys = [
        lofty::tag::ItemKey::Lyrics,
        lofty::tag::ItemKey::UnsyncLyrics,
    ];
    let mut found = file
        .tags()
        .iter()
        .flat_map(|tag| keys.into_iter().filter_map(|key| tag.get_string(key)));
    found
        .find(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

pub fn is_song(uri: &str) -> bool {
    uri.starts_with(SONG)
}

impl Library {
    /// Looks through the folders. What `memory` holds about files that haven't changed
    /// is used again, and it is brought up to date.
    pub fn read(folders: &[PathBuf], memory: &Path) -> Self {
        let old: Vec<Entry> = fs::read(memory)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let known: HashMap<&Path, &Entry> = old.iter().map(|e| (e.path.as_path(), e)).collect();
        let mut found = Vec::new();
        for folder in folders {
            collect(folder, 0, &mut found);
        }
        found.sort();
        found.dedup();
        let entries = read_all(&found, &known);
        if entries != old
            && let Ok(text) = serde_json::to_vec(&entries)
        {
            // Without it the next start only takes longer.
            let _ = write_whole(memory, &text);
        }
        Self::of(entries)
    }

    fn of(mut entries: Vec<Entry>) -> Self {
        entries.sort_by_cached_key(|e| {
            let by = if e.album_artist.is_empty() {
                &e.artist
            } else {
                &e.album_artist
            };
            (
                by.to_lowercase(),
                e.album.to_lowercase(),
                e.disc,
                e.number,
                e.title.to_lowercase(),
            )
        });
        let songs: Vec<_> = entries.into_iter().map(|e| Arc::new(song_of(e))).collect();
        let places = songs
            .iter()
            .enumerate()
            .map(|(i, s)| (s.track.uri.clone(), i))
            .collect();
        Self { songs, places }
    }

    pub fn is_empty(&self) -> bool {
        self.songs.is_empty()
    }

    pub fn song(&self, uri: &str) -> Option<&Arc<FileSong>> {
        self.songs.get(*self.places.get(uri)?)
    }

    pub fn songs(&self) -> &[Arc<FileSong>] {
        &self.songs
    }

    /// The songs of an album, in its order.
    pub fn album(&self, uri: &str) -> Vec<Track> {
        let of =
            |s: &&Arc<FileSong>| s.track.album.as_ref().and_then(|a| a.uri.as_deref()) == Some(uri);
        self.songs
            .iter()
            .filter(of)
            .map(|s| s.track.clone())
            .collect()
    }

    /// The picture behind a cover's address: the one in a song's file, or one that lies
    /// beside it.
    pub fn cover(&self, address: &str) -> Option<Vec<u8>> {
        let of = |s: &&Arc<FileSong>| s.track.image.as_deref() == Some(address);
        // Not every song of an album has it.
        let mut songs = self.songs.iter().filter(of).take(COVER_TRIES);
        songs.find_map(|song| inside(&song.path).or_else(|| beside(&song.path)))
    }
}

fn collect(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(inside) = fs::read_dir(folder) else {
        return;
    };
    for entry in inside.flatten() {
        let (path, Ok(kind)) = (entry.path(), entry.file_type()) else {
            continue;
        };
        if kind.is_dir() && depth < DEEPEST {
            collect(&path, depth + 1, found);
        } else if kind.is_file() && can_play(&path) {
            found.push(path);
        }
    }
}

/// Whether there may be music in this folder: a file that can be played, or another
/// folder. Windows puts hidden files of its own into empty ones.
pub fn is_worth_a_look(folder: &Path) -> bool {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut paths = entries.map(|e| e.path());
    paths.any(|path| path.is_dir() || can_play(&path))
}

/// How many files in this folder can be played, without opening them.
pub fn count(folder: &Path) -> usize {
    let mut found = Vec::new();
    collect(folder, 0, &mut found);
    found.len()
}

fn can_play(path: &Path) -> bool {
    let kind = path.extension().and_then(|e| e.to_str());
    kind.is_some_and(|kind| KINDS.iter().any(|k| kind.eq_ignore_ascii_case(k)))
}

/// Opening files is mostly waiting for the disk, so a few are read at once.
fn read_all(found: &[PathBuf], known: &HashMap<&Path, &Entry>) -> Vec<Entry> {
    let (next, done) = (
        AtomicUsize::new(0),
        Mutex::new(Vec::with_capacity(found.len())),
    );
    std::thread::scope(|scope| {
        for _ in 0..READERS {
            scope.spawn(|| {
                let mut read = Vec::new();
                while let Some(path) = found.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let Ok(about) = fs::metadata(path) else {
                        continue;
                    };
                    let (size, changed) = (about.len(), seconds(about.modified()));
                    let same = known
                        .get(path.as_path())
                        .filter(|e| e.size == size && e.changed == changed);
                    let entry = same
                        .map(|e| (*e).clone())
                        .or_else(|| read_one(path, size, changed));
                    read.extend(entry);
                }
                done.lock().unwrap().extend(read);
            });
        }
    });
    let mut entries = done.into_inner().unwrap();
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    entries
}

fn seconds(time: io::Result<SystemTime>) -> u64 {
    let since = time.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    since.map_or(0, |d| d.as_secs())
}

/// `None` for files that only look like music.
fn read_one(path: &Path, size: u64, changed: u64) -> Option<Entry> {
    let options = ParseOptions::new().read_cover_art(false);
    let file = Probe::open(path).ok()?.options(options).read().ok()?;
    let tag = file.primary_tag().or_else(|| file.first_tag());
    let text = |value: Option<std::borrow::Cow<'_, str>>| {
        value.map(|v| v.trim().to_owned()).unwrap_or_default()
    };
    let mut entry = Entry {
        path: path.to_owned(),
        size,
        changed,
        title: text(tag.and_then(|t| t.title())),
        artist: text(tag.and_then(|t| t.artist())),
        album: text(tag.and_then(|t| t.album())),
        album_artist: tag
            .and_then(|t| t.get_string(lofty::tag::ItemKey::AlbumArtist))
            .unwrap_or_default()
            .trim()
            .to_owned(),
        duration_ms: file.properties().duration().as_millis() as u64,
        disc: tag.and_then(|t| t.disk()).unwrap_or(1),
        number: tag.and_then(|t| t.track()).unwrap_or(0),
    };
    if entry.title.is_empty() {
        let name = path.file_stem()?.to_string_lossy();
        // `Artist - Title` is how most files without tags are named.
        let (artist, title) = name.split_once(" - ").unwrap_or(("", &name));
        entry.title = title.trim().to_owned();
        if entry.artist.is_empty() {
            entry.artist = artist.trim().to_owned();
        }
    }
    Some(entry)
}

fn song_of(e: Entry) -> FileSong {
    let path = e.path.to_string_lossy();
    // One album can be spread over folders, and two albums can share a name.
    let by = if e.album_artist.is_empty() {
        &e.artist
    } else {
        &e.album_artist
    };
    let folder = e
        .path
        .parent()
        .map(|p| p.to_string_lossy())
        .unwrap_or_default();
    let album = match e.album.is_empty() {
        true => mark(&path),
        false if e.album_artist.is_empty() => mark(&format!("{}\n{folder}", e.album)),
        false => mark(&format!("{}\n{by}", e.album)),
    };
    let cover = format!("{COVER}{album}");
    let artists = (!e.artist.is_empty()).then(|| Link {
        name: e.artist.clone(),
        uri: None,
    });
    FileSong {
        track: Track {
            uri: format!("{SONG}{}", mark(&path)),
            name: e.title,
            artists: artists.into_iter().collect(),
            album: (!e.album.is_empty()).then(|| Link {
                name: e.album,
                uri: Some(format!("{ALBUM}{album}")),
            }),
            duration_ms: e.duration_ms,
            explicit: false,
            image: Some(cover.clone()),
            small: Some(cover),
            playable: true,
            disc: e.disc,
            number: e.number,
            added: Some(day_of(e.changed)),
        },
        path: e.path,
    }
}

/// `2026-12-26` for seconds since 1970.
fn day_of(seconds: u64) -> String {
    // From days to a date, as Howard Hinnant worked it out.
    let z = (seconds / 86_400) as i64 + 719_468;
    let (era, day) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let of_era = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let of_year = day - (365 * of_era + of_era / 4 - of_era / 100);
    let part = (5 * of_year + 2) / 153;
    let month = if part < 10 { part + 3 } else { part - 9 };
    let year = of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{:02}",
        of_year - (153 * part + 2) / 5 + 1
    )
}

fn inside(path: &Path) -> Option<Vec<u8>> {
    let file = Probe::open(path).ok()?.read().ok()?;
    let pictures = file.tags().iter().flat_map(|t| t.pictures());
    // The front, or else whatever there is.
    let best = pictures.min_by_key(|p| p.pic_type() != PictureType::CoverFront)?;
    Some(best.data().to_vec())
}

fn beside(path: &Path) -> Option<Vec<u8>> {
    let folder = path.parent()?;
    let names = ["cover", "folder", "front", "album"];
    let kinds = ["jpg", "jpeg", "png", "webp"];
    let files = names
        .iter()
        .flat_map(|n| kinds.iter().map(move |k| folder.join(format!("{n}.{k}"))));
    let picture = files
        .into_iter()
        .find(|f| fs::metadata(f).is_ok_and(|m| m.len() < MOST_BYTES))?;
    fs::read(picture).ok()
}

/// Never leaves half a file behind.
fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let new = path.with_extension("new");
    fs::write(&new, bytes)?;
    fs::rename(new, path)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("kelp-files-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        /// A quiet hum of this length, without tags.
        pub fn hum(&self, name: &str, ms: u32) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, hum(ms)).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub fn hum(ms: u32) -> Vec<u8> {
        const RATE: u32 = 8000;
        let samples: Vec<u8> = (0..RATE * ms / 1000)
            .flat_map(|i| (((i as f32 * 0.1).sin() * 300.0) as i16).to_le_bytes())
            .collect();
        let size = samples.len() as u32;
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + size).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend(RATE.to_le_bytes());
        wav.extend((RATE * 2).to_le_bytes());
        wav.extend(b"\x02\0\x10\0data");
        wav.extend(size.to_le_bytes());
        wav.extend(samples);
        wav
    }

    fn entry(path: &str, artist: &str, album: &str, number: u32) -> Entry {
        Entry {
            path: path.into(),
            size: 1,
            changed: 1_798_270_000,
            title: format!("Song {number}"),
            artist: artist.into(),
            album: album.into(),
            album_artist: String::new(),
            duration_ms: 1000,
            disc: 1,
            number,
        }
    }

    #[test]
    fn a_file_says_how_loud_it_is() {
        for (text, gain) in [
            ("-7.25 dB", Some(-7.25)),
            ("+3 dB", Some(3.0)),
            ("-6.02", Some(-6.02)),
            ("loud", None),
            ("", None),
        ] {
            assert_eq!(gain_in(text), gain, "{text}");
        }
        // Without any tags it stays as it is.
        assert_eq!(level_of(Path::new("nothing.mp3")), 1.0);
    }

    #[test]
    fn words_beside_a_file_are_found() {
        let folder = std::env::temp_dir().join(format!("kelp-words-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let song = folder.join("One. Two.mp3");
        assert_eq!(words_of(&song), None);
        fs::write(folder.join("One. Two.lrc"), "\u{feff}[00:01.00]Hello").unwrap();
        assert_eq!(words_of(&song).as_deref(), Some("[00:01.00]Hello"));
        // An old file with other letters.
        fs::write(folder.join("One. Two.lrc"), b"[00:01.00]Caf\xe9").unwrap();
        assert_eq!(words_of(&song).as_deref(), Some("[00:01.00]Café"));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn files_without_tags_are_named_by_their_file() {
        let dir = Folder::new("names");
        dir.hum("Low Balcony - Static Garden.wav", 300);
        dir.hum("deep/er/Just a name.WAV", 200);
        fs::write(dir.0.join("not music.mp3"), "text").unwrap();
        fs::write(dir.0.join("notes.txt"), "text").unwrap();
        let memory = dir.0.join("files.json");
        let library = Library::read(std::slice::from_ref(&dir.0), &memory);
        let seen: Vec<_> = library
            .songs()
            .iter()
            .map(|s| {
                (
                    s.track.name.as_str(),
                    s.track.artist_names(),
                    s.track.duration_ms,
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("Just a name", String::new(), 200),
                ("Static Garden", "Low Balcony".to_owned(), 300)
            ]
        );
        let uri = &library.songs()[1].track.uri;
        assert!(is_song(uri) && library.song(uri).is_some());
    }

    #[test]
    fn what_is_known_about_a_file_is_used_until_it_changes() {
        let dir = Folder::new("memory");
        let path = dir.hum("A - One.wav", 100);
        let memory = dir.0.join("files.json");
        let read = || Library::read(std::slice::from_ref(&dir.0), &memory);
        read();
        let text = fs::read_to_string(&memory)
            .unwrap()
            .replace("One", "Remembered");
        fs::write(&memory, text).unwrap();
        // The name of the file still says One.
        fs::rename(dir.0.join("A - Remembered.wav"), &path).ok();
        let text = fs::read_to_string(&memory)
            .unwrap()
            .replace("A - Remembered.wav", "A - One.wav");
        fs::write(&memory, text).unwrap();
        assert_eq!(read().songs()[0].track.name, "Remembered");
        fs::write(&path, hum(500)).unwrap();
        assert_eq!(read().songs()[0].track.name, "One");
        fs::remove_file(&path).unwrap();
        assert!(read().is_empty());
    }

    #[test]
    fn a_folder_with_only_windows_own_file_isnt_offered() {
        let dir = Folder::new("offer");
        assert!(!is_worth_a_look(&dir.0) && !is_worth_a_look(&dir.0.join("missing")));
        fs::write(dir.0.join("desktop.ini"), "").unwrap();
        assert!(!is_worth_a_look(&dir.0));
        dir.hum("A - One.wav", 100);
        assert!(is_worth_a_look(&dir.0));
        assert_eq!(count(&dir.0), 1);
    }

    #[test]
    fn songs_are_in_the_order_of_their_albums() {
        let library = Library::of(vec![
            entry("c/2.mp3", "B", "Later", 2),
            entry("c/1.mp3", "B", "Later", 1),
            entry("a/9.mp3", "a", "First", 9),
            // Another album that happens to have the same name.
            entry("d/1.mp3", "Z", "Later", 1),
        ]);
        let order: Vec<_> = library
            .songs()
            .iter()
            .map(|s| s.path.to_str().unwrap())
            .collect();
        assert_eq!(order, ["a/9.mp3", "c/1.mp3", "c/2.mp3", "d/1.mp3"]);
        let album = library.songs()[1].track.album.clone().unwrap();
        assert_eq!(library.album(&album.uri.unwrap()).len(), 2);
    }

    #[test]
    fn a_picture_beside_the_song_is_its_cover() {
        let dir = Folder::new("cover");
        dir.hum("A - One.wav", 100);
        fs::write(dir.0.join("folder.jpg"), "picture").unwrap();
        let library = Library::read(std::slice::from_ref(&dir.0), &dir.0.join("files.json"));
        let address = library.songs()[0].track.image.clone().unwrap();
        assert_eq!(library.cover(&address).as_deref(), Some(&b"picture"[..]));
        assert_eq!(library.cover("file:cover:other"), None);
    }

    #[test]
    fn days_are_counted_right() {
        assert_eq!(day_of(0), "1970-01-01");
        assert_eq!(day_of(951_782_400), "2000-02-29");
        assert_eq!(day_of(1_798_243_200), "2026-12-26");
    }
}
