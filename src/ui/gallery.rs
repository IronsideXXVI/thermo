//! Renders the real interface off-screen, in states and sizes that are awkward to reach by hand.
//!
//! `cargo test gallery -- --ignored` writes one image per case to `target/gallery/`.

use crate::backend::BackendError;
use crate::config::{AppConfig, MemorySecretStore};
use crate::domain::{
    ConnectivityStatus, EcoMode, FanState, FanTimerMode, HvacStatus, TempUnitPreference,
    ThermostatMode,
};
use crate::state::{AppState, Closing, DialHandle, Message, Screen};
use crate::ui::{self, theme};
use chrono::{Duration, Utc};
use iced::advanced::renderer::{Headless, Style};
use iced::{Event, Pixels, Size, mouse, window};
use iced_runtime::user_interface::{Cache, UserInterface};
use std::io::Write;
use std::sync::Arc;
use std::time::Instant;

type Setup = fn(&mut AppState);

async fn demo(setup: Setup) -> AppState {
    let (mut state, _) = AppState::boot(
        true,
        AppConfig::default(),
        Arc::new(MemorySecretStore::default()),
        false,
    );
    let backend = state.backend.clone().expect("demo has a backend");
    state.devices = backend.list_devices().await.expect("demo never fails");
    state.is_loading = false;
    state.is_syncing = false;
    state.last_synced_at = Some(Utc::now());
    setup(&mut state);
    state
}

fn cases() -> Vec<(&'static str, Setup)> {
    fn mode(s: &mut AppState, mode: ThermostatMode) {
        s.devices[0].mode = mode;
        s.devices[0].hvac_status = s.devices[0].compute_expected_hvac_status();
    }
    vec![
        ("heating", |_| {}),
        ("heat-idle", |s| {
            s.devices[0].setpoint.heat_celsius = Some(18.33);
            s.devices[0].hvac_status = HvacStatus::Off;
        }),
        ("cooling", |s| {
            s.devices[0].setpoint.cool_celsius = Some(18.33);
            mode(s, ThermostatMode::Cool);
        }),
        ("auto", |s| {
            s.selected_device_id = Some("demo-upstairs".into());
            s.auto_handle = DialHandle::Cool;
        }),
        ("auto-celsius", |s| {
            s.config.temperature_unit = TempUnitPreference::Celsius;
            s.devices[0].setpoint.heat_celsius = Some(20.5);
            s.devices[0].setpoint.cool_celsius = Some(23.5);
            mode(s, ThermostatMode::HeatCool);
        }),
        ("heat-celsius", |s| {
            s.config.temperature_unit = TempUnitPreference::Celsius;
            s.devices[0].setpoint.heat_celsius = Some(22.5);
        }),
        ("off", |s| mode(s, ThermostatMode::Off)),
        ("eco", |s| {
            s.devices[0].eco.mode = EcoMode::ManualEco;
            s.devices[0].hvac_status = HvacStatus::Off;
        }),
        ("eco-prompt", |s| {
            s.devices[0].eco.mode = EcoMode::ManualEco;
            let _ = s.update(Message::NudgeTemperature {
                handle: DialHandle::Single,
                steps: 1,
            });
        }),
        ("fan-on", |s| {
            s.devices[0].fan = Some(FanState {
                timer_mode: FanTimerMode::On,
                timer_timeout: Some(Utc::now() + Duration::seconds(1_634)),
            });
        }),
        ("fan-sheet", |s| {
            s.devices[0].fan = Some(FanState {
                timer_mode: FanTimerMode::On,
                timer_timeout: Some(Utc::now() + Duration::seconds(1_634)),
            });
            s.fan_expanded = true;
        }),
        ("offline", |s| {
            s.devices[0].connectivity = ConnectivityStatus::Offline;
        }),
        ("expired", |s| fail(s, BackendError::Unauthorized)),
        ("no-network", |s| {
            s.devices.clear();
            s.last_synced_at = None;
            fail(s, BackendError::Network("dns".into()));
        }),
        ("limit-refused", refuse),
        ("quit-asking", |s| {
            refuse(s);
            s.closing = Closing::Asking;
        }),
        ("quit-waiting", |s| {
            refuse(s);
            s.closing = Closing::Waiting;
        }),
        ("one-long-name", |s| {
            s.devices.truncate(1);
            s.devices[0].name = "Grandmother’s upstairs reading room".into();
        }),
        ("shortcuts", |s| s.show_shortcuts = true),
        ("settings", |s| s.screen = Screen::Settings),
        ("settings-account", |s| {
            s.backend = None;
            s.confirm_sign_out = true;
            s.config.project_id = Some("0123abcd-4567-89ef-0123-456789abcdef".into());
            s.screen = Screen::Settings;
        }),
        ("welcome", |s| {
            s.backend = None;
            s.screen = Screen::Welcome;
        }),
        ("connect", |s| {
            s.screen = Screen::Onboarding;
            s.onboarding.checklist_expanded = true;
        }),
        ("connect-waiting", |s| {
            s.screen = Screen::Onboarding;
            s.onboarding.waiting_for_oauth = true;
        }),
    ]
}

fn fail(state: &mut AppState, error: BackendError) {
    let ticket = state.ticket();
    let _ = state.update(Message::DevicesLoaded(ticket, Err(error)));
}

/// A change that Google has just refused for coming too soon.
fn refuse(state: &mut AppState) {
    let _ = state.update(Message::NudgeTemperature {
        handle: DialHandle::Single,
        steps: 2,
    });
    state.outbox.hurry();
    let session = state.ticket().session;
    for (device_id, _) in state.outbox.take_due(Utc::now()) {
        let _ = state.update(Message::CommandFinished {
            session,
            device_id,
            result: Err(BackendError::RateLimited {
                retry_after_secs: None,
                message: String::new(),
            }),
        });
    }
}

/// Draws `state` at `size` and returns opaque RGB pixels.
async fn render(state: &AppState, size: Size, scale: f32) -> (Size<u32>, Vec<u8>) {
    let mut renderer = <iced::Renderer as Headless>::new(theme::FONT, Pixels(16.0), None)
        .await
        .expect("software renderer");
    let mut interface = UserInterface::build(ui::view(state), size, Cache::new(), &mut renderer);
    // Widgets settle into their enabled/disabled look on the first frame.
    let _ = interface.update(
        &[Event::Window(
            window::Event::RedrawRequested(Instant::now()),
        )],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut iced::advanced::clipboard::Null,
        &mut Vec::new(),
    );
    interface.draw(
        &mut renderer,
        &theme::app_theme(),
        &Style {
            text_color: theme::TEXT,
        },
        mouse::Cursor::Unavailable,
    );
    let physical = Size::new(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
    );
    let rgba = renderer.screenshot(physical, scale, theme::GROUND);
    let rgb = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]]);
    (physical, rgb.collect())
}

/// Runs every case on its own thread; rendering is all CPU.
fn for_each_case(work: impl Fn(&'static str, &AppState, &tokio::runtime::Runtime) + Sync) {
    static FONTS: std::sync::Once = std::sync::Once::new();
    FONTS.call_once(theme::load_fonts);
    std::thread::scope(|scope| {
        for (name, setup) in cases() {
            let work = &work;
            scope.spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                let state = runtime.block_on(demo(setup));
                work(name, &state, &runtime);
            });
        }
    });
}

#[test]
#[ignore = "writes images; run with `cargo test gallery -- --ignored`"]
fn gallery() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/gallery");
    std::fs::create_dir_all(&dir).unwrap();
    for_each_case(|name, state, runtime| {
        for (tile, w, h) in [
            ("tall", 440.0, 680.0),
            ("wide", 960.0, 560.0),
            ("small", 320.0, 300.0),
        ] {
            let (physical, rgb) = runtime.block_on(render(state, Size::new(w, h), 1.0));
            let mut file = std::fs::File::create(dir.join(format!("{name}-{tile}.ppm"))).unwrap();
            writeln!(file, "P6 {} {} 255", physical.width, physical.height).unwrap();
            file.write_all(&rgb).unwrap();
        }
    });
}

/// Every state must survive every tile, down to sizes no one would choose on purpose.
#[test]
fn every_state_draws_at_every_size() {
    for_each_case(|name, state, runtime| {
        for (w, h) in [(60.0, 60.0), (200.0, 900.0), (900.0, 140.0), (440.0, 680.0)] {
            let (_, rgb) = runtime.block_on(render(state, Size::new(w, h), 1.0));
            let ground = &rgb[..3];
            assert!(
                rgb.as_chunks::<3>().0.iter().any(|p| p[..] != ground[..]),
                "{name} drew nothing at {w}×{h}"
            );
        }
    });
}
