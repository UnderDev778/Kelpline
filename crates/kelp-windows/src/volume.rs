//! The volume that Windows' mixer has for Spotify's app, or for a browser that Kelpline
//! started. Their own sliders can't be moved from outside.

use windows::{
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{
            IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
            MMDeviceEnumerator, eMultimedia, eRender,
        },
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
    },
    core::{Interface, PWSTR, Result},
};

/// Whose sound it is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    SpotifysApp,
    /// Every program that this one started. Browsers leave sound to a helper.
    ChildOf(u32),
}

pub fn read(whose: Whose) -> Option<f64> {
    let first = sessions(whose).ok()?.into_iter().next()?;
    // SAFETY: a plain question to an object that this holds on to.
    let volume = unsafe { first.GetMasterVolume() }.ok()?;
    Some(f64::from(volume) * 100.0)
}

pub fn set(whose: Whose, percent: u8) {
    for session in sessions(whose).unwrap_or_default() {
        // SAFETY: the volume is within 0 and 1, and no event context is needed.
        let _ = unsafe {
            session.SetMasterVolume(f32::from(percent.min(100)) / 100.0, std::ptr::null())
        };
    }
}

fn is_spotify(path: &str) -> bool {
    let name = path.rsplit('\\').next().unwrap_or(path).to_lowercase();
    #[cfg(feature = "screen-check")]
    if let Ok(stand_in) = std::env::var("KELPLINE_CHECK_APP") {
        return name == stand_in.to_lowercase();
    }
    name == "spotify.exe"
}

/// Everything that they play on the usual output.
fn sessions(whose: Whose) -> Result<Vec<ISimpleAudioVolume>> {
    let mut found = Vec::new();
    let is_theirs = |process: u32| match whose {
        Whose::SpotifysApp => path_of(process).is_some_and(|p| is_spotify(&p)),
        Whose::ChildOf(parent) => parent_of(process) == Some(parent),
    };
    // SAFETY: each call gets what its documentation asks for, and the objects are let
    // go of by themselves. Starting COM twice on a thread is allowed.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let output = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let manager: IAudioSessionManager2 = output.Activate(CLSCTX_ALL, None)?;
        let all = manager.GetSessionEnumerator()?;
        for i in 0..all.GetCount()? {
            let session: IAudioSessionControl2 = all.GetSession(i)?.cast()?;
            if session.GetProcessId().is_ok_and(is_theirs) {
                found.push(session.cast()?);
            }
        }
    }
    Ok(found)
}

/// The program that started this one, if both still run.
fn parent_of(process: u32) -> Option<u32> {
    // SAFETY: the structure has its size in it, and the list is closed again.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..PROCESSENTRY32W::default()
        };
        let mut parent = None;
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        while more && parent.is_none() {
            parent = (entry.th32ProcessID == process).then_some(entry.th32ParentProcessID);
            more = Process32NextW(list, &mut entry).is_ok();
        }
        let _ = CloseHandle(list);
        parent
    }
}

fn path_of(process: u32) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the length is that of the buffer, and the handle is closed again.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let read = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(handle);
        read.ok()?;
    }
    Some(String::from_utf16_lossy(&path[..length as usize]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_knows_who_started_it() {
        let mut command = std::process::Command::new("cmd");
        let child = command
            .args(["/c", "pause"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null());
        let mut child = child.spawn().unwrap();
        assert_eq!(parent_of(child.id()), Some(std::process::id()));
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn programs_are_known_by_their_file() {
        assert!(is_spotify(
            "C:\\Users\\a\\AppData\\Roaming\\Spotify\\Spotify.exe"
        ));
        assert!(!is_spotify("C:\\Spotify.exe\\other.exe"));
        let own = path_of(std::process::id()).unwrap();
        assert!(own.to_lowercase().ends_with(".exe"), "{own}");
    }
}
