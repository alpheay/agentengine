//! Numbers that are changed by sliding or stepping.
use crate::{
    Icon, Number, Response, Tone,
    node::*,
    ui::{Told, Ui},
};
use std::ops::RangeInclusive;

/// The step of a widget if nobody has asked for one.
fn usual_step(min: f64, max: f64, whole: bool) -> f64 {
    if whole { 1. } else { (max - min) / 20. }
}

/// A number as a person writes it, with as many digits as the step needs.
pub(crate) fn number_text(value: f64, step: f64, whole: bool) -> String {
    if whole {
        return format!("{value:.0}");
    }
    // Nobody writes -0.
    let value = value + 0.;
    let digits = (0..4).find(|digits| ((step * 10_f64.powi(*digits)).fract()).abs() < 1e-6).unwrap_or(2);
    format!("{value:.*}", digits as usize)
}

impl Ui {
    /// The nearest value that can be reached with the step.
    fn snapped(value: f64, min: f64, max: f64, step: f64) -> f64 {
        let snapped = if step > 0. { min + ((value - min) / step).round() * step } else { value };
        // 0.30000000000000004 is 0.3.
        ((snapped * 1e9).round() / 1e9).clamp(min, max)
    }

    /// A value between two limits: `ui.slider("Volume", &mut volume, 0.0..=1.0)`. From 0 to 1 it is shown in percent.
    pub fn slider<N: Number>(&mut self, label: impl AsRef<str>, value: &mut N, range: RangeInclusive<N>) -> Response {
        self.sliding(label.as_ref(), value, range, true)
    }
    /// Only the bar of a slider, for a number that is shown somewhere else. `name` is for its path.
    pub fn track<N: Number>(&mut self, name: impl AsRef<str>, value: &mut N, range: RangeInclusive<N>) -> Response {
        if self.next.name.is_none() {
            self.id(name.as_ref());
        }
        self.sliding("", value, range, false)
    }
    fn sliding<N: Number>(&mut self, label: &str, value: &mut N, range: RangeInclusive<N>, told: bool) -> Response {
        let next = std::mem::take(&mut self.next);
        let (min, max) = (range.start().to_f64(), range.end().to_f64().max(range.start().to_f64()));
        let step = next.step.unwrap_or_else(|| usual_step(min, max, N::WHOLE)).abs();
        // The pointer can choose finer than the keys, unless a step was asked for.
        let fine = if next.step.is_some() || N::WHOLE { step } else { (max - min) / 100. };
        let index = self.begin_setting(&next, Role::Slider, label, is::ADJUST | is::SLIDE);
        let mut response = self.state_of(index);
        let before = value.to_f64();
        while let Some(told) = self.next_told(response.id) {
            response.note(&told);
            let now = value.to_f64();
            let to = match told {
                Told::Slide(part) => Self::snapped(min + f64::from(part) * (max - min), min, max, fine),
                Told::Adjust(by) => Self::snapped(now + f64::from(by) * step, min, max, step.min(fine)),
                Told::Set(value) => value.as_f64().unwrap_or(now).clamp(min, max),
                _ => continue,
            };
            *value = N::from_f64(to);
        }
        let now = value.to_f64();
        response.changed = now != before;
        let part_of = |n: f64| if max > min { ((n - min) / (max - min)).clamp(0., 1.) as f32 } else { 0. };
        let part = part_of(now);
        let holds = Holds::Number { value: now, min, max, step, whole: N::WHOLE };
        self.scene.nodes[index].holds = holds;
        let bare = label.is_empty();
        let track = Layout {
            size: [if bare { Length::Grow(1.) } else { Length::Auto }, Length::Px(24.)],
            min: [60., 0.],
            ..Layout::default()
        };
        let width = self.theme.space.field - 16. - 56.;
        let track = self.push(Node {
            look: Look::Track { part, tone: next.tone, mark: next.mark.map(part_of) },
            layout: track,
            own: [width, 24.],
            own_least: 60.,
            flags: is::PART,
            ..Node::default()
        });
        self.end(track);
        let unit = self.scene.read(&next.unit).to_owned();
        let text = if unit.is_empty() && !N::WHOLE && (min, max) == (0., 1.) {
            format!("{:.0}%", now * 100.)
        } else {
            number_text(now, fine, N::WHOLE) + &unit
        };
        if told {
            self.value_text(&text, 56., Align::End);
        }
        self.end(index);
        response
    }

    fn value_text(&mut self, text: &str, width: f32, align: Align) {
        let ink = self.ink(&Default::default(), self.theme.text.body, false, false, Tone::Text);
        let range = self.scene.say(text);
        let layout = Layout {
            size: [if width > 0. { Length::Px(width) } else { Length::Grow(1.) }, Length::Auto],
            ..Layout::default()
        };
        self.part(Look::Line(range, Ink { align, ..ink }), layout, [0.; 2]);
    }

    /// A number that goes up and down in steps, with an arrow on each side.
    pub fn stepper<N: Number>(&mut self, label: impl AsRef<str>, value: &mut N, range: RangeInclusive<N>) -> Response {
        let label = label.as_ref();
        let next = std::mem::take(&mut self.next);
        let (min, max) = (range.start().to_f64(), range.end().to_f64().max(range.start().to_f64()));
        let step = next.step.unwrap_or_else(|| usual_step(min, max, N::WHOLE)).abs();
        let index = self.begin_setting(&next, Role::Stepper, label, is::ADJUST);
        let mut response = self.state_of(index);
        let before = value.to_f64();
        while let Some(told) = self.next_told(response.id) {
            response.note(&told);
            let now = value.to_f64();
            let by = match told {
                // The left arrow goes down, everything right of the middle and a key go up.
                Told::Click(_) => {
                    let boxed = self
                        .old
                        .find(response.id)
                        .and_then(|i| self.old.below(i).find(|k| self.old.nodes[*k].look == Look::Skin(Skin::Field)));
                    let middle = boxed.map(|k| self.old.nodes[k].rect().get_center().x);
                    let pointer = self.pointer.filter(|_| self.device == crate::Device::Mouse);
                    if pointer.zip(middle).is_some_and(|(at, middle)| at.x < middle) { -1. } else { 1. }
                }
                Told::Adjust(by) => f64::from(by),
                Told::Set(to) => {
                    *value = N::from_f64(to.as_f64().unwrap_or(now).clamp(min, max));
                    continue;
                }
                _ => continue,
            };
            *value = N::from_f64(Self::snapped(now + by * step, min, max, step));
        }
        let now = value.to_f64();
        response.changed = now != before;
        self.scene.nodes[index].holds = Holds::Number { value: now, min, max, step, whole: N::WHOLE };
        let layout = Layout {
            flow: Flow::Row,
            size: [Length::Auto, Length::Px((self.theme.space.control - 6.).max(8.))],
            pad: [8., 0., 8., 0.],
            align: Some(Align::Center),
            ..Layout::default()
        };
        let field = self.begin_box(label.is_empty(), layout);
        let arrow = |ui: &mut Ui, icon, live: bool| {
            let side = Layout { size: [Length::Px(18.); 2], ..Layout::default() };
            let faint = agentengine_core::Color { a: 0.3, ..ui.theme.colors.muted };
            let tone = if live { Tone::Text } else { Tone::Color(faint) };
            ui.part(Look::Icon(icon, 18., tone), side, [18.; 2]);
        };
        arrow(self, Icon::Left, now > min);
        let text = number_text(now, step, N::WHOLE) + self.scene.read(&next.unit);
        self.value_text(&text, 0., Align::Center);
        arrow(self, Icon::Right, now < max);
        self.end(field);
        self.end(index);
        response
    }
}
