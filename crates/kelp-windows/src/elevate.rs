//! Doing something for which Windows asks the user first.

use std::{ffi::OsStr, path::Path};

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_CANCELLED},
        System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
        UI::{
            Shell::{
                SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{HSTRING, w},
};

/// What came of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It ran, and ended with this.
    Ended(u32),
    /// The user said no to Windows.
    Refused,
    Failed,
}

/// Writes one argument so that the program gets it back as it was.
fn quoted(argument: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in argument.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out.push('"');
    out
}

/// Runs a program with an administrator's rights and waits for it. Windows asks the user
/// before it begins.
pub fn run<S: AsRef<OsStr>>(program: &Path, arguments: &[S]) -> Outcome {
    let line: Vec<String> = arguments
        .iter()
        .map(|a| quoted(&a.as_ref().to_string_lossy()))
        .collect();
    let (file, line) = (HSTRING::from(program), HSTRING::from(line.join(" ")));
    let mut about = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: windows::core::PCWSTR(file.as_ptr()),
        lpParameters: windows::core::PCWSTR(line.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..SHELLEXECUTEINFOW::default()
    };
    // SAFETY: the texts outlive the call, and the handle is only used here and closed.
    unsafe {
        if let Err(problem) = ShellExecuteExW(&mut about) {
            return match problem.code() == ERROR_CANCELLED.to_hresult() {
                true => Outcome::Refused,
                false => Outcome::Failed,
            };
        }
        if about.hProcess.is_invalid() {
            return Outcome::Failed;
        }
        WaitForSingleObject(about.hProcess, INFINITE);
        let mut code = 0;
        let read = GetExitCodeProcess(about.hProcess, &mut code);
        let _ = CloseHandle(about.hProcess);
        match read {
            Ok(()) => Outcome::Ended(code),
            Err(_) => Outcome::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_arrive_as_they_were() {
        assert_eq!(quoted("Speakers (USB)"), "\"Speakers (USB)\"");
        assert_eq!(quoted("C:\\a b\\"), "\"C:\\a b\\\\\"");
        assert_eq!(quoted("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(quoted("a\\\"b"), "\"a\\\\\\\"b\"");
    }
}
