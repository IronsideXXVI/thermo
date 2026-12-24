//! First run: the welcome screen and the guide to connecting a Nest through Google.

use crate::state::{
    AUDIENCE_URL, AppState, CLOUD_CONSOLE_URL, CREDENTIALS_URL, DEVICE_ACCESS_URL, Message,
    OnboardingForm, SDM_API_URL,
};
use crate::ui::controls::{notice, wide_button};
use crate::ui::header::back_bar;
use crate::ui::icons::Icon;
use crate::ui::theme::{
    self, DANGER, ECO_BRIGHT, HEAT_BRIGHT, TEXT, TEXT_FAINT, TEXT_SOFT, WARNING,
};
use crate::ui::{READING_WIDTH, page};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::Wrapping;
use iced::widget::{
    TextInput, button, center, column, container, row, scrollable, space, text, text_input,
};
use iced::{Element, Length, Size};

pub fn view_welcome(state: &AppState, window: Size) -> Element<'_, Message> {
    let short = window.height < 460.0;
    let mark = iced::widget::svg(iced::widget::svg::Handle::from_memory(MARK.as_bytes()))
        .width(if short { 84 } else { 148 })
        .height(if short { 84 } else { 148 });

    let intro = column![
        text("Thermo").size(34).font(theme::LIGHT),
        text("Your Nest thermostat, on your desktop.")
            .size(15)
            .color(TEXT_SOFT)
            .align_x(Horizontal::Center),
    ]
    .spacing(4)
    .align_x(Horizontal::Center);

    let actions = column![
        wide_button(
            "Connect my Nest",
            theme::primary(HEAT_BRIGHT),
            Message::GoToOnboarding
        ),
        wide_button("Try the demo", theme::glass(14.0), Message::EnterDemoMode),
    ]
    .spacing(10)
    .max_width(320);

    let content: Element<'_, Message> = if short && window.width >= 520.0 {
        row![
            column![mark, intro].spacing(8).align_x(Horizontal::Center),
            container(actions).width(260)
        ]
        .spacing(40)
        .align_y(Vertical::Center)
        .into()
    } else {
        column![mark, intro, space().height(6), actions]
            .spacing(if short { 12 } else { 20 })
            .align_x(Horizontal::Center)
            .into()
    };

    // Centred when it fits, scrollable when it doesn't.
    let centred = container(content)
        .padding(20)
        .center_x(Length::Fill)
        .align_y(Vertical::Center);
    column![]
        .push(notice(state).map(|n| container(n).padding([12, 20])))
        .push(center(
            scrollable(centred)
                .direction(crate::ui::controls::thin_scrollbar())
                .style(theme::scroller),
        ))
        .into()
}

/// The dial, at rest: same ring, same gap, warm end lit.
const MARK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200"><defs><linearGradient id="r" x1="30" y1="160" x2="170" y2="40" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#7CC0FF"/><stop offset=".5" stop-color="#F6F4F1"/><stop offset="1" stop-color="#FF6B2C"/></linearGradient><radialGradient id="g" cx="100" cy="100" r="100" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#FF6B2C" stop-opacity=".22"/><stop offset="1" stop-color="#FF6B2C" stop-opacity="0"/></radialGradient></defs><circle cx="100" cy="100" r="100" fill="url(#g)"/><path d="M50.5 149.5a70 70 0 1 1 99 0" fill="none" stroke="url(#r)" stroke-width="15" stroke-dasharray="2.6 4.2"/><path d="M137 63 152.5 47.5" stroke="#0C0C0F" stroke-width="16" stroke-linecap="round"/><path d="M137 63 152.5 47.5" stroke="#FFA15C" stroke-width="8" stroke-linecap="round"/></svg>"##;

pub fn view_onboarding(state: &AppState, window: Size) -> Element<'_, Message> {
    let form = &state.onboarding;
    let back = if state.backend.is_some() {
        Message::GoToMain
    } else {
        Message::GoToWelcome
    };
    let bar = back_bar("Connect your Nest", back);

    if window.width >= 880.0 {
        let content = column![
            bar,
            row![
                container(guide(form)).width(Length::FillPortion(1)),
                container(details(form)).width(Length::FillPortion(1)),
            ]
            .spacing(20)
        ]
        .spacing(20);
        return page(content, window, 1040.0);
    }

    let toggle = button(
        row![
            text(if form.checklist_expanded {
                "Hide the setup steps"
            } else {
                "First time? See the five setup steps"
            })
            .size(14)
            .font(theme::MEDIUM)
            .color(HEAT_BRIGHT)
        ]
        .align_y(Vertical::Center),
    )
    .padding([8, 10])
    .style(theme::quiet(10.0))
    .on_press(Message::ToggleSetupChecklist);

    let content = column![bar, toggle]
        .push(form.checklist_expanded.then(|| guide(form)))
        .push(details(form))
        .spacing(14);
    page(content, window, READING_WIDTH)
}

/// The five things to set up with Google, in the order Google needs them.
fn guide(form: &OnboardingForm) -> Element<'_, Message> {
    let redirect = container(
        row![
            text(form.redirect_uri_preview())
                .size(13)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill),
            button(Icon::Copy.view(17.0, TEXT_SOFT))
                .padding(7)
                .style(theme::quiet(9.0))
                .on_press(Message::CopyRedirectUri),
        ]
        .spacing(6)
        .align_y(Vertical::Center),
    )
    .padding(iced::Padding::new(4.0).left(12))
    .style(theme::track(12.0));

    container(
        column![
            text("Set up with Google").size(16).font(theme::SEMIBOLD),
            step(
                "1",
                "Create a Google Cloud project",
                None,
                Some(("Open Cloud Console", CLOUD_CONSOLE_URL)),
            ),
            step(
                "2",
                "Turn on the Smart Device Management API",
                None,
                Some(("Open the API page", SDM_API_URL)),
            ),
            step(
                "3",
                "Set the consent screen to External, then publish the app. Left in testing, Google signs you out every 7 days.",
                None,
                Some(("Open the consent screen", AUDIENCE_URL)),
            ),
            step(
                "4",
                "Create an OAuth client, type “Web application”, with this redirect address",
                Some(redirect.into()),
                Some(("Open Credentials", CREDENTIALS_URL)),
            ),
            step(
                "5",
                "Register a Device Access project with that client. Google charges $5, once.",
                None,
                Some(("Open Device Access", DEVICE_ACCESS_URL)),
            ),
        ]
        .spacing(18),
    )
    .padding(20)
    .width(Length::Fill)
    .style(theme::card)
    .into()
}

fn step<'a>(
    number: &'a str,
    title: &'a str,
    extra: Option<Element<'a, Message>>,
    link: Option<(&'a str, &'static str)>,
) -> Element<'a, Message> {
    let badge = container(text(number).size(12.5).font(theme::SEMIBOLD))
        .center(24)
        .style(theme::keycap);
    let link = link.map(|(label, url)| {
        button(
            row![
                text(label).size(13).font(theme::MEDIUM).color(HEAT_BRIGHT),
                Icon::External.view(14.0, HEAT_BRIGHT)
            ]
            .spacing(5)
            .align_y(Vertical::Center),
        )
        .padding(0)
        .style(theme::quiet(4.0))
        .on_press(Message::OpenUrl(url))
    });
    row![
        badge,
        column![text(title).size(14)]
            .push(extra)
            .push(link)
            .spacing(8)
            .width(Length::Fill)
    ]
    .spacing(12)
    .into()
}

/// The details copied out of those steps, and the sign-in itself.
fn details(form: &OnboardingForm) -> Element<'_, Message> {
    let editable = !form.waiting_for_oauth;
    let input = |hint: &'static str, value: &str, on_input: fn(String) -> Message| {
        let field: TextInput<'_, Message> = text_input(hint, value)
            .padding([11, 13])
            .size(14)
            .style(theme::field);
        if editable {
            field
                .on_input(on_input)
                .on_submit(Message::StartOAuthSignIn)
        } else {
            field
        }
    };

    let fields = column![
        text("Your details").size(16).font(theme::SEMIBOLD),
        labelled(
            "Device Access project ID",
            input(
                "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx",
                &form.project_id,
                Message::ProjectIdChanged,
            ),
            None,
        ),
        labelled(
            "OAuth client ID",
            input(
                "….apps.googleusercontent.com",
                &form.client_id,
                Message::ClientIdChanged,
            ),
            None,
        ),
        labelled(
            "OAuth client secret",
            input(
                "GOCSPX-…",
                &form.client_secret,
                Message::ClientSecretChanged
            )
            .secure(true),
            Some("Kept in your system keyring, never in a file."),
        ),
        labelled(
            "Local port",
            input("8484", &form.oauth_port_input, Message::OAuthPortChanged).width(110),
            Some("Change it only if something else uses 8484. The redirect address follows."),
        ),
    ]
    .spacing(16);

    let outcome: Element<'_, Message> = if form.waiting_for_oauth {
        container(
            column![
                text("Finish in your browser")
                    .size(14.5)
                    .font(theme::SEMIBOLD),
                text("Choose your home, allow access to the thermostat, and Thermo will carry on by itself.")
                    .size(13)
                    .color(TEXT_SOFT),
                text("If Google says it hasn’t verified the app, that’s your own project from step 3: choose Advanced, then continue.")
                    .size(13)
                    .color(TEXT_SOFT),
                row![
                    wide_button("Copy sign-in link", theme::glass(14.0), Message::CopyAuthUrl),
                    wide_button("Cancel", theme::glass(14.0), Message::CancelOAuth),
                ]
                .spacing(8)
            ]
            .spacing(10),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::tint(WARNING, 16.0))
        .into()
    } else {
        wide_button(
            "Sign in with Google",
            theme::primary(HEAT_BRIGHT),
            Message::StartOAuthSignIn,
        )
        .into()
    };

    let mut content = column![fields].spacing(18);
    if let Some(error) = &form.form_error {
        content = content.push(message_line(Icon::Alert, DANGER, error));
    } else if let Some(done) = &form.copied_feedback {
        content = content.push(message_line(Icon::Check, ECO_BRIGHT, done));
    }
    container(content.push(outcome))
        .padding(20)
        .width(Length::Fill)
        .style(theme::card)
        .into()
}

fn message_line(icon: Icon, accent: iced::Color, message: &str) -> Element<'_, Message> {
    row![
        icon.view(17.0, accent),
        text(message).size(13).color(TEXT).width(Length::Fill)
    ]
    .spacing(8)
    .align_y(Vertical::Center)
    .into()
}

fn labelled<'a>(
    label: &'a str,
    field: TextInput<'a, Message>,
    hint: Option<&'a str>,
) -> Element<'a, Message> {
    column![
        text(label).size(13).font(theme::MEDIUM).color(TEXT_SOFT),
        field
    ]
    .push(hint.map(|h| text(h).size(12.5).color(TEXT_FAINT)))
    .spacing(6)
    .into()
}
