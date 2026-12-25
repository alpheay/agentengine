//! Three places, and a transition between them: buttons and the keys 1 to 4 choose how it looks.
use crate::kit::transition::{Cover, Transition};
use agentengine_game::prelude::*;

const PLACES: [&str; 3] = ["feel/transition", "feel/transition-cellar", "feel/transition-flat"];
const TITLES: [&str; 3] = ["The garden", "The cellar", "The meadow"];
const COVERS: [(&str, Cover); 4] = [
    ("Fade", Cover::Fade),
    ("Wipe", Cover::Wipe { angle: 20. }),
    ("Circle", Cover::Circle),
    ("Diamonds", Cover::Diamonds { across: 12 }),
];

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub transition: Transition,
    /// The place that is shown.
    pub place: usize,
    /// Covers the buttons too, which otherwise disappear at once.
    pub over: bool,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// To the next place: 0 fades, 1 wipes, 2 closes a circle and 3 grows diamonds.
    Go(usize),
}

impl Game for Demo {
    const NAME: &str = "transition";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Transition".into();
        let keys = &mut settings.bindings;
        keys.action("1", ["1"]).action("2", ["2"]).action("3", ["3", "space"]).action("4", ["4"]);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut transition = Transition::default();
        transition.reveal();
        Ok(Self { world: start.load(PLACES[0])?, transition, place: 0, over: false })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for Command::Go(look) in step.commands {
            if !self.transition.is_running() {
                self.transition.cover = COVERS[look % COVERS.len()].1;
                self.transition.title = TITLES[(self.place + 1) % PLACES.len()].into();
                self.transition.hold = 0.5;
                self.transition.start();
            }
        }
        if self.transition.step(step.seconds) {
            let next = (self.place + 1) % PLACES.len();
            let mut world = step.start(0, None).world();
            if step.load_scene(&mut world, PLACES[next]) {
                (self.world, self.place) = (world, next);
                step.cut_all();
            }
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend((0..COVERS.len()).filter(|i| input.pressed(&(i + 1).to_string())).map(Command::Go));
    }

    fn draw(&self, frame: &mut Frame) {
        let player = self.world.find("player");
        let at = player.and_then(|player| {
            let flat = self.world.get::<Transform2>(player).is_some();
            if flat { frame.at(frame.place2(player).position) } else { frame.at(frame.place(player).origin + Vec3::UP) }
        });
        if !self.over {
            self.transition.draw_around(frame, at);
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        if self.transition.is_running() && !self.over {
            return;
        }
        ui.anchor(Anchor::Bottom).id("looks").row(|ui| {
            for (i, (name, _)) in COVERS.iter().enumerate() {
                if ui.button(name).clicked() {
                    send.push(Command::Go(i));
                }
            }
        });
        if self.over {
            self.transition.cover(ui);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The place changes once, while every picture before and after it is covered.
    #[test]
    fn nobody_sees_the_change() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.until(120, |demo| !demo.transition.is_running())?;
        play.press("3").step(1);
        let mut changed = 0;
        while play.game().transition.is_running() {
            let before = play.game().clone();
            play.step(1);
            if play.game().place != before.place {
                changed += 1;
                // Pictures are drawn between these two ticks.
                assert!(before.transition.is_covered() && play.game().transition.is_covered());
            }
        }
        assert_eq!((changed, play.game().place), (1, 1));
        play.check()
    }

    #[test]
    fn it_can_turn_back_and_start_covered() {
        let mut one = Transition { close: 0.5, hold: 0., open: 1., ..Transition::default() };
        assert!(!one.step(0.1) && !one.is_running());
        one.start();
        let changes = (0..8).filter(|_| one.step(0.1)).count();
        assert_eq!(changes, 1);
        // A quarter is open again, so three quarters of the way are done.
        one.time = one.close + Tick::DT * 2. + 0.25;
        one.start();
        assert!((one.time - 0.375).abs() < 1e-9, "{}", one.time);
        assert_eq!((0..8).filter(|_| one.step(0.1)).count(), 1);
        // Everything is over within one long tick, and the change is still told.
        let mut two = Transition::default();
        two.start();
        assert!(two.step(60.) && !two.is_running() && !two.step(60.));
        two.reveal();
        assert!(two.is_covered() && (0..60).all(|_| !two.step(0.1)));
    }

    /// Every look hides all in the middle, and shows both on the way.
    #[test]
    fn every_look_covers_the_picture() -> Result<()> {
        let folder = std::env::temp_dir().join(format!("transition-{}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        for (look, over) in [(0, false), (1, false), (2, false), (3, false), (2, true)] {
            let mut play = Play::<Demo>::new(1)?;
            play.game_mut().over = over;
            play.until(120, |demo| !demo.transition.is_running())?;
            play.send(Command::Go(look)).step(1);
            play.game_mut().transition.title.clear();
            // How much of the picture has the colour that covers it.
            let covered = |play: &mut Play<Demo>| -> Result<f64> {
                let file = folder.join(format!("{look}.png"));
                play.shot(&file)?;
                let picture = image::open(&file).map_err(|e| Fault::new(e.to_string()))?.to_rgb8();
                let same =
                    picture.pixels().filter(|pixel| pixel.0.iter().zip([11, 14, 20]).all(|(a, b)| a.abs_diff(b) <= 2));
                Ok(same.count() as f64 / picture.pixels().len() as f64)
            };
            play.step(13);
            let half = covered(&mut play)?;
            play.until(60, |demo| demo.transition.is_covered())?;
            assert_eq!(covered(&mut play)?, 1., "{look}");
            assert!(if look == 0 { half < 0.1 } else { (0.1..0.9).contains(&half) }, "{look}: {half}");
        }
        std::fs::remove_dir_all(folder)?;
        Ok(())
    }
}
