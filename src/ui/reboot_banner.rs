use iced::widget::{button, container, row, text, Space};
use iced::{Alignment, Background, Border, Element, Length, Theme};

use crate::services::models::RebootStatus;
use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;

/// Subtle, dismissible top notification bar shown only when `dnf5 needs-restarting --json`
/// reports `reboot_required: true`. Never forces a reboot.
pub fn view<'a, M: Clone + 'a>(
    status: &'a RebootStatus,
    dismissed: bool,
    theme_cfg: &'a ThemeConfig,
    on_dismiss: M,
) -> Option<Element<'a, M>> {
    if !status.reboot_required || dismissed {
        return None;
    }

    let colors = ResolvedColors::from_config(theme_cfg);
    let has_kernel = status.has_kernel_update();

    let count = status.packages.len();
    let preview: Vec<&str> = status.packages.iter().take(4).map(String::as_str).collect();
    let suffix = if count > 4 {
        format!(" (+{} more)", count - 4)
    } else {
        String::new()
    };
    let pkg_list = if count == 0 {
        String::new()
    } else {
        format!(
            " ({count} package{}: {}{suffix})",
            if count == 1 { "" } else { "s" },
            preview.join(", ")
        )
    };

    let headline = if has_kernel {
        "New Kernel Installed"
    } else {
        "Reboot Recommended"
    };

    let pkg_summary = if has_kernel {
        format!(
            "New Kernel Installed — You should restart your system to boot into the updated kernel.{pkg_list}"
        )
    } else if status.packages.is_empty() {
        "System libraries or kernel updated — reboot recommended when convenient.".to_string()
    } else {
        format!("Reboot recommended{pkg_list}")
    };

    let banner = container(
        row![
            text(headline).size(12).color(colors.warn),
            text(pkg_summary)
                .size(12)
                .color(colors.text_primary),
            Space::new().width(Length::Fill),
            button(text("Dismiss").size(11).color(colors.button_text))
                .padding([4, 10])
                .on_press(on_dismiss)
                .style(engine::secondary_button_style(theme_cfg)),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([8, 16])
    .style(move |_theme: &Theme| container::Style {
        background: Some(Background::Color(engine::mix(
            colors.elevated,
            colors.warn,
            0.14,
        ))),
        border: Border::default()
            .rounded(6.0)
            .width(1.0)
            .color(engine::with_alpha(colors.warn, 0.45)),
        text_color: Some(colors.text_primary),
        ..Default::default()
    });

    Some(banner.into())
}
