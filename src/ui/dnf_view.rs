use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Font, Length};

use crate::core::distro::ToolAvailability;
use crate::services::models::{DnfPackage, DnfSearchResult};
use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;

const MAX_RENDERED_ROWS: usize = 200;

/// State for the DNF package library tab.
#[derive(Debug, Clone, Default)]
pub struct DnfState {
    pub installed: Vec<DnfPackage>,
    pub loaded: bool,
    pub loading: bool,
    pub search_query: String,
    pub search_results: Vec<DnfSearchResult>,
    pub search_mode: bool,
    pub searching: bool,
    pub search_performed: bool,
    pub operation_running: bool,
    pub error_message: Option<String>,
}

impl DnfState {
    pub fn is_installed(&self, name: &str) -> bool {
        self.installed.iter().any(|pkg| pkg.name == name)
    }

    pub fn is_busy(&self) -> bool {
        self.loading || self.searching || self.operation_running
    }
}

/// UI actions emitted by the DNF manager tab.
#[derive(Debug, Clone)]
pub enum Message {
    Refresh,
    Autoremove,
    SearchQueryChanged(String),
    SubmitSearch,
    ClearSearch,
    Install { name: String },
    Remove { name: String },
    Reinstall { name: String },
}

pub fn view<'a, M: Clone + 'a>(
    state: &'a DnfState,
    tools: &'a ToolAvailability,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);

    if !tools.has_dnf5() {
        return view_missing_dnf(theme_cfg);
    }

    let busy = state.is_busy();
    let subtitle = if state.operation_running {
        "Applying DNF package changes…".to_string()
    } else if state.loading {
        "Loading installed packages…".to_string()
    } else if state.searching {
        "Searching DNF repositories…".to_string()
    } else {
        "Manage installed Fedora packages and search DNF repositories.".to_string()
    };

    let header = row![
        column![
            text("DNF").size(22).color(colors.text_primary),
            text(subtitle).size(13).color(colors.text_muted),
        ]
        .spacing(4),
        Space::new().width(Length::Fill),
        styled_button(
            "Refresh",
            false,
            !busy,
            theme_cfg,
            map_msg(Message::Refresh),
        ),
        styled_button(
            "Autoremove Unused",
            false,
            !busy,
            theme_cfg,
            map_msg(Message::Autoremove),
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let toolbar = container(
        row![
            container(
                text(format!("{} installed", state.installed.len()))
                    .size(11)
                    .color(colors.text_primary),
            )
            .padding([4, 10])
            .style(engine::badge_style(theme_cfg)),
            Space::new().width(Length::Fill),
            text("Fedora DNF5 package library")
                .size(11)
                .color(colors.text_muted),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(10)
    .style(engine::card_style(theme_cfg));

    let search_label = if state.searching {
        "Searching…"
    } else {
        "Search DNF Repos"
    };
    let mut search_row = row![
        text_input(
            "Filter installed packages or search DNF repos…",
            &state.search_query,
        )
        .font(Font::MONOSPACE)
        .size(12)
        .padding([8, 10])
        .on_input(move |value| map_msg(Message::SearchQueryChanged(value)))
        .on_submit(map_msg(Message::SubmitSearch))
        .style(engine::hex_input_style(theme_cfg, false))
        .width(Length::Fill),
        styled_button(
            search_label,
            true,
            !busy && !state.search_query.trim().is_empty(),
            theme_cfg,
            map_msg(Message::SubmitSearch),
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if state.search_mode || !state.search_query.trim().is_empty() {
        search_row = search_row.push(styled_button(
            "Back to Installed",
            false,
            true,
            theme_cfg,
            map_msg(Message::ClearSearch),
        ));
    }

    let search_bar = container(search_row)
        .width(Length::Fill)
        .padding(10)
        .style(engine::card_style(theme_cfg));

    let mut content = column![header, toolbar, search_bar]
        .spacing(14)
        .width(Length::Fill)
        .height(Length::Fill);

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

    if state.search_mode {
        content = content.push(search_results_card(state, theme_cfg, map_msg));
    } else {
        content = content.push(installed_list_card(state, theme_cfg, map_msg));
    }

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(24)
        .style(engine::surface_style(theme_cfg))
        .into()
}

fn view_missing_dnf<'a, M: Clone + 'a>(theme_cfg: &'a ThemeConfig) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let content = column![
        text("DNF").size(22).color(colors.text_primary),
        container(
            column![
                text("dnf5 is not installed")
                    .size(15)
                    .color(colors.text_primary),
                text("Install dnf5 on a Fedora-family system to manage system packages.")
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

fn installed_list_card<'a, M: Clone + 'a>(
    state: &'a DnfState,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let query = state.search_query.trim().to_ascii_lowercase();
    let items: Vec<&DnfPackage> = state
        .installed
        .iter()
        .filter(|item| {
            query.is_empty()
                || item.name.to_ascii_lowercase().contains(&query)
                || item.arch.to_ascii_lowercase().contains(&query)
                || item.version.to_ascii_lowercase().contains(&query)
                || item.repo.to_ascii_lowercase().contains(&query)
        })
        .collect();

    let body: Element<'a, M> = if items.is_empty() {
        let empty_msg = if state.loading {
            "Loading installed packages…"
        } else if !query.is_empty() {
            "No installed packages match your filter."
        } else {
            "No installed packages found."
        };
        container(text(empty_msg).size(12).color(colors.text_muted))
            .padding(16)
            .width(Length::Fill)
            .into()
    } else {
        let total = items.len();
        let mut list = column![].spacing(6).width(Length::Fill);
        if total > MAX_RENDERED_ROWS {
            list = list.push(
                text(format!(
                    "Showing {MAX_RENDERED_ROWS} of {total} — type to filter"
                ))
                .size(11)
                .color(colors.text_muted),
            );
        }
        for item in items.into_iter().take(MAX_RENDERED_ROWS) {
            list = list.push(installed_row(item, state, theme_cfg, map_msg));
        }
        scrollable(list).height(Length::Fill).into()
    };

    container(column![body].spacing(8))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(12)
        .style(engine::card_style(theme_cfg))
        .into()
}

fn installed_row<'a, M: Clone + 'a>(
    item: &'a DnfPackage,
    state: &'a DnfState,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let version = if item.version.is_empty() {
        "—"
    } else {
        item.version.as_str()
    };
    let repo = if item.repo.is_empty() {
        "unknown"
    } else {
        item.repo.as_str()
    };
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };

    let row_content = row![
        column![
            text(&item.name)
                .size(13)
                .font(bold)
                .color(colors.text_primary),
            text(if item.arch.is_empty() {
                "—".to_string()
            } else {
                item.arch.clone()
            })
            .font(Font::MONOSPACE)
            .size(11)
            .color(colors.text_muted),
        ]
        .spacing(2)
        .width(Length::FillPortion(5)),
        text(version)
            .font(Font::MONOSPACE)
            .size(11)
            .color(colors.accent)
            .width(Length::FillPortion(3)),
        container(text(repo).size(10).color(colors.text_primary))
            .padding([2, 8])
            .style(engine::badge_style(theme_cfg)),
        styled_button(
            "Reinstall",
            false,
            !state.operation_running,
            theme_cfg,
            map_msg(Message::Reinstall {
                name: item.name.clone(),
            }),
        ),
        styled_button(
            "Remove",
            false,
            !state.operation_running,
            theme_cfg,
            map_msg(Message::Remove {
                name: item.name.clone(),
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

fn search_results_card<'a, M: Clone + 'a>(
    state: &'a DnfState,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);

    let body: Element<'a, M> = if state.searching && state.search_results.is_empty() {
        container(
            text("Searching DNF repositories…")
                .size(12)
                .color(colors.text_muted),
        )
        .padding(16)
        .width(Length::Fill)
        .into()
    } else if state.search_results.is_empty() {
        let msg = if state.search_performed {
            "No matching packages found in DNF repositories."
        } else {
            "Enter a query and press Enter or click Search DNF Repos."
        };
        container(text(msg).size(12).color(colors.text_muted))
            .padding(16)
            .width(Length::Fill)
            .into()
    } else {
        let mut list = column![].spacing(6).width(Length::Fill);
        for result in state.search_results.iter().take(MAX_RENDERED_ROWS) {
            list = list.push(search_result_row(result, state, theme_cfg, map_msg));
        }
        scrollable(list).height(Length::Fill).into()
    };

    container(column![body].spacing(8))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(12)
        .style(engine::card_style(theme_cfg))
        .into()
}

fn search_result_row<'a, M: Clone + 'a>(
    result: &'a DnfSearchResult,
    state: &'a DnfState,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let is_installed = state.is_installed(&result.name);
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };

    let action: Element<'a, M> = if is_installed {
        container(text("Installed").size(11).color(colors.text_primary))
            .padding([5, 12])
            .style(engine::badge_style(theme_cfg))
            .into()
    } else {
        styled_button(
            "Install",
            true,
            !state.operation_running,
            theme_cfg,
            map_msg(Message::Install {
                name: result.name.clone(),
            }),
        )
    };

    let row_content = row![
        column![
            row![
                text(&result.name)
                    .size(13)
                    .font(bold)
                    .color(colors.text_primary),
                text(if result.arch.is_empty() {
                    String::new()
                } else {
                    format!(".{}", result.arch)
                })
                .font(Font::MONOSPACE)
                .size(11)
                .color(colors.text_muted),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            text(&result.summary).size(11).color(colors.text_muted),
        ]
        .spacing(3)
        .width(Length::Fill),
        action,
    ]
    .spacing(12)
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
