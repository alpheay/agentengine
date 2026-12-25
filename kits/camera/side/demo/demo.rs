//! A run along blocks and over gaps, with the camera at the side.
use crate::kit::legs;
use crate::kit::third_person::{self, Wish};
use agentengine_game::physics::Filter;
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// 1 runs to the right by itself, -1 to the left, and 0 is after a player has moved.
    pub way: f32,
    /// For so many ticks it holds the button for a jump.
    pub jump: u32,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
}

impl Game for Demo {
    const NAME: &str = "camera_side";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        third_person::keys(&mut settings.bindings);
    }
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("camera/side")?, physics: Physics::new(), way: 1., jump: 0 })
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(Wish::read(&self.world, input).map(Command::Move));
    }

    fn step(&mut self, step: &mut Step<Command>) {
        if let Some(hero) = self.world.find("hero").filter(|_| self.way != 0.) {
            let at = legs::feet(&self.world, hero);
            if at.x > 28. || at.x < -13.5 {
                self.way = if at.x > 0. { -1. } else { 1. };
            }
            let way = Vec3::RIGHT * f64::from(self.way);
            // It jumps where the ground ends or gets higher.
            let still = Filter::all().still();
            let wall = self.physics.ray(at + Vec3::UP * 0.4, way, 0.9, &still).is_some();
            let ground = self.physics.ray(at + way * 0.3 + Vec3::UP * 0.5, Vec3::DOWN, 1.4, &still).is_some();
            // Before the first tick the physics knows nothing yet.
            self.jump = if (wall || !ground) && step.tick.0 > 5 { 20 } else { self.jump.saturating_sub(1) };
            Wish { way, jump: self.jump > 0, ..Wish::default() }.give(&mut self.world);
        }
        for command in step.commands {
            let &Command::Move(mut wish) = command;
            // Along the line only.
            wish.way.z = 0.;
            self.way = 0.;
            wish.give(&mut self.world);
        }
        let told = third_person::step(&mut self.world, step);
        step.physics(&mut self.world, &mut self.physics);
        third_person::show(&mut self.world, step, &told);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

/// Up and down with the ground, but not with every jump, and evenly.
#[test]
fn the_camera_is_calm_while_somebody_jumps() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.axis("right", 0.01).step(1).axis("right", 0.).step(120);
    let high = "world/camera/transform/position/y";
    let before = play.get(high)?;
    play.hold("jump").step(24).release("jump");
    assert!((play.get(high)? - before).abs() < 0.02);
    let mut play = Play::<Demo>::new(1)?;
    let motion = play.motion(|play| {
        play.step(900);
    })?;
    assert!(!motion.find(agentengine_game::motion::About::Camera).is_some_and(|one| one.bad), "{motion}");
    assert!(play.game().way < 0., "it got to the other end");
    Ok(())
}
