//! The window in which Equalizer APO asks for the outputs it should work on. Its installer
//! opens it even when it is told to ask nothing. Kelpline knows which output is used, so
//! it ticks that one, the way a screen reader would. If anything there is not as
//! expected, the window is left as it is for the user.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::Gdi::ScreenToClient,
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            Variant::VARIANT,
        },
        UI::{
            Accessibility::{
                CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
                IUIAutomationTogglePattern, ToggleState_On, TreeScope_Descendants,
                UIA_ButtonControlTypeId, UIA_CONTROLTYPE_ID, UIA_ControlTypePropertyId,
                UIA_InvokePatternId, UIA_TogglePatternId, UIA_TreeItemControlTypeId,
            },
            WindowsAndMessaging::{
                EnumWindows, GetWindowThreadProcessId, IsWindow, IsWindowVisible, PostMessageW,
                SW_MAXIMIZE, ShowWindow, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
            },
        },
    },
    core::BOOL,
};

use crate::volume::path_of;

const PROGRAM: &str = "DeviceSelector.exe";
/// How far into an output's line its box is, in the window's pixels. The later ones are
/// for larger screens.
const BOX_AT: [i32; 4] = [6, 9, 13, 18];
/// Name, adapter and state.
const COLUMNS: usize = 3;

/// The first window that can be seen of a program with this file.
fn window_of(program: impl Fn(&Path) -> bool) -> Option<HWND> {
    extern "system" fn each(window: HWND, seen: LPARAM) -> BOOL {
        // SAFETY: `seen` is the list below, which outlives the call that brings it here.
        unsafe {
            if IsWindowVisible(window).as_bool() {
                (*(seen.0 as *mut Vec<HWND>)).push(window);
            }
        }
        true.into()
    }
    let mut seen: Vec<HWND> = Vec::new();
    // SAFETY: the list lives until this returns, and nothing keeps it.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut seen as isize)) };
    seen.into_iter().find(|window| {
        let mut owner = 0;
        // SAFETY: a plain question about a window, which may be gone by now.
        unsafe { GetWindowThreadProcessId(*window, Some(&mut owner)) };
        path_of(owner).is_some_and(|path| program(&PathBuf::from(path)))
    })
}

fn is_it(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(PROGRAM))
}

struct Reader {
    window: HWND,
    automation: IUIAutomation,
    root: IUIAutomationElement,
}

impl Reader {
    fn new(window: HWND) -> windows::core::Result<Self> {
        // SAFETY: this thread is only used for this, so how it talks to Windows is ours to
        // say.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let root = automation.ElementFromHandle(window)?;
            Ok(Self {
                window,
                automation,
                root,
            })
        }
    }

    fn all(&self, kind: UIA_CONTROLTYPE_ID) -> windows::core::Result<Vec<IUIAutomationElement>> {
        // SAFETY: plain questions to objects that are held here.
        unsafe {
            let of_kind = self
                .automation
                .CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(kind.0))?;
            let found = self.root.FindAll(TreeScope_Descendants, &of_kind)?;
            (0..found.Length()?).map(|i| found.GetElement(i)).collect()
        }
    }

    /// The outputs, each with the name that Windows shows for it. What records sound comes
    /// after them, under a heading of its own, and is left out.
    fn outputs(&self) -> windows::core::Result<Vec<(String, IUIAutomationElement)>> {
        let cells = self.all(UIA_TreeItemControlTypeId)?;
        let mut found = Vec::new();
        let mut headings = 0;
        for line in cells.as_chunks::<COLUMNS>().0 {
            if switch_of(&line[0]).is_none() {
                headings += 1;
                if headings > 1 {
                    break;
                }
                continue;
            }
            // SAFETY: plain questions to objects that are held here.
            let (name, adapter) = unsafe { (line[0].CurrentName()?, line[1].CurrentName()?) };
            found.push((format!("{name} ({adapter})"), line[0].clone()));
        }
        Ok(found)
    }

    fn tick(&self, output: &IUIAutomationElement) -> bool {
        for into in BOX_AT {
            if is_on(output) {
                return true;
            }
            // SAFETY: plain questions, and messages with numbers in them.
            unsafe {
                let Ok(RECT {
                    left, top, bottom, ..
                }) = output.CurrentBoundingRectangle()
                else {
                    return false;
                };
                let mut at = POINT {
                    x: left + into,
                    y: (top + bottom) / 2,
                };
                let _ = ScreenToClient(self.window, &mut at);
                let at = LPARAM(((at.y as isize) << 16) | (at.x as isize & 0xffff));
                for (message, held) in [(WM_MOUSEMOVE, 0), (WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)] {
                    let _ = PostMessageW(Some(self.window), message, WPARAM(held), at);
                }
            }
            let end = Instant::now() + Duration::from_millis(600);
            while !is_on(output) && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(40));
            }
        }
        is_on(output)
    }

    /// Presses OK. If everything was as wanted already, there is only a button to close it.
    fn finish(&self) -> bool {
        let Ok(buttons) = self.all(UIA_ButtonControlTypeId) else {
            return false;
        };
        // SAFETY: plain questions to objects that are held here.
        let is_ok = |button: &&IUIAutomationElement| unsafe {
            button.CurrentName().is_ok_and(|name| name == "OK")
        };
        let only = (buttons.len() == 1).then(|| &buttons[0]);
        let Some(button) = buttons.iter().find(is_ok).or(only) else {
            return false;
        };
        // SAFETY: as above.
        unsafe {
            button
                .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                .and_then(|press| press.Invoke())
                .is_ok()
        }
    }
}

fn switch_of(line: &IUIAutomationElement) -> Option<IUIAutomationTogglePattern> {
    // SAFETY: a plain question to an object that is held here.
    unsafe { line.GetCurrentPatternAs(UIA_TogglePatternId).ok() }
}

fn is_on(line: &IUIAutomationElement) -> bool {
    // SAFETY: a plain question to an object that is held here.
    let state = switch_of(line).and_then(|switch| unsafe { switch.CurrentToggleState().ok() });
    state == Some(ToggleState_On)
}

/// Waits for the window and ticks the outputs with these names. `confirm` also presses its
/// button. `goes_on` is asked while there is no window, and ends the waiting. Returns
/// whether all of it is done; if not, the window stays open for the user.
pub fn choose(wanted: &[String], confirm: bool, goes_on: impl Fn() -> bool) -> bool {
    let window = loop {
        if let Some(window) = window_of(is_it) {
            break window;
        }
        if !goes_on() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(150));
    };
    // Its list is filled a moment after it appears.
    let end = Instant::now() + Duration::from_secs(8);
    let (reader, chosen) = loop {
        std::thread::sleep(Duration::from_millis(400));
        let reader = Reader::new(window);
        let chosen: Vec<IUIAutomationElement> = reader
            .as_ref()
            .ok()
            .and_then(|reader| reader.outputs().ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|(name, _)| wanted.contains(name))
            .map(|(_, output)| output)
            .collect();
        match reader {
            Ok(reader) if !chosen.is_empty() => break (reader, chosen),
            _ if Instant::now() > end => return false,
            _ => {}
        }
    };
    if !chosen.iter().all(|output| reader.tick(output)) {
        // A line further down can only be pressed when there is room for it.
        // SAFETY: the window belongs to another program, which decides for itself.
        let _ = unsafe { ShowWindow(window, SW_MAXIMIZE) };
        std::thread::sleep(Duration::from_millis(500));
        if !chosen.iter().all(|output| reader.tick(output)) {
            return false;
        }
    }
    if !confirm {
        return true;
    }
    if !reader.finish() {
        return false;
    }
    let end = Instant::now() + Duration::from_secs(30);
    // SAFETY: a plain question about a window, which may be gone by now.
    while unsafe { IsWindow(Some(window)).as_bool() } {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}
