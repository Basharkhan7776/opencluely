use crate::platform::traits::{CapturedFrame, OcrEngine as OcrEngineTrait, OcrOutput};
use image::{ImageFormat, RgbaImage};
use std::io::{Cursor, Write};
use std::process::{Command, Stdio};
use std::time::Instant;

/// Optional local Linux OCR fast-path backed by `tesseract` when installed in `PATH`.
#[derive(Default)]
pub struct LinuxOcrEngine;

impl OcrEngineTrait for LinuxOcrEngine {
    fn extract_text(&self, frame: &CapturedFrame) -> Result<OcrOutput, String> {
        let started = Instant::now();
        if frame.width == 0 || frame.height == 0 || frame.rgba.is_empty() {
            return Err("empty image frame passed to OCR".to_string());
        }

        let has_tesseract = Command::new("which")
            .arg("tesseract")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !has_tesseract {
            return Err(
                "Local `tesseract` OCR binary not installed; falling back to vision".to_string(),
            );
        }

        let img = RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
            .ok_or_else(|| "invalid RGBA frame buffer dimensions".to_string())?;
        let mut png_bytes = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut png_bytes, ImageFormat::Png)
            .map_err(|e| format!("failed encoding PNG for OCR: {e}"))?;

        let mut child = Command::new("tesseract")
            .args(["stdin", "stdout", "--psm", "6"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("failed launching tesseract: {e}"))?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(&png_bytes.into_inner())
                .map_err(|e| format!("failed feeding image to tesseract: {e}"))?;
        }

        let output = child
            .wait_with_output()
            .map_err(|e| format!("tesseract execution error: {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!("tesseract failed: {}", err.trim()));
        }

        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let line_count = text.lines().filter(|l| !l.trim().is_empty()).count();
        Ok(OcrOutput {
            text,
            elapsed_ms: started.elapsed().as_millis() as u64,
            line_count,
        })
    }
}
