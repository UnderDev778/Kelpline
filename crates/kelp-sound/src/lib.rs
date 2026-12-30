//! Sound outputs, and volume past 100% through Equalizer APO.
//!
//! Soloist can't go past 100%, and Spotify's terms don't let an app capture its
//! sound to make it louder. Equalizer APO is a free, separate program that
//! changes the sound of a whole output inside Windows. When the user has it,
//! Kelpline writes one small file of its own that it reads.
//!
//! Songs already reach the most a sound card takes, so turning them up does nothing
//! but distort. Equalizer APO loads a small part of Kelpline's for that, which raises
//! what is between the peaks (crates/kelp-loud).

pub mod setup;

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use wasapi::{DeviceEnumerator, Direction};

/// The pitch of each equaliser band, in hertz.
pub const BANDS: [u32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
/// Four times the level, which is 12 decibels.
pub const MOST_PERCENT: u16 = 400;

/// How much of what the highest band goes up everything goes down by, so that loud
/// songs don't distort. With real songs 6 dB of bass raised the peaks by up to 3.7.
/// Taking all of it would leave the rest of the song needlessly quiet.
const ROOM: f32 = 2.0 / 3.0;
/// The same when the loud part is there to catch the peaks. The rest of the song then
/// stays about as loud as it was.
const ROOM_CAUGHT: f32 = 1.0 / 4.0;

/// The part that makes sound louder, and the name it gets in Equalizer APO's folder.
const LOUD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/kelp_loud.dll"));
const LOUD_NAME: &str = concat!("kelpline-loud-", env!("KELP_LOUD_MARK"), ".dll");
/// The part's setting goes from 0 to 1, and 1 is this many decibels.
const LOUD_MOST: f32 = 24.0;

pub const EQUALIZER_APO_URL: &str = "https://sourceforge.net/projects/equalizerapo/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// What Soloist's `--audio-device` expects.
    pub id: String,
    pub name: String,
}

/// Every sound output that is plugged in. This blocks for a moment.
pub fn outputs() -> Result<Vec<Output>, String> {
    let read = || {
        wasapi::initialize_mta()
            .ok()
            .map_err(|e| wasapi::WasapiError::from(e).to_string())?;
        let all = DeviceEnumerator::new()
            .and_then(|e| e.get_device_collection(Direction::Render))
            .map_err(|e| e.to_string())?;
        let mut found = Vec::new();
        for device in all.into_iter().flatten() {
            if let (Ok(id), Ok(name)) = (device.get_id(), device.get_friendlyname()) {
                found.push(Output { id, name });
            }
        }
        Ok(found)
    };
    // On a thread of its own, so this never changes how the caller's thread
    // talks to Windows.
    std::thread::spawn(read)
        .join()
        .unwrap_or_else(|_| Err("Windows' sound service didn't answer.".into()))
}

/// The name of the output that Windows uses by itself.
pub fn usual_output() -> Option<String> {
    let read = || {
        wasapi::initialize_mta().ok().ok()?;
        let usual = DeviceEnumerator::new()
            .and_then(|e| e.get_default_device(Direction::Render))
            .ok()?;
        usual.get_friendlyname().ok()
    };
    std::thread::spawn(read).join().ok()?
}

/// How many decibels louder a volume past 100% is.
pub fn decibels(percent: u16) -> f32 {
    20.0 * (f32::from(percent.clamp(1, MOST_PERCENT)) / 100.0).log10()
}

/// What should be done to the sound at the moment.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Shaping {
    pub decibels: f32,
    /// `None` leaves the equaliser flat.
    pub bands: Option<[i8; BANDS.len()]>,
}

impl Shaping {
    pub fn changes_nothing(&self) -> bool {
        self.decibels.abs() < 0.05 && self.bands.is_none_or(|b| b.iter().all(|v| *v == 0))
    }

    /// How much the highest band is raised.
    fn raised(&self) -> i8 {
        self.bands
            .iter()
            .flatten()
            .copied()
            .max()
            .unwrap_or(0)
            .max(0)
    }

    /// `loud` is where the part that makes sound louder is. Without it, the sound is
    /// only turned up.
    fn to_config(self, loud: Option<&Path>) -> String {
        let mut text = String::from(
            "# Written by Kelpline and replaced often, so changes made here are lost.\n\
             # It only does something while Kelpline plays music.\n",
        );
        if self.changes_nothing() {
            return text;
        }
        // A raised band makes the loudest moments louder, though by less than it is
        // raised, because a song's sound is spread over all of them.
        let room = f32::from(self.raised())
            * match loud {
                // The more it raises everything, the more it evens out as well.
                Some(_) => {
                    ROOM_CAUGHT * (1.0 - self.decibels / decibels(MOST_PERCENT)).clamp(0.0, 1.0)
                }
                None => ROOM,
            };
        let level = if loud.is_some() { 0.0 } else { self.decibels } - room;
        // Equalizer APO may be on microphones as well, where this would change the
        // user's voice. This stage is only there for outputs.
        text.push_str(&format!("Stage: post-mix\nPreamp: {level:.1} dB\n"));
        if let Some(bands) = self.bands {
            let points: Vec<String> = BANDS
                .iter()
                .zip(bands)
                .map(|(pitch, gain)| format!("{pitch} {gain}"))
                .collect();
            text.push_str(&format!("GraphicEQ: {}\n", points.join("; ")));
        }
        if let Some(part) = loud {
            text.push_str(&format!(
                "VSTPlugin: Library \"{}\" Gain {:.4}\n",
                part.display(),
                self.decibels / LOUD_MOST
            ));
        }
        // Back to how it starts out, for whatever the user has after this.
        text.push_str("Stage: post-mix capture\n");
        text
    }
}

/// Whether these are the settings that Equalizer APO is installed with: an example
/// that makes everything quieter and changes its tone, microphones included.
fn is_untouched(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let flat = |line: &str| {
        line.strip_prefix("GraphicEQ:")
            .is_some_and(|points| points.split(';').all(|p| p.trim_end().ends_with(" 0")))
    };
    lines.next() == Some("Preamp: -6 dB")
        && lines.next() == Some("Include: example.txt")
        && lines.next().is_none_or(flat)
        && lines.next().is_none()
}

/// Takes the new file in place of the old one. Equalizer APO reads the old one whenever it
/// changes, and Windows doesn't let anyone replace it during that moment.
fn swap_in(new: &Path, old: &Path) -> io::Result<()> {
    let mut result = fs::rename(new, old);
    for _ in 0..5 {
        if result.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(8));
        result = fs::rename(new, old);
    }
    result
}

const OURS: &str = "kelpline.txt";
const INCLUDE: &str = "Include: kelpline.txt";

/// Equalizer APO's folder of settings on this PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Booster {
    folder: PathBuf,
}

impl Booster {
    /// `None` when Equalizer APO isn't installed.
    pub fn find() -> Option<Self> {
        let folder = windows_registry::LOCAL_MACHINE
            .open("SOFTWARE\\EqualizerAPO")
            .and_then(|key| key.get_string("ConfigPath"))
            .ok()?;
        Self::at(Path::new(&folder))
    }

    /// For checks, which use a folder of their own.
    pub fn at(folder: &Path) -> Option<Self> {
        folder.is_dir().then(|| Self {
            folder: folder.to_owned(),
        })
    }

    /// Puts the shaping in place. Equalizer APO notices the change by itself.
    pub fn apply(&self, shaping: Shaping) -> io::Result<()> {
        let ours = self.folder.join(OURS);
        // Turning it up the plain way is still better than nothing.
        let loud = match shaping.decibels > 0.05 || shaping.raised() > 0 {
            true => self.place_loud().ok(),
            false => None,
        };
        let text = shaping.to_config(loud.as_deref());
        if fs::read_to_string(&ours).is_ok_and(|old| old == text) {
            return Ok(());
        }
        // Swapped in whole, so it can never be read half written.
        let new = self.folder.join("kelpline.new");
        fs::write(&new, text)?;
        swap_in(&new, &ours)?;
        if shaping.changes_nothing() {
            return Ok(());
        }
        self.include()
    }

    /// Puts the part that makes sound louder where Windows' sound service can read it,
    /// and takes away the ones of older versions.
    fn place_loud(&self) -> io::Result<PathBuf> {
        let path = self.folder.join(LOUD_NAME);
        if fs::metadata(&path).is_ok_and(|m| m.len() == LOUD.len() as u64) {
            return Ok(path);
        }
        let new = self.folder.join("kelpline-loud.new");
        fs::write(&new, LOUD)?;
        swap_in(&new, &path)?;
        for old in fs::read_dir(&self.folder)?.flatten() {
            let name = old.file_name();
            let name = name.to_string_lossy();
            let ours = name.starts_with("kelpline-loud-") && name.ends_with(".dll");
            if ours && name != LOUD_NAME {
                // One that is in use stays until the next time.
                let _ = fs::remove_file(old.path());
            }
        }
        Ok(path)
    }

    /// Takes Kelpline out of Equalizer APO's settings, for when it is removed itself.
    pub fn leave(&self) -> io::Result<()> {
        let main = self.folder.join("config.txt");
        if let Ok(text) = fs::read_to_string(&main) {
            let ours = |line: &&str| line.trim().eq_ignore_ascii_case(INCLUDE);
            if text.lines().any(|line| ours(&line)) {
                let rest = text.lines().filter(|line| !ours(line));
                fs::write(&main, rest.map(|l| format!("{l}\r\n")).collect::<String>())?;
            }
        }
        for file in fs::read_dir(&self.folder)?.flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            let ours = [OURS, "kelpline.new", "kelpline-loud.new"].contains(&name.as_str());
            if ours || name.starts_with("kelpline-loud-") && name.ends_with(".dll") {
                // Windows' sound service may still hold the loud part. It does nothing by
                // itself.
                let _ = fs::remove_file(file.path());
            }
        }
        Ok(())
    }

    /// Adds one line to the main file the first time, and leaves the rest alone.
    fn include(&self) -> io::Result<()> {
        let main = self.folder.join("config.txt");
        let text = match fs::read_to_string(&main) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        if text.lines().any(|l| l.trim().eq_ignore_ascii_case(INCLUDE)) {
            return Ok(());
        }
        if !text.is_empty() {
            fs::write(self.folder.join("config.before-kelpline.txt"), &text)?;
        }
        let text = if is_untouched(&text) {
            let off: String = text.lines().map(|l| format!("# {l}\r\n")).collect();
            format!("# Kelpline switched off the example that came with this:\r\n{off}")
        } else {
            text
        };
        let gap = if text.is_empty() || text.ends_with('\n') {
            ""
        } else {
            "\r\n"
        };
        fs::write(main, format!("{text}{gap}{INCLUDE}\r\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("kelp-sound-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn read(&self, name: &str) -> String {
            fs::read_to_string(self.0.join(name)).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn percentages_become_decibels() {
        assert_eq!(decibels(100), 0.0);
        assert!((decibels(200) - 6.02).abs() < 0.01);
        assert!((decibels(400) - 12.04).abs() < 0.01);
        assert_eq!(decibels(9999), decibels(MOST_PERCENT));
    }

    #[test]
    fn boosting_leaves_the_users_own_setup_in_place() {
        let dir = Folder::new("own");
        fs::write(dir.0.join("config.txt"), "Preamp: -3 dB\nInclude: mine.txt").unwrap();
        let booster = Booster::at(&dir.0).unwrap();
        let mut bands = [0; 10];
        bands[0] = 6;
        let loud = Shaping {
            decibels: decibels(200),
            bands: Some(bands),
        };
        booster.apply(loud).unwrap();
        booster.apply(Shaping::default()).unwrap();
        booster.apply(loud).unwrap();
        assert_eq!(
            dir.read("config.txt"),
            "Preamp: -3 dB\nInclude: mine.txt\r\nInclude: kelpline.txt\r\n"
        );
        assert_eq!(
            dir.read("config.before-kelpline.txt"),
            "Preamp: -3 dB\nInclude: mine.txt"
        );
        let ours = dir.read(OURS);
        // A raised band of 6 dB takes 1.5 dB of room, and half of that at half the boost.
        assert!(ours.contains("Preamp: -0.8 dB\n"), "{ours}");
        assert!(ours.contains("GraphicEQ: 31 6; 62 0; "), "{ours}");
        let part = dir.0.join(LOUD_NAME);
        let line = format!("VSTPlugin: Library \"{}\" Gain 0.2509\n", part.display());
        assert!(ours.contains(&line), "{ours}");
        assert_eq!(fs::read(part).unwrap(), LOUD);
    }

    #[test]
    fn raised_bands_have_their_peaks_caught() {
        let dir = Folder::new("raised");
        let booster = Booster::at(&dir.0).unwrap();
        let with = |first: i8| Shaping {
            decibels: 0.0,
            bands: Some([first, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        };
        booster.apply(with(8)).unwrap();
        let ours = dir.read(OURS);
        assert!(ours.contains("Preamp: -2.0 dB\n"), "{ours}");
        assert!(ours.contains(" Gain 0.0000\n"), "{ours}");
        // Lowered ones have none.
        booster.apply(with(-8)).unwrap();
        assert!(!dir.read(OURS).contains("VSTPlugin"));
    }

    #[test]
    fn only_the_newest_loud_part_is_kept() {
        let dir = Folder::new("parts");
        for old in ["kelpline-loud-00000000.dll", "someone-elses.dll"] {
            fs::write(dir.0.join(old), "old").unwrap();
        }
        let loud = Shaping {
            decibels: 3.0,
            bands: None,
        };
        Booster::at(&dir.0).unwrap().apply(loud).unwrap();
        assert!(!dir.0.join("kelpline-loud-00000000.dll").exists());
        assert!(dir.0.join("someone-elses.dll").exists());
        assert!(dir.0.join(LOUD_NAME).exists());
    }

    #[test]
    fn leaving_takes_only_what_is_kelplines() {
        let dir = Folder::new("leaving");
        let own = "Preamp: -3 dB\r\nInclude: mine.txt\r\n";
        fs::write(dir.0.join("config.txt"), own).unwrap();
        fs::write(dir.0.join("mine.txt"), "").unwrap();
        let booster = Booster::at(&dir.0).unwrap();
        let loud = Shaping {
            decibels: 3.0,
            bands: None,
        };
        booster.apply(loud).unwrap();
        assert!(dir.read("config.txt").contains(INCLUDE));
        booster.leave().unwrap();
        assert_eq!(dir.read("config.txt"), own);
        assert!(!dir.0.join(OURS).exists() && !dir.0.join(LOUD_NAME).exists());
        assert!(dir.0.join("mine.txt").exists());
        // Doing it twice is harmless.
        booster.leave().unwrap();
        assert_eq!(dir.read("config.txt"), own);
    }

    #[test]
    fn microphones_are_left_alone() {
        let loud = Shaping {
            decibels: 6.0,
            bands: None,
        };
        let text = loud.to_config(None);
        let lines: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(
            lines,
            [
                "Stage: post-mix",
                "Preamp: 6.0 dB",
                "Stage: post-mix capture"
            ]
        );
    }

    #[test]
    fn the_example_it_is_installed_with_is_switched_off_and_kept() {
        let dir = Folder::new("example");
        let example = "Preamp: -6 dB\r\nInclude: example.txt\r\nGraphicEQ: 25 0; 40 0; 16000 0\r\n";
        fs::write(dir.0.join("config.txt"), example).unwrap();
        let loud = Shaping {
            decibels: 6.0,
            bands: None,
        };
        Booster::at(&dir.0).unwrap().apply(loud).unwrap();
        let main = dir.read("config.txt");
        let live: Vec<&str> = main.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(live, [INCLUDE]);
        assert_eq!(dir.read("config.before-kelpline.txt"), example);
        // Anything the user changed is theirs.
        for theirs in [
            "Preamp: -3 dB\nInclude: example.txt",
            "Preamp: -6 dB\nInclude: example.txt\nGraphicEQ: 25 4; 40 0",
            "",
        ] {
            assert!(!is_untouched(theirs), "{theirs}");
        }
    }

    #[test]
    fn at_rest_nothing_is_changed() {
        let dir = Folder::new("rest");
        let booster = Booster::at(&dir.0).unwrap();
        let flat = Shaping {
            decibels: 0.0,
            bands: Some([0; 10]),
        };
        booster.apply(flat).unwrap();
        assert!(!dir.read(OURS).contains("Preamp"));
        assert!(!dir.0.join("config.txt").exists());
        assert_eq!(Booster::at(&dir.0.join("missing")), None);
    }

    #[test]
    fn outputs_have_names_and_addresses() {
        // A PC without any sound output is fine, but blank entries are not.
        if let Ok(found) = outputs() {
            assert!(found.iter().all(|o| !o.id.is_empty() && !o.name.is_empty()));
        }
    }

    #[test]
    fn a_file_that_is_being_read_is_changed_a_moment_later() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = std::env::temp_dir().join(format!("kelp-busy-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let booster = Booster::at(&folder).unwrap();
        let shaped = |decibels| Shaping {
            decibels,
            bands: None,
        };
        booster.apply(shaped(0.0)).unwrap();
        let ours = folder.join(OURS);
        let before = fs::read_to_string(&ours).unwrap();
        // Read as Equalizer APO does it: others may read as well, and nothing else.
        let read = || {
            let mut options = fs::OpenOptions::new();
            options.read(true).share_mode(1).open(&ours).unwrap()
        };
        let reader = read();
        assert!(booster.apply(shaped(6.0)).is_err());
        assert_eq!(fs::read_to_string(&ours).unwrap(), before);
        drop(reader);
        // On a busy PC the reader can wake up much later than it wants to, so it gets a few
        // chances. Without trying again, not one of them would work.
        let changed = (0..6).any(|_| {
            let reader = read();
            let soon = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(12));
                drop(reader);
            });
            let result = booster.apply(shaped(6.0));
            soon.join().unwrap();
            result.is_ok()
        });
        assert!(changed);
        assert_ne!(fs::read_to_string(&ours).unwrap(), before);
        fs::remove_dir_all(folder).unwrap();
    }
}
