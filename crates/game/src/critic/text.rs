//! What is written in a picture, and whether somebody can read it.
//!
//! Where a text is, how large, and what was drawn over it says the list of what is drawn. Whether it stands out from
//! what is behind it says only the picture: it is drawn once more without texts, and what differs is the letters.
use super::sources::Sources;
use super::{Flaw, Flaws, Topic};
use crate::game::Game;
use crate::host::Host;
use crate::picture::{Composed, Pixels, Shot};
use agentengine_canvas::{Align, Canvas, Draw, Fonts, TextMode};
use agentengine_core::{Color, Rect2, Result, Transform2D, Vec2};
use agentengine_sprite::Text2;
use agentengine_ui::{ProblemKind, Role, State};
use std::collections::{BTreeMap, BTreeSet};

/// Left, top, right, bottom.
pub type Edges = [f32; 4];

/// Parts of the height of the picture. 9 and 11.5 of 720 lines, or 13.5 and 17 of 1080.
const TINY: f32 = 0.0125;
const SMALL: f32 = 0.016;
/// Below this, measured as for pages of the web, letters are guessed and not read.
const FAINT: f64 = 2.;
/// Below this it takes an effort, unless they are large.
const WEAK: f64 = 3.;
/// Other windows: a small one, an old screen, and a very wide one.
const WINDOWS: [([u32; 2], &str); 3] =
    [([960, 540], "a small window"), ([1024, 768], "a 4:3 window"), ([2560, 1080], "a very wide window")];

/// One line of a text in the picture.
#[derive(Clone, Debug)]
pub struct Written {
    pub text: String,
    /// The letters, without the room above and below them.
    pub rect: Edges,
    /// The room in which it can be seen, if something cuts it off.
    pub clip: Option<Edges>,
    /// Of the font, in pixels of the picture.
    pub size: f32,
    /// As it is in the picture. Its alpha says how far it has faded.
    pub color: Color,
    /// The box that it stands in, and how high that is.
    pub home: Option<Edges>,
    /// Its place in the list of what is drawn.
    index: usize,
    /// The interface has checks of its own for where its texts are.
    pub interface: bool,
    /// Something was drawn over most of it.
    pub covered: bool,
    /// A page of the interface lies over it like a pane of glass. Nobody has to read it now.
    pub behind: bool,
    /// The earlier text into which it is written, by its place in this list.
    over: Option<usize>,
    /// It is longer than the width that it was given.
    pub cut: bool,
}

struct Box {
    rect: Edges,
    index: usize,
    solid: bool,
}

/// A shape of one or more colors, as a page that closes over the picture is made of.
struct Shape {
    points: Vec<Vec2>,
    rect: Edges,
    index: usize,
    /// Where it is thinnest.
    alpha: f32,
}

impl Shape {
    fn holds(&self, at: Vec2) -> bool {
        let sides = self.points.iter().zip(self.points.iter().cycle().skip(1));
        let crossed = sides
            .filter(|(a, b)| (a.y > at.y) != (b.y > at.y) && at.x < (b.x - a.x) * (at.y - a.y) / (b.y - a.y) + a.x);
        crossed.count() % 2 == 1
    }
    /// Whether these cover most of a line of text together.
    fn cover(all: &[Self], rect: Edges, index: usize) -> bool {
        const PARTS: i32 = 9;
        let solid = |one: &&Self| one.index > index && one.alpha > 0.85 && area(common(one.rect, rect)) > 0.;
        let solid: Vec<&Self> = all.iter().filter(solid).collect();
        let at = |i: i32| {
            let part = (i as f32 + 0.5) / PARTS as f32;
            Vec2::new(rect[0] + (rect[2] - rect[0]) * part, (rect[1] + rect[3]) * 0.5)
        };
        !solid.is_empty() && (0..PARTS).filter(|i| solid.iter().any(|one| one.holds(at(*i)))).count() >= 6
    }
}

fn edges(rect: Rect2) -> Edges {
    let (a, b) = (rect.position, rect.end());
    [a.x, a.y, b.x, b.y]
}
pub fn area(rect: Edges) -> f32 {
    (rect[2] - rect[0]).max(0.) * (rect[3] - rect[1]).max(0.)
}
pub fn common(a: Edges, b: Edges) -> Edges {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}
/// Left, top, width and height, as everything else tells it.
pub fn whole(rect: Edges) -> [i32; 4] {
    let [l, t, r, b] = rect.map(|side| side.round() as i32);
    [l, t, r - l, b - t]
}

/// Everything that is written on a canvas, from the first drawn to the last. `interface` is where that of the interface
/// begins in the list, and `all` has the texts of the world, over which the canvas lies.
pub fn written(
    size: [u32; 2],
    canvas: &Canvas,
    own: usize,
    place: Transform2D,
    interface: usize,
    fonts: &mut Fonts,
    mut all: Vec<Written>,
) -> Vec<Written> {
    let (mut boxes, mut shapes): (Vec<Box>, Vec<Shape>) = (Vec::new(), Vec::new());
    let picture = size[0] as f32 * size[1] as f32;
    let (mut now, mut clip) = (place, None);
    let mut fades = vec![1.];
    let on = |place: Transform2D, rect: Rect2| -> Edges {
        let (a, b) = (place * rect.position, place * rect.end());
        [a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)]
    };
    for (i, one) in canvas.resolved().enumerate().take(own) {
        // What the world shows is before all of it.
        let index = i + 1;
        let fade: f32 = fades.last().copied().unwrap_or(1.);
        let mut filled = |rect: Rect2, alpha: f32| {
            let mut rect = on(now, rect);
            if let Some(clip) = clip {
                rect = common(rect, clip);
            }
            if alpha * fade > 0.3 && area(rect) > 0. {
                boxes.push(Box { rect, index, solid: alpha * fade > 0.85 });
            }
        };
        match one.draw {
            Draw::Transform(own) => now = place * own,
            Draw::Clip(rect) => clip = rect.map(|rect| on(place, rect)),
            Draw::Group { modulate, .. } => fades.push(fade * modulate.a),
            Draw::EndGroup => drop((fades.len() > 1).then(|| fades.pop())),
            Draw::Rect { rect, color, filled: true, .. } => filled(rect, color.a),
            Draw::Style { style, rect } => filled(rect, style.fill.a),
            Draw::Image { rect, tint, .. } => filled(rect, tint.a),
            Draw::Polygon { image: None, .. } if one.points.len() > 2 && !one.colors.is_empty() => {
                let points: Vec<Vec2> = one.points.iter().map(|point| now * *point).collect();
                let from = |a: Vec2, b: &Vec2| Vec2::new(a.x.min(b.x), a.y.min(b.y));
                let to = |a: Vec2, b: &Vec2| Vec2::new(a.x.max(b.x), a.y.max(b.y));
                let (a, b) = (points.iter().fold(points[0], from), points.iter().fold(points[0], to));
                let rect = clip.map_or([a.x, a.y, b.x, b.y], |clip| common([a.x, a.y, b.x, b.y], clip));
                let alpha = one.colors.iter().map(|color| color.a).fold(1., f32::min) * fade;
                shapes.push(Shape { points, rect, index, alpha });
            }
            Draw::Text { font, position, align, width, size, color, outline, mode, options, .. } => {
                // The line around letters comes as a text of its own.
                if outline > 0 || color.a * fade < 0.02 {
                    continue;
                }
                let scale = now.y.length() as f32;
                let single;
                let parts: Vec<(&str, Vec2)> = match mode {
                    TextMode::Character(sign) => {
                        single = sign.to_string();
                        vec![(&single, position)]
                    }
                    TextMode::Line => vec![(one.text, position)],
                    TextMode::Paragraph { .. } => {
                        let lines = fonts.line_breaks(font, one.text, width, size, options.breaks);
                        let parts: Vec<std::ops::Range<usize>> = lines
                            .map(|lines| lines.iter().map(|line| line.bytes.clone()).collect())
                            .unwrap_or_default();
                        let high = fonts.get_height(font, size).unwrap_or_else(|_| f32::from(size) * 1.2);
                        let text = |part| one.text.get(part).unwrap_or_default();
                        let down = |i: usize| position + Vec2::new(0., high * i as f32);
                        parts.into_iter().enumerate().map(|(i, part)| (text(part), down(i))).collect()
                    }
                };
                for (text, from) in parts {
                    let text = text.trim();
                    if text.is_empty() || !text.chars().any(char::is_alphanumeric) {
                        continue;
                    }
                    let long = fonts.get_string_size(font, text, Align::Left, -1., size).map_or(0., |size| size.x);
                    let shift = match align {
                        Align::Center if width > 0. => (width - long) * 0.5,
                        Align::Right if width > 0. => width - long,
                        _ => 0.,
                    };
                    let high = f32::from(size);
                    let letters = Rect2 {
                        position: from + Vec2::new(shift.max(0.), -0.72 * high),
                        size: Vec2::new(long, 0.78 * high),
                    };
                    let faded = color.with_alpha(f64::from(color.a * fade));
                    all.push(Written {
                        text: text.to_owned(),
                        rect: on(now, letters),
                        clip,
                        size: high * scale,
                        color: faded,
                        home: None,
                        index,
                        interface: i >= interface,
                        covered: false,
                        behind: false,
                        over: None,
                        cut: mode == TextMode::Line && width > 0. && long > width * 1.03,
                    });
                }
            }
            _ => {}
        }
    }
    for i in 0..all.len() {
        let one = &all[i];
        let seen = one.clip.map_or(one.rect, |clip| common(one.rect, clip));
        let middle = [(seen[0] + seen[2]) * 0.5, (seen[1] + seen[3]) * 0.5];
        let whole = area(seen).max(1.);
        let later = |other: &&Box| other.index > one.index && area(common(other.rect, seen)) > 0.6 * whole;
        // Letters and their shadow say the same nearly at the same place, and only the upper ones are read.
        let near = one.size * 0.25;
        let again = |other: &Written| {
            other.index > one.index
                && other.text == one.text
                && (other.rect[0] - one.rect[0]).abs() < near
                && (other.rect[1] - one.rect[1]).abs() < near
        };
        let covered = one.covered
            || boxes.iter().filter(later).any(|one| one.solid)
            || all[i + 1..].iter().any(again)
            || Shape::cover(&shapes, seen, one.index);
        // A page, or a veil over nearly all of the picture, with which one page dims another.
        let veil = |other: &Box| area(other.rect) > 0.7 * picture;
        // So does one that is only half closed.
        let dims = |other: &Shape| {
            other.index > one.index && other.points.len() == 4 && other.alpha > 0.3 && area(other.rect) > 0.7 * picture
        };
        let behind = boxes.iter().filter(later).any(|other| !one.interface && other.index > interface || veil(other))
            || shapes.iter().any(dims);
        let high = seen[3] - seen[1];
        let holds = |other: &&Box| {
            let rect = other.rect;
            // Its middle or its beginning.
            let part = area(common(rect, seen)) / whole;
            other.index < one.index
                && (rect[0] <= middle[0] && rect[2] >= middle[0] || rect[0] <= seen[0] && part > 0.3)
                && rect[1] <= middle[1]
                && rect[3] >= middle[1]
                && rect[3] - rect[1] > high * 1.15
                && rect[2] - rect[0] > (seen[2] - seen[0]) * 0.3
        };
        let around: Vec<Edges> = boxes.iter().filter(holds).map(|one| one.rect).collect();
        let fits = |home: &Edges| home[0] <= seen[0] + 1. && home[2] >= seen[2] - 1.;
        let home = around
            .iter()
            .copied()
            .find(fits)
            .or_else(|| around.iter().copied().min_by(|a, b| area(*a).total_cmp(&area(*b))));
        (all[i].covered, all[i].behind, all[i].home) = (covered, behind, home);
    }
    for i in 1..all.len() {
        all[i].over = overlapping(i, &all, &boxes);
    }
    all
}

fn linear(value: f64) -> f64 {
    let value = value / 255.;
    if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}
/// How bright a color of the picture is, as for the contrast of pages of the web.
fn bright(color: [f64; 3]) -> f64 {
    0.2126 * linear(color[0]) + 0.7152 * linear(color[1]) + 0.0722 * linear(color[2])
}
fn contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (a, b) = (bright(a), bright(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// How well letters stand out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reads {
    /// In the middle of all parts of the text: 1 is the same color, 21 is black on white.
    pub contrast: f64,
    /// For which part of the text it is below [`FAINT`].
    pub faint: f64,
}

/// Compare letters with what is around them. `None` if nothing of the text can be found in the picture.
pub fn reads(with: &Pixels, without: &Pixels, one: &Written) -> Option<Reads> {
    let seen = one.clip.map_or(one.rect, |clip| common(one.rect, clip));
    let (w, h) = (with.width as i32, with.height as i32);
    let edge = (one.size * 0.12).clamp(2., 5.) as i32;
    let [l, t, r, b] = [seen[0].floor() as i32, seen[1].floor() as i32, seen[2].ceil() as i32, seen[3].ceil() as i32];
    let (l, t, r, b) = ((l - edge).max(0), (t - edge).max(0), (r + edge).min(w), (b + edge).min(h));
    if r - l < 3 || b - t < 3 {
        return None;
    }
    let get = |from: &Pixels, x: i32, y: i32| {
        let at = ((y * w + x) * 4) as usize;
        [f64::from(from.rgba[at]), f64::from(from.rgba[at + 1]), f64::from(from.rgba[at + 2])]
    };
    let away = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).fold(0., f64::max);
    let own = [one.color.r, one.color.g, one.color.b].map(|v| f64::from(v) * 255.);
    let wide = (one.size * 2.).max(12.) as i32;
    let mut parts: Vec<f64> = Vec::new();
    let mut blank = 0;
    let mut left = l;
    while left < r {
        // A small rest belongs to the part before it: the edge of one letter alone says nothing.
        let right = if r - left < wide * 3 / 2 { r } else { left + wide };
        // The letters are what has changed, and of that what comes nearest to their color.
        let mut ink: Vec<(i32, i32, f64)> = Vec::new();
        for y in t..b {
            for x in left..right {
                let (now, before) = (get(with, x, y), get(without, x, y));
                let far = away(now, before);
                if far > 3. {
                    let rest = away(now, own) / away(before, own).max(1.);
                    ink.push((x, y, rest));
                }
            }
        }
        if ink.len() >= 6 {
            ink.sort_by(|a, b| a.2.total_cmp(&b.2));
            let most = ink.partition_point(|one| one.2 <= 0.35).max(ink.len() / 6).max(3);
            let letters: BTreeSet<(i32, i32)> = ink[..most].iter().map(|one| (one.0, one.1)).collect();
            let half: BTreeSet<(i32, i32)> = ink.iter().filter(|one| one.2 < 0.7).map(|one| (one.0, one.1)).collect();
            let mut color = [0.; 3];
            for (x, y) in &letters {
                let one = get(with, *x, *y);
                (0..3).for_each(|i| color[i] += one[i] / letters.len() as f64);
            }
            let (mut ground, mut count) = ([0.; 3], 0.);
            let mut looked = BTreeSet::new();
            for (x, y) in &letters {
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (1, -1), (-1, 1)] {
                    for step in 1..=edge {
                        let at = (x + dx * step, y + dy * step);
                        let inside = at.0 >= 0 && at.1 >= 0 && at.0 < w && at.1 < h;
                        if !inside || letters.contains(&at) || half.contains(&at) {
                            continue;
                        }
                        if looked.insert(at) {
                            let one = get(with, at.0, at.1);
                            (0..3).for_each(|i| ground[i] += one[i]);
                            count += 1.;
                        }
                        break;
                    }
                }
            }
            if count > 0. {
                parts.push(contrast(color, ground.map(|v| v / count)));
            }
        } else {
            blank += 1;
        }
        left = right;
    }
    if parts.is_empty() {
        return None;
    }
    // A gap between words is blank as well, but not half of the text.
    if blank > parts.len() {
        parts.extend(std::iter::repeat_n(1., blank - parts.len()));
    }
    parts.sort_by(f64::total_cmp);
    let faint = parts.iter().filter(|part| **part < FAINT).count() as f64 / parts.len() as f64;
    Some(Reads { contrast: parts[parts.len() / 2], faint })
}

/// A text without its numbers, so that a clock is one text.
fn shape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let c = if c.is_ascii_digit() { '0' } else { c };
        if !(c == '0' && out.ends_with('0')) {
            out.push(c);
        }
    }
    out
}
fn short(text: &str) -> String {
    let line = text.replace('\n', " ");
    if line.chars().count() > 32 { format!("{}...", line.chars().take(30).collect::<String>()) } else { line }
}

/// What is known of a text from the pictures before.
struct Known {
    rect: Edges,
    /// In so many pictures one after the other it was at this place.
    stays: u32,
    judged: bool,
    /// It could hardly be read once. The picture may have been about to fade, so it is looked at again.
    doubt: bool,
}

/// Looks at the texts of one picture after the other.
#[derive(Default)]
pub struct Texts {
    known: BTreeMap<String, Known>,
    /// Which pages have been looked at in other windows.
    pages: BTreeSet<String>,
    /// Where the widgets were in the last picture.
    places: BTreeMap<String, Edges>,
    pub seen: BTreeSet<String>,
    /// Texts that are too small, and how large each was at most. One that is shown larger when somebody looks at it can
    /// be read.
    small: Vec<(String, Flaw)>,
    largest: BTreeMap<String, f32>,
}

impl Texts {
    /// At the end, what is small wherever it was seen.
    pub(super) fn finish(&mut self, flaws: &mut Flaws) {
        for (text, flaw) in std::mem::take(&mut self.small) {
            if self.largest.get(&text).is_none_or(|part| *part < SMALL) {
                flaws.add(flaw);
            }
        }
    }
}

/// What a widget is called in a finding, if the text is one of it.
struct Owner {
    path: String,
    rect: Edges,
    dead: bool,
}

impl<G: Game> Host<G> {
    /// All texts of a picture, of the canvas and of the flat world.
    pub(super) fn written(&mut self, picture: &Composed) -> Result<Vec<Written>> {
        let menu = self.menu.canvas.commands.len();
        let interface = if menu == 0 { usize::MAX } else { picture.own.saturating_sub(menu + 4) };
        let world = self.written_in_world(picture);
        let fonts = self.composer.fonts()?;
        Ok(written(picture.size, &picture.canvas, picture.own, picture.place, interface, fonts, world))
    }
    fn written_in_world(&self, picture: &Composed) -> Vec<Written> {
        use agentengine_sprite::Sight;
        let mut all = Vec::new();
        let art = self.composer.library.art();
        let Some(look) = picture.look else { return all };
        let Some(world) = self.session.world().filter(|world| world.first::<Text2>().is_some()) else { return all };
        let Some(shot) = picture.plane(self.session.live(), &art) else { return all };
        for seen in agentengine_sprite::inspect(&shot) {
            let Some(text) = world.get::<Text2>(seen.entity) else { continue };
            if matches!(seen.sight, Sight::Outside | Sight::Invisible) || !seen.shows.starts_with("text") {
                continue;
            }
            let (at, end) = (seen.rect.position, seen.rect.end());
            all.push(Written {
                text: text.text.clone(),
                rect: [at.x, at.y, end.x, end.y],
                clip: None,
                size: text.size * look.scale,
                color: text.color,
                home: None,
                index: 0,
                interface: false,
                covered: seen.sight == Sight::Hidden || seen.free < 0.5,
                behind: false,
                over: None,
                cut: false,
            });
        }
        all
    }

    /// The same picture without a word in it.
    fn wordless(&mut self, shot: &Shot) -> Result<Pixels> {
        let mut before: Vec<(agentengine_world::Entity, Color, Color)> = Vec::new();
        if let Some(world) = self.session.state.game.world_mut() {
            world.each::<&mut Text2>(|entity, text| {
                before.push((entity, text.color, text.outline));
                (text.color.a, text.outline.a) = (0., 0.);
            });
        }
        let picture = self.compose(shot);
        let pixels = picture.and_then(|mut picture| {
            let own = picture.own;
            for command in &mut picture.canvas.commands[..own] {
                if let Draw::Text { color, .. } = command {
                    color.a = 0.;
                }
            }
            self.develop(picture)
        });
        if let Some(world) = self.session.state.game.world_mut() {
            for (entity, color, outline) in before {
                if let Some(text) = world.get_mut::<Text2>(entity) {
                    (text.color, text.outline) = (color, outline);
                }
            }
        }
        pixels
    }

    /// Judge the texts of a picture. `still` says that no other picture of this moment comes, as for a page that was
    /// opened only to look at it.
    pub(super) fn judge_texts(
        &mut self,
        texts: &mut Texts,
        shot: &Shot,
        with: &Pixels,
        all: &[Written],
        sources: &Sources,
        still: bool,
        flaws: &mut Flaws,
    ) -> Result<()> {
        let tick = self.session.tick.0;
        let [width, height] = shot.size.map(|side| side as f32);
        let owners = self.owners();
        let owner = |one: &Written| {
            let middle = [(one.rect[0] + one.rect[2]) * 0.5, (one.rect[1] + one.rect[3]) * 0.5];
            let holds = |own: &&Owner| {
                own.rect[0] <= middle[0]
                    && own.rect[2] >= middle[0]
                    && own.rect[1] <= middle[1]
                    && own.rect[3] >= middle[1]
            };
            owners.iter().filter(holds).min_by(|a, b| area(a.rect).total_cmp(&area(b.rect)))
        };
        let (mut wanted, mut doubts): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
        let mut now = BTreeSet::new();
        for (i, one) in all.iter().enumerate() {
            let name = shape(&one.text);
            if one.covered || one.behind {
                continue;
            }
            let largest = texts.largest.entry(one.text.clone()).or_default();
            *largest = largest.max(one.size / height);
            if !now.insert(name.clone()) {
                continue;
            }
            texts.seen.insert(one.text.clone());
            let known =
                texts.known.entry(name).or_insert(Known { rect: one.rect, stays: 0, judged: false, doubt: false });
            let moved = (0..2).any(|side| (known.rect[side] - one.rect[side]).abs() > 2.5)
                && (known.rect[2] - one.rect[2]).abs() > 2.5;
            known.stays = if moved { 1 } else { known.stays + 1 };
            known.rect = one.rect;
            if (known.stays >= 2 || still) && !known.judged && one.color.a > 0.6 {
                known.judged = true;
                wanted.push(i);
            } else if known.doubt && one.color.a > 0.6 {
                doubts.push(i);
            }
        }
        texts.known.retain(|name, known| now.contains(name) || known.judged);
        if wanted.is_empty() && doubts.is_empty() {
            return Ok(());
        }
        let without = self.wordless(shot)?;
        let all_wanted = wanted.iter().map(|i| (*i, false)).chain(doubts.iter().map(|i| (*i, true)));
        for (i, again) in all_wanted {
            let one = &all[i];
            let owner = owner(one).filter(|_| one.interface);
            let who = owner.map_or_else(String::new, |own| own.path.clone());
            let label = short(&one.text);
            let place = sources.shown(&one.text);
            let new = |fault: &'static str, weight: f64, sure: f64| {
                let mut flaw = Flaw::new(Topic::Text, fault, weight, sure)
                    .of(if who.is_empty() { label.clone() } else { who.clone() })
                    .at(tick, Some(whole(one.rect)));
                flaw.place.clone_from(&place);
                flaw
            };
            let part = one.size / height;
            if part < SMALL && !again {
                let tiny = part < TINY;
                let what = format!(
                    "\"{label}\" is too small: its font has {:.0} pixels of {height:.0}, which is {:.1} mm on a laptop",
                    one.size,
                    // A screen of 14 inches is 190 mm high, and a capital letter is 0.72 of its font.
                    part * 190. * 0.72
                );
                let least = (SMALL * 1.12 * height).ceil();
                let fix =
                    format!("make it {least:.0} pixels at least in a picture of this size, better {:.0}", least * 1.25);
                let flaw = new("too small", if tiny { 0.6 } else { 0.3 }, 0.9).what(what).fix(fix);
                if !still {
                    texts.small.push((one.text.clone(), flaw));
                } else if texts.largest.get(&one.text).is_none_or(|part| *part < SMALL) {
                    flaws.add(flaw);
                }
            }
            let name = shape(&one.text);
            let mut doubt = false;
            let wrong = misplaced(one, [width, height]);
            // Whatever is so small, stands on something else or on another text is faint because of that.
            let mixed =
                !wrong.is_empty() || part < TINY || one.over.is_some() || all.iter().any(|other| other.over == Some(i));
            if !mixed && owner.is_none_or(|own| !own.dead) {
                let mut add = |flaw: Flaw| if again || still { flaws.add(flaw) } else { doubt = true };
                match reads(with, &without, one) {
                    None => {
                        let inside = common(one.rect, [0., 0., width, height]);
                        if area(inside) > 0.5 * area(one.rect)
                            && one.clip.is_none_or(|clip| area(common(clip, inside)) > 0.)
                        {
                            let what = format!("\"{label}\" is drawn, but nothing of it can be seen");
                            let fix = "give it another color than what is behind it, or draw it later than that";
                            add(new("unseen", 0.8, 0.8).what(what).fix(fix));
                        }
                    }
                    Some(read) => {
                        let faint = read.faint >= 0.3 || read.contrast < FAINT;
                        let large = part > 0.04;
                        if faint || read.contrast < if large { FAINT * 1.15 } else { WEAK } {
                            let what = if faint && read.contrast >= FAINT {
                                format!("{:.0} % of \"{label}\" cannot be read on what is behind it", read.faint * 100.)
                            } else {
                                format!("\"{label}\" hardly stands out: its contrast is {:.1} to 1", read.contrast)
                            };
                            let fix = "4.5 to 1 is good: a darker or lighter color, a dark panel behind it, or a line around the letters";
                            let weight = if faint { 0.7 } else { 0.35 };
                            add(new("faint", weight, 0.85).what(what).fix(fix));
                        }
                    }
                }
            }
            texts.known.get_mut(&name).into_iter().for_each(|known| known.doubt = doubt);
            if again {
                continue;
            }
            for flaw in wrong {
                flaws.add(new(flaw.0, flaw.1, flaw.2).what(format!("\"{label}\" {}", flaw.3)).fix(flaw.4));
            }
            if let Some(other) = one.over {
                let what = format!("\"{label}\" and \"{}\" are written over each other", short(&all[other].text));
                let fix = "move one of them, or show only one at a time";
                flaws.add(new("overlap", 0.65, 0.85).what(what).fix(fix));
            }
        }
        Ok(())
    }

    /// The widgets of the last frame of the interface, in pixels of the picture.
    fn owners(&mut self) -> Vec<Owner> {
        let scale = self.menu.scale;
        let Ok(ui) = self.menu.ui() else { return Vec::new() };
        let edges = |rect: Rect2| edges(rect).map(|side| side * scale);
        let own = |one: agentengine_ui::Widget| {
            let dead = one.is(State::Disabled) || one.is(State::Hidden) || one.is(State::Covered);
            Owner { rect: edges(one.rect), dead, path: one.path }
        };
        ui.tree().0.into_iter().map(own).collect()
    }

    /// What the interface knows itself to be wrong with a page, then the same page in other windows and with longer
    /// words. It costs no picture. A page that still moves in is not judged before it stands: `still` says that it does.
    pub(super) fn judge_page(
        &mut self,
        texts: &mut Texts,
        own: &[Written],
        sources: &Sources,
        still: bool,
        flaws: &mut Flaws,
    ) -> Result<()> {
        let size = self.size;
        let tick = self.session.tick.0;
        let tree = self.menu.ui().map(|ui| ui.tree()).unwrap_or_default();
        // Rows of a list and numbers do not make another page.
        let mut page: Vec<String> = tree.0.iter().map(|one| super::kind(&one.path).to_owned()).collect();
        page.extend(own.iter().filter(|one| !one.interface && !one.behind).map(|one| shape(&one.text)));
        page.sort();
        page.dedup();
        let places: BTreeMap<String, Edges> = tree.0.iter().map(|one| (one.path.clone(), edges(one.rect))).collect();
        let before = std::mem::replace(&mut texts.places, places);
        if page.is_empty() || texts.pages.contains(&page.join("|")) || texts.pages.len() > 24 {
            return Ok(());
        }
        let stands = |path: &str| still || path == "the window" || before.get(path) == texts.places.get(path);
        // Most of it, for a name above a figure goes with it.
        let steady = texts.places.keys().filter(|path| stands(path)).count();
        if steady * 3 < texts.places.len() * 2 {
            return Ok(());
        }
        texts.pages.insert(page.join("|"));
        let mut known: BTreeSet<(String, String)> = BTreeSet::new();
        self.told_by_interface(None, None, tick, sources, &mut known, &stands, flaws);
        // What is wrong in the usual window is told already.
        let edges = size.map(|side| side as f32);
        let is_wrong = |one: &Written| one.over.is_some() || !misplaced(one, edges).is_empty();
        let mut told: BTreeSet<String> = own.iter().filter(|one| is_wrong(one)).map(|one| shape(&one.text)).collect();
        let wanted: BTreeSet<String> = own
            .iter()
            .filter(|one| !one.covered && !one.behind && one.color.a > 0.6)
            .map(|one| shape(&one.text))
            .filter(|name| still || texts.known.get(name).is_some_and(|known| known.stays >= 2))
            .collect();
        for (window, name) in WINDOWS {
            self.size = window;
            let seen = self.compose(&Shot::new(window)).and_then(|picture| self.written(&picture));
            self.size = size;
            self.told_by_interface(Some(name), Some(window), tick, sources, &mut known, &stands, flaws);
            let all = seen?;
            for one in all.iter().filter(|one| !one.covered && !one.behind && one.color.a > 0.6) {
                let own = shape(&one.text);
                if told.contains(&own) || !wanted.contains(&own) {
                    continue;
                }
                let label = short(&one.text);
                let mut wrong = misplaced(one, window.map(|side| side as f32));
                if wrong.is_empty()
                    && let Some(other) = one.over.filter(|other| wanted.contains(&shape(&all[*other].text)))
                {
                    let what = format!("and \"{}\" are written over each other", short(&all[other].text));
                    wrong.push(("overlap", 0.6, 0.8, what, "place them by the edges of the window, not by numbers"));
                }
                for (fault, weight, sure, what, fix) in wrong {
                    told.insert(own.clone());
                    let mut flaw = Flaw::new(Topic::Text, fault, weight * 0.75, sure)
                        .of(label.clone())
                        .at(tick, Some(whole(one.rect)))
                        .what(format!("in {name} \"{label}\" {what}"))
                        .fix(fix);
                    flaw.window = Some(window);
                    flaw.place = sources.shown(&one.text);
                    flaws.add(flaw);
                }
            }
        }
        self.menu.longer = true;
        let longer = self.describe_ui(size, true);
        self.told_by_interface(Some("a language with longer words"), None, tick, sources, &mut known, &stands, flaws);
        self.menu.longer = false;
        longer.and_then(|_| self.describe_ui(size, true)).map(drop)
    }

    /// `known` has what was told for the usual window, so that it is not told once more for each other one, which has a
    /// `name`.
    #[allow(clippy::too_many_arguments)]
    fn told_by_interface(
        &mut self,
        name: Option<&str>,
        window: Option<[u32; 2]>,
        tick: u64,
        sources: &Sources,
        known: &mut BTreeSet<(String, String)>,
        stands: &dyn Fn(&str) -> bool,
        flaws: &mut Flaws,
    ) {
        let scale = f64::from(self.menu.scale);
        let Ok(ui) = self.menu.ui() else { return };
        // The parts of one panel have one cause.
        let mut groups: BTreeMap<(&str, String), Flaw> = BTreeMap::new();
        let mut hidden: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for problem in ui.problems() {
            let (fault, weight, sure) = match problem.kind {
                ProblemKind::Cut => ("cut off", 0.55, 0.95),
                ProblemKind::Overflow => ("sticks out", 0.45, 0.85),
                ProblemKind::OffScreen => ("outside", 0.6, 0.9),
                // Letters over letters are found in what is drawn. Here it is about what can be clicked.
                ProblemKind::Overlap => ("hides", if name.is_none() { 0.5 } else { 0.42 }, 0.8),
                _ => continue,
            };
            if !stands(&problem.path) {
                continue;
            }
            let path = problem.path.replace('—', "");
            let (mut who, mut cause) = (path.clone(), problem.cause.replace('—', ""));
            if fault == "hides" {
                let below = problem.cause.split('`').nth(1).and_then(|below| ui.get(below).ok());
                // Its panel is what lies there, and not each line in it.
                let whole = path.split('/').next().and_then(|whole| ui.get(whole).ok());
                let whole = whole.filter(|one| one.rect.has_area()).or_else(|| ui.get(&problem.path).ok());
                let (Some(below), Some(whole)) = (below, whole) else { continue };
                let usable =
                    matches!(below.role, Role::Button | Role::MenuItem | Role::Tab | Role::Slider | Role::Toggle);
                let part = below.rect.intersection(whole.rect).get_area() / below.rect.get_area().max(1.);
                // What is there for a moment only, such as a word about what has happened, may lie over an edge.
                if !usable || below.is(State::Disabled) || part < if name.is_none() { 0.5 } else { 0.3 } {
                    continue;
                }
                who.clone_from(&whole.path);
                let group = who.split('/').next().unwrap_or_default().to_owned();
                hidden.entry(group).or_default().insert(below.path.clone());
                cause = format!("hides {:.0} % of `{}`", part * 100., below.path);
            }
            if !known.insert((who.clone(), fault.to_owned())) {
                continue;
            }
            let group = who.split('/').next().unwrap_or_default().to_owned();
            if let Some(flaw) = groups.get_mut(&(fault, group.clone())) {
                flaw.others.push(who);
                continue;
            }
            let widget = ui.get(&problem.path).ok();
            let mut flaw = Flaw::new(Topic::Text, fault, weight, sure).of(who.clone()).fix(problem.fix);
            let shown = if fault == "hides" { ui.get(&who).ok() } else { None }.or_else(|| widget.clone());
            let rect = shown.map(|one| {
                let (at, end) = (one.rect.position * scale, one.rect.end() * scale);
                whole([at.x, at.y, end.x, end.y])
            });
            flaw = flaw.at(tick, rect);
            match name {
                None => flaw = flaw.what(format!("`{who}` {cause}")),
                Some(name) => {
                    (flaw.window, flaw.longer) = (window, window.is_none());
                    flaw.weight *= if flaw.longer { 0.6 } else { 0.8 };
                    flaw = flaw.what(format!("in {name} `{who}` {cause}"));
                }
            }
            if let Some(widget) = widget {
                flaw.place = sources.shown(widget.text.replace('—', "").trim());
            }
            groups.insert((fault, group), flaw);
        }
        for ((fault, group), mut flaw) in groups {
            let count = hidden.get(&group).map_or(0, BTreeSet::len);
            if fault == "hides" && count > 1 {
                flaw.what += &format!(" and parts of {} more", count - 1);
            }
            flaws.add(flaw);
        }
    }
}

type Wrong = (&'static str, f64, f64, String, &'static str);

/// Where a text of the canvas has not enough room.
fn misplaced(one: &Written, [width, height]: [f32; 2]) -> Vec<Wrong> {
    let mut all: Vec<Wrong> = Vec::new();
    if one.interface {
        return all;
    }
    let long = (one.rect[2] - one.rect[0]).max(1.);
    let inside = common(one.rect, [0., 0., width, height]);
    let out = 1. - area(inside) / area(one.rect).max(1.);
    let past = [-one.rect[0], -one.rect[1], one.rect[2] - width, one.rect[3] - height].into_iter().fold(0., f32::max);
    // What is mostly outside is on its way in or out.
    if past > 2.5 && (0.02..0.8).contains(&out) {
        let what = format!("sticks out of the picture by {past:.0} pixels");
        all.push(("outside", 0.6, 0.85, what, "place it by the edges of `frame.size`, not by fixed numbers"));
    } else if one.cut {
        let what = "is longer than the width that it was given, and its end is missing".to_owned();
        all.push(("cut off", 0.55, 0.9, what, "give it more width, a smaller font, or two lines"));
    } else if let Some(clip) = one.clip
        && (one.rect[2] - clip[2]).max(clip[0] - one.rect[0]) > 0.03 * long + 2.
        && area(common(clip, one.rect)) > 0.
    {
        let what = "is cut off by the box around it".to_owned();
        all.push(("cut off", 0.5, 0.8, what, "give it more width, a smaller font, or two lines"));
    } else if let Some(home) = one.home
        && (one.rect[2] - home[2]).max(home[0] - one.rect[0]) > 0.02 * long + 2.
    {
        let past = (one.rect[2] - home[2]).max(home[0] - one.rect[0]);
        let what = format!("sticks out of its box by {past:.0} pixels");
        all.push((
            "sticks out",
            0.45,
            0.75,
            what,
            "measure it with `frame.text_width`, and make the box as wide as that",
        ));
    }
    all
}

/// The earlier text into whose place the text `i` is written, unless something was drawn between the two.
fn overlapping(i: usize, all: &[Written], boxes: &[Box]) -> Option<usize> {
    let one = &all[i];
    let seen = |one: &Written| one.clip.map_or(one.rect, |clip| common(one.rect, clip));
    let readable = |one: &Written| !one.covered && !one.behind && one.color.a > 0.5;
    if !readable(one) {
        return None;
    }
    all[..i].iter().position(|other| {
        let both = common(seen(one), seen(other));
        let parted = |between: &Box| {
            between.solid
                && (other.index + 1..one.index).contains(&between.index)
                && area(common(between.rect, both)) > 0.5 * area(both)
        };
        readable(other)
            && area(both) > 0.15 * area(seen(one)).min(area(seen(other)))
            // The first is a mark below the letters, such as a large pale number.
            && (one.size / other.size < 3. && other.size / one.size < 3.)
            && !boxes.iter().any(parted)
    })
}
