use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Font, Length};

use crate::core::distro::ToolAvailability;
use crate::services::models::{FlatpakFilter, FlatpakSearchResult, InstalledFlatpak};
use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;

/// State for the Flatpak manager tab.
#[derive(Debug, Clone, Default)]
pub struct FlatpakState {
    pub filter: FlatpakFilter,
    pub installed_apps: Vec<InstalledFlatpak>,
    pub installed_runtimes: Vec<InstalledFlatpak>,
    pub apps_loaded: bool,
    pub runtimes_loaded: bool,
    pub loading_installed: bool,
    pub search_query: String,
    pub search_results: Vec<FlatpakSearchResult>,
    pub search_mode: bool,
    pub searching: bool,
    pub search_performed: bool,
    pub operation_running: bool,
    pub error_message: Option<String>,
}

impl FlatpakState {
    pub fn installed(&self, filter: FlatpakFilter) -> &[InstalledFlatpak] {
        match filter {
            FlatpakFilter::Apps => &self.installed_apps,
            FlatpakFilter::Runtimes => &self.installed_runtimes,
        }
    }

    pub fn is_loaded(&self, filter: FlatpakFilter) -> bool {
        match filter {
            FlatpakFilter::Apps => self.apps_loaded,
            FlatpakFilter::Runtimes => self.runtimes_loaded,
        }
    }

    pub fn set_installed(&mut self, filter: FlatpakFilter, list: Vec<InstalledFlatpak>) {
        match filter {
            FlatpakFilter::Apps => {
                self.installed_apps = list;
                self.apps_loaded = true;
            }
            FlatpakFilter::Runtimes => {
                self.installed_runtimes = list;
                self.runtimes_loaded = true;
            }
        }
    }

    pub fn is_installed(&self, app_id: &str) -> bool {
        self.installed_apps
            .iter()
            .chain(self.installed_runtimes.iter())
            .any(|item| item.app_id == app_id)
    }

    pub fn is_busy(&self) -> bool {
        self.loading_installed || self.searching || self.operation_running
    }
}

/// UI actions emitted by the Flatpak manager tab.
#[derive(Debug, Clone)]
pub enum Message {
    SelectFilter(FlatpakFilter),
    Refresh,
    CleanUnused,
    SearchQueryChanged(String),
    SubmitSearch,
    ClearSearch,
    Install { app_id: String, remotes: String },
    Uninstall { app_id: String },
    Reinstall { app_id: String, origin: String },
}

pub fn view<'a, M: Clone + 'a>(
    state: &'a FlatpakState,
    tools: &'a ToolAvailability,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);

    if tools.flatpak.is_none() {
        return view_missing_flatpak(theme_cfg);
    }

    let busy = state.is_busy();
    let subtitle = if state.operation_running {
        "Applying Flatpak changes…".to_string()
    } else if state.loading_installed {
        "Loading installed packages…".to_string()
    } else if state.searching {
        "Searching remotes…".to_string()
    } else {
        "Manage installed Flatpak applications and runtimes.".to_string()
    };

    let header = row![
        column![
            text("Flatpak").size(22).color(colors.text_primary),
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
            "Clean Unused",
            false,
            !busy,
            theme_cfg,
            map_msg(Message::CleanUnused),
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let toolbar = container(
        row![
            segment_button(
                "Apps",
                state.installed_apps.len(),
                state.filter == FlatpakFilter::Apps,
                theme_cfg,
                map_msg(Message::SelectFilter(FlatpakFilter::Apps)),
            ),
            segment_button(
                "Runtimes",
                state.installed_runtimes.len(),
                state.filter == FlatpakFilter::Runtimes,
                theme_cfg,
                map_msg(Message::SelectFilter(FlatpakFilter::Runtimes)),
            ),
            Space::new().width(Length::Fill),
            text(format!(
                "{} installed",
                state.installed(state.filter).len()
            ))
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
        "Search Flathub / Remotes"
    };
    let mut search_row = row![
        text_input(
            "Filter installed packages or search remotes…",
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
        content = content.push(remote_results_card(state, theme_cfg, map_msg));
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

fn view_missing_flatpak<'a, M: Clone + 'a>(theme_cfg: &'a ThemeConfig) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let content = column![
        text("Flatpak").size(22).color(colors.text_primary),
        container(
            column![
                text("Flatpak is not installed").size(15).color(colors.text_primary),
                text("Install Flatpak to manage applications and runtimes from remotes like Flathub.")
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
    state: &'a FlatpakState,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let query = state.search_query.trim().to_ascii_lowercase();
    let items: Vec<&InstalledFlatpak> = state
        .installed(state.filter)
        .iter()
        .filter(|item| {
            query.is_empty()
                || item.name.to_ascii_lowercase().contains(&query)
                || item.app_id.to_ascii_lowercase().contains(&query)
                || item.version.to_ascii_lowercase().contains(&query)
                || item.origin.to_ascii_lowercase().contains(&query)
        })
        .collect();

    let body: Element<'a, M> = if items.is_empty() {
        let empty_msg = if state.loading_installed {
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
        let mut list = column![].spacing(6).width(Length::Fill);
        for item in items {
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
    item: &'a InstalledFlatpak,
    state: &'a FlatpakState,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let version = if item.version.is_empty() {
        "—"
    } else {
        item.version.as_str()
    };
    let origin = if item.origin.is_empty() {
        "unknown"
    } else {
        item.origin.as_str()
    };
    let size = if item.size.is_empty() {
        "—"
    } else {
        item.size.as_str()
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
            text(&item.app_id)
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
            .width(Length::FillPortion(2)),
        container(text(origin).size(10).color(colors.text_primary))
            .padding([2, 8])
            .style(engine::badge_style(theme_cfg)),
        text(size)
            .font(Font::MONOSPACE)
            .size(11)
            .color(colors.text_muted)
            .width(82),
        styled_button(
            "Reinstall",
            false,
            !state.operation_running,
            theme_cfg,
            map_msg(Message::Reinstall {
                app_id: item.app_id.clone(),
                origin: item.origin.clone(),
            }),
        ),
        styled_button(
            "Uninstall",
            false,
            !state.operation_running,
            theme_cfg,
            map_msg(Message::Uninstall {
                app_id: item.app_id.clone(),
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

fn remote_results_card<'a, M: Clone + 'a>(
    state: &'a FlatpakState,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);

    let body: Element<'a, M> = if state.searching && state.search_results.is_empty() {
        container(
            text("Searching remotes…")
                .size(12)
                .color(colors.text_muted),
        )
        .padding(16)
        .width(Length::Fill)
        .into()
    } else if state.search_results.is_empty() {
        let msg = if state.search_performed {
            "No matches found on configured remotes."
        } else {
            "Enter a query and press Enter or click Search Flathub / Remotes."
        };
        container(text(msg).size(12).color(colors.text_muted))
            .padding(16)
            .width(Length::Fill)
            .into()
    } else {
        let mut list = column![].spacing(6).width(Length::Fill);
        for result in &state.search_results {
            list = list.push(search_result_row(
                result,
                state,
                theme_cfg,
                map_msg,
            ));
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
    result: &'a FlatpakSearchResult,
    state: &'a FlatpakState,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let is_installed = state.is_installed(&result.app_id);
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };

    let meta = format!(
        "{}  ·  {}  ·  {}",
        if result.version.is_empty() {
            "—"
        } else {
            result.version.as_str()
        },
        if result.branch.is_empty() {
            "—"
        } else {
            result.branch.as_str()
        },
        if result.remotes.is_empty() {
            "—"
        } else {
            result.remotes.as_str()
        }
    );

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
                app_id: result.app_id.clone(),
                remotes: result.remotes.clone(),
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
                text(&result.app_id)
                    .font(Font::MONOSPACE)
                    .size(11)
                    .color(colors.text_muted),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(&result.description)
                .size(11)
                .color(colors.text_muted),
            text(meta)
                .font(Font::MONOSPACE)
                .size(10)
                .color(colors.accent),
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

fn segment_button<'a, M: Clone + 'a>(
    label: &'a str,
    count: usize,
    active: bool,
    theme_cfg: &'a ThemeConfig,
    on_press: M,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let label_color = if active {
        colors.accent_text
    } else {
        colors.button_text
    };
    let content = row![
        text(label).size(12).color(label_color),
        container(
            text(count.to_string())
                .size(10)
                .color(colors.text_primary),
        )
        .padding([1, 6])
        .style(engine::badge_style(theme_cfg)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if active {
        button(content)
            .padding([6, 12])
            .on_press(on_press)
            .style(engine::primary_button_style(theme_cfg))
            .into()
    } else {
        button(content)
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
