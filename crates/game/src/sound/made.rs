//! The sounds that a game has without a file.
use std::f64::consts::TAU;

/// The names of the sounds that the engine makes, for `step.sound("hit", at)`.
pub const SOUNDS: [(&str, &str); 24] = [
    ("click", "a button"),
    ("blip", "a cursor in a menu, a letter of a dialogue"),
    ("step", "a foot on the ground"),
    ("step-wood", "on boards, for a `surface`"),
    ("step-stone", "on rock and tiles"),
    ("step-metal", "on a grating; it rings"),
    ("step-grass", "it rustles"),
    ("step-sand", "on sand and gravel"),
    ("step-snow", "it crunches"),
    ("step-water", "through a puddle"),
    ("jump", "up"),
    ("land", "down again"),
    ("thud", "a box on the floor"),
    ("hit", "a ball on a bat, a sword on a shield"),
    ("hurt", "somebody was hit"),
    ("shoot", "a small weapon"),
    ("explosion", "something large is gone"),
    ("coin", "something was picked up"),
    ("power", "stronger than before"),
    ("whoosh", "something fast went by"),
    ("swing", "a blade through the air"),
    ("swing-heavy", "an axe or a hammer through the air"),
    ("win", "a round or a level"),
    ("lose", "the last life"),
];

/// Those that go on without a seam, for `sound = { file = "fire" }`.
pub const LOOPS: [(&str, &str); 6] = [
    ("fire", "it crackles"),
    ("wind", "it swells and falls"),
    ("rain", "on leaves and roofs"),
    ("water", "a brook"),
    ("engine", "it idles; a higher `pitch` is faster"),
    ("hum", "a machine, a lamp, a portal"),
];

pub const RATE: u32 = 48_000;

/// Noise and filters with a memory, for one sound.
struct Voice {
    noise: u32,
    low: f64,
    /// Of a second filter, for what lies between two pitches.
    slow: f64,
    phase: f64,
    /// Of something that happens now and then.
    crack: f64,
}

impl Voice {
    fn new() -> Self {
        Self { noise: 0x9e37_79b9, low: 0., slow: 0., phase: 0., crack: 0. }
    }
    /// From -1 to 1.
    fn noise(&mut self) -> f64 {
        // xorshift
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        f64::from(self.noise) / f64::from(u32::MAX) * 2. - 1.
    }
    /// Only what is slower than `hz`.
    fn low(&mut self, value: f64, hz: f64) -> f64 {
        self.low += (value - self.low) * (1. - (-TAU * hz / f64::from(RATE)).exp());
        self.low
    }
    /// Only what is between two pitches.
    fn band(&mut self, value: f64, low: f64, high: f64) -> f64 {
        let below = self.low(value, high);
        self.slow += (below - self.slow) * (1. - (-TAU * low / f64::from(RATE)).exp());
        below - self.slow
    }
    /// A tone whose pitch can change all the time. 0 is a sine, 1 almost a square.
    fn tone(&mut self, hz: f64, edge: f64) -> f64 {
        self.phase = (self.phase + hz / f64::from(RATE)).fract();
        let wave = (self.phase * TAU).sin();
        if edge > 0. { (wave * (1. + edge * 6.)).tanh() } else { wave }
    }
}

/// Fades within about this many seconds.
fn fade(t: f64, seconds: f64) -> f64 {
    (-t / seconds).exp()
}

pub fn make(name: &str) -> Option<Vec<f32>> {
    if let Some(samples) = go_on(name) {
        return Some(samples);
    }
    // How long, how loud, and one sample after the other.
    type Sample = fn(&mut Voice, f64) -> f64;
    /// Which note of a melody it is, and for how long.
    fn note(t: f64, notes: &[f64], each: f64) -> (f64, f64) {
        let i = ((t / each) as usize).min(notes.len() - 1);
        (notes[i], t - i as f64 * each)
    }
    let (seconds, loud, sample): (f64, f64, Sample) = match name {
        "click" => (0.06, 0.5, |v, t| v.tone(1900. - 9000. * t, 0.) * fade(t, 0.008)),
        "blip" => (0.09, 0.32, |v, t| v.tone(880., 0.4) * fade(t, 0.025)),
        "step" => (0.12, 0.55, |v, t| {
            let noise = v.noise();
            v.low(noise, 900. * fade(t, 0.03) + 120.) * fade(t, 0.028) * 2.2
        }),
        "step-wood" => (0.17, 0.6, |v, t| {
            let noise = v.noise();
            let knock = (t * TAU * 205.).sin() * fade(t, 0.03) + (t * TAU * 347.).sin() * fade(t, 0.018) * 0.5;
            v.low(noise, 1600. * fade(t, 0.02) + 150.) * fade(t, 0.016) * 1.4 + knock * 0.75
        }),
        "step-stone" => (0.1, 0.5, |v, t| {
            let noise = v.noise();
            let heel = v.band(noise, 900., 5200.) * (fade(t, 0.007) + 0.35 * fade((t - 0.028).abs(), 0.006));
            heel * 1.9 + (t * TAU * 140.).sin() * fade(t, 0.02) * 0.4
        }),
        "step-metal" => (0.36, 0.42, |v, t| {
            let noise = v.noise();
            let ring = [(523., 0.09, 0.5), (1187., 0.06, 0.4), (2093., 0.035, 0.3), (3271., 0.02, 0.2)];
            let ring: f64 = ring.iter().map(|(hz, long, loud)| (t * TAU * hz).sin() * fade(t, *long) * loud).sum();
            v.low(noise, 4000.) * fade(t, 0.008) * 0.8 + ring * 0.7
        }),
        "step-grass" => (0.2, 0.42, |v, t| {
            let noise = v.noise();
            let swish = (t / 0.03).min(1.) * fade((t - 0.03).max(0.), 0.045);
            v.band(noise, 1300., 6500.) * swish * 1.7
        }),
        "step-sand" => (0.2, 0.46, |v, t| {
            let noise = v.noise();
            if noise > 0.985 {
                v.crack = 0.5 + 0.5 * v.noise().abs();
            }
            v.crack *= 0.982;
            v.band(noise, 500., 3600.) * (0.6 + v.crack) * (t / 0.012).min(1.) * fade(t, 0.055) * 1.8
        }),
        "step-snow" => (0.26, 0.5, |v, t| {
            let noise = v.noise();
            if noise > 0.99 {
                v.crack = 1.;
            }
            v.crack *= 0.988;
            let press = (t / 0.05).min(1.) * fade((t - 0.05).max(0.), 0.06);
            v.band(noise, 350., 1900.) * (0.25 + 1.6 * v.crack) * press * 2.4
        }),
        "step-water" => (0.34, 0.5, |v, t| {
            let noise = v.noise();
            let splash = v.band(noise, 500., 3800.) * (t / 0.01).min(1.) * fade(t, 0.06) * 1.5;
            // A bubble rises in pitch as it comes up.
            let since = (t - 0.07).max(0.);
            let bubble = if t > 0.07 { v.tone(330. + 2600. * since, 0.) * fade(since, 0.05) } else { 0. };
            splash + bubble * 0.4 * (since / 0.004).min(1.)
        }),
        "jump" => (0.22, 0.38, |v, t| v.tone(260. + 1700. * t, 0.35) * fade(t, 0.08)),
        "land" => (0.2, 0.7, |v, t| {
            let noise = v.noise();
            v.low(noise, 500.) * fade(t, 0.03) + v.tone(110. * fade(t, 0.12) + 40., 0.) * fade(t, 0.05)
        }),
        "thud" => (0.24, 0.75, |v, t| {
            let noise = v.noise();
            v.low(noise, 1300. * fade(t, 0.04) + 100.) * fade(t, 0.025)
                + v.tone(90. * fade(t, 0.06) + 70., 0.1) * fade(t, 0.06)
        }),
        "hit" => (0.18, 0.62, |v, t| {
            let noise = v.noise();
            v.low(noise, 5000.) * fade(t, 0.012) * 0.8 + v.tone(420. * fade(t, 0.05) + 140., 0.2) * fade(t, 0.045)
        }),
        "hurt" => (0.3, 0.42, |v, t| v.tone(420. * fade(t, 0.18) + 60., 0.8) * fade(t, 0.09)),
        "shoot" => (0.22, 0.4, |v, t| {
            let noise = v.noise();
            v.low(noise, 7000.) * fade(t, 0.02) * 0.6 + v.tone(1500. * fade(t, 0.045) + 120., 0.5) * fade(t, 0.06)
        }),
        "explosion" => (1.3, 0.95, |v, t| {
            let noise = v.noise();
            let rumble = v.low(noise, 2600. * fade(t, 0.14) + 90.) * 3. * fade(t, 0.32);
            (rumble + v.tone(70. * fade(t, 0.3) + 28., 0.) * fade(t, 0.3)).tanh()
        }),
        "coin" => (0.42, 0.3, |v, t| {
            let (hz, since) = note(t, &[987.8, 1318.5], 0.075);
            v.tone(hz, 0.3) * fade(since, if t < 0.075 { 0.2 } else { 0.12 })
        }),
        "power" => (0.55, 0.32, |v, t| {
            let (hz, since) = note(t, &[392., 523.3, 659.3, 784., 1046.5], 0.07);
            v.tone(hz, 0.4) * fade(since, 0.13)
        }),
        "whoosh" => (0.4, 0.5, |v, t| {
            let noise = v.noise();
            let swell = (t / 0.4 * TAU * 0.5).sin().max(0.);
            v.low(noise, 300. + 2600. * swell) * swell * swell * 1.6
        }),
        // Sooner and sharper than something that passes by.
        "swing" => (0.24, 0.5, |v, t| {
            let noise = v.noise();
            let swell = (t / 0.24).sqrt() * fade(t, 0.09) * 2.2;
            v.band(noise, 700. + 900. * swell, 1600. + 3400. * swell) * swell * 1.3
        }),
        "swing-heavy" => (0.4, 0.55, |v, t| {
            let noise = v.noise();
            let swell = (t / 0.4).sqrt() * fade(t, 0.15) * 2.2;
            v.band(noise, 220. + 300. * swell, 700. + 1500. * swell) * swell * 1.7
        }),
        "win" => (1.2, 0.32, |v, t| {
            let (hz, since) = note(t, &[523.3, 659.3, 784., 1046.5], 0.13);
            v.tone(hz, 0.3) * fade(since, if t < 0.39 { 0.15 } else { 0.3 })
        }),
        "lose" => (1.1, 0.34, |v, t| {
            let (hz, since) = note(t, &[392., 349.2, 311.1, 261.6], 0.2);
            v.tone(hz * (1. - 0.03 * since), 0.4) * fade(since, if t < 0.6 { 0.2 } else { 0.25 })
        }),
        _ => return None,
    };
    let mut voice = Voice::new();
    let count = (seconds * f64::from(RATE)) as usize;
    Some(
        (0..count)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                // Neither end may click.
                let ends = (t / 0.001).min(1.) * ((seconds - t) / 0.01).min(1.);
                (sample(&mut voice, t) * loud * ends).clamp(-1., 1.) as f32
            })
            .collect(),
    )
}

/// One of [`LOOPS`]. Its end goes over into its beginning.
fn go_on(name: &str) -> Option<Vec<f32>> {
    /// From 0 to 1 and back, so many times in a loop of `LONG` seconds.
    fn swell(t: f64, times: f64, shift: f64) -> f64 {
        0.5 - 0.5 * ((t / LONG * times + shift) * TAU).cos()
    }
    const LONG: f64 = 6.;
    type Sample = fn(&mut Voice, f64) -> f64;
    let sample: Sample = match name {
        "fire" => |v, t| {
            let noise = v.noise();
            if noise > 0.9996 {
                v.crack = 0.4 + 0.6 * v.noise().abs();
            }
            v.crack *= 0.9975;
            let glow = v.band(noise, 60., 420.) * (0.8 + 0.4 * swell(t, 5., 0.2));
            glow * 1.3 + v.noise() * v.crack * 0.55
        },
        "wind" => |v, t| {
            let noise = v.noise();
            let gust = 0.35 + 0.45 * swell(t, 1., 0.) + 0.2 * swell(t, 3., 0.4);
            v.band(noise, 120. + 160. * gust, 260. + 700. * gust) * gust * 1.9
        },
        "rain" => |v, _| {
            let noise = v.noise();
            if noise > 0.9985 {
                v.crack = 0.5 * v.noise().abs();
            }
            v.crack *= 0.985;
            v.band(noise, 900., 7000.) * (0.32 + v.crack)
        },
        "water" => |v, t| {
            let noise = v.noise();
            let bubble = swell(t, 11., 0.) * swell(t, 7., 0.3) + 0.35 * swell(t, 29., 0.6);
            v.band(noise, 260. + 500. * bubble, 700. + 1500. * bubble) * (0.5 + 0.5 * bubble)
        },
        "engine" => |v, t| {
            let noise = v.noise();
            // 42 turns in a second, and not one like the other.
            let shake = 1. + 0.05 * (t * TAU * 7.).sin();
            v.tone(42., 0.7) * 0.28 * shake + v.band(noise, 50., 300.) * 0.7 * shake
        },
        "hum" => |v, t| {
            let slow = 0.85 + 0.15 * swell(t, 3., 0.);
            (v.tone(110., 0.25) * 0.5 + (t * TAU * 165.).sin() * 0.25 + (t * TAU * 220.5).sin() * 0.15) * 0.4 * slow
        },
        _ => return None,
    };
    let rate = f64::from(RATE);
    let (count, over) = ((LONG * rate) as usize, (0.4 * rate) as usize);
    let mut voice = Voice::new();
    let all: Vec<f64> = (0..count + over).map(|i| sample(&mut voice, i as f64 / rate)).collect();
    let mixed = (0..count).map(|i| {
        // What comes after the end fades away over the beginning. Two noises add up by their squares.
        let part = (i as f64 / over as f64).min(1.);
        let value =
            all[i] * part.sqrt() + all.get(count + i).filter(|_| part < 1.).map_or(0., |v| v * (1. - part).sqrt());
        value.clamp(-1., 1.) as f32
    });
    Some(mixed.collect())
}

#[test]
fn every_sound_is_heard_and_does_not_click() {
    for (name, _) in SOUNDS {
        let samples = make(name).unwrap();
        let peak = samples.iter().fold(0f32, |a, b| a.max(b.abs()));
        let end = samples.last().unwrap().abs();
        assert!((0.15..1.).contains(&peak) && samples[0].abs() < 0.05 && end < 0.02, "{name}: {peak} {end}");
    }
    for (name, _) in LOOPS {
        let samples = make(name).unwrap();
        let mean = |part: &[f32]| (part.iter().map(|v| v * v).sum::<f32>() / part.len() as f32).sqrt();
        let peak = samples.iter().fold(0f32, |a, b| a.max(b.abs()));
        let level = mean(&samples);
        assert!((0.03..0.3).contains(&level) && peak < 1., "{name}: {level} {peak}");
        // Over the seam it is no other than elsewhere.
        let jump = (samples[0] - samples[samples.len() - 1]).abs();
        let usual = samples.windows(2).map(|w| (w[0] - w[1]).abs()).fold(0., f32::max);
        let seam = [&samples[samples.len() - 2400..], &samples[..2400]].concat();
        let near = mean(&seam) / mean(&samples[4800..9600]);
        assert!(jump <= usual && (0.4..2.5).contains(&near), "{name}: {jump} {usual} {near}");
    }
    assert!(make("expolsion").is_none());
}
