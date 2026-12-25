//! A race.
use crate::kit::car::{self, Car, Event, Wish};
#[cfg(test)]
use crate::kit::driver::Route;
use crate::kit::driver::{self, Lap, Racer};
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub events: Vec<Event>,
    pub laps: Vec<Lap>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
}

impl Game for Demo {
    const NAME: &str = "driver";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.quick_effects = true;
        car::keys(&mut settings.bindings);
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("move/driver")?, physics: Physics::new(), events: Vec::new(), laps: Vec::new() })
    }
    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Look(look) => look.turn(&mut self.world),
            }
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
        let Some((_, car)) = self.world.all::<Car>().find(|(_, car)| car.player) else { return };
        ui.anchor(Anchor::BottomRight).id("speed").panel(|ui| {
            ui.heading(format!("{:.0} km/h", car.kmh()));
        });
        let Some((player, racer)) =
            self.world.all::<Racer>().find(|(entity, _)| self.world.get::<Car>(*entity).is_some_and(|car| car.player))
        else {
            return;
        };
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

    /// All five are driven by the computer.
    fn race() -> Result<Play<Demo>> {
        let mut play = Play::<Demo>::new(1)?;
        play.set("world/player/driver", json!({"skill": 0.93}))?;
        Ok(play)
    }

    #[test]
    fn five_drivers_go_round_and_nobody_is_stuck() -> Result<()> {
        let mut play = race()?;
        let (mut hits, mut flights) = (0, 0);
        for _ in 0..60 * 80 {
            play.step(1);
            for event in &play.game().events {
                match event {
                    Event::Bumped { speed, .. } => hits += u32::from(*speed > 8.),
                    Event::Landed { .. } => flights += 1,
                    Event::Back { car } => panic!("{} was stuck", play.game().world.label(*car)),
                    _ => {}
                }
            }
        }
        let laps = &play.game().laps;
        assert_eq!(laps.len(), 15, "three laps for each");
        assert!(laps.iter().all(|lap| (20. ..26.).contains(&lap.seconds)), "{laps:?}");
        assert!(hits < 3, "{hits} hard hits");
        assert!(flights >= 9, "only {flights} have jumped over the ramp");
        // The best driver is in front, although it is not the first at the start.
        let world = &play.game().world;
        assert_eq!(driver::standings(world).first().copied(), world.find("five"));
        play.check()
    }

    #[test]
    fn one_that_waits_stays_and_one_that_was_moved_finds_back() -> Result<()> {
        let mut play = race()?;
        play.set("world/two/driver/on", false)?;
        play.set("world/three/transform/position", json!([-40, 8, 20]))?;
        play.step(120);
        assert!(play.get("world/two/car/now/speed")?.abs() < 0.1);
        play.step(60 * 12);
        assert!(play.get("world/three/racer/beside")?.abs() < 6.);
        assert!(play.get("world/three/car/now/speed")? > 12.);
        Ok(())
    }

    /// The road is an eight that crosses itself in the middle, 8 metres above its start.
    #[test]
    fn whoever_begins_below_a_bridge_is_not_on_it() -> Result<()> {
        let points = [[0, 0], [30, 30], [60, 0], [30, -30], [0, 0], [-30, 30], [-60, 0], [-30, -30]];
        let points = points.map(|[x, z]| Vec2::new(x as f32, z as f32)).to_vec();
        let mut play = race()?;
        let world = &mut play.game_mut().world;
        let eight = world.spawn("eight");
        let route = Route { points, heights: vec![0., 0., 4., 8., 8., 8., 4., 0.], ..Route::default() };
        world.with(eight, Transform::default()).with(eight, route);
        for (name, height) in [("low", 0.5), ("high", 8.5)] {
            let one = world.spawn(name);
            world.with(one, Transform::at(Vec3::new(0., height, 0.)));
            world.with(one, Racer { route: Some(eight), ..Racer::default() });
        }
        play.step(1);
        let way = |name: &str| play.get(&format!("world/{name}/racer/way")).map(f64::abs);
        assert!(way("low")? < 5. && way("high")? > 100., "{:?}, {:?}", way("low"), way("high"));
        // Whoever flies beside the road is as high as another part of it, but not there.
        play.set("world/low/transform/position", json!([-30, 0.5, -30]))?;
        play.set("world/low/racer/known", false)?;
        play.step(1);
        let before = play.get("world/low/racer/way")?;
        play.set("world/low/transform/position", json!([-30, 9, -52]))?;
        play.step(1);
        let now = play.get("world/low/racer/way")?;
        assert!((now - before).abs() < 20., "from {before} m to {now} m");
        Ok(())
    }

    #[test]
    fn whoever_cuts_off_half_of_the_road_gets_nothing_for_it() -> Result<()> {
        let mut play = race()?;
        play.step(60 * 3);
        let before = play.get("world/player/racer/way")?;
        // Over to the other side of the course.
        play.set("world/player/driver/on", false)?;
        play.set("world/player/transform/position", json!([36, 8, 48]))?;
        play.step(60);
        assert!(play.get("world/player/racer/way")? < before + 60.);
        // Far beside all roads nobody goes back a long way either.
        let before = play.get("world/player/racer/way")?;
        play.set("world/player/transform/position", json!([400, 8, 300]))?;
        play.step(1);
        assert!((play.get("world/player/racer/way")? - before).abs() < 60.);
        Ok(())
    }
}
