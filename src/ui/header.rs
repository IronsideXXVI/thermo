//! Top bar: which thermostat, whether a change is still on its way, and the way to everything else.

use crate::state::{AppState, Message};
use crate::ui::controls::with_tip;
use crate::ui::icons::Icon;
use crate::ui::theme::{self, TEXT, TEXT_FAINT, TEXT_SOFT, WARNING};
use iced::alignment::Vertical;
use iced::widget::text::Wrapping;
use iced::widget::{button, center, column, container, pick_list, row, space, text, tooltip};
use iced::{Element, Length, Padding};

#[derive(Debug, Clone, PartialEq, Eq)]
struct DeviceChoice {
    id: String,
    name: String,
}

impl std::fmt::Display for DeviceChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// `roomy` adds a second line for the status and the less essential buttons.
pub fn view(state: &AppState, roomy: bool, width: f32) -> Element<'_, Message> {
    let active = state.active_thermostat();
    let title_size = if roomy { 17.0 } else { 15.0 };
    // The picker's hover fill needs padding; pull everything left so text still meets the margin.
    let inset = 8.0;

    // The toolkit clips rather than ellipsises, so shorten names to what the bar can hold.
    let room_for_title = width - if roomy { 190.0 } else { 120.0 };
    let max_chars = (room_for_title / (title_size * 0.58)).max(4.0) as usize;

    let title: Element<'_, Message> = if state.devices.len() > 1 {
        let choices: Vec<DeviceChoice> = state
            .devices
            .iter()
            .map(|d| DeviceChoice {
                id: d.id.clone(),
                name: shorten(&d.name, max_chars),
            })
            .collect();
        let selected = active.and_then(|t| choices.iter().find(|c| c.id == t.id).cloned());
        pick_list(choices, selected, |choice| Message::SelectDevice(choice.id))
            .text_size(title_size)
            .font(theme::SEMIBOLD)
            .padding([3.0, inset])
            .style(theme::device_picker)
            .menu_style(theme::menu)
            .into()
    } else {
        container(
            text(active.map_or("Thermo".to_string(), |d| shorten(&d.name, max_chars)))
                .size(title_size)
                .font(theme::SEMIBOLD)
                .wrapping(Wrapping::None),
        )
        .padding([3.0, inset])
        .into()
    };

    let status = state.status_label();
    let mut left = column![title];
    if roomy {
        let mut line = row![].spacing(6).align_y(Vertical::Center);
        if state.is_demo() {
            line = line.push(text("Demo").size(12.5).font(theme::MEDIUM).color(WARNING));
            if status.is_some() {
                line = line.push(text("·").size(12.5).color(TEXT_FAINT));
            }
        }
        line = line.push(status.clone().map(|status| {
            text(status)
                .size(12.5)
                .color(TEXT_FAINT)
                .wrapping(Wrapping::None)
        }));
        // Usually empty, but always there, so nothing moves when a status comes and goes. The
        // padding above centers the name on the buttons.
        left = left
            .push(
                container(line)
                    .height(17)
                    .padding(Padding::ZERO.left(inset)),
            )
            .padding(Padding::ZERO.top(5));
    }

    let busy = state.is_syncing || state.is_saving();
    let action = |icon: Icon, ink, tip: String, press: Option<Message>| {
        let side = if roomy { 38.0 } else { 32.0 };
        with_tip(
            button(center(icon.view(20.0, ink)))
                .width(side)
                .height(side)
                .padding(0)
                .style(theme::quiet(12.0))
                .on_press_maybe(press),
            tip,
            tooltip::Position::Bottom,
        )
    };

    let refresh_tip = match status {
        Some(status) if !roomy => format!("Refresh · {status}"),
        _ => "Refresh".to_string(),
    };
    let mut right = row![action(
        Icon::Refresh,
        if busy { TEXT } else { TEXT_SOFT },
        refresh_tip,
        (!state.is_syncing).then_some(Message::RefreshNow),
    )]
    .spacing(2)
    .align_y(Vertical::Center);
    if roomy {
        right = right.push(action(
            Icon::Keyboard,
            TEXT_SOFT,
            "Keyboard shortcuts".to_string(),
            Some(Message::ToggleShortcuts),
        ));
    }
    right = right.push(action(
        Icon::Sliders,
        TEXT_SOFT,
        "Settings".to_string(),
        Some(Message::ToggleSettings),
    ));

    row![
        container(left).width(Length::Fill).clip(true),
        space().width(4),
        right
    ]
    .align_y(if roomy {
        Vertical::Top
    } else {
        Vertical::Center
    })
    .into()
}

fn shorten(name: &str, max_chars: usize) -> String {
    if name.chars().count() <= max_chars {
        return name.to_string();
    }
    let kept: String = name.chars().take(max_chars - 1).collect();
    format!("{}…", kept.trim_end())
}

/// Header for secondary screens: a way back and a title.
pub fn back_bar<'a>(title: &'a str, back: Message) -> Element<'a, Message> {
    row![
        button(center(Icon::Back.view(20.0, TEXT_SOFT)))
            .width(38)
            .height(38)
            .padding(0)
            .style(theme::quiet(12.0))
            .on_press(back),
        text(title).size(18).font(theme::SEMIBOLD),
    ]
    .spacing(6)
    .align_y(Vertical::Center)
    .into()
}
