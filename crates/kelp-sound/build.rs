//! Builds the part that Equalizer APO loads (crates/kelp-loud), so that it can be put
//! inside the app. Cargo can't use one package's library file in another by itself.

use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    let here = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let part = here.join("../kelp-loud");
    println!("cargo:rerun-if-changed={}", part.join("src").display());
    println!(
        "cargo:rerun-if-changed={}",
        part.join("Cargo.toml").display()
    );
    println!("cargo:rerun-if-changed=build.rs");

    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let target = env::var("TARGET").unwrap();
    // A folder of its own, because the usual one is locked while this runs.
    let folder = out.join("loud");
    let done = Command::new(env::var("CARGO").unwrap())
        .args(["build", "--release", "--package", "kelp-loud", "--lib"])
        .args(["--target", &target, "--target-dir"])
        .arg(&folder)
        .current_dir(&part)
        .status()
        .expect("cargo can be started");
    assert!(done.success(), "kelp-loud could not be built");

    let built = folder.join(&target).join("release").join("kelp_loud.dll");
    let bytes = fs::read(&built).expect("kelp-loud was built");
    // Windows' sound service keeps the file open, so each version has its own name.
    let mark = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |mark, byte| {
        (mark ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    fs::write(out.join("kelp_loud.dll"), bytes).unwrap();
    println!("cargo:rustc-env=KELP_LOUD_MARK={:08x}", mark as u32);
}
