#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod icons;
mod theme;
mod tray;
mod widgets;

use app::{GainApp, LaunchOptions};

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
    }
}

fn main() -> iced::Result {
    let opts = parse_launch_options();

    iced::daemon(move || GainApp::boot(opts), GainApp::update, GainApp::view)
        .title(GainApp::title)
        .theme(GainApp::theme)
        .subscription(GainApp::subscription)
        .run()
}
