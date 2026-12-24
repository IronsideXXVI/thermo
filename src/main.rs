//! Thermo — Native Linux desktop app for Google Nest Thermostat via the official SDM API.

mod backend;
mod cli;
mod config;
mod domain;
mod limits;
mod outbox;
mod skill;
mod state;
mod ui;

use crate::config::{AppConfig, KeyringSecretStore, MemorySecretStore, SecretStore};
use crate::state::{AppState, Message};
use chrono::Utc;
use clap::Parser;
use iced::{Event, Size, Subscription, event, keyboard, time, window};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;
use tracing_subscriber::EnvFilter;

/// Control your Nest thermostat. Without a command, opens the window.
#[derive(Debug, Parser)]
#[command(name = "thermo", version, about)]
struct Cli {
    /// Use two simulated thermostats, without a Google account. Each run starts afresh.
    #[arg(long, global = true)]
    demo: bool,

    #[command(subcommand)]
    command: Option<cli::Command>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Some(command) = cli.command {
        // Commands report their own errors, once.
        init_tracing("off");
        return cli::run(command, cli.demo);
    }
    init_tracing("warn,thermo=info");
    match open_window(cli.demo) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Thermo couldn’t open its window: {err}");
            ExitCode::FAILURE
        }
    }
}

fn open_window(demo_mode: bool) -> iced::Result {
    let config = if demo_mode {
        AppConfig::default()
    } else {
        AppConfig::load_default().unwrap_or_default()
    };

    let secret_store: Arc<dyn SecretStore> = if demo_mode {
        Arc::new(MemorySecretStore::default())
    } else {
        Arc::new(KeyringSecretStore)
    };

    let persist_config = !demo_mode;

    let window_settings = window::Settings {
        size: Size::new(440.0, 680.0),
        // Tiling compositors will hand out less than this anyway; the layout copes.
        min_size: Some(Size::new(200.0, 200.0)),
        resizable: true,
        exit_on_close_request: false,
        platform_specific: window::settings::PlatformSpecific {
            application_id: "thermo".to_string(),
            ..Default::default()
        },
        ..Default::default()
    };

    ui::theme::load_fonts();
    iced::application(
        move || {
            AppState::boot(
                demo_mode,
                config.clone(),
                secret_store.clone(),
                persist_config,
            )
        },
        AppState::update,
        ui::view,
    )
    .title(window_title)
    .theme(|_: &AppState| ui::theme::app_theme())
    .default_font(ui::theme::FONT)
    .subscription(subscription)
    .window(window_settings)
    .antialiasing(true)
    .run()
}

fn init_tracing(default: &str) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default));
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

fn window_title(state: &AppState) -> String {
    let prefix = if state.is_demo() {
        "Thermo (Demo)"
    } else {
        "Thermo"
    };
    match state.active_thermostat() {
        Some(tstat) => format!("{prefix} — {}", tstat.name),
        None => prefix.to_string(),
    }
}

fn subscription(_state: &AppState) -> Subscription<Message> {
    let tick = time::every(Duration::from_secs(1)).map(|_| Message::Tick(Utc::now()));

    let events = event::listen_with(|evt, status, _window_id| match evt {
        Event::Window(window::Event::Focused) => Some(Message::WindowFocused(true)),
        Event::Window(window::Event::Unfocused) => Some(Message::WindowFocused(false)),
        Event::Window(window::Event::CloseRequested) => Some(Message::CloseRequested),
        Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            let is_escape = matches!(key, keyboard::Key::Named(keyboard::key::Named::Escape));
            let is_ctrl_q = modifiers.control()
                && matches!(&key, keyboard::Key::Character(c) if c.eq_ignore_ascii_case("q"));

            if status == event::Status::Ignored || is_escape || is_ctrl_q {
                Some(Message::KeyPressed { key, modifiers })
            } else {
                None
            }
        }
        _ => None,
    });

    Subscription::batch([tick, events])
}
