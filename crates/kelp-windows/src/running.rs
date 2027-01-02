//! Copies of a program that are running, for when its files are taken away.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, WPARAM},
        System::Threading::{
            OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess,
            WaitForSingleObject,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowThreadProcessId, IDYES, MB_DEFBUTTON1, MB_ICONINFORMATION,
            MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND, MB_YESNO, MessageBoxW, PostMessageW,
            WM_CLOSE,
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

/// Waits until this program has ended, but no longer than that.
pub fn wait_for(id: u32, patience: Duration) {
    // SAFETY: the handle is only used here and closed again. One that is gone already has none.
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, id) {
            WaitForSingleObject(process, patience.as_millis() as u32);
            let _ = CloseHandle(process);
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

/// Says something in a plain box of Windows'.
pub fn tell(title: &str, text: &str) {
    let style = MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND;
    // SAFETY: both texts outlive the call, and no window has to own the box.
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), style) };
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

    #[test]
    fn waiting_ends_with_the_program_or_with_patience() {
        let ping = |times: &str| {
            let mut waits = std::process::Command::new("ping.exe");
            waits.args(["-n", times, "127.0.0.1"]);
            waits.stdout(std::process::Stdio::null()).spawn().unwrap()
        };
        let begun = Instant::now();
        let mut short = ping("2");
        wait_for(short.id(), Duration::from_secs(20));
        assert!(short.try_wait().unwrap().is_some() && begun.elapsed() < Duration::from_secs(15));
        let mut long = ping("60");
        wait_for(long.id(), Duration::from_millis(100));
        assert!(long.try_wait().unwrap().is_none());
        long.kill().unwrap();
        long.wait().unwrap();
        // One that ended long ago is no reason to wait.
        wait_for(long.id(), Duration::from_secs(20));
        assert!(begun.elapsed() < Duration::from_secs(20));
    }
}
