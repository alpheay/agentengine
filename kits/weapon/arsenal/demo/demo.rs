//! Six shooters with six weapons, and six skeletons that stand up again.
use crate::kit::health::{self, Health};
use crate::kit::shoot::{self, Gun, Mode};
use crate::kit::{hit, moves, numbers};
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
}

impl Game for Demo {
    const NAME: &str = "arsenal";
    type Command = ();

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("weapon/arsenal")?, physics: Physics::default() })
    }
    fn controls(&self, _: &Controls, _: &mut Vec<()>) {}

    fn step(&mut self, step: &mut Step<()>) {
        // Each begins a little later than the one beside it, and rests between its shots.
        let tick = step.tick.0;
        let mut later = 0;
        self.world.each::<&mut Gun>(|_, gun| {
            later += 23;
            gun.wish = tick > 40
                && match gun.mode {
                    Mode::Automatic => (tick + later) % 150 < 70,
                    Mode::Drawn(ticks) => (tick + later) % 110 < u64::from(ticks) + 12,
                    _ => (tick + later) % 90 < 2,
                };
        });
        step.physics(&mut self.world, &mut self.physics);
        let mut hits = shoot::step(&mut self.world, step, &self.physics);
        hits.extend(health::step(&mut self.world));
        hit::show(&mut self.world, step, &hits);
        numbers::show(&mut self.world, step.tick, &hits);
        for hit in hits.iter().filter(|hit| hit.is_hurt() && !hit.is_death()) {
            if let Some(to) = hit.blow.to {
                moves::play(&mut self.world, step, to, &["hurt"], 0.08);
            }
        }
        for one in self.world.having::<&Health>() {
            let fallen = self.world.get::<Health>(one).is_some_and(|own| own.is_down() && own.calm > 150);
            if fallen && let Some(own) = self.world.get_mut::<Health>(one) {
                own.revive(1.);
                moves::rise(&mut self.world, step, one, 0.2);
            }
        }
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

#[test]
fn everybody_shoots_and_somebody_falls_and_stands_up() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    let mut fell = 0;
    let mut kinds = std::collections::BTreeSet::new();
    for _ in 0..60 {
        play.step(10);
        let world = &play.game().world;
        fell = fell.max(world.all::<Health>().filter(|(_, own)| own.is_down()).count());
        kinds.extend(world.all::<Gun>().filter(|(_, gun)| gun.now.struck < 12).map(|(gun, _)| gun));
    }
    assert!(fell > 0);
    assert_eq!(kinds.len(), 6, "each hits something");
    play.check()
}

/// Harm in a second for somebody who hits every time, without and with the time to reload. No weapon is useless, and none
/// is the best for everything: what does the most needs time, or has to be near.
#[test]
fn the_weapons_are_worth_the_same() -> Result<()> {
    let names = [
        "pistol",
        "hand-cannon",
        "smg",
        "rifle",
        "shotgun",
        "sniper",
        "minigun",
        "launcher",
        "bow",
        "longbow",
        "crossbow",
        "heavy-crossbow",
        "crystal-staff",
        "skull-staff",
    ];
    for name in names {
        let text = std::fs::read_to_string(format!("{}/assets/prefabs/arms/{name}.toml", env!("CARGO_MANIFEST_DIR")));
        let text = text.expect("a prefab");
        let number = |key: &str| -> Option<f32> {
            text.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix(" = ")?.split(' ').next()?.parse().ok())
        };
        let usual = Gun::default();
        let harm = number("harm").unwrap_or(usual.harm) * number("pellets").unwrap_or(1.);
        let every = number("every").unwrap_or(usual.every as f32) + number("mode.Drawn").unwrap_or(0.);
        let magazine = number("magazine").unwrap_or(usual.magazine as f32);
        let loads = if magazine > 0. { number("loads").unwrap_or(usual.loads as f32) } else { 0. };
        let shots = magazine.max(1.);
        // Whoever loads after each shot has no other wait.
        let quick = if magazine == 1. { harm * 60. / (every + loads) } else { harm * 60. / every };
        let long = harm * shots * 60. / (every * shots + loads);
        println!("{name}: {harm} a shot, {quick:.0} a second, {long:.0} with loading");
        assert!((25. ..=125.).contains(&quick) && (25. ..=100.).contains(&long), "{name}: {quick} {long}");
    }
    Ok(())
}
