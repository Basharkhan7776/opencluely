use crate::platform::traits::{AudioCapture, AudioChunk, AudioSourceKind};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use tokio::sync::mpsc::UnboundedSender;
use tracing::{info, warn};

const TARGET_SAMPLE_RATE: u32 = 16_000;
const CHUNK_FRAMES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinuxCaptureBackend {
    PipeWire,
    PulseAudio,
    Alsa,
}

fn command_exists(name: &str) -> bool {
    Command::new("which")
        .arg(name)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn select_backend(source: AudioSourceKind) -> Result<LinuxCaptureBackend, String> {
    if command_exists("pw-record") {
        return Ok(LinuxCaptureBackend::PipeWire);
    }
    if command_exists("parec") {
        return Ok(LinuxCaptureBackend::PulseAudio);
    }
    if source == AudioSourceKind::Microphone && command_exists("arecord") {
        return Ok(LinuxCaptureBackend::Alsa);
    }
    let detail = match source {
        AudioSourceKind::Microphone => {
            "No Linux audio recorder found (`pw-record`, `parec`, or `arecord`). Install `pipewire-bin` or `pulseaudio-utils`."
        }
        AudioSourceKind::Loopback => {
            "No Linux system-audio loopback recorder found (`pw-record` or `parec`). Install `pipewire-bin`."
        }
    };
    Err(detail.to_string())
}

fn build_capture_command(source: AudioSourceKind, backend: LinuxCaptureBackend) -> Command {
    match (backend, source) {
        (LinuxCaptureBackend::PipeWire, AudioSourceKind::Microphone) => {
            let mut cmd = Command::new("pw-record");
            cmd.args([
                "--rate=16000",
                "--channels=1",
                "--format=s16",
                "--container=raw",
                "-",
            ]);
            cmd
        }
        (LinuxCaptureBackend::PipeWire, AudioSourceKind::Loopback) => {
            let mut cmd = Command::new("pw-record");
            cmd.args([
                "-P",
                "{ stream.capture.sink=true }",
                "--rate=16000",
                "--channels=1",
                "--format=s16",
                "--container=raw",
                "-",
            ]);
            cmd
        }
        (LinuxCaptureBackend::PulseAudio, AudioSourceKind::Microphone) => {
            let mut cmd = Command::new("parec");
            cmd.args(["--rate=16000", "--channels=1", "--format=s16le", "--raw"]);
            cmd
        }
        (LinuxCaptureBackend::PulseAudio, AudioSourceKind::Loopback) => {
            let mut cmd = Command::new("parec");
            cmd.args([
                "--device=@DEFAULT_MONITOR@",
                "--rate=16000",
                "--channels=1",
                "--format=s16le",
                "--raw",
            ]);
            cmd
        }
        (LinuxCaptureBackend::Alsa, _) => {
            let mut cmd = Command::new("arecord");
            cmd.args([
                "-q", "-f", "S16_LE", "-r", "16000", "-c", "1", "-t", "raw", "-",
            ]);
            cmd
        }
    }
}

/// Converts raw little-endian 16-bit signed PCM bytes into `[-1.0, 1.0]` samples, carrying any odd trailing byte.
pub fn pcm_s16le_bytes_to_f32(bytes: &[u8], carry: &mut Option<u8>) -> Vec<f32> {
    if bytes.is_empty() {
        return Vec::new();
    }

    let mut slice_start = 0usize;
    let mut samples = Vec::with_capacity(bytes.len().div_ceil(2));

    if let Some(prev) = carry.take() {
        let s = i16::from_le_bytes([prev, bytes[0]]);
        samples.push((f32::from(s) / 32768.0).clamp(-1.0, 1.0));
        slice_start = 1;
    }

    let rest = &bytes[slice_start..];
    let (chunks, remainder) = rest.as_chunks::<2>();
    for pair in chunks {
        let s = i16::from_le_bytes(*pair);
        samples.push((f32::from(s) / 32768.0).clamp(-1.0, 1.0));
    }
    if let [trailing] = remainder {
        *carry = Some(*trailing);
    }
    samples
}

struct RunningWorkers {
    stop: Arc<AtomicBool>,
    children: Arc<Mutex<Vec<Child>>>,
    handles: Vec<JoinHandle<()>>,
}

/// PipeWire / PulseAudio / ALSA dual-channel audio capture (`You` mic + `Interviewer` sink monitor).
pub struct LinuxAudioCapture {
    tx: UnboundedSender<AudioChunk>,
    err_tx: Option<UnboundedSender<(AudioSourceKind, String)>>,
    workers: Mutex<Option<RunningWorkers>>,
}

impl LinuxAudioCapture {
    pub fn new(tx: UnboundedSender<AudioChunk>) -> Self {
        Self {
            tx,
            err_tx: None,
            workers: Mutex::new(None),
        }
    }

    pub fn with_error_channel(
        tx: UnboundedSender<AudioChunk>,
        err_tx: UnboundedSender<(AudioSourceKind, String)>,
    ) -> Self {
        Self {
            tx,
            err_tx: Some(err_tx),
            workers: Mutex::new(None),
        }
    }

    fn spawn_stream(
        source: AudioSourceKind,
        backend: LinuxCaptureBackend,
        stop: Arc<AtomicBool>,
        children: Arc<Mutex<Vec<Child>>>,
        tx: UnboundedSender<AudioChunk>,
        err_tx: Option<UnboundedSender<(AudioSourceKind, String)>>,
    ) -> Result<JoinHandle<()>, String> {
        let mut cmd = build_capture_command(source, backend);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed starting Linux audio recorder ({backend:?}): {e}"))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| "failed opening audio recorder stdout pipe".to_string())?;
        let stderr = child.stderr.take();

        if let Ok(mut guard) = children.lock() {
            guard.push(child);
        }

        info!(?source, ?backend, "Linux audio stream started");

        Ok(thread::spawn(move || {
            let mut buf = [0u8; CHUNK_FRAMES * 2];
            let mut carry = None;

            while !stop.load(Ordering::Acquire) {
                match stdout.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let samples = pcm_s16le_bytes_to_f32(&buf[..n], &mut carry);
                        if !samples.is_empty()
                            && tx
                                .send(AudioChunk {
                                    source,
                                    sample_rate: TARGET_SAMPLE_RATE,
                                    samples,
                                })
                                .is_err()
                        {
                            break;
                        }
                    }
                    Err(err) => {
                        if !stop.load(Ordering::Acquire) {
                            warn!(?source, error = %err, "Linux audio pipe read failed");
                            if let Some(ref etx) = err_tx {
                                let _ =
                                    etx.send((source, format!("Audio stream read error: {err}")));
                            }
                        }
                        return;
                    }
                }
            }

            if !stop.load(Ordering::Acquire) {
                let mut err_msg = String::new();
                if let Some(mut se) = stderr {
                    let _ = se.read_to_string(&mut err_msg);
                }
                let trimmed = err_msg.trim();
                let detail = if trimmed.is_empty() {
                    "Linux audio recorder exited unexpectedly".to_string()
                } else {
                    trimmed.to_string()
                };
                warn!(?source, error = %detail, "Linux audio stream ended unexpectedly");
                if let Some(ref etx) = err_tx {
                    let _ = etx.send((source, detail));
                }
            }
        }))
    }
}

impl AudioCapture for LinuxAudioCapture {
    fn start(&self, enable_mic: bool, enable_loopback: bool) -> Result<(), String> {
        self.stop()?;
        if !enable_mic && !enable_loopback {
            return Ok(());
        }

        let mic_backend = if enable_mic {
            Some(select_backend(AudioSourceKind::Microphone)?)
        } else {
            None
        };
        let loop_backend = if enable_loopback {
            Some(select_backend(AudioSourceKind::Loopback)?)
        } else {
            None
        };

        let stop = Arc::new(AtomicBool::new(false));
        let children = Arc::new(Mutex::new(Vec::new()));
        let mut handles = Vec::new();

        if let Some(backend) = mic_backend {
            match Self::spawn_stream(
                AudioSourceKind::Microphone,
                backend,
                Arc::clone(&stop),
                Arc::clone(&children),
                self.tx.clone(),
                self.err_tx.clone(),
            ) {
                Ok(h) => handles.push(h),
                Err(err) => {
                    stop.store(true, Ordering::SeqCst);
                    return Err(err);
                }
            }
        }
        if let Some(backend) = loop_backend {
            match Self::spawn_stream(
                AudioSourceKind::Loopback,
                backend,
                Arc::clone(&stop),
                Arc::clone(&children),
                self.tx.clone(),
                self.err_tx.clone(),
            ) {
                Ok(h) => handles.push(h),
                Err(err) => {
                    stop.store(true, Ordering::SeqCst);
                    if let Ok(mut guard) = children.lock() {
                        for child in guard.iter_mut() {
                            let _ = child.kill();
                            let _ = child.wait();
                        }
                    }
                    for h in handles {
                        let _ = h.join();
                    }
                    return Err(err);
                }
            }
        }

        let mut guard = self
            .workers
            .lock()
            .map_err(|_| "audio workers lock poisoned".to_string())?;
        *guard = Some(RunningWorkers {
            stop,
            children,
            handles,
        });
        Ok(())
    }

    fn stop(&self) -> Result<(), String> {
        let taken = self
            .workers
            .lock()
            .map_err(|_| "audio workers lock poisoned".to_string())?
            .take();
        if let Some(workers) = taken {
            workers.stop.store(true, Ordering::SeqCst);
            if let Ok(mut guard) = workers.children.lock() {
                for child in guard.iter_mut() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
            for handle in workers.handles {
                let _ = handle.join();
            }
        }
        Ok(())
    }
}

impl Drop for LinuxAudioCapture {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_s16le_bytes_to_f32_handles_unaligned_pipe_chunks() {
        let mut carry = None;
        let sample_pos = 16_384i16.to_le_bytes();
        let sample_neg = (-16_384i16).to_le_bytes();

        // Feed 3 bytes (one complete sample + first byte of next sample).
        let first =
            pcm_s16le_bytes_to_f32(&[sample_pos[0], sample_pos[1], sample_neg[0]], &mut carry);
        assert_eq!(first.len(), 1);
        assert!((first[0] - 0.5).abs() < 0.001);
        assert_eq!(carry, Some(sample_neg[0]));

        // Feed remaining second byte.
        let second = pcm_s16le_bytes_to_f32(&[sample_neg[1]], &mut carry);
        assert_eq!(second.len(), 1);
        assert!((second[0] + 0.5).abs() < 0.001);
        assert_eq!(carry, None);
    }
}
