//! Louder music at the same highest level. Simply turning up stops working once the
//! peaks reach the most a sound card takes. Here the parts between the peaks are
//! raised, and the peaks are caught just below the top.
//!
//! 1. Everything is turned up by the wanted amount.
//! 2. Bass and the rest are evened out on their own, so that a kick drum doesn't
//!    push the voices down with it.
//! 3. A limiter that sees 5 ms ahead turns down for each peak before it arrives,
//!    smoothly enough not to be heard as crackling.
//!
//! Nothing here allocates after `new`, because it runs where sound must never wait.

use std::collections::VecDeque;

/// Just below full, for what happens when the sound card rebuilds the wave.
const CEILING: f32 = 0.966;
const AHEAD_MS: f32 = 5.0;
const SPLIT_HZ: f64 = 150.0;
/// The level above which the bands are evened out, once there is enough extra volume.
const EVEN_FROM_DB: f32 = -6.0;
pub const CHANNELS: usize = 2;

pub fn from_db(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// How much of the way to a new value is covered in one sample.
fn step(ms: f32, rate: f32) -> f32 {
    1.0 - (-1.0 / (ms * 0.001 * rate)).exp()
}

/// A second-order filter. Bass needs the precision of 64 bits.
#[derive(Clone, Copy, Default)]
struct Filter {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Filter {
    fn new(high: bool, rate: f32) -> Self {
        let w = std::f64::consts::TAU * SPLIT_HZ / f64::from(rate);
        let (sin, cos) = w.sin_cos();
        let alpha = sin * std::f64::consts::FRAC_1_SQRT_2;
        let a0 = 1.0 + alpha;
        let b = match high {
            true => [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0],
            false => [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
        };
        Self {
            b: b.map(|v| v / a0),
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            z: [0.0; 2],
        }
    }

    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        // Numbers too small to hear are slow to count with.
        if self.z[0].abs() < 1e-20 {
            self.z = [0.0; 2];
        }
        y
    }
}

/// Turns a band down as it gets loud, by a part of what it is over.
struct Evener {
    over: f32,
    ratio: f32,
    attack: f32,
    release: f32,
    level: f32,
}

impl Evener {
    fn new(over_db: f32, ratio: f32, attack_ms: f32, release_ms: f32, rate: f32) -> Self {
        Self {
            over: from_db(over_db),
            ratio,
            attack: step(attack_ms, rate),
            release: step(release_ms, rate),
            level: 0.0,
        }
    }

    /// Evens out from this level on.
    fn start_at(&mut self, over_db: f32) {
        self.over = from_db(over_db);
    }

    fn gain(&mut self, peak: f32) -> f32 {
        let speed = if peak > self.level {
            self.attack
        } else {
            self.release
        };
        self.level += (peak - self.level) * speed;
        match self.level > self.over {
            true => (self.over / self.level).powf(1.0 - 1.0 / self.ratio),
            false => 1.0,
        }
    }
}

/// The least of the last `size` values, without looking through them each time.
struct Least {
    size: usize,
    at: usize,
    line: VecDeque<(usize, f32)>,
}

impl Least {
    fn new(size: usize) -> Self {
        Self {
            size,
            at: 0,
            line: VecDeque::with_capacity(size + 1),
        }
    }

    fn push(&mut self, value: f32) -> f32 {
        while self.line.back().is_some_and(|(_, v)| *v >= value) {
            self.line.pop_back();
        }
        self.line.push_back((self.at, value));
        if self
            .line
            .front()
            .is_some_and(|(at, _)| self.at.wrapping_sub(*at) >= self.size)
        {
            self.line.pop_front();
        }
        self.at = self.at.wrapping_add(1);
        self.line.front().map_or(value, |(_, v)| *v)
    }
}

pub struct Louder {
    gain: f32,
    wanted: f32,
    /// Nothing was played yet, so there is nothing to glide from.
    fresh: bool,
    glide: f32,
    split: [[Filter; 4]; CHANNELS],
    bass: Evener,
    rest: Evener,
    ahead: usize,
    held: [Vec<f32>; CHANNELS],
    turns: Vec<f32>,
    place: usize,
    sum: f64,
    least: Least,
    /// How far the limiter has let go again.
    free: f32,
    release: f32,
}

impl Louder {
    pub fn new(rate: f32) -> Self {
        let rate = if rate.is_finite() {
            rate.clamp(8_000.0, 768_000.0)
        } else {
            48_000.0
        };
        let ahead = ((AHEAD_MS * 0.001 * rate) as usize).max(8);
        let split = [
            Filter::new(false, rate),
            Filter::new(false, rate),
            Filter::new(true, rate),
            Filter::new(true, rate),
        ];
        Self {
            gain: 1.0,
            wanted: 1.0,
            fresh: true,
            glide: step(20.0, rate),
            split: [split; CHANNELS],
            bass: Evener::new(0.0, 3.0, 12.0, 140.0, rate),
            rest: Evener::new(0.0, 2.5, 4.0, 90.0, rate),
            ahead,
            held: std::array::from_fn(|_| vec![0.0; ahead]),
            turns: vec![1.0; ahead],
            place: 0,
            sum: ahead as f64,
            least: Least::new(ahead),
            free: 1.0,
            release: step(70.0, rate),
        }
    }

    pub fn delay(&self) -> usize {
        self.ahead
    }

    pub fn set_db(&mut self, db: f32) {
        let db = db.clamp(0.0, 24.0);
        let wanted = from_db(db);
        if wanted == self.wanted && !self.fresh {
            return;
        }
        self.wanted = wanted;
        // Without extra volume only the limiter works, for the peaks of a raised
        // equaliser. Evening out would take back the bass that was asked for.
        let over = EVEN_FROM_DB * (db / -EVEN_FROM_DB).min(1.0);
        self.bass.start_at(over);
        self.rest.start_at(over);
        if std::mem::take(&mut self.fresh) {
            self.gain = self.wanted;
        }
    }

    /// Takes one moment of sound and gives the one from 5 ms ago, louder.
    pub fn run(&mut self, frame: [f32; CHANNELS]) -> [f32; CHANNELS] {
        self.gain += (self.wanted - self.gain) * self.glide;
        let mut low = [0f32; CHANNELS];
        let mut high = [0f32; CHANNELS];
        let (mut low_peak, mut high_peak) = (0f32, 0f32);
        for c in 0..CHANNELS {
            // One broken number would otherwise stay in the filters for good.
            let x = if frame[c].is_finite() {
                frame[c].clamp(-16.0, 16.0)
            } else {
                0.0
            };
            let x = f64::from(x * self.gain);
            let [l1, l2, h1, h2] = &mut self.split[c];
            low[c] = l2.run(l1.run(x)) as f32;
            high[c] = h2.run(h1.run(x)) as f32;
            low_peak = low_peak.max(low[c].abs());
            high_peak = high_peak.max(high[c].abs());
        }
        let (bass, rest) = (self.bass.gain(low_peak), self.rest.gain(high_peak));
        let now: [f32; CHANNELS] = std::array::from_fn(|c| low[c] * bass + high[c] * rest);

        let peak = now.iter().fold(0f32, |p, v| p.max(v.abs()));
        let needed = if peak > CEILING { CEILING / peak } else { 1.0 };
        let least = self.least.push(needed);
        // Down at once, and back up slowly.
        self.free = least.min(self.free + (1.0 - self.free) * self.release);
        // The average over the time ahead gets there just as the peak does.
        self.sum += f64::from(self.free) - f64::from(self.turns[self.place]);
        self.turns[self.place] = self.free;
        let turn = (self.sum / self.ahead as f64) as f32;
        let out = std::array::from_fn(|c| {
            let then = std::mem::replace(&mut self.held[c][self.place], now[c]);
            // Rounding must never let a peak through.
            (then * turn).clamp(-CEILING, CEILING)
        });
        self.place += 1;
        if self.place == self.ahead {
            self.place = 0;
            // Adding and taking away for hours would drift.
            self.sum = self.turns.iter().map(|v| f64::from(*v)).sum();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const RATE: f32 = 48_000.0;

    /// Something like music: a kick, a bass, a voice that comes and goes, and hats.
    fn music(seconds: f32) -> Vec<[f32; 2]> {
        let mut noise = 1u32;
        (0..(seconds * RATE) as usize)
            .map(|i| {
                let t = i as f32 / RATE;
                let beat = t % 0.5;
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let hiss = noise as f32 / u32::MAX as f32 * 2.0 - 1.0;
                let kick = (TAU * 52.0 * beat).sin() * (-beat * 14.0).exp() * 0.62;
                let bass = (TAU * 82.0 * t).sin() * 0.1;
                let voice = ((TAU * 330.0 * t).sin() + 0.5 * (TAU * 990.0 * t).sin())
                    * 0.09
                    * (0.6 + 0.4 * (TAU * 1.7 * t).sin());
                let hat = hiss * (-((t % 0.25) * 60.0)).exp() * 0.12;
                let both = kick + bass + voice;
                [both + hat, both - hat]
            })
            .collect()
    }

    fn rms(sound: &[[f32; 2]]) -> f32 {
        let sum: f64 = sound.iter().map(|f| f64::from(f[0]).powi(2)).sum();
        10.0 * (sum / sound.len() as f64).log10() as f32
    }

    fn peak(sound: &[[f32; 2]]) -> f32 {
        sound.iter().flatten().fold(0f32, |p, v| p.max(v.abs()))
    }

    fn louder(sound: &[[f32; 2]], db: f32) -> Vec<[f32; 2]> {
        let mut louder = Louder::new(RATE);
        louder.set_db(db);
        let mut out: Vec<_> = sound.iter().map(|f| louder.run(*f)).collect();
        // The first moments are the gain gliding in.
        out.drain(..RATE as usize / 2);
        out
    }

    #[test]
    fn it_gets_louder_all_the_way_and_never_past_the_top() {
        let song = music(6.0);
        let before = rms(&song[RATE as usize / 2..]);
        let mut last = 0.0;
        for db in [0.0, 3.0, 6.0, 9.0, 12.0] {
            let out = louder(&song, db);
            let gained = rms(&out) - before;
            println!(
                "{db:>4} dB asked, {gained:.1} dB louder, peak {:.3}",
                peak(&out)
            );
            assert!(peak(&out) <= CEILING);
            assert!(gained >= last - 0.1, "{gained} after {last}");
            assert!(db == 0.0 || gained > last + 0.8, "{gained} after {last}");
            last = gained;
        }
        assert!(last > 7.0, "only {last} dB");
    }

    /// How strong one pitch is, in decibels.
    fn tone(sound: &[[f32; 2]], pitch: f32) -> f32 {
        let (mut s, mut c) = (0f64, 0f64);
        for (i, f) in sound.iter().enumerate() {
            let w = std::f64::consts::TAU * f64::from(pitch) * i as f64 / f64::from(RATE);
            s += f64::from(f[0]) * w.sin();
            c += f64::from(f[0]) * w.cos();
        }
        20.0 * ((s.hypot(c)) / sound.len() as f64).log10() as f32
    }

    /// The song as loud as songs are, with its bass raised like an equaliser does.
    fn with_raised_bass(raised_db: f32, room_db: f32) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
        let song = music(6.0);
        let scale = 0.95 / peak(&song);
        let song: Vec<_> = song.iter().map(|f| f.map(|v| v * scale)).collect();
        let (mut low, more) = ([0f32; 2], from_db(raised_db) - 1.0);
        let raised = song
            .iter()
            .map(|f| {
                std::array::from_fn(|c| {
                    low[c] += (f[c] - low[c]) * 0.02;
                    (f[c] + low[c] * more) * from_db(-room_db)
                })
            })
            .collect();
        (song, raised)
    }

    #[test]
    fn raised_bass_doesnt_push_the_voice_down() {
        for raised in [6.0, 10.0] {
            // The room that kelp-sound leaves for it.
            let (song, more) = with_raised_bass(raised, raised / 4.0);
            let (song, out) = (&song[RATE as usize / 2..], louder(&more, 0.0));
            let gained = |pitch| tone(&out, pitch) - tone(song, pitch);
            let (voice, bass) = (gained(330.0), gained(82.0));
            println!("bass +{raised} dB: voice {voice:+.1} dB, bass {bass:+.1} dB");
            assert!(voice > -0.5, "{voice}");
            assert!(bass > raised * 0.5, "{bass}");
            assert!(peak(&out) <= CEILING);
        }
    }

    #[test]
    fn quiet_sound_passes_as_it_was() {
        let tone: Vec<[f32; 2]> = (0..48_000)
            .map(|i| [(TAU * 1000.0 * i as f32 / RATE).sin() * 0.05; 2])
            .collect();
        let mut same = Louder::new(RATE);
        let out: Vec<_> = tone.iter().map(|f| same.run(*f)).collect();
        assert!((rms(&out[4_800..]) - rms(&tone[4_800..])).abs() < 0.05);
    }

    #[test]
    fn a_loud_tone_stays_clean() {
        let tone: Vec<[f32; 2]> = (0..96_000)
            .map(|i| [(TAU * 440.0 * i as f32 / RATE).sin() * 0.7; 2])
            .collect();
        let out = louder(&tone, 12.0);
        // How much is left once the tone itself is taken out.
        let (mut s, mut c) = (0f64, 0f64);
        for (i, f) in out.iter().enumerate() {
            let w = f64::from(TAU * 440.0) * i as f64 / f64::from(RATE);
            s += f64::from(f[0]) * w.sin();
            c += f64::from(f[0]) * w.cos();
        }
        let n = out.len() as f64;
        let (s, c) = (2.0 * s / n, 2.0 * c / n);
        let left: f64 = out
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let w = f64::from(TAU * 440.0) * i as f64 / f64::from(RATE);
                (f64::from(f[0]) - s * w.sin() - c * w.cos()).powi(2)
            })
            .sum();
        let dirt = (left / n).sqrt() / ((s * s + c * c) / 2.0).sqrt();
        println!("distortion {:.3}%", dirt * 100.0);
        assert!(dirt < 0.01, "{dirt}");
    }

    #[test]
    fn broken_input_is_forgotten() {
        let mut louder = Louder::new(RATE);
        louder.set_db(12.0);
        for bad in [f32::NAN, f32::INFINITY, -1e30] {
            louder.run([bad; 2]);
        }
        let out = (0..48_000).map(|_| louder.run([0.0; 2])).last().unwrap();
        assert_eq!(out, [0.0; 2]);
    }
}
