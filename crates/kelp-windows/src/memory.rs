//! Giving memory back to Windows that isn't needed right now.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::{
    Memory::{
        HEAP_INFORMATION_CLASS, HeapSetInformation, SETPROCESSWORKINGSETSIZEEX_FLAGS,
        SetProcessWorkingSetSizeEx, VirtualUnlock,
    },
    ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
    SystemInformation::{GetTickCount, GlobalMemoryStatusEx, MEMORYSTATUSEX},
    Threading::{
        GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
    },
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

/// `HeapOptimizeResources`, which the bindings leave out, and what it takes.
const OPTIMIZE: HEAP_INFORMATION_CLASS = HEAP_INFORMATION_CLASS(3);

#[repr(C)]
struct Wish {
    version: u32,
    flags: u32,
}

/// How much memory is in use now, in bytes, with what is shared with other programs.
pub fn in_use() -> usize {
    // SAFETY: this only names the program itself.
    used(unsafe { GetCurrentProcess() })
}

fn used(process: HANDLE) -> usize {
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of_val(&counters) as u32;
    // SAFETY: the structure is written with the size that is given with it.
    let known = unsafe { K32GetProcessMemoryInfo(process, &mut counters, size) };
    if known.as_bool() {
        counters.WorkingSetSize
    } else {
        0
    }
}

/// How long nobody has touched the mouse or the keyboard.
pub fn untouched() -> Duration {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: the structure has its size in it. Both clocks start again together.
    let passed = unsafe {
        let known = GetLastInputInfo(&mut last).as_bool();
        known.then(|| GetTickCount().wrapping_sub(last.dwTime))
    };
    Duration::from_millis(passed.unwrap_or(0).into())
}

/// Lets go of what was kept for later use, and hands back what has been lying idle.
/// Whatever is needed again comes back by itself, in less time than a frame takes.
pub fn rest() {
    let wish = Wish {
        version: 1,
        flags: 0,
    };
    // SAFETY: the structure has the size that is given with it, no heap means all of
    // them, and the largest size asks Windows to take back what it can.
    unsafe {
        let _ = HeapSetInformation(
            None,
            OPTIMIZE,
            Some((&raw const wish).cast()),
            size_of_val(&wish),
        );
        let _ = SetProcessWorkingSetSizeEx(
            GetCurrentProcess(),
            usize::MAX,
            usize::MAX,
            SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
        );
    }
}

/// Hands back only this, such as a picture that the graphics card has a copy of by now. If
/// it is needed after all, it comes back by itself.
pub fn unload(bytes: &[u8]) {
    // SAFETY: the bytes belong to this program. Windows takes unlocked pages out of memory
    // for the time being and answers that they weren't locked, so the answer says nothing.
    let _ = unsafe { VirtualUnlock(bytes.as_ptr().cast(), bytes.len()) };
}

/// Whether the PC itself is short of memory. What is handed back then goes to the disk,
/// from where it comes back slowly.
fn is_scarce() -> bool {
    let mut state = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..MEMORYSTATUSEX::default()
    };
    // SAFETY: the structure has its size in it.
    let known = unsafe { GlobalMemoryStatusEx(&mut state) }.is_ok();
    known && state.dwMemoryLoad >= 90
}

/// The programs that Kelpline starts, such as Spotify's players. Most of what they take
/// is from starting up, and they never hand it back by themselves.
#[derive(Default)]
pub struct Family {
    known: HashMap<u32, Member>,
}

struct Member {
    seen: Instant,
    rested: Option<Instant>,
    /// What it needed after it had handed back the rest.
    least: usize,
    /// Whether `least` is still to be found out.
    fresh: bool,
}

/// A program is left alone while it starts.
const STARTING: Duration = Duration::from_secs(12);
const GROWN: usize = 5 << 20;
/// How long it is left alone in between, and while the user is in another window.
const PAUSE: Duration = Duration::from_secs(60);
const PAUSE_AWAY: Duration = Duration::from_secs(45);

impl Family {
    /// Hands back what has come together, now and then. `away` is when the user is in
    /// another window, where nobody would notice it.
    pub fn tidy(&mut self, away: bool) {
        // One of them plays music, which must not wait for the disk.
        if is_scarce() {
            return;
        }
        let members = family();
        self.known
            .retain(|id, _| members.iter().any(|(m, _)| m == id));
        for (id, name) in members {
            // A web view in sight draws all the time.
            if !away && name.eq_ignore_ascii_case("msedgewebview2.exe") {
                continue;
            }
            let Some(used) = in_use_by(id) else { continue };
            let member = self.known.entry(id).or_insert_with(|| Member {
                seen: Instant::now(),
                rested: None,
                least: 0,
                fresh: false,
            });
            if std::mem::take(&mut member.fresh) {
                member.least = used;
            }
            let pause = if away { PAUSE_AWAY } else { PAUSE };
            let due = member.rested.is_none_or(|last| last.elapsed() > pause);
            if due && member.seen.elapsed() > STARTING && used > member.least + GROWN {
                rest_of(id);
                (member.rested, member.fresh) = (Some(Instant::now()), true);
            }
        }
    }
}

/// Every program that this one started or took over, and those that they started in turn.
fn family() -> Vec<(u32, String)> {
    let all = crate::processes();
    let mut found = vec![(std::process::id(), String::new())];
    let taken = crate::tied::taken();
    let taken = all.iter().filter(|p| taken.contains(&p.id));
    found.extend(taken.map(|p| (p.id, p.name.clone())));
    let mut at = 0;
    while let Some((parent, _)) = found.get(at) {
        let children = all
            .iter()
            .filter(|p| p.parent == *parent && p.id != *parent);
        let children: Vec<_> = children.map(|p| (p.id, p.name.clone())).collect();
        for child in children {
            if !found.iter().any(|(id, _)| *id == child.0) {
                found.push(child);
            }
        }
        at += 1;
    }
    found.split_off(1)
}

fn opened<T>(process: u32, use_it: impl FnOnce(HANDLE) -> T) -> Option<T> {
    // SAFETY: the handle is closed after its only use.
    unsafe {
        let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA;
        let handle = OpenProcess(rights, false, process).ok()?;
        let result = use_it(handle);
        let _ = CloseHandle(handle);
        Some(result)
    }
}

fn in_use_by(process: u32) -> Option<usize> {
    opened(process, used)
}

fn rest_of(process: u32) {
    let whole = SETPROCESSWORKINGSETSIZEEX_FLAGS(0);
    // SAFETY: the largest size asks Windows to take back what it can.
    let rest = |h| unsafe { SetProcessWorkingSetSizeEx(h, usize::MAX, usize::MAX, whole) };
    let _ = opened(process, rest);
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, PoisonError};

    /// These look at the memory of the whole test program, so they take turns.
    static TURNS: Mutex<()> = Mutex::new(());

    #[test]
    fn everything_is_still_there_after_a_rest() {
        let _turn = TURNS.lock().unwrap_or_else(PoisonError::into_inner);
        let kept: Vec<u64> = (0..200_000).collect();
        drop(vec![7u8; 8 * 1024 * 1024]);
        super::rest();
        assert!(kept.iter().enumerate().all(|(i, v)| i as u64 == *v));
    }

    #[test]
    fn a_picture_can_be_unloaded_and_is_still_whole() {
        let _turn = TURNS.lock().unwrap_or_else(PoisonError::into_inner);
        let picture: Vec<u8> = (0..24 << 20).map(|i| (i % 251) as u8).collect();
        let before = super::in_use();
        super::unload(&picture);
        assert!(super::in_use() + (16 << 20) < before);
        assert!((picture.iter().enumerate()).all(|(i, b)| (i % 251) as u8 == *b));
        super::unload(&[]);
    }

    #[test]
    fn a_program_that_was_started_can_hand_back_memory() {
        let mut command = std::process::Command::new("cmd");
        let command = command
            .args(["/c", "pause"])
            .stdin(std::process::Stdio::piped());
        let mut child = command.stdout(std::process::Stdio::null()).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(super::family().iter().any(|(id, _)| *id == child.id()));
        let before = super::in_use_by(child.id()).unwrap();
        super::rest_of(child.id());
        assert!(super::in_use_by(child.id()).unwrap() < before);
        assert!(child.try_wait().unwrap().is_none());
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn memory_in_use_is_told() {
        let _turn = TURNS.lock().unwrap_or_else(PoisonError::into_inner);
        let before = super::in_use();
        let kept = vec![7u8; 32 * 1024 * 1024];
        assert!(super::in_use() > before + kept.len() / 2);
    }
}
