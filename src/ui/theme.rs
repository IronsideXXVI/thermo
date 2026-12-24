//! Thermo's own look: a near-black room lit by whatever the thermostat is doing.
//!
//! Colour is reserved for meaning (orange heats, blue cools, green saves). Everything else is
//! white at some opacity, so surfaces pick up the glow behind them like frosted glass.

use crate::domain::{HvacStatus, Thermostat, ThermostatMode};
use iced::font::Weight;
use iced::widget::{button, container, pick_list, scrollable, text_input, toggler};
use iced::{Background, Border, Color, Font, Gradient, Shadow, Theme, Vector, gradient};

// --- Type ---
const FONT_BYTES: &[u8] = include_bytes!("../../assets/fonts/AdwaitaSans-Regular.ttf");
pub const FONT: Font = Font::with_name("Adwaita Sans");
pub const LIGHT: Font = weight(Weight::Light);
pub const MEDIUM: Font = weight(Weight::Medium);
pub const SEMIBOLD: Font = weight(Weight::Semibold);

const fn weight(weight: Weight) -> Font {
    Font { weight, ..FONT }
}

/// Loads the bundled variable font.
///
/// The text engine can draw it at any weight, but only considers faces that *declare* the weight
/// asked for and otherwise falls back to another family. So the one font is registered once per
/// weight; the copies share its data.
pub fn load_fonts() {
    use iced::advanced::graphics::text::{cosmic_text::fontdb, font_system};

    let mut system = font_system().write().expect("font system");
    system.load_font(FONT_BYTES.into());
    let db = system.raw().db_mut();
    let regular = db
        .faces()
        .filter(|face| {
            face.style == fontdb::Style::Normal
                && face.families.iter().any(|(name, _)| name == "Adwaita Sans")
        })
        .last()
        .cloned();
    if let Some(regular) = regular {
        for weight in [300, 500, 600] {
            db.push_face_info(fontdb::FaceInfo {
                weight: fontdb::Weight(weight),
                ..regular.clone()
            });
        }
    }
}

// --- Ground and ink ---
pub const GROUND: Color = color_hex(0x0C0C0F);
pub const SHEET: Color = color_hex(0x1A1A1F);
pub const INK: Color = color_hex(0xF6F4F1);
pub const INK_DARK: Color = color_hex(0x15110E);
pub const TEXT: Color = INK;
/// Supporting text.
pub const TEXT_SOFT: Color = color_hex(0xB9B7B5);
/// Quietest text that still clears 4.5:1 on every surface here.
pub const TEXT_FAINT: Color = color_hex(0x92908F);
/// Disabled controls only.
pub const TEXT_OFF: Color = color_hex(0x5B5A5D);

// --- Meaning ---
pub const HEAT: Color = color_hex(0xFF6B2C);
pub const HEAT_BRIGHT: Color = color_hex(0xFFA15C);
pub const COOL: Color = color_hex(0x2F8BFF);
pub const COOL_BRIGHT: Color = color_hex(0x7CC0FF);
pub const ECO: Color = color_hex(0x2FAE68);
pub const ECO_BRIGHT: Color = color_hex(0x7EDDA3);
pub const FAN: Color = color_hex(0x35B3BF);
pub const FAN_BRIGHT: Color = color_hex(0x86DFE6);
pub const NEUTRAL: Color = color_hex(0x77777F);
pub const DANGER: Color = color_hex(0xFF6B66);
pub const WARNING: Color = color_hex(0xFFC061);

pub const fn color_hex(hex: u32) -> Color {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;
    Color::from_rgb(r, g, b)
}

pub const fn with_alpha(color: Color, alpha: f32) -> Color {
    Color { a: alpha, ..color }
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    Color::from_rgba(
        lerp(a.r, b.r),
        lerp(a.g, b.g),
        lerp(a.b, b.b),
        lerp(a.a, b.a),
    )
}

/// White film over the glow.
fn film(alpha: f32) -> Color {
    with_alpha(Color::WHITE, alpha)
}

/// What the thermostat is doing, as light.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mood {
    pub accent: Color,
    pub bright: Color,
    /// Strength of the glow around the dial.
    pub glow: f32,
}

impl Mood {
    pub fn of(tstat: &Thermostat) -> Self {
        let working = tstat.hvac_status != HvacStatus::Off;
        let glow = if working { 1.0 } else { 0.42 };
        let (accent, bright, glow) = if !tstat.is_online() || tstat.mode == ThermostatMode::Off {
            (NEUTRAL, TEXT_SOFT, 0.30)
        } else if tstat.is_eco_active() {
            (ECO, ECO_BRIGHT, 0.75)
        } else {
            match (tstat.hvac_status, tstat.mode) {
                (HvacStatus::Heating, _) => (HEAT, HEAT_BRIGHT, glow),
                (HvacStatus::Cooling, _) => (COOL, COOL_BRIGHT, glow),
                (_, ThermostatMode::Heat) => (HEAT, HEAT_BRIGHT, glow),
                (_, ThermostatMode::Cool) => (COOL, COOL_BRIGHT, glow),
                _ => (NEUTRAL, TEXT_SOFT, glow),
            }
        };
        Self {
            accent,
            bright,
            glow,
        }
    }
}

pub fn app_theme() -> Theme {
    Theme::custom(
        "Thermo".to_string(),
        iced::theme::Palette {
            background: GROUND,
            text: TEXT,
            primary: HEAT,
            success: ECO,
            warning: WARNING,
            danger: DANGER,
        },
    )
}

fn border(color: Color, radius: f32) -> Border {
    Border {
        color,
        width: 1.0,
        radius: radius.into(),
    }
}

// --- Containers ---

pub fn ground(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(GROUND.into()),
        text_color: Some(TEXT),
        ..Default::default()
    }
}

pub fn card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(film(0.045).into()),
        text_color: Some(TEXT),
        border: border(film(0.06), 20.0),
        ..Default::default()
    }
}

/// Recessed track that segmented controls sit in.
pub fn track(radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(film(0.055).into()),
        border: border(film(0.05), radius),
        ..Default::default()
    }
}

pub fn sheet(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(SHEET.into()),
        text_color: Some(TEXT),
        border: border(film(0.10), 24.0),
        shadow: Shadow {
            color: with_alpha(Color::BLACK, 0.5),
            offset: Vector::new(0.0, 12.0),
            blur_radius: 40.0,
        },
        ..Default::default()
    }
}

pub fn scrim(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(with_alpha(color_hex(0x060608), 0.72).into()),
        ..Default::default()
    }
}

pub fn tooltip(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(color_hex(0x2A2A30).into()),
        text_color: Some(TEXT),
        border: border(film(0.10), 9.0),
        ..Default::default()
    }
}

/// Filled pill, used for notices and small badges.
pub fn tint(accent: Color, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(mix(GROUND, accent, 0.16).into()),
        text_color: Some(TEXT),
        border: border(with_alpha(accent, 0.28), radius),
        ..Default::default()
    }
}

pub fn keycap(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(film(0.08).into()),
        text_color: Some(TEXT),
        border: border(film(0.10), 7.0),
        ..Default::default()
    }
}

// --- Buttons ---

fn surface(status: button::Status, rest: f32) -> (Color, Color) {
    match status {
        button::Status::Active => (film(rest), TEXT),
        button::Status::Hovered => (film(rest + 0.06), TEXT),
        button::Status::Pressed => (film(rest + 0.11), TEXT),
        button::Status::Disabled => (film(rest * 0.5), TEXT_OFF),
    }
}

/// Borderless button that only shows itself on hover.
pub fn quiet(radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, text_color) = surface(status, 0.0);
        button::Style {
            background: Some(bg.into()),
            text_color,
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..Default::default()
        }
    }
}

/// Standard glass button.
pub fn glass(radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, text_color) = surface(status, 0.07);
        button::Style {
            background: Some(bg.into()),
            text_color,
            border: border(film(0.06), radius),
            ..Default::default()
        }
    }
}

/// − / + on the dial: glass that takes the accent when pressed.
pub fn stepper(accent: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, text_color) = surface(status, 0.09);
        button::Style {
            background: Some(match status {
                button::Status::Pressed => with_alpha(accent, 0.55).into(),
                button::Status::Hovered => with_alpha(mix(accent, Color::WHITE, 0.4), 0.24).into(),
                _ => bg.into(),
            }),
            text_color,
            border: border(film(0.07), 999.0),
            ..Default::default()
        }
    }
}

/// How a selected control is lit.
#[derive(Debug, Clone, Copy)]
pub enum Lit {
    Solid(Color),
    /// Auto spans both, so it wears both.
    HeatToCool,
}

impl Lit {
    fn background(self, alpha: f32) -> Background {
        match self {
            Self::Solid(c) => with_alpha(c, alpha).into(),
            Self::HeatToCool => Gradient::Linear(
                gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2))
                    .add_stop(0.0, with_alpha(HEAT, alpha))
                    .add_stop(1.0, with_alpha(COOL, alpha)),
            )
            .into(),
        }
    }
}

/// Toggleable surface: lit when `on`, glass (or bare, inside a track) when not.
pub fn choice(
    on: Option<Lit>,
    rest: f32,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let radius = radius.into();
        match on {
            Some(lit) => button::Style {
                background: Some(lit.background(match status {
                    button::Status::Hovered => 0.42,
                    button::Status::Pressed => 0.50,
                    button::Status::Disabled => 0.16,
                    button::Status::Active => 0.34,
                })),
                text_color: TEXT,
                border: Border {
                    radius,
                    ..Border::default()
                },
                ..Default::default()
            },
            None => {
                let (bg, text_color) = surface(status, rest);
                button::Style {
                    background: Some(bg.into()),
                    text_color,
                    border: Border {
                        radius,
                        ..Border::default()
                    },
                    ..Default::default()
                }
            }
        }
    }
}

/// The one thing to do on a screen.
pub fn primary(accent: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(
            match status {
                button::Status::Active => accent,
                button::Status::Hovered => mix(accent, Color::WHITE, 0.18),
                button::Status::Pressed => mix(accent, Color::BLACK, 0.12),
                button::Status::Disabled => with_alpha(accent, 0.3),
            }
            .into(),
        ),
        text_color: INK_DARK,
        border: Border {
            radius: 14.0.into(),
            ..Border::default()
        },
        ..Default::default()
    }
}

pub fn danger(_theme: &Theme, status: button::Status) -> button::Style {
    let alpha = match status {
        button::Status::Hovered => 0.22,
        button::Status::Pressed => 0.30,
        _ => 0.12,
    };
    button::Style {
        background: Some(with_alpha(DANGER, alpha).into()),
        text_color: DANGER,
        border: Border {
            radius: 14.0.into(),
            ..Border::default()
        },
        ..Default::default()
    }
}

// --- Inputs ---

pub fn field(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let (line, fill) = match status {
        text_input::Status::Active => (film(0.09), film(0.05)),
        text_input::Status::Hovered => (film(0.18), film(0.06)),
        text_input::Status::Focused { .. } => (HEAT_BRIGHT, film(0.07)),
        text_input::Status::Disabled => (film(0.04), film(0.02)),
    };
    text_input::Style {
        background: fill.into(),
        border: border(line, 12.0),
        icon: TEXT_SOFT,
        placeholder: TEXT_FAINT,
        value: if matches!(status, text_input::Status::Disabled) {
            TEXT_FAINT
        } else {
            TEXT
        },
        selection: with_alpha(HEAT, 0.4),
    }
}

pub fn device_picker(_theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let fill = match status {
        pick_list::Status::Active => 0.0,
        pick_list::Status::Hovered => 0.07,
        pick_list::Status::Opened { .. } => 0.10,
    };
    pick_list::Style {
        text_color: TEXT,
        placeholder_color: TEXT_SOFT,
        handle_color: TEXT_FAINT,
        background: film(fill).into(),
        border: Border {
            radius: 11.0.into(),
            ..Border::default()
        },
    }
}

pub fn menu(_theme: &Theme) -> iced::overlay::menu::Style {
    iced::overlay::menu::Style {
        background: color_hex(0x232328).into(),
        border: border(film(0.10), 12.0),
        text_color: TEXT_SOFT,
        selected_text_color: TEXT,
        selected_background: film(0.10).into(),
        shadow: Shadow {
            color: with_alpha(Color::BLACK, 0.45),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
    }
}

pub fn switch(accent: Color) -> impl Fn(&Theme, toggler::Status) -> toggler::Style {
    move |_, status| {
        let (on, hovered) = match status {
            toggler::Status::Active { is_toggled } | toggler::Status::Disabled { is_toggled } => {
                (is_toggled, false)
            }
            toggler::Status::Hovered { is_toggled } => (is_toggled, true),
        };
        let background = match (on, hovered) {
            (true, false) => accent,
            (true, true) => mix(accent, Color::WHITE, 0.12),
            (false, false) => film(0.14),
            (false, true) => film(0.20),
        };
        toggler::Style {
            background: background.into(),
            background_border_width: 0.0,
            background_border_color: Color::TRANSPARENT,
            foreground: Color::WHITE.into(),
            foreground_border_width: 0.0,
            foreground_border_color: Color::TRANSPARENT,
            text_color: Some(TEXT),
            border_radius: None,
            padding_ratio: 0.12,
        }
    }
}

pub fn scroller(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let alpha = match status {
        scrollable::Status::Active { .. } => 0.12,
        scrollable::Status::Hovered { .. } => 0.22,
        scrollable::Status::Dragged { .. } => 0.32,
    };
    let mut style = scrollable::default(theme, status);
    style.vertical_rail.background = None;
    style.vertical_rail.border = Border::default();
    style.vertical_rail.scroller.background = film(alpha).into();
    style.vertical_rail.scroller.border = Border {
        radius: 4.0.into(),
        ..Border::default()
    };
    style
}
