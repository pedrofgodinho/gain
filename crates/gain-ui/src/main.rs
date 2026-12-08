mod app;
mod theme;
mod widgets;

use app::GainApp;
use iced::Size;

fn main() -> iced::Result {
    iced::application(GainApp::boot, GainApp::update, GainApp::view)
        .title(GainApp::title)
        .theme(GainApp::theme)
        .subscription(GainApp::subscription)
        .window_size(Size::new(680.0, 700.0))
        .run()
}
