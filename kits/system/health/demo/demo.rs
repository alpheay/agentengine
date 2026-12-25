//! Six who take a blow in six ways: with armour, burning, poisoned, behind a shield, healed, and back from the dead.
use crate::kit::health::{self, Ailment, Blow, Guard, Health, Hit};
#[cfg(test)]
use crate::kit::health::{Fallen, Outcome};
use crate::kit::{hit, moves, numbers};
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;

/// Their names in the scene, what stands below them, and the kind of harm.
const ALL: [(&str, &str, &str); 6] = [
    ("armour", "Armour keeps 8 off", ""),
    ("fire", "Burns, and hates it", "fire"),
    ("poison", "Poisoned", "poison"),
    ("guard", "Shield up", ""),
    ("healing", "Healed", ""),
    ("death", "Dies and is revived", ""),
];

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub hits: Vec<Hit>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Hurt(Blow),
    /// The one with this number, from 0.
    Strike(usize),
}

impl Game for Demo {
    const NAME: &str = "health";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "Six ways to take a blow".into();
        for (at, (name, label, _)) in ALL.iter().enumerate() {
            settings.bindings.action(name, [(at + 1).to_string().as_str()]).label(name, label);
        }
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("system/health")?, physics: Physics::default(), hits: Vec::new() })
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(ALL.iter().position(|(name, ..)| input.pressed(name)).map(Command::Strike));
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let mut hits = Vec::new();
        for command in step.commands {
            match command {
                Command::Hurt(blow) => hits.push(health::hurt(&mut self.world, blow.clone())),
                Command::Strike(number) => hits.extend(self.strike(*number)),
            }
        }
        // Without a hand on the keys they take turns.
        let beat = step.tick.0 % 40;
        if beat == 20 {
            hits.extend(self.strike((step.tick.0 / 40) as usize % ALL.len()));
        }
        if beat == 0 {
            self.help(step);
        }
        for guard in self.world.having::<&Guard>() {
            let up = self.world.get_mut::<Guard>(guard).is_some_and(|own| {
                own.raise(true);
                own.up
            });
            if up {
                moves::hold(&mut self.world, step, guard, "block", 0.15);
            } else {
                moves::stop(&mut self.world, guard, "block", 0.15);
            }
        }
        step.physics(&mut self.world, &mut self.physics);
        hits.extend(health::step(&mut self.world));
        hit::show(&mut self.world, step, &hits);
        numbers::show(&mut self.world, step.tick, &hits);
        self.hits.extend(hits);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn draw(&self, frame: &mut Frame) {
        numbers::draw(&self.world, frame);
        for (at, (name, label, _)) in ALL.iter().enumerate() {
            let foot = self.world.find(name).map(|one| self.world.global(one).origin);
            let Some(at_foot) = foot.and_then(|foot| frame.at(foot + Vec3::new(0., -0.28, 0.4))) else { continue };
            let size = Vec2::new(204., 34.);
            frame.rounded(Rect2::new(at_foot - Vec2::new(size.x * 0.5, 4.), size), 8., Color::hex(0x14100cc0));
            frame.text(&format!("{}", at + 1), at_foot + Vec2::new(-92., 5.), 17., Color::hex(0xffc05aff));
            frame.text_centered(label, at_foot + Vec2::new(10., 5.), 17., Color::hex(0xf6ecdcff));
        }
    }
}

impl Demo {
    fn strike(&mut self, number: usize) -> Option<Hit> {
        let (name, _, kind) = ALL.get(number)?;
        let to = self.world.find(name)?;
        let front = self.world.global(to).basis * Vec3::FORWARD;
        let at = health::middle(&self.world, to) + front * 0.3;
        // The last one is hit so hard that two blows are enough.
        let harm = if *name == "death" { 32. } else { 14. };
        let blow = Blow { to: Some(to), harm, kind: (*kind).into(), at, push: front * -1.2, ..Blow::default() };
        let hit = health::hurt(&mut self.world, blow);
        let ailment = Ailment { kind: (*kind).into(), harm: 6., seconds: 3., by: None };
        health::ail(&mut self.world, &hit, (!kind.is_empty()).then_some(&ailment));
        Some(hit)
    }

    fn help(&mut self, step: &mut Step<Command>) {
        for (name, ..) in ALL {
            let Some(one) = self.world.find(name) else { continue };
            let Some(own) = self.world.get_mut::<Health>(one) else { continue };
            if own.is_down() && own.calm > 100 {
                own.revive(1.);
                moves::rise(&mut self.world, step, one, 0.2);
            } else if name == "healing" && (60..101).contains(&own.calm) && own.heal(14.) > 0. {
                let place = self.world.global(one).origin;
                step.effect_for(&mut self.world, "healing", place, 1.2);
                step.sound("heal", place).volume = 0.5;
            }
        }
    }
}

#[cfg(test)]
fn plain() -> Result<Play<Demo>> {
    Play::<Demo>::scene(1, "system/health-plain")
}
#[cfg(test)]
fn taken(play: &Play<Demo>) -> Vec<f32> {
    play.game().hits.iter().map(|hit| hit.taken).collect()
}

#[test]
fn a_blow_hurts_enemies_only_and_the_last_one_ends_it() -> Result<()> {
    let mut play = plain()?;
    let world = &play.game().world;
    let [us, friend, them] = ["us", "friend", "them"].map(|name| world.find(name));
    let blow = |to, harm| Blow { to, by: us, harm, ..Blow::default() };
    for (to, harm) in [(friend, 10.), (us, 10.), (them, 30.), (them, 200.), (them, 5.)] {
        play.send(Command::Hurt(blow(to, harm))).step(1);
    }
    assert_eq!(taken(&play), [0., 0., 30., 30., 0.]);
    assert!(play.game().hits[3].is_death());
    play.check()
}

#[test]
fn some_harm_gets_through_more_and_a_moment_after_it_is_safe() -> Result<()> {
    let mut play = plain()?;
    let to = play.game().world.find("us");
    let blow = |kind: &str| Command::Hurt(Blow { to, harm: 10., kind: kind.into(), ..Blow::default() });
    play.send(blow("fire")).step(1).send(blow("fire")).step(41).send(blow("ice")).step(1);
    assert_eq!(taken(&play), [20., 0., 0.]);
    // It has rest, and heals.
    play.step(60 * 6);
    assert_eq!(play.get("world/us/health/lost")?, 0.);
    play.check()
}

#[test]
fn armour_keeps_points_off_and_an_ailment_goes_through_it() -> Result<()> {
    let mut world = plain()?.game().world.clone();
    let them = world.find("them").expect("it is in the scene");
    let blow = |harm| Blow { to: Some(them), harm, ..Blow::default() };
    world.get_mut::<Health>(them).expect("it has health").armour = 8.;
    let first = health::hurt(&mut world, blow(14.));
    assert_eq!((first.taken, health::hurt(&mut world, blow(5.)).taken), (6., 1.));
    // Poison: 6 points in a second for 2 seconds, twice in each, and the weaker one after it does not add up.
    for (harm, seconds) in [(6., 2.), (3., 1.)] {
        health::ail(&mut world, &first, Some(&Ailment { kind: "poison".into(), harm, seconds, by: None }));
    }
    let slow: Vec<Hit> = (0..180).flat_map(|_| health::step(&mut world)).collect();
    assert_eq!(slow.iter().map(|hit| hit.taken).collect::<Vec<_>>(), [3.; 4]);
    assert!(slow.iter().all(|hit| hit.slow && hit.blow.kind == "poison"));
    assert!(world.get::<Health>(them).is_some_and(|own| own.ailments.is_empty()));
    Ok(())
}

#[test]
fn a_shield_stops_blows_until_it_breaks_and_comes_back() -> Result<()> {
    let mut world = plain()?.game().world.clone();
    let us = world.find("us").expect("it is in the scene");
    let mut guard = Guard { most: 30., parry: 5, cover: 80., ..Guard::default() };
    guard.raise(true);
    world.insert(us, guard);
    // Its front is -Z, so what pushes to +Z comes from there.
    let strike = |world: &mut World, z: f32| {
        world.get_mut::<Health>(us).expect("it has health").safe = 0;
        let blow = Blow { to: Some(us), harm: 20., push: Vec3::new(0., 0., z), ..Blow::default() };
        health::hurt(world, blow).outcome
    };
    let hold = |world: &mut World, ticks: u32| {
        for _ in 0..ticks {
            world.get_mut::<Guard>(us).expect("it has one").raise(true);
            health::step(world);
        }
    };
    assert_eq!(strike(&mut world, 1.), Outcome::Parried);
    hold(&mut world, 10);
    assert_eq!((strike(&mut world, -1.), strike(&mut world, 1.)), (Outcome::Hurt, Outcome::Blocked));
    assert_eq!((strike(&mut world, 1.), strike(&mut world, 1.)), (Outcome::Broken, Outcome::Hurt));
    hold(&mut world, 60 * 3);
    assert_eq!(strike(&mut world, 1.), Outcome::Blocked);
    Ok(())
}

#[test]
fn who_is_down_is_in_nobodys_way_until_it_is_revived() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    let to = play.game().world.find("death");
    play.send(Command::Hurt(Blow { to, harm: 99., ..Blow::default() })).step(3);
    assert_eq!(play.value("world/death/collider/sensor")?, true);
    let one = to.expect("it is in the scene");
    assert!(play.game().world.get::<Health>(one).is_some_and(|own| own.share() == 0.));
    let floor = play.get("world/death/transform/position/y")?;
    play.step(60);
    assert!((play.get("world/death/transform/position/y")? - floor).abs() < 0.02, "it lies on the floor");
    // Somebody stands on it, and it is not shoved away.
    let lies = play.game().world.global(one).origin;
    let beside = lies + Vec3::new(0.2, 0., 0.1);
    play.set("world/guard/transform/position", json!([beside.x, beside.y, beside.z]))?;
    play.step(20);
    let now = play.game().world.global(one).origin;
    assert_eq!((now.x, now.z), (lies.x, lies.z));
    play.step(120);
    assert_eq!(play.value("world/death/collider/sensor")?, false);
    assert!(!play.game().world.has::<Fallen>(one));
    play.check()
}
