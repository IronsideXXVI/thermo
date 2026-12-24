//! Root view: picks the screen, sizes it to the window, and layers any open sheet on top.

pub mod controls;
pub mod dial;
#[cfg(test)]
mod gallery;
pub mod header;
pub mod icons;
pub mod layout;
pub mod onboarding;
pub mod settings;
pub mod shortcuts;
pub mod theme;

use crate::state::{AppState, Closing, Message, Screen};
use crate::ui::icons::Icon;
use crate::ui::layout::{Direction, Layout};
use crate::ui::theme::{TEXT_FAINT, TEXT_SOFT};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{
    center, center_x, column, container, responsive, row, scrollable, space, stack, text,
};
use iced::{Element, Length, Padding, Size};

/// Widest a column of settings or form fields should run.
pub const READING_WIDTH: f32 = 560.0;

pub fn view(state: &AppState) -> Element<'_, Message> {
    responsive(move |window| {
        let screen = match state.screen {
            Screen::Welcome => onboarding::view_welcome(state, window),
            Screen::Onboarding => onboarding::view_onboarding(state, window),
            Screen::Settings => settings::view(state, window),
            Screen::Main => view_main(state, window),
        };
        let base = container(screen)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::ground);

        stack![base].push(open_sheet(state, window)).into()
    })
    .into()
}

fn open_sheet(state: &AppState, window: Size) -> Option<Element<'_, Message>> {
    if matches!(state.closing, Closing::Asking | Closing::Waiting) {
        return Some(controls::close_sheet(state, window));
    }
    if state.show_shortcuts {
        return Some(shortcuts::view(window));
    }
    if state.screen != Screen::Main {
        return None;
    }
    if let Some(prompt) = &state.eco_prompt {
        return Some(controls::eco_sheet(prompt, window));
    }
    let tstat = state.active_thermostat()?;
    (state.fan_expanded && tstat.fan.is_some()).then(|| controls::fan_sheet(state, tstat, window))
}

fn view_main(state: &AppState, window: Size) -> Element<'_, Message> {
    // Below this there is only room for the dial; the keyboard covers the rest.
    let show_header = window.height >= 190.0 && window.width >= 190.0;
    let roomy = window.width >= 340.0 && window.height >= 320.0;
    let pad = (window.width.min(window.height) * 0.04).clamp(8.0, 28.0);

    let body = responsive(move |space| {
        let Some(tstat) = state.active_thermostat() else {
            return view_empty(state);
        };
        let layout = Layout::fit(space);
        let unit = state.display_unit();
        let dial = dial::view(tstat, unit, state.auto_handle, layout.dial);
        let deck = controls::deck(state, tstat, unit, layout);
        match layout.direction {
            Direction::Stacked => center(
                column![dial, deck]
                    .spacing(layout.gap)
                    .align_x(Horizontal::Center),
            ),
            Direction::Beside => center(
                row![dial, deck]
                    .spacing(layout.gap)
                    .align_y(Vertical::Center),
            ),
        }
        .into()
    });

    let notice = controls::notice(state);
    if !show_header {
        return stack![container(body).padding(pad)]
            .push(notice.map(|n| container(n).padding(pad)))
            .into();
    }

    // In short tiles a notice floats over the dial instead of squeezing it.
    let (inline, floating) = if window.height >= 420.0 {
        (notice, None)
    } else {
        // With no thermostat loaded, the empty state already explains what went wrong.
        (None, notice.filter(|_| state.active_thermostat().is_some()))
    };
    let header = container(header::view(state, roomy, window.width))
        .padding(Padding::new(pad * 0.7).bottom(0).left((pad - 8.0).max(4.0)));
    let main = column![header]
        .push(inline.map(|n| container(n).padding(Padding::ZERO.horizontal(pad).top(8))))
        .push(
            container(body)
                .padding(Padding::new(pad).top(pad * 0.4))
                .height(Length::Fill),
        );
    stack![main]
        .push(floating.map(|n| {
            container(n)
                .padding(pad)
                .align_bottom(Length::Fill)
                .width(Length::Fill)
        }))
        .into()
}

/// Shown until there is a thermostat to control: still loading, unreachable, or none linked.
fn view_empty(state: &AppState) -> Element<'_, Message> {
    let (title, detail) = if state.is_loading {
        ("Finding your thermostats", "This takes a moment.")
    } else if state.last_synced_at.is_none() {
        (
            "Couldn’t load your thermostats",
            "Thermo will try again shortly, or you can retry now.",
        )
    } else {
        (
            "No thermostats found",
            "Check that your Nest is set up in Google Home, then reconnect and allow access to it.",
        )
    };
    let mut content = column![
        Icon::Auto.view(30.0, TEXT_FAINT),
        text(title).size(18).font(theme::SEMIBOLD),
        text(detail)
            .size(13.5)
            .color(TEXT_SOFT)
            .align_x(Horizontal::Center),
    ]
    .spacing(10)
    .max_width(340)
    .align_x(Horizontal::Center);
    if !state.is_loading {
        content = content.push(space().height(4));
        content = content.push(
            row![
                controls::wide_button("Retry", theme::glass(14.0), Message::RefreshNow),
                controls::wide_button(
                    "Reconnect",
                    theme::glass(14.0),
                    Message::ReconnectGoogleNest
                ),
            ]
            .spacing(8),
        );
    }
    center(content).into()
}

/// Scrolling page with a centred column, used by every screen except the thermostat itself.
fn page<'a>(
    content: impl Into<Element<'a, Message>>,
    window: Size,
    max_width: f32,
) -> Element<'a, Message> {
    let pad = (window.width * 0.045).clamp(12.0, 28.0);
    scrollable(center_x(
        container(content)
            .padding([pad * 0.8, pad])
            .max_width(max_width + pad * 2.0),
    ))
    .direction(controls::thin_scrollbar())
    .style(theme::scroller)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
