//! Somebody great who fights by a plan: phases that begin as its health goes down, and attacks that are painted on the
//! ground before they come. All of it is in a file, such as `assets/bosses/bone-king.toml`.
use super::enemy::{self, Enemy, Mind};
use super::fight::{Fighter, Wish};
use super::health::{self, Blow, Health, Hit, Outcome};
use super::moves;
use agentengine_game::land::{Decal, Mark};
use agentengine_game::math::real;
use agentengine_game::physics::{Character, Collider, Filter, Shape as Solid};
use agentengine_game::prelude::*;
use agentengine_game::{Toward, Turns, canvas::Align, fonts};
use std::collections::BTreeMap;

/// One file in `assets/bosses`.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Plan {
    /// Stands over the bar of its health.
    pub name: String,
    pub phases: Vec<Phase>,
    /// By their names, which the phases use.
    pub attacks: BTreeMap<String, Attack>,
}

/// What it does until its health has gone down so far.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Phase {
    /// It ends when only this share of its health is left. The last one has 0.
    #[reflect(min = 0, max = 1)]
    pub until: f32,
    /// One after the other, and then from the beginning.
    pub attacks: Vec<String>,
    /// In any order, but never the same twice.
    pub shuffled: bool,
    /// The attack with which the phase begins.
    pub begins: String,
    /// Seconds from one attack to the next, from and to. Meanwhile it fights as its `enemy` and its `fighter` say.
    pub rest: [f32; 2],
    /// All warnings are so many times as fast.
    #[reflect(min = 0.1)]
    pub speed: f32,
    /// Shown when the phase begins.
    pub says: String,
}

impl Default for Phase {
    fn default() -> Self {
        Self {
            until: 0.,
            attacks: Vec::new(),
            shuffled: false,
            begins: String::new(),
            rest: [1.5, 2.5],
            speed: 1.,
            says: String::new(),
        }
    }
}

/// Something that everybody can see coming.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Attack {
    /// Seconds from the first sign to the blow.
    #[reflect(min = 0.1)]
    pub warns: f32,
    /// The first of these movements that its figure has. The blow in it comes with the first of the `areas`.
    pub moves: Vec<String>,
    /// It is only done to somebody who is so far away, from and to, in metres.
    pub far: [f32; 2],
    /// Where it hurts.
    pub areas: Vec<Area>,
    /// Who comes to help.
    pub calls: Vec<Call>,
    /// Seconds for which it stands open afterwards. That is the time to strike it.
    #[reflect(min = 0)]
    pub rests: f32,
    /// The sound with which it begins.
    pub sound: String,
}

impl Default for Attack {
    fn default() -> Self {
        Self {
            warns: 1.,
            moves: Vec::new(),
            far: [0., 30.],
            areas: Vec::new(),
            calls: Vec::new(),
            rests: 0.6,
            sound: String::new(),
        }
    }
}

/// A piece of the ground that is marked, and hurts at the end of the warning.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Area {
    pub shape: Shape,
    pub at: At,
    /// So many of them, with so many seconds between two. Each looks anew where its foe is.
    #[reflect(min = 1)]
    pub count: u32,
    #[reflect(min = 0)]
    pub every: f32,
    /// How far beside the place they may lie, in metres. The first one of `at = "foe"` lies on it.
    #[reflect(min = 0)]
    pub spread: f32,
    /// Seconds after the first one of the attack.
    #[reflect(min = 0)]
    pub after: f32,
    #[reflect(min = 0)]
    pub harm: f32,
    /// Such as `fire`.
    pub kind: String,
    pub push: f32,
    /// It moves there itself: with a `line` it runs along it, and with a `circle` it leaps into it.
    pub goes: bool,
    /// What is seen and heard at the blow.
    pub effect: String,
    pub sound: String,
    #[reflect(min = 0, max = 1)]
    pub shake: f32,
}

impl Default for Area {
    fn default() -> Self {
        Self {
            shape: Shape::default(),
            at: At::Own,
            count: 1,
            every: 0.35,
            spread: 0.,
            after: 0.,
            harm: 20.,
            kind: String::new(),
            push: 7.,
            goes: false,
            effect: "boss-slam".into(),
            sound: String::new(),
            shake: 0.4,
        }
    }
}

/// In metres and degrees: `shape.circle.radius = 3`.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub enum Shape {
    Circle {
        #[reflect(min = 0.1)]
        radius: f32,
    },
    /// Safe further inside and further outside.
    Ring {
        #[reflect(min = 0.1)]
        inner: f32,
        #[reflect(min = 0.1)]
        radius: f32,
    },
    /// Before it.
    Cone {
        #[reflect(min = 0.1)]
        radius: f32,
        #[reflect(default = 100.0, min = 1, max = 360)]
        angle: f32,
    },
    /// From it straight ahead.
    Line {
        #[reflect(min = 0.1)]
        length: f32,
        #[reflect(default = 2.0, min = 0.1)]
        width: f32,
    },
}

impl Default for Shape {
    fn default() -> Self {
        Self::Circle { radius: 3. }
    }
}

impl Shape {
    /// Whether somebody who is this thick stands in it. `way` goes from its place to them, and `front` is where it opens.
    pub fn holds(&self, way: Vec3, front: Vec3, thick: f32) -> bool {
        let way = level(way);
        let (far, thick) = (way.length(), f64::from(thick));
        match *self {
            Self::Circle { radius } => far < f64::from(radius) + thick,
            Self::Ring { inner, radius } => far > f64::from(inner) - thick && far < f64::from(radius) + thick,
            Self::Cone { radius, angle } => {
                let off = if far < 0.2 { 0. } else { front.angle_to(way).to_degrees() };
                // The body reaches over the border.
                let more = (thick / far.max(0.5)).to_degrees();
                far < f64::from(radius) + thick && off < f64::from(angle) * 0.5 + more
            }
            Self::Line { length, width } => {
                let ahead = way.dot(front);
                let aside = (way - front * ahead).length();
                ahead > -thick && ahead < f64::from(length) + thick && aside < f64::from(width) * 0.5 + thick
            }
        }
    }
}

/// Where an [`Area`] lies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum At {
    /// Around it, or before it.
    #[default]
    Own,
    /// Where its foe stands when the mark appears.
    Foe,
}

/// Friends who come.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Call {
    pub prefab: String,
    #[reflect(min = 1)]
    pub count: u32,
    /// None come while so many that it called still live.
    pub most: u32,
    pub changes: Value,
    pub effect: String,
    pub sound: String,
}

impl Default for Call {
    fn default() -> Self {
        Self {
            prefab: String::new(),
            count: 2,
            most: 4,
            changes: Value::Null,
            effect: "boss-call".into(),
            sound: "summon".into(),
        }
    }
}

/// Makes an `enemy` a boss: `boss = { file = "bone-king" }`. It waits until its `enemy` has noticed somebody.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Boss {
    /// The name of a file in `assets/bosses`, without its end.
    pub file: String,
    /// The colour of its marks on the ground.
    pub color: Color,
    /// Shows its name and its health at the lower edge of the picture.
    pub bar: bool,
    #[reflect(live)]
    pub now: Now,
}

impl Default for Boss {
    fn default() -> Self {
        Self { file: String::new(), color: Color::hex(0xff4a24ff), bar: true, now: Now::default() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Doing {
    /// Nobody has come yet, or they have gone again.
    #[default]
    Waits,
    /// Between two attacks.
    Rests,
    /// The marks are on the ground, or blows still come.
    Attacks,
    /// Out of breath. It can be struck.
    Open,
    Down,
}

/// What a [`Boss`] keeps in mind.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Now {
    pub doing: Doing,
    /// Ticks since it began to do this.
    pub ticks: u32,
    /// Which phase it is in. The first is 0.
    pub phase: u32,
    /// Ticks since the phase began.
    pub since: u32,
    /// Ticks until the next attack, or until it is no longer open.
    pub rest: u32,
    /// Which one of the phase is next, and what it does now.
    pub next: u32,
    pub attack: String,
    /// What it does as soon as it can. See [`attack`].
    pub wants: String,
    /// The movement for it, and where it looks.
    pub shows: String,
    pub looks: Option<Vec3>,
    /// The blows that have yet to come.
    pub blows: Vec<Coming>,
    /// Whom it has called.
    pub friends: Vec<Entity>,
    /// Its `poise` while nothing stops it.
    pub poise: Option<f32>,
    /// The slow part of the bar, from 0 to 1.
    pub late: f32,
    pub random: Option<Random>,
}

/// A blow that has yet to come.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Coming {
    /// Which area of the attack.
    pub area: u32,
    /// Ticks until its mark appears, and how long that is seen.
    pub waits: u32,
    pub warns: u32,
    /// Ticks since then.
    pub ticks: u32,
    pub at: Vec3,
    pub front: Vec3,
    pub first: bool,
    pub marks: Vec<Entity>,
    /// From where it leaps.
    pub from: Option<Vec3>,
}

/// What a boss has just done.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum What {
    /// The fight begins.
    Begins,
    /// Another phase. The first is 0.
    Phase(u32),
    /// A mark is on the ground for this attack.
    Warns(String),
    Strikes(String),
    Calls,
    Opens,
    /// It has lost everybody.
    Rests,
    Falls,
}

#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Event {
    pub who: Entity,
    pub what: What,
}

/// What came of one [`step`].
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Told {
    pub events: Vec<Event>,
    /// Of everybody whom it hit. Give them to `hit::show` with those of `fight`.
    pub hits: Vec<Hit>,
}

impl Told {
    pub fn has(&self, what: &What) -> bool {
        self.events.iter().any(|event| event.what == *what)
    }
}

/// Let it do one of its attacks as soon as it has ended what it does: `boss::attack(&mut self.world, king, "leap")`.
pub fn attack(world: &mut World, who: Entity, name: &str) {
    if let Some(own) = world.get_mut::<Boss>(who) {
        own.now.wants = name.into();
    }
}

/// Once in each `step`, right before `enemy::step`.
pub fn step<C>(world: &mut World, step: &mut Step<C>, physics: &Physics) -> Told {
    let mut told = Told::default();
    if step.is_frozen(world) {
        return told;
    }
    for entity in world.having::<&Boss>() {
        let Some(mut own) = world.remove::<Boss>(entity) else { continue };
        match world.files::<Plan>().find(&own.file).cloned() {
            Ok(plan) => Head { world, step, physics, entity, plan: &plan, told: &mut told }.live(&mut own),
            Err(fault) if own.now.ticks < u32::MAX => {
                // Once is enough.
                own.now.ticks = u32::MAX;
                step.log(format!("boss of {}: {fault}", world.name(entity).unwrap_or("an entity")));
            }
            Err(_) => {}
        }
        world.insert(entity, own);
    }
    told
}

fn ticks(seconds: f32) -> u32 {
    (seconds.max(0.) * 60.).round() as u32
}
fn level(way: Vec3) -> Vec3 {
    Vec3::new(way.x, 0., way.z)
}

struct Head<'a, 'b, C> {
    world: &'a mut World,
    step: &'a mut Step<'b, C>,
    physics: &'a Physics,
    entity: Entity,
    plan: &'a Plan,
    told: &'a mut Told,
}

impl<C> Head<'_, '_, C> {
    fn tell(&mut self, what: What) {
        self.told.events.push(Event { who: self.entity, what });
    }
    fn begin(own: &mut Boss, doing: Doing) {
        (own.now.doing, own.now.ticks) = (doing, 0);
    }
    fn dice(own: &mut Boss, from: f32, to: f32) -> f32 {
        own.now.random.get_or_insert_with(|| Random::new(1)).range(from.into(), to.max(from).into()) as f32
    }
    /// The ground below somebody.
    fn feet(&self, who: Entity) -> Vec3 {
        let at = self.world.global(who).origin;
        let Some(collider) = self.world.get::<Collider>(who) else { return at };
        let half = match &collider.shape {
            Solid::Box { size } => size.y / 2.,
            Solid::Ball { radius } => *radius,
            Solid::Capsule { height, .. } | Solid::Cylinder { height, .. } => height / 2.,
            _ => return at,
        };
        at + Vec3::UP * f64::from(collider.offset.y - half)
    }
    fn foe(&self) -> Option<Entity> {
        let own = self.world.get::<Enemy>(self.entity)?;
        own.now.foe.filter(|foe| self.world.get::<Health>(*foe).is_some_and(|health| !health.is_down()))
    }
    fn front(&self) -> Vec3 {
        super::fight::front(self.world, self.entity)
    }

    fn live(&mut self, own: &mut Boss) {
        let Some(health) = self.world.get::<Health>(self.entity) else { return };
        let (down, share) = (health.is_down(), health.share());
        own.now.ticks = own.now.ticks.saturating_add(1);
        own.now.since = own.now.since.saturating_add(1);
        own.now.late =
            if share >= own.now.late { share } else { own.now.late - ((own.now.late - share) * 0.05).max(0.0008) };
        if own.now.random.is_none() {
            let seed = self.world.first::<enemy::Battle>().map_or(0, |(_, battle)| battle.seed);
            own.now.random = Some(Random::new(seed ^ (self.entity.index() as u64) << 24 ^ self.step.tick.0));
        }
        own.now.friends.retain(|one| self.world.get::<Health>(*one).is_some_and(|own| !own.is_down()));
        if down {
            if own.now.doing != Doing::Down {
                self.leave_off(own);
                Self::begin(own, Doing::Down);
                self.tell(What::Falls);
            }
            return;
        }
        let is_after = self.world.get::<Enemy>(self.entity).is_none_or(Enemy::is_after);
        if own.now.doing == Doing::Waits || own.now.doing == Doing::Down {
            // Whoever is told "!" stands there for a moment.
            let notices = self.world.get::<Enemy>(self.entity).is_some_and(|own| own.mind == Mind::Notices);
            if is_after && !notices {
                self.tell(What::Begins);
                (own.now.next, own.now.since) = (0, 0);
                own.now.phase = self.phase(share);
                self.enter(own);
            }
            return;
        }
        if own.now.doing != Doing::Attacks && !is_after {
            self.leave_off(own);
            Self::begin(own, Doing::Waits);
            return self.tell(What::Rests);
        }
        let phase = self.phase(share);
        if phase > own.now.phase {
            self.leave_off(own);
            (own.now.phase, own.now.next, own.now.since) = (phase, 0, 0);
            if let Some(health) = self.world.get_mut::<Health>(self.entity) {
                // Nobody ends it in the moment in which it changes.
                health.safe = health.safe.max(60);
            }
            self.tell(What::Phase(phase));
            self.enter(own);
        }
        match own.now.doing {
            Doing::Rests => self.rest(own),
            Doing::Attacks => self.attack(own),
            Doing::Open => {
                enemy::hold(self.world, self.entity, 2);
                own.now.rest = own.now.rest.saturating_sub(1);
                if own.now.rest == 0 {
                    self.go_on(own);
                }
            }
            Doing::Waits | Doing::Down => {}
        }
    }

    /// The first phase that is not over yet.
    fn phase(&self, share: f32) -> u32 {
        let at = self.plan.phases.iter().position(|phase| share > phase.until);
        at.unwrap_or(self.plan.phases.len().saturating_sub(1)) as u32
    }
    fn enter(&mut self, own: &mut Boss) {
        let begins = self.plan.phases.get(own.now.phase as usize).map(|phase| phase.begins.clone()).unwrap_or_default();
        self.go_on(own);
        if !begins.is_empty() {
            self.set_out(own, &begins);
        }
    }
    /// Back to the fight between two attacks.
    fn go_on(&mut self, own: &mut Boss) {
        let rest = self.plan.phases.get(own.now.phase as usize).map_or([2., 3.], |phase| phase.rest);
        own.now.rest = ticks(Self::dice(own, rest[0], rest[1]));
        own.now.looks = None;
        Self::begin(own, Doing::Rests);
        self.look(Toward::Walk);
    }

    fn rest(&mut self, own: &mut Boss) {
        if !own.now.wants.is_empty() {
            let name = std::mem::take(&mut own.now.wants);
            return self.set_out(own, &name);
        }
        own.now.rest = own.now.rest.saturating_sub(1);
        let busy = self.world.get::<Fighter>(self.entity).is_some_and(Fighter::is_striking);
        if own.now.rest > 0 || busy || moves::is_busy(self.world, self.entity) {
            return;
        }
        let Some(foe) = self.foe() else { return };
        let far = level(self.feet(foe) - self.feet(self.entity)).length() as f32;
        let Some(phase) = self.plan.phases.get(own.now.phase as usize) else { return };
        let count = phase.attacks.len() as u32;
        let from = if phase.shuffled { own.now.next + Self::dice(own, 1., count as f32) as u32 } else { own.now.next };
        // The first one from there on that reaches.
        let suits = |at: &u32| {
            let attack = self.plan.attacks.get(&phase.attacks[*at as usize]);
            attack.is_none_or(|attack| far >= attack.far[0] && far <= attack.far[1])
        };
        let Some(at) = (0..count).map(|more| (from + more) % count).find(suits) else {
            own.now.rest = 10;
            return;
        };
        own.now.next = if phase.shuffled { at } else { (at + 1) % count };
        self.set_out(own, &phase.attacks[at as usize]);
    }

    /// The first sign of an attack.
    fn set_out(&mut self, own: &mut Boss, name: &str) {
        let Some(attack) = self.plan.attacks.get(name) else {
            self.step.log(format!(
                "boss `{}`: a phase wants the attack `{name}`, but there is no `[attacks.{name}]`",
                own.file
            ));
            return;
        };
        let speed = self.plan.phases.get(own.now.phase as usize).map_or(1., |phase| phase.speed);
        let warns = ticks(attack.warns / speed).max(6);
        own.now.attack = name.into();
        own.now.blows.clear();
        for (area, own_area) in attack.areas.iter().enumerate() {
            for at in 0..own_area.count {
                let waits = ticks((own_area.after + own_area.every * at as f32) / speed);
                own.now.blows.push(Coming { area: area as u32, waits, warns, first: at == 0, ..Coming::default() });
            }
        }
        Self::begin(own, Doing::Attacks);
        own.now.rest = warns;
        if let Some(fighter) = self.world.get_mut::<Fighter>(self.entity) {
            fighter.wish = Wish::Nothing;
        }
        if own.now.poise.is_none()
            && let Some(health) = self.world.get_mut::<Health>(self.entity)
        {
            own.now.poise = Some(std::mem::replace(&mut health.poise, f32::MAX));
        }
        let names: Vec<&str> = attack.moves.iter().map(String::as_str).collect();
        own.now.shows = moves::play(self.world, self.step, self.entity, &names, 0.15).unwrap_or_default().into();
        if !attack.sound.is_empty() {
            self.step.sound(&attack.sound, health::middle(self.world, self.entity));
        }
        self.tell(What::Warns(name.into()));
    }

    fn attack(&mut self, own: &mut Boss) {
        let Some(attack) = self.plan.attacks.get(&own.now.attack) else { return self.go_on(own) };
        enemy::hold(self.world, self.entity, 2);
        self.wind(own);
        // It turns to its foe until shortly before the blow.
        let foe = self.foe();
        if own.now.ticks < own.now.rest / 2 {
            if let Some(foe) = foe {
                self.look(Toward::Entity(foe));
            }
        } else if own.now.looks.is_none() {
            let at = foe.map_or(self.feet(self.entity) + self.front() * 4., |foe| self.feet(foe));
            own.now.looks = Some(at);
            self.look(Toward::Point(at + Vec3::UP));
        }
        let mut blows = std::mem::take(&mut own.now.blows);
        blows.retain_mut(|blow| {
            let Some(area) = attack.areas.get(blow.area as usize) else { return false };
            if blow.waits > 0 {
                blow.waits -= 1;
                return true;
            }
            if blow.ticks == 0 {
                self.aim(own, area, blow, foe);
            }
            blow.ticks += 1;
            self.paint(own, area, blow);
            if area.goes {
                self.go(area, blow);
            }
            if blow.ticks < blow.warns {
                return true;
            }
            self.strike(own, area, blow);
            false
        });
        own.now.blows = blows;
        if own.now.ticks == own.now.rest {
            for call in &attack.calls {
                self.call(own, call, foe);
            }
        }
        if own.now.blows.is_empty() && own.now.ticks > own.now.rest + 12 {
            self.calm_down(own);
            own.now.rest = ticks(attack.rests).max(1);
            Self::begin(own, Doing::Open);
            self.tell(What::Opens);
        }
    }

    /// The mark appears: where will it hit?
    fn aim(&mut self, own: &mut Boss, area: &Area, blow: &mut Coming, foe: Option<Entity>) {
        let here = self.feet(self.entity);
        let there = foe.map_or(here + self.front() * 3., |foe| self.feet(foe));
        let to = level(there - here);
        blow.front = if to.length() > 0.1 { to.normalized() } else { self.front() };
        blow.at = match area.at {
            At::Own => here,
            At::Foe => there,
        };
        if area.spread > 0. && !(blow.first && area.at == At::Foe) {
            let turn = f64::from(Self::dice(own, 0., 360.));
            let far = f64::from(area.spread) * real::sqrt(f64::from(Self::dice(own, 0.05, 1.)));
            blow.at += Quat::from_axis_angle(Vec3::UP, turn.to_radians()) * Vec3::FORWARD * far;
        }
    }

    /// Its outline, and the same shape that grows in it until the blow comes.
    fn paint(&mut self, own: &Boss, area: &Area, blow: &mut Coming) {
        if blow.marks.is_empty() {
            for _ in 0..2 {
                blow.marks.push(self.world.spawn_unnamed());
            }
        }
        // What lies around it turns with it, until it looks to one side only.
        if area.at == At::Own && !area.goes && own.now.looks.is_none() {
            blow.front = level(self.front()).normalized();
        }
        if area.goes && matches!(area.shape, Shape::Line { .. }) && own.now.looks.is_none() {
            blow.front = level(self.front()).normalized();
        }
        let share = (blow.ticks as f32 / blow.warns as f32).min(1.);
        let turn = Quat::from_axis_angle(Vec3::UP, Vec3::FORWARD.signed_angle_to(blow.front, Vec3::UP));
        for (at, entity) in blow.marks.iter().enumerate() {
            let grows = at == 1;
            let part = if grows { share } else { 1. };
            let fill = if grows { 0.55 } else { 0.16 };
            let round = |radius: f32| Vec2::new(radius * 2., radius * 2.);
            let mut middle = blow.at;
            let (shape, size) = match area.shape {
                Shape::Circle { radius } => {
                    (Mark::Ring { width: if grows { 0. } else { 0.09 }, fill }, round(radius * part.max(0.02)))
                }
                // It fills from the inside.
                Shape::Ring { inner, radius } => {
                    let now = inner + (radius - inner) * part.max(0.02);
                    let width = if grows { 0. } else { 0.09 };
                    (Mark::Sector { angle: 360., inner: inner / now, width, fill }, round(now))
                }
                Shape::Cone { radius, angle } => {
                    let width = if grows { 0. } else { 0.09 };
                    (Mark::Sector { angle, inner: 0., width, fill }, round(radius * part.max(0.02)))
                }
                Shape::Line { length, width } => {
                    let long = length * part.max(0.02);
                    middle += blow.front * f64::from(long / 2.);
                    let edge = if grows { 0. } else { 0.09 };
                    (Mark::Square { width: edge, fill, gap: 0. }, Vec2::new(width, long))
                }
            };
            // The last moment is brighter.
            let late = blow.warns.saturating_sub(blow.ticks) < 8;
            let color = own.color.with_alpha(if late { 1. } else { 0.85 });
            let decal = Decal {
                shape,
                size,
                color: Some(color),
                depth: 1.,
                glow: 1.,
                roughness: 1.,
                priority: 30,
                ..Decal::default()
            };
            self.world.insert(*entity, Transform { position: middle, rotation: turn, ..Transform::default() });
            self.world.insert(*entity, decal);
        }
    }

    /// Its weapon goes up slowly and comes down with the blow.
    fn wind(&mut self, own: &mut Boss) {
        if own.now.shows.is_empty() || own.now.ticks > own.now.rest {
            return self.set_speed(1.);
        }
        let hit = moves::find(self.world, self.step, self.entity, &own.now.shows)
            .and_then(|own| own.windows.get("hit").copied());
        let (Some([begins, _]), Some(time)) = (hit, moves::time(self.world, self.entity, &own.now.shows)) else {
            return;
        };
        let left = f64::from(own.now.rest - own.now.ticks) / 60.;
        let raised = begins * 0.6;
        let half = f64::from(own.now.rest) / 120.;
        let speed = match () {
            // The last of it as fast as it is meant.
            () if time >= begins || left <= begins - time => 1.,
            () if time < raised => raised / half,
            () => 0.02,
        };
        self.set_speed(speed as f32);
    }
    fn set_speed(&mut self, speed: f32) {
        let figure = moves::figure(self.world, self.entity);
        if let Some(animator) = figure.and_then(|figure| self.world.get_mut::<Animator>(figure)) {
            animator.speed = speed.into();
        }
    }

    /// It runs along its line or leaps to the place, in the last part of the warning.
    fn go(&mut self, area: &Area, blow: &mut Coming) {
        let here = self.feet(self.entity);
        let left = blow.warns.saturating_sub(blow.ticks) + 1;
        let (goal, takes, high) = match area.shape {
            Shape::Line { length, .. } => {
                (blow.at + blow.front * f64::from(length - 0.6), ticks(length / 26.).max(10), 0.)
            }
            // A little before the place, so that it does not come down on somebody's head.
            _ => (blow.at - blow.front * 0.9, 36, 2.6),
        };
        if left > takes {
            return;
        }
        let from = *blow.from.get_or_insert(here);
        let Some(body) = self.world.get_mut::<Character>(self.entity) else { return };
        // Whoever was held up does not make good for it with a leap through a wall.
        let usual = |far: f64| far * 60. / f64::from(takes) * 1.5;
        let way = level(goal - here) * (60. / f64::from(left));
        let way = way.normalized() * way.length().min(usual(level(goal - from).length()));
        let slows = f64::from(body.acceleration) * Tick::DT;
        let way = way + way.normalized() * slows;
        let mut up = f64::from(body.velocity.y);
        if high > 0. {
            // A parabola from there to here, in exactly this time.
            let height = |left: u32| {
                let share = 1. - f64::from(left) / f64::from(takes);
                4. * high * share * (1. - share)
            };
            let next = from.y as f64 + (f64::from(goal.y) - f64::from(from.y)) + height(left.saturating_sub(1));
            let most = usual(4. * high + (f64::from(goal.y) - f64::from(from.y)).abs());
            up = ((next - f64::from(here.y)) * 60.).clamp(-most, most);
        }
        body.velocity = Vec3::new(way.x, up as f32, way.z);
    }

    fn strike(&mut self, own: &mut Boss, area: &Area, blow: &mut Coming) {
        for mark in blow.marks.drain(..) {
            self.world.despawn(mark);
        }
        if own.now.blows.is_empty() || blow.first {
            self.tell(What::Strikes(own.now.attack.clone()));
        }
        let (at, front) = (blow.at, blow.front);
        let team = self.world.get::<Health>(self.entity).map(|own| own.team.clone()).unwrap_or_default();
        let folk: Vec<Entity> = self
            .world
            .all::<Health>()
            .filter(|(who, health)| {
                *who != self.entity && !health.is_down() && (health.team != team || team.is_empty())
            })
            .map(|(who, _)| who)
            .collect();
        let chest = health::middle(self.world, self.entity);
        for who in folk {
            let feet = self.feet(who);
            let thick = match self.world.get::<Collider>(who).map(|own| &own.shape) {
                Some(Solid::Capsule { radius, .. } | Solid::Cylinder { radius, .. } | Solid::Ball { radius }) => {
                    *radius
                }
                _ => 0.3,
            };
            // Only a part of the body in it is luck.
            if !area.shape.holds(feet - at, front, thick * 0.4) || (feet.y - at.y).abs() > 1.6 {
                continue;
            }
            let middle = health::middle(self.world, who);
            let from = if area.at == At::Own { chest } else { at + Vec3::UP };
            let filter = Filter::all().still().without(self.entity).without(who);
            let way = middle - from;
            if self.physics.ray(from, way, way.length() as f32, &filter).is_some() {
                continue;
            }
            let away = level(if area.goes { feet - at + front } else { feet - from });
            let push = if away.length() > 0.1 { away.normalized() } else { front };
            let hit = health::hurt(
                self.world,
                Blow {
                    to: Some(who),
                    by: Some(self.entity),
                    harm: area.harm,
                    kind: area.kind.clone(),
                    at: middle - push * 0.3,
                    push: push * f64::from(area.push),
                },
            );
            if hit.outcome != Outcome::Nothing {
                self.told.hits.push(hit);
            }
        }
        // It is seen where the weapon comes down.
        let shown = match area.shape {
            Shape::Cone { radius, .. } => at + front * f64::from(radius * 0.55),
            Shape::Line { length, .. } => at + front * f64::from(length * 0.8),
            _ => at,
        };
        if !area.effect.is_empty() {
            self.step.effect(self.world, &area.effect, shown + Vec3::UP * 0.05);
        }
        if !area.sound.is_empty() {
            self.step.sound(&area.sound, shown);
        }
        if area.shake > 0. {
            self.step.shake(self.world, area.shake, shown);
        }
    }

    /// Friends appear around it.
    fn call(&mut self, own: &mut Boss, call: &Call, foe: Option<Entity>) {
        let here = self.feet(self.entity);
        let from = here + Vec3::UP * 0.6;
        let mut came = false;
        for at in 0..call.count {
            if own.now.friends.len() >= call.most as usize {
                break;
            }
            let turn = 360. * f64::from(at) / f64::from(call.count.max(1)) + 90.;
            let place = (0..6).find_map(|more| {
                let way = Quat::from_axis_angle(Vec3::UP, (turn + f64::from(more) * 50.).to_radians()) * self.front();
                // As thick as a person, and low enough to meet a barrel.
                let still = Filter::all().still().without(self.entity);
                let free =
                    self.physics.cast(&Solid::Ball { radius: 0.45 }, &Transform::at(from), way * 3., &still).is_none();
                free.then(|| here + way * 2.6)
            });
            let Some(place) = place else { continue };
            let way = foe.map_or(self.front(), |foe| level(self.feet(foe) - place));
            let turn = Vec3::FORWARD.signed_angle_to(way, Vec3::UP).to_degrees();
            let mut changes = call.changes.clone();
            if !changes.is_object() {
                changes = json!({});
            }
            changes["transform"] = json!({"position": [place.x, place.y, place.z], "rotation": [0, turn, 0]});
            let Some(friend) = self.step.spawn(self.world, &call.prefab, "", changes) else { return };
            own.now.friends.push(friend);
            came = true;
            if let Some(foe) = foe {
                enemy::hunt(self.world, friend, foe);
            }
            self.rises(friend);
            if !call.effect.is_empty() {
                self.step.effect(self.world, &call.effect, place);
            }
            if !call.sound.is_empty() {
                self.step.sound(&call.sound, place);
            }
        }
        if came {
            self.tell(What::Calls);
        }
    }

    /// Out of the ground.
    fn rises(&mut self, friend: Entity) {
        moves::play(self.world, self.step, friend, &["spawn", "rise"], 0.);
    }

    fn look(&mut self, at: Toward) {
        let parts = std::iter::once(self.entity).chain(self.world.children(self.entity).iter().copied());
        let part = parts.into_iter().find(|part| self.world.has::<Turns>(*part));
        if let Some(turns) = part.and_then(|part| self.world.get_mut::<Turns>(part)).filter(|turns| turns.at != at) {
            turns.at = at;
        }
    }
    /// Blows stop it again.
    fn calm_down(&mut self, own: &mut Boss) {
        self.set_speed(1.);
        if let (Some(poise), Some(health)) = (own.now.poise.take(), self.world.get_mut::<Health>(self.entity)) {
            health.poise = poise;
        }
    }
    /// Nothing comes of what it was about to do.
    fn leave_off(&mut self, own: &mut Boss) {
        for blow in own.now.blows.drain(..) {
            for mark in blow.marks {
                self.world.despawn(mark);
            }
        }
        own.now.looks = None;
        self.calm_down(own);
    }
}

/// Whose bar is seen, and how much of it: who is down goes out slowly.
fn shown(world: &World) -> impl Iterator<Item = (Entity, &Boss, f64)> {
    let bosses = world.all::<Boss>().filter(|(_, own)| own.bar && own.now.doing != Doing::Waits);
    let bosses = bosses.filter(|(_, own)| own.now.doing != Doing::Down || own.now.ticks < 150);
    bosses.map(|(who, own)| {
        let soft = match own.now.doing {
            Doing::Down => (150. - own.now.ticks as f32) / 60.,
            _ if own.now.phase == 0 => own.now.since as f32 / 24.,
            _ => 1.,
        };
        (who, own, f64::from(soft.clamp(0., 1.)))
    })
}

/// How much of the height of the window the bars need at the lower edge now, for whatever else stands there:
/// `hud.lift(boss::room(&self.world))` with `ui/hud`.
pub fn room(world: &World) -> f32 {
    shown(world).enumerate().map(|(at, (.., soft))| (if at == 0 { 116. } else { 64. }) * soft as f32 / 720.).sum()
}

/// Its name and its health at the lower edge of the picture, with a notch where each phase ends.
pub fn draw(world: &World, frame: &mut Frame) {
    let unit = frame.size.y / 720.;
    for (at, (who, own, soft)) in shown(world).enumerate() {
        let (Some(health), Ok(plan)) = (world.get::<Health>(who), world.files::<Plan>().find(&own.file).cloned())
        else {
            continue;
        };
        let wide = (frame.size.x * 0.52).min(760. * unit);
        let (left, top) = ((frame.size.x - wide) / 2., frame.size.y - (58. + 64. * at as f32) * unit);
        let tall = 12. * unit;
        let bar = |from: f32, to: f32, more: f32| {
            let at = Vec2::new(left + wide * from - more, top - more);
            Rect2::new(at, Vec2::new(wide * (to - from) + 2. * more, tall + 2. * more))
        };
        let dark = |alpha: f64| Color::hex(0x140d0aff).with_alpha(alpha * soft);
        frame.rounded(bar(0., 1., 4. * unit), 7. * unit, dark(0.75));
        frame.rounded(bar(0., 1., 0.), 4. * unit, Color::hex(0x3a2420ff).with_alpha(soft));
        if own.now.late > 0.004 {
            frame.rounded(bar(0., own.now.late, 0.), 4. * unit, Color::hex(0xffdfa0ff).with_alpha(soft));
        }
        if health.share() > 0.004 {
            frame.rounded(bar(0., health.share(), 0.), 4. * unit, Color::hex(0xd8362fff).with_alpha(soft));
        }
        for phase in plan.phases.iter().filter(|phase| phase.until > 0.) {
            let x = left + wide * phase.until;
            frame.rect(Rect2::new(Vec2::new(x - unit, top), Vec2::new(2. * unit, tall)), dark(0.9));
        }
        let mut say = |text: &str, at: Vec2, size: f32, color: Color, soft: f64| {
            for (x, y) in [(-1., 0.), (1., 0.), (0., -1.), (0., 1.5)] {
                let at = at + Vec2::new(x * 1.6 * unit, y * 1.6 * unit);
                frame.write(fonts::TITLE, text, at, size, Color::hex(0x140d0aff).with_alpha(soft * 0.7), Align::Center);
            }
            frame.write(fonts::TITLE, text, at, size, color.with_alpha(soft), Align::Center);
        };
        let middle = left + wide / 2.;
        say(&plan.name, Vec2::new(middle, top - 34. * unit), 26. * unit, Color::hex(0xfff3dcff), soft);
        let says = plan.phases.get(own.now.phase as usize).map_or("", |phase| phase.says.as_str());
        let age = own.now.since as f32;
        let seen = (age / 12.).min((150. - age) / 30.).clamp(0., 1.);
        if !says.is_empty() && seen > 0. && own.now.doing != Doing::Down {
            say(says, Vec2::new(middle, 144. * unit), 44. * unit, Color::hex(0xffb14aff), seen.into());
        }
    }
}

pub fn types(types: &mut Types) {
    types.add::<Boss>().files::<Plan>("bosses");
}
