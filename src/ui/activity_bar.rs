use iced::widget::{column, container, progress_bar, row, text, Space};
use iced::{Alignment, Element, Font, Length};

use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;

/// Snapshot of the currently running background activity.
#[derive(Debug, Clone)]
pub struct ActivityStatus {
    pub label: String,
    /// Real completion fraction in `0.0..=1.0` when available (downloads).
    pub progress: Option<f32>,
}

/// Computes a smooth ping-pong indeterminate value for the activity bar.
pub fn animated_progress(tick: u64) -> f32 {
    let phase = (tick % 120) as f32 / 120.0;
    if phase < 0.5 {
        phase * 2.0
    } else {
        (1.0 - phase) * 2.0
    }
}

/// Renders the slim Amber-accented activity progress strip.
pub fn view<'a, M: Clone + 'a>(
    status: ActivityStatus,
    tick: u64,
    theme_cfg: &'a ThemeConfig,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let value = status
        .progress
        .map(|p| p.clamp(0.0, 1.0))
        .unwrap_or_else(|| animated_progress(tick));

    let mut label_row = row![
        text(status.label)
            .size(11)
            .font(Font::MONOSPACE)
            .color(colors.accent),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    if let Some(progress) = status.progress {
        label_row = label_row.push(Space::new().width(Length::Fill)).push(
            text(format!("{:.0}%", progress.clamp(0.0, 1.0) * 100.0))
                .size(11)
                .font(Font::MONOSPACE)
                .color(colors.text_muted),
        );
    }

    let bar = progress_bar(0.0..=1.0, value)
        .girth(4)
        .length(Length::Fill)
        .style(engine::progress_bar_style(theme_cfg));

    container(column![label_row, bar].spacing(6).width(Length::Fill))
        .width(Length::Fill)
        .padding(iced::Padding {
            top: 10.0,
            right: 24.0,
            bottom: 12.0,
            left: 24.0,
        })
        .style(engine::surface_style(theme_cfg))
        .into()
}
