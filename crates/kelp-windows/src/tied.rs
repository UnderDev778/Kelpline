//! Programs that must not go on without Kelpline, such as Spotify's player. Windows ends
//! them together with Kelpline, however that ends: closed, crashed, or from the Task Manager.

use std::{
    path::Path,
    sync::{Mutex, OnceLock, PoisonError},
};

use windows::Win32::{
    Foundation::{CloseHandle, FILETIME, HANDLE},
    System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        },
        Threading::{
            GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
            PROCESS_TERMINATE,
        },
    },
};

use crate::{processes, volume::path_of};

/// Holds programs together. Once it goes, they all do.
struct Bond(HANDLE);

// SAFETY: a handle is only a number, and Windows lets every thread use it.
unsafe impl Send for Bond {}
// SAFETY: as above.
unsafe impl Sync for Bond {}

impl Drop for Bond {
    fn drop(&mut self) {
        // SAFETY: it was opened by `new` and is used no more.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Bond {
    fn new() -> Option<Self> {
        let mut rule = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        rule.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the rule is as long as is said, and is only read. The handle is closed with
        // the bond, also if this fails halfway.
        unsafe {
            let bond = Self(CreateJobObjectW(None, None).ok()?);
            SetInformationJobObject(
                bond.0,
                JobObjectExtendedLimitInformation,
                (&raw const rule).cast(),
                size_of_val(&rule) as u32,
            )
            .ok()?;
            Some(bond)
        }
    }

    fn add(&self, program: u32) -> bool {
        // SAFETY: the handle is only used here and closed again.
        unsafe {
            let rights = PROCESS_SET_QUOTA | PROCESS_TERMINATE;
            let Ok(handle) = OpenProcess(rights, false, program) else {
                return false;
            };
            let added = AssignProcessToJobObject(self.0, handle).is_ok();
            let _ = CloseHandle(handle);
            added
        }
    }
}

/// Nobody closes it. Windows does, when Kelpline ends.
static BOND: OnceLock<Option<Bond>> = OnceLock::new();
/// Those that somebody else had started.
static TAKEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// From now on this program ends together with Kelpline.
pub fn tie(program: u32) -> bool {
    let bond = BOND.get_or_init(Bond::new);
    bond.as_ref().is_some_and(|bond| bond.add(program))
}

/// Takes over what an earlier Kelpline has left behind: copies of this program whose
/// starter is gone. One that belongs to another open Kelpline stays its own.
pub fn take_over(exe: &Path) {
    for program in left_over(exe) {
        if tie(program) {
            TAKEN
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(program);
        }
    }
}

pub(crate) fn taken() -> Vec<u32> {
    TAKEN.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn left_over(exe: &Path) -> Vec<u32> {
    let all = processes();
    let is_it = |id: u32| path_of(id).is_some_and(|path| Path::new(&path) == exe);
    let has_starter = |id: u32, starter: u32| {
        let there = all.iter().any(|p| p.id == starter);
        // Windows gives numbers out again, so a younger one only has the same number.
        there && started(starter) <= started(id)
    };
    all.iter()
        .filter(|p| !has_starter(p.id, p.parent) && is_it(p.id))
        .map(|p| p.id)
        .collect()
}

/// When a program was started, in Windows' own count. 0 if that isn't told.
fn started(program: u32) -> u64 {
    let [mut begun, mut ended, mut inside, mut own] = [FILETIME::default(); 4];
    // SAFETY: all four can be written to, and the handle is closed again.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, program) else {
            return 0;
        };
        let known = GetProcessTimes(handle, &mut begun, &mut ended, &mut inside, &mut own);
        let _ = CloseHandle(handle);
        if known.is_err() {
            return 0;
        }
    }
    u64::from(begun.dwHighDateTime) << 32 | u64::from(begun.dwLowDateTime)
}

#[cfg(test)]
mod tests {
    use std::{
        path::PathBuf,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    use super::*;

    /// A program that does nothing for half a minute, under a name of its own.
    fn sleeper(name: &str) -> (PathBuf, PathBuf) {
        let folder = std::env::temp_dir().join(format!("kelp-tied-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let exe = folder.join("sleeper.exe");
        std::fs::copy(system.join("PING.EXE"), &exe).unwrap();
        (folder, exe)
    }

    fn soon(what: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if what() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        false
    }

    #[test]
    fn what_is_tied_ends_with_the_bond() {
        let (folder, exe) = sleeper("ends");
        let mut child = Command::new(&exe)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let bond = Bond::new().unwrap();
        assert!(bond.add(child.id()));
        assert!(child.try_wait().unwrap().is_none(), "it still runs");
        drop(bond);
        let begun = Instant::now();
        child.wait().unwrap();
        assert!(begun.elapsed() < Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn only_what_nobody_has_any_more_is_left_over() {
        let (folder, exe) = sleeper("left");
        let mut own = Command::new(&exe)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        assert!(soon(|| path_of(own.id()).is_some()));
        assert_eq!(left_over(&exe), [0u32; 0], "its starter is this test");
        // This one's starter is gone as soon as it has started it.
        let line = format!("start /b \"\" \"{}\" -n 30 127.0.0.1 >nul", exe.display());
        use std::os::windows::process::CommandExt;
        let done = Command::new("cmd").raw_arg("/c ").raw_arg(line).status();
        assert!(done.unwrap().success());
        assert!(soon(|| left_over(&exe).len() == 1));
        let found = left_over(&exe);
        assert_ne!(found, [own.id()]);
        let bond = Bond::new().unwrap();
        assert!(bond.add(found[0]));
        drop(bond);
        assert!(soon(|| left_over(&exe).is_empty()));
        own.kill().unwrap();
        own.wait().unwrap();
        let _ = std::fs::remove_dir_all(folder);
    }
}
