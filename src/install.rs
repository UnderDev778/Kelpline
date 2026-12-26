//! Putting Kelpline in the Start menu, and taking it out again. The program is one
//! file that also runs from anywhere, so this is only for those who want it.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

/// What Windows' settings list the program under. Checks use another name.
fn entry() -> &'static str {
    match cfg!(feature = "screen-check") {
        true => "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\KelplineCheck",
        false => "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Kelpline",
    }
}

/// Where everything goes, for the person who is signed in to Windows only.
struct Places {
    folder: PathBuf,
    link: PathBuf,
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
            link: at("APPDATA")?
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

/// Whether the program that is running is the one in the Start menu.
pub fn is_installed() -> bool {
    let (Some(places), Ok(own)) = (Places::find(), env::current_exe()) else {
        return false;
    };
    places.link.exists() && same(&own, &places.program())
}

/// Copies the program to the usual folder for programs, and tells Windows about it.
pub fn install() -> Result<(), String> {
    let places = Places::find().ok_or("Windows didn't say where programs go.")?;
    let own = env::current_exe().map_err(|e| e.to_string())?;
    let program = places.program();
    if !same(&own, &program) {
        put(&own, &places).map_err(|e| format!("Kelpline couldn't be copied: {e}"))?;
    }
    if let Some(menu) = places.link.parent() {
        fs::create_dir_all(menu).map_err(|e| e.to_string())?;
    }
    kelp_windows::shortcut::create(&places.link, &program, "Music player")?;
    list(&program).map_err(|e| format!("Windows' list of apps couldn't be changed: {e}"))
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

fn list(program: &Path) -> windows_registry::Result<()> {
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

/// Takes back what `install` did. Settings stay, as after removing other apps.
pub fn remove() -> Result<(), String> {
    let places = Places::find().ok_or("Windows didn't say where programs go.")?;
    let _ = fs::remove_file(&places.link);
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
