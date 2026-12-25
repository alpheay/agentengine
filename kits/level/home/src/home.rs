//! What one can do in a house by hand: sit down on chairs, lie down in beds, and turn lamps on and off.
//!
//! All of it is `usable`, as what `system/pickup` knows: its `touch` uses what is nearest, and [`step`] answers and goes
//! on with it. For somebody who is not the player there are [`nearest`] and [`touch`]. Doors, fridges and ovens open with
//! `level/doors`.
use super::pickup::{self, Taker, Usable};
use agentengine_game::physics::Layers;
use agentengine_game::prelude::*;
use agentengine_game::{Toward, Turns};

pub fn types(types: &mut Types) {
    types.add::<Seat>();
    types.add::<Switch>();
    types.add::<Sitting>();
}

/// Somebody can sit here, or lie. The figure needs a graph with `sit`, `sit_up`, `sleep` and `wake`, as all of
/// `animation/person` have.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Seat {
    /// Where the feet stand of somebody who sits down, seen from the entity: right before the seat, which is 0.4 metres
    /// high. Of a bed it is on top of the foot end, and the head lies behind that. Each is for one.
    pub places: Vec<Vec3>,
    /// Where they look then, in degrees to the left of its front.
    pub turn: f32,
    /// It is a bed. They lie down on it and look along its front.
    pub lies: bool,
    /// How near somebody has to be, in metres from one of the places.
    #[reflect(min = 0)]
    pub reach: f32,
}

impl Default for Seat {
    fn default() -> Self {
        Self { places: vec![Vec3::ZERO], turn: 0., lies: false, reach: 1.7 }
    }
}

/// Turns the `light`, the glow and the `emitter` of its entity and of its parts on and off. The prefabs of lamps have it.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Switch {
    pub on: bool,
    /// How near somebody has to be, in metres, not counting the height.
    #[reflect(min = 0)]
    pub reach: f32,
    pub sound: String,
    /// What its parts are like when it is on. Empty while it is.
    #[reflect(memory)]
    pub bright: Vec<Bright>,
}

/// How strong a lamp shines, and how strong it glows.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Bright {
    pub part: Entity,
    pub light: f32,
    pub glow: f32,
}

impl Default for Switch {
    fn default() -> Self {
        Self { on: true, reach: 1.5, sound: "lever".into(), bright: Vec::new() }
    }
}

/// Somebody is on the way to a seat, or sits there. [`touch`] gives it to them, and [`step`] takes it away.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Sitting {
    #[reflect(live)]
    pub seat: Option<Entity>,
    /// Which of its places.
    #[reflect(live)]
    pub place: u32,
    #[reflect(live)]
    pub phase: Phase,
    /// Since the phase began.
    #[reflect(live)]
    pub ticks: u64,
    /// Where they stood before they sat down, to stand there again.
    #[reflect(live)]
    pub from: Vec3,
    /// Where they looked before.
    #[reflect(live)]
    pub looked: Toward,
    /// What they touched, and how heavy they were. On a seat nothing pushes them away.
    #[reflect(live)]
    pub hits: Layers,
    #[reflect(live)]
    pub weight: f32,
}

impl Default for Sitting {
    fn default() -> Self {
        Self {
            seat: None,
            place: 0,
            phase: Phase::Comes,
            ticks: 0,
            from: Vec3::ZERO,
            looked: Toward::Walk,
            hits: Layers::All,
            weight: 1.,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Phase {
    /// Walks to the seat.
    #[default]
    Comes,
    /// Turns around and slides in front of it.
    Turns,
    /// Sits down, and sits.
    Sits,
    /// Stands up.
    Rises,
}

/// What a hint says about seats and lamps.
const WORDS: [&str; 5] = ["Sit down", "Lie down", "Stand up", "Turn on", "Turn off"];

/// What has come of [`touch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Touch {
    Nothing,
    Sits,
    Rises,
    On,
    Off,
}

/// The seat or the lamp that somebody can use from where they are, or `None`. Whoever sits gets his own seat, to stand
/// up. A game shows the key to press there.
pub fn nearest(world: &World, who: Entity) -> Option<Entity> {
    if let Some(own) = world.get::<Sitting>(who) {
        return own.seat.filter(|_| own.phase == Phase::Sits);
    }
    let from = world.global(who).origin;
    let far = |at: Vec3, reach: f32| {
        let way = at - from;
        let flat = Vec3::new(way.x, 0., way.z).length();
        (way.y.abs() < 2.5 && flat <= f64::from(reach)).then_some(flat)
    };
    // Not from behind a chair, where it is in the way.
    let before = |it: Entity, seat: &Seat, at: Vec3| {
        let front = world.global(it).basis * Vec3::FORWARD.rotated(Vec3::UP, f64::from(seat.turn).to_radians());
        seat.lies || (from - at).dot(front) > -0.8
    };
    let seats = world.all::<Seat>().filter_map(|(it, seat)| {
        let at = place(world, it, from)?.1;
        before(it, seat, at).then(|| far(at, seat.reach).map(|far| (it, far)))?
    });
    let lamps = world.all::<Switch>().filter_map(|(it, lamp)| Some((it, far(world.global(it).origin, lamp.reach)?)));
    seats.chain(lamps).min_by(|(_, one), (_, other)| one.total_cmp(other)).map(|(it, _)| it)
}

/// Sit down, stand up again, or turn a lamp on or off.
pub fn touch<C>(world: &mut World, step: &mut Step<C>, who: Entity, what: Entity) -> Touch {
    // This is the answer if somebody has just used it, and there shall be no second one.
    pickup::answer(world, what);
    let at = world.global(what).origin;
    if let Some(lamp) = world.get_mut::<Switch>(what) {
        lamp.on = !lamp.on;
        let (is_on, sound) = (lamp.on, lamp.sound.clone());
        if !sound.is_empty() {
            step.sound(&sound, at);
        }
        return if is_on { Touch::On } else { Touch::Off };
    }
    if world.has::<Sitting>(who) {
        return if rise(world, who) { Touch::Rises } else { Touch::Nothing };
    }
    let Some((free, _)) = place(world, what, world.global(who).origin) else { return Touch::Nothing };
    let looked = turning(world, who).and_then(|it| world.get::<Turns>(it)).map_or(Toward::Walk, |turns| turns.at);
    world.insert(who, Sitting { seat: Some(what), place: free, looked, ..Sitting::default() });
    Touch::Sits
}

/// Stand up, or stay away from the seat on the way there: `false` if nobody sits. Call it when somebody wants to walk.
pub fn rise(world: &mut World, who: Entity) -> bool {
    let Some(own) = world.get_mut::<Sitting>(who) else { return false };
    match own.phase {
        Phase::Comes => free(world, who),
        Phase::Sits => {
            (own.phase, own.ticks) = (Phase::Rises, 0);
            let seat = own.seat;
            let lies = seat.and_then(|seat| world.get::<Seat>(seat)).is_some_and(|seat| seat.lies);
            play(world, who, if lies { "wake" } else { "sit_up" }, 0.2);
        }
        Phase::Turns | Phase::Rises => return false,
    }
    true
}

/// Once in each `step`, after what moves the player and before `step.physics`: go to seats, sit and stand up, and turn
/// lamps on and off.
pub fn step<C>(world: &mut World, step: &mut Step<C>) {
    if step.is_frozen(world) {
        return;
    }
    offer(world);
    let used: Vec<Entity> = world.all::<Usable>().filter(|(_, own)| own.by.is_some()).map(|(it, _)| it).collect();
    for it in used.into_iter().filter(|it| world.has::<Seat>(*it) || world.has::<Switch>(*it)).collect::<Vec<_>>() {
        if let Some(who) = pickup::answer(world, it) {
            touch(world, step, who, it);
        }
    }
    let all: Vec<Entity> = world.all::<Sitting>().map(|(who, _)| who).collect();
    for who in all {
        sit(world, who);
    }
    let all: Vec<Entity> = world.all::<Switch>().map(|(lamp, _)| lamp).collect();
    for lamp in all {
        shine(world, lamp);
    }
}

/// Seats and lamps are some of all things that one can use, with one key and one hint for all of them.
fn offer(world: &mut World) {
    // The one who plays gets the own seat to stand up from. A seat where somebody else sits is no offer.
    let plays = |who: Entity| world.has::<Taker>(who) || world.name(who) == Some("player");
    let mine = world.all::<Sitting>().find(|(who, _)| plays(*who)).map(|(_, own)| (own.seat, own.phase));
    let mut all = Vec::new();
    for (it, seat) in world.all::<Seat>() {
        let is_free = place(world, it, Vec3::ZERO).is_some();
        let (text, on) = match mine {
            Some((own, phase)) => ("Stand up", own == Some(it) && phase == Phase::Sits),
            None => (if seat.lies { "Lie down" } else { "Sit down" }, is_free),
        };
        let middle = seat.places.iter().copied().sum::<Vec3>() / seat.places.len().max(1) as f64;
        let wide = seat.places.iter().map(|at| (*at - middle).length()).fold(0., f64::max) as f32;
        // The hint stands over the seat, and not over the feet.
        let at = Vec3::new(middle.x, middle.y + if seat.lies { 0.3 } else { 0.9 }, middle.z);
        // Not from behind a chair, where it is in the way.
        let front = if seat.lies || seat.turn != 0. || mine.is_some() { 180. } else { 125. };
        all.push((it, Usable { text: text.into(), at, reach: seat.reach + wide, front, on, ..Usable::default() }));
    }
    for (it, lamp) in world.all::<Switch>() {
        let text = if lamp.on { "Turn off" } else { "Turn on" };
        let (at, on) = (Vec3::new(0., 0.9, 0.), mine.is_none());
        all.push((it, Usable { text: text.into(), at, reach: lamp.reach, on, ..Usable::default() }));
    }
    for (it, new) in all {
        match world.get_mut::<Usable>(it) {
            // The scene can have words of its own for it.
            Some(own) if !WORDS.contains(&own.text.as_str()) => own.on = new.on,
            Some(own) => {
                let (by, since) = (own.by, own.since);
                *own = Usable { by, since, ..new };
            }
            None => drop(world.insert(it, new)),
        }
    }
}

/// The nearest place of a seat on which nobody sits, and where it is.
fn place(world: &World, seat: Entity, from: Vec3) -> Option<(u32, Vec3)> {
    let own = world.get::<Seat>(seat)?;
    let is_free = |place: u32| world.all::<Sitting>().all(|(_, one)| one.seat != Some(seat) || one.place != place);
    let there = world.global(seat);
    let all = own.places.iter().enumerate().map(|(i, at)| (i as u32, there.basis * *at + there.origin));
    all.filter(|(i, _)| is_free(*i))
        .min_by(|(_, one), (_, other)| (*one - from).length().total_cmp(&(*other - from).length()))
}

/// The entity with the `turns` of somebody: itself or one of its parts.
fn turning(world: &World, who: Entity) -> Option<Entity> {
    std::iter::once(who).chain(world.children(who).iter().copied()).find(|part| world.has::<Turns>(*part))
}
fn play(world: &mut World, who: Entity, state: &str, fade: f64) {
    let part =
        std::iter::once(who).chain(world.children(who).iter().copied()).find(|part| world.has::<Animator>(*part));
    if let Some(animator) = part.and_then(|part| world.get_mut::<Animator>(part)) {
        animator.play(state, fade);
    }
}

fn sit(world: &mut World, who: Entity) {
    let Some(own) = world.get_mut::<Sitting>(who) else { return };
    own.ticks += 1;
    let own = own.clone();
    let seat = own.seat.and_then(|it| Some((world.global(it), world.get::<Seat>(it)?.clone())));
    let Some((there, seat)) = seat else {
        play(world, who, "ground", 0.2);
        return free(world, who);
    };
    let to = there.basis * seat.places.get(own.place as usize).copied().unwrap_or_default() + there.origin;
    let front = there.basis * Vec3::FORWARD.rotated(Vec3::UP, f64::from(seat.turn).to_radians());
    let from = world.global(who).origin;
    let flat = |way: Vec3| Vec3::new(way.x, 0., way.z);
    let Some(character) = world.get_mut::<Character>(who) else { return free(world, who) };
    (character.walk, character.jump) = (Vec3::ZERO, 0.);
    let mut next = None;
    match own.phase {
        Phase::Comes => {
            // To the space before the seat: first past its arms, then along it.
            let ahead = (from - to).dot(front);
            let aside = flat(from - to - front * ahead).length();
            let way = flat(match () {
                () if seat.lies => to - from,
                () if aside > 0.5 && ahead < 0.2 => front * (0.3 - ahead),
                () => to + front * 0.34 - from,
            });
            let is_stuck = own.ticks > 12 && flat(character.velocity).length() < 0.4;
            if way.length() < 0.1 || is_stuck || own.ticks > 120 {
                // Something is in the way, such as the table before a chair: the rest goes without steps.
                if flat(to - from).length() > 1.3 {
                    return free(world, who);
                }
                next = Some(Phase::Turns);
            } else {
                character.walk = way * ((way.length() * 5.).clamp(0.8, 1.8) / way.length());
            }
        }
        Phase::Turns => {
            slide(world, who, own.from, to, own.ticks);
            if own.ticks > SLIDE {
                next = Some(Phase::Sits);
                play(world, who, if seat.lies { "sleep" } else { "sit" }, 0.2);
            }
        }
        Phase::Sits => {}
        Phase::Rises => {
            let up = if seat.lies { 100 } else { 45 };
            slide(world, who, to, own.from, own.ticks.saturating_sub(up));
            if own.ticks > up + SLIDE {
                return free(world, who);
            }
        }
    }
    if own.phase != Phase::Comes
        && let Some(turns) = turning(world, who).and_then(|it| world.get_mut::<Turns>(it))
    {
        turns.at = Toward::Point(to + front * 50.);
    }
    let Some(phase) = next else { return };
    let (hits, weight) =
        if phase == Phase::Turns { hold(world, who, Layers::None, 0.) } else { (own.hits, own.weight) };
    let Some(own) = world.get_mut::<Sitting>(who) else { return };
    (own.phase, own.ticks, own.hits, own.weight) = (phase, 0, hits, weight);
    if phase == Phase::Turns {
        own.from = from;
    }
}

/// Change what somebody touches and how heavy he is, and tell what it was.
fn hold(world: &mut World, who: Entity, hits: Layers, weight: f32) -> (Layers, f32) {
    let hits = world.get_mut::<Collider>(who).map_or(Layers::All, |own| std::mem::replace(&mut own.hits, hits));
    let weight = world.get_mut::<Character>(who).map_or(1., |own| std::mem::replace(&mut own.gravity_scale, weight));
    (hits, weight)
}

/// Ticks that somebody needs from where he stopped to the seat.
const SLIDE: u64 = 18;

/// Go from one place to the other, however near the furniture is, and hop if one of them is higher.
fn slide(world: &mut World, who: Entity, from: Vec3, to: Vec3, ticks: u64) {
    let part = (ticks as f64 / SLIDE as f64).min(1.);
    let hop = f64::from((to.y - from.y).abs()) * 3. * part * (1. - part);
    let even = part * part * (3. - 2. * part);
    if let Some(transform) = world.get_mut::<Transform>(who)
        && ticks > 0
    {
        transform.position = from + (to - from) * even + Vec3::UP * hop;
    }
}

/// Somebody who sat goes his own way again.
fn free(world: &mut World, who: Entity) {
    let Some(Sitting { looked, hits, weight, phase, .. }) = world.remove::<Sitting>(who) else { return };
    if phase != Phase::Comes {
        hold(world, who, hits, weight);
    }
    if let Some(turns) = turning(world, who).and_then(|it| world.get_mut::<Turns>(it)) {
        turns.at = looked;
    }
}

fn shine(world: &mut World, lamp: Entity) {
    let Some(own) = world.get::<Switch>(lamp) else { return };
    if own.on == own.bright.is_empty() {
        return;
    }
    if own.on {
        for Bright { part, light, glow } in
            std::mem::take(&mut world.get_mut::<Switch>(lamp).expect("it is there").bright)
        {
            dim(world, part, light, glow, true);
        }
        return;
    }
    let parts: Vec<Entity> = std::iter::once(lamp).chain(world.children(lamp).iter().copied()).collect();
    let mut bright = Vec::new();
    for part in parts {
        let light = world.get::<Light>(part).map_or(0., |light| light.energy);
        let glow = world.get::<Material>(part).map_or(0., |material| material.energy);
        dim(world, part, 0., 0., false);
        bright.push(Bright { part, light, glow });
    }
    world.get_mut::<Switch>(lamp).expect("it is there").bright = bright;
}

fn dim(world: &mut World, part: Entity, light: f32, glow: f32, is_on: bool) {
    if let Some(own) = world.get_mut::<Light>(part) {
        own.energy = light;
    }
    if let Some(own) = world.get_mut::<Material>(part) {
        own.energy = glow;
    }
    if let Some(own) = world.get_mut::<Emitter>(part) {
        own.on = is_on;
    }
}
