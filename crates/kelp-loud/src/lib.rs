//! The part of Kelpline that Equalizer APO loads into Windows' sound service, to make
//! music louder than turning it up can. See dsp.rs for how.
//!
//! Equalizer APO loads parts in the old VST 2 form, which is a table of functions. Only
//! what it needs is here, written from how such parts are publicly known to look. The
//! one crate for this keeps its data in the table's `user` field, which Equalizer APO
//! uses for itself, and that crashes.

pub mod dsp;

use std::{
    ffi::{c_char, c_void},
    panic::{AssertUnwindSafe, catch_unwind},
    ptr, slice,
    sync::atomic::{AtomicU32, Ordering},
};

use dsp::{CHANNELS, Louder};

/// The setting goes from 0 to 1, and 1 is this much.
pub const MOST_DB: f32 = 24.0;

type Ask = extern "C" fn(*mut Table, i32, i32, isize, *mut c_void, f32) -> isize;
type Process = extern "C" fn(*mut Table, *const *const f32, *const *mut f32, i32);
type Host = extern "C" fn(*mut Table, i32, i32, isize, *mut c_void, f32) -> isize;

/// What the host sees. The order and sizes are fixed.
#[repr(C)]
pub struct Table {
    magic: i32,
    ask: Ask,
    process_adding: Process,
    set_parameter: extern "C" fn(*mut Table, i32, f32),
    get_parameter: extern "C" fn(*mut Table, i32) -> f32,
    programs: i32,
    parameters: i32,
    inputs: i32,
    outputs: i32,
    flags: i32,
    reserved: [isize; 2],
    delay: i32,
    old: [i32; 3],
    object: *mut c_void,
    /// The host's to write to.
    user: *mut c_void,
    id: i32,
    version: i32,
    process: Process,
    process_double: *mut c_void,
    future: [u8; 56],
}

/// Our own data comes after the table, where no host looks.
#[repr(C)]
struct Part {
    table: Table,
    /// The setting's bits, because it may change while sound is running.
    gain: AtomicU32,
    louder: Louder,
}

const MAGIC: i32 = i32::from_be_bytes(*b"VstP");
/// The kind of processing that replaces what was there.
const REPLACES: i32 = 1 << 4;

mod ask {
    pub const CLOSE: i32 = 1;
    pub const PARAMETER_LABEL: i32 = 6;
    pub const PARAMETER_TEXT: i32 = 7;
    pub const PARAMETER_NAME: i32 = 8;
    pub const SAMPLE_RATE: i32 = 10;
    pub const CATEGORY: i32 = 35;
    pub const EFFECT_NAME: i32 = 45;
    pub const VENDOR: i32 = 47;
    pub const PRODUCT: i32 = 48;
    pub const VENDOR_VERSION: i32 = 49;
    pub const VST_VERSION: i32 = 58;
}

/// Hosts give as few as 8 bytes, so every text here is shorter than that or fits the
/// larger space that names have.
unsafe fn write(to: *mut c_void, text: &str) -> isize {
    if to.is_null() {
        return 0;
    }
    let to = to.cast::<u8>();
    // SAFETY: the host gives enough room for these texts and the zero that ends them.
    unsafe {
        ptr::copy_nonoverlapping(text.as_ptr(), to, text.len());
        to.add(text.len()).write(0);
    }
    1
}

extern "C" fn ask(
    part: *mut Table,
    what: i32,
    _: i32,
    _: isize,
    to: *mut c_void,
    value: f32,
) -> isize {
    if part.is_null() {
        return 0;
    }
    // SAFETY: hosts pass the table that `VSTPluginMain` gave them, which starts a `Part`,
    // and don't process sound during these calls.
    unsafe {
        match what {
            ask::CLOSE => {
                drop(Box::from_raw(part.cast::<Part>()));
                1
            }
            ask::PARAMETER_NAME => write(to, "Gain"),
            ask::PARAMETER_LABEL => write(to, "dB"),
            ask::PARAMETER_TEXT => write(to, &format!("{:.1}", get_parameter(part, 0) * MOST_DB)),
            ask::SAMPLE_RATE => {
                let part = part.cast::<Part>();
                if let Ok(louder) = catch_unwind(|| Louder::new(value)) {
                    (*part).table.delay = louder.delay() as i32;
                    (*part).louder = louder;
                }
                0
            }
            ask::CATEGORY => 1,
            ask::EFFECT_NAME | ask::PRODUCT => write(to, "Kelpline Loud"),
            ask::VENDOR => write(to, "Kelpline"),
            ask::VENDOR_VERSION => 1,
            ask::VST_VERSION => 2400,
            _ => 0,
        }
    }
}

extern "C" fn set_parameter(part: *mut Table, _: i32, value: f32) {
    let value = if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if !part.is_null() {
        // SAFETY: as in `ask`. Only the setting is touched, and it is atomic.
        unsafe { &(*part.cast::<Part>()).gain }.store(value.to_bits(), Ordering::Relaxed);
    }
}

extern "C" fn get_parameter(part: *mut Table, _: i32) -> f32 {
    if part.is_null() {
        return 0.0;
    }
    // SAFETY: as in `set_parameter`.
    f32::from_bits(unsafe { &(*part.cast::<Part>()).gain }.load(Ordering::Relaxed))
}

extern "C" fn process(
    part: *mut Table,
    inputs: *const *const f32,
    outputs: *const *mut f32,
    samples: i32,
) {
    let Ok(samples) = usize::try_from(samples) else {
        return;
    };
    if part.is_null() || inputs.is_null() || outputs.is_null() {
        return;
    }
    // SAFETY: the host gives as many channels as the table asks for, each with room for
    // `samples`. Input and output may be the same memory, so both stay plain pointers.
    unsafe {
        let part = part.cast::<Part>();
        let from = slice::from_raw_parts(inputs, CHANNELS);
        let to = slice::from_raw_parts(outputs, CHANNELS);
        if from.iter().any(|c| c.is_null()) || to.iter().any(|c| c.is_null()) {
            return;
        }
        let gain = f32::from_bits((*part).gain.load(Ordering::Relaxed)) * MOST_DB;
        let louder = &mut (*part).louder;
        // Nothing in there should ever fail, but this is Windows' sound service.
        let _ = catch_unwind(AssertUnwindSafe(|| {
            louder.set_db(gain);
            for i in 0..samples {
                let out = louder.run([*from[0].add(i), *from[1].add(i)]);
                *to[0].add(i) = out[0];
                *to[1].add(i) = out[1];
            }
        }));
    }
}

/// Where hosts begin.
#[unsafe(no_mangle)]
pub extern "C" fn VSTPluginMain(_: Option<Host>) -> *mut Table {
    let louder = Louder::new(48_000.0);
    let part = Box::new(Part {
        table: Table {
            magic: MAGIC,
            ask,
            process_adding: process,
            set_parameter,
            get_parameter,
            programs: 0,
            parameters: 1,
            inputs: CHANNELS as i32,
            outputs: CHANNELS as i32,
            flags: REPLACES,
            reserved: [0; 2],
            delay: louder.delay() as i32,
            old: [0; 3],
            object: ptr::null_mut(),
            user: ptr::null_mut(),
            id: i32::from_be_bytes(*b"KlpL"),
            version: 1,
            process,
            process_double: ptr::null_mut(),
            future: [0; 56],
        },
        gain: AtomicU32::new(0f32.to_bits()),
        louder,
    });
    Box::into_raw(part).cast()
}

const _: () = {
    // As on every 64-bit host.
    assert!(size_of::<Table>() == 192);
    assert!(std::mem::offset_of!(Table, user) == 104);
    assert!(std::mem::offset_of!(Table, process) == 120);
    assert!(size_of::<c_char>() == 1);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_can_use_it_and_keep_a_note_of_its_own() {
        let part = VSTPluginMain(None);
        // SAFETY: this does what a host does, in the same order.
        unsafe {
            assert_eq!((*part).magic, MAGIC);
            (*part).user = 0x1234 as *mut c_void;
            let ask = (*part).ask;
            ask(part, ask::SAMPLE_RATE, 0, 0, ptr::null_mut(), 44_100.0);
            assert_eq!((*part).delay, 220);
            let mut name = [0xFFu8; 8];
            ask(
                part,
                ask::PARAMETER_NAME,
                0,
                0,
                name.as_mut_ptr().cast(),
                0.0,
            );
            assert_eq!(&name, b"Gain\0\xFF\xFF\xFF");
            ((*part).set_parameter)(part, 0, 0.25);
            assert_eq!(((*part).get_parameter)(part, 0), 0.25);

            let quiet = [0.01f32; 1000];
            let (mut left, mut right) = ([0f32; 1000], [0f32; 1000]);
            ((*part).process)(
                part,
                [quiet.as_ptr(), quiet.as_ptr()].as_ptr(),
                [left.as_mut_ptr(), right.as_mut_ptr()].as_ptr(),
                1000,
            );
            assert_eq!(left, right);
            // It is 5 ms late, and 6 dB louder.
            assert_eq!(left[100], 0.0);
            assert!((left[500] - 0.02).abs() < 0.002, "{}", left[500]);
            assert_eq!((*part).user, 0x1234 as *mut c_void);
            assert_eq!(ask(part, ask::CLOSE, 0, 0, ptr::null_mut(), 0.0), 1);
        }
    }
}
