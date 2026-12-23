//! What the speakers play, as the music visualizers need it: the loudness,
//! the spectrum in bands (low to high) and the waveform, plus a beat that
//! jumps on each kick. Read from the default output through WASAPI
//! loopback (what Windows mixes for the speakers, nothing recorded), on a
//! thread that only runs while a visualizer is on and music plays.

use std::{
    f32::consts::PI,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use windows::Win32::{
    Media::Audio::{
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, IAudioCaptureClient, IAudioClient,
        IMMDeviceEnumerator, eConsole, eRender,
    },
    System::Com::{CLSCTX_ALL, CoTaskMemFree},
};

/// Bands in [`Frame::bands`].
pub const BANDS: usize = 96;
/// Points in [`Frame::wave`].
pub const WAVE: usize = 128;
/// Samples each analysis looks at (a power of two): the low notes need a
/// long look to be told apart.
const WINDOW: usize = 2048;
/// The latest of them, for the loudness and the waveform.
const LATEST: usize = 1024;
/// From one look to the next.
const EVERY: Duration = Duration::from_millis(30);
/// Looks a peak stays up before it falls.
const HOLD: u8 = 10;

/// One look at the sound.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// Loudness, 0–1, smoothed.
    pub level: f32,
    /// The spectrum, low to high on a logarithmic scale, each 0–1:
    /// quick to rise, slower to fall, as a meter.
    pub bands: [f32; BANDS],
    /// The highest each band has been: it stays a moment, then falls.
    pub peaks: [f32; BANDS],
    /// How high the loudest band gets lately, to fill the same room at any
    /// volume.
    pub top: f32,
    /// The waveform of the latest moment, −1–1.
    pub wave: [f32; WAVE],
    /// How strongly somebody sings or speaks, 0–1, syllable by syllable.
    pub voice: f32,
    /// How clear that voice is: 0 a dark vowel (o, u), 1 a clear one (i, e).
    pub wide: f32,
    /// Jumps to 1 on a beat (a kick in the low end) and falls away.
    pub beat: f32,
    /// How many hits there have been: anything that starts or suddenly gets
    /// louder, in the low notes, the middle or the highs.
    pub hits: u32,
    /// How strong the last one was, 0–1.
    pub hit: f32,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            level: 0.0,
            bands: [0.0; BANDS],
            peaks: [0.0; BANDS],
            top: 0.0,
            wave: [0.0; WAVE],
            voice: 0.0,
            wide: 0.5,
            beat: 0.0,
            hits: 0,
            hit: 0.0,
        }
    }
}

impl Frame {
    /// This look on its way to `next`, `amount` (0–1) of it.
    fn towards(&self, next: &Self, amount: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * amount;
        let mut out = *next;
        out.level = mix(self.level, next.level);
        out.beat = mix(self.beat, next.beat);
        out.voice = mix(self.voice, next.voice);
        out.wide = mix(self.wide, next.wide);
        out.top = mix(self.top, next.top);
        for (out, before) in out.bands.iter_mut().zip(&self.bands) {
            *out = mix(*before, *out);
        }
        for (out, before) in out.peaks.iter_mut().zip(&self.peaks) {
            *out = mix(*before, *out);
        }
        out
    }
}

/// The last two looks, and when the latest was taken.
struct Looks {
    before: Frame,
    latest: Frame,
    at: Instant,
}

/// The running analysis; stops when dropped.
pub struct Spectrum {
    looks: Arc<Mutex<Looks>>,
    stop: Arc<AtomicBool>,
}

impl Spectrum {
    #[must_use]
    pub fn start() -> Self {
        let looks = Arc::new(Mutex::new(Looks {
            before: Frame::default(),
            latest: Frame::default(),
            at: Instant::now(),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        {
            let (looks, stop) = (looks.clone(), stop.clone());
            let _ = thread::Builder::new()
                .name("norbanner-spectrum".into())
                .spawn(move || {
                    // The speakers change (headphones, Bluetooth) and a
                    // device can be lost: listen to whatever is default now.
                    while !stop.load(Ordering::Relaxed) {
                        let _ = listen(&looks, &stop);
                        if let Ok(mut shared) = looks.lock() {
                            shared.before = Frame::default();
                            shared.latest = Frame::default();
                        }
                        thread::sleep(Duration::from_millis(500));
                    }
                });
        }
        Self { looks, stop }
    }

    /// The sound at `now`, between the last two looks: it moves smoothly
    /// however often it is drawn.
    #[must_use]
    pub fn frame(&self, now: Instant) -> Frame {
        let Ok(looks) = self.looks.lock() else {
            return Frame::default();
        };
        let since = now.saturating_duration_since(looks.at).as_secs_f32();
        let amount = (since / EVERY.as_secs_f32()).min(1.0);
        looks.before.towards(&looks.latest, amount)
    }
}

impl Drop for Spectrum {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// In-place radix-2 FFT of `re`/`im` (length a power of two), with the
/// `turns` of that length (see [`turns`]).
fn fft(re: &mut [f32], im: &mut [f32], turns: &[(f32, f32)]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let step = n / len;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (c_re, c_im) = turns[k * step];
                let (a, b) = (start + k, start + k + len / 2);
                let t_re = re[b] * c_re - im[b] * c_im;
                let t_im = re[b] * c_im + im[b] * c_re;
                re[b] = re[a] - t_re;
                im[b] = im[a] - t_im;
                re[a] += t_re;
                im[a] += t_im;
            }
        }
        len <<= 1;
    }
}

/// The turns an FFT of `n` samples makes, once for all of them.
fn turns(n: usize) -> Vec<(f32, f32)> {
    (0..n / 2)
        .map(|k| {
            let (sin, cos) = (-2.0 * PI * k as f32 / n as f32).sin_cos();
            (cos, sin)
        })
        .collect()
}

/// Where a band is among the FFT's bins.
struct Band {
    /// Narrower than a bin, in the low end: this far along them.
    between: Option<f32>,
    first: usize,
    last: usize,
    /// Decibels it is lifted: music gets softer towards the highs.
    lift: f32,
    /// It counts for the beat.
    bass: bool,
    /// Its middle, in hertz.
    hz: f32,
}

fn bands(rate: f32) -> Vec<Band> {
    let bin_hz = rate / WINDOW as f32;
    let (low, high) = (40.0_f32, 16_000.0_f32.min(rate / 2.0));
    (0..BANDS)
        .map(|k| {
            let at = |k: f32| low * (high / low).powf(k / BANDS as f32);
            let (from, middle, to) = (at(k as f32), at(k as f32 + 0.5), at(k as f32 + 1.0));
            let first = ((from / bin_hz) as usize).clamp(1, WINDOW / 2 - 1);
            Band {
                between: (to - from < bin_hz * 1.5)
                    .then(|| (middle / bin_hz).min((WINDOW / 2 - 2) as f32)),
                first,
                last: ((to / bin_hz) as usize).clamp(first + 1, WINDOW / 2),
                lift: (1.5 * (middle / 1000.0).log2()).clamp(-6.0, 6.0),
                bass: to <= 150.0,
                hz: middle,
            }
        })
        .collect()
}

/// What sounds in a voice's range, in one look.
#[derive(Default)]
struct Voice {
    /// The sum and the number of bands of its lower part and its upper one.
    dark: (f32, f32),
    clear: (f32, f32),
    most: f32,
}

impl Voice {
    fn hear(&mut self, hz: f32, value: f32) {
        let part = match hz {
            250.0..900.0 => &mut self.dark,
            900.0..3400.0 => &mut self.clear,
            _ => return,
        };
        part.0 += value;
        part.1 += 1.0;
        self.most = self.most.max(value);
    }

    /// How much of a voice there is, and how much more there is of its upper
    /// part than of its lower one. A voice comes and
    /// goes with its syllables and has a few strong tones: what stays the
    /// same, or sounds alike everywhere (a snare, the wind), counts less.
    fn said(&self, (least, top): &mut (f32, f32)) -> (f32, f32) {
        let (dark, clear) = (
            self.dark.0 / self.dark.1.max(1.0),
            self.clear.0 / self.clear.1.max(1.0),
        );
        let now = (self.dark.0 + self.clear.0) / (self.dark.1 + self.clear.1).max(1.0);
        if *top < 0.05 {
            (*least, *top) = (now * 0.7, now);
        }
        *least += (now - *least) * if now < *least { 0.3 } else { 0.012 };
        *top += (now - *top) * if now > *top { 0.3 } else { 0.015 };
        let room = (*top - *least).max(0.11);
        let tones = ((self.most - now) / 0.16).clamp(0.35, 1.0);
        let heard = (self.most * 4.0 - 0.6).clamp(0.0, 1.0);
        let open = ((now - *least) / room).clamp(0.0, 1.0) * tones * heard;
        (open, clear - dark)
    }
}

/// The parts of the sound a hit is looked for in: up to each of these hertz,
/// and what is above.
const PARTS: [f32; 3] = [150.0, 600.0, 3500.0];
/// Looks from one hit to the next, at least.
const HIT_APART: u8 = 3;

/// Tells when something starts to sound, or gets louder all at once, in any
/// part of the sound: each is weighed against how much it moves lately, so a
/// soft song has its hits as a loud one does.
#[derive(Default)]
struct Hits {
    /// How strong each band was in the look before.
    before: Vec<f32>,
    /// How much each part rises lately.
    usual: [f32; PARTS.len() + 1],
    wait: u8,
}

impl Hits {
    /// The strength (0–1) of the hit in this look, whose bands are `now`.
    fn hear(&mut self, now: &[f32], bands: &[Band]) -> Option<f32> {
        self.before.resize(now.len(), 0.0);
        let mut rises = [(0.0_f32, 0.0_f32); PARTS.len() + 1];
        for ((now, before), band) in now.iter().zip(&mut self.before).zip(bands) {
            let part = &mut rises[PARTS.iter().take_while(|top| band.hz > **top).count()];
            // What can hardly be heard does not count.
            part.0 += (now - before.max(0.07)).max(0.0);
            part.1 += 1.0;
            *before = *now;
        }
        let (mut most, mut parts, mut low) = (0.0_f32, 0, false);
        for (n, ((sum, count), usual)) in rises.iter().zip(&mut self.usual).enumerate() {
            let rise = sum / count.max(1.0);
            let over = rise / (*usual * 1.35 + 0.012);
            if over > 1.0 {
                most = most.max(over);
                parts += 1;
                low |= n == 0;
            }
            *usual += (rise - *usual) * 0.06;
        }
        self.wait = self.wait.saturating_sub(1);
        if parts == 0 || self.wait > 0 {
            return None;
        }
        self.wait = HIT_APART;
        let whole = if low || parts > 1 { 0.75 } else { 0.4 };
        Some((whole + (most - 1.0) * 0.25).min(1.0))
    }
}

/// What the analysis keeps between looks.
struct Analysis {
    window: Vec<f32>,
    turns: Vec<(f32, f32)>,
    bands: Vec<Band>,
    /// Where each look is worked out.
    re: Vec<f32>,
    im: Vec<f32>,
    /// Looks each peak still stays up.
    holds: [u8; BANDS],
    /// The latest samples, oldest first.
    samples: Vec<f32>,
    frame: Frame,
    /// The least and the most the voice's range has had lately: a voice
    /// goes from one to the other with every syllable.
    voice_range: (f32, f32),
    /// How clear what plays usually is: each vowel is told against it.
    clearness: f32,
    /// The low end's recent average, for the beat.
    bass_average: f32,
    /// Each band's strength in this look, as it is.
    raw: Vec<f32>,
    hits: Hits,
}

impl Analysis {
    fn new(rate: f32) -> Self {
        Self {
            window: (0..WINDOW)
                .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / (WINDOW - 1) as f32).cos())
                .collect(),
            turns: turns(WINDOW),
            bands: bands(rate),
            re: vec![0.0; WINDOW],
            im: vec![0.0; WINDOW],
            holds: [0; BANDS],
            samples: vec![0.0; WINDOW],
            frame: Frame::default(),
            voice_range: (0.0, 0.0),
            clearness: 0.0,
            bass_average: 0.0,
            raw: Vec::with_capacity(BANDS),
            hits: Hits::default(),
        }
    }

    fn push(&mut self, mono: &[f32]) {
        self.samples.extend_from_slice(mono);
        let extra = self.samples.len().saturating_sub(WINDOW);
        self.samples.drain(..extra);
    }

    /// Looks at the latest window; `heard` false fades everything out.
    fn look(&mut self, heard: bool) -> Frame {
        let f = &mut self.frame;
        if !heard {
            // What comes after a silence starts.
            self.hits.before.fill(0.0);
            f.level *= 0.85;
            f.beat *= 0.85;
            f.voice *= 0.8;
            for b in f.bands.iter_mut().chain(&mut f.peaks) {
                *b *= 0.85;
            }
            for w in &mut f.wave {
                *w *= 0.8;
            }
            return *f;
        }
        let whole = &self.samples[self.samples.len() - WINDOW..];
        let latest = &whole[WINDOW - LATEST..];
        // Loudness.
        let rms = (latest.iter().map(|s| s * s).sum::<f32>() / LATEST as f32).sqrt();
        let level = (rms * 3.2).min(1.0);
        f.level = if level > f.level {
            level
        } else {
            f.level * 0.9 + level * 0.1
        };
        // The waveform: the latest moment, evenly picked.
        let step = LATEST / WAVE;
        for (i, w) in f.wave.iter_mut().enumerate() {
            *w = latest[i * step].clamp(-1.0, 1.0);
        }
        // The spectrum.
        for ((re, s), w) in self.re.iter_mut().zip(whole).zip(&self.window) {
            *re = s * w;
        }
        self.im.fill(0.0);
        fft(&mut self.re, &mut self.im, &self.turns);
        let (re, im) = (&self.re, &self.im);
        let strength = |i: usize| re[i].hypot(im[i]);
        let (mut bass, mut lows, mut most) = (0.0_f32, 0.0_f32, 0.0_f32);
        let mut voice = Voice::default();
        self.raw.clear();
        for (k, band) in self.bands.iter().enumerate() {
            let energy = match band.between {
                Some(at) => {
                    let (i, part) = (at as usize, at.fract());
                    strength(i) * (1.0 - part) + strength(i + 1) * part
                }
                None => (band.first..band.last).map(strength).fold(0.0, f32::max),
            };
            // To decibels, then 0–1 over a 60 dB range.
            let db = 20.0 * (energy / (WINDOW as f32 / 4.0)).max(1e-6).log10();
            let scale = |db: f32| ((db + 62.0) / 58.0).clamp(0.0, 1.0);
            // Only where there is sound: silence is not lifted.
            let value = scale(db + band.lift * scale(db));
            voice.hear(band.hz, scale(db));
            self.raw.push(scale(db));
            let shown = &mut f.bands[k];
            *shown = if value > *shown {
                *shown * 0.3 + value * 0.7
            } else {
                *shown * 0.82 + value * 0.18
            };
            most = most.max(*shown);
            let peak = &mut f.peaks[k];
            if *shown >= *peak {
                *peak = *shown;
                self.holds[k] = HOLD;
            } else if self.holds[k] > 0 {
                self.holds[k] -= 1;
            } else {
                *peak = (*peak - 0.025).max(*shown);
            }
            if band.bass {
                bass += scale(db);
                lows += 1.0;
            }
        }
        // Quick to follow a louder song, slow to give way to a soft part.
        f.top += (most - f.top) * if most > f.top { 0.25 } else { 0.012 };
        let (open, clear) = voice.said(&mut self.voice_range);
        f.voice += (open - f.voice) * if open > f.voice { 0.7 } else { 0.45 };
        // Only while there is a voice: a silence says nothing of its vowels.
        if open > 0.2 {
            self.clearness += (clear - self.clearness) * 0.02;
            let wide = (0.5 + (clear - self.clearness) * 4.0).clamp(0.0, 1.0);
            f.wide += (wide - f.wide) * 0.4;
        }
        // The low end as ten bands, whatever they are.
        let bass = bass / lows.max(1.0) * 10.0;
        // A beat: the low end jumping well above its recent average.
        if bass > self.bass_average * 1.35 && bass > 0.6 && f.beat < 0.5 {
            f.beat = 1.0;
        } else {
            f.beat *= 0.86;
        }
        self.bass_average = self.bass_average * 0.92 + bass * 0.08;
        if let Some(strength) = self.hits.hear(&self.raw, &self.bands) {
            f.hits = f.hits.wrapping_add(1);
            f.hit = strength;
        }
        *f
    }
}

/// The id of the default output, to notice it changing.
fn default_output(enumerator: &IMMDeviceEnumerator) -> Option<String> {
    // SAFETY: A query on a live enumerator; the string is freed once copied.
    unsafe {
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let raw = device.GetId().ok()?;
        let id = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0.cast_const().cast()));
        id
    }
}

/// Listens to the default output until `stop`, or until it is another one or
/// is lost, keeping the latest looks.
fn listen(looks: &Mutex<Looks>, stop: &AtomicBool) -> Option<()> {
    let enumerator = crate::audio_devices::device_enumerator()?;
    let heard_on = default_output(&enumerator);
    let mut looked = Instant::now();
    // SAFETY: Shared-mode loopback capture on objects created here; each
    // packet is read within its GetBuffer/ReleaseBuffer pair and its length
    // comes from Windows; the mix format is freed once read.
    unsafe {
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;
        let format = client.GetMixFormat().ok()?;
        let sample = crate::audio_devices::sample_of(&*format);
        let channels = usize::from((*format).nChannels.max(1));
        let rate = (*format).nSamplesPerSec as f32;
        let initialized = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            1_000_000, // 100 ms, in 100 ns units.
            0,
            format,
            None,
        );
        CoTaskMemFree(Some(format as *const std::ffi::c_void));
        initialized.ok()?;
        let capture: IAudioCaptureClient = client.GetService().ok()?;
        client.Start().ok()?;
        let mut analysis = Analysis::new(rate.max(8000.0));
        let mut mono = Vec::new();
        while !stop.load(Ordering::Relaxed) {
            thread::sleep(EVERY);
            if looked.elapsed() >= Duration::from_secs(1) {
                looked = Instant::now();
                if default_output(&enumerator) != heard_on {
                    break;
                }
            }
            let mut heard = false;
            loop {
                // An error: the device is gone.
                let packet = capture.GetNextPacketSize().ok()?;
                if packet == 0 {
                    break;
                }
                let mut data = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                if capture
                    .GetBuffer(&raw mut data, &raw mut frames, &raw mut flags, None, None)
                    .is_err()
                {
                    break;
                }
                // AUDCLNT_BUFFERFLAGS_SILENT: the data is to be read as silence.
                if flags & 0x2 == 0 && !data.is_null() {
                    mono.clear();
                    let count = frames as usize * channels;
                    crate::audio_devices::mix_down(sample, data, count, channels, &mut mono);
                    analysis.push(&mono);
                    heard = true;
                }
                let _ = capture.ReleaseBuffer(frames);
            }
            let look = analysis.look(heard);
            if let Ok(mut looks) = looks.lock() {
                looks.before = looks.latest;
                looks.latest = look;
                looks.at = Instant::now();
            }
        }
        let _ = client.Stop();
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lights_its_band() {
        let rate = 48_000.0;
        let mut analysis = Analysis::new(rate);
        let tone: Vec<f32> = (0..WINDOW * 2)
            .map(|i| (2.0 * PI * 1000.0 * i as f32 / rate).sin() * 0.5)
            .collect();
        analysis.push(&tone);
        let mut frame = analysis.look(true);
        for _ in 0..6 {
            frame = analysis.look(true);
        }
        let loudest = frame
            .bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, _)| i)
            .unwrap_or(0);
        // 1 kHz sits about 58 % up a 40 Hz – 16 kHz log scale.
        let expected =
            (BANDS as f32 * (1000.0_f32 / 40.0).ln() / (16_000.0_f32 / 40.0).ln()) as usize;
        assert!(loudest.abs_diff(expected) <= 1, "{loudest} vs {expected}");
        assert!(frame.level > 0.5);
    }

    /// Every band against a plain sum, so the quick one stays right.
    #[test]
    fn the_quick_transform_is_right() {
        let n = 64;
        let signal: Vec<f32> = (0..n)
            .map(|i| (i as f32 * 0.7).sin() + 0.3 * (i as f32 * 2.1).cos())
            .collect();
        let (mut re, mut im) = (signal.clone(), vec![0.0; n]);
        fft(&mut re, &mut im, &turns(n));
        for k in 0..n {
            let (mut a, mut b) = (0.0_f32, 0.0_f32);
            for (i, s) in signal.iter().enumerate() {
                let angle = -2.0 * PI * (i * k) as f32 / n as f32;
                a += s * angle.cos();
                b += s * angle.sin();
            }
            assert!((a - re[k]).abs() < 0.01 && (b - im[k]).abs() < 0.01);
        }
    }

    #[test]
    fn low_notes_are_told_apart() {
        let rate = 48_000.0;
        let loudest = |hz: f32| {
            let mut analysis = Analysis::new(rate);
            let tone: Vec<f32> = (0..WINDOW)
                .map(|i| (2.0 * PI * hz * i as f32 / rate).sin() * 0.3)
                .collect();
            analysis.push(&tone);
            let bands = analysis.look(true).bands;
            (0..BANDS)
                .max_by(|&a, &b| bands[a].total_cmp(&bands[b]))
                .unwrap_or(0)
        };
        let (a, b, c) = (loudest(60.0), loudest(90.0), loudest(140.0));
        assert!(a < b && b < c, "{a} {b} {c}");
    }

    /// Words, as tones that come and go, move it; a steady note or a deep
    /// one does not.
    #[test]
    fn a_voice_is_told_from_the_rest() {
        let rate = 48_000.0;
        let hop = (rate * EVERY.as_secs_f32()) as usize;
        let swing = |tones: &[f32], words: bool| {
            let mut analysis = Analysis::new(rate);
            let (mut least, mut most) = (1.0_f32, 0.0_f32);
            for look in 0..200 {
                let sound: Vec<f32> = (0..hop)
                    .map(|i| {
                        let t = (look * hop + i) as f32 / rate;
                        let loud = if words {
                            (2.0 * PI * 3.0 * t).sin().max(0.0).powi(2) + 0.02
                        } else {
                            1.0
                        };
                        let sum: f32 = tones.iter().map(|hz| (2.0 * PI * hz * t).sin()).sum();
                        sum * loud * 0.15
                    })
                    .collect();
                analysis.push(&sound);
                let voice = analysis.look(true).voice;
                if look > 100 {
                    least = least.min(voice);
                    most = most.max(voice);
                }
            }
            (least, most)
        };
        let (closed, open) = swing(&[400.0, 800.0, 1200.0, 2400.0], true);
        assert!(open > 0.6 && closed < 0.35, "words: {closed}–{open}");
        let (_, steady) = swing(&[400.0, 800.0, 1200.0, 2400.0], false);
        assert!(steady < 0.8 * open, "steady: {steady}");
        let (_, deep) = swing(&[50.0], true);
        assert!(deep < 0.4, "deep: {deep}");
    }

    /// The seconds at which `sound` (of a moment, in seconds) has its hits.
    fn hits_in(seconds: f32, sound: impl Fn(f32) -> f32) -> Vec<(f32, f32)> {
        let rate = 48_000.0;
        let hop = (rate * EVERY.as_secs_f32()) as usize;
        let mut analysis = Analysis::new(rate);
        let (mut found, mut last) = (Vec::new(), 0);
        for look in 0..(seconds / EVERY.as_secs_f32()) as usize {
            let part: Vec<f32> = (0..hop)
                .map(|i| sound((look * hop + i) as f32 / rate))
                .collect();
            analysis.push(&part);
            let frame = analysis.look(true);
            if frame.hits != last {
                last = frame.hits;
                found.push(((look + 1) as f32 * EVERY.as_secs_f32(), frame.hit));
            }
        }
        found
    }

    /// Kicks, a snare and hats over a chord that never stops, loud or soft:
    /// each is heard within two looks.
    #[test]
    fn every_hit_is_heard_whatever_its_pitch() {
        let tone = |hz: f32, t: f32| (2.0 * PI * hz * t).sin();
        // Something struck every `every` seconds, from `from` on.
        let struck = |t: f32, every: f32, from: f32| {
            let since = (t - from).rem_euclid(every);
            if t < from { 0.0 } else { (-since * 18.0).exp() }
        };
        for loud in [1.0_f32, 0.08] {
            let song = |t: f32| {
                let chord = 0.08 * (tone(220.0, t) + tone(277.0, t) + tone(330.0, t));
                let kick = 0.5 * struck(t, 1.0, 1.0) * tone(60.0, t);
                let snare = 0.12
                    * struck(t, 1.0, 1.5)
                    * (0..14)
                        .map(|n| tone(900.0 + 173.0 * n as f32, t))
                        .sum::<f32>();
                let hat = 0.05
                    * struck(t, 0.5, 1.25)
                    * (0..14)
                        .map(|n| tone(7000.0 + 411.0 * n as f32, t))
                        .sum::<f32>();
                loud * (chord + kick + snare + hat)
            };
            let found = hits_in(6.0, song);
            for n in 4..23 {
                let at = n as f32 * 0.25;
                assert!(
                    found.iter().any(|(t, _)| (0.0..0.075).contains(&(t - at))),
                    "none at {at} (loudness {loud}): {found:?}"
                );
            }
            assert!(found.len() < 30, "too many: {found:?}");
        }
    }

    #[test]
    fn a_steady_sound_has_no_hits() {
        let found = hits_in(4.0, |t| {
            0.2 * ((2.0 * PI * 220.0 * t).sin() + (2.0 * PI * 1310.0 * t).sin())
        });
        assert!(found.iter().all(|(t, _)| *t < 0.2), "{found:?}");
    }

    /// Counts the hits of what plays now, for eight seconds.
    #[test]
    #[ignore = "listens to what the speakers play"]
    fn hits_of_what_plays() {
        let sound = Spectrum::start();
        let began = Instant::now();
        let (mut hits, mut strong, mut kicks) = (0, 0, 0);
        let (mut last, mut beat) = (0, 0.0);
        while began.elapsed() < Duration::from_secs(8) {
            thread::sleep(Duration::from_millis(15));
            let frame = sound.frame(Instant::now());
            if frame.hits != last {
                last = frame.hits;
                hits += 1;
                strong += u32::from(frame.hit >= 0.75);
            }
            kicks += u32::from(frame.beat > 0.5 && beat <= 0.5);
            beat = frame.beat;
        }
        println!("hits {hits}, strong {strong}; kicks as before {kicks}");
    }

    /// "o, e, o, e": the mouth rounds and stretches with them.
    #[test]
    fn vowels_are_told_apart() {
        let rate = 48_000.0;
        let hop = (rate * EVERY.as_secs_f32()) as usize;
        let mut analysis = Analysis::new(rate);
        let (mut dark, mut clear) = (Vec::new(), Vec::new());
        for look in 0..300 {
            // Half a second each.
            let (bright, within) = ((look / 16) % 2 == 1, look % 16);
            let sound: Vec<f32> = (0..hop)
                .map(|i| {
                    let t = (look * hop + i) as f32 / rate;
                    let tone = |hz: f32| (2.0 * PI * hz * t).sin();
                    let loud = 0.1 + 0.9 * (PI * within as f32 / 16.0).sin();
                    let (low, high) = if bright { (0.4, 0.5) } else { (1.0, 0.03) };
                    let vowel =
                        low * (tone(400.0) + tone(700.0)) + high * (tone(1900.0) + tone(2500.0));
                    vowel * loud * 0.12
                })
                .collect();
            analysis.push(&sound);
            let wide = analysis.look(true).wide;
            if look > 120 && within == 10 {
                if bright {
                    clear.push(wide);
                } else {
                    dark.push(wide);
                }
            }
        }
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let (dark, clear) = (mean(&dark), mean(&clear));
        assert!(clear > dark + 0.4, "o {dark}, e {clear}");
    }

    #[test]
    fn peaks_wait_then_fall() {
        let rate = 48_000.0;
        let mut analysis = Analysis::new(rate);
        let tone: Vec<f32> = (0..WINDOW)
            .map(|i| (2.0 * PI * 1000.0 * i as f32 / rate).sin() * 0.5)
            .collect();
        analysis.push(&tone);
        let k = BANDS * 54 / 100;
        let up = analysis.look(true).peaks[k];
        analysis.push(&vec![0.0; WINDOW]);
        let soon = analysis.look(true);
        assert!(soon.peaks[k] >= up && soon.bands[k] < up);
        for _ in 0..60 {
            analysis.look(true);
        }
        assert!(analysis.look(true).peaks[k] < up * 0.5);
    }
}
