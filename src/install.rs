//! Setting Kelpline up on this PC: in the Start menu, on the desktop, and with Windows if
//! wanted. And taking it out again. The program is one file that also runs from anywhere,
//! so this is only for those who want it.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

/// What Windows' settings list the program under. Checks use another name.
fn entry() -> &'static str {
    match cfg!(feature = "screen-check") {
        true => "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\KelplineCheck",
        false => "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Kelpline",
    }
}

/// Where Kelpline can be opened from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spots {
    pub menu: bool,
    pub desktop: bool,
    /// Whether it opens with Windows, minimised.
    pub with_windows: bool,
}

impl Spots {
    /// What most people expect of a program.
    pub const USUAL: Self = Self {
        menu: true,
        desktop: true,
        with_windows: false,
    };

    pub fn any(self) -> bool {
        self.menu || self.desktop || self.with_windows
    }
}

/// What Windows gives Kelpline when it opens it by itself.
pub const WITH_WINDOWS: &str = "--with-windows";
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

fn run_name() -> &'static str {
    match cfg!(feature = "screen-check") {
        true => "KelplineCheck",
        false => "Kelpline",
    }
}

/// The desktop, which people can move, for example into a cloud folder.
fn desktop() -> Option<PathBuf> {
    // Checks have a home of their own, which the registry knows nothing of.
    if !cfg!(feature = "screen-check") {
        let key = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders";
        let key = windows_registry::CURRENT_USER.open(key).ok()?;
        return key.get_string("Desktop").ok().map(PathBuf::from);
    }
    env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Desktop"))
}

/// Where everything goes, for the person who is signed in to Windows only.
struct Places {
    folder: PathBuf,
    menu: PathBuf,
    desktop: Option<PathBuf>,
}

impl Places {
    fn find() -> Option<Self> {
        let at = |name: &str| {
            env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        Some(Self {
            folder: at("LOCALAPPDATA")?.join("Programs").join("Kelpline"),
            desktop: desktop().map(|d| d.join("Kelpline.lnk")),
            menu: at("APPDATA")?
                .join("Microsoft\\Windows\\Start Menu\\Programs")
                .join("Kelpline.lnk"),
        })
    }

    fn program(&self) -> PathBuf {
        self.folder.join("Kelpline.exe")
    }
}

fn same(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Where Kelpline can be opened from now.
pub fn spots() -> Spots {
    let none = Spots {
        menu: false,
        desktop: false,
        with_windows: false,
    };
    let Some(places) = Places::find().filter(|p| p.program().exists()) else {
        return none;
    };
    let run = windows_registry::CURRENT_USER.open(RUN);
    Spots {
        menu: places.menu.exists(),
        desktop: places.desktop.is_some_and(|link| link.exists()),
        with_windows: run.is_ok_and(|key| key.get_string(run_name()).is_ok()),
    }
}

/// Copies the program to the usual folder for programs, and puts it where it is wanted
/// and nowhere else.
pub fn install(wanted: Spots) -> Result<(), String> {
    let places = Places::find().ok_or("Windows didn't say where programs go.")?;
    let own = env::current_exe().map_err(|e| e.to_string())?;
    let program = places.program();
    if !same(&own, &program) {
        put(&own, &places).map_err(|e| format!("Kelpline couldn't be copied: {e}"))?;
    }
    let links = [
        (wanted.menu, Some(&places.menu)),
        (wanted.desktop, places.desktop.as_ref()),
    ];
    for (wanted, link) in links {
        let Some(link) = link else { continue };
        if !wanted {
            let _ = fs::remove_file(link);
            continue;
        }
        if let Some(folder) = link.parent() {
            fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        kelp_windows::shortcut::create(link, &program, "Music player")?;
    }
    open_with_windows(wanted.with_windows.then_some(&program))
        .map_err(|e| format!("Kelpline can't be opened with Windows: {e}"))?;
    list(&program).map_err(|e| format!("Windows' list of apps couldn't be changed: {e}"))
}

fn open_with_windows(program: Option<&PathBuf>) -> windows_registry::Result<()> {
    let key = windows_registry::CURRENT_USER.create(RUN)?;
    match program {
        Some(program) => {
            let line = format!("\"{}\" {WITH_WINDOWS}", program.display());
            key.set_string(run_name(), line)
        }
        None => {
            // It isn't there most of the time.
            let _ = key.remove_value(run_name());
            Ok(())
        }
    }
}

fn put(own: &Path, places: &Places) -> io::Result<()> {
    fs::create_dir_all(&places.folder)?;
    let (new, program) = (places.folder.join("Kelpline.new"), places.program());
    fs::copy(own, &new)?;
    // An older one may be running, which can be moved but not replaced.
    let old = places.folder.join("Kelpline.old");
    let _ = fs::remove_file(&old);
    if program.exists() {
        fs::rename(&program, &old)?;
    }
    fs::rename(new, program)?;
    let _ = fs::remove_file(old);
    Ok(())
}

/// Kelpline's setup has its own line in that list, and its own way to remove it all.
fn from_setup(program: &Path) -> bool {
    program.with_file_name("unins000.exe").exists()
}

fn list(program: &Path) -> windows_registry::Result<()> {
    if from_setup(program) {
        return Ok(());
    }
    let key = windows_registry::CURRENT_USER.create(entry())?;
    let program = program.display().to_string();
    key.set_string("DisplayName", "Kelpline")?;
    key.set_string("DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    key.set_string("Publisher", "The Kelpline authors")?;
    key.set_string("DisplayIcon", &program)?;
    key.set_string("UninstallString", format!("\"{program}\" --uninstall"))?;
    let size = fs::metadata(&program).map_or(0, |m| (m.len() / 1024) as u32);
    key.set_u32("EstimatedSize", size)?;
    key.set_u32("NoModify", 1)?;
    key.set_u32("NoRepair", 1)
}

/// Whether there are liked songs or playlists in the library of someone without a key.
/// They are nowhere but on this PC.
fn has_own_music(library: &Path) -> bool {
    let read = fs::read(library).ok();
    let read = read.and_then(|text| serde_json::from_slice::<serde_json::Value>(&text).ok());
    let filled = |name: &str| {
        let list = read.as_ref().and_then(|all| all.get(name)?.as_array());
        list.is_some_and(|list| !list.is_empty())
    };
    filled("liked") || filled("lists")
}

/// Empties Kelpline's folder of settings. The browser in it needs a moment to end.
fn forget_settings(folder: &Path, keep_library: bool) -> io::Result<()> {
    let mut result = Ok(());
    for _ in 0..25 {
        result = match keep_library {
            false => fs::remove_dir_all(folder),
            true => fs::read_dir(folder)?.flatten().try_for_each(|entry| {
                let path = entry.path();
                match path.file_name().is_some_and(|name| name == LIBRARY) {
                    true => Ok(()),
                    false if path.is_dir() => fs::remove_dir_all(path),
                    false => fs::remove_file(path),
                }
            }),
        };
        match &result {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                std::thread::sleep(Duration::from_millis(200));
            }
            _ => return Ok(()),
        }
    }
    result
}

const LIBRARY: &str = "library.json";
const KEEP: &str = "Kelpline, its settings and its sign-in are removed from this PC.\n\n\
    You have liked songs or playlists that are only on this PC. Keep them, for when you \
    install Kelpline again?";
/// How long a Kelpline that is open gets to close.
const CLOSES: Duration = Duration::from_secs(5);

/// Takes back what `install` did, and removes everything that Kelpline has kept. If it is
/// `quiet`, nothing is asked, and music that is only here stays.
pub fn remove(quiet: bool) -> Result<(), String> {
    let places = Places::find().ok_or("Windows didn't say where programs go.")?;
    let kept = crate::settings::beside_settings(LIBRARY).ok_or("There is no folder for data.")?;
    let data = kept.parent().ok_or("There is no folder for data.")?;
    let keep_library =
        has_own_music(&kept) && (quiet || kelp_windows::running::ask("Kelpline", KEEP));
    let program = places.program();
    // An open one would write its settings once more at its end.
    kelp_windows::running::close(|path| same(path, &program), CLOSES);
    let player = data.join("player");
    kelp_windows::running::close(|path| path.starts_with(&player), Duration::ZERO);
    let mut problems = Vec::new();
    if let Err(e) = forget_settings(data, keep_library) {
        problems.push(format!("The settings couldn't be removed: {e}"));
    }
    // Checks have neither, and must not touch the real ones.
    if !cfg!(feature = "screen-check") {
        if let Err(e) = kelp_spotify::account::forget() {
            problems.push(format!("The sign-in couldn't be removed: {e}"));
        }
        if let Some(booster) = kelp_sound::Booster::find() {
            let _ = booster.leave();
        }
    }
    remove_program(&places)?;
    match problems.is_empty() {
        true => Ok(()),
        false => Err(problems.join(" ")),
    }
}

/// Takes the program itself away, and everything that leads to it.
fn remove_program(places: &Places) -> Result<(), String> {
    let links = [Some(&places.menu), places.desktop.as_ref()];
    for link in links.into_iter().flatten() {
        let _ = fs::remove_file(link);
    }
    let _ = open_with_windows(None);
    let _ = windows_registry::CURRENT_USER.remove_tree(entry());
    let program = places.program();
    // A program can't delete itself while it runs, but it can move out of the way, to
    // where Windows cleans up.
    let away = env::temp_dir().join(format!("kelpline-removed-{}.exe", std::process::id()));
    if program.exists() && fs::remove_file(&program).is_err() {
        fs::rename(&program, away).map_err(|e| e.to_string())?;
    }
    for left in ["Kelpline.old", "Kelpline.new"] {
        let _ = fs::remove_file(places.folder.join(left));
    }
    // Only when nothing else is in it.
    let _ = fs::remove_dir(&places.folder);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removing_leaves_nothing_but_music_that_is_to_be_kept() {
        let folder = env::temp_dir().join(format!("kelp-remove-{}", std::process::id()));
        let fill = |library: &str| {
            fs::create_dir_all(folder.join("browser\\Default")).unwrap();
            fs::write(folder.join("browser\\Default\\Cookies"), "x").unwrap();
            fs::write(folder.join("settings.json"), "{}").unwrap();
            fs::write(folder.join(LIBRARY), library).unwrap();
        };
        let library = folder.join(LIBRARY);
        fill(r#"{"liked":[],"lists":[],"heard":[{"uri":"a"}]}"#);
        // What was only heard is no reason to ask.
        assert!(!has_own_music(&library));
        forget_settings(&folder, false).unwrap();
        assert!(!folder.exists() && !has_own_music(&library));

        fill(r#"{"liked":[{"uri":"a"}],"lists":[]}"#);
        assert!(has_own_music(&library));
        forget_settings(&folder, true).unwrap();
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        assert!(library.exists());
        forget_settings(&folder, false).unwrap();
        // Nothing is left to remove, which is fine.
        forget_settings(&folder, false).unwrap();
    }
}
