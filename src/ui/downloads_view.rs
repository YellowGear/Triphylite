use iced::widget::{button, column, container, progress_bar, row, scrollable, text, text_input, Space};
use iced::{Alignment, Background, Border, Element, Font, Length, Theme};

use crate::core::distro::ToolAvailability;
use crate::services::downloads;
use crate::services::models::{DownloadEngine, DownloadItem, DownloadStatus};
use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;

/// State for the Download Manager tab.
#[derive(Debug, Clone)]
pub struct DownloadsState {
    pub url_input: String,
    pub engine: DownloadEngine,
    pub audio_only: bool,
    pub items: Vec<DownloadItem>,
    pub next_id: u64,
    pub error_message: Option<String>,
}

impl Default for DownloadsState {
    fn default() -> Self {
        Self {
            url_input: String::new(),
            engine: DownloadEngine::Auto,
            audio_only: false,
            items: Vec::new(),
            next_id: 1,
            error_message: None,
        }
    }
}

impl DownloadsState {
    pub fn has_active(&self) -> bool {
        self.items.iter().any(|item| {
            matches!(
                item.status,
                DownloadStatus::Queued | DownloadStatus::Downloading
            )
        })
    }

}

/// UI actions emitted by the Download Manager tab.
#[derive(Debug, Clone)]
pub enum Message {
    UrlChanged(String),
    SelectEngine(DownloadEngine),
    ToggleAudioOnly,
    DestDirChanged(String),
    Submit,
    Cancel { id: u64 },
    Remove { id: u64 },
}

pub fn view<'a, M: Clone + 'a>(
    state: &'a DownloadsState,
    tools: &'a ToolAvailability,
    download_dir: &'a str,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);

    if tools.aria2c.is_none() && tools.yt_dlp.is_none() {
        return view_missing_tools(theme_cfg);
    }

    let subtitle = if state.has_active() {
        "Downloading…".to_string()
    } else {
        "Multi-connection downloads with aria2c and media downloads with yt-dlp.".to_string()
    };

    let header = row![
        column![
            text("Downloads").size(22).color(colors.text_primary),
            text(subtitle).size(13).color(colors.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill),
    ]
    .width(Length::Fill);

    let can_submit = !state.url_input.trim().is_empty();

    let mut download_btn = button(
        text("Download")
            .size(12)
            .color(colors.accent_text),
    )
    .padding([7, 16])
    .style(engine::primary_button_style(theme_cfg));
    if can_submit {
        download_btn = download_btn.on_press(map_msg(Message::Submit));
    }

    let url_input = text_input(
        "Paste file URL, magnet link, .torrent path, or video URL…",
        &state.url_input,
    )
    .font(Font::MONOSPACE)
    .size(12)
    .padding([8, 10])
    .on_input(move |value| map_msg(Message::UrlChanged(value)))
    .on_submit(map_msg(Message::Submit))
    .style(engine::hex_input_style(theme_cfg, false))
    .width(Length::Fill);

    let url_row = row![url_input, download_btn]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    let mut options_row = row![
        text("Engine").size(11).color(colors.text_muted),
        engine_button(
            state,
            DownloadEngine::Auto,
            theme_cfg,
            map_msg(Message::SelectEngine(DownloadEngine::Auto)),
        ),
        engine_button(
            state,
            DownloadEngine::Aria2,
            theme_cfg,
            map_msg(Message::SelectEngine(DownloadEngine::Aria2)),
        ),
        engine_button(
            state,
            DownloadEngine::YtDlp,
            theme_cfg,
            map_msg(Message::SelectEngine(DownloadEngine::YtDlp)),
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    if state.engine != DownloadEngine::Aria2 {
        let audio_label = if state.audio_only {
            "Audio Only (MP3): On"
        } else {
            "Audio Only (MP3): Off"
        };
        options_row = options_row.push(Space::new().width(Length::Fill)).push(
            toggle_button(
                audio_label,
                state.audio_only,
                theme_cfg,
                map_msg(Message::ToggleAudioOnly),
            ),
        );
    }

    let dest_row = row![
        text("Save to").size(11).color(colors.text_muted),
        text_input("~/Downloads", download_dir)
            .font(Font::MONOSPACE)
            .size(12)
            .padding([8, 10])
            .on_input(move |value| map_msg(Message::DestDirChanged(value)))
            .style(engine::hex_input_style(theme_cfg, false))
            .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let input_card = container(
        column![url_row, options_row, dest_row]
            .spacing(10)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding(14)
    .style(engine::card_style(theme_cfg));

    let mut content = column![header, input_card]
        .spacing(14)
        .width(Length::Fill)
        .height(Length::Fill);

    if let Some(err) = &state.error_message {
        content = content.push(
            container(text(err.as_str()).size(12).color(colors.danger))
                .width(Length::Fill)
                .padding(10)
                .style(move |_theme: &Theme| iced::widget::container::Style {
                    background: Some(Background::Color(engine::mix(
                        colors.elevated,
                        colors.danger,
                        0.16,
                    ))),
                    border: Border::default()
                        .rounded(6.0)
                        .width(1.0)
                        .color(engine::with_alpha(colors.danger, 0.5)),
                    text_color: Some(colors.text_primary),
                    ..Default::default()
                }),
        );
    }

    content = content.push(downloads_list_card(state, theme_cfg, map_msg));

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(24)
        .style(engine::surface_style(theme_cfg))
        .into()
}

fn view_missing_tools<'a, M: Clone + 'a>(theme_cfg: &'a ThemeConfig) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let content = column![
        text("Downloads").size(22).color(colors.text_primary),
        container(
            column![
                text("No download backend installed")
                    .size(15)
                    .color(colors.text_primary),
                text(
                    "Install aria2c (direct file/magnet downloads) and/or yt-dlp (video and audio URLs) to enable the Download Manager."
                )
                .size(12)
                .color(colors.text_muted),
            ]
            .spacing(6),
        )
        .width(Length::Fill)
        .padding(20)
        .style(engine::card_style(theme_cfg)),
    ]
    .spacing(16)
    .width(Length::Fill);

    container(scrollable(container(content).width(Length::Fill).padding(24)))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(engine::surface_style(theme_cfg))
        .into()
}

fn downloads_list_card<'a, M: Clone + 'a>(
    state: &'a DownloadsState,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let count = state.items.len();

    let header_row = row![
        text("Active & Recent Downloads")
            .size(14)
            .color(colors.text_primary),
        container(
            text(count.to_string())
                .size(10)
                .color(colors.text_primary),
        )
        .padding([1, 7])
        .style(engine::badge_style(theme_cfg)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let body: Element<'a, M> = if state.items.is_empty() {
        container(
            text("No downloads yet. Paste a URL above and press Enter or click Download.")
                .size(12)
                .color(colors.text_muted),
        )
        .padding(16)
        .width(Length::Fill)
        .into()
    } else {
        let mut list = column![].spacing(8).width(Length::Fill);
        for item in &state.items {
            list = list.push(download_row(item, theme_cfg, map_msg));
        }
        scrollable(list).height(Length::Fill).into()
    };

    container(column![header_row, body].spacing(10).width(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(14)
        .style(engine::card_style(theme_cfg))
        .into()
}

fn download_row<'a, M: Clone + 'a>(
    item: &'a DownloadItem,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };
    let active = matches!(
        item.status,
        DownloadStatus::Queued | DownloadStatus::Downloading
    );
    let progress = item.progress.clamp(0.0, 100.0);

    let filename_text = if item.filename.trim().is_empty() {
        "download".to_string()
    } else {
        item.filename.clone()
    };
    let speed_text = if item.speed.is_empty() {
        "—".to_string()
    } else {
        item.speed.clone()
    };
    let eta_text = if item.eta.is_empty() {
        "—".to_string()
    } else {
        format!("ETA {}", item.eta)
    };
    let size_text = if item.size.is_empty() {
        "—".to_string()
    } else {
        item.size.clone()
    };

    let mut title_row = row![
        text(filename_text)
            .size(13)
            .font(bold)
            .color(colors.text_primary)
            .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    if downloads::is_torrent(&item.url) {
        title_row = title_row.push(
            container(text("Torrent").size(10).color(colors.text_primary))
                .padding([2, 8])
                .style(engine::badge_style(theme_cfg)),
        );
    }

    title_row = title_row
        .push(
            container(text(item.engine.label()).size(10).color(colors.text_primary))
                .padding([2, 8])
                .style(engine::badge_style(theme_cfg)),
        )
        .push(status_badge(&item.status, theme_cfg));

    let progress_bar = progress_bar(0.0..=100.0, progress)
        .girth(6)
        .length(Length::Fill)
        .style(engine::progress_bar_style(theme_cfg));

    let mut stats_row = row![
        text(format!("{progress:>5.1}%"))
            .font(Font::MONOSPACE)
            .size(11)
            .color(colors.accent),
        text(speed_text)
            .font(Font::MONOSPACE)
            .size(11)
            .color(colors.text_muted),
        text(eta_text)
            .font(Font::MONOSPACE)
            .size(11)
            .color(colors.text_muted),
        text(size_text)
            .font(Font::MONOSPACE)
            .size(11)
            .color(colors.text_muted),
        Space::new().width(Length::Fill),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    if active {
        stats_row = stats_row.push(styled_button(
            "Cancel",
            false,
            true,
            theme_cfg,
            map_msg(Message::Cancel { id: item.id }),
        ));
    } else {
        stats_row = stats_row.push(styled_button(
            "Remove",
            false,
            true,
            theme_cfg,
            map_msg(Message::Remove { id: item.id }),
        ));
    }

    let mut body = column![
        title_row,
        text(item.url.as_str())
            .font(Font::MONOSPACE)
            .size(10)
            .color(colors.text_muted)
            .width(Length::Fill),
        progress_bar,
        stats_row,
    ]
    .spacing(7)
    .width(Length::Fill);

    if let DownloadStatus::Failed(err) = &item.status {
        body = body.push(
            text(err.as_str())
                .size(11)
                .color(colors.danger)
                .width(Length::Fill),
        );
    }

    container(body)
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |_theme: &Theme| iced::widget::container::Style {
            background: Some(Background::Color(colors.surface)),
            border: Border::default()
                .rounded(5.0)
                .width(1.0)
                .color(colors.border),
            text_color: Some(colors.text_primary),
            ..Default::default()
        })
        .into()
}

fn status_badge<'a, M: 'a>(
    status: &'a DownloadStatus,
    theme_cfg: &'a ThemeConfig,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let (label, color) = match status {
        DownloadStatus::Queued => ("Queued", colors.text_muted),
        DownloadStatus::Downloading => ("Downloading", colors.accent),
        DownloadStatus::Completed => ("Completed", colors.ok),
        DownloadStatus::Failed(_) => ("Failed", colors.danger),
        DownloadStatus::Cancelled => ("Cancelled", colors.warn),
    };

    container(text(label).size(10).color(colors.text_primary))
        .padding([2, 8])
        .style(move |_theme: &Theme| iced::widget::container::Style {
            background: Some(Background::Color(engine::mix(colors.elevated, color, 0.22))),
            border: Border::default()
                .rounded(10.0)
                .width(1.0)
                .color(engine::with_alpha(color, 0.55)),
            text_color: Some(colors.text_primary),
            ..Default::default()
        })
        .into()
}

fn engine_button<'a, M: Clone + 'a>(
    state: &'a DownloadsState,
    engine: DownloadEngine,
    theme_cfg: &'a ThemeConfig,
    on_press: M,
) -> Element<'a, M> {
    let active = state.engine == engine;
    toggle_button(engine.label(), active, theme_cfg, on_press)
}

fn toggle_button<'a, M: Clone + 'a>(
    label: &'a str,
    active: bool,
    theme_cfg: &'a ThemeConfig,
    on_press: M,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    if active {
        button(text(label).size(12).color(colors.accent_text))
            .padding([6, 12])
            .on_press(on_press)
            .style(engine::primary_button_style(theme_cfg))
            .into()
    } else {
        button(text(label).size(12).color(colors.button_text))
            .padding([6, 12])
            .on_press(on_press)
            .style(engine::secondary_button_style(theme_cfg))
            .into()
    }
}

fn styled_button<'a, M: Clone + 'a>(
    label: &'a str,
    primary: bool,
    enabled: bool,
    theme_cfg: &'a ThemeConfig,
    on_press: M,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    if primary {
        let mut btn = button(text(label).size(12).color(colors.accent_text))
            .padding([7, 14])
            .style(engine::primary_button_style(theme_cfg));
        if enabled {
            btn = btn.on_press(on_press);
        }
        btn.into()
    } else {
        let mut btn = button(text(label).size(12).color(colors.button_text))
            .padding([7, 14])
            .style(engine::secondary_button_style(theme_cfg));
        if enabled {
            btn = btn.on_press(on_press);
        }
        btn.into()
    }
}
