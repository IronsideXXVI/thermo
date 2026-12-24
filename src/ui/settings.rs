//! Preferences and the Google account connection.

use crate::domain::{TempUnit, TempUnitPreference};
use crate::state::{AppState, Message};
use crate::ui::controls::{notice, segment, wide_button};
use crate::ui::header::back_bar;
use crate::ui::theme::{self, ECO, HEAT_BRIGHT, Lit, NEUTRAL, TEXT, TEXT_FAINT, TEXT_SOFT};
use crate::ui::{READING_WIDTH, page};
use iced::alignment::Vertical;
use iced::widget::text::Wrapping;
use iced::widget::{Column, column, container, row, rule, space, text, toggler};
use iced::{Element, Length, Size};

const POLL_PRESETS: [u64; 3] = [30, 60, 120];
const CONTROL_WIDTH: f32 = 224.0;

pub fn view(state: &AppState, window: Size) -> Element<'_, Message> {
    let narrow = window.width < 500.0;
    let mut content = column![back_bar("Settings", Message::ToggleSettings)].spacing(18);
    content = content.push(notice(state));
    content = content.push(preferences(state, narrow));
    content = content.push(if state.is_demo() {
        demo_section(state)
    } else {
        account_section(state, narrow)
    });
    content = content.push(
        text(concat!("Thermo ", env!("CARGO_PKG_VERSION")))
            .size(12.5)
            .color(TEXT_FAINT),
    );
    page(content, window, READING_WIDTH)
}

fn preferences(state: &AppState, narrow: bool) -> Element<'_, Message> {
    let unit = state.config.temperature_unit;
    let unit_detail = match (unit, state.active_thermostat().map(|t| t.device_temp_scale)) {
        (TempUnitPreference::Auto, Some(TempUnit::Fahrenheit)) => "Matching your thermostat (°F)",
        (TempUnitPreference::Auto, Some(TempUnit::Celsius)) => "Matching your thermostat (°C)",
        (TempUnitPreference::Auto, None) => "Matches your thermostat",
        _ => "Only changes how Thermo shows it",
    };
    let units = segments(
        [
            ("Auto", TempUnitPreference::Auto),
            ("°F", TempUnitPreference::Fahrenheit),
            ("°C", TempUnitPreference::Celsius),
        ]
        .map(|(label, pref)| {
            (
                label.to_string(),
                unit == pref,
                Message::SetTempUnitPreference(pref),
            )
        }),
    );

    let polls = segments(POLL_PRESETS.map(|secs| {
        let label = match secs {
            60 => "1m".to_string(),
            120 => "2m".to_string(),
            _ => format!("{secs}s"),
        };
        (
            label,
            state.config.poll_interval_secs == secs,
            Message::SetPollIntervalSecs(secs),
        )
    }));

    let auto_exit = state.config.auto_exit_eco_on_temp_adjust;
    section(vec![
        setting("Temperature", unit_detail, units, narrow),
        setting(
            "Check for changes every",
            "Slows to a minute or more in the background",
            polls,
            narrow,
        ),
        // A switch is small enough to stay beside its label at any width.
        setting(
            "Leave Eco automatically",
            if auto_exit {
                "Changing the temperature turns Eco off"
            } else {
                "Thermo asks before turning Eco off"
            },
            toggler(auto_exit)
                .size(26.0)
                .style(theme::switch(ECO))
                .on_toggle(Message::SetAutoExitEco)
                .into(),
            false,
        ),
    ])
}

fn demo_section(state: &AppState) -> Element<'_, Message> {
    let mut content = column![
        text("You’re in the demo").size(14.5).font(theme::SEMIBOLD),
        text("These two thermostats are simulated. Nothing you change here leaves this computer.")
            .size(13)
            .color(TEXT_SOFT),
    ]
    .spacing(4);
    content = content.push(space().height(8));
    if state.can_exit_demo() {
        content = content.push(wide_button(
            "Back to my thermostats",
            theme::primary(HEAT_BRIGHT),
            Message::ExitDemoMode,
        ));
    } else {
        content = content.push(wide_button(
            "Connect my Nest",
            theme::primary(HEAT_BRIGHT),
            Message::ReconnectGoogleNest,
        ));
    }
    container(content)
        .padding(18)
        .width(Length::Fill)
        .style(theme::card)
        .into()
}

fn account_section(state: &AppState, narrow: bool) -> Element<'_, Message> {
    let connected = state.backend.is_some() && !state.needs_reauth;
    let status = if state.needs_reauth {
        "Sign-in expired"
    } else if connected {
        "Connected"
    } else {
        "Not connected"
    };
    let project = state
        .config
        .project_id
        .as_deref()
        .map_or_else(|| "Not set".to_string(), truncate_id);

    let actions: Element<'_, Message> = if state.confirm_sign_out {
        column![
            text("Sign out? You’ll need your client secret to connect again.")
                .size(13)
                .color(TEXT_SOFT),
            row![
                wide_button("Cancel", theme::glass(14.0), Message::CancelSignOut),
                wide_button("Sign out", theme::danger, Message::SignOut),
            ]
            .spacing(8)
        ]
        .spacing(12)
        .into()
    } else if state.backend.is_some() {
        row![
            wide_button(
                "Reconnect",
                theme::glass(14.0),
                Message::ReconnectGoogleNest
            ),
            wide_button("Sign out", theme::danger, Message::AskSignOut),
        ]
        .spacing(8)
        .into()
    } else {
        wide_button(
            "Connect my Nest",
            theme::primary(HEAT_BRIGHT),
            Message::ReconnectGoogleNest,
        )
        .into()
    };

    let value = |v: String| {
        text(v)
            .size(13.5)
            .color(TEXT_SOFT)
            .wrapping(Wrapping::WordOrGlyph)
            .into()
    };
    section(vec![
        setting("Google account", "", value(status.to_string()), false),
        setting("Project", "", value(project), false),
        setting(
            "Redirect address",
            "",
            value(state.config.redirect_uri()),
            narrow,
        ),
        actions,
        wide_button("Try the demo", theme::quiet(14.0), Message::EnterDemoMode).into(),
    ])
}

/// Card of rows divided by hairlines.
fn section(rows: Vec<Element<'_, Message>>) -> Element<'_, Message> {
    let mut list = Column::new().spacing(14);
    for (i, item) in rows.into_iter().enumerate() {
        if i > 0 {
            list = list.push(
                rule::horizontal(1).style(|_theme: &iced::Theme| rule::Style {
                    color: theme::with_alpha(iced::Color::WHITE, 0.06),
                    radius: 0.0.into(),
                    fill_mode: rule::FillMode::Full,
                    snap: true,
                }),
            );
        }
        list = list.push(item);
    }
    container(list)
        .padding(18)
        .width(Length::Fill)
        .style(theme::card)
        .into()
}

/// Label on the left, control on the right; the control drops below when `narrow`.
fn setting<'a>(
    title: &'a str,
    detail: &'a str,
    control: Element<'a, Message>,
    narrow: bool,
) -> Element<'a, Message> {
    let mut label = column![text(title).size(14.5).font(theme::MEDIUM).color(TEXT)].spacing(3);
    if !detail.is_empty() {
        label = label.push(text(detail).size(13).color(TEXT_SOFT));
    }
    if narrow {
        column![label, control].spacing(11).into()
    } else {
        row![label.width(Length::Fill), control]
            .spacing(16)
            .align_y(Vertical::Center)
            .into()
    }
}

fn segments<'a, const N: usize>(options: [(String, bool, Message); N]) -> Element<'a, Message> {
    let items = options.map(|(label, on, message)| {
        segment(
            text(label)
                .size(13.5)
                .font(theme::MEDIUM)
                .color(if on { TEXT } else { TEXT_SOFT }),
            on.then_some(Lit::Solid(NEUTRAL)),
            32.0,
        )
        .on_press(message)
        .into()
    });
    container(row(items).spacing(2))
        .padding(4)
        .width(CONTROL_WIDTH)
        .style(theme::track(14.0))
        .into()
}

fn truncate_id(id: &str) -> String {
    let chars: Vec<char> = id.chars().collect();
    if chars.len() <= 16 {
        return id.to_string();
    }
    let head: String = chars[..8].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::truncate_id;

    #[test]
    fn long_ids_are_shortened_without_splitting_characters() {
        assert_eq!(truncate_id("short"), "short");
        assert_eq!(truncate_id("12345678-aaaa-bbbb-9999"), "12345678…9999");
        assert_eq!(truncate_id("ééééééééééééééééééé"), "éééééééé…éééé");
    }
}
