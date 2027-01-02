//! What Kelpline asks of Windows itself.

pub mod elevate;
pub mod memory;
pub mod official;
pub mod running;
pub mod selector;
pub mod shortcut;
pub mod tied;
pub mod volume;

use windows::Win32::{
    Foundation::CloseHandle,
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    },
};

struct Process {
    id: u32,
    parent: u32,
    /// The name of its file.
    name: String,
}

/// Every program that runs now.
fn processes() -> Vec<Process> {
    let mut found = Vec::new();
    // SAFETY: the structure has its size in it, and the list is closed again.
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return found;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..PROCESSENTRY32W::default()
        };
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        while more {
            let name = entry.szExeFile.iter().take_while(|c| **c != 0);
            found.push(Process {
                id: entry.th32ProcessID,
                parent: entry.th32ParentProcessID,
                name: String::from_utf16_lossy(&name.copied().collect::<Vec<_>>()),
            });
            more = Process32NextW(list, &mut entry).is_ok();
        }
        let _ = CloseHandle(list);
    }
    found
}

/// The country that is set in Windows, such as `RO`.
pub fn country() -> Option<String> {
    let set = windows_registry::CURRENT_USER.open(r"Control Panel\International\Geo");
    set.ok()?.get_string("Name").ok()
}
