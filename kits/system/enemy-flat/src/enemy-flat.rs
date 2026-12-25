//! Enemies of flat games, seen from the side or from above. One word says what somebody does: it walks its ledge, charges,
//! hops, flies in a wave, swoops down, shoots, bites, falls on whoever is below, or hunts.
//!
//! [`step`] writes what they want into their `character2`, and tells what has happened. Whoever is hurt is in
//! `told.hits`. All that is dangerous can be seen before it comes: they stop, shake and show "!" for as long as `windup`.
//!
//! They take care of themselves: nobody walks, runs or hops off its ledge, into spikes or into water. And whoever comes
//! back at a checkpoint is left alone until he has gone a step, see [`Respite`].
use super::health::{self, Blow, Health, Hit, Outcome};
use agentengine_game::math::real;
use agentengine_game::physics::{Character2, Collider2, Filter2, Shape2 as Solid};
use agentengine_game::prelude::*;

/// What an [`EnemyFlat`] does all day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Does {
    /// To and fro. It turns at walls, and before an edge.
    #[default]
    Walks,
    /// The same until it sees somebody. Then it runs there, straight on, and a wall stuns it.
    Charges,
    /// It sits, and hops towards whoever it sees.
    Hops,
    /// It flies to and fro, up and down.
    Waves,
    /// It hovers, until somebody is below it.
    Swoops,
    /// It shoots at whoever it sees. With `speed = 0` it never walks.
    Shoots,
    /// It stays where it is, and bites whoever comes within `reach`.
    Bites,
    /// It sleeps up there, falls on whoever comes below it, and climbs back. Its `body2` is `kinematic`.
    Falls,
    /// It goes after somebody around corners and over gaps, stops at `reach`, strikes, and steps back.
    Hunts,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Level {
    /// Slower, and it warns longer.
    Easy,
    #[default]
    Normal,
    Hard,
}

/// Somebody to jump on, to jump over or to strike down. It needs `character2`, `collider2` and [`Health`]. Whoever has a
/// `character2` and a [`Health`] and is no `enemy_flat` is its foe, unless both are of the same team.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct EnemyFlat {
    pub does: Does,
    pub level: Level,

    /// Units per second, as long as nothing happens. 0 stands.
    #[reflect(min = 0)]
    pub speed: f32,
    /// The same when it charges, hunts, swoops, falls or slides. `null` is what suits it.
    #[reflect(min = 0)]
    pub fast: Option<f32>,
    /// How far it sees, in units. Walls are in the way.
    #[reflect(min = 0)]
    pub sight: f32,
    /// So far it goes from where it began, as long as it sees nobody. After a charge or a chase it comes back. 0 is as
    /// far as the ground goes, or until a wall.
    #[reflect(min = 0)]
    pub range: f32,
    /// So far from where it began it follows somebody, and at least one and a half times as far as it sees. Beyond that
    /// it gives up and goes home. 0 is without end.
    #[reflect(min = 0, added)]
    pub leash: f32,
    /// It turns before an edge. Without that it walks down, but never into spikes or water that it can see.
    pub edges: bool,

    /// What its touch, its bite or its strike takes.
    #[reflect(min = 0)]
    pub harm: f32,
    /// How fast that throws somebody back, in units per second.
    #[reflect(min = 0)]
    pub push: f32,
    /// Whether it hurts to touch it. `null` is yes, but not for who hunts or bites.
    pub touch: Option<bool>,
    /// What somebody takes from it who jumps on it. 0 is for spikes: they hurt whoever does that.
    #[reflect(min = 0)]
    pub stomp: f32,
    /// How high that throws the one who has jumped, in units.
    #[reflect(min = 0)]
    pub bounce: f32,
    /// A jump on it only sends it into its shell. Touch that, and it slides away and knocks over all that it meets.
    pub shell: bool,

    /// How long it warns before it does something dangerous, in seconds.
    #[reflect(min = 0)]
    pub windup: f32,
    /// How long it stands there afterwards. That is the time to strike.
    #[reflect(min = 0)]
    pub rest: f32,
    /// How close it comes for a strike or a bite, in units.
    #[reflect(min = 0)]
    pub reach: f32,
    /// How high it hops or jumps, or how far up and down a flight goes, in units.
    #[reflect(min = 0)]
    pub height: f32,
    /// So many of those who hunt strike at the same foe at the same time. The others wait around it.
    #[reflect(min = 1)]
    pub together: u32,
    pub shot: Shot,

    /// The clips in the sheet of its picture, out of `idle walk run jump fall land fly strike hide peek sleep wake hurt
    /// die`. What is missing is shown by another one. If the sheet has them for each side and its picture begins with
    /// `idle-down`, `walk` is `walk-down`, `walk-up` or `walk-side`, by where it looks.
    pub clips: Vec<String>,
    /// The picture looks to the left.
    pub left: bool,
    /// It is gone after it has died. Without that it stays, for a game that has something else in mind.
    pub goes: bool,

    #[reflect(live)]
    pub doing: Doing,
    /// Where it looks, with a length of 1.
    #[reflect(live)]
    pub looks: Vec2,
    #[reflect(memory)]
    pub now: Now,
}

impl Default for EnemyFlat {
    fn default() -> Self {
        Self {
            does: Does::Walks,
            level: Level::Normal,
            speed: 1.6,
            fast: None,
            sight: 7.,
            range: 0.,
            leash: 16.,
            edges: true,
            harm: 20.,
            push: 8.,
            touch: None,
            stomp: 1000.,
            bounce: 2.2,
            shell: false,
            windup: 0.5,
            rest: 1.2,
            reach: 1.1,
            height: 1.6,
            together: 2,
            shot: Shot::default(),
            clips: ["idle", "walk", "hurt", "die"].map(String::from).to_vec(),
            left: false,
            goes: true,
            doing: Doing::Moves,
            looks: Vec2::ZERO,
            now: Now::default(),
        }
    }
}

/// What somebody who [`Does::Shoots`] sends out.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Shot {
    /// Units per second.
    #[reflect(min = 0.1)]
    pub speed: f32,
    #[reflect(min = 0)]
    pub harm: f32,
    /// How hard it is pulled down, in units per second per second. With 20 it goes in a curve, over a wall. 0 is straight.
    #[reflect(min = 0)]
    pub gravity: f32,
    /// How many at once, side by side.
    #[reflect(min = 1, max = 12)]
    pub count: u32,
    /// Degrees from one to the next.
    pub spread: f32,
    /// A prefab with an `enemy_shot`.
    pub prefab: String,
}

impl Default for Shot {
    fn default() -> Self {
        Self { speed: 6., harm: 15., gravity: 0., count: 1, spread: 14., prefab: "enemy-flat/ball".into() }
    }
}

/// An area into which no [`EnemyFlat`] walks or hops: fire, a saw, the garden of somebody else. They know by themselves
/// the `spikes` and the `pool` of `move/platformer`, a component of your own called `lava`, `thorns` or `hazard` with a
/// `size`, and all tiles with the tag `spikes`, `water` or `lava`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Shunned {
    #[reflect(min = 0)]
    pub size: Vec2,
    pub offset: Vec2,
}
impl Default for Shunned {
    fn default() -> Self {
        Self { size: Vec2::ONE, offset: Vec2::ZERO }
    }
}

/// Somebody is left alone: no [`EnemyFlat`] sees or hurts him. [`step`] gives this to all whom enemies are after, and it
/// begins when he comes back at a checkpoint: he was down and is not any more, or he is somewhere else at once and
/// `safe`. It ends when he has gone away from there, after a second and a half at the earliest, and at once when he hurts
/// one of them. [`spare`] begins it too, for the start of a level.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Respite {
    /// The place that he has to leave. Without one he is fair game.
    #[reflect(live)]
    pub from: Option<Vec2>,
    /// Ticks since it began.
    #[reflect(live)]
    pub ticks: u32,
    /// Where he was in the last tick, and whether he was down.
    #[reflect(memory)]
    pub last: Option<Vec2>,
    #[reflect(memory)]
    pub down: bool,
}

impl Respite {
    /// He was moved farther than anybody runs or dashes in a tick.
    const LEAP: f64 = 2.;
    const LEAST: u32 = 90;
    const AWAY: f64 = 1.5;

    fn step(&mut self, at: Vec2, down: bool, safe: bool) {
        let leapt = self.last.is_some_and(|last| last.distance_to(at) > Self::LEAP);
        if !down && (self.down || leapt && safe) {
            (self.from, self.ticks) = (Some(at), 0);
        }
        if let Some(from) = self.from {
            self.ticks += 1;
            if self.ticks > Self::LEAST && from.distance_to(at) > Self::AWAY {
                self.from = None;
            }
        }
        (self.last, self.down) = (Some(at), down);
    }
}

/// Let all enemies leave somebody alone until he has gone a step. For the start of a level:
/// `enemy_flat::spare(&mut self.world, player)`.
pub fn spare(world: &mut World, who: Entity) {
    let at = world.get::<Transform2>(who).map(|place| place.position);
    let own = Respite { from: at, last: at, ..Respite::default() };
    world.insert(who, own);
}

/// Something that flies until it hits. An [`EnemyFlat`] makes it, and a game can too.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct EnemyShot {
    pub velocity: Vec2,
    #[reflect(min = 0)]
    pub gravity: f32,
    #[reflect(min = 0)]
    pub harm: f32,
    #[reflect(min = 0)]
    pub push: f32,
    #[reflect(min = 0)]
    pub radius: f32,
    /// Seconds until it is gone.
    pub left: f32,
    /// Its friends are not hurt.
    pub by: Option<Entity>,
    /// It looks to the right in its picture, and turns with its way.
    pub turns: bool,
    /// Whose it is. Then it hurts everybody with `health` who is not of this team, so an arrow of the player has the
    /// `team` of the player. Without a name it is a shot of the enemies, and hurts whom they are after.
    #[reflect(added)]
    pub team: String,
}

impl Default for EnemyShot {
    fn default() -> Self {
        Self {
            velocity: Vec2::ZERO,
            gravity: 0.,
            harm: 15.,
            push: 6.,
            radius: 0.18,
            left: 5.,
            by: None,
            turns: false,
            team: String::new(),
        }
    }
}

/// What it does in this moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Doing {
    /// What it does all day, or goes after somebody.
    #[default]
    Moves,
    /// Something comes. This is what a player has to see.
    Warns,
    /// The charge, the hop, the swoop, the strike, the fall.
    Acts,
    Rests,
    Hurt,
    /// It is in its shell.
    Hides,
    Slides,
    Down,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Now {
    /// Ticks since it began to do what it does.
    pub ticks: u32,
    /// Where it began.
    pub home: Option<Vec2>,
    pub foe: Option<Entity>,
    /// It sees its foe, or has not seen it for so many ticks.
    pub sees: bool,
    pub unseen: u32,
    /// Where it saw it last, or where it swoops to.
    pub goal: Vec2,
    /// The way of its foe since then, and its own from home.
    pub trail: Vec<Vec2>,
    pub back: Vec<Vec2>,
    /// Ticks until it may do that again.
    pub wait: u32,
    /// `health.lost` in the last tick, how often it was stopped, and for how many ticks nothing stops it now.
    pub lost: f32,
    pub stops: u32,
    pub tough: u32,
    /// How far along its wave it is, in rounds.
    pub round: f32,
    /// Ticks since it last touched somebody.
    pub clean: u32,
    /// Which way around its foe it goes.
    pub side: f32,
    /// Ticks for which "!" is seen.
    pub mark: u32,
    pub speed: f32,
    pub struck: bool,
    /// How its weapon hangs when nothing happens.
    pub held: Option<(Vec2, f32)>,
    /// How fast it fell in the last tick.
    #[reflect(added)]
    pub fell: f32,
    pub random: Option<Random>,
}

/// What an enemy has just done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum What {
    /// It has seen somebody whom it had not seen before.
    Notices,
    Warns,
    /// It charges, hops, swoops, strikes or falls.
    Acts,
    Shoots,
    /// It ran against a wall, or fell on the ground.
    Bumps,
    /// It has hopped, or fallen off something, and is on the ground again.
    Lands,
    /// Somebody has jumped on it.
    Stomped,
    /// Its shell was kicked.
    Kicked,
    /// A shot is over.
    Bursts,
    /// It has died and is gone now.
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Event {
    pub who: Entity,
    pub what: What,
    pub at: Vec2,
    /// Who has jumped on it or kicked it.
    pub by: Option<Entity>,
}

/// What came of one [`step`].
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Told {
    pub events: Vec<Event>,
    /// Of everybody who was hurt, on both sides.
    pub hits: Vec<Hit>,
}

impl Told {
    /// A blow that did nothing, such as the touch of somebody who is safe for a moment, is no news.
    fn add(&mut self, hit: Hit) {
        if hit.outcome != Outcome::Nothing {
            self.hits.push(hit);
        }
    }
    pub fn has(&self, what: What) -> bool {
        self.events.iter().any(|event| event.what == what)
    }
    /// Who has jumped on somebody, for `platformer::bounce`.
    pub fn stomped(&self) -> impl Iterator<Item = Entity> + '_ {
        self.events.iter().filter(|event| event.what == What::Stomped).filter_map(|event| event.by)
    }
}

/// Throw back every `enemy_flat` that was hurt by a blow with a `push`.
pub fn knock(world: &mut World, hits: &[Hit]) {
    for hit in hits.iter().filter(|hit| hit.is_hurt() && hit.blow.push != Vec3::ZERO) {
        let Some(who) = hit.blow.to.filter(|who| world.get::<EnemyFlat>(*who).is_some_and(|own| own.now.tough == 0))
        else {
            continue;
        };
        if let Some(body) = world.get_mut::<Character2>(who) {
            body.velocity = Vec2::new(hit.blow.push.x, hit.blow.push.y);
        }
    }
}

/// How much of a fight goes on, from 0 for nobody to 1, for the music: `step.heat(enemy_flat::heat(&self.world))`.
pub fn heat(world: &World) -> f32 {
    let busy = world.all::<EnemyFlat>().filter(|(_, own)| own.now.sees && own.doing != Doing::Down).count();
    (busy as f32 * 0.25).min(1.)
}

fn ticks(seconds: f32) -> u32 {
    (f64::from(seconds) / Tick::DT).round() as u32
}

/// Half of the box around somebody, and its middle.
#[derive(Clone, Copy)]
struct Frame {
    middle: Vec2,
    half: Vec2,
}

impl Frame {
    fn of(world: &World, who: Entity) -> Self {
        let at = world.get::<Transform2>(who).map_or(Vec2::ZERO, |place| place.position);
        let Some(collider) = world.get::<Collider2>(who) else { return Self { middle: at, half: Vec2::splat(0.4) } };
        let half = match &collider.shape {
            Solid::Box { size } => *size * 0.5,
            Solid::Ball { radius } => Vec2::splat(*radius),
            Solid::Capsule { radius, height } => Vec2::new(*radius, *height / 2.),
            _ => Vec2::splat(0.4),
        };
        Self { middle: at + collider.offset, half }
    }
    fn feet(self) -> Vec2 {
        self.middle - Vec2::new(0., self.half.y)
    }
    fn touches(self, other: Self, by: f32) -> bool {
        let (off, room) = (other.middle - self.middle, self.half + other.half + Vec2::splat(by));
        off.x.abs() < room.x && off.y.abs() < room.y
    }
    /// From one edge to the other.
    fn gap(self, other: Self) -> f32 {
        let (off, room) = (other.middle - self.middle, self.half + other.half);
        Vec2::new((off.x.abs() - room.x).max(0.), (off.y.abs() - room.y).max(0.)).length() as f32
    }
}

/// Somebody whom enemies are after.
struct Foe {
    who: Entity,
    frame: Frame,
    velocity: Vec2,
    /// He has just come back, see [`Respite`].
    spared: bool,
}

/// An area that kills or hurts, from its lower left to its upper right corner.
struct Danger {
    whose: Entity,
    low: Vec2,
    high: Vec2,
}

/// What nobody walks into. This piece knows the parts of others by their names, so that it needs none of them.
fn dangers(world: &World) -> Vec<Danger> {
    let mut all = Vec::new();
    let mut add = |whose: Entity, size: Vec2, offset: Vec2| {
        let place = world.get::<Transform2>(whose).copied().unwrap_or_default();
        let degrees = f64::from(place.degrees);
        let (across, up) = (turned(Vec2::new(size.x, 0.), degrees), turned(Vec2::new(0., size.y), degrees));
        let half = Vec2::new(across.x.abs() + up.x.abs(), across.y.abs() + up.y.abs()) * 0.5;
        let middle = place.position + turned(offset, degrees);
        all.push(Danger { whose, low: middle - half, high: middle + half });
    };
    for (entity, area) in world.all::<Shunned>() {
        add(entity, area.size, area.offset);
    }
    for name in ["spikes", "pool", "lava", "thorns", "hazard"] {
        world.each_named(name, &mut |entity, area| {
            let vector = |key: &str| {
                let mut found = None;
                area.with_part(key, &mut |part| found = Some(part.to_value()));
                let number = |at: usize| found.as_ref()?.get(at)?.as_f64();
                Some(Vec2::new(number(0)? as _, number(1)? as _))
            };
            // One without a size is a cell large.
            add(entity, vector("size").unwrap_or(Vec2::ONE), vector("offset").unwrap_or(Vec2::ZERO));
        });
    }
    // Where somebody waits for a lift there is water, a pit or spikes behind him, and he cannot go out of the way.
    let mut stops = Vec::new();
    world.each_named("lift", &mut |entity, lift| {
        let mut both = [None, None];
        for (key, found) in ["home", "by"].into_iter().zip(&mut both) {
            lift.with_part(key, &mut |part| *found = Some(part.to_value()));
        }
        let vector = |value: &Option<Value>| {
            let number = |at: usize| value.as_ref()?.get(at)?.as_f64();
            Some(Vec2::new(number(0)? as _, number(1)? as _))
        };
        let [home, by] = both;
        let place = world.get::<Transform2>(entity).map_or(Vec2::ZERO, |place| place.position);
        let (home, half) = (vector(&home).unwrap_or(place), half_of_lift(world, entity));
        for stop in [home, home + vector(&by).unwrap_or(Vec2::ZERO)] {
            let half = half + Vec2::new(WAITS, 1.2);
            stops.push(Danger { whose: entity, low: stop - half, high: stop + half });
        }
    });
    all.extend(stops);
    all
}
/// So far from the stop of a lift enemies keep, beside it.
const WAITS: f32 = 2.;

/// Half of how wide and high it is, whether it is one box or has tiles.
fn half_of_lift(world: &World, lift: Entity) -> Vec2 {
    let Some(collider) = world.get::<Collider2>(lift) else { return Vec2::splat(0.5) };
    let reach = |solid: &Solid, off: Vec2| match solid {
        Solid::Box { size } => off.abs() + *size * 0.5,
        _ => Vec2::splat(0.5),
    };
    match &collider.shape {
        Solid::Compound { parts } => {
            parts.iter().map(|part| reach(&part.shape, part.offset)).fold(Vec2::ZERO, |all, one| all.max(one))
        }
        one => reach(one, collider.offset),
    }
}

/// Once in each `step`, before `step.physics2`.
pub fn step<C>(world: &mut World, step: &mut Step<C>, physics: &Physics2) -> Told {
    let mut told = Told::default();
    if step.is_frozen(world) {
        return told;
    }
    let enemies = world.having::<&EnemyFlat>();
    if !enemies.is_empty() {
        for who in world.having::<(&Character2, &Health, &Transform2)>() {
            if world.has::<EnemyFlat>(who) {
                continue;
            }
            let at = world.get::<Transform2>(who).map_or(Vec2::ZERO, |place| place.position);
            let (down, safe) = world.get::<Health>(who).map_or((false, false), |own| (own.is_down(), own.safe > 0));
            let mut own = world.remove::<Respite>(who).unwrap_or_default();
            own.step(at, down, safe);
            world.insert(who, own);
        }
    }
    let foes: Vec<Foe> = world
        .all::<Character2>()
        .filter(|(who, _)| !world.has::<EnemyFlat>(*who))
        .filter(|(who, _)| world.get::<Health>(*who).is_some_and(|own| !own.is_down()))
        .map(|(who, body)| {
            let spared = world.get::<Respite>(who).is_some_and(|own| own.from.is_some());
            Foe { who, frame: Frame::of(world, who), velocity: body.velocity, spared }
        })
        .collect();
    let_through(world, &foes);
    let dangers = if enemies.is_empty() { Vec::new() } else { dangers(world) };
    for entity in enemies {
        let Some(mut own) = world.remove::<EnemyFlat>(entity) else { continue };
        let frame = Frame::of(world, entity);
        let above = world.get::<Character2>(entity).is_some_and(|body| body.top_down);
        let mut head =
            Head { world, step, physics, entity, frame, above, foes: &foes, dangers: &dangers, told: &mut told };
        let stays = head.live(&mut own);
        if stays {
            world.insert(entity, own);
        } else {
            world.despawn(entity);
        }
    }
    fly(world, physics, &foes, &mut told);
    told
}

/// Enemies hurt whoever touches them, and do not stop him like a wall: they are on the layer `foe` and hit all but
/// `hero`. So whoever they can hurt comes onto that layer, unless the scene has given him one.
fn let_through(world: &mut World, foes: &[Foe]) {
    let enemies = world.having::<&EnemyFlat>();
    for foe in foes {
        let is_plain = world.get::<Collider2>(foe.who).is_some_and(|own| own.layers == "default".into());
        if !is_plain || !enemies.iter().any(|enemy| !health::are_friends(world, *enemy, foe.who)) {
            continue;
        }
        if let Some(own) = world.get_mut::<Collider2>(foe.who) {
            own.layers = "hero".into();
        }
    }
}

/// All shots, for one tick.
fn fly(world: &mut World, physics: &Physics2, foes: &[Foe], told: &mut Told) {
    let dt = Tick::DT as f32;
    for entity in world.having::<(&EnemyShot, &Transform2)>() {
        let Some(shot) = world.get_mut::<EnemyShot>(entity) else { continue };
        shot.velocity.y -= shot.gravity * dt;
        shot.left -= dt;
        let shot = shot.clone();
        let Some(place) = world.get_mut::<Transform2>(entity) else { continue };
        let (from, way) = (place.position, shot.velocity * f64::from(dt));
        place.position += way;
        if shot.turns {
            place.degrees = real::atan2(shot.velocity.y.into(), shot.velocity.x.into()).to_degrees() as f32;
        }
        let to = place.position;
        // The nearest point of its way to the middle of somebody counts, so that nobody is jumped over.
        let hits = |frame: Frame| {
            let along = ((frame.middle - from).dot(way) / way.length_squared().max(1e-9)).clamp(0., 1.);
            let off = frame.middle - (from + way * along);
            off.x.abs() < frame.half.x + shot.radius && off.y.abs() < frame.half.y + shot.radius
        };
        let friends = |who: Entity| shot.by.is_some_and(|by| health::are_friends(world, by, who));
        let hit = if shot.team.is_empty() {
            foes.iter().find(|foe| hits(foe.frame) && !foe.spared && !friends(foe.who)).map(|foe| foe.who)
        } else {
            let mut others = world.all::<Health>().filter(|(_, own)| !own.is_down() && own.team != shot.team);
            others.find(|(who, _)| hits(Frame::of(world, *who)) && !friends(*who)).map(|(who, _)| who)
        };
        if let Some(to) = hit {
            let push = shot.velocity.normalized() * f64::from(shot.push);
            let blow = Blow {
                to: Some(to),
                by: shot.by.filter(|by| world.contains(*by)),
                harm: shot.harm,
                at: Vec3::new(from.x, from.y, 0.),
                push: Vec3::new(push.x, push.y, 0.),
                ..Blow::default()
            };
            told.add(health::hurt(world, blow));
        }
        let is_stopped =
            || physics.ray(from, way, way.length() as f32 + shot.radius * 0.5, &Filter2::all().still()).is_some();
        if hit.is_some() || shot.left <= 0. || is_stopped() {
            told.events.push(Event { who: entity, what: What::Bursts, at: to, by: None });
            world.despawn(entity);
        }
    }
}

/// One enemy, for one tick.
struct Head<'a, 'b, C> {
    world: &'a mut World,
    step: &'a mut Step<'b, C>,
    physics: &'a Physics2,
    entity: Entity,
    frame: Frame,
    /// The world is seen from above.
    above: bool,
    foes: &'a [Foe],
    dangers: &'a [Danger],
    told: &'a mut Told,
}

impl<C> Head<'_, '_, C> {
    /// Tells whether it is still there.
    fn live(&mut self, own: &mut EnemyFlat) -> bool {
        if own.now.home.is_none() {
            self.wake(own);
        }
        let now = &mut own.now;
        now.ticks += 1;
        now.clean = now.clean.saturating_add(1);
        for left in [&mut now.wait, &mut now.tough, &mut now.mark] {
            *left = left.saturating_sub(1);
        }
        let Some((down, lost, poise)) =
            self.world.get::<Health>(self.entity).map(|own| (own.is_down(), own.lost, own.poise))
        else {
            return true;
        };
        if down {
            return self.fall(own);
        }
        if own.doing == Doing::Down {
            // Somebody has brought it back.
            *own = EnemyFlat { now: Now::default(), doing: Doing::Moves, ..own.clone() };
            return true;
        }
        let taken = lost - own.now.lost;
        own.now.lost = lost;
        if taken > 0.01 {
            // Nobody strikes from a place where he cannot be struck.
            for foe in self.foes.iter().filter(|foe| foe.spared) {
                self.world.get_mut::<Respite>(foe.who).into_iter().for_each(|own| own.from = None);
            }
            self.take(own, taken > poise);
        }
        self.sense(own);
        if !self.above {
            let body = self.body();
            // A hop and what falls on somebody tell it themselves.
            if body.on_ground && own.now.fell > 4. && own.doing != Doing::Acts {
                self.tell(What::Lands, None);
            }
            own.now.fell = if body.on_ground { 0. } else { -body.velocity.y };
        }
        match own.doing {
            Doing::Hurt => {
                self.walk(Vec2::ZERO);
                if own.now.ticks > 16 {
                    self.go_on(own, 0.15);
                }
            }
            Doing::Hides => self.hide(own),
            Doing::Slides => self.slide(own),
            _ => match own.does {
                Does::Walks => self.stroll(own),
                Does::Charges => self.charge(own),
                Does::Hops => self.hop(own),
                Does::Waves => self.wave(own),
                Does::Swoops => self.swoop(own),
                Does::Shoots => self.shoot(own),
                Does::Bites => self.bite(own),
                Does::Falls => self.drop(own),
                Does::Hunts => self.hunt(own),
            },
        }
        self.touch(own);
        true
    }

    fn wake(&mut self, own: &mut EnemyFlat) {
        let mut random = Random::new(self.entity.index() as u64 ^ self.step.tick.0 << 20);
        let looks = if own.looks != Vec2::ZERO {
            own.looks.normalized()
        } else {
            Vec2::new(if own.left { 1. } else { -1. }, 0.)
        };
        own.looks = looks;
        let place = self.world.get::<Transform2>(self.entity).map_or(Vec2::ZERO, |place| place.position);
        let side = if random.chance(0.5) { 1. } else { -1. };
        let (wait, round) = (random.whole(0, 40) as u32, random.range(0., 1.) as f32);
        // Two in the same wave look like one, so each begins somewhere else in it.
        own.now = Now {
            home: Some(place),
            side,
            wait,
            round,
            clean: 600,
            unseen: 600,
            random: Some(random),
            ..Now::default()
        };
        if matches!(own.does, Does::Waves | Does::Swoops)
            && let Some(body) = self.world.get_mut::<Character2>(self.entity)
        {
            body.gravity_scale = 0.;
        }
    }

    // --- What all of them can do

    fn place(&self) -> Vec2 {
        self.world.get::<Transform2>(self.entity).map_or(self.frame.middle, |place| place.position)
    }
    fn tell(&mut self, what: What, by: Option<Entity>) {
        self.told.events.push(Event { who: self.entity, what, at: self.frame.middle, by });
    }
    fn body(&self) -> Character2 {
        self.world.get::<Character2>(self.entity).cloned().unwrap_or_default()
    }
    /// From the side, only what is along the ground counts, unless it flies.
    fn walk(&mut self, way: Vec2) {
        if let Some(body) = self.world.get_mut::<Character2>(self.entity) {
            body.walk = way;
        }
    }
    fn begin(&mut self, own: &mut EnemyFlat, doing: Doing) {
        (own.doing, own.now.ticks, own.now.struck) = (doing, 0, false);
        match doing {
            Doing::Warns => {
                own.now.mark = 36;
                self.tell(What::Warns, None);
            }
            Doing::Acts => self.tell(What::Acts, None),
            _ => {}
        }
    }
    /// Back to what it does all day, and nothing dangerous for so many seconds.
    fn go_on(&mut self, own: &mut EnemyFlat, wait: f32) {
        self.begin(own, Doing::Moves);
        own.now.wait = own.now.wait.max(ticks(wait));
    }
    fn windup(own: &EnemyFlat) -> u32 {
        ticks(own.windup * [1.4, 1., 0.7][own.level as usize]).max(1)
    }
    fn rest(own: &mut EnemyFlat) -> u32 {
        let random = own.now.random.get_or_insert_with(|| Random::new(1));
        ticks(own.rest * [1.35, 1., 0.7][own.level as usize] * random.range(0.8, 1.2) as f32)
    }
    fn speed(own: &EnemyFlat) -> f32 {
        own.speed * [0.85, 1., 1.15][own.level as usize]
    }
    fn fast(own: &EnemyFlat) -> f32 {
        let suits = match (own.doing, own.does) {
            (Doing::Slides, _) => 8.5,
            (_, Does::Charges) => 6.5,
            (_, Does::Swoops) => 7.5,
            (_, Does::Falls) => 16.,
            (_, Does::Hops) => 4.,
            _ => 3.3,
        };
        own.fast.unwrap_or(suits) * [0.85, 1., 1.15][own.level as usize]
    }
    /// Only what stands still: the level.
    fn ray(&self, from: Vec2, way: Vec2, length: f32) -> Option<f32> {
        let filter = Filter2::all().still().without(self.entity);
        self.physics.ray(from, way, length, &filter).map(|hit| hit.distance)
    }
    fn is_clear(&self, from: Vec2, to: Vec2) -> bool {
        let way = to - from;
        way.length() < 0.05 || self.ray(from, way, way.length() as f32).is_none()
    }
    fn foe(&self, own: &EnemyFlat) -> Option<&Foe> {
        self.foes.iter().find(|foe| Some(foe.who) == own.now.foe)
    }

    fn sense(&mut self, own: &mut EnemyFlat) {
        own.now.unseen = if own.now.sees { 0 } else { own.now.unseen.saturating_add(1) };
        // A ray for each of them in each tick would be more than anybody notices.
        if !(self.step.tick.0 + self.entity.index() as u64).is_multiple_of(4) {
            return;
        }
        let me = self.frame.middle;
        let home = own.now.home.unwrap_or(me);
        // Whoever is too far from its home is no business of it any more.
        let leash = f64::from(own.leash.max(own.sight * 1.5));
        let is_here = |at: Vec2| own.leash <= 0. || at.distance_to(home) < leash;
        let sight = f64::from(own.sight) * if own.now.sees || own.now.unseen < 240 { 1.3 } else { 1. };
        let near = self
            .foes
            .iter()
            .map(|foe| (foe, foe.frame.middle.distance_to(me)))
            .filter(|(foe, far)| *far < sight && !foe.spared && is_here(foe.frame.middle))
            .filter(|(foe, _)| !health::are_friends(self.world, self.entity, foe.who))
            .min_by(|one, other| one.1.total_cmp(&other.1))
            .map(|(foe, _)| (foe.who, foe.frame.middle));
        let seen = near.filter(|(_, at)| self.is_clear(me, *at));
        let new = seen.is_some() && !own.now.sees && own.now.unseen > 240;
        own.now.sees = seen.is_some();
        // It forgets whoever has come back or has gone too far, and does not run after his steps.
        if own.now.foe.is_some_and(|who| {
            let foe = self.foes.iter().find(|foe| foe.who == who);
            foe.is_none_or(|foe| foe.spared || !is_here(foe.frame.middle)) || !is_here(me)
        }) && !own.now.sees
        {
            (own.now.foe, own.now.unseen) = (None, 600);
            own.now.trail.clear();
            if own.doing == Doing::Warns || own.does == Does::Swoops && own.doing == Doing::Acts {
                self.begin(own, Doing::Rests);
                own.now.wait = 30;
            }
        }
        if let Some((who, at)) = seen {
            (own.now.foe, own.now.unseen) = (Some(who), 0);
            if own.does != Does::Swoops || own.doing == Doing::Moves {
                own.now.goal = at;
            }
        }
        if new {
            self.tell(What::Notices, None);
        }
    }

    /// It was hurt. It stops, but not for ever: whoever is stopped twice in a row goes on through the third blow.
    fn take(&mut self, own: &mut EnemyFlat, stops: bool) {
        // Whoever strikes from behind is found.
        if let Some(foe) = self.foes.iter().min_by(|a, b| {
            let far = |foe: &Foe| foe.frame.middle.distance_to(self.frame.middle);
            far(a).total_cmp(&far(b))
        }) && own.now.foe.is_none()
        {
            (own.now.foe, own.now.goal) = (Some(foe.who), foe.frame.middle);
        }
        let runs = own.doing == Doing::Acts && matches!(own.does, Does::Charges | Does::Swoops);
        if !stops
            || runs
            || own.now.tough > 0
            || matches!(own.doing, Doing::Hides | Doing::Slides)
            || own.does == Does::Falls
        {
            return;
        }
        own.now.stops += 1;
        if own.now.stops >= 3 {
            (own.now.stops, own.now.tough) = (0, 100);
            return;
        }
        self.begin(own, Doing::Hurt);
    }

    /// Dead: it lies there for a moment, and is gone.
    fn fall(&mut self, own: &mut EnemyFlat) -> bool {
        if own.doing != Doing::Down {
            self.begin(own, Doing::Down);
            let flies = self.body().gravity_scale == 0. && !self.above;
            if let Some(body) = self.world.get_mut::<Character2>(self.entity)
                && flies
            {
                body.gravity_scale = 1.;
            }
        }
        self.walk(Vec2::ZERO);
        let ended = self.world.get::<SpriteAnimation>(self.entity).is_none_or(|own| own.finished);
        let long = own.now.ticks > 90 || ended && own.now.ticks > 24;
        if !own.goes || !long {
            return true;
        }
        self.tell(What::Gone, None);
        false
    }

    /// Whoever touches it is hurt, and whoever jumps on it hurts it.
    fn touch(&mut self, own: &mut EnemyFlat) {
        let touches = own.touch.unwrap_or(!matches!(own.does, Does::Hunts | Does::Bites));
        let me = self.world.get::<Character2>(self.entity).map_or(Vec2::ZERO, |body| body.velocity);
        for foe in self.foes {
            if !self.frame.touches(foe.frame, 0.07) || health::are_friends(self.world, self.entity, foe.who) {
                continue;
            }
            // It comes from above if its feet are in the upper half, and it does not go up.
            let high = foe.frame.feet().y - self.frame.feet().y > self.frame.half.y * 1.05;
            let lands = !self.above && high && foe.velocity.y - me.y.max(0.) < 0.6;
            if lands && own.stomp > 0. && own.does != Does::Falls {
                if own.now.clean > 8 {
                    self.stomped(own, foe);
                }
                own.now.clean = 0;
                continue;
            }
            let away = foe.frame.middle.x - self.frame.middle.x;
            let side = if away < 0. { -1. } else { 1. };
            if own.doing == Doing::Hides {
                // A kick.
                if own.now.clean > 12 {
                    own.looks = Vec2::new(-side, 0.);
                    self.begin(own, Doing::Slides);
                    self.tell(What::Kicked, Some(foe.who));
                }
                own.now.clean = 0;
                continue;
            }
            // On somebody's head is no place to stay.
            if self.body().ground == Some(foe.who)
                && let Some(body) = self.world.get_mut::<Character2>(self.entity)
            {
                (body.jump, body.velocity.x) = (7., if self.frame.middle.x < foe.frame.middle.x { -3.5 } else { 3.5 });
            }
            let harmless = own.doing == Doing::Hurt || own.doing == Doing::Slides && own.now.ticks < 18;
            // Below a block that falls is the only place where it hurts.
            let crushes = own.does != Does::Falls
                || own.doing == Doing::Acts
                    && foe.frame.middle.y < self.frame.middle.y
                    && self.frame.touches(foe.frame, 0.02);
            if touches && !harmless && crushes && own.harm > 0. {
                let push = if self.above {
                    (foe.frame.middle - self.frame.middle).normalized() * f64::from(own.push)
                } else {
                    Vec2::new(side * own.push * 0.9, own.push)
                };
                self.hurt(foe.who, own.harm, push);
            }
            own.now.clean = 0;
        }
    }

    fn hurt(&mut self, to: Entity, harm: f32, push: Vec2) {
        if self.foes.iter().any(|foe| foe.who == to && foe.spared) {
            return;
        }
        let at = (self.frame.middle + Frame::of(self.world, to).middle) * 0.5;
        let blow = Blow {
            to: Some(to),
            by: Some(self.entity),
            harm,
            at: Vec3::new(at.x, at.y, 0.),
            push: Vec3::new(push.x, push.y, 0.),
            ..Blow::default()
        };
        let hit = health::hurt(self.world, blow);
        self.told.add(hit);
    }

    fn stomped(&mut self, own: &mut EnemyFlat, foe: &Foe) {
        self.tell(What::Stomped, Some(foe.who));
        // The one who jumped goes up again. A `platformer` wants to know it too: `platformer::bounce`.
        let gravity = self.world.get::<Character2>(foe.who).map_or(20., |body| self.gravity(body));
        if let Some(body) = self.world.get_mut::<Character2>(foe.who) {
            body.velocity.y = (2. * gravity * own.bounce).sqrt();
            if body.on_ground {
                body.jump = body.velocity.y;
            }
        }
        if own.shell {
            let kicks = own.doing == Doing::Hides && own.now.ticks > 10;
            let away = if foe.frame.middle.x > self.frame.middle.x { -1. } else { 1. };
            own.looks = Vec2::new(away, 0.);
            self.begin(own, if kicks { Doing::Slides } else { Doing::Hides });
            return;
        }
        let at = foe.frame.feet();
        let blow = Blow {
            to: Some(self.entity),
            by: Some(foe.who),
            harm: own.stomp,
            at: Vec3::new(at.x, at.y, 0.),
            ..Blow::default()
        };
        let hit = health::hurt(self.world, blow);
        self.told.add(hit);
    }

    /// How hard somebody is pulled down, as a positive number.
    fn gravity(&self, body: &Character2) -> f32 {
        let scale = if body.gravity_scale == 0. { 1. } else { body.gravity_scale };
        (body.gravity.unwrap_or(-self.physics.gravity.y) * scale).abs().max(1.)
    }

    /// How far below a place the ground is, if that is not deeper.
    fn deep(&self, at: Vec2, most: f32) -> Option<f32> {
        self.ray(at, Vec2::new(0., -1.), most)
    }
    /// Whether it can go on this way, seen from the side, and stop within `brakes`: there is ground, and nothing on it that
    /// kills. Slopes are ground, and a step of half a unit.
    fn goes_on(&self, way: f32, brakes: f32) -> bool {
        let (feet, half) = (self.frame.feet(), self.frame.half.x);
        let far = half + 0.12 + brakes;
        let to = feet + Vec2::new(way * far, 0.);
        let ground = self.deep(to + Vec2::new(0., 0.3), 0.85).map(|deep| to.y + 0.3 - deep);
        // What looks like an edge can be a slope: is there a way down without a step?
        let ground = ground.or_else(|| {
            let steps = (far / 0.2).ceil().max(1.) as u32;
            let mut high = feet.y;
            for i in 0..=steps {
                let at = Vec2::new(feet.x + way * far * i as f32 / steps as f32, high + 0.3);
                // On a slope only its rear end stands on the ground.
                let most = if i == 0 { half + 0.6 } else { 0.85 };
                match self.deep(at, most) {
                    Some(deep) => high = at.y - deep,
                    None if i == steps => return None,
                    None => {}
                }
            }
            Some(high)
        });
        ground.is_some_and(|ground| !self.is_deadly(Vec2::new(to.x, ground - 0.1), Vec2::new(to.x, feet.y + 0.3)))
    }
    fn has_ground(&self, way: f32) -> bool {
        self.goes_on(way, 0.)
    }
    /// Whether spikes, water or an area that nobody enters begin on this way, straight down. Whoever is in such an area
    /// already lives there.
    fn is_deadly(&self, low: Vec2, high: Vec2) -> bool {
        let within = |at: Vec2, area: &Danger| {
            at.x > area.low.x && at.x < area.high.x && at.y > area.low.y && at.y < area.high.y
        };
        let areas = self.dangers.iter().filter(|area| area.whose != self.entity && !within(self.frame.middle, area));
        let mut areas = areas.filter(|area| low.x > area.low.x && low.x < area.high.x);
        if areas.any(|area| low.y < area.high.y && high.y > area.low.y) {
            return true;
        }
        let tagged = |at: Vec2| ["spikes", "water", "lava"].iter().any(|tag| self.step.is_tagged(self.world, at, tag));
        // The lowest place, and from there in steps that miss no tile.
        let count = ((high.y - low.y) / 0.5).ceil().max(1.) as u32;
        let mut places = (0..=count).map(|i| Vec2::new(low.x, low.y + (high.y - low.y) * i as f32 / count as f32));
        places.any(tagged) && !tagged(self.frame.middle)
    }
    /// Whether it may leap: along the curve of a jump `far` to this side and `up` at its start it comes down on ground that
    /// is no deeper than `deep`, and nothing there kills.
    fn may_leap(&self, way: f32, far: f32, up: f32, deep: f32) -> bool {
        let gravity = self.gravity(&self.body());
        let speed = far * gravity / (2. * up).max(0.1);
        let feet = self.frame.feet();
        let (mut at, mut velocity) = (feet + Vec2::new(0., 0.05), up);
        let part = 0.05;
        for _ in 0..80 {
            // To the side, unless a wall is there, and then up or down.
            let across = way * speed * part;
            let front = self.frame.half.x + across.abs();
            let walls = [0.1, self.frame.half.y * 1.6].map(|high| {
                let from = at + Vec2::new(0., high);
                self.ray(from, Vec2::new(way, 0.), front)
            });
            if walls.iter().all(Option::is_none) {
                at.x += across;
            }
            let fall = velocity * part - gravity * part * part * 0.5;
            velocity -= gravity * part;
            if fall < 0.
                && let Some(ground) = self.deep(at + Vec2::new(0., 0.1), 0.1 - fall)
            {
                let ground = at.y + 0.1 - ground;
                // It slides on for a moment, and its feet are as wide as it is.
                let slides = speed * speed / (2. * self.body().acceleration.max(1.));
                let column = |x: f32| !self.is_deadly(Vec2::new(x, ground - 0.1), Vec2::new(x, ground + 0.4));
                let ends = [-self.frame.half.x, 0., self.frame.half.x + slides].map(|off| at.x + way * off);
                let stands = self.deep(Vec2::new(at.x + way * slides, ground + 0.4), 0.8).is_some();
                return feet.y - ground <= deep && stands && ends.into_iter().all(column);
            }
            at.y += fall;
            if feet.y - at.y > deep + 0.5 {
                return false;
            }
        }
        false
    }
    fn has_wall(&self, own: &EnemyFlat, way: Vec2) -> bool {
        let long = (self.frame.half.x * way.x.abs() + self.frame.half.y * way.y.abs()) + 0.1;
        // A slope is no wall, so the ray is above the height of a step.
        let from =
            if self.above { self.frame.middle } else { self.frame.middle + Vec2::new(0., self.frame.half.y * 0.3) };
        let filter = Filter2::all().still().without(self.entity);
        let hit = self.physics.ray(from, way, long, &filter);
        let blocks = hit.is_some_and(|hit| self.above || hit.normal.y.abs() < 0.6);
        // Or somebody who does not go away.
        blocks || own.now.ticks > 20 && self.body().wall.is_some_and(|wall| wall.dot(way) < -0.6)
    }

    // --- What each of them does

    fn stroll(&mut self, own: &mut EnemyFlat) {
        let speed = Self::speed(own);
        if speed <= 0. {
            return self.walk(Vec2::ZERO);
        }
        if self.above {
            return self.wander(own);
        }
        let body = self.body();
        if !body.on_ground {
            return self.walk(Vec2::new(own.looks.x * speed, 0.));
        }
        let way = if own.looks.x < 0. { -1. } else { 1. };
        let home = own.now.home.unwrap_or_default();
        let far = own.range > 0. && (self.place().x - home.x) * way > own.range;
        let goes = self.is_way(own, way);
        let turns = far || !goes || self.has_wall(own, Vec2::new(way, 0.));
        // Whoever stands on nothing but a crumb would turn for ever.
        if turns && own.now.wait == 0 && (goes || self.is_way(own, -way)) {
            own.looks = Vec2::new(-way, 0.);
            (own.now.wait, own.now.ticks) = (9, 0);
        }
        // Right after a charge it does not turn yet, and waits at the edge.
        let goes = if own.looks.x == way { goes } else { self.is_way(own, own.looks.x) };
        self.walk(if goes { Vec2::new(own.looks.x * speed, 0.) } else { Vec2::ZERO });
    }

    /// Whether it goes on there of its own will. Whoever does not mind edges minds only what kills.
    fn is_way(&self, own: &EnemyFlat, way: f32) -> bool {
        if own.edges {
            return self.has_ground(way);
        }
        let front = self.frame.feet() + Vec2::new(way * (self.frame.half.x + 0.12), 0.3);
        let ground = self.deep(front, 6.).unwrap_or(0.4);
        !self.is_deadly(front - Vec2::new(0., ground + 0.1), front)
    }

    /// From above: to a place near home, a look around, and to the next one.
    fn wander(&mut self, own: &mut EnemyFlat) {
        let home = own.now.home.unwrap_or_default();
        let me = self.place();
        let range = if own.range > 0. { own.range } else { 2.5 };
        let way = own.now.goal - me;
        if own.now.wait > 0 && own.now.side > 0. {
            return self.walk(Vec2::ZERO);
        }
        let arrived = way.length() < 0.25 || own.now.wait == 0 || self.has_wall(own, way.normalized());
        if arrived {
            let random = own.now.random.get_or_insert_with(|| Random::new(1));
            own.now.goal = home + random.direction2() * random.range(0.2, 1.) * f64::from(range);
            let rests = own.now.side < 0.;
            own.now.side = if rests { 1. } else { -1. };
            own.now.wait = if rests { random.whole(30, 110) as u32 } else { 200 };
            own.now.ticks = 0;
            return self.walk(Vec2::ZERO);
        }
        own.looks = way.normalized();
        self.walk(own.looks * f64::from(Self::speed(own)));
    }

    fn charge(&mut self, own: &mut EnemyFlat) {
        let foe = self.foe(own).map(|foe| foe.frame);
        match own.doing {
            Doing::Warns => {
                self.walk(Vec2::ZERO);
                // It follows with its head until shortly before it runs.
                if let Some(foe) = foe
                    && own.now.ticks * 3 < Self::windup(own) * 2
                {
                    own.looks = self.toward(foe.middle);
                }
                if own.now.ticks >= Self::windup(own) {
                    self.begin(own, Doing::Acts);
                }
            }
            Doing::Acts => {
                let way = own.looks;
                let bumps = self.has_wall(own, way)
                    || self.body().wall.is_some_and(|wall| wall.dot(way) < -0.6 && own.now.ticks > 4);
                // It has to stop before the edge, and that takes longer for whoever is fast.
                let body = self.body();
                let brakes = body.velocity.x * body.velocity.x / (2. * body.acceleration.max(1.));
                let edge = !self.above
                    && body.on_ground
                    && (own.edges && !self.goes_on(way.x, brakes) || !self.is_way(own, way.x));
                // A little past whoever has jumped over it.
                let passed = foe.is_some_and(|foe| (foe.middle - self.frame.middle).dot(way) < -2.5);
                let long = own.now.ticks > ticks(own.sight * 1.6 / Self::fast(own).max(0.1));
                if bumps {
                    self.tell(What::Bumps, None);
                    let back = self.goes_on(-way.x, 0.6);
                    if !self.above
                        && let Some(body) = self.world.get_mut::<Character2>(self.entity)
                    {
                        body.velocity = Vec2::new(if back { -way.x * 2.5 } else { 0. }, 5.);
                    }
                }
                if bumps || edge || passed || long {
                    self.walk(Vec2::ZERO);
                    own.now.wait = Self::rest(own) / if bumps { 1 } else { 2 };
                    return self.begin(own, Doing::Rests);
                }
                self.walk(way * f64::from(Self::fast(own)));
            }
            Doing::Rests => {
                self.walk(Vec2::ZERO);
                if own.now.wait == 0 {
                    self.go_on(own, 0.4);
                }
            }
            _ => {
                let level = foe.is_some_and(|foe| self.above || (foe.middle.y - self.frame.middle.y).abs() < 1.2);
                let stands = self.above || self.body().on_ground;
                if own.now.sees && level && stands && own.now.wait == 0 {
                    self.walk(Vec2::ZERO);
                    return self.begin(own, Doing::Warns);
                }
                self.stroll(own);
            }
        }
    }
    /// Where somebody is, for whoever looks there: only left or right, seen from the side.
    fn toward(&self, to: Vec2) -> Vec2 {
        let way = to - self.frame.middle;
        if self.above { way.normalized() } else { Vec2::new(if way.x < 0. { -1. } else { 1. }, 0.) }
    }

    fn hop(&mut self, own: &mut EnemyFlat) {
        let body = self.body();
        match own.doing {
            Doing::Acts => {
                let lands = if self.above { own.now.ticks > 26 } else { body.on_ground && own.now.ticks > 4 };
                if lands {
                    self.tell(What::Lands, None);
                    self.walk(Vec2::ZERO);
                    own.now.wait = Self::rest(own);
                    self.begin(own, Doing::Rests);
                }
            }
            Doing::Warns => {
                self.walk(Vec2::ZERO);
                if own.now.ticks < Self::windup(own) / 2 {
                    return;
                }
                let gravity = self.gravity(&body);
                let up = (2. * gravity * own.height).sqrt();
                let air = if self.above { 0.44 } else { 2. * up / gravity };
                let most = Self::fast(own) * air;
                let wanted = match self.foe(own).filter(|_| own.now.sees) {
                    Some(foe) if self.above => (foe.frame.middle - self.frame.middle).length() as f32,
                    Some(foe) => (foe.frame.middle.x - self.frame.middle.x).abs(),
                    None => most * 0.6,
                };
                let mut far = wanted.min(most);
                // Without somebody to follow it stays near home, or comes nearer.
                let off = self.place() - own.now.home.unwrap_or_default();
                let keeps = own.range > 0. && !own.now.sees;
                let most = own.range.max(if self.above { off.length() as f32 } else { off.x.abs() });
                if self.above && keeps && (off + times(own.looks, far)).length() as f32 > most {
                    own.looks = -off.normalized();
                }
                if !self.above && (own.edges || keeps) {
                    // It looks where it would land. If there is nothing, not so far, and at last the other way. After
                    // somebody it hops down no deeper than it can hop up again.
                    let deep = if own.now.sees { own.height * 0.75 } else { 0.6 };
                    let lands = |way: f32, far: f32| {
                        !(keeps && (off.x + way * far).abs() > most)
                            && (!own.edges || self.may_leap(way, far, up, deep))
                    };
                    let way = own.looks.x;
                    match () {
                        () if lands(way, far) => {}
                        () if lands(way, far * 0.5) => far *= 0.5,
                        () if !own.now.sees && lands(-way, far) => own.looks.x = -own.looks.x,
                        () => far = 0.,
                    }
                    if !own.now.sees && self.has_wall(own, own.looks) {
                        own.looks.x = -own.looks.x;
                    }
                }
                let speed = own.looks * f64::from(far / air);
                if let Some(body) = self.world.get_mut::<Character2>(self.entity) {
                    body.walk = speed;
                    if self.above {
                        body.velocity = speed;
                    } else {
                        (body.jump, body.velocity.x) = (up, speed.x);
                    }
                }
                self.begin(own, Doing::Acts);
            }
            _ => {
                self.walk(Vec2::ZERO);
                if own.now.sees
                    && let Some(foe) = self.foe(own)
                {
                    own.looks = self.toward(foe.frame.middle);
                } else if self.above && own.now.ticks == 1 {
                    let random = own.now.random.get_or_insert_with(|| Random::new(1));
                    own.looks = random.direction2();
                }
                if own.now.wait == 0 && (self.above || body.on_ground) {
                    let sure = own.now.mark;
                    self.begin(own, Doing::Warns);
                    // Each hop has no "!" of its own: it would never end.
                    own.now.mark = sure;
                }
            }
        }
    }

    fn wave(&mut self, own: &mut EnemyFlat) {
        let speed = Self::speed(own);
        let home = own.now.home.unwrap_or_default();
        let at = self.place();
        let way = if own.looks.x < 0. { -1. } else { 1. };
        let far = own.range > 0. && (at.x - home.x) * way > own.range;
        if (far || self.has_wall(own, Vec2::new(way, 0.))) && own.now.wait == 0 {
            own.looks = Vec2::new(-way, 0.);
            (own.now.wait, own.now.ticks) = (12, 0);
        }
        // One round for every four units, or in two seconds.
        let rounds = f64::from((speed / 4.).max(0.5)) * Tick::DT;
        own.now.round = ((f64::from(own.now.round) + rounds) % 1.) as f32;
        let high = home.y + real::sinf(own.now.round * std::f32::consts::TAU) * own.height * 0.5;
        let up = ((high - at.y) * 6.).clamp(-6., 6.);
        self.walk(Vec2::new(own.looks.x * speed, up));
    }

    fn swoop(&mut self, own: &mut EnemyFlat) {
        let home = own.now.home.unwrap_or_default();
        let at = self.place();
        match own.doing {
            Doing::Warns => {
                self.walk(Vec2::new(0., 0.6));
                if let Some(foe) = self.foe(own)
                    && own.now.ticks * 4 < Self::windup(own) * 3
                {
                    // It aims at where its foe is then, and not where it will be: whoever moves is not hit.
                    let aim = foe.frame.middle;
                    own.looks = self.toward(aim);
                    own.now.goal = aim;
                }
                if own.now.ticks >= Self::windup(own) {
                    own.now.back = vec![at];
                    self.begin(own, Doing::Acts);
                }
            }
            Doing::Acts => {
                let way = own.now.goal - self.frame.middle;
                let near = way.length() < 0.35;
                let stops = own.now.ticks > 6 && self.body().wall.is_some() || self.has_wall(own, way.normalized());
                if near || stops || own.now.ticks > 80 {
                    return self.begin(own, Doing::Rests);
                }
                self.walk(way.normalized() * f64::from(Self::fast(own)));
            }
            Doing::Rests => {
                // Back to where it began to swoop, because that way was free, and then home.
                if own.now.back.last().is_some_and(|last| last.distance_to(at) < 0.3 || own.now.ticks > 240) {
                    own.now.back.clear();
                }
                let way = own.now.back.last().copied().unwrap_or(home) - at;
                if home.distance_to(at) < 0.3 {
                    let wait = own.rest;
                    return self.go_on(own, wait);
                }
                // First up, and then back. If something is in the way, straight on, and up again.
                let climbs = way.y > 0.4 && (own.now.ticks / 120).is_multiple_of(2);
                let up = if climbs { Vec2::new(way.x * 0.35, way.y) } else { way };
                self.walk(up.normalized() * f64::from(Self::speed(own).max(1.5) * 1.6));
            }
            _ => {
                let below = self.foe(own).is_some_and(|foe| foe.frame.middle.y < self.frame.middle.y - 0.5);
                if own.now.sees && own.now.wait == 0 && below {
                    return self.begin(own, Doing::Warns);
                }
                let range = own.range;
                own.range = if range > 0. { range } else { 1.5 };
                self.wave(own);
                own.range = range;
            }
        }
    }

    fn shoot(&mut self, own: &mut EnemyFlat) {
        let foe = self.foe(own).map(|foe| foe.frame);
        match own.doing {
            Doing::Warns => {
                self.walk(Vec2::ZERO);
                if let Some(foe) = foe
                    && own.now.sees
                {
                    own.looks = self.toward(foe.middle);
                    own.now.goal = foe.middle;
                }
                if own.now.ticks >= Self::windup(own) {
                    self.begin(own, Doing::Acts);
                    self.send(own);
                }
            }
            Doing::Acts => {
                self.walk(Vec2::ZERO);
                if own.now.ticks > 14 {
                    let wait = Self::rest(own);
                    self.begin(own, Doing::Moves);
                    own.now.wait = wait;
                }
            }
            _ if own.now.sees => {
                if let Some(foe) = foe {
                    own.looks = self.toward(foe.middle);
                    let way = foe.middle - self.frame.middle;
                    let far = way.length() as f32;
                    // From above it keeps away, and goes a little around. From the side it stands, and lets others come.
                    let keeps = match () {
                        () if !self.above => Vec2::ZERO,
                        () if far < own.sight * 0.45 => -way.normalized(),
                        () if far > own.sight * 0.85 => way.normalized(),
                        () => way.normalized().orthogonal() * f64::from(own.now.side * 0.5),
                    };
                    if keeps != Vec2::ZERO && self.has_wall(own, keeps.normalized()) {
                        own.now.side = -own.now.side;
                    }
                    self.walk(keeps * f64::from(Self::speed(own)));
                }
                if own.now.wait == 0 {
                    self.begin(own, Doing::Warns);
                }
            }
            _ => self.stroll(own),
        }
    }

    fn send(&mut self, own: &mut EnemyFlat) {
        let from = self.frame.middle + times(own.looks, self.frame.half.x + 0.1);
        let way = own.now.goal - from;
        let far = way.length().max(0.5);
        let shot = &own.shot;
        let speed = f64::from(shot.speed);
        // In a curve it takes as long as straight on, and is thrown higher for that.
        let time = far / speed;
        let straight = way.normalized() * speed;
        let velocity = straight + Vec2::new(0., shot.gravity * time as f32 * 0.5);
        for number in 0..shot.count {
            let off = (f64::from(number) - f64::from(shot.count - 1) * 0.5) * f64::from(shot.spread);
            let changes = Transform2::at(from);
            let Some(entity) = self.step.spawn(self.world, &shot.prefab, "shot", changes) else { continue };
            let known = self.world.get::<EnemyShot>(entity).cloned().unwrap_or_default();
            let velocity = turned(velocity, off);
            let ball = EnemyShot { velocity, gravity: shot.gravity, harm: shot.harm, by: Some(self.entity), ..known };
            self.world.insert(entity, ball);
        }
        self.tell(What::Shoots, None);
    }

    fn bite(&mut self, own: &mut EnemyFlat) {
        self.walk(Vec2::ZERO);
        let foe = self.foe(own).map(|foe| (foe.who, foe.frame));
        let near = foe.filter(|(_, foe)| self.frame.gap(*foe) < own.reach);
        match own.doing {
            Doing::Warns if own.now.ticks >= Self::windup(own) => self.begin(own, Doing::Acts),
            Doing::Warns => {}
            Doing::Acts => {
                if own.now.ticks > 8
                    && !own.now.struck
                    && let Some((who, foe)) = near
                {
                    own.now.struck = true;
                    let away = (foe.middle - self.frame.middle).normalized();
                    let push = if self.above { away } else { Vec2::new(away.x, 0.9) };
                    self.hurt(who, own.harm, times(push, own.push));
                }
                if own.now.ticks > 18 {
                    own.now.wait = Self::rest(own);
                    self.begin(own, Doing::Rests);
                }
            }
            Doing::Rests if own.now.wait > 0 => {}
            Doing::Rests => self.go_on(own, 0.),
            _ if near.is_some() && own.now.sees => self.begin(own, Doing::Warns),
            _ => {}
        }
    }

    fn drop(&mut self, own: &mut EnemyFlat) {
        let home = own.now.home.unwrap_or_default();
        let dt = Tick::DT as f32;
        let mut at = self.place();
        match own.doing {
            Doing::Warns => {
                // It shakes itself loose.
                let shakes = if (own.now.ticks / 3).is_multiple_of(2) { 0.035 } else { -0.035 };
                at.x = home.x + shakes;
                if own.now.ticks >= Self::windup(own) {
                    at = home;
                    own.now.speed = 0.;
                    self.begin(own, Doing::Acts);
                }
            }
            Doing::Acts => {
                own.now.speed = (own.now.speed + 46. * dt).min(Self::fast(own));
                let way = own.now.speed * dt;
                let below = [-0.8, 0., 0.8].into_iter().filter_map(|side| {
                    let from = self.frame.feet() + Vec2::new(self.frame.half.x * side, 0.05);
                    self.ray(from, Vec2::new(0., -1.), way + 0.05)
                });
                let ground = below.fold(f32::MAX, f32::min);
                if ground < f32::MAX {
                    at.y -= (ground - 0.05).max(0.);
                    self.tell(What::Bumps, None);
                    own.now.wait = Self::rest(own);
                    self.begin(own, Doing::Rests);
                } else if own.now.ticks > 240 {
                    // There is no ground. It is somewhere below the level.
                    self.begin(own, Doing::Rests);
                } else {
                    at.y -= way;
                }
            }
            Doing::Rests if own.now.wait > 0 => {}
            Doing::Rests => {
                at = at.move_toward(home, f64::from(Self::speed(own).max(0.5) * 1.3 * dt));
                if at.distance_to(home) < 0.01 {
                    at = home;
                    self.go_on(own, 0.4);
                }
            }
            _ => {
                let below = self.foes.iter().filter(|foe| !foe.spared).any(|foe| {
                    let off = foe.frame.middle - self.frame.middle;
                    // Somebody who runs is not there any more when it lands, so it begins a little earlier.
                    let soon = off.x + foe.velocity.x * 0.25;
                    let near = off.x.abs().min(soon.abs()) < self.frame.half.x + foe.frame.half.x + 0.35;
                    near && off.y < 0.
                        && off.y > -own.sight
                        && self.is_clear(self.frame.feet() - Vec2::new(0., 0.1), foe.frame.middle)
                });
                if below && own.now.wait == 0 {
                    self.begin(own, Doing::Warns);
                }
            }
        }
        if let Some(place) = self.world.get_mut::<Transform2>(self.entity) {
            place.position = at;
        }
    }

    fn hide(&mut self, own: &mut EnemyFlat) {
        self.walk(Vec2::ZERO);
        if own.now.ticks > 300 {
            self.go_on(own, 0.5);
        }
    }

    /// A shell that was kicked goes on until a wall, and back.
    fn slide(&mut self, own: &mut EnemyFlat) {
        let way = if own.looks.x < 0. { -1. } else { 1. };
        if self.has_wall(own, Vec2::new(way, 0.)) && own.now.wait == 0 {
            own.looks = Vec2::new(-way, 0.);
            own.now.wait = 6;
            self.tell(What::Bumps, None);
        }
        self.walk(Vec2::new(own.looks.x * Self::fast(own), 0.));
        for other in self.world.having::<&EnemyFlat>() {
            let is_down = self.world.get::<Health>(other).is_none_or(|own| own.is_down());
            if other == self.entity || is_down || !self.frame.touches(Frame::of(self.world, other), 0.05) {
                continue;
            }
            let at = Frame::of(self.world, other).middle;
            // By nobody: friends would not hurt each other.
            let push = Vec3::new(own.looks.x * 6., 7., 0.);
            let blow = Blow { to: Some(other), harm: 1000., at: Vec3::new(at.x, at.y, 0.), push, ..Blow::default() };
            let hit = health::hurt(self.world, blow);
            self.told.add(hit);
        }
        if own.now.ticks > 480 {
            self.begin(own, Doing::Hides);
        }
    }

    fn hunt(&mut self, own: &mut EnemyFlat) {
        if own.now.sees {
            // Its way home, and the way of its foe, a crumb for every step.
            let (at, goal) = (self.place(), own.now.goal);
            if own.now.back.last().is_none_or(|last| last.distance_to(at) > 0.8) {
                own.now.back.push(at);
            }
            own.now.trail.clear();
            own.now.trail.push(goal);
        } else if let Some(foe) = self.foe(own)
            && own.now.unseen < 240
        {
            // It is still at its heels, and knows where it went.
            let at = foe.frame.middle;
            if own.now.trail.last().is_none_or(|last| last.distance_to(at) > 0.6) {
                own.now.trail.push(at);
            }
        }
        if own.now.back.len() > 80 {
            own.now.back.remove(0);
        }
        match own.doing {
            Doing::Warns => {
                self.walk(Vec2::ZERO);
                if let Some(foe) = self.foe(own)
                    && own.now.ticks * 3 < Self::windup(own) * 2
                {
                    own.looks = self.toward(foe.frame.middle);
                }
                if own.now.ticks >= Self::windup(own) {
                    self.begin(own, Doing::Acts);
                }
            }
            Doing::Acts => self.strike(own),
            Doing::Rests => {
                // A step back, and then around it.
                let foe = self.foe(own).map(|foe| foe.frame.middle);
                let way = foe.map_or(Vec2::ZERO, |foe| self.toward(foe));
                let back = if own.now.ticks < 40 { -way } else { Vec2::ZERO };
                self.go(own, times(back, Self::fast(own) * 0.45));
                if own.now.wait == 0 {
                    self.go_on(own, 0.);
                }
            }
            _ if own.now.sees || !own.now.trail.is_empty() && own.now.unseen < 420 => self.chase(own),
            _ if !own.now.back.is_empty() => self.go_home(own),
            _ => {
                own.now.trail.clear();
                self.stroll(own);
            }
        }
    }

    fn strike(&mut self, own: &mut EnemyFlat) {
        // It steps in, and that is when it strikes.
        let speed = if own.now.ticks < 9 { Self::fast(own) * 1.5 } else { 0. };
        self.go(own, times(own.looks, speed));
        if own.now.ticks >= 5 && own.now.ticks < 14 && !own.now.struck {
            for foe in self.foes {
                let way = foe.frame.middle - self.frame.middle;
                let is_before = way.normalized().dot(own.looks) > 0.35 || way.length() < 0.5;
                if self.frame.gap(foe.frame) > own.reach
                    || !is_before
                    || health::are_friends(self.world, self.entity, foe.who)
                {
                    continue;
                }
                own.now.struck = true;
                let push = if self.above {
                    times(own.looks, own.push)
                } else {
                    Vec2::new(own.looks.x * own.push * 0.8, own.push * 0.7)
                };
                self.hurt(foe.who, own.harm, push);
            }
        }
        if own.now.ticks > 20 {
            own.now.wait = Self::rest(own);
            self.begin(own, Doing::Rests);
        }
    }

    fn chase(&mut self, own: &mut EnemyFlat) {
        let me = self.frame.middle;
        // To the last crumb that it can go to straight.
        let next = own.now.trail.iter().rposition(|to| self.is_clear(me, *to)).unwrap_or(0);
        own.now.trail.drain(..next);
        let Some(goal) = own.now.trail.first().copied() else { return self.stroll(own) };
        let foe = self.foe(own).filter(|_| own.now.sees).map(|foe| foe.frame);
        let Some(foe) = foe else {
            if goal.distance_to(me) < 0.4 {
                own.now.trail.remove(0);
            }
            own.looks = self.toward(goal);
            return self.go(own, times((goal - me).normalized(), Self::fast(own)));
        };
        let gap = self.frame.gap(foe);
        own.looks = self.toward(foe.middle);
        let level = self.above || (foe.middle.y - me.y).abs() < 1.;
        let is_free = self.busy(own) < own.together.max(1);
        if gap < own.reach * 0.75 && level && own.now.wait == 0 && is_free {
            self.walk(Vec2::ZERO);
            return self.begin(own, Doing::Warns);
        }
        // Whoever has to wait stays outside, and goes around.
        let waits = own.now.wait > 0 || !is_free;
        let room = if waits { own.reach * 1.6 + 0.6 } else { own.reach * 0.5 };
        let way = (foe.middle - me).normalized();
        let around = if waits && self.above { times(way.orthogonal(), own.now.side) } else { Vec2::ZERO };
        let speed = match () {
            () if gap > room + 0.3 => times(way, Self::fast(own)) + around * 0.4,
            () if waits && gap < room => times(way, -0.6 * Self::fast(own)) + around * 0.5,
            () => around * 0.8,
        };
        if around != Vec2::ZERO && own.now.ticks > 20 && self.has_wall(own, around.normalized()) {
            (own.now.side, own.now.ticks) = (-own.now.side, 0);
        }
        self.go(own, speed);
    }

    /// How many others are about to strike at its foe.
    fn busy(&self, own: &EnemyFlat) -> u32 {
        let strikes = |other: &EnemyFlat| {
            other.does == Does::Hunts
                && other.now.foe == own.now.foe
                && matches!(other.doing, Doing::Warns | Doing::Acts)
        };
        self.world.all::<EnemyFlat>().filter(|(_, other)| strikes(other)).count() as u32
    }

    /// The way that it came.
    fn go_home(&mut self, own: &mut EnemyFlat) {
        let me = self.place();
        own.now.trail.clear();
        // The oldest place that it can go to straight.
        let next = own.now.back.iter().position(|to| self.is_clear(me, *to));
        if let Some(next) = next {
            own.now.back.truncate(next + 1);
        }
        let Some(to) = own.now.back.last().copied() else { return };
        if to.distance_to(me) < 0.4 || own.now.ticks > 900 {
            own.now.back.pop();
        }
        own.looks = self.toward(to);
        self.go(own, times((to - me).normalized(), Self::speed(own)));
    }

    /// Walk there. Seen from the side it jumps over gaps and up steps, if it can, and does not run into nothing.
    fn go(&mut self, own: &mut EnemyFlat, way: Vec2) {
        if self.above || way == Vec2::ZERO {
            return self.walk(way);
        }
        let body = self.body();
        let speed = way.length() as f32;
        let side = if way.x < 0. { -1. } else { 1. };
        let flat = Vec2::new(side * speed, 0.);
        if !body.on_ground {
            return;
        }
        let gravity = self.gravity(&body);
        let up = (2. * gravity * own.height).sqrt();
        let far = speed * 2. * up / gravity;
        let goal = own.now.goal;
        let (off, high) = ((goal.x - self.frame.middle.x) * side, goal.y - self.frame.middle.y);
        if off < 0.15 && high.abs() < 1. {
            return self.walk(Vec2::ZERO);
        }
        let wall = self.has_wall(own, Vec2::new(side, 0.));
        let gap = !self.has_ground(side);
        let mut jumps = wall && own.height > 0.;
        if gap && own.edges {
            // Over it if there is something on the other side, and down if that is not deep.
            if own.height <= 0. || !self.may_leap(side, far, up, 1.6) {
                return self.walk(Vec2::ZERO);
            }
            jumps = true;
        }
        // Its foe is on something above it.
        jumps |= own.height > 0. && high > 1. && high < own.height + 0.6 && off < 2.4 && own.now.ticks > 30;
        self.walk(flat);
        // Not onto spikes on the other side of the wall either.
        jumps &= !own.edges || gap || self.may_leap(side, far, up, 1.6);
        if jumps && let Some(body) = self.world.get_mut::<Character2>(self.entity) {
            (body.jump, body.velocity.x) = (up, flat.x);
            own.now.ticks = 0;
        }
    }
}

/// So often as long.
fn times(way: Vec2, by: f32) -> Vec2 {
    way * f64::from(by)
}

fn turned(way: Vec2, degrees: f64) -> Vec2 {
    let (sin, cos) = (real::sin(degrees.to_radians()), real::cos(degrees.to_radians()));
    let (x, y) = (f64::from(way.x), f64::from(way.y));
    Vec2::new((x * cos - y * sin) as _, (x * sin + y * cos) as _)
}

/// Pictures, dust and sounds for all of that, after [`step`]. A sheet of pictures shows its clips, and a part with the
/// name `body` is turned and squashed. Leave it out to do it yourself: `doing` and `looks` say what somebody does.
pub fn show<C>(world: &mut World, step: &mut Step<C>, told: &Told) {
    if step.is_frozen(world) {
        return;
    }
    world.each::<(&EnemyFlat, &mut Sprite, Option<&mut SpriteAnimation>, Option<&Character2>)>(
        |_, (own, sprite, animation, body)| {
            if own.looks.x.abs() > 0.05 && own.does != Does::Falls {
                sprite.flip_x = (own.looks.x < 0.) != own.left;
            }
            sprite.stretch = pose(own, false);
            let tick = own.now.ticks;
            let red = if own.doing == Doing::Warns { 0.18 + 0.16 * f64::from(own.now.ticks / 4 % 2) } else { 0. };
            let white = if matches!(own.doing, Doing::Hurt | Doing::Down) && tick < 5 { 0.75 } else { 0. };
            sprite.flash =
                if white > 0. { Color::WHITE.with_alpha(white) } else { Color::hex(0xff4a2eff).with_alpha(red) };
            if let Some(animation) = animation {
                clip(own, animation, body);
            }
        },
    );
    for who in world.having::<&EnemyFlat>() {
        hold(world, who);
        // A picture made of parts.
        let body = world.children(who).iter().copied().find(|part| world.label(*part).ends_with("body"));
        let Some((body, own)) = body.zip(world.get::<EnemyFlat>(who)) else { continue };
        let side = if (own.looks.x < 0.) != own.left && own.does != Does::Falls { -1. } else { 1. };
        let scale = pose(own, true) * Vec2::new(side, 1.);
        if let Some(place) = world.get_mut::<Transform2>(body) {
            place.scale = scale;
        }
    }
    for event in &told.events {
        let (at, sound, volume, effect) = match event.what {
            What::Warns => (event.at, "", 1., ""),
            What::Acts => (event.at, "whoosh", 0.35, ""),
            What::Shoots => (event.at, "spell", 0.5, "enemy-flat-puff"),
            What::Bumps => (event.at, "thud", 0.7, "enemy-flat-dust"),
            What::Lands => (event.at, "thud", 0.2, ""),
            What::Stomped => (event.at, "punch", 0.7, "enemy-flat-star"),
            What::Kicked => (event.at, "kick", 0.7, "enemy-flat-star"),
            What::Bursts => (event.at, "", 1., "enemy-flat-puff"),
            What::Notices | What::Gone => continue,
        };
        if !sound.is_empty() {
            step.sound(sound, at).volume = volume;
        }
        if !effect.is_empty() {
            step.effect(world, effect, at);
        }
    }
}

/// It draws itself together and trembles before it comes, and is long for a moment when it does. Without a clip for its
/// end it is `squashed` then.
fn pose(own: &EnemyFlat, squashed: bool) -> Vec2 {
    let tick = own.now.ticks as f32;
    match own.doing {
        Doing::Warns => {
            let low = (tick / 10.).min(1.);
            let shake = if (own.now.ticks / 3).is_multiple_of(2) { 0.02 } else { -0.02 };
            Vec2::new(1. + 0.1 * low + shake, 1. - 0.12 * low)
        }
        Doing::Acts if tick < 10. => Vec2::new(1. - 0.08 * (1. - tick / 10.), 1. + 0.12 * (1. - tick / 10.)),
        Doing::Rests if own.does == Does::Hops && tick < 9. => Vec2::new(1.12 - tick * 0.013, 0.86 + tick * 0.015),
        Doing::Down if squashed => Vec2::new(1.15 + tick.min(10.) * 0.02, 0.8 - tick.min(10.) * 0.05),
        Doing::Hurt | Doing::Down if tick < 10. => Vec2::new(1.15 - tick * 0.015, 0.8 + tick * 0.02),
        _ => Vec2::ONE,
    }
}

/// A part with the name `weapon` goes along: back in the windup, and around in the strike.
fn hold(world: &mut World, who: Entity) {
    let part = world.children(who).iter().copied().find(|part| world.label(*part).ends_with("weapon"));
    let Some(part) = part else { return };
    let Some(place) = world.get::<Transform2>(part).copied() else { return };
    let Some(own) = world.get_mut::<EnemyFlat>(who) else { return };
    let (at, degrees) = *own.now.held.get_or_insert((place.position, place.degrees));
    let side = if (own.looks.x < 0.) != own.left { -1. } else { 1. };
    let tick = own.now.ticks as f32;
    let (turn, out) = match own.doing {
        Doing::Warns => (75. * (tick / 12.).min(1.), -0.08),
        Doing::Acts if own.does == Does::Hunts => (75. - 185. * (tick / 7.).min(1.), 0.3 * (1. - tick / 21.).max(0.)),
        Doing::Rests if tick < 12. => (-110. * (1. - tick / 12.), 0.),
        _ => (0., 0.),
    };
    let is_down = own.doing == Doing::Down;
    if let Some(place) = world.get_mut::<Transform2>(part) {
        place.position = Vec2::new((at.x + out) * side, at.y);
        place.degrees = (degrees + turn) * f32::from(side as i8);
    }
    if let Some(sprite) = world.get_mut::<Sprite>(part) {
        (sprite.flip_x, sprite.visible) = (side < 0., !is_down);
    }
}

fn clip(own: &EnemyFlat, animation: &mut SpriteAnimation, body: Option<&Character2>) {
    let velocity = body.map_or(Vec2::ZERO, |body| body.velocity);
    let above = body.is_some_and(|body| body.top_down);
    let flies = matches!(own.does, Does::Waves | Does::Swoops);
    let in_air = !above && !flies && body.is_some_and(|body| !body.on_ground);
    let speed = if above { velocity.length() as f32 } else { velocity.x.abs() };
    let anew = own.now.ticks <= 1;
    let has = |names: &[&'static str]| {
        names.iter().find(|name| own.clips.iter().any(|clip| clip == **name)).copied().unwrap_or("idle")
    };
    let (name, once) = match own.doing {
        Doing::Down => (has(&["die", "hurt"]), true),
        Doing::Hurt => (has(&["hurt"]), true),
        Doing::Hides if own.now.ticks > 270 => (has(&["peek", "hide"]), false),
        Doing::Hides | Doing::Slides => (has(&["hide", "idle"]), false),
        Doing::Acts if matches!(own.does, Does::Shoots | Does::Bites | Does::Hunts | Does::Swoops) => {
            (has(&["strike", "fly", "walk"]), true)
        }
        Doing::Acts if own.does == Does::Falls => (has(&["fall", "idle"]), false),
        Doing::Warns if own.does == Does::Falls => (has(&["wake", "idle"]), false),
        Doing::Rests if own.does == Does::Falls && own.now.wait > 0 => (has(&["land", "idle"]), false),
        _ if own.does == Does::Falls => (has(&["sleep", "idle"]), false),
        _ if in_air && velocity.y > 0.5 => (has(&["jump", "idle"]), false),
        _ if in_air => (has(&["fall", "jump", "idle"]), false),
        _ if flies => (has(&["fly", "walk"]), false),
        _ if speed > 3. => (has(&["run", "walk"]), false),
        _ if speed > 0.15 => (has(&["walk"]), false),
        _ => ("idle", false),
    };
    // A sheet with a clip for each side, such as `walk-down`, `walk-up` and `walk-side`, is known by the one it shows.
    let sided = ["-down", "-up", "-side"].iter().any(|side| animation.clip.ends_with(side));
    let side = match own.looks {
        looks if looks.x.abs() >= looks.y.abs() => "side",
        looks if looks.y > 0. => "up",
        _ => "down",
    };
    let shown = if sided { &format!("{name}-{side}") } else { name };
    if once && anew {
        animation.restart(shown);
    } else {
        animation.play(shown);
    }
    // Its feet go as fast as the ground.
    animation.speed = match name {
        "walk" if !flies => (speed / 1.4).clamp(0.6, 2.6),
        _ => 1.,
    };
}

/// The "!" above whoever is about to do something. In `draw`.
pub fn draw(world: &World, frame: &mut agentengine_game::Frame) {
    for (who, own) in world.all::<EnemyFlat>() {
        if own.now.mark == 0 || matches!(own.doing, Doing::Down | Doing::Hurt) {
            continue;
        }
        let at = frame.place2(who).position;
        let half = Frame::of(world, who);
        let above = half.middle.y - world.get::<Transform2>(who).map_or(0., |place| place.position.y) + half.half.y;
        let age = 36_u32.saturating_sub(own.now.mark) as f32;
        let grown = if age < 6. { 0.4 + 0.14 * age } else { (1.24 - 0.04 * (age - 6.)).max(1.) };
        let soft = f64::from((own.now.mark as f32 / 8.).min(1.));
        let foot = at + Vec2::new(0., above + 0.28);
        let (dark, light) = (Color::hex(0x2a1a14ff).with_alpha(soft), Color::hex(0xffd23fff).with_alpha(soft));
        let mut over = frame.over();
        for (color, wide) in [(dark, 0.07), (light, 0.)] {
            let size = |x: f32, y: f32| Vec2::new(x * grown + wide * 2., y * grown + wide * 2.);
            over.rounded(foot + Vec2::new(0., 0.36 * grown), size(0.15, 0.36), 0.075 * grown + wide, color);
            over.rounded(foot + Vec2::new(0., 0.06 * grown), size(0.15, 0.14), 0.07 * grown + wide, color);
        }
    }
}

pub fn types(types: &mut Types) {
    types.add::<EnemyFlat>().add::<EnemyShot>().add::<Shunned>().add::<Respite>();
}
