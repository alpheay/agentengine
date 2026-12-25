//! A cottage through all hours of a day.
use crate::kit::clock::{self, Clock};
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    /// The last light that has begun.
    pub light: String,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// To this hour.
    Hour(f64),
    /// So many minutes for a day.
    Minutes(f64),
}

impl Demo {
    fn clock(&self) -> Option<&Clock> {
        self.world.first::<Clock>().map(|(_, clock)| clock)
    }
}

impl Game for Demo {
    const NAME: &str = "clock";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("light/clock")?, light: String::new() })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            self.world.each::<&mut Clock>(|_, clock| match command {
                Command::Hour(hour) => clock.hour = *hour,
                Command::Minutes(minutes) => clock.minutes = *minutes,
            });
        }
        if let Some(light) = clock::step(&mut self.world, step) {
            self.light = light;
        }
        step.animate(&mut self.world);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let Some(clock) = self.clock() else { return };
        ui.anchor(Anchor::Bottom).id("time").row(|ui| {
            ui.heading(clock.text());
            let mut hour = clock.hour;
            if ui.width(420).slider("Hour", &mut hour, 0.0..=24.0).changed() {
                send.push(Command::Hour(hour));
            }
            let (label, minutes) = if clock.minutes == 0. { ("Go on", 1.) } else { ("Stop", 0.) };
            if ui.button(label).clicked() {
                send.push(Command::Minutes(minutes));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(play: &mut Play<Demo>, hour: f64) -> Sky {
        play.send(Command::Minutes(0.)).send(Command::Hour(hour)).step(1);
        let demo = play.game();
        demo.world.get::<Sky>(demo.world.find("sky").unwrap()).unwrap().clone()
    }

    #[test]
    fn each_hour_has_its_light() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        for (hour, picture) in
            [(3., "night"), (6.5, "golden"), (12., "day"), (18., "golden"), (19.75, "sunset"), (23., "night")]
        {
            let sky = at(&mut play, hour);
            assert_eq!((sky.picture, sky.blend), (Some(format!("skies/{picture}.jpg")), 0.), "at {hour}");
        }
        // Half way from the night to the morning, over midnight too.
        let sky = at(&mut play, 5.75);
        assert_eq!((sky.next.as_deref(), sky.blend), (Some("skies/golden.jpg"), 0.5));
        play.game_mut().world.each::<&mut Clock>(|_, clock| clock.lights[0].at = 0.5);
        let sky = at(&mut play, 23.75);
        assert_eq!((sky.next.as_deref(), sky.blend), (Some("skies/golden.jpg"), 0.5));
        play.check()
    }

    #[test]
    fn a_day_goes_around_and_lamps_shine_at_night() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        assert_eq!(play.step(1).get("world/lantern/light/energy")?, 0.);
        play.send(Command::Minutes(1.)).send(Command::Hour(18.)).step(1);
        // A minute is a day, so ten seconds are four hours.
        play.step(600);
        assert_eq!(
            (play.game().light.as_str(), play.game().clock().unwrap().text().as_str()),
            ("light-night", "22:00")
        );
        assert_eq!(play.get("world/lantern/light/energy")?, 3.);
        play.step(60 * 50);
        assert_eq!(play.game().clock().unwrap().text(), "18:00");
        assert_eq!(play.get("world/lantern/light/energy")?, 0.);
        play.check()
    }

    #[test]
    fn the_order_of_the_lights_does_not_matter() {
        let ordered = Clock::default();
        let mut mixed = ordered.clone();
        mixed.lights.rotate_left(2);
        mixed.lights.swap(0, 1);
        for quarter in 0..96 {
            let hour = f64::from(quarter) / 4.;
            let (one, other) = (Clock { hour, ..ordered.clone() }, Clock { hour, ..mixed.clone() });
            assert_eq!(one.now(), other.now(), "at {hour}");
        }
    }

    /// Whatever is written there, nothing panics.
    #[test]
    fn odd_days_are_fine() {
        let mut clock = Clock { lights: Vec::new(), ..Clock::default() };
        assert!(clock.now().is_none());
        clock.lights = vec![clock::Hour { at: 8., light: "light-day".into(), dark: 0. }];
        clock.fade = 0.;
        assert_eq!(clock.now().unwrap().2, 0.);
        clock.fade = 100.;
        clock.lights.push(clock.lights[0].clone());
        assert!(clock.now().unwrap().2.is_finite());
    }
}
