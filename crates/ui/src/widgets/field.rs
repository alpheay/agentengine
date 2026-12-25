//! Fields in which something is written, and keys that are bound.
use crate::{
    Binding, Response, Tone,
    edit::{Edit, Op},
    node::*,
    ui::{Next, Told, Ui},
    widgets::value::number_text,
};
use agentengine_core::Vec2;
use agentengine_reflect::Value;
use std::ops::RangeInclusive;

/// A number that a slider, stepper or number field can hold.
pub trait Number: Copy {
    const WHOLE: bool;
    fn to_f64(self) -> f64;
    /// The nearest number of this type.
    fn from_f64(value: f64) -> Self;
}
macro_rules! numbers {
    ($whole:literal: $($kind:ty)+) => {$(
        impl Number for $kind {
            const WHOLE: bool = $whole;
            fn to_f64(self) -> f64 { self as f64 }
            fn from_f64(value: f64) -> Self { (if $whole { value.round() } else { value }) as $kind }
        }
    )+};
}
numbers!(true: i8 i16 i32 i64 u8 u16 u32 u64 usize);
numbers!(false: f32 f64);

impl Ui {
    /// One line that the player can write. Enter tells [`submitted`](Response::submitted).
    pub fn text_field(&mut self, label: impl AsRef<str>, text: &mut String) -> Response {
        self.text_widget(Role::TextField, label.as_ref(), text)
    }
    /// Several lines, 120 pixels high unless `height` says otherwise. The label is above it.
    pub fn text_area(&mut self, label: impl AsRef<str>, text: &mut String) -> Response {
        self.text_widget(Role::TextArea, label.as_ref(), text)
    }
    fn text_widget(&mut self, role: Role, label: &str, text: &mut String) -> Response {
        let next = std::mem::take(&mut self.next);
        let (index, mut response, told, mut edit) = self.open_field(&next, role, label);
        self.write(&mut response, &mut edit, text, told, role == Role::TextArea, &|_| true);
        self.scene.nodes[index].holds = Holds::Text;
        self.close_field(&next, index, &response, edit, text, label.is_empty());
        response
    }

    /// Begin a field, and take what it was told and its editing state.
    fn open_field(&mut self, next: &Next, role: Role, label: &str) -> (usize, Response, Vec<Told>, Box<Edit>) {
        let index = if role == Role::TextArea {
            let mut own = next.clone();
            own.size[1] = None;
            let layout = Layout { gap: [6.; 2], ..Layout::default() };
            let flags = is::NAMED | is::ACTIVE | is::EDIT | is::MULTILINE;
            let index = self.begin_with(&own, role, label, flags, layout, Look::None);
            if !label.is_empty() {
                let ink = self.ink(next, self.theme.text.caption, false, false, Tone::Muted);
                let range = self.scene.say(label);
                self.part(Look::Line(range, Ink { tone: Tone::Muted, ..ink }), Layout::default(), [0.; 2]);
            }
            index
        } else {
            self.begin_setting(next, role, label, is::EDIT)
        };
        let response = self.state_of(index);
        let mut told = Vec::new();
        while let Some(next) = self.next_told(response.id) {
            told.push(next);
        }
        // A new field has its cursor at the end.
        let edit = self.recall(response.id).edit.take();
        let edit = edit.unwrap_or_else(|| Box::new(Edit::at_end()));
        (index, response, told, edit)
    }

    fn write(
        &mut self,
        response: &mut Response,
        edit: &mut Edit,
        text: &mut String,
        told: Vec<Told>,
        multiline: bool,
        accept: &dyn Fn(&str) -> bool,
    ) {
        edit.fit(text);
        for told in told {
            response.note(&told);
            let op = match told {
                Told::Edit(op) => op,
                Told::Set(Value::String(new)) => Op::Replace(new),
                _ => continue,
            };
            let done = edit.apply(text, op, multiline, accept);
            edit.since = self.now;
            response.changed |= done.changed;
            self.clipboard = done.clipboard.or(self.clipboard.take());
        }
    }

    fn close_field(&mut self, next: &Next, index: usize, response: &Response, edit: Box<Edit>, text: &str, bare: bool) {
        let multiline = self.scene.nodes[index].is(is::MULTILINE);
        let control = (self.theme.space.control - 6.).max(8.);
        let height = if multiline { next.size[1].unwrap_or(Length::Px(120.)) } else { Length::Px(control) };
        let layout = Layout {
            flow: Flow::Row,
            size: [Length::Auto, height],
            pad: if multiline { [12., 10., 12., 10.] } else { [12., 0., 12., 0.] },
            gap: [8., 0.],
            align: Some(if multiline { Align::Stretch } else { Align::Center }),
            ..Layout::default()
        };
        let field = self.begin_box(bare, layout);
        if let Some(Length::Px(width)) = next.size[0].filter(|_| bare && !multiline) {
            // Whoever asks for a narrow one gets it, down to a few digits.
            let node = &mut self.scene.nodes[field];
            let side = (width * 0.12).min(12.);
            (node.layout.pad[0], node.layout.pad[2]) = (side, side);
            (node.own[0], node.own_least) = (width - side * 2., (width - side * 2.).min(90.));
        }
        if let Some(icon) = next.icon {
            let side = Layout { size: [Length::Px(18.); 2], ..Layout::default() };
            self.part(Look::Icon(icon, 18., Tone::Muted), side, [18.; 2]);
        }
        let ink = self.ink(next, self.theme.text.body, false, false, Tone::Text);
        // What an input method is working on is shown in the text, but does not belong to it yet.
        let shown = if edit.compose.is_empty() || !response.focused {
            self.scene.say(text)
        } else {
            let start = self.scene.say(&text[..edit.cursor]).start;
            self.scene.say(&edit.compose);
            start..self.scene.say(&text[edit.cursor..]).end
        };
        let look = Look::Edit { text: shown, hint: next.hint.clone(), ink: Ink { edge: false, ..ink }, multiline };
        let size =
            [Length::Grow(1.), if multiline { Length::Grow(1.) } else { Length::Px((ink.size as f32 * 1.4).round()) }];
        self.part(look, Layout { size, ..Layout::default() }, [if bare { 20. } else { 40. }, 0.]);
        self.end(field);
        self.end(index);
        self.recall(response.id).edit = Some(edit);
    }

    /// A number that is written. It counts when the player leaves the field or presses Enter.
    pub fn number<N: Number>(&mut self, label: impl AsRef<str>, value: &mut N, range: RangeInclusive<N>) -> Response {
        let label = label.as_ref();
        let next = std::mem::take(&mut self.next);
        let (min, max) = (range.start().to_f64(), range.end().to_f64().max(range.start().to_f64()));
        let step = next.step.unwrap_or(if N::WHOLE { 1. } else { 0.01 });
        let before = value.to_f64();
        let (index, mut response, mut told, mut edit) = self.open_field(&next, Role::Number, label);
        told.retain(|told| {
            let Told::Set(Value::Number(number)) = told else { return true };
            *value = N::from_f64(number.as_f64().unwrap_or(before).clamp(min, max));
            edit.draft = None;
            false
        });
        // What is written is kept apart until it is complete: `-` alone is no number yet.
        let mut text = edit.draft.take().unwrap_or_else(|| number_text(value.to_f64(), step, N::WHOLE));
        let digits = |text: &str| {
            let sign = text.strip_prefix('-').unwrap_or(text);
            (min < 0. || !text.starts_with('-'))
                && sign.chars().all(|c| c.is_ascii_digit() || (!N::WHOLE && c == '.'))
                && sign.matches('.').count() <= 1
        };
        self.write(&mut response, &mut edit, &mut text, told, false, &digits);
        if response.focused && !response.submitted {
            // Without a letter it is still the number, also when that changes meanwhile.
            edit.draft = (text != number_text(value.to_f64(), step, N::WHOLE)).then(|| text.clone());
        } else {
            if let Ok(to) = text.parse::<f64>()
                && text != number_text(value.to_f64(), step, N::WHOLE)
            {
                *value = N::from_f64(to.clamp(min, max));
            }
            text = number_text(value.to_f64(), step, N::WHOLE);
        }
        response.changed = value.to_f64() != before;
        self.scene.nodes[index].holds = Holds::Number { value: value.to_f64(), min, max, step, whole: N::WHOLE };
        self.close_field(&next, index, &response, edit, &text, label.is_empty());
        response
    }

    /// The key, mouse button or gamepad button for an action. After a click it waits for the next one, and Escape
    /// cancels. Delete, the right button or X on a gamepad empties it. [`placeholder`](Self::placeholder) is shown in
    /// place of the name of the key, and [`color`](Self::color) counts for that.
    pub fn binding(&mut self, label: impl AsRef<str>, binding: &mut Binding) -> Response {
        let label = label.as_ref();
        let next = std::mem::take(&mut self.next);
        let index = self.begin_setting(&next, Role::Binding, label, 0);
        let mut response = self.state_of(index);
        while let Some(told) = self.next_told(response.id) {
            response.note(&told);
            let to = match told {
                Told::Click(_) => {
                    self.listens = Some(response.id);
                    continue;
                }
                Told::Bind(to) => to,
                Told::Menu => Binding::None,
                Told::Set(value) => match agentengine_reflect::parse(&value) {
                    Ok(to) => to,
                    Err(_) => continue,
                },
                _ => continue,
            };
            response.changed |= to != *binding;
            *binding = to;
        }
        let waits = self.listens == Some(response.id);
        let own = self.scene.read(&next.hint);
        let shown = if own.is_empty() { binding.to_string() } else { own.to_owned() };
        let (text, tone) = match binding {
            // Whoever has a text of their own has less room, and maybe a column for the gamepad.
            _ if waits && !own.is_empty() => ("Press …".to_owned(), Tone::Accent),
            _ if waits => ("Press a key …".to_owned(), Tone::Accent),
            _ if next.tone != Tone::default() => (shown, next.tone),
            Binding::None => (shown, Tone::Muted),
            _ => (shown, Tone::Text),
        };
        if waits {
            self.scene.nodes[index].flags |= is::LISTENS;
        }
        let layout = Layout {
            flow: Flow::Row,
            size: [Length::Auto, Length::Px((self.theme.space.control - 6.).max(8.))],
            pad: [12., 0., 12., 0.],
            offset: Vec2::ZERO,
            align: Some(Align::Center),
            ..Layout::default()
        };
        let field = self.begin_box(label.is_empty(), layout);
        let ink = self.ink(&Next::default(), self.theme.text.body, false, true, tone);
        let range = self.scene.say(&text);
        let grow = Layout { size: [Length::Grow(1.), Length::Auto], ..Layout::default() };
        self.part(Look::Line(range, Ink { align: Align::Center, edge: false, ..ink }), grow, [0.; 2]);
        self.end(field);
        self.end(index);
        response
    }
}
