//! One of nine drives around, and an instrument shows how fast its engine turns and which loops are heard.
use crate::kit::engines::{self, Motor};
use agentengine_game::math::{real, vec2, vec3};
use agentengine_game::prelude::*;
use std::f64::consts::{FRAC_PI_2, TAU};

/// The kinds, and how fast each can be here, in metres per second. They are toys.
const RIDES: [(&str, f32); 9] = [
    ("car", 10.),
    ("truck", 5.5),
    ("kart", 8.),
    ("motorbike", 10.),
    ("rotors", 6.),
    ("helicopter", 7.),
    ("jet", 13.),
    ("thruster", 11.),
    ("hover", 8.),
];
/// Of the middle of the road.
const RADIUS: f64 = 5.85;
const ONCE: [&str; 5] = ["horn", "boost", "bump", "crash", "gear"];

static THEME: Tuning<Theme> = Tuning::new(
    "engines.toml",
    "text = { caption = 12, body = 15 }\nspace = { gap = 7, padding = 18, margin = 18, control = 32 }",
);

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    /// One of [`RIDES`].
    pub ride: usize,
    /// Where it stood before.
    pub home: Transform,
    /// How far around it is, in radians.
    pub way: f64,
    pub speed: f64,
    pub gas: f32,
    pub brake: bool,
    /// Nobody drives: it gets faster, rolls and brakes by itself.
    pub alone: bool,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Ride(usize),
    Gas(f32),
    Brake(bool),
    Alone(bool),
    On(bool),
    Hear(String),
}

impl Game for Demo {
    const NAME: &str = "engines";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn settings(settings: &mut Settings) {
        settings.title = "Engines".into();
        settings.theme = Some(&THEME);
        settings.ui_sounds = false;
        settings
            .bindings
            .action("gas", ["w", "up", "pad right trigger"])
            .action("brake", ["space", "s", "down", "pad left trigger"]);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut demo = Self {
            world: start.load("sound/engines")?,
            ride: 0,
            home: Transform::default(),
            way: 0.6,
            speed: 0.,
            gas: 1.,
            brake: false,
            alone: true,
        };
        demo.take(0);
        Ok(demo)
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Ride(ride) => self.take((*ride).min(RIDES.len() - 1)),
                Command::Gas(gas) => (self.gas, self.alone) = (gas.clamp(0., 1.), false),
                Command::Brake(brake) => (self.brake, self.alone) = (*brake, false),
                Command::Alone(alone) => self.alone = *alone,
                Command::On(on) => {
                    if let Some(motor) = self.motor_mut() {
                        motor.on = *on;
                    }
                }
                Command::Hear(name) => {
                    let place = self.world.find(RIDES[self.ride].0).map(|ride| self.world.global(ride).origin);
                    step.sound(name, place.unwrap_or_default());
                }
            }
        }
        self.drive(step.seconds);
        engines::step(&mut self.world, step);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        for (action, on, off) in
            [("gas", Command::Gas(1.), Command::Gas(0.)), ("brake", Command::Brake(true), Command::Brake(false))]
        {
            if input.pressed(action) {
                send.push(on);
            } else if input.released(action) {
                send.push(off);
            }
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        ui.anchor(Anchor::Right).width(250).id("ride").panel(|ui| {
            ui.caption("What drives");
            ui.wrap().row(|ui| {
                for (i, (name, _)) in RIDES.iter().enumerate() {
                    if ui.selected(i == self.ride).button(name).clicked() {
                        send.push(Command::Ride(i));
                    }
                }
            });
            let mut gas = self.gas;
            if ui.slider("Gas", &mut gas, 0.0..=1.).changed() {
                send.push(Command::Gas(gas));
            }
            for (label, mut on, command) in [
                ("Brake", self.brake, Command::Brake as fn(bool) -> Command),
                ("Engine", self.motor().is_some_and(|motor| motor.on), Command::On),
                ("Drives alone", self.alone, Command::Alone),
            ] {
                if ui.toggle(label, &mut on).changed() {
                    send.push(command(on));
                }
            }
            ui.caption("Once");
            ui.wrap().row(|ui| {
                for name in ONCE {
                    if ui.button(name).clicked() {
                        send.push(Command::Hear(name.into()));
                    }
                }
            });
        });
    }

    fn draw(&self, frame: &mut Frame) {
        let Some(motor) = self.motor() else { return };
        let (gold, dark) = (Color::hex(0xf5b942ff), Color::hex(0x141b21f2));
        let middle = vec2(150., 540.);
        frame.circle(middle, 128., dark);
        // From lower left over the top to lower right.
        let at = |part: f64, far: f64| {
            let turn = (part - 0.5) * TAU * 0.72;
            middle + vec2(real::sin(turn), -real::cos(turn)) * far
        };
        for i in 0..=40 {
            let part = f64::from(i) / 40.;
            let color = if part > 0.88 { Color::hex(0xe5484dff) } else { Color::WHITE };
            frame.line(at(part, if i % 5 == 0 { 96. } else { 106. }), at(part, 114.), 3., color);
        }
        frame.line(at(f64::from(motor.turns), -14.), at(f64::from(motor.turns), 92.), 5., gold);
        frame.circle(middle, 9., gold);
        let turns = motor.per_minute().round();
        let turns = if turns > 500. { (turns / 50.).round() * 50. } else { turns };
        frame.text_centered(&format!("{turns}"), middle + vec2(0., 34.), 26., Color::WHITE);
        let gear = if motor.gears > 1 { format!("gear {}", motor.gear) } else { motor.kind.clone() };
        frame.text_centered(&gear, middle + vec2(0., 66.), 17., gold);

        // The loops that are heard now, each with its volume.
        let loops = motor.loops.iter().filter_map(|&entity| self.world.get::<SoundSource>(entity));
        for (i, sound) in loops.enumerate() {
            let place = vec2(24., 684. + 24. * i as f64);
            let color = if sound.on { Color::WHITE } else { Color::hex(0xffffff55) };
            frame.rounded(Rect2::new(place, vec2(252., 21.)), 6., dark);
            let width = 110. * f64::from(if sound.on { sound.volume.min(1.) } else { 0. });
            frame.rounded(Rect2::new(place + vec2(136., 6.), vec2(110., 9.)), 4., Color::hex(0xffffff22));
            if width > 4. {
                frame.rounded(Rect2::new(place + vec2(136., 6.), vec2(width, 9.)), 4., gold);
            }
            frame.text(&sound.file, place + vec2(9., 2.), 14., color);
        }
    }
}

impl Demo {
    fn motor(&self) -> Option<&Motor> {
        self.world.get(self.world.find(RIDES[self.ride].0)?)
    }
    fn motor_mut(&mut self) -> Option<&mut Motor> {
        self.world.get_mut(self.world.find(RIDES[self.ride].0)?)
    }

    /// The one before goes back to its place, and this one goes onto the road.
    fn take(&mut self, ride: usize) {
        if let Some(old) = self.world.find(RIDES[self.ride].0)
            && let Some(motor) = self.world.remove::<Motor>(old)
        {
            for entity in motor.loops {
                self.world.despawn(entity);
            }
            self.world.insert(old, self.home);
        }
        (self.ride, self.speed) = (ride, 0.);
        let (kind, top) = RIDES[ride];
        let Some(new) = self.world.find(kind) else { return };
        self.home = self.world.get::<Transform>(new).copied().unwrap_or_default();
        let gears = if ["car", "truck", "motorbike"].contains(&kind) { 5 } else { 1 };
        self.world.insert(new, Motor { gears, ..Motor::new(kind, top) });
        self.drive(0.);
    }

    fn drive(&mut self, seconds: f64) {
        let (kind, top) = RIDES[self.ride];
        let top = f64::from(top);
        if self.alone {
            // All of its speeds, again and again.
            self.gas = if self.speed > top * 0.96 {
                0.
            } else if self.speed < top * 0.12 {
                1.
            } else {
                self.gas.round()
            };
            self.brake = self.gas == 0. && self.speed > top * 0.12 && self.speed < top * 0.5;
        }
        let is_on = self.motor().is_none_or(|motor| motor.on);
        let gas = if is_on { f64::from(self.gas) } else { 0. };
        let slows = if self.brake { 0.55 } else { 0.1 };
        let faster = gas * (1.02 - self.speed / top) * 0.55 - if gas < 0.05 || self.brake { slows } else { 0. };
        self.speed = (self.speed + faster * top * seconds).clamp(0., top);
        self.way += self.speed / RADIUS * seconds;
        let flies = match kind {
            "rotors" | "helicopter" => 0.9,
            "jet" | "thruster" => 0.7,
            _ => 0.,
        };
        let height = flies * (self.speed / top * 3.).min(1.);
        let skid = if self.brake && flies == 0. { (self.speed / top * 1.6).min(1.) } else { 0. };
        let place = Transform {
            position: vec3(real::sin(self.way) * RADIUS, height, real::cos(self.way) * RADIUS),
            rotation: Quat::from_axis_angle(Vec3::UP, self.way - FRAC_PI_2),
            ..Transform::default()
        };
        let Some(ride) = self.world.find(kind) else { return };
        self.world.insert(ride, place);
        if let Some(motor) = self.world.get_mut::<Motor>(ride) {
            (motor.gas, motor.skid) = (Some(gas as f32), skid as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loops(demo: &Demo) -> Vec<SoundSource> {
        let motor = demo.motor().expect("it has a motor");
        motor.loops.iter().map(|&entity| demo.world.get::<SoundSource>(entity).expect("a loop").clone()).collect()
    }

    /// The loops of the engine itself, without wheels and wind.
    fn own(demo: &Demo) -> Vec<SoundSource> {
        let kind = RIDES[demo.ride].0;
        loops(demo)
            .into_iter()
            .filter(|sound| sound.on && sound.file.trim_start_matches("engines/").starts_with(kind))
            .collect()
    }

    #[test]
    fn a_car_starts_shifts_and_goes_over_from_loop_to_loop() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        let (mut heard, mut most) = (Vec::new(), 0);
        for tick in 0..60 * 9 {
            play.send(Command::Gas(if tick < 10 { 0. } else { 1. })).step(1);
            let now = own(play.game());
            assert!(now.len() <= 2, "{now:?}");
            for sound in now {
                // Farther from the recording it would sound like another engine.
                assert!((0.65..1.55).contains(&sound.pitch), "{sound:?}");
                if !heard.contains(&sound.file) {
                    heard.push(sound.file);
                }
            }
            most = most.max(play.game().motor().unwrap().gear);
        }
        assert_eq!((heard.len(), most), (5, 5), "{heard:?}");
        assert_eq!(play.sounds().iter().filter(|sound| **sound == "gear").count(), 4);
        // It brakes and stands: down through the gears, and idle.
        play.send(Command::Brake(true)).send(Command::Gas(0.)).step(200);
        let motor = play.game().motor().unwrap().clone();
        assert_eq!((motor.gear, motor.speed < 0.1, motor.turns < 0.05), (1, true, true), "{motor:?}");
        play.send(Command::On(false)).step(60);
        assert!(loops(play.game()).iter().all(|sound| !sound.on));
        play.send(Command::On(true)).step(90);
        assert_eq!(own(play.game()).len(), 1);
        assert!(play.sounds().ends_with(&["car-stop", "car-start"]), "{:?}", play.sounds());
        play.check()
    }

    #[test]
    fn every_kind_is_heard_and_leaves_nothing_behind() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        let before = play.game().world.all::<SoundSource>().count();
        for (i, kind) in engines::kinds().enumerate() {
            assert_eq!(kind, RIDES[i].0);
            play.send(Command::Ride(i)).step(120);
            assert!(!own(play.game()).is_empty(), "{kind}");
            let all = play.game().world.all::<SoundSource>().count();
            assert!(all <= before + 8, "{kind}: {all}");
        }
        for name in ONCE {
            play.send(Command::Hear(name.into())).step(1);
        }
        play.check()
    }
}
