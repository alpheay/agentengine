//! Plays the music of a piece: a slider for `heat`, what is heard of each layer, the beat, and the stingers. The demos
//! of all music share it. Each says in `super` which scene it is and which pieces it has.
use super::{SCENE, TRACKS};
use agentengine_game::math::{vec2, vec3};
use agentengine_game::prelude::*;
use std::collections::BTreeMap;

static THEME: Tuning<Theme> = Tuning::new(
    "player.toml",
    "text = { caption = 12, body = 15 }\nspace = { gap = 8, padding = 18, margin = 18, control = 32 }",
);
/// Seconds in which the heat goes up, and down again, if nobody moves it.
const RISE: f64 = 24.;
const GOLD: u32 = 0xf5b942ff;

/// What the engine reads from `assets/music/<name>.toml`, for what is shown here.
#[derive(Clone, Reflect)]
#[reflect(default)]
pub struct Track {
    pub tempo: f32,
    pub beats: u32,
    pub volume: f32,
    pub fade: f32,
    pub duck: f32,
    pub layers: BTreeMap<String, Layer>,
    pub stingers: BTreeMap<String, String>,
}

#[derive(Clone, Default, Reflect)]
#[reflect(default)]
pub struct Layer {
    pub file: String,
    pub heat: Vec<f32>,
}

impl Default for Track {
    fn default() -> Self {
        let (layers, stingers) = Default::default();
        Self { tempo: 100., beats: 4, volume: 1., fade: 1., duck: 0., layers, stingers }
    }
}

impl Layer {
    /// How much of it is heard with this heat.
    fn at(&self, heat: f32) -> f32 {
        let rise = |from: f32, to: f32| if to > from { ((heat - from) / (to - from)).clamp(0., 1.) } else { 1. };
        match self.heat[..] {
            [from, full] => rise(from, full),
            [from, full, last, gone] => rise(from, full).min(1. - rise(last, gone)),
            _ => 1.,
        }
    }
}

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    /// One of [`TRACKS`].
    pub track: usize,
    pub heat: f32,
    /// The heat goes up and down by itself.
    pub alone: bool,
    /// Seconds since the piece began.
    pub time: f64,
    pub last: Option<String>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Track(usize),
    Heat(f32),
    Alone(bool),
    Sting(String),
}

impl Demo {
    fn score(&self) -> &'static Track {
        TRACKS[self.track].1.get()
    }
    fn has_heat(&self) -> bool {
        self.score().layers.len() > 1
    }
    /// How many beats are over, and how much of this one.
    fn beat(&self) -> (u64, f64) {
        let beats = self.time * f64::from(self.score().tempo) / 60.;
        (beats as u64, beats - beats.floor())
    }
}

impl Game for Demo {
    const NAME: &str = "music";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn settings(settings: &mut Settings) {
        settings.title = SCENE.into();
        settings.theme = Some(&THEME);
        settings.ui_sounds = false;
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load(SCENE)?, track: 0, heat: 0., alone: true, time: 0., last: None })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Track(track) if *track < TRACKS.len() && *track != self.track => {
                    (self.track, self.time, self.last) = (*track, 0., None);
                }
                Command::Track(_) => {}
                Command::Heat(heat) => (self.heat, self.alone) = (heat.clamp(0., 1.), false),
                Command::Alone(alone) => self.alone = *alone,
                Command::Sting(name) => {
                    step.stinger(name);
                    self.last = Some(name.clone());
                }
            }
        }
        self.time += step.seconds;
        if self.alone && self.has_heat() {
            // As a triangle, with a rest below and above.
            let part = (self.time / RISE).fract() * 2.;
            self.heat = ((if part < 1. { part } else { 2. - part }) * 1.3 - 0.15).clamp(0., 1.) as f32;
        }
        let music = self.world.first::<Music>().map(|(entity, _)| entity);
        if let Some(music) = music.and_then(|entity| self.world.get_mut::<Music>(entity)) {
            (music.name, music.heat) = (TRACKS[self.track].0.into(), self.heat);
        }
        // What is called `hop-..` in the scene moves with the beat, on the first of a bar the most.
        let (beat, part) = self.beat();
        let much = if beat % u64::from(self.score().beats.max(1)) == 0 { 0.16 } else { 0.08 };
        let much = much * (1. - part) * (1. - part);
        for i in 1.. {
            let Some(hop) = self.world.find(&format!("hop-{i}")) else { break };
            if let Some(place) = self.world.get_mut::<Transform>(hop) {
                place.scale = vec3(1. - much * 0.4, 1. + much, 1. - much * 0.4);
            }
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let score = self.score();
        ui.anchor(Anchor::Bottom).width(900).id("player").panel(|ui| {
            ui.row(|ui| {
                for (i, (name, _)) in TRACKS.iter().enumerate() {
                    if ui.selected(i == self.track).button(name).clicked() {
                        send.push(Command::Track(i));
                    }
                }
                ui.fill().row(|_| {});
                for name in score.stingers.keys() {
                    if ui.selected(self.last.as_ref() == Some(name)).button(name).clicked() {
                        send.push(Command::Sting(name.clone()));
                    }
                }
            });
            if !self.has_heat() {
                return;
            }
            let mut heat = self.heat;
            if ui.slider("Heat", &mut heat, 0.0..=1.).changed() {
                send.push(Command::Heat(heat));
            }
            let mut layers: Vec<_> = score.layers.iter().collect();
            layers.sort_by(|a, b| a.1.heat[0].total_cmp(&b.1.heat[0]).then(a.1.heat[1].total_cmp(&b.1.heat[1])));
            ui.row(|ui| {
                for (name, layer) in layers {
                    ui.fill().column(|ui| {
                        ui.caption(name);
                        ui.fill().progress(name, layer.at(self.heat));
                    });
                }
                let mut alone = self.alone;
                if ui.toggle("By itself", &mut alone).changed() {
                    send.push(Command::Alone(alone));
                }
            });
        });
    }

    fn draw(&self, frame: &mut Frame) {
        let score = self.score();
        let (beat, part) = self.beat();
        let beats = u64::from(score.beats);
        let from = 800. - 26. * (beats as f64 - 1.);
        for i in 0..beats {
            let at = vec2(from + 52. * i as f64, 48.);
            frame.circle(at, 15., Color::hex(0x141b21cc));
            if i == beat % beats {
                frame.circle(at, 15. - 5. * part as f32, Color::hex(GOLD).with_alpha(1. - part * 0.6));
            }
        }
    }
}

/// The scene plays the music, all its layers are heard at some heat, and at each heat something is heard.
#[test]
fn heat_brings_all_layers() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    for (i, (name, score)) in TRACKS.iter().enumerate() {
        play.send(Command::Track(i)).step(1);
        assert_eq!(play.game().world.first::<Music>().map(|(_, music)| music.name.clone()).as_deref(), Some(*name));
        let layers = &score.get().layers;
        for heat in 0..=20 {
            let all: f32 = layers.values().map(|layer| layer.at(heat as f32 / 20.)).sum();
            assert!(all > 0.9, "{name}: {all} at a heat of {}", heat as f32 / 20.);
        }
        assert!(layers.values().all(|layer| (0..=20).any(|heat| layer.at(heat as f32 / 20.) == 1.)), "{name}");
        for stinger in score.get().stingers.keys() {
            play.send(Command::Sting(stinger.clone())).step(30);
        }
    }
    play.check()
}
