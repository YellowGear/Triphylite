use iced::widget::{button, column, container, rule, row, text, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme};

use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;

/// Navigation destinations exposed in the left sidebar rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Updates,
    Flatpak,
    Dnf,
    Repos,
    Downloads,
    Settings,
}

impl NavTab {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Updates => "Updates",
            Self::Flatpak => "Flatpak",
            Self::Dnf => "DNF",
            Self::Repos => "Repos",
            Self::Downloads => "Downloads",
            Self::Settings => "Settings",
        }
    }

    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Updates => "↻",
            Self::Flatpak => "▣",
            Self::Dnf => "◆",
            Self::Repos => "≡",
            Self::Downloads => "↓",
            Self::Settings => "⚙",
        }
    }

    /// Returns whether this tab can be accessed with the detected CLI tools.
    pub const fn is_available(self, has_dnf5: bool, has_flatpak: bool) -> bool {
        match self {
            Self::Dnf => has_dnf5,
            Self::Repos => has_dnf5 || has_flatpak,
            _ => true,
        }
    }

    pub const fn all() -> [Self; 6] {
        [
            Self::Updates,
            Self::Flatpak,
            Self::Dnf,
            Self::Repos,
            Self::Downloads,
            Self::Settings,
        ]
    }
}

/// Renders the slim left navigation rail.
///
/// Fedora-specific tabs (`DNF`, `Repos`) are hidden automatically when `dnf5` is absent.
pub fn view<'a, Message: Clone + 'a>(
    active: NavTab,
    has_dnf5: bool,
    has_flatpak: bool,
    theme_cfg: &'a ThemeConfig,
    on_select: impl Fn(NavTab) -> Message + 'a,
) -> Element<'a, Message> {
    let colors = ResolvedColors::from_config(theme_cfg);

    let brand = container(
        row![
            container(Space::new().width(8).height(8)).style(move |_theme: &Theme| {
                container::Style {
                    background: Some(Background::Color(colors.accent)),
                    border: Border::default().rounded(2.0),
                    ..Default::default()
                }
            }),
            text("Triphylite").size(15).color(colors.text_primary),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([16, 14]);

    let mut primary_nav = column![].spacing(4);
    for tab in NavTab::all() {
        if tab == NavTab::Settings {
            continue;
        }
        if !tab.is_available(has_dnf5, has_flatpak) {
            continue;
        }
        primary_nav = primary_nav.push(nav_button(tab, tab == active, theme_cfg, on_select(tab)));
    }

    let settings_btn = nav_button(
        NavTab::Settings,
        active == NavTab::Settings,
        theme_cfg,
        on_select(NavTab::Settings),
    );

    let mode_badge = container(
        text(if has_dnf5 {
            "Fedora / dnf5"
        } else {
            "Generic Linux"
        })
        .size(11)
        .color(colors.text_muted),
    )
    .padding([4, 14]);

    let rail_content = column![
        brand,
        rule::horizontal(1).style(engine::divider_style(theme_cfg)),
        container(primary_nav).padding([10, 8]),
        Space::new().height(Length::Fill),
        mode_badge,
        container(settings_btn).padding([6, 8]),
        Space::new().height(6),
    ]
    .height(Length::Fill);

    row![
        container(rail_content)
            .width(168)
            .height(Length::Fill)
            .style(engine::sidebar_rail_style(theme_cfg)),
        rule::vertical(1).style(engine::divider_style(theme_cfg)),
    ]
    .height(Length::Fill)
    .into()
}

fn nav_button<'a, Message: Clone + 'a>(
    tab: NavTab,
    is_active: bool,
    theme_cfg: &'a ThemeConfig,
    on_press: Message,
) -> Element<'a, Message> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let indicator_color = if is_active {
        colors.accent
    } else {
        Color::TRANSPARENT
    };
    let label_color = if is_active {
        colors.text_primary
    } else {
        colors.text_muted
    };

    let content = row![
        container(Space::new().width(3).height(16)).style(move |_theme: &Theme| container::Style {
            background: Some(Background::Color(indicator_color)),
            border: Border::default().rounded(2.0),
            ..Default::default()
        }),
        text(tab.glyph()).size(13).color(label_color).width(16),
        text(tab.label()).size(13).color(label_color),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    button(content)
        .width(Length::Fill)
        .padding([8, 8])
        .on_press(on_press)
        .style(engine::nav_pill_style(theme_cfg, is_active))
        .into()
}
