//! Who comes when and where: waves of foes from a file, with pauses, a limit of how many live at once, special rounds, an
//! end, or no end at all.
use super::health::Health;
use agentengine_game::prelude::*;
use agentengine_game::reflect::Reader;
use agentengine_game::{canvas::Align, fonts};

/// One file, such as `assets/waves/crypt.toml`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Plan {
    /// Seconds before each wave.
    #[reflect(min = 0)]
    pub pause: f32,
    /// So many live at the same time. The next ones wait until somebody falls.
    #[reflect(min = 1)]
    pub most: u32,
    /// Seconds from one to the next.
    #[reflect(min = 0)]
    pub every: f32,
    /// The names of entities where they appear. `gate` is also `gate-1`, `gate-2` and so on.
    pub places: Vec<String>,
    /// Without places: around somebody, on open ground.
    pub around: Option<Around>,
    /// Nobody appears nearer than so many metres to somebody who is not of the wave, if there is another place.
    #[reflect(min = 0)]
    pub apart: f32,
    /// What is different in all of them from what their prefabs say: `changes.enemy = { hunts = "player" }`.
    pub changes: Value,
    /// The effect, the sound and the movement with which somebody appears. Empty is none.
    pub effect: String,
    pub sound: String,
    pub shows: String,
    /// Seconds in which nothing hurts who has just appeared.
    #[reflect(min = 0)]
    pub safe: f32,
    /// Seconds until who fell is gone.
    #[reflect(min = 0)]
    pub stays: f32,
    /// Seconds after which one of the last three comes again from another place, if it has stood still for so long, far
    /// from everybody and unhurt: it is caught somewhere, and nobody finds it. 0 is never.
    #[reflect(min = 0)]
    pub strays: f32,
    pub waves: Vec<Wave>,
    /// What comes after the last of the `waves`, or from the beginning if there are none. Without it they end.
    pub endless: Option<Endless>,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            pause: 5.,
            most: 8,
            every: 0.8,
            places: Vec::new(),
            around: None,
            apart: 4.,
            changes: Value::Null,
            effect: String::new(),
            sound: String::new(),
            shows: "spawn".into(),
            safe: 0.6,
            stays: 4.,
            strays: 20.,
            waves: Vec::new(),
            endless: None,
        }
    }
}

/// On a ring around an entity.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Around {
    /// Its name.
    pub who: String,
    #[reflect(min = 0)]
    pub from: f32,
    #[reflect(min = 0)]
    pub to: f32,
}

impl Default for Around {
    fn default() -> Self {
        Self { who: "player".into(), from: 9., to: 12. }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Wave {
    pub name: String,
    /// It is told, so that a game can play other music or give a prize.
    pub special: bool,
    /// Seconds before it, and how many live at once, if it is not as in the others.
    pub pause: Option<f32>,
    pub most: Option<u32>,
    pub foes: Vec<Group>,
}

/// Some of the same kind.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Group {
    pub prefab: String,
    pub count: u32,
    /// Seconds from the beginning of the wave until the first of them.
    #[reflect(min = 0)]
    pub after: f32,
    /// Seconds from one to the next, and where they appear, if it is not as in the others.
    pub every: Option<f32>,
    pub places: Vec<String>,
    pub changes: Value,
}

impl Default for Group {
    fn default() -> Self {
        Self { prefab: String::new(), count: 1, after: 0., every: None, places: Vec::new(), changes: Value::Null }
    }
}

/// Waves by a formula. The first one may spend `begin` points on foes, the next one `grow` more, and all of that times
/// `factor` for each wave before.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Endless {
    #[reflect(min = 1)]
    pub begin: f32,
    #[reflect(min = 0)]
    pub grow: f32,
    #[reflect(min = 1)]
    pub factor: f32,
    /// So many more live at the same time with each wave, up to `limit`.
    #[reflect(min = 0)]
    pub more: f32,
    pub limit: u32,
    /// How many times as much health they have with each wave, such as 1.05.
    #[reflect(min = 0.1)]
    pub tougher: f32,
    pub foes: Vec<Choice>,
    pub special: Vec<Special>,
}

impl Default for Endless {
    fn default() -> Self {
        Self {
            begin: 6.,
            grow: 2.,
            factor: 1.03,
            more: 0.34,
            limit: 14,
            tougher: 1.03,
            foes: Vec::new(),
            special: Vec::new(),
        }
    }
}

/// A kind of foe that endless waves can buy.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Choice {
    pub prefab: String,
    #[reflect(min = 0.1)]
    pub costs: f32,
    /// It comes from this endless wave on. The first is 1.
    pub from: u32,
    /// How often it is taken, compared to the others.
    #[reflect(min = 0)]
    pub weight: f32,
    /// Not more than so many of them in one wave.
    pub most: u32,
    pub changes: Value,
}

impl Default for Choice {
    fn default() -> Self {
        Self { prefab: String::new(), costs: 1., from: 1, weight: 1., most: 99, changes: Value::Null }
    }
}

/// Every fifth endless wave has a champion too: `every = 5`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Special {
    #[reflect(min = 1)]
    pub every: u32,
    pub name: String,
    pub foes: Vec<Group>,
}

impl Default for Special {
    fn default() -> Self {
        Self { every: 5, name: String::new(), foes: Vec::new() }
    }
}

/// Lets the waves of a file come: `waves = { file = "crypt" }` on any entity.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Waves {
    /// The name of a file in `assets/waves`, without its end.
    pub file: String,
    /// Seconds until the first wave. `null` waits until [`next`] is called, as when a door has shut.
    pub begins: Option<f32>,
    /// With another number the endless waves and the places are others.
    pub seed: u64,
    #[reflect(live)]
    pub now: Now,
}

impl Default for Waves {
    fn default() -> Self {
        Self { file: String::new(), begins: Some(3.), seed: 0, now: Now::default() }
    }
}

impl Waves {
    /// How many of this wave still live or have yet to come.
    pub fn left(&self) -> usize {
        self.now.here.len() + self.now.coming.len()
    }
    /// Whether a wave is on.
    pub fn is_on(&self) -> bool {
        self.now.state == State::On
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum State {
    /// Before the first wave, and between two of them.
    #[default]
    Waits,
    On,
    /// All waves are over.
    Won,
    /// [`stop`] was called.
    Stopped,
}

/// What [`Waves`] keep in mind.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Now {
    pub state: State,
    /// Which wave is on, or was the last. The first is 1.
    pub wave: u32,
    pub name: String,
    pub special: bool,
    /// Ticks since it began, or since it was over.
    pub ticks: u32,
    /// Ticks until the next one, or `null` until somebody calls [`next`].
    pub rest: Option<u32>,
    pub most: u32,
    /// Those that have yet to come, the next one first.
    pub coming: Vec<Coming>,
    /// Ticks since the last one came.
    pub since: u32,
    /// Those that live.
    pub here: Vec<Entity>,
    /// Those that fell and still lie there, and for how many ticks.
    pub fallen: Vec<Fallen>,
    /// The last ones, and since when they stand where they are.
    pub still: Vec<Still>,
    /// How many have fallen in all waves.
    pub felled: u32,
    pub random: Option<Random>,
    /// The first tick is over.
    pub begun: bool,
}

/// Somebody who has yet to come.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Coming {
    pub prefab: String,
    /// In this tick of the wave, if there is room.
    pub tick: u32,
    pub places: Vec<String>,
    pub changes: Value,
    pub tougher: f32,
    /// Ticks for which it has waited for a free place.
    pub waits: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Fallen {
    pub who: Entity,
    pub ticks: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Still {
    pub who: Entity,
    pub at: Vec3,
    pub lost: f32,
    pub ticks: u32,
}

/// What has just happened.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Event {
    /// A wave begins. The first is 1.
    Begins { wave: u32, name: String, special: bool },
    /// Somebody has appeared. Give it what your game wants, such as a foe.
    Came(Entity),
    /// One of them has fallen, or is gone.
    Fell(Entity),
    /// All of a wave have fallen.
    Over { wave: u32, special: bool },
    /// That was the last wave.
    Won,
}

/// Begin the next wave now, without the rest of the pause. Tells whether there was one that waited.
pub fn next(world: &mut World) -> bool {
    let mut any = false;
    world.each::<&mut Waves>(|_, own| {
        if own.now.state == State::Waits {
            (own.now.rest, any) = (Some(0), true);
            own.now.begun = true;
        }
    });
    any
}

/// Adds the key `next` for [`next`], unless the game has one of that name: `N`, and up on the cross of a pad.
pub fn keys(bindings: &mut Bindings) {
    if !bindings.actions().contains_key("next") {
        bindings.action("next", ["n", "pad up"]).label("next", "The next wave now");
    }
}

/// Seconds until the next wave, while it can be called with [`next`]. For a hint: `hud.hint("next", "The next wave")`.
/// It is `None` during a wave, and also before the first one, which comes by itself: nobody has to be told to call it.
/// [`next`] works there too.
pub fn rests(world: &World) -> Option<f64> {
    let (_, own) = world.all::<Waves>().find(|(_, own)| own.now.state == State::Waits)?;
    match own.now.rest {
        Some(0) => None,
        Some(rest) => (own.now.wave > 0).then(|| f64::from(rest) * Tick::DT),
        None => Some(0.),
    }
}

/// Nobody comes any more. Those who are there stay.
pub fn stop(world: &mut World) {
    world.each::<&mut Waves>(|_, own| {
        own.now.state = State::Stopped;
        own.now.coming.clear();
    });
}

/// Once in each `step`. Who has just appeared is moved by `step.physics` in the same tick if this comes before it.
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Vec<Event> {
    let mut events = Vec::new();
    if step.is_frozen(world) {
        return events;
    }
    for entity in world.having::<&Waves>() {
        let Some(mut own) = world.remove::<Waves>(entity) else { continue };
        let plan = match world.files::<Plan>().find(&own.file) {
            Ok(plan) => plan.clone(),
            Err(fault) => {
                if !std::mem::replace(&mut own.now.begun, true) {
                    step.log(format!("waves of {}: {fault}", world.name(entity).unwrap_or("an entity")));
                }
                world.insert(entity, own);
                continue;
            }
        };
        go_on(world, step, entity, &mut own, &plan, &mut events);
        world.insert(entity, own);
    }
    events
}

fn ticks(seconds: f32) -> u32 {
    (seconds.max(0.) * 60.).round() as u32
}

fn go_on<C>(
    world: &mut World,
    step: &mut Step<C>,
    entity: Entity,
    own: &mut Waves,
    plan: &Plan,
    events: &mut Vec<Event>,
) {
    let now = &mut own.now;
    if !std::mem::replace(&mut now.begun, true) {
        now.rest = own.begins.map(ticks);
    }
    if now.random.is_none() {
        now.random = Some(Random::new(own.seed ^ (entity.index() as u64) << 20 ^ step.tick.0));
    }
    now.ticks = now.ticks.saturating_add(1);
    clear(world, now, plan, events);
    match now.state {
        State::Waits => {
            if let Some(rest) = &mut now.rest {
                *rest = rest.saturating_sub(1);
            }
            if now.rest == Some(0) {
                begin(now, plan, events);
            }
        }
        State::On => {
            come(world, step, now, plan, events);
            fetch(world, step, now, plan);
            if now.coming.is_empty() && now.here.is_empty() {
                events.push(Event::Over { wave: now.wave, special: now.special });
                now.ticks = 0;
                let next = plan.waves.get(now.wave as usize);
                if next.is_none() && plan.endless.is_none() {
                    now.state = State::Won;
                    events.push(Event::Won);
                } else {
                    now.state = State::Waits;
                    now.rest = Some(ticks(next.and_then(|wave| wave.pause).unwrap_or(plan.pause)));
                }
            }
        }
        State::Won | State::Stopped => {}
    }
}

/// Whoever has fallen lies there for a while, sinks into the ground and is gone.
fn clear(world: &mut World, now: &mut Now, plan: &Plan, events: &mut Vec<Event>) {
    let is_down = |who: Entity| world.get::<Health>(who).is_some_and(Health::is_down);
    let (gone, here): (Vec<Entity>, Vec<Entity>) =
        std::mem::take(&mut now.here).into_iter().partition(|who| !world.contains(*who) || is_down(*who));
    now.here = here;
    for who in gone {
        now.felled += 1;
        events.push(Event::Fell(who));
        now.fallen.push(Fallen { who, ticks: 0 });
    }
    let stays = ticks(plan.stays);
    now.fallen.retain_mut(|fallen| {
        fallen.ticks += 1;
        if !world.contains(fallen.who) {
            return false;
        }
        if world.get::<Health>(fallen.who).is_some_and(|own| !own.is_down()) {
            // Somebody has revived it. It does not belong to the wave any more.
            return false;
        }
        let sinks = world.has::<Transform>(fallen.who);
        if fallen.ticks == stays && sinks {
            let_through(world, fallen.who);
        }
        if fallen.ticks < stays + if sinks { 75 } else { 0 } {
            return true;
        }
        world.despawn(fallen.who);
        false
    });
}

/// The ground does not hold it any more, and it is as light as a leaf. By name, so that a flat game has no need for the
/// physics of a space.
fn let_through(world: &mut World, who: Entity) {
    let nothing = json!("");
    for (part, path, value) in [
        ("collider", "layers", nothing.clone()),
        ("collider", "hits", nothing),
        ("character", "gravity_scale", json!(0.1)),
        ("body", "gravity_scale", json!(0.1)),
    ] {
        if world.component(who, part).is_some() {
            world.set_component(who, part, &[path], &value, &mut Reader::tolerant());
        }
    }
}

fn begin(now: &mut Now, plan: &Plan, events: &mut Vec<Event>) {
    now.wave += 1;
    let random = now.random.get_or_insert_with(|| Random::new(1));
    let (wave, tougher) = match (plan.waves.get(now.wave as usize - 1), &plan.endless) {
        (Some(wave), _) => (wave.clone(), 1.),
        (None, Some(endless)) => endless.wave(now.wave - plan.waves.len() as u32, plan.most, random),
        (None, None) => {
            now.state = State::Won;
            events.push(Event::Won);
            return;
        }
    };
    let mut coming = Vec::new();
    for group in &wave.foes {
        for at in 0..group.count {
            coming.push(Coming {
                prefab: group.prefab.clone(),
                tick: ticks(group.after + at as f32 * group.every.unwrap_or(plan.every)),
                places: if group.places.is_empty() { plan.places.clone() } else { group.places.clone() },
                changes: over(plan.changes.clone(), &group.changes),
                tougher,
                waits: 0,
            });
        }
    }
    // Those of the same tick come as the file names them.
    coming.sort_by_key(|one| one.tick);
    (now.state, now.ticks, now.since, now.coming) = (State::On, 0, 1000, coming);
    (now.name, now.special) = (wave.name.clone(), wave.special);
    now.most = wave.most.unwrap_or(plan.most).max(1);
    events.push(Event::Begins { wave: now.wave, name: wave.name, special: wave.special });
}

impl Endless {
    /// The points that the wave with this number may spend, from 1.
    pub fn points(&self, wave: u32) -> f32 {
        let before = wave.saturating_sub(1);
        (self.begin + self.grow * before as f32) * (0..before).fold(1., |all, _| all * self.factor)
    }

    /// What it buys for them, the special ones not counted, and how many times as much health they have.
    pub fn wave(&self, number: u32, most: u32, random: &mut Random) -> (Wave, f32) {
        let special = self.special.iter().filter(|special| number.is_multiple_of(special.every.max(1)));
        let special = special.max_by_key(|special| special.every);
        let mut points = self.points(number);
        let mut foes: Vec<Group> = special.map(|special| special.foes.clone()).unwrap_or_default();
        let mut counts = vec![0; self.foes.len()];
        let mut bought: Vec<usize> = Vec::new();
        while bought.len() < 400 {
            let fits = |at: usize| {
                let one: &Choice = &self.foes[at];
                one.from <= number && one.costs <= points && counts[at] < one.most && one.weight > 0.
            };
            let all: Vec<usize> = (0..self.foes.len()).filter(|at| fits(*at)).collect();
            let sum: f32 = all.iter().map(|at| self.foes[*at].weight).sum();
            let mut dice = random.range(0., sum.into()) as f32;
            let Some(last) = all.last().copied() else { break };
            let taken = all.into_iter().find(|at| {
                dice -= self.foes[*at].weight;
                dice < 0.
            });
            let taken = taken.unwrap_or(last);
            points -= self.foes[taken].costs;
            counts[taken] += 1;
            bought.push(taken);
        }
        for (at, taken) in bought.into_iter().enumerate() {
            let one = &self.foes[taken];
            // One after the other. How many live at once holds them back too.
            let after = at as f32 * 0.6;
            foes.push(Group { prefab: one.prefab.clone(), after, changes: one.changes.clone(), ..Group::default() });
        }
        let most = (most as f32 + self.more * number.saturating_sub(1) as f32) as u32;
        let wave = Wave {
            name: special.map(|special| special.name.clone()).unwrap_or_default(),
            special: special.is_some(),
            pause: None,
            most: Some(most.min(self.limit.max(1))),
            foes,
        };
        (wave, (1..number).fold(1., |all, _| all * self.tougher))
    }
}

/// What a table says, with another one over it.
fn over(below: Value, above: &Value) -> Value {
    match (below, above) {
        (Value::Object(mut below), Value::Object(above)) => {
            for (key, value) in above {
                let old = below.remove(key).unwrap_or(Value::Null);
                below.insert(key.clone(), over(old, value));
            }
            Value::Object(below)
        }
        (below, Value::Null) => below,
        (_, above) => above.clone(),
    }
}

/// The next one appears, if it is time, there is room and a place is free.
fn come<C>(world: &mut World, step: &mut Step<C>, now: &mut Now, plan: &Plan, events: &mut Vec<Event>) {
    now.since = now.since.saturating_add(1);
    let Some(next) = now.coming.first_mut().filter(|next| next.tick <= now.ticks) else { return };
    if now.here.len() >= now.most as usize || now.since < 12 {
        return;
    }
    next.waits += 1;
    if next.waits == 1
        && let Some(missing) = missing(world, plan, next)
    {
        step.log(format!("waves: `{}` cannot come: nothing in the world is called `{missing}`", next.prefab));
    }
    let random = now.random.get_or_insert_with(|| Random::new(1));
    let Some(place) = place(world, plan, next, &now.here, random) else { return };
    let next = now.coming.remove(0);
    now.since = 0;
    let at = match place {
        Place::Space(at, turn) => json!({"transform": {"position": [at.x, at.y, at.z], "rotation": [0, turn, 0]}}),
        Place::Flat(at) => json!({"transform2": {"position": [at.x, at.y]}}),
    };
    // `foes/skeleton` is `skeleton`, and the next ones are `skeleton-2`, `skeleton-3`, so that a script can name them.
    let name = next.prefab.rsplit('/').next().unwrap_or_default();
    // The log tells what is wrong with a prefab.
    let Some(who) = step.spawn(world, &next.prefab, name, over(next.changes, &at)) else { return };
    if let Some(health) = world.get_mut::<Health>(who) {
        health.most *= next.tougher;
        health.safe = health.safe.max(ticks(plan.safe));
    }
    show(world, step, plan, who, &place);
    now.here.push(who);
    events.push(Event::Came(who));
}

/// A wave does not end while the last of it stands somewhere and nobody finds it.
fn fetch<C>(world: &mut World, step: &mut Step<C>, now: &mut Now, plan: &Plan) {
    if plan.strays <= 0. || !now.coming.is_empty() || now.here.len() > 3 {
        now.still.clear();
        return;
    }
    now.still.retain(|one| now.here.contains(&one.who));
    for who in now.here.clone() {
        let (at, lost) = (spot(world, who), world.get::<Health>(who).map_or(0., |own| own.lost));
        let fresh = Still { who, at, lost, ticks: 0 };
        let Some(one) = now.still.iter_mut().find(|one| one.who == who) else {
            now.still.push(fresh);
            continue;
        };
        if one.at.distance_to(at) > 1.5 || one.lost != lost {
            *one = fresh;
            continue;
        }
        one.ticks += 1;
        if one.ticks < ticks(plan.strays) {
            continue;
        }
        one.ticks = 0;
        let others = world.all::<Health>().filter(|(other, own)| !own.is_down() && !now.here.contains(other));
        if others.map(|(other, _)| spot(world, other).distance_to(at)).any(|far| far < f64::from(plan.apart)) {
            continue;
        }
        let mut again = Coming { places: plan.places.clone(), ..Coming::default() };
        if let Some(wave) = plan.waves.get(now.wave as usize - 1).filter(|_| again.places.is_empty()) {
            again.places = wave.foes.iter().flat_map(|group| group.places.clone()).collect();
        }
        let random = now.random.get_or_insert_with(|| Random::new(1));
        let Some(place) = place(world, plan, &again, &now.here, random) else { continue };
        match place {
            Place::Space(at, turn) => {
                let Some(own) = world.get_mut::<Transform>(who) else { continue };
                (own.position, own.rotation) = (at, Quat::from_axis_angle(Vec3::UP, turn.to_radians()));
            }
            Place::Flat(at) => {
                let Some(own) = world.get_mut::<Transform2>(who) else { continue };
                own.position = at;
            }
        }
        step.cut(who);
        show(world, step, plan, who, &place);
    }
}

enum Place {
    /// Where, and in degrees where it looks.
    Space(Vec3, f64),
    Flat(Vec2),
}

fn show<C>(world: &mut World, step: &mut Step<C>, plan: &Plan, who: Entity, place: &Place) {
    if !plan.effect.is_empty() {
        match place {
            Place::Space(at, _) => step.effect(world, &plan.effect, *at),
            Place::Flat(at) => step.effect(world, &plan.effect, *at),
        };
    }
    if !plan.sound.is_empty() {
        match place {
            Place::Space(at, _) => step.sound(&plan.sound, *at),
            Place::Flat(at) => step.sound(&plan.sound, *at),
        };
    }
    let figure =
        std::iter::once(who).chain(world.children(who).iter().copied()).find(|part| world.has::<Animator>(*part));
    let Some(figure) = figure.filter(|_| !plan.shows.is_empty()) else { return };
    // Only if its graph has this movement.
    let Some(movement) = step.movement(world, figure, &plan.shows) else { return };
    if let Some(animator) = world.get_mut::<Animator>(figure) {
        animator.play_once(&plan.shows, 0.);
    }
    // Whoever still climbs out of the ground cannot defend itself, so it cannot be hurt either.
    if let Some(health) = world.get_mut::<Health>(who) {
        health.safe = health.safe.max(ticks(movement.length as f32));
    }
}

/// `gate` is also `gate-1`, `gate-2` and so on.
fn is_called(name: &str, place: &str) -> bool {
    name == place || name.strip_prefix(place).and_then(|rest| rest.strip_prefix('-')).is_some_and(is_number)
}

/// The name of a place that does not exist, if there is no other one for it.
fn missing(world: &World, plan: &Plan, next: &Coming) -> Option<String> {
    let around = plan.around.as_ref().map_or("player", |around| &around.who).to_string();
    let places = if next.places.is_empty() { vec![around] } else { next.places.clone() };
    let is_there = |place: &String| {
        world.entities().into_iter().any(|one| world.name(one).is_some_and(|name| is_called(name, place)))
    };
    if places.iter().any(is_there) { None } else { places.into_iter().next() }
}

/// A free place far enough from everybody who is not of the wave. After a while also one that is nearer.
fn place(world: &World, plan: &Plan, next: &Coming, own: &[Entity], random: &mut Random) -> Option<Place> {
    let folk: Vec<(Vec3, bool)> = world
        .all::<Health>()
        .filter(|(_, health)| !health.is_down())
        .map(|(who, _)| (spot(world, who), own.contains(&who)))
        .collect();
    // How far the nearest one is who is not of the wave. Nobody appears in somebody else.
    let room = |at: Vec3| {
        let far = |of_it: bool| {
            let all = folk.iter().filter(move |(_, own)| *own == of_it).map(|(other, _)| other.distance_to(at));
            all.min_by(f64::total_cmp).unwrap_or(1e9)
        };
        (far(true).min(far(false)) > 1.1).then(|| far(false))
    };
    if next.places.is_empty() {
        let around = plan.around.clone().unwrap_or_default();
        let who = world.find(&around.who)?;
        let flat = world.has::<Transform2>(who);
        let middle = spot(world, who);
        for _ in 0..8 {
            let way = random.direction2() * random.range(around.from.into(), around.to.max(around.from).into());
            let at = middle + if flat { Vec3::new(way.x, way.y, 0.) } else { Vec3::new(way.x, 0., way.y) };
            if room(at).is_some() {
                let turn = Vec3::FORWARD.signed_angle_to(middle - at, Vec3::UP).to_degrees();
                return Some(if flat { Place::Flat(Vec2::new(at.x, at.y)) } else { Place::Space(at, turn) });
            }
        }
        return None;
    }
    let is_one = |name: &str| next.places.iter().any(|place| is_called(name, place));
    let mut free: Vec<(Entity, f64)> = Vec::new();
    for entity in world.entities() {
        if world.name(entity).is_some_and(is_one)
            && let Some(far) = room(spot(world, entity))
        {
            free.push((entity, far));
        }
    }
    let good: Vec<(Entity, f64)> = free.iter().copied().filter(|(_, far)| *far >= f64::from(plan.apart)).collect();
    let chosen = match random.pick(&good) {
        Some((entity, _)) => *entity,
        // The best of the bad ones, but not at once.
        None if next.waits > 120 => free.into_iter().max_by(|one, other| one.1.total_cmp(&other.1))?.0,
        None => return None,
    };
    let at = spot(world, chosen);
    if world.has::<Transform2>(chosen) {
        return Some(Place::Flat(Vec2::new(at.x, at.y)));
    }
    let front = world.global(chosen).basis * Vec3::FORWARD;
    Some(Place::Space(at, Vec3::FORWARD.signed_angle_to(Vec3::new(front.x, 0., front.z), Vec3::UP).to_degrees()))
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn spot(world: &World, who: Entity) -> Vec3 {
    match world.get::<Transform2>(who) {
        Some(place) => Vec3::new(place.position.x, place.position.y, 0.),
        None => world.global(who).origin,
    }
}

/// The name of a wave when it begins, and "Won" after the last. For a game that has nothing of its own for it.
pub fn draw(world: &World, frame: &mut Frame) {
    let Some((_, own)) = world.first::<Waves>() else { return };
    let now = &own.now;
    let (large, small) = match now.state {
        State::On if now.name.is_empty() => (format!("Wave {}", now.wave), String::new()),
        State::On => (now.name.clone(), format!("Wave {}", now.wave)),
        State::Waits if now.wave > 0 => (format!("Wave {} is over", now.wave), String::new()),
        State::Won => ("Won".into(), String::new()),
        _ => return,
    };
    let age = now.ticks as f32;
    let soft = (age / 14.).min((150. - age) / 30.).clamp(0., 1.);
    if soft <= 0. {
        return;
    }
    let unit = frame.size.y / 720.;
    let at = Vec2::new(frame.size.x * 0.5, frame.size.y * 0.17 - (1. - soft) * 12. * unit);
    let color = if now.special { 0xffb14aff } else { 0xfff3dcff };
    let mut say = |text: &str, down: f32, size: f32, color: u32| {
        let at = at + Vec2::new(0., down * unit);
        for (x, y) in [(-1., 1.), (1., 1.), (0., 2.), (0., -1.)] {
            let dark = Color::hex(0x120c08ff).with_alpha(f64::from(soft) * 0.5);
            frame.write(
                fonts::TITLE,
                text,
                at + Vec2::new(x * unit * 1.6, y * unit * 1.6),
                size * unit,
                dark,
                Align::Center,
            );
        }
        frame.write(fonts::TITLE, text, at, size * unit, Color::hex(color).with_alpha(soft.into()), Align::Center);
    };
    say(&large, 0., 52., color);
    if !small.is_empty() {
        say(&small, -34., 22., 0xe8d9bcff);
    }
}

pub fn types(types: &mut Types) {
    types.add::<Waves>().files::<Plan>("waves");
}
