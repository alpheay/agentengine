//! Somebody goes through a door and past spikes, pulls a lever, rides a lift, opens a chest and breaks crates.
#[cfg(test)]
use crate::kit::doors::Opens;
use crate::kit::doors::{self, Done, Touch};
use crate::kit::health::{self, Blow, Health};
use crate::kit::pickup;
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// What has happened, newest last.
    pub done: Vec<Done>,
    /// Names of the keys that the hero has.
    pub keys: Vec<String>,
    /// What the last touch did.
    pub told: String,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Metres per second.
    Walk(Vec3),
    /// Open or close what is near.
    Use,
    /// Break what is within an arm's length.
    Strike,
}

impl Game for Demo {
    const NAME: &str = "doors";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.bindings.axis("side", ["a/d", "pad left x"]).axis("ahead", ["s/w", "pad left y"]);
        pickup::keys(&mut settings.bindings);
        settings.bindings.action("strike", ["space", "pad right trigger"]);
    }
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self {
            world: start.load("level/doors")?,
            physics: Physics::new(),
            done: Vec::new(),
            keys: Vec::new(),
            told: String::new(),
        })
    }
    fn step(&mut self, step: &mut Step<Command>) {
        let Some(hero) = self.world.find("hero") else { return };
        for command in step.commands {
            match command {
                Command::Walk(way) => {
                    if let Some(own) = self.world.get_mut::<Character>(hero) {
                        own.walk = *way;
                    }
                }
                Command::Use => {
                    pickup::touch(&mut self.world, hero);
                }
                Command::Strike => {
                    let from = self.world.global(hero).origin;
                    let near = |(it, _): &(Entity, &Health)| (self.world.global(*it).origin - from).length() < 2.2;
                    let all: Vec<Entity> = self.world.all::<Health>().filter(near).map(|(it, _)| it).collect();
                    for to in all.into_iter().filter(|it| *it != hero) {
                        let blow = Blow { to: Some(to), by: Some(hero), harm: 20., at: from, ..Blow::default() };
                        health::hurt(&mut self.world, blow);
                    }
                }
            }
        }
        health::step(&mut self.world);
        let done = doors::step(&mut self.world, step, &self.physics);
        let keys: Vec<&str> = self.keys.iter().map(String::as_str).collect();
        for (_, what) in &done.locked {
            self.told = match doors::touch(&mut self.world, step, *what, &keys) {
                Touch::Locked(key) => format!("It wants the key `{key}`"),
                touch => format!("{touch:?}"),
            };
        }
        if done != Done::default() {
            self.done.push(done);
        }
        step.physics(&mut self.world, &mut self.physics);
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        let walk = input.vector("side", "ahead");
        send.push(Command::Walk(Vec3::new(walk.x, 0., -walk.y) * 3.4));
        if input.pressed("use") {
            send.push(Command::Use);
        }
        if input.pressed("strike") {
            send.push(Command::Strike);
        }
    }
}

#[cfg(test)]
fn at(play: &mut Play<Demo>, place: [f32; 3]) -> Result<()> {
    play.set("world/hero/transform/position", json!(place))?;
    play.step(2);
    Ok(())
}
#[cfg(test)]
fn open(play: &Play<Demo>, name: &str) -> f64 {
    play.get(&format!("world/{name}/opens/open")).unwrap()
}

#[test]
fn a_door_opens_away_from_whoever_comes_and_closes_behind_them() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.step(30);
    assert_eq!(open(&play, "level.door.leaf"), 0.);
    for (from, walk) in [([9., 0., -7.5], 0.9), ([18., 0., -7.5], -0.9)] {
        at(&mut play, from)?;
        play.axis("side", walk);
        play.until(120, |game| {
            game.world.find("level.door.leaf").is_some_and(|it| game.world.get::<Opens>(it).unwrap().open == 1.)
        })?;
        // The leaf is on the side to which somebody walks.
        let leaf = play.game().world.find("level.door.leaf").unwrap();
        let tip = play.game().world.global(leaf) * Vec3::new(-1.2, 1., 0.);
        assert!(f64::from(tip.x - 13.5) * walk > 0.7, "{tip:?}");
        play.step(100).axis("side", 0.).step(60);
        assert_eq!(open(&play, "level.door.leaf"), 0.);
        let x = play.get("world/hero/transform/position/x")?;
        assert!((x - 13.5) * walk > 2., "it went through to {x}");
    }
    assert!(play.sounds().contains(&"door-open") && play.sounds().contains(&"door-close"), "{:?}", play.sounds());
    play.check()
}

#[test]
fn nobody_is_caught_behind_an_open_leaf() -> Result<()> {
    let sensor = |firm: bool| -> Result<[bool; 3]> {
        let mut play = Play::<Demo>::new(1)?;
        play.set("world/level.door.leaf/opens/firm", firm)?;
        let now = |play: &Play<Demo>| play.get("world/level.door.leaf/collider/sensor").unwrap() == 1.;
        let shut = now(play.step(10));
        at(&mut play, [13.5, 0., -7.5])?;
        let open = now(play.step(60));
        at(&mut play, [9., 0., -7.5])?;
        Ok([shut, open, now(play.step(120))])
    };
    assert_eq!((sensor(false)?, sensor(true)?), ([false, true, false], [false; 3]));
    Ok(())
}

#[test]
fn a_lever_opens_the_gate_of_its_group_and_shuts_it_again() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    at(&mut play, [19.5, 0., -3.2])?;
    play.send(Command::Use).step(120);
    assert_eq!((open(&play, "level.lever.handle"), open(&play, "level.gate.bars")), (1., 1.));
    // The bars are in the ground.
    assert!(play.get("world/level.gate.bars/transform/position/y")? < -2.);
    play.send(Command::Use).step(120);
    assert_eq!(open(&play, "level.gate.bars"), 0.);
    // Nothing is shut on somebody.
    play.send(Command::Use).step(120);
    at(&mut play, [25.5, 0., -7.5])?;
    play.set("world/level.lever.handle/opens/wish", false)?;
    play.step(120);
    assert_eq!(open(&play, "level.gate.bars"), 1.);
    play.check()
}

#[test]
fn a_lock_wants_its_key_once() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.set("world/level.chest-gold.lid/opens/key", "gold")?;
    at(&mut play, [31.5, 0., -6.])?;
    play.send(Command::Use).step(60);
    assert_eq!((play.game().told.as_str(), open(&play, "level.chest-gold.lid")), ("It wants the key `gold`", 0.));
    play.game_mut().keys.push("gold".into());
    play.send(Command::Use).step(60);
    assert_eq!(open(&play, "level.chest-gold.lid"), 1.);
    let lid = play.game().world.find("level.chest-gold.lid").unwrap();
    assert!(play.game().done.iter().any(|done| done.opened == [lid]));
    play.game_mut().keys.clear();
    play.send(Command::Use).step(60).send(Command::Use).step(60);
    assert_eq!(open(&play, "level.chest-gold.lid"), 1.);
    play.check()
}

#[test]
fn spikes_come_and_go_and_hurt_who_stands_there_once_each_time() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    at(&mut play, [19.5, 0., -7.5])?;
    // Two seconds down and a little more than one up.
    play.step(60 * 9);
    let hits = play.game().done.iter().flat_map(|done| &done.hits).count();
    assert!((2..=3).contains(&hits), "{hits}");
    assert_eq!(play.get("world/hero/health/lost")?, 25. * hits as f64);
    play.check()
}

#[test]
fn a_lift_carries_who_stands_on_it() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    at(&mut play, [30., 0.3, -13.])?;
    play.until(600, |game| game.world.find("hero").is_some_and(|hero| game.world.global(hero).origin.y > 2.35))?;
    play.check()
}

#[test]
fn a_crate_breaks_after_enough_blows_and_leaves_its_loot() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    let name = play.game().world.all::<doors::Breaks>().next().map(|(it, _)| play.game().world.label(it)).unwrap();
    let place: [f32; 3] = [6.2, 0., -4.5];
    play.set(&format!("world/{name}/breaks/loot"), json!(["dungeon/key"]))?;
    at(&mut play, place)?;
    play.send(Command::Strike).step(5);
    assert!(play.game().world.find(&name).is_some());
    play.send(Command::Strike).step(5);
    assert!(play.game().world.find(&name).is_none());
    let left = play.game().done.iter().flat_map(|done| &done.broken).next().unwrap().1.unwrap();
    assert_eq!(play.game().world.name(left), Some("key"));
    assert!(play.sounds().contains(&"crate-break"));
    play.check()
}
