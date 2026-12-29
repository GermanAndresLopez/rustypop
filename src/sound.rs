//! The sounds, made by code when they are needed: no samples, nothing kept in memory between two cards.

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
use windows::core::PCWSTR;

use crate::card::models::Kind;
use crate::config::Sound;

const RATE: f32 = 44100.0;

/// One sound at a time: a second one that comes meanwhile is left out.
static PLAYING: AtomicBool = AtomicBool::new(false);

/// Plays without making anybody wait. `volume` is 0 to 100.
pub fn play(sound: Sound, kind: Kind, leaving: bool, volume: u32) -> Option<JoinHandle<()>> {
    let sound = for_kind(sound, kind);
    if sound == Sound::None || volume == 0 || PLAYING.swap(true, Ordering::AcqRel) {
        return None;
    }
    let made = std::thread::Builder::new().name("sound".into()).spawn(move || {
        let file = wav(&make(sound, kind, leaving), volume);
        // SAFETY: with SND_MEMORY the pointer is a whole WAV file, which outlives this call because the call waits for the end.
        let played = unsafe { PlaySoundW(PCWSTR(file.as_ptr().cast()), None, SND_MEMORY | SND_SYNC | SND_NODEFAULT) };
        if !played.as_bool() {
            log::warn!("the sound could not be played");
        }
        PLAYING.store(false, Ordering::Release);
    });
    made.inspect_err(|e| {
        PLAYING.store(false, Ordering::Release);
        log::warn!("the sound could not be started: {e}");
    })
    .ok()
}

/// Plays sounds to choose from: a new one cuts the last one off.
#[derive(Default)]
pub struct Player(Vec<u8>);

impl Player {
    pub fn play(&mut self, sound: Sound, kind: Kind, leaving: bool, volume: u32) {
        self.stop();
        let sound = for_kind(sound, kind);
        if sound != Sound::None && volume > 0 {
            self.0 = wav(&make(sound, kind, leaving), volume);
            // SAFETY: a whole WAV file that stays where it is until `stop` has ended the playing.
            let _ = unsafe { PlaySoundW(PCWSTR(self.0.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
        }
    }

    fn stop(&mut self) {
        if !self.0.is_empty() {
            // SAFETY: ends what is playing; after that nobody reads the file any more.
            let _ = unsafe { PlaySoundW(PCWSTR::null(), None, SND_ASYNC) };
            self.0 = vec![];
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

/// What "automatic" is for a device.
fn for_kind(sound: Sound, kind: Kind) -> Sound {
    match (sound, kind) {
        (Sound::Auto, Kind::Buds | Kind::Headset | Kind::Wired) => Sound::Chime,
        (Sound::Auto, _) => Sound::Clay,
        _ => sound,
    }
}

/// A device's little melody (MIDI notes), the seconds between its notes, and when something of the model clicks into place.
fn melody(kind: Kind) -> (&'static [u8], f32, &'static [f32]) {
    match kind {
        Kind::Buds => (&[76, 83, 88], 0.13, &[0.4]),
        Kind::Headset => (&[64, 71, 80], 0.15, &[0.42]),
        Kind::Wired => (&[71, 76, 83], 0.13, &[0.72]),
        Kind::Speaker => (&[57, 64, 69], 0.14, &[]),
        Kind::Microphone => (&[69, 76], 0.16, &[0.3]),
        Kind::Phone => (&[74, 81, 86], 0.11, &[]),
        Kind::Tablet => (&[67, 74, 79], 0.13, &[0.72]),
        Kind::Watch => (&[79, 84, 91], 0.1, &[]),
        Kind::Keyboard => (&[72, 74, 76, 79], 0.09, &[0.5, 0.6, 0.69, 0.8, 0.93]),
        Kind::Mouse => (&[76, 81], 0.12, &[0.6]),
        Kind::Gamepad => (&[60, 67, 72, 79], 0.1, &[0.78, 0.88, 0.98, 1.08]),
        Kind::Wheel => (&[55, 62, 67], 0.13, &[0.35]),
        Kind::Pen => (&[83, 86, 90], 0.1, &[0.3]),
        Kind::Drawing => (&[79, 83, 88], 0.12, &[0.4]),
        Kind::Usb => (&[67, 74], 0.17, &[0.72]),
        Kind::Sd => (&[71, 78], 0.15, &[0.72]),
        Kind::Ssd => (&[62, 69, 74], 0.13, &[0.62]),
        Kind::Webcam => (&[72, 79], 0.15, &[0.62]),
        Kind::Monitor => (&[60, 67, 76], 0.14, &[0.35]),
        Kind::Printer => (&[65, 69, 72], 0.36, &[0.5, 0.86, 1.22]),
        Kind::Scanner => (&[64, 71, 74], 0.2, &[0.6]),
        Kind::Generic => (&[69, 74], 0.15, &[0.72]),
    }
}

#[derive(Clone, Copy)]
enum Wave {
    Sine,
    Triangle,
    Square,
    Saw,
}

/// One tone: it rises to `peak` in `attack` seconds and dies away until `length`. It can glide to another pitch.
struct Tone {
    wave: Wave,
    pitch: f32,
    glide: Option<(f32, f32)>,
    attack: f32,
    peak: f32,
    length: f32,
}

fn tone(wave: Wave, pitch: f32, peak: f32, length: f32) -> Tone {
    Tone { wave, pitch, glide: None, attack: 0.004, peak, length }
}

/// A two-pole filter (after the Audio EQ Cookbook).
#[derive(Default)]
struct Filter {
    k: [f32; 5],
    x: [f32; 2],
    y: [f32; 2],
}

impl Filter {
    fn tune(&mut self, band: bool, pitch: f32, q: f32) {
        let (s, c) = (TAU * pitch.min(RATE * 0.45) / RATE).sin_cos();
        let a = s / (2.0 * q);
        let b = if band { [a, 0.0, -a] } else { [(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0] };
        self.k = [b[0], b[1], b[2], -2.0 * c, 1.0 - a].map(|v| v / (1.0 + a));
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.k[0] * x + self.k[1] * self.x[0] + self.k[2] * self.x[1] - self.k[3] * self.y[0] - self.k[4] * self.y[1];
        (self.x, self.y) = ([x, self.x[0]], [y, self.y[0]]);
        y
    }
}

/// The same noise every time.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

struct Track {
    out: Vec<f32>,
    noise: Noise,
}

impl Track {
    fn add(&mut self, at: f32, part: &[f32]) {
        let from = (at * RATE) as usize;
        if self.out.len() < from + part.len() {
            self.out.resize(from + part.len(), 0.0);
        }
        for (o, p) in self.out[from..].iter_mut().zip(part) {
            *o += p;
        }
    }

    fn tone(&mut self, at: f32, t: Tone) {
        let part = render(&t);
        self.add(at, &part);
    }

    /// A short breath of noise around a pitch.
    fn puff(&mut self, at: f32, length: f32, pitch: f32, q: f32, peak: f32) {
        let n = (length * RATE) as usize;
        let mut f = Filter::default();
        f.tune(true, pitch, q);
        let part: Vec<f32> = (0..n).map(|i| f.run(self.noise.next() * (1.0 - i as f32 / n as f32).powi(2)) * peak).collect();
        self.add(at, &part);
    }

    /// A plucked string (Karplus and Strong).
    fn string(&mut self, at: f32, pitch: f32, peak: f32, length: f32) {
        let mut ring: Vec<f32> = (0..(RATE / pitch) as usize).map(|_| self.noise.next()).collect();
        // A soft finger: the noise is smoothed before the string has it.
        for _ in 0..3 {
            for i in 0..ring.len() {
                ring[i] = (ring[i] + ring[(i + 1) % ring.len()]) / 2.0;
            }
        }
        // A string swings about its middle.
        let middle = ring.iter().sum::<f32>() / ring.len() as f32;
        ring.iter_mut().for_each(|v| *v -= middle);
        let n = (length * RATE) as usize;
        let part: Vec<f32> = (0..n)
            .map(|i| {
                let (k, next) = (i % ring.len(), (i + 1) % ring.len());
                let v = ring[k];
                ring[k] = (v + ring[next]) * 0.4985;
                v * peak * (1.0 - i as f32 / n as f32) * (i as f32 / 90.0).min(1.0)
            })
            .collect();
        self.add(at, &part);
    }
}

fn render(t: &Tone) -> Vec<f32> {
    let mut phase = 0.0f32;
    (0..(t.length * RATE) as usize)
        .map(|i| {
            let x = i as f32 / RATE;
            let pitch = t.glide.map_or(t.pitch, |(to, time)| t.pitch * (to / t.pitch).powf((x / time).min(1.0)));
            phase = (phase + pitch / RATE).fract();
            let v = match t.wave {
                Wave::Sine => (phase * TAU).sin(),
                Wave::Triangle => 1.0 - 4.0 * ((phase + 0.25).fract() - 0.5).abs(),
                Wave::Square => if phase < 0.5 { 1.0 } else { -1.0 },
                Wave::Saw => 2.0 * phase - 1.0,
            };
            let level = if x < t.attack { x / t.attack } else { (1e-4 / t.peak).powf((x - t.attack) / (t.length - t.attack)) };
            // The last moment goes to nothing, so that the end does not click.
            v * t.peak * level * ((t.length - x) * 200.0).min(1.0)
        })
        .collect()
}

/// One note of a sound.
fn note(k: &mut Track, sound: Sound, f: f32, t: f32, v: f32) {
    use Wave::*;
    match sound {
        Sound::Auto | Sound::None => {}
        Sound::Clay => {
            k.tone(t, Tone { attack: 0.002, ..tone(Sine, f / 2.0, 0.34 * v, 0.34) });
            k.tone(t, Tone { attack: 0.001, ..tone(Sine, f * 1.98, 0.09 * v, 0.08) });
            k.puff(t, 0.018, 1500.0, 1.0, 0.22 * v);
        }
        Sound::Chime => {
            // Round and warm: two tones that are not quite the same, and a breath of the octave.
            for (pitch, peak, length) in [(f * 0.9985, 0.13, 1.3), (f * 1.0015, 0.13, 1.3), (f / 2.0, 0.08, 0.9), (f * 2.0, 0.035, 0.6), (f * 3.0, 0.012, 0.25)] {
                k.tone(t, Tone { attack: 0.014, ..tone(Sine, pitch, peak * v, length) });
            }
        }
        Sound::Glass => {
            for (ratio, peak, length) in [(1.0, 0.2, 1.1), (2.001, 0.07, 0.7), (2.756, 0.045, 0.28), (5.404, 0.018, 0.12)] {
                k.tone(t, tone(Sine, f * ratio, peak * v, length));
            }
        }
        Sound::Marimba => {
            for (ratio, peak, length) in [(0.5, 0.3, 0.6), (2.0, 0.07, 0.18), (4.9, 0.025, 0.06)] {
                k.tone(t, Tone { attack: 0.002, ..tone(Sine, f * ratio, peak * v, length) });
            }
            k.puff(t, 0.012, 900.0, 0.8, 0.2 * v);
        }
        Sound::Harp => k.string(t, f / 2.0, 0.5 * v, 1.4),
        Sound::Drops => {
            k.tone(t, Tone { glide: Some((f * 1.25, 0.07)), attack: 0.003, ..tone(Sine, f * 0.55, 0.3 * v, 0.2) });
            k.tone(t + 0.02, Tone { attack: 0.002, ..tone(Sine, f * 2.5, 0.03 * v, 0.07) });
        }
        Sound::Soft => {
            k.tone(t, Tone { attack: 0.05, ..tone(Sine, f / 2.0, 0.24 * v, 0.9) });
            k.tone(t, Tone { attack: 0.07, ..tone(Triangle, f / 4.0, 0.08 * v, 0.8) });
        }
        Sound::Retro => {
            let mut part = render(&Tone { attack: 0.006, ..tone(Triangle, f / 2.0, 0.26 * v, 0.55) });
            for (wave, pitch, peak, length, late) in [(Square, f * 0.9948, 0.045, 0.4, 0.0), (Square, f * 1.0052, 0.045, 0.4, 0.0), (Triangle, f, 0.07, 0.3, 0.17)] {
                let from = (late * RATE) as usize;
                for (o, p) in part[from..].iter_mut().zip(render(&Tone { attack: 0.006, ..tone(wave, pitch, peak * v, length) })) {
                    *o += p;
                }
            }
            sweep(&mut part, false, 4200.0, 700.0, 0.6, 0.7);
            // Few steps of loudness, as in an old console.
            part.iter_mut().for_each(|p| *p = (*p * 40.0).round() / 40.0);
            k.add(t, &part);
        }
        Sound::Hologram => {
            let mut part = render(&Tone { attack: 0.03, ..tone(Saw, f * 0.9965, 0.2 * v, 0.6) });
            for (o, p) in part.iter_mut().zip(render(&Tone { attack: 0.03, ..tone(Saw, f * 1.004, 0.2 * v, 0.6) })) {
                *o += p;
            }
            sweep(&mut part, true, f, f * 5.0, 0.35, 5.0);
            k.add(t, &part);
            k.tone(t, tone(Sine, f * 2.0, 0.06 * v, 0.5));
        }
    }
}

fn sweep(part: &mut [f32], band: bool, from: f32, to: f32, time: f32, q: f32) {
    let mut f = Filter::default();
    for (i, p) in part.iter_mut().enumerate() {
        if i % 32 == 0 {
            f.tune(band, from * (to / from).powf((i as f32 / RATE / time).min(1.0)), q);
        }
        *p = f.run(*p);
    }
}

/// Something clicks into place.
fn click(k: &mut Track, sound: Sound, t: f32, v: f32) {
    use Wave::*;
    match sound {
        Sound::Glass => {
            k.puff(t, 0.03, 3200.0, 1.2, 0.35 * v);
            k.tone(t, Tone { glide: Some((70.0, 0.08)), attack: 0.001, ..tone(Sine, 150.0, 0.28 * v, 0.09) });
        }
        Sound::Clay | Sound::Marimba | Sound::Harp => {
            k.puff(t, 0.04, 900.0, 1.4, 0.5 * v);
            k.tone(t, Tone { attack: 0.001, ..tone(Sine, 190.0, 0.26 * v, 0.08) });
        }
        Sound::Retro => {
            k.puff(t, 0.06, 700.0, 0.8, 0.6 * v);
            k.tone(t, Tone { attack: 0.001, ..tone(Square, 95.0, 0.1 * v, 0.07) });
        }
        Sound::Hologram => k.puff(t, 0.12, 5200.0, 6.0, 0.4 * v),
        // These are only their melody.
        Sound::Chime | Sound::Drops | Sound::Soft | Sound::Auto | Sound::None => {}
    }
}

/// A small room: four echoes that fade into each other, a little different for each ear.
fn room(dry: &[f32], wet: f32, tail: f32) -> Vec<[f32; 2]> {
    let n = dry.len() + (tail * RATE) as usize;
    let mut out: Vec<[f32; 2]> = (0..n).map(|i| [dry.get(i).copied().unwrap_or(0.0); 2]).collect();
    for ear in 0..2 {
        let mut sum = vec![0.0f32; n];
        for (length, back) in [(1557, 0.79), (1617, 0.775), (1491, 0.8), (1422, 0.81)] {
            let mut line = vec![0.0f32; length + ear * 23];
            let (mut at, mut dull) = (0, 0.0f32);
            for (i, s) in sum.iter_mut().enumerate() {
                let v = line[at];
                dull = v * 0.7 + dull * 0.3;
                line[at] = dry.get(i).copied().unwrap_or(0.0) + dull * back;
                at = (at + 1) % line.len();
                *s += v;
            }
        }
        for length in [556, 441] {
            let mut line = vec![0.0f32; length + ear * 23];
            let mut at = 0;
            for s in &mut sum {
                let v = line[at];
                line[at] = *s + v * 0.5;
                *s = v - *s;
                at = (at + 1) % line.len();
            }
        }
        for (o, s) in out.iter_mut().zip(sum) {
            o[ear] += s * wet * 0.25;
        }
    }
    out
}

/// The finished sound, its loudest moment at 1.
fn make(sound: Sound, kind: Kind, leaving: bool) -> Vec<[f32; 2]> {
    let mut k = Track { out: vec![], noise: Noise(0x9e37_79b9) };
    let hz = |n: u8| 440.0 * ((n as f32 - 69.0) / 12.0).exp2();
    let (mut notes, mut step, clicks) = melody(kind);
    if sound == Sound::Chime {
        // Its own melody, for whatever device.
        (notes, step) = (&[69, 73, 76, 81], 0.095);
    }
    if leaving {
        // Two notes that go down.
        let last = notes[notes.len() - 1] - 12;
        note(&mut k, sound, hz(last), 0.0, 0.75);
        note(&mut k, sound, hz(if sound == Sound::Chime { last - 5 } else { notes[0] - 12 }), 0.13, 0.65);
    } else {
        for (i, n) in notes.iter().enumerate() {
            note(&mut k, sound, hz(*n), i as f32 * step, if sound == Sound::Chime { 0.6 + 0.13 * i as f32 } else { 1.0 - 0.12 * i as f32 });
        }
        for t in clicks {
            click(&mut k, sound, *t, 0.6);
        }
    }
    let (wet, tail) = match sound {
        Sound::Clay | Sound::Marimba | Sound::Drops => (0.10, 0.5),
        Sound::Chime | Sound::Glass | Sound::Harp | Sound::Soft => (0.26, 0.9),
        _ => (0.34, 0.9),
    };
    let mut out = room(&k.out, wet, tail);
    let loudest = out.iter().flatten().fold(1e-6f32, |a, b| a.max(b.abs()));
    let n = out.len();
    let end = (0.15 * RATE) as usize;
    for (i, s) in out.iter_mut().enumerate() {
        let fade = ((n - i) as f32 / end as f32).min(1.0);
        *s = s.map(|v| v / loudest * fade);
    }
    out
}

/// How many bars show the shape of a sound.
pub const BARS: usize = 18;

/// How loud each sound is from its beginning to its end, 0 to 100: arriving, and leaving. Worked out once, by the test below, so that the
/// gallery need not make all sounds to draw them.
const SHAPES: [[[u8; BARS]; 2]; 9] = [
    [[100, 47, 89, 59, 34, 25, 18, 16, 12, 8, 8, 65, 41, 16, 14, 11, 9, 6], [100, 45, 98, 51, 26, 24, 25, 19, 14, 10, 10, 8, 6, 4, 3, 2, 0, 0]],
    [[67, 91, 81, 96, 100, 95, 85, 59, 50, 51, 46, 45, 35, 27, 19, 18, 16, 14], [100, 96, 100, 91, 90, 78, 60, 49, 41, 30, 21, 19, 16, 17, 14, 12, 12, 10]],
    [[97, 86, 100, 92, 88, 74, 68, 50, 42, 35, 25, 99, 49, 30, 31, 25, 18, 16], [94, 79, 100, 87, 80, 69, 52, 38, 33, 23, 21, 14, 13, 12, 10, 9, 7, 5]],
    [[100, 63, 90, 73, 51, 38, 28, 22, 16, 10, 10, 74, 44, 17, 15, 12, 10, 7], [100, 62, 93, 65, 42, 31, 32, 26, 20, 13, 11, 10, 8, 5, 5, 4, 3, 3]],
    [[95, 82, 100, 90, 76, 65, 54, 51, 48, 44, 40, 67, 38, 34, 32, 29, 24, 19], [87, 78, 100, 96, 86, 80, 74, 69, 65, 60, 56, 50, 47, 43, 40, 38, 34, 31]],
    [[100, 36, 92, 51, 31, 24, 22, 16, 13, 12, 8, 8, 6, 3, 0, 0, 0, 0], [100, 35, 89, 39, 24, 31, 18, 15, 14, 9, 9, 7, 4, 2, 0, 0, 0, 0]],
    [[89, 87, 89, 100, 86, 70, 59, 50, 41, 30, 23, 17, 12, 11, 10, 8, 7, 5], [93, 90, 100, 100, 83, 68, 62, 55, 45, 34, 29, 23, 21, 16, 12, 9, 8, 6]],
    [[91, 69, 100, 79, 62, 53, 45, 35, 26, 23, 19, 62, 37, 30, 23, 21, 15, 12], [100, 66, 92, 78, 60, 57, 56, 42, 35, 27, 20, 17, 15, 9, 9, 8, 7, 6]],
    [[96, 65, 100, 91, 72, 48, 40, 35, 29, 29, 23, 61, 52, 36, 29, 20, 13, 10], [96, 70, 100, 75, 61, 50, 36, 30, 25, 21, 15, 14, 11, 10, 8, 6, 6, 5]],
];

/// The shape of a sound for its picture; the automatic one and silence have none.
pub fn shape(sound: Sound, leaving: bool) -> Option<&'static [u8; BARS]> {
    let i = GALLERY.iter().position(|s| *s == sound)?;
    Some(&SHAPES[i][leaving as usize])
}

const GALLERY: [Sound; 9] = [Sound::Clay, Sound::Chime, Sound::Glass, Sound::Marimba, Sound::Harp, Sound::Drops, Sound::Soft, Sound::Retro, Sound::Hologram];

/// A WAV file of 16 bits. The ear hears loudness by its square, and at full volume a card is still a quiet thing.
fn wav(sound: &[[f32; 2]], volume: u32) -> Vec<u8> {
    let gain = (volume.min(100) as f32 / 100.0).powi(2) * 0.7 * i16::MAX as f32;
    let bytes = (sound.len() * 4) as u32;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1u16, 2].map(u16::to_le_bytes).concat());
    out.extend([RATE as u32, RATE as u32 * 4].map(u32::to_le_bytes).concat());
    out.extend([4u16, 16].map(u16::to_le_bytes).concat());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    out.extend(sound.iter().flatten().flat_map(|v| ((v * gain) as i16).to_le_bytes()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shapes_are_those_of_the_sounds() {
        let of = |sound, leaving| {
            // The first second and a bit: all that is heard clearly.
            let s = make(sound, Kind::Generic, leaving);
            let part = (1.1 * RATE) as usize / BARS;
            let loud: [f32; BARS] = std::array::from_fn(|i| s.iter().skip(i * part).take(part).map(|v| v[0].abs()).fold(0.0, f32::max));
            let most = loud.iter().fold(1e-6f32, |a, b| a.max(*b));
            loud.map(|v| ((v / most).sqrt() * 100.0).round() as u8)
        };
        let real = GALLERY.map(|s| [of(s, false), of(s, true)]);
        let near = real.iter().flatten().flatten().zip(SHAPES.iter().flatten().flatten()).all(|(a, b)| a.abs_diff(*b) <= 2);
        assert!(near, "SHAPES must be {real:?}");
    }

    #[test]
    fn every_sound_is_clean_and_short() {
        for sound in GALLERY {
            for kind in [Kind::Keyboard, Kind::Usb] {
                for leaving in [false, true] {
                    let s = make(sound, kind, leaving);
                    let seconds = s.len() as f32 / RATE;
                    assert!((0.4..3.2).contains(&seconds), "{sound:?} lasts {seconds} s");
                    assert!(s.iter().flatten().all(|v| v.is_finite() && v.abs() <= 1.0), "{sound:?}");
                    assert!(s[0][0].abs() < 0.05 && s[s.len() - 1][0].abs() < 0.001, "{sound:?} begins or ends with a jump");
                    let mean = s.iter().map(|v| v[0]).sum::<f32>() / s.len() as f32;
                    assert!(mean.abs() < 0.02, "{sound:?} is off centre: {mean}");
                }
            }
        }
    }

    #[test]
    fn what_is_worn_on_the_ears_chimes() {
        assert_eq!(for_kind(Sound::Auto, Kind::Buds), Sound::Chime);
        assert_eq!(for_kind(Sound::Auto, Kind::Mouse), Sound::Clay);
        assert_eq!(for_kind(Sound::Harp, Kind::Buds), Sound::Harp);
    }

    #[test]
    fn the_file_is_a_whole_wav() {
        let f = wav(&[[1.0, -1.0]; 100], 100);
        assert_eq!((f.len(), &f[..4], &f[36..40]), (444, &b"RIFF"[..], &b"data"[..]));
        assert_eq!(u32::from_le_bytes([f[4], f[5], f[6], f[7]]) as usize, f.len() - 8);
        assert!(wav(&[[1.0, 1.0]], 50)[44..].iter().any(|b| *b != 0));
    }
}
