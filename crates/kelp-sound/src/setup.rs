//! Setting Equalizer APO up with one press. It is a program of its own, by Jonas Dahlinger
//! and under the GNU General Public License 2. Kelpline's setup brings its installer along
//! unchanged, and nothing else is ever run from here.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::windows::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command},
};

use sha2::{Digest, Sha256};

pub const VERSION: &str = "1.4.2";
/// The installer as its maker released it.
const FILE: &str = "EqualizerAPO-x64-1.4.2.exe";
const LENGTH: u64 = 11_980_366;
const SHA256: &str = "7403be7427bbe1936a40dded082829b6e217fc4f5990fee5cba501f0ae055afa";

const FILE_SHARE_READ: u32 = 1;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The installer, if one of these folders has it. It is only looked at closely when it is
/// about to be used.
pub fn find(folders: &[PathBuf]) -> Option<PathBuf> {
    // It is made for the usual processors only.
    if !cfg!(target_arch = "x86_64") {
        return None;
    }
    let files = folders.iter().map(|folder| folder.join(FILE));
    let mut files = files.filter(|file| fs::metadata(file).is_ok_and(|m| m.len() == LENGTH));
    files.next()
}

/// The genuine installer, which nobody can swap while this exists.
pub struct Installer {
    path: PathBuf,
    _held: File,
}

impl Installer {
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::open_as(path, SHA256)
    }

    fn open_as(path: &Path, expected: &str) -> io::Result<Self> {
        // Others may read it now, but not write to it, rename it or delete it.
        let mut held = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(path)?;
        let mut hash = Sha256::new();
        let mut part = vec![0; 1 << 16];
        loop {
            let read = held.read(&mut part)?;
            if read == 0 {
                break;
            }
            hash.update(&part[..read]);
        }
        let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if found != expected {
            return Err(io::Error::other("it isn't the installer that was expected"));
        }
        Ok(Self {
            path: path.to_owned(),
            _held: held,
        })
    }

    /// Starts it without its questions. This needs an administrator's rights.
    pub fn start(&self) -> io::Result<Child> {
        Command::new(&self.path).arg("/S").spawn()
    }
}

/// Windows' own folder for programs. Just their name would do as well, but then one that
/// somebody put beside Kelpline would be taken, and run with an administrator's rights.
fn system_folder() -> Option<PathBuf> {
    let about = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    let key = windows_registry::LOCAL_MACHINE.open(about).ok()?;
    let windows = PathBuf::from(key.get_string("SystemRoot").ok()?);
    windows.is_absolute().then(|| windows.join("System32"))
}

/// Starts Windows' sound service again, which only then loads Equalizer APO. Everything is
/// silent for a moment.
pub fn restart_sound() -> bool {
    let Some(program) = system_folder().map(|folder| folder.join("net.exe")) else {
        return false;
    };
    let net = |arguments: &[&str]| {
        let done = Command::new(&program)
            .args(arguments)
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        done.is_ok_and(|status| status.success())
    };
    // The one that knows the outputs has to look at them again as well. The other one
    // depends on it, and starts it.
    let stopped = net(&["stop", "AudioEndpointBuilder", "/y"]);
    net(&["start", "Audiosrv"]) && stopped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_own_programs_are_found() {
        assert!(system_folder().unwrap().join("net.exe").is_file());
    }

    #[test]
    fn only_the_genuine_installer_is_taken_and_nobody_can_swap_it() {
        let folder = std::env::temp_dir().join(format!("kelp-setup-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join(FILE);
        fs::write(&file, "abc").unwrap();
        // The right name alone doesn't do.
        assert!(find(std::slice::from_ref(&folder)).is_none());
        assert!(Installer::open(&file).is_err());

        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let genuine = Installer::open_as(&file, abc).unwrap();
        assert!(fs::write(&file, "other").is_err());
        assert!(fs::rename(&file, folder.join("other.exe")).is_err());
        assert!(fs::read(&file).is_ok());
        drop(genuine);
        fs::remove_dir_all(&folder).unwrap();
    }
}
