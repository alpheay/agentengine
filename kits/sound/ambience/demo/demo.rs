//! Fifteen places in a small world. Whoever walks there hears them: loops, echoes and single sounds.
use crate::kit::ambience::{self, Bed, NowAndThen};
use agentengine_game::math::vec2;
use agentengine_game::prelude::*;

static THEME: Tuning<Theme> = Tuning::new(
    "ambience.toml",
    "text = { caption = 12, body = 15 }\nspace = { gap = 7, padding = 18, margin = 18, control = 32 }",
);
const SINGLES: [&str; 13] =
    ["bird", "crow", "owl", "howl", "drip", "thunder", "creak", "gust", "chain", "pebbles", "bell", "beep", "steam"];

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// Where the figure goes.
    pub goal: Option<Entity>,
    /// Single sounds of the last moments: the name, where, and seconds since then.
    pub heard: Vec<(String, Vec3, f64)>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Walk to the place with this name.
    Go(String),
    /// Be there at once.
    Jump(String),
    Hear(String),
}

impl Game for Demo {
    const NAME: &str = "ambience";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn settings(settings: &mut Settings) {
        settings.title = "Places".into();
        settings.theme = Some(&THEME);
        settings.ui_sounds = false;
        settings.bindings.action("go", ["mouse left"]);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let world = start.load("sound/ambience")?;
        let goal = world.find("camp");
        Ok(Self { world, physics: Physics::new(), goal, heard: Vec::new() })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let Some(walker) = self.world.find("walker") else { return };
        for command in step.commands {
            match command {
                Command::Go(name) => self.goal = self.world.find(name),
                Command::Jump(name) => {
                    self.goal = self.world.find(name);
                    let there = self.goal.map(|goal| self.world.global(goal).origin + Vec3::BACK * 1.4);
                    if let (Some(there), Some(place)) = (there, self.world.get_mut::<Transform>(walker)) {
                        place.position = Vec3 { y: 0.05, ..there };
                    }
                }
                Command::Hear(name) => {
                    let at = self.world.global(walker).origin + Vec3::new(1.5, 1.5, -1.);
                    step.sound(name, at);
                    self.heard.push((name.clone(), at, 0.));
                }
            }
        }
        let at = self.world.global(walker).origin;
        let there = self.goal.map_or(at, |goal| self.world.global(goal).origin + Vec3::BACK * 1.4);
        let way = Vec3 { y: 0., ..there - at };
        if let Some(character) = self.world.get_mut::<Character>(walker) {
            character.walk = if way.length() > 0.15 { way.normalized() * 2.6 } else { Vec3::ZERO };
        }
        step.physics(&mut self.world, &mut self.physics);

        self.heard.iter_mut().for_each(|heard| heard.2 += step.seconds);
        self.heard.retain(|heard| heard.2 < 1.4);
        self.listen();
        ambience::step(&mut self.world, step);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if !input.pressed("go") {
            return;
        }
        let Some(ground) = input.ground(0.) else { return };
        let near = |(entity, _): &(Entity, &Bed)| {
            let off = self.world.global(*entity).origin - ground;
            off.x.abs() < 2.1 && off.z.abs() < 2.1
        };
        if let Some((place, _)) = self.world.all::<Bed>().find(near) {
            send.push(Command::Go(self.world.name(place).unwrap_or_default().into()));
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        ui.anchor(Anchor::Right).width(272).id("places").panel(|ui| {
            ui.caption("Where to");
            ui.wrap().row(|ui| {
                for (entity, _) in self.world.all::<Bed>() {
                    let name = self.world.name(entity).unwrap_or_default();
                    if ui.selected(self.goal == Some(entity)).button(name).clicked() {
                        send.push(Command::Go(name.into()));
                    }
                }
            });
            ui.caption("Once");
            ui.wrap().row(|ui| {
                for name in SINGLES {
                    if ui.button(name).clicked() {
                        send.push(Command::Hear(name.into()));
                    }
                }
            });
        });
    }

    fn draw(&self, frame: &mut Frame) {
        let (gold, dark, ink) = (Color::hex(0xf5b942ff), Color::hex(0x141b21e6), Color::hex(0x10141bff));
        // The loops that are heard, over their places.
        for (entity, bed) in self.world.all::<Bed>() {
            let heard = f64::from(bed.heard.unwrap_or_default());
            let place = frame.place(entity).origin + Vec3::BACK * 2.05;
            let (true, Some(at)) = (heard > 0.01, frame.at(place)) else { continue };
            let half = f64::from(frame.text_width(&bed.sound, 20.)) * 0.5 + 14.;
            frame.rounded(Rect2::new(at - vec2(half, 6.), vec2(half * 2., 42.)), 10., dark);
            frame.text_centered(&bed.sound, at - vec2(0., 4.), 20., Color::WHITE);
            let bar = Rect2::new(at + vec2(10. - half, 24.), vec2((half * 2. - 20.) * heard, 5.));
            frame.rounded(bar, 2., gold);
        }
        for (name, place, age) in &self.heard {
            let Some(at) = frame.at(*place) else { continue };
            let left = (1.4 - age).min(1.);
            let at = at - vec2(0., 30. * age);
            let half = f64::from(frame.text_width(name, 18.)) * 0.5 + 11.;
            frame.rounded(Rect2::new(at - vec2(half, 14.), vec2(half * 2., 28.)), 14., gold.with_alpha(left));
            frame.text_centered(name, at - vec2(0., 11.), 18., ink.with_alpha(left));
        }
    }
}

impl Demo {
    /// Notes which single sounds come in this tick, to show them.
    fn listen(&mut self) {
        for (entity, single) in self.world.all::<NowAndThen>() {
            if single.wait.is_some_and(|wait| wait <= 1. / 60.) {
                self.heard.push((single.sound.clone(), self.world.global(entity).origin + Vec3::UP * 1.6, 0.));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(demo: &Demo, place: &str) -> f32 {
        let bed = demo.world.find(place).and_then(|place| demo.world.get::<Bed>(place));
        bed.and_then(|bed| bed.heard).unwrap_or_default()
    }

    #[test]
    fn a_place_is_heard_inside_and_goes_softly() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.send(Command::Jump("cave".into())).step(120);
        assert_eq!((heard(play.game(), "cave"), heard(play.game(), "sea")), (1., 0.));
        play.send(Command::Jump("sea".into())).step(1);
        let mut before = heard(play.game(), "cave");
        while before > 0. {
            play.step(1);
            let now = heard(play.game(), "cave");
            assert!(before - now <= 1.01 / 60. / 1.2, "{before} {now}");
            before = now;
        }
        play.step(20);
        assert_eq!(heard(play.game(), "sea"), 1.);
        play.check()
    }

    #[test]
    fn single_sounds_come_by_chance_within_their_time_and_the_same_again() -> Result<()> {
        let heard = |seconds: u64| -> Result<Vec<(Tick, String)>> {
            let mut play = Play::<Demo>::new(1)?;
            play.step(seconds * 60).check()?;
            let all = play.heard().iter().filter(|(_, sound)| SINGLES.contains(&sound.name.as_str()));
            Ok(all.map(|(tick, sound)| (*tick, sound.name.clone())).collect())
        };
        let all = heard(60)?;
        assert_eq!(all, heard(60)?);
        // Every 2 to 6 seconds.
        let birds: Vec<u64> = all.iter().filter(|(_, name)| name == "bird").map(|(tick, _)| tick.0).collect();
        assert!((10..=30).contains(&birds.len()), "{birds:?}");
        assert!(birds.windows(2).all(|pair| (119..=361).contains(&(pair[1] - pair[0]))), "{birds:?}");
        Ok(())
    }

    /// Each prefab is a loop that is there, and some have an echo.
    #[test]
    fn a_prefab_makes_a_place() -> Result<()> {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sound/ambience/assets");
        for file in std::fs::read_dir(folder.join("prefabs")).expect("the folder of the prefabs").flatten() {
            let text = std::fs::read_to_string(file.path()).expect("a prefab");
            let name = text.split("file = \"").nth(1).and_then(|rest| rest.split('"').next()).expect("a sound");
            let is_there =
                ["", "-1"].iter().any(|end| folder.join(format!("sounds/ambience/{name}{end}.ogg")).exists());
            assert!(is_there, "{:?} plays `{name}`", file.path());
        }
        Ok(())
    }
}
