//! Puts the logo and the program's name into the .exe. GPUI takes the window's
//! icon from there as well.

fn main() {
    println!("cargo:rerun-if-changed=assets/kelpline.ico");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.replace('.', ",");
    let given = [
        format!("KELPLINE_NUMBERS={numbers},0"),
        format!("KELPLINE_VERSION=\"{version}\""),
    ];
    let done = embed_resource::compile("assets/kelpline.rc", given);
    done.manifest_required().expect("the icon can be built in");
}
