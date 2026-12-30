//! Ticks outputs in Equalizer APO's own window, which has to be open already, and leaves
//! it to the user to press its button.

fn main() {
    let names: Vec<String> = std::env::args().skip(1).collect();
    let done = kelp_windows::selector::choose(&names, false, || false);
    println!("{}", if done { "ticked" } else { "not ticked" });
}
