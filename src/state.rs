//! Application state machine: what the user does, what the window shows, when to read from
//! Google, and how it all shuts down. What gets sent to Google is up to [`crate::outbox`].

use crate::backend::mock::MockBackend;
use crate::backend::oauth::{
    OAuthError, OAuthTokenBundle, bind_callback_listener, build_authorization_url,
    exchange_auth_code, generate_csrf_state, wait_for_oauth_callback,
};
use crate::backend::sdm::{SdmClient, SdmClientConfig};
use crate::backend::{BackendError, ThermostatBackend, send};
use crate::config::{
    AppConfig, DEFAULT_OAUTH_PORT, MAX_POLL_INTERVAL_SECS, MIN_POLL_INTERVAL_SECS, SecretStore,
    StoredSecrets,
};
use crate::domain::{
    EcoMode, FanTimerMode, SetpointCommand, TempUnit, TempUnitPreference, Thermostat,
    ThermostatMode, clamp_fan_duration_secs, clamp_range_for_unit, format_temp,
    snap_to_unit_step_c, step_temp_c,
};
use crate::limits::Ledger;
use crate::outbox::{Outbox, Outcome, Progress, Wish, is_transient};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use iced::{Task, clipboard};
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

/// Delay before authoritative state verification fetch after a write command succeeds.
pub const POST_WRITE_VERIFY_MS: u64 = 1_500;
/// Minimum polling interval when the Thermo window is unfocused.
pub const UNFOCUSED_POLL_FLOOR_SECS: u64 = 60;
/// How long an informational notice stays up before clearing itself.
pub const INFO_BANNER_SECS: i64 = 4;
/// Longest the window stays open, unasked, for a change on its way to the thermostat.
pub const CLOSE_FLUSH_MS: u64 = 3_000;

/// Setup pages linked from the connection guide.
pub const CLOUD_CONSOLE_URL: &str = "https://console.cloud.google.com/";
pub const SDM_API_URL: &str =
    "https://console.cloud.google.com/apis/library/smartdevicemanagement.googleapis.com";
pub const AUDIENCE_URL: &str = "https://console.cloud.google.com/auth/audience";
pub const CREDENTIALS_URL: &str = "https://console.cloud.google.com/apis/credentials";
pub const DEVICE_ACCESS_URL: &str = "https://console.nest.google.com/device-access/";

/// Active screen displayed in the Thermo window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Welcome,
    Onboarding,
    Main,
    Settings,
}

/// Which handle is being moved when adjusting temperature in `HEATCOOL` (Auto) mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialHandle {
    Single,
    Heat,
    Cool,
}

/// Marks when a fetch began, so a slow response can't overwrite newer local changes
/// or leak devices from a session the user has already left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchTicket {
    pub session: u64,
    pub epoch: u64,
}

/// Non-blocking notice displayed beneath the header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusBanner {
    pub kind: BannerKind,
    pub message: String,
    pub needs_reauth: bool,
    pub expires_at: Option<DateTime<Utc>>,
}

impl StatusBanner {
    fn new(kind: BannerKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            needs_reauth: false,
            expires_at: None,
        }
    }

    fn info(message: impl Into<String>) -> Self {
        Self {
            expires_at: Some(Utc::now() + ChronoDuration::seconds(INFO_BANNER_SECS)),
            ..Self::new(BannerKind::Info, message)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerKind {
    Info,
    RateLimit,
    Warning,
    Error,
}

/// Prompt displayed over the dial when the user adjusts temperature during `MANUAL_ECO`.
#[derive(Debug, Clone, PartialEq)]
pub struct EcoAdjustPrompt {
    pub device_id: String,
    pub command: SetpointCommand,
    pub summary: String,
}

/// How far along quitting is. Only an unsent change makes it more than one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    No,
    /// The last change is on its way.
    Sending,
    /// It has to wait, so the user chooses: wait, or quit without it.
    Asking,
    /// They chose to wait.
    Waiting,
}

/// Form fields for the guided Google SDM OAuth setup wizard.
#[derive(Debug, Clone)]
pub struct OnboardingForm {
    pub project_id: String,
    pub client_id: String,
    pub client_secret: String,
    pub oauth_port_input: String,
    pub checklist_expanded: bool,
    pub waiting_for_oauth: bool,
    pub active_auth_url: Option<String>,
    pub form_error: Option<String>,
    pub copied_feedback: Option<String>,
}

impl OnboardingForm {
    pub fn from_config(config: &AppConfig, client_secret: Option<String>) -> Self {
        Self {
            project_id: config.project_id.clone().unwrap_or_default(),
            client_id: config.client_id.clone().unwrap_or_default(),
            client_secret: client_secret.unwrap_or_default(),
            oauth_port_input: config.oauth_port.to_string(),
            checklist_expanded: false,
            waiting_for_oauth: false,
            active_auth_url: None,
            form_error: None,
            copied_feedback: None,
        }
    }

    pub fn parsed_port(&self) -> Result<u16, String> {
        let trimmed = self.oauth_port_input.trim();
        let port = trimmed
            .parse::<u16>()
            .map_err(|_| "Callback port must be a valid port number (1024–65535)".to_string())?;
        if port < 1024 {
            return Err("Callback port must be 1024 or higher (default: 8484)".to_string());
        }
        Ok(port)
    }

    pub fn redirect_uri_preview(&self) -> String {
        let port = self.parsed_port().unwrap_or(DEFAULT_OAUTH_PORT);
        format!("http://127.0.0.1:{port}/callback")
    }
}

/// Result of binding & initiating an ephemeral OAuth session.
#[derive(Debug, Clone)]
pub struct OAuthStarted {
    pub auth_url: String,
    pub browser_opened: bool,
}

/// All Iced messages driving Thermo.
#[derive(Debug, Clone)]
pub enum Message {
    // Lifecycle & periodic ticks
    Tick(DateTime<Utc>),
    WindowFocused(bool),
    CloseRequested,
    CloseDeadline,
    WaitThenQuit,
    QuitNow,
    FocusNext,
    FocusPrevious,
    KeyPressed {
        key: iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    },

    // Navigation & overlays
    GoToWelcome,
    GoToOnboarding,
    GoToMain,
    ToggleSettings,
    ToggleShortcuts,
    DismissOverlay,
    EnterDemoMode,
    ExitDemoMode,
    OpenUrl(&'static str),

    // Onboarding form & OAuth flow
    ProjectIdChanged(String),
    ClientIdChanged(String),
    ClientSecretChanged(String),
    OAuthPortChanged(String),
    ToggleSetupChecklist,
    CopyRedirectUri,
    CopyAuthUrl,
    StartOAuthSignIn,
    OAuthSessionReady(Result<OAuthStarted, String>),
    OAuthCompleted(Result<OAuthTokenBundle, OAuthError>),
    CancelOAuth,

    // Device loading & refresh
    RefreshNow,
    DevicesLoaded(FetchTicket, Result<Vec<Thermostat>, BackendError>),
    SingleDeviceLoaded(FetchTicket, Result<Thermostat, BackendError>),
    SelectDevice(String),

    // Dial & thermostat interactions
    NudgeTemperature {
        handle: DialHandle,
        steps: i32,
    },
    DialSetTemperature {
        handle: DialHandle,
        temp_c: f64,
    },
    /// The knob was let go.
    DialReleased,
    SelectHandle(DialHandle),
    /// The user may have stopped changing things.
    SendDue,
    PostWriteVerify(u64, String),
    CommandFinished {
        session: u64,
        device_id: String,
        result: Result<(), BackendError>,
    },
    SetMode(ThermostatMode),
    ToggleEco(bool),
    ConfirmExitEcoAndApply,
    DismissEcoPrompt,
    ToggleFanExpanded,
    StartFanTimer(u64),
    StopFanTimer,

    // Settings
    SetTempUnitPreference(TempUnitPreference),
    SetPollIntervalSecs(u64),
    SetAutoExitEco(bool),
    ReconnectGoogleNest,
    AskSignOut,
    CancelSignOut,
    SignOut,

    // Banners / clipboard
    DismissBanner,
}

/// Root application state owned by Iced.
pub struct AppState {
    pub screen: Screen,
    pub config: AppConfig,
    pub persist_config: bool,
    pub secret_store: Arc<dyn SecretStore>,
    pub backend: Option<Arc<dyn ThermostatBackend>>,
    pub devices: Vec<Thermostat>,
    pub selected_device_id: Option<String>,

    // Interaction & sync state
    pub now: DateTime<Utc>,
    pub window_focused: bool,
    pub is_loading: bool,
    pub is_syncing: bool,
    pub outbox: Outbox,
    /// Shares request counts with the `thermo` commands.
    ledger: Ledger,
    pub last_synced_at: Option<DateTime<Utc>>,
    /// Last time a poll was attempted, successful or not, so failures wait their turn too.
    pub last_attempt_at: Option<DateTime<Utc>>,
    /// Polling is pointless once Google has revoked the session; stop until reconnected.
    pub needs_reauth: bool,
    session: u64,
    pub closing: Closing,
    pub verify_generation: u64,
    pub verify_ms: u64,
    /// The rate-limit notice was dismissed; don't bring it back until the next one.
    limit_notice_dismissed: bool,

    // UI transient state
    pub onboarding: OnboardingForm,
    pub show_shortcuts: bool,
    pub confirm_sign_out: bool,
    /// Which bound − / + and the arrow keys move in Auto mode.
    pub auto_handle: DialHandle,
    pub fan_expanded: bool,
    pub eco_prompt: Option<EcoAdjustPrompt>,
    pub banner: Option<StatusBanner>,

    // Strict lifecycle cancellation tokens
    pub app_cancel: CancellationToken,
    pub oauth_cancel: Option<CancellationToken>,
}

impl Drop for AppState {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl AppState {
    /// Boot application state for either live SDM mode or `--demo` simulated mode.
    pub fn boot(
        demo_mode: bool,
        config: AppConfig,
        secret_store: Arc<dyn SecretStore>,
        persist_config: bool,
    ) -> (Self, Task<Message>) {
        let app_cancel = CancellationToken::new();
        let now = Utc::now();

        if demo_mode {
            let backend: Arc<dyn ThermostatBackend> = Arc::new(MockBackend::new_demo());
            let mut state = Self::new_base(
                Screen::Main,
                config,
                persist_config,
                secret_store,
                Some(backend),
                None,
                now,
                app_cancel,
            );
            let task = state.fetch_all_devices();
            return (state, task);
        }

        let (secrets, keyring_banner) = match secret_store.load_secrets() {
            Ok(s) => (s, None),
            Err(err) => (
                StoredSecrets::default(),
                Some(StatusBanner::new(BannerKind::Warning, err.to_string())),
            ),
        };

        let existing_secret = secrets.client_secret.clone();

        if config.has_sdm_identifiers() && secrets.is_authenticated() {
            let project_id = config.project_id.clone().unwrap_or_default();
            let client_id = config.client_id.clone().unwrap_or_default();
            match SdmClient::new(
                SdmClientConfig::new(project_id, client_id),
                secrets,
                secret_store.clone(),
            ) {
                Ok(client) => {
                    let backend: Arc<dyn ThermostatBackend> = Arc::new(client);
                    let mut state = Self::new_base(
                        Screen::Main,
                        config,
                        persist_config,
                        secret_store,
                        Some(backend),
                        existing_secret,
                        now,
                        app_cancel,
                    );
                    state.banner = keyring_banner;
                    state.ledger = Ledger::shared();
                    let task = state.fetch_all_devices();
                    return (state, task);
                }
                Err(err) => {
                    let mut state = Self::new_base(
                        Screen::Welcome,
                        config,
                        persist_config,
                        secret_store,
                        None,
                        existing_secret,
                        now,
                        app_cancel,
                    );
                    state.banner = Some(StatusBanner::new(BannerKind::Error, err.to_string()));
                    return (state, Task::none());
                }
            }
        }

        let mut state = Self::new_base(
            Screen::Welcome,
            config,
            persist_config,
            secret_store,
            None,
            existing_secret,
            now,
            app_cancel,
        );
        state.banner = keyring_banner;
        state.ledger = Ledger::shared();
        (state, Task::none())
    }

    #[allow(clippy::too_many_arguments)]
    fn new_base(
        screen: Screen,
        config: AppConfig,
        persist_config: bool,
        secret_store: Arc<dyn SecretStore>,
        backend: Option<Arc<dyn ThermostatBackend>>,
        existing_secret: Option<String>,
        now: DateTime<Utc>,
        app_cancel: CancellationToken,
    ) -> Self {
        let onboarding = OnboardingForm::from_config(&config, existing_secret);
        let selected_device_id = config.selected_device_id.clone();
        Self {
            screen,
            config,
            persist_config,
            secret_store,
            backend,
            devices: Vec::new(),
            selected_device_id,
            now,
            window_focused: true,
            is_loading: false,
            is_syncing: false,
            outbox: Outbox::default(),
            ledger: Ledger::private(),
            last_synced_at: None,
            last_attempt_at: None,
            needs_reauth: false,
            session: 0,
            closing: Closing::No,
            verify_generation: 0,
            verify_ms: POST_WRITE_VERIFY_MS,
            limit_notice_dismissed: false,
            onboarding,
            show_shortcuts: false,
            confirm_sign_out: false,
            auto_handle: DialHandle::Heat,
            fan_expanded: false,
            eco_prompt: None,
            banner: None,
            app_cancel,
            oauth_cancel: None,
        }
    }

    /// Cancels every background task and ephemeral local listener owned by Thermo.
    pub fn shutdown(&mut self) {
        if let Some(tok) = self.oauth_cancel.take() {
            tok.cancel();
        }
        self.app_cancel.cancel();
    }

    /// True when connected to the built-in simulated Demo Mode backend.
    pub fn is_demo(&self) -> bool {
        self.backend.as_ref().is_some_and(|b| b.is_demo())
    }

    /// Currently active thermostat (falling back to the first loaded device).
    pub fn active_thermostat(&self) -> Option<&Thermostat> {
        if let Some(id) = &self.selected_device_id
            && let Some(found) = self.devices.iter().find(|d| &d.id == id)
        {
            return Some(found);
        }
        self.devices.first()
    }

    /// Effective temperature display scale for the active thermostat.
    pub fn display_unit(&self) -> TempUnit {
        let device_scale = self
            .active_thermostat()
            .map(|t| t.device_temp_scale)
            .unwrap_or(TempUnit::Fahrenheit);
        self.config.temperature_unit.resolve(device_scale)
    }

    /// Adaptive background poll interval based on focus state (`30s` focused, `>= 60s` unfocused).
    pub fn effective_poll_interval_secs(&self) -> u64 {
        let configured = self
            .config
            .poll_interval_secs
            .clamp(MIN_POLL_INTERVAL_SECS, MAX_POLL_INTERVAL_SECS);
        if self.window_focused {
            configured
        } else {
            configured.max(UNFOCUSED_POLL_FLOOR_SECS)
        }
    }

    /// True while a change is on its way to the thermostat.
    pub fn is_saving(&self) -> bool {
        !self.outbox.is_idle()
    }

    /// What the header should say about the connection. Nothing, when all is well.
    pub fn status_label(&self) -> Option<String> {
        let progress = self
            .active_thermostat()
            .map_or(Progress::Saved, |t| self.outbox.progress(&t.id, self.now));
        match progress {
            Progress::Saving => Some("Saving…".to_string()),
            Progress::Waiting(secs) => Some(format!("Sending in {secs}s")),
            Progress::Saved if self.last_synced_at.is_some() => None,
            Progress::Saved if self.is_syncing => Some("Connecting…".to_string()),
            Progress::Saved => Some("Not connected".to_string()),
        }
    }

    /// True if a saved Google account is waiting behind Demo Mode.
    pub fn can_exit_demo(&self) -> bool {
        self.is_demo() && self.persist_config && self.config.has_sdm_identifiers()
    }

    fn home_screen(&self) -> Screen {
        if self.backend.is_some() {
            Screen::Main
        } else {
            Screen::Welcome
        }
    }

    fn close_sheets(&mut self) {
        self.show_shortcuts = false;
        self.fan_expanded = false;
        self.eco_prompt = None;
        self.confirm_sign_out = false;
    }

    /// Forgets everything tied to the current backend. Bumping `session` makes any response
    /// still in flight from it land as a no-op.
    fn reset_session(&mut self) {
        self.session = self.session.wrapping_add(1);
        self.devices.clear();
        self.outbox.clear();
        self.is_loading = false;
        self.is_syncing = false;
        self.last_synced_at = None;
        self.last_attempt_at = None;
        self.needs_reauth = false;
        self.banner = None;
        self.close_sheets();
    }

    /// The Auto bound closest to the room: the one doing the work, so the one worth adjusting.
    fn nearest_handle(&self) -> DialHandle {
        let Some(t) = self.active_thermostat() else {
            return DialHandle::Heat;
        };
        let to_heat = (t.ambient_temp_c - t.effective_heat_c()).abs();
        let to_cool = (t.ambient_temp_c - t.effective_cool_c()).abs();
        if to_cool < to_heat {
            DialHandle::Cool
        } else {
            DialHandle::Heat
        }
    }

    pub(crate) fn ticket(&self) -> FetchTicket {
        FetchTicket {
            session: self.session,
            epoch: self.outbox.epoch(),
        }
    }

    /// Sends any unsent change, then exits. A second request exits at once.
    fn begin_close(&mut self) -> Task<Message> {
        if self.closing != Closing::No || self.needs_reauth {
            return self.finish_close();
        }
        self.outbox.hurry();
        let send = self.send_due();
        self.closing = Closing::Sending;
        let next = self.continue_close();
        let deadline = Task::perform(
            tokio::time::sleep(Duration::from_millis(CLOSE_FLUSH_MS)),
            |()| Message::CloseDeadline,
        );
        Task::batch([send, next, deadline])
    }

    /// Exits once nothing is left to send, or asks if what's left has to wait.
    fn continue_close(&mut self) -> Task<Message> {
        if self.closing == Closing::No {
            return Task::none();
        }
        if self.outbox.is_idle() {
            return self.finish_close();
        }
        if self.closing == Closing::Sending && !self.outbox.is_sending() {
            self.close_sheets();
            self.closing = Closing::Asking;
        }
        Task::none()
    }

    fn finish_close(&mut self) -> Task<Message> {
        info!("Thermo shutting down cleanly");
        self.shutdown();
        iced::exit()
    }

    /// Main Iced `update` dispatcher.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick(now) => self.handle_tick(now),
            Message::WindowFocused(focused) => {
                self.window_focused = focused;
                Task::none()
            }
            Message::CloseRequested => self.begin_close(),
            Message::CloseDeadline if self.closing == Closing::Sending => self.finish_close(),
            Message::CloseDeadline => Task::none(),
            Message::WaitThenQuit => {
                self.closing = Closing::Waiting;
                self.continue_close()
            }
            Message::QuitNow => self.finish_close(),
            Message::FocusNext => iced::widget::operation::focus_next(),
            Message::FocusPrevious => iced::widget::operation::focus_previous(),
            Message::KeyPressed { key, modifiers } => self.handle_key_pressed(key, modifiers),

            // Navigation
            Message::GoToWelcome => {
                self.cancel_active_oauth();
                self.screen = Screen::Welcome;
                self.show_shortcuts = false;
                Task::none()
            }
            Message::GoToOnboarding => {
                self.onboarding.form_error = None;
                self.onboarding.copied_feedback = None;
                self.screen = Screen::Onboarding;
                self.show_shortcuts = false;
                Task::none()
            }
            Message::GoToMain => {
                if self.backend.is_some() {
                    self.cancel_active_oauth();
                    self.close_sheets();
                    self.screen = Screen::Main;
                }
                Task::none()
            }
            Message::ToggleSettings => {
                self.close_sheets();
                self.screen = if self.screen == Screen::Settings {
                    self.home_screen()
                } else {
                    Screen::Settings
                };
                Task::none()
            }
            Message::ToggleShortcuts => {
                let show = !self.show_shortcuts;
                self.close_sheets();
                self.show_shortcuts = show;
                Task::none()
            }
            Message::DismissOverlay => {
                if matches!(self.closing, Closing::Asking | Closing::Waiting) {
                    self.closing = Closing::No;
                } else if self.show_shortcuts
                    || self.fan_expanded
                    || self.eco_prompt.is_some()
                    || self.confirm_sign_out
                {
                    self.close_sheets();
                } else if self.screen == Screen::Onboarding && self.onboarding.waiting_for_oauth {
                    self.cancel_active_oauth();
                } else if matches!(self.screen, Screen::Settings | Screen::Onboarding) {
                    self.screen = self.home_screen();
                }
                Task::none()
            }
            Message::EnterDemoMode => {
                self.cancel_active_oauth();
                self.reset_session();
                self.backend = Some(Arc::new(MockBackend::new_demo()));
                self.selected_device_id = None;
                self.screen = Screen::Main;
                self.fetch_all_devices()
            }
            Message::ExitDemoMode => {
                if !self.can_exit_demo() {
                    return Task::none();
                }
                let (next, task) = Self::boot(
                    false,
                    self.config.clone(),
                    self.secret_store.clone(),
                    self.persist_config,
                );
                let session = self.session.wrapping_add(1);
                *self = next;
                // `boot` issued its first fetch under session 0; replace it with one of ours.
                drop(task);
                self.session = session;
                self.fetch_all_devices()
            }
            Message::OpenUrl(url) => {
                if let Err(err) = open::that_detached(url) {
                    warn!("Could not open browser: {err}");
                    self.onboarding.form_error =
                        Some(format!("Couldn’t open your browser. Visit {url}"));
                }
                Task::none()
            }

            // Onboarding form
            Message::ProjectIdChanged(val) => {
                self.onboarding.project_id = val;
                self.onboarding.form_error = None;
                Task::none()
            }
            Message::ClientIdChanged(val) => {
                self.onboarding.client_id = val;
                self.onboarding.form_error = None;
                Task::none()
            }
            Message::ClientSecretChanged(val) => {
                self.onboarding.client_secret = val;
                self.onboarding.form_error = None;
                Task::none()
            }
            Message::OAuthPortChanged(val) => {
                self.onboarding.oauth_port_input = val;
                self.onboarding.form_error = None;
                Task::none()
            }
            Message::ToggleSetupChecklist => {
                self.onboarding.checklist_expanded = !self.onboarding.checklist_expanded;
                Task::none()
            }
            Message::CopyRedirectUri => {
                let uri = self.onboarding.redirect_uri_preview();
                self.onboarding.copied_feedback = Some("Redirect address copied".to_string());
                clipboard::write(uri)
            }
            Message::CopyAuthUrl => {
                if let Some(url) = self.onboarding.active_auth_url.clone() {
                    self.onboarding.copied_feedback = Some("Sign-in link copied".to_string());
                    return clipboard::write(url);
                }
                Task::none()
            }
            Message::StartOAuthSignIn => self.start_oauth_flow(),
            Message::OAuthSessionReady(res) => match res {
                Ok(started) => {
                    self.onboarding.active_auth_url = Some(started.auth_url);
                    if !started.browser_opened {
                        self.onboarding.form_error = Some(
                            "Couldn’t open your browser. Copy the link below and open it yourself."
                                .to_string(),
                        );
                    }
                    Task::none()
                }
                Err(err) => {
                    self.onboarding.waiting_for_oauth = false;
                    self.onboarding.active_auth_url = None;
                    self.onboarding.form_error = Some(err);
                    Task::none()
                }
            },
            Message::OAuthCompleted(res) => self.handle_oauth_completed(res),
            Message::CancelOAuth => {
                self.cancel_active_oauth();
                Task::none()
            }

            // Refresh & device selection
            Message::RefreshNow => {
                if self.backend.is_none() || self.is_syncing {
                    return Task::none();
                }
                let wait = self.outbox.limits.lists.wait(Utc::now());
                if wait > ChronoDuration::zero() {
                    let secs = wait.num_seconds() + 1;
                    self.banner = Some(StatusBanner::info(format!(
                        "That’s as often as Google allows. You can refresh again in {secs}s."
                    )));
                    return Task::none();
                }
                self.fetch_all_devices()
            }
            Message::DevicesLoaded(ticket, res) => self.handle_devices_loaded(ticket, res),
            Message::SingleDeviceLoaded(ticket, res) => {
                self.handle_single_device_loaded(ticket, res)
            }
            Message::SelectDevice(device_id) => {
                self.close_sheets();
                self.selected_device_id = Some(device_id.clone());
                self.auto_handle = self.nearest_handle();
                if !self.is_demo() {
                    self.config.selected_device_id = Some(device_id);
                    self.save_config_quietly();
                }
                Task::none()
            }

            // Dial & thermostat interactions
            Message::NudgeTemperature { handle, steps } => {
                self.handle_temperature_nudge(handle, steps)
            }
            Message::DialSetTemperature { handle, temp_c } => {
                self.handle_dial_set_temperature(handle, temp_c)
            }
            Message::SelectHandle(handle) => {
                self.auto_handle = handle;
                Task::none()
            }
            Message::DialReleased => {
                self.outbox.release(Utc::now());
                self.send_after_quiet()
            }
            Message::SendDue => self.send_due(),
            Message::PostWriteVerify(generation, device_id) => {
                if generation != self.verify_generation
                    || self.is_saving()
                    || !self.outbox.limits.lists.is_ready(Utc::now())
                {
                    return Task::none();
                }
                self.fetch_single_device(device_id)
            }
            Message::CommandFinished {
                session,
                device_id,
                result,
            } => {
                if session != self.session {
                    return Task::none();
                }
                self.handle_command_finished(device_id, result)
            }
            Message::SetMode(mode) => self.handle_set_mode(mode),
            Message::ToggleEco(enable) => self.handle_toggle_eco(enable),
            Message::ConfirmExitEcoAndApply => self.handle_confirm_exit_eco_and_apply(),
            Message::DismissEcoPrompt => {
                self.eco_prompt = None;
                Task::none()
            }
            Message::ToggleFanExpanded => {
                let available = self
                    .active_thermostat()
                    .is_some_and(|t| t.is_online() && t.fan.is_some());
                let show = available && !self.fan_expanded;
                self.close_sheets();
                self.fan_expanded = show;
                Task::none()
            }
            Message::StartFanTimer(secs) => self.handle_fan(Some(secs)),
            Message::StopFanTimer => self.handle_fan(None),

            // Settings
            Message::SetTempUnitPreference(pref) => {
                self.config.temperature_unit = pref;
                self.save_config_quietly();
                Task::none()
            }
            Message::SetPollIntervalSecs(secs) => {
                self.config.poll_interval_secs =
                    secs.clamp(MIN_POLL_INTERVAL_SECS, MAX_POLL_INTERVAL_SECS);
                self.save_config_quietly();
                Task::none()
            }
            Message::SetAutoExitEco(enabled) => {
                self.config.auto_exit_eco_on_temp_adjust = enabled;
                self.save_config_quietly();
                Task::none()
            }
            Message::ReconnectGoogleNest => {
                self.cancel_active_oauth();
                let secret = self
                    .secret_store
                    .load_secrets()
                    .ok()
                    .and_then(|s| s.client_secret);
                self.onboarding = OnboardingForm::from_config(&self.config, secret);
                self.close_sheets();
                self.screen = Screen::Onboarding;
                Task::none()
            }
            Message::AskSignOut => {
                self.confirm_sign_out = true;
                Task::none()
            }
            Message::CancelSignOut => {
                self.confirm_sign_out = false;
                Task::none()
            }
            Message::SignOut => self.handle_sign_out(),

            Message::DismissBanner => {
                self.limit_notice_dismissed |= self
                    .banner
                    .as_ref()
                    .is_some_and(|b| b.kind == BannerKind::RateLimit);
                self.banner = None;
                Task::none()
            }
        }
    }

    fn handle_tick(&mut self, now: DateTime<Utc>) -> Task<Message> {
        self.now = now;

        if self
            .banner
            .as_ref()
            .is_some_and(|b| b.expires_at.is_some_and(|at| at <= now))
        {
            self.banner = None;
        }

        // Expire any local fan countdown cleanly and request a confirmation sync.
        let mut fan_just_expired = None;
        for device in &mut self.devices {
            if let Some(fan) = &mut device.fan
                && fan.timer_mode.is_on()
                && fan.timer_timeout.is_some_and(|t| t <= now)
            {
                fan.timer_mode = FanTimerMode::Off;
                fan.timer_timeout = None;
                self.outbox.fan_finished(&device.id);
                fan_just_expired = Some(device.id.clone());
            }
        }

        let gave_up = self.outbox.give_up(now);
        if !gave_up.is_empty() {
            self.show_all();
            self.closing = Closing::No;
            self.banner = Some(StatusBanner::new(
                BannerKind::Warning,
                "Your last change couldn’t be sent for 5 minutes, so it was cancelled.",
            ));
        }
        let send = self.send_due();
        self.update_limit_notice(now);
        Task::batch([
            send,
            self.continue_close(),
            self.refresh_if_due(now, fan_just_expired),
        ])
    }

    /// Reads from Google when it's time, but never while a change is still on its way: the answer
    /// would be out of date.
    fn refresh_if_due(&mut self, now: DateTime<Utc>, fan_expired: Option<String>) -> Task<Message> {
        if self.backend.is_none()
            || self.is_syncing
            || self.is_saving()
            || self.needs_reauth
            || !self.outbox.limits.lists.is_ready(now)
        {
            return Task::none();
        }
        if let Some(id) = fan_expired {
            return self.fetch_single_device(id);
        }
        let Some(last) = self.last_attempt_at else {
            return Task::none();
        };
        let elapsed = now.signed_duration_since(last).num_seconds();
        let due = elapsed >= self.effective_poll_interval_secs() as i64;
        if self.screen == Screen::Main && (due || self.outbox.limits.lists.is_backing_off()) {
            return self.fetch_all_devices();
        }
        Task::none()
    }

    fn start_oauth_flow(&mut self) -> Task<Message> {
        let project_id = self.onboarding.project_id.trim().to_string();
        let client_id = self.onboarding.client_id.trim().to_string();
        let client_secret = self.onboarding.client_secret.trim().to_string();

        if project_id.is_empty() {
            self.onboarding.form_error =
                Some("Enter your Device Access Project ID (UUID).".to_string());
            return Task::none();
        }
        if client_id.is_empty() {
            self.onboarding.form_error = Some("Enter your OAuth 2.0 Client ID.".to_string());
            return Task::none();
        }
        if client_secret.is_empty() {
            self.onboarding.form_error = Some("Enter your OAuth 2.0 Client Secret.".to_string());
            return Task::none();
        }

        let port = match self.onboarding.parsed_port() {
            Ok(p) => p,
            Err(e) => {
                self.onboarding.form_error = Some(e);
                return Task::none();
            }
        };

        let state_nonce = match generate_csrf_state() {
            Ok(s) => s,
            Err(e) => {
                self.onboarding.form_error = Some(e.to_string());
                return Task::none();
            }
        };

        let redirect_uri = format!("http://127.0.0.1:{port}/callback");
        let auth_url =
            match build_authorization_url(&project_id, &client_id, &redirect_uri, &state_nonce) {
                Ok(u) => u,
                Err(e) => {
                    self.onboarding.form_error = Some(e.to_string());
                    return Task::none();
                }
            };

        // Persist non-secret config identifiers immediately.
        self.config.project_id = Some(project_id);
        self.config.client_id = Some(client_id.clone());
        self.config.oauth_port = port;
        self.save_config_quietly();

        // Cancel any previous OAuth listener before binding a fresh one.
        self.cancel_active_oauth();
        let oauth_cancel = self.app_cancel.child_token();
        self.oauth_cancel = Some(oauth_cancel.clone());

        self.onboarding.waiting_for_oauth = true;
        self.onboarding.form_error = None;
        self.onboarding.copied_feedback = None;
        self.onboarding.active_auth_url = Some(auth_url.clone());

        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<Result<OAuthStarted, String>>();

        let ready_task = Task::perform(
            async move {
                ready_rx
                    .await
                    .unwrap_or_else(|_| Err("OAuth startup cancelled".to_string()))
            },
            Message::OAuthSessionReady,
        );

        let flow_task = Task::perform(
            async move {
                let (listener, _bound) = match bind_callback_listener(port).await {
                    Ok(ok) => ok,
                    Err(err) => {
                        let _ = ready_tx.send(Err(err.to_string()));
                        return Err(err);
                    }
                };

                let browser_opened = open::that_detached(&auth_url).is_ok();
                let _ = ready_tx.send(Ok(OAuthStarted {
                    auth_url,
                    browser_opened,
                }));

                let code = wait_for_oauth_callback(listener, state_nonce, oauth_cancel).await?;
                exchange_auth_code(&client_id, &client_secret, &code, &redirect_uri).await
            },
            Message::OAuthCompleted,
        );

        Task::batch([ready_task, flow_task])
    }

    fn handle_oauth_completed(
        &mut self,
        result: Result<OAuthTokenBundle, OAuthError>,
    ) -> Task<Message> {
        // Cancelling already reset the form, and a newer attempt may be running by now.
        if matches!(result, Err(OAuthError::Cancelled)) {
            return Task::none();
        }
        self.onboarding.waiting_for_oauth = false;
        self.oauth_cancel = None;

        match result {
            Ok(tokens) => {
                let secrets = StoredSecrets {
                    client_secret: Some(self.onboarding.client_secret.trim().to_string()),
                    access_token: Some(tokens.access_token),
                    refresh_token: tokens.refresh_token,
                    token_expiry: Some(tokens.expires_at),
                };

                if let Err(err) = self.secret_store.save_secrets(&secrets) {
                    self.onboarding.form_error = Some(err.to_string());
                    return Task::none();
                }

                let project_id = self.config.project_id.clone().unwrap_or_default();
                let client_id = self.config.client_id.clone().unwrap_or_default();

                match SdmClient::new(
                    SdmClientConfig::new(project_id, client_id),
                    secrets,
                    self.secret_store.clone(),
                ) {
                    Ok(client) => {
                        self.reset_session();
                        self.backend = Some(Arc::new(client));
                        self.selected_device_id = self.config.selected_device_id.clone();
                        self.onboarding.active_auth_url = None;
                        self.onboarding.form_error = None;
                        self.banner = Some(StatusBanner::info("Connected to Google Nest"));
                        self.screen = Screen::Main;
                        self.fetch_all_devices()
                    }
                    Err(err) => {
                        self.onboarding.form_error = Some(err.to_string());
                        Task::none()
                    }
                }
            }
            Err(err) => {
                self.onboarding.form_error = Some(err.to_string());
                Task::none()
            }
        }
    }

    fn cancel_active_oauth(&mut self) {
        if let Some(tok) = self.oauth_cancel.take() {
            tok.cancel();
        }
        self.onboarding.waiting_for_oauth = false;
        self.onboarding.active_auth_url = None;
    }

    fn fetch_all_devices(&mut self) -> Task<Message> {
        let Some(backend) = self.backend.clone() else {
            return Task::none();
        };
        if self.devices.is_empty() {
            self.is_loading = true;
        }
        self.is_syncing = true;
        self.last_attempt_at = Some(Utc::now());
        self.with_limits(|outbox| outbox.limits.lists.record(Utc::now()));
        let ticket = self.ticket();
        let cancel = self.app_cancel.clone();

        Task::perform(
            async move {
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => Err(BackendError::Network("Cancelled".to_string())),
                    res = backend.list_devices() => res,
                }
            },
            move |res| Message::DevicesLoaded(ticket, res),
        )
    }

    fn fetch_single_device(&mut self, device_id: String) -> Task<Message> {
        let Some(backend) = self.backend.clone() else {
            return Task::none();
        };
        self.is_syncing = true;
        self.last_attempt_at = Some(Utc::now());
        self.with_limits(|outbox| outbox.limits.gets.record(Utc::now()));
        let ticket = self.ticket();
        let cancel = self.app_cancel.clone();

        Task::perform(
            async move {
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => Err(BackendError::Network("Cancelled".to_string())),
                    res = backend.get_device(&device_id) => res,
                }
            },
            move |res| Message::SingleDeviceLoaded(ticket, res),
        )
    }

    fn handle_devices_loaded(
        &mut self,
        ticket: FetchTicket,
        result: Result<Vec<Thermostat>, BackendError>,
    ) -> Task<Message> {
        if ticket.session != self.session {
            return Task::none();
        }
        self.is_loading = false;
        self.is_syncing = false;

        match result {
            Ok(devices) => {
                let now = Utc::now();
                self.last_synced_at = Some(now);
                self.with_limits(|outbox| outbox.limits.lists.succeeded());
                self.clear_problem();

                // Preserve selected device if still present, otherwise pick first.
                let selected_exists = self
                    .selected_device_id
                    .as_ref()
                    .is_some_and(|id| devices.iter().any(|d| &d.id == id));

                if !selected_exists {
                    self.selected_device_id = devices.first().map(|d| d.id.clone());
                }
                self.outbox.retain(|id| devices.iter().any(|d| d.id == id));
                self.devices = devices
                    .into_iter()
                    .map(|d| self.outbox.confirm(d, ticket.epoch, now))
                    .collect();
                if !selected_exists {
                    self.auto_handle = self.nearest_handle();
                }
                Task::none()
            }
            Err(err) => {
                self.refresh_failed(err);
                Task::none()
            }
        }
    }

    fn handle_single_device_loaded(
        &mut self,
        ticket: FetchTicket,
        result: Result<Thermostat, BackendError>,
    ) -> Task<Message> {
        if ticket.session != self.session {
            return Task::none();
        }
        self.is_syncing = false;

        match result {
            Ok(updated) => {
                let now = Utc::now();
                self.last_synced_at = Some(now);
                self.with_limits(|outbox| outbox.limits.lists.succeeded());
                self.clear_problem();
                let updated = self.outbox.confirm(updated, ticket.epoch, now);
                if let Some(existing) = self.devices.iter_mut().find(|d| d.id == updated.id) {
                    *existing = updated;
                } else {
                    self.devices.push(updated);
                }
                Task::none()
            }
            Err(err) => {
                self.refresh_failed(err);
                Task::none()
            }
        }
    }

    fn handle_temperature_nudge(&mut self, handle: DialHandle, steps: i32) -> Task<Message> {
        let unit = self.display_unit();
        self.adjust_target(handle, false, |current| step_temp_c(current, unit, steps))
    }

    fn handle_dial_set_temperature(
        &mut self,
        handle: DialHandle,
        raw_temp_c: f64,
    ) -> Task<Message> {
        let unit = self.display_unit();
        if handle != DialHandle::Single {
            self.auto_handle = handle;
        }
        self.adjust_target(handle, true, |_| snap_to_unit_step_c(raw_temp_c, unit))
    }

    /// Moves one target of the active thermostat to `next(current)`, keeping Auto's bounds apart.
    /// `held` means the knob is still in hand.
    fn adjust_target(
        &mut self,
        handle: DialHandle,
        held: bool,
        next: impl FnOnce(f64) -> f64,
    ) -> Task<Message> {
        let unit = self.display_unit();
        let Some(mut tstat) = self.active_thermostat().cloned() else {
            return Task::none();
        };
        if !tstat.is_online() || tstat.mode == ThermostatMode::Off {
            return Task::none();
        }
        // Keep building on the temperature the Eco prompt is already offering.
        if let Some(prompt) = &self.eco_prompt
            && prompt.device_id == tstat.id
        {
            tstat.apply_setpoint(prompt.command);
        }

        let (heat, cool) = (tstat.effective_heat_c(), tstat.effective_cool_c());
        let (command, summary, changed) = match tstat.mode {
            ThermostatMode::Heat => {
                let target = next(heat);
                (
                    SetpointCommand::Heat(target),
                    format_temp(target, unit),
                    differs(target, heat),
                )
            }
            ThermostatMode::Cool => {
                let target = next(cool);
                (
                    SetpointCommand::Cool(target),
                    format_temp(target, unit),
                    differs(target, cool),
                )
            }
            ThermostatMode::HeatCool => {
                let (h, c) = if handle == DialHandle::Cool {
                    clamp_range_for_unit(heat, next(cool), unit, false)
                } else {
                    clamp_range_for_unit(next(heat), cool, unit, true)
                };
                (
                    SetpointCommand::Range {
                        heat_celsius: h,
                        cool_celsius: c,
                    },
                    format!("{} – {}", format_temp(h, unit), format_temp(c, unit)),
                    differs(h, heat) || differs(c, cool),
                )
            }
            ThermostatMode::Off => return Task::none(),
        };

        if !changed && !tstat.is_eco_active() {
            return Task::none();
        }
        self.request_setpoint_change(tstat, command, summary, held)
    }

    fn request_setpoint_change(
        &mut self,
        tstat: Thermostat,
        command: SetpointCommand,
        summary: String,
        held: bool,
    ) -> Task<Message> {
        if tstat.is_eco_active() {
            if self.config.auto_exit_eco_on_temp_adjust {
                return self.exit_eco_and_apply(tstat.id, command);
            }
            self.close_sheets();
            self.eco_prompt = Some(EcoAdjustPrompt {
                device_id: tstat.id,
                command,
                summary,
            });
            return Task::none();
        }

        self.eco_prompt = None;
        self.change(&tstat.id, held, |wish| wish.target(command))
    }

    /// Shows a change at once and leaves the outbox to send it when the user is done.
    fn change(&mut self, id: &str, held: bool, change: impl FnOnce(&mut Wish)) -> Task<Message> {
        let Some(device) = self.devices.iter().find(|d| d.id == id) else {
            return Task::none();
        };
        self.outbox.change(device, Utc::now(), held, change);
        self.show_all();
        if held {
            return Task::none();
        }
        self.send_after_quiet()
    }

    /// Uses the outbox with request counts that are current across processes. The demo has nobody
    /// to share with.
    fn with_limits<T>(&mut self, act: impl FnOnce(&mut Outbox) -> T) -> T {
        if self.is_demo() {
            return act(&mut self.outbox);
        }
        let entry = self.ledger.open(&mut self.outbox.limits);
        let result = act(&mut self.outbox);
        entry.save(&self.outbox.limits);
        result
    }

    /// Redraws every thermostat from what is confirmed and what is wished for.
    fn show_all(&mut self) {
        for device in &mut self.devices {
            if let Some(shown) = self.outbox.shown(&device.id) {
                *device = shown;
            }
        }
    }

    fn send_after_quiet(&self) -> Task<Message> {
        // A hair longer, so rounding can't make it look early.
        let quiet = self.outbox.quiet + ChronoDuration::milliseconds(5);
        let delay = quiet.to_std().unwrap_or_default();
        let cancel = self.app_cancel.clone();
        Task::future(async move {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => {}
                _ = tokio::time::sleep(delay) => {}
            }
            Message::SendDue
        })
    }

    /// Sends whatever the outbox says may go now.
    fn send_due(&mut self) -> Task<Message> {
        if self.needs_reauth || self.app_cancel.is_cancelled() {
            return Task::none();
        }
        let Some(backend) = self.backend.clone() else {
            return Task::none();
        };
        let due = self.with_limits(|outbox| outbox.take_due(Utc::now()));
        self.show_all();
        let session = self.session;
        Task::batch(due.into_iter().map(|(device_id, command)| {
            debug!("Sending {command:?}");
            let backend = backend.clone();
            Task::future(async move {
                let result = send(backend.as_ref(), &device_id, command).await;
                Message::CommandFinished {
                    session,
                    device_id,
                    result,
                }
            })
        }))
    }

    fn handle_set_mode(&mut self, mode: ThermostatMode) -> Task<Message> {
        let Some(tstat) = self.active_thermostat() else {
            return Task::none();
        };
        if !tstat.is_online() || !tstat.supports_mode(mode) || tstat.mode == mode {
            return Task::none();
        }
        let id = tstat.id.clone();
        self.close_sheets();
        let task = self.change(&id, false, |wish| wish.mode(mode));
        self.auto_handle = self.nearest_handle();
        task
    }

    fn handle_toggle_eco(&mut self, enable: bool) -> Task<Message> {
        let Some(tstat) = self.active_thermostat() else {
            return Task::none();
        };
        let target = if enable {
            EcoMode::ManualEco
        } else {
            EcoMode::Off
        };
        if !tstat.is_online()
            || (enable && !tstat.eco.supports_manual_eco())
            || tstat.eco.mode == target
        {
            return Task::none();
        }
        let id = tstat.id.clone();
        self.close_sheets();
        self.change(&id, false, |wish| wish.eco(target))
    }

    fn handle_confirm_exit_eco_and_apply(&mut self) -> Task<Message> {
        let Some(prompt) = self.eco_prompt.take() else {
            return Task::none();
        };
        self.exit_eco_and_apply(prompt.device_id, prompt.command)
    }

    fn exit_eco_and_apply(&mut self, device_id: String, command: SetpointCommand) -> Task<Message> {
        self.eco_prompt = None;
        self.change(&device_id, false, |wish| {
            wish.eco(EcoMode::Off);
            wish.target(command);
        })
    }

    /// Runs the fan for `secs`, or stops it.
    fn handle_fan(&mut self, secs: Option<u64>) -> Task<Message> {
        let Some(tstat) = self.active_thermostat() else {
            return Task::none();
        };
        if !tstat.is_online() || tstat.fan.is_none() {
            return Task::none();
        }
        let id = tstat.id.clone();
        self.close_sheets();
        let secs = secs.map(clamp_fan_duration_secs);
        self.change(&id, false, |wish| wish.fan(secs, Utc::now()))
    }

    fn handle_command_finished(
        &mut self,
        device_id: String,
        result: Result<(), BackendError>,
    ) -> Task<Message> {
        let now = Utc::now();
        let outcome = self.with_limits(|outbox| outbox.finish(&device_id, now, &result));
        self.show_all();
        match result {
            Ok(()) => self.clear_problem(),
            // The notice for this one counts down, so it's kept up to date separately.
            Err(BackendError::RateLimited { .. }) => {
                warn!("Google refused a command for coming too soon; keeping it for later");
                self.limit_notice_dismissed = false;
                self.update_limit_notice(now);
            }
            Err(err) => self.apply_backend_error(err),
        }

        let next = match outcome {
            Outcome::Pending => self.send_due(),
            // Read it back shortly, once Google has caught up.
            Outcome::Settled => self.verify_soon(device_id),
            Outcome::Rejected if self.outbox.limits.lists.is_ready(now) => {
                self.fetch_single_device(device_id)
            }
            Outcome::Rejected => Task::none(),
        };
        Task::batch([next, self.continue_close()])
    }

    fn verify_soon(&mut self, device_id: String) -> Task<Message> {
        self.verify_generation = self.verify_generation.wrapping_add(1);
        let generation = self.verify_generation;
        let delay = Duration::from_millis(self.verify_ms);
        let cancel = self.app_cancel.clone();
        Task::future(async move {
            let generation = tokio::select! {
                biased;
                _ = cancel.cancelled() => 0,
                _ = tokio::time::sleep(delay) => generation,
            };
            Message::PostWriteVerify(generation, device_id)
        })
    }

    fn handle_sign_out(&mut self) -> Task<Message> {
        self.cancel_active_oauth();
        if !self.is_demo()
            && let Err(err) = self.secret_store.clear_secrets()
        {
            self.confirm_sign_out = false;
            self.banner = Some(StatusBanner::new(BannerKind::Error, err.to_string()));
            return Task::none();
        }
        self.reset_session();
        self.backend = None;
        self.selected_device_id = None;
        self.onboarding = OnboardingForm::from_config(&self.config, None);
        self.banner = Some(StatusBanner::info("Signed out"));
        self.screen = Screen::Welcome;
        Task::none()
    }

    fn apply_backend_error(&mut self, err: BackendError) {
        warn!("Backend error: {err}");
        match err {
            BackendError::Unauthorized | BackendError::InvalidGrant(_) => {
                self.needs_reauth = true;
                self.banner = Some(StatusBanner {
                    needs_reauth: true,
                    ..StatusBanner::new(BannerKind::Error, "Your Google sign-in has expired.")
                });
            }
            BackendError::EcoPreconditionFailed(_) => {
                self.banner = Some(StatusBanner::new(
                    BannerKind::Warning,
                    "Eco is on. Turn it off to change the temperature.",
                ));
            }
            BackendError::Network(_) => {
                self.banner = Some(StatusBanner::new(
                    BannerKind::Error,
                    if self.is_saving() {
                        "Can’t reach Google. Your change will be sent once you’re back online."
                    } else {
                        "Can’t reach Google. Check your connection; Thermo will keep trying."
                    },
                ));
            }
            BackendError::DeviceOffline => {
                self.banner = Some(StatusBanner::new(
                    BannerKind::Error,
                    "The thermostat is offline, so that change wasn’t made.",
                ));
            }
            other => {
                self.banner = Some(StatusBanner::new(BannerKind::Error, other.to_string()));
            }
        }
    }

    /// Clears backoff and any problem notice once the backend is answering again.
    fn clear_problem(&mut self) {
        self.needs_reauth = false;
        if self
            .banner
            .as_ref()
            .is_some_and(|b| b.kind != BannerKind::Info)
        {
            self.banner = None;
        }
    }

    fn refresh_failed(&mut self, err: BackendError) {
        let now = Utc::now();
        if is_transient(&err) && !matches!(err, BackendError::Network(_)) {
            self.with_limits(|outbox| outbox.limits.lists.failed(now, &err));
        }
        if matches!(err, BackendError::RateLimited { .. }) {
            warn!("Google refused a refresh for coming too soon");
            self.update_limit_notice(now);
        } else {
            self.apply_backend_error(err);
        }
    }

    /// Keeps the rate-limit notice counting down, and only up while it matters: a late refresh is
    /// no news unless there's nothing on screen yet.
    fn update_limit_notice(&mut self, now: DateTime<Utc>) {
        let limited = self
            .active_thermostat()
            .filter(|t| self.outbox.is_limited(&t.id))
            .map(|t| self.outbox.progress(&t.id, now));
        let message = match limited {
            Some(Progress::Waiting(secs)) => Some(format!(
                "Google asked Thermo to slow down. Your change is safe and will be sent in {secs}s."
            )),
            Some(_) => return,
            None if self.devices.is_empty() && self.outbox.limits.lists.is_limited() => {
                let secs = self.outbox.limits.lists.wait(now).num_seconds() + 1;
                Some(format!(
                    "Google asked Thermo to slow down. Trying again in {secs}s."
                ))
            }
            None => None,
        };
        let showing = self.banner.as_ref().map(|b| b.kind);
        match message {
            Some(message) if showing.is_none_or(|kind| kind == BannerKind::RateLimit) => {
                if !self.limit_notice_dismissed {
                    self.banner = Some(StatusBanner::new(BannerKind::RateLimit, message));
                }
            }
            Some(_) => {}
            None => {
                self.limit_notice_dismissed = false;
                if showing == Some(BannerKind::RateLimit) {
                    self.banner = None;
                }
            }
        }
    }

    fn save_config_quietly(&self) {
        if !self.persist_config {
            return;
        }
        if let Err(err) = self.config.save_default() {
            debug!("Failed to save config.toml: {err}");
        }
    }

    fn handle_key_pressed(
        &mut self,
        key: iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> Task<Message> {
        use iced::keyboard::Key;
        use iced::keyboard::key::Named;

        // Global Ctrl+Q quit
        if modifiers.control()
            && let Key::Character(c) = &key
            && c.eq_ignore_ascii_case("q")
        {
            return self.begin_close();
        }

        // Global Esc closes overlays/settings/onboarding
        if matches!(key, Key::Named(Named::Escape)) {
            return self.update(Message::DismissOverlay);
        }

        // The question about quitting comes first; asking to quit again answers it.
        if matches!(self.closing, Closing::Asking | Closing::Waiting) {
            return match key {
                Key::Named(Named::Enter) if self.closing == Closing::Asking => {
                    self.update(Message::WaitThenQuit)
                }
                Key::Character(c) if c.eq_ignore_ascii_case("q") => self.begin_close(),
                _ => Task::none(),
            };
        }

        // Tab moves between fields wherever there are any.
        if matches!(key, Key::Named(Named::Tab)) && self.screen == Screen::Onboarding {
            return self.update(if modifiers.shift() {
                Message::FocusPrevious
            } else {
                Message::FocusNext
            });
        }

        // Disable bare shortcuts on Welcome/Onboarding where text inputs may be focused.
        if matches!(self.screen, Screen::Welcome | Screen::Onboarding) {
            return Task::none();
        }

        // `?` toggles keyboard shortcuts overlay on Main or Settings
        if let Key::Character(c) = &key
            && c.as_str() == "?"
        {
            return self.update(Message::ToggleShortcuts);
        }

        // While shortcuts overlay is open, ignore remaining bare shortcuts.
        if self.show_shortcuts {
            return Task::none();
        }

        // `,` toggles Settings
        if !modifiers.control()
            && !modifiers.alt()
            && let Key::Character(c) = &key
            && c.as_str() == ","
        {
            return self.update(Message::ToggleSettings);
        }

        // Bare `q` quits cleanly when not in a text input screen
        if !modifiers.control()
            && !modifiers.alt()
            && let Key::Character(c) = &key
            && c.eq_ignore_ascii_case("q")
        {
            return self.begin_close();
        }

        // Remaining thermostat control shortcuts apply strictly on Main screen.
        if self.screen != Screen::Main || modifiers.control() || modifiers.alt() {
            return Task::none();
        }

        let is_auto = self
            .active_thermostat()
            .is_some_and(|t| t.mode == ThermostatMode::HeatCool);
        let handle = match (is_auto, modifiers.shift()) {
            (true, true) => DialHandle::Cool,
            (true, false) => self.auto_handle,
            (false, _) => DialHandle::Single,
        };
        let nudge = |steps| Message::NudgeTemperature { handle, steps };

        match key {
            Key::Named(Named::ArrowUp) => self.update(nudge(1)),
            Key::Named(Named::ArrowDown) => self.update(nudge(-1)),
            Key::Named(Named::ArrowLeft) => self.update(Message::SelectHandle(DialHandle::Heat)),
            Key::Named(Named::ArrowRight) => self.update(Message::SelectHandle(DialHandle::Cool)),
            Key::Named(Named::Enter) if self.eco_prompt.is_some() => {
                self.update(Message::ConfirmExitEcoAndApply)
            }
            Key::Character(c) => match c.to_lowercase().as_str() {
                // Shift is needed to type `+` on many layouts, so it never means "cool" here.
                "+" | "=" => self.update(Message::NudgeTemperature {
                    handle: if is_auto { self.auto_handle } else { handle },
                    steps: 1,
                }),
                "k" => self.update(nudge(1)),
                "j" | "-" => self.update(nudge(-1)),
                "d" => {
                    let next = self
                        .active_thermostat()
                        .and_then(|t| self.devices.iter().position(|d| d.id == t.id))
                        .map(|i| (i + 1) % self.devices.len())
                        .filter(|_| self.devices.len() > 1);
                    match next {
                        Some(i) => self.update(Message::SelectDevice(self.devices[i].id.clone())),
                        None => Task::none(),
                    }
                }
                "1" => self.update(Message::SetMode(ThermostatMode::Heat)),
                "2" => self.update(Message::SetMode(ThermostatMode::Cool)),
                "3" => self.update(Message::SetMode(ThermostatMode::HeatCool)),
                "4" => self.update(Message::SetMode(ThermostatMode::Off)),
                "e" => {
                    let currently_eco = self
                        .active_thermostat()
                        .is_some_and(Thermostat::is_eco_active);
                    self.update(Message::ToggleEco(!currently_eco))
                }
                "f" => self.update(Message::ToggleFanExpanded),
                "r" => self.update(Message::RefreshNow),
                _ => Task::none(),
            },
            _ => Task::none(),
        }
    }
}

fn differs(a: f64, b: f64) -> bool {
    (a - b).abs() > 1e-4
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MemorySecretStore;
    use crate::domain::format_temp;

    fn test_state_with_mock() -> (AppState, Arc<MockBackend>) {
        let mock = Arc::new(MockBackend::new_deterministic());
        let store = Arc::new(MemorySecretStore::default());
        let mut state = AppState::new_base(
            Screen::Main,
            AppConfig::default(),
            false,
            store,
            Some(mock.clone()),
            None,
            Utc::now(),
            CancellationToken::new(),
        );
        state.devices = MockBackend::default_demo_devices();
        state.selected_device_id = Some("demo-living-room".to_string());
        state.outbox.quiet = ChronoDuration::milliseconds(40);
        state.verify_ms = 50;
        (state, mock)
    }

    #[tokio::test]
    async fn rapid_clicks_show_at_once_and_send_one_command() {
        let (mut state, mock) = test_state_with_mock();
        let mut last = Task::none();
        for _ in 0..4 {
            last = nudge(&mut state, 1);
        }
        assert_eq!(shown_heat(&state), "76°");
        assert_eq!(mock.command_count(), 0);
        assert_eq!(state.status_label().as_deref(), Some("Saving…"));
        drive(&mut state, last).await;
        assert_eq!(mock.command_count(), 1);
        assert_eq!(heat_at(&mock, "demo-living-room").await, "76°");
        assert!(!state.is_saving());
        assert_eq!(state.status_label(), None);
    }

    #[test]
    fn adaptive_poll_interval_slows_when_unfocused() {
        let (mut state, _) = test_state_with_mock();
        state.config.poll_interval_secs = 30;
        state.window_focused = true;
        assert_eq!(state.effective_poll_interval_secs(), 30);

        state.window_focused = false;
        assert_eq!(state.effective_poll_interval_secs(), 60);

        // Respects longer user-configured interval (e.g., 90s)
        state.config.poll_interval_secs = 90;
        assert_eq!(state.effective_poll_interval_secs(), 90);
    }

    fn refused() -> BackendError {
        BackendError::RateLimited {
            retry_after_secs: None,
            message: "Rate limited.".to_string(),
        }
    }

    /// Makes four changes, as many as fit in a minute, then one more.
    async fn use_up_the_minute(state: &mut AppState) {
        for _ in 0..4 {
            let task = nudge(state, 1);
            drive(state, task).await;
        }
        let task = nudge(state, 1);
        drive(state, task).await;
    }

    #[tokio::test]
    async fn a_refused_change_stays_on_screen_and_says_when_it_goes() {
        let (mut state, mock) = test_state_with_mock();
        let task = nudge(&mut state, 3);
        mock.fail_next(refused()).await;
        drive(&mut state, task).await;
        assert_eq!(shown_heat(&state), "75°");
        assert!(state.status_label().unwrap().starts_with("Sending in"));
        let notice = state.banner.clone().unwrap();
        assert_eq!(notice.kind, BannerKind::RateLimit);
        assert!(notice.message.contains("15s"), "{}", notice.message);

        // A refresh meanwhile doesn't undo it.
        let task = state.fetch_all_devices();
        drive(&mut state, task).await;
        assert_eq!(shown_heat(&state), "75°");
    }

    #[tokio::test]
    async fn a_dismissed_limit_notice_stays_away() {
        let (mut state, mock) = test_state_with_mock();
        let task = nudge(&mut state, 3);
        mock.fail_next(refused()).await;
        drive(&mut state, task).await;
        let _ = state.update(Message::DismissBanner);
        let _ = state.update(Message::Tick(Utc::now()));
        assert!(state.banner.is_none());
    }

    #[tokio::test]
    async fn the_fifth_change_in_a_minute_waits_without_alarm() {
        let (mut state, mock) = test_state_with_mock();
        use_up_the_minute(&mut state).await;
        assert_eq!(mock.command_count(), 4);
        assert_eq!(shown_heat(&state), "77°");
        assert!(state.status_label().unwrap().starts_with("Sending in"));
        assert!(state.banner.is_none());
    }

    #[tokio::test]
    async fn quitting_with_a_change_that_must_wait_asks_first() {
        let (mut state, _) = test_state_with_mock();
        use_up_the_minute(&mut state).await;
        assert!(!drive_until_asked(&mut state).await);

        // Esc stays, with the change still waiting.
        let _ = state.update(Message::DismissOverlay);
        assert_eq!(state.closing, Closing::No);
        assert!(state.is_saving());

        // Asking to quit twice means it.
        assert!(!drive_until_asked(&mut state).await);
        let task = state.update(Message::CloseRequested);
        assert!(drive(&mut state, task).await);
    }

    /// Asks to quit; true if it did, false if it stopped to ask.
    async fn drive_until_asked(state: &mut AppState) -> bool {
        let task = state.update(Message::CloseRequested);
        if state.closing == Closing::Asking {
            return false;
        }
        drive(state, task).await
    }

    #[tokio::test]
    async fn quitting_when_the_last_change_is_refused_asks_instead_of_losing_it() {
        let (mut state, mock) = test_state_with_mock();
        let _ = nudge(&mut state, 1);
        mock.fail_next(refused()).await;
        let task = state.update(Message::CloseRequested);
        assert_eq!(state.closing, Closing::Sending);
        assert!(!drive(&mut state, task).await);
        assert_eq!(state.closing, Closing::Asking);
        assert_eq!(shown_heat(&state), "73°");
    }

    #[tokio::test]
    async fn refreshing_by_hand_stops_short_of_googles_limit() {
        let (mut state, _) = test_state_with_mock();
        for _ in 0..crate::limits::LISTS_PER_MINUTE {
            let task = state.update(Message::RefreshNow);
            assert!(state.is_syncing);
            drive(&mut state, task).await;
        }
        let _ = state.update(Message::RefreshNow);
        assert!(!state.is_syncing);
        assert_eq!(state.banner.as_ref().unwrap().kind, BannerKind::Info);
    }

    #[test]
    fn nothing_is_read_while_a_change_is_waiting() {
        let (mut state, _) = test_state_with_mock();
        state.last_attempt_at = Some(Utc::now() - ChronoDuration::seconds(500));
        let _ = nudge(&mut state, 1);
        let _ = state.update(Message::Tick(Utc::now()));
        assert!(!state.is_syncing);
    }

    #[test]
    fn eco_precondition_shows_prompt_by_default_and_auto_exits_when_enabled() {
        let (mut state, _) = test_state_with_mock();
        state.devices[0].eco.mode = EcoMode::ManualEco;

        // Default: auto_exit_eco_on_temp_adjust = false -> shows inline prompt
        let _ = state.update(Message::NudgeTemperature {
            handle: DialHandle::Single,
            steps: 1,
        });
        assert!(state.eco_prompt.is_some());
        assert!(state.devices[0].is_eco_active());

        // Dismiss clears prompt
        let _ = state.update(Message::DismissEcoPrompt);
        assert!(state.eco_prompt.is_none());

        // When auto_exit_eco_on_temp_adjust = true -> immediately clears Eco optimistically
        state.config.auto_exit_eco_on_temp_adjust = true;
        let _ = state.update(Message::NudgeTemperature {
            handle: DialHandle::Single,
            steps: 1,
        });
        assert!(state.eco_prompt.is_none());
        assert!(!state.devices[0].is_eco_active());
    }

    #[test]
    fn shutdown_cancels_app_and_child_oauth_tokens() {
        let (mut state, _) = test_state_with_mock();
        let child = state.app_cancel.child_token();
        state.oauth_cancel = Some(child.clone());

        assert!(!state.app_cancel.is_cancelled());
        assert!(!child.is_cancelled());

        state.shutdown();

        assert!(state.app_cancel.is_cancelled());
        assert!(child.is_cancelled());
    }

    /// Runs a task and everything it leads to, as the runtime would. Returns whether it exited.
    async fn drive(state: &mut AppState, task: Task<Message>) -> bool {
        use iced::futures::stream::{SelectAll, StreamExt};
        let mut running = SelectAll::new();
        running.extend(iced_runtime::task::into_stream(task));
        while let Some(action) = running.next().await {
            match action {
                iced_runtime::Action::Output(message) => {
                    running.extend(iced_runtime::task::into_stream(state.update(message)));
                }
                iced_runtime::Action::Exit => return true,
                _ => {}
            }
        }
        false
    }

    fn nudge(state: &mut AppState, steps: i32) -> Task<Message> {
        state.update(Message::NudgeTemperature {
            handle: DialHandle::Single,
            steps,
        })
    }

    async fn heat_at(mock: &MockBackend, id: &str) -> String {
        let device = mock.get_device(id).await.unwrap();
        format_temp(device.effective_heat_c(), TempUnit::Fahrenheit)
    }

    fn shown_heat(state: &AppState) -> String {
        let device = state.active_thermostat().unwrap();
        format_temp(device.effective_heat_c(), TempUnit::Fahrenheit)
    }

    #[tokio::test]
    async fn the_window_and_the_commands_share_one_allowance() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = Ledger::at(dir.path().join("limits.json"));
        let (mut state, _) = test_state_with_mock();
        let real = Arc::new(MockBackend::posing_as_real());
        state.backend = Some(real.clone());
        state.ledger = ledger.clone();

        // Commands use up the minute.
        let mut limits = crate::limits::Limits::default();
        let entry = ledger.open(&mut limits);
        for _ in 0..crate::limits::COMMANDS_PER_MINUTE {
            limits.record_command("demo-living-room", Utc::now());
        }
        entry.save(&limits);

        let task = nudge(&mut state, 1);
        drive(&mut state, task).await;
        assert_eq!(real.command_count(), 0);
        state.now = Utc::now();
        assert!(state.status_label().unwrap().starts_with("Sending in"));

        // And the window's own requests count for the commands.
        let _ = state.fetch_all_devices();
        drop(ledger.open(&mut limits));
        assert_ne!(limits.lists, crate::limits::Limits::default().lists);
    }

    #[tokio::test]
    async fn the_hottest_setting_is_accepted() {
        let (mut state, mock) = test_state_with_mock();
        let task = nudge(&mut state, 100);
        assert_eq!(shown_heat(&state), "90°");
        drive(&mut state, task).await;
        assert!(state.banner.is_none(), "{:?}", state.banner);
        assert_eq!(heat_at(&mock, "demo-living-room").await, "90°");
    }

    #[test]
    fn a_slow_refresh_does_not_undo_a_newer_change() {
        let (mut state, _) = test_state_with_mock();
        let ticket = state.ticket();
        let mut stale = MockBackend::default_demo_devices();
        stale[0].ambient_temp_c = 25.0;

        let _ = nudge(&mut state, 3);
        let _ = state.update(Message::DevicesLoaded(ticket, Ok(stale)));

        assert_eq!(shown_heat(&state), "75°");
        // The room's reading is still news.
        assert_eq!(state.devices[0].ambient_temp_c, 25.0);
    }

    #[test]
    fn a_response_from_an_earlier_session_is_ignored() {
        let (mut state, _) = test_state_with_mock();
        let ticket = state.ticket();
        state.reset_session();
        let _ = state.update(Message::DevicesLoaded(
            ticket,
            Ok(MockBackend::default_demo_devices()),
        ));
        assert!(state.devices.is_empty());
    }

    #[test]
    fn a_failed_refresh_waits_its_turn_before_trying_again() {
        let (mut state, _) = test_state_with_mock();
        let _ = state.fetch_all_devices();
        let _ = state.update(Message::DevicesLoaded(
            state.ticket(),
            Err(BackendError::Network("down".to_string())),
        ));

        let tried = state.last_attempt_at.unwrap();
        let wait = state.effective_poll_interval_secs() as i64;
        let _ = state.update(Message::Tick(tried + ChronoDuration::seconds(wait - 1)));
        assert!(!state.is_syncing);
        let _ = state.update(Message::Tick(tried + ChronoDuration::seconds(wait + 1)));
        assert!(state.is_syncing);
    }

    #[tokio::test]
    async fn switching_thermostats_still_sends_the_last_change() {
        let (mut state, mock) = test_state_with_mock();
        let task = nudge(&mut state, 2);
        let _ = state.update(Message::SelectDevice("demo-upstairs".to_string()));
        drive(&mut state, task).await;
        assert_eq!(heat_at(&mock, "demo-living-room").await, "74°");
    }

    #[tokio::test]
    async fn closing_sends_the_last_change_first() {
        let (mut state, mock) = test_state_with_mock();
        let _ = nudge(&mut state, 2);
        let task = state.update(Message::CloseRequested);
        assert!(drive(&mut state, task).await);
        assert_eq!(heat_at(&mock, "demo-living-room").await, "74°");
    }

    #[tokio::test]
    async fn changing_mode_keeps_the_target_just_chosen() {
        let (mut state, mock) = test_state_with_mock();
        let _ = nudge(&mut state, 2);
        let task = state.update(Message::SetMode(ThermostatMode::Off));
        drive(&mut state, task).await;
        let device = mock.get_device("demo-living-room").await.unwrap();
        assert_eq!(device.mode, ThermostatMode::Off);
        let task = state.update(Message::SetMode(ThermostatMode::Heat));
        drive(&mut state, task).await;
        assert_eq!(heat_at(&mock, "demo-living-room").await, "74°");
    }

    #[test]
    fn browsing_the_demo_leaves_the_saved_thermostat_alone() {
        let (mut state, _) = test_state_with_mock();
        state.config.selected_device_id = Some("real".to_string());
        let _ = state.update(Message::EnterDemoMode);
        let _ = state.update(Message::SelectDevice("demo-upstairs".to_string()));
        assert_eq!(state.config.selected_device_id.as_deref(), Some("real"));
    }

    #[test]
    fn passing_notices_clear_themselves_and_problems_stay() {
        let (mut state, _) = test_state_with_mock();
        let later = Utc::now() + ChronoDuration::seconds(INFO_BANNER_SECS + 1);
        state.banner = Some(StatusBanner::info("Saved"));
        let _ = state.update(Message::Tick(later));
        assert!(state.banner.is_none());
        state.banner = Some(StatusBanner::new(BannerKind::Warning, "Offline"));
        let _ = state.update(Message::Tick(later));
        assert!(state.banner.is_some());
    }

    #[tokio::test]
    async fn repeated_nudges_in_eco_add_up_and_enter_applies_them() {
        let (mut state, mock) = test_state_with_mock();
        let task = state.update(Message::ToggleEco(true));
        drive(&mut state, task).await;
        for _ in 0..3 {
            let _ = nudge(&mut state, 1);
        }
        assert_eq!(state.eco_prompt.as_ref().unwrap().summary, "75°");
        let task = state.update(Message::ConfirmExitEcoAndApply);
        drive(&mut state, task).await;
        assert!(
            !mock
                .get_device("demo-living-room")
                .await
                .unwrap()
                .is_eco_active()
        );
        assert_eq!(heat_at(&mock, "demo-living-room").await, "75°");
    }

    #[test]
    fn a_cancelled_sign_in_does_not_reset_a_newer_one() {
        let (mut state, _) = test_state_with_mock();
        state.onboarding.waiting_for_oauth = true;
        let _ = state.update(Message::OAuthCompleted(Err(OAuthError::Cancelled)));
        assert!(state.onboarding.waiting_for_oauth);
    }

    #[test]
    fn auto_starts_on_the_bound_nearest_the_room() {
        let (mut state, _) = test_state_with_mock();
        // Upstairs is above its cooling target; the living room is near its heating one.
        let _ = state.update(Message::SelectDevice("demo-upstairs".to_string()));
        assert_eq!(state.auto_handle, DialHandle::Cool);
        let _ = state.update(Message::SelectDevice("demo-living-room".to_string()));
        assert_eq!(state.auto_handle, DialHandle::Heat);
    }
}
