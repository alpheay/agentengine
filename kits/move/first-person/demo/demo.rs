//! A course with stairs, gaps, a low passage, a lift, a ramp, a slide and slippery ground.
use crate::demos::move_legs::{Guide, move_lift};
use crate::kit::first_person::{self, Wish};
use crate::kit::health;
use crate::kit::legs::{self, Want};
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
    const NAME: &str = "first_person";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        first_person::keys(&mut settings.bindings);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("move/first-person")?, physics: Physics::default(), guide: Some(Guide::default()) })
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
        let told = first_person::step(&mut self.world, step);
        step.physics(&mut self.world, &mut self.physics);
        first_person::show(&mut self.world, step, &told);
        first_person::hurt_by_falls(&mut self.world, &told, 15., 8.);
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
        guide.look(&mut self.world, 1.);
    }
}

#[cfg(test)]
fn rig(play: &Play<Demo>) -> &Rig {
    play.game().world.first::<Rig>().unwrap().1
}
/// Where the thing in the hand is, seen from the eye.
#[cfg(test)]
fn hand(play: &Play<Demo>) -> Vec3 {
    let world = &play.game().world;
    world.get::<Transform>(world.find("camera.hands").unwrap()).unwrap().position * (1. / 0.4)
}

#[test]
fn it_gets_through_the_course() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.until(1700, |game| game.guide.is_some_and(|guide| guide.stage == 23))?;
    play.check()
}

#[test]
fn the_head_leans_sinks_and_sees_more() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.axis("right", 1.).step(40);
    assert!((1.2..1.6).contains(&rig(&play).lean), "{}", rig(&play).lean);
    play.axis("right", 0.).axis("ahead", 1.).hold("sprint").step(30);
    assert!(rig(&play).zoom < 0.95 && rig(&play).lean.abs() < 0.1);
    play.release("sprint").axis("ahead", 0.).step(20);
    assert!((rig(&play).height.unwrap() - 1.62).abs() < 0.01);
    play.hold("crouch").step(40);
    assert!(rig(&play).height.unwrap() < 1.2);
    // It has landed, and sinks a little.
    play.release("crouch").step(40).hold("jump").step(20).release("jump");
    let lowest = (0..60).map(|_| rig(play.step(1)).height.unwrap()).fold(9., f32::min);
    assert!((1.5..1.6).contains(&lowest), "{lowest}");
    // Whoever does not want all that switches it off.
    let hero = play.game().world.find("hero").unwrap();
    let own = play.game_mut().world.get_mut::<first_person::FirstPerson>(hero).unwrap();
    (own.lean, own.dip, own.wide) = (0., 0., 1.);
    play.step(60).axis("right", 1.).hold("sprint").step(30);
    assert!(rig(&play).lean.abs() < 0.01 && rig(&play).zoom == 1.);
    Ok(())
}

/// What the hands before the eyes hold is a copy of what he holds, and they do what he does.
#[test]
fn the_hands_hold_what_he_holds() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.axis("ahead", -0.01).step(1).axis("ahead", 0.).step(30);
    let seen = |play: &Play<Demo>| -> (String, Vec<String>) {
        let world = &play.game().world;
        let hands = world.find("camera.hands").unwrap();
        let files = world.children(hands).iter().filter_map(|one| match world.get::<Mesh>(*one)? {
            Mesh::Model { file, .. } => Some(file.clone()),
            _ => None,
        });
        (world.get::<Animator>(hands).unwrap().layers["arms"].state.clone(), files.collect())
    };
    let (does, holds) = seen(&play);
    assert_eq!((does.as_str(), holds.len()), ("aim", 1), "{holds:?}");
    assert!(holds[0].contains("bow"), "{holds:?}");
    let hero = play.game().world.find("hero").unwrap();
    let bow = play.game().world.find("hero.bow").unwrap();
    play.game_mut().world.get_mut::<Animator>(hero).unwrap().play_on("arms", "reload", 0.1);
    assert_eq!(seen(play.step(2)).0, "reload");
    play.game_mut().world.despawn(bow);
    assert_eq!(seen(play.step(2)).1.len(), 0);
    // A strike swings the hands from one side to the other.
    let animator = play.game_mut().world.get_mut::<Animator>(hero).unwrap();
    (animator.graph, animator.layers) = ("fighter".into(), Default::default());
    animator.play_once("strike", 0.05);
    let ways: Vec<f32> = (0..50).map(|_| turned(play.step(1))).collect();
    let far = ways.iter().fold((0f32, 0f32), |(low, high), way| (low.min(*way), high.max(*way)));
    assert!(far.0 < -20. && far.1 > 20. && ways[49].abs() < 6., "{ways:?}");
    Ok(())
}
/// How many degrees the hands are turned to the left.
#[cfg(test)]
fn turned(play: &Play<Demo>) -> f32 {
    let world = &play.game().world;
    let way = world.get::<Transform>(world.find("camera.hands").unwrap()).unwrap().rotation * Vec3::FORWARD;
    (-way.x).atan2(-way.z).to_degrees()
}

#[test]
fn what_it_holds_sways_and_comes_before_the_eye() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.axis("ahead", -0.01).step(1).axis("ahead", 0.).step(60);
    let rest = hand(&play);
    assert!((rest - Vec3::new(0., -1.2, -0.25)).length() < 0.005, "{rest:?}");
    play.hold("aim").step(40);
    assert!(
        (hand(&play) - Vec3::new(-0.13, -1.15, -0.21)).length() < 0.02 && rig(&play).zoom > 1.4,
        "{:?}",
        hand(&play)
    );
    play.release("aim").step(40).axis("ahead", 1.);
    let steps: Vec<f32> = (0..60).map(|_| hand(play.step(1)).x).collect();
    let far = steps.iter().fold((9f32, -9f32), |(low, high), x| (low.min(*x), high.max(*x)));
    assert!((0.01..0.06).contains(&(far.1 - far.0)), "{far:?}");
    // A shot, and it is back at its place again.
    play.axis("ahead", 0.).step(60);
    let thing = play.game().world.find("camera.hands").unwrap();
    play.game_mut().world.get_mut::<first_person::Held>(thing).unwrap().kick(0.08, 0.);
    let back = (0..12).map(|_| hand(play.step(1)).z).fold(-9., f32::max);
    assert!((0.05..0.1).contains(&(back - rest.z)), "{back}");
    play.step(60);
    assert!((hand(&play) - rest).length() < 0.005);
    Ok(())
}
