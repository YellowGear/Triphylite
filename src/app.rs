use std::time::Duration;

use iced::widget::{button, column, container, row, text, Space, Stack};
use iced::{Alignment, Element, Font, Length, Subscription, Task, Theme};

use crate::core::config::AppConfig;
use crate::core::distro::{SystemInfo, ToolAvailability};
use crate::core::paths::AppPaths;
use crate::core::runner::{self, CommandSpec, LogStream, RunnerEvent};
use crate::services::dnf::{self, DnfEvent};
use crate::services::downloads::{self, DownloadEvent};
use crate::services::flatpak::{self, FlatpakEvent};
use crate::services::flathub::{self, FlathubEvent};
use crate::services::models::{
    DownloadEngine, DownloadItem, DownloadStatus, FlatpakFilter, UpdateSource,
};
use crate::services::repos::{self, ReposEvent};
use crate::services::updates::{self, UpdateEvent};
use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;
use crate::ui::activity_bar::{self, ActivityProgress, ActivityStatus};
use crate::ui::auth_modal::{self, PendingAction, PendingAuth};
use crate::ui::dnf_view::{self, DnfState};
use crate::ui::downloads_view::{self, DownloadsState};
use crate::ui::flatpak_view::{self, FlatpakState};
use crate::ui::flathub_view::{self, FlathubState};
use crate::ui::log_drawer::{self, LogEntry};
use crate::ui::reboot_banner;
use crate::ui::repos_view::{self, ReposState};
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
    flathub_state: FlathubState,
    dnf_state: DnfState,
    downloads_state: DownloadsState,
    repos_state: ReposState,
    pending_auth: Option<PendingAuth>,
    last_auth_request: Option<(PendingAction, String)>,
    active_update_streams: usize,
    activity_label: Option<String>,
    last_activity_label: String,
    activity_progress: ActivityProgress,
    installed_expanded: bool,
    system_info: SystemInfo,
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
    Flathub(flathub_view::Message),
    FlathubEvent(FlathubEvent),
    Flatpak(flatpak_view::Message),
    FlatpakEvent(FlatpakEvent),
    ToggleInstalledGroup,
    Dnf(dnf_view::Message),
    DnfEvent(DnfEvent),
    Repos(repos_view::Message),
    ReposEvent(ReposEvent),
    Downloads(downloads_view::Message),
    DownloadEvent(DownloadEvent),
    ActivityTick,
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
        let system_info = SystemInfo::detect(&tools);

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
            flathub_state: FlathubState::default(),
            dnf_state: DnfState::default(),
            downloads_state: DownloadsState::default(),
            repos_state: ReposState::default(),
            pending_auth: None,
            last_auth_request: None,
            active_update_streams: 0,
            activity_label: None,
            last_activity_label: String::new(),
            activity_progress: ActivityProgress::new(),
            installed_expanded: true,
            system_info,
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
        if self.activity_status().is_some() || !self.activity_progress.is_idle() {
            iced::time::every(Duration::from_millis(activity_bar::TICK_MS))
                .map(|_| Message::ActivityTick)
        } else {
            Subscription::none()
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::SelectTab(tab) => {
                if !tab.is_available(self.tools.has_dnf5(), self.tools.flatpak.is_some()) {
                    return Task::none();
                }
                self.active_tab = tab;
                if tab == NavTab::Flathub {
                    let mut tasks = Vec::new();
                    if self.tools.flatpak.is_some()
                        && !self.flatpak_state.apps_loaded
                        && !self.flatpak_state.loading_installed
                    {
                        tasks.push(self.load_flatpak_installed(FlatpakFilter::Apps));
                    }
                    if !self.flathub_state.loaded && !self.flathub_state.loading {
                        self.flathub_state.loading = true;
                        self.flathub_state.error_message = None;
                        tasks.push(Task::run(
                            flathub::stream_collection(self.flathub_state.collection),
                            Message::FlathubEvent,
                        ));
                    }
                    return Task::batch(tasks);
                }
                if tab == NavTab::Flatpak
                    && self.tools.flatpak.is_some()
                    && !self.flatpak_state.apps_loaded
                    && !self.flatpak_state.loading_installed
                {
                    return self.load_flatpak_installed(FlatpakFilter::Apps);
                }
                if tab == NavTab::Dnf
                    && self.tools.has_dnf5()
                    && !self.dnf_state.loaded
                    && !self.dnf_state.loading
                {
                    return self.load_dnf_installed();
                }
                if tab == NavTab::Repos {
                    let mut tasks = Vec::new();
                    if self.tools.has_dnf5()
                        && !self.repos_state.dnf_loaded
                        && !self.repos_state.dnf_loading
                    {
                        tasks.push(self.load_dnf_repos());
                    }
                    if self.tools.flatpak.is_some()
                        && !self.repos_state.flatpak_loaded
                        && !self.repos_state.flatpak_loading
                    {
                        tasks.push(self.load_flatpak_remotes());
                    }
                    return Task::batch(tasks);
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
                    &mut self.config.download_dir,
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
                self.activity_label = Some("Running command…".to_string());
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
                        if self.running_tasks == 0 {
                            self.activity_label = None;
                        }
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
                        if self.running_tasks == 0 {
                            self.activity_label = None;
                        }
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
                        self.activity_label = Some("Checking updates…".to_string());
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
                            self.last_auth_request = Some((action.clone(), summary.clone()));
                            self.pending_auth = Some(
                                PendingAuth::new(action, summary)
                                    .with_kernel(includes_kernel),
                            );
                            return Task::none();
                        }

                        // Flatpak-only: unprivileged, run directly.
                        self.activity_label = Some("Updating Flatpak packages…".to_string());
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
                            self.activity_label = Some("Updating Flatpak packages…".to_string());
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
                            self.last_auth_request = Some((action.clone(), summary.clone()));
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
                            self.last_auth_request = Some((action.clone(), summary.clone()));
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
                    let action = pending_ref.action.clone();
                    let Some(mut pending) = self.pending_auth.take() else {
                        return Task::none();
                    };
                    let password = std::mem::take(&mut pending.password);
                    let logs_enabled = self.config.logs_enabled;

                    match action {
                        PendingAction::UpdateAll {
                            run_dnf,
                            run_flatpak,
                            run_fwupd,
                        } => {
                            self.updates_state.error_message = None;
                            self.activity_label = Some(update_action_label(
                                run_dnf,
                                run_flatpak,
                                run_fwupd,
                            ));
                            self.begin_update_operation(1);
                            Task::run(
                                updates::update_all(
                                    self.tools.clone(),
                                    run_dnf,
                                    run_flatpak,
                                    run_fwupd,
                                    Some(password),
                                    logs_enabled,
                                ),
                                Message::UpdateOrchestrator,
                            )
                        }
                        PendingAction::UpdateSection(source) => {
                            self.updates_state.error_message = None;
                            self.activity_label = Some(update_section_label(source));
                            self.begin_update_operation(1);
                            Task::run(
                                updates::update_section(
                                    source,
                                    self.tools.clone(),
                                    Some(password),
                                    logs_enabled,
                                ),
                                Message::UpdateOrchestrator,
                            )
                        }
                        PendingAction::DnfInstall { name } => {
                            if self.dnf_state.operation_running {
                                return Task::none();
                            }
                            self.dnf_state.operation_running = true;
                            self.dnf_state.error_message = None;
                            self.activity_label =
                                Some(format!("Installing DNF package {name}…"));
                            Task::run(
                                dnf::stream_install(name, password, logs_enabled),
                                Message::DnfEvent,
                            )
                        }
                        PendingAction::DnfRemove { name } => {
                            if self.dnf_state.operation_running {
                                return Task::none();
                            }
                            self.dnf_state.operation_running = true;
                            self.dnf_state.error_message = None;
                            self.activity_label =
                                Some(format!("Removing DNF package {name}…"));
                            Task::run(
                                dnf::stream_remove(name, password, logs_enabled),
                                Message::DnfEvent,
                            )
                        }
                        PendingAction::DnfReinstall(name) => {
                            if self.dnf_state.operation_running {
                                return Task::none();
                            }
                            self.dnf_state.operation_running = true;
                            self.dnf_state.error_message = None;
                            self.activity_label =
                                Some(format!("Reinstalling DNF package {name}…"));
                            Task::run(
                                dnf::stream_reinstall(name, password, logs_enabled),
                                Message::DnfEvent,
                            )
                        }
                        PendingAction::DnfAutoremove => {
                            if self.dnf_state.operation_running {
                                return Task::none();
                            }
                            self.dnf_state.operation_running = true;
                            self.dnf_state.error_message = None;
                            self.activity_label =
                                Some("Removing unused DNF packages…".to_string());
                            Task::run(
                                dnf::stream_autoremove(password, logs_enabled),
                                Message::DnfEvent,
                            )
                        }
                        PendingAction::RepoToggle { id, enable } => {
                            if self.repos_state.operation_running {
                                return Task::none();
                            }
                            self.repos_state.operation_running = true;
                            self.repos_state.error_message = None;
                            self.activity_label = Some("Updating DNF repositories…".to_string());
                            Task::run(
                                repos::stream_toggle_repo(id, enable, password, logs_enabled),
                                Message::ReposEvent,
                            )
                        }
                        PendingAction::CoprEnable { repo } => {
                            if self.repos_state.operation_running {
                                return Task::none();
                            }
                            self.repos_state.operation_running = true;
                            self.repos_state.error_message = None;
                            self.activity_label = Some(format!("Enabling Copr repository {repo}…"));
                            Task::run(
                                repos::stream_copr_enable(repo, password, logs_enabled),
                                Message::ReposEvent,
                            )
                        }
                        PendingAction::CoprRemove { repo } => {
                            if self.repos_state.operation_running {
                                return Task::none();
                            }
                            self.repos_state.operation_running = true;
                            self.repos_state.error_message = None;
                            self.activity_label = Some("Removing Copr repository…".to_string());
                            Task::run(
                                repos::stream_copr_remove(repo, password, logs_enabled),
                                Message::ReposEvent,
                            )
                        }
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
                                &action,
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
                            self.activity_label = None;
                        }
                    }
                }
                if should_scroll {
                    log_scroll_task()
                } else {
                    Task::none()
                }
            }
            Message::Flathub(flathub_msg) => self.handle_flathub_message(flathub_msg),
            Message::FlathubEvent(event) => self.handle_flathub_event(event),
            Message::Flatpak(flatpak_msg) => self.handle_flatpak_message(flatpak_msg),
            Message::FlatpakEvent(event) => self.handle_flatpak_event(event),
            Message::ToggleInstalledGroup => {
                self.installed_expanded = !self.installed_expanded;
                Task::none()
            }
            Message::Dnf(dnf_msg) => self.handle_dnf_message(dnf_msg),
            Message::DnfEvent(event) => self.handle_dnf_event(event),
            Message::Repos(repos_msg) => self.handle_repos_message(repos_msg),
            Message::ReposEvent(event) => self.handle_repos_event(event),
            Message::Downloads(downloads_msg) => self.handle_downloads_message(downloads_msg),
            Message::DownloadEvent(event) => self.handle_download_event(event),
            Message::ActivityTick => {
                let running = self.activity_status();
                if let Some(status) = &running {
                    self.last_activity_label = status.label.clone();
                }
                self.activity_progress.tick(running.is_some());
                Task::none()
            }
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
            self.tools.flatpak.is_some(),
            self.installed_expanded,
            &self.system_info,
            &self.config.theme,
            Message::SelectTab,
            || Message::ToggleInstalledGroup,
        );

        let main_pane = self.view_active_tab();

        let banner = reboot_banner::view(
            &self.updates_state.reboot_status,
            self.updates_state.reboot_dismissed,
            &self.config.theme,
            Message::DismissRebootBanner,
        );

        let activity = self.activity_status().or_else(|| {
            if self.activity_progress.is_idle() {
                None
            } else {
                Some(ActivityStatus {
                    label: if self.last_activity_label.is_empty() {
                        "Finishing…".to_string()
                    } else {
                        self.last_activity_label.clone()
                    },
                    progress: None,
                })
            }
        });
        let mut main_column = column![].width(Length::Fill).height(Length::Fill);
        if let Some(status) = activity {
            main_column = main_column.push(activity_bar::view(
                status,
                &self.activity_progress,
                &self.config.theme,
            ));
        }
        if let Some(b) = banner {
            main_column = main_column.push(
                container(b).padding(iced::Padding {
                    top: 16.0,
                    right: 24.0,
                    bottom: 0.0,
                    left: 24.0,
                }),
            );
        }
        let main_content: Element<'_, Message> = main_column.push(main_pane).into();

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
        if self.active_tab == NavTab::Flathub {
            return flathub_view::view(
                &self.flathub_state,
                &self.tools,
                &self.flatpak_state.installed_apps,
                &self.config.theme,
                Message::Flathub,
            );
        }

        if self.active_tab == NavTab::Settings {
            return settings_view::view(
                &self.config.theme,
                &self.settings_state,
                self.config.logs_enabled,
                &self.config.download_dir,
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

        if self.active_tab == NavTab::Dnf {
            return dnf_view::view(
                &self.dnf_state,
                &self.tools,
                &self.config.theme,
                Message::Dnf,
            );
        }

        if self.active_tab == NavTab::Repos {
            return repos_view::view(
                &self.repos_state,
                &self.tools,
                &self.config.theme,
                Message::Repos,
            );
        }

        if self.active_tab == NavTab::Downloads {
            return downloads_view::view(
                &self.downloads_state,
                &self.tools,
                &self.config.download_dir,
                &self.config.theme,
                Message::Downloads,
            );
        }

        let colors = ResolvedColors::from_config(&self.config.theme);

        let (subtitle, phase_note) = match self.active_tab {
            NavTab::Updates => (
                "System, Flatpak, and Firmware updates",
                "Scheduled for Phase 3 (batched pkexec orchestration & reboot banner).",
            ),
            NavTab::Flathub => unreachable!("Flathub view handled above"),
            NavTab::Flatpak => unreachable!("Flatpak view handled above"),
            NavTab::Dnf => unreachable!("DNF view handled above"),
            NavTab::Repos => unreachable!("Repos view handled above"),
            NavTab::Downloads => unreachable!("Downloads view handled above"),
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
            .width(Length::Fill);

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
                self.activity_label = Some("Cleaning unused Flatpak runtimes…".to_string());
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
                self.activity_label = Some("Installing Flatpak…".to_string());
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
                self.activity_label = Some("Uninstalling Flatpak…".to_string());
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
            flatpak_view::Message::Reinstall { app_id, origin } => {
                if self.flatpak_state.is_busy() || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                self.flatpak_state.operation_running = true;
                self.flatpak_state.error_message = None;
                self.activity_label = Some("Reinstalling Flatpak…".to_string());
                let logs_enabled = self.config.logs_enabled;
                Task::run(
                    flatpak::stream_reinstall(
                        app_id,
                        origin,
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
                let was_flathub = self.flathub_state.operation_running;
                self.flatpak_state.operation_running = false;
                self.flathub_state.operation_running = false;
                self.activity_label = None;
                match result {
                    Ok(()) => {
                        self.flatpak_state.error_message = None;
                        if was_flathub {
                            self.flathub_state.error_message = None;
                        }
                    }
                    Err(err) => {
                        self.flatpak_state.error_message = Some(err.clone());
                        if was_flathub {
                            self.flathub_state.error_message = Some(err);
                        }
                    }
                }
                Task::none()
            }
            FlatpakEvent::RemotesLoaded(result) => {
                self.repos_state.flatpak_loading = false;
                self.repos_state.flatpak_loaded = true;
                match result {
                    Ok(remotes) => {
                        self.repos_state.flatpak_remotes = remotes;
                        self.repos_state.error_message = None;
                    }
                    Err(err) => {
                        self.repos_state.error_message = Some(err);
                    }
                }
                Task::none()
            }
            FlatpakEvent::RemoteOperationFinished(result) => {
                self.repos_state.operation_running = false;
                self.activity_label = None;
                match result {
                    Ok(()) => {
                        self.repos_state.error_message = None;
                    }
                    Err(err) => {
                        self.repos_state.error_message = Some(err);
                    }
                }
                Task::none()
            }
        }
    }

    fn load_dnf_installed(&mut self) -> Task<Message> {
        if self.dnf_state.loading {
            return Task::none();
        }
        self.dnf_state.loading = true;
        self.dnf_state.error_message = None;
        let logs_enabled = self.config.logs_enabled;
        Task::run(
            dnf::stream_installed(logs_enabled),
            Message::DnfEvent,
        )
    }

    fn load_dnf_repos(&mut self) -> Task<Message> {
        if self.repos_state.dnf_loading {
            return Task::none();
        }
        self.repos_state.dnf_loading = true;
        self.repos_state.error_message = None;
        let logs_enabled = self.config.logs_enabled;
        Task::run(
            repos::stream_dnf_repos(logs_enabled),
            Message::ReposEvent,
        )
    }

    fn load_flatpak_remotes(&mut self) -> Task<Message> {
        if self.repos_state.flatpak_loading {
            return Task::none();
        }
        self.repos_state.flatpak_loading = true;
        self.repos_state.error_message = None;
        let logs_enabled = self.config.logs_enabled;
        Task::run(
            flatpak::stream_remotes(logs_enabled),
            Message::FlatpakEvent,
        )
    }

    fn request_privileged_action(&mut self, action: PendingAction, summary: String, kernel: bool) {
        self.last_auth_request = Some((action.clone(), summary.clone()));
        self.pending_auth = Some(PendingAuth::new(action, summary).with_kernel(kernel));
    }

    fn handle_dnf_message(&mut self, message: dnf_view::Message) -> Task<Message> {
        match message {
            dnf_view::Message::Refresh => {
                if self.dnf_state.is_busy() || !self.tools.has_dnf5() {
                    return Task::none();
                }
                self.load_dnf_installed()
            }
            dnf_view::Message::Autoremove => {
                if self.dnf_state.is_busy() || !self.tools.has_dnf5() {
                    return Task::none();
                }
                let action = PendingAction::DnfAutoremove;
                let summary = "Remove unused DNF packages with autoremove?".to_string();
                self.request_privileged_action(action, summary, false);
                Task::none()
            }
            dnf_view::Message::SearchQueryChanged(query) => {
                self.dnf_state.search_query = query;
                Task::none()
            }
            dnf_view::Message::SubmitSearch => {
                if self.dnf_state.is_busy() || !self.tools.has_dnf5() {
                    return Task::none();
                }
                let query = self.dnf_state.search_query.trim().to_string();
                if query.is_empty() {
                    return Task::none();
                }
                self.dnf_state.search_mode = true;
                self.dnf_state.searching = true;
                self.dnf_state.search_performed = false;
                self.dnf_state.search_results.clear();
                self.dnf_state.error_message = None;
                let logs_enabled = self.config.logs_enabled;
                Task::run(
                    dnf::stream_search(query, logs_enabled),
                    Message::DnfEvent,
                )
            }
            dnf_view::Message::ClearSearch => {
                self.dnf_state.search_mode = false;
                self.dnf_state.searching = false;
                self.dnf_state.search_performed = false;
                self.dnf_state.search_results.clear();
                self.dnf_state.search_query.clear();
                self.dnf_state.error_message = None;
                Task::none()
            }
            dnf_view::Message::Install { name } => {
                if self.dnf_state.is_busy() || !self.tools.has_dnf5() {
                    return Task::none();
                }
                let kernel = name.starts_with("kernel");
                let action = PendingAction::DnfInstall { name: name.clone() };
                let summary = format!("Install DNF package `{name}`?");
                self.request_privileged_action(action, summary, kernel);
                Task::none()
            }
            dnf_view::Message::Remove { name } => {
                if self.dnf_state.is_busy() || !self.tools.has_dnf5() {
                    return Task::none();
                }
                let action = PendingAction::DnfRemove { name: name.clone() };
                let summary = format!("Remove DNF package `{name}`?");
                self.request_privileged_action(action, summary, false);
                Task::none()
            }
            dnf_view::Message::Reinstall { name } => {
                if self.dnf_state.is_busy() || !self.tools.has_dnf5() {
                    return Task::none();
                }
                let action = PendingAction::DnfReinstall(name.clone());
                let summary = format!("Reinstall DNF package `{name}`?");
                self.request_privileged_action(action, summary, false);
                Task::none()
            }
        }
    }

    fn handle_dnf_event(&mut self, event: DnfEvent) -> Task<Message> {
        match event {
            DnfEvent::Log { stream, text } => {
                if self.config.logs_enabled {
                    self.push_log(stream, text);
                    log_scroll_task()
                } else {
                    Task::none()
                }
            }
            DnfEvent::LogBatch(entries) => {
                if self.config.logs_enabled {
                    self.push_log_batch(entries);
                    log_scroll_task()
                } else {
                    Task::none()
                }
            }
            DnfEvent::InstalledLoaded(result) => {
                self.dnf_state.loading = false;
                self.dnf_state.loaded = true;
                match result {
                    Ok(packages) => {
                        self.dnf_state.installed = packages;
                        self.dnf_state.error_message = None;
                    }
                    Err(err) => {
                        self.dnf_state.error_message = Some(err);
                    }
                }
                Task::none()
            }
            DnfEvent::SearchDone(result) => {
                self.dnf_state.searching = false;
                self.dnf_state.search_performed = true;
                match result {
                    Ok(results) => {
                        self.dnf_state.search_results = results;
                    }
                    Err(err) => {
                        self.dnf_state.search_results.clear();
                        self.dnf_state.error_message = Some(err);
                    }
                }
                Task::none()
            }
            DnfEvent::OperationFinished(result) => {
                self.dnf_state.operation_running = false;
                self.activity_label = None;
                match result {
                    Ok(()) => {
                        self.dnf_state.error_message = None;
                        self.last_auth_request = None;
                    }
                    Err(err) => {
                        if self.reopen_auth_on_failure(&err) {
                            self.dnf_state.error_message = None;
                        } else {
                            self.dnf_state.error_message = Some(err);
                        }
                    }
                }
                Task::none()
            }
        }
    }

    fn handle_repos_message(&mut self, message: repos_view::Message) -> Task<Message> {
        let logs_enabled = self.config.logs_enabled;
        match message {
            repos_view::Message::RefreshDnf => {
                if self.repos_state.is_busy() || !self.tools.has_dnf5() {
                    return Task::none();
                }
                self.load_dnf_repos()
            }
            repos_view::Message::RefreshFlatpakRemotes => {
                if self.repos_state.is_busy() || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                self.load_flatpak_remotes()
            }
            repos_view::Message::DnfFilterChanged(query) => {
                self.repos_state.dnf_filter = query;
                Task::none()
            }
            repos_view::Message::CoprInputChanged(value) => {
                self.repos_state.copr_input = value;
                Task::none()
            }
            repos_view::Message::EnableCopr => {
                if self.repos_state.is_busy() || !self.tools.has_dnf5() {
                    return Task::none();
                }
                let project = match repos::validate_copr_project(&self.repos_state.copr_input) {
                    Ok(project) => project,
                    Err(err) => {
                        self.repos_state.error_message = Some(err);
                        return Task::none();
                    }
                };
                let action = PendingAction::CoprEnable {
                    repo: project.clone(),
                };
                let summary = format!("Enable Copr repository `{project}`?");
                self.request_privileged_action(action, summary, false);
                Task::none()
            }
            repos_view::Message::RemoveCopr { id } => {
                if self.repos_state.is_busy() || !self.tools.has_dnf5() {
                    return Task::none();
                }
                let display = repos::extract_copr_repo(&id).unwrap_or_else(|| id.clone());
                let action = PendingAction::CoprRemove { repo: id };
                let summary = format!("Remove Copr repository `{display}`?");
                self.request_privileged_action(action, summary, false);
                Task::none()
            }
            repos_view::Message::ToggleDnfRepo { id, enabled } => {
                if self.repos_state.is_busy() || !self.tools.has_dnf5() {
                    return Task::none();
                }
                let verb = if enabled { "Enable" } else { "Disable" };
                let action = PendingAction::RepoToggle {
                    id: id.clone(),
                    enable: enabled,
                };
                let summary = format!("{verb} DNF repository `{id}`?");
                self.request_privileged_action(action, summary, false);
                Task::none()
            }
            repos_view::Message::AddFlathub => {
                if self.repos_state.is_busy() || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                self.repos_state.operation_running = true;
                self.repos_state.error_message = None;
                self.activity_label = Some("Enabling Flathub…".to_string());
                if let Some(remote) = self.repos_state.flathub_remote()
                    && !remote.enabled
                {
                    let name = remote.name.clone();
                    return Task::run(
                        flatpak::stream_toggle_remote(name, true, logs_enabled),
                        Message::FlatpakEvent,
                    );
                }
                Task::run(
                    flatpak::stream_add_flathub(logs_enabled),
                    Message::FlatpakEvent,
                )
            }
            repos_view::Message::AddFlathubBeta => {
                if self.repos_state.is_busy() || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                self.repos_state.operation_running = true;
                self.repos_state.error_message = None;
                self.activity_label = Some("Adding Flathub Beta…".to_string());
                Task::run(
                    flatpak::stream_add_flathub_beta(logs_enabled),
                    Message::FlatpakEvent,
                )
            }
            repos_view::Message::ToggleFlatpakRemote { name, enabled } => {
                if self.repos_state.is_busy() || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                self.repos_state.operation_running = true;
                self.repos_state.error_message = None;
                self.activity_label = Some(format!(
                    "{} Flatpak remote {name}…",
                    if enabled { "Enabling" } else { "Disabling" }
                ));
                Task::run(
                    flatpak::stream_toggle_remote(name, enabled, logs_enabled),
                    Message::FlatpakEvent,
                )
            }
            repos_view::Message::RemoveFlatpakRemote { name } => {
                if self.repos_state.is_busy() || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                self.repos_state.operation_running = true;
                self.repos_state.error_message = None;
                self.activity_label = Some(format!("Removing Flatpak remote {name}…"));
                Task::run(
                    flatpak::stream_delete_remote(name, logs_enabled),
                    Message::FlatpakEvent,
                )
            }
        }
    }

    fn handle_repos_event(&mut self, event: ReposEvent) -> Task<Message> {
        match event {
            ReposEvent::Log { stream, text } => {
                if self.config.logs_enabled {
                    self.push_log(stream, text);
                    log_scroll_task()
                } else {
                    Task::none()
                }
            }
            ReposEvent::LogBatch(entries) => {
                if self.config.logs_enabled {
                    self.push_log_batch(entries);
                    log_scroll_task()
                } else {
                    Task::none()
                }
            }
            ReposEvent::DnfReposLoaded(result) => {
                self.repos_state.dnf_loading = false;
                self.repos_state.dnf_loaded = true;
                match result {
                    Ok(repos) => {
                        self.repos_state.dnf_repos = repos;
                        self.repos_state.error_message = None;
                    }
                    Err(err) => {
                        self.repos_state.error_message = Some(err);
                    }
                }
                Task::none()
            }
            ReposEvent::OperationFinished(result) => {
                self.repos_state.operation_running = false;
                self.activity_label = None;
                match result {
                    Ok(()) => {
                        self.repos_state.error_message = None;
                        self.last_auth_request = None;
                    }
                    Err(err) => {
                        if self.reopen_auth_on_failure(&err) {
                            self.repos_state.error_message = None;
                        } else {
                            self.repos_state.error_message = Some(err);
                        }
                    }
                }
                Task::none()
            }
        }
    }

    fn activity_status(&self) -> Option<ActivityStatus> {
        if let Some(item) = self.downloads_state.items.iter().find(|item| {
            matches!(
                item.status,
                DownloadStatus::Downloading | DownloadStatus::Queued
            )
        }) {
            let progress = if item.status == DownloadStatus::Downloading {
                Some(item.progress / 100.0)
            } else {
                None
            };
            return Some(ActivityStatus {
                label: format!("Downloading {}…", item.filename),
                progress,
            });
        }

        if self.updates_state.is_busy {
            return Some(ActivityStatus {
                label: self
                    .activity_label
                    .clone()
                    .unwrap_or_else(|| "Working on updates…".to_string()),
                progress: None,
            });
        }

        if self.dnf_state.operation_running {
            return Some(ActivityStatus {
                label: self
                    .activity_label
                    .clone()
                    .unwrap_or_else(|| "Applying DNF package changes…".to_string()),
                progress: None,
            });
        }

        if self.flatpak_state.operation_running || self.flathub_state.operation_running {
            return Some(ActivityStatus {
                label: self
                    .activity_label
                    .clone()
                    .unwrap_or_else(|| "Applying Flatpak changes…".to_string()),
                progress: None,
            });
        }

        if self.repos_state.operation_running {
            return Some(ActivityStatus {
                label: self
                    .activity_label
                    .clone()
                    .unwrap_or_else(|| "Applying repository changes…".to_string()),
                progress: None,
            });
        }

        let fallback_label = if self.flathub_state.loading {
            Some("Loading Flathub apps…")
        } else if self.flathub_state.searching {
            Some("Searching Flathub…")
        } else if self.flatpak_state.loading_installed {
            Some("Loading installed Flatpak packages…")
        } else if self.flatpak_state.searching {
            Some("Searching Flatpak remotes…")
        } else if self.dnf_state.loading {
            Some("Loading installed DNF packages…")
        } else if self.dnf_state.searching {
            Some("Searching DNF repositories…")
        } else if self.repos_state.dnf_loading || self.repos_state.flatpak_loading {
            Some("Loading repositories…")
        } else if self.running_tasks > 0 {
            Some("Running command…")
        } else {
            None
        };

        fallback_label.map(|label| ActivityStatus {
            label: label.to_string(),
            progress: None,
        })
    }

    fn handle_flathub_message(&mut self, message: flathub_view::Message) -> Task<Message> {
        match message {
            flathub_view::Message::SearchQueryChanged(value) => {
                self.flathub_state.search_query = value;
                self.flathub_state.error_message = None;
                Task::none()
            }
            flathub_view::Message::SubmitSearch => {
                if self.flathub_state.searching {
                    return Task::none();
                }
                let query = self.flathub_state.search_query.trim().to_string();
                if query.is_empty() {
                    return Task::none();
                }
                self.flathub_state.search_mode = true;
                self.flathub_state.searching = true;
                self.flathub_state.search_results.clear();
                self.flathub_state.visible_count = flathub_view::PAGE_SIZE;
                self.flathub_state.error_message = None;
                Task::run(
                    flathub::stream_search(query),
                    Message::FlathubEvent,
                )
            }
            flathub_view::Message::SelectCollection(collection) => {
                if self.flathub_state.loading
                    && self.flathub_state.collection == collection
                {
                    return Task::none();
                }
                self.flathub_state.collection = collection;
                self.flathub_state.search_mode = false;
                self.flathub_state.searching = false;
                self.flathub_state.visible_count = flathub_view::PAGE_SIZE;
                self.flathub_state.error_message = None;
                self.flathub_state.loading = true;
                Task::run(
                    flathub::stream_collection(collection),
                    Message::FlathubEvent,
                )
            }
            flathub_view::Message::LoadMore => {
                self.flathub_state.visible_count = self
                    .flathub_state
                    .visible_count
                    .saturating_add(flathub_view::PAGE_SIZE);
                self.queue_flathub_icons()
            }
            flathub_view::Message::Install { app_id } => {
                if self.flathub_state.operation_running || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                self.flathub_state.operation_running = true;
                self.flatpak_state.operation_running = true;
                self.flathub_state.error_message = None;
                self.activity_label = Some(format!("Installing {app_id}…"));
                let logs_enabled = self.config.logs_enabled;
                Task::run(
                    flatpak::stream_install(
                        app_id,
                        "flathub".to_string(),
                        FlatpakFilter::Apps,
                        logs_enabled,
                    ),
                    Message::FlatpakEvent,
                )
            }
            flathub_view::Message::Reinstall { app_id } => {
                if self.flathub_state.operation_running || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                self.flathub_state.operation_running = true;
                self.flatpak_state.operation_running = true;
                self.flathub_state.error_message = None;
                self.activity_label = Some(format!("Reinstalling {app_id}…"));
                let logs_enabled = self.config.logs_enabled;
                Task::run(
                    flatpak::stream_reinstall(
                        app_id,
                        "flathub".to_string(),
                        FlatpakFilter::Apps,
                        logs_enabled,
                    ),
                    Message::FlatpakEvent,
                )
            }
            flathub_view::Message::Uninstall { app_id } => {
                if self.flathub_state.operation_running || self.tools.flatpak.is_none() {
                    return Task::none();
                }
                self.flathub_state.operation_running = true;
                self.flatpak_state.operation_running = true;
                self.flathub_state.error_message = None;
                self.activity_label = Some(format!("Uninstalling {app_id}…"));
                let logs_enabled = self.config.logs_enabled;
                Task::run(
                    flatpak::stream_uninstall(app_id, FlatpakFilter::Apps, logs_enabled),
                    Message::FlatpakEvent,
                )
            }
        }
    }

    fn handle_flathub_event(&mut self, event: FlathubEvent) -> Task<Message> {
        match event {
            FlathubEvent::AppsLoaded { collection, result } => {
                if collection != self.flathub_state.collection {
                    return Task::none();
                }
                self.flathub_state.loading = false;
                self.flathub_state.loaded = true;
                match result {
                    Ok(apps) => {
                        self.flathub_state.apps = apps;
                        self.flathub_state.visible_count = flathub_view::PAGE_SIZE;
                        self.flathub_state.error_message = None;
                        return self.queue_flathub_icons();
                    }
                    Err(err) => {
                        self.flathub_state.error_message = Some(err);
                    }
                }
                Task::none()
            }
            FlathubEvent::SearchDone(result) => {
                self.flathub_state.searching = false;
                match result {
                    Ok(apps) => {
                        self.flathub_state.search_results = apps;
                        self.flathub_state.visible_count = flathub_view::PAGE_SIZE;
                        self.flathub_state.error_message = None;
                        return self.queue_flathub_icons();
                    }
                    Err(err) => {
                        self.flathub_state.search_results.clear();
                        self.flathub_state.error_message = Some(err);
                    }
                }
                Task::none()
            }
            FlathubEvent::IconLoaded { app_id, handle } => {
                self.flathub_state.pending_icons.remove(&app_id);
                self.flathub_state.icons.insert(app_id, handle);
                self.queue_flathub_icons()
            }
            FlathubEvent::IconFailed { app_id } => {
                self.flathub_state.pending_icons.remove(&app_id);
                self.queue_flathub_icons()
            }
        }
    }

    fn queue_flathub_icons(&mut self) -> Task<Message> {
        // Keep the number of concurrent icon downloads modest so a full
        // Flathub catalog does not overwhelm the network or UI event loop.
        const MAX_CONCURRENT_ICONS: usize = 24;

        let slots = MAX_CONCURRENT_ICONS.saturating_sub(self.flathub_state.pending_icons.len());
        if slots == 0 {
            return Task::none();
        }

        let list = if self.flathub_state.search_mode {
            &self.flathub_state.search_results
        } else {
            &self.flathub_state.apps
        };
        let visible_len = list.len().min(self.flathub_state.visible_count);
        let candidates: Vec<(String, String)> = list[..visible_len]
            .iter()
            .filter(|app| {
                !app.icon.trim().is_empty()
                    && !self.flathub_state.icons.contains_key(&app.app_id)
                    && !self.flathub_state.pending_icons.contains(&app.app_id)
            })
            .take(slots)
            .map(|app| (app.app_id.clone(), app.icon.clone()))
            .collect();

        let mut tasks = Vec::new();
        for (app_id, icon_url) in candidates {
            self.flathub_state.pending_icons.insert(app_id.clone());
            tasks.push(Task::run(
                flathub::stream_icon(app_id, icon_url),
                Message::FlathubEvent,
            ));
        }
        Task::batch(tasks)
    }

    fn handle_downloads_message(&mut self, message: downloads_view::Message) -> Task<Message> {
        match message {
            downloads_view::Message::UrlChanged(value) => {
                self.downloads_state.url_input = value;
                self.downloads_state.error_message = None;
                Task::none()
            }
            downloads_view::Message::SelectEngine(engine) => {
                self.downloads_state.engine = engine;
                Task::none()
            }
            downloads_view::Message::ToggleAudioOnly => {
                self.downloads_state.audio_only = !self.downloads_state.audio_only;
                Task::none()
            }
            downloads_view::Message::DestDirChanged(value) => {
                self.config.download_dir = value;
                self.persist_config();
                Task::none()
            }
            downloads_view::Message::Submit => self.submit_download(),
            downloads_view::Message::Cancel { id } => {
                if let Some(item) = self
                    .downloads_state
                    .items
                    .iter_mut()
                    .find(|item| item.id == id)
                {
                    match item.status {
                        DownloadStatus::Queued => {
                            let _ = downloads::cancel_download(id);
                            item.status = DownloadStatus::Cancelled;
                        }
                        DownloadStatus::Downloading => {
                            let _ = downloads::cancel_download(id);
                        }
                        _ => {}
                    }
                }
                Task::none()
            }
            downloads_view::Message::Remove { id } => {
                if let Some(item) = self
                    .downloads_state
                    .items
                    .iter()
                    .find(|item| item.id == id)
                    && matches!(
                        item.status,
                        DownloadStatus::Queued | DownloadStatus::Downloading
                    )
                {
                    let _ = downloads::cancel_download(id);
                }
                self.downloads_state.items.retain(|item| item.id != id);
                Task::none()
            }
        }
    }

    fn submit_download(&mut self) -> Task<Message> {
        let url = self.downloads_state.url_input.trim().to_string();
        if url.is_empty() {
            return Task::none();
        }
        let audio_only = self.downloads_state.audio_only;
        let resolved =
            downloads::resolve_engine_for_request(self.downloads_state.engine, &url, audio_only);
        let available = match resolved {
            DownloadEngine::Aria2 => self.tools.aria2c.is_some(),
            DownloadEngine::YtDlp => self.tools.yt_dlp.is_some(),
            DownloadEngine::Auto => true,
        };
        if !available {
            self.downloads_state.error_message = Some(format!(
                "{} is not installed on PATH.",
                resolved.label()
            ));
            return Task::none();
        }
        let dest_dir = self.config.download_dir.trim().to_string();
        if dest_dir.is_empty() {
            self.downloads_state.error_message =
                Some("Please set a download destination directory.".to_string());
            return Task::none();
        }

        let id = self.downloads_state.next_id;
        self.downloads_state.next_id += 1;
        let item = DownloadItem {
            id,
            url: url.clone(),
            filename: downloads::suggest_filename(&url),
            engine: resolved,
            dest_dir: dest_dir.clone(),
            progress: 0.0,
            speed: String::new(),
            eta: String::new(),
            size: String::new(),
            status: DownloadStatus::Queued,
        };
        self.downloads_state.items.push(item);
        self.downloads_state.url_input.clear();
        self.downloads_state.error_message = None;

        Task::run(
            downloads::stream_download(id, url, resolved, dest_dir, audio_only),
            Message::DownloadEvent,
        )
    }

    fn handle_download_event(&mut self, event: DownloadEvent) -> Task<Message> {
        match event {
            DownloadEvent::Started { id, filename } => {
                if let Some(item) = self
                    .downloads_state
                    .items
                    .iter_mut()
                    .find(|item| item.id == id)
                {
                    if item.status == DownloadStatus::Queued {
                        item.status = DownloadStatus::Downloading;
                    }
                    if !filename.trim().is_empty() {
                        item.filename = filename;
                    }
                }
            }
            DownloadEvent::Progress {
                id,
                progress,
                speed,
                eta,
                size,
                filename,
            } => {
                if let Some(item) = self
                    .downloads_state
                    .items
                    .iter_mut()
                    .find(|item| item.id == id)
                    && item.status != DownloadStatus::Cancelled
                {
                    item.status = DownloadStatus::Downloading;
                    item.progress = progress.clamp(0.0, 100.0);
                    item.speed = speed;
                    item.eta = eta;
                    item.size = size;
                    if let Some(name) = filename
                        && !name.trim().is_empty()
                    {
                        item.filename = name;
                    }
                }
            }
            DownloadEvent::Completed { id } => {
                if let Some(item) = self
                    .downloads_state
                    .items
                    .iter_mut()
                    .find(|item| item.id == id)
                {
                    item.status = DownloadStatus::Completed;
                    item.progress = 100.0;
                    item.speed.clear();
                    item.eta.clear();
                }
            }
            DownloadEvent::Failed { id, error } => {
                if let Some(item) = self
                    .downloads_state
                    .items
                    .iter_mut()
                    .find(|item| item.id == id)
                {
                    item.status = DownloadStatus::Failed(error);
                    item.speed.clear();
                    item.eta.clear();
                }
            }
            DownloadEvent::Cancelled { id } => {
                if let Some(item) = self
                    .downloads_state
                    .items
                    .iter_mut()
                    .find(|item| item.id == id)
                {
                    item.status = DownloadStatus::Cancelled;
                    item.speed.clear();
                    item.eta.clear();
                }
            }
        }
        Task::none()
    }

    fn reopen_auth_on_failure(&mut self, err: &str) -> bool {
        if !is_sudo_auth_failure(err) {
            return false;
        }
        let Some((action, summary)) = self.last_auth_request.clone() else {
            return false;
        };
        let includes_kernel = match &action {
            PendingAction::UpdateSection(UpdateSource::Dnf)
            | PendingAction::UpdateAll { run_dnf: true, .. } => self.dnf_includes_kernel(),
            PendingAction::DnfInstall { name } => name.starts_with("kernel"),
            PendingAction::DnfReinstall(name) => name.starts_with("kernel"),
            _ => false,
        };
        let mut pending =
            PendingAuth::new(action, summary).with_kernel(includes_kernel);
        pending.error = Some(
            "Incorrect sudo password — please try again.".to_string(),
        );
        self.pending_auth = Some(pending);
        true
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

fn is_sudo_auth_failure(err: &str) -> bool {
    let lower = err.to_lowercase();
    lower.contains("incorrect password")
        || lower.contains("sorry, try again")
        || lower.contains("authentication failure")
        || lower.contains("a password is required")
        || lower.contains("no password was provided")
        || lower.contains("not in the sudoers")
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

fn update_section_label(source: UpdateSource) -> String {
    match source {
        UpdateSource::Dnf => "Upgrading DNF packages…".to_string(),
        UpdateSource::Flatpak => "Updating Flatpak packages…".to_string(),
        UpdateSource::Firmware => "Updating firmware…".to_string(),
    }
}

fn update_action_label(run_dnf: bool, run_flatpak: bool, run_fwupd: bool) -> String {
    match (run_dnf, run_flatpak, run_fwupd) {
        (true, true, true) => "Upgrading DNF, Flatpak, and firmware…".to_string(),
        (true, true, false) => "Upgrading DNF and Flatpak packages…".to_string(),
        (true, false, true) => "Upgrading DNF packages and firmware…".to_string(),
        (false, true, true) => "Updating Flatpak packages and firmware…".to_string(),
        (true, false, false) => "Upgrading DNF packages…".to_string(),
        (false, true, false) => "Updating Flatpak packages…".to_string(),
        (false, false, true) => "Updating firmware…".to_string(),
        (false, false, false) => "Working on updates…".to_string(),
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
