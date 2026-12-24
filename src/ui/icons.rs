//! Line icons drawn for Thermo on a 24px grid, tinted at render time.

use iced::widget::svg::{self, Svg};
use iced::{Color, Theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Flame,
    Snowflake,
    Auto,
    Power,
    Leaf,
    Fan,
    Minus,
    Plus,
    Refresh,
    Sliders,
    Keyboard,
    Close,
    Back,
    External,
    Copy,
    Alert,
    Check,
}

impl Icon {
    fn body(self) -> &'static str {
        match self {
            Self::Flame => {
                r#"<path d="M12.2 3c.6 3.7 5.8 5.7 5.8 11a6 6 0 0 1-12 0c0-2.2 1-3.9 2.4-5.2.2 1.7.9 2.7 1.9 3.2C9.8 8.9 10.3 5.6 12.2 3z"/>"#
            }
            Self::Snowflake => {
                r#"<path d="M12 3v18M9.5 4.8 12 7.3l2.5-2.5M9.5 19.2l2.5-2.5 2.5 2.5"/><path transform="rotate(60 12 12)" d="M12 3v18M9.5 4.8 12 7.3l2.5-2.5M9.5 19.2l2.5-2.5 2.5 2.5"/><path transform="rotate(120 12 12)" d="M12 3v18M9.5 4.8 12 7.3l2.5-2.5M9.5 19.2l2.5-2.5 2.5 2.5"/>"#
            }
            Self::Auto => {
                r#"<path d="M8 19V5M4.5 8.5 8 5l3.5 3.5M16 5v14M12.5 15.5 16 19l3.5-3.5"/>"#
            }
            Self::Power => r#"<path d="M12 3.5V12M7.2 6.8a7.2 7.2 0 1 0 9.6 0"/>"#,
            Self::Leaf => {
                r#"<path d="M6.3 17.7C2.8 11 8 4.5 20 4.5c0 12-6.5 17.2-13.7 13.2zM4 20 13.5 10.5"/>"#
            }
            Self::Fan => {
                r#"<path d="M11 10.2C8 8.2 8.6 3.2 12.2 3.2s4.2 4.2 1.2 7"/><path transform="rotate(120 12 12)" d="M11 10.2C8 8.2 8.6 3.2 12.2 3.2s4.2 4.2 1.2 7"/><path transform="rotate(240 12 12)" d="M11 10.2C8 8.2 8.6 3.2 12.2 3.2s4.2 4.2 1.2 7"/><circle cx="12" cy="12" r="1.9"/>"#
            }
            Self::Minus => r#"<path d="M5.5 12h13"/>"#,
            Self::Plus => r#"<path d="M12 5.5v13M5.5 12h13"/>"#,
            Self::Refresh => r#"<path d="M19.5 12a7.5 7.5 0 1 1-2.3-5.4L19.5 9M19.5 4.5V9H15"/>"#,
            Self::Sliders => {
                r#"<path d="M4 8h8.5M17.5 8H20M4 16h2.5M11.5 16H20"/><circle cx="15" cy="8" r="2.5"/><circle cx="9" cy="16" r="2.5"/>"#
            }
            Self::Keyboard => {
                r#"<rect x="2.8" y="6" width="18.4" height="12" rx="2.5"/><path d="M6.5 10h.01M10.2 10h.01M13.8 10h.01M17.5 10h.01M8.5 14.2h7"/>"#
            }
            Self::Close => r#"<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>"#,
            Self::Back => r#"<path d="M14.5 5.5 8 12l6.5 6.5"/>"#,
            Self::External => {
                r#"<path d="M14 4.5h5.5V10M19.5 4.5 11 13M17.5 13.5v4a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2h4"/>"#
            }
            Self::Copy => {
                r#"<rect x="8.5" y="8.5" width="11" height="11" rx="2.2"/><path d="M15.5 5.5a1.5 1.5 0 0 0-1.5-1H6.5a2 2 0 0 0-2 2V14a1.5 1.5 0 0 0 1 1.5"/>"#
            }
            Self::Alert => r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 7.8v5M12 16.2h.01"/>"#,
            Self::Check => r#"<path d="M5.5 12.5 10 17l8.5-9.5"/>"#,
        }
    }

    fn handle(self) -> svg::Handle {
        svg::Handle::from_memory(
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{}</svg>"##,
                self.body()
            )
            .into_bytes(),
        )
    }

    pub fn view<'a>(self, size: f32, color: Color) -> Svg<'a, Theme> {
        Svg::new(self.handle())
            .width(size)
            .height(size)
            .style(move |_theme, _status| svg::Style { color: Some(color) })
    }
}
