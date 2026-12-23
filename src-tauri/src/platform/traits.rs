use image::{ImageFormat, RgbaImage, imageops};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Cursor;
use tauri::WebviewWindow;

/// User-configurable stealth and presentation options applied across overlay surfaces.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StealthConfig {
    pub exclude_from_capture: bool,
    pub non_activating: bool,
    pub opaque_mode: bool,
    pub click_through: bool,
    pub lock_cursor: bool,
    pub opacity: f32,
}

impl Default for StealthConfig {
    fn default() -> Self {
        Self {
            exclude_from_capture: true,
            non_activating: true,
            opaque_mode: false,
            click_through: false,
            lock_cursor: true,
            opacity: 0.94,
        }
    }
}

/// Effective OS-level protection flags confirmed active on the current platform.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StealthStatus {
    pub capture_excluded: bool,
    pub non_activating: bool,
    pub layered_stripped: bool,
    pub summary: String,
}

impl StealthStatus {
    pub fn unsupported() -> Self {
        Self {
            capture_excluded: false,
            non_activating: false,
            layered_stripped: false,
            summary: "OS capture exclusion unavailable on this platform".to_string(),
        }
    }
}

/// Platform contract for protecting overlay windows from screen capture and focus-steal checks.
pub trait StealthOverlay {
    fn capabilities(&self) -> StealthStatus;
    fn apply(
        &self,
        window: &WebviewWindow,
        config: &StealthConfig,
    ) -> Result<StealthStatus, String>;
}

/// Logical display coordinates mapped onto physical display pixels.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CaptureRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
    pub rgba: Vec<u8>,
}

/// Cross-platform contract for DPI-normalized desktop and region grabs.
pub trait ScreenGrabber: Send + Sync {
    fn capture_screen(&self, rect: Option<CaptureRect>) -> Result<CapturedFrame, String>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrOutput {
    pub text: String,
    pub elapsed_ms: u64,
    pub line_count: usize,
}

/// Fast local OCR engine contract used before falling back to multimodal images.
pub trait OcrEngine: Send + Sync {
    fn extract_text(&self, frame: &CapturedFrame) -> Result<OcrOutput, String>;
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AudioSourceKind {
    Microphone,
    Loopback,
}

#[derive(Debug, Clone)]
pub struct AudioChunk {
    pub source: AudioSourceKind,
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

/// Dual-channel audio capture contract (`You` microphone + `Interviewer` system loopback).
pub trait AudioCapture: Send + Sync {
    fn start(&self, enable_mic: bool, enable_loopback: bool) -> Result<(), String>;
    fn stop(&self) -> Result<(), String>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TyperOptions {
    pub wpm: u16,
    pub trim_auto_indent: bool,
}

/// Reorders 4-byte pixel buffers between RGBA and BGRA in place using SIMD-friendly chunks.
pub fn swap_rb_channels_in_place(pixels: &mut [u8]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
}

/// Optional humanized keystroke injector contract with abort semantics.
pub trait KeyTyper: Send + Sync {
    fn type_text(&self, text: &str, options: &TyperOptions) -> Result<(), String>;
    fn cancel(&self);
}

const TARGET_SAMPLE_RATE: usize = 16_000;

/// Normalizes logical capture coordinates by monitor DPI scale factor relative to a base origin and clamps to desktop bounds.
pub fn resolve_physical_rect_with_origin(
    rect: Option<CaptureRect>,
    desktop: CaptureRect,
    origin_override: Option<(i32, i32)>,
    scale_factor: f64,
) -> CaptureRect {
    let Some(logical) = rect else {
        return desktop;
    };

    let scale = if scale_factor.is_finite() && scale_factor > 0.25 {
        scale_factor
    } else {
        1.0
    };

    let (base_x, base_y) = origin_override.unwrap_or((desktop.x, desktop.y));
    let phys_x = base_x.saturating_add((f64::from(logical.x) * scale).round() as i32);
    let phys_y = base_y.saturating_add((f64::from(logical.y) * scale).round() as i32);
    let phys_w = ((f64::from(logical.width) * scale).round() as i32).max(1);
    let phys_h = ((f64::from(logical.height) * scale).round() as i32).max(1);

    let max_right = desktop.x.saturating_add(desktop.width as i32);
    let max_bottom = desktop.y.saturating_add(desktop.height as i32);

    let clamped_x = phys_x.clamp(desktop.x, max_right.saturating_sub(1));
    let clamped_y = phys_y.clamp(desktop.y, max_bottom.saturating_sub(1));
    let clamped_w = phys_w.min(max_right - clamped_x).max(1) as u32;
    let clamped_h = phys_h.min(max_bottom - clamped_y).max(1) as u32;

    CaptureRect {
        x: clamped_x,
        y: clamped_y,
        width: clamped_w,
        height: clamped_h,
    }
}

/// Normalizes logical capture coordinates by monitor DPI scale factor and clamps to desktop bounds.
pub fn resolve_physical_rect(
    rect: Option<CaptureRect>,
    desktop: CaptureRect,
    scale_factor: f64,
) -> CaptureRect {
    resolve_physical_rect_with_origin(rect, desktop, None, scale_factor)
}

/// Computes a fast perceptual digest over sampled image rows to drop identical live-watch frames.
pub fn frame_fingerprint(rgba: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    // Stride across 64-byte offsets for sub-millisecond change detection on 4K buffers.
    for chunk in rgba.chunks(64).step_by(4) {
        hasher.update(chunk);
    }
    hasher.finalize().into()
}

/// Compresses and caps oversized screenshots into compact JPEG bytes for multimodal LLM fallback.
pub fn encode_frame_jpeg(
    frame: &CapturedFrame,
    max_dim: u32,
    quality: u8,
) -> Result<Vec<u8>, String> {
    let img = RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
        .ok_or_else(|| "invalid RGBA frame buffer dimensions".to_string())?;

    let resized = if frame.width > max_dim || frame.height > max_dim {
        imageops::resize(
            &img,
            max_dim.min(frame.width),
            ((u64::from(frame.height) * u64::from(max_dim.min(frame.width)))
                / u64::from(frame.width.max(1))) as u32,
            imageops::FilterType::Triangle,
        )
    } else {
        img
    };

    let rgb = image::DynamicImage::ImageRgba8(resized).into_rgb8();
    let mut out = Cursor::new(Vec::new());
    let mut encoder =
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(50, 95));
    encoder
        .encode_image(&rgb)
        .map_err(|e| format!("failed encoding capture JPEG: {e}"))?;
    let _ = ImageFormat::Jpeg;
    Ok(out.into_inner())
}

/// Crops an RGBA frame buffer to `target` coordinates relative to `(0, 0)` origin of the frame.
pub fn crop_captured_frame(
    frame: &CapturedFrame,
    target: CaptureRect,
) -> Result<CapturedFrame, String> {
    let x = target.x.max(0) as u32;
    let y = target.y.max(0) as u32;
    let w = target.width.min(frame.width.saturating_sub(x)).max(1);
    let h = target.height.min(frame.height.saturating_sub(y)).max(1);
    let img = RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
        .ok_or_else(|| "invalid RGBA frame buffer dimensions".to_string())?;
    let cropped = imageops::crop_imm(&img, x, y, w, h).to_image();
    Ok(CapturedFrame {
        width: cropped.width(),
        height: cropped.height(),
        scale_factor: frame.scale_factor,
        rgba: cropped.into_raw(),
    })
}

/// Converts interleaved Float32 or Int16 audio frames from arbitrary channels/rates into 16kHz mono f32.
pub fn normalize_pcm_to_16khz_mono(
    raw_bytes: &[u8],
    channels: usize,
    bits_per_sample: usize,
    is_float: bool,
    src_sample_rate: usize,
) -> Vec<f32> {
    if channels == 0 || src_sample_rate == 0 || raw_bytes.is_empty() {
        return Vec::new();
    }

    let bytes_per_sample = (bits_per_sample / 8).max(1);
    let frame_bytes = bytes_per_sample * channels;
    let total_frames = raw_bytes.len() / frame_bytes;
    if total_frames == 0 {
        return Vec::new();
    }

    let mut mono = Vec::with_capacity(total_frames);
    for frame in raw_bytes.chunks_exact(frame_bytes) {
        let mut sum = 0.0f32;
        for ch in 0..channels {
            let start = ch * bytes_per_sample;
            let sample = match (is_float, bits_per_sample) {
                (true, 32) => f32::from_le_bytes([
                    frame[start],
                    frame[start + 1],
                    frame[start + 2],
                    frame[start + 3],
                ]),
                (false, 16) => {
                    let s = i16::from_le_bytes([frame[start], frame[start + 1]]);
                    f32::from(s) / 32768.0
                }
                (false, 32) => {
                    let s = i32::from_le_bytes([
                        frame[start],
                        frame[start + 1],
                        frame[start + 2],
                        frame[start + 3],
                    ]);
                    (s as f64 / 2_147_483_648.0) as f32
                }
                _ => 0.0,
            };
            sum += sample;
        }
        mono.push((sum / channels as f32).clamp(-1.0, 1.0));
    }

    if src_sample_rate == TARGET_SAMPLE_RATE {
        return mono;
    }

    let out_len =
        ((mono.len() as u64 * TARGET_SAMPLE_RATE as u64) / src_sample_rate as u64) as usize;
    if out_len == 0 {
        return Vec::new();
    }

    let ratio = (mono.len() as f64) / (out_len as f64);
    let mut resampled = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = (i as f64) * ratio;
        let idx0 = (pos.floor() as usize).min(mono.len() - 1);
        let idx1 = (idx0 + 1).min(mono.len() - 1);
        let frac = (pos - (idx0 as f64)) as f32;
        resampled.push(mono[idx0] * (1.0 - frac) + mono[idx1] * frac);
    }
    resampled
}

/// Prepares source code for IDE typing, optionally trimming leading spaces after newlines to let IDEs auto-indent.
pub fn prepare_typer_text(raw: &str, trim_auto_indent: bool) -> String {
    let normalized = raw.replace("\r\n", "\n");
    if !trim_auto_indent {
        return normalized;
    }
    normalized
        .lines()
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Computes updated top-left physical window origin from initial rects and current cursor delta.
pub fn compute_drag_origin(
    window_origin: (i32, i32),
    start_cursor: (i32, i32),
    current_cursor: (i32, i32),
) -> (i32, i32) {
    let dx = current_cursor.0.saturating_sub(start_cursor.0);
    let dy = current_cursor.1.saturating_sub(start_cursor.1);
    (
        window_origin.0.saturating_add(dx),
        window_origin.1.saturating_add(dy),
    )
}
