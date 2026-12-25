//! The run of `camera/behind`, through the eyes of whoever runs.
use crate::demos::camera_behind::Tour;
use crate::kit::first_person::{self, Wish};
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
    /// Shows the way, until a player moves.
    pub tour: Option<Tour>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
}

impl Game for Demo {
    const NAME: &str = "camera_eyes";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        first_person::keys(&mut settings.bindings);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self {
            world: start.load("camera/eyes")?,
            physics: Physics::new(),
            navigation: Navigation::default(),
            tour: Some(Tour::default()),
        })
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(Wish::read(&self.world, input).map(Command::Move));
    }

    fn step(&mut self, step: &mut Step<Command>) {
        if let Some(way) = self.tour.as_mut().and_then(|tour| tour.way(&mut self.world, 1.)) {
            Wish { way, ..Wish::default() }.give(&mut self.world);
        }
        for command in step.commands {
            match command {
                Command::Look(look) => look.turn(&mut self.world),
                Command::Move(wish) => {
                    self.tour = None;
                    wish.give(&mut self.world);
                }
            }
        }
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        let told = first_person::step(&mut self.world, step);
        step.physics(&mut self.world, &mut self.physics);
        first_person::show(&mut self.world, step, &told);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

/// Between pillars, through doors, around a corner and up the stairs, the picture neither trembles nor leaps.
#[test]
fn the_picture_moves_evenly() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    let motion = play.motion(|play| {
        play.step(1900);
    })?;
    assert!(!motion.find(agentengine_game::motion::About::Camera).is_some_and(|one| one.bad), "{motion}");
    assert!(play.game().tour.is_some_and(|tour| tour.stop > 3), "it got up to the gallery");
    Ok(())
}
