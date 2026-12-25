//! A race on a track from a line of text, with boxes that give a boost.
use crate::kit::car::{self, Car, Event, Wish};
use crate::kit::driver::{self, Lap, Racer};
use crate::kit::track::{self, Taken};
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub events: Vec<Event>,
    pub laps: Vec<Lap>,
    pub taken: Vec<Taken>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
}

impl Game for Demo {
    const NAME: &str = "track";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.quick_effects = true;
        car::keys(&mut settings.bindings);
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn new(start: &mut Start) -> Result<Self> {
        let (events, laps, taken) = (Vec::new(), Vec::new(), Vec::new());
        Ok(Self { world: start.load("level/track")?, physics: Physics::new(), events, laps, taken })
    }
    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Look(look) => look.turn(&mut self.world),
            }
        }
        for taken in track::step(&mut self.world, step) {
            if let Some(car) = self.world.get_mut::<Car>(taken.car) {
                car.boost(1.2);
            }
            self.taken.push(taken);
        }
        self.laps.extend(driver::step(&mut self.world, step));
        self.events = car::step(&mut self.world, step, &self.physics);
        step.physics(&mut self.world, &mut self.physics);
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(Wish::read(&self.world, input).map(Command::Move));
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
    }
    fn ui(&self, ui: &mut Ui, _: &mut Vec<Command>) {
        let player =
            self.world.all::<Racer>().find(|(entity, _)| self.world.get::<Car>(*entity).is_some_and(|car| car.player));
        let Some((player, racer)) = player else { return };
        let order = driver::standings(&self.world);
        let place = order.iter().position(|entity| *entity == player).unwrap_or(0) + 1;
        ui.anchor(Anchor::TopLeft).id("race").panel(|ui| {
            ui.heading(format!("{place} of {}", order.len()));
            ui.label(format!("Lap {}   {:.1} s", racer.lap(), racer.time));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::track::Track;
    use agentengine_game::world::{Maker, Parts};

    fn made(track: Track) -> Parts {
        let mut parts = Parts::default();
        track.make(&mut parts);
        parts
    }
    fn way(way: &str) -> Track {
        Track { way: way.into(), ..Track::default() }
    }

    #[test]
    fn drivers_go_round_over_the_bridge_and_the_jump() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.set("world/player/driver", json!({"skill": 0.93}))?;
        let mut back = Vec::new();
        let mut bumps = 0;
        for tick in 0..60 * 100 {
            play.step(1);
            for event in &play.game().events {
                match event {
                    Event::Back { .. } => back.push((tick, event.clone())),
                    Event::Bumped { speed, other: None, .. } if *speed > 6. => bumps += 1,
                    _ => {}
                }
            }
        }
        let game = play.game();
        assert!(back.is_empty(), "somebody had to be put back on the road: {back:?}");
        assert!(bumps <= 4, "{bumps} hard bumps into barriers");
        for (entity, racer) in game.world.all::<Racer>() {
            assert!(racer.times.len() >= 2, "{entity:?} has only done {} laps", racer.times.len());
        }
        assert!(game.taken.len() >= 8, "nobody took a box");
        Ok(())
    }

    #[test]
    fn mistakes_say_what_would_help() {
        for (text, cause, fix) in [
            ("straight, lefft", "`lefft`", "did you mean `left`?"),
            ("straight left", "`straight left`", "Between two pieces is a comma"),
            ("down, straight", "ground", "`up`"),
            ("straight, left, straight, left, short, left, straight, left", "10 m", "add `short` after piece"),
            ("straight, 2 left, straight", "looks back", "write at its end: `"),
            ("4 left, 4 left", "runs into", "over the other one"),
        ] {
            let told = made(way(text)).mistakes;
            assert_eq!(told.len(), 1, "{text}: {told:?}");
            assert!(told[0].cause.contains(cause) && told[0].fix.contains(fix), "{text}: {told:?}");
        }
    }

    #[test]
    fn what_is_proposed_closes_the_track() {
        for text in [
            "straight",
            "straight, left",
            "straight, tight right, 2 straight",
            "up, left, straight",
            "swerve left, wide left",
        ] {
            let told = made(way(text)).mistakes;
            let more = told[0].fix.split('`').nth(1).unwrap_or_default().to_owned();
            assert!(told[0].fix.starts_with("write at its end"), "{text}: {told:?}");
            let told = made(way(&format!("{text}, {more}"))).mistakes;
            assert!(told.is_empty(), "{text}, {more}: {told:?}");
        }
    }

    #[test]
    fn the_line_for_drivers_is_the_middle_of_the_road() {
        let round = way("straight, left, left, straight, left, left");
        let points = round.points();
        // Two straight pieces of 20 m and a whole circle with a radius of 20 m.
        assert!((round.long() - (40. + 125.66)).abs() < 0.5, "{}", round.long());
        assert!(points.iter().all(|at| at.x < 0.01 && at.x > -40.01 && at.z < 20.01 && at.z > -40.01), "{points:?}");
        // An open way needs no end at its start.
        let open = Track { closed: false, ..way("straight, up, straight") };
        assert!(made(open.clone()).mistakes.is_empty());
        assert_eq!(open.points().last().map(|at| (at.x, at.y, at.z)), Some((0., 6., -80.)));
        assert_eq!(made(Track::default()).list.len(), 0);
    }

    #[test]
    fn a_box_is_gone_for_a_while() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        let (item, at) = {
            let world = &play.game().world;
            let (item, _) = world.all::<crate::kit::track::ItemBox>().next().expect("a box");
            (item, world.global(item).origin)
        };
        let player = play.game().world.find("player").expect("the player");
        let world = &mut play.game_mut().world;
        world.get_mut::<Transform>(player).expect("a place").position = at;
        play.step(2);
        assert_eq!(play.game().taken, [Taken { car: player, item_box: item }]);
        let size = |play: &Play<Demo>| play.game().world.get::<Transform>(item).map_or(0., |it| it.scale.x);
        assert!(size(&play) < 0.01);
        play.game_mut().world.get_mut::<Transform>(player).expect("a place").position = Vec3::new(0., 8., 30.);
        play.step(60 * 4 + 4);
        assert!((size(&play) - 1.).abs() < 0.001, "{}", size(&play));
        assert_eq!(play.game().taken.len(), 1);
        Ok(())
    }
}
