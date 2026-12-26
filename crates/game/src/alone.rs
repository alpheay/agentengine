//! One thing of the game alone on a plain ground: an effect over its life, a prefab, a model or a material. It stands in a small
//! world of its own, so whoever looks at it changes nothing in the game.
use crate::game::{Game, Settings, Start, Step};
use crate::host::Host;
use crate::look::{Camera, Material, Mesh, Mood, Sky, Smoothing};
use crate::picture::{Pixels, Shot};
use crate::plane;
use crate::session::Session;
use crate::stage::has_scene;
use crate::view::{self, Eye, Sight, moment};
use agentengine_assets::Model;
use agentengine_core::{Aabb, Basis, Color, Fault, Result, Tick, Vec2, Vec3, real};
use agentengine_particles::{self as particles, Draw, Effect, Emitter, Source};
use agentengine_reflect::{Reflect, closest};
use agentengine_sim::Simulation;
use agentengine_sprite::Camera2;
use agentengine_world::{Transform, Transform2, World};

/// How many moments show the life of an effect.
pub const MOMENTS: usize = 8;
/// The moment of the first pictures of an effect without an end after which it is stopped.
const STOP: usize = 5;
/// An effect is measured this often before it is drawn.
const LOOKS: u64 = 24;
/// Nobody waits longer for an effect, in seconds.
const LONGEST: f32 = 60.;
/// Metres per second on a circle of this radius, for an effect that shows only on its way.
const PACE: f64 = 3.;
const ROUND: f64 = 1.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Effect,
    Prefab,
    Model,
    /// On a ball, a box, a floor and a wall.
    Material,
}
const KINDS: [(&str, Kind); 4] =
    [("effect:", Kind::Effect), ("prefab:", Kind::Prefab), ("model:", Kind::Model), ("material:", Kind::Material)];

/// What to look at.
#[derive(Clone, Debug, PartialEq)]
pub struct Alone {
    pub kind: Kind,
    pub name: String,
    /// How many ticks old it is. An effect without it is shown over all of its life.
    pub ticks: Option<u64>,
}

impl Alone {
    /// `effect:fire`, or `effect:fire+30` for one moment.
    pub fn parse(view: &str) -> Option<Self> {
        let (kind, name) = KINDS.iter().find_map(|(start, kind)| Some((*kind, view.strip_prefix(start)?)))?;
        let (name, ticks) = moment(name);
        Some(Self { kind, name: name.trim().into(), ticks })
    }
    /// How many pictures it gives.
    pub fn count(&self) -> usize {
        match self.kind {
            Kind::Effect if self.ticks.is_none() => MOMENTS,
            // From the front and from behind: files do not agree on where that is.
            Kind::Model => 2,
            _ => 1,
        }
    }
}

impl std::fmt::Display for Alone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let start = KINDS.iter().find(|(_, kind)| *kind == self.kind).map_or("", |(start, _)| start);
        write!(f, "{start}{}", self.name)
    }
}

/// The game around the thing. Nothing happens in it, but what moves by itself does.
#[derive(Clone, Reflect)]
pub(crate) struct Stand {
    pub world: World,
    /// It goes round, for an effect that needs a way.
    pub moves: bool,
}

impl Game for Stand {
    const NAME: &str = "stand";
    type Command = ();

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.world(), moves: false })
    }
    fn step(&mut self, step: &mut Step<()>) {
        if !self.moves {
            return;
        }
        let Some((entity, _)) = self.world.first::<Emitter>() else { return };
        let angle = step.time * PACE / ROUND;
        let (x, y) = ((real::cos(angle) * ROUND) as f32, (real::sin(angle) * ROUND) as f32);
        if let Some(place) = self.world.get_mut::<Transform>(entity) {
            place.position = Vec3::new(x, place.position.y, y);
        } else if let Some(place) = self.world.get_mut::<Transform2>(entity) {
            place.position = Vec2::new(x, y);
        }
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

/// The ticks of the pictures of an effect, and when it is stopped.
#[derive(Debug, PartialEq)]
struct Life {
    ticks: Vec<u64>,
    stop: Option<u64>,
}

fn ticks(seconds: f32) -> u64 {
    (f64::from(seconds.clamp(0., LONGEST)) * f64::from(Tick::RATE)).ceil() as u64
}

/// Seconds until the last particle that was born in the first round is gone.
fn length(effect: &Effect) -> f32 {
    fn end<'a>(effect: &'a Effect, mut source: &'a Source) -> f32 {
        let mut all = 0.;
        // An emitter can come after another one. A circle of them is a mistake in the file.
        for _ in 0..=effect.emitters.len() {
            all += source.delay + source.lifetime.limits().1.max(0.);
            let Some(after) = &source.after else { break };
            let Some(before) = effect.emitters.get(&after.emitter) else { break };
            source = before;
        }
        let bursts = source.bursts.iter().map(|b| b.at + b.every * b.times.saturating_sub(1) as f32);
        let flows = source.rate > 0. || source.per_metre > 0.;
        all + bursts.fold(if flows { effect.duration } else { 0. }, f32::max)
    }
    effect.emitters.values().map(|source| end(effect, source)).fold(1. / Tick::RATE as f32, f32::max)
}

/// More pictures of the beginning, where the most happens. `most` is the tick at which it is over, or as it stays.
fn life(effect: &Effect, most: u64) -> Life {
    let curve = |i: usize, all: f64, power: f64| real::pow(i as f64 / all, power);
    let mut ticks = Vec::new();
    let mut next = |tick: f64| {
        let least = ticks.last().map_or(1, |last| last + 1);
        ticks.push((tick.round() as u64).max(least));
    };
    if !effect.r#loop {
        (0..MOMENTS).for_each(|i| next(most as f64 * curve(i, MOMENTS as f64 - 0.4, 1.4)));
        return Life { ticks, stop: None };
    }
    // Until it is as it stays, and then what is left of it when it is stopped.
    let most_of = most as f64;
    (0..STOP).for_each(|i| next(most_of * curve(i + 1, STOP as f64, 2.)));
    (STOP..MOMENTS).for_each(|i| next(most_of + most_of * curve(i + 1 - STOP, (MOMENTS + 1 - STOP) as f64, 2.)));
    Life { stop: Some(ticks[STOP - 1]), ticks }
}

/// Whether nothing of it shows while it stands still.
fn needs_a_way(effect: &Effect) -> bool {
    effect.emitters.values().any(|source| {
        let still = source.speed.limits().1 <= 0. && source.velocity == Vec3::ZERO;
        source.per_metre > 0. || (still && !source.local && matches!(source.draw, Draw::Ribbon { .. }))
    })
}

fn seconds(ticks: u64) -> String {
    let seconds = ticks as f64 / f64::from(Tick::RATE);
    if seconds < 1. { format!("{seconds:.2} s") } else { format!("{seconds:.1} s") }
}

pub(crate) fn advance(session: &mut Session<Stand>, to: u64) {
    while session.tick.0 < to {
        session.tick = session.tick.next();
        session.state.step(session.tick, &[]);
        session.trail.keep(session.state.game.world(), session.tick);
    }
}

impl<G: Game> Host<G> {
    /// The effect as the game would show it.
    fn effect(&self, name: &str) -> Result<Effect> {
        let files = self.session.base().library.texts(crate::effects::FOLDER)?;
        let read = |path: &str, text: &str| {
            let first = |faults: Vec<Fault>| faults.into_iter().next().unwrap_or_else(|| Fault::new("it is broken"));
            particles::read(path, text).map_err(first)
        };
        if let Some((_, path, text)) = files.iter().find(|(own, ..)| own == name) {
            return read(&format!("assets/{path}"), text);
        }
        let Some(text) = particles::source(name) else {
            let own = files.into_iter().map(|(name, ..)| name);
            let names: Vec<String> = own.chain(particles::names().map(str::to_owned)).collect();
            let fix = closest(name, names.iter().map(String::as_str));
            return Err(Fault::new(format!("there is no effect `{name}`")).fix(fix));
        };
        read(name, text)
    }

    /// Whether the game is one of sprites, so that what fits both belongs there.
    fn is_flat(&self) -> bool {
        self.session.world().is_some_and(|world| plane::has_plane(world) && !has_scene(world))
    }

    /// The thing in a world of its own, and whether that is a flat one.
    fn stand(&self, what: &Alone, effect: Option<&Effect>) -> Result<(Session<Stand>, bool)> {
        let base = self.session.base().clone();
        let mut world = base.world();
        let mut moves = false;
        match (what.kind, effect) {
            (Kind::Effect, effect) => {
                let one = world.spawn("effect");
                let flat = self.is_flat() || effect.is_some_and(|effect| effect.flat);
                moves = effect.is_some_and(needs_a_way);
                match flat {
                    true => drop(world.insert(one, Transform2::default())),
                    false => drop(world.insert(one, Transform::default())),
                }
                world.insert(one, Emitter::new(&what.name, 0));
            }
            (Kind::Prefab, _) => {
                let name = what.name.rsplit('/').next().unwrap_or("prefab");
                let made = base.scenes.spawn(&mut world, &what.name, name, ());
                made.map_err(crate::base::shown)?;
            }
            (Kind::Model, _) => {
                if what.name != "mannequin" {
                    base.library.find::<Model>(&what.name)?;
                }
                let one = world.spawn("model");
                world.with(one, Transform::default()).with(one, Mesh::model(&what.name));
            }
            (Kind::Material, _) => {
                let look = Material::like(&what.name);
                let things = [
                    (Mesh::cuboid(5., 0.2, 3.6), Vec3::new(0., -0.1, 0.)),
                    (Mesh::cuboid(5., 2.4, 0.2), Vec3::new(0., 1.2, -1.9)),
                    (Mesh::ball(0.7), Vec3::new(-1.1, 0.7, 0.1)),
                    (Mesh::cube(1.2), Vec3::new(1., 0.6, -0.1)),
                ];
                for (mesh, at) in things {
                    let one = world.spawn("thing");
                    world.with(one, mesh).with(one, look.clone()).with(one, Transform::at(at));
                }
                if let Some(fault) = crate::materials::problems(&world, &base.library).into_iter().next() {
                    return Err(Fault { cause: fault.cause.replace("`thing`/material: ", ""), ..fault });
                }
            }
        }
        let own = &self.session.settings;
        let settings =
            Settings { size: own.size, fine: own.fine, quick_effects: own.quick_effects, ..Settings::of::<Stand>() };
        let flat = !has_scene(&world);
        let session = Session::around(Stand { world, moves }, base, settings)?;
        Ok((session, flat))
    }

    /// Around everything that can be seen of it now.
    fn extent(&mut self, session: &Session<Stand>, flat: bool) -> Result<Option<Aabb>> {
        let world = &session.state.game.world;
        let mut all = if flat {
            let rect = plane::extent(world, &session.base().library.art(), [1000, 1000], None);
            let space = |v: Vec2| Vec3::new(v.x, v.y, 0.);
            rect.map(|rect| Aabb::new(space(rect.position), space(rect.size)))
        } else {
            self.composer.compose(session, &Shot::new([64, 64]), &[])?;
            self.composer.stage.bounds()
        };
        for (at, size) in self.particles_of(session)? {
            let own = Aabb::new(at.position - Vec3::splat(size * 0.5), at.size + Vec3::splat(size));
            all = Some(all.map_or(own, |all| all.merge(own)));
        }
        Ok(all)
    }

    /// Where the living particles are, and how large they get.
    fn particles_of(&mut self, session: &Session<Stand>) -> Result<Vec<(Aabb, f32)>> {
        let library = &session.base().library;
        let painter = self.painter()?;
        painter.effects.follow(&painter.gpu, &session.trail, library, 1.)?;
        let Some(particles) = painter.effects.particles.as_mut() else { return Ok(Vec::new()) };
        let mut found = Vec::new();
        for report in particles.report(&painter.gpu)? {
            let source = particles.effect(&report.effect).and_then(|effect| effect.emitters.get(&report.emitter));
            if let (Some(source), Some(bounds)) = (source, report.bounds) {
                let scale = session.state.game.world.get::<Emitter>(report.entity).map_or(1., |own| own.scale);
                found.push((bounds, source.size.limits().1.max(0.) * source.aspect.max(1.) * scale));
            }
        }
        Ok(found)
    }

    /// Draw it alone: one picture, or some of an effect from its beginning to its end.
    pub fn alone(&mut self, what: &Alone, size: [u32; 2]) -> Result<Vec<Pixels>> {
        self.can_draw()?;
        let effect = match what.kind {
            Kind::Effect => Some(self.effect(&what.name)?),
            _ => None,
        };
        let effect = effect.as_ref();
        let (stand, flat) = self.stand(what, effect)?;
        let emits = stand.state.game.world.first::<Emitter>().is_some();
        let life = match (effect, what.ticks) {
            (_, Some(ticks)) => Life { ticks: vec![ticks], stop: None },
            // Something that burns has to burn already.
            (None, None) => Life { ticks: vec![if emits { 60 } else { 1 }], stop: None },
            (Some(effect), None) if effect.r#loop => life(effect, ticks(length(effect).max(effect.duration))),
            (Some(effect), None) => life(effect, self.end(stand, ticks(length(effect)))?),
        };
        // All pictures have the same view, so it is measured before.
        let mut bounds: Option<Aabb> = None;
        self.pass(what, effect, &life, false, &mut |host, session, _| {
            if let Some(own) = host.extent(session, flat)? {
                bounds = Some(bounds.map_or(own, |all| all.merge(own)));
            }
            Ok(())
        })?;
        let bounds = bounds.filter(|all| all.position.is_finite() && all.size.is_finite());
        let bounds = bounds.ok_or_else(|| nothing(what, life.ticks.last().copied().unwrap_or(0)))?;
        let aspect = f64::from(size[0]) / f64::from(size[1].max(1));
        let mut look = Look::at(bounds, flat, what.kind, aspect);
        if effect.is_some() {
            self.nearer(&mut look, what, effect, &life, size)?;
        }

        let mut cells = Vec::new();
        self.pass(what, effect, &life, true, &mut |host, session, i| {
            let tick = life.ticks[i];
            let mut caption = match (what.kind, life.stop) {
                (_, Some(stop)) if tick > stop => format!("{} after its stop", seconds(tick - stop)),
                (Kind::Prefab | Kind::Model | Kind::Material, _) if tick == 1 => String::new(),
                _ => format!("  {}", seconds(tick)),
            };
            if i == 0 {
                caption = format!("{what}{caption}  picture is {} high", look.told(flat));
                if what.kind == Kind::Model {
                    caption = format!("{caption}, {}", look.from());
                }
            }
            let shot = Shot { sight: look.sight(), caption: caption.trim().into(), ..Shot::new(size) };
            cells.push(host.draw(session, &shot)?);
            if what.kind == Kind::Model {
                let behind = look.turned();
                cells.push(host.draw(session, &Shot { sight: behind.sight(), caption: behind.from(), ..shot })?);
            }
            Ok(())
        })?;
        Ok(cells)
    }

    /// The first tick after which nothing of an effect is left.
    fn end(&mut self, mut stand: Session<Stand>, most: u64) -> Result<u64> {
        let mut last = 0;
        for i in 1..=LOOKS {
            let tick = (most * i).div_ceil(LOOKS);
            advance(&mut stand, tick);
            if !self.particles_of(&stand)?.is_empty() {
                last = tick;
            }
        }
        Ok((last + most.div_ceil(LOOKS)).min(most))
    }

    /// Go through its life in a new world, and do something at each of the moments.
    fn pass(
        &mut self,
        what: &Alone,
        effect: Option<&Effect>,
        life: &Life,
        lit: bool,
        act: &mut dyn FnMut(&mut Self, &Session<Stand>, usize) -> Result<()>,
    ) -> Result<()> {
        let (mut session, flat) = self.stand(what, effect)?;
        if lit {
            self.furnish(&mut session.state.game.world, effect, flat);
        }
        if lit && what.kind == Kind::Material {
            // The bumps want a sun, and metal something to mirror.
            let light = Sky { fog: Some(0.), occlusion: 1., smoothing: Some(Smoothing::Best), ..Sky::new(Mood::Day) };
            if let Some((one, _)) = session.state.game.world.first::<Sky>() {
                session.state.game.world.insert(one, light);
            }
        }
        for (i, tick) in life.ticks.iter().enumerate() {
            advance(&mut session, *tick);
            act(self, &session, i)?;
            let world = &mut session.state.game.world;
            if life.stop == Some(*tick)
                && let Some((entity, _)) = world.first::<Emitter>()
                && let Some(emitter) = world.get_mut::<Emitter>(entity)
            {
                emitter.stop(*tick);
            }
        }
        Ok(())
    }

    /// A few sparks that fly far would leave the rest of an effect small. So its first, small pictures tell where
    /// almost all of it is. When they show nothing, as of fine rain over a whole field, a part of it has to do.
    fn nearer(
        &mut self,
        look: &mut Look,
        what: &Alone,
        effect: Option<&Effect>,
        life: &Life,
        size: [u32; 2],
    ) -> Result<()> {
        let small = size.map(|side| side.div_ceil(2));
        let (mut empty, flat) = self.stand(what, effect)?;
        let world = &mut empty.state.game.world;
        if let Some((entity, _)) = world.first::<Emitter>() {
            world.despawn(entity);
        }
        self.furnish(world, effect, flat);
        for _ in 0..5 {
            let shot = Shot { sight: look.sight(), ..Shot::new(small) };
            let empty = self.draw(&empty, &shot)?;
            let mut seen = Seen::default();
            self.pass(what, effect, life, true, &mut |host, session, _| {
                seen.add(&host.draw(session, &shot)?, &empty);
                Ok(())
            })?;
            let clear = seen.most > (small[0] * small[1]) as usize / 500;
            let rect = seen.rect().unwrap_or([0, 0, small[0] as usize, small[1] as usize]);
            look.narrow(rect.map(|v| v as f64), small.map(f64::from), if clear { 1. } else { 0.4 });
            if clear {
                break;
            }
        }
        Ok(())
    }

    /// The light and the ground. It comes last, because it is no part of what is measured.
    fn furnish(&self, world: &mut World, effect: Option<&Effect>, flat: bool) {
        let one = world.spawn("stand");
        if flat {
            let background = self.session.settings.background;
            world.with(one, Transform2::default()).with(one, Camera2 { background, ..Camera2::default() });
            return;
        }
        // Dark enough for a fire, and light enough for its smoke.
        let grey = Color::rgb(0.27, 0.28, 0.3);
        world.insert(one, Sky { color: Some(grey), fog: Some(0.), ..Sky::new(Mood::Studio) });
        let planes =
            effect.into_iter().flat_map(|effect| effect.emitters.values()).filter_map(|own| own.collide.as_ref());
        let ground = planes.flat_map(|collide| match collide.planes.len() {
            0 => vec![0.],
            _ => collide.planes.iter().filter(|plane| plane.normal.y > 0.9).map(|plane| plane.point.y).collect(),
        });
        if let Some(height) = ground.reduce(f32::min) {
            world.insert(one, Transform::at(Vec3::new(0., height - 0.01, 0.)));
            world.with(one, Mesh::plane(400., 400.)).with(one, Material::color(grey));
        }
    }
}

/// What some pictures show in front of the ground.
#[derive(Default)]
struct Seen {
    /// How much of it all pictures together show in each column and each row.
    columns: Vec<u64>,
    rows: Vec<u64>,
    /// How many pixels are easy to see in the best of them.
    most: usize,
}

impl Seen {
    fn add(&mut self, picture: &Pixels, empty: &Pixels) {
        let (width, height) = (picture.width as usize, picture.height as usize);
        self.columns.resize(width, 0);
        self.rows.resize(height, 0);
        let mut clear = 0;
        for (i, (a, b)) in picture.rgba.chunks_exact(4).zip(empty.rgba.chunks_exact(4)).enumerate() {
            let far: u64 = (0..3).map(|c| u64::from(a[c].abs_diff(b[c]))).sum();
            // A faint glow lies over everything.
            if far > 20 {
                self.columns[i % width] += far;
                self.rows[i / width] += far;
                clear += usize::from(far > 60);
            }
        }
        self.most = self.most.max(clear);
    }

    /// Where nearly all of it lies: left, top, right and bottom. The last sparks of a burst are far away and few.
    fn rect(&self) -> Option<[usize; 4]> {
        let cut = self.columns.iter().sum::<u64>() / 50;
        let first = |all: &mut dyn Iterator<Item = &u64>| {
            let mut sum = 0;
            all.take_while(|own| {
                sum += **own;
                sum <= cut
            })
            .count()
        };
        let ends = |all: &[u64]| [first(&mut all.iter()), all.len() - first(&mut all.iter().rev())];
        let ([left, right], [top, bottom]) = (ends(&self.columns), ends(&self.rows));
        (left < right && top < bottom).then_some([left, top, right, bottom])
    }
}

/// From where it is seen.
struct Look {
    center: Vec3,
    /// To the eye. `None` in a flat world.
    side: Option<Vec3>,
    /// What can be seen from top to bottom at the center.
    height: f64,
}

impl Look {
    fn at(bounds: Aabb, flat: bool, kind: Kind, aspect: f64) -> Self {
        let center = bounds.get_center();
        if flat {
            let height = (bounds.size.y().max(bounds.size.x() / aspect) * 1.15).max(0.05);
            return Self { center, side: None, height };
        }
        let side = match kind {
            // What flies along Z is seen from the side.
            Kind::Effect if bounds.size.z() > bounds.size.x() * 1.5 => Vec3::new(1., 0.2, 0.3),
            Kind::Effect => Vec3::new(0.3, 0.2, 1.),
            Kind::Material => Vec3::new(0.12, 0.42, 1.),
            _ => view::SIDES[0].1,
        };
        let away = (view::fit(bounds, side, aspect).place.origin - center).length();
        Self { center, side: Some(side.normalized()), height: away * 2. * half() }
    }
    fn sight(&self) -> Sight {
        match self.side {
            None => Sight::Flat { center: Vec2::new(self.center.x, self.center.y), height: self.height as f32 },
            Some(side) => {
                let eye = self.center + side * (self.height / (2. * half()));
                Sight::Free { eye, target: self.center, fov: FOV }
            }
        }
    }
    /// See only this part of the picture with some space around it, and no more than `most` of what there was.
    fn narrow(&mut self, [left, top, right, bottom]: [f64; 4], [width, height]: [f64; 2], most: f64) {
        let unit = self.height / height;
        let (x, y) = (((left + right) * 0.5 - width * 0.5) * unit, (height * 0.5 - (top + bottom) * 0.5) * unit);
        let basis = match self.side {
            Some(side) => Eye::looking(self.center + side, self.center, Camera::fov(FOV)).place.basis,
            None => Basis::IDENTITY,
        };
        self.center += basis * Vec3::new(x as f32, y as f32, 0.);
        let part = ((bottom - top) / height).max((right - left) / width) * 1.3;
        self.height *= part.clamp(0.02, most);
    }
    /// From the opposite side.
    fn turned(&self) -> Self {
        let side = self.side.map(|side| Vec3::new(-side.x, side.y, -side.z));
        Self { side, ..*self }
    }
    fn from(&self) -> String {
        let front = self.side.is_some_and(|side| side.z > 0.);
        if front { "from +Z".into() } else { "from -Z, which is forward".into() }
    }
    fn told(&self, flat: bool) -> String {
        let digits = if self.height < 1. { 2 } else { 1 };
        format!("{} {}", crate::inspect::round(self.height, digits), if flat { "units" } else { "m" })
    }
}

/// Of the eye, in degrees, as [`view::fit`] has it.
const FOV: f32 = 32.;
fn half() -> f64 {
    real::tan(f64::from(FOV * 0.5).to_radians())
}

fn nothing(what: &Alone, last: u64) -> Fault {
    match what.kind {
        Kind::Effect => Fault::new(format!("nothing of `{what}` can be seen until {}", seconds(last)))
            .fix("give an emitter a `rate`, a `burst` or `per_metre`, and a `lifetime` and `size` above 0"),
        _ => Fault::new(format!("`{what}` has nothing to see"))
            .fix("give it a `mesh`, a `sprite` or a `shape2`. What the code of the game draws is only in `shot`"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Reflect)]
    struct Yard {
        world: World,
    }
    impl Game for Yard {
        const NAME: &str = "yard";
        type Command = ();
        fn new(start: &mut Start) -> Result<Self> {
            let mut world = start.world();
            let one = world.spawn("box");
            if start.scene.as_deref() == Some("flat") {
                world.with(one, Transform2::default()).with(one, crate::sprite::Shape2::default());
            } else {
                world.with(one, Transform::default()).with(one, Mesh::cube(1.));
                let fire = world.spawn("fire");
                world.with(fire, Transform::at(Vec3::UP)).with(fire, Emitter::new("fire", 0));
            }
            Ok(Self { world })
        }
        fn scenes() -> Vec<String> {
            vec!["flat".into()]
        }
        fn step(&mut self, _: &mut Step<()>) {}
        fn world(&self) -> Option<&World> {
            Some(&self.world)
        }
    }

    /// How much of a picture is not like its upper left corner.
    fn filled(picture: &Pixels) -> f64 {
        let first = &picture.rgba[..4];
        let far = |p: &&[u8]| (0..3).map(|c| u32::from(p[c].abs_diff(first[c]))).sum::<u32>() > 60;
        picture.rgba.chunks_exact(4).filter(far).count() as f64 * 4. / picture.rgba.len() as f64
    }

    #[test]
    fn a_look_at_one_thing_leaves_the_game_as_it_is() {
        let root = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let file = root.path().join("assets").join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        write("prefabs/post.toml", "mesh = { cylinder = { radius = 0.1, height = 2 } }");
        write("prefabs/nobody.toml", "transform = {}");
        write("materials/red.toml", "color = \"#d02020\"");
        // One spark flies twenty metres and must not make the rest small.
        let far = "[emitters.far]\nrate = 0\nburst = 1\nspeed = 40\nsize = 0.02\nlifetime = 0.5";
        write(
            "effects/puff.toml",
            &format!(
                "loop = false\n[emitters.near]\nrate = 0\nburst = 40\nspeed = 1\nsize = 0.4\nlifetime = 0.5\nalpha = 1\n{far}"
            ),
        );

        let mut host = Host::new(Session::<Yard>::new(1, None, root.path().into()).unwrap());
        (0..90).for_each(|_| host.session.step());
        let shot = Shot::new([320, 180]);
        let (hash, before) = (host.session.hash(), host.take(&shot).unwrap());
        let look = |host: &mut Host<Yard>, view: &str, size| host.alone(&Alone::parse(view).unwrap(), size);

        let cells = look(&mut host, "effect:puff", [192, 192]).unwrap();
        assert_eq!(cells.len(), MOMENTS);
        assert!(filled(&cells[6]) > 0.1, "{}", filled(&cells[6]));
        assert_eq!(look(&mut host, "effect:smoke+60", [192, 192]).unwrap().len(), 1);
        assert_eq!(look(&mut host, "model:mannequin", [192, 192]).unwrap().len(), 2);
        assert!(filled(&look(&mut host, "prefab:post", [192, 192]).unwrap()[0]) > 0.02);
        assert!(filled(&look(&mut host, "material:red", [192, 192]).unwrap()[0]) > 0.3);
        let sheet = host.sheet(&["effect:puff".into(), "prefab:post".into(), "model:mannequin".into()]).unwrap();
        assert_eq!((sheet.width, sheet.height), (2200, 1650));
        for (view, text) in [
            ("effect:puf", "`puff`"),
            ("prefab:pots", "`post`"),
            ("prefab:nobody", "mesh"),
            ("model:none", "assets"),
            ("material:rad", "`red`"),
        ] {
            let fault = look(&mut host, view, [192, 192]).unwrap_err();
            assert!(fault.fix.contains(text), "{view}: {fault}");
        }
        assert!(
            host.inspect(&Shot { sight: Sight::parse(&"effect:puff".into(), None).unwrap(), ..shot.clone() }, 9)
                .is_err()
        );

        assert_eq!(host.session.hash(), hash);
        assert_eq!(host.take(&shot).unwrap().mismatches(&before).unwrap(), 0);
        host.session.restart(Some("flat")).unwrap();
        let flat = look(&mut host, "effect:puff", [192, 192]).unwrap();
        assert!(filled(&flat[6]) > 0.1, "{}", filled(&flat[6]));
    }

    #[test]
    fn moments_follow_the_life_of_an_effect() {
        let read = |text: &str| particles::read("a.toml", text).unwrap();
        let once = read(
            "loop = false\nduration = 2\n[emitters.a]\nrate = 0\nburst = 5\nlifetime = [0.5, 1]\n\
             [emitters.b]\nafter = { emitter = \"a\", on = \"death\" }\ndelay = 0.5\nlifetime = 1",
        );
        assert_eq!(length(&once), 2.5);
        let own = life(&once, 150);
        assert!(own.stop.is_none() && own.ticks.len() == MOMENTS && own.ticks[0] == 1, "{own:?}");
        assert!(own.ticks.is_sorted_by(|a, b| a < b) && own.ticks[7] < 150, "{own:?}");
        // Shorter than the pictures: each has a tick of its own.
        assert_eq!(life(&once, 3).ticks, (1..=8).collect::<Vec<_>>());
        let looped = read("[emitters.a]\nrate = 9\nlifetime = 2");
        let own = life(&looped, ticks(length(&looped)));
        assert_eq!((own.stop, own.ticks[STOP - 1]), (Some(180), 180), "{own:?}");
    }
}
