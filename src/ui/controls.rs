//! Everything around the dial: mode, Eco and Fan controls, notices, and the sheets they open.

use crate::domain::{
    FAN_PRESETS, TempUnit, Thermostat, ThermostatMode, format_countdown, format_temp,
};
use crate::state::{AppState, BannerKind, Closing, EcoAdjustPrompt, Message};
use crate::ui::icons::Icon;
use crate::ui::layout::{
    DECK_GAP, Deck, Direction, ICON_CELL, ICON_GAP, Layout, MODE_BAR_HEIGHT, TILE_HEIGHT,
};
use crate::ui::theme::{
    self, COOL, COOL_BRIGHT, DANGER, ECO, ECO_BRIGHT, FAN, FAN_BRIGHT, HEAT, HEAT_BRIGHT, Lit,
    NEUTRAL, TEXT, TEXT_FAINT, TEXT_OFF, TEXT_SOFT, WARNING,
};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::Wrapping;
use iced::widget::{
    Button, button, center, column, container, mouse_area, opaque, row, scrollable, space, text,
    tooltip,
};
use iced::{Color, Element, Length, Size};

fn mode_icon(mode: ThermostatMode) -> Icon {
    match mode {
        ThermostatMode::Heat => Icon::Flame,
        ThermostatMode::Cool => Icon::Snowflake,
        ThermostatMode::HeatCool => Icon::Auto,
        ThermostatMode::Off => Icon::Power,
    }
}

fn mode_look(mode: ThermostatMode) -> (Lit, Color) {
    match mode {
        ThermostatMode::Heat => (Lit::Solid(HEAT), HEAT_BRIGHT),
        ThermostatMode::Cool => (Lit::Solid(COOL), COOL_BRIGHT),
        ThermostatMode::HeatCool => (Lit::HeatToCool, TEXT),
        ThermostatMode::Off => (Lit::Solid(NEUTRAL), TEXT),
    }
}

pub fn with_tip<'a>(
    content: impl Into<Element<'a, Message>>,
    tip: impl Into<String>,
    position: tooltip::Position,
) -> Element<'a, Message> {
    tooltip(
        content,
        container(text(tip.into()).size(12.5))
            .padding([6, 10])
            .style(theme::tooltip),
        position,
    )
    .gap(6)
    .into()
}

/// One option in a segmented control, shared with Settings.
pub fn segment<'a>(
    content: impl Into<Element<'a, Message>>,
    on: Option<Lit>,
    height: f32,
) -> Button<'a, Message> {
    button(center(content))
        .width(Length::FillPortion(1))
        .height(height)
        .padding(0)
        .style(theme::choice(on, 0.0, height * 0.32))
}

/// The controls that accompany the dial, in whichever form the layout chose.
pub fn deck<'a>(
    state: &'a AppState,
    tstat: &'a Thermostat,
    unit: TempUnit,
    layout: Layout,
) -> Element<'a, Message> {
    match layout.deck {
        Deck::Full => column![
            mode_bar(tstat, layout.scale),
            row![
                eco_tile(tstat, unit, layout.scale),
                fan_tile(state, tstat, layout.scale)
            ]
            .spacing(DECK_GAP * layout.scale)
        ]
        .spacing(DECK_GAP * layout.scale)
        .width(layout.deck_width)
        .into(),
        Deck::Icons => {
            let [heat, cool, auto, off] = ThermostatMode::ALL.map(|m| mode_button(tstat, m));
            let (eco, fan) = (eco_button(tstat), fan_button(state, tstat));
            match layout.direction {
                Direction::Stacked => row![heat, cool, auto, off, eco, fan]
                    .spacing(ICON_GAP)
                    .into(),
                Direction::Beside => column![
                    row![heat, cool, auto].spacing(ICON_GAP),
                    row![off, eco, fan].spacing(ICON_GAP)
                ]
                .spacing(ICON_GAP)
                .into(),
            }
        }
        Deck::Hidden => space().into(),
    }
}

fn mode_bar(tstat: &Thermostat, s: f32) -> Element<'_, Message> {
    let segments = ThermostatMode::ALL.map(|mode| {
        let on = tstat.mode == mode;
        let supported = tstat.supports_mode(mode);
        let enabled = tstat.is_online() && supported;
        let (lit, bright) = mode_look(mode);
        let ink = match (enabled, on) {
            (false, _) => TEXT_OFF,
            (true, true) => TEXT,
            (true, false) => TEXT_SOFT,
        };
        let icon_ink = if on && enabled { bright } else { ink };
        let content = row![
            mode_icon(mode).view(17.0 * s, icon_ink),
            text(mode.display_label())
                .size(13.5 * s)
                .font(theme::MEDIUM)
                .color(ink)
                .wrapping(Wrapping::None),
        ]
        .spacing(5.0 * s)
        .align_y(Vertical::Center);

        let segment = segment(content, on.then_some(lit), MODE_BAR_HEIGHT * s - 10.0)
            .on_press_maybe(enabled.then_some(Message::SetMode(mode)));
        if supported {
            segment.into()
        } else {
            container(with_tip(
                segment.width(Length::Fill),
                "Your system doesn’t support this mode",
                tooltip::Position::Top,
            ))
            .width(Length::FillPortion(1))
            .into()
        }
    });

    container(row(segments).spacing(2))
        .padding(4)
        .height(MODE_BAR_HEIGHT * s)
        .style(theme::track(MODE_BAR_HEIGHT * s * 0.36))
        .into()
}

/// Half-width control: icon, name, and what it's doing now. The whole tile is the target.
struct Tile {
    icon: Icon,
    title: &'static str,
    status: String,
    on: bool,
    accent: Color,
    bright: Color,
    press: Option<Message>,
}

impl Tile {
    fn view<'a>(self, s: f32) -> Element<'a, Message> {
        let enabled = self.press.is_some();
        let (title_ink, status_ink, icon_ink) = match (enabled, self.on) {
            (false, _) => (TEXT_FAINT, TEXT_FAINT, TEXT_OFF),
            (true, true) => (TEXT, self.bright, self.bright),
            (true, false) => (TEXT, TEXT_SOFT, TEXT_SOFT),
        };
        let content = row![
            self.icon.view(22.0 * s, icon_ink),
            column![
                text(self.title)
                    .size(14.0 * s)
                    .font(theme::SEMIBOLD)
                    .color(title_ink)
                    .wrapping(Wrapping::None),
                text(self.status)
                    .size(12.5 * s)
                    .color(status_ink)
                    .wrapping(Wrapping::None),
            ]
            .spacing(1),
        ]
        .spacing(10.0 * s)
        .align_y(Vertical::Center);

        button(
            container(content)
                .center_y(Length::Fill)
                .width(Length::Fill)
                .clip(true),
        )
        .width(Length::FillPortion(1))
        .height(TILE_HEIGHT * s)
        .padding([0.0, 13.0 * s])
        .style(theme::choice(
            self.on.then_some(Lit::Solid(self.accent)),
            0.07,
            20.0 * s,
        ))
        .on_press_maybe(self.press)
        .into()
    }
}

fn eco_range(tstat: &Thermostat, unit: TempUnit) -> String {
    format!(
        "{} – {}",
        format_temp(tstat.eco.heat_celsius, unit),
        format_temp(tstat.eco.cool_celsius, unit)
    )
}

fn eco_press(tstat: &Thermostat) -> Option<Message> {
    (tstat.is_online() && tstat.eco.supports_manual_eco())
        .then(|| Message::ToggleEco(!tstat.is_eco_active()))
}

fn eco_tile<'a>(tstat: &Thermostat, unit: TempUnit, s: f32) -> Element<'a, Message> {
    let on = tstat.is_eco_active();
    Tile {
        icon: Icon::Leaf,
        title: "Eco",
        status: if !tstat.eco.supports_manual_eco() {
            "Not available".to_string()
        } else if on {
            eco_range(tstat, unit)
        } else {
            "Off".to_string()
        },
        on,
        accent: ECO,
        bright: ECO_BRIGHT,
        press: eco_press(tstat),
    }
    .view(s)
}

fn fan_running(state: &AppState, tstat: &Thermostat) -> bool {
    tstat
        .fan
        .as_ref()
        .is_some_and(|fan| fan.is_running_at(state.now))
}

fn fan_remaining(state: &AppState, tstat: &Thermostat) -> Option<String> {
    let left = tstat.fan.as_ref()?.remaining_at(state.now)?;
    Some(format!("{} left", format_countdown(left)))
}

fn fan_press(tstat: &Thermostat) -> Option<Message> {
    (tstat.is_online() && tstat.fan.is_some()).then_some(Message::ToggleFanExpanded)
}

fn fan_tile<'a>(state: &AppState, tstat: &Thermostat, s: f32) -> Element<'a, Message> {
    let on = fan_running(state, tstat);
    let tile = Tile {
        icon: Icon::Fan,
        title: "Fan",
        status: match (&tstat.fan, on) {
            (None, _) => "Not wired".to_string(),
            (_, true) => fan_remaining(state, tstat).unwrap_or_else(|| "On".to_string()),
            _ => "Off".to_string(),
        },
        on,
        accent: FAN,
        bright: FAN_BRIGHT,
        press: fan_press(tstat),
    }
    .view(s);
    if tstat.fan.is_some() {
        tile
    } else {
        container(with_tip(
            tile,
            "This thermostat has no fan wire, so it can’t run the fan alone",
            tooltip::Position::Top,
        ))
        .width(Length::FillPortion(1))
        .into()
    }
}

fn icon_button<'a>(
    icon: Icon,
    tip: &'static str,
    lit: Option<(Lit, Color)>,
    press: Option<Message>,
) -> Element<'a, Message> {
    let ink = match (&press, lit) {
        (None, _) => TEXT_OFF,
        (_, Some((_, bright))) => bright,
        _ => TEXT_SOFT,
    };
    with_tip(
        button(center(icon.view(20.0, ink)))
            .width(ICON_CELL)
            .height(ICON_CELL)
            .padding(0)
            .style(theme::choice(lit.map(|(l, _)| l), 0.07, 14.0))
            .on_press_maybe(press),
        tip,
        tooltip::Position::Top,
    )
}

fn mode_button<'a>(tstat: &Thermostat, mode: ThermostatMode) -> Element<'a, Message> {
    icon_button(
        mode_icon(mode),
        mode.display_label(),
        (tstat.mode == mode).then(|| mode_look(mode)),
        (tstat.is_online() && tstat.supports_mode(mode)).then_some(Message::SetMode(mode)),
    )
}

fn eco_button<'a>(tstat: &Thermostat) -> Element<'a, Message> {
    icon_button(
        Icon::Leaf,
        "Eco",
        tstat
            .is_eco_active()
            .then_some((Lit::Solid(ECO), ECO_BRIGHT)),
        eco_press(tstat),
    )
}

fn fan_button<'a>(state: &AppState, tstat: &Thermostat) -> Element<'a, Message> {
    icon_button(
        Icon::Fan,
        "Fan",
        fan_running(state, tstat).then_some((Lit::Solid(FAN), FAN_BRIGHT)),
        fan_press(tstat),
    )
}

// --- Notices ---

/// Status strip beneath the header, or nothing when all is well.
pub fn notice(state: &AppState) -> Option<Element<'_, Message>> {
    let Some(banner) = &state.banner else {
        let offline = state.screen == crate::state::Screen::Main
            && state.active_thermostat().is_some_and(|t| !t.is_online());
        return offline.then(|| {
            strip(
                Icon::Alert,
                WARNING,
                "This thermostat has lost its connection. Check its Wi-Fi or power.",
                None,
            )
        });
    };
    let (icon, accent) = match banner.kind {
        BannerKind::Info => (Icon::Check, ECO_BRIGHT),
        BannerKind::Warning | BannerKind::RateLimit => (Icon::Alert, WARNING),
        BannerKind::Error => (Icon::Alert, DANGER),
    };
    let dismiss = button(Icon::Close.view(15.0, TEXT_SOFT))
        .padding(6)
        .style(theme::quiet(9.0))
        .on_press(Message::DismissBanner);
    let mut actions = row![].spacing(4).align_y(Vertical::Center);
    if banner.needs_reauth {
        actions = actions.push(
            button(text("Reconnect").size(12.5).font(theme::MEDIUM))
                .padding([6, 11])
                .style(theme::glass(10.0))
                .on_press(Message::ReconnectGoogleNest),
        );
    }
    Some(strip(
        icon,
        accent,
        &banner.message,
        Some(actions.push(dismiss).into()),
    ))
}

fn strip<'a>(
    icon: Icon,
    accent: Color,
    message: &'a str,
    actions: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let line = row![
        icon.view(17.0, accent),
        text(message).size(13).width(Length::Fill)
    ]
    .push(actions)
    .spacing(10)
    .align_y(Vertical::Center);
    container(
        container(line)
            .padding([8, 12])
            .max_width(560)
            .style(theme::tint(accent, 14.0)),
    )
    .center_x(Length::Fill)
    .into()
}

// --- Sheets ---

/// Modal card over everything else. Clicking outside, or Esc, closes it.
pub fn sheet<'a>(
    title: &'a str,
    body: impl Into<Element<'a, Message>>,
    window: Size,
    max_width: f32,
) -> Element<'a, Message> {
    let tight = window.width < 360.0 || window.height < 320.0;
    let (margin, pad) = if tight { (8.0, 14.0) } else { (20.0, 20.0) };
    let header = row![
        text(title).size(16.5).font(theme::SEMIBOLD),
        space::horizontal(),
        button(Icon::Close.view(17.0, TEXT_SOFT))
            .padding(6)
            .style(theme::quiet(10.0))
            .on_press(Message::DismissOverlay),
    ]
    .align_y(Vertical::Center);

    let card = container(
        column![
            container(header).padding(iced::Padding::ZERO.horizontal(pad)),
            scrollable(container(body).padding(iced::Padding::ZERO.horizontal(pad)))
                .direction(thin_scrollbar())
                .style(theme::scroller)
        ]
        .spacing(if tight { 8 } else { 12 }),
    )
    .padding(iced::Padding::ZERO.vertical(pad))
    .max_width(max_width)
    .style(theme::sheet);

    opaque(
        mouse_area(center(opaque(card)).padding(margin).style(theme::scrim))
            .on_press(Message::DismissOverlay),
    )
}

pub fn thin_scrollbar() -> scrollable::Direction {
    scrollable::Direction::Vertical(
        scrollable::Scrollbar::new()
            .width(4)
            .scroller_width(4)
            .margin(3),
    )
}

/// Fan timer: pick how long to run it, or stop it.
pub fn fan_sheet<'a>(
    state: &'a AppState,
    tstat: &'a Thermostat,
    window: Size,
) -> Element<'a, Message> {
    let running = fan_running(state, tstat);
    let chips = |presets: &'static [(u64, &'static str)]| {
        row(presets.iter().map(|&(secs, label)| {
            button(
                text(label)
                    .size(14)
                    .font(theme::MEDIUM)
                    .width(Length::Fill)
                    .align_x(Horizontal::Center),
            )
            .padding([12, 4])
            .width(Length::FillPortion(1))
            .style(theme::glass(13.0))
            .on_press(Message::StartFanTimer(secs))
            .into()
        }))
        .spacing(8)
    };

    let intro = match (running, fan_remaining(state, tstat)) {
        (true, Some(left)) => format!("Running, {left}. Pick a time to restart the timer."),
        (true, None) => "Running. Pick a time to set a timer.".to_string(),
        _ => "Moves air without heating or cooling, then stops by itself.".to_string(),
    };
    let mut body = column![
        text(intro).size(13).color(TEXT_SOFT),
        column![chips(&FAN_PRESETS[..4]), chips(&FAN_PRESETS[4..])].spacing(8),
    ]
    .spacing(14);
    if running {
        body = body.push(wide_button(
            "Stop fan",
            theme::danger,
            Message::StopFanTimer,
        ));
    }
    sheet("Run the fan for", body, window, 380.0)
}

/// Asks before leaving Eco, since a new target can't apply while it's on.
/// Asks what to do with a change that can't be sent before quitting.
pub fn close_sheet<'a>(state: &AppState, window: Size) -> Element<'a, Message> {
    let waiting = state.closing == Closing::Waiting;
    let why = if state.outbox.is_unreachable() {
        "Thermo can’t reach Google right now, so your last change is still waiting."
    } else {
        "Google limits how often a thermostat can be changed, so your last change is still waiting."
    };
    let when = match state.outbox.longest_wait(state.now) {
        Some(secs) => format!("{why} It can go in {secs}s."),
        None => "Sending it now.".to_string(),
    };
    let body = column![text(when).size(13).color(TEXT_SOFT),]
        .push((!waiting).then(|| {
            wide_button(
                "Send it, then quit",
                theme::primary(ECO_BRIGHT),
                Message::WaitThenQuit,
            )
        }))
        .push(wide_button(
            "Quit without sending",
            theme::glass(14.0),
            Message::QuitNow,
        ))
        .spacing(10);
    let title = if waiting {
        "Quitting once it’s sent"
    } else {
        "Send your last change?"
    };
    sheet(title, body, window, 360.0)
}

pub fn eco_sheet<'a>(prompt: &'a EcoAdjustPrompt, window: Size) -> Element<'a, Message> {
    let body = column![
        text("Eco is on, so the thermostat won’t take a new temperature until you leave it.")
            .size(13)
            .color(TEXT_SOFT),
        wide_button(
            format!("Leave Eco and set {}", prompt.summary),
            theme::primary(ECO_BRIGHT),
            Message::ConfirmExitEcoAndApply,
        ),
        wide_button("Stay in Eco", theme::glass(14.0), Message::DismissEcoPrompt),
    ]
    .spacing(10);
    sheet("Leave Eco?", body, window, 360.0)
}

/// Full-width button used in sheets and forms.
pub fn wide_button<'a>(
    label: impl Into<String>,
    style: impl Fn(&iced::Theme, button::Status) -> button::Style + 'a,
    message: Message,
) -> Button<'a, Message> {
    button(
        text(label.into())
            .size(14)
            .font(theme::SEMIBOLD)
            .width(Length::Fill)
            .align_x(Horizontal::Center),
    )
    .width(Length::Fill)
    .padding([12, 16])
    .style(style)
    .on_press(message)
}
