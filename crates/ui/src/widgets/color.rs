//! A drawing that can be touched, and the choice of a colour that is made with it.
use crate::{
    Response, Tone,
    build::plain,
    node::*,
    ui::{Told, Ui},
};
use agentengine_canvas::{Canvas, WHITE};
use agentengine_core::{Color, Rect2, Vec2};
use agentengine_reflect::Value;

impl Ui {
    /// A drawing like [`canvas`](Self::canvas) that can be pressed and dragged on: [`Response::place`] says where. Left and
    /// right on a keyboard or gamepad come as [`Response::steps`].
    pub fn surface(
        &mut self,
        name: impl AsRef<str>,
        width: impl Into<f64>,
        height: impl Into<f64>,
        draw: impl FnOnce(&mut Canvas, Vec2),
    ) -> Response {
        let size = Vec2::new(plain(width), plain(height));
        let mut picture = Canvas::default();
        draw(&mut picture, size);
        self.scene.pictures.push(picture);
        let layout = Layout { size: [Length::Px(size.x), Length::Px(size.y)], ..Layout::default() };
        let look = Look::Canvas(self.scene.pictures.len() as u32 - 1);
        let flags = is::NAMED | is::ACTIVE | is::COMPACT | is::ADJUST | is::SLIDE;
        let index = self.begin(Role::Canvas, name.as_ref(), flags, layout, look);
        self.end(index);
        self.respond(index)
    }

    /// A colour: a field with its picture, that opens a small menu with hue, saturation, brightness and opacity.
    pub fn color_picker(&mut self, label: impl AsRef<str>, color: &mut Color) -> Response {
        let label = label.as_ref();
        let next = std::mem::take(&mut self.next);
        let index = self.begin_setting(&next, Role::Color, label, 0);
        let mut response = self.state_of(index);
        let before = *color;
        while let Some(told) = self.next_told(response.id) {
            response.note(&told);
            match told {
                Told::Click(_) => self.open_popup(response.id, None),
                Told::Set(value) => *color = color_of(&value).unwrap_or(*color),
                _ => {}
            }
        }
        let layout = Layout {
            flow: Flow::Row,
            size: [Length::Auto, Length::Px((self.theme.space.control - 6.).max(8.))],
            pad: [5., 0., 10., 0.],
            gap: [9., 0.],
            align: Some(Align::Center),
            ..Layout::default()
        };
        let field = self.begin_box(label.is_empty(), layout);
        let swatch = self.scene.nodes.len();
        let high = (self.theme.space.control - 16.).max(6.);
        self.swatch(*color, [38., high]);
        let text = self.scene.nodes.len();
        let ink = self.ink(&next, self.theme.text.body, false, false, Tone::Text);
        let grow = Layout { size: [Length::Grow(1.), Length::Auto], ..Layout::default() };
        self.part(Look::Line(0..0, Ink { tone: Tone::Text, edge: false, ..ink }), grow, [0.; 2]);
        self.end(field);
        if self.popup.is_some_and(|popup| popup.owner == response.id) && !self.is_disabled(index) {
            let menu = self.begin_menu(Place::Beside(field as u32), index);
            self.scene.nodes[menu].layout.gap = [8.; 2];
            self.scene.nodes[menu].layout.pad = [10.; 4];
            self.mix(response.id, color);
            self.end(menu);
            // The choice shows in the field at once.
            if let Look::Canvas(picture) = self.scene.nodes[swatch].look {
                self.scene.pictures[picture as usize] = sample(*color, [38., high]);
            }
        }
        let shown = self.scene.say(&color_text(*color));
        if let Look::Line(range, _) = &mut self.scene.nodes[text].look {
            *range = shown;
        }
        self.scene.nodes[index].holds = Holds::Color(*color);
        self.end(index);
        response.changed = *color != before;
        response
    }

    fn swatch(&mut self, color: Color, size: [f32; 2]) {
        self.scene.pictures.push(sample(color, size));
        let layout = Layout { size: size.map(Length::Px), ..Layout::default() };
        self.part(Look::Canvas(self.scene.pictures.len() as u32 - 1), layout, size);
    }

    /// What the menu of a colour has in it.
    fn mix(&mut self, owner: u64, color: &mut Color) {
        const WIDTH: f32 = 236.;
        // Grey has no hue, and black no saturation. Whoever comes from red goes on with red.
        let kept = self.recall(owner).target;
        // Brighter than white is a matter of its own, which stays.
        let bright = color.r.max(color.g).max(color.b).max(1.);
        let [mut hue, mut full, mut light] = hsv([color.r, color.g, color.b].map(|part| part / bright));
        if light < 0.004 {
            full = kept[1];
        }
        if light < 0.004 || full < 0.004 {
            hue = kept[0];
        }
        let before = [hue, full, light, color.a];
        let pure = Color::from_hsv(hue.into(), 1., 1.);
        let square = self.surface("shade", WIDTH, 128., |canvas, size| {
            let corners = [Vec2::ZERO, Vec2::new(size.x, 0.), size, Vec2::new(0., size.y)];
            canvas.draw_polygon(&corners, &[WHITE, pure, pure, WHITE], &[], None);
            let (clear, black) = (Color::new(0., 0., 0., 0.), Color::new(0., 0., 0., 1.));
            canvas.draw_polygon(&corners, &[clear, clear, black, black], &[], None);
            let at = Vec2::new(full * size.x, (1. - light) * size.y);
            knob(canvas, at, Color { a: 1., ..Color::from_hsv(hue.into(), full.into(), light.into()) });
        });
        if let Some(at) = square.place() {
            (full, light) = (at.x.clamp(0., 1.), 1. - at.y.clamp(0., 1.));
        }
        full = (full + square.steps() as f32 * 0.05).clamp(0., 1.);
        let wheel = self.surface("hue", WIDTH, 24., |canvas, size| {
            let part = size.x / 6.;
            for i in 0..6 {
                let x = i as f32 * part;
                let corners =
                    [Vec2::new(x, 0.), Vec2::new(x + part, 0.), Vec2::new(x + part, size.y), Vec2::new(x, size.y)];
                let [a, b] = [i, i + 1].map(|i| Color::from_hsv(f64::from(i) / 6., 1., 1.));
                canvas.draw_polygon(&corners, &[a, b, b, a], &[], None);
            }
            knob(canvas, Vec2::new(hue * size.x, size.y * 0.5), pure);
        });
        if let Some(at) = wheel.place() {
            hue = at.x.clamp(0., 1.);
        }
        hue = (hue + wheel.steps() as f32 / 36.).rem_euclid(1.);
        // For keys and gamepads, which cannot move in a square.
        for (name, value) in [("Saturation", &mut full), ("Brightness", &mut light), ("Opacity", &mut color.a)] {
            // The label has a fixed width, so that the three bars begin and end at the same places.
            self.id(name).width(WIDTH).padding(0).gap(8).align(Align::Center).row(|ui| {
                ui.width(86).label(name);
                ui.height(24).padding(0).track("bar", value, 0.0..=1.0);
                ui.width(46).align(Align::End).label(format!("{:.0}%", *value * 100.));
            });
        }
        if [hue, full, light, color.a] != before {
            let new = Color::from_hsv(hue.into(), full.into(), light.into());
            *color = Color::new(new.r * bright, new.g * bright, new.b * bright, color.a);
        }
        self.recall(owner).target = [hue, full];
        let mut text = color_text(*color);
        let field = self.id("code").width(WIDTH).text_field("", &mut text);
        if field.changed()
            && let Some(new) = color_of(&Value::from(text))
        {
            *color = new;
        }
    }
}

fn knob(canvas: &mut Canvas, at: Vec2, color: Color) {
    canvas.draw_circle(at, 7., Color::new(0., 0., 0., 0.55), true, -1., true);
    canvas.draw_circle(at, 6., WHITE, true, -1., true);
    canvas.draw_circle(at, 4., color, true, -1., true);
}

/// A colour on a chequered ground, so that its opacity can be seen.
fn sample(color: Color, [width, height]: [f32; 2]) -> Canvas {
    let mut canvas = Canvas::default();
    let whole = Rect2 { position: Vec2::ZERO, size: Vec2::new(width, height) };
    canvas.draw_rect(whole, Color::new(0.75, 0.75, 0.75, 1.), true, -1., false);
    if color.a < 1. {
        let side = height * 0.5;
        for i in 0..(width / side).ceil() as i32 {
            let at = Vec2::new(i as f32 * side, if i % 2 == 0 { 0. } else { side });
            let size = Vec2::new(side.min(width - at.x), side);
            canvas.draw_rect(Rect2 { position: at, size }, Color::new(0.4, 0.4, 0.4, 1.), true, -1., false);
        }
    }
    let half = Rect2 { size: Vec2::new(width * 0.5, height), ..whole };
    canvas.draw_rect(whole, color, true, -1., false);
    // One half without its opacity shows the colour itself.
    canvas.draw_rect(half, Color { a: 1., ..color }, true, -1., false);
    canvas.draw_rect(whole, Color::new(0., 0., 0., 0.35), false, 1., false);
    canvas
}

fn hsv([r, g, b]: [f32; 3]) -> [f32; 3] {
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let wide = high - low;
    let hue = match () {
        () if wide <= 0. => 0.,
        () if high == r => ((g - b) / wide).rem_euclid(6.),
        () if high == g => (b - r) / wide + 2.,
        () => (r - g) / wide + 4.,
    };
    [hue / 6., if high > 0. { wide / high } else { 0. }, high]
}

/// `#ff8800`, or four numbers if a part is brighter than white.
pub(crate) fn color_text(color: Color) -> String {
    let parts = [color.r, color.g, color.b, color.a];
    if parts.iter().any(|part| *part > 1.) {
        let parts = parts.map(|part| format!("{:.2}", part).trim_end_matches('0').trim_end_matches('.').to_owned());
        return parts.join(", ");
    }
    let [r, g, b, a] = parts.map(|part| (part.clamp(0., 1.) * 255.).round() as u8);
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

/// From a code, a name, numbers with commas, or a list. `None` while somebody is still writing it.
pub(crate) fn color_of(value: &Value) -> Option<Color> {
    let numbers: Vec<f32> = match value {
        Value::String(text) if text.contains(',') => {
            let parts = text.trim_matches(['[', ']', ' ']).split(',');
            parts.map(|part| part.trim().parse().ok()).collect::<Option<_>>()?
        }
        Value::String(text) => {
            let known = Color::html_is_valid(text).then(|| Color::html(text));
            return known.or_else(|| Color::named(text));
        }
        Value::Array(list) => list.iter().map(|part| part.as_f64().map(|n| n as f32)).collect::<Option<_>>()?,
        _ => return None,
    };
    match numbers[..] {
        [r, g, b] => Some(Color::new(r, g, b, 1.)),
        [r, g, b, a] => Some(Color::new(r, g, b, a)),
        _ => None,
    }
}
