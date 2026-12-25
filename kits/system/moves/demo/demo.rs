//! Somebody who shows everything it can do, one after the other.
use crate::kit::moves;
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;

const NAMES: [&str; 8] = ["wave", "fly_away", "punch", "cheer", "kick", "dance", "roll", "drink"];

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// What it did last, and what it was asked for.
    pub shown: Vec<(String, bool)>,
}

impl Game for Demo {
    const NAME: &str = "moves";
    type Command = ();

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("system/moves")?, physics: Physics::default(), shown: Vec::new() })
    }

    fn step(&mut self, step: &mut Step<()>) {
        step.physics(&mut self.world, &mut self.physics);
        let Some(hero) = self.world.find("hero") else { return };
        if step.tick.0 % 150 == 30 {
            let name = NAMES[(step.tick.0 / 150) as usize % NAMES.len()];
            let done = moves::play(&mut self.world, step, hero, &[name], 0.15).is_some();
            self.shown.push((name.into(), done));
        }
    }

    fn draw(&self, frame: &mut Frame) {
        let Some((name, done)) = self.shown.last() else { return };
        let (text, color) =
            if *done { (name.clone(), 0xfff4e0ff) } else { (format!("{name}: not in this graph"), 0xffb9a0ff) };
        let at = Vec2::new(frame.size.x * 0.5, frame.size.y * 0.88);
        let size = Vec2::new(420., 52.);
        frame.rounded(Rect2::new(at - Vec2::new(size.x * 0.5, 10.), size), 10., Color::hex(0x14100cb0));
        frame.text_centered(&text, at, 26., Color::hex(color));
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

#[test]
fn it_plays_what_the_graph_has_and_leaves_out_the_rest() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.step(32);
    let hero = play.game().world.find("hero").unwrap();
    assert!(moves::shows(&play.game().world, hero, "wave"));
    play.step(150);
    // Nobody flies away, and it stands as before instead of falling into a pose without a clip.
    assert_eq!(play.game().shown[1], ("fly_away".into(), false));
    assert_eq!(play.game().world.get::<Animator>(hero).unwrap().state, "ground");
    play.step(150);
    assert!(play.game().shown[2].1);
    play.check()
}
