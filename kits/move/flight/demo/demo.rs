//! A race through the rings of a canyon, and scenes to try the same with a drone and in space.
use crate::kit::flight::{self, Event, Flight, FlightRing, Wish};
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// The rings by their names, which is their order.
    pub rings: Vec<Entity>,
    pub racers: Vec<Racer>,
    pub events: Vec<Event>,
}

/// Somebody who flies from ring to ring.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Racer {
    pub flyer: Entity,
    pub next: usize,
    /// How many rings it has passed in all.
    pub passed: usize,
    /// Seconds in this round, and of the best one.
    pub time: f32,
    pub best: Option<f32>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
}

impl Game for Demo {
    const NAME: &str = "flying";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.quick_effects = true;
        flight::keys(&mut settings.bindings);
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn new(start: &mut Start) -> Result<Self> {
        let world = start.load("move/flight")?;
        let mut rings: Vec<Entity> = world.all::<FlightRing>().map(|(entity, _)| entity).collect();
        rings.sort_by_key(|ring| world.label(*ring));
        let racer = |(flyer, _)| Racer { flyer, next: 0, passed: 0, time: 0., best: None };
        let racers = world.all::<Flight>().map(racer).collect();
        Ok(Self { world, physics: Physics::new(), rings, racers, events: Vec::new() })
    }
    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Look(look) => look.turn(&mut self.world),
            }
        }
        self.pilot();
        self.events = flight::step(&mut self.world, step, &self.physics);
        self.count(step);
        self.paint();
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
    fn mouse(&self) -> Mouse {
        Mouse::Captured
    }
    fn ui(&self, ui: &mut Ui, _: &mut Vec<Command>) {
        let Some((player, flight)) = self.world.all::<Flight>().find(|(_, flight)| flight.player) else { return };
        ui.anchor(Anchor::BottomRight).id("speed").panel(|ui| {
            ui.heading(format!("{:.0} km/h", flight.kmh()));
        });
        let Some(racer) = self.racers.iter().find(|racer| racer.flyer == player) else { return };
        if self.rings.is_empty() {
            return;
        }
        ui.anchor(Anchor::TopLeft).id("race").panel(|ui| {
            if self.racers.len() > 1 {
                let place = 1 + self.racers.iter().filter(|other| self.score(other) > self.score(racer)).count();
                ui.heading(format!("{place} of {}", self.racers.len()));
            }
            ui.label(format!("Ring {} of {}   {:.1} s", racer.next + 1, self.rings.len(), racer.time));
            if let Some(best) = racer.best {
                ui.label(format!("Best round {best:.1} s"));
            }
        });
    }
}

impl Demo {
    fn score(&self, racer: &Racer) -> (usize, i64) {
        let at = |entity: Entity| self.world.global(entity).origin;
        let far = self.rings.get(racer.next).map_or(0., |ring| (at(*ring) - at(racer.flyer)).length());
        (racer.passed, -(far * 100.) as i64)
    }

    /// The others fly to the next ring, and straight through it when they are close.
    fn pilot(&mut self) {
        if self.rings.is_empty() {
            return;
        }
        for (i, racer) in self.racers.iter().enumerate() {
            let at = |i: usize| self.world.global(self.rings[i % self.rings.len()]);
            let Some(place) = self.world.get::<Transform>(racer.flyer).copied() else { continue };
            let ring = at(racer.next);
            // Everybody has a line of his own through the hole.
            let own = ring.basis * Vec3::new([0., 2.5, -2.5, 0.][i % 4], [0., -1.5, 1.5, 2.5][i % 4], 0.);
            let far = (ring.origin - place.position).length();
            let goal = ring.origin + own + ring.basis * Vec3::FORWARD * (32. - far).clamp(0., 24.);
            if let Some(flight) = self.world.get_mut::<Flight>(racer.flyer).filter(|flight| !flight.player) {
                flight.wish = flight.toward(&place, goal);
            }
        }
    }

    /// The next ring of the player glows.
    fn paint(&mut self) {
        let is_player = |racer: &&Racer| self.world.get::<Flight>(racer.flyer).is_some_and(|flight| flight.player);
        let Some(next) = self.racers.iter().find(is_player).map(|racer| racer.next) else { return };
        for (i, ring) in self.rings.iter().enumerate() {
            let (color, energy) = if i == next { (0xffb62eff, 0.9) } else { (0xb9c6d2ff, 0.12) };
            for part in self.world.children(*ring).to_vec() {
                let Some(material) = self.world.get_mut::<Material>(part) else { continue };
                if material.energy != energy {
                    (material.color, material.emission, material.energy) =
                        (Color::hex(color), Color::hex(color), energy);
                }
            }
        }
    }

    fn count(&mut self, step: &mut Step<Command>) {
        for racer in &mut self.racers {
            racer.time += step.seconds as f32;
        }
        for event in &self.events {
            let Event::Passed { flyer, ring } = event else { continue };
            let Some(racer) = self.racers.iter_mut().find(|racer| racer.flyer == *flyer) else { continue };
            if self.rings.get(racer.next) != Some(ring) {
                continue;
            }
            racer.passed += 1;
            racer.next = racer.passed % self.rings.len();
            let player = self.world.get::<Flight>(*flyer).is_some_and(|flight| flight.player);
            if racer.next == 0 {
                racer.best = Some(racer.best.map_or(racer.time, |best| best.min(racer.time)));
                step.log(json!({"round": self.world.label(*flyer), "seconds": racer.time}));
                racer.time = 0.;
            }
            if player {
                step.sound("coin", self.world.global(*ring).origin).pitch = 1. + 0.04 * racer.next as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRONE: &str = "move/flight-drone";
    const SPACE: &str = "move/flight-space";

    fn flight(play: &Play<Demo>) -> &Flight {
        play.game().world.all::<Flight>().find(|(_, flight)| flight.player).unwrap().1
    }
    fn place(play: &Play<Demo>) -> Transform {
        let world = &play.game().world;
        *world.get::<Transform>(world.find("player").unwrap()).unwrap()
    }
    fn way(play: &Play<Demo>) -> Vec3 {
        let world = &play.game().world;
        world.get::<Body>(world.find("player").unwrap()).unwrap().velocity
    }
    fn heard(play: &Play<Demo>, is_so: impl Fn(&Event) -> bool) -> bool {
        play.game().events.iter().any(is_so)
    }

    #[test]
    fn a_ship_flies_by_itself_leans_into_a_curve_and_gets_level_again() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, "move/flight")?;
        play.step(120);
        assert!((20. ..28.).contains(&flight(&play).now.speed), "{} m/s", flight(&play).now.speed);
        let from = flight(&play).ahead();
        play.axis("steer", 1.).step(60);
        // To the right, with the right wing down, about as fast as `turn` says.
        let (now, lean) = (flight(&play).ahead(), place(&play).right().y);
        let turned = from.angle_to(now).to_degrees();
        assert!((55. ..80.).contains(&turned), "{turned} degrees in a second");
        assert!(from.cross(now).y < 0. && lean < -0.4, "it leans {lean}");
        play.axis("steer", 0.).step(75);
        assert!(place(&play).up().y > 0.99);
        // It goes where it looks.
        assert!(place(&play).forward().angle_to(way(&play)) < 0.05);
        play.check()
    }

    #[test]
    fn throttle_brake_and_a_tank_for_the_boost() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, "move/flight")?;
        play.set("world/player/flight/top", 40.)?;
        play.axis("climb", 0.25).axis("throttle", 1.).step(30).axis("climb", 0.);
        let ticks = play.until(150, |game| game.world.all::<Flight>().any(|(_, f)| f.player && f.now.speed > 36.))?;
        assert!(ticks > 10, "at once");
        play.axis("throttle", -1.).step(90);
        assert!(flight(&play).now.speed < 14., "{} m/s", flight(&play).now.speed);

        play.set("world/player/flight/tank", 1.)?;
        play.set("world/player/flight/now/tank", 1.)?;
        play.axis("throttle", 1.).hold("boost").step(1);
        assert!(heard(&play, |event| matches!(event, Event::Boosted { .. })));
        play.step(50);
        assert!(flight(&play).now.speed > 48. && flight(&play).fuel() < 0.2);
        // Whoever holds the key does not get a drop of what comes back.
        play.step(60);
        assert!(!flight(&play).now.boosting && flight(&play).fuel() > 0.2);
        play.release("boost").step(1).hold("boost").step(1);
        assert!(flight(&play).now.boosting);
        // One that does not fill by itself gets it from the game.
        play.release("boost").set("world/player/flight/fill", 0.)?;
        play.set("world/player/flight/now/tank", 0.)?;
        play.step(60);
        assert_eq!(flight(&play).fuel(), 0.);
        let player = play.game().world.find("player").unwrap();
        play.game_mut().world.get_mut::<Flight>(player).unwrap().refill(9.);
        assert_eq!(flight(&play).fuel(), 1.);
        Ok(())
    }

    #[test]
    fn a_quick_roll_goes_around_once_and_aside() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, "move/flight")?;
        play.step(60);
        let (from, right) = (place(&play).position, place(&play).right());
        play.axis("roll", 1.).step(1);
        assert!(heard(&play, |event| matches!(event, Event::Rolled { side: 1., .. })));
        play.step(17);
        let body = play.game().world.find("player.body").unwrap();
        assert!((play.game().world.global(body).basis * Vec3::UP).y < -0.6, "not on its back in the middle");
        play.step(30);
        assert!((play.game().world.global(body).basis * Vec3::UP).y > 0.95);
        let aside = (place(&play).position - from).dot(right);
        assert!((5. ..16.).contains(&aside), "{aside} m to the side");
        Ok(())
    }

    #[test]
    fn put_somewhere_else_it_flies_on_from_there() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, "move/flight")?;
        play.axis("steer", 1.).step(60).axis("steer", 0.);
        let there = Transform::at(Vec3::new(-65., 40., -9.)).turned(Vec3::UP, 65.);
        let world = &mut play.game_mut().world;
        let player = world.find("player").unwrap();
        flight::put(world, player, there, 30.);
        play.step(20);
        let far = place(&play).position - there.position;
        assert!((8. ..12.).contains(&far.length()) && far.angle_to(there.forward()) < 0.1, "{far:?}");
        assert!(place(&play).forward().angle_to(there.forward()) < 0.1);
        play.check()
    }

    #[test]
    fn it_slides_over_water_and_goes_on_after_a_rock() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, "move/flight")?;
        play.axis("climb", -1.);
        for _ in 0..30 {
            play.step(10);
            assert!(place(&play).position.y > 4.2, "it is at {}", place(&play).position.y);
        }
        assert!(flight(&play).now.speed > 20. && place(&play).forward().y > -0.2);
        // Against the wall of the canyon.
        play.axis("climb", 0.).axis("steer", 1.).step(75).axis("steer", 0.).axis("throttle", 1.);
        play.until(900, |game| game.events.iter().any(|event| matches!(event, Event::Bumped { .. })))?;
        play.axis("throttle", 0.).axis("climb", 0.2).axis("steer", 1.).step(150).axis("climb", 0.).axis("steer", 0.);
        play.step(120);
        assert!(flight(&play).now.speed > 15. && place(&play).right().y.abs() < 0.05);
        play.check()
    }

    #[test]
    fn the_others_fly_their_rounds_and_miss_no_ring() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, "move/flight")?;
        play.step(1800);
        for racer in &play.game().racers {
            let world = &play.game().world;
            if !world.get::<Flight>(racer.flyer).unwrap().player {
                assert!(racer.passed >= 12, "{} has passed {}", world.label(racer.flyer), racer.passed);
                assert!(racer.best.is_some_and(|best| (20. ..32.).contains(&best)), "{:?}", racer.best);
            }
        }
        play.check()
    }

    #[test]
    fn in_space_it_flies_loops_and_slides() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, SPACE)?;
        play.step(5);
        let from = place(&play);
        play.axis("climb", 1.);
        let half = play.until(400, |game| {
            let world = &game.world;
            world.get::<Transform>(world.find("player").unwrap()).unwrap().up().dot(from.up()) < -0.98
        })?;
        play.axis("climb", 0.).step(120);
        // On its back it stays, and nobody has moved it: it stands where it was.
        assert!((120..260).contains(&half), "{half} ticks");
        assert!(place(&play).up().dot(from.up()) < -0.9);
        assert!((place(&play).position - from.position).length() < 0.1);

        play.axis("throttle", 1.).step(100);
        play.axis("throttle", 0.).axis("steer", 1.).step(45);
        let slides = place(&play).forward().angle_to(way(&play));
        assert!(slides > 0.25, "{slides}");
        play.axis("steer", 0.).step(240);
        assert!(flight(&play).now.speed < 2.);
        play.check()
    }

    #[test]
    fn a_drone_hovers_tilts_brakes_and_lands() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, DRONE)?;
        let from = place(&play).position;
        play.step(180);
        assert!((place(&play).position - from).length() < 0.02);
        play.axis("rise", 1.).step(60).axis("rise", 0.).step(40);
        let high = place(&play).position.y;
        assert!((4. ..10.).contains(&high), "{high} m");
        play.axis("ahead", 1.).step(12);
        assert!(place(&play).forward().y < -0.3);
        play.step(60);
        assert!(flight(&play).now.speed > 12.);
        let ahead = place(&play).position;
        play.axis("ahead", 0.).step(90);
        let far = (place(&play).position - ahead).length();
        assert!(flight(&play).now.speed < 0.1 && far < 5., "{far} m until it stood");
        assert!(place(&play).up().y > 0.999);
        play.axis("rise", -1.).step(240);
        assert!(place(&play).position.y < 0.8 && place(&play).up().y > 0.99);
        play.check()
    }

    #[test]
    fn a_drone_of_the_computer_comes_to_its_goal_and_stops() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, DRONE)?;
        play.set("world/player/flight/player", false)?;
        play.set("rings", json!([]))?;
        let goal = Vec3::new(-20., 9., -20.);
        for _ in 0..300 {
            let place = place(&play);
            let world = &mut play.game_mut().world;
            let drone = world.find("player").unwrap();
            let flight = world.get_mut::<Flight>(drone).unwrap();
            flight.wish = flight.toward(&place, goal);
            play.step(1);
        }
        let place = place(&play).position;
        assert!((place - goal).length() < 0.3, "at {place:?}");
        Ok(())
    }

    #[test]
    fn a_ring_counts_from_both_sides_and_can_push() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, DRONE)?;
        play.set("world/ring-1/flight_ring/boost", 0.5)?;
        for way in [1., -1.] {
            play.axis("ahead", way);
            play.until(200, |game| game.events.iter().any(|event| matches!(event, Event::Passed { .. })))?;
            play.step(1);
            assert!(flight(&play).now.boosting);
            play.step(30);
        }
        Ok(())
    }

    #[test]
    fn the_cameras_are_quiet_and_all_of_them_answer_at_once() -> Result<()> {
        for (scene, gas) in [("move/flight", "throttle"), (SPACE, "throttle"), (DRONE, "ahead")] {
            let mut play = Play::<Demo>::scene(1, scene)?;
            play.step(40);
            let motion = play.motion(|play| {
                play.axis(gas, 1.).step(90).axis("steer", 1.).axis("roll", 0.4).step(40).axis("steer", 0.);
                play.axis("roll", 0.).step(60).hold("boost").step(60).release("boost").axis(gas, 0.).step(60);
            })?;
            motion.check()?;
        }
        Ok(())
    }
}
