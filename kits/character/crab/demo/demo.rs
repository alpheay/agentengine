//! A platform game that plays itself: somebody runs along the shore and jumps on the crabs, and a bee does not like it.
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
}

/// They turn round so far from the middle.
const EDGE: f32 = 7.;
const CRABS: [&str; 3] = ["crab", "crab-blue", "crab-gold"];

impl Game for Demo {
    const NAME: &str = "shore";
    type Command = ();

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("character/crab-shore")?, physics: Physics::new() })
    }

    fn step(&mut self, step: &mut Step<()>) {
        for one in self.world.having::<&Character>() {
            let x = self.world.global(one).origin.x;
            let own = self.world.get::<Character>(one).unwrap().walk;
            // Whoever comes to the edge turns round, and two crabs that meet do so too.
            let meets = CRABS.iter().filter_map(|crab| self.world.find(crab)).any(|other| {
                let far = self.world.global(other).origin.x - x;
                other != one && far.abs() < 1.5 && far * own.x > 0. && self.world.name(one) != Some("hero")
            });
            if meets || (x * own.x > 0. && x.abs() > EDGE) {
                self.world.get_mut::<Character>(one).unwrap().walk = -own;
            }
        }
        if let Some(hero) = self.world.find("hero") {
            for crab in CRABS {
                if let Some(crab) = self.world.find(crab) {
                    self.meet(step, hero, crab);
                }
            }
            self.sting(step, hero);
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
    /// It snaps at whoever comes from the side, and is flat when somebody jumps on it.
    fn meet(&mut self, step: &mut Step<()>, hero: Entity, crab: Entity) {
        let way = self.world.global(hero).origin - self.world.global(crab).origin;
        let Some(own) = self.world.get::<Character>(crab).cloned() else {
            // It has been flat for long enough.
            if self.world.get::<Animator>(crab).unwrap().current().is_none_or(|clip| clip.time > 1.2) {
                let at = self.world.global(crab).origin;
                step.effect(&mut self.world, "dust", at);
                self.world.despawn(crab);
            }
            return;
        };
        let runner = self.world.get_mut::<Character>(hero).unwrap();
        if runner.velocity.y < -1. && way.y > 0.4 && way.x.abs() < 0.7 {
            runner.velocity = Vec3::new(runner.velocity.x, 4.5, 0.);
            self.world.get_mut::<Animator>(crab).unwrap().play("squash", 0.);
            // Nobody stands on it now.
            self.world.remove::<Character>(crab);
            self.world.remove::<Collider>(crab);
            step.sound("land", self.world.global(crab).origin);
        } else if runner.on_ground {
            // So far a jump of a second goes, compared to the crab.
            let far = -way.x - (runner.walk.x - own.walk.x);
            if far.abs() < 0.12 && way.x * runner.walk.x < 0. {
                runner.jump = 5.8;
            } else if way.x.abs() < 1.3 && step.tick.0.is_multiple_of(50) {
                self.world.get_mut::<Animator>(crab).unwrap().play("strike", 0.1);
            }
        }
    }

    /// The bee stays beside the hero, and stings every few seconds.
    fn sting(&mut self, step: &mut Step<()>, hero: Entity) {
        let Some(bee) = self.world.find("bee") else { return };
        let to = self.world.global(hero).origin;
        let at = self.world.global(bee).origin;
        let side = (at.x - to.x).signum();
        let near = step.tick.0 % 300 > 200;
        let goal = to + if near { Vec3::new(0.9 * side, 0.7, 0.) } else { Vec3::new(2.2 * side, 1.9, 0.) };
        self.world.get_mut::<Character>(bee).unwrap().walk = ((goal - at) * 3.).limit_length(4.5);
        let animator = self.world.get_mut::<Animator>(bee).unwrap();
        if step.tick.0 % 300 == 270 {
            animator.play("thrust", 0.1);
        }
        if animator.is_in("hit") && (goal - at).length() < 0.6 {
            let runner = self.world.get_mut::<Character>(hero).unwrap();
            if runner.on_ground {
                runner.velocity = Vec3::new(-4. * side, 2.5, 0.);
                step.sound("hurt", to);
            }
        }
    }
}

#[test]
fn crabs_walk_to_the_side_and_one_is_flat() -> Result<()> {
    let mut play = Play::<Demo>::new(3)?;
    let crab = |play: &Play<Demo>| play.game().world.find("crab").map(|crab| play.game().world.global(crab));
    let begin = crab(&play).unwrap();
    play.step(60);
    let now = crab(&play).unwrap();
    assert!(begin.origin.x - now.origin.x > 0.8, "{now:?}");
    let look = now.basis.z().normalized();
    assert!(look.z < -0.95, "it looks to the camera and not where it walks: {look:?}");
    play.step(1500);
    let left = CRABS.iter().filter(|name| play.game().world.find(name).is_some()).count();
    assert!(left < 3, "nobody jumped on a crab");
    play.check()
}
