//! What the speakers play, or the microphone hears, as 48 kHz stereo PCM for
//! the screen recorder. Windows converts from the device's own format.

use std::collections::VecDeque;

use windows::Win32::{
    Media::Audio::{
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
        AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient, WAVEFORMATEX,
        eCapture, eConsole, eRender,
    },
    System::Com::CLSCTX_ALL,
};

pub const RATE: u32 = 48_000;
pub const CHANNELS: u16 = 2;
/// `AUDCLNT_BUFFERFLAGS_SILENT`.
const SILENT: u32 = 0x2;
const WAVE_FORMAT_PCM: u16 = 1;

/// One device being listened to. Dropping it stops the capture.
pub struct Capture {
    client: IAudioClient,
    capture: IAudioCaptureClient,
}

impl Capture {
    /// What the default speakers are playing.
    #[must_use]
    pub fn system() -> Option<Self> {
        Self::open(true)
    }

    /// The default microphone; `None` without one or without permission.
    #[must_use]
    pub fn microphone() -> Option<Self> {
        Self::open(false)
    }

    fn open(loopback: bool) -> Option<Self> {
        let enumerator = crate::audio_devices::device_enumerator()?;
        let block = CHANNELS * 2;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM,
            nChannels: CHANNELS,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * u32::from(block),
            nBlockAlign: block,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut flags =
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if loopback {
            flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
        }
        let flow = if loopback { eRender } else { eCapture };
        // SAFETY: COM calls on the caller's thread; `format` outlives
        // `Initialize`.
        unsafe {
            let device = enumerator.GetDefaultAudioEndpoint(flow, eConsole).ok()?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    flags,
                    10_000_000, // One second, in 100 ns units.
                    0,
                    &raw const format,
                    None,
                )
                .ok()?;
            let capture: IAudioCaptureClient = client.GetService().ok()?;
            client.Start().ok()?;
            Some(Self { client, capture })
        }
    }

    /// Appends everything heard since the last call, interleaved.
    pub fn drain(&self, into: &mut VecDeque<i16>) {
        loop {
            // SAFETY: The buffer is read only between `GetBuffer` and
            // `ReleaseBuffer`, and holds `frames` frames of the format above.
            unsafe {
                if self.capture.GetNextPacketSize().unwrap_or(0) == 0 {
                    return;
                }
                let mut data = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                if self
                    .capture
                    .GetBuffer(&raw mut data, &raw mut frames, &raw mut flags, None, None)
                    .is_err()
                {
                    return;
                }
                let count = frames as usize * usize::from(CHANNELS);
                if flags & SILENT != 0 || data.is_null() {
                    into.extend(std::iter::repeat_n(0, count));
                } else {
                    for i in 0..count {
                        into.push_back(data.cast::<i16>().add(i).read_unaligned());
                    }
                }
                if self.capture.ReleaseBuffer(frames).is_err() {
                    return;
                }
            }
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // SAFETY: Stops the stream this value started.
        let _ = unsafe { self.client.Stop() };
    }
}
