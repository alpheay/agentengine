//! Somebody of bone, somebody with a shield, and things of wood, stone and metal are hit in turn, harder and harder.
use crate::kit::health::{self, Blow, Guard, Health, Hit};
use crate::kit::{hit, moves};
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;

const NAMES: [&str; 5] = ["bones", "knight", "barrel", "stone", "armour"];

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub hits: Vec<Hit>,
    /// Strikes by itself, one after the other.
    pub plays: bool,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Hit one of them by its name.
    Strike { who: String, harm: f32 },
    /// Whether they are hit by themselves.
    Play(bool),
}

impl Game for Demo {
    const NAME: &str = "hit";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.bindings.action("strike", ["space", "mouse left"]).label("strike", "Strike the next one");
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("feel/hit")?, physics: Physics::default(), hits: Vec::new(), plays: true })
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.pressed("strike") {
            send.push(Command::Play(false));
            let who = NAMES[self.hits.len() % NAMES.len()].to_owned();
            send.push(Command::Strike { who, harm: 12. });
        }
    }

    fn step(&mut self, step: &mut Step<Command>) {
        step.physics(&mut self.world, &mut self.physics);
        let mut hits = health::step(&mut self.world);
        for command in step.commands {
            match command {
                Command::Strike { who, harm } => hits.extend(self.strike(who, *harm)),
                Command::Play(plays) => self.plays = *plays,
            }
        }
        let turn = step.tick.0 / 24;
        if self.plays && step.tick.0 % 24 == 12 {
            // Five scratches, five blows, five hard ones, and then all begins again.
            let round = turn / NAMES.len() as u64 % 4;
            let who = NAMES[turn as usize % NAMES.len()];
            if round < 3 {
                hits.extend(self.strike(who, [6., 16., 60.][round as usize]));
            } else {
                self.revive(step, who);
            }
        }
        if let Some(guard) = self.world.find("knight").and_then(|knight| self.world.get_mut::<Guard>(knight)) {
            guard.raise(true);
        }
        if let Some(knight) = self.world.find("knight").filter(|knight| !moves::shows(&self.world, *knight, "blocked"))
        {
            moves::hold(&mut self.world, step, knight, "block", 0.1);
        }
        hit::show(&mut self.world, step, &hits);
        self.hits.extend(hits);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

impl Demo {
    fn strike(&mut self, who: &str, harm: f32) -> Option<Hit> {
        let to = self.world.find(who)?;
        let place = self.world.global(to);
        let front = (place.basis * Vec3::FORWARD).normalized();
        let at = health::middle(&self.world, to) + front * 0.35;
        let push = front * -(2. + f64::from(harm) * 0.05).min(5.);
        Some(health::hurt(&mut self.world, Blow { to: Some(to), harm, at, push, ..Blow::default() }))
    }

    fn revive(&mut self, step: &mut Step<Command>, who: &str) {
        let Some(one) = self.world.find(who) else { return };
        if let Some(health) = self.world.get_mut::<Health>(one) {
            health.revive(1.);
        }
        moves::rise(&mut self.world, step, one, 0.2);
    }
}

#[cfg(test)]
fn still() -> Result<Play<Demo>> {
    let mut play = Play::<Demo>::new(1)?;
    play.send(Command::Play(false)).step(5);
    Ok(play)
}
#[cfg(test)]
fn strike(play: &mut Play<Demo>, who: &str, harm: f32) {
    play.send(Command::Strike { who: who.into(), harm }).step(1);
}

#[test]
fn a_scratch_is_small_and_the_last_blow_is_large() -> Result<()> {
    let mut play = still()?;
    strike(&mut play, "bones", 4.);
    let small = play.get("world/bones/animator/paused")?;
    play.step(60);
    let from = play.get("world/bones/transform/position/z")?;
    assert_eq!(play.value("world/bones/animator/state")?, "ground");
    strike(&mut play, "bones", 500.);
    assert!(play.get("world/bones/animator/paused")? > small + 4.);
    play.step(300);
    assert_eq!(play.value("world/bones/animator/state")?, "die_back", "it was struck from the front, and stays there");
    let flown = (play.get("world/bones/transform/position/z")? - from).abs();
    assert!((0.2..1.5).contains(&flown), "it flew {flown} metres");
    play.check()
}

#[test]
fn a_shield_takes_the_pain_and_leaves_the_clang() -> Result<()> {
    let mut play = still()?;
    play.step(30);
    strike(&mut play, "knight", 10.);
    let world = &play.game().world;
    let knight = world.find("knight").unwrap();
    assert!(!world.has::<agentengine_game::Flash>(knight));
    assert!(world.all::<Emitter>().any(|(_, effect)| effect.effect == "hit-metal"));
    play.check()
}

#[test]
fn shakes_and_flashes_can_be_off() -> Result<()> {
    let mut play = still()?;
    play.set("world/camera/hit_feel", json!({"shakes": false, "flashes": false}))?;
    let before = play.value("world/camera/transform")?;
    strike(&mut play, "stone", 500.);
    let world = &play.game().world;
    assert!(!world.has::<agentengine_game::Flash>(world.find("stone").unwrap()));
    play.step(3);
    assert_eq!(play.value("world/camera/transform")?, before);
    play.check()
}

/// Three blows a second must not hold a player in front of a trap whose own body he does not see.
#[test]
fn a_hard_blow_does_not_stop_whose_eyes_we_see_with() -> Result<()> {
    for eyes in [false, true] {
        let mut play = still()?;
        let world = &mut play.game_mut().world;
        let (bones, camera) = (world.find("bones").unwrap(), world.find("camera").unwrap());
        if eyes {
            world.insert(camera, Rig { kind: RigKind::Eyes, target: Some(bones), ..Rig::default() });
        }
        strike(&mut play, "bones", 60.);
        let world = &play.game().world;
        assert_eq!((moves::shows(world, bones, "hurt_hard"), moves::shows(world, bones, "hurt")), (!eyes, eyes));
    }
    Ok(())
}
