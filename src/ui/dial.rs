//! The dial: a 270° ring of ticks you can drag, with the target temperature at its centre
//! and − / + sitting in the ring's open gap.
//!
//! All geometry derives from one number, the ring radius `r`, so the dial reads the same at
//! 120px and 640px. Smaller sizes drop secondary text rather than shrinking it past legibility.

use crate::domain::{
    HvacStatus, MAX_SETPOINT_C, MIN_SETPOINT_C, TempUnit, Thermostat, ThermostatMode, format_temp,
};
use crate::state::{DialHandle, Message};
use crate::ui::icons::Icon;
use crate::ui::theme::{
    self, COOL_BRIGHT, ECO_BRIGHT, HEAT_BRIGHT, Mood, TEXT, TEXT_FAINT, TEXT_SOFT, mix, with_alpha,
};
use iced::advanced::text::{self as core_text, Paragraph as _, Renderer as _};
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Renderer as _, Widget, layout, renderer};
use iced::alignment::Vertical;
use iced::mouse;
use iced::widget::canvas::{self, Action, Frame, Geometry, LineCap, Path, Stroke};
use iced::widget::{button, center_x, container, row, stack, svg};
use iced::{
    Border, Color, Element, Event, Font, Length, Padding, Point, Rectangle, Renderer, Size, Theme,
    Vector, window,
};
use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;
use std::time::Instant;

/// The ring starts bottom-left and sweeps 270° clockwise.
const START: f32 = 0.75 * PI;
const SWEEP: f32 = 1.5 * PI;
/// Ring radius as a share of the widget's half-size; the rest is room for the knob.
const RING: f32 = 0.92;
/// Tick band, as shares of the ring radius.
const TICK_IN: f32 = 0.865;
const TICK_OUT: f32 = 1.0;
/// Touchpad travel for one step, in logical pixels.
const PIXELS_PER_STEP: f32 = 36.0;

/// Soft light behind the ring. A real radial gradient, which the canvas can't draw itself.
static GLOW: LazyLock<svg::Handle> = LazyLock::new(|| {
    svg::Handle::from_memory(
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200"><defs><radialGradient id="g" cx="100" cy="100" r="100" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#fff" stop-opacity=".26"/><stop offset=".35" stop-color="#fff" stop-opacity=".19"/><stop offset=".62" stop-color="#fff" stop-opacity=".09"/><stop offset=".84" stop-color="#fff" stop-opacity=".02"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient></defs><circle cx="100" cy="100" r="100" fill="url(#g)"/></svg>"##
            .as_slice(),
    )
});

/// Everything on the dial that glides to its new value instead of jumping.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pose {
    heat: f32,
    cool: f32,
    ambient: f32,
    accent: Color,
    bright: Color,
    /// 0 when nothing is running, 1 when heating or cooling lights the ring.
    lit: f32,
}

impl Pose {
    fn of(tstat: &Thermostat) -> Self {
        let mood = Mood::of(tstat);
        let (heat, cool) = if tstat.is_eco_active() {
            (tstat.eco.heat_celsius, tstat.eco.cool_celsius)
        } else {
            (tstat.effective_heat_c(), tstat.effective_cool_c())
        };
        let on = tstat.is_online() && tstat.mode != ThermostatMode::Off;
        let lit = on && (tstat.is_eco_active() || tstat.hvac_status != HvacStatus::Off);
        Self {
            heat: fraction(heat),
            cool: fraction(cool),
            ambient: fraction(tstat.ambient_temp_c),
            accent: mood.accent,
            bright: mood.bright,
            lit: f32::from(u8::from(lit)),
        }
    }

    fn towards(self, to: Self, t: f32) -> Self {
        let lerp = |a: f32, b: f32| a + (b - a) * t;
        Self {
            heat: lerp(self.heat, to.heat),
            cool: lerp(self.cool, to.cool),
            ambient: lerp(self.ambient, to.ambient),
            accent: mix(self.accent, to.accent, t),
            bright: mix(self.bright, to.bright, t),
            lit: lerp(self.lit, to.lit),
        }
    }

    fn is_near(&self, to: &Self) -> bool {
        let close = |a: f32, b: f32| (a - b).abs() < 0.002;
        close(self.heat, to.heat)
            && close(self.cool, to.cool)
            && close(self.ambient, to.ambient)
            && close(self.lit, to.lit)
            && close(self.accent.r, to.accent.r)
            && close(self.accent.g, to.accent.g)
            && close(self.accent.b, to.accent.b)
    }
}

#[derive(Debug, Default)]
pub struct DialState {
    pose: Option<Pose>,
    last_frame: Option<Instant>,
    /// Handle being dragged and where along the ring it last was.
    dragging: Option<(DialHandle, f32)>,
    hovered: Option<DialHandle>,
    wheel: f32,
}

/// Light behind the dial. It lives in its own layer so that turning the dial never repaints it,
/// and changes colour by crossfading, since tinting it anew every frame is slow.
struct Glow {
    color: Color,
    strength: f32,
}

#[derive(Debug, Default)]
struct GlowState {
    lights: Vec<(Color, f32)>,
    last_frame: Option<Instant>,
}

impl canvas::Program<Message> for Glow {
    type State = GlowState;

    fn update(
        &self,
        state: &mut GlowState,
        event: &Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return None;
        };
        if state.lights.is_empty() {
            state.lights.push((self.color, self.strength));
        }
        if !state.lights.iter().any(|(color, _)| *color == self.color) {
            state.lights.push((self.color, 0.0));
        }
        let goal = |color: Color| {
            if color == self.color {
                self.strength
            } else {
                0.0
            }
        };
        if (state.lights.iter()).all(|&(color, strength)| (strength - goal(color)).abs() < 0.004) {
            state.lights = vec![(self.color, self.strength)];
            state.last_frame = None;
            return None;
        }
        let t = ease(&mut state.last_frame, *now, 9.0);
        for (color, strength) in &mut state.lights {
            *strength += (goal(*color) - *strength) * t;
        }
        Some(Action::request_redraw())
    }

    fn draw(
        &self,
        state: &GlowState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        // The light spills past the widget, so its frame does too.
        let (center, r) = geometry(bounds.size());
        let spill = around(center, r * 1.62);
        let first = [(self.color, self.strength)];
        let lights = if state.lights.is_empty() {
            &first
        } else {
            state.lights.as_slice()
        };
        let mut frame = Frame::with_bounds(renderer, spill);
        for &(color, strength) in lights {
            let light = iced::advanced::svg::Svg::new(GLOW.clone());
            frame.draw_svg(spill, light.color(color).opacity(strength));
        }
        vec![frame.into_geometry()]
    }
}

/// A bar across the ring: a knob, or the room's temperature.
struct Marker {
    at: f32,
    /// Inner and outer ends, as shares of the ring radius.
    span: (f32, f32),
    width: f32,
    color: Color,
}

/// How visible something thin at `frac` stays: nothing touches a marker, so each keeps a clean
/// margin whatever light is behind it.
fn clearance(frac: f32, r: f32, markers: &[Marker]) -> f32 {
    let margin = r * 0.016 + 1.0;
    markers
        .iter()
        .map(|m| ((frac - m.at).abs() * SWEEP * r - m.width * 0.5 - margin * 0.6) / margin)
        .fold(1.0, f32::min)
        .clamp(0.0, 1.0)
}

struct Dial<'a> {
    thermostat: &'a Thermostat,
    unit: TempUnit,
    selected: DialHandle,
}

fn fraction(temp_c: f64) -> f32 {
    ((temp_c - MIN_SETPOINT_C) / (MAX_SETPOINT_C - MIN_SETPOINT_C)).clamp(0.0, 1.0) as f32
}

fn temperature(frac: f32) -> f64 {
    MIN_SETPOINT_C + f64::from(frac.clamp(0.0, 1.0)) * (MAX_SETPOINT_C - MIN_SETPOINT_C)
}

fn on_circle(center: Point, radius: f32, frac: f32) -> Point {
    let angle = START + frac * SWEEP;
    Point::new(
        center.x + radius * angle.cos(),
        center.y + radius * angle.sin(),
    )
}

/// How far to move towards a goal this frame, whatever the frame rate.
fn ease(last_frame: &mut Option<Instant>, now: Instant, rate: f32) -> f32 {
    let elapsed = last_frame
        .replace(now)
        .map_or(0.016, |last| (now - last).as_secs_f32().min(0.05));
    1.0 - (-rate * elapsed).exp()
}

/// Position along the ring under `pos`; `None` inside the bottom gap.
fn fraction_at(center: Point, pos: Point) -> Option<f32> {
    let angle = (pos.y - center.y).atan2(pos.x - center.x);
    let along = (angle - START).rem_euclid(TAU) / SWEEP;
    (along <= 1.0).then_some(along)
}

/// Follows a drag without letting it leap from one end of the ring to the other.
fn drag_to(previous: f32, under_cursor: Option<f32>) -> f32 {
    match under_cursor {
        Some(f) if (f - previous).abs() < 0.5 => f,
        _ => previous.round(),
    }
}

fn geometry(bounds: Size) -> (Point, f32) {
    let half = bounds.width.min(bounds.height) * 0.5;
    (
        Point::new(bounds.width * 0.5, bounds.height * 0.5),
        half * RING,
    )
}

fn around(center: Point, reach: f32) -> Rectangle {
    Rectangle::new(
        Point::new(center.x - reach, center.y - reach),
        Size::new(reach * 2.0, reach * 2.0),
    )
}

fn text_width(content: &str, size: f32, font: Font) -> f32 {
    type Paragraph = <Renderer as core_text::Renderer>::Paragraph;
    Paragraph::with_text(core_text::Text {
        content,
        bounds: Size::INFINITE,
        size: size.into(),
        line_height: core_text::LineHeight::default(),
        font,
        align_x: core_text::Alignment::Left,
        align_y: Vertical::Top,
        shaping: core_text::Shaping::Basic,
        wrapping: core_text::Wrapping::None,
    })
    .min_bounds()
    .width
}

impl Dial<'_> {
    fn adjustable(&self) -> bool {
        self.thermostat.is_online() && self.thermostat.mode != ThermostatMode::Off
    }

    /// Handles on the ring, with the colour each wears.
    fn handles(&self, pose: &Pose) -> Vec<(DialHandle, f32, Color)> {
        if !self.adjustable() || self.thermostat.is_eco_active() {
            return Vec::new();
        }
        match self.thermostat.mode {
            ThermostatMode::Heat => vec![(DialHandle::Single, pose.heat, HEAT_BRIGHT)],
            ThermostatMode::Cool => vec![(DialHandle::Single, pose.cool, COOL_BRIGHT)],
            ThermostatMode::HeatCool => vec![
                (DialHandle::Heat, pose.heat, HEAT_BRIGHT),
                (DialHandle::Cool, pose.cool, COOL_BRIGHT),
            ],
            ThermostatMode::Off => Vec::new(),
        }
    }

    /// The handle a press at `pos` would take hold of. Only the ring itself counts, so a stray
    /// click near the middle never changes the temperature.
    fn grab(&self, center: Point, r: f32, pos: Point) -> Option<(DialHandle, f32)> {
        if !self.adjustable() {
            return None;
        }
        let mid = r * (TICK_IN + TICK_OUT) * 0.5;
        if (pos.distance(center) - mid).abs() > (r * 0.13).max(16.0) {
            return None;
        }
        let along = fraction_at(center, pos)?;
        if self.thermostat.is_eco_active() {
            let handle = match self.thermostat.mode {
                ThermostatMode::HeatCool => DialHandle::Heat,
                _ => DialHandle::Single,
            };
            return Some((handle, along));
        }
        self.handles(&Pose::of(self.thermostat))
            .into_iter()
            .min_by(|a, b| (a.1 - along).abs().total_cmp(&(b.1 - along).abs()))
            .map(|(handle, ..)| (handle, along))
    }

    /// Which of Auto's two numbers is under `pos`.
    fn number_at(&self, center: Point, r: f32, pos: Point) -> Option<DialHandle> {
        if self.thermostat.mode != ThermostatMode::HeatCool
            || !self.adjustable()
            || self.thermostat.is_eco_active()
        {
            return None;
        }
        let (dx, dy) = (pos.x - center.x, pos.y - center.y);
        if dx.abs() > r * 0.74 || !(-r * 0.34..=r * 0.30).contains(&dy) {
            return None;
        }
        Some(if dx < 0.0 {
            DialHandle::Heat
        } else {
            DialHandle::Cool
        })
    }

    /// What the system is doing, phrased to lead into the number below it.
    fn status(&self) -> (String, Color) {
        let t = self.thermostat;
        let bright = Mood::of(t).bright;
        if t.is_eco_active() {
            return ("Eco is on".to_string(), ECO_BRIGHT);
        }
        match (t.mode, t.hvac_status) {
            (ThermostatMode::HeatCool, HvacStatus::Heating) => ("Heating".to_string(), bright),
            (ThermostatMode::HeatCool, HvacStatus::Cooling) => ("Cooling".to_string(), bright),
            (ThermostatMode::HeatCool, HvacStatus::Off) => ("In range".to_string(), TEXT_SOFT),
            (_, HvacStatus::Heating) => ("Heating to".to_string(), bright),
            (_, HvacStatus::Cooling) => ("Cooling to".to_string(), bright),
            (ThermostatMode::Heat, _) => ("Heat set to".to_string(), TEXT_SOFT),
            (ThermostatMode::Cool, _) => ("Cool set to".to_string(), TEXT_SOFT),
            (ThermostatMode::Off, _) => (String::new(), TEXT_SOFT),
        }
    }

    fn draw_ticks(
        &self,
        frame: &mut Frame,
        center: Point,
        r: f32,
        pose: &Pose,
        markers: &[Marker],
    ) {
        let t = self.thermostat;
        let count = if r > 130.0 {
            121
        } else if r > 80.0 {
            91
        } else {
            61
        };
        let rest = if self.adjustable() { 0.20 } else { 0.12 };

        // The lit stretch is the work being done: from the room's temperature to the target.
        let (from, to, start_color, end_color) = if t.is_eco_active() {
            (pose.heat, pose.cool, ECO_BRIGHT, ECO_BRIGHT)
        } else {
            let target = match t.hvac_status {
                HvacStatus::Cooling => pose.cool,
                HvacStatus::Heating => pose.heat,
                HvacStatus::Off if t.mode == ThermostatMode::Cool => pose.cool,
                HvacStatus::Off => pose.heat,
            };
            if target >= pose.ambient {
                (pose.ambient, target, pose.accent, pose.bright)
            } else {
                (target, pose.ambient, pose.bright, pose.accent)
            }
        };
        let is_auto = t.mode == ThermostatMode::HeatCool && self.adjustable();
        let soft = 1.2 / count as f32;

        for i in 0..count {
            let f = i as f32 / (count - 1) as f32;
            let inside = |a: f32, b: f32| {
                ((f - a) / soft + 0.5).clamp(0.0, 1.0) * ((b - f) / soft + 0.5).clamp(0.0, 1.0)
            };
            let mut color = with_alpha(Color::WHITE, rest);
            // Auto's comfort band runs warm to cool between its two bounds.
            if is_auto && !t.is_eco_active() {
                let along = (f - pose.heat) / (pose.cool - pose.heat).max(0.001);
                let band = with_alpha(mix(HEAT_BRIGHT, COOL_BRIGHT, along), 0.55);
                color = mix(color, band, inside(pose.heat, pose.cool));
            }
            let lit = inside(from, to) * pose.lit;
            let along = ((f - from) / (to - from).max(0.001)).clamp(0.0, 1.0);
            color = mix(color, mix(start_color, end_color, along), lit);
            let clear = clearance(f, r, markers);
            if clear <= 0.0 {
                continue;
            }
            color.a *= clear;

            frame.stroke(
                &Path::line(
                    on_circle(center, r * TICK_IN, f),
                    on_circle(center, r * (TICK_OUT + 0.025 * lit), f),
                ),
                Stroke::default()
                    .with_color(color)
                    .with_width((r * 0.0115).max(1.4) * (1.0 + 0.35 * lit))
                    .with_line_cap(LineCap::Round),
            );
        }
    }

    /// The knobs, then the room's marker, which steps aside when a knob covers it.
    fn markers(&self, r: f32, state: &DialState, pose: &Pose) -> Vec<Marker> {
        let mut markers: Vec<Marker> = self
            .handles(pose)
            .into_iter()
            .map(|(handle, at, color)| {
                let held = state.dragging.is_some_and(|(h, _)| h == handle);
                let active = held || state.hovered == Some(handle);
                Marker {
                    at,
                    span: (0.835, 1.035),
                    width: (r * 0.052).max(6.0) * if active { 1.3 } else { 1.0 },
                    color: mix(color, Color::WHITE, if active { 0.35 } else { 0.0 }),
                }
            })
            .collect();
        let mut color = if self.thermostat.is_online() {
            TEXT
        } else {
            TEXT_FAINT
        };
        color.a *= clearance(pose.ambient, r, &markers);
        markers.push(Marker {
            at: pose.ambient,
            span: (0.815, 1.0),
            width: (r * 0.018).max(2.0),
            color,
        });
        markers
    }

    /// Everything written inside the ring, placed relative to its centre.
    fn reading(&self, r: f32) -> Vec<Mark> {
        let t = self.thermostat;
        let mut marks = Vec::new();
        let mut label = |content: String, x: f32, y: f32, size: f32, font: Font, color: Color| {
            marks.push(Mark::Label {
                content,
                at: Vector::new(x, y),
                size,
                font,
                color,
            });
        };
        let small = (r * 0.088).clamp(12.0, 24.0);
        // Below these sizes a line would collide with the number, so it goes.
        let show_status = r >= 66.0;
        let show_room = r >= 80.0;

        if !t.is_online() {
            label(
                "Offline".to_string(),
                0.0,
                -r * 0.04,
                r * 0.27,
                theme::LIGHT,
                TEXT_SOFT,
            );
            if show_room {
                label(
                    format!("Last read {}", format_temp(t.ambient_temp_c, self.unit)),
                    0.0,
                    r * 0.24,
                    small,
                    theme::FONT,
                    TEXT_FAINT,
                );
            }
            return marks;
        }

        let (status, status_color) = self.status();
        let eco = t.is_eco_active();
        let pair = eco || t.mode == ThermostatMode::HeatCool;
        if show_status && !status.is_empty() {
            label(
                status,
                0.0,
                -r * if pair { 0.47 } else { 0.42 },
                small,
                theme::MEDIUM,
                status_color,
            );
        }

        // Digits are centred on their own; the degree sign hangs off the right. It's drawn as a
        // ring so its stroke stays in proportion to the digits at every size.
        let mut degrees = Vec::new();
        let mut number = |temp_c: f64, x: f32, y: f32, size: f32, color: Color| {
            let digits = format_temp(temp_c, self.unit)
                .trim_end_matches('°')
                .to_string();
            let half = text_width(&digits, size, theme::LIGHT) * 0.5;
            label(digits, x, y, size, theme::LIGHT, color);
            degrees.push(Mark::Degree {
                at: Vector::new(x + half + size * 0.12, y - size * 0.27),
                size,
                color: with_alpha(color, color.a * 0.75),
            });
        };

        let fractional = self.unit == TempUnit::Celsius;
        let hero = r * if fractional { 0.56 } else { 0.66 };
        if eco {
            let size = r * if fractional { 0.26 } else { 0.37 };
            number(t.eco.heat_celsius, -r * 0.42, 0.0, size, TEXT);
            number(t.eco.cool_celsius, r * 0.38, 0.0, size, TEXT);
            label(
                "–".to_string(),
                0.0,
                0.0,
                size * 0.5,
                theme::LIGHT,
                TEXT_FAINT,
            );
        } else {
            match t.mode {
                ThermostatMode::HeatCool => {
                    let size = r * if fractional { 0.27 } else { 0.41 };
                    for (handle, temp, x) in [
                        (DialHandle::Heat, t.effective_heat_c(), -r * 0.38),
                        (DialHandle::Cool, t.effective_cool_c(), r * 0.37),
                    ] {
                        let alpha = if self.selected == handle { 1.0 } else { 0.5 };
                        number(temp, x, r * 0.02, size, with_alpha(TEXT, alpha));
                    }
                }
                ThermostatMode::Heat => {
                    number(t.effective_heat_c(), 0.0, -r * 0.02, hero, TEXT);
                }
                ThermostatMode::Cool => {
                    number(t.effective_cool_c(), 0.0, -r * 0.02, hero, TEXT);
                }
                ThermostatMode::Off => {}
            }
        }

        if t.mode == ThermostatMode::HeatCool && !eco && show_room {
            // Name both numbers, lighting the one − / + will move.
            for (handle, x, name, color) in [
                (DialHandle::Heat, -r * 0.38, "Heat", HEAT_BRIGHT),
                (DialHandle::Cool, r * 0.37, "Cool", COOL_BRIGHT),
            ] {
                let color = if self.selected == handle {
                    color
                } else {
                    TEXT_FAINT
                };
                label(
                    name.to_string(),
                    x,
                    -r * 0.24,
                    small * 0.88,
                    theme::MEDIUM,
                    color,
                );
            }
        } else if t.mode == ThermostatMode::Off && !eco {
            label(
                "Off".to_string(),
                0.0,
                -r * 0.04,
                r * 0.42,
                theme::LIGHT,
                TEXT_SOFT,
            );
        }

        if show_room {
            let inside = format_temp(t.ambient_temp_c, self.unit);
            let line = match t.ambient_humidity_percent {
                Some(h) if r >= 120.0 => format!("Inside {inside}  ·  {h:.0}% humidity"),
                _ => format!("Inside {inside}"),
            };
            label(line, 0.0, r * 0.42, small, theme::FONT, TEXT_SOFT);
        }

        marks.extend(degrees);
        marks
    }
}

enum Mark {
    Label {
        content: String,
        at: Vector,
        size: f32,
        font: Font,
        color: Color,
    },
    Degree {
        at: Vector,
        size: f32,
        color: Color,
    },
}

/// Paints the reading with exact bounds. Canvas text claims everything down to the window's far
/// corner, so each frame of a drag would repaint most of the window.
struct Reading {
    marks: Vec<Mark>,
    size: f32,
}

impl Widget<Message, Theme, Renderer> for Reading {
    fn size(&self) -> Size<Length> {
        Size::new(self.size.into(), self.size.into())
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.size, self.size)
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let center = layout.bounds().center();
        for mark in &self.marks {
            match mark {
                Mark::Label {
                    content,
                    at,
                    size,
                    font,
                    color,
                } => {
                    let line_height = core_text::LineHeight::default();
                    let bounds = Size::new(
                        text_width(content, *size, *font).ceil() + 1.0,
                        line_height.to_absolute((*size).into()).0,
                    );
                    let corner =
                        center + *at - Vector::new(bounds.width * 0.5, bounds.height * 0.5);
                    renderer.fill_text(
                        core_text::Text {
                            content: content.clone(),
                            bounds,
                            size: (*size).into(),
                            line_height,
                            font: *font,
                            align_x: core_text::Alignment::Left,
                            align_y: Vertical::Top,
                            shaping: core_text::Shaping::Basic,
                            wrapping: core_text::Wrapping::None,
                        },
                        corner,
                        *color,
                        Rectangle::new(corner, bounds),
                    );
                }
                Mark::Degree { at, size, color } => {
                    let stroke = (size * 0.035).max(1.0);
                    let outer = size * 0.080 + stroke * 0.5;
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: around(center + *at, outer),
                            border: Border {
                                color: *color,
                                width: stroke,
                                radius: outer.into(),
                            },
                            ..renderer::Quad::default()
                        },
                        Color::TRANSPARENT,
                    );
                }
            }
        }
    }
}

impl canvas::Program<Message> for Dial<'_> {
    type State = DialState;

    fn update(
        &self,
        state: &mut DialState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let (center, r) = geometry(bounds.size());

        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                let goal = Pose::of(self.thermostat);
                let pose = state.pose.unwrap_or(goal);
                if pose.is_near(&goal) {
                    state.pose = Some(goal);
                    state.last_frame = None;
                    return None;
                }
                // Stay glued to the pointer while dragging; otherwise ease.
                let rate = if state.dragging.is_some() { 38.0 } else { 13.0 };
                state.pose = Some(pose.towards(goal, ease(&mut state.last_frame, *now, rate)));
                Some(Action::request_redraw())
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let pos = cursor.position_in(bounds)?;
                if let Some((handle, along)) = self.grab(center, r, pos) {
                    // In Eco this only raises the "leave Eco?" prompt, so there's nothing to hold.
                    if !self.thermostat.is_eco_active() {
                        state.dragging = Some((handle, along));
                    }
                    let temp_c = temperature(along);
                    return Some(
                        Action::publish(Message::DialSetTemperature { handle, temp_c })
                            .and_capture(),
                    );
                }
                let handle = self.number_at(center, r, pos)?;
                Some(Action::publish(Message::SelectHandle(handle)).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some((handle, previous)) = state.dragging {
                    let abs = cursor.position()?;
                    let pos = Point::new(abs.x - bounds.x, abs.y - bounds.y);
                    let along = drag_to(previous, fraction_at(center, pos));
                    state.dragging = Some((handle, along));
                    let temp_c = temperature(along);
                    return Some(
                        Action::publish(Message::DialSetTemperature { handle, temp_c })
                            .and_capture(),
                    );
                }
                let hovered = cursor
                    .position_in(bounds)
                    .and_then(|pos| self.grab(center, r, pos))
                    .map(|(handle, _)| handle);
                if hovered == state.hovered {
                    return None;
                }
                state.hovered = hovered;
                Some(Action::request_redraw())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.dragging.take()?;
                Some(Action::publish(Message::DialReleased).and_capture())
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let pos = cursor.position_in(bounds)?;
                if !self.adjustable() || pos.distance(center) > r * 1.1 {
                    return None;
                }
                state.wheel += match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / PIXELS_PER_STEP,
                };
                let steps = state.wheel.trunc();
                if steps == 0.0 {
                    return Some(Action::capture());
                }
                state.wheel -= steps;
                let handle = if self.thermostat.mode == ThermostatMode::HeatCool {
                    self.selected
                } else {
                    DialHandle::Single
                };
                Some(
                    Action::publish(Message::NudgeTemperature {
                        handle,
                        steps: steps as i32,
                    })
                    .and_capture(),
                )
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &DialState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let (center, r) = geometry(bounds.size());
        let pose = state.pose.unwrap_or_else(|| Pose::of(self.thermostat));

        let edge = around(center, r * 1.10);
        let mut frame = Frame::with_bounds(renderer, edge);
        // iced repaints the bounds of whatever changed, but measures strokes without their width,
        // which would shave the ends off a moving knob. Two invisible specks in opposite corners
        // stretch the repaint to the whole ring.
        let speck = Size::new(1.0, 1.0);
        let far = Point::new(edge.x + edge.width - 1.0, edge.y + edge.height - 1.0);
        frame.fill(
            &Path::new(|p| {
                p.rectangle(edge.position(), speck);
                p.rectangle(far, speck);
            }),
            Color::TRANSPARENT,
        );
        let markers = self.markers(r, state, &pose);
        self.draw_ticks(&mut frame, center, r, &pose, &markers);
        for marker in markers.iter().rev() {
            let (inner, outer) = marker.span;
            frame.stroke(
                &Path::line(
                    on_circle(center, r * inner, marker.at),
                    on_circle(center, r * outer, marker.at),
                ),
                Stroke::default()
                    .with_color(marker.color)
                    .with_width(marker.width)
                    .with_line_cap(LineCap::Round),
            );
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &DialState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging.is_some() {
            return mouse::Interaction::Grabbing;
        }
        let (center, r) = geometry(bounds.size());
        match cursor.position_in(bounds) {
            Some(pos) if self.grab(center, r, pos).is_some() => mouse::Interaction::Grab,
            Some(pos) if self.number_at(center, r, pos).is_some() => mouse::Interaction::Pointer,
            _ => mouse::Interaction::default(),
        }
    }
}

/// The dial at a given size, with − / + in its gap.
pub fn view<'a>(
    thermostat: &'a Thermostat,
    unit: TempUnit,
    selected: DialHandle,
    size: f32,
) -> Element<'a, Message> {
    let is_auto = thermostat.mode == ThermostatMode::HeatCool;
    let handle = if is_auto {
        selected
    } else {
        DialHandle::Single
    };
    let dial = Dial {
        thermostat,
        unit,
        selected,
    };
    let (_, r) = geometry(Size::new(size, size));
    let reading = Element::new(Reading {
        marks: dial.reading(r),
        size,
    });
    let face = iced::widget::canvas(dial).width(size).height(size);
    let mood = Mood::of(thermostat);
    let glow = iced::widget::canvas(Glow {
        color: mood.accent,
        strength: mood.glow,
    })
    .width(size)
    .height(size);

    if !thermostat.is_online() || thermostat.mode == ThermostatMode::Off {
        return stack![glow, face, reading].into();
    }

    let accent = match (is_auto, selected) {
        (true, DialHandle::Cool) => theme::COOL,
        (true, _) => theme::HEAT,
        _ => mood.accent,
    };
    let diameter = (r * 0.30).clamp(34.0, 76.0);
    let stepper = |icon: Icon, steps: i32| {
        button(
            container(icon.view(diameter * 0.46, TEXT))
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .width(diameter)
        .height(diameter)
        .padding(0)
        .style(theme::stepper(accent))
        .on_press(Message::NudgeTemperature { handle, steps })
    };
    let steppers = row![stepper(Icon::Minus, -1), stepper(Icon::Plus, 1)].spacing(diameter * 0.42);
    let top = (size * 0.5 + r * 0.80 - diameter * 0.5).min(size - diameter);

    stack![
        glow,
        face,
        reading,
        center_x(steppers).padding(Padding::ZERO.top(top.max(0.0)))
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_maps_both_ways() {
        let center = Point::new(100.0, 100.0);
        for f in [0.0, 0.13, 0.5, 0.77, 1.0] {
            let back = fraction_at(center, on_circle(center, 80.0, f));
            // The exact ends sit on the edge of the gap, so rounding may land just inside it.
            if f > 0.0 && f < 1.0 {
                assert!((back.unwrap() - f).abs() < 1e-3);
            }
            assert!((fraction(temperature(f)) - f).abs() < 1e-5);
        }
        assert_eq!(fraction_at(center, Point::new(100.0, 180.0)), None);
    }

    #[test]
    fn dragging_through_the_gap_stops_at_the_end_instead_of_wrapping() {
        // Past the top end, into the gap, and out the other side: stay at the maximum.
        assert_eq!(drag_to(0.97, None), 1.0);
        assert_eq!(drag_to(1.0, Some(0.02)), 1.0);
        assert_eq!(drag_to(0.03, Some(0.98)), 0.0);
        assert_eq!(drag_to(0.40, Some(0.45)), 0.45);
    }
}
