//! Who can take how much, who belongs together, and what a blow does.
use agentengine_game::prelude::*;
use agentengine_game::reflect::Reader;
use agentengine_game::{Place, Spot};
use std::collections::BTreeMap;

/// How much somebody or something can take.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Health {
    /// When it is whole.
    #[reflect(min = 0)]
    pub most: f32,
    /// What has been taken off. At `most` it is down.
    #[reflect(min = 0)]
    pub lost: f32,
    /// Those of one team do not hurt each other. Without a name it is everybody's enemy.
    pub team: String,
    /// How much of a kind of harm gets through: `{ fire = 0, ice = 2 }` is safe from fire and hates ice.
    pub takes: BTreeMap<String, f32>,
    /// Points that armour keeps off each blow, but never more than four fifths of it. An ailment goes through.
    #[reflect(min = 0)]
    pub armour: f32,
    /// A blow that takes less than this does not stop it in what it does. For whoever is large, or in heavy armour.
    #[reflect(min = 0)]
    pub poise: f32,
    /// Ticks after a blow in which nothing else hurts. 0 is for enemies, about 40 for a player.
    pub mercy: u32,
    /// Ticks for which nothing hurts now, such as during a dodge.
    pub safe: u32,
    /// Points that come back in a second, once `rest` seconds have passed since the last blow.
    #[reflect(min = 0)]
    pub heals: f32,
    #[reflect(min = 0)]
    pub rest: f32,
    /// Ticks since the last blow.
    pub calm: u32,
    /// Whoever walks and is down is in nobody's way: others walk over it, and shots pass. Its collider is a sensor then.
    pub clears: bool,
    /// What goes on hurting it: it burns, it is poisoned. See [`Health::ail`].
    pub ailments: Vec<Ailment>,
}

/// Harm that goes on for a while.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Ailment {
    /// Such as `fire` or `poison`, for `takes` and for whoever shows it.
    pub kind: String,
    /// Points in a second. They are taken twice in a second.
    #[reflect(min = 0)]
    pub harm: f32,
    /// How long it still goes on.
    #[reflect(min = 0)]
    pub seconds: f32,
    /// Whose doing it is. It gets the points for a death.
    pub by: Option<Entity>,
}

impl Default for Health {
    fn default() -> Self {
        Self {
            most: 100.,
            lost: 0.,
            team: String::new(),
            takes: BTreeMap::new(),
            armour: 0.,
            poise: 0.,
            mercy: 0,
            safe: 0,
            heals: 0.,
            rest: 3.,
            calm: 1 << 20,
            clears: true,
            ailments: Vec::new(),
        }
    }
}

impl Health {
    pub fn new(most: f32, team: &str) -> Self {
        Self { most, team: team.into(), ..Self::default() }
    }
    /// The points that are left.
    pub fn left(&self) -> f32 {
        (self.most - self.lost).max(0.)
    }
    /// The same from 0 to 1, for a bar.
    pub fn share(&self) -> f32 {
        if self.most > 0. { self.left() / self.most } else { 0. }
    }
    pub fn is_down(&self) -> bool {
        self.lost >= self.most
    }
    /// Give points back, and tell how many there was room for. Who is down stays down: that takes [`revive`].
    ///
    /// [`revive`]: Self::revive
    pub fn heal(&mut self, points: f32) -> f32 {
        if self.is_down() {
            return 0.;
        }
        let given = points.clamp(0., self.lost);
        self.lost -= given;
        given
    }
    /// Up again with this share of its points, from 0 to 1, and safe for a second and a half.
    pub fn revive(&mut self, share: f32) {
        self.lost = self.most * (1. - share.clamp(0.01, 1.));
        self.safe = 90;
        self.ailments.clear();
    }
    /// Let something go on hurting it. The same kind twice does not add up: the stronger one counts, and the longer.
    pub fn ail(&mut self, ailment: Ailment) {
        if self.is_down() || ailment.seconds <= 0. {
            return;
        }
        match self.ailments.iter_mut().find(|known| known.kind == ailment.kind) {
            Some(known) => {
                known.harm = known.harm.max(ailment.harm);
                known.seconds = known.seconds.max(ailment.seconds);
                known.by = ailment.by.or(known.by);
            }
            None => self.ailments.push(ailment),
        }
    }
    /// End an ailment, for water on a fire or an antidote. Tells whether there was one.
    pub fn cure(&mut self, kind: &str) -> bool {
        let before = self.ailments.len();
        self.ailments.retain(|ailment| ailment.kind != kind);
        self.ailments.len() < before
    }
    pub fn ails(&self, kind: &str) -> bool {
        self.ailments.iter().any(|ailment| ailment.kind == kind)
    }
}

/// It is down and in nobody's way. [`step`] takes this off again when it is revived.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Fallen {
    /// Where it came to rest. Whoever walks over it does not shove it from there. To drag it along, write its place here.
    #[reflect(live)]
    pub at: Option<Vec3>,
}

/// Who is heard when it strikes, is hurt and dies: `voice = "man"` plays the sounds `man-strike`, `man-hurt` and
/// `man-die`. `sound/combat` has them for `man`, `woman`, `brute` and `bones`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Voice(pub String);

impl Voice {
    /// The name of the sound for `strike`, `hurt` or `die`. Without a voice there is none, and bones say nothing when they
    /// strike.
    pub fn of(&self, what: &str) -> Option<String> {
        let silent = self.0.is_empty() || self.0 == "bones" && what == "strike";
        (!silent).then(|| format!("{}-{what}", self.0))
    }
}

/// A shield, for whoever has [`Health`] too. While it is `up` it stops what comes from the front. `system/fight` raises
/// it for a fighter, and it can stand still as well, before a door or around a robot.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Guard {
    pub up: bool,
    /// Ticks since it went up.
    pub ticks: u32,
    /// How many points it stops before it breaks.
    #[reflect(min = 0)]
    pub most: f32,
    /// What it has stopped already. At `most` it is broken, and stays down until half of it is back.
    #[reflect(min = 0)]
    pub worn: f32,
    /// How far to each side of the front it covers, in degrees. 180 is all around.
    #[reflect(min = 0, max = 180)]
    pub cover: f32,
    /// A blow so soon after it went up, in ticks, is parried: it wears off nothing, and whoever struck stands open. 0 is
    /// never.
    pub parry: u32,
    /// Points that come back in a second, once it has stopped nothing for `rest` seconds.
    #[reflect(min = 0)]
    pub heals: f32,
    #[reflect(min = 0)]
    pub rest: f32,
    /// Ticks since it has stopped something.
    pub calm: u32,
    /// It gave way, and cannot go up yet.
    pub broken: bool,
}

impl Default for Guard {
    fn default() -> Self {
        Self {
            up: false,
            ticks: 0,
            most: 40.,
            worn: 0.,
            cover: 80.,
            parry: 9,
            heals: 15.,
            rest: 1.,
            calm: 1 << 20,
            broken: false,
        }
    }
}

impl Guard {
    /// From 0 to 1, for a bar.
    pub fn share(&self) -> f32 {
        if self.most > 0. { (1. - self.worn / self.most).clamp(0., 1.) } else { 0. }
    }
    /// Hold it up in this tick, or let it down. A broken one stays down.
    pub fn raise(&mut self, up: bool) {
        let up = up && !self.broken;
        self.ticks = if up && self.up { self.ticks.saturating_add(1) } else { 0 };
        self.up = up;
    }
    fn stop(&mut self, harm: f32) -> Outcome {
        if self.ticks < self.parry {
            return Outcome::Parried;
        }
        self.worn = (self.worn + harm).min(self.most);
        self.calm = 0;
        if self.worn < self.most {
            return Outcome::Blocked;
        }
        (self.broken, self.up, self.ticks) = (true, false, 0);
        Outcome::Broken
    }
}

/// Something that hurts somebody: of a sword, a shot, a trap or a fall. [`hurt`] does what it says.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Blow {
    pub to: Option<Entity>,
    /// Who has struck. Its team is not hurt.
    pub by: Option<Entity>,
    /// How many points it takes.
    pub harm: f32,
    /// Such as `fire`, for `takes` of a [`Health`], and to choose a sound and an effect. Empty is a plain blow.
    pub kind: String,
    /// Where on the body, in the world. In a flat world `z` is 0.
    pub at: Vec3,
    /// Where it pushes, in metres per second.
    pub push: Vec3,
}

/// What came of a [`Blow`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Outcome {
    /// Nobody was hurt: a friend, somebody who is safe at the moment or down already, or a thing without health.
    #[default]
    Nothing,
    /// A [`Guard`] has stopped it.
    Blocked,
    /// The same at the right moment. Whoever struck stands open for the answer.
    Parried,
    /// The guard has stopped it and gave way.
    Broken,
    Hurt,
    /// This one was the last.
    Died,
}

/// A blow, and what came of it. What strikes returns these, and what shows, counts or rewards them takes them.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Hit {
    pub blow: Blow,
    pub outcome: Outcome,
    /// The points that were really taken.
    pub taken: f32,
    /// It hit the head. Whoever struck has counted that in `harm` already.
    pub head: bool,
    /// It was no blow, but what an ailment takes: nobody gives way to it, and no shield and no armour help.
    pub slow: bool,
}

impl Hit {
    pub fn is_hurt(&self) -> bool {
        matches!(self.outcome, Outcome::Hurt | Outcome::Died)
    }
    pub fn is_death(&self) -> bool {
        self.outcome == Outcome::Died
    }
    /// A shield has stopped it, however that ended.
    pub fn is_stopped(&self) -> bool {
        matches!(self.outcome, Outcome::Blocked | Outcome::Parried | Outcome::Broken)
    }
    /// Where it was, for `step.sound` and `step.shake`, in space or in a flat world.
    pub fn place(&self, world: &World) -> Place {
        match self.spot(world) {
            Spot::Space(at) => at.into(),
            Spot::Flat(at) => at.into(),
        }
    }
    /// The same for `step.effect`.
    pub fn spot(&self, world: &World) -> Spot {
        let at = self.blow.at;
        let flat = self.blow.to.is_some_and(|to| world.has::<Transform2>(to));
        if flat { Vec2::new(at.x, at.y).into() } else { at.into() }
    }
}

/// Whether they belong together. Nobody hurts the own side, and nobody the own self.
pub fn are_friends(world: &World, one: Entity, other: Entity) -> bool {
    let team = |entity| world.get::<Health>(entity).map_or("", |health| &health.team);
    one == other || !team(one).is_empty() && team(one) == team(other)
}

/// The entity that has the [`Health`], when a part of it was hit: itself, or the closest one above it.
pub fn owner(world: &World, part: Entity) -> Option<Entity> {
    let mut next = Some(part);
    while let Some(entity) = next {
        if world.has::<Health>(entity) {
            return Some(entity);
        }
        next = world.parent(entity);
    }
    None
}

/// Whether the blow comes from where the guard is. In a flat world a guard is all around.
fn is_covered(world: &World, blow: &Blow, to: Entity, cover: f32) -> bool {
    if cover >= 180. || world.has::<Transform2>(to) {
        return true;
    }
    // The body can stand still while the figure in it turns.
    let figure =
        std::iter::once(to).chain(world.children(to).iter().copied()).find(|part| world.has::<Animator>(*part));
    let front = world.global(figure.unwrap_or(to)).basis * Vec3::FORWARD;
    let here = world.global(to).origin;
    let from = match blow.by.filter(|by| world.contains(*by) && blow.push == Vec3::ZERO) {
        Some(by) => world.global(by).origin - here,
        None if blow.push != Vec3::ZERO => -blow.push,
        None => blow.at - here,
    };
    let level = |way: Vec3| Vec3::new(way.x, 0., way.z);
    level(front).angle_to(level(from)).to_degrees() <= f64::from(cover)
}

/// Take off what the blow says, and tell what came of it. It moves nobody and plays nothing: that is for others, who
/// look at the [`Hit`].
pub fn hurt(world: &mut World, blow: Blow) -> Hit {
    take(world, blow, false)
}

/// After a blow that hurt, for a burning sword or a poisoned arrow: this goes on hurting whoever was hit.
pub fn ail(world: &mut World, hit: &Hit, ailment: Option<&Ailment>) {
    if let (true, Some(ailment), Some(to)) = (hit.is_hurt(), ailment, hit.blow.to)
        && let Some(health) = world.get_mut::<Health>(to)
    {
        health.ail(Ailment { by: ailment.by.or(hit.blow.by), ..ailment.clone() });
    }
}

fn take(world: &mut World, mut blow: Blow, slow: bool) -> Hit {
    let nothing = |blow| Hit { blow, outcome: Outcome::Nothing, taken: 0., head: false, slow };
    let Some(to) = blow.to.and_then(|part| owner(world, part)) else { return nothing(blow) };
    blow.to = Some(to);
    if blow.by.is_some_and(|by| are_friends(world, by, to)) {
        return nothing(blow);
    }
    let Some(health) = world.get::<Health>(to) else { return nothing(blow) };
    let mut harm = blow.harm.max(0.) * health.takes.get(&blow.kind).copied().unwrap_or(1.);
    if health.is_down() || !slow && health.safe > 0 || harm <= 0. {
        return nothing(blow);
    }
    if !slow {
        let up = world.get::<Guard>(to).filter(|guard| guard.up).map(|guard| guard.cover);
        if up.is_some_and(|cover| is_covered(world, &blow, to, cover))
            && let Some(guard) = world.get_mut::<Guard>(to)
        {
            return Hit { outcome: guard.stop(harm), ..nothing(blow) };
        }
    }
    let Some(health) = world.get_mut::<Health>(to) else { return nothing(blow) };
    if !slow {
        harm = (harm - health.armour).max(harm * 0.2);
        health.safe = health.mercy;
    }
    let taken = harm.min(health.left());
    health.lost += taken;
    health.calm = 0;
    let outcome = if health.is_down() { Outcome::Died } else { Outcome::Hurt };
    if outcome == Outcome::Died {
        health.ailments.clear();
    }
    Hit { outcome, taken, ..nothing(blow) }
}

/// Once in each `step`: what is safe for a while gets closer to the end of that, wounds and shields heal, and ailments
/// go on. What those take comes back like any other hit.
pub fn step(world: &mut World) -> Vec<Hit> {
    let dt = Tick::DT as f32;
    let ticks = |seconds: f32| (f64::from(seconds) / Tick::DT) as u32;
    let mut slow = Vec::new();
    world.each::<&mut Health>(|entity, health| {
        health.safe = health.safe.saturating_sub(1);
        health.calm = health.calm.saturating_add(1);
        if !health.is_down() && health.calm > ticks(health.rest) {
            health.lost = (health.lost - health.heals * dt).max(0.);
        }
        for ailment in &mut health.ailments {
            // Half a second at a time, and at the end whatever is left.
            let before = (ailment.seconds * 2.).ceil();
            let left = ailment.seconds - dt;
            let left = if left < dt * 0.5 { 0. } else { left };
            if (left * 2.).ceil() < before {
                slow.push(Blow {
                    to: Some(entity),
                    by: ailment.by,
                    harm: ailment.harm * 0.5,
                    kind: ailment.kind.clone(),
                    ..Blow::default()
                });
            }
            ailment.seconds = left;
        }
        health.ailments.retain(|ailment| ailment.seconds > 0.);
    });
    world.each::<&mut Guard>(|_, guard| {
        guard.calm = guard.calm.saturating_add(1);
        if guard.calm > ticks(guard.rest) {
            guard.worn = (guard.worn - guard.heals * dt).max(0.);
        }
        guard.broken &= guard.worn > guard.most * 0.5;
    });
    clear(world);
    let hits = slow.into_iter().map(|mut blow| {
        blow.at = blow.to.map_or(Vec3::ZERO, |to| middle(world, to));
        // Somebody who is gone cannot be named as the one who did it.
        blow.by = blow.by.filter(|by| world.contains(*by));
        take(world, blow, true)
    });
    hits.filter(|hit| hit.is_hurt()).collect()
}

/// So many ticks after the last blow a body has landed.
const THROWN: u32 = 45;
/// As far as one walker shoves another in a tick, in metres: twice as wide as they are.
const SHOVED: f64 = 1.;

/// The colliders of those who fell or got up in the last tick. It writes them by name, so that this piece needs no
/// physics, in space or in the plane.
fn clear(world: &mut World) {
    let all = world.all::<Health>().filter(|(one, own)| own.clears && own.is_down() != world.has::<Fallen>(*one));
    let all: Vec<(Entity, bool)> = all.map(|(one, own)| (one, own.is_down())).collect();
    for (one, down) in all {
        let pairs = [("character", "collider"), ("character2", "collider2")];
        let Some((_, part)) = pairs.into_iter().find(|(walker, _)| world.component(one, walker).is_some()) else {
            continue;
        };
        world.set_component(one, part, &["sensor"], &json!(down), &mut Reader::tolerant());
        if down {
            world.insert(one, Fallen::default());
        } else {
            world.remove::<Fallen>(one);
        }
    }
    let quiet = world.all::<Fallen>().filter(|(one, _)| world.get::<Health>(*one).is_some_and(|own| own.calm > THROWN));
    let quiet: Vec<(Entity, Option<Vec3>)> = quiet.map(|(one, own)| (one, own.at)).collect();
    for (one, rests) in quiet {
        let at = hold(world, one, rests);
        if let Some(own) = world.get_mut::<Fallen>(one) {
            own.at = at;
        }
    }
}

/// The physics moves a walker out of the way of others also when it is dead. This takes that back. A longer way
/// is one that the game wants, and down it always goes.
fn hold(world: &mut World, one: Entity, rests: Option<Vec3>) -> Option<Vec3> {
    if let Some(place) = world.get_mut::<Transform>(one) {
        let rests = rests.unwrap_or(place.position);
        let back = Vec3::new(rests.x, place.position.y, rests.z);
        if back.distance_to(place.position) < SHOVED {
            place.position = back;
        }
        return Some(place.position);
    }
    let flat = world.component(one, "character2").is_some_and(|own| own.to_value()["gravity_scale"] == 0.);
    let place = world.get_mut::<Transform2>(one)?;
    let rests = rests.unwrap_or(Vec3::new(place.position.x, place.position.y, 0.));
    let back = Vec2::new(rests.x, if flat { rests.y } else { place.position.y });
    if (back - place.position).length() < SHOVED {
        place.position = back;
    }
    Some(Vec3::new(place.position.x, place.position.y, 0.))
}

/// About where the chest of a person is, or the middle of something flat.
pub fn middle(world: &World, entity: Entity) -> Vec3 {
    if let Some(place) = world.get::<Transform2>(entity) {
        return Vec3::new(place.position.x, place.position.y, 0.);
    }
    world.global(entity) * (Vec3::UP * if world.has::<Animator>(entity) { 1.1 } else { 0.5 })
}

pub fn types(types: &mut Types) {
    types.add::<Health>().add::<Guard>().add::<Fallen>().add::<Voice>();
}
