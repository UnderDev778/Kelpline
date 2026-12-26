//! Plays one file through the real sound card, for finding out whether it does.
//!
//! `play_file <file> <volume in percent> <seconds>`

use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, mpsc},
    time::Duration,
};

use kelp_files::{
    Library,
    player::{self, Ask},
};
use kelp_spotify::soloist::protocol::Event;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let file = PathBuf::from(&args[1]);
    let (volume, seconds) = (args[2].parse().unwrap(), args[3].parse().unwrap());
    let folder = file.parent().unwrap().to_owned();
    let library = Library::read(
        &[folder],
        &std::env::temp_dir().join("kelpline-play-file.json"),
    );
    let songs = library.songs().to_vec();
    let first = songs
        .iter()
        .position(|s| s.path == file)
        .expect("a music file");
    let (asks, inbox) = mpsc::channel();
    std::thread::spawn(move || {
        player::run(volume, false, inbox, &AtomicBool::new(false), |event| {
            match event {
                Event::PlaybackState(s) => println!(
                    "{:?} at {:?} ms",
                    s.status,
                    s.position.map(|p| p.position_ms)
                ),
                Event::Error { message } => println!("problem: {message}"),
                _ => {}
            }
            true
        });
    });
    asks.send(Ask::Play {
        songs,
        first,
        at_ms: 0,
        context: String::new(),
    })
    .unwrap();
    std::thread::sleep(Duration::from_secs(seconds));
}
