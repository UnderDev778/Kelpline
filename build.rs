//! Puts the logo and the program's name into the .exe. GPUI takes the window's
//! icon from there as well.

fn main() {
    println!("cargo:rerun-if-changed=assets/kelpline.ico");
    let done = embed_resource::compile("assets/kelpline.rc", embed_resource::NONE);
    done.manifest_required().expect("the icon can be built in");
}
