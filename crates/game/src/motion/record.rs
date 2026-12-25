//! Looks at every picture that a fast screen would show, without drawing it, and keeps where everything is.
use super::answer::Answers;
use super::{Answer, Watching};
use crate::controls::Controls;
use crate::game::Game;
use crate::host::Host;
use crate::look::{Camera, Hidden};
use crate::menu::Menu;
use crate::picture::{Composed, Composer, Shot};
use crate::session::Session;
use crate::stage::{Stage, around};
use crate::surface::Sway;
use crate::view::Eye;
use agentengine_animation::{Animator, Attached, Footing, footing};
use agentengine_canvas::Draw;
use agentengine_core::{Fault, Result, Tick, Transform2D, Transform3D, Vec2, Vec3};
use agentengine_sprite::{Camera2, Shape2, Sprite, Text2};
use agentengine_world::{Entity, Transform2, World};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::time::{Duration, Instant};

/// A picture at the end of its tick. A weight of exactly 1 would compute all poses anew.
const END: f64 = 1. - 1e-6;
/// So many things that move are followed, beside the figures.
const MOST: usize = 200;
/// So many ticks lie between two looks that cost more: at the ground below the feet, and on the graphics card.
const SELDOM: u64 = 6;
/// So long the graphics card may take altogether, so that the answer comes soon.
const PATIENCE: Duration = Duration::from_millis(2500);

/// Milliseconds. What took longer is measured once more, because other programs use this computer too.
const CALM: f64 = 4.;

/// From where a picture is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    Space(Eye),
    /// The middle, the pixels of one unit, and how far it is turned.
    Flat(Vec2, f64, f64),
    /// A game that draws on the canvas alone.
    None,
}

impl View {
    /// Where a place is in a picture of this size.
    pub fn on(&self, at: Vec3, size: Vec2) -> Option<[f64; 2]> {
        match self {
            Self::Space(eye) => eye.project(at, size).map(|at| [at.x(), at.y()]),
            Self::Flat(center, scale, degrees) => {
                let away = (Vec2::new(at.x, at.y) - *center).rotated(-degrees.to_radians());
                Some([size.x() * 0.5 + away.x() * scale, size.y() * 0.5 - away.y() * scale])
            }
            Self::None => Some([at.x(), at.y()]),
        }
    }
    /// The pixels of one unit there.
    pub fn scale(&self, at: Vec3, size: Vec2) -> f64 {
        match self {
            Self::Space(eye) => {
                let right = eye.place.basis.column(0).normalized();
                let (a, b) = (self.on(at, size), self.on(at + right, size));
                a.zip(b).map_or(0., |(a, b)| super::path::distance(&a, &b))
            }
            Self::Flat(_, scale, _) => *scale,
            Self::None => 1.,
        }
    }
}

/// What can be followed from picture to picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Id {
    Entity(Entity),
    /// What `Game::draw` draws itself: which kind of thing, and the how manieth.
    Drawn(&'static str, usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: Vec3,
    /// Where its front points.
    pub way: Vec3,
}

/// Where one thing was in all pictures that had it.
#[derive(Clone, Debug)]
pub struct Track {
    pub name: String,
    pub figure: bool,
    /// From its middle, which is what is measured, down to its feet.
    pub half: f64,
    spot: Vec3,
    /// Only when it has changed, because most things never move.
    places: Vec<(usize, Place)>,
    pub seen: Vec<Range<usize>>,
}

impl Track {
    pub fn moves(&self) -> bool {
        self.places.len() > 1
    }
    /// Its place in each of these pictures.
    pub fn at<'a>(
        &'a self,
        pictures: impl Iterator<Item = usize> + 'a,
    ) -> impl Iterator<Item = (usize, Option<Place>)> + 'a {
        let (mut next, mut run) = (0, 0);
        pictures.map(move |picture| {
            while self.places.get(next).is_some_and(|(from, _)| *from <= picture) {
                next += 1;
            }
            while self.seen.get(run).is_some_and(|run| run.end <= picture) {
                run += 1;
            }
            let there = self.seen.get(run).is_some_and(|run| run.contains(&picture));
            (picture, there.then(|| next.checked_sub(1).map(|i| self.places[i].1)).flatten())
        })
    }
}

/// How somebody walks, whatever kind of character it is.
#[derive(Clone, Copy, Debug)]
pub struct Walk {
    pub on_ground: bool,
    pub velocity: Vec3,
    pub up: Vec3,
    pub ground: Option<Entity>,
    pub flies: bool,
}

/// Whoever is in such a state of a figure does not stand on both feet, and what carries him decides how he moves.
const RESTS: [&str; 16] = [
    "sit", "sits", "sitting", "lie", "lies", "lying", "sleep", "sleeping", "hang", "hanging", "swim", "swimming",
    "ride", "riding", "drive", "driving",
];

/// A figure at the end of a tick.
#[derive(Clone, Debug)]
pub struct Stand {
    pub entity: Entity,
    pub root: Vec3,
    /// Where it looks.
    pub way: Vec3,
    pub walk: Option<Walk>,
    /// How far that on which it stands has carried it in this tick.
    pub carried: Vec3,
    pub state: String,
    /// It does not fade from one state to another.
    pub settled: bool,
    /// The parameter that the steps of this state follow, and what the game has told it.
    pub pace: Option<(String, f64)>,
    /// The graph that chooses its clips, or empty.
    pub graph: String,
    /// It sits, lies, hangs or swims.
    pub rests: bool,
    /// It adapts its feet to the ground.
    pub plants: bool,
    /// Two or four, or none.
    pub feet: Vec<Footing>,
    /// How far each sole is above what is drawn below it, looked at now and then.
    pub gaps: Option<Vec<f64>>,
}

/// One tick with its times in milliseconds.
#[derive(Clone, Debug, Default)]
pub struct Beat {
    pub tick: u64,
    /// The picture at the end of it.
    pub picture: usize,
    /// Somebody has changed the state before it.
    pub broken: bool,
    pub cuts: BTreeSet<Entity>,
    /// The mouse has moved.
    pub turned: bool,
    /// The camera shakes because the game wants it.
    pub shakes: bool,
    /// The world stands still for a blow, see [`Step::freeze`](crate::Step::freeze).
    pub halts: bool,
    /// What the game has told in it.
    pub told: Vec<String>,
    /// The entity whose camera it is, if `draw` has not put another one in its place.
    pub camera: Option<Entity>,
    pub stands: Vec<Stand>,
    pub step: f64,
    pub scene: f64,
    pub card: Option<f64>,
    /// Another view of the same moment, drawn once more.
    pub again: Option<View>,
}

/// All that was seen.
#[derive(Clone, Debug, Default)]
pub struct Log {
    pub size: [u32; 2],
    pub rate: u32,
    pub views: Vec<View>,
    pub seconds: Vec<f64>,
    pub ticks: Vec<u64>,
    pub tracks: BTreeMap<Id, Track>,
    /// Who stood where before the first tick.
    pub start: Vec<Stand>,
    pub beats: Vec<Beat>,
    pub answers: Vec<Answer>,
    /// Every key with the last tick before it.
    pub pressed: Vec<(String, u64)>,
    /// The same work took very different times, so something else keeps the computer busy.
    pub busy: bool,
    /// Whom the camera of a flat world follows.
    pub follows: Option<Entity>,
}

/// Takes notes while the game goes on. See [`Host::step`].
pub struct Watch<G: Game> {
    options: Watching,
    /// What the session had before.
    smooth: bool,
    log: Log,
    answers: Answers<G>,
    again: Option<Again<G>>,
    edits: u32,
    /// Moves in the entities that are followed anyway.
    skipped: BTreeSet<Entity>,
    moving: usize,
    card: Duration,
    fault: Option<Fault>,
    begun: Instant,
}

/// The game as it was at a tick, and all that the player did since then: enough to play it once more.
struct Again<G: Game> {
    session: Session<G>,
    first: usize,
    hands: Vec<(Controls, Vec<G::Command>)>,
}

fn milliseconds(time: Duration) -> f64 {
    time.as_secs_f64() * 1e3
}

/// The camera with the highest priority.
pub fn lens(world: &World) -> Option<Entity> {
    let mut best: Option<(Entity, i32)> = None;
    for (entity, camera) in world.all::<Camera>() {
        if best.is_none_or(|(_, priority)| camera.priority > priority) && !world.has::<Hidden>(entity) {
            best = Some((entity, camera.priority));
        }
    }
    best.map(|(entity, _)| entity)
}

pub fn walk(world: &World, entity: Entity) -> Option<Walk> {
    #[cfg(feature = "physics")]
    if let Some(one) = world.get::<crate::physics::Character>(entity) {
        return Some(Walk {
            on_ground: one.on_ground,
            velocity: one.velocity,
            up: one.up,
            ground: one.ground,
            flies: one.gravity_scale == 0.,
        });
    }
    #[cfg(feature = "physics-flat")]
    if let Some(one) = world.get::<crate::physics::Character2>(entity) {
        return Some(Walk {
            on_ground: one.on_ground,
            velocity: Vec3::new(one.velocity.x, one.velocity.y, 0.),
            up: Vec3::new(one.up.x, one.up.y, 0.),
            ground: one.ground,
            flies: one.gravity_scale == 0.,
        });
    }
    let _ = (world, entity);
    None
}

/// Hands that hang on a camera. They have a figure, but no feet that anybody sees and no way of their own.
fn is_before_the_eye(world: &World, entity: Entity) -> bool {
    std::iter::successors(world.parent(entity), |one| world.parent(*one)).any(|one| world.has::<Camera>(one))
}

/// The entities that somebody would call a figure, each with the one whose character it is.
pub fn figures(world: &World) -> Vec<(Entity, Entity)> {
    let mut all: Vec<(Entity, Entity)> = Vec::new();
    for (entity, _) in world.all::<Animator>().filter(|(entity, _)| !is_before_the_eye(world, *entity)) {
        let above = world.parent(entity).filter(|parent| walk(world, *parent).is_some());
        all.push((entity, if walk(world, entity).is_some() { entity } else { above.unwrap_or(entity) }));
    }
    let mut add = |entity: Entity| {
        if !all.iter().any(|(own, walks)| *own == entity || *walks == entity) {
            all.push((entity, entity));
        }
    };
    #[cfg(feature = "physics")]
    world.all::<crate::physics::Character>().for_each(|(entity, _)| add(entity));
    #[cfg(feature = "physics-flat")]
    world.all::<crate::physics::Character2>().for_each(|(entity, _)| add(entity));
    let _ = &mut add;
    all
}

pub fn flat_place(session: &Session<impl Game>, world: &World, entity: Entity, weight: f64) -> Transform2D {
    let mut place = session.places.flat(world, entity, weight).matrix();
    let mut above = world.parent(entity);
    while let Some(parent) = above {
        place = session.places.flat(world, parent, weight).matrix() * place;
        above = world.parent(parent);
    }
    place
}

/// Where the ground is that can be seen below a point, looked for from `up` above it to `down` below.
pub fn ground(stage: &Stage, at: Vec3, up: f64, down: f64, without: &dyn Fn(Entity) -> bool) -> Option<f64> {
    let near: Vec<bool> = stage
        .items
        .iter()
        .map(|item| {
            let (all, reach) = (item.around().grow(0.01), Vec3::UP * up);
            let inside = at.x >= all.position.x && at.z >= all.position.z && at.x <= all.end().x && at.z <= all.end().z;
            inside && all.position.y <= (at + reach).y && all.end().y >= at.y - down as f32 && !without(item.entity)
        })
        .collect();
    if !near.contains(&true) {
        return None;
    }
    let from = at + Vec3::UP * up;
    let mut best: Option<f64> = None;
    for shell in stage.surfaces().into_iter().filter(|shell| near[shell.owner]) {
        let get = |i: u32| shell.points.get(i as usize).map(|point| shell.place * *point).unwrap_or_default();
        let mut triangle = |a: Vec3, b: Vec3, c: Vec3| {
            // Seen from above it is a triangle in the plane.
            let (e, f, to) = (b - a, c - a, from - a);
            let area = e.x() * f.z() - e.z() * f.x();
            if area.abs() < 1e-9 {
                return;
            }
            let (u, v) = ((to.x() * f.z() - to.z() * f.x()) / area, (e.x() * to.z() - e.z() * to.x()) / area);
            if u >= 0. && v >= 0. && u + v <= 1. {
                let height = a.y() + e.y() * u + f.y() * v;
                if height <= from.y() && height >= at.y() - down && best.is_none_or(|best| height > best) {
                    best = Some(height);
                }
            }
        };
        if shell.surface.indices.is_empty() {
            let points: Vec<Vec3> = shell.points.iter().map(|point| shell.place * *point).collect();
            points.as_chunks::<3>().0.iter().for_each(|[a, b, c]| triangle(*a, *b, *c));
        } else {
            shell.surface.indices.as_chunks::<3>().0.iter().for_each(|[a, b, c]| triangle(get(*a), get(*b), get(*c)));
        }
    }
    best
}

/// The things that a game draws itself, each at a point of the canvas.
fn drawn(picture: &Composed) -> Vec<(Id, Vec2)> {
    let (mut place, mut counts) = (Transform2D::IDENTITY, BTreeMap::<&'static str, usize>::new());
    let mut all = Vec::new();
    let canvas = &picture.canvas;
    for command in &canvas.commands[..picture.own.min(canvas.commands.len())] {
        let (kind, at) = match command {
            Draw::Transform(own) => {
                place = *own;
                continue;
            }
            Draw::Rect { rect, .. } | Draw::Style { rect, .. } => ("rectangle", rect.get_center()),
            Draw::Image { rect, .. } => ("image", rect.get_center()),
            Draw::Circle { center, .. } | Draw::Arc { center, .. } => ("circle", *center),
            Draw::Polygon { points, .. } => {
                let points = &canvas.points[points.clone()];
                ("shape", points.iter().fold(Vec2::ZERO, |sum, at| sum + *at) / points.len().max(1) as f64)
            }
            Draw::Mesh { transform, .. } => ("shape", transform.origin),
            _ => continue,
        };
        let count = counts.entry(kind).or_default();
        *count += 1;
        all.push((Id::Drawn(kind, *count), picture.place * (place * at)));
    }
    all
}

impl<G: Game> Watch<G> {
    pub fn new(host: &mut Host<G>, options: Watching) -> Result<Self> {
        let size = host.session.settings.size;
        let log = Log { size, rate: options.rate, ..Log::default() };
        let smooth = std::mem::replace(&mut host.session.smooth, true);
        let mut watch = Self {
            options,
            smooth,
            log,
            answers: Answers::new(&host.session),
            again: None,
            edits: host.session.edits,
            skipped: BTreeSet::new(),
            moving: 0,
            card: Duration::ZERO,
            fault: None,
            begun: Instant::now(),
        };
        // The first picture loads models and compiles shaders, which a window does before anything moves.
        let shot = watch.shot(END);
        let warm = watch.timed(host, &shot).map(|(_, picture)| {
            watch.log.start = host.session.world().map_or_else(Vec::new, |world| watch.stands(host, world, false));
            // Without a graphics card all the rest can still be told.
            watch.options.card = watch.options.card && watch.draw(host, picture).is_ok();
        });
        if let Err(fault) = warm {
            host.session.smooth = smooth;
            return Err(fault);
        }
        (watch.card, watch.begun) = (Duration::ZERO, Instant::now());
        Ok(watch)
    }

    /// Give the session back as it was.
    pub fn end(mut self, host: &mut Host<G>) -> Result<Log> {
        host.session.smooth = self.smooth;
        self.play_again();
        let mut log = self.log;
        (log.answers, log.pressed) = self.answers.done();
        match self.fault {
            Some(fault) => Err(fault),
            None => Ok(log),
        }
    }

    /// A tick or a picture that was slow counts as slow only if it is so again in the same situation.
    fn play_again(&mut self) {
        let Some(Again { mut session, first, hands }) = self.again.take() else { return };
        let slow = |beat: &Beat| beat.step > CALM || beat.scene > CALM;
        let Some(last) = self.log.beats.iter().rposition(slow).filter(|last| *last >= first) else { return };
        let started = Instant::now();
        // How often the second time was much shorter, and of how many.
        let (mut other, mut all) = (0, 0);
        let (mut composer, mut menu) = (Composer::new(session.base().library.clone()), Menu::default());
        let shot = self.shot(END);
        let mut look = |session: &mut Session<G>| -> Result<f64> {
            let began = Instant::now();
            menu.frame(session, composer.fonts()?, shot.size, false, false)?;
            composer.compose(session, &shot, &[(&menu, shot.size)])?;
            Ok(milliseconds(began.elapsed()))
        };
        // The first one reads and builds everything.
        if look(&mut session).is_err() {
            return;
        }
        for (beat, (controls, commands)) in self.log.beats[first..=last].iter_mut().zip(hands) {
            if started.elapsed() > PATIENCE {
                break;
            }
            let was_slow = slow(beat);
            let before = beat.step + beat.scene;
            session.take_over(controls, commands);
            let began = Instant::now();
            session.step();
            beat.step = beat.step.min(milliseconds(began.elapsed()));
            let Ok(scene) = look(&mut session) else { return };
            beat.scene = beat.scene.min(scene);
            if was_slow {
                all += 1;
                other += usize::from(beat.step + beat.scene < 0.6 * before);
            }
        }
        self.log.busy = other >= 3 && other * 3 > all;
    }

    fn shot(&self, weight: f64) -> Shot {
        Shot { weight, exact: false, ..Shot::new(self.log.size) }
    }

    /// As a window does it, with the interface, but nothing that the interface wants is done.
    fn timed(&self, host: &mut Host<G>, shot: &Shot) -> Result<(f64, Composed)> {
        let began = Instant::now();
        let picture = host.look_only(|host| host.compose(shot))?;
        Ok((milliseconds(began.elapsed()), picture))
    }

    /// How long the graphics card has to do with a picture, and the processor to tell it.
    fn draw(&mut self, host: &mut Host<G>, picture: Composed) -> Result<f64> {
        let began = Instant::now();
        let recorded = host.paint(picture)?;
        let times = host.painter()?.times();
        let whole = times.iter().find(|(name, _)| name == "whole").map(|(_, time)| *time);
        self.card += began.elapsed();
        Ok(milliseconds(recorded + whole.unwrap_or_default()))
    }

    /// Before a tick: what the player does now for the first time.
    pub fn before(&mut self, session: &mut Session<G>) {
        if self.fault.is_some() {
            return;
        }
        self.answers.before(session, self.log.size);
        if self.again.is_none() || self.edits != session.edits {
            let first = self.log.beats.len();
            self.again = session.copy().ok().map(|session| Again { session, first, hands: Vec::new() });
        }
        if let Some(again) = &mut self.again {
            again.hands.push((session.controls.clone(), session.waiting().to_vec()));
        }
    }

    /// After it: all pictures up to the next one.
    pub fn after(&mut self, host: &mut Host<G>, step: Duration) {
        if self.fault.is_some() || host.session.broken.is_some() {
            return;
        }
        if let Err(fault) = self.look(host, milliseconds(step)) {
            self.fault = Some(fault);
        }
    }

    fn look(&mut self, host: &mut Host<G>, step: f64) -> Result<()> {
        // A window adds its own time to the clock of the interface. Without one it is that of the ticks.
        if !self.smooth {
            host.menu.clock += Tick::DT;
        }
        let passed = self.log.beats.len() as u64;
        // The pictures of the faster screen that come before the next tick. It began half a picture before the first.
        let rate = u64::from(self.log.rate);
        let first = (passed * rate + 30).div_euclid(60);
        for number in first.. {
            let ticks = (number as f64 + 0.5) * 60. / rate as f64 - passed as f64;
            if ticks >= 1. - 1e-9 {
                break;
            }
            if ticks < 0. {
                continue;
            }
            let shot = self.shot(ticks);
            let picture = host.composer.compose(&host.session, &shot, &[])?;
            self.keep(host, &picture, (passed as f64 + ticks) * Tick::DT);
        }
        let shot = self.shot(END);
        let (scene, picture) = self.timed(host, &shot)?;
        self.keep(host, &picture, (passed + 1) as f64 * Tick::DT);

        let session = &host.session;
        let mut beat = Beat {
            tick: session.tick.0,
            picture: self.log.views.len() - 1,
            broken: std::mem::replace(&mut self.edits, session.edits) != session.edits,
            cuts: self.cuts(session),
            turned: session.controls.turning(),
            told: session.told_last(),
            step,
            scene,
            ..Beat::default()
        };
        if let Some(world) = session.world() {
            beat.stands = self.stands(host, world, passed.is_multiple_of(SELDOM));
            let own = lens(world).filter(|lens| {
                let place = session.places.global(world, *lens, END);
                matches!(self.log.views[beat.picture], View::Space(eye) if eye.place == place)
            });
            let flat = world.all::<Camera2>().find(|(_, camera)| camera.active);
            beat.halts = crate::freeze::left(world) > 0;
            beat.shakes = flat.is_some_and(|(_, camera)| camera.trauma > 0.);
            self.log.follows = flat.and_then(|(_, camera)| camera.follow).or(self.log.follows);
            beat.camera = own.or(flat.map(|(entity, _)| entity).filter(|_| picture.look.is_some()));
        }
        // Whoever keeps something from picture to picture shows another one now.
        let count = self.log.views.len();
        if passed.is_multiple_of(3) && count > 1 && self.log.views[count - 2] != self.log.views[count - 1] {
            let again = host.composer.compose(&host.session, &shot, &[])?;
            beat.again = Some(view(&again));
        }
        let slowest = self.log.beats.iter().all(|beat| beat.scene < scene);
        if self.options.card && self.card < PATIENCE && (passed.is_multiple_of(SELDOM) || slowest) {
            let mut card = self.draw(host, picture)?;
            // A card that has rested is slow at first, and others use it too.
            for _ in 0..2 {
                if card > CALM && self.card < PATIENCE {
                    let picture = host.composer.compose(&host.session, &shot, &[])?;
                    card = card.min(self.draw(host, picture)?);
                }
            }
            beat.card = Some(card);
        }
        self.log.beats.push(beat);
        self.answers.after(&mut host.session)
    }

    /// What was put somewhere else, with all that hangs on it.
    fn cuts(&self, session: &Session<G>) -> BTreeSet<Entity> {
        let mut all: BTreeSet<Entity> = session.cuts.iter().copied().collect();
        if let Some(world) = session.world().filter(|_| !all.is_empty()) {
            for id in self.log.tracks.keys() {
                let mut one = if let Id::Entity(entity) = id { Some(*entity) } else { None };
                while let Some(own) = one {
                    if session.cuts.contains(&own) {
                        all.extend(if let Id::Entity(entity) = id { Some(*entity) } else { None });
                        break;
                    }
                    one = world.parent(own);
                }
            }
        }
        all
    }

    /// Where everything is in a picture.
    fn keep(&mut self, host: &Host<G>, picture: &Composed, seconds: f64) {
        let (number, session) = (self.log.views.len(), &host.session);
        self.log.views.push(view(picture));
        self.log.seconds.push(seconds);
        self.log.ticks.push(session.tick.0);
        let own = picture.look.is_none() && picture.eye.is_none();
        if own {
            let flat = matches!(self.log.views[number], View::Flat(..)).then_some(picture.flat).flatten();
            let back = picture.place.affine_inverse();
            for (id, at) in drawn(picture) {
                let at = flat.map_or(at, |flat| flat.to_world(back * at));
                let Id::Drawn(kind, which) = id else { continue };
                let place = Place { at: Vec3::new(at.x, at.y, 0.), way: Vec3::RIGHT };
                self.follow(number, id, place, || (format!("{kind} {which} of draw"), false, Vec3::ZERO, 0.));
            }
        }
        let Some(world) = session.world() else { return };
        let figures = figures(world);
        let stage = &host.composer.stage;
        let weight = picture.weight;
        for (entity, walks) in figures.iter().filter(|(entity, _)| !world.has::<Hidden>(*entity)) {
            let (entity, walks) = (*entity, *walks);
            let place = if world.has::<Transform2>(entity) {
                space(flat_place(session, world, entity, weight))
            } else {
                session.places.global(world, entity, weight)
            };
            let known = self.log.tracks.get(&Id::Entity(entity)).map(|track| track.spot);
            let is_flat = world.has::<Transform2>(entity);
            let bounds = || match is_flat {
                true => flat_height(world, entity),
                false => height(stage, world, entity),
            };
            let height = if known.is_none() { bounds() } else { 0. };
            let spot = known.unwrap_or(Vec3::UP * (if is_flat { 0. } else { height * 0.5 }));
            let way = if is_flat { place.basis.column(0) } else { place.basis * Vec3::FORWARD };
            let seen = Place { at: place * spot, way: way.normalized() };
            self.follow(number, Id::Entity(entity), seen, || (world.label(walks), true, spot, height * 0.5));
        }
        // What a figure consists of moves with its body, and so does what it carries. What hangs on the camera, such as
        // the hands of whoever looks through its own eyes, is nobody whom the camera follows.
        let is_part = |entity: Entity| {
            let mut one = Some(entity);
            while let Some(own) = one {
                let figure = figures.iter().any(|(a, b)| *a == own || *b == own);
                if figure || world.has::<Attached>(own) || world.has::<Camera>(own) {
                    return true;
                }
                one = world.parent(own);
            }
            false
        };
        if picture.eye.is_some() {
            for item in &stage.items {
                let id = Id::Entity(item.entity);
                if self.skipped.contains(&item.entity) {
                    continue;
                }
                let known = self.log.tracks.get(&id).filter(|track| !track.figure).map(|track| track.spot);
                if known.is_none() && (item.flat || is_part(item.entity)) {
                    self.skipped.insert(item.entity);
                    continue;
                }
                let spot = known.unwrap_or_else(|| item.bounds.get_center());
                let place = Place { at: item.place * spot, way: (item.place.basis * Vec3::FORWARD).normalized() };
                let half = item.around().size.y() * 0.5;
                self.follow(number, id, place, || (world.label(item.entity), false, spot, half));
            }
        }
        if picture.look.is_some() {
            for (entity, _) in world.all::<Transform2>() {
                let shown = world.has::<Sprite>(entity) || world.has::<Shape2>(entity) || world.has::<Text2>(entity);
                if !shown || self.skipped.contains(&entity) {
                    continue;
                }
                let known = self.log.tracks.contains_key(&Id::Entity(entity));
                if !known && is_part(entity) || world.has::<Hidden>(entity) {
                    self.skipped.insert(entity);
                    continue;
                }
                let place = flat_place(session, world, entity, weight);
                let at = Place { at: Vec3::new(place.origin.x, place.origin.y, 0.), way: space(place).basis.column(0) };
                let half = || flat_height(world, entity) * 0.5;
                self.follow(number, Id::Entity(entity), at, || (world.label(entity), false, Vec3::ZERO, half()));
            }
        }
    }

    /// `known` tells its name, whether it is a figure, where on it is looked, and half of its height.
    fn follow(&mut self, picture: usize, id: Id, place: Place, known: impl FnOnce() -> (String, bool, Vec3, f64)) {
        let (track, last) = match self.log.tracks.entry(id) {
            std::collections::btree_map::Entry::Occupied(old) => (old.into_mut(), true),
            std::collections::btree_map::Entry::Vacant(new) => {
                let (name, figure, spot, half) = known();
                (new.insert(Track { name, figure, half, spot, places: Vec::new(), seen: Vec::new() }), false)
            }
        };
        if !track.figure && track.places.len() == 1 && track.places[0].1 != place {
            if self.moving >= MOST {
                // It keeps its first place, and nothing is said about it.
                return;
            }
            self.moving += 1;
        }
        // Pictures at the end of a tick and between them are two kinds, so one that is left out counts as gone.
        match track.seen.last_mut().filter(|run| last && run.end == picture) {
            Some(run) => run.end = picture + 1,
            None => track.seen.push(picture..picture + 1),
        }
        if track.places.last().is_none_or(|(_, old)| *old != place) {
            track.places.push((picture, place));
        }
    }

    fn stands(&self, host: &Host<G>, world: &World, closely: bool) -> Vec<Stand> {
        let session = &host.session;
        let library = host.composer.library.figures();
        let all = figures(world);
        let one = |(entity, walks): &(Entity, Entity)| {
            let is_flat = world.has::<Transform2>(*entity);
            let place = match is_flat {
                true => space(flat_place(session, world, *entity, 1.)),
                false => session.places.global(world, *entity, 1.),
            };
            let walk = walk(world, *walks);
            let carried = walk.and_then(|walk| walk.ground).map_or(Vec3::ZERO, |ground| {
                let at = |weight: f64| match is_flat {
                    true => space(flat_place(session, world, ground, weight)),
                    false => session.places.global(world, ground, weight),
                };
                let (now, before) = (at(1.), at(0.));
                if now == before { Vec3::ZERO } else { place.origin - before * (now.affine_inverse() * place.origin) }
            });
            let mut stand = Stand {
                entity: *entity,
                root: place.origin,
                way: (place.basis * Vec3::FORWARD).normalized(),
                walk,
                carried,
                state: String::new(),
                settled: true,
                pace: None,
                graph: String::new(),
                rests: false,
                plants: world.has::<agentengine_animation::Feet>(*entity),
                feet: Vec::new(),
                gaps: None,
            };
            let Some(animator) = world.get::<Animator>(*entity) else { return stand };
            stand.state = animator.playing.last().map_or(&animator.state, |playing| &playing.state).clone();
            stand.settled = animator.playing.len() < 2;
            stand.graph.clone_from(&animator.graph);
            // Who falls, lies, gets up, climbs out of the ground or strikes with a step does not stand on both feet, and
            // who sits or hangs does not either.
            let mut stands = !animator.down && !animator.playing.last().is_some_and(|playing| playing.once);
            stand.rests = crate::critic::says(&stand.state, &RESTS);
            stands &= !stand.rests;
            if let Some(graph) = library.graph(&animator.graph) {
                stands &= graph.states.get(&stand.state).is_none_or(|state| !state.once && !state.stays);
                let told = |name: &String| {
                    let value = animator.parameters.get(name).map(agentengine_reflect::Reflect::to_value);
                    value.and_then(|value| value.as_f64()).unwrap_or(0.)
                };
                // Two are the parts of the way to the side and ahead.
                let names = graph.states.get(&stand.state).map_or(&[][..], |state| &state.pace.0);
                stand.pace = match names {
                    [] => None,
                    [one] if one.is_empty() => None,
                    [one] => Some((one.clone(), told(one))),
                    more => Some((more.join("`, `"), more.iter().map(|name| told(name).powi(2)).sum::<f64>().sqrt())),
                };
            }
            // Who is hidden, such as somebody whose eyes the camera is, still jumps, but nobody sees the feet.
            let pose = session.poses.pose(*entity, 1.).filter(|_| !world.has::<Hidden>(*entity));
            let legs = world.get::<crate::animation::Build>(*entity).map_or(1., |build| build.legs);
            let feet = library.rig(&animator.model).zip(pose);
            stand.feet = feet.map(|(rig, pose)| footing(rig, legs, &pose, &place)).unwrap_or_default();
            if closely && stands && !stand.feet.is_empty() && walk.is_none_or(|walk| walk.on_ground) {
                // Nobody stands on water, or on grass that the wind moves.
                let own = |other: Entity| {
                    let mut one = Some(other);
                    while let Some(at) = one {
                        let soft = world.has::<Sway>(at) || world.has::<crate::Water>(at);
                        if at == *entity || at == *walks || soft || world.has::<Attached>(at) {
                            return true;
                        }
                        one = world.parent(at);
                    }
                    false
                };
                let gaps = stand.feet.iter().map(|foot| {
                    let below = ground(&host.composer.stage, foot.sole, 0.5, 0.5, &own);
                    below.map(|below| foot.sole.y() - below)
                });
                stand.gaps = gaps.collect();
            }
            stand
        };
        all.iter().map(one).collect()
    }
}

pub fn view(picture: &Composed) -> View {
    let width = f64::from(picture.size[0]);
    match (&picture.eye, picture.look, picture.flat) {
        (Some(eye), ..) => View::Space(*eye),
        (None, Some(look), _) => View::Flat(look.center, f64::from(look.scale), f64::from(look.degrees)),
        (None, None, Some(flat)) => {
            let back = picture.place.affine_inverse();
            let middle = Vec2::new(width as f32, picture.size[1] as f32) * 0.5;
            View::Flat(flat.to_world(back * middle), flat.scale * picture.place.x.x(), 0.)
        }
        _ => View::None,
    }
}

/// A place in the plane as one in space.
pub fn space(place: Transform2D) -> Transform3D {
    let long = |v: Vec2| Vec3::new(v.x, v.y, 0.);
    let mut whole = Transform3D::IDENTITY;
    whole.basis.set_column(0, long(place.x));
    whole.basis.set_column(1, long(place.y));
    whole.origin = long(place.origin);
    whole
}

/// How high the things are that belong to an entity.
pub fn height(stage: &Stage, world: &World, entity: Entity) -> f64 {
    let below = |mut one: Entity| loop {
        if one == entity {
            return true;
        }
        match world.parent(one) {
            Some(parent) => one = parent,
            None => return false,
        }
    };
    let own = stage.items.iter().filter(|item| below(item.entity) && !world.has::<Attached>(item.entity));
    let all = own.map(|item| around(item.place, item.bounds)).reduce(|a, b| a.merge(b));
    all.map_or(1.8, |all| all.size.y().max(0.05))
}

pub fn flat_height(world: &World, entity: Entity) -> f64 {
    #[cfg(feature = "physics-flat")]
    if let Some(collider) = world.get::<crate::physics::Collider2>(entity) {
        use crate::physics::Shape2::{Ball, Box, Capsule};
        match &collider.shape {
            Box { size } => return size.y(),
            Ball { radius } => return 2. * f64::from(*radius),
            Capsule { radius, height } => return f64::from(height.max(2. * radius)),
            _ => {}
        }
    }
    let _ = (world, entity);
    1.
}
