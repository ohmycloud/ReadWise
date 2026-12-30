//! Native desktop entry point for ReadWise (built on NSH).

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::path::PathBuf;

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

#[cfg(target_os = "macos")]
const EMBEDDED_DESKTOP_ICON: &[u8] = include_bytes!("../resources/icon_macos_dock.png");

#[cfg(target_os = "windows")]
const EMBEDDED_DESKTOP_ICON: &[u8] = include_bytes!("../resources/icon.png");

/// Locate the desktop Dock/taskbar icon file, falling back to writing the embedded PNG into
/// a stable temp path so even a standalone binary moved out of the repo displays the icon.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn desktop_icon_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let rel = "resources/icon_macos_dock.png";
    #[cfg(target_os = "windows")]
    let rel = "resources/icon.png";

    let dev_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    if dev_path.is_file() {
        return Some(dev_path);
    }
    let cache_path = std::env::temp_dir().join("readwise-desktop-icon.png");
    if std::fs::write(&cache_path, EMBEDDED_DESKTOP_ICON).is_ok() {
        return Some(cache_path);
    }
    None
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn main() -> impl std::process::Termination {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<readwise::App>()),
        platform::AppOptions {
            title: "ReadWise".to_owned(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            app_id: "org.ohmycloud.readwise.nsh".to_owned(),
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            icon: desktop_icon_path(),
            size: (1240, 820),
            ..Default::default()
        },
    )
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
compile_error!(
    "Run this binary on macOS, Windows or Linux; use `nsh run` for mobile or web targets."
);
