use iced::widget::{button, column, container, row, text, Space, Stack};
use iced::{Alignment, Element, Font, Length, Subscription, Task, Theme};

use crate::core::config::AppConfig;
use crate::core::distro::ToolAvailability;
use crate::core::paths::AppPaths;
use crate::core::runner::{self, CommandSpec, LogStream, RunnerEvent};
use crate::services::flatpak::{self, FlatpakEvent};
use crate::services::models::{FlatpakFilter, UpdateSource};
use crate::services::updates::{self, UpdateEvent};
use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;
use crate::ui::auth_modal::{self, PendingAction, PendingAuth};
use crate::ui::flatpak_view::{self, FlatpakState};
use crate::ui::log_drawer::{self, LogEntry};
use crate::ui::reboot_banner;
use crate::ui::settings_view::{self, SettingsState};
use crate::ui::sidebar::{self, NavTab};
use crate::ui::updates_view::{self, UpdatesState};

/// Top-level application state for Triphylite.
pub struct App {
    active_tab: NavTab,
    paths: Option<AppPaths>,
    config: AppConfig,
    tools: ToolAvailability,
    logs: Vec<LogEntry>,
    log_expanded: bool,
    logs_copied: bool,
    running_tasks: usize,
    settings_state: SettingsState,
    updates_state: UpdatesState,
    flatpak_state: FlatpakState,
    pending_auth: Option<PendingAuth>,
    last_auth_request: Option<(PendingAction, String)>,
    active_update_streams: usize,
}

/// Top-level UI and async events.
#[derive(Debug, Clone)]
pub enum Message {
    SelectTab(NavTab),
    ToggleLogDrawer,
    ToggleLogExpand,
    CopyLogs,
    ClearLogs,
    DisableLogs,
    RunCommand(CommandSpec),
    Runner(RunnerEvent),
    Settings(settings_view::Message),
    Updates(updates_view::Message),
    UpdateOrchestrator(UpdateEvent),
    Flatpak(flatpak_view::Message),
    FlatpakEvent(FlatpakEvent),
    Auth(auth_modal::Message),
    DismissRebootBanner,
}

impl App {
    /// Initializes XDG paths, loads config, detects installed CLI tools, and logs startup state.
    pub fn boot() -> (Self, Task<Message>) {
        let mut logs = Vec::new();
        let mut push_log = |stream: LogStream, text: String| {
            logs.push(LogEntry { stream, text });
        };

        let paths = match AppPaths::discover() {
            Ok(p) => {
                if let Err(err) = p.ensure_dirs() {
                    push_log(
                        LogStream::Stderr,
                        format!("Failed to create XDG directories: {err}"),
                    );
                } else {
                    push_log(
                        LogStream::System,
                        format!("Config: {}", p.config_file.display()),
                    );
                    push_log(LogStream::System, format!("Data:   {}", p.data_dir.display()));
                }
                Some(p)
            }
            Err(err) => {
                push_log(
                    LogStream::Error,
                    format!("Could not resolve XDG paths: {err}"),
                );
                None
            }
        };

        let config = if let Some(ref p) = paths {
            let (cfg, warning) = AppConfig::load(&p.config_file);
            if let Some(msg) = warning {
                push_log(LogStream::Stderr, msg);
            }
            if !p.config_file.exists() {
                if let Err(err) = cfg.save(&p.config_file) {
                    push_log(
                        LogStream::Stderr,
                        format!("Could not write initial config: {err}"),
                    );
                } else {
                    push_log(
                        LogStream::System,
                        format!("Initialized default config at {}", p.config_file.display()),
                    );
                }
            }
            cfg
        } else {
            AppConfig::default()
        };

        let tools = ToolAvailability::detect();
        let mode = if tools.has_dnf5() {
            "Fedora/dnf5 detected — all tabs enabled"
        } else {
            "dnf5 not found — Fedora-specific tabs (DNF, Repos) hidden"
        };
        push_log(LogStream::System, mode.to_string());

        for (name, path) in tools.summary() {
            match path {
                Some(p) => push_log(LogStream::System, format!("Found {name} at {}", p.display())),
                None => push_log(LogStream::Stderr, format!("Missing optional tool: {name}")),
            }
        }

        let settings_state = SettingsState::from_theme(&config.theme);
        if !config.logs_enabled {
            logs.clear();
        }

        let app = Self {
            active_tab: NavTab::Updates,
            paths,
            config,
            tools,
            logs,
            log_expanded: false,
            logs_copied: false,
            running_tasks: 0,
            settings_state,
            updates_state: UpdatesState::default(),
            flatpak_state: FlatpakState::default(),
            pending_auth: None,
            last_auth_request: None,
            active_update_streams: 0,
        };

        (app, Task::none())
    }

    pub fn title(&self) -> String {
        format!("Triphylite — {}", self.active_tab.label())
    }

    pub fn theme(&self) -> Theme {
        engine::build_theme(&self.config.theme)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::SelectTab(tab) => {
                if tab.is_fedora_only() && !self.tools.has_dnf5() {
                    return Task::none();
                }
                self.active_tab = tab;
                if tab == NavTab::Flatpak
                    && self.tools.flatpak.is_some()
                    && !self.flatpak_state.apps_loaded
                    && !self.flatpak_state.loading_installed
                {
                    return self.load_flatpak_installed(FlatpakFilter::Apps);
                }
                Task::none()
            }
            Message::ToggleLogDrawer => {
                self.config.log_drawer_open = !self.config.log_drawer_open;
                self.persist_config();
                Task::none()
            }
            Message::ToggleLogExpand => {
                self.log_expanded = !self.log_expanded;
                Task::none()
            }
            Message::CopyLogs => {
                let text = self
                    .logs
                    .iter()
                    .map(|entry| format!("[{}] {}", entry.stream.tag(), entry.text))
                    .collect::<Vec<_>>()
                    .join("\n");
                self.logs_copied = true;
                iced::clipboard::write(text)
            }
            Message::ClearLogs => {
                self.logs.clear();
                self.logs_copied = false;
                Task::none()
            }
            Message::DisableLogs => {
                self.config.logs_enabled = false;
                self.logs.clear();
                self.logs_copied = false;
                self.persist_config();
                Task::none()
            }
            Message::Settings(settings_msg) => {
                let should_persist = settings_view::update(
                    &mut self.config.theme,
                    &mut self.settings_state,
                    &mut self.config.logs_enabled,
                    settings_msg,
                );
                if !self.config.logs_enabled {
                    self.logs.clear();
                    self.logs_copied = false;
                }
                if should_persist {
                    self.persist_config();
                }
                Task::none()
            }
            Message::RunCommand(spec) => {
                self.running_tasks += 1;
                if self.config.logs_enabled && !self.config.log_drawer_open {
                    self.config.log_drawer_open = true;
                    self.persist_config();
                }
                let logs_enabled = self.config.logs_enabled;
                Task::run(
                    runner::stream_command(spec, logs_enabled),
                    Message::Runner,
                )
            }
            Message::Runner(event) => {
                let logs_enabled = self.config.logs_enabled;
                match event {
                    RunnerEvent::Started { command } => {
                        self.push_log(LogStream::Command, format!("$ {command}"));
                    }
                    RunnerEvent::LogBatch(entries) => {
                        self.push_log_batch(entries);
                    }
                    RunnerEvent::Finished { command, code } => {
                        self.running_tasks = self.running_tasks.saturating_sub(1);
                        let code_str = code
                            .map(|c| c.to_string())
                            .unwrap_or_else(|| "signal".to_string());
                        if code == Some(0) {
                            self.push_log(
                                LogStream::Success,
                                format!("Finished `{command}` (exit {code_str})"),
                            );
                        } else {
                            self.push_log(
                                LogStream::Error,
                                format!("Exited `{command}` (exit {code_str})"),
                            );
                        }
                    }
                    RunnerEvent::Failed { command, error } => {
                        self.running_tasks = self.running_tasks.saturating_sub(1);
                        self.push_log(
                            LogStream::Error,
                            format!("Failed to run `{command}`: {error}"),
                        );
                    }
                }
                if logs_enabled {
                    log_scroll_task()
                } else {
                    Task::none()
                }
            }
            Message::Updates(updates_msg) => {
                if self.updates_state.is_busy || self.pending_auth.is_some() {
                    return Task::none();
                }

                match updates_msg {
                    updates_view::Message::CheckAll => {
                        self.updates_state.dnf_checked = false;
                        self.updates_state.flatpak_checked = false;
                        self.updates_state.fwupd_checked = false;
                        self.updates_state.has_checked = false;
                        self.updates_state.error_message = None;
                        self.begin_update_operation(4);

                        let tools = self.tools.clone();
                        let logs_enabled = self.config.logs_enabled;
                        Task::batch(vec![
                            Task::run(
                                updates::check_dnf(tools.clone(), logs_enabled),
                                Message::UpdateOrchestrator,
                            ),
                            Task::run(
                                updates::check_reboot(tools.clone(), logs_enabled),
                                Message::UpdateOrchestrator,
                            ),
                            Task::run(
                                updates::check_flatpak(tools.clone(), logs_enabled),
                                Message::UpdateOrchestrator,
                            ),
                            Task::run(
                                updates::check_fwupd(tools, logs_enabled),
                                Message::UpdateOrchestrator,
                            ),
                        ])
                    }
                    updates_view::Message::UpdateAll => {
                        let run_dnf = !self.updates_state.dnf_updates.is_empty()
                            && self.tools.has_dnf5();
                        let run_flatpak = !self.updates_state.flatpak_updates.is_empty()
                            && self.tools.flatpak.is_some();
                        let run_fwupd = !self.updates_state.fwupd_updates.is_empty()
                            && self.tools.fwupdmgr.is_some();

                        if !run_dnf && !run_flatpak && !run_fwupd {
                            return Task::none();
                        }

                        if run_dnf || run_fwupd {
                            let summary = update_all_summary(
                                &self.updates_state,
                                run_dnf,
                                run_flatpak,
                                run_fwupd,
                            );
                            let action = PendingAction::UpdateAll {
                                run_dnf,
                                run_flatpak,
                                run_fwupd,
                            };
                            let includes_kernel = run_dnf && self.dnf_includes_kernel();
                            self.last_auth_request = Some((action, summary.clone()));
                            self.pending_auth = Some(
                                PendingAuth::new(action, summary)
                                    .with_kernel(includes_kernel),
                            );
                            return Task::none();
                        }

                        // Flatpak-only: unprivileged, run directly.
                        self.begin_update_operation(1);
                        let logs_enabled = self.config.logs_enabled;
                        Task::run(
                            updates::update_all(
                                self.tools.clone(),
                                false,
                                true,
                                false,
                                None,
                                logs_enabled,
                            ),
                            Message::UpdateOrchestrator,
                        )
                    }
                    updates_view::Message::UpdateSection(source) => match source {
                        UpdateSource::Flatpak => {
                            self.begin_update_operation(1);
                            let logs_enabled = self.config.logs_enabled;
                            Task::run(
                                updates::update_section(
                                    UpdateSource::Flatpak,
                                    self.tools.clone(),
                                    None,
                                    logs_enabled,
                                ),
                                Message::UpdateOrchestrator,
                            )
                        }
                        UpdateSource::Dnf => {
                            let count = self.updates_state.dnf_updates.len();
                            let summary = format!(
                                "Upgrade {count} DNF package{}?",
                                if count == 1 { "" } else { "s" }
                            );
                            let action = PendingAction::UpdateSection(UpdateSource::Dnf);
                            let includes_kernel = self.dnf_includes_kernel();
                            self.last_auth_request = Some((action, summary.clone()));
                            self.pending_auth = Some(
                                PendingAuth::new(action, summary).with_kernel(includes_kernel),
                            );
                            Task::none()
                        }
                        UpdateSource::Firmware => {
                            let count = self.updates_state.fwupd_updates.len();
                            let summary = format!(
                                "Update {count} firmware device{}?",
                                if count == 1 { "" } else { "s" }
                            );
                            let action = PendingAction::UpdateSection(UpdateSource::Firmware);
                            self.last_auth_request = Some((action, summary.clone()));
                            self.pending_auth = Some(PendingAuth::new(action, summary));
                            Task::none()
                        }
                    },
                }
            }
            Message::Auth(auth_msg) => match auth_msg {
                auth_modal::Message::PasswordChanged(value) => {
                    if let Some(pending) = self.pending_auth.as_mut() {
                        pending.password = value;
                        pending.error = None;
                    }
                    Task::none()
                }
                auth_modal::Message::Cancel => {
                    if let Some(mut pending) = self.pending_auth.take() {
                        pending.password.clear();
                    }
                    self.last_auth_request = None;
                    Task::none()
                }
                auth_modal::Message::Confirm => {
                    if self.updates_state.is_busy {
                        return Task::none();
                    }
                    let Some(pending_ref) = self.pending_auth.as_ref() else {
                        return Task::none();
                    };
                    if pending_ref.password.is_empty() {
                        return Task::none();
                    }
                    let action = pending_ref.action;
                    let Some(mut pending) = self.pending_auth.take() else {
                        return Task::none();
                    };
                    let password = std::mem::take(&mut pending.password);
                    self.updates_state.error_message = None;

                    self.begin_update_operation(1);
                    let logs_enabled = self.config.logs_enabled;
                    match action {
                        PendingAction::UpdateAll {
                            run_dnf,
                            run_flatpak,
                            run_fwupd,
                        } => Task::run(
                            updates::update_all(
                                self.tools.clone(),
                                run_dnf,
                                run_flatpak,
                                run_fwupd,
                                Some(password),
                                logs_enabled,
                            ),
                            Message::UpdateOrchestrator,
                        ),
                        PendingAction::UpdateSection(source) => Task::run(
                            updates::update_section(
                                source,
                                self.tools.clone(),
                                Some(password),
                                logs_enabled,
                            ),
                            Message::UpdateOrchestrator,
                        ),
                    }
                }
            },
            Message::UpdateOrchestrator(event) => {
                let mut should_scroll = false;
                match event {
                    UpdateEvent::Log { stream, text } => {
                        if self.config.logs_enabled {
                            self.push_log(stream, text);
                            should_scroll = true;
                        }
                    }
                    UpdateEvent::LogBatch(entries) => {
                        if self.config.logs_enabled {
                            self.push_log_batch(entries);
                            should_scroll = true;
                        }
                    }
                    UpdateEvent::DnfChecked(Ok(list)) => {
                        self.updates_state.dnf_updates = list;
                        self.updates_state.dnf_checked = true;
                    }
                    UpdateEvent::DnfChecked(Err(err)) => {
                        self.updates_state.dnf_checked = true;
                        self.push_log(LogStream::Error, format!("DNF5 check failed: {err}"));
                    }
                    UpdateEvent::FlatpakChecked(Ok(list)) => {
                        self.updates_state.flatpak_updates = list;
                        self.updates_state.flatpak_checked = true;
                    }
                    UpdateEvent::FlatpakChecked(Err(err)) => {
                        self.updates_state.flatpak_checked = true;
                        self.push_log(LogStream::Error, format!("Flatpak check failed: {err}"));
                    }
                    UpdateEvent::FwupdChecked(Ok(list)) => {
                        self.updates_state.fwupd_updates = list;
                        self.updates_state.fwupd_checked = true;
                    }
                    UpdateEvent::FwupdChecked(Err(err)) => {
                        self.updates_state.fwupd_checked = true;
                        self.push_log(LogStream::Error, format!("Firmware check failed: {err}"));
                    }
                    UpdateEvent::RebootChecked(Ok(status)) => {
                        if status.reboot_required {
                            self.updates_state.reboot_dismissed = false;
                        }
                        self.updates_state.reboot_status = status;
                    }
                    UpdateEvent::RebootChecked(Err(err)) => {
                        self.push_log(
                            LogStream::Stderr,
                            format!("Reboot check skipped/failed: {err}"),
                        );
                    }
                    UpdateEvent::SectionUpdated { source, success } => {
                        if success {
                            match source {
                                UpdateSource::Dnf => self.updates_state.dnf_updates.clear(),
                                UpdateSource::Flatpak => self.updates_state.flatpak_updates.clear(),
                                UpdateSource::Firmware => self.updates_state.fwupd_updates.clear(),
                            }
                            self.last_auth_request = None;
                        }
                    }
                    UpdateEvent::AuthFailed { message } => {
                        self.push_log(LogStream::Error, message.clone());
                        self.updates_state.error_message = Some(message.clone());
                        if let Some((action, summary)) = self.last_auth_request.clone() {
                            let includes_kernel = matches!(
                                action,
                                PendingAction::UpdateSection(UpdateSource::Dnf)
                                    | PendingAction::UpdateAll { run_dnf: true, .. }
                            ) && self.dnf_includes_kernel();
                            let mut pending = PendingAuth::new(action, summary)
                                .with_kernel(includes_kernel);
                            pending.error = Some(message);
                            self.pending_auth = Some(pending);
                        }
                    }
                    UpdateEvent::TaskFinished => {
                        self.active_update_streams =
                            self.active_update_streams.saturating_sub(1);
                        if self.active_update_streams == 0 {
                            self.updates_state.is_busy = false;
                            self.updates_state.has_checked = true;
                            self.running_tasks = self.running_tasks.saturating_sub(1);
                        }
                    }
                }
                if should_scroll {
                    log_scroll_task()
                } else {
                    Task::none()
                }
            }
            Message::Flatpak(flatpak_msg) => self.handle_flatpak_message(flatpak_msg),
            Message::FlatpakEvent(event) => self.handle_flatpak_event(event),
            Message::DismissRebootBanner => {
                self.updates_state.reboot_dismissed = true;
                Task::none()
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let nav_rail = sidebar::view(
            self.active_tab,
            self.tools.has_dnf5(),
            &self.config.theme,
            Message::SelectTab,
        );

        let main_pane = self.view_active_tab();

        let banner = reboot_banner::view(
            &self.updates_state.reboot_status,
            self.updates_state.reboot_dismissed,
            &self.config.theme,
            Message::DismissRebootBanner,
        );

        let main_content: Element<'_, Message> = if let Some(b) = banner {
            column![
                container(b).padding(iced::Padding {
                    top: 16.0,
                    right: 24.0,
                    bottom: 0.0,
                    left: 24.0,
                }),
                main_pane,
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            main_pane
        };

        let right_column: Element<'_, Message> = if self.config.logs_enabled {
            let drawer = log_drawer::view(
                &self.logs,
                self.config.log_drawer_open,
                self.log_expanded,
                self.logs_copied,
                self.running_tasks > 0,
                &self.config.theme,
                Message::ToggleLogDrawer,
                Message::ToggleLogExpand,
                Message::CopyLogs,
                Message::ClearLogs,
                Message::DisableLogs,
            );
            column![main_content, drawer]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            main_content
        };

        let base: Element<'_, Message> = row![nav_rail, right_column]
            .width(Length::Fill)
            .height(Length::Fill)
            .into();

        if let Some(pending) = &self.pending_auth {
            let overlay = auth_modal::view(pending, &self.config.theme, Message::Auth);
            Stack::with_children([base, overlay])
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            base
        }
    }

    fn view_active_tab(&self) -> Element<'_, Message> {
        if self.active_tab == NavTab::Settings {
            return settings_view::view(
                &self.config.theme,
                &self.settings_state,
                self.config.logs_enabled,
                &self.tools,
                Message::Settings,
            );
        }

        if self.active_tab == NavTab::Updates {
            return updates_view::view(
                &self.updates_state,
                &self.tools,
                &self.config.theme,
                Message::Updates,
            );
        }

        if self.active_tab == NavTab::Flatpak {
            return flatpak_view::view(
                &self.flatpak_state,
                &self.tools,
                &self.config.theme,
                Message::Flatpak,
            );
        }

        let colors = ResolvedColors::from_config(&self.config.theme);

        let (subtitle, phase_note) = match self.active_tab {
            NavTab::Updates => (
                "System, Flatpak, and Firmware updates",
                "Scheduled for Phase 3 (batched pkexec orchestration & reboot banner).",
            ),
            NavTab::Flatpak => unreachable!("Flatpak view handled above"),
            NavTab::Dnf => (
                "Fedora DNF5 package library",
                "Scheduled for Phase 5 (repoquery, search, install, remove).",
            ),
            NavTab::Repos => (
                "Repositories and Copr management",
                "Scheduled for Phase 5 (repolist, copr, .repo URL importer).",
            ),
            NavTab::Downloads => (
                "Multi-connection downloads & video grabber",
                "Scheduled for Phase 6 (aria2c, yt-dlp/ffmpeg, persistent queue).",
            ),
            NavTab::Settings => unreachable!("Settings view handled above"),
        };

        let header = column![
            text(self.active_tab.label())
                .size(22)
                .color(colors.text_primary),
            text(subtitle).size(13).color(colors.text_muted),
        ]
        .spacing(4);

        let placeholder_card = container(
            column![
                text("Shell Active").size(14).color(colors.text_primary),
                text(phase_note).size(12).color(colors.text_muted),
                Space::new().height(6),
                row![
                    action_button(
                        "Probe uname -a",
                        &self.config.theme,
                        Message::RunCommand(CommandSpec::new("uname", ["-a"])),
                    ),
                    secondary_button(
                        "Test Tool Versions",
                        &self.config.theme,
                        Message::RunCommand(CommandSpec::new(
                            "sh",
                            ["-c", "for t in dnf5 flatpak fwupdmgr aria2c yt-dlp; do command -v $t >/dev/null && printf '%s: ' $t && ($t --version 2>&1 | head -n1); done"],
                        )),
                    ),
                ]
                .spacing(8),
            ]
            .spacing(6),
        )
        .width(Length::Fill)
        .padding(16)
        .style(engine::card_style(&self.config.theme));

        let mut tool_rows =
            column![text("Detected CLI Backends").size(13).color(colors.text_primary)].spacing(6);
        for (name, path) in self.tools.summary() {
            let (status_label, status_color) = match path {
                Some(p) => (p.display().to_string(), colors.ok),
                None => ("not found on PATH".to_string(), colors.warn),
            };
            tool_rows = tool_rows.push(
                row![
                    text(name)
                        .font(Font::MONOSPACE)
                        .size(12)
                        .color(colors.text_primary)
                        .width(100),
                    text(status_label)
                        .font(Font::MONOSPACE)
                        .size(12)
                        .color(status_color),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            );
        }

        let tools_card = container(tool_rows)
            .width(Length::Fill)
            .padding(16)
            .style(engine::card_style(&self.config.theme));

        let content = column![header, placeholder_card, tools_card]
            .spacing(16)
            .max_width(820);

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(24)
            .style(engine::surface_style(&self.config.theme))
            .into()
    }

    fn dnf_includes_kernel(&self) -> bool {
        self.updates_state
            .dnf_updates
            .iter()
            .any(|update| update.name.starts_with("kernel"))
    }

    fn begin_update_operation(&mut self, stream_count: usize) {
        self.updates_state.is_busy = true;
        self.active_update_streams = stream_count;
        self.running_tasks += 1;
        if self.config.logs_enabled && !self.config.log_drawer_open {
            self.config.log_drawer_open = true;
            self.persist_config();
        }
    }

    fn push_log(&mut self, stream: LogStream, text: String) {
        if !self.config.logs_enabled {
            return;
        }
        self.logs_copied = false;
        self.logs.push(LogEntry { stream, text });
        self.trim_logs();
    }

    fn push_log_batch(&mut self, entries: Vec<LogEntry>) {
        if !self.config.logs_enabled || entries.is_empty() {
            return;
        }
        self.logs_copied = false;
        self.logs.extend(entries);
        self.trim_logs();
    }

    fn trim_logs(&mut self) {
        let max = self.config.max_log_lines.max(50);
        if self.logs.len() > max {
            let overflow = self.logs.len() - max;
            self.logs.drain(0..overflow);
        }
    }

    fn load_flatpak_installed(&mut self, filter: FlatpakFilter) -> Task<Message> {
        if self.flatpak_state.loading_installed {
            return Task::none();
        }
        self.flatpak_state.loading_installed = true;
        self.flatpak_state.error_message = None;
        let logs_enabled = self.config.logs_enabled;
        Task::run(
            flatpak::stream_installed(filter, logs_enabled),
            Message::FlatpakEvent,
        )
    }

    fn handle_flatpak_message(&mut self, message: flatpak_view::Message) -> Task<Message> {
        match message {
            flatpak_view::Message::SelectFilter(filter) => {
                self.flatpak_state.filter = filter;
                self.flatpak_state.search_mode = false;
                self.flatpak_state.error_message = None;
                if self.tools.flatpak.is_some() && !self.flatpak_state.is_loaded(filter) {
                    self.load_flatpak_installed(filter)
                } else {
                    Task::none()
                }
            }
            flatpak_view::Message::Refresh => {
                if self.flatpak_state.is_busy() || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                self.load_flatpak_installed(self.flatpak_state.filter)
            }
            flatpak_view::Message::CleanUnused => {
                if self.flatpak_state.is_busy() || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                self.flatpak_state.operation_running = true;
                self.flatpak_state.error_message = None;
                let logs_enabled = self.config.logs_enabled;
                Task::run(
                    flatpak::stream_uninstall_unused(
                        self.flatpak_state.filter,
                        logs_enabled,
                    ),
                    Message::FlatpakEvent,
                )
            }
            flatpak_view::Message::SearchQueryChanged(query) => {
                self.flatpak_state.search_query = query;
                Task::none()
            }
            flatpak_view::Message::SubmitSearch => {
                if self.flatpak_state.is_busy() || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                let query = self.flatpak_state.search_query.trim().to_string();
                if query.is_empty() {
                    return Task::none();
                }
                self.flatpak_state.search_mode = true;
                self.flatpak_state.searching = true;
                self.flatpak_state.search_performed = false;
                self.flatpak_state.search_results.clear();
                self.flatpak_state.error_message = None;
                let logs_enabled = self.config.logs_enabled;
                Task::run(
                    flatpak::stream_search(query, logs_enabled),
                    Message::FlatpakEvent,
                )
            }
            flatpak_view::Message::ClearSearch => {
                self.flatpak_state.search_mode = false;
                self.flatpak_state.searching = false;
                self.flatpak_state.search_performed = false;
                self.flatpak_state.search_results.clear();
                self.flatpak_state.search_query.clear();
                self.flatpak_state.error_message = None;
                Task::none()
            }
            flatpak_view::Message::Install { app_id, remotes } => {
                if self.flatpak_state.is_busy() || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                self.flatpak_state.operation_running = true;
                self.flatpak_state.error_message = None;
                let logs_enabled = self.config.logs_enabled;
                Task::run(
                    flatpak::stream_install(
                        app_id,
                        remotes,
                        self.flatpak_state.filter,
                        logs_enabled,
                    ),
                    Message::FlatpakEvent,
                )
            }
            flatpak_view::Message::Uninstall { app_id } => {
                if self.flatpak_state.is_busy() || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                self.flatpak_state.operation_running = true;
                self.flatpak_state.error_message = None;
                let logs_enabled = self.config.logs_enabled;
                Task::run(
                    flatpak::stream_uninstall(
                        app_id,
                        self.flatpak_state.filter,
                        logs_enabled,
                    ),
                    Message::FlatpakEvent,
                )
            }
        }
    }

    fn handle_flatpak_event(&mut self, event: FlatpakEvent) -> Task<Message> {
        match event {
            FlatpakEvent::Log { stream, text } => {
                if self.config.logs_enabled {
                    self.push_log(stream, text);
                    log_scroll_task()
                } else {
                    Task::none()
                }
            }
            FlatpakEvent::LogBatch(entries) => {
                if self.config.logs_enabled {
                    self.push_log_batch(entries);
                    log_scroll_task()
                } else {
                    Task::none()
                }
            }
            FlatpakEvent::InstalledLoaded { filter, result } => {
                self.flatpak_state.loading_installed = false;
                match result {
                    Ok(list) => {
                        self.flatpak_state.set_installed(filter, list);
                    }
                    Err(err) => {
                        match filter {
                            FlatpakFilter::Apps => self.flatpak_state.apps_loaded = true,
                            FlatpakFilter::Runtimes => {
                                self.flatpak_state.runtimes_loaded = true;
                            }
                        }
                        self.flatpak_state.error_message = Some(err);
                    }
                }
                Task::none()
            }
            FlatpakEvent::SearchDone(result) => {
                self.flatpak_state.searching = false;
                self.flatpak_state.search_performed = true;
                match result {
                    Ok(results) => {
                        self.flatpak_state.search_results = results;
                    }
                    Err(err) => {
                        self.flatpak_state.search_results.clear();
                        self.flatpak_state.error_message = Some(err);
                    }
                }
                Task::none()
            }
            FlatpakEvent::OperationFinished(result) => {
                self.flatpak_state.operation_running = false;
                match result {
                    Ok(()) => {
                        self.flatpak_state.error_message = None;
                    }
                    Err(err) => {
                        self.flatpak_state.error_message = Some(err);
                    }
                }
                Task::none()
            }
        }
    }

    fn persist_config(&mut self) {
        if let Some(ref paths) = self.paths
            && let Err(err) = self.config.save(&paths.config_file)
        {
            self.push_log(
                LogStream::Stderr,
                format!("Failed to save config: {err}"),
            );
        }
    }
}

fn log_scroll_task() -> Task<Message> {
    iced::widget::operation::snap_to_end::<Message>(log_drawer::LOG_SCROLL_ID)
}

fn update_all_summary(
    state: &UpdatesState,
    run_dnf: bool,
    run_flatpak: bool,
    run_fwupd: bool,
) -> String {
    let mut parts = Vec::new();
    if run_dnf {
        let n = state.dnf_updates.len();
        parts.push(format!(
            "Upgrade {n} DNF package{}",
            if n == 1 { "" } else { "s" }
        ));
    }
    if run_fwupd {
        let n = state.fwupd_updates.len();
        parts.push(format!(
            "{n} Firmware update{}",
            if n == 1 { "" } else { "s" }
        ));
    }
    if run_flatpak {
        let n = state.flatpak_updates.len();
        parts.push(format!(
            "{n} Flatpak package{}",
            if n == 1 { "" } else { "s" }
        ));
    }
    if parts.is_empty() {
        "Apply updates?".to_string()
    } else {
        format!("{}?", parts.join(" + "))
    }
}

fn action_button<'a>(
    label: &'a str,
    theme_cfg: &'a ThemeConfig,
    on_press: Message,
) -> Element<'a, Message> {
    let colors = ResolvedColors::from_config(theme_cfg);
    button(text(label).size(12).color(colors.accent_text))
        .padding([7, 14])
        .on_press(on_press)
        .style(engine::primary_button_style(theme_cfg))
        .into()
}

fn secondary_button<'a>(
    label: &'a str,
    theme_cfg: &'a ThemeConfig,
    on_press: Message,
) -> Element<'a, Message> {
    let colors = ResolvedColors::from_config(theme_cfg);
    button(text(label).size(12).color(colors.button_text))
        .padding([7, 14])
        .on_press(on_press)
        .style(engine::secondary_button_style(theme_cfg))
        .into()
}
