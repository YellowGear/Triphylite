use iced::widget::{button, column, container, rule, row, text, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme};

use crate::core::distro::SystemInfo;
use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;

/// Navigation destinations exposed in the left sidebar rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Flathub,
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
            Self::Flathub => "Flathub",
            Self::Updates => "Updates",
            Self::Flatpak => "Flatpak",
            Self::Dnf => "DNF Packages",
            Self::Repos => "Repos",
            Self::Downloads => "Download Manager",
            Self::Settings => "Settings",
        }
    }

    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Flathub => "◈",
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

}

/// Renders the slim left navigation rail with the grouped Installed section
/// and a System Info footer.
#[allow(clippy::too_many_arguments)]
pub fn view<'a, Message: Clone + 'a>(
    active: NavTab,
    has_dnf5: bool,
    has_flatpak: bool,
    installed_expanded: bool,
    system_info: &'a SystemInfo,
    theme_cfg: &'a ThemeConfig,
    on_select: impl Fn(NavTab) -> Message + 'a,
    on_toggle_installed: impl Fn() -> Message + 'a,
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

    let mut primary_nav = column![
        nav_button(
            NavTab::Flathub,
            active == NavTab::Flathub,
            theme_cfg,
            on_select(NavTab::Flathub),
            false,
        ),
        nav_button(
            NavTab::Updates,
            active == NavTab::Updates,
            theme_cfg,
            on_select(NavTab::Updates),
            false,
        ),
        installed_header(
            installed_expanded,
            theme_cfg,
            on_toggle_installed(),
        ),
    ]
    .spacing(4);

    if installed_expanded {
        let mut children = column![].spacing(2);
        for tab in [NavTab::Dnf, NavTab::Flatpak, NavTab::Repos] {
            if tab.is_available(has_dnf5, has_flatpak) {
                children = children.push(nav_button(
                    tab,
                    active == tab,
                    theme_cfg,
                    on_select(tab),
                    true,
                ));
            }
        }
        primary_nav = primary_nav.push(children);
    }

    primary_nav = primary_nav.push(Space::new().height(4)).push(nav_button(
        NavTab::Downloads,
        active == NavTab::Downloads,
        theme_cfg,
        on_select(NavTab::Downloads),
        false,
    ));

    let settings_btn = nav_button(
        NavTab::Settings,
        active == NavTab::Settings,
        theme_cfg,
        on_select(NavTab::Settings),
        false,
    );

    let system_footer = container(
        column![
            text("System Info")
                .size(9)
                .color(colors.text_muted),
            text(system_info.summary())
                .font(iced::Font::MONOSPACE)
                .size(11)
                .color(colors.text_primary),
        ]
        .spacing(2),
    )
    .padding([6, 14]);

    let rail_content = column![
        brand,
        rule::horizontal(1).style(engine::divider_style(theme_cfg)),
        container(primary_nav).padding([10, 8]),
        Space::new().height(Length::Fill),
        rule::horizontal(1).style(engine::divider_style(theme_cfg)),
        system_footer,
        container(settings_btn).padding([6, 8]),
        Space::new().height(6),
    ]
    .height(Length::Fill);

    row![
        container(rail_content)
            .width(188)
            .height(Length::Fill)
            .style(engine::sidebar_rail_style(theme_cfg)),
        rule::vertical(1).style(engine::divider_style(theme_cfg)),
    ]
    .height(Length::Fill)
    .into()
}

fn installed_header<'a, Message: Clone + 'a>(
    expanded: bool,
    theme_cfg: &'a ThemeConfig,
    on_press: Message,
) -> Element<'a, Message> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let caret = if expanded { "▾" } else { "▸" };
    let content = row![
        Space::new().width(8),
        text(caret)
            .size(10)
            .color(colors.text_muted)
            .width(12),
        text("Installed")
            .size(10)
            .color(colors.text_muted),
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    button(content)
        .width(Length::Fill)
        .padding([6, 8])
        .on_press(on_press)
        .style(engine::nav_pill_style(theme_cfg, false))
        .into()
}

fn nav_button<'a, Message: Clone + 'a>(
    tab: NavTab,
    is_active: bool,
    theme_cfg: &'a ThemeConfig,
    on_press: Message,
    indented: bool,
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
    let indent = if indented { 18.0 } else { 0.0 };

    let content = row![
        Space::new().width(indent),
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
