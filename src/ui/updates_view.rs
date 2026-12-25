use iced::widget::{button, column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Font, Length};

use crate::core::distro::ToolAvailability;
use crate::services::models::{PendingUpdate, RebootStatus, UpdateSource};
use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;

/// State for the Updates tab.
#[derive(Debug, Clone, Default)]
pub struct UpdatesState {
    pub dnf_updates: Vec<PendingUpdate>,
    pub flatpak_updates: Vec<PendingUpdate>,
    pub fwupd_updates: Vec<PendingUpdate>,
    pub reboot_status: RebootStatus,
    pub reboot_dismissed: bool,
    pub is_busy: bool,
    pub has_checked: bool,
    pub dnf_checked: bool,
    pub flatpak_checked: bool,
    pub fwupd_checked: bool,
    pub error_message: Option<String>,
}

impl UpdatesState {
    pub fn total_pending(&self) -> usize {
        self.dnf_updates.len() + self.flatpak_updates.len() + self.fwupd_updates.len()
    }
}

/// UI actions emitted by the Updates tab.
#[derive(Debug, Clone, Copy)]
pub enum Message {
    CheckAll,
    UpdateAll,
    UpdateSection(UpdateSource),
}

pub fn view<'a, M: Clone + 'a>(
    state: &'a UpdatesState,
    tools: &'a ToolAvailability,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);

    let total = state.total_pending();
    let subtitle = if state.is_busy {
        "Checking or applying updates…".to_string()
    } else if !state.has_checked {
        "System, Flatpak, and Firmware updates — click Check for Updates to scan.".to_string()
    } else if total == 0 {
        "Everything is up to date.".to_string()
    } else {
        format!(
            "{total} pending update{} available.",
            if total == 1 { "" } else { "s" }
        )
    };

    let check_btn = {
        let mut btn = button(
            text(if state.is_busy {
                "Working…"
            } else {
                "Check for Updates"
            })
            .size(12)
            .color(colors.button_text),
        )
        .padding([7, 14])
        .style(engine::secondary_button_style(theme_cfg));

        if !state.is_busy {
            btn = btn.on_press(map_msg(Message::CheckAll));
        }
        btn
    };

    let update_all_btn = {
        let mut btn = button(
            text("Update All")
                .size(12)
                .color(colors.accent_text),
        )
        .padding([7, 14])
        .style(engine::primary_button_style(theme_cfg));

        if !state.is_busy && total > 0 {
            btn = btn.on_press(map_msg(Message::UpdateAll));
        }
        btn
    };

    let header = row![
        column![
            text("Updates").size(22).color(colors.text_primary),
            text(subtitle).size(13).color(colors.text_muted),
        ]
        .spacing(4),
        Space::new().width(Length::Fill),
        row![check_btn, update_all_btn].spacing(8),
    ]
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let mut sections = column![header].spacing(16).width(Length::Fill);

    if let Some(err) = &state.error_message {
        sections = sections.push(
            container(text(err.as_str()).size(12).color(colors.danger))
                .width(Length::Fill)
                .padding(10)
                .style(move |_theme: &iced::Theme| iced::widget::container::Style {
                    background: Some(iced::Background::Color(engine::mix(
                        colors.elevated,
                        colors.danger,
                        0.16,
                    ))),
                    border: iced::Border::default()
                        .rounded(6.0)
                        .width(1.0)
                        .color(engine::with_alpha(colors.danger, 0.5)),
                    text_color: Some(colors.text_primary),
                    ..Default::default()
                }),
        );
    }

    if tools.has_dnf5() {
        sections = sections.push(update_section_card(
            "System Packages (DNF5)",
            "Update DNF",
            UpdateSource::Dnf,
            &state.dnf_updates,
            state.is_busy,
            state.dnf_checked,
            theme_cfg,
            map_msg,
        ));
    }

    if tools.flatpak.is_some() {
        sections = sections.push(update_section_card(
            "Flatpak (Apps & Runtimes)",
            "Update Flatpak",
            UpdateSource::Flatpak,
            &state.flatpak_updates,
            state.is_busy,
            state.flatpak_checked,
            theme_cfg,
            map_msg,
        ));
    }

    if tools.fwupdmgr.is_some() {
        sections = sections.push(update_section_card(
            "Firmware (fwupd)",
            "Update Firmware",
            UpdateSource::Firmware,
            &state.fwupd_updates,
            state.is_busy,
            state.fwupd_checked,
            theme_cfg,
            map_msg,
        ));
    }

    scrollable(
        container(sections)
            .width(Length::Fill)
            .padding(24),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

#[allow(clippy::too_many_arguments)]
fn update_section_card<'a, M: Clone + 'a>(
    title: &'a str,
    button_label: &'a str,
    source: UpdateSource,
    updates: &'a [PendingUpdate],
    is_busy: bool,
    has_checked: bool,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let count = updates.len();

    let badge = container(
        text(format!("{count}"))
            .size(11)
            .color(colors.text_primary),
    )
    .padding([2, 8])
    .style(engine::badge_style(theme_cfg));

    let mut action_btn = button(text(button_label).size(12).color(colors.button_text))
        .padding([5, 12])
        .style(engine::secondary_button_style(theme_cfg));

    if !is_busy && count > 0 {
        action_btn = action_btn.on_press(map_msg(Message::UpdateSection(source)));
    }

    let card_header = row![
        text(title).size(14).color(colors.text_primary),
        badge,
        Space::new().width(Length::Fill),
        action_btn,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let body: Element<'a, M> = if updates.is_empty() {
        let empty_msg = if has_checked {
            "No pending updates."
        } else {
            "Not checked yet."
        };
        text(empty_msg).size(12).color(colors.text_muted).into()
    } else {
        let mut list = column![].spacing(6);
        for item in updates {
            list = list.push(
                row![
                    text(&item.name)
                        .size(12)
                        .color(colors.text_primary)
                        .width(Length::FillPortion(3)),
                    text(&item.version)
                        .font(Font::MONOSPACE)
                        .size(11)
                        .color(colors.accent)
                        .width(Length::FillPortion(2)),
                    text(&item.repo_or_origin)
                        .font(Font::MONOSPACE)
                        .size(11)
                        .color(colors.text_muted)
                        .width(Length::FillPortion(1)),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }

        scrollable(list).height(180).into()
    };

    container(column![card_header, body].spacing(10))
        .width(Length::Fill)
        .padding(16)
        .style(engine::card_style(theme_cfg))
        .into()
}
