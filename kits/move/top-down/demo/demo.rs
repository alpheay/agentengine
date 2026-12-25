//! A course with stairs, gaps, a low passage, a lift, a ramp, a slide and slippery ground. A click on the ground walks
//! there as well.
use crate::demos::move_legs::{Guide, move_lift};
use crate::kit::health;
use crate::kit::legs::{self, Want};
use crate::kit::top_down::{self, Wish};
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// For the clicks.
    pub navigation: Navigation,
    /// Goes through the course by itself, until a player moves.
    pub guide: Option<Guide>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
}

impl Game for Demo {
    const NAME: &str = "top_down";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        top_down::keys(&mut settings.bindings);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self {
            world: start.load("move/top-down")?,
            physics: Physics::default(),
            navigation: Navigation::default(),
            guide: Some(Guide::default()),
        })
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
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        let told = top_down::step(&mut self.world, step);
        step.physics(&mut self.world, &mut self.physics);
        top_down::show(&mut self.world, step, &told);
        top_down::hurt_by_falls(&mut self.world, &told, 15., 8.);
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
    }
}

#[cfg(test)]
fn hero(play: &Play<Demo>) -> (Vec3, Vec3) {
    let place = play.game().world.global(play.game().world.find("hero").unwrap());
    (place.origin, place.basis * Vec3::FORWARD)
}

#[test]
fn it_gets_through_the_course() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.until(1700, |game| game.guide.is_some_and(|guide| guide.stage == 23))?;
    play.check()
}

/// It walks one way and looks another, and the camera goes a little to where it looks.
#[test]
fn it_looks_at_the_pointer_and_where_the_stick_is() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.point(1100., 360.).step(30).axis("ahead", 1.).step(20);
    let (at, front) = hero(&play);
    assert!(front.x > 0.95 && at.z < 10., "{at:?} {front:?}");
    let offset = play.game().world.first::<Rig>().unwrap().1.offset;
    assert!(offset.x > 0.9 && offset.length() <= 2.501, "{offset:?}");
    play.axis("ahead", 0.).axis("aim right", -1.).step(30);
    assert!(hero(&play).1.x < -0.95);
    Ok(())
}

#[test]
fn a_click_walks_there_around_the_stairs() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    let to = Vec3::new(1.6, 0., 0.);
    play.send(Command::Move(Wish { to: Some(to), ..Wish::default() }));
    play.until(500, |game| {
        let at = game.world.global(game.world.find("hero").unwrap()).origin;
        (at.x - to.x).hypot(at.z - to.z) < 0.3
    })?;
    play.step(20);
    let stands = play.get("world/hero/character/velocity/z")?;
    assert!(stands.abs() < 0.05, "{stands}");
    // A key takes over at once.
    play.send(Command::Move(Wish { to: Some(Vec3::new(0., 0., 11.)), ..Wish::default() })).step(20);
    play.axis("right", 1.).step(2).axis("right", 0.).step(20);
    assert!(play.get("world/hero/character/velocity/z")?.abs() < 0.05);
    play.check()
}
