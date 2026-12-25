mod app;
mod core;
mod services;
mod theme;
mod ui;

use iced::{window, Size};

use app::App;

fn main() -> iced::Result {
    iced::application(App::boot, App::update, App::view)
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        .window(window::Settings {
            size: Size::new(1120.0, 740.0),
            min_size: Some(Size::new(780.0, 520.0)),
            position: window::Position::Centered,
            platform_specific: window::settings::PlatformSpecific {
                application_id: String::from("io.github.triphylite"),
                ..Default::default()
            },
            ..Default::default()
        })
        .run()
}
