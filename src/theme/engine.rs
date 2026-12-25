use iced::theme::Palette;
use iced::widget::{button, container, progress_bar, rule, slider, text_input};
use iced::{Background, Border, Color, Theme};

use crate::theme::presets::ThemeConfig;

/// Fully resolved `Color` palette derived from a `ThemeConfig`.
///
/// Being `Copy`, this struct can be moved directly into Iced style closures
/// without cloning strings or re-parsing hex values per frame.
#[derive(Debug, Clone, Copy)]
pub struct ResolvedColors {
    pub surface: Color,
    pub elevated: Color,
    pub card_bg: Color,
    pub header_bg: Color,
    pub terminal_bg: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text_primary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_text: Color,
    pub accent_soft: Color,
    pub button_bg: Color,
    pub button_hover: Color,
    pub button_text: Color,
    pub nav_hover: Color,
    pub ok: Color,
    pub warn: Color,
    pub danger: Color,
}

impl ResolvedColors {
    /// Derives the complete dark UI color set from `cfg`.
    pub fn from_config(cfg: &ThemeConfig) -> Self {
        let surface = cfg.surface_color();
        let elevated = cfg.elevated_color();
        let accent = cfg.accent_color();
        let button_bg = cfg.button_color();

        let card_bg = elevated;
        let header_bg = mix(surface, elevated, 0.72);
        let terminal_bg = darken(surface, 0.38);
        let border = lighten(elevated, 0.11);
        let border_strong = lighten(elevated, 0.18);
        let text_primary = Color::from_rgb(0.92, 0.93, 0.96);
        let text_muted = Color::from_rgb(0.58, 0.61, 0.68);
        let accent_hover = lighten(accent, 0.12);
        let accent_text = contrast_text(accent);
        let accent_soft = mix(elevated, accent, 0.18);
        let button_hover = lighten(button_bg, 0.10);
        let button_text = contrast_text(button_bg);
        let nav_hover = lighten(elevated, 0.06);

        Self {
            surface,
            elevated,
            card_bg,
            header_bg,
            terminal_bg,
            border,
            border_strong,
            text_primary,
            text_muted,
            accent,
            accent_hover,
            accent_text,
            accent_soft,
            button_bg,
            button_hover,
            button_text,
            nav_hover,
            ok: Color::from_rgb(0.35, 0.80, 0.56),
            warn: Color::from_rgb(0.93, 0.68, 0.32),
            danger: Color::from_rgb(0.92, 0.38, 0.40),
        }
    }
}

/// Builds a dynamic `iced::Theme` from `ThemeConfig` so all standard widgets
/// inherit the active surface, text, and accent palette automatically.
pub fn build_theme(cfg: &ThemeConfig) -> Theme {
    let c = ResolvedColors::from_config(cfg);
    let palette = Palette {
        background: c.surface,
        text: c.text_primary,
        primary: c.accent,
        success: c.ok,
        warning: c.warn,
        danger: c.danger,
    };

    Theme::custom(cfg.preset_name.clone(), palette)
}

/// Base surface container style (main content background).
pub fn surface_style(cfg: &ThemeConfig) -> impl Fn(&Theme) -> container::Style + Copy {
    let c = ResolvedColors::from_config(cfg);
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(c.surface)),
        text_color: Some(c.text_primary),
        ..Default::default()
    }
}

/// Left sidebar rail container style.
pub fn sidebar_rail_style(cfg: &ThemeConfig) -> impl Fn(&Theme) -> container::Style + Copy {
    let c = ResolvedColors::from_config(cfg);
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(c.elevated)),
        text_color: Some(c.text_primary),
        ..Default::default()
    }
}

/// Flat card container style with a subtle hairline border.
pub fn card_style(cfg: &ThemeConfig) -> impl Fn(&Theme) -> container::Style + Copy {
    let c = ResolvedColors::from_config(cfg);
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(c.card_bg)),
        border: Border::default().rounded(6.0).width(1.0).color(c.border),
        text_color: Some(c.text_primary),
        ..Default::default()
    }
}

/// Active / subtle accent badge container style.
pub fn badge_style(cfg: &ThemeConfig) -> impl Fn(&Theme) -> container::Style + Copy {
    let c = ResolvedColors::from_config(cfg);
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(c.accent_soft)),
        border: Border::default()
            .rounded(10.0)
            .width(1.0)
            .color(with_alpha(c.accent, 0.45)),
        text_color: Some(c.text_primary),
        ..Default::default()
    }
}

/// Subtle 1px divider rule style.
pub fn divider_style(cfg: &ThemeConfig) -> impl Fn(&Theme) -> rule::Style + Copy {
    let c = ResolvedColors::from_config(cfg);
    move |_theme: &Theme| rule::Style {
        color: c.border,
        radius: 0.0.into(),
        fill_mode: rule::FillMode::Full,
        snap: true,
    }
}

/// Sidebar navigation pill button style (active pill uses a tinted accent fill).
pub fn nav_pill_style(
    cfg: &ThemeConfig,
    is_active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + Copy {
    let c = ResolvedColors::from_config(cfg);
    let label_color = if is_active {
        c.text_primary
    } else {
        c.text_muted
    };

    move |_theme: &Theme, status| {
        let background = if is_active {
            Some(Background::Color(c.accent_soft))
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => {
                    Some(Background::Color(c.nav_hover))
                }
                _ => None,
            }
        };

        button::Style {
            background,
            text_color: label_color,
            border: Border::default().rounded(5.0),
            ..Default::default()
        }
    }
}

/// Primary accent button style.
pub fn primary_button_style(
    cfg: &ThemeConfig,
) -> impl Fn(&Theme, button::Status) -> button::Style + Copy {
    let c = ResolvedColors::from_config(cfg);
    move |_theme: &Theme, status| {
        let bg = match status {
            button::Status::Hovered => c.accent_hover,
            button::Status::Pressed => darken(c.accent, 0.08),
            button::Status::Disabled => mix(c.elevated, c.accent, 0.35),
            button::Status::Active => c.accent,
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: c.accent_text,
            border: Border::default().rounded(5.0),
            ..Default::default()
        }
    }
}

/// Secondary surface button style reading from `ThemeConfig::button_hex`.
pub fn secondary_button_style(
    cfg: &ThemeConfig,
) -> impl Fn(&Theme, button::Status) -> button::Style + Copy {
    let c = ResolvedColors::from_config(cfg);
    move |_theme: &Theme, status| {
        let (bg, border_color) = match status {
            button::Status::Hovered => (c.button_hover, c.border_strong),
            button::Status::Pressed => (darken(c.button_bg, 0.12), c.border_strong),
            button::Status::Disabled => (darken(c.button_bg, 0.25), c.border),
            button::Status::Active => (c.button_bg, c.border),
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: c.button_text,
            border: Border::default().rounded(5.0).width(1.0).color(border_color),
            ..Default::default()
        }
    }
}

/// Preset swatch card button style.
pub fn preset_card_style(
    cfg: &ThemeConfig,
    is_selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + Copy {
    let c = ResolvedColors::from_config(cfg);
    move |_theme: &Theme, status| {
        let border_color = if is_selected {
            c.accent
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            c.border_strong
        } else {
            c.border
        };

        let bg = if is_selected {
            c.accent_soft
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            c.nav_hover
        } else {
            c.surface
        };

        let border_width = if is_selected { 1.5 } else { 1.0 };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: c.text_primary,
            border: Border::default()
                .rounded(6.0)
                .width(border_width)
                .color(border_color),
            ..Default::default()
        }
    }
}

/// Editable hex `text_input` style with invalid-state border feedback.
pub fn hex_input_style(
    cfg: &ThemeConfig,
    is_invalid: bool,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + Copy {
    let c = ResolvedColors::from_config(cfg);
    move |_theme: &Theme, status| {
        let border_color = if is_invalid {
            c.danger
        } else {
            match status {
                text_input::Status::Focused { .. } => c.accent,
                text_input::Status::Hovered => c.border_strong,
                _ => c.border,
            }
        };

        text_input::Style {
            background: Background::Color(c.terminal_bg),
            border: Border::default().rounded(4.0).width(1.0).color(border_color),
            icon: c.text_muted,
            placeholder: c.text_muted,
            value: c.text_primary,
            selection: with_alpha(c.accent, 0.35),
        }
    }
}

/// Accent-tinted slim progress bar style used for download and activity bars.
pub fn progress_bar_style(cfg: &ThemeConfig) -> impl Fn(&Theme) -> progress_bar::Style + Copy {
    let c = ResolvedColors::from_config(cfg);
    move |_theme: &Theme| progress_bar::Style {
        background: Background::Color(c.terminal_bg),
        bar: Background::Color(c.accent),
        border: Border::default().rounded(3.0),
    }
}

/// RGB channel slider style tinted with the corresponding channel color.
pub fn channel_slider_style(
    cfg: &ThemeConfig,
    channel_color: Color,
) -> impl Fn(&Theme, slider::Status) -> slider::Style + Copy {
    let c = ResolvedColors::from_config(cfg);
    move |_theme: &Theme, status| {
        let handle_bg = match status {
            slider::Status::Hovered | slider::Status::Dragged => lighten(channel_color, 0.16),
            slider::Status::Active => Color::WHITE,
        };

        slider::Style {
            rail: slider::Rail {
                backgrounds: (
                    Background::Color(channel_color),
                    Background::Color(lighten(c.surface, 0.12)),
                ),
                width: 4.0,
                border: Border::default().rounded(2.0),
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle { radius: 6.5 },
                background: Background::Color(handle_bg),
                border_width: 1.5,
                border_color: channel_color,
            },
        }
    }
}

/// Mixes `a` and `b` linearly by `t` in `[0.0, 1.0]`.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

/// Lightens `color` toward white by `amount` in `[0.0, 1.0]`.
pub fn lighten(color: Color, amount: f32) -> Color {
    mix(color, Color::WHITE, amount)
}

/// Darkens `color` toward black by `amount` in `[0.0, 1.0]`.
pub fn darken(color: Color, amount: f32) -> Color {
    mix(color, Color::BLACK, amount)
}

/// Returns `color` with an overridden alpha channel.
pub fn with_alpha(color: Color, alpha: f32) -> Color {
    Color {
        a: alpha.clamp(0.0, 1.0),
        ..color
    }
}

/// Chooses a high-contrast foreground color (white or dark slate) for `bg`.
pub fn contrast_text(bg: Color) -> Color {
    let luminance = 0.2126 * bg.r + 0.7152 * bg.g + 0.0722 * bg.b;
    if luminance > 0.58 {
        Color::from_rgb(0.08, 0.08, 0.11)
    } else {
        Color::from_rgb(0.96, 0.97, 0.99)
    }
}
