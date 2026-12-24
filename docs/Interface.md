# The calls of a game

One program that uses what most games need from the engine. The tests compile it, so it cannot be out of date. Take the
lines that you need. `agentengine describe` lists the components and commands of a game, and
[agentengine-ui](../crates/ui) has all widgets.

```rust,no_run
use agentengine_game::prelude::*;
use agentengine_game::{Flat, canvas::Align, fonts};

/// Numbers in a file. The running game takes a change over.
#[derive(Reflect)]
struct Tune {
    #[reflect(min = 0)]
    speed: f64,
}
static TUNE: Tuning<Tune> = Tuning::new("tune.toml", "speed = 6"); // include_str!("../tune.toml")

/// A component of your own. Scene files can use it as `ghost = { fear = 2 }`.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
struct Ghost {
    fear: f64,
}

/// Everything that the game knows. Agents see and set it by path: `score`, `world/hero/ghost/fear`.
#[derive(Clone, Reflect)]
struct State {
    world: World,
    random: Random,
    score: u32,
    menu: bool,
    volume: f32,
}

#[derive(Clone, Reflect)]
enum Command {
    Walk { x: f64, y: f64 },
    Haunt,
    Menu(bool),
    Volume(f32),
}

impl Game for State {
    const NAME: &str = "ghosts"; // Also of the folder with the saves.
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Ghosts".into();
        settings.bindings.action("haunt", ["space", "pad south"]).axis("right", ["a/d", "pad left x"]);
        settings.bindings.axis("up", ["s/w", "pad left y"]);
        settings.tables.push(&TUNE);
    }
    fn types(types: &mut Types) {
        types.add::<Ghost>();
    }
    /// Names for `--scene`, next to those of the files.
    fn scenes() -> Vec<String> {
        vec!["empty".into()]
    }

    fn new(start: &mut Start) -> Result<Self> {
        // `start.load("main")` makes the world from `assets/scenes/main.toml`, or from the scene that was asked for.
        let mut world = start.world();
        // A prefab, its name in this world, and what differs from the file.
        start.spawn(&mut world, "hero", "hero", json!({"at": [2, 0], "ghost": {"fear": 1}}))?;
        Ok(Self { world, random: start.random.clone(), score: 0, menu: false, volume: 1. })
    }

    /// 60 times a second, `step.seconds` each. Only here the state changes.
    fn step(&mut self, step: &mut Step<Command>) {
        let Self { world, random, .. } = self;
        for command in step.commands {
            match command {
                Command::Walk { x, y } => {
                    let way = Vec2::new(*x as f32, *y as f32) * (TUNE.speed * step.seconds);
                    world.each::<(&mut Transform2, &Ghost)>(|_, (place, _)| place.position += way);
                }
                Command::Haunt => {
                    let Some(hero) = world.find("hero") else { continue };
                    let at = world.get::<Transform2>(hero).map(|place| place.position).unwrap_or_default();
                    if let Some(ghost) = world.get_mut::<Ghost>(hero) {
                        ghost.fear += random.range(0.5, 1.);
                    }
                    step.sound("hit", at).pitch = 1.2; // At a `Vec2` or a `Vec3`, or `()` for everywhere.
                    step.effect(world, "sparks", at);
                    step.spawn(world, "coin", "", at); // `None` and a line in the log if it does not work.
                    self.score += 1;
                    step.save("auto"); // And `step.load("auto")`: the whole state.
                }
                Command::Menu(open) => self.menu = *open,
                Command::Volume(volume) => self.volume = *volume,
            }
        }
        // `step.physics2(world, &mut self.physics)` moves bodies, with the feature `physics-flat`.
        // `step.start(seed, None)` gives a `Start`, to make another world. `step.log("text")`, `step.quit()`.
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    /// For a page with settings. Steps, jumps, hits and music need no code: `describe sounds`, `describe sound`.
    fn preferences(&self) -> Preferences {
        Preferences { volume: self.volume, ..Preferences::default() }
    }

    /// What the player does becomes commands. The interface has taken its part before.
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        let way = input.vector("right", "up"); // `held`, `released`, `axis`, `wheel`, `pointer2` for a flat world.
        send.push(Command::Walk { x: way.x.into(), y: way.y.into() });
        if input.pressed("haunt") {
            send.push(Command::Haunt);
        }
        if input.pressed("escape") {
            send.push(Command::Menu(true));
        }
    }

    // A mouse that looks around needs `mouse`, `view` and a `View` in the state: `describe View` has the whole of it.

    /// On top of the entities. `frame.size` is about 1600 x 900, whatever the window has.
    fn draw(&self, frame: &mut Frame) {
        frame.text(&format!("Score {}", self.score), Vec2::new(24., 20.), 32., Color::WHITE);
        let middle = frame.size * 0.5;
        frame.write(fonts::TITLE, "Boo", middle, 60., Color::hex(0xffc857ff).with_alpha(0.5), Align::Center);
        frame.over().ring(Vec2::new(2., 0.), 0.5, 0.05, Color::WHITE); // In units of the flat world.
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        if !self.menu {
            // A place of the flat world that mouse, keys and gamepad can choose, without a look of its own.
            let at = Flat::new(Vec2::ZERO, 9., ui.size()).to_canvas(Vec2::new(2., 0.));
            ui.anchor(Anchor::TopLeft).offset(at.x(), at.y()).width(64).height(64);
            if ui.hotspot("grave").clicked() {
                send.push(Command::Haunt);
            }
            return;
        }
        let mut open = true;
        ui.modal("Pause", &mut open, |ui| {
            let mut volume = self.volume;
            if ui.slider("Volume", &mut volume, 0.0..=1.0).changed() {
                send.push(Command::Volume(volume));
            }
            if ui.primary().autofocus().button("Go on").clicked() {
                ui.close();
            }
        });
        if !open {
            send.push(Command::Menu(false));
        }
    }
}

/// `#[test]`, without a window. Saves stay in memory.
fn the_menu_opens() -> Result<()> {
    let mut play = Play::<State>::scene(1, "empty")?; // Or `new(1)`.
    play.press("space").step(1).hold("d").step(30);
    assert_eq!((play.game().score, play.get("score")?), (1, 1.));
    play.press("escape").step(1).act("pause/volume", "set", 0.5)?.click("pause/go-on")?.step(1);
    play.until(600, |game| !game.menu)?;
    assert!(play.shows("Score 1")?, "{}", play.ui()?);
    play.shot("menu.png")?;
    play.check() // No fault, and the same commands give the same state.
}

fn main() {
    agentengine_game::run::<State>();
}
```
