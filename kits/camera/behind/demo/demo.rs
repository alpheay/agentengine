//! A run through a hall, up some stairs and around a narrow corner, with the camera behind.
use crate::demos::move_legs::turn_camera;
use crate::kit::plan;
use crate::kit::third_person::{self, Wish};
use agentengine_game::nav::{Goal, WalkerState};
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
    const NAME: &str = "camera_behind";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        third_person::keys(&mut settings.bindings);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self {
            world: start.load("camera/behind")?,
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
        if let Some(way) = self.tour.as_mut().and_then(|tour| tour.way(&mut self.world, 0.4)) {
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

/// Runs from one numbered place of the map to the next, around everything, until a player takes over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Tour {
    pub stop: usize,
    /// How fast it turns the camera, in degrees per tick.
    pub turns: f32,
}

const STOPS: [char; 7] = ['2', '4', '1', '3', '1', '4', '2'];

impl Tour {
    /// Where to, in this tick. The game calls `step.navigate` for that. `quick` is how it turns the camera, or 0.
    pub fn way(&mut self, world: &mut World, quick: f32) -> Option<Vec3> {
        let hero = world.find("hero")?;
        let stop = plan::find(world, STOPS[self.stop % STOPS.len()]).first()?.at;
        // The gallery is a storey higher.
        let walker = Walker { moves: false, approach: true, reach: 0.4, speed: 4.2, ..Walker::default() };
        if !world.has::<Walker>(hero) {
            world.insert(hero, walker);
        }
        let walker = world.get_mut::<Walker>(hero)?;
        if walker.state == WalkerState::Arrived {
            self.stop += 1;
            walker.goal = None;
            return None;
        }
        walker.goal = Some(Goal::Point(stop));
        let way = walker.wanted * (1. / 4.2);
        if quick > 0. && way.length() > 0.3 {
            turn_camera(world, &mut self.turns, way, quick);
        }
        Some(way)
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
