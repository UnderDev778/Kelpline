//! Says how loud Windows' mixer has what a program's helpers play, for checks.
//! `volume_of <process number> [new volume]`

use kelp_windows::volume::{Whose, read, set};

fn main() {
    let process = std::env::args().nth(1).and_then(|n| n.parse().ok());
    let new = std::env::args().nth(2).and_then(|n| n.parse().ok());
    if let (Some(process), Some(new)) = (process, new) {
        set(Whose::ChildOf(process), new);
    }
    let volume = process.and_then(|n| read(Whose::ChildOf(n)));
    println!("{}", volume.map_or(-1.0, |v| v.round()));
}
