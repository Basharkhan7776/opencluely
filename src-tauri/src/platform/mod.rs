#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod traits;
#[cfg(target_os = "windows")]
pub mod windows;

use tauri::WebviewWindow;
use traits::{StealthConfig, StealthOverlay, StealthStatus};

pub fn current_stealth_status() -> StealthStatus {
    #[cfg(target_os = "windows")]
    {
        windows::stealth::WindowsStealth.capabilities()
    }
    #[cfg(target_os = "macos")]
    {
        macos::MacosStealth.capabilities()
    }
    #[cfg(target_os = "linux")]
    {
        linux::stealth::LinuxStealth.capabilities()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        StealthStatus::unsupported()
    }
}

pub fn apply_window_stealth(
    window: &WebviewWindow,
    config: &StealthConfig,
) -> Result<StealthStatus, String> {
    #[cfg(target_os = "windows")]
    {
        windows::stealth::WindowsStealth.apply(window, config)
    }
    #[cfg(target_os = "macos")]
    {
        macos::MacosStealth.apply(window, config)
    }
    #[cfg(target_os = "linux")]
    {
        linux::stealth::LinuxStealth.apply(window, config)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (window, config);
        let _ = StealthOverlay::capabilities;
        Ok(StealthStatus::unsupported())
    }
}
