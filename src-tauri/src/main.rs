#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(target_os = "linux")]
    if std::env::var_os("GDK_BACKEND").is_none()
        && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        && std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty())
    {
        // Prefer XWayland when available so top-center pill placement, always-on-top, and answer snapping work.
        // SAFETY: Called once on the main thread before Tauri/GTK or any worker threads are spawned.
        unsafe {
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }

    opencluely_lib::run();
}
