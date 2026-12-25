use iced::widget::{button, column, container, row, text, text_input, Space};
use iced::{Alignment, Background, Border, Element, Length, Theme};

use crate::services::models::UpdateSource;
use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;

/// The privileged operation awaiting user confirmation and sudo credentials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingAction {
    UpdateAll {
        run_dnf: bool,
        run_flatpak: bool,
        run_fwupd: bool,
    },
    UpdateSection(UpdateSource),
    DnfInstall {
        name: String,
    },
    DnfRemove {
        name: String,
    },
    DnfReinstall(String),
    DnfAutoremove,
    RepoToggle {
        id: String,
        enable: bool,
    },
    CoprEnable {
        repo: String,
    },
    CoprRemove {
        repo: String,
    },
}

/// Modal state for in-app Yes/No confirmation plus sudo password entry.
#[derive(Debug, Clone)]
pub struct PendingAuth {
    pub action: PendingAction,
    pub summary: String,
    pub password: String,
    pub error: Option<String>,
    pub includes_kernel: bool,
}

impl PendingAuth {
    pub fn new(action: PendingAction, summary: impl Into<String>) -> Self {
        Self {
            action,
            summary: summary.into(),
            password: String::new(),
            error: None,
            includes_kernel: false,
        }
    }

    pub fn with_kernel(mut self, includes_kernel: bool) -> Self {
        self.includes_kernel = includes_kernel;
        self
    }
}

/// Events emitted by the authentication modal.
#[derive(Debug, Clone)]
pub enum Message {
    PasswordChanged(String),
    Confirm,
    Cancel,
}

/// Renders the Obsidian-styled modal overlay.
pub fn view<'a, M: Clone + 'a>(
    pending: &'a PendingAuth,
    theme_cfg: &'a ThemeConfig,
    map_msg: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let can_confirm = !pending.password.is_empty();

    let mut yes_btn = button(
        text("Yes, Run")
            .size(12)
            .color(colors.accent_text),
    )
    .padding([7, 16])
    .style(engine::primary_button_style(theme_cfg));

    if can_confirm {
        yes_btn = yes_btn.on_press(map_msg(Message::Confirm));
    }

    let cancel_btn = button(
        text("No (Cancel)")
            .size(12)
            .color(colors.button_text),
    )
    .padding([7, 16])
    .on_press(map_msg(Message::Cancel))
    .style(engine::secondary_button_style(theme_cfg));

    let mut password_input = text_input("sudo password", &pending.password)
        .secure(true)
        .size(13)
        .padding([8, 10])
        .on_input(move |value| map_msg(Message::PasswordChanged(value)))
        .style(engine::hex_input_style(theme_cfg, false));

    if can_confirm {
        password_input = password_input.on_submit(map_msg(Message::Confirm));
    }

    let mut form = column![
        text("Confirm Privileged Action")
            .size(16)
            .color(colors.text_primary),
        text(&pending.summary).size(13).color(colors.text_muted),
    ]
    .spacing(10);

    if pending.includes_kernel {
        form = form.push(
            text("Includes a new Linux kernel — a restart will be recommended after updating.")
                .size(11)
                .color(colors.warn),
        );
    }
    if let Some(err) = &pending.error {
        form = form.push(text(err.as_str()).size(12).color(colors.danger));
    }

    form = form
        .push(Space::new().height(4))
        .push(
            text("Administrator password (sudo)")
                .size(11)
                .color(colors.text_muted),
        )
        .push(password_input)
        .push(
            text("Your password is only passed to sudo via stdin and is never logged.")
                .size(10)
                .color(colors.text_muted),
        )
        .push(Space::new().height(4))
        .push(
            row![Space::new().width(Length::Fill), cancel_btn, yes_btn]
                .spacing(8)
                .align_y(Alignment::Center),
        );

    let card = container(form)
    .width(Length::Fill)
    .max_width(460)
    .padding(20)
    .style(move |_theme: &Theme| container::Style {
        background: Some(Background::Color(colors.card_bg)),
        border: Border::default()
            .rounded(8.0)
            .width(1.0)
            .color(colors.border_strong),
        text_color: Some(colors.text_primary),
        ..Default::default()
    });

    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .center(Length::Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(Background::Color(iced::Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.55,
            })),
            ..Default::default()
        })
        .into()
}
