//! All pictures with their names, and a row of what they are good for.
use crate::kit::icons;
use agentengine_game::prelude::*;
use agentengine_game::ui::Align;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
}

const TINTS: [u32; 8] =
    [0xff6b6bff, 0x6bb8ffff, 0xffd166ff, 0x7ddf8aff, 0xc79bffff, 0xffa05cff, 0x6be3d8ff, 0xf4efe6ff];

impl Game for Demo {
    const NAME: &str = "icons";
    type Command = ();

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.world() })
    }
    fn step(&mut self, _: &mut Step<()>) {}
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn draw(&self, frame: &mut Frame) {
        frame.rect(Rect2::new(Vec2::ZERO, frame.size), Color::hex(0x20263aff));
    }

    fn ui(&self, ui: &mut Ui, _: &mut Vec<()>) {
        ui.anchor(Anchor::Center).align(Align::Center).gap(14).column(|ui| {
            ui.align(Align::Center).gap(12).row(|ui| {
                for (name, text, tint) in [
                    ("heart", "24", 0xff6b6bff),
                    ("shield", "12", 0x6bb8ffff),
                    ("sword", "7", 0xf4efe6ff),
                    ("bolt", "3", 0xffd166ff),
                    ("potion", "2", 0x7ddf8aff),
                    ("coin", "480", 0xffb84dff),
                    ("gem", "15", 0xc79bffff),
                ] {
                    ui.background(Color::hex(0x2d3550ff))
                        .radius(22)
                        .padding_xy(14, 5)
                        .align(Align::Center)
                        .gap(8)
                        .id(name)
                        .row(|ui| {
                            icons::show(ui, name, 30., Color::hex(tint));
                            ui.strong().text_size(20).label(text);
                        });
                }
            });
            ui.grid(15, |ui| {
                for (number, name) in icons::NAMES.iter().enumerate() {
                    ui.id(*name).width(72).align(Align::Center).gap(3).column(|ui| {
                        icons::show(ui, name, 44., Color::hex(TINTS[number * 5 % TINTS.len()]));
                        ui.text_size(11).caption(name);
                    });
                }
            });
        });
    }
}

#[test]
fn every_name_is_the_part_of_the_file_that_it_says() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.step(1);
    let mut frames = include_str!("../assets/sprites/icons.toml").lines().filter(|line| line.contains(" = ["));
    for (number, name) in icons::NAMES.iter().enumerate() {
        let (x, y) = (number % 10 * 96, number / 10 * 96);
        assert_eq!(frames.next(), Some(format!("{name} = [{x}, {y}, 96, 96]").as_str()));
    }
    assert_eq!(frames.next(), None);
    play.check()
}
