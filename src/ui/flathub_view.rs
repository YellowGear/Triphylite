use std::collections::{HashMap, HashSet};

use iced::widget::text::Wrapping;
use iced::widget::{
    button, column, container, image, responsive, row, scrollable, text, text_input, Space,
};
use iced::{Alignment, Background, Border, ContentFit, Element, Font, Length, Theme};

use crate::core::distro::ToolAvailability;
use crate::services::models::{FlathubApp, FlathubCollection, InstalledFlatpak};
use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;

/// Number of apps revealed per "Load more" step in the Flathub grid.
pub const PAGE_SIZE: usize = 60;

/// State for the Flathub App Store tab.
#[derive(Debug, Clone)]
pub struct FlathubState {
    pub collection: FlathubCollection,
    pub apps: Vec<FlathubApp>,
    pub loading: bool,
    pub loaded: bool,
    pub search_query: String,
    pub search_mode: bool,
    pub search_results: Vec<FlathubApp>,
    pub searching: bool,
    pub icons: HashMap<String, image::Handle>,
    pub pending_icons: HashSet<String>,
    pub operation_running: bool,
    pub error_message: Option<String>,
    pub visible_count: usize,
}

impl Default for FlathubState {
    fn default() -> Self {
        Self {
            collection: FlathubCollection::default(),
            apps: Vec::new(),
            loading: false,
            loaded: false,
            search_query: String::new(),
            search_mode: false,
            search_results: Vec::new(),
            searching: false,
            icons: HashMap::new(),
            pending_icons: HashSet::new(),
            operation_running: false,
            error_message: None,
            visible_count: PAGE_SIZE,
        }
    }
}

/// UI actions emitted by the Flathub App Store tab.
#[derive(Debug, Clone)]
pub enum Message {
    SearchQueryChanged(String),
    SubmitSearch,
    SelectCollection(FlathubCollection),
    LoadMore,
    Install { app_id: String },
    Reinstall { app_id: String },
    Uninstall { app_id: String },
}

pub fn view<'a, M: Clone + 'a>(
    state: &'a FlathubState,
    tools: &'a ToolAvailability,
    installed_apps: &'a [InstalledFlatpak],
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);

    if tools.flatpak.is_none() {
        return view_missing_flatpak(theme_cfg);
    }

    let subtitle = if state.operation_running {
        "Applying Flatpak changes…".to_string()
    } else if state.searching {
        "Searching Flathub…".to_string()
    } else if state.loading {
        "Loading Flathub apps…".to_string()
    } else {
        "Discover and install applications from Flathub.".to_string()
    };

    let header = column![
        text("Flathub").size(22).color(colors.text_primary),
        text(subtitle).size(13).color(colors.text_muted),
    ]
    .spacing(4)
    .width(Length::Fill);

    let search_btn = styled_button(
        if state.searching { "Searching…" } else { "Search" },
        true,
        !state.searching && !state.search_query.trim().is_empty(),
        theme_cfg,
        map_msg(Message::SubmitSearch),
    );

    let search_row = row![
        text_input("Search Flathub apps…", &state.search_query)
            .font(Font::MONOSPACE)
            .size(12)
            .padding([8, 10])
            .on_input(move |value| map_msg(Message::SearchQueryChanged(value)))
            .on_submit(map_msg(Message::SubmitSearch))
            .style(engine::hex_input_style(theme_cfg, false))
            .width(Length::Fill),
        search_btn,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let pills_row = row![
        collection_pill(
            state,
            FlathubCollection::Popular,
            theme_cfg,
            map_msg(Message::SelectCollection(FlathubCollection::Popular)),
        ),
        collection_pill(
            state,
            FlathubCollection::Trending,
            theme_cfg,
            map_msg(Message::SelectCollection(FlathubCollection::Trending)),
        ),
        collection_pill(
            state,
            FlathubCollection::RecentlyUpdated,
            theme_cfg,
            map_msg(Message::SelectCollection(FlathubCollection::RecentlyUpdated)),
        ),
        Space::new().width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let top_bar = container(
        column![search_row, pills_row]
            .spacing(10)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding(12)
    .style(engine::card_style(theme_cfg));

    let mut content = column![header, top_bar]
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

    let (all_apps, empty_message): (&[FlathubApp], Option<&str>) = if state.search_mode {
        if state.searching && state.search_results.is_empty() {
            (&[], Some("Searching Flathub…"))
        } else if state.search_results.is_empty() {
            (&[], Some("No matching Flathub apps found."))
        } else {
            (&state.search_results, None)
        }
    } else if state.loading && state.apps.is_empty() {
        (&[], Some("Loading Flathub apps…"))
    } else if state.apps.is_empty() {
        (&[], Some("No apps available in this collection."))
    } else {
        (&state.apps, None)
    };

    let visible_len = all_apps.len().min(state.visible_count);
    let apps = &all_apps[..visible_len];
    let remaining = all_apps.len().saturating_sub(visible_len);

    let body: Element<'a, M> = if let Some(msg) = empty_message {
        container(text(msg).size(12).color(colors.text_muted))
            .width(Length::Fill)
            .padding(20)
            .into()
    } else {
        let mut inner = column![app_grid(apps, state, installed_apps, theme_cfg, map_msg)]
            .spacing(14)
            .width(Length::Fill);
        if remaining > 0 {
            inner = inner.push(load_more_footer(
                visible_len,
                all_apps.len(),
                remaining,
                theme_cfg,
                map_msg(Message::LoadMore),
            ));
        }
        scrollable(
            container(inner)
                .width(Length::Fill)
                .padding([2, 2]),
        )
        .height(Length::Fill)
        .into()
    };

    content = content.push(
        container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(12)
            .style(engine::card_style(theme_cfg)),
    );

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
        text("Flathub").size(22).color(colors.text_primary),
        container(
            column![
                text("Flatpak is not installed")
                    .size(15)
                    .color(colors.text_primary),
                text("Install Flatpak to browse and install applications from Flathub.")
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

fn load_more_footer<'a, M: Clone + 'a>(
    shown: usize,
    total: usize,
    remaining: usize,
    theme_cfg: &'a ThemeConfig,
    on_press: M,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let label = format!("Load more ({remaining} remaining)");
    container(
        column![
            text(format!("Showing {shown} of {total} apps"))
                .size(11)
                .color(colors.text_muted),
            button(text(label).size(12).color(colors.accent_text))
                .padding([7, 16])
                .on_press(on_press)
                .style(engine::primary_button_style(theme_cfg)),
        ]
        .spacing(8)
        .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .center_x(Length::Fill)
    .padding([8, 0])
    .into()
}

fn app_grid<'a, M: Clone + 'a>(
    apps: &'a [FlathubApp],
    state: &'a FlathubState,
    installed_apps: &'a [InstalledFlatpak],
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    responsive(move |size| {
        let columns = if size.width >= 1120.0 {
            4
        } else if size.width >= 820.0 {
            3
        } else if size.width >= 540.0 {
            2
        } else {
            1
        };

        let mut grid = column![].spacing(12).width(Length::Fill);
        for chunk in apps.chunks(columns) {
            let mut grid_row = row![]
                .spacing(12)
                .width(Length::Fill)
                .align_y(Alignment::Start);
            for app in chunk {
                grid_row = grid_row.push(app_card(
                    app,
                    state,
                    installed_apps,
                    theme_cfg,
                    map_msg,
                ));
            }
            for _ in chunk.len()..columns {
                grid_row = grid_row.push(
                    Space::new()
                        .width(Length::FillPortion(1))
                        .height(Length::Fixed(0.0)),
                );
            }
            grid = grid.push(grid_row);
        }
        grid.into()
    })
    .height(Length::Shrink)
    .into()
}

fn app_card<'a, M: Clone + 'a>(
    app: &'a FlathubApp,
    state: &'a FlathubState,
    installed_apps: &'a [InstalledFlatpak],
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };
    let is_installed = installed_apps
        .iter()
        .any(|installed| installed.app_id == app.app_id);
    let busy = state.operation_running;

    let icon: Element<'a, M> = if let Some(handle) = state.icons.get(&app.app_id) {
        image(handle.clone())
            .width(48)
            .height(48)
            .content_fit(ContentFit::Contain)
            .into()
    } else {
        let initial = app
            .name
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".to_string());
        container(text(initial).size(18).color(colors.accent))
            .width(48)
            .height(48)
            .center(Length::Fill)
            .style(engine::badge_style(theme_cfg))
            .into()
    };

    let identity = row![
        icon,
        column![
            text(app.name.as_str())
                .size(13)
                .font(bold)
                .color(colors.text_primary)
                .width(Length::Fill),
            text(app.app_id.as_str())
                .font(Font::MONOSPACE)
                .size(10)
                .color(colors.text_muted)
                .width(Length::Fill),
        ]
        .spacing(2)
        .width(Length::Fill),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let summary = concise_summary(&app.summary);
    let summary_text = text(summary)
        .size(11)
        .color(colors.text_muted)
        .width(Length::Fill)
        .height(Length::Fixed(32.0))
        .wrapping(Wrapping::WordOrGlyph);

    let actions: Element<'a, M> = if is_installed {
        row![
            container(text("Installed").size(10).color(colors.text_primary))
                .padding([3, 8])
                .style(engine::badge_style(theme_cfg)),
            Space::new().width(Length::Fill),
            styled_button(
                "Reinstall",
                false,
                !busy,
                theme_cfg,
                map_msg(Message::Reinstall {
                    app_id: app.app_id.clone(),
                }),
            ),
            styled_button(
                "Uninstall",
                false,
                !busy,
                theme_cfg,
                map_msg(Message::Uninstall {
                    app_id: app.app_id.clone(),
                }),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
    } else {
        row![
            Space::new().width(Length::Fill),
            styled_button(
                "Install",
                true,
                !busy,
                theme_cfg,
                map_msg(Message::Install {
                    app_id: app.app_id.clone(),
                }),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
    };

    container(
        column![identity, summary_text, Space::new().height(2), actions]
            .spacing(8)
            .width(Length::Fill),
    )
    .width(Length::FillPortion(1))
    .padding(12)
    .style(move |_theme: &Theme| iced::widget::container::Style {
        background: Some(Background::Color(colors.surface)),
        border: Border::default()
            .rounded(6.0)
            .width(1.0)
            .color(colors.border),
        text_color: Some(colors.text_primary),
        ..Default::default()
    })
    .into()
}

fn concise_summary(summary: &str) -> String {
    let collapsed = summary.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return "No description available.".to_string();
    }
    const MAX_CHARS: usize = 128;
    if collapsed.chars().count() <= MAX_CHARS {
        return collapsed;
    }
    let mut truncated: String = collapsed.chars().take(MAX_CHARS).collect();
    truncated.push('…');
    truncated
}

fn collection_pill<'a, M: Clone + 'a>(
    state: &'a FlathubState,
    collection: FlathubCollection,
    theme_cfg: &'a ThemeConfig,
    on_press: M,
) -> Element<'a, M> {
    let active = !state.search_mode && state.collection == collection;
    let colors = ResolvedColors::from_config(theme_cfg);
    if active {
        button(text(collection.label()).size(12).color(colors.accent_text))
            .padding([6, 12])
            .on_press(on_press)
            .style(engine::primary_button_style(theme_cfg))
            .into()
    } else {
        button(text(collection.label()).size(12).color(colors.button_text))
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
        let mut btn = button(text(label).size(11).color(colors.accent_text))
            .padding([5, 10])
            .style(engine::primary_button_style(theme_cfg));
        if enabled {
            btn = btn.on_press(on_press);
        }
        btn.into()
    } else {
        let mut btn = button(text(label).size(11).color(colors.button_text))
            .padding([5, 10])
            .style(engine::secondary_button_style(theme_cfg));
        if enabled {
            btn = btn.on_press(on_press);
        }
        btn.into()
    }
}
