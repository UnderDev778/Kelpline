//! Shortcuts, such as the one in the Start menu.

use std::path::Path;

use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            IPersistFile,
        },
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{HSTRING, Interface},
};

/// Makes a shortcut at `link` that opens `program`. On a thread of its own, so that
/// this never changes how the caller's thread talks to Windows.
pub fn create(link: &Path, program: &Path, about: &str) -> Result<(), String> {
    let (link, program) = (HSTRING::from(link), HSTRING::from(program));
    let about = HSTRING::from(about);
    let make = move || -> windows::core::Result<()> {
        // SAFETY: each call gets what its documentation asks for, and the texts
        // outlive the calls.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            shortcut.SetPath(&program)?;
            shortcut.SetDescription(&about)?;
            shortcut.cast::<IPersistFile>()?.Save(&link, true)
        }
    };
    std::thread::spawn(make)
        .join()
        .map_err(|_| "Windows didn't make the shortcut.".to_owned())?
        .map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_is_made_where_it_is_asked_for() {
        let folder = std::env::temp_dir().join(format!("kelp-shortcut-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let link = folder.join("Test.lnk");
        create(&link, &std::env::current_exe().unwrap(), "A test").unwrap();
        let bytes = std::fs::read(&link).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        // Every shortcut starts with the size of its header.
        assert_eq!(bytes[..4], [0x4C, 0, 0, 0]);
    }
}
