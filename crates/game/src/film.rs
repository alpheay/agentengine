//! A strip of pictures of what happens over some ticks, for somebody who sees only still pictures.
//!
//! While the ticks pass, each is kept as a copy of the game with a small picture of its scene. In the end the small ones
//! say where something moves and which moments differ most, and only those are drawn, large and only that part.
use crate::closeup::{Bounds, fitting, grown, join, part, sides};
use crate::frame::fonts;
use crate::game::Game;
use crate::host::{Host, known};
use crate::inspect::texts;
use crate::motion::record::{View, figures, lens, view};
use crate::picture::{Composed, Part, Pixels, Shot, only_drawn};
use crate::rig::Rig;
use crate::session::Session;
use crate::view::Sight;
use agentengine_canvas::{Align, Canvas, Fonts, Tessellator, rasterize};
use agentengine_core::sheet::Grid;
use agentengine_core::{Color, Fault, Result, Tick, Transform2D, Vec2, Vec3};
use agentengine_reflect::{Value, json};
use agentengine_sprite::Camera2;
use agentengine_ui::{Role, State, Ui};
use agentengine_world::{Entity, World};
use std::path::Path;

/// So many moments are kept. When there are more, every second one goes.
const KEPT: usize = 64;
/// As many pictures as one strip can show so that each can still be read.
const MOST: usize = 48;
/// How many a strip has if nobody says it.
pub const FRAMES: usize = 12;
/// Rows of the small pictures.
const ROWS: f64 = 180.;
/// The sides of a field of the small pictures, in pixels. For each it is known how much changes there.
const FIELD: usize = 6;
/// A color that changes by less is noise.
const NOISE: i32 = 12;

/// So much of the part has changed altogether for each picture after the first. Who only breathes needs no dozen.
const EACH: f64 = 0.03;

/// What a strip shows that is no part.
const WHOLE: &str = "the whole picture";
const MOVES: &str = "where something moves";
/// Two moments with less change between them look the same. It is about a leaf in the wind.
const LEAST: f64 = 0.0025;

/// Between two pictures of a strip, and the line with the time below each.
const GAP: u32 = 6;
const LABEL: u32 = 26;

/// Which moments a strip shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    /// So many, with as much change between them as there is.
    Most(usize),
    /// One each so many ticks.
    Every(u64),
    /// These ticks of the game.
    At(Vec<u64>),
}

/// What to film, and from where.
#[derive(Clone, Debug, PartialEq)]
pub struct Filming {
    pub sight: Sight,
    pub overlays: Vec<String>,
    /// Whom to show. Without a name it is what moves, or whom a moving camera follows.
    pub around: Option<String>,
    /// All of the picture and no part of it.
    pub whole: bool,
    pub pick: Pick,
    /// How many ticks it will be, if somebody knows it. Of a long time not each is looked at.
    pub ticks: u64,
    /// What to write below the picture of a tick, instead of how late it is.
    pub says: Vec<(u64, String)>,
}
impl Default for Filming {
    fn default() -> Self {
        let pick = Pick::Most(FRAMES);
        Self { sight: Sight::Game, overlays: Vec::new(), around: None, whole: false, pick, ticks: 0, says: Vec::new() }
    }
}

/// A strip that is finished.
#[derive(Clone, Debug)]
pub struct Strip {
    pub picture: Pixels,
    /// The ticks of its pictures, and how many had passed since the start.
    pub frames: Vec<(u64, u64)>,
    /// How many ticks passed altogether.
    pub ticks: u64,
    /// Which part it shows, such as `around hero`.
    pub shows: String,
    /// Left, top, width and height of that in the whole picture, if it is the same all the time.
    pub crop: Option<[u32; 4]>,
    /// What the reader has to know, if anything.
    pub note: String,
    /// Where the camera stands, if it had to find a place, as [`Host::framed`](crate::host::Host::framed).
    pub framed: Option<Value>,
    /// What was asked for.
    pub wish: Filming,
    /// If it is around somebody by name: the part of the picture that shows him, so many ticks after the start.
    pub windows: Vec<(u64, Bounds)>,
}

/// One tick that can be drawn again.
struct Moment<G: Game> {
    session: Session<G>,
    tick: u64,
    /// Ticks since the start.
    after: u64,
    view: View,
    /// Who shall be in the middle, and its box in the picture.
    who: Option<(Entity, Bounds)>,
    small: Small,
}

/// A small picture, and how many of its pixels are one of the large one.
struct Small {
    pixels: Pixels,
    zoom: f64,
}

/// Takes notes while the game goes on. See [`Host::step`].
pub struct Film<G: Game> {
    wish: Filming,
    size: [u32; 2],
    moments: Vec<Moment<G>>,
    /// Only every so many ticks one is kept.
    stride: u64,
    pub(crate) ticks: u64,
    /// Of the small pictures.
    zoom: f64,
    framed: Option<Value>,
    fault: Option<Fault>,
}

/// Whom the camera of this world follows, or else the player.
fn hero(world: &World, sight: &Sight) -> Option<Entity> {
    let game = matches!(sight, Sight::Game);
    let camera = lens(world).filter(|_| game);
    let rig = camera.and_then(|camera| world.get::<Rig>(camera)?.target.or_else(|| world.parent(camera)));
    let flat = || world.all::<Camera2>().find(|(_, camera)| camera.active).and_then(|(_, camera)| camera.follow);
    let figure = || {
        let mut all = figures(world).into_iter().map(|(_, walks)| walks);
        all.next().filter(|_| all.next().is_none())
    };
    rig.or_else(flat).or_else(|| world.find("player")).or_else(figure)
}

impl<G: Game> Film<G> {
    fn wants(&self, tick: u64) -> bool {
        match &self.wish.pick {
            Pick::At(ticks) => ticks.contains(&tick) && self.moments.iter().all(|one| one.tick != tick),
            _ => self.ticks.is_multiple_of(self.stride),
        }
    }

    /// After one tick of the game.
    pub fn after(&mut self, host: &mut Host<G>) {
        self.ticks += 1;
        if self.fault.is_some() || !self.wants(host.session.tick.0) {
            return;
        }
        if let Err(fault) = self.keep(host) {
            self.fault = Some(fault);
        }
    }

    /// Whom somebody wants to see, if nobody of this name was ever there.
    pub fn lacks(&self) -> Option<String> {
        let there =
            |name: &String| self.moments.iter().any(|one| one.session.world().is_some_and(|w| w.find(name).is_some()));
        self.wish.around.clone().filter(|name| !self.moments.is_empty() && !there(name))
    }

    fn keep(&mut self, host: &mut Host<G>) -> Result<()> {
        let session = host.session.copy()?;
        let (small, view, who) = host.look_only(|host| look(host, &self.wish, self.zoom, true))?;
        let (tick, after) = (session.tick.0, self.ticks);
        self.moments.push(Moment { session, tick, after, view, who, small });
        let most = if let Pick::Every(_) = self.wish.pick { MOST } else { KEPT };
        if self.moments.len() > most && !matches!(self.wish.pick, Pick::At(_)) {
            self.stride *= 2;
            let stride = self.stride;
            self.moments.retain(|one| one.after.is_multiple_of(stride));
        }
        Ok(())
    }
}

/// Somebody, and the box around him in the picture.
type Who = (Entity, Bounds);

/// The small picture of now. `bare` is without all that is drawn over the scene: a clock or a health bar tells nothing
/// about where something happens. Neither does grain.
fn look<G: Game>(host: &mut Host<G>, wish: &Filming, zoom: f64, bare: bool) -> Result<(Small, View, Option<Who>)> {
    let size = host.size;
    let part = Part { corner: [0; 2], size: size.map(|side| (f64::from(side) * zoom).round().max(1.) as u32), zoom };
    let shot = Shot { sight: wish.sight.clone(), bare, grain: false, part: Some(part), ..Shot::new(size) };
    let picture = host.compose(&shot)?;
    let seen = view(&picture);
    let who = match (&wish.around, host.session.world()) {
        (Some(name), Some(world)) => world.find(name),
        (None, Some(world)) => hero(world, &wish.sight),
        _ => None,
    };
    let who = who.and_then(|who| Some((who, host.bounds(&picture, who, size)?)));
    // A game that draws all by itself writes its score into the scene.
    let drawn = bare && picture.eye.is_none() && picture.look.is_none();
    let covered = if drawn { written(host, &picture) } else { Vec::new() };
    let mut pixels = host.develop(picture)?;
    covered.into_iter().for_each(|area| paint(&mut pixels, area));
    Ok((Small { pixels, zoom }, seen, who))
}

/// Where the game has written something: left, top, width and height.
fn written<G: Game>(host: &mut Host<G>, picture: &Composed) -> Vec<[usize; 4]> {
    let all = texts(&mut host.composer, picture);
    let number = |v: &Value| v.as_u64().unwrap_or(0) as usize;
    let list = all.as_array().into_iter().flatten().map(|text| &text["rect"]);
    list.map(|rect| [number(&rect[0]), number(&rect[1]), number(&rect[2]), number(&rect[3])]).collect()
}
fn paint(pixels: &mut Pixels, [x, y, w, h]: [usize; 4]) {
    let (width, height) = (pixels.width as usize, pixels.height as usize);
    // With the edge that the letters blur into.
    for row in y.saturating_sub(1)..(y + h + 1).min(height) {
        let (from, to) = (x.saturating_sub(1).min(width), (x + w + 1).min(width));
        pixels.rgba[4 * (row * width + from)..4 * (row * width + to)].fill(0);
    }
}

/// How much two small pictures differ in each field, from 0 to 1.
fn fields(a: &Pixels, b: &Pixels) -> Vec<f32> {
    let (width, height) = (a.width as usize, a.height as usize);
    let (columns, rows) = (width.div_ceil(FIELD), height.div_ceil(FIELD));
    let mut all = vec![0.; columns * rows];
    if (a.width, a.height) != (b.width, b.height) {
        return all;
    }
    for (y, (one, two)) in a.rgba.chunks_exact(4 * width).zip(b.rgba.chunks_exact(4 * width)).enumerate() {
        for (x, (p, q)) in one.as_chunks::<4>().0.iter().zip(two.as_chunks::<4>().0).enumerate() {
            let far = (0..3).map(|i| (i32::from(p[i]) - i32::from(q[i])).abs()).max().unwrap_or(0);
            if far > NOISE {
                all[y / FIELD * columns + x / FIELD] += far.min(96) as f32 / (96 * FIELD * FIELD) as f32;
            }
        }
    }
    all
}

/// How much changes between two pictures within a box of each, from 0 to 1. The boxes may lie in different places.
fn change(a: (&Small, Bounds), b: (&Small, Bounds)) -> f64 {
    let at = |(small, bounds): (&Small, Bounds)| [0, 1].map(|i| (f64::from(bounds[i]) * small.zoom).round() as i64);
    let (from, to) = (at(a), at(b));
    let [w, h] = sides(a.1, a.0.zoom);
    let pixel = |small: &Pixels, x: i64, y: i64| {
        let (x, y) = (x.clamp(0, i64::from(small.width) - 1), y.clamp(0, i64::from(small.height) - 1));
        let at = 4 * (y as usize * small.width as usize + x as usize);
        [small.rgba[at], small.rgba[at + 1], small.rgba[at + 2]].map(i32::from)
    };
    let mut sum = 0;
    for y in 0..i64::from(h) {
        for x in 0..i64::from(w) {
            let (p, q) = (pixel(&a.0.pixels, from[0] + x, from[1] + y), pixel(&b.0.pixels, to[0] + x, to[1] + y));
            let far = (0..3).map(|i| (p[i] - q[i]).abs()).max().unwrap_or(0);
            sum += if far > NOISE { i64::from(far.min(96)) } else { 0 };
        }
    }
    sum as f64 / (96 * u64::from(w) * u64::from(h)).max(1) as f64
}

/// How much changes in each field of the small pictures, over the whole time.
struct Changes {
    all: Vec<f32>,
    columns: usize,
    /// Of the small pictures.
    zoom: f64,
}

impl Changes {
    /// `None` if nothing changes.
    fn of(pictures: &[&Small]) -> Option<Self> {
        let first = pictures.first()?;
        let columns = (first.pixels.width as usize).div_ceil(FIELD);
        let mut all = vec![0_f32; columns * (first.pixels.height as usize).div_ceil(FIELD)];
        let pairs: Vec<_> = pictures.windows(2).map(|two| fields(&two[0].pixels, &two[1].pixels)).collect();
        // A flash or a cut changes everything, and tells nothing about where to look.
        let share = |pair: &Vec<f32>| pair.iter().filter(|v| **v > 0.02).count() as f64 / pair.len().max(1) as f64;
        let calm: Vec<&Vec<f32>> = pairs.iter().filter(|pair| share(pair) < 0.5).collect();
        let used = if calm.is_empty() { pairs.iter().collect() } else { calm };
        for pair in used {
            all.iter_mut().zip(pair).for_each(|(sum, one)| *sum += one);
        }
        let most = all.iter().copied().fold(0., f32::max);
        if most < 0.02 {
            return None;
        }
        all.iter_mut().for_each(|one| *one = if *one < most * 0.04 { 0. } else { *one });
        Some(Self { all, columns, zoom: first.zoom })
    }

    /// The box around them, in the pixels of the large picture. What little there is far from the rest, such as leaves
    /// in the wind, is left out.
    fn bounds(&self) -> Bounds {
        let columns = self.columns;
        let (whole, mut lost) = (self.all.iter().sum::<f32>(), 0.);
        let mut area = [0, 0, columns, self.all.len() / columns];
        // Take away the edge with the least on it, until something would be missed.
        loop {
            let [left, top, right, bottom] = area;
            let column = |x: usize| (top..bottom).map(|y| self.all[y * columns + x]).sum::<f32>();
            let row = |y: usize| (left..right).map(|x| self.all[y * columns + x]).sum::<f32>();
            let mut edges = [(f32::MAX, 0); 4];
            if right - left > 1 {
                (edges[0], edges[2]) = ((column(left), 0), (column(right - 1), 2));
            }
            if bottom - top > 1 {
                (edges[1], edges[3]) = ((row(top), 1), (row(bottom - 1), 3));
            }
            let (least, edge) = edges.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((f32::MAX, 0));
            if lost + least > whole * 0.03 {
                break;
            }
            lost += least;
            if edge < 2 { area[edge] += 1 } else { area[edge] -= 1 }
        }
        area.map(|v| (v * FIELD) as f32 / self.zoom as f32)
    }

    /// Only those in this box and what hangs together with them, such as the trail of a blade, if that is nearly all.
    fn near(&self, bounds: Bounds) -> Option<Self> {
        let rows = self.all.len() / self.columns;
        let field = |v: f32, most: usize| ((f64::from(v) * self.zoom / FIELD as f64).max(0.) as usize).min(most - 1);
        let [left, top, right, bottom] = bounds;
        let mut all = vec![0.; self.all.len()];
        let mut next = Vec::new();
        for y in field(top, rows)..=field(bottom, rows) {
            next.extend((field(left, self.columns)..=field(right, self.columns)).map(|x| (x, y)));
        }
        let mut seen = vec![false; self.all.len()];
        while let Some((x, y)) = next.pop() {
            let at = y * self.columns + x;
            if std::mem::replace(&mut seen[at], true) || self.all[at] == 0. {
                continue;
            }
            all[at] = self.all[at];
            for y in y.saturating_sub(2)..(y + 3).min(rows) {
                next.extend((x.saturating_sub(2)..(x + 3).min(self.columns)).map(|x| (x, y)));
            }
        }
        let most = all.iter().sum::<f32>() > self.all.iter().sum::<f32>() * 0.6;
        most.then_some(Self { all, ..*self })
    }
}

/// How far the picture has moved between two views, in parts of its height.
fn moved(a: &View, b: &View, size: [u32; 2]) -> f64 {
    let pixels = Vec2::new(size[0] as f32, size[1] as f32);
    let View::Space(eye) = a else {
        return match (a, b) {
            (View::Flat(from, scale, turned), View::Flat(to, now, other)) => {
                (*to - *from).length() * scale / pixels.y() + (now / scale - 1.).abs() + (other - turned).abs() / 60.
            }
            _ => 0.,
        };
    };
    // Two places some way in front of it.
    let far = eye.lens.ortho.map_or(8., f64::from);
    let ahead = eye.place.origin + eye.ahead() * far;
    let side = ahead + eye.place.basis.column(0).normalized() * (far * 0.3);
    let shift = |at: Vec3| match (a.on(at, pixels), b.on(at, pixels)) {
        (Some(from), Some(to)) => (from[0] - to[0]).hypot(from[1] - to[1]) / pixels.y(),
        _ => 1.,
    };
    shift(ahead).max(shift(side))
}

/// The moments to show, by their numbers: the first, the last, and between them as many as are wanted with the same
/// amount of change from one to the next. `steps` is the change from each moment to the next.
fn choose(steps: &[f64], most: usize) -> Vec<usize> {
    let mut sum = 0.;
    let mut ways = vec![0.];
    for step in steps {
        sum += step;
        ways.push(sum);
    }
    let mut all = vec![0];
    for i in 1..most {
        let wanted = sum * i as f64 / (most - 1).max(1) as f64;
        // The first that is as far, so that of moments that are alike the earliest is shown.
        let at = ways.partition_point(|way| *way < wanted - 1e-9).min(ways.len() - 1);
        if ways[at] > ways[all[all.len() - 1]] {
            all.push(at);
        }
    }
    all
}

/// How many pictures of this shape lie side by side, and how large each is. A few may be large. A dozen costs about
/// 3000 tokens, because a model pays for each pixel, and only many are as large as they can be seen together.
fn grid(count: usize, [w, h]: [f64; 2]) -> Grid {
    let pixels = 28. * 28. * (600. / count.max(1) as f64 + 200.);
    Grid::new(count, [w, h], (pixels / (w * h)).sqrt().min(8.), GAP, LABEL)
}

fn is_control(role: Role) -> bool {
    use Role::{
        Binding, Button, Check, Dropdown, MenuItem, Option, Radio, Slider, Slot, Stepper, Tab, TextField, Toggle,
    };
    matches!(
        role,
        Binding
            | Button
            | Check
            | Dropdown
            | MenuItem
            | Option
            | Radio
            | Slider
            | Slot
            | Stepper
            | Tab
            | TextField
            | Toggle
    )
}

/// What can be pressed, and where the focus is. It changes when a page opens or somebody goes through one.
fn page<G: Game>(host: &mut Host<G>) -> Result<Vec<String>> {
    host.describe_ui(host.size, true)?;
    let tree = host.menu.shown().map(Ui::tree).unwrap_or_default();
    let used = tree.0.iter().filter(|one| is_control(one.role) && !one.is(State::Hidden));
    Ok(used.map(|one| format!("{} {}", one.path, one.is(State::Focused))).collect())
}

/// The pictures side by side, each with its line below.
fn together(cells: &[(Pixels, String)], columns: usize, fonts: &mut Fonts) -> Result<Pixels> {
    let Some((first, _)) = cells.first() else { return Err(Fault::new("there is nothing to show")) };
    let (w, h) = (first.width, first.height);
    let [width, height] = Grid { columns, cell: [w, h] }.size(cells.len(), GAP, LABEL);
    let columns = columns as u32;
    let mut rgba = [24, 26, 32, 255].repeat((width * height) as usize);
    let mut canvas = Canvas::default();
    for (i, (cell, label)) in cells.iter().enumerate() {
        let (x, y) = (GAP + i as u32 % columns * (w + GAP), GAP + i as u32 / columns * (h + LABEL + GAP));
        for row in 0..h.min(cell.height) {
            let (from, to) = (4 * (row * cell.width) as usize, 4 * ((y + row) * width + x) as usize);
            let long = 4 * w.min(cell.width) as usize;
            rgba[to..to + long].copy_from_slice(&cell.rgba[from..from + long]);
        }
        let at = Vec2::new(x as f32 + 4., (y + h) as f32 + 19.);
        canvas.draw_string(fonts::TEXT, at, label, Align::Left, -1., 17, Color::rgb(0.92, 0.93, 0.95));
    }
    let mut tessellator = Tessellator::default();
    let geometry = tessellator.tessellate(&canvas, Transform2D::IDENTITY, Some(fonts))?;
    rasterize(geometry, width as usize, height as usize, &mut rgba, &fonts.atlases, |_| None)?;
    Ok(Pixels { width, height, rgba })
}

impl<G: Game> Host<G> {
    /// From now on keep what each tick shows, until [`filmed`](Self::filmed). The present is the first moment.
    pub fn film(&mut self, wish: Filming) -> Result<()> {
        if let Sight::Alone(what) = &wish.sight {
            return Err(only_drawn(what));
        }
        if let Some(name) = &wish.around {
            self.entity(name)?;
        }
        self.begin_film(wish)
    }
    /// The same without a look at whether everything is there that is asked for.
    pub(crate) fn begin_film(&mut self, wish: Filming) -> Result<()> {
        let wish = Filming {
            pick: match wish.pick {
                Pick::Most(most) => Pick::Most(most.clamp(1, MOST)),
                Pick::Every(ticks) => Pick::Every(ticks.max(1)),
                at => at,
            },
            ..wish
        };
        let stride = if let Pick::Every(ticks) = wish.pick { ticks } else { wish.ticks.div_ceil(KEPT as u64).max(1) };
        // Where the pixels of the art are to be equally large, a small picture has one for each.
        let shot = Shot { sight: wish.sight.clone(), bare: true, ..Shot::new(self.size) };
        let first = self.look_only(|host| host.compose(&shot))?;
        // A camera that looks for a better place in every picture would jump. It shows all that it was put up for.
        let wish = match &first.framed {
            Some(framed) => Filming { sight: Sight::Through(framed.eye), whole: wish.around.is_none(), ..wish },
            None => wish,
        };
        let grain = first.look.and_then(|look| look.grain());
        let zoom = grain.map_or((ROWS / f64::from(self.size[1])).min(1.), |grain| 1. / grain);
        let framed = first.framed.map(|framed| framed.told);
        let mut film = Film { wish, size: self.size, moments: Vec::new(), stride, ticks: 0, zoom, framed, fault: None };
        if film.wants(self.session.tick.0) {
            film.keep(self)?;
        }
        self.film = Some(Box::new(film));
        Ok(())
    }

    /// After a tick that was no [`step`](Self::step), such as one of a bot that goes back in time.
    pub fn film_now(&mut self) {
        if let Some(mut film) = self.film.take() {
            film.after(self);
            self.film = Some(film);
        }
    }

    /// The strip of what has happened since [`film`](Self::film).
    pub fn filmed(&mut self) -> Result<Strip> {
        let mut film = self.film.take().ok_or_else(|| Fault::new("nobody has begun to film"))?;
        if let Some(fault) = film.fault.take().filter(|_| film.moments.len() < 2) {
            return Err(fault);
        }
        if film.moments.is_empty() {
            let now = self.session.tick.0;
            return Err(Fault::new(format!("none of the ticks of `--at` came: these steps end at tick {now}"))
                .fix("ticks count from the start of the game, and `+4` is 4 after the start of the film"));
        }
        let (windows, shows) = film.windows(self)?;
        let count = film.moments.len();
        let far = |a: usize, b: usize| {
            let one = |i: usize| (&film.moments[i].small, windows[i]);
            change(one(a), one(b))
        };
        // What is slow changes too little from one tick to the next, but not from the last that was different.
        let mut last = 0;
        let steps = (1..count).map(|i| {
            let step = far(last, i);
            if step < LEAST {
                return 0.;
            }
            last = i;
            step
        });
        let chosen = match film.wish.pick {
            Pick::Most(most) => {
                let steps: Vec<f64> = steps.collect();
                let all = choose(&steps, most);
                let sum = all.windows(2).map(|two| far(two[0], two[1])).sum::<f64>();
                let enough = (sum / EACH).ceil() as usize + 1;
                // In the whole picture also what matters can be small.
                if shows == WHOLE || enough >= all.len() { all } else { choose(&steps, enough) }
            }
            _ => (0..count).collect(),
        };
        let mut note = String::new();
        match film.wish.pick {
            Pick::Most(most) if chosen.len() == 1 && most > 1 && film.ticks > 0 => {
                note = "nothing there changes".into()
            }
            Pick::Every(ticks) if ticks != film.stride => {
                note = format!("one each {} ticks, because {ticks} would be too many pictures", film.stride);
            }
            _ => {}
        }
        if let Pick::At(ticks) = &film.wish.pick {
            let missed: Vec<String> = ticks
                .iter()
                .filter(|at| !film.moments.iter().any(|one| one.tick == **at))
                .map(u64::to_string)
                .collect();
            if !missed.is_empty() {
                note = format!("tick {} did not come", missed.join(", "));
            }
        }
        // Drawn from the small picture on, all parts have the same size.
        let window = [windows[0][2] - windows[0][0], windows[0][3] - windows[0][1]].map(f64::from);
        let shot =
            Shot { sight: film.wish.sight.clone(), overlays: film.wish.overlays.clone(), ..Shot::new(film.size) };
        let first = self.at(&mut film.moments[chosen[0]], |host| host.compose(&shot))?;
        let Grid { columns, cell } = grid(chosen.len(), window);
        let zoom = fitting(&first, f64::from(cell[0]) / window[0]);
        let cell = window.map(|side| ((side * zoom).round() as u32).max(1));
        let mut cells = Vec::new();
        let mut frames = Vec::new();
        for i in &chosen {
            let moment = &mut film.moments[*i];
            let shot = Shot { part: Some(part(windows[*i], cell, zoom, film.size)), ..shot.clone() };
            let picture = self.at(moment, |host| host.take(&shot))?;
            let seconds = moment.after as f64 * Tick::DT;
            let said = film.wish.says.iter().find(|(tick, _)| *tick == moment.tick);
            let late = |tick| format!("tick {tick}  +{seconds:.2} s");
            cells.push((picture, said.map_or_else(|| late(moment.tick), |(tick, text)| format!("{tick}  {text}"))));
            frames.push((moment.tick, moment.after));
        }
        let picture = together(&cells, columns, self.composer.fonts()?)?;
        let [left, top, right, bottom] = windows[0];
        let same = !film.wish.whole && windows.iter().all(|one| *one == windows[0]);
        let crop = same.then(|| [left, top, right - left, bottom - top].map(|v| v.round() as u32));
        let named = film.wish.around.is_some() && shows != WHOLE;
        let windows = film.moments.iter().map(|one| one.after).zip(windows).filter(|_| named).collect();
        let (ticks, framed, wish) = (film.ticks, film.framed, film.wish);
        Ok(Strip { picture, frames, ticks, shows, crop, note, framed, wish, windows })
    }

    /// Look at a moment as if it were now.
    fn at<T>(&mut self, moment: &mut Moment<G>, look: impl FnOnce(&mut Self) -> T) -> T {
        std::mem::swap(&mut moment.session, &mut self.session);
        let seen = self.look_only(look);
        std::mem::swap(&mut moment.session, &mut self.session);
        seen
    }

    /// What somebody has asked for. `+4` counts from the present tick.
    pub(crate) fn filming(&self, args: &Value) -> Result<Filming> {
        let whole = |value: &Value| value.as_u64().filter(|number| *number > 0);
        let pick = match (&args["at"], &args["every"], &args["frames"]) {
            (Value::Array(ticks), ..) => {
                let now = self.session.tick.0;
                let read = |tick: &Value| match tick.as_str().and_then(|text| text.strip_prefix('+')) {
                    Some(after) => after.parse::<u64>().ok().map(|after| now + after),
                    None => tick.as_u64(),
                };
                let ticks: Option<Vec<u64>> = ticks.iter().map(read).collect();
                let ticks = ticks.filter(|ticks| !ticks.is_empty()).ok_or_else(|| {
                    Fault::new("`at` is a list of ticks").fix("such as `--at 1362,1370`, or `--at +4,+12` from here")
                })?;
                if ticks.len() > MOST {
                    return Err(Fault::new(format!("a strip has {MOST} pictures at most, not {}", ticks.len())));
                }
                Pick::At(ticks)
            }
            (_, every, _) if !every.is_null() => {
                Pick::Every(whole(every).ok_or_else(|| Fault::new("`every` is a number of ticks from 1"))?)
            }
            (_, _, Value::Null) => Pick::Most(FRAMES),
            (_, _, frames) => match whole(frames).map(|frames| frames as usize) {
                Some(frames) if frames <= MOST => Pick::Most(frames),
                _ => return Err(Fault::new(format!("`frames` is a number from 1 to {MOST}, not {frames}"))),
            },
        };
        let names =
            |list: &Value| list.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
        let sight = Sight::parse_optional(&args["view"], self.session.world())?;
        if let Sight::Alone(what) = &sight {
            return Err(only_drawn(what));
        }
        Ok(Filming {
            sight,
            overlays: names(&args["overlays"]),
            around: args["around"].as_str().map(str::to_owned),
            whole: args["whole"] == true,
            pick,
            ticks: args["ticks"].as_u64().unwrap_or(0),
            says: Vec::new(),
        })
    }

    /// `film`: begin, or end that and write the strip. With `last` it is about the ticks that have passed already.
    pub(crate) fn film_verb(&mut self, args: &Value) -> Result<Value> {
        const NAMES: [&str; 13] = [
            "start", "stop", "file", "view", "overlays", "around", "whole", "frames", "every", "at", "ticks", "last",
            "clip",
        ];
        known(args, "film", &NAMES)?;
        if args["start"] == true {
            self.can_draw()?;
            let wish = self.filming(args)?;
            self.film(wish)?;
            if self.history.is_none() && args["clip"] == true {
                self.remember();
            }
            return Ok(json!({"filming": true}));
        }
        if args["stop"] == true {
            self.film = None;
            return Ok(json!({"filming": false}));
        }
        let Some(file) = args["file"].as_str() else {
            let ticks = self.film.as_ref().map(|film| film.ticks);
            return Ok(json!({"filming": ticks.is_some(), "ticks": ticks}));
        };
        self.can_draw()?;
        let (strip, pressed) = match args["last"].as_u64() {
            Some(ticks) => {
                self.film_last(ticks, &mut |host| host.filming(args)).map(|(one, told)| (one, Some(told)))?
            }
            None => (self.filmed()?, None),
        };
        crate::picture::encode_small(&strip.picture, Path::new(file))?;
        let (first, last) = (strip.frames[0], strip.frames[strip.frames.len() - 1]);
        let mut text =
            format!("{} of {} ticks, {} to {}, {}", strip.frames.len(), strip.ticks + 1, first.0, last.0, strip.shows);
        if let Some([x, y, w, h]) = strip.crop.filter(|_| strip.shows != WHOLE) {
            text = format!("{text}, --crop {x},{y},{w},{h}");
        }
        if !strip.note.is_empty() {
            text = format!("{text}; {}", strip.note);
        }
        if let Some(pressed) = &pressed {
            text = format!("{text}\n{pressed}");
        }
        let frames: Vec<Value> = strip.frames.iter().map(|(tick, _)| (*tick).into()).collect();
        let mut value = json!({"text": text, "frames": frames, "ticks": strip.ticks});
        if let Some(crop) = strip.crop {
            value["crop"] = json!(crop);
        }
        if let Some(pressed) = pressed {
            value["pressed"] = pressed.into();
        }
        if let Some(framed) = &strip.framed {
            value["frame"] = framed.clone();
        }
        if args["clip"].is_object() {
            // The strip is there all the same.
            value["clip"] = self
                .clip(&strip, &args["clip"])
                .unwrap_or_else(|fault| json!({"cause": fault.cause, "fix": fault.fix}));
        }
        Ok(value)
    }
}

impl<G: Game> Film<G> {
    /// Which part of the picture each moment shows, all equally large, and what to call it.
    fn windows(&mut self, host: &mut Host<G>) -> Result<(Vec<Bounds>, String)> {
        let (size, count) = (self.size, self.moments.len());
        let whole = [0., 0., size[0] as f32, size[1] as f32];
        let all = |bounds: Bounds, shows: &str| Ok((vec![bounds; count], shows.to_owned()));
        if self.wish.whole {
            return all(whole, WHOLE);
        }
        let boxes: Vec<Option<Bounds>> = self.moments.iter().map(|one| one.who.map(|(_, bounds)| bounds)).collect();
        let union = boxes.iter().flatten().copied().reduce(join);
        let name = self.moments.iter().find_map(|one| Some(one.session.world()?.label(one.who?.0)));
        let around = format!("around {}", self.wish.around.clone().or(name).unwrap_or_default());
        let area = |b: Bounds| (b[2] - b[0]) * (b[3] - b[1]);
        if self.wish.around.is_none() {
            let page = self.turns_a_page(host)?;
            if page || union.is_none() || self.is_still() {
                let mut seen = if page { None } else { self.changes() };
                if seen.is_none() && count > 1 {
                    // Nothing in the scene, or not only there.
                    for moment in &mut self.moments {
                        (moment.small, ..) = host.at(moment, |host| look(host, &self.wish, self.zoom, false))?;
                    }
                    seen = self.changes();
                }
                let Some(seen) = seen else { return all(whole, WHOLE) };
                let bounds = seen.bounds();
                // Coins that turn everywhere are nothing against the one who jumps.
                let near = union.filter(|_| !page).and_then(|union| seen.near(union)).map(|near| near.bounds());
                if let Some(near) = near.filter(|near| area(*near) * 3. < area(bounds)) {
                    return all(grown(near, 0.1, size), &around);
                }
                let share = area(bounds) / area(whole);
                if share < 0.5 || page || union.is_none() {
                    return if share > 0.7 { all(whole, WHOLE) } else { all(grown(bounds, 0.06, size), MOVES) };
                }
            }
        }
        let (Some(union), Some(first)) = (union, boxes.iter().flatten().next()) else { return all(whole, WHOLE) };
        // One place for all shows best how it moves. Only if it goes far the picture goes with it.
        let long = |b: Bounds| (b[2] - b[0]).max(b[3] - b[1]);
        let most = boxes.iter().flatten().map(|b| long(*b)).fold(0., f32::max);
        if long(union) < most * 1.8 {
            return all(grown(union, 0.2, size), &around);
        }
        let mut last = *first;
        let windows = boxes.iter().map(|bounds| {
            last = bounds.unwrap_or(last);
            let half = most * 0.7;
            let (x, y) = ((last[0] + last[2]) * 0.5, (last[1] + last[3]) * 0.5);
            grown([x - half, y - half, x + half, y + half], 0., size)
        });
        Ok((windows.collect(), around))
    }

    fn changes(&self) -> Option<Changes> {
        Changes::of(&self.moments.iter().map(|one| &one.small).collect::<Vec<_>>())
    }
    /// Whether the camera stays where it is.
    fn is_still(&self) -> bool {
        let first = &self.moments[0];
        let size = [first.small.pixels.width, first.small.pixels.height];
        self.moments.iter().all(|one| moved(&first.view, &one.view, size) < 0.04)
    }
    /// Whether a page of the interface opens or goes, or somebody goes through one.
    fn turns_a_page(&mut self, host: &mut Host<G>) -> Result<bool> {
        if self.wish.sight != Sight::Game {
            return Ok(false);
        }
        let last = self.moments.len() - 1;
        let mut before = None;
        // One that is there for a moment is none.
        for i in (0..last).step_by(last.div_ceil(12).max(1)).chain([last]) {
            let now = host.at(&mut self.moments[i], |host| page(host))?;
            if before.replace(now.clone()).is_some_and(|before| before != now) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests;
