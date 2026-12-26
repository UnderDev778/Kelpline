//! Giving memory back to Windows that isn't needed right now.

use std::time::Duration;

use windows::Win32::System::{
    Memory::{
        HEAP_INFORMATION_CLASS, HeapSetInformation, SETPROCESSWORKINGSETSIZEEX_FLAGS,
        SetProcessWorkingSetSizeEx,
    },
    ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
    SystemInformation::GetTickCount,
    Threading::GetCurrentProcess,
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
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of_val(&counters) as u32;
    // SAFETY: the structure is written with the size that is given with it.
    let known = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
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

#[cfg(test)]
mod tests {
    #[test]
    fn everything_is_still_there_after_a_rest() {
        let kept: Vec<u64> = (0..200_000).collect();
        drop(vec![7u8; 8 * 1024 * 1024]);
        super::rest();
        assert!(kept.iter().enumerate().all(|(i, v)| i as u64 == *v));
    }

    #[test]
    fn memory_in_use_is_told() {
        let before = super::in_use();
        let kept = vec![7u8; 32 * 1024 * 1024];
        assert!(super::in_use() > before + kept.len() / 2);
    }
}
