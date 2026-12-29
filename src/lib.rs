//! ReadWise — calm editorial reading & FSRS-5 vocabulary app built on Rust NSH.

pub mod i18n;
pub mod icons;
pub mod palette;
pub mod services;
pub mod state;
pub mod ui;

use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use crate::services::db::LOCAL_AI_MANAGER;
use crate::state::AppState;

/// Native module export for NSH CLI (`nsh run`, `nsh package`, `nsh check`).
#[native_module("readwise/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// Root ReadWise application component mounted by both `cargo run` and `nsh run`.
#[component]
pub fn App() -> impl IntoElement {
    let state = AppState::new();
    provide_context(state);
    state.bootstrap();

    // Ensure graceful shutdown: finish active reading session, save progress, stop LAN & local AI.
    cleanup(move || {
        state.finish_reading_session();
        state.save_reader_progress_now();
        state.stop_lan_transfer();
        state.stop_chat_stream();
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        if let Ok(mut mgr) = LOCAL_AI_MANAGER.lock() {
            let _ = mgr.stop();
        }
    });

    app_window()
        .id("main")
        .title("ReadWise")
        .default_size(size(px(1240.0), px(820.0)))
        .content(move || ui::shell::app_shell(state))
}
