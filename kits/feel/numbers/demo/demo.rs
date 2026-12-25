//! Blows of all kinds, quick ones and hard ones, with their numbers and bars.
use crate::kit::health::{self, Ailment, Blow, Health, Hit};
use crate::kit::numbers;
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;

const KINDS: [&str; 5] = ["", "fire", "ice", "poison", "magic"];

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub plays: bool,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Hurt {
        who: String,
        harm: f32,
        kind: String,
    },
    Heal(f32),
    /// Whether they are hit by themselves.
    Play(bool),
}

impl Game for Demo {
    const NAME: &str = "numbers";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("feel/numbers")?, physics: Physics::default(), plays: true })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let mut hits = health::step(&mut self.world);
        for command in step.commands {
            match command {
                Command::Hurt { who, harm, kind } => hits.extend(self.hurt(who, *harm, kind)),
                Command::Heal(points) => self.heal(step.tick, *points),
                Command::Play(plays) => self.plays = *plays,
            }
        }
        if self.plays {
            let tick = step.tick.0;
            let kind = KINDS[(tick / 30) as usize % KINDS.len()];
            let who = ["one", "two", "three"][(tick / 30) as usize % 3];
            match tick % 90 {
                10 | 15 | 20 => hits.extend(self.hurt("one", 3., "")),
                40 => hits.extend(self.hurt("two", 14., kind)),
                70 => hits.extend(self.hurt("three", 38., kind)),
                85 => self.heal(step.tick, 12.),
                _ => {}
            }
            if let Some(health) = self.world.find(who).and_then(|one| self.world.get_mut::<Health>(one))
                && health.is_down()
            {
                health.revive(1.);
            }
        }
        step.physics(&mut self.world, &mut self.physics);
        numbers::show(&mut self.world, step.tick, &hits);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn draw(&self, frame: &mut Frame) {
        numbers::draw(&self.world, frame);
    }
}

impl Demo {
    fn hurt(&mut self, who: &str, harm: f32, kind: &str) -> Option<Hit> {
        let to = self.world.find(who)?;
        let ailment = (kind == "poison").then(|| Ailment { kind: kind.into(), harm: 6., seconds: 2., by: None });
        let blow = Blow { to: Some(to), harm, kind: kind.into(), ..Blow::default() };
        let hit = health::hurt(&mut self.world, blow);
        health::ail(&mut self.world, &hit, ailment.as_ref());
        Some(hit)
    }

    fn heal(&mut self, tick: Tick, points: f32) {
        let Some(who) = self.world.find("three") else { return };
        if let Some(given) = self.world.get_mut::<Health>(who).map(|health| health.heal(points)) {
            numbers::heal(&mut self.world, tick, who, given);
        }
    }
}

#[cfg(test)]
fn values(play: &Play<Demo>) -> Vec<(f32, String)> {
    play.game().world.all::<numbers::Number>().map(|(_, own)| (own.value, own.kind.clone())).collect()
}

#[test]
fn quick_blows_of_one_kind_add_up_and_others_stand_beside_them() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.send(Command::Play(false)).step(1);
    let hurt = |harm, kind: &str| Command::Hurt { who: "one".into(), harm, kind: kind.into() };
    play.send(hurt(3., "")).step(5).send(hurt(4., "")).step(5).send(hurt(5., "ice")).step(5);
    assert_eq!(values(&play), [(7., String::new()), (5., "ice".into())]);
    play.step(30).send(hurt(2., "")).step(1);
    assert_eq!(values(&play).len(), 3, "the first is over by now, so this is a new one");
    play.step(80);
    assert_eq!(values(&play), []);
    play.check()
}

#[test]
fn the_last_blow_shows_its_whole_force() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.send(Command::Play(false)).step(1);
    for (harm, shown) in [(95., 95.), (30., 30.)] {
        play.send(Command::Hurt { who: "one".into(), harm, kind: String::new() }).step(1);
        assert_eq!(values(&play), [(shown, String::new())]);
        play.step(110);
    }
    play.check()
}

#[test]
fn a_bar_comes_with_the_first_blow_and_its_late_part_follows() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.send(Command::Play(false)).step(1);
    assert!(play.get("world/one/bar/late").is_err());
    play.send(Command::Hurt { who: "one".into(), harm: 50., kind: String::new() }).step(10);
    assert_eq!(play.get("world/one/bar/late")?, 1.);
    play.step(120);
    assert_eq!(play.get("world/one/bar/late")?, 0.5);
    play.check()
}
