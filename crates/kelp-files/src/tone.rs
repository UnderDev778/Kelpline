//! The equaliser and the extra volume for music files. They are Kelpline's to play, so it
//! can shape their sound by itself, and nothing has to be installed for it.
//!
//! Each band has a filter of its own. Neighbours reach into each other, so what the
//! filters are set to is worked out from what should be heard at each band's pitch.
//! Afterwards the same part that Equalizer APO loads (kelp-loud) turns the sound up and
//! catches its peaks.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
    time::Duration,
};

use kelp_loud::dsp::{CHANNELS, Louder, from_db};
use rodio::{ChannelCount, SampleRate, Source, source::SeekError};

pub const BANDS: usize = 10;
/// The pitch of each band, in hertz. They are an octave apart.
const PITCHES: [f64; BANDS] = [
    31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
/// How narrow each filter is, which makes it an octave wide.
const Q: f64 = 1.41;
/// How much of what the highest band goes up everything goes down by. The peaks that
/// are left are caught. The same as in kelp-sound, so that both sound alike.
const ROOM: f32 = 1.0 / 4.0;
/// The extra volume at which no room is needed any more.
const MOST_DB: f32 = 12.04;
/// How long a change takes. The new filters first hear the music for a while, as they
/// begin with silence.
const WARM_MS: u32 = 40;
const FADE_MS: u32 = 25;

/// What should be done to the sound. The usual one does nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tone {
    /// How much louder it gets.
    pub decibels: f32,
    pub bands: [i8; BANDS],
}

impl Tone {
    fn changes_nothing(&self) -> bool {
        self.decibels.abs() < 0.05 && self.bands.iter().all(|gain| *gain == 0)
    }

    /// How much is made quieter first, in decibels.
    fn room(&self) -> f32 {
        let raised = self.bands.iter().copied().max().unwrap_or(0).max(0);
        f32::from(raised) * ROOM * (1.0 - self.decibels / MOST_DB).clamp(0.0, 1.0)
    }
}

/// The tone that is wanted. The window sets it, and the thread of the sound card looks at
/// it without ever having to wait.
#[derive(Default)]
pub struct Wish {
    decibels: AtomicU32,
    /// A byte for each of the first eight, and the other two.
    bands: [AtomicU64; 2],
    /// Goes up with each change.
    turn: AtomicU32,
}

impl Wish {
    pub fn set(&self, tone: Tone) {
        let bytes = tone.bands.map(|gain| gain as u8);
        let (mut first, mut rest) = ([0; 8], [0; 8]);
        first.copy_from_slice(&bytes[..8]);
        rest[..BANDS - 8].copy_from_slice(&bytes[8..]);
        self.decibels
            .store(tone.decibels.to_bits(), Ordering::Relaxed);
        self.bands[0].store(u64::from_le_bytes(first), Ordering::Relaxed);
        self.bands[1].store(u64::from_le_bytes(rest), Ordering::Relaxed);
        self.turn.fetch_add(1, Ordering::Release);
    }

    /// If it is read while it is set, the next look at `turn` brings the rest.
    pub fn get(&self) -> Tone {
        let first = self.bands[0].load(Ordering::Relaxed).to_le_bytes();
        let rest = self.bands[1].load(Ordering::Relaxed).to_le_bytes();
        Tone {
            decibels: f32::from_bits(self.decibels.load(Ordering::Relaxed)),
            bands: std::array::from_fn(|i| first.get(i).unwrap_or(&rest[i % 8]).cast_signed()),
        }
    }
}

/// A filter that raises or lowers one pitch and what is around it.
#[derive(Clone, Copy)]
struct Bell {
    b: [f64; 3],
    a: [f64; 2],
    z: [[f64; 2]; CHANNELS],
}

impl Bell {
    fn new(pitch: f64, gain_db: f64, rate: f64) -> Self {
        let w = std::f64::consts::TAU * pitch / rate;
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * Q);
        let up = 10f64.powf(gain_db / 40.0);
        let a0 = 1.0 + alpha / up;
        Self {
            b: [
                (1.0 + alpha * up) / a0,
                -2.0 * cos / a0,
                (1.0 - alpha * up) / a0,
            ],
            a: [-2.0 * cos / a0, (1.0 - alpha / up) / a0],
            z: [[0.0; 2]; CHANNELS],
        }
    }

    /// How much it raises this pitch, in decibels.
    fn at(&self, pitch: f64, rate: f64) -> f64 {
        let (sin, cos) = (std::f64::consts::TAU * pitch / rate).sin_cos();
        let (sin2, cos2) = (2.0 * sin * cos, 2.0 * cos * cos - 1.0);
        let power = |c0: f64, c1: f64, c2: f64| {
            (c0 + c1 * cos + c2 * cos2).powi(2) + (c1 * sin + c2 * sin2).powi(2)
        };
        let [b0, b1, b2] = self.b;
        10.0 * (power(b0, b1, b2) / power(1.0, self.a[0], self.a[1])).log10()
    }

    fn run(&mut self, channel: usize, x: f64) -> f64 {
        let z = &mut self.z[channel];
        let y = self.b[0] * x + z[0];
        z[0] = self.b[1] * x - self.a[0] * y + z[1];
        z[1] = self.b[2] * x - self.a[1] * y;
        // Numbers too small to hear are slow to count with.
        if z[0].abs() < 1e-20 {
            *z = [0.0; 2];
        }
        y
    }
}

/// The filters that together give each band what it should have.
fn bells(bands: [i8; BANDS], rate: f64) -> Vec<Bell> {
    // A pitch near half the rate can't be shaped, and there is hardly any music there.
    let heard = PITCHES.iter().filter(|pitch| **pitch < rate * 0.45).count();
    let pitches = &PITCHES[..heard];
    let wanted: Vec<f64> = bands[..heard].iter().map(|gain| f64::from(*gain)).collect();
    if wanted.iter().all(|gain| *gain == 0.0) {
        return Vec::new();
    }
    let build = |gains: &[f64]| -> Vec<Bell> {
        let each = pitches.iter().zip(gains);
        each.map(|(pitch, gain)| Bell::new(*pitch, *gain, rate))
            .collect()
    };
    let mut gains = wanted.clone();
    for _ in 0..12 {
        let now = build(&gains);
        for (i, pitch) in pitches.iter().enumerate() {
            let heard: f64 = now.iter().map(|bell| bell.at(*pitch, rate)).sum();
            gains[i] = (gains[i] + 0.7 * (wanted[i] - heard)).clamp(-24.0, 24.0);
        }
    }
    build(&gains)
}

/// Everything that is done to the sound for one tone.
struct Chain {
    level: f32,
    bells: Vec<Bell>,
    louder: Louder,
}

impl Chain {
    /// `None` leaves the sound exactly as it is.
    fn new(tone: Tone, rate: SampleRate) -> Option<Self> {
        if tone.changes_nothing() {
            return None;
        }
        let rate = rate.get() as f32;
        let mut louder = Louder::new(rate);
        louder.set_db(tone.decibels);
        Some(Self {
            level: from_db(-tone.room()),
            bells: bells(tone.bands, f64::from(rate)),
            louder,
        })
    }

    fn run(&mut self, frame: [f32; CHANNELS]) -> [f32; CHANNELS] {
        let shaped = std::array::from_fn(|channel| {
            let x = f64::from(frame[channel] * self.level);
            let through = |x, bell: &mut Bell| bell.run(channel, x);
            self.bells.iter_mut().fold(x, through) as f32
        });
        self.louder.run(shaped)
    }
}

fn run(chain: &mut Option<Chain>, frame: [f32; CHANNELS]) -> [f32; CHANNELS] {
    match chain {
        Some(chain) => chain.run(frame),
        None => frame,
    }
}

/// A sound with the wanted tone, also when that changes while it plays.
pub struct Shaped<S> {
    inner: S,
    wish: Arc<Wish>,
    /// The change that was last taken over.
    seen: u32,
    chain: Option<Chain>,
    /// What comes next, and how many moments it has been there for.
    next: Option<(Option<Chain>, u32)>,
    rate: SampleRate,
    /// What is left of the current moment of sound.
    rest: [Option<f32>; CHANNELS],
}

impl<S: Source> Shaped<S> {
    pub fn new(inner: S, wish: Arc<Wish>) -> Self {
        let rate = inner.sample_rate();
        let mut shaped = Self {
            inner,
            wish,
            seen: 0,
            chain: None,
            next: None,
            rate,
            rest: [None; CHANNELS],
        };
        shaped.begin();
        shaped
    }

    /// Starts with the filters empty, as at the start of a song or after a jump.
    fn begin(&mut self) {
        self.rate = self.inner.sample_rate();
        self.seen = self.wish.turn.load(Ordering::Acquire);
        self.chain = Chain::new(self.wish.get(), self.rate);
        self.next = None;
        self.rest = [None; CHANNELS];
    }

    fn shape(&mut self, frame: [f32; CHANNELS]) -> [f32; CHANNELS] {
        if self.inner.sample_rate() != self.rate {
            self.begin();
        }
        let turn = self.wish.turn.load(Ordering::Acquire);
        if self.next.is_none() && turn != self.seen {
            self.seen = turn;
            self.next = Some((Chain::new(self.wish.get(), self.rate), 0));
        }
        let out = run(&mut self.chain, frame);
        let Some((next, age)) = &mut self.next else {
            return out;
        };
        let new = run(next, frame);
        *age += 1;
        let moments = |ms: u32| ms * self.rate.get() / 1000;
        let faded = age.saturating_sub(moments(WARM_MS)) as f32 / moments(FADE_MS).max(1) as f32;
        if faded >= 1.0 {
            self.chain = self.next.take().and_then(|(next, _)| next);
            return new;
        }
        std::array::from_fn(|c| out[c] + (new[c] - out[c]) * faded)
    }
}

impl<S: Source> Iterator for Shaped<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if let Some(waiting) = self.rest.iter_mut().find_map(Option::take) {
            return Some(waiting);
        }
        let channels = usize::from(self.inner.channels().get());
        let first = self.inner.next()?;
        match channels {
            1 => Some(self.shape([first; CHANNELS])[0]),
            2 => {
                // A file can end in the middle of a moment.
                let second = self.inner.next().unwrap_or(first);
                let [left, right] = self.shape([first, second]);
                self.rest[1] = Some(right);
                Some(left)
            }
            // Sound for a whole room is rare, and stays as it is.
            _ => Some(first),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<S: Source> Source for Shaped<S> {
    fn current_span_len(&self) -> Option<usize> {
        let waiting = self.rest.iter().flatten().count();
        self.inner.current_span_len().map(|len| len + waiting)
    }

    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, to: Duration) -> Result<(), SeekError> {
        self.inner.try_seek(to)?;
        self.begin();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use rodio::buffer::SamplesBuffer;

    use super::*;

    const RATE: u32 = 48_000;

    fn tone_of(bands: [i8; BANDS]) -> Tone {
        Tone {
            decibels: 0.0,
            bands,
        }
    }

    /// Two seconds of one pitch, quiet enough that nothing has to be caught.
    fn hum(pitch: f64, channels: u16) -> SamplesBuffer {
        let samples: Vec<f32> = (0..RATE * 2)
            .flat_map(|i| {
                let x = (std::f64::consts::TAU * pitch * f64::from(i) / f64::from(RATE)).sin();
                std::iter::repeat_n((x * 0.05) as f32, usize::from(channels))
            })
            .collect();
        let count = ChannelCount::new(channels).unwrap();
        SamplesBuffer::new(count, SampleRate::new(RATE).unwrap(), samples)
    }

    fn level(samples: &[f32]) -> f64 {
        let sum: f64 = samples.iter().map(|v| f64::from(*v).powi(2)).sum();
        10.0 * (sum / samples.len() as f64).log10()
    }

    /// How much louder this pitch comes out, once the filters have settled.
    fn gained(pitch: f64, tone: Tone, channels: u16) -> f64 {
        let wish = Arc::new(Wish::default());
        wish.set(tone);
        let half = RATE as usize * usize::from(channels);
        let before: Vec<f32> = hum(pitch, channels).skip(half).collect();
        let after: Vec<f32> = Shaped::new(hum(pitch, channels), wish).skip(half).collect();
        assert_eq!(before.len(), after.len());
        level(&after) - level(&before)
    }

    #[test]
    fn a_wish_comes_back_as_it_was_set() {
        let wish = Wish::default();
        assert_eq!(wish.get(), Tone::default());
        let tone = Tone {
            decibels: 7.5,
            bands: [-12, 12, -1, 0, 1, 2, 3, -4, 11, -11],
        };
        wish.set(tone);
        assert_eq!(wish.get(), tone);
    }

    #[test]
    fn every_band_gets_what_its_slider_says() {
        for bands in [
            [6; BANDS],
            [10, 9, 4, -1, -2, 0, 2, 3, 3, 2],
            [-12, -12, -12, 0, 0, 12, 0, -6, 6, 0],
        ] {
            let bells = bells(bands, f64::from(RATE));
            for (pitch, wanted) in PITCHES.iter().zip(bands) {
                let heard: f64 = bells.iter().map(|b| b.at(*pitch, f64::from(RATE))).sum();
                assert!((heard - f64::from(wanted)).abs() < 0.3, "{pitch}: {heard}");
            }
        }
    }

    #[test]
    fn it_is_really_heard_in_mono_and_stereo() {
        let mut bands = [0; BANDS];
        bands[1] = -9;
        bands[5] = 6;
        let tone = tone_of(bands);
        let room = f64::from(tone.room());
        for channels in [1, 2] {
            for (pitch, wanted) in [(62.5, -9.0), (1000.0, 6.0), (8000.0, 0.0)] {
                let gained = gained(pitch, tone, channels) + room;
                assert!((gained - wanted).abs() < 0.5, "{pitch}: {gained}");
            }
        }
    }

    #[test]
    fn extra_volume_is_louder_and_never_past_the_top() {
        let tone = Tone {
            decibels: 6.0,
            bands: [0; BANDS],
        };
        assert!((gained(1000.0, tone, 2) - 6.0).abs() < 0.3);
        let wish = Arc::new(Wish::default());
        wish.set(Tone {
            decibels: 12.0,
            bands: [12; BANDS],
        });
        let loud = hum(100.0, 2).amplify(19.0);
        let most = Shaped::new(loud, wish).fold(0f32, |most, v| most.max(v.abs()));
        assert!(most > 0.5 && most < 1.0, "{most}");
    }

    #[test]
    fn without_a_wish_not_one_bit_is_changed() {
        let before: Vec<f32> = hum(440.0, 2).collect();
        let after: Vec<f32> = Shaped::new(hum(440.0, 2), Arc::default()).collect();
        assert_eq!(before, after);
    }

    #[test]
    fn changes_while_it_plays_are_taken_over_without_a_click() {
        let wish = Arc::new(Wish::default());
        let mut playing = Shaped::new(hum(1000.0, 2), wish.clone());
        let step = |samples: &[f32]| {
            let left: Vec<f32> = samples.iter().step_by(2).copied().collect();
            left.windows(2)
                .fold(0f32, |m, w| m.max((w[1] - w[0]).abs()))
        };
        let before: Vec<f32> = playing.by_ref().take(RATE as usize / 2).collect();
        wish.set(tone_of([0, 0, 0, 0, 0, 6, 0, 0, 0, 0]));
        let during: Vec<f32> = playing.by_ref().take(RATE as usize / 2).collect();
        let after: Vec<f32> = playing.collect();
        assert!((level(&after) - level(&before) - 4.5).abs() < 0.4);
        // A click would be a larger step than any in the louder sound.
        assert!(step(&during) <= step(&after) * 1.1);
    }

    #[test]
    fn a_jump_is_passed_on() {
        let wish = Arc::new(Wish::default());
        wish.set(tone_of([3; BANDS]));
        let mut playing = Shaped::new(hum(1000.0, 2), wish);
        playing.by_ref().take(1001).for_each(drop);
        playing.try_seek(Duration::from_millis(1500)).unwrap();
        assert_eq!(playing.count(), RATE as usize);
    }
}
