pub use crate::platform::traits::prepare_typer_text;
use crate::platform::traits::{KeyTyper, TyperOptions};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinuxTyperBackend {
    Wtype,
    Xdotool,
}

fn command_exists(name: &str) -> bool {
    Command::new("which")
        .arg(name)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn detect_typer_backend() -> Result<LinuxTyperBackend, String> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    let is_wayland = wayland && !session.eq_ignore_ascii_case("x11");

    if is_wayland {
        if command_exists("wtype") {
            return Ok(LinuxTyperBackend::Wtype);
        }
        return Err(
            "Auto-typing requires `wtype` (on wlroots Wayland) or X11 (`xdotool`).".to_string(),
        );
    }

    if command_exists("xdotool") {
        return Ok(LinuxTyperBackend::Xdotool);
    }
    Err("Install `xdotool` for Linux X11 auto-typing.".to_string())
}

#[derive(Clone, Default)]
pub struct LinuxKeyTyper {
    cancel_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    active_flag: Arc<AtomicBool>,
}

impl LinuxKeyTyper {
    pub fn reset(&self) {
        self.cancel_flag.store(false, Ordering::SeqCst);
        self.paused_flag.store(false, Ordering::SeqCst);
        self.active_flag.store(true, Ordering::SeqCst);
    }

    pub fn pause(&self) {
        if self.active_flag.load(Ordering::Acquire) {
            self.paused_flag.store(true, Ordering::SeqCst);
        }
    }

    pub fn resume(&self) {
        self.paused_flag.store(false, Ordering::SeqCst);
    }

    pub fn is_paused(&self) -> bool {
        self.paused_flag.load(Ordering::Acquire)
    }

    pub fn is_active(&self) -> bool {
        self.active_flag.load(Ordering::Acquire)
    }

    fn send_char(backend: LinuxTyperBackend, ch: char) -> Result<(), String> {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let status = match backend {
            LinuxTyperBackend::Wtype => {
                if ch == '\n' {
                    Command::new("wtype").args(["-k", "Return"]).status()
                } else {
                    Command::new("wtype").args(["--", s]).status()
                }
            }
            LinuxTyperBackend::Xdotool => {
                if ch == '\n' {
                    Command::new("xdotool").args(["key", "Return"]).status()
                } else {
                    Command::new("xdotool")
                        .args(["type", "--clearmodifiers", "--delay", "0", "--", s])
                        .status()
                }
            }
        }
        .map_err(|e| format!("failed launching key typer ({backend:?}): {e}"))?;

        if !status.success() {
            return Err(format!(
                "Linux key typer ({backend:?}) exited with {status}"
            ));
        }
        Ok(())
    }

    pub fn type_text_with_progress<F>(
        &self,
        text: &str,
        options: &TyperOptions,
        mut on_progress: F,
    ) -> Result<(), String>
    where
        F: FnMut(&'static str, usize, usize),
    {
        let backend = detect_typer_backend()?;
        self.reset();
        let prepared = prepare_typer_text(text, options.trim_auto_indent);
        let total = prepared.chars().count();
        if total == 0 {
            self.active_flag.store(false, Ordering::SeqCst);
            self.paused_flag.store(false, Ordering::SeqCst);
            return Err("Code snippet is empty — nothing to auto-type.".to_string());
        }

        let wpm = options.wpm.clamp(30, 220) as u64;
        let base_delay_ms = (60_000 / (wpm * 5)).max(8);

        on_progress("typing", 0, total);
        for (idx, ch) in prepared.chars().enumerate() {
            if self.cancel_flag.load(Ordering::Acquire) {
                self.active_flag.store(false, Ordering::SeqCst);
                self.paused_flag.store(false, Ordering::SeqCst);
                on_progress("cancelled", idx, total);
                return Err("Auto-typing stopped".to_string());
            }

            if self.paused_flag.load(Ordering::Acquire) {
                on_progress("paused", idx, total);
                while self.paused_flag.load(Ordering::Acquire) {
                    if self.cancel_flag.load(Ordering::Acquire) {
                        self.active_flag.store(false, Ordering::SeqCst);
                        self.paused_flag.store(false, Ordering::SeqCst);
                        on_progress("cancelled", idx, total);
                        return Err("Auto-typing stopped".to_string());
                    }
                    thread::sleep(Duration::from_millis(40));
                }
                on_progress("typing", idx, total);
            }

            if let Err(err) = Self::send_char(backend, ch) {
                self.active_flag.store(false, Ordering::SeqCst);
                self.paused_flag.store(false, Ordering::SeqCst);
                on_progress("cancelled", idx, total);
                return Err(err);
            }

            on_progress("typing", idx + 1, total);
            let jitter = ((idx as u64 * 17 + u64::from(ch as u32)) % 25) as i64 - 10;
            let delay = (base_delay_ms as i64 + jitter).max(6) as u64;
            thread::sleep(Duration::from_millis(delay));
        }

        self.active_flag.store(false, Ordering::SeqCst);
        self.paused_flag.store(false, Ordering::SeqCst);
        on_progress("done", total, total);
        Ok(())
    }
}

impl KeyTyper for LinuxKeyTyper {
    fn type_text(&self, text: &str, options: &TyperOptions) -> Result<(), String> {
        self.type_text_with_progress(text, options, |_, _, _| {})
    }

    fn cancel(&self) {
        self.cancel_flag.store(true, Ordering::SeqCst);
        self.paused_flag.store(false, Ordering::SeqCst);
        self.active_flag.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_resume_and_cancel_update_linux_typer_flags() {
        let typer = LinuxKeyTyper::default();
        typer.reset();
        assert!(typer.is_active());
        assert!(!typer.is_paused());

        typer.pause();
        assert!(typer.is_paused());

        typer.resume();
        assert!(!typer.is_paused());

        typer.cancel();
        assert!(!typer.is_active());
        assert!(!typer.is_paused());
    }
}
