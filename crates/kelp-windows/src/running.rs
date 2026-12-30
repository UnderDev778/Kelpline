//! Copies of a program that are running, for when its files are taken away.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, WPARAM},
        System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess},
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowThreadProcessId, IDYES, MB_DEFBUTTON1, MB_ICONQUESTION,
            MB_SETFOREGROUND, MB_YESNO, MessageBoxW, PostMessageW, WM_CLOSE,
        },
    },
    core::{BOOL, HSTRING},
};

use crate::{processes, volume::path_of};

/// The other programs whose file is one of `mine`.
fn others(mine: &impl Fn(&Path) -> bool) -> Vec<u32> {
    let own = std::process::id();
    let is_one = |id: &u32| path_of(*id).is_some_and(|path| mine(&PathBuf::from(path)));
    let all = processes().into_iter().map(|p| p.id);
    all.filter(|id| *id != own).filter(is_one).collect()
}

fn ask_to_close(ids: &[u32]) {
    extern "system" fn each(window: HWND, ids: LPARAM) -> BOOL {
        // SAFETY: `ids` is the list below, which outlives the call that brings it here.
        unsafe {
            let ids = &*(ids.0 as *const &[u32]);
            let mut owner = 0;
            GetWindowThreadProcessId(window, Some(&mut owner));
            if ids.contains(&owner) {
                let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        true.into()
    }
    // SAFETY: the list lives until this returns, and nothing keeps it.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw const ids as isize)) };
}

/// Closes every other program whose file is one of `mine`. They get a while to do it
/// themselves, because they put back what they changed, and are ended after that.
pub fn close(mine: impl Fn(&Path) -> bool, patience: Duration) {
    let end = Instant::now() + patience;
    ask_to_close(&others(&mine));
    while !others(&mine).is_empty() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(60));
    }
    for id in others(&mine) {
        // SAFETY: the handle is only used here and closed again.
        unsafe {
            if let Ok(process) = OpenProcess(PROCESS_TERMINATE, false, id) {
                let _ = TerminateProcess(process, 0);
                let _ = CloseHandle(process);
            }
        }
    }
}

/// Asks something in a plain box of Windows', for when there is no window yet.
pub fn ask(title: &str, question: &str) -> bool {
    let style = MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON1 | MB_SETFOREGROUND;
    // SAFETY: both texts outlive the call, and no window has to own the box.
    let answer =
        unsafe { MessageBoxW(None, &HSTRING::from(question), &HSTRING::from(title), style) };
    answer == IDYES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_programs_that_were_meant_are_closed() {
        let folder = std::env::temp_dir().join(format!("kelp-running-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let start = |name: &str| {
            let file = folder.join(name);
            std::fs::copy(system.join("ping.exe"), &file).unwrap();
            let mut waits = std::process::Command::new(&file);
            waits.args(["-n", "60", "127.0.0.1"]);
            waits.stdout(std::process::Stdio::null()).spawn().unwrap()
        };
        let (mut one, mut two) = (start("one.exe"), start("two.exe"));
        let mine = folder.join("one.exe");
        close(|path| path == mine, Duration::from_millis(200));
        let ended = one.wait().is_ok();
        let stays = two.try_wait().unwrap().is_none();
        two.kill().unwrap();
        two.wait().unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(ended && stays);
    }
}
