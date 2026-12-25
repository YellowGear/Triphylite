use iced::Color;
use serde::{Deserialize, Serialize};

/// Default fallback accent color (Amber Mineral).
pub const DEFAULT_ACCENT_HEX: &str = "#E09A3E";
/// Default fallback button fill color.
pub const DEFAULT_BUTTON_HEX: &str = "#2F2922";
/// Default fallback base surface background color.
pub const DEFAULT_SURFACE_HEX: &str = "#161411";
/// Default fallback elevated surface color (sidebar, cards).
pub const DEFAULT_ELEVATED_HEX: &str = "#1E1B17";

/// Name of the default built-in theme preset for new installs and resets.
pub const DEFAULT_PRESET_NAME: &str = "Amber Mineral";

/// Name used when the user customizes colors away from any built-in preset.
pub const CUSTOM_PRESET_NAME: &str = "Custom";

/// Persisted dynamic theme configuration stored inside `AppConfig`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeConfig {
    /// Active preset name, or `"Custom"` when manually overridden.
    pub preset_name: String,
    /// Primary accent color (`#RRGGBB`).
    pub accent_hex: String,
    /// Secondary button fill color (`#RRGGBB`).
    pub button_hex: String,
    /// Base content background color (`#RRGGBB`).
    pub surface_hex: String,
    /// Elevated container / sidebar background color (`#RRGGBB`).
    pub elevated_hex: String,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        PRESETS
            .iter()
            .find(|preset| preset.name == DEFAULT_PRESET_NAME)
            .unwrap_or(&PRESETS[0])
            .to_theme_config()
    }
}

impl ThemeConfig {
    /// Parses `accent_hex` with safe fallback to the Triphylite default accent.
    pub fn accent_color(&self) -> Color {
        parse_hex_color(&self.accent_hex, fallback_color(DEFAULT_ACCENT_HEX))
    }

    /// Parses `button_hex` with safe fallback to the Triphylite default button color.
    pub fn button_color(&self) -> Color {
        parse_hex_color(&self.button_hex, fallback_color(DEFAULT_BUTTON_HEX))
    }

    /// Parses `surface_hex` with safe fallback to the Triphylite default surface color.
    pub fn surface_color(&self) -> Color {
        parse_hex_color(&self.surface_hex, fallback_color(DEFAULT_SURFACE_HEX))
    }

    /// Parses `elevated_hex` with safe fallback to the Triphylite default elevated color.
    pub fn elevated_color(&self) -> Color {
        parse_hex_color(&self.elevated_hex, fallback_color(DEFAULT_ELEVATED_HEX))
    }

    /// Returns the `[r, g, b]` byte triple for `accent_hex` (safe fallback).
    pub fn accent_rgb(&self) -> [u8; 3] {
        parse_hex_rgb(&self.accent_hex).unwrap_or([0xE0, 0x9A, 0x3E])
    }

    /// Returns the `[r, g, b]` byte triple for `button_hex` (safe fallback).
    pub fn button_rgb(&self) -> [u8; 3] {
        parse_hex_rgb(&self.button_hex).unwrap_or([0x2F, 0x29, 0x22])
    }

    /// Updates the accent color from RGB bytes and marks the preset as matching or custom.
    pub fn set_accent_rgb(&mut self, r: u8, g: u8, b: u8) {
        self.accent_hex = format_hex_rgb(r, g, b);
        self.sync_preset_name();
    }

    /// Updates the button color from RGB bytes and marks the preset as matching or custom.
    pub fn set_button_rgb(&mut self, r: u8, g: u8, b: u8) {
        self.button_hex = format_hex_rgb(r, g, b);
        self.sync_preset_name();
    }

    /// Updates the preset name if the current hex values match a built-in preset, else `"Custom"`.
    pub fn sync_preset_name(&mut self) {
        let accent = normalize_hex(&self.accent_hex);
        let button = normalize_hex(&self.button_hex);
        let surface = normalize_hex(&self.surface_hex);
        let elevated = normalize_hex(&self.elevated_hex);

        for preset in PRESETS {
            if accent.as_deref() == Some(preset.accent_hex)
                && button.as_deref() == Some(preset.button_hex)
                && surface.as_deref() == Some(preset.surface_hex)
                && elevated.as_deref() == Some(preset.elevated_hex)
            {
                self.preset_name = preset.name.to_string();
                return;
            }
        }
        self.preset_name = CUSTOM_PRESET_NAME.to_string();
    }
}

/// Curated dark theme preset definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePreset {
    pub name: &'static str,
    pub accent_hex: &'static str,
    pub button_hex: &'static str,
    pub surface_hex: &'static str,
    pub elevated_hex: &'static str,
}

impl ThemePreset {
    /// Materializes this preset into a mutable `ThemeConfig`.
    pub fn to_theme_config(self) -> ThemeConfig {
        ThemeConfig {
            preset_name: self.name.to_string(),
            accent_hex: self.accent_hex.to_string(),
            button_hex: self.button_hex.to_string(),
            surface_hex: self.surface_hex.to_string(),
            elevated_hex: self.elevated_hex.to_string(),
        }
    }
}

/// Built-in curated dark presets.
pub const PRESETS: &[ThemePreset] = &[
    ThemePreset {
        name: "Triphylite Obsidian",
        accent_hex: "#7C6AF7",
        button_hex: "#2A2A35",
        surface_hex: "#141417",
        elevated_hex: "#1B1B1F",
    },
    ThemePreset {
        name: "Fedora Blue",
        accent_hex: "#3C8EE6",
        button_hex: "#232A36",
        surface_hex: "#12151A",
        elevated_hex: "#191D24",
    },
    ThemePreset {
        name: "Emerald Slate",
        accent_hex: "#2FBF84",
        button_hex: "#222E2A",
        surface_hex: "#111614",
        elevated_hex: "#171E1C",
    },
    ThemePreset {
        name: "Amber Mineral",
        accent_hex: "#E09A3E",
        button_hex: "#2F2922",
        surface_hex: "#161411",
        elevated_hex: "#1E1B17",
    },
    ThemePreset {
        name: "Nordic Charcoal",
        accent_hex: "#6FA8DC",
        button_hex: "#2B313B",
        surface_hex: "#1A1D23",
        elevated_hex: "#21252D",
    },
];

/// Parses a `#RRGGBB` (or `RRGGBB`) hex string into `[r, g, b]` bytes.
///
/// Returns `None` if the input does not represent exactly six ASCII hex digits.
pub fn parse_hex_rgb(input: &str) -> Option<[u8; 3]> {
    let trimmed = input.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }

    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

/// Formats `[r, g, b]` bytes as an uppercase `#RRGGBB` string.
pub fn format_hex_rgb(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Validates and normalizes a hex string to uppercase `#RRGGBB`.
pub fn normalize_hex(input: &str) -> Option<String> {
    let [r, g, b] = parse_hex_rgb(input)?;
    Some(format_hex_rgb(r, g, b))
}

/// Converts `[r, g, b]` bytes to an opaque `iced::Color`.
pub fn rgb_to_color(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

/// Parses a hex color string into `iced::Color`, returning `fallback` on invalid input.
pub fn parse_hex_color(input: &str, fallback: Color) -> Color {
    match parse_hex_rgb(input) {
        Some([r, g, b]) => rgb_to_color(r, g, b),
        None => fallback,
    }
}

fn fallback_color(hex: &'static str) -> Color {
    match parse_hex_rgb(hex) {
        Some([r, g, b]) => Color::from_rgb8(r, g, b),
        None => Color::from_rgb(0.88, 0.60, 0.24),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        let formatted = format_hex_rgb(0x7C, 0x6A, 0xF7);
        assert_eq!(formatted, "#7C6AF7");
        assert_eq!(parse_hex_rgb(&formatted), Some([0x7C, 0x6A, 0xF7]));
        assert_eq!(parse_hex_rgb("7c6af7"), Some([0x7C, 0x6A, 0xF7]));
        assert_eq!(normalize_hex("  #a1b2c3 "), Some("#A1B2C3".to_string()));
    }

    #[test]
    fn hex_invalid_falls_back() {
        let fallback = Color::from_rgb8(1, 2, 3);
        assert_eq!(parse_hex_rgb("#123"), None);
        assert_eq!(parse_hex_rgb("#ZZZZZZ"), None);
        assert_eq!(parse_hex_rgb(""), None);
        assert_eq!(parse_hex_color("not-a-color", fallback), fallback);
    }

    #[test]
    fn default_theme_is_amber_mineral() {
        let cfg = ThemeConfig::default();
        assert_eq!(cfg.preset_name, "Amber Mineral");
        assert_eq!(cfg.accent_hex, "#E09A3E");
        assert_eq!(cfg.button_hex, "#2F2922");
        assert_eq!(cfg.surface_hex, "#161411");
        assert_eq!(cfg.elevated_hex, "#1E1B17");
    }

    #[test]
    fn preset_name_syncs_on_edit() {
        let mut cfg = ThemeConfig::default();
        assert_eq!(cfg.preset_name, "Amber Mineral");
        cfg.set_accent_rgb(0x3C, 0x8E, 0xE6);
        assert_eq!(cfg.preset_name, CUSTOM_PRESET_NAME);

        let fedora = PRESETS[1].to_theme_config();
        assert_eq!(fedora.preset_name, "Fedora Blue");
    }

    #[test]
    fn all_presets_have_valid_hex() {
        for preset in PRESETS {
            assert!(parse_hex_rgb(preset.accent_hex).is_some());
            assert!(parse_hex_rgb(preset.button_hex).is_some());
            assert!(parse_hex_rgb(preset.surface_hex).is_some());
            assert!(parse_hex_rgb(preset.elevated_hex).is_some());
        }
    }
}
