use crate::platform::traits::{StealthConfig, StealthOverlay, StealthStatus};
use tauri::WebviewWindow;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::ConnectionExt as _;

/// Linux window management and overlay presentation helper for X11 and Wayland compositors.
#[derive(Default)]
pub struct LinuxStealth;

impl LinuxStealth {
    pub fn apply_with_focus_state(
        &self,
        window: &WebviewWindow,
        config: &StealthConfig,
        allow_focus: bool,
    ) -> Result<StealthStatus, String> {
        let _ = window.set_skip_taskbar(true);
        let _ = window.set_always_on_top(true);
        let _ = window.set_ignore_cursor_events(config.click_through);
        let _ = window.set_focusable(allow_focus || !config.non_activating);

        let summary = if config.click_through {
            "Linux overlay · Click-through active (Alt+A to restore)".to_string()
        } else if config.opaque_mode {
            "Linux overlay · Visible on full-screen share (use Window/Tab share or Monitor 2)"
                .to_string()
        } else {
            "Linux overlay · Glass view · Visible on full-screen share (use Window/Tab share)"
                .to_string()
        };

        Ok(StealthStatus {
            capture_excluded: false,
            non_activating: config.non_activating && !allow_focus,
            layered_stripped: !config.click_through,
            summary,
        })
    }
}

impl StealthOverlay for LinuxStealth {
    fn capabilities(&self) -> StealthStatus {
        StealthStatus {
            capture_excluded: false,
            non_activating: true,
            layered_stripped: true,
            summary: "Linux overlay · Use Window/Tab share or secondary monitor for call privacy"
                .to_string(),
        }
    }

    fn apply(
        &self,
        window: &WebviewWindow,
        config: &StealthConfig,
    ) -> Result<StealthStatus, String> {
        self.apply_with_focus_state(window, config, false)
    }
}

/// Queries current X11/XWayland pointer coordinates when an X server display is available.
pub fn cursor_position_linux() -> Option<(i32, i32)> {
    let (conn, screen_num) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen_num)?.root;
    let reply = conn.query_pointer(root).ok()?.reply().ok()?;
    Some((i32::from(reply.root_x), i32::from(reply.root_y)))
}
