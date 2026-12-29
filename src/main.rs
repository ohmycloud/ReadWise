//! Native desktop entry point for ReadWise (built on NSH).

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn main() -> impl std::process::Termination {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<readwise::App>()),
        platform::AppOptions {
            title: "ReadWise".to_owned(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            app_id: "org.ohmycloud.readwise.nsh".to_owned(),
            size: (1240, 820),
            ..Default::default()
        },
    )
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
compile_error!(
    "Run this binary on macOS, Windows or Linux; use `nsh run` for mobile or web targets."
);
