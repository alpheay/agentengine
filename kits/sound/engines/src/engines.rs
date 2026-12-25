//! Engines that are heard: loops of a few speeds that go over into each other, gears, wheels and wind. The sound follows
//! how fast the entity moves, so nothing has to be told to it.
use agentengine_game::Place;
use agentengine_game::math::{real, vec2, vec3};
use agentengine_game::prelude::*;

/// An engine on whatever drives or flies: `motor = { kind = "car", top = 45 }`. [`step`] keeps its loops as children of
/// the entity.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Motor {
    /// `car`, `truck`, `kart`, `motorbike`, `rotors` of a drone, `helicopter`, `jet`, `thruster` or `hover`.
    pub kind: String,
    /// Off is silence. A car is heard to start and to stop.
    pub on: bool,
    /// The speed at which it turns as fast as it can in the last gear, in metres per second or units of a flat world. With
    /// 0 the speed does not count, and the game writes `turns` itself.
    #[reflect(min = 0)]
    pub top: f32,
    /// 1 is for whatever has none, such as a kart with one gear, a drone or a jet.
    #[reflect(min = 1, max = 12)]
    pub gears: u32,
    /// How hard it works, from 0 for rolling to 1 for full gas. Without it, by whether the entity gets faster.
    #[reflect(min = 0, max = 1)]
    pub gas: Option<f32>,
    /// How much the wheels slide, from 0 to 1. The game writes it.
    #[reflect(min = 0, max = 1)]
    pub skid: f32,
    /// The loop of the wheels: `wheels-road`, `wheels-gravel`, or empty for none. Without it, what fits the kind.
    pub wheels: Option<String>,
    /// Of all of it.
    #[reflect(min = 0, max = 8)]
    pub volume: f32,
    /// Farther away than this it is not heard.
    #[reflect(min = 0)]
    pub range: Option<f32>,
    /// How fast it turns now, from 0 for idle to 1 for as fast as it can.
    #[reflect(min = 0, max = 1)]
    pub turns: f32,
    /// The gear it is in now.
    pub gear: u32,
    /// How fast the entity moves now.
    pub speed: f32,
    /// What [`step`] remembers: how hard it works, the place of the last tick, seconds since it was switched on and since
    /// the last change of gear, and the entities with the loops.
    pub works: f32,
    pub last: Option<Vec3>,
    pub since: f32,
    pub shifted: f32,
    pub loops: Vec<Entity>,
}

impl Default for Motor {
    fn default() -> Self {
        Self {
            kind: "car".into(),
            on: true,
            top: 40.,
            gears: 5,
            gas: None,
            skid: 0.,
            wheels: None,
            volume: 1.,
            range: Some(90.),
            turns: 0.,
            gear: 1,
            speed: 0.,
            works: 0.,
            last: None,
            since: 60.,
            shifted: 1.,
            loops: Vec::new(),
        }
    }
}

/// The loops of an engine, each with the turns per minute at which it is as recorded.
struct Kind {
    name: &'static str,
    idle: f32,
    most: f32,
    loops: &'static [(&'static str, f32)],
    wheels: &'static str,
    /// It is heard to start and stop.
    starts: bool,
}

const fn flies(name: &'static str, idle: f32, most: f32, loops: &'static [(&'static str, f32)]) -> Kind {
    Kind { name, idle, most, loops, wheels: "", starts: false }
}

const KINDS: [Kind; 9] = [
    Kind {
        name: "car",
        idle: 780.,
        most: 6400.,
        loops: &[
            ("car-idle", 750.),
            ("car-low", 1170.),
            ("car-middle", 1710.),
            ("car-high", 3000.),
            ("car-top", 5130.),
        ],
        wheels: "wheels-road",
        starts: true,
    },
    Kind {
        name: "truck",
        idle: 600.,
        most: 2300.,
        loops: &[("truck-idle", 600.), ("truck-middle", 960.), ("truck-high", 1500.)],
        wheels: "wheels-road",
        starts: true,
    },
    Kind {
        name: "kart",
        idle: 1500.,
        most: 7000.,
        loops: &[("kart-low", 1700.), ("kart-high", 3400.)],
        wheels: "wheels-road",
        starts: false,
    },
    Kind {
        name: "motorbike",
        idle: 1300.,
        most: 7600.,
        loops: &[("motorbike-low", 1700.), ("motorbike-high", 3400.)],
        wheels: "wheels-road",
        starts: false,
    },
    flies("rotors", 0.75, 1.4, &[("rotors", 1.)]),
    flies("helicopter", 0.85, 1.12, &[("helicopter", 1.)]),
    flies("jet", 0.7, 1.4, &[("engines/jet", 1.)]),
    flies("thruster", 0.75, 1.3, &[("thruster", 1.)]),
    flies("hover", 0.85, 1.5, &[("hover", 1.)]),
];

impl Motor {
    pub fn new(kind: &str, top: f32) -> Self {
        Self { kind: kind.into(), top, ..Self::default() }
    }
    /// Turns per minute, for an instrument. Of what flies it is a share of a hundred.
    pub fn per_minute(&self) -> f32 {
        let kind = kind(&self.kind);
        let turns = kind.idle + (kind.most - kind.idle) * self.turns;
        if kind.most < 10. { turns * 100. } else { turns }
    }
    /// The speed at which a gear is at its end.
    fn end_of(&self, gear: u32) -> f32 {
        self.top * real::pow(f64::from(gear) / f64::from(self.gears.max(1)), 0.85) as f32
    }
}

/// The names of all kinds, for a list.
pub fn kinds() -> impl Iterator<Item = &'static str> {
    KINDS.iter().map(|kind| kind.name)
}

fn kind(name: &str) -> &'static Kind {
    KINDS.iter().find(|kind| kind.name == name).unwrap_or(&KINDS[0])
}

/// Once in each `step`, after everything has moved.
pub fn step<C>(world: &mut World, step: &mut Step<C>) {
    if step.is_frozen(world) {
        return;
    }
    let seconds = step.seconds as f32;
    for entity in world.having::<&Motor>() {
        let place = match world.get::<Transform2>(entity) {
            Some(flat) => vec3(flat.position.x(), flat.position.y(), 0.),
            None => world.global(entity).origin,
        };
        let Some(motor) = world.get_mut::<Motor>(entity) else { continue };
        let told = turn(motor, place, seconds);
        let motor = motor.clone();
        for name in told {
            let at: Place =
                if world.has::<Transform2>(entity) { vec2(place.x(), place.y()).into() } else { place.into() };
            let sound = step.sound(name, at);
            (sound.volume, sound.by) = (motor.volume * if name == "gear" { 0.35 } else { 1. }, Some(entity));
        }
        let loops = voices(&motor);
        let found = hear(world, entity, &motor, &loops);
        if let Some(motor) = world.get_mut::<Motor>(entity) {
            motor.loops = found;
        }
    }
}

/// One tick of the engine itself. It returns what is heard once.
fn turn(motor: &mut Motor, place: Vec3, seconds: f32) -> Vec<&'static str> {
    let mut told = Vec::new();
    let kind = kind(&motor.kind);
    // More than twice as fast as it can is no speed but a new place.
    let moved = motor.last.map_or(0., |last| (place - last).length() as f32 / seconds.max(1e-4));
    let moved = if motor.top > 0. && moved > motor.top * 2. { motor.speed } else { moved };
    motor.last = Some(place);
    let gain = (moved - motor.speed) / seconds.max(1e-4);
    motor.speed += (moved - motor.speed) * (seconds * 12.).min(1.);

    // `since` runs up while it is on and stands below zero while it is off.
    if motor.on && motor.since < 0. {
        motor.since = 0.;
        told.extend(kind.starts.then_some("car-start"));
    } else if !motor.on && motor.since >= 0. {
        motor.since = -1.;
        told.extend(kind.starts.then_some("car-stop"));
    } else if motor.on {
        motor.since = (motor.since + seconds).min(60.);
    }
    let works = motor.gas.unwrap_or(if gain > motor.top * 0.004 && moved > 0.1 { 1. } else { 0.15 });
    motor.works += (works - motor.works) * (seconds * 7.).min(1.);
    motor.shifted = (motor.shifted + seconds).min(1.);
    if motor.top <= 0. {
        return told;
    }

    motor.gears = motor.gears.max(1);
    motor.gear = motor.gear.clamp(1, motor.gears);
    if motor.shifted > 0.35 {
        let gear = motor.gear;
        if gear < motor.gears && motor.speed > motor.end_of(gear) * 0.9 {
            motor.gear += 1;
        } else if gear > 1 && motor.speed < motor.end_of(gear - 1) * 0.6 {
            motor.gear -= 1;
        }
        if motor.gear != gear {
            motor.shifted = 0.;
            told.push("gear");
        }
    }
    let rolls = (motor.speed / motor.end_of(motor.gear)).min(1.);
    // Somebody who stands and gives gas hears it too.
    let stands = (1. - motor.speed / (motor.top * 0.1)).max(0.);
    let wanted = rolls.max(motor.gas.unwrap_or(0.) * 0.65 * stands);
    let much = if wanted > motor.turns { 3.2 } else { 2.4 } * seconds;
    motor.turns += (wanted - motor.turns).clamp(-much, much);
    told
}

/// What is heard at the moment: each loop with its volume and its pitch.
fn voices(motor: &Motor) -> Vec<(String, f32, f32)> {
    let kind = kind(&motor.kind);
    let mut all = Vec::new();
    // A starter runs before the engine does.
    let late = if kind.starts { 0.55 } else { 0. };
    let awake = if motor.on { ((motor.since - late) / 0.5).clamp(0., 1.) } else { 0. };
    let turns = kind.idle + (kind.most - kind.idle) * motor.turns.clamp(0., 1.);
    // Between two gears the foot is off the gas.
    let gap = if motor.shifted < 0.18 { 0.55 } else { 1. };
    let loud = awake * gap * (0.5 + 0.3 * motor.turns + 0.2 * motor.works);
    let next = kind.loops.iter().position(|(_, own)| *own > turns).unwrap_or(kind.loops.len());
    let low = next.saturating_sub(1);
    // Goes over in the middle between two loops, so that most of the time only one is heard.
    let part = kind.loops.get(next).filter(|_| next > 0).map_or(0., |(_, own)| {
        let below = f64::from(kind.loops[low].1);
        let way = real::log(f64::from(turns) / below) / real::log(f64::from(*own) / below);
        let way = ((way - 0.25) / 0.5).clamp(0., 1.);
        (way * way * (3. - 2. * way)) as f32
    });
    for (i, (name, own)) in kind.loops.iter().enumerate() {
        let part = if i == low {
            1. - part
        } else if i == low + 1 {
            part
        } else {
            0.
        };
        all.push(((*name).to_owned(), loud * part.sqrt(), turns / own));
    }
    let fast = if motor.top > 0. { (motor.speed / motor.top).clamp(0., 1.3) } else { 0. };
    let wheels = motor.wheels.as_deref().unwrap_or(kind.wheels);
    if !wheels.is_empty() {
        all.push((wheels.to_owned(), 0.55 * fast, 0.75 + 0.45 * fast));
        all.push(("engines/skid".to_owned(), 0.8 * motor.skid.clamp(0., 1.), 0.92 + 0.14 * fast));
    }
    all.push(("wind-rush".to_owned(), 0.6 * fast * fast, 0.8 + 0.3 * fast));
    all
}

/// The loops as children of the entity. Those that nobody hears do not play.
fn hear(world: &mut World, entity: Entity, motor: &Motor, voices: &[(String, f32, f32)]) -> Vec<Entity> {
    let mut found: Vec<Entity> = motor.loops.iter().copied().filter(|&own| world.parent(own) == Some(entity)).collect();
    for own in found.split_off(found.len().min(voices.len())) {
        world.despawn(own);
    }
    for (i, (file, volume, pitch)) in voices.iter().enumerate() {
        let on = *volume > 0.004;
        if i == found.len() {
            // Without its folder: `/` stands between parent and child in a name.
            let own = world.spawn(&format!("motor-{}", file.rsplit('/').next().unwrap_or(file)));
            if world.has::<Transform2>(entity) {
                world.insert(own, Transform2::default());
            } else {
                world.insert(own, Transform::default());
            }
            let _ = world.attach(own, Some(entity));
            found.push(own);
        }
        let source = SoundSource {
            file: file.clone(),
            volume: volume * motor.volume,
            pitch: pitch.clamp(0.05, 16.),
            range: motor.range,
            repeat: true,
            on,
        };
        if world.get::<SoundSource>(found[i]) != Some(&source) {
            world.insert(found[i], source);
        }
    }
    found
}

pub fn types(types: &mut Types) {
    types.add::<Motor>();
}
