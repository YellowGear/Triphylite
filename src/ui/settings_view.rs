use iced::widget::{button, column, container, row, scrollable, slider, text, text_input, Space};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Theme};

use crate::core::distro::ToolAvailability;
use crate::theme::engine::{self, ResolvedColors};
use crate::theme::presets::{
    format_hex_rgb, normalize_hex, parse_hex_color, parse_hex_rgb, ThemeConfig, ThemePreset,
    PRESETS,
};

/// RGB channel selector used by the native color sliders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Red,
    Green,
    Blue,
}

/// Which editable theme color token is being adjusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorTarget {
    Accent,
    Button,
}

/// UI draft state for the Settings / Appearance view.
///
/// Stores raw text-input buffers so partially typed hex strings remain editable
/// without resetting mid-keystroke or clobbering the active palette.
#[derive(Debug, Clone)]
pub struct SettingsState {
    pub accent_hex_input: String,
    pub button_hex_input: String,
}

impl SettingsState {
    pub fn from_theme(cfg: &ThemeConfig) -> Self {
        Self {
            accent_hex_input: cfg.accent_hex.clone(),
            button_hex_input: cfg.button_hex.clone(),
        }
    }

    pub fn sync_from_theme(&mut self, cfg: &ThemeConfig) {
        self.accent_hex_input = cfg.accent_hex.clone();
        self.button_hex_input = cfg.button_hex.clone();
    }
}

/// Events emitted by the Settings / Appearance view.
#[derive(Debug, Clone)]
pub enum Message {
    SelectPreset(usize),
    SliderChanged {
        target: ColorTarget,
        channel: Channel,
        value: u8,
    },
    SliderReleased,
    HexInputChanged {
        target: ColorTarget,
        value: String,
    },
    ApplyHex(ColorTarget),
    ResetDefaults,
    ToggleLogs,
    DownloadDirChanged(String),
    PreviewNoop,
}

/// Applies a Settings `Message` to `theme_cfg` and `state`.
///
/// Returns `true` when the caller should persist `AppConfig` to disk.
/// Slider drags update live and return `false`; persistence happens on release,
/// preset selection, explicit hex apply/submit, or reset.
pub fn update(
    theme_cfg: &mut ThemeConfig,
    state: &mut SettingsState,
    logs_enabled: &mut bool,
    download_dir: &mut String,
    message: Message,
) -> bool {
    match message {
        Message::SelectPreset(index) => {
            if let Some(preset) = PRESETS.get(index) {
                *theme_cfg = preset.to_theme_config();
                state.sync_from_theme(theme_cfg);
                return true;
            }
            false
        }
        Message::SliderChanged {
            target,
            channel,
            value,
        } => {
            let mut rgb = match target {
                ColorTarget::Accent => theme_cfg.accent_rgb(),
                ColorTarget::Button => theme_cfg.button_rgb(),
            };
            match channel {
                Channel::Red => rgb[0] = value,
                Channel::Green => rgb[1] = value,
                Channel::Blue => rgb[2] = value,
            }
            match target {
                ColorTarget::Accent => {
                    theme_cfg.set_accent_rgb(rgb[0], rgb[1], rgb[2]);
                    state.accent_hex_input = theme_cfg.accent_hex.clone();
                }
                ColorTarget::Button => {
                    theme_cfg.set_button_rgb(rgb[0], rgb[1], rgb[2]);
                    state.button_hex_input = theme_cfg.button_hex.clone();
                }
            }
            false
        }
        Message::SliderReleased => true,
        Message::HexInputChanged { target, value } => {
            // Live-preview as soon as the user enters a valid 6-digit hex string,
            // without persisting on every keystroke.
            match target {
                ColorTarget::Accent => {
                    state.accent_hex_input = value.clone();
                    if let Some(normalized) = normalize_hex(&value) {
                        theme_cfg.accent_hex = normalized;
                        theme_cfg.sync_preset_name();
                    }
                }
                ColorTarget::Button => {
                    state.button_hex_input = value.clone();
                    if let Some(normalized) = normalize_hex(&value) {
                        theme_cfg.button_hex = normalized;
                        theme_cfg.sync_preset_name();
                    }
                }
            }
            false
        }
        Message::ApplyHex(target) => {
            let draft = match target {
                ColorTarget::Accent => state.accent_hex_input.clone(),
                ColorTarget::Button => state.button_hex_input.clone(),
            };
            if let Some(normalized) = normalize_hex(&draft) {
                match target {
                    ColorTarget::Accent => {
                        theme_cfg.accent_hex = normalized.clone();
                        state.accent_hex_input = normalized;
                    }
                    ColorTarget::Button => {
                        theme_cfg.button_hex = normalized.clone();
                        state.button_hex_input = normalized;
                    }
                }
                theme_cfg.sync_preset_name();
                true
            } else {
                // Revert invalid draft back to the active valid color.
                match target {
                    ColorTarget::Accent => {
                        state.accent_hex_input = theme_cfg.accent_hex.clone();
                    }
                    ColorTarget::Button => {
                        state.button_hex_input = theme_cfg.button_hex.clone();
                    }
                }
                false
            }
        }
        Message::ResetDefaults => {
            *theme_cfg = ThemeConfig::default();
            state.sync_from_theme(theme_cfg);
            true
        }
        Message::ToggleLogs => {
            *logs_enabled = !*logs_enabled;
            true
        }
        Message::DownloadDirChanged(value) => {
            *download_dir = value;
            true
        }
        Message::PreviewNoop => false,
    }
}

/// Renders the Appearance & Settings view.
pub fn view<'a, M: Clone + 'a>(
    theme_cfg: &'a ThemeConfig,
    state: &'a SettingsState,
    logs_enabled: bool,
    download_dir: &'a str,
    tools: &'a ToolAvailability,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);

    let header = row![
        column![
            text("Settings").size(22).color(colors.text_primary),
            text("Appearance, theme presets, color overrides, and tool diagnostics")
                .size(13)
                .color(colors.text_muted),
        ]
        .spacing(4),
        Space::new().width(Length::Fill),
        container(
            text(format!("Active: {}", theme_cfg.preset_name))
                .size(11)
                .color(colors.text_primary),
        )
        .padding([4, 10])
        .style(engine::badge_style(theme_cfg)),
        button(text("Reset to Defaults").size(12).color(colors.button_text))
            .padding([7, 14])
            .on_press(map_msg(Message::ResetDefaults))
            .style(engine::secondary_button_style(theme_cfg)),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let presets_card = view_presets_card(theme_cfg, map_msg);

    let color_controls_card = container(
        column![
            row![
                text("Live Color Controls").size(14).color(colors.text_primary),
                Space::new().width(Length::Fill),
                text("Saves on slider release or Apply")
                    .size(11)
                    .color(colors.text_muted),
            ]
            .align_y(Alignment::Center),
            row![
                color_editor(
                    "Accent Color",
                    ColorTarget::Accent,
                    theme_cfg.accent_rgb(),
                    theme_cfg.accent_color(),
                    &state.accent_hex_input,
                    theme_cfg,
                    map_msg,
                ),
                color_editor(
                    "Button Color",
                    ColorTarget::Button,
                    theme_cfg.button_rgb(),
                    theme_cfg.button_color(),
                    &state.button_hex_input,
                    theme_cfg,
                    map_msg,
                ),
            ]
            .spacing(18),
        ]
        .spacing(14),
    )
    .width(Length::Fill)
    .padding(16)
    .style(engine::card_style(theme_cfg));

    let preview_card = view_preview_strip(theme_cfg, map_msg);
    let downloads_card = view_download_dir_card(theme_cfg, download_dir, map_msg);
    let logs_card = view_logs_card(theme_cfg, logs_enabled, map_msg);
    let tools_card = view_tools_card(theme_cfg, tools);

    let content = column![
        header,
        presets_card,
        color_controls_card,
        preview_card,
        downloads_card,
        logs_card,
        tools_card
    ]
    .spacing(16)
    .width(Length::Fill);

    let scrolled = scrollable(container(content).width(Length::Fill).padding(24))
        .width(Length::Fill)
        .height(Length::Fill);

    container(scrolled)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(engine::surface_style(theme_cfg))
        .into()
}

fn view_presets_card<'a, M: Clone + 'a>(
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let mut cards_row = row![].spacing(10);

    for (index, preset) in PRESETS.iter().enumerate() {
        let is_selected = theme_cfg.preset_name == preset.name;
        cards_row = cards_row.push(preset_swatch_card(
            *preset,
            is_selected,
            theme_cfg,
            map_msg(Message::SelectPreset(index)),
        ));
    }

    container(
        column![
            row![
                text("Theme Presets").size(14).color(colors.text_primary),
                Space::new().width(Length::Fill),
                text("Instant live preview")
                    .size(11)
                    .color(colors.text_muted),
            ]
            .align_y(Alignment::Center),
            cards_row,
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .padding(16)
    .style(engine::card_style(theme_cfg))
    .into()
}

fn preset_swatch_card<'a, M: Clone + 'a>(
    preset: ThemePreset,
    is_selected: bool,
    theme_cfg: &'a ThemeConfig,
    on_press: M,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let surface = parse_hex_color(preset.surface_hex, colors.surface);
    let elevated = parse_hex_color(preset.elevated_hex, colors.elevated);
    let button_col = parse_hex_color(preset.button_hex, colors.button_bg);
    let accent = parse_hex_color(preset.accent_hex, colors.accent);

    let swatch_strip = row![
        swatch_dot(surface, 14.0, colors.border),
        swatch_dot(elevated, 14.0, colors.border),
        swatch_dot(button_col, 14.0, colors.border),
        swatch_dot(accent, 14.0, Color::TRANSPARENT),
    ]
    .spacing(5)
    .align_y(Alignment::Center);

    let label_color = if is_selected {
        colors.text_primary
    } else {
        colors.text_muted
    };

    button(
        column![
            swatch_strip,
            text(preset.name).size(12).color(label_color),
            text(preset.accent_hex)
                .font(Font::MONOSPACE)
                .size(10)
                .color(colors.text_muted),
        ]
        .spacing(6),
    )
    .width(Length::Fill)
    .padding([10, 12])
    .on_press(on_press)
    .style(engine::preset_card_style(theme_cfg, is_selected))
    .into()
}

fn swatch_dot<'a, M: 'a>(color: Color, size: f32, border_color: Color) -> Element<'a, M> {
    container(Space::new().width(size).height(size))
        .style(move |_theme: &Theme| container::Style {
            background: Some(Background::Color(color)),
            border: Border::default()
                .rounded(4.0)
                .width(1.0)
                .color(border_color),
            ..Default::default()
        })
        .into()
}

fn color_editor<'a, M: Clone + 'a>(
    title: &'a str,
    target: ColorTarget,
    rgb: [u8; 3],
    preview_color: Color,
    hex_draft: &'a str,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let is_invalid = parse_hex_rgb(hex_draft).is_none();

    let header = row![
        swatch_dot(preview_color, 22.0, colors.border_strong),
        text(title).size(13).color(colors.text_primary),
        Space::new().width(Length::Fill),
        text_input("#RRGGBB", hex_draft)
            .font(Font::MONOSPACE)
            .size(12)
            .width(92)
            .padding([5, 8])
            .on_input(move |value| map_msg(Message::HexInputChanged { target, value }))
            .on_submit(map_msg(Message::ApplyHex(target)))
            .style(engine::hex_input_style(theme_cfg, is_invalid)),
        button(text("Apply").size(11).color(colors.button_text))
            .padding([5, 10])
            .on_press(map_msg(Message::ApplyHex(target)))
            .style(engine::secondary_button_style(theme_cfg)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let r_slider = channel_row(
        "R",
        rgb[0],
        Color::from_rgb(0.90, 0.36, 0.40),
        target,
        Channel::Red,
        theme_cfg,
        map_msg,
    );
    let g_slider = channel_row(
        "G",
        rgb[1],
        Color::from_rgb(0.32, 0.78, 0.54),
        target,
        Channel::Green,
        theme_cfg,
        map_msg,
    );
    let b_slider = channel_row(
        "B",
        rgb[2],
        Color::from_rgb(0.36, 0.62, 0.96),
        target,
        Channel::Blue,
        theme_cfg,
        map_msg,
    );

    let status_note = if is_invalid {
        text("Enter a 6-digit hex color like #7C6AF7")
            .size(10)
            .color(colors.danger)
    } else {
        text(format!("Hex: {}  ·  RGB({}, {}, {})", format_hex_rgb(rgb[0], rgb[1], rgb[2]), rgb[0], rgb[1], rgb[2]))
            .font(Font::MONOSPACE)
            .size(10)
            .color(colors.text_muted)
    };

    container(column![header, r_slider, g_slider, b_slider, status_note].spacing(10))
        .width(Length::Fill)
        .padding(12)
        .style(move |_theme: &Theme| container::Style {
            background: Some(Background::Color(colors.surface)),
            border: Border::default().rounded(6.0).width(1.0).color(colors.border),
            ..Default::default()
        })
        .into()
}

fn channel_row<'a, M: Clone + 'a>(
    label: &'static str,
    value: u8,
    channel_color: Color,
    target: ColorTarget,
    channel: Channel,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);

    row![
        text(label)
            .font(Font::MONOSPACE)
            .size(11)
            .color(channel_color)
            .width(14),
        slider(0..=255, value, move |v| {
            map_msg(Message::SliderChanged {
                target,
                channel,
                value: v,
            })
        })
        .on_release(map_msg(Message::SliderReleased))
        .style(engine::channel_slider_style(theme_cfg, channel_color))
        .width(Length::Fill),
        text(format!("{value:>3}"))
            .font(Font::MONOSPACE)
            .size(11)
            .color(colors.text_muted)
            .width(28),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

fn view_preview_strip<'a, M: Clone + 'a>(
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);

    container(
        row![
            column![
                text("Live Preview").size(13).color(colors.text_primary),
                text("Buttons, badges, and controls update instantly.")
                    .size(11)
                    .color(colors.text_muted),
            ]
            .spacing(2),
            Space::new().width(Length::Fill),
            button(text("Primary Action").size(12).color(colors.accent_text))
                .padding([7, 14])
                .on_press(map_msg(Message::PreviewNoop))
                .style(engine::primary_button_style(theme_cfg)),
            button(text("Secondary Button").size(12).color(colors.button_text))
                .padding([7, 14])
                .on_press(map_msg(Message::PreviewNoop))
                .style(engine::secondary_button_style(theme_cfg)),
            container(
                row![
                    swatch_dot(colors.accent, 7.0, Color::TRANSPARENT),
                    text(theme_cfg.preset_name.as_str())
                        .size(11)
                        .color(colors.text_primary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(engine::badge_style(theme_cfg)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(16)
    .style(engine::card_style(theme_cfg))
    .into()
}

fn view_download_dir_card<'a, M: Clone + 'a>(
    theme_cfg: &'a ThemeConfig,
    download_dir: &'a str,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    container(
        column![
            text("Download Directory").size(14).color(colors.text_primary),
            text("Destination folder used by aria2c and yt-dlp.")
                .size(11)
                .color(colors.text_muted),
            text_input("~/Downloads", download_dir)
                .font(Font::MONOSPACE)
                .size(12)
                .padding([8, 10])
                .on_input(move |value| map_msg(Message::DownloadDirChanged(value)))
                .style(engine::hex_input_style(theme_cfg, false))
                .width(Length::Fill),
        ]
        .spacing(8)
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding(16)
    .style(engine::card_style(theme_cfg))
    .into()
}

fn view_logs_card<'a, M: Clone + 'a>(
    theme_cfg: &'a ThemeConfig,
    logs_enabled: bool,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let toggle_label = if logs_enabled { "Enabled" } else { "Disabled" };
    let toggle_note = if logs_enabled {
        "Live command output is streamed into the bottom log drawer."
    } else {
        "Log streaming and the bottom log drawer are hidden."
    };

    let toggle_btn = button(text(toggle_label).size(12).color(if logs_enabled {
        colors.accent_text
    } else {
        colors.button_text
    }))
    .padding([7, 16])
    .on_press(map_msg(Message::ToggleLogs));

    let toggle_btn = if logs_enabled {
        toggle_btn.style(engine::primary_button_style(theme_cfg))
    } else {
        toggle_btn.style(engine::secondary_button_style(theme_cfg))
    };

    container(
        row![
            column![
                text("Terminal Logs").size(14).color(colors.text_primary),
                text(toggle_note).size(11).color(colors.text_muted),
            ]
            .spacing(3),
            Space::new().width(Length::Fill),
            toggle_btn,
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(16)
    .style(engine::card_style(theme_cfg))
    .into()
}

fn view_tools_card<'a, M: 'a>(
    theme_cfg: &'a ThemeConfig,
    tools: &ToolAvailability,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let mut rows = column![text("Detected CLI Backends").size(13).color(colors.text_primary)]
        .spacing(6);

    for (name, path) in tools.summary() {
        let (status_label, status_color) = match path {
            Some(p) => (p.display().to_string(), colors.ok),
            None => ("not found on PATH".to_string(), colors.warn),
        };
        rows = rows.push(
            row![
                text(name)
                    .font(Font::MONOSPACE)
                    .size(12)
                    .color(colors.text_primary)
                    .width(100),
                text(status_label)
                    .font(Font::MONOSPACE)
                    .size(12)
                    .color(status_color),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );
    }

    container(rows)
        .width(Length::Fill)
        .padding(16)
        .style(engine::card_style(theme_cfg))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::presets;

    #[test]
    fn hex_input_live_updates_without_saving_until_apply() {
        let mut cfg = ThemeConfig::default();
        let mut state = SettingsState::from_theme(&cfg);
        let mut logs_enabled = true;
        let mut download_dir = String::new();

        // Partial hex does not overwrite active color or trigger save.
        let save = update(
            &mut cfg,
            &mut state,
            &mut logs_enabled,
            &mut download_dir,
            Message::HexInputChanged {
                target: ColorTarget::Accent,
                value: "#123".to_string(),
            },
        );
        assert!(!save);
        assert_eq!(cfg.accent_hex, presets::DEFAULT_ACCENT_HEX);

        // Complete valid hex previews immediately without saving.
        let save = update(
            &mut cfg,
            &mut state,
            &mut logs_enabled,
            &mut download_dir,
            Message::HexInputChanged {
                target: ColorTarget::Accent,
                value: "#3c8ee6".to_string(),
            },
        );
        assert!(!save);
        assert_eq!(cfg.accent_hex, "#3C8EE6");

        // Explicit Apply normalizes and requests save.
        let save = update(
            &mut cfg,
            &mut state,
            &mut logs_enabled,
            &mut download_dir,
            Message::ApplyHex(ColorTarget::Accent),
        );
        assert!(save);
        assert_eq!(state.accent_hex_input, "#3C8EE6");
    }

    #[test]
    fn slider_saves_only_on_release() {
        let mut cfg = ThemeConfig::default();
        let mut state = SettingsState::from_theme(&cfg);
        let mut logs_enabled = true;
        let mut download_dir = String::new();

        let save = update(
            &mut cfg,
            &mut state,
            &mut logs_enabled,
            &mut download_dir,
            Message::SliderChanged {
                target: ColorTarget::Button,
                channel: Channel::Red,
                value: 0x44,
            },
        );
        assert!(!save);
        assert_eq!(cfg.button_rgb()[0], 0x44);

        let save = update(
            &mut cfg,
            &mut state,
            &mut logs_enabled,
            &mut download_dir,
            Message::SliderReleased,
        );
        assert!(save);
    }

    #[test]
    fn toggling_logs_requests_persistence() {
        let mut cfg = ThemeConfig::default();
        let mut state = SettingsState::from_theme(&cfg);
        let mut logs_enabled = true;
        let mut download_dir = String::new();

        let save = update(
            &mut cfg,
            &mut state,
            &mut logs_enabled,
            &mut download_dir,
            Message::ToggleLogs,
        );
        assert!(save);
        assert!(!logs_enabled);
    }
}
