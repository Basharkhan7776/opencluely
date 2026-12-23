use crate::platform::traits::{CaptureRect, CapturedFrame, ScreenGrabber};
pub use crate::platform::traits::{
    crop_captured_frame, encode_frame_jpeg, frame_fingerprint, resolve_physical_rect,
    resolve_physical_rect_with_origin,
};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};
use zbus::MatchRule;
use zbus::blocking::{Connection as DbusConnection, MessageIterator};
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

static PORTAL_TOKEN_SEQ: AtomicU64 = AtomicU64::new(1);

fn command_exists(name: &str) -> bool {
    Command::new("which")
        .arg(name)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn is_wayland_session() -> bool {
    let has_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let session_type = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    has_wayland && !session_type.eq_ignore_ascii_case("x11")
}

/// Decodes a `file:///...` URI returned by `org.freedesktop.portal.Screenshot` into a local path.
pub fn decode_file_uri(uri: &str) -> Result<PathBuf, String> {
    let raw = uri
        .trim()
        .strip_prefix("file://")
        .ok_or_else(|| format!("Unsupported screenshot URI returned by portal: `{uri}`"))?;
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'%'
            && idx + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[idx + 1..idx + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            idx += 3;
            continue;
        }
        out.push(bytes[idx]);
        idx += 1;
    }
    let decoded =
        String::from_utf8(out).map_err(|e| format!("Invalid UTF-8 in portal file URI: {e}"))?;
    Ok(PathBuf::from(decoded))
}

/// Converts X11 32-bit BGRX/BGRA ZPixmap scanlines into opaque RGBA pixels.
pub fn bgra_x11_to_rgba(raw: &[u8]) -> Vec<u8> {
    let mut rgba = raw.to_vec();
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        px[3] = 255;
    }
    rgba
}

fn capture_via_grim(scale_factor: f64) -> Result<CapturedFrame, String> {
    let output = Command::new("grim")
        .args(["-t", "png", "-"])
        .output()
        .map_err(|e| format!("grim execution failed: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("grim failed: {}", stderr.trim()));
    }
    let img = image::load_from_memory(&output.stdout)
        .map_err(|e| format!("failed decoding grim PNG output: {e}"))?
        .to_rgba8();
    Ok(CapturedFrame {
        width: img.width(),
        height: img.height(),
        scale_factor,
        rgba: img.into_raw(),
    })
}

fn capture_via_portal(scale_factor: f64) -> Result<CapturedFrame, String> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(capture_via_portal_blocking(scale_factor));
    });
    rx.recv_timeout(Duration::from_secs(20)).map_err(|_| {
        "Desktop screenshot portal timed out waiting for permission or response".to_string()
    })?
}

fn capture_via_portal_blocking(scale_factor: f64) -> Result<CapturedFrame, String> {
    let conn = DbusConnection::session()
        .map_err(|e| format!("Failed connecting to session D-Bus for screenshot portal: {e}"))?;
    let unique = conn
        .unique_name()
        .ok_or_else(|| "D-Bus connection missing unique name".to_string())?;
    let sender_segment = unique.as_str().trim_start_matches(':').replace('.', "_");
    let seq = PORTAL_TOKEN_SEQ.fetch_add(1, Ordering::Relaxed);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let token = format!("opencluely_{ts}_{seq}");
    let expected_path = format!("/org/freedesktop/portal/desktop/request/{sender_segment}/{token}");

    let path_obj = ObjectPath::try_from(expected_path.as_str())
        .map_err(|e| format!("Invalid portal request object path: {e}"))?;
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.Request")
        .map_err(|e| format!("Portal match rule interface error: {e}"))?
        .member("Response")
        .map_err(|e| format!("Portal match rule member error: {e}"))?
        .path(path_obj)
        .map_err(|e| format!("Portal match rule path error: {e}"))?
        .build();
    let mut signals = MessageIterator::for_match_rule(rule, &conn, Some(4))
        .map_err(|e| format!("Failed subscribing to screenshot portal response: {e}"))?;

    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("handle_token", Value::from(token));
    options.insert("interactive", Value::from(false));

    let reply = conn
        .call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Screenshot"),
            "Screenshot",
            &("", options),
        )
        .map_err(|e| format!("xdg-desktop-portal Screenshot call failed: {e}"))?;
    let actual_handle: zbus::zvariant::OwnedObjectPath = reply
        .body()
        .deserialize()
        .map_err(|e| format!("Invalid portal reply handle: {e}"))?;

    if actual_handle.as_str() != expected_path {
        let alt_rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.portal.Request")
            .map_err(|e| format!("Portal match rule interface error: {e}"))?
            .member("Response")
            .map_err(|e| format!("Portal match rule member error: {e}"))?
            .path(actual_handle.as_ref())
            .map_err(|e| format!("Portal match rule path error: {e}"))?
            .build();
        signals = MessageIterator::for_match_rule(alt_rule, &conn, Some(4))
            .map_err(|e| format!("Failed subscribing to portal handle response: {e}"))?;
    }

    let msg = signals
        .next()
        .ok_or_else(|| "Screenshot portal stream ended without a response".to_string())?
        .map_err(|e| format!("Error receiving screenshot portal signal: {e}"))?;

    let (code, results): (u32, HashMap<String, OwnedValue>) = msg
        .body()
        .deserialize()
        .map_err(|e| format!("Invalid screenshot portal response payload: {e}"))?;

    if code != 0 {
        return Err(if code == 1 {
            "Screenshot permission cancelled in desktop portal".to_string()
        } else {
            format!("Screenshot portal declined capture (code {code})")
        });
    }

    let uri_val = results
        .get("uri")
        .ok_or_else(|| "Screenshot portal succeeded without returning `uri`".to_string())?;
    let uri = uri_val
        .downcast_ref::<String>()
        .map_err(|e| format!("Unexpected portal `uri` type: {e}"))?;
    let img_path = decode_file_uri(&uri)?;
    let bytes = fs::read(&img_path).map_err(|e| {
        format!(
            "Failed reading portal screenshot `{}`: {e}",
            img_path.display()
        )
    })?;
    if img_path.starts_with(std::env::temp_dir()) {
        let _ = fs::remove_file(&img_path);
    }

    let decoded = image::load_from_memory(&bytes)
        .map_err(|e| format!("Failed decoding portal screenshot PNG: {e}"))?
        .to_rgba8();
    Ok(CapturedFrame {
        width: decoded.width(),
        height: decoded.height(),
        scale_factor,
        rgba: decoded.into_raw(),
    })
}

fn capture_via_x11(scale_factor: f64) -> Result<CapturedFrame, String> {
    let (conn, screen_num) =
        x11rb::connect(None).map_err(|e| format!("X11 screen capture connect failed: {e}"))?;
    let screen = conn
        .setup()
        .roots
        .get(screen_num)
        .ok_or_else(|| "No X11 screen root available".to_string())?;
    let width = screen.width_in_pixels;
    let height = screen.height_in_pixels;
    let reply = conn
        .get_image(
            ImageFormat::Z_PIXMAP,
            screen.root,
            0,
            0,
            width,
            height,
            u32::MAX,
        )
        .map_err(|e| format!("X11 get_image request failed: {e}"))?
        .reply()
        .map_err(|e| format!("X11 get_image reply failed: {e}"))?;

    let expected_len = usize::from(width) * usize::from(height) * 4;
    if reply.data.len() < expected_len {
        return Err(format!(
            "Unsupported X11 pixel format (depth={}, bytes={})",
            reply.depth,
            reply.data.len()
        ));
    }

    Ok(CapturedFrame {
        width: u32::from(width),
        height: u32::from(height),
        scale_factor,
        rgba: bgra_x11_to_rgba(&reply.data[..expected_len]),
    })
}

/// Linux desktop and region capture using Wayland portal / `grim` with X11 fallback.
#[derive(Default)]
pub struct LinuxScreenGrabber {
    pub scale_factor: f64,
    pub origin_override: Option<(i32, i32)>,
}

impl LinuxScreenGrabber {
    pub fn with_scale_and_origin(scale_factor: f64, origin_override: Option<(i32, i32)>) -> Self {
        Self {
            scale_factor,
            origin_override,
        }
    }
}

impl ScreenGrabber for LinuxScreenGrabber {
    fn capture_screen(&self, rect: Option<CaptureRect>) -> Result<CapturedFrame, String> {
        let full = if is_wayland_session() {
            if command_exists("grim") {
                capture_via_grim(self.scale_factor)?
            } else {
                match capture_via_portal(self.scale_factor) {
                    Ok(frame) => frame,
                    Err(portal_err) => {
                        let lower = portal_err.to_ascii_lowercase();
                        if lower.contains("cancelled") || lower.contains("declined") {
                            return Err(portal_err);
                        }
                        capture_via_x11(self.scale_factor).map_err(|x11_err| {
                            format!("{portal_err}; X11 fallback failed: {x11_err}")
                        })?
                    }
                }
            }
        } else {
            capture_via_x11(self.scale_factor)?
        };

        if rect.is_none() {
            return Ok(full);
        }

        let desktop = CaptureRect {
            x: 0,
            y: 0,
            width: full.width,
            height: full.height,
        };
        let target = resolve_physical_rect_with_origin(
            rect,
            desktop,
            self.origin_override,
            self.scale_factor,
        );
        crop_captured_frame(&full, target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_file_uri_decodes_percent_encoded_spaces() {
        let decoded = decode_file_uri("file:///home/user/My%20Screenshots/snap%201.png")
            .expect("decode file uri");
        assert_eq!(
            decoded,
            PathBuf::from("/home/user/My Screenshots/snap 1.png")
        );
        assert!(decode_file_uri("https://example.com/a.png").is_err());
    }

    #[test]
    fn bgra_x11_to_rgba_swaps_red_blue_and_sets_opaque_alpha() {
        let bgrx = [10u8, 20, 30, 0, 40, 50, 60, 128];
        let rgba = bgra_x11_to_rgba(&bgrx);
        assert_eq!(rgba, vec![30, 20, 10, 255, 60, 50, 40, 255]);
    }
}
