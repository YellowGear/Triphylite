use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Font, Length};

use crate::core::distro::ToolAvailability;
use crate::services::models::{DnfRepo, FlatpakRemote};
use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;

const MAX_RENDERED_REPOS: usize = 200;

/// State for the Repositories (DNF5, Copr, Flatpak remotes) tab.
#[derive(Debug, Clone, Default)]
pub struct ReposState {
    pub dnf_repos: Vec<DnfRepo>,
    pub dnf_loaded: bool,
    pub dnf_loading: bool,
    pub dnf_filter: String,
    pub copr_input: String,
    pub flatpak_remotes: Vec<FlatpakRemote>,
    pub flatpak_loaded: bool,
    pub flatpak_loading: bool,
    pub operation_running: bool,
    pub error_message: Option<String>,
}

impl ReposState {
    pub fn is_busy(&self) -> bool {
        self.dnf_loading || self.flatpak_loading || self.operation_running
    }

    pub fn enabled_dnf_count(&self) -> usize {
        self.dnf_repos.iter().filter(|repo| repo.enabled).count()
    }

    pub fn has_flathub_enabled(&self) -> bool {
        self.flatpak_remotes
            .iter()
            .any(|remote| remote.name == "flathub" && remote.enabled)
    }

    pub fn flathub_remote(&self) -> Option<&FlatpakRemote> {
        self.flatpak_remotes
            .iter()
            .find(|remote| remote.name == "flathub")
    }
}

/// UI actions emitted by the Repositories tab.
#[derive(Debug, Clone)]
pub enum Message {
    RefreshDnf,
    ToggleDnfRepo { id: String, enabled: bool },
    DnfFilterChanged(String),
    CoprInputChanged(String),
    EnableCopr,
    RemoveCopr { id: String },
    RefreshFlatpakRemotes,
    AddFlathub,
    AddFlathubBeta,
    ToggleFlatpakRemote { name: String, enabled: bool },
    RemoveFlatpakRemote { name: String },
}

pub fn view<'a, M: Clone + 'a>(
    state: &'a ReposState,
    tools: &'a ToolAvailability,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let show_dnf = tools.has_dnf5();
    let show_flatpak = tools.flatpak.is_some();
    let busy = state.is_busy();

    let subtitle = if state.operation_running {
        "Applying repository changes…".to_string()
    } else {
        "Manage DNF5 repositories, Copr projects, and Flatpak remotes.".to_string()
    };

    let header = column![
        text("Repositories").size(22).color(colors.text_primary),
        text(subtitle).size(13).color(colors.text_muted),
    ]
    .spacing(4);

    let mut content = column![header].spacing(14).width(Length::Fill);

    if let Some(err) = &state.error_message {
        content = content.push(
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

    if !show_dnf && !show_flatpak {
        content = content.push(
            container(
                text("Neither dnf5 nor flatpak was found on PATH.")
                    .size(12)
                    .color(colors.text_muted),
            )
            .width(Length::Fill)
            .padding(16)
            .style(engine::card_style(theme_cfg)),
        );
    }

    if show_flatpak {
        content = content.push(flatpak_section(state, busy, theme_cfg, map_msg));
    }

    if show_dnf {
        content = content.push(dnf_section(state, busy, theme_cfg, map_msg));
    }

    container(
        scrollable(
            container(content)
                .width(Length::Fill)
                .padding(24),
        )
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(engine::surface_style(theme_cfg))
    .into()
}

fn flatpak_section<'a, M: Clone + 'a>(
    state: &'a ReposState,
    busy: bool,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);

    let flathub_action: Element<'a, M> = if state.has_flathub_enabled() {
        container(
            text("Flathub Enabled")
                .size(11)
                .color(colors.text_primary),
        )
        .padding([5, 10])
        .style(engine::badge_style(theme_cfg))
        .into()
    } else {
        styled_button(
            "Enable Flathub",
            true,
            !busy,
            theme_cfg,
            map_msg(Message::AddFlathub),
        )
    };

    let has_beta = state
        .flatpak_remotes
        .iter()
        .any(|remote| remote.name == "flathub-beta");

    let mut header_row = row![
        text("Flatpak Remotes (Flathub)")
            .size(14)
            .color(colors.text_primary),
        Space::new().width(Length::Fill),
        flathub_action,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if !has_beta {
        header_row = header_row.push(styled_button(
            "Add Flathub Beta",
            false,
            !busy,
            theme_cfg,
            map_msg(Message::AddFlathubBeta),
        ));
    }

    header_row = header_row.push(styled_button(
        "Refresh",
        false,
        !busy,
        theme_cfg,
        map_msg(Message::RefreshFlatpakRemotes),
    ));

    let body: Element<'a, M> = if state.flatpak_remotes.is_empty() {
        let msg = if state.flatpak_loading {
            "Loading Flatpak remotes…"
        } else {
            "No Flatpak remotes configured. Enable Flathub to get started."
        };
        container(text(msg).size(12).color(colors.text_muted))
            .padding(12)
            .width(Length::Fill)
            .into()
    } else {
        let mut list = column![].spacing(6).width(Length::Fill);
        for remote in state.flatpak_remotes.iter().take(MAX_RENDERED_REPOS) {
            list = list.push(flatpak_remote_row(remote, busy, theme_cfg, map_msg));
        }
        scrollable(list).height(Length::Fixed(200.0)).into()
    };

    container(column![header_row, body].spacing(10))
        .width(Length::Fill)
        .padding(14)
        .style(engine::card_style(theme_cfg))
        .into()
}

fn flatpak_remote_row<'a, M: Clone + 'a>(
    remote: &'a FlatpakRemote,
    busy: bool,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };
    let status_label = if remote.enabled { "Enabled" } else { "Disabled" };
    let toggle_label = if remote.enabled { "Disable" } else { "Enable" };

    let row_content = row![
        column![
            text(&remote.title)
                .size(13)
                .font(bold)
                .color(colors.text_primary),
            text(&remote.name)
                .font(Font::MONOSPACE)
                .size(11)
                .color(colors.accent),
            text(if remote.url.is_empty() {
                "—"
            } else {
                remote.url.as_str()
            })
            .font(Font::MONOSPACE)
            .size(10)
            .color(colors.text_muted),
        ]
        .spacing(2)
        .width(Length::Fill),
        status_badge(status_label, remote.enabled, theme_cfg),
        styled_button(
            toggle_label,
            false,
            !busy,
            theme_cfg,
            map_msg(Message::ToggleFlatpakRemote {
                name: remote.name.clone(),
                enabled: !remote.enabled,
            }),
        ),
        styled_button(
            "Remove",
            false,
            !busy,
            theme_cfg,
            map_msg(Message::RemoveFlatpakRemote {
                name: remote.name.clone(),
            }),
        ),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    container(row_content)
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |_theme: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(colors.surface)),
            border: iced::Border::default()
                .rounded(5.0)
                .width(1.0)
                .color(colors.border),
            text_color: Some(colors.text_primary),
            ..Default::default()
        })
        .into()
}

fn dnf_section<'a, M: Clone + 'a>(
    state: &'a ReposState,
    busy: bool,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);

    let count_badge = container(
        text(format!(
            "{} enabled / {} total",
            state.enabled_dnf_count(),
            state.dnf_repos.len()
        ))
        .size(11)
        .color(colors.text_primary),
    )
    .padding([3, 9])
    .style(engine::badge_style(theme_cfg));

    let header_row = row![
        text("DNF5 & Copr").size(14).color(colors.text_primary),
        count_badge,
        Space::new().width(Length::Fill),
        styled_button(
            "Refresh",
            false,
            !busy,
            theme_cfg,
            map_msg(Message::RefreshDnf),
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let copr_row = row![
        text_input("owner/project (e.g. atim/neovim)", &state.copr_input)
            .font(Font::MONOSPACE)
            .size(12)
            .padding([8, 10])
            .on_input(move |value| map_msg(Message::CoprInputChanged(value)))
            .on_submit(map_msg(Message::EnableCopr))
            .style(engine::hex_input_style(theme_cfg, false))
            .width(Length::Fill),
        styled_button(
            "Enable Copr",
            true,
            !busy && !state.copr_input.trim().is_empty(),
            theme_cfg,
            map_msg(Message::EnableCopr),
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let filter_row = text_input("Filter repositories…", &state.dnf_filter)
        .font(Font::MONOSPACE)
        .size(12)
        .padding([8, 10])
        .on_input(move |value| map_msg(Message::DnfFilterChanged(value)))
        .style(engine::hex_input_style(theme_cfg, false))
        .width(Length::Fill);

    let query = state.dnf_filter.trim().to_ascii_lowercase();
    let repos: Vec<&DnfRepo> = state
        .dnf_repos
        .iter()
        .filter(|repo| {
            query.is_empty()
                || repo.id.to_ascii_lowercase().contains(&query)
                || repo.name.to_ascii_lowercase().contains(&query)
        })
        .collect();

    let body: Element<'a, M> = if repos.is_empty() {
        let msg = if state.dnf_loading {
            "Loading DNF repositories…"
        } else if !query.is_empty() {
            "No repositories match your filter."
        } else {
            "No DNF repositories found."
        };
        container(text(msg).size(12).color(colors.text_muted))
            .padding(12)
            .width(Length::Fill)
            .into()
    } else {
        let total = repos.len();
        let mut list = column![].spacing(6).width(Length::Fill);
        if total > MAX_RENDERED_REPOS {
            list = list.push(
                text(format!(
                    "Showing {MAX_RENDERED_REPOS} of {total} — type to filter"
                ))
                .size(11)
                .color(colors.text_muted),
            );
        }
        for repo in repos.into_iter().take(MAX_RENDERED_REPOS) {
            list = list.push(dnf_repo_row(repo, busy, theme_cfg, map_msg));
        }
        scrollable(list).height(Length::Fixed(280.0)).into()
    };

    container(
        column![header_row, copr_row, filter_row, body]
            .spacing(10)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding(14)
    .style(engine::card_style(theme_cfg))
    .into()
}

fn dnf_repo_row<'a, M: Clone + 'a>(
    repo: &'a DnfRepo,
    busy: bool,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };
    let status_label = if repo.enabled { "Enabled" } else { "Disabled" };
    let toggle_label = if repo.enabled { "Disable" } else { "Enable" };

    let mut row_content = row![
        column![
            text(&repo.id)
                .font(Font::MONOSPACE)
                .size(12)
                .font(bold)
                .color(colors.accent),
            text(&repo.name).size(11).color(colors.text_muted),
        ]
        .spacing(2)
        .width(Length::Fill),
        status_badge(status_label, repo.enabled, theme_cfg),
        styled_button(
            toggle_label,
            false,
            !busy,
            theme_cfg,
            map_msg(Message::ToggleDnfRepo {
                id: repo.id.clone(),
                enabled: !repo.enabled,
            }),
        ),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    if repo.id.starts_with("copr:") {
        row_content = row_content.push(styled_button(
            "Remove Copr",
            false,
            !busy,
            theme_cfg,
            map_msg(Message::RemoveCopr {
                id: repo.id.clone(),
            }),
        ));
    }

    container(row_content)
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |_theme: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(colors.surface)),
            border: iced::Border::default()
                .rounded(5.0)
                .width(1.0)
                .color(colors.border),
            text_color: Some(colors.text_primary),
            ..Default::default()
        })
        .into()
}

fn status_badge<'a, M: 'a>(
    label: &'a str,
    enabled: bool,
    theme_cfg: &'a ThemeConfig,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    if enabled {
        container(text(label).size(10).color(colors.text_primary))
            .padding([2, 8])
            .style(engine::badge_style(theme_cfg))
            .into()
    } else {
        container(text(label).size(10).color(colors.text_muted))
            .padding([2, 8])
            .style(move |_theme: &iced::Theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(colors.surface)),
                border: iced::Border::default()
                    .rounded(10.0)
                    .width(1.0)
                    .color(colors.border),
                text_color: Some(colors.text_muted),
                ..Default::default()
            })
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
