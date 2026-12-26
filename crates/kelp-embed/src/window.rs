//! The plain windows inside Kelpline's own that hold the web views, and the message loop.

use std::{num::NonZeroIsize, sync::Once};

use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
        UI::Input::KeyboardAndMouse::{GetFocus, SetFocus},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
            HWND_TOP, IsChild, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, RegisterClassW,
            SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SetTimer, SetWindowPos, ShowWindow,
            TranslateMessage, WM_APP, WM_TIMER, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN,
            WS_CLIPSIBLINGS, WS_EX_NOPARENTNOTIFY,
        },
    },
    core::{PCWSTR, w},
};

/// A place in the window, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Message,
    /// Comes regularly, for what has to be looked at.
    Tick,
    Quit,
}

const NAME: PCWSTR = w!("KelplineWebView");
const TICK_MS: u32 = 400;

/// Gives this thread a line for messages, and its number for `wake`.
pub fn begin() -> u32 {
    let mut message = MSG::default();
    // SAFETY: looking for a message makes Windows set up the line. The timer belongs to
    // the thread and ends with it.
    unsafe {
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        SetTimer(None, 0, TICK_MS, None);
        GetCurrentThreadId()
    }
}

/// Makes `wait` return on that thread.
pub fn wake(thread: u32) {
    if thread != 0 {
        // SAFETY: only numbers are passed. A thread that is gone just refuses it.
        let _ = unsafe { PostThreadMessageW(thread, WM_APP, WPARAM(0), LPARAM(0)) };
    }
}

/// Gives the keyboard back to Kelpline's window if something inside it has it.
pub fn take_focus(parent: isize) {
    let parent = HWND(parent as *mut _);
    // SAFETY: only asks about windows and moves the keyboard between them. Windows joins
    // the input of a window and of those inside it, so this works from their thread.
    unsafe {
        let now = GetFocus();
        if !now.is_invalid() && now != parent && IsChild(parent, now).as_bool() {
            let _ = SetFocus(Some(parent));
        }
    }
}

/// Waits for the next message and lets the windows here deal with it.
pub fn wait() -> Turn {
    let mut message = MSG::default();
    // SAFETY: the usual loop of every Windows program.
    unsafe {
        if GetMessageW(&mut message, None, 0, 0).0 <= 0 {
            return Turn::Quit;
        }
        let tick = message.message == WM_TIMER && message.hwnd.is_invalid();
        let _ = TranslateMessage(&message);
        DispatchMessageW(&message);
        if tick { Turn::Tick } else { Turn::Message }
    }
}

extern "system" fn plain(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: passes on what Windows gave.
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// A window inside Kelpline's, hidden until it is put somewhere.
pub struct Host(HWND);

impl Host {
    pub fn new(parent: isize) -> Result<Self, String> {
        static CLASS: Once = Once::new();
        // SAFETY: the class lives as long as the program, and the parent is Kelpline's
        // window. If that is gone already, this only fails.
        unsafe {
            let program: HINSTANCE = GetModuleHandleW(None).map_err(|e| e.message())?.into();
            CLASS.call_once(|| {
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(plain),
                    hInstance: program,
                    lpszClassName: NAME,
                    ..WNDCLASSW::default()
                });
            });
            let window = CreateWindowExW(
                // Telling Kelpline's thread about this could wait for it forever.
                WS_EX_NOPARENTNOTIFY,
                NAME,
                w!(""),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                0,
                320,
                352,
                Some(HWND(parent as *mut _)),
                None,
                Some(program),
                None,
            );
            window.map(Self).map_err(|e| e.message())
        }
    }

    pub fn put(&self, place: Option<Place>) {
        // SAFETY: the window is held by this.
        unsafe {
            let Some(p) = place else {
                let _ = ShowWindow(self.0, SW_HIDE);
                return;
            };
            let _ = SetWindowPos(
                self.0,
                Some(HWND_TOP),
                p.x,
                p.y,
                p.width,
                p.height,
                SWP_NOACTIVATE,
            );
            let _ = ShowWindow(self.0, SW_SHOWNA);
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: made by this, on this thread. It may be gone with its parent already.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

impl HasWindowHandle for Host {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let window = NonZeroIsize::new(self.0.0 as isize).ok_or(HandleError::Unavailable)?;
        let raw = RawWindowHandle::Win32(Win32WindowHandle::new(window));
        // SAFETY: the window lives as long as this.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}
