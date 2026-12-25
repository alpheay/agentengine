//! A place with things that make sounds: a click on one, or on a name at the side, lets it be heard. The demos of
//! several pieces share it. Each says in `super` which scene it is and which thing makes which sound.
use super::{EFFECTS, SCENE, THINGS};
use agentengine_game::math::{real, vec2};
use agentengine_game::prelude::*;
use std::f64::consts::TAU;

/// Something in the scene.
pub struct Thing {
    /// Things in a row with the same one stand together in the list.
    pub group: &'static str,
    /// Its entity, or one that it is a part of.
    pub entity: &'static str,
    /// How high above its place the sound is shown, in metres.
    pub top: f64,
    pub sounds: &'static [&'static str],
}

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub heard: Vec<Heard>,
    /// For each thing, how often it was touched. Its sounds take turns.
    pub touched: Vec<u32>,
    /// All sounds one after the other: the next one, and the seconds until then.
    pub tour: Option<u32>,
    pub wait: f64,
}

/// A sound that is shown.
#[derive(Clone, Reflect)]
pub struct Heard {
    pub name: String,
    pub thing: u32,
    /// Seconds since then.
    pub age: f64,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// The sound with this name.
    Hear(String),
    /// The next sound of a thing.
    Touch(u32),
    /// Begin to play all of them in a row, or stop that.
    Tour,
}

/// A list with fifty names needs a small one.
static THEME: Tuning<Theme> = Tuning::new(
    "board.toml",
    "text = { caption = 11, body = 12 }\nspace = { gap = 4, padding = 12, margin = 12, control = 23 }",
);
/// How long a sound is shown, in seconds.
const SHOWN: f64 = 1.1;
const GOLD: u32 = 0xf5b942ff;

fn sounds() -> impl Iterator<Item = (u32, &'static str)> {
    (0..).zip(THINGS).flat_map(|(i, thing)| thing.sounds.iter().map(move |sound| (i, *sound)))
}

impl Game for Demo {
    const NAME: &str = "board";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn settings(settings: &mut Settings) {
        settings.title = SCENE.into();
        settings.theme = Some(&THEME);
        settings.ui_sounds = false;
        settings.bindings.action("touch", ["mouse left"]);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self {
            world: start.load(SCENE)?,
            physics: Physics::new(),
            heard: Vec::new(),
            touched: vec![0; THINGS.len()],
            tour: None,
            wait: 0.,
        })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Hear(name) => {
                    if let Some((thing, _)) = sounds().find(|(_, sound)| sound == name) {
                        self.hear(step, thing, name);
                    }
                }
                Command::Touch(thing) => {
                    let Some(own) = THINGS.get(*thing as usize) else { continue };
                    let turn = &mut self.touched[*thing as usize];
                    let name = own.sounds[*turn as usize % own.sounds.len()];
                    *turn += 1;
                    self.hear(step, *thing, name);
                }
                Command::Tour => {
                    self.tour = if self.tour.is_some() { None } else { Some(0) };
                    self.wait = 0.;
                }
            }
        }
        if let Some(next) = self.tour {
            self.wait -= step.seconds;
            if self.wait <= 0. {
                self.tour = sounds().nth(next as usize).map(|(thing, name)| {
                    self.hear(step, thing, name);
                    next + 1
                });
                self.wait = 1.2;
            }
        }
        self.heard.iter_mut().for_each(|heard| heard.age += step.seconds);
        self.heard.retain(|heard| heard.age < SHOWN);
        for (i, thing) in (0..).zip(THINGS) {
            // It hops a little.
            let age = self.heard.iter().filter(|heard| heard.thing == i).map(|heard| heard.age * 5.).fold(1., f64::min);
            let Some(entity) = self.world.find(thing.entity) else { continue };
            if let Some(place) = self.world.get_mut::<Transform>(entity) {
                place.scale = Vec3::ONE * (1. + 0.32 * age * (1. - age));
            }
        }
        step.physics(&mut self.world, &mut self.physics);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if !input.pressed("touch") {
            return;
        }
        let mut above = input.hit(&self.physics).map(|hit| hit.entity);
        while let Some(entity) = above {
            let is_it = |thing: &Thing| self.world.find(thing.entity) == Some(entity);
            if let Some(thing) = THINGS.iter().position(is_it) {
                send.push(Command::Touch(thing as u32));
                return;
            }
            above = self.world.parent(entity);
        }
    }

    fn draw(&self, frame: &mut Frame) {
        for heard in &self.heard {
            let thing = &THINGS[heard.thing as usize];
            let Some(entity) = self.world.find(thing.entity) else { continue };
            let middle = frame.place(entity).origin + Vec3::UP * (thing.top * 0.55);
            let (Some(at), Some(above)) = (frame.at(middle), frame.at(middle + Vec3::UP * (thing.top * 0.45 + 0.25)))
            else {
                continue;
            };
            let left = 1. - heard.age / SHOWN;
            for wave in 0..3 {
                let age = heard.age - 0.12 * f64::from(wave);
                if age > 0. {
                    ring(frame, at, 24. + 150. * age, 5. * left as f32, Color::hex(GOLD).with_alpha(left * 0.9));
                }
            }
            let half = f64::from(frame.text_width(&heard.name, 20.)) * 0.5 + 12.;
            let pill = Rect2::new(above - vec2(half, 34.), vec2(half * 2., 30.));
            frame.rounded(pill, 15., Color::hex(GOLD));
            frame.text_centered(&heard.name, above - vec2(0., 31.), 20., Color::hex(0x10141bff));
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        ui.anchor(Anchor::Right).width(334).id("sounds").panel(|ui| {
            let mut from = 0;
            while from < THINGS.len() {
                let group = THINGS[from].group;
                let many = THINGS[from..].iter().take_while(|thing| thing.group == group).count();
                ui.caption(group);
                ui.wrap().row(|ui| {
                    for name in THINGS[from..from + many].iter().flat_map(|thing| thing.sounds) {
                        let is_heard = self.heard.iter().any(|heard| heard.name == *name);
                        if ui.selected(is_heard).button(name).clicked() {
                            send.push(Command::Hear((*name).into()));
                        }
                    }
                });
                from += many;
            }
            if ui.primary().button(if self.tour.is_some() { "Stop" } else { "All in a row" }).clicked() {
                send.push(Command::Tour);
            }
        });
    }
}

impl Demo {
    fn hear(&mut self, step: &mut Step<Command>, thing: u32, name: &str) {
        let own = &THINGS[thing as usize];
        let Some(entity) = self.world.find(own.entity) else { return };
        let at = self.world.global(entity).origin + Vec3::UP * (own.top * 0.55);
        step.sound(name, at).range = Some(200.);
        if let Some((_, effect)) = EFFECTS.iter().find(|(sound, _)| *sound == name) {
            step.effect(&mut self.world, effect, at);
        }
        self.heard.push(Heard { name: name.into(), thing, age: 0. });
    }
}

fn ring(frame: &mut Frame, middle: Vec2, radius: f64, width: f32, color: Color) {
    let at = |i: u32| {
        let turn = TAU * f64::from(i) / 40.;
        middle + vec2(real::cos(turn), real::sin(turn)) * radius
    };
    (0..40).for_each(|i| frame.line(at(i), at(i + 1), width, color));
}

/// Every sound of the piece is on a thing that is in the scene, and is heard from there.
#[test]
fn every_sound_has_its_thing() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    for thing in THINGS {
        assert!(play.game().world.find(thing.entity).is_some(), "there is no `{}`", thing.entity);
    }
    for (_, sound) in sounds() {
        play.send(Command::Hear(sound.into())).step(2);
    }
    assert_eq!(play.sounds(), sounds().map(|(_, sound)| sound).collect::<Vec<_>>());
    // All files of the piece are on the board.
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SCENE).join("assets/sounds");
    let mut files = Vec::new();
    let mut folders = vec![folder];
    while let Some(folder) = folders.pop() {
        for item in std::fs::read_dir(folder).expect("the folder of the sounds").flatten() {
            match item.path() {
                path if path.is_dir() => folders.push(path),
                path => files.push(path.file_stem().unwrap_or_default().to_string_lossy().into_owned()),
            }
        }
    }
    for file in files {
        let name = file.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('-');
        assert!(sounds().any(|(_, sound)| sound == name), "`{name}` is on no thing");
    }
    play.check()
}
