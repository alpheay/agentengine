//! The start of a platformer: signs at whatever can be done, a row of hints, and a page to change the keys.
use crate::kit::platformer::{self, Wish};
use crate::kit::prompts::Prompts;
use agentengine_game::prelude::*;
use agentengine_game::ui::{Align, Length};
use agentengine_game::{Device, Gamepad};

static WOOD: Tuning<Theme> = Tuning::new("assets/ui/wood.toml", include_str!("../../adventure/assets/ui/wood.toml"));
const HINTS: Prompts = Prompts::new(44.);
/// What is written on the buttons, as the player can choose it. `None` asks the gamepad.
const SIGNS: [(&str, Option<Gamepad>); 4] = [
    ("As it is", None),
    ("A B X Y", Some(Gamepad::Letters)),
    ("Shapes", Some(Gamepad::Shapes)),
    ("B A Y X", Some(Gamepad::Swapped)),
];

const SIGN: &str = "Whoever stands here knows the way. Hold {right} to run, press {jump} over the water, {dash} for a wide jump, \
                    and {use} to talk.";

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics2,
    pub page: Page,
    /// Ticks for which the friend still speaks.
    pub talks: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Page {
    pub open: bool,
    /// One of [`SIGNS`].
    pub signs: usize,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Use,
    Page(Page),
}

impl Demo {
    fn at(&self, name: &str) -> Vec2 {
        let one = self.world.find(name).and_then(|one| self.world.get::<Transform2>(one));
        one.map_or(Vec2::ZERO, |place| place.position)
    }
    fn is_near(&self, place: Vec2, far: f64) -> bool {
        (self.at("hero") - place).length() < far
    }
    fn hints(&self) -> Prompts {
        Prompts { gamepad: SIGNS[self.page.signs].1, ..HINTS }
    }
}

impl Game for Demo {
    const NAME: &str = "prompts";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Which key was it?".into();
        settings.theme = Some(&WOOD);
        platformer::keys(&mut settings.bindings);
        settings.bindings.action("use", ["e", "pad west"]).label("use", "Talk");
        settings.bindings.action("page", ["escape", "pad start"]).label("page", "This page");
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let page = Page::default();
        Ok(Self { world: start.load("ui/prompts")?, physics: Physics2::new(), page, talks: 0 })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        self.talks = self.talks.saturating_sub(1);
        for command in step.commands {
            match command {
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Use if self.is_near(self.at("friend"), 2.2) => {
                    self.talks = 240;
                    let friend = self.world.find("friend").and_then(|one| self.world.get_mut::<SpriteAnimation>(one));
                    if let Some(friend) = friend {
                        friend.play("cheer");
                    }
                }
                Command::Use => {}
                Command::Page(page) => self.page = page.clone(),
            }
        }
        if self.talks == 1
            && let Some(friend) = self.world.find("friend").and_then(|one| self.world.get_mut::<SpriteAnimation>(one))
        {
            friend.play("idle");
        }
        let told = platformer::step(&mut self.world, step);
        platformer::show(&mut self.world, step, &told);
        step.physics2(&mut self.world, &mut self.physics);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.pressed("page") {
            send.push(Command::Page(Page { open: !self.page.open, ..self.page.clone() }));
        }
        if self.page.open {
            return;
        }
        send.extend(Wish::read(&self.world, input).map(Command::Move));
        send.extend(input.pressed("use").then_some(Command::Use));
    }

    fn draw(&self, frame: &mut Frame) {
        if self.page.open {
            return;
        }
        let hints = self.hints();
        // Whatever can be done here says so itself.
        if self.is_near(Vec2::new(10.5, 5.), 3.4) {
            hints.sign(frame, Vec2::new(10.5, 6.), "up", "Climb");
        }
        if self.is_near(Vec2::new(3.5, 4.), 2.) {
            hints.sign(frame, Vec2::new(3.5, 7.), "jump", "Hit it");
        }
        let friend = self.at("friend") + Vec2::new(0., 1.7);
        if self.talks > 0 {
            hints.sign(frame, friend, "jump+jump", "You can jump twice!");
        } else if self.is_near(self.at("friend"), 2.2) {
            hints.sign(frame, friend, "use", "Talk");
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let hints = self.hints();
        let mut page = self.page.clone();
        ui.hud(|ui| {
            ui.anchor(Anchor::Bottom).offset(0., 14.).padding_xy(20, 8).id("help").panel(|ui| {
                ui.gap(26).align(Align::Center).row(|ui| {
                    hints.hint(ui, "right+up", "Move");
                    hints.hint(ui, "jump", "Jump");
                    hints.hint(ui, "dash", "Dash");
                    hints.hint(ui, "page", "Keys");
                });
            });
        });
        // What a sign says when somebody reads it. In a small window it goes on in a second line.
        if self.is_near(Vec2::new(4.6, 3.), 1.4) && !self.page.open {
            ui.anchor(Anchor::Top).offset(0., 22.).padding_xy(26, 14).id("sign").panel(|ui| {
                Prompts { text: Some(24.), ..hints }.line(ui, SIGN);
            });
        }
        // Both columns beside each other, whatever the player holds.
        ui.max_width(900).modal("Your keys", &mut page.open, |ui| {
            ui.gap(26).row(|ui| {
                let small = Prompts { size: 38., ..hints };
                ui.gap(4).width(300).column(|ui| {
                    ui.gap(4).grid(3, |ui| {
                        for (name, does) in
                            [("right", "Run"), ("up", "Climb"), ("jump", "Jump"), ("dash", "Dash"), ("use", "Talk")]
                        {
                            ui.width(Length::Grow(1.)).height(38).align(Align::Center).row(|ui| ui.label(does));
                            for device in [Device::Keyboard, Device::Pad] {
                                Prompts { device: Some(device), ..small }.show(ui, name);
                            }
                        }
                    });
                    ui.divider();
                    let names = SIGNS.map(|(name, _)| name);
                    ui.dropdown("Gamepad", &mut page.signs, &names);
                });
                ui.width(520).max_height(476).scroll(|ui| ui.keys());
            });
            hints.line(ui, "Click a key and press another one. {page} goes on with the game.");
        });
        if page != self.page {
            send.push(Command::Page(page));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_follow_the_player_and_their_keys() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(5);
        let help = |play: &mut Play<Demo>| -> Result<String> { play.ui() };
        assert!(help(&mut play)?.contains("space canvas"), "{}", help(&mut play)?);
        play.press("pad west").step(2);
        let now = help(&mut play)?;
        assert!(now.contains("pad-a") && now.contains("stick-left") && !now.contains("space canvas"), "{now}");
        play.press("d").step(2);
        assert!(help(&mut play)?.contains("space canvas"));
        play.press("page").step(2);
        play.act("your-keys/keys/jump-key", "click", ())?.press("j").step(2);
        assert!(help(&mut play)?.contains("key-j"), "{}", help(&mut play)?);
        play.check()
    }

    /// All words of the sign are there, in two lines, and none is outside of it.
    #[test]
    fn a_long_line_goes_on_below() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(5);
        let all = play.ui()?;
        let sign = all
            .lines()
            .skip_while(|line| !line.trim_start().starts_with("sign "))
            .take_while(|line| !line.contains(" help "));
        let place = |line: &str| -> Option<[f32; 4]> {
            let (at, size) = line.rsplit_once('@')?.1.split_once(' ')?;
            let (x, y) = at.split_once(',')?;
            let (wide, high) = size.split_once('x')?;
            Some([x, y, wide, high].map(|number| number.trim().parse().unwrap()))
        };
        let places: Vec<_> = sign.filter_map(place).collect();
        let [x, y, wide, high] = places[0];
        assert!(places.len() > 20 && places.iter().all(|p| p[0] >= x && p[0] + p[2] <= x + wide + 1.), "{all}");
        let low = places.iter().filter(|p| p[1] > y + high * 0.5).count();
        assert!((2..places.len() - 2).contains(&low), "{low} of them are in the second line: {all}");
        Ok(())
    }

    #[test]
    fn an_axis_can_show_one_of_its_two_keys() {
        let grip = agentengine_game::Grip::default();
        let all = |name: &str| HINTS.signs(&grip, name).len();
        assert_eq!((all("a/d"), all("a/d>"), all("a/d<")), (2, 1, 1));
        assert_eq!(HINTS.signs(&grip, "a/d>"), HINTS.signs(&grip, "d"));
    }

    #[test]
    fn somebody_can_be_asked() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(20).press("use").step(2);
        assert_eq!(play.game().talks, 0, "too far away");
        play.axis("right", 1.).step(20).axis("right", 0.).step(5).press("use").step(2);
        assert!(play.game().talks > 200);
        play.check()
    }
}
