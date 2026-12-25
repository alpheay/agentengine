//! Six persons who are no players walk, run, jump, crouch, slide and dodge, each on a lane.
#[cfg(test)]
use crate::kit::legs::What;
use crate::kit::legs::{self, Legs, Told, Want};
use agentengine_game::math::real;
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;

const NAMES: [&str; 6] = ["walk", "run", "jump", "crouch", "slide", "dodge"];

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// What has happened to whom, for the tests.
    pub told: Vec<legs::Event>,
}

/// Somebody with legs, and what moves them: here a lane, in a game an AI.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Runner {
    pub legs: Legs,
    /// Goes to and fro by itself, 1 to the right and -1 to the left. With 0 it does what `want` says.
    pub way: f32,
    pub want: Want,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// From now on one of them wants this, and nothing by itself.
    Want { who: String, want: Want },
}

impl Game for Demo {
    const NAME: &str = "legs";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
        types.add::<Runner>();
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.load("move/legs")?;
        for name in NAMES {
            if let Some(who) = world.find(name) {
                world.insert(who, Runner { way: 1., ..Runner::default() });
            }
        }
        Ok(Self { world, physics: Physics::default(), told: Vec::new() })
    }

    fn controls(&self, _: &Controls, _: &mut Vec<Command>) {}

    fn step(&mut self, step: &mut Step<Command>) {
        for Command::Want { who, want } in step.commands {
            if let Some(runner) = self.world.find(who).and_then(|who| self.world.get_mut::<Runner>(who)) {
                (runner.way, runner.want) = (0., *want);
            }
        }
        let mut told = Told::default();
        for name in NAMES {
            let Some(who) = self.world.find(name) else { continue };
            let at = legs::feet(&self.world, who);
            let Some(mut runner) = self.world.get::<Runner>(who).cloned() else { continue };
            if runner.way != 0. {
                runner.want = on_lane(name, at, &mut runner.way, step.tick.0);
            }
            legs::go(&mut self.world, step, who, &mut runner.legs, &runner.want, &mut told);
            self.world.insert(who, runner);
        }
        step.physics(&mut self.world, &mut self.physics);
        legs::show(&mut self.world, step, &told);
        self.told.extend(told.events);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

/// To the end of the lane and back, with what belongs to it on the way.
fn on_lane(name: &str, at: Vec3, way: &mut f32, tick: u64) -> Want {
    if at.x * *way > 7.6 {
        *way = -*way;
    }
    let go = Want { way: Vec3::new(*way, 0., 0.), ..Want::default() };
    // So far it still is to a place, if it goes there.
    let before = |x: f32| (x - at.x) * *way;
    match name {
        "walk" => Want { slow: true, ..go },
        "jump" => Want { jump: [-3.4, 1.4].into_iter().any(|x| (-1.2..1.3).contains(&before(x))), ..go },
        "crouch" => Want { crouch: at.x.abs() < 2.1, ..go },
        "slide" => Want { sprint: true, crouch: (-1.3..2.2).contains(&before(-1.2)), ..go },
        "dodge" => Want { dodge: tick % 70 == 20, ..go },
        _ => go,
    }
}

/// Goes through the course of the demos of `move/third-person`, `move/first-person` and `move/top-down` by itself, until
/// a player takes over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Guide {
    pub stage: usize,
    pub ticks: u32,
    /// Where it looks: where it goes, or on the lift where that goes.
    pub front: Vec3,
    /// How fast it turns the camera, in degrees per tick.
    pub turns: f32,
}

/// What it does on the way to a place.
#[derive(Clone, Copy, PartialEq)]
enum Do {
    Run,
    Walk,
    Sprint,
    /// Jumps at the beginning, with the speed that it has.
    Jump,
    Leap,
    Crouch,
    Slide,
    Dodge,
    /// Stands until the lift is there, on this side or on the other.
    Board,
    Ride,
}

const COURSE: [(f32, f32, Do); 24] = [
    (0., 6.4, Do::Run),
    (0., 1.2, Do::Run),
    (0., -2.2, Do::Jump),
    (0., -2.8, Do::Sprint),
    (0., -6.4, Do::Leap),
    (0., -11.2, Do::Crouch),
    (0., -12.3, Do::Run),
    (0.2, -12.5, Do::Board),
    (0.4, -14.5, Do::Run),
    (0.4, -14.5, Do::Ride),
    (12.4, -14.6, Do::Run),
    (12.4, -12.6, Do::Run),
    (12.4, -7., Do::Run),
    (12.4, -4.3, Do::Walk),
    (12.4, -1., Do::Run),
    (12.4, 4., Do::Run),
    (12.4, 9.2, Do::Run),
    (9.5, 12.4, Do::Dodge),
    (6., 13.2, Do::Run),
    (6., 11.3, Do::Sprint),
    (6., 7.4, Do::Slide),
    (3., 7.4, Do::Run),
    (0., 9.8, Do::Dodge),
    (0., 10.2, Do::Walk),
];

impl Guide {
    /// What it wants now, for somebody whose feet are there.
    pub fn want(&mut self, world: &World, feet: Vec3) -> Want {
        let lift = world.find("lift").map_or(0., |lift| world.global(lift).origin.x);
        for _ in 0..2 {
            let (x, z, act) = COURSE[self.stage % COURSE.len()];
            let way = Vec3::new(x - feet.x, 0., z - feet.z);
            self.ticks += 1;
            let there = match act {
                Do::Board => lift < 0.45 && self.ticks > 20,
                Do::Ride => lift > 9.35,
                _ => way.length() < 0.25,
            };
            if there {
                (self.stage, self.ticks) = ((self.stage + 1) % COURSE.len(), 0);
                continue;
            }
            let stands = matches!(act, Do::Board | Do::Ride);
            let part = if act == Do::Walk { 0.5 } else { 1. };
            match act {
                Do::Ride => self.front = Vec3::RIGHT,
                Do::Board => self.front = Vec3::FORWARD,
                _ if way.length() > 0.5 => self.front = way.normalized(),
                _ => {}
            }
            return Want {
                way: if stands { Vec3::ZERO } else { way.normalized() * part },
                jump: matches!(act, Do::Jump | Do::Leap) && self.ticks < 25,
                sprint: matches!(act, Do::Sprint | Do::Leap | Do::Slide),
                crouch: matches!(act, Do::Crouch | Do::Slide),
                dodge: act == Do::Dodge && self.ticks < 5,
                ..Want::default()
            };
        }
        Want::default()
    }

    /// Turns the camera there as well.
    pub fn look(&mut self, world: &mut World, quick: f32) {
        turn_camera(world, &mut self.turns, self.front, quick);
    }
}

/// Turn the camera to a direction as a hand on the mouse would, a little in each tick. `turns` is how fast it does, in
/// degrees per tick, and 1 is `quick`.
pub fn turn_camera(world: &mut World, turns: &mut f32, front: Vec3, quick: f32) {
    if front == Vec3::ZERO {
        return;
    }
    let goal = real::atan2(-front.x(), -front.z()).to_degrees() as f32;
    world.each::<&mut Rig>(|_, rig| {
        let yaw = rig.yaw.unwrap_or(0.);
        let away = (goal - yaw + 180.).rem_euclid(360.) - 180.;
        *turns += ((away * 0.07 * quick).clamp(-4. * quick, 4. * quick) - *turns) * 0.14;
        rig.yaw = Some(yaw + *turns);
    });
}

/// The lift of that course: nine metres in three seconds, softly, and a rest of one at each end.
pub fn move_lift(world: &mut World, tick: Tick) {
    let Some(lift) = world.find("lift") else { return };
    let phase = (tick.0 % 480) as f32;
    let speed = |phase: f32| {
        let part = (phase + 0.5) / 180.;
        if (0. ..180.).contains(&phase) { 18. * part * (1. - part) } else { 0. }
    };
    if let Some(body) = world.get_mut::<Body>(lift) {
        body.velocity = Vec3::new(speed(phase) - speed(phase - 240.), 0., 0.);
    }
}

/// One of them alone, without its own will.
#[cfg(test)]
struct Trial {
    play: Play<Demo>,
    who: Entity,
}
#[cfg(test)]
impl Trial {
    fn new(who: &str, at: Vec3) -> Result<Self> {
        let mut play = Play::<Demo>::new(1)?;
        for (i, name) in NAMES.into_iter().enumerate() {
            play.send(Command::Want { who: name.into(), want: Want::default() });
            // Out of the way.
            let one = play.game().world.find(name).unwrap();
            let aside = Vec3::new(i as f32 * 2., 0.05, 15.);
            play.game_mut().world.get_mut::<Transform>(one).unwrap().position = aside;
        }
        let who = play.game().world.find(who).unwrap();
        let mut trial = Self { play, who };
        trial.world().get_mut::<Transform>(who).unwrap().position = at;
        trial.play.step(30);
        trial.play.game_mut().told.clear();
        Ok(trial)
    }
    fn world(&mut self) -> &mut World {
        &mut self.play.game_mut().world
    }
    fn legs(&mut self) -> &mut Legs {
        let who = self.who;
        &mut self.world().get_mut::<Runner>(who).unwrap().legs
    }
    /// Let it want this for so many ticks. Tells where it is after each of them, and how fast along the ground.
    fn go(&mut self, want: Want, ticks: u32) -> Vec<(Vec3, f64)> {
        let who = self.who;
        self.world().get_mut::<Runner>(who).unwrap().want = want;
        let look = |play: &Play<Demo>| {
            let velocity = play.game().world.get::<Character>(who).unwrap().velocity;
            (play.game().world.global(who).origin, velocity.x().hypot(velocity.z()))
        };
        (0..ticks).map(|_| look(self.play.step(1))).collect()
    }
    fn has(&self, what: What) -> bool {
        self.play.game().told.iter().any(|event| event.who == self.who && event.what == what)
    }
    fn body(&self) -> &Character {
        self.play.game().world.get(self.who).unwrap()
    }
}
#[cfg(test)]
const RIGHT: Want = Want {
    way: Vec3::new(1., 0., 0.),
    jump: false,
    sprint: false,
    slow: false,
    crouch: false,
    dodge: false,
    stays: false,
    most: None,
};
#[cfg(test)]
const LANE: Vec3 = Vec3::new(-6., 0.05, -4.);

#[test]
fn it_starts_and_stops_at_once_and_turns_tightly() -> Result<()> {
    let mut trial = Trial::new("run", LANE)?;
    let way = trial.go(RIGHT, 40);
    assert!(way[0].1 > 0.5 && way[7].1 > 4.1, "{way:?}");
    let stops = trial.go(Want::default(), 20);
    let (slid, left) = (stops[19].0.x - way[39].0.x, stops[6].1);
    assert!(slid < 0.25 && left < 0.1, "it slides {slid} m, and is {left} fast");
    let slow = trial.go(Want { slow: true, ..RIGHT }, 20)[19].1;
    let half = trial.go(Want { way: Vec3::new(0.6, 0., 0.), ..RIGHT }, 20)[19].1;
    let fast = trial.go(Want { sprint: true, ..RIGHT }, 20)[19].1;
    assert!((slow - 1.7).abs() < 0.05 && (half - 1.7).abs() < 0.05 && (fast - 6.2).abs() < 0.1, "{slow} {half} {fast}");
    let back = trial.go(Want { way: Vec3::LEFT, ..RIGHT }, 14);
    assert!(back[8].1 < 4.3 && back[13].0.x < back[4].0.x, "{back:?}");
    trial.play.check()
}

#[test]
fn a_jump_is_as_high_and_as_long_as_its_numbers() -> Result<()> {
    let mut trial = Trial::new("run", LANE)?;
    let jump = |trial: &mut Trial, held: usize| {
        let start = trial.body().on_ground;
        let ground = trial.play.game().world.global(trial.who).origin.y;
        let mut way = trial.go(Want { jump: true, ..Want::default() }, held as u32);
        way.extend(trial.go(Want::default(), 60 - held as u32));
        let highs: Vec<f32> = way.iter().map(|(at, _)| at.y - ground).collect();
        let top = highs.iter().copied().fold(0., f32::max);
        let when = highs.iter().position(|high| *high == top).unwrap() + 1;
        let lands = highs.iter().skip(when).position(|high| *high < 0.02).unwrap();
        assert!(start && highs[0] > 0.05, "the answer comes in the next tick");
        (top, when, lands)
    };
    let (top, up, down) = jump(&mut trial, 40);
    assert!((top - 1.25).abs() < 0.03 && (21..=23).contains(&up) && (17..=19).contains(&down), "{top} {up} {down}");
    let (top, ..) = jump(&mut trial, 2);
    assert!((0.9..1.1).contains(&top), "a tap jumps {top} m high");
    assert!(trial.has(What::Jump) && trial.has(What::Land));
    // Twice, and higher the second time, but not a third time.
    trial.legs().air_jumps = 1;
    let mut most = 0f32;
    for i in 0..60 {
        let want = Want { jump: i % 15 < 8, ..Want::default() };
        most = most.max(trial.go(want, 1)[0].0.y);
    }
    assert!(trial.has(What::AirJump) && (1.9..2.6).contains(&most), "{most}");
    trial.play.check()
}

#[test]
fn it_forgives_who_jumps_too_early_or_too_late() -> Result<()> {
    // From the roof of the gate.
    let mut trial = Trial::new("run", Vec3::new(0.6, 1.85, 0.))?;
    let edge = trial.go(RIGHT, 60);
    let left = edge.iter().position(|(at, _)| at.y < 1.8).unwrap() as u32;
    for (late, may) in [(3, true), (12, false)] {
        let mut trial = Trial::new("run", Vec3::new(0.6, 1.85, 0.))?;
        trial.go(RIGHT, left + late);
        let before = trial.play.game().world.global(trial.who).origin.y;
        let after = trial.go(Want { jump: true, ..RIGHT }, 12)[11].0.y;
        assert_eq!(after > before + 0.5, may, "{late} ticks after the edge: {before} {after}");
    }
    // Pressed five ticks before it lands.
    let mut trial = Trial::new("run", LANE)?;
    trial.go(Want { jump: true, ..Want::default() }, 35);
    trial.go(Want::default(), 1);
    let again = trial.go(Want { jump: true, ..Want::default() }, 20);
    assert!(!trial.body().on_ground && again[19].0.y > 0.7, "{again:?}");
    trial.play.check()
}

#[test]
fn it_crouches_as_long_as_there_is_no_room() -> Result<()> {
    let mut trial = Trial::new("run", Vec3::new(-3., 0.05, 0.))?;
    let stuck = trial.go(RIGHT, 40)[39].0.x;
    assert!(stuck < -1.3, "it walks upright under the gate, to {stuck}");
    trial.go(Want { crouch: true, ..RIGHT }, 40);
    assert!(trial.has(What::Crouch) && trial.body().tall.is_some());
    // Nobody holds the key any more, and a jump does not break through the roof either.
    let under = trial.go(Want { jump: true, ..RIGHT }, 20);
    assert!(under[19].0.x < 1.2 && trial.body().tall.is_some(), "{under:?}");
    trial.go(RIGHT, 130);
    assert!(trial.body().tall.is_none() && trial.play.game().world.global(trial.who).origin.x > 2.);
    // With a pad one press begins it, and another one ends it.
    let press = Want { crouch: true, stays: true, ..Want::default() };
    for low in [true, false] {
        trial.go(press, 3);
        // Without a key a game sends nothing at all.
        trial.go(Want::default(), 20);
        assert_eq!(trial.body().tall.is_some(), low);
    }
    trial.play.check()
}

#[test]
fn it_dodges_and_slides() -> Result<()> {
    let mut trial = Trial::new("dodge", Vec3::new(-6., 0.05, 4.))?;
    let who = trial.who;
    trial.world().insert(who, crate::kit::health::Health::default());
    let from = trial.play.game().world.global(who).origin.x;
    trial.go(Want { dodge: true, ..RIGHT }, 1);
    let safe = trial.play.game().world.get::<crate::kit::health::Health>(who).unwrap().safe;
    assert!(trial.has(What::Dodge) && (14..=16).contains(&safe));
    assert!(crate::kit::moves::shows(&trial.play.game().world, who, "dodge"));
    let to = trial.go(Want::default(), 40)[39].0.x;
    assert!((2.5..3.).contains(&(to - from)), "{}", to - from);
    // Out of a sprint it slides under the beam.
    let mut trial = Trial::new("slide", Vec3::new(-6., 0.05, 2.))?;
    trial.go(Want { sprint: true, ..RIGHT }, 25);
    trial.go(Want { sprint: true, crouch: true, ..RIGHT }, 40);
    assert!(trial.has(What::Slide));
    let x = trial.play.game().world.global(trial.who).origin.x;
    assert!((-0.8..3.5).contains(&x), "{x}");
    trial.play.check()
}

#[test]
fn blows_and_ground_move_it() -> Result<()> {
    let mut trial = Trial::new("run", LANE)?;
    let who = trial.who;
    trial.world().get_mut::<Character>(who).unwrap().velocity.x = 6.;
    let thrown = trial.go(Want { way: Vec3::LEFT, ..RIGHT }, 12);
    assert!(trial.has(What::Thrown) && thrown[11].0.x > -5.5 && thrown[11].1 > 3., "{thrown:?}");
    trial.go(Want::default(), 60);
    let floor = trial.play.game().world.find("floor").unwrap();
    for (surface, start, speed) in [("ice", 1., 4.2), ("mud", 2.5, 2.52)] {
        trial.world().insert(floor, agentengine_game::Surface(surface.into()));
        trial.go(Want::default(), 90);
        let way = trial.go(Want { way: Vec3::RIGHT, ..RIGHT }, 80);
        assert!(way[5].1 < start + 0.2 && (way[79].1 - speed).abs() < 0.1, "{surface}: {:?} {:?}", way[5], way[79]);
        trial.world().get_mut::<Transform>(who).unwrap().position = LANE;
    }
    trial.play.check()
}
