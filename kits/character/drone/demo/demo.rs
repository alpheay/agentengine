//! Three drones fly around a yard, shoot at the crates in the middle, and one of them is shot down.
use agentengine_game::prelude::*;
use agentengine_game::{Toward, Turns, math::real};

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
}

/// So many ticks from one shot to the next.
const PAUSE: u64 = 200;

impl Game for Demo {
    const NAME: &str = "drones";
    type Command = ();

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("character/drone-yard")?, physics: Physics::new() })
    }

    fn step(&mut self, step: &mut Step<()>) {
        let drones = self.world.having::<(&Character, &Animator)>();
        for (i, drone) in (0..).zip(drones) {
            if self.world.get::<Animator>(drone).unwrap().state == "die" {
                continue;
            }
            // Each has its own place on the way around, and a height that changes.
            let turn = step.tick.0 as f64 * 0.012 + i as f64 * 2.1;
            let goal = Vec3::new(
                4.5 * real::cos(turn) as f32,
                1.2 + 0.6 * real::sin(2. * turn) as f32,
                4. * real::sin(turn) as f32,
            );
            let way = goal - self.world.global(drone).origin;
            self.world.get_mut::<Character>(drone).unwrap().walk = (way * 2.).limit_length(5.);
            match (step.tick.0 + i * 70) % PAUSE {
                // It looks at the crates, and one sees that something comes.
                0 => {
                    self.world.get_mut::<Turns>(drone).unwrap().at = Toward::Point(Vec3::ZERO);
                    self.world.get_mut::<Animator>(drone).unwrap().play("charge", 0.1);
                }
                50 => self.shoot(step, drone),
                90 => self.world.get_mut::<Turns>(drone).unwrap().at = Toward::Walk,
                _ => {}
            }
        }
        if step.tick.0 == 600 {
            self.shoot_down(step, "drone");
        }
        step.physics(&mut self.world, &mut self.physics);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

impl Demo {
    /// The parts of the prefab are children: `drone.muzzle`, `drone.light` and `drone.jet`.
    fn part(&self, drone: Entity, name: &str) -> Option<Entity> {
        self.world
            .children(drone)
            .iter()
            .copied()
            .find(|part| self.world.name(*part).is_some_and(|own| own.ends_with(name)))
    }

    fn shoot(&mut self, step: &mut Step<()>, drone: Entity) {
        self.world.get_mut::<Animator>(drone).unwrap().play("shoot", 0.);
        let Some(muzzle) = self.part(drone, "muzzle") else { return };
        self.world.insert(muzzle, Emitter::new("muzzle_flash", step.tick.0));
        step.sound("shoot", self.world.global(muzzle).origin).volume = 0.5;
    }

    /// It falls and breaks, and its lights go out.
    fn shoot_down(&mut self, step: &mut Step<()>, name: &str) {
        let Some(drone) = self.world.find(name) else { return };
        self.world.get_mut::<Character>(drone).unwrap().gravity_scale = 1.;
        self.world.get_mut::<Character>(drone).unwrap().walk = Vec3::ZERO;
        self.world.get_mut::<Animator>(drone).unwrap().play("die", 0.05);
        let at = self.world.global(drone).origin + Vec3::UP * 0.6;
        step.effect(&mut self.world, "sparks", at);
        step.sound("explosion", at).volume = 0.4;
        for part in ["light", "jet"] {
            if let Some(part) = self.part(drone, part) {
                self.world.despawn(part);
            }
        }
        self.world.remove::<SoundSource>(drone);
    }
}

#[test]
fn they_fly_shoot_and_one_breaks() -> Result<()> {
    let mut play = Play::<Demo>::new(3)?;
    let place = |play: &Play<Demo>, name: &str| play.game().world.global(play.game().world.find(name).unwrap()).origin;
    let begin = place(&play, "drone-blue");
    play.step(300);
    assert!((place(&play, "drone-blue") - begin).length() > 1.);
    play.step(300);
    let shots = play.sounds().iter().filter(|sound| **sound == "shoot").count();
    assert!(place(&play, "drone").y > 0.5 && shots >= 6, "{shots} shots");
    play.step(150);
    assert!(place(&play, "drone").y.abs() < 0.05, "{:?}", place(&play, "drone"));
    assert_eq!(play.value("world/drone/animator/state")?, json!("die"));
    play.check()
}
