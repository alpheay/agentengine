//! A menu around a centre, for a quick choice with a stick or the pointer.
use crate::{
    Device, Response, Tone,
    node::*,
    ui::{Told, Ui},
};
use agentengine_core::{Vec2, math::real};

/// Centre, inner and outer radius of a radial menu.
pub(crate) fn ring_of(node: &Node) -> (Vec2, f32, f32) {
    let outer = node.size[0].min(node.size[1]) * 0.5;
    (node.rect().get_center(), outer * 0.42, outer)
}

/// The sector at a point. The first one is at the top, and they go around clockwise.
pub(crate) fn sector_at(node: &Node, at: Vec2) -> Option<u32> {
    let Look::Radial { count, .. } = node.look else { return None };
    let (center, inner, outer) = ring_of(node);
    let way = at - center;
    let far = way.length() as f32;
    if far < inner * 0.5 || far > outer * 1.15 || count == 0 {
        return None;
    }
    let turn = real::atan2f(way.x, -way.y) / std::f32::consts::TAU;
    Some((turn * count as f32 + 0.5).rem_euclid(count as f32) as u32 % count)
}

/// The middle of the sector that is chosen.
pub(crate) fn chosen_at(node: &Node) -> Option<Vec2> {
    let Look::Radial { count, chosen: Some(chosen) } = node.look else { return None };
    let (center, _, outer) = ring_of(node);
    let (sin, cos) = real::sincosf(chosen as f32 / count as f32 * std::f32::consts::TAU);
    Some(center + Vec2::new(sin, -cos) * f64::from(outer * 0.71))
}

impl Ui {
    /// Choose one of a few around a centre, with the pointer, the arrow keys or the shoulder of a stick. `chosen` is
    /// the marked one. [`clicked`](Response::clicked) when the player takes it.
    pub fn radial<S: AsRef<str>>(&mut self, name: impl AsRef<str>, chosen: &mut usize, options: &[S]) -> Response {
        let count = options.len() as u32;
        *chosen = (*chosen).min(options.len().saturating_sub(1));
        let before = *chosen;
        let layout = Layout { flow: Flow::Stack, size: [Length::Px(320.); 2], ..Layout::default() };
        let flags = is::NAMED | is::ACTIVE | is::COMPACT;
        let look = Look::Radial { count, chosen: None };
        let index = self.begin(Role::Radial, name.as_ref(), flags, layout, look);
        let mut response = self.state_of(index);
        // The stick points at one directly.
        if response.focused && self.stick_at.length() > 0.6 && count > 0 {
            let turn = real::atan2f(self.stick_at.x, -self.stick_at.y) / std::f32::consts::TAU;
            *chosen = (turn * count as f32 + 0.5).rem_euclid(count as f32) as usize % options.len();
        }
        if response.hovered
            && self.device == Device::Mouse
            && let Some(at) = self.pointer
            && let Some(sector) = self.old.find(response.id).and_then(|i| sector_at(&self.old.nodes[i], at))
        {
            *chosen = (sector as usize).min(options.len().saturating_sub(1));
        }
        while let Some(told) = self.next_told(response.id) {
            response.note(&told);
            match told {
                Told::Adjust(by) if count > 0 => {
                    *chosen = (*chosen as i64 + i64::from(by)).rem_euclid(i64::from(count)) as usize;
                }
                Told::Sector(sector) => {
                    *chosen = (sector as usize).min(options.len().saturating_sub(1));
                    response.clicks = 1;
                }
                Told::Set(value) => *chosen = super::choice::option_named(&value, options).unwrap_or(*chosen),
                _ => {}
            }
        }
        response.changed = *chosen != before;
        let from = self.scene.options.len() as u32;
        for option in options {
            let option = self.scene.say(option.as_ref());
            self.scene.options.push(option);
        }
        self.scene.nodes[index].look = Look::Radial { count, chosen: (count > 0).then_some(*chosen as u32) };
        self.scene.nodes[index].holds = Holds::Choice { value: *chosen as u32, from, count };
        let ring = self.scene.nodes[index].layout.size[0];
        let outer = if let Length::Px(size) = ring { size * 0.5 } else { 160. };
        for (i, option) in options.iter().enumerate() {
            let turn = i as f32 / count as f32 * std::f32::consts::TAU;
            let (sin, cos) = real::sincosf(turn);
            let way = Vec2::new(sin, -cos) * f64::from(outer * 0.71);
            let layout = Layout {
                offset: way,
                align_self: Some(Align::Center),
                max: [outer * 0.62, f32::INFINITY],
                ..Layout::default()
            };
            let ink = self.ink(&Default::default(), self.theme.text.body, false, true, Tone::Text);
            let tone = if i == *chosen { Tone::Color(self.theme.colors.on_accent) } else { Tone::Text };
            let range = self.scene.say(option.as_ref());
            self.part(Look::Line(range, Ink { tone, edge: false, ..ink }), layout, [0.; 2]);
        }
        self.end(index);
        response
    }
}
