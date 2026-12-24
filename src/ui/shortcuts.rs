//! Keyboard shortcuts sheet (`?`).

use crate::state::Message;
use crate::ui::controls::sheet;
use crate::ui::theme::{self, TEXT_SOFT};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, space, text};
use iced::{Element, Size};

const SHORTCUTS: &[(&[&str], &str)] = &[
    (&["↑", "↓"], "Change the temperature"),
    (&["←", "→"], "Choose heat or cool in Auto"),
    (&["Shift", "↑↓"], "Change cool in Auto"),
    (&["1", "2", "3", "4"], "Heat, Cool, Auto, Off"),
    (&["E"], "Eco on or off"),
    (&["F"], "Fan timer"),
    (&["D"], "Next thermostat"),
    (&["R"], "Refresh"),
    (&[","], "Settings"),
    (&["Esc"], "Close or go back"),
    (&["Q"], "Quit"),
];

pub fn view<'a>(window: Size) -> Element<'a, Message> {
    let rows = SHORTCUTS.iter().map(|&(keys, action)| {
        let caps = row(keys.iter().map(|&key| {
            container(text(key).size(12.5).font(theme::MEDIUM))
                .padding([3, 8])
                .style(theme::keycap)
                .into()
        }))
        .spacing(4);
        row![
            text(action).size(13.5).color(TEXT_SOFT),
            space::horizontal(),
            caps
        ]
        .spacing(12)
        .align_y(Vertical::Center)
        .into()
    });
    sheet("Keyboard shortcuts", column(rows).spacing(9), window, 400.0)
}
