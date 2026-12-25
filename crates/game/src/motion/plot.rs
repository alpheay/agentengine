//! The curves behind the report as a picture: what happened when, one above the other over the same ticks.
use super::judge::{self, Scene, TREMBLE};
use super::path::Path;
use super::record::{Id, Log};
use super::{About, Finding, Motion, feet};
use crate::frame::fonts;
use crate::picture::Pixels;
use agentengine_canvas::{Align, Canvas, Fonts, StyleBox, Tessellator, rasterize};
use agentengine_core::{Color, Rect2, Result, Transform2D, Vec2};
use std::collections::BTreeSet;

const WIDTH: f32 = 1280.;
const LEFT: f32 = 76.;
const RIGHT: f32 = 28.;
/// Of one panel: all of it, its head, and what is free below.
const PANEL: f32 = 172.;
const HEAD: f32 = 34.;
const FOOT: f32 = 14.;
const TOP: f32 = 62.;

const INK: u32 = 0x191919;
const GRAY: u32 = 0x666666;
const GRID: u32 = 0xe7e7e7;
const BASE: u32 = 0xc2c2c2;
const BAD: u32 = 0xdc3c3d;
/// Told apart by everybody, also in pairs.
const SERIES: [u32; 3] = [0x257de0, 0xf47230, 0x00b894];

fn color(hex: u32) -> Color {
    Color::hex(hex << 8 | 0xff)
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect2 {
    Rect2 { position: Vec2::new(x, y), size: Vec2::new(width, height) }
}

struct Line {
    name: String,
    /// Ticks and values. A `None` interrupts it.
    points: Vec<Option<(f64, f64)>>,
}

struct Panel {
    about: Vec<About>,
    title: String,
    lines: Vec<Line>,
    /// From one tick to another, as high as this.
    bars: Vec<(f64, f64, f64)>,
    limits: Vec<(f64, &'static str)>,
    /// It shows at least this much.
    least: [f64; 2],
}

impl Panel {
    fn new(about: &[About], title: impl Into<String>, least: [f64; 2]) -> Self {
        let (about, title) = (about.to_vec(), title.into());
        Self { about, title, lines: Vec::new(), bars: Vec::new(), limits: Vec::new(), least }
    }
    /// What it shows from bottom to top. A single leap must not flatten all the rest.
    fn range(&self) -> [f64; 2] {
        let mut all: Vec<f64> =
            self.lines.iter().flat_map(|line| &line.points).flatten().map(|point| point.1).collect();
        all.extend(self.bars.iter().map(|bar| bar.2));
        all.sort_by(f64::total_cmp);
        let at = |part: f64| all.get((all.len().saturating_sub(1) as f64 * part) as usize).copied().unwrap_or(0.);
        let (low, high) = (at(0.005).min(self.least[0]), at(0.995).max(self.least[1]));
        // Not cut where hardly anything is above it.
        let whole = |end: f64, other: f64| if (end - other).abs() < (high - low) * 1.6 { end } else { other };
        let (low, high) = (whole(at(0.), high).min(low), whole(at(1.), low).max(high));
        let free = (high - low) * 0.06;
        [if low < 0. { low - free } else { low }, high + free]
    }
}

/// Round numbers between two others.
fn marks(low: f64, high: f64, most: f64) -> Vec<f64> {
    let raw = ((high - low) / most).max(1e-9);
    let ten = 10_f64.powf(raw.log10().floor());
    let step = [1., 2., 5., 10.].into_iter().map(|n| n * ten).find(|step| *step >= raw).unwrap_or(raw);
    let first = (low / step).ceil() as i64;
    (first..).map(|i| i as f64 * step).take_while(|value| *value <= high + step * 1e-6).collect()
}

fn number(value: f64) -> String {
    let text = format!("{:.2}", value + 0.);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// What is left of a way when the smooth one is taken away, in the direction in which that is most.
fn rest<const N: usize>(path: &Path<N>, first: f64) -> Vec<Option<(f64, f64)>> {
    let all: Vec<Vec<f64>> = (0..N).map(|axis| path.rest(axis)).collect();
    let much = |line: &Vec<f64>| line.iter().map(|v| v * v).sum::<f64>();
    let Some(line) = all.into_iter().max_by(|a, b| much(a).total_cmp(&much(b))) else { return Vec::new() };
    let mut points = Vec::new();
    for (i, value) in line.into_iter().enumerate() {
        points.extend((path.breaks[i] && i > 0).then_some(None));
        points.push(Some((first + path.seconds[i] * 60., value)));
    }
    points
}

fn panels(motion: &Motion, log: &Log) -> Vec<Panel> {
    let scene = Scene::new(log);
    let first = log.beats[0].tick as f64 - 1.;
    let follows = judge::followed(&scene);
    let mut all = Vec::new();
    // Whom to show: whoever is looked at, or else the one that something was found about, or that moves most.
    let found = motion.findings.iter().find(|one| one.about == About::Figures).map(|one| &one.entity);
    let mut others: Vec<(&Id, f64)> = log
        .tracks
        .iter()
        .filter(|(_, track)| track.moves())
        .map(|(id, track)| {
            let way = scene.ways(*id, track, true).world;
            let far = way.way(0..way.len()).0;
            (id, far + if found == Some(&track.name) { 1e9 } else { 0. } + if track.figure { 1e6 } else { 0. })
        })
        .collect();
    others.sort_by(|a, b| b.1.total_cmp(&a.1));
    let hero = follows.or(others.first().map(|(id, _)| **id));
    if let Some(id) = hero {
        let track = &log.tracks[&id];
        let ways = scene.ways(id, track, false);
        let mut panel = Panel::new(
            &[About::Answer],
            format!("Where {} is in the picture, pixels from the middle", judge::whole(&track.name)),
            [-20., 20.],
        );
        for (axis, name) in ["to the right", "up"].into_iter().enumerate() {
            let half = f64::from(log.size[axis]) * 0.5;
            let place = |at: f64| if axis == 0 { at - half } else { half - at };
            let mut points = Vec::new();
            for (i, at) in ways.screen.at.iter().enumerate() {
                points.extend((ways.screen.breaks[i] && i > 0).then_some(None));
                points.push(Some((first + ways.screen.seconds[i] * 60., place(at[axis]))));
            }
            panel.lines.push(Line { name: name.into(), points });
        }
        all.push(panel);
    }
    let least = TREMBLE * scene.unit * 0.5;
    let title = "Trembling: how far from the smooth way, pixels";
    let mut panel = Panel::new(&[About::Camera, About::Figures], title, [-4. * least, 4. * least]);
    if motion.camera.is_some() {
        let track = follows.and_then(|id| log.tracks.get(&id));
        let (way, _) = judge::camera_way(&scene, track, false, &judge::cuts(&scene));
        panel.lines.push(Line { name: "the camera".into(), points: rest(&way, first) });
    }
    if let Some((id, track)) = hero.and_then(|id| Some((id, log.tracks.get(&id)?))) {
        let own = scene.ways(id, track, false).own;
        panel.lines.push(Line { name: judge::whole(&track.name).into(), points: rest(&own, first) });
    }
    panel.limits = vec![(least, "trembling is seen from here on"), (-least, "")];
    all.push(panel);
    if let Some(jump) = motion.jumps.iter().max_by(|a, b| a.height.total_cmp(&b.height)) {
        let mut panel =
            Panel::new(&[About::Jump], format!("How high {} jumps, {}", jump.name, jump.unit), [0., jump.height]);
        let mut points = Vec::new();
        for own in motion.jumps.iter().filter(|own| own.name == jump.name) {
            points.push(None);
            points.extend(own.curve.iter().enumerate().map(|(i, up)| Some(((own.tick + i as u64) as f64 - 1., *up))));
        }
        panel.lines.push(Line { name: jump.name.clone(), points });
        all.push(panel);
    }
    let worst = motion.feet.iter().max_by(|a, b| a.slide.total_cmp(&b.slide));
    let walks = worst.and_then(|worst| log.tracks.iter().find(|(_, track)| track.figure && track.name == worst.name));
    if let Some((Id::Entity(entity), track)) = walks {
        let size = (track.half * 2. / 1.8).clamp(0.2, 20.);
        let limit = feet::SLIDE * size * 100.;
        let title = format!("How far a foot of {} slides in each step, centimetres", track.name);
        let mut panel = Panel::new(&[About::Feet], title, [0., limit * 1.5]);
        panel.bars = feet::slides(&log.beats, *entity, size);
        panel.limits = vec![(limit, "seen from here on")];
        all.push(panel);
    }
    let mut panel = Panel::new(&[About::Pictures], "Time for each picture on this computer, milliseconds", [0., 18.]);
    let mut card = log.beats.iter().find_map(|beat| beat.card).unwrap_or(0.);
    let mut lines = [Vec::new(), Vec::new(), Vec::new()];
    for beat in &log.beats {
        card = beat.card.unwrap_or(card);
        [beat.step, beat.scene, card]
            .into_iter()
            .zip(&mut lines)
            .for_each(|(ms, line)| line.push(Some((beat.tick as f64, ms))));
    }
    let drawn = log.beats.iter().any(|beat| beat.card.is_some());
    let names = ["step", "scene", "graphics card"];
    panel.lines = names
        .into_iter()
        .zip(lines)
        .take(if drawn { 3 } else { 2 })
        .map(|(name, points)| Line { name: name.into(), points })
        .collect();
    panel.limits = vec![(1e3 / 60., "60 pictures a second"), (1e3 / 120., "120")];
    all.push(panel);
    all
}

struct Pen<'a> {
    canvas: Canvas,
    fonts: &'a mut Fonts,
}

impl Pen<'_> {
    fn wide(&mut self, text: &str, size: u16) -> f32 {
        self.fonts.get_string_size(fonts::TEXT, text, Align::Left, -1., size).map_or(0., |size| size.x)
    }
    /// `at` is the left end of its base line, or the right one.
    fn write(&mut self, text: &str, at: Vec2, size: u16, ink: u32, right: bool) -> f32 {
        let wide = self.wide(text, size);
        let left = if right { at.x - wide } else { at.x };
        self.canvas.draw_string(fonts::TEXT, Vec2::new(left, at.y), text, Align::Left, -1., size, color(ink));
        wide
    }
    fn line(&mut self, from: Vec2, to: Vec2, ink: u32, width: f32) {
        self.canvas.draw_line(from, to, color(ink), width, width != 1.);
    }
}

/// A finding in as few words as fit on a panel.
fn short(one: &Finding) -> String {
    let size = if one.size >= 10. { format!("{:.0}", one.size) } else { format!("{:.1}", one.size) };
    let fault = if one.fault == "late" && one.about == About::Pictures { "late pictures" } else { one.fault };
    format!("{}: {fault}, {size} {}", one.entity.replace('`', ""), one.unit)
}

/// Needs no graphics card.
pub fn draw(motion: &Motion, fonts: &mut Fonts) -> Result<Pixels> {
    let log = &*motion.log;
    let panels = panels(motion, log);
    let size = [WIDTH as u32, (TOP + PANEL * panels.len() as f32 + 34.) as u32];
    let mut pen = Pen { canvas: Canvas::default(), fonts };
    let [first, last] = motion.ticks.map(|tick| tick as f64);
    let first = first - 1.;
    let title = format!("How the game moves, ticks {} to {}", motion.ticks[0], motion.ticks[1]);
    pen.write(&title, Vec2::new(20., 34.), 20, INK, false);
    let bad = motion.findings.iter().filter(|one| one.bad).count();
    let verdict = match bad {
        0 => "nothing is bad".to_owned(),
        1 => "1 thing is bad".to_owned(),
        n => format!("{n} things are bad"),
    };
    pen.write(&verdict, Vec2::new(WIDTH - RIGHT, 34.), 15, if bad > 0 { BAD } else { GRAY }, true);
    let x = |tick: f64| LEFT + ((tick - first) / (last - first).max(1.)) as f32 * (WIDTH - LEFT - RIGHT);
    let ticks = marks(first, last, 12.);
    for (i, panel) in panels.iter().enumerate() {
        let top = TOP + PANEL * i as f32;
        let field = rect(LEFT, top + HEAD, WIDTH - LEFT - RIGHT, PANEL - HEAD - FOOT);
        let (low, bottom) = (panel.range(), field.end().y);
        let y = |value: f64| {
            let part = ((value - low[0]) / (low[1] - low[0]).max(1e-9)).clamp(0., 1.);
            bottom - part as f32 * field.size.y
        };
        // What is wrong lies behind everything, with its words above.
        let mut marked = BTreeSet::new();
        let own = motion.findings.iter().filter(|one| panel.about.contains(&one.about) && one.bad);
        let mut labels = Vec::new();
        for one in own {
            let (from, to) = (x(one.ticks[0] as f64 - 1.).max(LEFT), x(one.ticks[1] as f64).min(field.end().x));
            let wide = (to - from).max(4.);
            if marked.insert((from as i32, wide as i32)) {
                pen.canvas.draw_rect(
                    rect(from, top + HEAD, wide, field.size.y),
                    color(BAD).with_alpha(0.08),
                    true,
                    -1.,
                    false,
                );
            }
            labels.push(short(one));
        }
        let mut after = 20. + pen.write(&panel.title, Vec2::new(20., top + 22.), 15, INK, false) + 24.;
        if panel.lines.len() > 1 {
            for (line, ink) in panel.lines.iter().zip(SERIES) {
                pen.line(Vec2::new(after, top + 17.), Vec2::new(after + 16., top + 17.), ink, 3.);
                after += 22. + pen.write(&line.name, Vec2::new(after + 22., top + 22.), 13, GRAY, false) + 18.;
            }
        }
        let label = labels.iter().take(2).cloned().collect::<Vec<_>>().join("   ");
        if !label.is_empty() && after + pen.wide(&label, 13) + 20. < WIDTH - RIGHT {
            pen.write(&label, Vec2::new(WIDTH - RIGHT, top + 22.), 13, BAD, true);
        }
        for value in marks(low[0], low[1], 4.) {
            let at = y(value);
            let ink = if value.abs() < 1e-9 { BASE } else { GRID };
            pen.line(Vec2::new(LEFT, at), Vec2::new(field.end().x, at), ink, 1.);
            pen.write(&number(value), Vec2::new(LEFT - 8., at + 4.5), 12, GRAY, true);
        }
        for (from, to, value) in &panel.bars {
            let (left, right) = (x(*from), x(*to));
            let wide = (right - left - 2.).clamp(3., 24.);
            let bar = rect((left + right - wide) * 0.5, y(*value), wide, bottom - y(*value));
            let round = 4_f32.min(wide * 0.4).min(bar.size.y);
            let style = StyleBox { fill: color(SERIES[0]), radius: [round, round, 0., 0.], ..Default::default() };
            pen.canvas.draw_style_box(&style, bar);
        }
        let limits = || panel.limits.iter().filter(|(value, _)| (low[0]..low[1]).contains(value));
        for at in limits().map(|(value, _)| y(*value)) {
            pen.canvas.draw_dashed_line(
                Vec2::new(LEFT, at),
                Vec2::new(field.end().x, at),
                color(GRAY),
                1.5,
                6.,
                true,
                true,
            );
        }
        // Two lines with the same way are one to the eye, so the first lies on top.
        for (line, ink) in panel.lines.iter().zip(SERIES).rev() {
            for piece in line.points.split(Option::is_none) {
                let places: Vec<Vec2> =
                    piece.iter().flatten().map(|(tick, value)| Vec2::new(x(*tick), y(*value))).collect();
                // A line of one piece gets thin at its sharp corners.
                let pairs: Vec<Vec2> = places.windows(2).flatten().copied().collect();
                pen.canvas.draw_multiline(&pairs, color(ink), 2., true);
            }
        }
        // When the player did something.
        let mut free = 0.;
        for answer in motion.answers.iter().filter(|_| i == 0) {
            let at = x(answer.tick as f64);
            pen.line(Vec2::new(at, top + HEAD), Vec2::new(at, bottom), GRAY, 1.);
            if at >= free {
                let wide = pen.wide(&answer.input, 12);
                pen.canvas.draw_rect(
                    rect(at + 1., top + HEAD, wide + 8., 15.),
                    Color::WHITE.with_alpha(0.8),
                    true,
                    -1.,
                    false,
                );
                pen.write(&answer.input, Vec2::new(at + 5., top + HEAD + 12.), 12, GRAY, false);
                free = at + 14. + wide;
            }
        }
        for (value, name) in limits().filter(|(_, name)| !name.is_empty()) {
            let (right, at, wide) = (field.end().x - 4., y(*value) - 5., pen.wide(name, 12));
            pen.canvas.draw_rect(
                rect(right - wide - 4., at - 12., wide + 8., 15.),
                Color::WHITE.with_alpha(0.8),
                true,
                -1.,
                false,
            );
            pen.write(name, Vec2::new(right, at), 12, GRAY, true);
        }
    }
    let foot = TOP + PANEL * panels.len() as f32 + 8.;
    for tick in &ticks {
        let text = number(*tick);
        let half = pen.wide(&text, 12) * 0.5;
        pen.write(&text, Vec2::new(x(*tick) + half, foot), 12, GRAY, true);
    }
    pen.write("tick", Vec2::new(20., foot), 12, GRAY, false);
    let canvas = pen.canvas;
    let mut tessellator = Tessellator::default();
    let geometry = tessellator.tessellate(&canvas, Transform2D::IDENTITY, Some(fonts))?;
    let [width, height] = size.map(|side| side as usize);
    let mut rgba = vec![255; width * height * 4];
    rasterize(geometry, width, height, &mut rgba, &fonts.atlases, |_| None)?;
    Ok(Pixels { width: size[0], height: size[1], rgba })
}
