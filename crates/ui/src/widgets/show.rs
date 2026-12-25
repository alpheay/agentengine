//! Widgets that only show something.
use crate::{
    Icon, Key, Pad, Tone,
    build::{flat_surface, plain},
    input::Device,
    node::*,
    ui::{Next, Ui},
};
use agentengine_canvas::{Canvas, Image, WHITE};
use agentengine_core::{Color, Vec2};

/// A part of a [`rich`](Ui::rich) text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    text: String,
    tone: Tone,
    size: Option<f32>,
    strong: bool,
    key: bool,
    sway: Sway,
}
impl Run {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }
    /// Drawn like the cap of a key.
    pub fn key(name: impl ToString) -> Self {
        Self { text: name.to_string(), key: true, ..Self::default() }
    }
    pub fn color(mut self, tone: impl Into<Tone>) -> Self {
        self.tone = tone.into();
        self
    }
    pub fn size(mut self, pixels: impl Into<f64>) -> Self {
        self.size = Some(pixels.into() as f32);
        self
    }
    pub fn strong(mut self) -> Self {
        self.strong = true;
        self
    }
    /// Its letters go up and down, as in a song.
    pub fn waves(mut self) -> Self {
        self.sway = Sway::Waves;
        self
    }
    /// Its letters tremble.
    pub fn shakes(mut self) -> Self {
        self.sway = Sway::Shakes;
        self
    }
}

impl Ui {
    /// How text looks, from what was asked for and what the widget has by itself.
    pub(crate) fn ink(&self, next: &Next, size: f32, heading: bool, strong: bool, tone: Tone) -> Ink {
        let above = &self.scene.nodes[self.parent()];
        let on_picture = above.is(is::HUD) && !covers(&above.look);
        Ink {
            font: if next.heading.unwrap_or(heading) { self.faces.heading } else { self.faces.body },
            size: next.text_size.unwrap_or(size).round().clamp(1., 1000.) as u16,
            tone: if next.tone == Tone::Plain { tone } else { next.tone },
            strong: next.strong.unwrap_or(strong),
            align: next.text_align.unwrap_or_default(),
            edge: on_picture,
        }
    }

    fn line(&mut self, text: &str, size: f32, heading: bool, strong: bool, tone: Tone) {
        let next = std::mem::take(&mut self.next);
        let ink = self.ink(&next, size, heading, strong, tone);
        let range = self.scene.say(text);
        let index = self.begin_with(&next, Role::Label, "", 0, Layout::default(), Look::Line(range.clone(), ink));
        self.scene.nodes[index].label = range;
        self.end(index);
    }
    /// One line of text. Without enough room it ends with an ellipsis, and `problems` tells of it.
    pub fn label(&mut self, text: impl AsRef<str>) {
        self.line(text.as_ref(), self.theme.text.body, false, false, Tone::Plain);
    }
    /// A small line that matters less.
    pub fn caption(&mut self, text: impl AsRef<str>) {
        self.line(text.as_ref(), self.theme.text.caption, false, false, Tone::Muted);
    }
    /// The name of a page, dialog or part.
    pub fn heading(&mut self, text: impl AsRef<str>) {
        self.line(text.as_ref(), self.theme.text.heading, true, true, Tone::Plain);
    }
    /// A heading on a ribbon, if the theme has a picture of one, such as for a victory.
    pub fn banner(&mut self, text: impl AsRef<str>) {
        let pictures = &self.theme.pictures;
        let (plate, density) = (pictures.title, pictures.density);
        if !plate.is_there() || pictures.image.is_empty() {
            return self.heading(text);
        }
        let side = |k: usize| (plate.edge[k] - plate.out[k]).max(0.) / density * 0.62;
        let height = (plate.at[3] - plate.out[1] - plate.out[3]).max(0.) / density;
        let layout = Layout {
            pad: [side(0), 0., side(2), 0.],
            align: Some(Align::Center),
            justify: Justify::Center,
            min: [0., height],
            ..Layout::default()
        };
        let mut next = std::mem::take(&mut self.next);
        let (size, tone) = (next.text_size.take(), std::mem::take(&mut next.tone));
        let surface = Surface { kind: Kind::Title, ..flat_surface(self.theme.colors.accent, 0.) };
        let index = self.begin_with(&next, Role::Group, "", 0, layout, Look::Surface(surface));
        self.next.text_size = size.or(Some(self.theme.text.large + 2.));
        self.next.tone = if tone == Tone::Plain { Tone::Color(self.theme.colors.on_accent) } else { tone };
        self.heading(text);
        self.end(index);
    }
    /// The name of the game.
    pub fn title(&mut self, text: impl AsRef<str>) {
        self.line(text.as_ref(), self.theme.text.title, true, true, Tone::Plain);
    }
    /// Text of any length. It breaks into lines at the width that there is.
    pub fn paragraph(&mut self, text: impl AsRef<str>) {
        let next = std::mem::take(&mut self.next);
        let ink = self.ink(&next, self.theme.text.body, false, false, Tone::Plain);
        let range = self.scene.say(text.as_ref());
        let index = self.begin_with(&next, Role::Label, "", 0, Layout::default(), Look::Paragraph(range.clone(), ink));
        self.scene.nodes[index].label = range;
        self.end(index);
    }
    /// Text with parts of different looks, and keys. It breaks into lines too.
    pub fn rich(&mut self, runs: &[Run]) {
        let next = std::mem::take(&mut self.next);
        let first = self.scene.runs.len() as u32;
        let start = self.scene.text.len() as u32;
        for run in runs {
            let text = self.scene.say(&run.text);
            let mut own = Next { tone: run.tone, text_size: run.size.or(next.text_size), ..Next::default() };
            if own.tone == Tone::Plain {
                own.tone = next.tone;
            }
            let mut ink = self.ink(&own, self.theme.text.body, false, run.strong, Tone::Plain);
            if run.key {
                ink = Ink { size: (ink.size as f32 * 0.86).round() as u16, strong: true, edge: false, ..ink };
            }
            self.scene.runs.push(Piece { text, ink, key: run.key, sway: run.sway });
        }
        let shown = next.letters.unwrap_or(f32::INFINITY);
        let look = Look::Rich(first..self.scene.runs.len() as u32, next.text_align.unwrap_or_default(), shown);
        let label = start..self.scene.text.len() as u32;
        let index = self.begin_with(&next, Role::Label, "", 0, Layout::default(), look);
        self.scene.nodes[index].label = label;
        self.end(index);
    }
    /// What a button does, with the key or the button of the gamepad that the player uses now.
    pub fn prompt(&mut self, key: Key, pad: Pad, does: impl AsRef<str>) {
        let name = if self.device == Device::Gamepad { pad.to_string() } else { key.to_string() };
        let tone = if self.next.tone == Tone::Plain { Tone::Muted } else { self.next.tone };
        self.next.tone = Tone::Plain;
        self.next.text_size = self.next.text_size.or(Some(self.theme.text.caption + 1.));
        self.rich(&[Run::key(name), Run::new(format!("  {}", does.as_ref())).color(tone)]);
    }

    /// One of the built-in icons, 24 pixels unless `width` says otherwise.
    pub fn icon(&mut self, icon: Icon) {
        let next = std::mem::take(&mut self.next);
        let size = next.size[0].or(next.size[1]);
        let side = if let Some(Length::Px(side)) = size { side } else { 24. };
        let layout = Layout { size: [Length::Px(side); 2], ..Layout::default() };
        let index = self.begin_with(&next, Role::Image, "", is::COMPACT, layout, Look::Icon(icon, side, next.tone));
        self.scene.nodes[index].label = self.scene.say(&format!("{icon:?}").to_lowercase());
        self.end(index);
    }
    /// A picture. With only a width or a height it keeps its shape.
    pub fn image(&mut self, image: &Image) {
        let next = std::mem::take(&mut self.next);
        self.scene.images.push(image.clone());
        let tint = next.tone.of(&self.theme, WHITE);
        let look = Look::Image(self.scene.images.len() as u32 - 1, tint);
        let mut layout = Layout::default();
        let size = [image.size[0] as f32, image.size[1] as f32];
        if let (None, Some(Length::Px(height))) = (next.size[0], next.size[1]) {
            layout.size[0] = Length::Px(height * size[0] / size[1].max(1.));
        }
        let index = self.begin_with(&next, Role::Image, "", is::COMPACT, layout, look);
        let file = image.path.rsplit('/').next().unwrap_or_default();
        self.scene.nodes[index].own = size;
        self.scene.nodes[index].label = self.scene.say(file);
        self.end(index);
    }
    /// A place for what the program draws itself, such as a map. Its corner is at the origin of the canvas, and
    /// nothing is drawn outside of it.
    pub fn canvas(&mut self, width: impl Into<f64>, height: impl Into<f64>, draw: impl FnOnce(&mut Canvas, Vec2)) {
        let size = Vec2::new(plain(width), plain(height));
        let mut picture = Canvas::default();
        draw(&mut picture, size);
        self.scene.pictures.push(picture);
        let layout = Layout { size: [Length::Px(size.x), Length::Px(size.y)], ..Layout::default() };
        let look = Look::Canvas(self.scene.pictures.len() as u32 - 1);
        let index = self.begin(Role::Canvas, "", is::COMPACT, layout, look);
        self.end(index);
    }

    /// A bar that is filled from 0 to 1. `label` is its name for agents, the player sees only the bar.
    /// When the value falls, the lost part fades.
    pub fn progress(&mut self, label: impl AsRef<str>, part: impl Into<f64>) {
        let part = part.into();
        let part = if part.is_finite() { part.clamp(0., 1.) } else { 0. };
        let look = Look::Bar { part: part as f32, tone: self.next.tone };
        let index = self.begin(Role::Progress, label.as_ref(), is::NAMED, Layout::default(), look);
        let node = &mut self.scene.nodes[index];
        (node.own, node.own_least) = ([200., 10.], 20.);
        node.holds = Holds::Number { value: part, min: 0., max: 1., step: 0., whole: false };
        self.end(index);
    }
    /// A small rounded mark, such as a number of new things.
    pub fn badge(&mut self, text: impl AsRef<str>) {
        let mut next = std::mem::take(&mut self.next);
        let tone = if next.tone == Tone::Plain { Tone::Accent } else { next.tone };
        next.tone = Tone::Color(self.theme.colors.on_accent);
        let layout = Layout { pad: [7., 1., 7., 1.], ..Layout::default() };
        let fill = tone.of(&self.theme, Color::default());
        let surface = flat_surface(fill, 20.);
        let index = self.begin_with(&next, Role::Label, "", is::COMPACT, layout, Look::Surface(surface));
        let range = self.scene.say(text.as_ref());
        self.scene.nodes[index].label = range.clone();
        let mut ink = self.ink(&next, self.theme.text.caption, false, true, Tone::Plain);
        ink.edge = false;
        self.part(Look::Line(range, ink), Layout::default(), [0.; 2]);
        self.end(index);
    }
}

/// Text on it does not need a dark edge.
pub(crate) fn covers(look: &Look) -> bool {
    match look {
        Look::Surface(surface) => surface.fill.a > 0.5,
        Look::Skin(skin) => !matches!(skin, Skin::Quiet | Skin::Bare | Skin::Entry | Skin::Setting),
        _ => false,
    }
}
