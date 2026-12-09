//! A Files audition streams decoded PCM to the master bus without moving the song transport.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use komponist_audiofile::{AudioFile, AudioFileError, FilePool, PoolFile, StreamResampler};
use rtrb::{Consumer, Producer, RingBuffer};

/// The reader's input buffer in source frames.
const DECODE_FRAMES: usize = 2048;
/// One second of stereo read-ahead at the engine rate.
const BUFFER_SECONDS: usize = 1;

#[derive(Debug)]
struct Status {
    source: OnceLock<Arc<PoolFile>>,
    sample_rate: u32,
    played: AtomicU64,
    stopped: AtomicBool,
    failed: AtomicBool,
}

/// Read-only progress and waveform source for the host, with an immediate cancellation signal.
#[derive(Debug)]
pub struct FilePreviewStatus(Arc<Status>);

impl FilePreviewStatus {
    /// True during loading and playback.
    pub fn active(&self) -> bool {
        !self.0.stopped.load(Ordering::Acquire)
    }

    /// The file could not be opened or decoded.
    pub fn failed(&self) -> bool {
        self.0.failed.load(Ordering::Relaxed)
    }

    /// The pool entry used for the waveform, once the worker has opened it.
    pub fn source(&self) -> Option<&Arc<PoolFile>> {
        self.0.source.get()
    }

    /// Position in seconds, based on the frames mixed by the callback.
    pub fn position(&self) -> f64 {
        self.0.played.load(Ordering::Relaxed) as f64 / f64::from(self.0.sample_rate)
    }

    /// Stop at the next callback even if its command queue is full.
    pub fn stop(&self) {
        self.0.stopped.store(true, Ordering::Release);
    }
}

/// Engine endpoint. Opening the file, resampling, and dropping the buffers happen off the callback.
pub struct FilePreview {
    pcm: Consumer<[f32; 2]>,
    status: Arc<Status>,
}

impl FilePreview {
    /// Spawn the decoder. The resolver runs on the worker, where it may perform filesystem I/O.
    pub fn start(
        resolve: impl FnOnce() -> PathBuf + Send + 'static,
        sample_rate: u32,
    ) -> std::io::Result<(Self, FilePreviewStatus)> {
        let (pcm_tx, pcm) = RingBuffer::new(sample_rate as usize * BUFFER_SECONDS);
        let status = Arc::new(Status {
            source: OnceLock::new(),
            sample_rate,
            played: AtomicU64::new(0),
            stopped: AtomicBool::new(false),
            failed: AtomicBool::new(false),
        });
        let worker_status = Arc::clone(&status);
        std::thread::Builder::new()
            .name("files-preview".into())
            .spawn(move || {
                if stream(&resolve(), pcm_tx, &worker_status).is_err() {
                    worker_status.failed.store(true, Ordering::Relaxed);
                    worker_status.stopped.store(true, Ordering::Release);
                }
            })?;
        let endpoint = Self {
            pcm,
            status: Arc::clone(&status),
        };
        Ok((endpoint, FilePreviewStatus(status)))
    }

    /// Realtime: sum available stereo frames and leave the rest of the bus alone.
    pub(crate) fn mix(&mut self, sample_rate: f32, left: &mut [f32], right: &mut [f32]) {
        if self.status.sample_rate as f32 != sample_rate {
            self.status.stopped.store(true, Ordering::Release);
        }
        if self.status.stopped.load(Ordering::Acquire) {
            return;
        }
        let mut played = 0;
        for (left, right) in left.iter_mut().zip(right) {
            let frame = match self.pcm.pop() {
                Ok(frame) => frame,
                Err(_) if self.pcm.is_abandoned() => {
                    // The producer may have pushed its final frames between pop and abandonment.
                    let Ok(frame) = self.pcm.pop() else {
                        self.status.stopped.store(true, Ordering::Release);
                        break;
                    };
                    frame
                }
                Err(_) => break,
            };
            *left += frame[0];
            *right += frame[1];
            played += 1;
        }
        self.status.played.fetch_add(played, Ordering::Relaxed);
    }
}

impl Drop for FilePreview {
    fn drop(&mut self) {
        self.status.stopped.store(true, Ordering::Release);
    }
}

fn stream(
    path: &std::path::Path,
    mut pcm: Producer<[f32; 2]>,
    status: &Status,
) -> Result<(), AudioFileError> {
    let source = FilePool::global().open(path)?;
    let mut file = AudioFile::open(source.path())?;
    let info = file.info();
    let channels = info.channels;
    let mut converter = StreamResampler::new(info.sample_rate, status.sample_rate, channels)?;
    let _ = status.source.set(source);
    let mut interleaved = vec![0.0; DECODE_FRAMES * channels];
    let mut input = vec![Vec::with_capacity(DECODE_FRAMES); channels];
    let mut output = vec![Vec::new(); channels];
    while !status.stopped.load(Ordering::Acquire) {
        let frames = file.read_full(&mut interleaved)?;
        if frames == 0 {
            converter.finish(&mut output)?;
        } else {
            for (channel, plane) in input.iter_mut().enumerate() {
                plane.clear();
                plane.extend(
                    interleaved[channel..frames * channels]
                        .iter()
                        .step_by(channels)
                        .copied(),
                );
            }
            converter.push(&input, &mut output)?;
        }
        let right = &output[channels - 1];
        for (&left, &right) in output[0].iter().zip(right) {
            let mut frame = [left, right];
            loop {
                if status.stopped.load(Ordering::Acquire) {
                    return Ok(());
                }
                match pcm.push(frame) {
                    Ok(()) => break,
                    Err(rtrb::PushError::Full(pending)) => {
                        frame = pending;
                        std::thread::sleep(Duration::from_millis(2));
                    }
                }
            }
        }
        if frames == 0 {
            break;
        }
        for plane in &mut output {
            plane.clear();
        }
    }
    Ok(())
}
