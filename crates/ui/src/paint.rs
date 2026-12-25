//! Drawing. All that depends on hover, press, focus and time is decided here, after the layout, so a picture never
//! lags behind it.
use crate::{
    edit::{Edit, Row},
    icon::Icon,
    input::Device,
    layout::Area,
    node::*,
    route::{BAR, bar_of},
    text::{Measure, draw, hash},
    theme::{Plate, Theme, Tone},
    ui::{KEY_PAD, Memory, Scene, Ui, flow_runs},
    widgets::ring_of,
};
use agentengine_canvas::{Canvas, Draw, Fonts, Image, StyleBox};
use agentengine_core::{Color, Rect2, Result, Transform2D, Vec2, math::real};
use std::ops::Range;

/// Radius of the knob of a slider.
pub(crate) const KNOB: f32 = 9.;
const CLEAR: Color = Color { r: 0., g: 0., b: 0., a: 0. };
const BLACK: Color = Color { r: 0., g: 0., b: 0., a: 1. };
const WHITE: Color = Color::ONE;

pub(crate) fn mix(a: Color, b: Color, part: f32) -> Color {
    let at = |a: f32, b: f32| a + (b - a) * part;
    Color::new(at(a.r, b.r), at(a.g, b.g), at(a.b, b.b), at(a.a, b.a))
}
fn alpha(color: Color, part: f32) -> Color {
    Color { a: color.a * part, ..color }
}
fn ease(t: f32) -> f32 {
    let left = 1. - t.clamp(0., 1.);
    1. - left * left * left
}
fn grown(rect: Rect2, by: f32) -> Rect2 {
    Rect2 { position: rect.position - Vec2::splat(by), size: rect.size + Vec2::splat(by * 2.) }
}

/// Of WCAG, from 1 to 21.
pub(crate) fn contrast(a: Color, b: Color) -> f64 {
    let light = |c: Color| c.srgb_to_linear().get_luminance() + 0.05;
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}
/// The colour of a text. On the picture of a game nothing may be faint.
pub(crate) fn tone_of(theme: &Theme, ink: &Ink, plain: Color) -> Color {
    let color = ink.tone.of(theme, plain);
    if !ink.edge {
        return color;
    }
    let text = theme.colors.text;
    if ink.tone == Tone::Plain && plain != text {
        // Somebody has chosen it for the row that this is in.
        return color;
    }
    // A theme with a light page writes dark, and that would vanish in its own dark edge.
    if contrast(text, BLACK) < contrast(text, WHITE) && !matches!(ink.tone, Tone::Color(_)) {
        let light = if ink.tone == Tone::Muted { 0.75 } else { 0.55 };
        return if matches!(ink.tone, Tone::Plain | Tone::Text) { WHITE } else { mix(color, WHITE, light) };
    }
    if ink.tone == Tone::Muted { mix(color, text, 0.5) } else { color }
}
/// Text for a surface of this colour.
fn readable(theme: &Theme, on: Color) -> Color {
    let c = &theme.colors;
    if contrast(c.text, on) >= contrast(c.on_accent, on) { c.text } else { c.on_accent }
}

/// How a widget is right now. Its parts are drawn with it.
#[derive(Clone, Copy, Debug)]
struct State {
    /// Where its nodes end.
    end: u32,
    hover: f32,
    press: f32,
    focus: f32,
    value: f32,
    selected: bool,
    /// Its text moves to the side.
    shift: f32,
    /// How long it has been held of the time it needs.
    held: f32,
    id: u64,
}
impl State {
    const NONE: Self =
        Self { end: 0, hover: 0., press: 0., focus: 0., value: 0., selected: false, shift: 0., held: 0., id: 0 };
}

/// What ends with a node.
enum After {
    Group(u32),
    /// The painted things move by this until here.
    Shift(u32, Vec2),
    Bar(u32, usize),
}
impl After {
    fn end(&self) -> u32 {
        match self {
            Self::Group(end) | Self::Shift(end, _) | Self::Bar(end, _) => *end,
        }
    }
}

struct Painter<'a> {
    canvas: &'a mut Canvas,
    fonts: &'a mut Fonts,
    measure: &'a mut Measure,
    theme: &'a Theme,
    /// The image of the pictures of the theme.
    sheet: Option<&'a Image>,
    scene: &'a Scene,
    area: Area,
    now: f64,
    /// Everything is moved by this.
    shift: Vec2,
    clip: Option<Rect2>,
    after: Vec<After>,
    states: Vec<State>,
    cuts: &'a mut Vec<(u32, f32)>,
}

/// Where a letter is beside its place.
fn sway(how: Sway, now: f64, letter: f32, size: f32) -> Vec2 {
    match how {
        Sway::Still => Vec2::ZERO,
        Sway::Waves => {
            let turn = (now * 5.5 - f64::from(letter) * 0.6).rem_euclid(std::f64::consts::TAU) as f32;
            Vec2::new(0., real::sincosf(turn).0 * size * 0.09)
        }
        Sway::Shakes => {
            let turn = hash((now * 22.) as u64, &letter.to_bits().to_le_bytes());
            let part = |bits: u64| (bits & 0xff) as f32 / 255. - 0.5;
            Vec2::new(part(turn), part(turn >> 8)) * f64::from(size * 0.11)
        }
    }
}

impl Ui {
    pub(crate) fn paint(&mut self, fonts: &mut Fonts, canvas: &mut Canvas) -> Result<()> {
        self.look_under_pointer();
        self.cuts.clear();
        let count = self.scene.nodes.len();
        self.inks.clear();
        self.inks.resize(count, self.theme.colors.text);
        self.ground.clear();
        self.ground.resize(count, [BLACK, WHITE]);
        let carried = self.carry.and_then(|carry| self.scene.find(carry.id));
        let shows_focus = self.focus_visible.then_some(self.focus).flatten();
        let press = self.press;
        let mut painter = Painter {
            canvas,
            fonts,
            measure: &mut self.measure,
            theme: &self.theme,
            sheet: self.sheet.as_ref(),
            scene: &self.scene,
            area: self.area,
            now: self.now,
            shift: Vec2::ZERO,
            clip: None,
            after: Vec::new(),
            states: Vec::new(),
            cuts: &mut self.cuts,
        };
        let rate = if self.theme.motion.change > 0. { self.step / self.theme.motion.change } else { f32::INFINITY };
        let enter = if self.theme.motion.enter > 0. { self.step / self.theme.motion.enter } else { f32::INFINITY };
        let mut order = std::mem::take(&mut self.order);
        order.clear();
        order.extend_from_slice(&self.scene.order);
        if !painter.canvas.commands.is_empty() {
            // Whatever the program has drawn before.
            painter.canvas.draw_set_transform(Vec2::ZERO, 0., Vec2::ONE);
            painter.canvas.clip(None);
        }
        for i in order.iter().map(|i| *i as usize) {
            let node = &self.scene.nodes[i];
            painter.leave(i, node.is(is::LAYER))?;
            let parent = node.parent as usize;
            let mut ink = self.inks[parent];
            let mut ground = self.ground[parent];
            if node.is(is::LAYER) {
                // A dialog stands on its scrim, a menu on what is under it: its own surface decides.
                ink = self.theme.colors.text;
                ground = [BLACK, WHITE];
            }
            // Disabled and new things are seen through.
            if node.is(is::DISABLED) && !self.scene.nodes[parent].is(is::DISABLED) {
                painter.group(node.end, self.theme.states.disabled);
            }
            if carried == Some(i) {
                painter.group(node.end, 0.35);
            }
            if node.is(is::ENTERS) {
                let frame = self.frame;
                let memory = self.memory.entry(node.id).or_default();
                let fresh = memory.seen + 1 < frame;
                // In the first frame of all nothing has to come in. After that every new thing does.
                memory.enter = if frame == 1 || enter >= 1. {
                    1.
                } else if fresh {
                    0.
                } else {
                    (memory.enter + enter).min(1.)
                };
                memory.seen = frame;
                let t = ease(memory.enter);
                if t < 1. {
                    painter.group(node.end, t);
                    if node.layout.place != Place::Cover {
                        painter.slide(node.end, Vec2::new(0., (t - 1.) * 8.));
                    }
                }
            }
            if node.is(is::ACTIVE) {
                let live = !node.is(is::DISABLED);
                let memory = self.memory.entry(node.id).or_default();
                let fresh = memory.seen + 1 < self.frame;
                let to = |from: &mut f32, target: f32, rate: f32| {
                    let way = target - *from;
                    *from = if fresh || way.abs() <= rate { target } else { *from + rate * way.signum() };
                };
                let pressed = press.filter(|press| press.id == node.id);
                to(&mut memory.hover, f32::from(u8::from(live && self.hovered == Some(node.id))), rate);
                to(&mut memory.press, f32::from(u8::from(live && pressed.is_some())), rate * 1.6);
                to(&mut memory.focus, f32::from(u8::from(live && shows_focus == Some(node.id))), rate * 1.4);
                let value = match node.holds {
                    Holds::Bool(on) => f32::from(u8::from(on)),
                    _ => 0.,
                };
                to(&mut memory.value, value, rate);
                memory.seen = self.frame;
                let held = pressed.filter(|press| node.hold > 0. && !press.spent);
                painter.states.push(State {
                    end: node.end,
                    hover: memory.hover,
                    press: memory.press,
                    focus: memory.focus,
                    value: memory.value,
                    selected: node.is(is::SELECTED),
                    shift: 0.,
                    held: held.map_or(0., |press| ((self.now - press.since) as f32 / node.hold).clamp(0., 1.)),
                    id: node.id,
                });
            }
            let mut edit = None;
            let mut trail = 0.;
            match node.look {
                Look::Edit { .. } => {
                    let owner = painter.states.last().map_or(0, |state| state.id);
                    edit = self.memory.get_mut(&owner).and_then(|memory| memory.edit.as_deref_mut());
                }
                Look::Bar { part, .. } => {
                    trail = trail_of(self.memory.entry(node.id).or_default(), part, self.frame, self.step)
                }
                _ => {}
            }
            painter.node(i, &mut ink, &mut ground, edit, trail)?;
            self.inks[i] = ink;
            self.ground[i] = ground;
            if node.layout.scroll[1] && node.content[1] > node.size[1] + 0.5 {
                painter.after.push(After::Bar(node.end, i));
            }
        }
        painter.leave(count, true)?;
        if let Some((carry, i)) = self.carry.zip(carried) {
            // What is dragged, over everything.
            let node = &self.scene.nodes[i];
            let center = node.rect().get_center();
            let to = if carry.pointer {
                self.pointer.unwrap_or(center)
            } else {
                let focus = self.focus.and_then(|id| self.scene.find(id)).unwrap_or(i);
                self.scene.nodes[focus].rect().get_center() - Vec2::new(0., 10.)
            };
            painter.group(count as u32 + 1, 0.95);
            painter.slide(count as u32 + 1, to - center);
            for k in i + 1..node.end as usize {
                painter.leave(k, false)?;
                let (mut ink, mut ground) = (self.inks[k], self.ground[k]);
                painter.free_node(k, &mut ink, &mut ground)?;
            }
            painter.leave(usize::MAX, true)?;
        }
        painter.set_clip(None);
        self.order = order;
        Ok(())
    }

    /// `true` if the pointer is over something else than before.
    pub(crate) fn look_under_pointer(&mut self) -> bool {
        let under = self.pointer.filter(|_| self.device == Device::Mouse).and_then(|at| self.hit(at));
        let node = under.map(|i| &self.scene.nodes[i]).filter(|node| node.is(is::ACTIVE) || !node.tip.is_empty());
        let id = node.map(|node| node.id);
        // While something is held, nothing else reacts.
        let id = id.filter(|id| self.press.is_none_or(|press| press.id == *id) || self.carry.is_some());
        let other = id != self.hovered;
        if other {
            self.hovered = id;
            self.hovered_since = self.now;
        }
        other
    }
}

/// The part of a bar that was lost: it waits a little, then runs after the value.
fn trail_of(memory: &mut Memory, part: f32, frame: u64, step: f32) -> f32 {
    if memory.seen + 1 < frame || part >= memory.value {
        memory.value = part;
        memory.enter = 0.;
    } else {
        memory.enter += step;
        if memory.enter > 0.35 {
            memory.value = (memory.value - step * 0.9).max(part);
        }
        if memory.value == part {
            memory.enter = 0.;
        }
    }
    memory.seen = frame;
    memory.value
}

impl Painter<'_> {
    fn group(&mut self, end: u32, part: f32) {
        self.canvas.group(Color { a: part, ..WHITE }, None);
        self.after.push(After::Group(end));
    }
    fn slide(&mut self, end: u32, by: Vec2) {
        self.after.push(After::Shift(end, self.shift));
        self.shift += by;
        self.canvas.draw_set_transform(self.shift, 0., Vec2::ONE);
    }
    /// End what does not reach to node `i`.
    fn leave(&mut self, i: usize, all: bool) -> Result<()> {
        while let Some(last) = self.after.last()
            && (all || last.end() as usize <= i)
        {
            match self.after.pop() {
                Some(After::Group(_)) => self.canvas.end_group(),
                Some(After::Shift(_, before)) => {
                    self.shift = before;
                    self.canvas.draw_set_transform(before, 0., Vec2::ONE);
                }
                Some(After::Bar(_, i)) => self.scroll_bar(i),
                None => break,
            }
        }
        while self.states.last().is_some_and(|state| all || state.end as usize <= i) {
            self.states.pop();
        }
        Ok(())
    }
    fn set_clip(&mut self, clip: Option<Rect2>) {
        let clip = clip.map(|clip| Rect2 { position: clip.position + self.shift, ..clip });
        if self.clip != clip {
            self.clip = clip;
            self.canvas.clip(clip);
        }
    }

    /// A node outside of its area.
    fn free_node(&mut self, i: usize, ink: &mut Color, ground: &mut [Color; 2]) -> Result<()> {
        self.set_clip(None);
        self.look(i, ink, ground, None, 0.)
    }

    fn node(
        &mut self,
        i: usize,
        ink: &mut Color,
        ground: &mut [Color; 2],
        edit: Option<&mut Edit>,
        trail: f32,
    ) -> Result<()> {
        let node = &self.scene.nodes[i];
        // A ring or shadow is a little larger than its widget.
        let around = grown(node.rect(), 5.);
        if !matches!(node.look, Look::None) || edit.is_some() {
            if !around.intersects(node.clip) {
                // It still says what its parts stand on.
                return Ok(());
            }
            self.set_clip((!node.clip.encloses(around)).then_some(node.clip));
        }
        self.look(i, ink, ground, edit, trail)
    }

    /// The colour of a row, column or panel is that of the texts in it.
    fn hand_on(&self, node: &Node, ink: &mut Color) {
        if node.is(is::CONTAINER) && !node.is(is::ACTIVE) {
            *ink = node.tint.of(self.theme, *ink);
        }
    }

    fn state(&self) -> State {
        self.states.last().copied().unwrap_or(State::NONE)
    }

    fn look(
        &mut self,
        i: usize,
        ink: &mut Color,
        ground: &mut [Color; 2],
        edit: Option<&mut Edit>,
        trail: f32,
    ) -> Result<()> {
        let scene = self.scene;
        let node = &scene.nodes[i];
        let rect = node.rect();
        let theme = self.theme;
        let colors = &theme.colors;
        let state = self.state();
        match &node.look {
            Look::None => self.hand_on(node, ink),
            Look::Surface(surface) => {
                self.hand_on(node, ink);
                self.surface(rect, surface);
                let ribbon = theme.pictures.title.color.filter(|_| surface.kind == Kind::Title);
                *ground = ground.map(|under| under.blend(ribbon.unwrap_or(surface.fill)));
            }
            Look::Skin(skin) => {
                let fill = self.skin(*skin, rect, node, state, ink);
                *ground = ground.map(|under| under.blend(fill));
            }
            Look::Line(text, style) => {
                let text = scene.read(text);
                let color = tone_of(theme, style, *ink);
                *ink = color;
                let width = rect.size.x;
                let mut shown = text;
                let cut;
                if let Some(end) = self.measure.cut(self.fonts, style.font, style.size, text, width)? {
                    self.cuts.push((i as u32, node.own[0]));
                    cut = format!("{}…", &text[..end]);
                    shown = &cut;
                }
                let x = self.aligned(style, shown, width)? + state.shift;
                let [up, down] = self.measure.metrics(self.fonts, style.font, style.size)?;
                let y = self.snap((rect.size.y - up - down) * 0.5) + up;
                let at = rect.position + Vec2::new(x, y);
                draw(self.canvas, style.font, style.size, at, shown, color, style.strong, style.edge);
            }
            Look::Paragraph(text, style) => {
                let text = scene.read(text);
                let color = tone_of(theme, style, *ink);
                *ink = color;
                let lines = self.measure.lines(self.fonts, style.font, style.size, text, rect.size.x.max(2.))?;
                let [up, down] = self.measure.metrics(self.fonts, style.font, style.size)?;
                for (row, (bytes, width)) in lines.iter().enumerate() {
                    let line = text[bytes.start as usize..bytes.end as usize].trim_end();
                    let y = self.snap(row as f32 * (up + down) * theme.text.line_height) + up;
                    let free = rect.size.x - width;
                    let x = match style.align {
                        Align::Center => self.snap(free * 0.5),
                        Align::End => self.snap(free),
                        _ => 0.,
                    };
                    let at = rect.position + Vec2::new(x, y);
                    draw(self.canvas, style.font, style.size, at, line, color, style.strong, style.edge);
                }
            }
            Look::Rich(runs, align, shown) => {
                let runs = &scene.runs[runs.start as usize..runs.end as usize];
                self.rich(rect, runs, *align, *shown, *ink)?;
            }
            Look::Edit { text, hint, ink: style, multiline } => {
                if let Some(edit) = edit {
                    self.edit(node, edit, scene.read(text), scene.read(hint), *style, *multiline, state)?;
                }
                *ink = colors.text;
            }
            Look::Icon(icon, side, tone) => {
                let color = tone.of(theme, *ink);
                let at = rect.position + (rect.size - Vec2::splat(*side)) * 0.5 + Vec2::new(state.shift, 0.);
                icon.draw(self.canvas, Rect2 { position: at, size: Vec2::splat(*side) }, color);
            }
            Look::Image(image, tint) => {
                self.canvas.draw_texture_rect(&scene.images[*image as usize], rect, false, *tint, false);
            }
            Look::Canvas(picture) => {
                self.set_clip(Some(rect.intersection(node.clip)));
                self.picture(&scene.pictures[*picture as usize], rect);
            }
            Look::Track { part, tone, mark } => self.track(rect, *part, *mark, tone.of(theme, colors.accent), state),
            Look::Bar { part, tone } => self.bar(rect, *part, trail, tone.of(theme, colors.accent)),
            Look::Switch(_) if self.shows(&theme.pictures.switch) => {
                let pictures = &theme.pictures;
                let on = ease(state.value);
                self.pictured(&pictures.switch, rect, state, WHITE);
                self.pictured(&pictures.switched, rect, state, alpha(WHITE, on));
                let half = self.natural(&pictures.knob) * 0.5;
                let x = half.x + on * (rect.size.x - 2. * half.x);
                self.knob(rect.position + Vec2::new(x, rect.size.y * 0.5), state);
            }
            Look::Tick(_) if self.shows(&theme.pictures.tick) => {
                self.pictured(&theme.pictures.tick, rect, state, WHITE);
                self.pictured(&theme.pictures.ticked, rect, state, alpha(WHITE, ease(state.value)));
            }
            Look::Dot(_) if self.shows(&theme.pictures.dot) => {
                self.pictured(&theme.pictures.dot, rect, state, WHITE);
                self.pictured(&theme.pictures.dotted, rect, state, alpha(WHITE, ease(state.value)));
            }
            Look::Switch(_) => {
                let on = ease(state.value);
                let base = mix(colors.sunken, colors.accent, on);
                let edge = mix(mix(colors.line, colors.text, 0.25 + state.hover * 0.3), colors.accent, on);
                self.plate(rect, base, edge, 1.5, rect.size.y * 0.5);
                let radius = rect.size.y * 0.5 - 5. + state.press;
                let x = radius + 5. + on * (rect.size.x - 2. * (radius + 5.));
                let center = rect.position + Vec2::new(x, rect.size.y * 0.5);
                self.canvas.draw_circle(center, radius, mix(colors.muted, colors.on_accent, on), true, -1., true);
            }
            Look::Tick(_) => {
                let on = ease(state.value);
                let edge = mix(mix(colors.line, colors.text, 0.35 + state.hover * 0.3), colors.accent, on);
                self.plate(rect, mix(colors.sunken, colors.accent, on), edge, 1.5, 6.);
                if on > 0.01 {
                    Icon::Check.draw(self.canvas, grown(rect, -3.), alpha(colors.on_accent, on));
                }
            }
            Look::Dot(_) => {
                let on = ease(state.value);
                let edge = mix(mix(colors.line, colors.text, 0.35 + state.hover * 0.3), colors.accent, on);
                let radius = rect.size.x * 0.5;
                self.canvas.draw_circle(rect.get_center(), radius, edge, true, -1., true);
                self.canvas.draw_circle(
                    rect.get_center(),
                    radius - 1.5,
                    Color { a: 1., ..colors.sunken },
                    true,
                    -1.,
                    true,
                );
                if on > 0.01 {
                    self.canvas.draw_circle(rect.get_center(), 5.5 * on, colors.accent, true, -1., true);
                }
            }
            Look::Divider => self.canvas.draw_rect(rect, colors.line, true, -1., false),
            Look::Radial { count, chosen } => {
                self.radial(node, *count, *chosen, state);
                *ground = ground.map(|under| under.blend(colors.raised));
            }
        }
        Ok(())
    }

    /// Round to a device pixel.
    fn snap(&self, v: f32) -> f32 {
        (v * self.area.scale).round() / self.area.scale
    }
    fn aligned(&mut self, style: &Ink, text: &str, width: f32) -> Result<f32> {
        if matches!(style.align, Align::Start | Align::Stretch) {
            return Ok(0.);
        }
        let free = width - self.measure.width(self.fonts, style.font, style.size, text)?;
        Ok(self.snap(if style.align == Align::Center { free * 0.5 } else { free }).max(0.))
    }

    /// Whether the theme has this picture.
    fn shows(&self, plate: &Plate) -> bool {
        self.sheet.is_some() && plate.is_there()
    }
    /// A picture as large as it is in the image.
    fn natural(&self, plate: &Plate) -> Vec2 {
        Vec2::new(plate.at[2], plate.at[3]) / f64::from(self.theme.pictures.density)
    }
    /// A picture of the theme in place of a surface, as it looks in this state. `false`: there is none.
    fn pictured(&mut self, plate: &Plate, rect: Rect2, state: State, tint: Color) -> bool {
        if !self.shows(plate) {
            return false;
        }
        let dark = if plate.down.is_some() { 0. } else { self.theme.states.press * state.press };
        let [left, top, ..] = plate.at;
        self.slices([left, top], plate, rect, mix(tint, Color { a: tint.a, ..BLACK }, dark));
        // Nobody sees it below the pressed one.
        if let Some(over) = plate.over.filter(|_| state.hover > 0. && (plate.down.is_none() || state.press < 1.)) {
            self.slices(over, plate, rect, alpha(tint, state.hover));
        } else if plate.over.is_none() && state.hover > 0. {
            let light = Color { a: self.theme.states.hover * state.hover * tint.a, ..WHITE };
            self.plate(rect, light, CLEAR, 0., self.theme.radius.control);
        }
        if let Some(down) = plate.down.filter(|_| state.press > 0.) {
            self.slices(down, plate, rect, alpha(tint, state.press));
        }
        true
    }
    /// The corners as they are, and what is between them stretched.
    fn slices(&mut self, from: [f32; 2], plate: &Plate, rect: Rect2, tint: Color) {
        let Some(sheet) = self.sheet.filter(|_| tint.a > 0.004) else { return };
        let part = 1. / self.theme.pictures.density.max(0.01);
        let [left, top, right, bottom] = plate.out.map(|out| out * part);
        let rect = Rect2 {
            position: rect.position - Vec2::new(left, top),
            size: rect.size + Vec2::new(left + right, top + bottom),
        };
        if rect.size.x <= 0. || rect.size.y <= 0. {
            return;
        }
        let mut cuts = [[(0., 0.); 4]; 2];
        for axis in 0..2 {
            let (length, long) = (rect.size[axis], plate.at[2 + axis]);
            let [first, last] = [plate.edge[axis], plate.edge[2 + axis]].map(|edge| edge.clamp(0., long));
            // Something smaller than its corners has smaller corners.
            let fits = part.min(length / (first + last).max(0.01));
            let (begin, end) = (rect.position[axis], rect.position[axis] + length);
            cuts[axis] = [
                (begin, from[axis]),
                (self.snap(begin + first * fits).clamp(begin, end), from[axis] + first),
                (self.snap(end - last * fits).clamp(begin, end), from[axis] + long - last),
                (end, from[axis] + long),
            ];
        }
        for row in cuts[1].windows(2) {
            for column in cuts[0].windows(2) {
                let place = |k: usize| Vec2::new(if k == 0 { column[0].0 } else { column[1].0 }, row[k].0);
                let source = |k: usize| Vec2::new(if k == 0 { column[0].1 } else { column[1].1 }, row[k].1);
                let to = Rect2 { position: place(0), size: place(1) - place(0) };
                let from = Rect2 { position: source(0), size: source(1) - source(0) };
                if to.size.x > 0. && to.size.y > 0. && from.size.x > 0. && from.size.y > 0. {
                    self.canvas.draw_texture_rect_region(sheet, to, from, tint, false, true);
                }
            }
        }
    }
    fn knob(&mut self, center: Vec2, state: State) {
        let plate = &self.theme.pictures.knob;
        let size = self.natural(plate);
        let corner = center - size * 0.5;
        let corner = Vec2::new(self.snap(corner.x), self.snap(corner.y));
        self.pictured(plate, Rect2 { position: corner, size }, state, WHITE);
    }

    fn plate(&mut self, rect: Rect2, fill: Color, border: Color, width: f32, radius: f32) {
        // Two corners that touch would leave a mark where they meet.
        let radius = radius.min(rect.size.x.min(rect.size.y) * 0.5 - 0.5).max(0.);
        let style = StyleBox {
            fill,
            border,
            border_width: [width; 4],
            radius: [radius; 4],
            corner_detail: detail(radius * self.area.scale),
            ..StyleBox::default()
        };
        self.canvas.draw_style_box(&style, rect);
    }
    fn surface(&mut self, rect: Rect2, surface: &Surface) {
        if surface.shadow > 0. {
            let style = StyleBox {
                fill: CLEAR,
                radius: [surface.radius; 4],
                corner_detail: 6,
                shadow: self.theme.colors.shadow,
                shadow_size: surface.shadow,
                shadow_offset: Vec2::new(0., surface.shadow * 0.3),
                ..StyleBox::default()
            };
            self.canvas.draw_style_box(&style, rect);
        }
        let pictures = &self.theme.pictures;
        let plate = match surface.kind {
            Kind::Plain => None,
            Kind::Panel => Some(&pictures.panel),
            Kind::Popup => Some(&pictures.popup),
            Kind::Title => Some(&pictures.title),
        };
        if plate.is_some_and(|plate| self.pictured(plate, rect, State::NONE, WHITE)) {
            return;
        }
        self.plate(rect, surface.fill, surface.border, surface.width, surface.radius);
        if surface.sheen {
            let top = Color { a: 0.035, ..WHITE };
            let part = Rect2 { size: Vec2::new(rect.size.x, rect.size.y.min(160.)), ..rect };
            self.shade(grown(part, -1.), surface.radius - 1., top, alpha(top, 0.), rect.size.y > 160.);
        }
    }
    /// A soft change of colour from the top to the bottom. `open`: the lower corners are not round.
    fn shade(&mut self, rect: Rect2, radius: f32, top: Color, bottom: Color, open: bool) {
        if rect.size.x <= 0. || rect.size.y <= 0. {
            return;
        }
        let radius = radius.min(rect.size.x * 0.5).min(rect.size.y * 0.5).max(0.);
        const DETAIL: usize = 5;
        let mut points = [Vec2::ZERO; 4 * (DETAIL + 1)];
        let mut shades = [CLEAR; 4 * (DETAIL + 1)];
        for (k, point) in points.iter_mut().enumerate() {
            let (corner, step) = (k / (DETAIL + 1), k % (DETAIL + 1));
            let round = if open && corner >= 2 { 0. } else { radius };
            let turn =
                std::f32::consts::PI + (corner as f32 + step as f32 / DETAIL as f32) * std::f32::consts::FRAC_PI_2;
            let (sin, cos) = real::sincosf(turn);
            let x = if matches!(corner, 0 | 3) { round } else { rect.size.x - round };
            let y = if corner < 2 { round } else { rect.size.y - round };
            // Two points at the same place would confuse the triangulation.
            let nudge = if round == 0. { step as f32 * 0.01 } else { 0. };
            *point = rect.position
                + Vec2::new(
                    x + cos * round - nudge * f32::from(u8::from(corner == 2)),
                    y + sin * round - nudge * f32::from(u8::from(corner == 3)),
                );
            shades[k] = mix(top, bottom, ((point.y - rect.position.y) / rect.size.y).clamp(0., 1.));
        }
        self.canvas.draw_polygon(&points, &shades, &[], None);
    }
    fn ring(&mut self, rect: Rect2, radius: f32, by: f32, color: Color) {
        if color.a > 0.004 {
            self.plate(grown(rect, by), CLEAR, color, self.theme.states.ring, (radius + by).max(0.));
        }
    }

    /// The surface of a widget. Returns what its text stands on.
    fn skin(&mut self, skin: Skin, rect: Rect2, node: &Node, state: State, ink: &mut Color) -> Color {
        let theme = self.theme;
        let c = &theme.colors;
        let radius = theme.radius.control.min(rect.size.y * 0.5);
        let State { hover, press, focus, .. } = state;
        let lit = |color: Color| {
            let light = mix(color, Color { a: color.a, ..WHITE }, theme.states.hover * hover);
            mix(light, Color { a: color.a, ..BLACK }, theme.states.press * press)
        };
        let ring = alpha(c.focus, focus);
        let marked = hover.max(focus);
        // Without a surface of their own the colour is that of the text.
        let bare = matches!(skin, Skin::Quiet | Skin::Item | Skin::Entry);
        let plain = if bare { node.tint.of(theme, *ink) } else { *ink };
        *ink = plain;
        let pictures = &theme.pictures;
        let plate = match skin {
            Skin::Button if node.tint != Tone::Plain => &pictures.colored,
            Skin::Button if !state.selected => &pictures.button,
            Skin::Button | Skin::Primary => &pictures.primary,
            Skin::Danger => &pictures.danger,
            Skin::Field => &pictures.field,
            Skin::Slot => &pictures.slot,
            Skin::Tab if state.selected => &pictures.tabbed,
            Skin::Tab => &pictures.tab,
            _ => &Plate::default(),
        };
        if self.shows(plate) {
            let base = match skin {
                Skin::Button if !state.selected => c.raised,
                Skin::Button | Skin::Primary => c.accent,
                Skin::Danger => c.bad,
                Skin::Field | Skin::Slot => c.sunken,
                _ => c.surface,
            };
            let base = node.tint.of(theme, plate.color.unwrap_or(base));
            let is_colored = matches!(skin, Skin::Button) && node.tint != Tone::Plain;
            self.pictured(plate, rect, state, if is_colored { Color { a: 1., ..base } } else { WHITE });
            if state.held > 0. {
                let part = Rect2 { size: Vec2::new(rect.size.x * state.held, rect.size.y), ..rect };
                self.plate(part, Color { a: 0.32, ..WHITE }, CLEAR, 0., radius);
            }
            if skin == Skin::Slot {
                if node.tint != Tone::Plain {
                    self.plate(grown(rect, -4.), alpha(base, 0.4), CLEAR, 0., (radius - 4.).max(0.));
                }
                if state.selected {
                    self.pictured(&pictures.chosen, rect, State::NONE, WHITE);
                }
            }
            let is_part = skin == Skin::Field && {
                // Other settings show the focus around the whole line, if they have a label.
                let owner = self.scene.around(node.parent as usize, is::ACTIVE).map(|i| &self.scene.nodes[i]);
                !owner.is_some_and(|owner| owner.is(is::EDIT) || owner.look == Look::None)
            };
            if !is_part {
                self.ring(rect, radius, 3., ring);
            }
            // The picture of a closed tab lies deeper than the surface that `muted` is made for.
            let quiet = mix(c.muted, c.text, marked.max(0.6));
            *ink = if skin == Skin::Tab && !state.selected { quiet } else { readable(theme, base) };
            return base;
        }
        match skin {
            Skin::Button | Skin::Primary | Skin::Danger => {
                let base = match skin {
                    Skin::Primary => c.accent,
                    Skin::Danger => c.bad,
                    _ => c.raised,
                };
                let base = node.tint.of(theme, base);
                let strong = skin != Skin::Button || node.tint != Tone::Plain;
                let selected = state.selected && !strong;
                let base = if selected { mix(base, c.accent, 0.25) } else { base };
                let fill = lit(base);
                let border = if selected { c.accent } else { mix(c.line, alpha(WHITE, 0.3), hover * 0.4) };
                self.plate(rect, fill, border, 1., radius);
                let top = Color { a: if strong { 0.14 } else { 0.045 } * (1. - press), ..WHITE };
                self.shade(grown(rect, -1.), radius - 1., top, alpha(top, 0.), false);
                if state.held > 0. {
                    let part = Rect2 { size: Vec2::new(rect.size.x * state.held, rect.size.y), ..rect };
                    self.plate(part, Color { a: 0.32, ..WHITE }, CLEAR, 0., radius);
                }
                self.ring(rect, radius, 3., ring);
                *ink = readable(theme, base);
                fill
            }
            Skin::Bare => {
                self.ring(rect, radius, 0., ring);
                CLEAR
            }
            Skin::Quiet | Skin::Header => {
                // On a light page a full mark would be nearly as dark as the text on it.
                let is_dark = contrast(c.text, mix(c.surface, Color { a: 1., ..c.raised }, 0.8)) < 4.;
                let fill = alpha(lit(c.raised), marked * if is_dark { 0.28 } else { 0.8 });
                self.plate(rect, fill, CLEAR, 0., radius);
                self.ring(rect, radius, 0., ring);
                fill
            }
            Skin::Entry => {
                let on = ease(focus.max(hover * 0.55));
                let fade = [alpha(c.accent, 0.24 * on), alpha(c.accent, 0.)];
                let end = rect.end();
                let corners =
                    [rect.position, Vec2::new(end.x, rect.position.y), end, Vec2::new(rect.position.x, end.y)];
                self.canvas.draw_primitive(&corners, &[fade[0], fade[1], fade[1], fade[0]], &[], None);
                let bar = Rect2 {
                    position: rect.position + Vec2::new(0., rect.size.y * 0.5 * (1. - on)),
                    size: Vec2::new(3., rect.size.y * on),
                };
                self.canvas.draw_rect(bar, c.accent, true, -1., false);
                if let Some(state) = self.states.last_mut() {
                    state.shift = self.area.scale.recip() * (on * 8. * self.area.scale).round();
                }
                let plain = if node.tint == Tone::Plain { c.text } else { plain };
                *ink = mix(mix(plain, c.muted, 0.45), plain, on.max(press));
                alpha(c.accent, 0.12 * on)
            }
            Skin::Item => {
                let base = if state.selected { alpha(c.accent, 0.17) } else { CLEAR };
                let over = alpha(WHITE, (if state.selected { 0.04 } else { 0.09 }) * marked + 0.04 * press);
                let fill = base.blend(over);
                self.plate(rect, fill, CLEAR, 0., radius);
                if state.selected {
                    let bar = Rect2 {
                        position: rect.position + Vec2::new(0., rect.size.y * 0.25),
                        size: Vec2::new(3., rect.size.y * 0.5),
                    };
                    self.plate(bar, c.accent, CLEAR, 0., 1.5);
                }
                self.ring(rect, radius, 0., ring);
                fill
            }
            Skin::Setting => {
                let fill = alpha(WHITE, 0.055 * marked);
                self.plate(rect, fill, CLEAR, 0., radius);
                // For a text it is around the place where one writes.
                if !node.is(is::EDIT) {
                    self.ring(rect, radius, 0., ring);
                }
                fill
            }
            Skin::Field => {
                let edge = mix(mix(c.line, c.text, 0.12 + 0.25 * hover), c.accent, focus);
                self.plate(rect, c.sunken, edge, 1., radius);
                // Other settings show the focus around the whole line, if they have a label.
                let owner = self.scene.around(node.parent as usize, is::ACTIVE).map(|i| &self.scene.nodes[i]);
                if owner.is_some_and(|owner| owner.is(is::EDIT) || owner.look == Look::None) {
                    self.ring(rect, radius, 2., ring);
                }
                *ink = c.text;
                c.sunken
            }
            Skin::Slot => {
                let edge = if state.selected { c.accent } else { mix(c.line, c.text, 0.06 + 0.3 * hover) };
                let fill = node.tint.of(theme, c.sunken);
                self.plate(
                    rect,
                    mix(fill, Color { a: fill.a, ..WHITE }, 0.05 * hover),
                    edge,
                    if state.selected { 2. } else { 1. },
                    radius,
                );
                self.ring(rect, radius, 2., ring);
                fill
            }
            Skin::Tab => {
                let on = if state.selected { 1. } else { 0. };
                let fill = alpha(WHITE, 0.07 * on + 0.045 * marked * (1. - on));
                self.plate(rect, fill, CLEAR, 0., radius);
                if state.selected {
                    let width = (rect.size.x - 24.).max(8.);
                    let at = Vec2::new((rect.size.x - width) * 0.5, rect.size.y - 3.);
                    self.plate(
                        Rect2 { position: rect.position + at, size: Vec2::new(width, 3.) },
                        c.accent,
                        CLEAR,
                        0.,
                        1.5,
                    );
                }
                self.ring(rect, radius, 0., ring);
                *ink = mix(c.muted, c.text, on.max(marked * 0.8));
                fill
            }
        }
    }

    fn track(&mut self, rect: Rect2, part: f32, mark: Option<f32>, color: Color, state: State) {
        let c = &self.theme.colors;
        let y = rect.position.y + rect.size.y * 0.5;
        let (from, length) = (rect.position.x + KNOB, (rect.size.x - 2. * KNOB).max(0.));
        if self.shows(&self.theme.pictures.knob) && self.shows(&self.theme.pictures.track) {
            let line =
                Rect2 { position: Vec2::new(rect.position.x, self.snap(y - 6.)), size: Vec2::new(rect.size.x, 12.) };
            self.well(line, (KNOB + length * part) / rect.size.x.max(1.), color);
            self.knob(Vec2::new(from + length * part, y), state);
            return;
        }
        let line = Rect2 { position: Vec2::new(from - 3., y - 3.), size: Vec2::new(length + 6., 6.) };
        self.plate(line, c.sunken, mix(c.line, c.text, 0.15), 1., 3.);
        let x = self.snap(from + length * part);
        if part > 0. {
            self.plate(Rect2 { size: Vec2::new(x - line.position.x, 6.), ..line }, color, CLEAR, 0., 3.);
        }
        if let Some(mark) = mark {
            let at = self.snap(from + length * mark.clamp(0., 1.));
            let size = Vec2::new(2., 12.);
            self.plate(Rect2 { position: Vec2::new(at - 1., y - 6.), size }, alpha(c.text, 0.75), CLEAR, 0., 1.);
        }
        let center = Vec2::new(x, y);
        let marked = state.hover.max(state.focus);
        self.canvas.draw_circle(center + Vec2::new(0., 1.), KNOB + 0.5, alpha(c.shadow, 0.9), true, -1., true);
        if state.press > 0. {
            self.canvas.draw_circle(center, KNOB + 6. * state.press, alpha(color, 0.25), true, -1., true);
        }
        self.canvas.draw_circle(center, KNOB - 1. + marked, mix(c.text, color, 0.12), true, -1., true);
        self.canvas.draw_circle(center, 3.2, color, true, -1., true);
    }

    /// The pictures of a bar.
    fn well(&mut self, rect: Rect2, part: f32, color: Color) {
        self.pictured(&self.theme.pictures.track, rect, State::NONE, WHITE);
        self.filled(rect, part, color);
    }
    fn filled(&mut self, rect: Rect2, part: f32, color: Color) {
        let mut plate = self.theme.pictures.fill;
        let scale = 1. / self.theme.pictures.density.max(0.01);
        // How far it is inside of the well. Its edges are not a part of the value.
        let [left, top, right, bottom] = plate.out.map(|out| out * scale);
        let inner = Rect2 {
            position: rect.position - Vec2::new(left, top),
            size: rect.size + Vec2::new(left + right, top + bottom),
        };
        plate.out = [0.; 4];
        let width = inner.size.x * part;
        if width >= 1. {
            self.pictured(&plate, Rect2 { size: Vec2::new(width, inner.size.y), ..inner }, State::NONE, color);
        }
    }

    fn bar(&mut self, rect: Rect2, part: f32, trail: f32, color: Color) {
        if self.shows(&self.theme.pictures.track) && self.shows(&self.theme.pictures.fill) {
            self.pictured(&self.theme.pictures.track, rect, State::NONE, WHITE);
            if trail > part + 0.001 {
                self.filled(rect, trail, alpha(mix(color, WHITE, 0.55), 0.75));
            }
            self.filled(rect, part, color);
            return;
        }
        let c = &self.theme.colors;
        let radius = (rect.size.y * 0.5).min(5.);
        let edge = mix(c.line, c.text, 0.1);
        self.plate(rect, Color { a: c.sunken.a.max(0.7), ..c.sunken }, edge, 1., radius);
        let inner = grown(rect, -1.);
        let mut fill = |part: f32, color: Color| -> Option<Rect2> {
            let width = inner.size.x * part;
            (width >= 1.).then(|| {
                let part = Rect2 { size: Vec2::new(width, inner.size.y), ..inner };
                self.plate(part, color, CLEAR, 0., radius - 1.);
                part
            })
        };
        if trail > part + 0.001 {
            fill(trail, alpha(mix(color, WHITE, 0.55), 0.75));
        }
        if let Some(done) = fill(part, color) {
            let top = Color { a: 0.28, ..WHITE };
            self.shade(done, radius - 1., top, alpha(BLACK, 0.12), false);
        }
    }

    fn rich(&mut self, rect: Rect2, runs: &[Piece], align: Align, shown: f32, ink: Color) -> Result<()> {
        let Self { canvas, measure, theme, scene, area, now, .. } = self;
        // The baseline of the largest run is that of all.
        let mut rise: f32 = 0.;
        let mut heights = Vec::with_capacity(runs.len());
        for run in runs {
            let metrics = measure.metrics(self.fonts, run.ink.font, run.ink.size)?;
            rise = rise.max(metrics[0]);
            heights.push(metrics);
        }
        let mut words: Vec<(usize, Range<u32>, Vec2)> = Vec::new();
        flow_runs(
            measure,
            self.fonts,
            &scene.text,
            runs,
            rect.size.x,
            theme.text.line_height,
            align,
            &mut |run, bytes, at| words.push((run, bytes, at)),
        )?;
        let c = &theme.colors;
        let mut letter = 0;
        for (which, bytes, at) in words {
            let run = &runs[which];
            let text = scene.read(&bytes);
            let first = letter as f32;
            letter += text.chars().count();
            if first >= shown {
                break;
            }
            let snap = |v: f32| (v * area.scale).round() / area.scale;
            let mut at = rect.position + Vec2::new(snap(at.x), snap(at.y) + rise);
            let mut color = tone_of(theme, &run.ink, ink);
            if run.key {
                let [up, down] = heights[which];
                let width = measure.width(self.fonts, run.ink.font, run.ink.size, text)?;
                let cap = Rect2 {
                    position: at - Vec2::new(0., up + 2.),
                    size: Vec2::new(width + KEY_PAD - 2., up + down + 4.5),
                };
                let style = StyleBox {
                    fill: Color { a: 1., ..c.raised },
                    border: mix(c.line, c.text, 0.35),
                    border_width: [1., 1., 1., 2.5],
                    radius: [4.; 4],
                    corner_detail: 4,
                    ..StyleBox::default()
                };
                canvas.draw_style_box(&style, cap);
                at.x += (KEY_PAD - 2.) * 0.5;
                color = if contrast(c.text, c.raised) < 4.5 { readable(theme, c.raised) } else { c.text };
            }
            let Ink { font, size, strong, edge, .. } = run.ink;
            let text = text.trim_end();
            if run.sway == Sway::Still && letter as f32 <= shown {
                draw(canvas, font, size, at, text, color, strong, edge);
                continue;
            }
            // Letter by letter: some are not there yet, or each goes its own way.
            let stops = measure.stops(self.fonts, font, size, text)?;
            for pair in stops.windows(2) {
                let [(from, x), (to, _)] = [pair[0], pair[1]];
                let number = first + text[..from as usize].chars().count() as f32;
                let there = (shown - number).clamp(0., 1.);
                if there <= 0. {
                    break;
                }
                let move_by = sway(run.sway, *now, number, f32::from(size));
                let at = at + Vec2::new(x, (1. - there) * f32::from(size) * 0.12) + move_by;
                draw(canvas, font, size, at, &text[from as usize..to as usize], alpha(color, there), strong, edge);
            }
        }
        Ok(())
    }

    /// The text of a field. Where its letters are is kept, for the pointer and for the next move of the cursor.
    fn edit(
        &mut self,
        node: &Node,
        edit: &mut Edit,
        text: &str,
        hint: &str,
        style: Ink,
        multiline: bool,
        state: State,
    ) -> Result<()> {
        let c = &self.theme.colors;
        let rect = node.rect();
        let [up, down] = self.measure.metrics(self.fonts, style.font, style.size)?;
        let height = if multiline { ((up + down) * self.theme.text.line_height).round() } else { up + down };
        let made_of = hash(u64::from(rect.size.x.to_bits()) ^ u64::from(style.size) << 40, text.as_bytes());
        if edit.made_of != made_of || edit.rows.is_empty() {
            edit.rows.clear();
            if multiline {
                for (bytes, _) in
                    self.measure.lines(self.fonts, style.font, style.size, text, rect.size.x.max(2.))?.iter()
                {
                    // Spaces at the end of a line belong to it, but the cursor stays before them.
                    let line = text[bytes.start as usize..bytes.end as usize].trim_end_matches('\n');
                    let mut stops = self.measure.stops(self.fonts, style.font, style.size, line)?;
                    stops.iter_mut().for_each(|(at, _)| *at += bytes.start);
                    edit.rows.push(Row { stops });
                }
                if text.is_empty() || text.ends_with('\n') {
                    edit.rows.push(Row { stops: vec![(text.len() as u32, 0.)] });
                }
            } else {
                edit.rows.push(Row { stops: self.measure.stops(self.fonts, style.font, style.size, text)? });
            }
            edit.made_of = made_of;
        }
        edit.row_height = height;
        let cursor = edit.place(edit.cursor + edit.compose.len());
        // Scroll so that the cursor stays inside.
        let extent = [
            edit.rows.iter().filter_map(|row| row.stops.last()).fold(0., |most: f32, stop| most.max(stop.1)) + 2.,
            edit.rows.len() as f32 * height,
        ];
        let at = [cursor.x, cursor.y];
        for axis in 0..2 {
            let view = rect.size[axis];
            let depth = if axis == 0 { 2. } else { height };
            let to = edit.scroll[axis].min(at[axis]).max(at[axis] + depth - view);
            edit.scroll[axis] = to.clamp(0., (extent[axis] - view).max(0.));
        }
        // A single line stands in the middle.
        let middle = if multiline { 0. } else { self.snap((rect.size.y - height) * 0.5) };
        let origin =
            rect.position + Vec2::new(0., middle) - Vec2::new(self.snap(edit.scroll.x), self.snap(edit.scroll.y));
        self.set_clip(Some(grown(rect, 1.).intersection(node.clip)));
        if text.is_empty() {
            draw(
                self.canvas,
                style.font,
                style.size,
                origin + Vec2::new(0., up),
                hint,
                alpha(c.muted, 0.8),
                false,
                false,
            );
        }
        let selection = edit.selection();
        let focused = state.focus > 0.;
        for (row, line) in edit.rows.iter().enumerate() {
            let y = row as f32 * height;
            if y + height < edit.scroll.y || y > edit.scroll.y + rect.size.y {
                continue;
            }
            let (Some((from, _)), Some((to, end))) = (line.stops.first(), line.stops.last()) else { continue };
            let (from, to) = (*from as usize, *to as usize);
            if !selection.is_empty() && selection.start <= to && selection.end >= from {
                let x =
                    |at: usize| line.stops.iter().rev().find(|stop| stop.0 as usize <= at).map_or(0., |stop| stop.1);
                let left = x(selection.start.max(from));
                let right = if selection.end > to { end + 4. } else { x(selection.end) };
                let part =
                    Rect2 { position: origin + Vec2::new(left, y), size: Vec2::new((right - left).max(0.), height) };
                self.canvas.draw_rect(part, alpha(c.accent, if focused { 0.38 } else { 0.2 }), true, -1., false);
            }
            let at = origin + Vec2::new(0., y + up);
            draw(self.canvas, style.font, style.size, at, &text[from..to], c.text, style.strong, false);
        }
        if !edit.compose.is_empty() {
            let start = edit.place(edit.cursor);
            let line = Rect2 {
                position: origin + Vec2::new(start.x, start.y + up + 2.),
                size: Vec2::new((cursor.x - start.x).max(1.), 1.),
            };
            self.canvas.draw_rect(line, c.accent, true, -1., false);
        }
        // Half a second on, half a second off, and always on right after a change.
        if focused && (self.now - edit.since).rem_euclid(1.) < 0.55 {
            let bar =
                Rect2 { position: origin + Vec2::new(self.snap(cursor.x), cursor.y), size: Vec2::new(1.5, up + down) };
            self.canvas.draw_rect(bar, c.focus, true, -1., false);
        }
        Ok(())
    }

    /// Add what the program has drawn, moved to its place.
    fn picture(&mut self, from: &Canvas, rect: Rect2) {
        let to = &mut *self.canvas;
        let origin = rect.position + self.shift;
        let place = Transform2D { origin, ..Transform2D::IDENTITY };
        to.draw_set_transform_matrix(place);
        let (points, colors, strings) = (to.points.len(), to.colors.len(), to.strings.len());
        to.points.extend_from_slice(&from.points);
        to.colors.extend_from_slice(&from.colors);
        to.strings.push_str(&from.strings);
        let moved = |range: &mut Range<usize>, by: usize| *range = range.start + by..range.end + by;
        let window = self.clip;
        for command in &from.commands {
            let mut command = command.clone();
            match &mut command {
                Draw::Polyline { points: p, colors: c, .. } => {
                    moved(p, points);
                    moved(c, colors);
                }
                Draw::Polygon { points: p, colors: c, uvs, .. } => {
                    moved(p, points);
                    moved(uvs, points);
                    moved(c, colors);
                }
                Draw::Text { text, .. } => moved(text, strings),
                Draw::Transform(own) => *own = place * *own,
                Draw::Clip(clip) => {
                    let own = clip.map(|clip| Rect2 { position: clip.position + origin, ..clip });
                    *clip = match (own, window) {
                        (Some(own), Some(window)) => Some(own.intersection(window)),
                        (own, window) => own.or(window),
                    };
                }
                _ => {}
            }
            to.commands.push(command);
        }
        to.clip(window);
        to.draw_set_transform(self.shift, 0., Vec2::ONE);
    }

    fn scroll_bar(&mut self, i: usize) {
        let node = &self.scene.nodes[i];
        self.set_clip(None);
        let (track, bar) = bar_of(node);
        let c = &self.theme.colors;
        self.plate(track, alpha(c.text, 0.06), CLEAR, 0., 2.5);
        self.plate(bar, alpha(c.text, 0.34), CLEAR, 0., 2.5);
        debug_assert!(track.size.x < BAR);
    }

    fn radial(&mut self, node: &Node, count: u32, chosen: Option<u32>, state: State) {
        let c = &self.theme.colors;
        let (center, inner, outer) = ring_of(node);
        let gap = 3. / outer;
        for k in 0..count {
            let on = chosen == Some(k);
            let half = std::f32::consts::PI / count as f32;
            let middle = k as f32 * 2. * half - std::f32::consts::FRAC_PI_2;
            let (from, to) = (middle - half + gap * 0.5, middle + half - gap * 0.5);
            let steps = ((to - from) * 14.).ceil().max(2.) as usize;
            let mut edge = Vec::with_capacity(steps * 2 + 3);
            let reach = outer - 4. + if on { 4. } else { 0. };
            for (radius, back) in [(reach, false), (inner, true)] {
                for s in 0..=steps {
                    let s = if back { steps - s } else { s };
                    let (sin, cos) = real::sincosf(from + (to - from) * s as f32 / steps as f32);
                    edge.push(center + Vec2::new(cos, sin) * f64::from(radius));
                }
            }
            let fill = if on { mix(c.accent, WHITE, 0.08 * state.press) } else { Color { a: 0.93, ..c.surface } };
            self.canvas.draw_colored_polygon(&edge, fill, &[], None);
            edge.push(edge[0]);
            let line = if on { c.accent } else { mix(c.line, c.text, 0.12) };
            self.canvas.draw_polyline(&edge, line, 1.2, true);
        }
        if state.focus > 0. {
            self.canvas.draw_circle(center, inner - 6., alpha(c.focus, state.focus * 0.6), false, 1.5, true);
        }
    }
}

/// Segments of a corner, enough for its size on the screen.
fn detail(radius: f32) -> u8 {
    (radius * 0.55).clamp(2., 12.) as u8
}
