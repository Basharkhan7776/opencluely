pub use crate::platform::traits::prepare_typer_text;
use crate::platform::traits::{KeyTyper, TyperOptions};
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

const XK_RETURN: u32 = 0xFF0D;
const XK_TAB: u32 = 0xFF09;
const XK_SHIFT_L: u32 = 0xFFE1;

enum LinuxTyperBackend {
    Wtype,
    Xdotool,
    X11Xtest(Box<X11XtestState>),
}

struct X11XtestState {
    conn: RustConnection,
    shift_keycode: Option<u8>,
    keymap: HashMap<u32, (u8, bool)>,
}

impl X11XtestState {
    fn connect() -> Result<Self, String> {
        let (conn, _) = RustConnection::connect(None)
            .map_err(|e| format!("X11/XWayland connect failed: {e}"))?;
        let setup = conn.setup();
        let min_kc = setup.min_keycode;
        let max_kc = setup.max_keycode;
        let count = max_kc.saturating_sub(min_kc).saturating_add(1);
        let reply = conn
            .get_keyboard_mapping(min_kc, count)
            .map_err(|e| format!("X11 keymap request failed: {e}"))?
            .reply()
            .map_err(|e| format!("X11 keymap reply failed: {e}"))?;

        let syms_per_key = reply.keysyms_per_keycode as usize;
        let mut keymap = HashMap::new();
        let mut shift_keycode = None;

        if syms_per_key > 0 {
            for (offset, chunk) in reply.keysyms.chunks(syms_per_key).enumerate() {
                let keycode = min_kc.saturating_add(offset as u8);
                if let Some(&sym0) = chunk.first()
                    && sym0 != 0
                {
                    if sym0 == XK_SHIFT_L && shift_keycode.is_none() {
                        shift_keycode = Some(keycode);
                    }
                    keymap.entry(sym0).or_insert((keycode, false));
                }
                if let Some(&sym1) = chunk.get(1)
                    && sym1 != 0
                {
                    keymap.entry(sym1).or_insert((keycode, true));
                }
            }
        }

        // Verify XTEST extension responds cleanly.
        let _ = conn
            .xtest_get_version(2, 1)
            .map_err(|e| format!("XTEST extension unavailable: {e}"))?
            .reply()
            .map_err(|e| format!("XTEST version reply failed: {e}"))?;

        Ok(Self {
            conn,
            shift_keycode,
            keymap,
        })
    }

    fn send_char(&self, ch: char) -> Result<(), String> {
        let Some(sym) = char_to_keysym(ch) else {
            return Ok(());
        };
        let Some(&(keycode, needs_shift)) = self.keymap.get(&sym) else {
            return Err(format!("No X11 keycode mapping for character `{ch}`"));
        };

        if needs_shift && let Some(shift_kc) = self.shift_keycode {
            self.conn
                .xtest_fake_input(KEY_PRESS_EVENT, shift_kc, 0, x11rb::NONE, 0, 0, 0)
                .map_err(|e| format!("XTEST shift press failed: {e}"))?;
        }
        self.conn
            .xtest_fake_input(KEY_PRESS_EVENT, keycode, 0, x11rb::NONE, 0, 0, 0)
            .map_err(|e| format!("XTEST key press failed: {e}"))?;
        self.conn
            .xtest_fake_input(KEY_RELEASE_EVENT, keycode, 0, x11rb::NONE, 0, 0, 0)
            .map_err(|e| format!("XTEST key release failed: {e}"))?;
        if needs_shift && let Some(shift_kc) = self.shift_keycode {
            self.conn
                .xtest_fake_input(KEY_RELEASE_EVENT, shift_kc, 0, x11rb::NONE, 0, 0, 0)
                .map_err(|e| format!("XTEST shift release failed: {e}"))?;
        }
        self.conn
            .flush()
            .map_err(|e| format!("XTEST flush failed: {e}"))
    }
}

pub fn char_to_keysym(ch: char) -> Option<u32> {
    match ch {
        '\r' => None,
        '\n' => Some(XK_RETURN),
        '\t' => Some(XK_TAB),
        ' '..='~' => Some(ch as u32),
        c if (c as u32) >= 0x0100 => Some(0x0100_0000 | (c as u32)),
        _ => None,
    }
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
    let has_display = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    let is_wayland = wayland && !session.eq_ignore_ascii_case("x11");

    if is_wayland && command_exists("wtype") {
        return Ok(LinuxTyperBackend::Wtype);
    }
    if has_display && command_exists("xdotool") {
        return Ok(LinuxTyperBackend::Xdotool);
    }
    if has_display && let Ok(xtest) = X11XtestState::connect() {
        return Ok(LinuxTyperBackend::X11Xtest(Box::new(xtest)));
    }

    Err(
        "Auto-typing requires `wtype` (wlroots Wayland), `xdotool`, or an X11/XWayland DISPLAY with XTEST."
            .to_string(),
    )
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

    fn send_char(backend: &LinuxTyperBackend, ch: char) -> Result<(), String> {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        match backend {
            LinuxTyperBackend::Wtype => {
                let status = if ch == '\n' {
                    Command::new("wtype").args(["-k", "Return"]).status()
                } else {
                    Command::new("wtype").args(["--", s]).status()
                }
                .map_err(|e| format!("failed launching wtype: {e}"))?;
                if !status.success() {
                    return Err(format!("wtype exited with {status}"));
                }
                Ok(())
            }
            LinuxTyperBackend::Xdotool => {
                let status = if ch == '\n' {
                    Command::new("xdotool").args(["key", "Return"]).status()
                } else {
                    Command::new("xdotool")
                        .args(["type", "--clearmodifiers", "--delay", "0", "--", s])
                        .status()
                }
                .map_err(|e| format!("failed launching xdotool: {e}"))?;
                if !status.success() {
                    return Err(format!("xdotool exited with {status}"));
                }
                Ok(())
            }
            LinuxTyperBackend::X11Xtest(state) => state.send_char(ch),
        }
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

            if let Err(err) = Self::send_char(&backend, ch) {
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

    #[test]
    fn char_to_keysym_maps_control_ascii_and_unicode() {
        assert_eq!(char_to_keysym('\r'), None);
        assert_eq!(char_to_keysym('\n'), Some(XK_RETURN));
        assert_eq!(char_to_keysym('\t'), Some(XK_TAB));
        assert_eq!(char_to_keysym('A'), Some(b'A' as u32));
        assert_eq!(char_to_keysym('{'), Some(b'{' as u32));
        assert_eq!(char_to_keysym('λ'), Some(0x0100_0000 | ('λ' as u32)));
    }
}
