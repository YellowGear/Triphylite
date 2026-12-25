use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, rule, row, scrollable, text, Space};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Theme};

use crate::core::runner::LogStream;
use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;

pub use crate::core::runner::LogEntry;

/// Widget id used to auto-scroll the log drawer to the newest output.
pub const LOG_SCROLL_ID: &str = "terminal-log-scroll";

const COLOR_OUT: Color = Color::from_rgb(0.84, 0.87, 0.91);
const NORMAL_HEIGHT: f32 = 180.0;
const EXPANDED_HEIGHT: f32 = 440.0;

/// Renders the collapsible bottom live terminal log drawer.
#[allow(clippy::too_many_arguments)]
pub fn view<'a, Message: Clone + 'a>(
    entries: &'a [LogEntry],
    is_open: bool,
    is_expanded: bool,
    copied: bool,
    is_running: bool,
    theme_cfg: &'a ThemeConfig,
    on_toggle: Message,
    on_toggle_expand: Message,
    on_copy: Message,
    on_clear: Message,
    on_disable_logs: Message,
) -> Element<'a, Message> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let toggle_label = if is_open { "▾ Hide" } else { "▸ Show" };
    let expand_label = if is_expanded { "Compact" } else { "Expand" };
    let copy_label = if copied { "Copied" } else { "Copy" };
    let status_dot_color = if is_running {
        colors.ok
    } else {
        colors.text_muted
    };
    let status_text = if is_running { "Running" } else { "Idle" };

    let header = container(
        row![
            container(Space::new().width(7).height(7)).style(move |_theme: &Theme| {
                container::Style {
                    background: Some(Background::Color(status_dot_color)),
                    border: Border::default().rounded(4.0),
                    ..Default::default()
                }
            }),
            text("Terminal Log").size(12).color(colors.text_primary),
            text(format!("{} · {} lines", status_text, entries.len()))
                .size(11)
                .color(colors.text_muted),
            Space::new().width(Length::Fill),
            drawer_button(copy_label, theme_cfg, on_copy),
            drawer_button(expand_label, theme_cfg, on_toggle_expand),
            drawer_button("Clear", theme_cfg, on_clear),
            drawer_button("Disable Logs", theme_cfg, on_disable_logs),
            drawer_button(toggle_label, theme_cfg, on_toggle),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([6, 12])
    .style(move |_theme: &Theme| container::Style {
        background: Some(Background::Color(colors.header_bg)),
        ..Default::default()
    });

    if !is_open {
        return column![divider(theme_cfg), header].width(Length::Fill).into();
    }

    let log_content: Element<'a, Message> = if entries.is_empty() {
        container(
            text("No log output yet.")
                .font(Font::MONOSPACE)
                .size(12)
                .color(colors.text_muted),
        )
        .padding([10, 12])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    } else {
        let mut lines = column![].spacing(2).width(Length::Fill);
        for entry in entries {
            let tag_color = stream_color(entry.stream, &colors);
            let text_color = match entry.stream {
                LogStream::Stdout => COLOR_OUT,
                LogStream::System => colors.text_muted,
                _ => tag_color,
            };

            lines = lines.push(
                row![
                    text(format!("[{}]", entry.stream.tag()))
                        .font(Font::MONOSPACE)
                        .size(11)
                        .color(tag_color)
                        .width(48),
                    text(&entry.text)
                        .font(Font::MONOSPACE)
                        .size(12)
                        .color(text_color)
                        .width(Length::Fill)
                        .wrapping(Wrapping::WordOrGlyph),
                ]
                .spacing(6)
                .width(Length::Fill)
                .align_y(Alignment::Start),
            );
        }

        scrollable(container(lines).padding([8, 12]).width(Length::Fill))
            .id(LOG_SCROLL_ID)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    let body_height = if is_expanded {
        EXPANDED_HEIGHT
    } else {
        NORMAL_HEIGHT
    };

    let body = container(log_content)
        .width(Length::Fill)
        .height(Length::Fixed(body_height))
        .style(move |_theme: &Theme| container::Style {
            background: Some(Background::Color(colors.terminal_bg)),
            ..Default::default()
        });

    column![
        divider(theme_cfg),
        header,
        divider(theme_cfg),
        body
    ]
    .width(Length::Fill)
    .into()
}

fn divider<'a>(theme_cfg: &'a ThemeConfig) -> iced::widget::Rule<'a> {
    rule::horizontal(1).style(engine::divider_style(theme_cfg))
}

fn stream_color(stream: LogStream, colors: &ResolvedColors) -> Color {
    match stream {
        LogStream::System => colors.text_muted,
        LogStream::Command => colors.accent,
        LogStream::Stdout => COLOR_OUT,
        LogStream::Stderr => colors.warn,
        LogStream::Success => colors.ok,
        LogStream::Error => colors.danger,
    }
}

fn drawer_button<'a, Message: Clone + 'a>(
    label: &'a str,
    theme_cfg: &'a ThemeConfig,
    on_press: Message,
) -> Element<'a, Message> {
    let colors = ResolvedColors::from_config(theme_cfg);
    button(text(label).size(11).color(colors.button_text))
        .padding([3, 10])
        .on_press(on_press)
        .style(engine::secondary_button_style(theme_cfg))
        .into()
}
