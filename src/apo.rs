//! Setting up Equalizer APO with one press. Windows only lets an administrator do it, so
//! Kelpline starts itself once more for this, and Windows asks the user first.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use kelp_sound::setup::{self, Installer};
use kelp_windows::{
    elevate::{self, Outcome},
    selector,
};

/// How Kelpline is asked to do it: the installer, and then the names of the outputs.
pub const SET_UP: &str = "--set-up-sound";
/// Kelpline's setup puts what other people made in here, beside the program.
const EXTRAS: &str = "extras";
/// How the second Kelpline ends if the outputs were left to the user.
const LEFT_TO_USER: i32 = 2;
/// How long the window for the outputs may take after the installer has ended.
const GRACE: Duration = Duration::from_secs(4);

/// What came of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    Ready,
    /// It is installed, but the user chose the outputs, or didn't.
    LeftToUser,
    Refused,
    Failed,
}

/// The installer that came with Kelpline, if there is one.
pub fn installer() -> Option<PathBuf> {
    if cfg!(feature = "screen-check") {
        return std::env::var_os("KELPLINE_CHECK_APO").map(PathBuf::from);
    }
    let own = std::env::current_exe().ok()?;
    setup::find(&[own.parent()?.join(EXTRAS)])
}

/// Sets it up for these outputs. This takes a while, and Windows asks the user in between.
pub fn set_up(installer: &Path, outputs: &[String]) -> Done {
    // Checks never change the sound of the PC they run on.
    if cfg!(feature = "screen-check") {
        std::thread::sleep(Duration::from_millis(1500));
        let folder = std::env::var_os("KELPLINE_CHECK_BOOST").map(PathBuf::from);
        return match folder.map(std::fs::create_dir_all) {
            Some(Ok(())) => Done::Ready,
            _ => Done::Refused,
        };
    }
    let Ok(own) = std::env::current_exe() else {
        return Done::Failed;
    };
    let mut arguments = vec![SET_UP.to_owned(), installer.display().to_string()];
    arguments.extend_from_slice(outputs);
    match elevate::run(&own, &arguments) {
        Outcome::Ended(0) => Done::Ready,
        Outcome::Ended(code) if code == LEFT_TO_USER as u32 => Done::LeftToUser,
        Outcome::Refused => Done::Refused,
        Outcome::Ended(_) | Outcome::Failed => Done::Failed,
    }
}

/// What the second Kelpline does. Returns how it should end.
pub fn run(mut arguments: impl Iterator<Item = String>) -> i32 {
    let Some(installer) = arguments.next().map(PathBuf::from) else {
        return 1;
    };
    let outputs: Vec<String> = arguments.collect();
    // Whatever the path was, only the real installer gets past here.
    let Ok(installer) = Installer::open(&installer) else {
        return 1;
    };
    let Ok(running) = installer.start() else {
        return 1;
    };
    let running = RefCell::new(running);
    let ended = RefCell::new(None);
    let ticked = selector::choose(&outputs, true, || {
        if !matches!(running.borrow_mut().try_wait(), Ok(None)) {
            let mut ended = ended.borrow_mut();
            return ended.get_or_insert_with(Instant::now).elapsed() < GRACE;
        }
        true
    });
    // If the window was left to the user, it goes on when they close it.
    let done = running.into_inner().wait();
    if !done.is_ok_and(|status| status.success()) || kelp_sound::Booster::find().is_none() {
        return 1;
    }
    match setup::restart_sound() && ticked {
        true => 0,
        false => LEFT_TO_USER,
    }
}
