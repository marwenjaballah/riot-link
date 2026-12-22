#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod icons;
mod single_instance;
mod theme;
mod tray;
mod updater;

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use chrono::DateTime;
use iced::font::{self, Font};
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::widget::{
    button, checkbox, column, container, horizontal_space, image as iced_image, mouse_area,
    pick_list, row, scrollable, stack, text, text_input, vertical_space,
};
use iced::window;
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, Size, Subscription, Task, Theme};

use riot_link_core::{
    AccountProfile, AppPaths, AppSettings, Config, ProcessManager, SessionManager,
};

use single_instance::SingleInstanceGuard;
use theme::{parse_hex_color, tag_colors, Palette, AVATAR_COLORS, TAG_OPTIONS};
use tray::{TrayAction, TrayManager};
use updater::ReleaseInfo;

const LOGO_PNG: &[u8] = include_bytes!("../../../assets/logo_36.png");
const ICON_PNG: &[u8] = include_bytes!("../../../assets/icon.png");

fn main() -> iced::Result {
    let paths = AppPaths::default_windows();
    let _ = paths.ensure_directories();

    let Some(guard) = SingleInstanceGuard::acquire(&paths) else {
        return Ok(());
    };
    let restore_rx = guard.start_restore_listener();
    let start_minimized = std::env::args().any(|a| a == "--minimized");

    let window_icon = load_window_icon();

    iced::application(RiotLinkApp::title, RiotLinkApp::update, RiotLinkApp::view)
        .subscription(RiotLinkApp::subscription)
        .theme(|_| Theme::Dark)
        .default_font(Font::with_name("Segoe UI"))
        .window(window::Settings {
            size: Size::new(980.0, 660.0),
            min_size: Some(Size::new(820.0, 560.0)),
            decorations: false,
            resizable: true,
            visible: !start_minimized,
            icon: window_icon,
            ..Default::default()
        })
        .run_with(move || RiotLinkApp::new(guard, restore_rx, start_minimized))
}

fn load_window_icon() -> Option<window::Icon> {
    let img = image::load_from_memory(ICON_PNG).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    window::icon::from_rgba(img.into_raw(), w, h).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Accounts,
    Backups,
    Settings,
    Updates,
}

#[derive(Debug, Clone)]
enum ModalState {
    None,
    AddAccount {
        name: String,
        tag: String,
        color: String,
        notes: String,
    },
    EditAccount {
        account: AccountProfile,
        name: String,
        tag: String,
        color: String,
        notes: String,
        is_active: bool,
    },
    ConfirmDelete {
        account_id: String,
        account_name: String,
    },
    ConfirmReimport {
        account_id: String,
        account_name: String,
    },
    ConfirmNewLogin,
}

#[derive(Debug, Clone)]
struct Toast {
    message: String,
    is_error: bool,
    created_at: Instant,
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    FastPoll,
    DragWindow,
    MinimizeWindow,
    CloseToTray,
    ExitApp,
    SwitchTab(NavTab),
    ToggleCompact,

    // Search & Filters
    SearchChanged(String),
    FilterTag(Option<String>),
    FocusSearch,
    EscapePressed,

    // Account Actions
    OpenAddModal,
    OpenEditModal(AccountProfile),
    AskDelete(String, String),
    ConfirmDelete(String),
    AskReimport(String, String),
    ConfirmReimport(String),
    AskNewLogin,
    ConfirmNewLogin,
    SwitchAccount(String),
    TogglePin(String),
    CloseModal,

    // Modal Form Inputs
    ModalNameChanged(String),
    ModalTagChanged(String),
    ModalColorChanged(String),
    ModalNotesChanged(String),
    SubmitAddAccount,
    SubmitEditAccount,

    // Backups
    ExportBackup,
    ImportBackup,

    // Settings
    BrowseRiotPath,
    RiotPathChanged(String),
    ToggleAutoLaunch(bool),
    ToggleCloseAfterLaunch(bool),
    ToggleStartWithWindows(bool),
    ToggleStartMinimized(bool),
    SaveSettings,

    // Updates
    CheckUpdates,
    UpdateChecked(Result<Option<ReleaseInfo>, String>),
    InstallUpdate,
    UpdateInstalled(Result<PathBuf, String>),

    // Background worker completion
    SwitchCompleted(Result<String, String>),
    NewLoginPrepared(Result<bool, String>),
    DismissToast,
}

struct RiotLinkApp {
    _guard: SingleInstanceGuard,
    restore_rx: Option<Receiver<()>>,
    tray: Option<TrayManager>,
    session_mgr: SessionManager,
    logo_handle: iced_image::Handle,

    // Live state
    accounts: Vec<AccountProfile>,
    active_account_id: Option<String>,
    has_session: bool,
    is_riot_running: bool,
    running_games: Vec<String>,
    is_busy: bool,

    // UI state
    active_tab: NavTab,
    compact_mode: bool,
    search_query: String,
    search_input_id: text_input::Id,
    selected_tag_filter: Option<String>,
    modal: ModalState,
    toast: Option<Toast>,

    // Settings draft
    draft_settings: AppSettings,

    // Updater state
    checking_update: bool,
    installing_update: bool,
    available_release: Option<ReleaseInfo>,
    update_status: String,
}

impl RiotLinkApp {
    fn new(
        guard: SingleInstanceGuard,
        restore_rx: Option<Receiver<()>>,
        _start_minimized: bool,
    ) -> (Self, Task<Message>) {
        let mut session_mgr =
            SessionManager::new().expect("Failed to initialize Riot Link SessionManager");
        let accounts = session_mgr.get_accounts();
        let active_account_id = session_mgr.get_active_account_id();
        let has_session = session_mgr.has_active_riot_session();
        let is_riot_running = ProcessManager::is_riot_running(&session_mgr.paths);
        let running_games = ProcessManager::get_running_games();
        let draft_settings = session_mgr.settings.clone();

        let tray = TrayManager::new(&accounts, ICON_PNG);
        let logo_handle = iced_image::Handle::from_bytes(LOGO_PNG);

        let app = Self {
            _guard: guard,
            restore_rx,
            tray,
            session_mgr,
            logo_handle,
            accounts,
            active_account_id,
            has_session,
            is_riot_running,
            running_games,
            is_busy: false,
            active_tab: NavTab::Accounts,
            compact_mode: false,
            search_query: String::new(),
            search_input_id: text_input::Id::new("search_accounts"),
            selected_tag_filter: None,
            modal: ModalState::None,
            toast: None,
            draft_settings,
            checking_update: true,
            installing_update: false,
            available_release: None,
            update_status: "Checking GitHub Releases...".to_string(),
        };

        // Trigger initial background update check
        let check_task = Task::perform(
            async { updater::check_for_updates() },
            Message::UpdateChecked,
        );

        (app, check_task)
    }

    fn title(&self) -> String {
        format!("Riot Link v{}", Config::APP_VERSION)
    }

    fn show_toast(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toast = Some(Toast {
            message: msg.into(),
            is_error,
            created_at: Instant::now(),
        });
    }

    fn refresh_state(&mut self) {
        self.accounts = self.session_mgr.get_accounts();
        self.active_account_id = self.session_mgr.get_active_account_id();
        self.has_session = self.session_mgr.has_active_riot_session();
        self.is_riot_running = ProcessManager::is_riot_running(&self.session_mgr.paths);
        self.running_games = ProcessManager::get_running_games();
        if let Some(tray) = &mut self.tray {
            tray.update_accounts(&self.accounts);
        }
    }

    fn restore_window_task() -> Task<Message> {
        window::get_latest().and_then(|id| {
            Task::batch([
                window::change_mode(id, window::Mode::Windowed),
                window::gain_focus(id),
            ])
        })
    }

    fn subscription(&self) -> Subscription<Message> {
        let tick = iced::time::every(Duration::from_millis(750)).map(|_| Message::Tick);
        let fast_poll = iced::time::every(Duration::from_millis(100)).map(|_| Message::FastPoll);
        let keys = keyboard::on_key_press(|key, modifiers| match (key, modifiers) {
            (Key::Character(c), Modifiers::CTRL) if c.eq_ignore_ascii_case("k") => {
                Some(Message::FocusSearch)
            }
            (Key::Named(Named::Escape), _) => Some(Message::EscapePressed),
            _ => None,
        });
        Subscription::batch([tick, fast_poll, keys])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                self.refresh_state();
                if let Some(t) = &self.toast {
                    if t.created_at.elapsed() > Duration::from_secs(4) {
                        self.toast = None;
                    }
                }
                Task::none()
            }

            Message::FastPoll => {
                // Poll single-instance restore notifications
                if let Some(rx) = &self.restore_rx {
                    if rx.try_recv().is_ok() {
                        return Self::restore_window_task();
                    }
                }

                // Poll system tray menu/click events
                if let Some(tray) = &self.tray {
                    if let Some(action) = tray.poll_events() {
                        match action {
                            TrayAction::ShowWindow => return Self::restore_window_task(),
                            TrayAction::SwitchAccount(id) => {
                                return Task::batch([
                                    Self::restore_window_task(),
                                    self.update(Message::SwitchAccount(id)),
                                ]);
                            }
                            TrayAction::ExitApp => std::process::exit(0),
                        }
                    }
                }
                Task::none()
            }

            Message::DragWindow => window::get_latest().and_then(window::drag),
            Message::MinimizeWindow => {
                window::get_latest().and_then(|id| window::minimize(id, true))
            }
            Message::CloseToTray => {
                window::get_latest().and_then(|id| window::change_mode(id, window::Mode::Hidden))
            }
            Message::ExitApp => {
                std::process::exit(0);
            }

            Message::SwitchTab(tab) => {
                self.active_tab = tab;
                Task::none()
            }

            Message::ToggleCompact => {
                self.compact_mode = !self.compact_mode;
                let target_size = if self.compact_mode {
                    Size::new(620.0, 620.0)
                } else {
                    Size::new(980.0, 660.0)
                };
                window::get_latest().and_then(move |id| window::resize(id, target_size))
            }

            Message::SearchChanged(q) => {
                self.search_query = q;
                Task::none()
            }
            Message::FilterTag(tag) => {
                self.selected_tag_filter = tag;
                Task::none()
            }
            Message::FocusSearch => {
                self.active_tab = NavTab::Accounts;
                text_input::focus(self.search_input_id.clone())
            }
            Message::EscapePressed => {
                if !matches!(self.modal, ModalState::None) {
                    self.modal = ModalState::None;
                } else if !self.search_query.is_empty() {
                    self.search_query.clear();
                }
                Task::none()
            }

            Message::OpenAddModal => {
                if !self.has_session {
                    self.show_toast(
                        "Sign into Riot Client with 'Stay signed in' checked first.",
                        true,
                    );
                    return Task::none();
                }
                let hint = self.session_mgr.extract_session_username_hint();
                let default_name = hint
                    .split('#')
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("")
                    .to_string();
                self.modal = ModalState::AddAccount {
                    name: default_name,
                    tag: "Main".to_string(),
                    color: "#ff4655".to_string(),
                    notes: String::new(),
                };
                Task::none()
            }

            Message::OpenEditModal(acc) => {
                let is_active = self.active_account_id.as_deref() == Some(&acc.id) && !acc.needs_reauth;
                self.modal = ModalState::EditAccount {
                    name: acc.name.clone(),
                    tag: acc.tag.clone(),
                    color: acc.color.clone(),
                    notes: acc.notes.clone(),
                    account: acc,
                    is_active,
                };
                Task::none()
            }

            Message::AskDelete(id, name) => {
                self.modal = ModalState::ConfirmDelete {
                    account_id: id,
                    account_name: name,
                };
                Task::none()
            }

            Message::ConfirmDelete(id) => {
                self.modal = ModalState::None;
                if let Err(e) = self.session_mgr.delete_account(&id) {
                    self.show_toast(format!("Failed to delete: {e}"), true);
                } else {
                    self.refresh_state();
                    self.show_toast("Account profile deleted.", false);
                }
                Task::none()
            }

            Message::AskReimport(id, name) => {
                if !self.has_session {
                    self.show_toast(
                        "Riot Client is not logged in. Sign in first to snapshot settings.",
                        true,
                    );
                    return Task::none();
                }
                self.modal = ModalState::ConfirmReimport {
                    account_id: id,
                    account_name: name,
                };
                Task::none()
            }

            Message::ConfirmReimport(id) => {
                self.modal = ModalState::None;
                match self.session_mgr.update_account_session(&id) {
                    Ok(acc) => {
                        self.refresh_state();
                        self.show_toast(
                            format!("Updated settings & session for '{}'.", acc.name),
                            false,
                        );
                    }
                    Err(e) => self.show_toast(format!("Update failed: {e}"), true),
                }
                Task::none()
            }

            Message::AskNewLogin => {
                if !self.running_games.is_empty() {
                    self.show_toast(
                        format!(
                            "Blocked: {} is running. Finish your match first.",
                            self.running_games.join(", ")
                        ),
                        true,
                    );
                    return Task::none();
                }
                self.modal = ModalState::ConfirmNewLogin;
                Task::none()
            }

            Message::ConfirmNewLogin => {
                self.modal = ModalState::None;
                self.is_busy = true;
                let paths = self.session_mgr.paths.clone();
                Task::perform(
                    async move {
                        let mut mgr = SessionManager::with_paths(paths, false)
                            .map_err(|e| e.to_string())?;
                        mgr.prepare_new_login().map_err(|e| e.to_string())
                    },
                    Message::NewLoginPrepared,
                )
            }

            Message::NewLoginPrepared(res) => {
                self.is_busy = false;
                self.session_mgr.invalidate_session_cache();
                self.refresh_state();
                match res {
                    Ok(true) => self.show_toast(
                        "Clean Riot Client launched. Sign in with 'Stay signed in' checked!",
                        false,
                    ),
                    Ok(false) => self.show_toast(
                        "Session cleared, but RiotClientServices.exe was not found.",
                        true,
                    ),
                    Err(e) => self.show_toast(e, true),
                }
                Task::none()
            }

            Message::SwitchAccount(id) => {
                if !self.running_games.is_empty() {
                    self.show_toast(
                        format!(
                            "Blocked: {} is currently running!",
                            self.running_games.join(", ")
                        ),
                        true,
                    );
                    return Task::none();
                }
                let acc_name = self
                    .accounts
                    .iter()
                    .find(|a| a.id == id)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| "Account".to_string());

                self.is_busy = true;
                self.show_toast(format!("Switching to {acc_name}..."), false);
                let paths = self.session_mgr.paths.clone();
                let id_clone = id.clone();
                Task::perform(
                    async move {
                        let mut mgr = SessionManager::with_paths(paths, false)
                            .map_err(|e| e.to_string())?;
                        mgr.switch_to_account(&id_clone, None)
                            .map_err(|e| e.to_string())?;
                        Ok(acc_name)
                    },
                    Message::SwitchCompleted,
                )
            }

            Message::SwitchCompleted(res) => {
                self.is_busy = false;
                self.session_mgr.invalidate_session_cache();
                self.refresh_state();
                match res {
                    Ok(name) => {
                        self.show_toast(format!("Switched to {name}!"), false);
                        if self.session_mgr.settings.close_after_launch {
                            return window::get_latest()
                                .and_then(|id| window::change_mode(id, window::Mode::Hidden));
                        }
                    }
                    Err(e) => self.show_toast(format!("Switch failed: {e}"), true),
                }
                Task::none()
            }

            Message::TogglePin(id) => {
                if let Err(e) = self.session_mgr.toggle_pin_account(&id) {
                    self.show_toast(format!("Pin failed: {e}"), true);
                } else {
                    self.refresh_state();
                }
                Task::none()
            }

            Message::CloseModal => {
                self.modal = ModalState::None;
                Task::none()
            }

            Message::ModalNameChanged(v) => {
                match &mut self.modal {
                    ModalState::AddAccount { name, .. }
                    | ModalState::EditAccount { name, .. } => *name = v,
                    _ => {}
                }
                Task::none()
            }
            Message::ModalTagChanged(v) => {
                match &mut self.modal {
                    ModalState::AddAccount { tag, .. }
                    | ModalState::EditAccount { tag, .. } => *tag = v,
                    _ => {}
                }
                Task::none()
            }
            Message::ModalColorChanged(v) => {
                match &mut self.modal {
                    ModalState::AddAccount { color, .. }
                    | ModalState::EditAccount { color, .. } => *color = v,
                    _ => {}
                }
                Task::none()
            }
            Message::ModalNotesChanged(v) => {
                match &mut self.modal {
                    ModalState::AddAccount { notes, .. }
                    | ModalState::EditAccount { notes, .. } => *notes = v,
                    _ => {}
                }
                Task::none()
            }

            Message::SubmitAddAccount => {
                if let ModalState::AddAccount {
                    name,
                    tag,
                    color,
                    notes,
                } = self.modal.clone()
                {
                    let trimmed = name.trim().to_string();
                    if trimmed.is_empty() {
                        self.show_toast("Please enter an account name.", true);
                        return Task::none();
                    }
                    match self.session_mgr.save_current_account(
                        &trimmed,
                        &tag,
                        &color,
                        "riot_client",
                        "",
                        notes.trim(),
                    ) {
                        Ok(_) => {
                            self.modal = ModalState::None;
                            self.refresh_state();
                            self.show_toast(format!("Saved profile '{trimmed}'!"), false);
                        }
                        Err(e) => self.show_toast(format!("Save failed: {e}"), true),
                    }
                }
                Task::none()
            }

            Message::SubmitEditAccount => {
                if let ModalState::EditAccount {
                    mut account,
                    name,
                    tag,
                    color,
                    notes,
                    ..
                } = self.modal.clone()
                {
                    let trimmed = name.trim().to_string();
                    if trimmed.is_empty() {
                        self.show_toast("Account name cannot be empty.", true);
                        return Task::none();
                    }
                    account.name = trimmed.clone();
                    account.tag = tag;
                    account.color = color;
                    account.notes = notes.trim().to_string();
                    match self.session_mgr.update_account_metadata(&account) {
                        Ok(_) => {
                            self.modal = ModalState::None;
                            self.refresh_state();
                            self.show_toast(format!("Updated '{trimmed}'."), false);
                        }
                        Err(e) => self.show_toast(format!("Update failed: {e}"), true),
                    }
                }
                Task::none()
            }

            Message::ExportBackup => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("RiotLink_Backup.zip")
                    .add_filter("ZIP Archive", &["zip"])
                    .save_file()
                {
                    match self.session_mgr.export_accounts(&path) {
                        Ok(n) => self.show_toast(
                            format!("Exported {n} account(s) to {}", path.display()),
                            false,
                        ),
                        Err(e) => self.show_toast(format!("Export failed: {e}"), true),
                    }
                }
                Task::none()
            }

            Message::ImportBackup => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("ZIP Archive", &["zip"])
                    .pick_file()
                {
                    match self.session_mgr.import_accounts(&path) {
                        Ok(n) => {
                            self.refresh_state();
                            self.show_toast(format!("Imported {n} account(s) from backup!"), false);
                        }
                        Err(e) => self.show_toast(format!("Import failed: {e}"), true),
                    }
                }
                Task::none()
            }

            Message::BrowseRiotPath => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("RiotClientServices.exe", &["exe"])
                    .pick_file()
                {
                    self.draft_settings.riot_client_path = Some(path.to_string_lossy().to_string());
                }
                Task::none()
            }
            Message::RiotPathChanged(v) => {
                self.draft_settings.riot_client_path = if v.trim().is_empty() {
                    None
                } else {
                    Some(v)
                };
                Task::none()
            }
            Message::ToggleAutoLaunch(v) => {
                self.draft_settings.auto_launch = v;
                Task::none()
            }
            Message::ToggleCloseAfterLaunch(v) => {
                self.draft_settings.close_after_launch = v;
                Task::none()
            }
            Message::ToggleStartWithWindows(v) => {
                self.draft_settings.start_with_windows = v;
                Task::none()
            }
            Message::ToggleStartMinimized(v) => {
                self.draft_settings.start_minimized = v;
                Task::none()
            }
            Message::SaveSettings => {
                match self.session_mgr.save_settings(&self.draft_settings.clone(), true) {
                    Ok(_) => self.show_toast("Settings saved!", false),
                    Err(e) => self.show_toast(format!("Failed to save settings: {e}"), true),
                }
                Task::none()
            }

            Message::CheckUpdates => {
                self.checking_update = true;
                self.update_status = "Checking GitHub Releases...".to_string();
                Task::perform(
                    async { updater::check_for_updates() },
                    Message::UpdateChecked,
                )
            }

            Message::UpdateChecked(res) => {
                self.checking_update = false;
                match res {
                    Ok(Some(rel)) => {
                        self.update_status = format!("Update available: v{}", rel.version);
                        self.available_release = Some(rel);
                    }
                    Ok(None) => {
                        self.available_release = None;
                        self.update_status =
                            format!("You are up to date (v{}).", Config::APP_VERSION);
                    }
                    Err(e) => {
                        self.update_status = format!("Could not check updates: {e}");
                    }
                }
                Task::none()
            }

            Message::InstallUpdate => {
                let Some(rel) = self.available_release.clone() else {
                    return Task::none();
                };
                self.installing_update = true;
                self.update_status = format!("Downloading & verifying v{}...", rel.version);
                Task::perform(
                    async move { updater::download_verify_and_replace(&rel) },
                    Message::UpdateInstalled,
                )
            }

            Message::UpdateInstalled(res) => {
                self.installing_update = false;
                match res {
                    Ok(exe) => {
                        if let Err(e) = updater::relaunch_exe(&exe) {
                            self.show_toast(e, true);
                        }
                    }
                    Err(e) => {
                        self.update_status = format!("Update failed: {e}");
                        self.show_toast(format!("Update failed: {e}"), true);
                    }
                }
                Task::none()
            }

            Message::DismissToast => {
                self.toast = None;
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let titlebar = self.view_titlebar();
        let rail = self.view_rail();
        let main_body = match self.active_tab {
            NavTab::Accounts => self.view_accounts(),
            NavTab::Backups => self.view_backups(),
            NavTab::Settings => self.view_settings(),
            NavTab::Updates => self.view_updates(),
        };

        let content_row = row![
            rail,
            container(main_body)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([16, 20])
                .style(|_| container::Style {
                    background: Some(Background::Color(Palette::BG_DARK)),
                    ..Default::default()
                })
        ]
        .height(Length::Fill);

        let base = column![titlebar, content_row].height(Length::Fill);

        let mut layers: Vec<Element<'_, Message>> = vec![base.into()];

        if !matches!(self.modal, ModalState::None) {
            layers.push(self.view_modal());
        }

        if let Some(toast) = &self.toast {
            layers.push(self.view_toast(toast));
        }

        container(stack(layers))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Palette::BG_DARK)),
                border: Border {
                    color: Palette::CARD_BORDER,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            })
            .into()
    }

    fn view_titlebar(&self) -> Element<'_, Message> {
        let status_badge = if !self.running_games.is_empty() {
            let label = format!("IN MATCH: {}", self.running_games.join(", ").to_uppercase());
            container(
                row![
                    icons::icon(icons::ALERT, 13.0, Palette::WARNING),
                    text(label).size(11).font(bold_font()).color(Palette::WARNING),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([4, 10])
            .style(|_| container::Style {
                background: Some(Background::Color(Palette::WARNING_BG)),
                border: Border {
                    color: Palette::WARNING,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            })
        } else if self.is_riot_running {
            container(
                row![
                    container(horizontal_space().width(6).height(6)).style(|_| container::Style {
                        background: Some(Background::Color(Palette::SUCCESS)),
                        border: Border {
                            radius: 3.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                    text("RIOT CLIENT RUNNING")
                        .size(11)
                        .font(bold_font())
                        .color(Palette::SUCCESS),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([4, 10])
            .style(|_| container::Style {
                background: Some(Background::Color(Palette::SUCCESS_BG)),
                border: Border {
                    color: Palette::SUCCESS,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            })
        } else {
            container(
                row![
                    container(horizontal_space().width(6).height(6)).style(|_| container::Style {
                        background: Some(Background::Color(Palette::TEXT_MUTED)),
                        border: Border {
                            radius: 3.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                    text("RIOT CLIENT IDLE")
                        .size(11)
                        .font(bold_font())
                        .color(Palette::TEXT_MUTED),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([4, 10])
            .style(|_| container::Style {
                background: Some(Background::Color(Palette::SURFACE)),
                border: Border {
                    color: Palette::CARD_BORDER,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            })
        };

        let active_chip: Element<'_, Message> = if let Some(active_id) = &self.active_account_id {
            if let Some(acc) = self.accounts.iter().find(|a| &a.id == active_id) {
                let raw = if acc.username_hint.is_empty() {
                    &acc.name
                } else {
                    &acc.username_hint
                };
                let label = sanitize_display(raw);
                container(
                    text(format!("Active: {label}"))
                        .size(11)
                        .font(bold_font())
                        .color(Palette::ACCENT_CYAN),
                )
                .padding([4, 10])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgb8(11, 37, 42))),
                    border: Border {
                        color: Palette::ACCENT_CYAN,
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                })
                .into()
            } else {
                horizontal_space().width(0).into()
            }
        } else {
            horizontal_space().width(0).into()
        };

        let drag_zone = mouse_area(
            row![
                iced_image(self.logo_handle.clone()).width(22).height(22),
                text("RIOT LINK").size(14).font(bold_font()).color(Palette::TEXT_PRIMARY),
                text(format!("v{}", Config::APP_VERSION))
                    .size(11)
                    .color(Palette::TEXT_MUTED),
                horizontal_space().width(8),
                status_badge,
                active_chip,
                horizontal_space(),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        )
        .on_press(Message::DragWindow);

        let compact_btn = chrome_svg_button(
            if self.compact_mode {
                icons::EXPAND
            } else {
                icons::COMPACT
            },
            Palette::SURFACE_HOVER,
        )
        .on_press(Message::ToggleCompact);
        let min_btn = chrome_svg_button(icons::MINIMIZE, Palette::SURFACE_HOVER)
            .on_press(Message::MinimizeWindow);
        let close_btn =
            chrome_svg_button(icons::CLOSE, Palette::ACCENT_RED).on_press(Message::CloseToTray);

        container(
            row![drag_zone, compact_btn, min_btn, close_btn]
                .spacing(4)
                .align_y(Alignment::Center),
        )
        .height(44)
        .width(Length::Fill)
        .padding([0, 14])
        .style(|_| container::Style {
            background: Some(Background::Color(Palette::RAIL_BG)),
            border: Border {
                color: Palette::CARD_BORDER,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        })
        .into()
    }

    fn view_rail(&self) -> Element<'_, Message> {
        let nav_item = |tab: NavTab, icon_bytes: &'static [u8], label: &'static str| {
            let active = self.active_tab == tab;
            let icon_col = if active {
                Palette::ACCENT_CYAN
            } else {
                Palette::TEXT_SECONDARY
            };
            button(
                column![
                    icons::icon(icon_bytes, 18.0, icon_col),
                    text(label)
                        .size(11)
                        .color(if active {
                            Palette::TEXT_PRIMARY
                        } else {
                            Palette::TEXT_MUTED
                        })
                ]
                .spacing(4)
                .align_x(Alignment::Center),
            )
            .width(68)
            .height(58)
            .on_press(Message::SwitchTab(tab))
            .style(move |_, status| {
                let bg = if active {
                    Palette::SURFACE_HOVER
                } else if matches!(status, button::Status::Hovered) {
                    Palette::SURFACE
                } else {
                    Color::TRANSPARENT
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    text_color: icon_col,
                    border: Border {
                        color: if active {
                            Palette::ACCENT_CYAN
                        } else {
                            Color::TRANSPARENT
                        },
                        width: if active { 1.0 } else { 0.0 },
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                }
            })
        };

        let update_label = if self.available_release.is_some() {
            "Update!"
        } else {
            "Updates"
        };

        container(
            column![
                nav_item(NavTab::Accounts, icons::ACCOUNTS, "Accounts"),
                nav_item(NavTab::Backups, icons::BACKUPS, "Backups"),
                nav_item(NavTab::Settings, icons::SETTINGS, "Settings"),
                nav_item(NavTab::Updates, icons::REFRESH, update_label),
                vertical_space(),
                button(
                    container(icons::icon(icons::POWER, 17.0, Palette::TEXT_MUTED))
                        .center_x(Length::Fill)
                        .center_y(Length::Fill)
                )
                .width(50)
                .height(40)
                .on_press(Message::ExitApp)
                .style(|_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            Color::from_rgb8(69, 26, 26)
                        } else {
                            Color::TRANSPARENT
                        },
                    )),
                    text_color: Palette::TEXT_MUTED,
                    border: Border {
                        radius: 8.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            ]
            .spacing(8)
            .align_x(Alignment::Center)
            .padding([14, 8]),
        )
        .width(84)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(Palette::RAIL_BG)),
            border: Border {
                color: Palette::CARD_BORDER,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        })
        .into()
    }

    fn view_accounts(&self) -> Element<'_, Message> {
        // 0. Section Header
        let header_row = row![
            column![
                text("SAVED ACCOUNTS")
                    .size(16)
                    .font(bold_font())
                    .color(Palette::TEXT_PRIMARY),
                text("1-click switch between profiles or snapshot updated Riot Games settings.")
                    .size(12)
                    .color(Palette::TEXT_SECONDARY),
            ]
            .spacing(2),
            horizontal_space(),
            container(
                text(format!("{} Profiles", self.accounts.len()))
                    .size(11)
                    .font(bold_font())
                    .color(Palette::TEXT_SECONDARY),
            )
            .padding([4, 10])
            .style(|_| container::Style {
                background: Some(Background::Color(Palette::SURFACE)),
                border: Border {
                    color: Palette::CARD_BORDER,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            }),
        ]
        .align_y(Alignment::Center);

        // 1. Primary Action Bar
        let primary_left_btn: Element<'_, Message> = if let Some(active_id) = &self.active_account_id {
            let active_name = self
                .accounts
                .iter()
                .find(|a| &a.id == active_id)
                .map(|a| sanitize_display(&a.name))
                .unwrap_or_else(|| "Active".to_string());

            styled_icon_button(
                icons::REFRESH,
                format!("UPDATE SETTINGS ({})", active_name.to_uppercase()),
                Palette::SURFACE,
                Palette::SURFACE_HOVER,
                Palette::ACCENT_CYAN,
                Some(Palette::ACCENT_CYAN),
            )
            .height(40)
            .width(Length::Fill)
            .on_press(Message::AskReimport(active_id.clone(), active_name))
            .into()
        } else if self.has_session {
            styled_icon_button(
                icons::PLUS,
                "SAVE CURRENT ACCOUNT".to_string(),
                Palette::ACCENT_RED,
                Palette::ACCENT_RED_HOVER,
                Color::WHITE,
                None,
            )
            .height(40)
            .width(Length::Fill)
            .on_press(Message::OpenAddModal)
            .into()
        } else {
            styled_icon_button(
                icons::PLUS,
                "SAVE CURRENT ACCOUNT (Sign in to Riot first)".to_string(),
                Palette::CARD_BG,
                Palette::CARD_BG,
                Palette::TEXT_MUTED,
                Some(Palette::CARD_BORDER),
            )
            .height(40)
            .width(Length::Fill)
            .on_press(Message::OpenAddModal)
            .into()
        };

        let add_another_btn = styled_icon_button(
            icons::KEY,
            "LOG IN ANOTHER ACCOUNT".to_string(),
            Palette::SURFACE,
            Palette::SURFACE_HOVER,
            Palette::TEXT_PRIMARY,
            Some(Palette::CARD_BORDER),
        )
        .height(40)
        .width(Length::Fill)
        .on_press(Message::AskNewLogin);

        let action_bar = row![primary_left_btn, add_another_btn].spacing(10);

        // 2. Search + Tag Filter Pills
        let search = text_input("Search accounts or tags (Ctrl+K)...", &self.search_query)
            .id(self.search_input_id.clone())
            .on_input(Message::SearchChanged)
            .padding(9)
            .size(13)
            .width(Length::FillPortion(2))
            .style(|_, _| text_input::Style {
                background: Background::Color(Palette::SURFACE),
                border: Border {
                    color: Palette::CARD_BORDER,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                icon: Palette::TEXT_MUTED,
                placeholder: Palette::TEXT_MUTED,
                value: Palette::TEXT_PRIMARY,
                selection: Palette::ACCENT_CYAN,
            });

        let mut filter_pills = row![tag_filter_chip(
            "All",
            self.selected_tag_filter.is_none(),
            Message::FilterTag(None)
        )]
        .spacing(6);

        for tag in ["Main", "Alt", "Ranked", "Practice"] {
            let is_sel = self.selected_tag_filter.as_deref() == Some(tag);
            filter_pills = filter_pills.push(tag_filter_chip(
                tag,
                is_sel,
                Message::FilterTag(Some(tag.to_string())),
            ));
        }

        let search_row = row![search, filter_pills]
            .spacing(12)
            .align_y(Alignment::Center);

        // 3. Re-auth Alert Banner
        let reauth_names: Vec<String> = self
            .accounts
            .iter()
            .filter(|a| a.needs_reauth)
            .map(|a| format!("'{}'", a.name))
            .collect();

        let mut body_col = column![header_row, action_bar, search_row].spacing(12);

        if !reauth_names.is_empty() {
            let banner = container(
                row![
                    icons::icon(icons::ALERT, 15.0, Palette::WARNING),
                    text(format!(
                        "{} was logged out in Riot Client. Sign in with 'Stay signed in' and click Re-import on the card.",
                        reauth_names.join(", ")
                    ))
                    .size(12)
                    .color(Palette::WARNING),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([10, 14])
            .style(|_| container::Style {
                background: Some(Background::Color(Palette::WARNING_BG)),
                border: Border {
                    color: Color::from_rgb8(180, 83, 9),
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            });
            body_col = body_col.push(banner);
        }

        // 4. Filtered Accounts List or FTUE
        let q = self.search_query.to_lowercase();
        let filtered: Vec<&AccountProfile> = self
            .accounts
            .iter()
            .filter(|acc| {
                let matches_q = q.is_empty()
                    || acc.name.to_lowercase().contains(&q)
                    || acc.tag.to_lowercase().contains(&q)
                    || acc.username_hint.to_lowercase().contains(&q);
                let matches_tag = self
                    .selected_tag_filter
                    .as_deref()
                    .map_or(true, |t| acc.tag.eq_ignore_ascii_case(t));
                matches_q && matches_tag
            })
            .collect();

        if self.accounts.is_empty() {
            body_col = body_col.push(self.view_ftue());
        } else if filtered.is_empty() {
            body_col = body_col.push(
                container(
                    text("No saved accounts match your current filter.")
                        .size(13)
                        .color(Palette::TEXT_MUTED),
                )
                .width(Length::Fill)
                .padding(32)
                .center_x(Length::Fill),
            );
        } else {
            let mut list_col = column![].spacing(8);
            for acc in filtered {
                list_col = list_col.push(self.view_account_card(acc));
            }
            body_col = body_col.push(scrollable(list_col).height(Length::Fill));
        }

        body_col.height(Length::Fill).into()
    }

    fn view_ftue(&self) -> Element<'_, Message> {
        container(
            column![
                row![
                    icons::icon(icons::ACCOUNTS, 20.0, Palette::ACCENT_CYAN),
                    text("Welcome to Riot Link v2")
                        .size(18)
                        .font(bold_font())
                        .color(Palette::TEXT_PRIMARY),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                text("Instant native Rust account & settings switcher — zero game memory access.")
                    .size(12)
                    .color(Palette::TEXT_SECONDARY),
                container(
                    column![
                        text("1. Open the official Riot Client and sign in with 'Stay signed in' checked.").size(13).color(Palette::TEXT_PRIMARY),
                        text("2. Complete 2FA if prompted until you reach the Riot home screen.").size(13).color(Palette::TEXT_PRIMARY),
                        text("3. Click 'SAVE CURRENT ACCOUNT' above to snapshot your profile & game settings.").size(13).color(Palette::ACCENT_CYAN),
                    ]
                    .spacing(6)
                )
                .padding(14)
                .width(Length::Fill)
                .style(|_| container::Style {
                    background: Some(Background::Color(Palette::CARD_BG)),
                    border: Border {
                        color: Palette::CARD_BORDER,
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                }),
            ]
            .spacing(12)
            .align_x(Alignment::Start),
        )
        .width(Length::Fill)
        .padding(24)
        .style(|_| container::Style {
            background: Some(Background::Color(Palette::SURFACE)),
            border: Border {
                color: Palette::CARD_BORDER,
                width: 1.0,
                radius: 12.0.into(),
            },
            ..Default::default()
        })
        .into()
    }

    fn view_account_card<'a>(&'a self, acc: &'a AccountProfile) -> Element<'a, Message> {
        let is_active = self.active_account_id.as_deref() == Some(&acc.id) && !acc.needs_reauth;
        let accent = parse_hex_color(&acc.color);
        let initial = acc
            .name
            .chars()
            .next()
            .unwrap_or('R')
            .to_uppercase()
            .to_string();

        let avatar = container(text(initial).size(18).color(Color::WHITE))
            .width(44)
            .height(44)
            .center_x(44)
            .center_y(44)
            .style(move |_| container::Style {
                background: Some(Background::Color(accent)),
                border: Border {
                    radius: 10.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });

        let (tag_fg, tag_bg) = tag_colors(&acc.tag);
        let tag_pill = container(text(acc.tag.to_uppercase()).size(10).color(tag_fg))
            .padding([3, 7])
            .style(move |_| container::Style {
                background: Some(Background::Color(tag_bg)),
                border: Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });

        let mut title_row = row![
            text(sanitize_display(&acc.name))
                .size(15)
                .font(bold_font())
                .color(Palette::TEXT_PRIMARY),
            tag_pill,
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if acc.is_pinned {
            title_row = title_row.push(
                container(
                    row![
                        icons::icon(icons::PIN, 10.0, Palette::WARNING),
                        text("PINNED").size(10).font(bold_font()).color(Palette::WARNING),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([3, 7])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgb8(54, 38, 16))),
                    border: Border {
                        radius: 4.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            );
        }

        if acc.needs_reauth {
            title_row = title_row.push(
                container(
                    row![
                        icons::icon(icons::ALERT, 10.0, Palette::WARNING),
                        text("LOGGED OUT")
                            .size(10)
                            .font(bold_font())
                            .color(Palette::WARNING),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([3, 7])
                .style(|_| container::Style {
                    background: Some(Background::Color(Palette::WARNING_BG)),
                    border: Border {
                        radius: 4.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            );
        } else if is_active {
            title_row = title_row.push(
                container(
                    text("ACTIVE")
                        .size(10)
                        .font(bold_font())
                        .color(Palette::ACCENT_CYAN),
                )
                .padding([3, 7])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgb8(11, 37, 42))),
                    border: Border {
                        radius: 4.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            );
        }

        let clean_hint = sanitize_display(&acc.username_hint);
        let subtitle = if clean_hint.is_empty() {
            format!("Last used: {}", format_relative_time(acc.last_used.as_deref()))
        } else {
            format!(
                "{}  •  Last used: {}",
                clean_hint,
                format_relative_time(acc.last_used.as_deref())
            )
        };

        let mut info_col = column![title_row, text(subtitle).size(12).color(Palette::TEXT_SECONDARY)]
            .spacing(4)
            .width(Length::Fill);

        if !acc.notes.is_empty() {
            info_col = info_col.push(
                text(sanitize_display(&acc.notes))
                    .size(11)
                    .color(Palette::TEXT_MUTED),
            );
        }

        let primary_btn = if acc.needs_reauth {
            styled_button(
                "RE-LOGIN".to_string(),
                Color::from_rgb8(154, 52, 18),
                Color::from_rgb8(194, 65, 12),
                Color::WHITE,
                None,
            )
            .width(126)
            .height(34)
            .on_press(Message::SwitchAccount(acc.id.clone()))
        } else if is_active {
            styled_button(
                "OPEN RIOT".to_string(),
                Palette::ACCENT_CYAN,
                Palette::ACCENT_CYAN_HOVER,
                Color::BLACK,
                None,
            )
            .width(126)
            .height(34)
            .on_press(Message::SwitchAccount(acc.id.clone()))
        } else {
            styled_button(
                "SWITCH ACCOUNT".to_string(),
                Palette::ACCENT_RED,
                Palette::ACCENT_RED_HOVER,
                Color::WHITE,
                None,
            )
            .width(136)
            .height(34)
            .on_press(Message::SwitchAccount(acc.id.clone()))
        };

        let pin_btn = svg_action_btn(
            icons::PIN,
            if acc.is_pinned {
                Palette::WARNING
            } else {
                Palette::TEXT_SECONDARY
            },
            if acc.is_pinned {
                Color::from_rgb8(54, 38, 16)
            } else {
                Palette::SURFACE
            },
            if acc.is_pinned {
                Color::from_rgb8(180, 83, 9)
            } else {
                Palette::CARD_BORDER
            },
            Message::TogglePin(acc.id.clone()),
        );

        let edit_btn = svg_action_btn(
            icons::EDIT,
            Palette::TEXT_SECONDARY,
            Palette::SURFACE,
            Palette::CARD_BORDER,
            Message::OpenEditModal(acc.clone()),
        );

        let reimport_btn = svg_action_btn(
            icons::REFRESH,
            if is_active {
                Palette::SUCCESS
            } else {
                Palette::TEXT_SECONDARY
            },
            if is_active {
                Palette::SUCCESS_BG
            } else {
                Palette::SURFACE
            },
            if is_active {
                Palette::SUCCESS
            } else {
                Palette::CARD_BORDER
            },
            Message::AskReimport(acc.id.clone(), acc.name.clone()),
        );

        let del_btn = svg_action_btn(
            icons::TRASH,
            Color::from_rgb8(248, 113, 113),
            Palette::SURFACE,
            Palette::CARD_BORDER,
            Message::AskDelete(acc.id.clone(), acc.name.clone()),
        );

        let border_color = if is_active {
            Palette::ACCENT_CYAN
        } else {
            Palette::CARD_BORDER
        };

        let left_strip = container(horizontal_space().width(4).height(44)).style(move |_| {
            container::Style {
                background: Some(Background::Color(accent)),
                border: Border {
                    radius: 2.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        });

        container(
            row![
                left_strip,
                avatar,
                info_col,
                row![primary_btn, pin_btn, edit_btn, reimport_btn, del_btn]
                    .spacing(6)
                    .align_y(Alignment::Center)
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([12, 14])
        .style(move |_| container::Style {
            background: Some(Background::Color(Palette::CARD_BG)),
            border: Border {
                color: border_color,
                width: if is_active { 1.5 } else { 1.0 },
                radius: 10.0.into(),
            },
            ..Default::default()
        })
        .into()
    }

    fn view_backups(&self) -> Element<'_, Message> {
        column![
            text("PORTABLE BACKUPS & MIGRATION")
                .size(18)
                .color(Palette::TEXT_PRIMARY),
            text("Export your saved profiles, Riot Client settings, and preferences to a portable .zip archive, or restore them on another PC.")
                .size(13)
                .color(Palette::TEXT_SECONDARY),
            container(
                column![
                    text(format!("Saved Accounts: {}", self.accounts.len()))
                        .size(14)
                        .color(Palette::ACCENT_CYAN),
                    text(format!("Profile Storage: {}", self.session_mgr.paths.profiles_dir.display()))
                        .size(12)
                        .color(Palette::TEXT_MUTED),
                    row![
                        styled_icon_button(
                            icons::UPLOAD,
                            "Export Accounts (.zip)".to_string(),
                            Palette::ACCENT_CYAN,
                            Palette::ACCENT_CYAN_HOVER,
                            Color::BLACK,
                            None,
                        )
                        .height(38)
                        .on_press(Message::ExportBackup),
                        styled_icon_button(
                            icons::DOWNLOAD,
                            "Import Accounts (.zip)".to_string(),
                            Palette::SURFACE_HOVER,
                            Palette::CARD_BORDER,
                            Palette::TEXT_PRIMARY,
                            Some(Palette::CARD_BORDER),
                        )
                        .height(38)
                        .on_press(Message::ImportBackup),
                    ]
                    .spacing(12)
                ]
                .spacing(12)
            )
            .padding(20)
            .width(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Palette::SURFACE)),
                border: Border {
                    color: Palette::CARD_BORDER,
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..Default::default()
            })
        ]
        .spacing(14)
        .into()
    }

    fn view_settings(&self) -> Element<'_, Message> {
        let path_val = self
            .draft_settings
            .riot_client_path
            .as_deref()
            .unwrap_or("");

        column![
            text("APPLICATION SETTINGS")
                .size(18)
                .color(Palette::TEXT_PRIMARY),
            container(
                column![
                    text("RIOT CLIENT EXECUTABLE (RiotClientServices.exe)")
                        .size(11)
                        .color(Palette::TEXT_SECONDARY),
                    row![
                        text_input("Path to RiotClientServices.exe...", path_val)
                            .on_input(Message::RiotPathChanged)
                            .padding(8)
                            .width(Length::Fill),
                        styled_button(
                            "Browse...".to_string(),
                            Palette::SURFACE_HOVER,
                            Palette::CARD_BORDER,
                            Palette::TEXT_PRIMARY,
                            Some(Palette::CARD_BORDER),
                        )
                        .height(36)
                        .on_press(Message::BrowseRiotPath),
                    ]
                    .spacing(8),
                    checkbox(
                        "Automatically launch Riot Client after switching",
                        self.draft_settings.auto_launch
                    )
                    .on_toggle(Message::ToggleAutoLaunch),
                    checkbox(
                        "Minimize Riot Link to system tray after launching Riot Client",
                        self.draft_settings.close_after_launch
                    )
                    .on_toggle(Message::ToggleCloseAfterLaunch),
                    checkbox(
                        "Start Riot Link automatically with Windows",
                        self.draft_settings.start_with_windows
                    )
                    .on_toggle(Message::ToggleStartWithWindows),
                    checkbox(
                        "Start minimized to system tray on Windows startup",
                        self.draft_settings.start_minimized
                    )
                    .on_toggle(Message::ToggleStartMinimized),
                    row![
                        horizontal_space(),
                        styled_button(
                            "Save Settings".to_string(),
                            Palette::ACCENT_CYAN,
                            Palette::ACCENT_CYAN_HOVER,
                            Color::BLACK,
                            None,
                        )
                        .height(38)
                        .on_press(Message::SaveSettings)
                    ]
                ]
                .spacing(12)
            )
            .padding(20)
            .width(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Palette::SURFACE)),
                border: Border {
                    color: Palette::CARD_BORDER,
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..Default::default()
            })
        ]
        .spacing(14)
        .into()
    }

    fn view_updates(&self) -> Element<'_, Message> {
        let mut card = column![
            text(format!("Riot Link v{} (Native Rust + Iced)", Config::APP_VERSION))
                .size(16)
                .color(Palette::TEXT_PRIMARY),
            text(&self.update_status)
                .size(13)
                .color(Palette::TEXT_SECONDARY),
        ]
        .spacing(10);

        if let Some(rel) = &self.available_release {
            card = card.push(
                container(
                    column![
                        text(format!("Release Notes ({})", rel.tag))
                            .size(12)
                            .color(Palette::ACCENT_CYAN),
                        text(&rel.notes).size(12).color(Palette::TEXT_SECONDARY),
                    ]
                    .spacing(6),
                )
                .padding(12)
                .width(Length::Fill)
                .style(|_| container::Style {
                    background: Some(Background::Color(Palette::CARD_BG)),
                    border: Border {
                        color: Palette::CARD_BORDER,
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                }),
            );

            let install_btn = styled_icon_button(
                icons::DOWNLOAD,
                if self.installing_update {
                    "Installing Update...".to_string()
                } else {
                    format!("Download & Install v{}", rel.version)
                },
                Palette::SUCCESS,
                Palette::ACCENT_CYAN,
                Color::BLACK,
                None,
            )
            .height(38);

            card = card.push(if self.installing_update {
                install_btn
            } else {
                install_btn.on_press(Message::InstallUpdate)
            });
        } else {
            let check_btn = styled_icon_button(
                icons::REFRESH,
                if self.checking_update {
                    "Checking...".to_string()
                } else {
                    "Check for Updates".to_string()
                },
                Palette::SURFACE_HOVER,
                Palette::CARD_BORDER,
                Palette::TEXT_PRIMARY,
                Some(Palette::CARD_BORDER),
            )
            .height(36);

            card = card.push(if self.checking_update {
                check_btn
            } else {
                check_btn.on_press(Message::CheckUpdates)
            });
        }

        column![
            text("UPDATES & ABOUT").size(18).color(Palette::TEXT_PRIMARY),
            container(card)
                .padding(20)
                .width(Length::Fill)
                .style(|_| container::Style {
                    background: Some(Background::Color(Palette::SURFACE)),
                    border: Border {
                        color: Palette::CARD_BORDER,
                        width: 1.0,
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                }),
            text(format!(
                "Open Source (MIT) • Developed by {} • github.com/{}",
                Config::AUTHOR_NAME,
                Config::GITHUB_REPO
            ))
            .size(12)
            .color(Palette::TEXT_MUTED)
        ]
        .spacing(14)
        .into()
    }

    fn view_modal(&self) -> Element<'_, Message> {
        let dialog: Element<'_, Message> = match &self.modal {
            ModalState::None => horizontal_space().into(),
            ModalState::AddAccount {
                name,
                tag,
                color,
                notes,
            } => self.view_account_form_modal(
                "SAVE CURRENT ACCOUNT",
                name,
                tag,
                color,
                notes,
                false,
                None,
                Message::SubmitAddAccount,
            ),
            ModalState::EditAccount {
                account,
                name,
                tag,
                color,
                notes,
                is_active,
            } => self.view_account_form_modal(
                "EDIT ACCOUNT PROFILE",
                name,
                tag,
                color,
                notes,
                *is_active,
                Some((account.id.clone(), account.name.clone())),
                Message::SubmitEditAccount,
            ),
            ModalState::ConfirmDelete {
                account_id,
                account_name,
            } => confirm_modal(
                "Delete Account Profile",
                format!(
                    "Delete '{account_name}' from Riot Link?\n(Your actual Riot Games account is untouched.)"
                ),
                "Delete Profile",
                Palette::DANGER,
                Message::ConfirmDelete(account_id.clone()),
            ),
            ModalState::ConfirmReimport {
                account_id,
                account_name,
            } => confirm_modal(
                "Update / Re-import Riot Settings",
                format!(
                    "Snapshot the latest Riot Client settings, LoL/VALORANT/TFT configs, and session tokens on this PC into '{account_name}'?"
                ),
                "Re-import Settings",
                Palette::ACCENT_CYAN,
                Message::ConfirmReimport(account_id.clone()),
            ),
            ModalState::ConfirmNewLogin => confirm_modal(
                "Log In Another Account",
                "This closes Riot Client and opens a clean sign-in screen without invalidating your saved accounts.\nMake sure your current account is saved first!".to_string(),
                "Open Clean Sign-In",
                Palette::ACCENT_RED,
                Message::ConfirmNewLogin,
            ),
        };

        container(dialog)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.65))),
                ..Default::default()
            })
            .into()
    }

    fn view_account_form_modal<'a>(
        &'a self,
        title: &'a str,
        name: &'a str,
        tag: &'a str,
        color: &'a str,
        notes: &'a str,
        is_active: bool,
        reimport_target: Option<(String, String)>,
        submit_msg: Message,
    ) -> Element<'a, Message> {
        let tag_options: Vec<String> = TAG_OPTIONS.iter().map(|s| (*s).to_string()).collect();
        let selected_tag = Some(tag.to_string());

        let mut color_row = row![].spacing(8);
        for (hex, _) in AVATAR_COLORS {
            let c = parse_hex_color(hex);
            let is_sel = color.eq_ignore_ascii_case(hex);
            color_row = color_row.push(
                button(horizontal_space().width(22).height(22))
                    .width(26)
                    .height(26)
                    .on_press(Message::ModalColorChanged((*hex).to_string()))
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(c)),
                        border: Border {
                            color: if is_sel { Color::WHITE } else { Color::TRANSPARENT },
                            width: if is_sel { 2.0 } else { 0.0 },
                            radius: 13.0.into(),
                        },
                        ..Default::default()
                    }),
            );
        }

        let mut form = column![
            text(title).size(16).color(Palette::TEXT_PRIMARY),
            text("ACCOUNT NAME / LABEL").size(11).color(Palette::TEXT_SECONDARY),
            text_input("e.g. Main EUW", name)
                .on_input(Message::ModalNameChanged)
                .padding(8),
            text("TAG / CATEGORY").size(11).color(Palette::TEXT_SECONDARY),
            pick_list(tag_options, selected_tag, Message::ModalTagChanged).width(Length::Fill),
            text("NOTES (OPTIONAL)").size(11).color(Palette::TEXT_SECONDARY),
            text_input("e.g. Duo partner, Clash team...", notes)
                .on_input(Message::ModalNotesChanged)
                .padding(8),
            text("ACCENT COLOR").size(11).color(Palette::TEXT_SECONDARY),
            color_row,
        ]
        .spacing(8);

        if is_active {
            if let Some((id, acc_name)) = reimport_target {
                form = form.push(
                    container(
                        row![
                            text("Active account: snapshot latest Riot settings")
                                .size(12)
                                .color(Palette::SUCCESS)
                                .width(Length::Fill),
                            styled_icon_button(
                                icons::REFRESH,
                                "Re-import".to_string(),
                                Palette::SUCCESS_BG,
                                Palette::SUCCESS,
                                Color::WHITE,
                                Some(Palette::SUCCESS),
                            )
                            .height(30)
                            .on_press(Message::AskReimport(id, acc_name))
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding(10)
                    .width(Length::Fill)
                    .style(|_| container::Style {
                        background: Some(Background::Color(Palette::CARD_BG)),
                        border: Border {
                            color: Palette::SUCCESS,
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        ..Default::default()
                    }),
                );
            }
        }

        form = form.push(
            row![
                styled_button(
                    "Cancel".to_string(),
                    Palette::SURFACE_HOVER,
                    Palette::CARD_BORDER,
                    Palette::TEXT_SECONDARY,
                    None,
                )
                .height(36)
                .width(Length::Fill)
                .on_press(Message::CloseModal),
                styled_button(
                    "Save Profile".to_string(),
                    Palette::ACCENT_CYAN,
                    Palette::ACCENT_CYAN_HOVER,
                    Color::BLACK,
                    None,
                )
                .height(36)
                .width(Length::Fill)
                .on_press(submit_msg),
            ]
            .spacing(10),
        );

        container(form)
            .width(440)
            .padding(22)
            .style(|_| container::Style {
                background: Some(Background::Color(Palette::SURFACE)),
                border: Border {
                    color: Palette::CARD_BORDER,
                    width: 1.0,
                    radius: 12.0.into(),
                },
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.5),
                    offset: iced::Vector::new(0.0, 8.0),
                    blur_radius: 24.0,
                },
                ..Default::default()
            })
            .into()
    }

    fn view_toast<'a>(&'a self, toast: &'a Toast) -> Element<'a, Message> {
        let border_col = if toast.is_error {
            Palette::DANGER
        } else {
            Palette::ACCENT_CYAN
        };
        let bg_col = if toast.is_error {
            Color::from_rgb8(69, 26, 26)
        } else {
            Palette::SURFACE
        };

        container(
            container(
                row![
                    text(&toast.message)
                        .size(12)
                        .color(Palette::TEXT_PRIMARY)
                        .width(Length::Fill),
                    button(icons::icon(icons::CLOSE, 12.0, Palette::TEXT_MUTED))
                        .on_press(Message::DismissToast)
                        .style(|_, _| button::Style {
                            background: None,
                            ..Default::default()
                        })
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(360)
            .padding([10, 14])
            .style(move |_| container::Style {
                background: Some(Background::Color(bg_col)),
                border: Border {
                    color: border_col,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.4),
                    offset: iced::Vector::new(0.0, 4.0),
                    blur_radius: 12.0,
                },
                ..Default::default()
            }),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Bottom)
        .padding(18)
        .into()
    }
}

fn confirm_modal<'a>(
    title: &'a str,
    body: String,
    confirm_label: &'a str,
    confirm_bg: Color,
    confirm_msg: Message,
) -> Element<'a, Message> {
    container(
        column![
            text(title).size(16).color(Palette::TEXT_PRIMARY),
            text(body).size(13).color(Palette::TEXT_SECONDARY),
            row![
                styled_button(
                    "Cancel".to_string(),
                    Palette::SURFACE_HOVER,
                    Palette::CARD_BORDER,
                    Palette::TEXT_SECONDARY,
                    None,
                )
                .height(36)
                .width(Length::Fill)
                .on_press(Message::CloseModal),
                styled_button(
                    confirm_label.to_string(),
                    confirm_bg,
                    confirm_bg,
                    Color::BLACK,
                    None,
                )
                .height(36)
                .width(Length::Fill)
                .on_press(confirm_msg),
            ]
            .spacing(10)
        ]
        .spacing(14),
    )
    .width(420)
    .padding(22)
    .style(|_| container::Style {
        background: Some(Background::Color(Palette::SURFACE)),
        border: Border {
            color: Palette::CARD_BORDER,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    })
    .into()
}

fn bold_font() -> Font {
    Font {
        weight: font::Weight::Bold,
        ..Font::with_name("Segoe UI")
    }
}

fn sanitize_display(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(*c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}'))
        .collect::<String>()
        .trim()
        .to_string()
}

fn chrome_svg_button<'a>(icon_bytes: &'static [u8], hover_bg: Color) -> button::Button<'a, Message> {
    button(
        container(icons::icon(icon_bytes, 14.0, Palette::TEXT_SECONDARY))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(34)
    .height(28)
    .style(move |_, status| button::Style {
        background: Some(Background::Color(
            if matches!(status, button::Status::Hovered) {
                hover_bg
            } else {
                Color::TRANSPARENT
            },
        )),
        text_color: Palette::TEXT_PRIMARY,
        border: Border {
            radius: 6.0.into(),
            ..Default::default()
        },
        ..Default::default()
    })
}

fn styled_button<'a>(
    label: String,
    bg: Color,
    hover_bg: Color,
    fg: Color,
    border_col: Option<Color>,
) -> button::Button<'a, Message> {
    button(
        container(
            text(label)
                .size(12)
                .font(bold_font())
                .color(fg)
                .align_x(iced::alignment::Horizontal::Center),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill),
    )
    .padding([8, 14])
    .style(move |_, status| button::Style {
        background: Some(Background::Color(
            if matches!(status, button::Status::Hovered) {
                hover_bg
            } else {
                bg
            },
        )),
        text_color: fg,
        border: Border {
            color: border_col.unwrap_or(Color::TRANSPARENT),
            width: if border_col.is_some() { 1.0 } else { 0.0 },
            radius: 7.0.into(),
        },
        ..Default::default()
    })
}

fn styled_icon_button<'a>(
    icon_bytes: &'static [u8],
    label: String,
    bg: Color,
    hover_bg: Color,
    fg: Color,
    border_col: Option<Color>,
) -> button::Button<'a, Message> {
    button(
        container(
            row![
                icons::icon(icon_bytes, 14.0, fg),
                text(label).size(12).font(bold_font()).color(fg),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill),
    )
    .padding([8, 14])
    .style(move |_, status| button::Style {
        background: Some(Background::Color(
            if matches!(status, button::Status::Hovered) {
                hover_bg
            } else {
                bg
            },
        )),
        text_color: fg,
        border: Border {
            color: border_col.unwrap_or(Color::TRANSPARENT),
            width: if border_col.is_some() { 1.0 } else { 0.0 },
            radius: 7.0.into(),
        },
        ..Default::default()
    })
}

fn svg_action_btn<'a>(
    icon_bytes: &'static [u8],
    icon_color: Color,
    bg: Color,
    border_col: Color,
    msg: Message,
) -> button::Button<'a, Message> {
    button(
        container(icons::icon(icon_bytes, 15.0, icon_color))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(34)
    .height(34)
    .on_press(msg)
    .style(move |_, status| button::Style {
        background: Some(Background::Color(
            if matches!(status, button::Status::Hovered) {
                Palette::SURFACE_HOVER
            } else {
                bg
            },
        )),
        text_color: Palette::TEXT_PRIMARY,
        border: Border {
            color: border_col,
            width: 1.0,
            radius: 7.0.into(),
        },
        ..Default::default()
    })
}

fn tag_filter_chip<'a>(
    label: &'a str,
    selected: bool,
    msg: Message,
) -> button::Button<'a, Message> {
    button(text(label).size(11))
        .padding([5, 10])
        .on_press(msg)
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if selected {
                Palette::ACCENT_CYAN
            } else if matches!(status, button::Status::Hovered) {
                Palette::SURFACE_HOVER
            } else {
                Palette::SURFACE
            })),
            text_color: if selected {
                Color::BLACK
            } else {
                Palette::TEXT_SECONDARY
            },
            border: Border {
                color: if selected {
                    Palette::ACCENT_CYAN
                } else {
                    Palette::CARD_BORDER
                },
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        })
}

fn format_relative_time(ts: Option<&str>) -> String {
    let Some(s) = ts else {
        return "Never".to_string();
    };
    let Ok(dt) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
        .or_else(|_| DateTime::parse_from_rfc3339(s).map(|d| d.naive_local()))
    else {
        return "Recently".to_string();
    };

    let now = chrono::Local::now().naive_local();
    let diff = now.signed_duration_since(dt);
    if diff.num_minutes() < 1 {
        "Just now".to_string()
    } else if diff.num_hours() < 1 {
        format!("{}m ago", diff.num_minutes())
    } else if diff.num_days() < 1 {
        format!("{}h ago", diff.num_hours())
    } else {
        format!("{}d ago", diff.num_days())
    }
}
