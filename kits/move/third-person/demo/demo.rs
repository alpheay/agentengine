//! A course with stairs, gaps, a low passage, a lift, a ramp, a slide and slippery ground.
use crate::demos::move_legs::{Guide, move_lift};
use crate::kit::health;
use crate::kit::legs::{self, Want};
use crate::kit::third_person::{self, Wish};
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// Goes through the course by itself, until a player moves.
    pub guide: Option<Guide>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
}

impl Game for Demo {
    const NAME: &str = "third_person";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        third_person::keys(&mut settings.bindings);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("move/third-person")?, physics: Physics::default(), guide: Some(Guide::default()) })
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(Wish::read(&self.world, input).map(Command::Move));
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Look(look) => look.turn(&mut self.world),
                Command::Move(wish) => {
                    self.guide = None;
                    wish.give(&mut self.world);
                }
            }
        }
        self.guide();
        move_lift(&mut self.world, step.tick);
        let told = third_person::step(&mut self.world, step);
        step.physics(&mut self.world, &mut self.physics);
        third_person::show(&mut self.world, step, &told);
        third_person::hurt_by_falls(&mut self.world, &told, 15., 8.);
        health::step(&mut self.world);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

impl Demo {
    fn guide(&mut self) {
        let Some((hero, guide)) = self.world.find("hero").zip(self.guide.as_mut()) else { return };
        let Want { way, jump, sprint, crouch, dodge, .. } = guide.want(&self.world, legs::feet(&self.world, hero));
        Wish { way, jump, sprint, crouch, dodge, ..Wish::default() }.give(&mut self.world);
        guide.look(&mut self.world, 0.3);
    }
}

#[cfg(test)]
fn yaw(play: &Play<Demo>, name: &str) -> f64 {
    let world = &play.game().world;
    let front = world.global(world.find(name).unwrap()).basis * Vec3::FORWARD;
    f64::atan2(-front.x(), -front.z()).to_degrees()
}
#[cfg(test)]
fn rig(play: &Play<Demo>) -> &Rig {
    play.game().world.first::<Rig>().unwrap().1
}

/// Stairs, gaps, the low passage, the lift, the ramp, the chute, mud and ice: once around, without a hurt.
#[test]
fn it_gets_through_the_course() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.until(1700, |game| game.guide.is_some_and(|guide| guide.stage == 23))?;
    let hero = play.game().world.find("hero").unwrap();
    assert_eq!(play.game().world.get::<health::Health>(hero).unwrap().lost, 0.);
    play.check()
}

#[test]
fn it_turns_to_where_it_goes_and_while_it_aims_to_the_camera() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.axis("right", 1.).step(30);
    // Seen from the camera.
    let turned = |play: &Play<Demo>| yaw(play, "hero") - f64::from(rig(play).yaw.unwrap());
    assert!((turned(&play) + 90.).abs() < 2., "{}", turned(&play));
    assert!((rig(&play).zoom - 1.).abs() < 1e-6);
    // Steps to the side, slowly and larger in the picture.
    play.hold("aim").step(40);
    let world = &play.game().world;
    let hero = world.find("hero").unwrap();
    let speed = world.get::<Character>(hero).unwrap().velocity.length();
    let steps = play.get("world/hero/animator/parameters/side")?;
    assert!(turned(&play).abs() < 2. && (speed - 2.6).abs() < 0.1 && steps > 2., "{speed} {steps}");
    assert!(rig(&play).zoom > 1.3);
    // Around a foe, without the button.
    play.release("aim");
    let foe = play.game().world.find("barrel-1").unwrap();
    play.game_mut().world.get_mut::<third_person::ThirdPerson>(hero).unwrap().foe = Some(foe);
    play.step(60);
    let world = &play.game().world;
    let to = world.global(foe).origin - world.global(hero).origin;
    let there = f64::atan2(-to.x(), -to.z()).to_degrees();
    assert!((yaw(&play, "hero") - there).abs() < 6., "{} {there}", yaw(&play, "hero"));
    Ok(())
}

#[test]
fn the_camera_bows_with_whoever_crouches() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    let usual = rig(&play).height;
    play.hold("crouch").step(40);
    let low = rig(&play).height.unwrap();
    assert!(low < 1.2, "{low}");
    play.release("crouch").step(60);
    assert_eq!(rig(&play).height, usual);
    // With a pad one press is enough, also for whoever stands.
    for low in [true, false] {
        play.send(Command::Move(Wish { crouch: true, stays: true, ..Wish::default() })).step(60);
        assert_eq!(rig(&play).height != usual, low);
    }
    Ok(())
}
