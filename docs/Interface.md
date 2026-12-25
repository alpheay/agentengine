# The calls of a game

One program that uses what most games need, for what you do not find in `kits start` (whole games to begin with), `kits`
(pieces) and `recipes`. The tests compile it, so take the lines that you need. `describe` lists the components and
commands of a game, [agentengine-ui](../crates/ui) has all widgets, [Sound.md](Sound.md) rooms and music,
[Player.md](Player.md) settings and keys. `critic`, `motion`, [`playtest`](Playtest.md) and [`tune`](Tuning.md) judge it.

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
    /// The most that this player ever had.
    best: u32,
}

#[derive(Clone, Reflect)]
enum Command {
    Walk { x: f64, y: f64 },
    Haunt,
    Menu(bool),
}

impl Game for State {
    const NAME: &str = "ghosts"; // Also of the folder with the saves.
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Ghosts".into();
        settings.bindings.action("haunt", ["space", "pad south"]).axis("right", ["a/d", "pad left x"]);
        settings.bindings.axis("up", ["s/w", "pad left y"]).label("up", "Down/Up"); // For `ui.keys()`.
        settings.tables.push(&TUNE);
        // `settings.theme` gives the interface other colors and pictures, and `settings.cursors` the pointer, which is a
        // sword over an enemy with `frame.cursor("sword")` in `draw`. `kits ui` has both.
    }
    fn types(types: &mut Types) {
        types.add::<Ghost>();
        // Files of a kind of your own: `types.files::<Curse>("curses")` reads `assets/curses/*.toml`, each one a `Curse`
        // that derives `Reflect`, and `world.files::<Curse>().get("fog")` has it. `describe curses` tells of them.
        // For levels in files of your own add `.scenes_in("levels")`: `start.scene` and `--scene` have their names.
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
        let best = start.kept("best").unwrap_or(0); // From an earlier game: `step.keep` and docs/Player.md.
        Ok(Self { world, random: start.random.clone(), score: 0, menu: false, best })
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
                    // In space also `step.decal(world, "scorch", at, normal, 1.5)` and `step.ground(world, at)`.
                    step.spawn(world, "coin", "", at); // `None` and a line in the log if it does not work.
                    step.rumble(0.5, 0.2); // Of the gamepad.
                    self.score += 1;
                    if self.score > self.best {
                        self.best = self.score;
                        step.keep("best", self.best); // For the player, in no saved game.
                    }
                    step.save("auto"); // And `step.load("auto")`: the whole state.
                }
                Command::Menu(open) => self.menu = *open,
            }
        }
        step.music("wind"); // A file, or a piece with layers for `step.heat(0.5)`: docs/Sound.md.
        // `step.physics2(world, &mut self.physics)` moves bodies, with the feature `physics-flat`.
        // A figure strikes with `animator.play_once_on("arms", "strike", 0.1)` and hits while `animator.is_in("hit")`.
        // `step.movement(world, hero, "strike")` tells whether it can. `trail = {}` beside the blade shows the strike.
        // `step.freeze(world, 4)` and the component `Flash` make a hit felt. `describe Animator` has the rest.
        // `step.start(seed, None)` gives a `Start`, to make another world. `step.log("text")`, `step.quit()`.
        // `step.fault(fault)` tells whoever makes the game that something is wrong, once.
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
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

    // A camera in space is a `rig` in the scene, which follows and stays out of walls. That the mouse turns it are two
    // lines: `describe Gaze`. `Eye::of(&self.world)` is where it looks from, and `step.shake(world, 0.5, at)` shakes it.

    /// On top of the entities. `frame.size` is about 1600 x 900, whatever the window has.
    fn draw(&self, frame: &mut Frame) {
        frame.text(&format!("Score {}", self.score), Vec2::new(24., 20.), 32., Color::WHITE);
        let middle = frame.size * 0.5;
        frame.write(fonts::TITLE, "Boo", middle, 60., Color::hex(0xffc857ff).with_alpha(0.5), Align::Center);
        frame.over().ring(Vec2::new(2., 0.), 0.5, 0.05, Color::WHITE); // In units of the flat world.
        // Where a place of the world is on the canvas, in space too.
        if let Some(at) = frame.at(Vec2::new(2., 1.)) {
            frame.write(fonts::TITLE, "Here", at, 24., Color::WHITE, Align::Center);
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        if !self.menu {
            // A place of the flat world that mouse, keys and gamepad can choose, without a look of its own.
            // In space it is `Eye::of(&self.world)?.project(place, ui.size())`, see the units below.
            let at = Flat::new(Vec2::ZERO, 9., ui.size()).to_canvas(Vec2::new(2., 0.));
            ui.at(at.x() - 32., at.y() - 32.).width(64).height(64);
            if ui.hotspot("grave").clicked() {
                send.push(Command::Haunt);
            }
            return;
        }
        let mut open = true;
        ui.modal("Pause", &mut open, |ui| {
            // The settings and keys of the player are kept for them, without a command. `describe profile`.
            ui.preferences(&[Preference::Volume, Preference::Music]);
            ui.max_height(240).scroll(|ui| ui.keys());
            // An image can be alive, here and on a canvas: `face:hero` is the face of an entity, `figure:hero` all of it
            // with what it wears, `face:hero#2b2118` the same before that color, `figure:hero@90` turned by so many degrees,
            // and `camera:mirror` what a camera sees:
            // `ui.width(96).image(&Image::new("face:hero", 192, 192))`, with `agentengine_game::canvas::Image`.
            // From anywhere, for example when another page opens: `ui.focus("pause/go-on")`.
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

## Three sizes of the same picture

| Who counts | Size | Where it is used |
| --- | --- | --- |
| The canvas | 1600 x 900, `Settings::canvas` | `draw`: `frame.size`, `frame.at(place)`, `frame.text`. `play.point_at`, `play.point` |
| The interface | 1280 x 720 and more | `ui`: `ui.size()`, `ui.at`, `.offset`, `.width`, the sizes of a theme, and the `rect` of a widget in `ui` |
| The picture | the pixels of the window, 1280 x 720 at first | The tool: `click X Y`, `input pointer`, `inspect --at` and the `rect` of `inspect` |

All begin at the upper left corner. In a window of another shape one side of the canvas is longer. The interface has as
many units as the window has pixels until that is larger than 1280 x 720, then it grows with the window, and a player can
want it larger too: ask `ui.size()`, never count with 1280. `frame.unit` is one unit of the interface on the canvas.

`ui.anchor(Anchor::TopLeft).offset(x, y)` begins inside the margin of the theme (24) and the safe area of the screen, as
all pages do. `ui.at(x, y)` begins at the corner of the window, so a widget over a cell of a board stands right in a
flat world and in space:

```rust,no_run
use agentengine_game::prelude::*;

/// Whether somebody has chosen the cell with this middle.
fn is_chosen(world: &World, ui: &mut Ui, middle: Vec3) -> bool {
    let Some(at) = Eye::of(world).and_then(|eye| eye.project(middle, ui.size())) else { return false };
    ui.at(at.x() - 32., at.y() - 32.).width(64).height(64);
    ui.hotspot(&format!("cell-{}-{}", middle.x(), middle.z())).clicked()
}
```

## A position of your own in a test

Only the program makes a `Start`. A test begins with `Play::<State>::new(1)` or a scene, and lays out the rest: write the
position as a scene in `assets/scenes` and use `Play::scene(1, "endgame")`, change one value with
`play.set("world/rook/health/now", 3)?`, or call a function of your own with `play.game_mut()`: `play.game_mut().lay_out(&[..])`.
A recording and `play.check()` begin after it.
