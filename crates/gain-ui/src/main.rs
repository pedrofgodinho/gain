#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod icons;
mod single_instance;
mod theme;
mod tray;
mod updater;
mod widgets;

use app::{GainApp, LaunchOptions};
use single_instance::SingleInstanceGuard;

fn main() -> iced::Result {
    let mut mock = false;
    let mut start_minimized = false;
    let mut quit_running = false;

    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--mock" => mock = true,
            "--minimized" | "--tray" => start_minimized = true,
            "--quit" => quit_running = true,
            _ => {}
        }
    }

    if quit_running {
        SingleInstanceGuard::signal_quit();
        return Ok(());
    }

    let mut opts = LaunchOptions {
        mock,
        start_minimized,
        wake_event_raw: None,
        quit_event_raw: None,
    };

    // Enforce single instance for live runs (allow `--mock` instances alongside live GainMixer).
    let _instance_guard = if opts.mock {
        None
    } else {
        match SingleInstanceGuard::acquire() {
            Some(guard) => {
                opts.wake_event_raw = guard.wake_event_raw();
                opts.quit_event_raw = guard.quit_event_raw();
                Some(guard)
            }
            None => return Ok(()),
        }
    };

    iced::daemon(move || GainApp::boot(opts), GainApp::update, GainApp::view)
        .title(GainApp::title)
        .theme(GainApp::theme)
        .subscription(GainApp::subscription)
        .run()
}
