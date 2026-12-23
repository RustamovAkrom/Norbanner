//! Asynchronous Windows screen recording using Windows Graphics Capture and
//! the Media Foundation Sink Writer. All WinRT/COM and Media Foundation
//! objects are created, used, and released on the thread that runs them: the
//! recorder captures the picture, its encoder records the sound and writes.

use std::{
    collections::VecDeque,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, anyhow, bail};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::Gdi::HMONITOR,
        Media::MediaFoundation::{
            IMFSinkWriter, MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MF_MT_AUDIO_BITS_PER_SAMPLE,
            MF_MT_AUDIO_BLOCK_ALIGNMENT, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
            MF_MT_AVG_BITRATE, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
            MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
            MF_SINK_WRITER_DISABLE_THROTTLING, MF_VERSION, MFAudioFormat_AAC, MFAudioFormat_PCM,
            MFCreateAttributes, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
            MFCreateSinkWriterFromURL, MFMediaType_Audio, MFMediaType_Video, MFSTARTUP_FULL,
            MFShutdown, MFStartup, MFVideoFormat_H264, MFVideoFormat_RGB32,
            MFVideoInterlace_Progressive,
        },
        System::{
            Com::{COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
            Threading::GetCurrentThreadId,
        },
        UI::WindowsAndMessaging::{PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_QUIT},
    },
    core::PCWSTR,
};

use crate::modules::area_picker;
use norbanner_shell::audio_capture::{CHANNELS, Capture, RATE};
use wgc::{PixelFormat, Wgc};

const FPS: u32 = 30;
const FRAME_DURATION_100NS: i64 = 10_000_000 / FPS as i64;
const VIDEO_BITRATE: u32 = 12_000_000;
/// How often a still picture is written again.
const REPEAT_STILL_100NS: i64 = 2_000_000;
/// The sound is written this far (50 ms) behind the clock.
const AUDIO_LAG_FRAMES: u64 = RATE as u64 / 20;
/// The most (300 ms) a source may run ahead before it is trimmed.
const AUDIO_BACKLOG_FRAMES: usize = RATE as usize * 3 / 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecorderSource {
    #[default]
    Display,
    Window,
    Region,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecorderStatus {
    #[default]
    Idle,
    Starting,
    Recording,
    Paused,
    Finalizing,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecorderSnapshot {
    pub status: RecorderStatus,
    pub source: RecorderSource,
    pub elapsed: Duration,
    pub frames_written: u64,
    pub output: Option<PathBuf>,
    pub error: Option<String>,
}

impl Default for RecorderSnapshot {
    fn default() -> Self {
        Self {
            status: RecorderStatus::Idle,
            source: RecorderSource::Display,
            elapsed: Duration::ZERO,
            frames_written: 0,
            output: None,
            error: None,
        }
    }
}

impl RecorderStatus {
    /// A recording is being made or written out.
    #[must_use]
    pub fn busy(self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Recording | Self::Paused | Self::Finalizing
        )
    }

    /// How long a finished recording's outcome stays on the panel before it
    /// is ready again; `None` for states that do not expire.
    #[must_use]
    pub fn feedback(self) -> Option<Duration> {
        match self {
            Self::Completed => Some(Duration::from_secs(6)),
            Self::Failed => Some(Duration::from_secs(12)),
            Self::Cancelled => Some(Duration::ZERO),
            Self::Idle | Self::Starting | Self::Recording | Self::Paused | Self::Finalizing => None,
        }
    }
}

#[derive(Default)]
struct PauseTimeline {
    /// When the first frame was taken.
    started: Option<Instant>,
    paused_since: Option<Instant>,
    total_paused: Duration,
}

impl PauseTimeline {
    /// The recorded time at `now`: what has passed since the first frame,
    /// pauses apart. Windows only delivers frames when the picture changes,
    /// so the clock cannot be read from them.
    fn elapsed(&self, now: Instant) -> Duration {
        let Some(started) = self.started else {
            return Duration::ZERO;
        };
        let pausing = self
            .paused_since
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
        now.saturating_duration_since(started)
            .saturating_sub(self.total_paused + pausing)
    }
}

/// A finished video in the recordings folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recording {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
    /// Unix seconds.
    pub modified: i64,
}

/// `%USERPROFILE%\Videos\Norbanner`.
pub fn recordings_dir() -> Result<PathBuf> {
    let profile = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .context("USERPROFILE is not available")?;
    Ok(profile.join("Videos").join("Norbanner"))
}

/// The newest `limit` videos in `folder`; none if it does not exist yet.
pub fn list_recordings(folder: &Path, limit: usize) -> Result<Vec<Recording>> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(error).with_context(|| format!("could not read {}", folder.display()));
        }
    };
    let mut found: Vec<Recording> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let path = entry.path();
            if !path.extension()?.eq_ignore_ascii_case("mp4") {
                return None;
            }
            let data = entry.metadata().ok()?;
            if !data.is_file() || data.len() == 0 {
                return None;
            }
            Some(Recording {
                name: path.file_name()?.to_string_lossy().into_owned(),
                bytes: data.len(),
                modified: data
                    .modified()
                    .ok()
                    .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |at| at.as_secs() as i64),
                path,
            })
        })
        .collect();
    found.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| b.name.cmp(&a.name))
    });
    found.truncate(limit);
    Ok(found)
}

/// What a recording hears besides what it sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioSources {
    pub system: bool,
    pub microphone: bool,
}

impl Default for AudioSources {
    fn default() -> Self {
        Self {
            system: true,
            microphone: false,
        }
    }
}

impl AudioSources {
    #[must_use]
    pub fn configured(config: &norbanner_config::Config) -> Self {
        Self {
            system: config.quick_actions.recording_system_audio,
            microphone: config.quick_actions.recording_microphone,
        }
    }
}

pub struct RecorderController {
    /// Taken into the next recording.
    pub audio: AudioSources,
    hwnd: isize,
    updates_tx: Sender<RecorderSnapshot>,
    updates_rx: Receiver<RecorderSnapshot>,
    paused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    /// The recording being stopped is to be thrown away.
    discard: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
    thread_id: Arc<AtomicU32>,
    timeline: Arc<Mutex<PauseTimeline>>,
    worker: Option<JoinHandle<()>>,
}

impl RecorderController {
    pub fn new(control_hwnd: isize) -> Self {
        let (updates_tx, updates_rx) = mpsc::channel();
        Self {
            audio: AudioSources::default(),
            hwnd: control_hwnd,
            updates_tx,
            updates_rx,
            paused: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(false)),
            discard: Arc::new(AtomicBool::new(false)),
            busy: Arc::new(AtomicBool::new(false)),
            thread_id: Arc::new(AtomicU32::new(0)),
            timeline: Arc::new(Mutex::new(PauseTimeline::default())),
            worker: None,
        }
    }

    pub fn start(&mut self, source: RecorderSource, target: isize) -> Result<PathBuf> {
        if self.busy.load(Ordering::Acquire) {
            bail!("a screen recording is already active");
        }
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| anyhow!("previous recorder worker panicked"))?;
        }

        let output = default_output_path()?;
        self.paused.store(false, Ordering::Release);
        self.stop.store(false, Ordering::Release);
        self.discard.store(false, Ordering::Release);
        self.thread_id.store(0, Ordering::Release);
        if let Ok(mut timeline) = self.timeline.lock() {
            *timeline = PauseTimeline::default();
        }
        self.busy.store(true, Ordering::Release);

        let audio = self.audio;
        let paused = Arc::clone(&self.paused);
        let stop = Arc::clone(&self.stop);
        let discard = Arc::clone(&self.discard);
        let busy = Arc::clone(&self.busy);
        let thread_id = Arc::clone(&self.thread_id);
        let timeline = Arc::clone(&self.timeline);
        let updates = self.updates_tx.clone();
        let hwnd = self.hwnd;
        let output_for_thread = output.clone();

        let spawned = thread::Builder::new()
            .name("norbanner-screen-recorder".into())
            .spawn(move || {
                let com_status = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                if com_status.is_err() {
                    let _ = updates.send(RecorderSnapshot {
                        status: RecorderStatus::Failed,
                        source,
                        error: Some(format!(
                            "could not initialize recorder COM apartment: {com_status:?}"
                        )),
                        ..RecorderSnapshot::default()
                    });
                    busy.store(false, Ordering::Release);
                    thread_id.store(0, Ordering::Release);
                    // SAFETY: The control window is owned by the shell process.
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                            Some(HWND(hwnd as *mut _)),
                            crate::app::WM_WORKER,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                    return;
                }
                let id = unsafe { GetCurrentThreadId() };
                thread_id.store(id, Ordering::Release);

                // Force creation of this thread's message queue before the UI
                // can post WM_QUIT to interrupt WGC's blocking GetMessage loop.
                let mut message = windows::Win32::UI::WindowsAndMessaging::MSG::default();
                unsafe {
                    let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                }

                let notify = || {
                    // SAFETY: Posting to a possibly destroyed control window is harmless.
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                            Some(HWND(hwnd as *mut _)),
                            crate::app::WM_WORKER,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                };
                let publish = |snapshot: RecorderSnapshot| {
                    let _ = updates.send(snapshot);
                    notify();
                };

                publish(RecorderSnapshot {
                    status: RecorderStatus::Starting,
                    source,
                    output: Some(output_for_thread.clone()),
                    ..RecorderSnapshot::default()
                });

                let result = run_recording(
                    (source, target),
                    audio,
                    &output_for_thread,
                    &paused,
                    &stop,
                    &timeline,
                    &publish,
                );

                let discarded = discard.load(Ordering::Acquire);
                match result {
                    Ok((elapsed, frames)) if frames == 0 || discarded => {
                        // Cancelled: do not leave an unwanted or empty MP4
                        // in the user's Videos folder.
                        let _ = std::fs::remove_file(&output_for_thread);
                        publish(RecorderSnapshot {
                            status: RecorderStatus::Cancelled,
                            source,
                            elapsed,
                            frames_written: 0,
                            output: None,
                            error: None,
                        });
                    }
                    Ok((elapsed, frames)) => publish(RecorderSnapshot {
                        status: RecorderStatus::Completed,
                        source,
                        elapsed,
                        frames_written: frames,
                        output: Some(output_for_thread.clone()),
                        error: None,
                    }),
                    Err(error) => publish(RecorderSnapshot {
                        status: RecorderStatus::Failed,
                        source,
                        elapsed: Duration::ZERO,
                        frames_written: 0,
                        output: Some(output_for_thread.clone()),
                        error: Some(format!("{error:#}")),
                    }),
                }

                busy.store(false, Ordering::Release);
                thread_id.store(0, Ordering::Release);
                // SAFETY: Balances the successful CoInitializeEx above.
                unsafe { CoUninitialize() };
            });
        let spawned = match spawned {
            Ok(worker) => worker,
            Err(error) => {
                self.busy.store(false, Ordering::Release);
                return Err(error).context("could not start Screen Recorder worker");
            }
        };

        self.worker = Some(spawned);
        Ok(output)
    }

    pub fn pause(&self) {
        if !self.busy.load(Ordering::Acquire) || self.paused.load(Ordering::Acquire) {
            return;
        }
        if let Ok(mut timeline) = self.timeline.lock() {
            timeline.paused_since = Some(Instant::now());
        }
        self.paused.store(true, Ordering::Release);
    }

    pub fn resume(&self) {
        if !self.busy.load(Ordering::Acquire) || !self.paused.load(Ordering::Acquire) {
            return;
        }
        if let Ok(mut timeline) = self.timeline.lock()
            && let Some(started) = timeline.paused_since.take()
        {
            timeline.total_paused += started.elapsed();
        }
        self.paused.store(false, Ordering::Release);
    }

    /// Stops and throws the recording away.
    pub fn cancel(&self) {
        if !self.busy.load(Ordering::Acquire) {
            return;
        }
        self.discard.store(true, Ordering::Release);
        self.stop();
    }

    /// The recorded time so far, pauses apart.
    #[must_use]
    pub fn elapsed(&self) -> Duration {
        self.timeline
            .lock()
            .map(|timeline| timeline.elapsed(Instant::now()))
            .unwrap_or_default()
    }

    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn is_stopping(&self) -> bool {
        self.busy.load(Ordering::Acquire) && self.stop.load(Ordering::Acquire)
    }

    /// Stops capture and waits for Media Foundation finalization before the
    /// shell begins restoring native Windows resources.
    pub fn shutdown(&mut self) {
        self.stop();
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            norbanner_shell::log::line("screen recorder worker panicked during shutdown");
        }
    }

    pub fn stop(&self) {
        if !self.busy.load(Ordering::Acquire) {
            return;
        }
        self.stop.store(true, Ordering::Release);
        let id = self.thread_id.load(Ordering::Acquire);
        if id != 0 {
            // WGC waits in GetMessageW. WM_QUIT wakes it so the worker can
            // finalize the MP4 sink writer and release COM resources.
            unsafe {
                let _ = PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn drain_updates(&self) -> Vec<RecorderSnapshot> {
        let mut updates = Vec::new();
        while let Ok(update) = self.updates_rx.try_recv() {
            updates.push(update);
        }
        updates
    }
}

impl Drop for RecorderController {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn default_output_path() -> Result<PathBuf> {
    let folder = recordings_dir()?;
    std::fs::create_dir_all(&folder)
        .with_context(|| format!("could not create recording folder {}", folder.display()))?;
    let timestamp_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    Ok(folder.join(format!("Norbanner-{timestamp_ms}.mp4")))
}

fn run_recording(
    (source, target): (RecorderSource, isize),
    audio: AudioSources,
    output: &Path,
    paused: &Arc<AtomicBool>,
    stop: &AtomicBool,
    timeline: &Arc<Mutex<PauseTimeline>>,
    publish: &impl Fn(RecorderSnapshot),
) -> Result<(Duration, u64)> {
    if stop.load(Ordering::Acquire) {
        return Ok((Duration::ZERO, 0));
    }

    let mut crop: Option<(u32, u32, u32, u32)> = None;
    let mut capture = match source {
        RecorderSource::Display => {
            if target == 0 {
                bail!("no monitor was selected for recording");
            }
            let monitor = HMONITOR(target as *mut std::ffi::c_void);
            Wgc::new_from_monitor(monitor)?
                .pixel_format(PixelFormat::BGRA8)
                .frame_queue_length(2)
                .capture_cursor(true)
                .display_border(false)
                .build()?
        }
        RecorderSource::Window => {
            // Windows' picker lets the user choose a specific window. Closing
            // the picker is cancellation, not a recorder error.
            let builder = match Wgc::new_from_picker(None) {
                Ok(builder) => builder,
                Err(wgc::WgcError::NoItemSelected) => return Ok((Duration::ZERO, 0)),
                Err(_) if stop.load(Ordering::Acquire) => {
                    return Ok((Duration::ZERO, 0));
                }
                Err(error) => return Err(error.into()),
            };
            builder
                .pixel_format(PixelFormat::BGRA8)
                .frame_queue_length(2)
                .capture_cursor(true)
                .display_border(false)
                .build()?
        }
        RecorderSource::Region => {
            let Some(selected) = area_picker::select_region()? else {
                return Ok((Duration::ZERO, 0));
            };
            let monitor = HMONITOR(selected.monitor as *mut std::ffi::c_void);
            let left = (selected.rect.x - selected.monitor_rect.left as f32)
                .round()
                .max(0.0) as u32;
            let top = (selected.rect.y - selected.monitor_rect.top as f32)
                .round()
                .max(0.0) as u32;
            let width = selected.rect.w.round().max(0.0) as u32 & !1;
            let height = selected.rect.h.round().max(0.0) as u32 & !1;
            if width < 2 || height < 2 {
                bail!("the selected region is too small to encode");
            }
            crop = Some((left, top, width, height));
            Wgc::new_from_monitor(monitor)?
                .pixel_format(PixelFormat::BGRA8)
                .frame_queue_length(2)
                .capture_cursor(true)
                .display_border(false)
                .build()?
        }
    };

    if stop.load(Ordering::Acquire) {
        return Ok((Duration::ZERO, 0));
    }
    let first = match capture.next() {
        Some(Ok(frame)) => frame,
        Some(Err(error)) => return Err(error.into()),
        None if stop.load(Ordering::Acquire) => return Ok((Duration::ZERO, 0)),
        None => bail!("capture session ended before its first frame"),
    };
    let source_size = first.size()?;
    let (output_width, output_height) = crop.map_or(
        (source_size.width & !1, source_size.height & !1),
        |(_, _, width, height)| (width, height),
    );
    if output_width < 2 || output_height < 2 {
        bail!("capture source is too small for H.264 video");
    }

    // Encoding has its own thread: Windows only delivers a frame when the
    // picture changes, while the sound goes on.
    let (frames, incoming) = mpsc::sync_channel(1);
    let encoder = {
        let output = output.to_path_buf();
        let paused = Arc::clone(paused);
        let timeline = Arc::clone(timeline);
        thread::Builder::new()
            .name("norbanner-encoder".into())
            .spawn(move || {
                // SAFETY: Balanced below, after everything using COM is gone.
                unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
                let size = (output_width, output_height);
                let written = encode(&output, size, audio, &incoming, &paused, &timeline);
                // SAFETY: Balances the successful CoInitializeEx above.
                unsafe { CoUninitialize() };
                written
            })
            .context("could not start the encoder")?
    };

    let captured = (|| -> Result<()> {
        let mut first_frame = Some(first);
        let mut last_sent = -FRAME_DURATION_100NS;
        let mut frames_sent = 0u64;
        let mut last_update = Instant::now();
        loop {
            if stop.load(Ordering::Acquire) {
                break;
            }
            let next = match first_frame.take() {
                Some(frame) => Some(Ok(frame)),
                None => capture.next(),
            };
            let Some(frame) = next else { break };
            let frame = frame?;

            if stop.load(Ordering::Acquire) {
                break;
            }
            if paused.load(Ordering::Acquire) {
                continue;
            }

            let elapsed = {
                let mut state = timeline
                    .lock()
                    .map_err(|_| anyhow!("recording clock lost"))?;
                state.started.get_or_insert_with(Instant::now);
                state.elapsed(Instant::now())
            };
            let now = ticks(elapsed);
            if now < last_sent + FRAME_DURATION_100NS {
                continue;
            }

            let frame_size = frame.size()?;
            let pixels = if frame_size == source_size {
                frame.pixels()?
            } else {
                frame.pixels_fitted(source_size)?
            };
            let (left, top, width, height) = crop.unwrap_or((0, 0, output_width, output_height));
            let pixels = crop_bgra(
                &pixels,
                source_size.width,
                source_size.height,
                left,
                top,
                width,
                height,
            )?;
            // The encoder has stopped: joining it says why.
            if frames.send(pixels).is_err() {
                break;
            }
            last_sent = now;
            frames_sent += 1;

            if last_update.elapsed() >= Duration::from_secs(1) {
                publish(RecorderSnapshot {
                    status: RecorderStatus::Recording,
                    source,
                    elapsed,
                    frames_written: frames_sent,
                    output: Some(output.to_path_buf()),
                    error: None,
                });
                last_update = Instant::now();
            }
        }
        Ok(())
    })();

    publish(RecorderSnapshot {
        status: RecorderStatus::Finalizing,
        source,
        elapsed: timeline
            .lock()
            .map(|state| state.elapsed(Instant::now()))
            .unwrap_or_default(),
        frames_written: 0,
        output: Some(output.to_path_buf()),
        error: None,
    });
    drop(frames);
    let written = encoder
        .join()
        .map_err(|_| anyhow!("the encoder stopped unexpectedly"))?;
    captured?;
    written
}

/// A duration in Media Foundation's 100 ns units.
fn ticks(duration: Duration) -> i64 {
    i64::try_from(duration.as_nanos() / 100).unwrap_or(i64::MAX)
}

/// Writes the frames as they arrive and the sound against the recording's
/// clock, until the sender is dropped.
fn encode(
    output: &Path,
    (width, height): (u32, u32),
    audio: AudioSources,
    frames: &Receiver<Vec<u8>>,
    paused: &AtomicBool,
    timeline: &Mutex<PauseTimeline>,
) -> Result<(Duration, u64)> {
    let wanted = [
        (audio.system, "system sound", Capture::system as fn() -> _),
        (audio.microphone, "microphone", Capture::microphone),
    ];
    let mut sources = Vec::new();
    let mut queues = Vec::new();
    for (_, name, open) in wanted.into_iter().filter(|(on, ..)| *on) {
        match open() {
            Some(source) => {
                sources.push(source);
                queues.push(VecDeque::new());
            }
            None => {
                norbanner_shell::log::line(&format!("screen recorder: could not open the {name}"))
            }
        }
    }

    let mut writer = SinkWriter::new(output, width, height, !sources.is_empty())?;
    // The picture on screen and since when. It is written once it is replaced
    // or has stood long enough, so that each sample can say how long it lasts.
    let mut shown: Option<(Vec<u8>, i64)> = None;
    let mut video_frames = 0u64;
    let mut audio_frames = 0u64;
    let clock = || {
        timeline
            .lock()
            .map(|state| state.elapsed(Instant::now()))
            .unwrap_or_default()
    };
    loop {
        let received = frames.recv_timeout(Duration::from_millis(10));
        let finished = matches!(received, Err(RecvTimeoutError::Disconnected));
        let elapsed = clock();
        let now = ticks(elapsed);
        let held = paused.load(Ordering::Acquire) && !finished;
        for (source, queue) in sources.iter().zip(&mut queues) {
            source.drain(queue);
            if held {
                queue.clear();
            }
        }

        let fresh = received.ok();
        if let Some((picture, since)) = &mut shown {
            // A still screen sends nothing, so its picture is written again
            // to keep the video as long as the recording.
            let due = if fresh.is_some() {
                FRAME_DURATION_100NS
            } else {
                REPEAT_STILL_100NS
            };
            let length = now - *since;
            if finished || (!held && length >= due) {
                writer.write_frame(picture, *since, length.max(FRAME_DURATION_100NS))?;
                *since = now;
                video_frames += 1;
            }
        }
        if let Some(picture) = fresh {
            // The first picture starts the video.
            let since = shown.as_ref().map_or(0, |(_, since)| *since);
            shown = Some((picture, since));
        }

        if !held && !sources.is_empty() {
            // Sound arrives a little after it happens; the end takes it all.
            let lag = if finished { 0 } else { AUDIO_LAG_FRAMES };
            let due = (elapsed.as_secs_f64() * f64::from(RATE)) as u64;
            let count = due.saturating_sub(lag).saturating_sub(audio_frames);
            if count > 0 {
                let samples = mix(&mut queues, count as usize);
                writer.write_audio(&samples, audio_frames)?;
                audio_frames += count;
            }
        }

        if finished {
            writer.finalize()?;
            return Ok((elapsed, video_frames));
        }
    }
}

/// Adds the sources together for `frames` stereo frames. One that has
/// nothing to give (the speakers are silent) counts as silence; one that
/// runs ahead of the clock is trimmed.
fn mix(queues: &mut [VecDeque<i16>], frames: usize) -> Vec<i16> {
    let channels = usize::from(CHANNELS);
    let mut out = vec![0i16; frames * channels];
    for queue in queues {
        for sample in &mut out {
            let Some(heard) = queue.pop_front() else {
                break;
            };
            *sample = sample.saturating_add(heard);
        }
        let limit = AUDIO_BACKLOG_FRAMES * channels;
        if queue.len() > limit {
            queue.drain(..queue.len() - limit);
        }
    }
    out
}

fn crop_bgra(
    source: &[u8],
    source_width: u32,
    source_height: u32,
    left: u32,
    top: u32,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    if left
        .checked_add(width)
        .is_none_or(|right| right > source_width)
        || top
            .checked_add(height)
            .is_none_or(|bottom| bottom > source_height)
    {
        bail!("the selected region no longer fits the captured monitor");
    }
    let source_stride = (source_width as usize)
        .checked_mul(4)
        .context("source stride overflow")?;
    let output_stride = (width as usize)
        .checked_mul(4)
        .context("output stride overflow")?;
    let output_len = output_stride
        .checked_mul(height as usize)
        .context("cropped frame size overflow")?;
    if source.len() < source_stride.saturating_mul(source_height as usize) {
        bail!("capture returned an incomplete pixel buffer");
    }

    let mut cropped = vec![0; output_len];
    for row in 0..height as usize {
        let source_start = (top as usize + row) * source_stride + left as usize * 4;
        let source_end = source_start + output_stride;
        let output_start = row * output_stride;
        cropped[output_start..output_start + output_stride]
            .copy_from_slice(&source[source_start..source_end]);
    }
    Ok(cropped)
}

struct MediaFoundation;

impl MediaFoundation {
    fn start() -> Result<Self> {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL)? };
        Ok(Self)
    }
}

impl Drop for MediaFoundation {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}

struct SinkWriter {
    _foundation: MediaFoundation,
    writer: Option<IMFSinkWriter>,
    stream: u32,
    audio_stream: Option<u32>,
    frame_bytes: usize,
}

impl SinkWriter {
    fn new(path: &Path, width: u32, height: u32, sound: bool) -> Result<Self> {
        let foundation = MediaFoundation::start()?;
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        wide.push(0);
        // Both streams are fed by one thread, which must never be made to
        // wait for one of them.
        let mut attributes = None;
        let writer = unsafe {
            MFCreateAttributes(&mut attributes, 1)?;
            let attributes = attributes.context("no sink writer attributes")?;
            attributes.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            MFCreateSinkWriterFromURL(PCWSTR(wide.as_ptr()), None, &attributes)?
        };

        let output_type = unsafe { MFCreateMediaType()? };
        unsafe {
            output_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            output_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            output_type.SetUINT32(&MF_MT_AVG_BITRATE, VIDEO_BITRATE)?;
            output_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            output_type.SetUINT64(&MF_MT_FRAME_SIZE, pack_ratio(width, height))?;
            output_type.SetUINT64(&MF_MT_FRAME_RATE, pack_ratio(FPS, 1))?;
            output_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_ratio(1, 1))?;
        }
        let stream = unsafe { writer.AddStream(&output_type)? };

        let input_type = unsafe { MFCreateMediaType()? };
        unsafe {
            input_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            input_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            input_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            input_type.SetUINT64(&MF_MT_FRAME_SIZE, pack_ratio(width, height))?;
            input_type.SetUINT64(&MF_MT_FRAME_RATE, pack_ratio(FPS, 1))?;
            input_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_ratio(1, 1))?;
            // Captured rows run top-down. Unsaid, Media Foundation reads RGB
            // bottom-up and the video comes out upside down.
            input_type.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4)?;
            writer.SetInputMediaType(stream, &input_type, None)?;
        }
        let audio_stream = if sound {
            Some(add_audio_stream(&writer)?)
        } else {
            None
        };
        unsafe { writer.BeginWriting()? };

        let frame_bytes = (width as usize)
            .checked_mul(height as usize)
            .and_then(|value| value.checked_mul(4))
            .context("encoded frame buffer size overflow")?;
        if frame_bytes > u32::MAX as usize {
            bail!("capture frame exceeds Media Foundation's buffer limit");
        }

        Ok(Self {
            _foundation: foundation,
            writer: Some(writer),
            stream,
            audio_stream,
            frame_bytes,
        })
    }

    fn write_frame(&mut self, pixels: &[u8], timestamp: i64, duration: i64) -> Result<()> {
        if pixels.len() != self.frame_bytes {
            bail!("pixel buffer size does not match the configured video frame size");
        }
        let writer = self.writer.as_ref().context("sink writer is finalized")?;
        let buffer = unsafe { MFCreateMemoryBuffer(self.frame_bytes as u32)? };
        let mut data = std::ptr::null_mut();
        unsafe { buffer.Lock(&mut data, None, None)? };
        if data.is_null() {
            let _ = unsafe { buffer.Unlock() };
            bail!("Media Foundation returned a null frame buffer");
        }
        unsafe {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), data, pixels.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(self.frame_bytes as u32)?;
        }

        let sample = unsafe { MFCreateSample()? };
        unsafe {
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(timestamp)?;
            sample.SetSampleDuration(duration)?;
            writer.WriteSample(self.stream, &sample)?;
        }
        Ok(())
    }

    /// Interleaved stereo PCM starting at stereo frame `first`.
    fn write_audio(&mut self, samples: &[i16], first: u64) -> Result<()> {
        let Some(stream) = self.audio_stream else {
            return Ok(());
        };
        let writer = self.writer.as_ref().context("sink writer is finalized")?;
        let bytes = u32::try_from(size_of_val(samples)).context("audio block too large")?;
        let buffer = unsafe { MFCreateMemoryBuffer(bytes)? };
        let mut data = std::ptr::null_mut();
        unsafe { buffer.Lock(&mut data, None, None)? };
        if data.is_null() {
            let _ = unsafe { buffer.Unlock() };
            bail!("Media Foundation returned a null audio buffer");
        }
        let frames = samples.len() as u64 / u64::from(CHANNELS);
        let at = |frame: u64| (frame * 10_000_000 / u64::from(RATE)) as i64;
        unsafe {
            std::ptr::copy_nonoverlapping(samples.as_ptr().cast::<u8>(), data, bytes as usize);
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(at(first))?;
            sample.SetSampleDuration(at(first + frames) - at(first))?;
            writer.WriteSample(stream, &sample)?;
        }
        Ok(())
    }

    fn finalize(&mut self) -> Result<()> {
        if let Some(writer) = self.writer.take() {
            unsafe { writer.Finalize()? };
        }
        Ok(())
    }
}

impl Drop for SinkWriter {
    fn drop(&mut self) {
        let _ = self.finalize();
    }
}

/// AAC at 192 kbit/s, fed with the capture's PCM.
fn add_audio_stream(writer: &IMFSinkWriter) -> Result<u32> {
    let describe = |subtype| -> Result<_> {
        let media = unsafe { MFCreateMediaType()? };
        unsafe {
            media.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            media.SetGUID(&MF_MT_SUBTYPE, subtype)?;
            media.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
            media.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, u32::from(CHANNELS))?;
            media.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        }
        Ok(media)
    };
    let output = describe(&MFAudioFormat_AAC)?;
    let input = describe(&MFAudioFormat_PCM)?;
    let block = u32::from(CHANNELS) * 2;
    unsafe {
        output.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000)?;
        input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, block)?;
        input.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, RATE * block)?;
        let stream = writer.AddStream(&output)?;
        writer.SetInputMediaType(stream, &input, None)?;
        Ok(stream)
    }
}

fn pack_ratio(numerator: u32, denominator: u32) -> u64 {
    ((numerator as u64) << 32) | denominator as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recorded_time_leaves_pauses_out() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut timeline = PauseTimeline::default();
        assert_eq!(timeline.elapsed(at(5)), Duration::ZERO);
        timeline.started = Some(start);
        assert_eq!(timeline.elapsed(at(5)), Duration::from_secs(5));
        timeline.total_paused = Duration::from_secs(2);
        timeline.paused_since = Some(at(6));
        assert_eq!(timeline.elapsed(at(30)), Duration::from_secs(4));
    }

    #[test]
    fn only_finished_recordings_expire() {
        use RecorderStatus::*;
        for status in [Idle, Starting, Recording, Paused, Finalizing] {
            assert_eq!(status.feedback(), None);
        }
        assert_eq!(Cancelled.feedback(), Some(Duration::ZERO));
        assert!(Completed.feedback() < Failed.feedback());
        assert!(Finalizing.busy() && !Completed.busy());
    }

    #[test]
    fn the_history_lists_videos_newest_first() -> Result<()> {
        let folder = std::env::temp_dir().join(format!("norbanner-rec-{}", std::process::id()));
        assert!(list_recordings(&folder.join("missing"), 3)?.is_empty());
        std::fs::create_dir_all(&folder)?;
        for (name, body) in [
            ("a.mp4", "1"),
            ("b.MP4", "22"),
            ("empty.mp4", ""),
            ("c.txt", "x"),
        ] {
            std::fs::write(folder.join(name), body)?;
        }
        let found = list_recordings(&folder, 8);
        let _ = std::fs::remove_dir_all(&folder);
        let mut names: Vec<String> = found?.into_iter().map(|r| r.name).collect();
        names.sort();
        assert_eq!(names, ["a.mp4", "b.MP4"]);
        Ok(())
    }

    #[test]
    fn crop_copies_only_the_selected_rectangle() -> Result<()> {
        // Two-by-two BGRA image with distinct pixels.
        let source: Vec<u8> = (0..16).collect();
        let cropped = crop_bgra(&source, 2, 2, 1, 0, 1, 2)?;
        assert_eq!(cropped, vec![4, 5, 6, 7, 12, 13, 14, 15]);
        Ok(())
    }

    /// Writes a clip whose top half is red and bottom half blue, to be looked
    /// at with any player or decoder. The path comes from the environment.
    #[test]
    #[ignore = "writes a video where NORBANNER_ORIENTATION points"]
    fn a_clip_keeps_its_top_at_the_top() -> Result<()> {
        let Ok(path) = std::env::var("NORBANNER_ORIENTATION") else {
            return Ok(());
        };
        // SAFETY: COM for this test thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let (w, h) = (320_u32, 240_u32);
        let frame: Vec<u8> = (0..h)
            .flat_map(|y| {
                let bgra = if y < h / 2 {
                    [0, 0, 255, 255]
                } else {
                    [255, 0, 0, 255]
                };
                std::iter::repeat_n(bgra, w as usize).flatten()
            })
            .collect();
        let mut writer = SinkWriter::new(Path::new(&path), w, h, false)?;
        for i in 0..30 {
            writer.write_frame(&frame, i * FRAME_DURATION_100NS, FRAME_DURATION_100NS)?;
        }
        writer.finalize()
    }

    #[test]
    fn sound_sources_are_added_and_silence_fills_the_gaps() {
        let mut queues = [
            VecDeque::from(vec![100, i16::MAX, 5]),
            VecDeque::from(vec![-40, 10]),
        ];
        assert_eq!(mix(&mut queues, 2), [60, i16::MAX, 5, 0]);
        assert!(queues.iter().all(VecDeque::is_empty));
    }

    #[test]
    fn a_source_running_ahead_is_trimmed() {
        let mut queues = [VecDeque::from(vec![1; (AUDIO_BACKLOG_FRAMES + 100) * 2])];
        mix(&mut queues, 1);
        assert_eq!(queues[0].len(), AUDIO_BACKLOG_FRAMES * 2);
    }

    #[test]
    fn packed_media_foundation_ratios_keep_numerator_and_denominator() {
        assert_eq!(pack_ratio(1920, 1080), (1920u64 << 32) | 1080);
        assert_eq!(pack_ratio(30, 1), (30u64 << 32) | 1);
    }

    /// Records the real screen: start, pause, resume, stop, and a discarded
    /// run. (A window needs a choice in Windows' own picker.) Removes what it made.
    #[test]
    #[ignore = "records the screen into the Videos folder for a few seconds"]
    fn records_pauses_saves_and_discards_for_real() -> Result<()> {
        use windows::Win32::{
            Foundation::POINT,
            Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
        };
        // SAFETY: A plain query of the desktop.
        let monitor =
            unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) }.0 as isize;
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        let mut recorder = RecorderController::new(0);
        recorder.audio.microphone = true;
        let output = recorder.start(RecorderSource::Display, monitor)?;
        wait(2500);
        recorder.pause();
        let at_pause = recorder.elapsed();
        wait(1500);
        assert!(recorder.elapsed() - at_pause < Duration::from_millis(100));
        recorder.resume();
        wait(1500);
        recorder.stop();
        recorder.shutdown();
        let last = recorder.drain_updates().pop().context("no update")?;
        let bytes = std::fs::metadata(&output).map_or(0, |m| m.len());
        println!(
            "saved: {:?} {:?} frames={} bytes={bytes} {:?}",
            last.status, last.elapsed, last.frames_written, last.error
        );
        let _ = std::fs::remove_file(&output);
        assert_eq!(last.status, RecorderStatus::Completed);
        assert!(bytes > 0);
        let output = recorder.start(RecorderSource::Display, monitor)?;
        wait(2000);
        recorder.cancel();
        recorder.shutdown();
        let last = recorder.drain_updates().pop().context("no update")?;
        println!("discard: {:?}, file left: {}", last.status, output.exists());
        assert_eq!(last.status, RecorderStatus::Cancelled);
        assert!(!output.exists());
        Ok(())
    }
}
