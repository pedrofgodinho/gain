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

fn parse_launch_options() -> LaunchOptions {
    let mut mock = false;
    let mut start_minimized = false;

    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--mock" => mock = true,
            "--minimized" | "--tray" => start_minimized = true,
            _ => {}
        }
    }

    LaunchOptions {
        mock,
        start_minimized,
        wake_event_raw: None,
    }
}

fn main() -> iced::Result {
    let mut opts = parse_launch_options();

    // Enforce single instance for live runs (allow `--mock` instances alongside live GainMixer).
    let _instance_guard = if opts.mock {
        None
    } else {
        match SingleInstanceGuard::acquire() {
            Some(guard) => {
                opts.wake_event_raw = guard.wake_event_raw();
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
