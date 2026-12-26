//! Prints what Spotify's own app tells Windows, and presses nothing. For finding out
//! how the real app behaves.
//!
//! `watch_app <seconds> <cover.png>`

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use kelp_spotify::soloist::protocol::Event;
use kelp_windows::official::{self, Heard};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seconds = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(30);
    let start = Instant::now();
    println!("installed: {}", official::is_installed());
    let cancel = Arc::new(AtomicBool::new(false));
    std::thread::spawn({
        let cancel = cancel.clone();
        move || {
            std::thread::sleep(Duration::from_secs(seconds));
            cancel.store(true, Ordering::Relaxed);
        }
    });
    // Kept, because a closed line ends the watching.
    let (_commands, inbox) = mpsc::channel();
    let ended = official::run(inbox, &cancel, |heard| {
        let at = start.elapsed().as_secs_f32();
        match heard {
            Heard::Cover(song, bytes) => {
                println!("{at:5.1}  cover of {song}: {} bytes", bytes.len());
                if let Some(file) = args.get(2) {
                    let _ = std::fs::write(file, bytes);
                }
            }
            Heard::Event(Event::PlaybackState(s)) => {
                let name = s.item.as_ref().and_then(|i| i.name()).unwrap_or("nothing");
                let can: Vec<_> = s.available_actions.keys().map(String::as_str).collect();
                println!(
                    "{at:5.1}  {:?} \"{name}\", at {:?} of {:?}, volume {:?}, can {}",
                    s.status,
                    s.position.map(|p| p.position_ms as u64),
                    s.item
                        .as_ref()
                        .and_then(|i| i.duration_ms())
                        .map(|d| d as u64),
                    s.volume.map(|v| v as u64),
                    can.join(" ")
                );
            }
            Heard::Event(event) => println!("{at:5.1}  {event:?}"),
        }
        true
    });
    println!("ended: {ended:?}");
}
