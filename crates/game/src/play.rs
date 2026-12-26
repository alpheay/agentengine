//! A game in a test: a player with exact fingers and good eyes.
use crate::controls::Controls;
use crate::game::{Game, Sound};
use crate::host::Host;
use crate::menu::act_of;
use crate::picture::Shot;
use crate::player::Preferences;
use crate::recording::Standing;
use crate::rumble::Rumble;
use crate::saves::{Saves, shared};
#[cfg(not(feature = "packaged"))]
use crate::session::Moment;
use crate::session::{Session, State};
use crate::view::Sight;
use agentengine_core::{Fault, Result, Tick, Vec2, Vec3};
use agentengine_reflect::{Reflect, Value, find, write};
use agentengine_sim::check;
use agentengine_ui::{Role, State as Seen, Widget};
use std::path::Path;

/// Drives a game without a window. Only [`shot`](Self::shot) needs a graphics card.
///
/// ```
/// # use agentengine_game::{Game, Play, Start, Step};
/// # use agentengine_core::Result;
/// # use agentengine_reflect::Reflect;
/// # #[derive(Clone, Reflect)]
/// # struct Counter { clicks: u32 }
/// # impl Game for Counter {
/// #     const NAME: &str = "counter";
/// #     type Command = ();
/// #     fn new(_: &mut Start) -> Result<Self> { Ok(Self { clicks: 0 }) }
/// #     fn step(&mut self, step: &mut Step<()>) { self.clicks += step.commands.len() as u32; }
/// #     fn controls(&self, input: &agentengine_game::Controls, send: &mut Vec<()>) {
/// #         if input.pressed("space") { send.push(()) }
/// #     }
/// # }
/// # fn main() -> Result<()> {
/// let mut play = Play::<Counter>::new(1)?;
/// play.press("space");
/// play.step(3);
/// assert_eq!(play.get("clicks")?, 1.);
/// play.check()?; // Everything so far gives the same again, also from a saved state.
/// # Ok(())
/// # }
/// ```
///
/// A test cannot make a [`Start`](crate::Start). For a position of its own it begins in a [`scene`](Self::scene), or
/// lays it out with [`set`](Self::set) and [`game_mut`](Self::game_mut), and a recording begins after that.
///
/// A panic of the game leaves the test with its own message.
pub struct Play<G: Game> {
    pub(crate) host: Host<G>,
    sounds: Vec<(Tick, Sound)>,
    rumbles: Vec<(Tick, Rumble)>,
}

impl<G: Game> Play<G> {
    pub fn new(seed: u64) -> Result<Self> {
        Self::start(seed, None, None)
    }
    /// One of [`Game::scenes`].
    pub fn scene(seed: u64, name: &str) -> Result<Self> {
        Self::start(seed, Some(name), None)
    }
    /// A game whose files are in this folder, see [`run_in`](crate::run_in).
    pub fn in_folder(folder: impl AsRef<Path>, seed: u64, scene: Option<&str>) -> Result<Self> {
        Self::start(seed, scene, Some(folder.as_ref()))
    }
    fn start(seed: u64, scene: Option<&str>, folder: Option<&Path>) -> Result<Self> {
        let root = match folder {
            Some(folder) => folder.to_owned(),
            // Cargo starts tests in the folder of their crate. The folder `kits` of the engine has several games in one,
            // the starting points, and lays the files of each together where only that one looks.
            None => {
                let here = std::env::current_dir()?;
                let own = here.join(".x").join("start").join(G::NAME);
                if own.join("assets").is_dir() { own } else { here }
            }
        };
        Self::at(root, seed, scene)
    }
    pub(crate) fn at(root: std::path::PathBuf, seed: u64, scene: Option<&str>) -> Result<Self> {
        crate::tuning::keep_apart();
        let mut session = Session::new(seed, scene, root)?;
        session.loud = true;
        session.saves = shared(Saves::memory());
        Ok(Self { host: Host::new(session), sounds: Vec::new(), rumbles: Vec::new() })
    }

    /// The game as it is now, to go [`back`](Self::back) to it. A search for a way through a level makes thousands.
    #[cfg(not(feature = "packaged"))]
    pub fn copy(&self) -> Moment<G> {
        self.host.session.moment()
    }
    /// Go on from there, with its tick and its keys. What was heard until now is forgotten.
    #[cfg(not(feature = "packaged"))]
    pub fn back(&mut self, copy: &Moment<G>) -> &mut Self {
        self.host.session.back_to(copy);
        self.host.menu = crate::menu::Menu::default();
        self.sounds.clear();
        self.rumbles.clear();
        self
    }

    /// Tap an action or a key: the next tick sees it, and it is up again after that. No tick passes here, that is what
    /// [`step`](Self::step) is for. In a script of the tool `press jump` has its tick in it, so `press` and `step(20)`
    /// here are `press jump; step 19` there. Nobody has to translate it: [`record`](Self::record) writes what was
    /// played.
    ///
    /// Panics if there is none of this name, like all methods here that name one.
    #[track_caller]
    pub fn press(&mut self, name: &str) -> &mut Self {
        self.key(name, true, Some(1))
    }
    /// Until [`release`](Self::release).
    #[track_caller]
    pub fn hold(&mut self, name: &str) -> &mut Self {
        self.key(name, true, None)
    }
    #[track_caller]
    pub fn release(&mut self, name: &str) -> &mut Self {
        self.key(name, false, None)
    }
    /// Move an axis until told otherwise, from -1 to 1.
    #[track_caller]
    pub fn axis(&mut self, name: &str, value: f64) -> &mut Self {
        self.expect(|c| c.push(name, Some(value)))
    }
    /// Put the pointer to a place of the canvas, see [`Frame::size`](crate::Frame::size): 1600 x 900 unless the game wants
    /// another. It is the only pointer: over a widget the interface has it and the game does not hear of it, as in a
    /// window. `press("mouse left")` is then a click there.
    #[track_caller]
    pub fn point(&mut self, x: f32, y: f32) -> &mut Self {
        if let Err(fault) = self.host.aim(Vec2::new(x, y)) {
            panic!("{fault}");
        }
        self
    }
    /// Put it on a place of the world, wherever that is in the picture: `play.point_at(board.place(cell))?`. In a flat world
    /// only `x` and `y` count.
    pub fn point_at(&mut self, place: impl Into<Vec3>) -> Result<&mut Self> {
        let at = self.host.session.on_canvas(place.into())?;
        self.host.aim(at)?;
        Ok(self)
    }
    /// Move the mouse by so many points, to the right and down. While the game has captured it, see
    /// [`Game::mouse`], that turns the view.
    #[track_caller]
    pub fn move_mouse(&mut self, x: f32, y: f32) -> &mut Self {
        if let Err(fault) = self.host.turn(Vec2::new(x, y)) {
            panic!("{fault}");
        }
        self
    }
    #[track_caller]
    fn key(&mut self, name: &str, down: bool, ticks: Option<u32>) -> &mut Self {
        if let Err(fault) = self.host.key(name, down, ticks) {
            panic!("{fault}");
        }
        self
    }
    #[track_caller]
    fn expect(&mut self, work: impl FnOnce(&mut crate::Controls) -> Result<()>) -> &mut Self {
        if let Err(fault) = work(&mut self.host.session.controls) {
            panic!("{fault}");
        }
        self
    }

    /// Click a widget of [`Game::ui`] by its path, such as `menu/play`. The next tick gets the commands.
    pub fn click(&mut self, path: &str) -> Result<&mut Self> {
        self.act(path, "click", ())
    }
    /// Do something else to a widget: `play.act("settings/volume", "set", 0.5)`, or `type`, `submit`, `scroll`,
    /// `hover`, `focus`, `press`, `release` and `drag_to`.
    pub fn act(&mut self, path: &str, act: &str, value: impl Into<Value>) -> Result<&mut Self> {
        self.host.act(path, act_of(act, &value.into())?)?;
        Ok(self)
    }
    /// All widgets as text, with their paths, values and what is wrong with them.
    pub fn ui(&mut self) -> Result<String> {
        self.host.describe_ui(self.host.size, true)?;
        self.host.menu.text("")
    }

    pub fn send(&mut self, command: G::Command) -> &mut Self {
        self.host.session.send(command);
        self
    }
    pub fn step(&mut self, ticks: u64) -> &mut Self {
        for _ in 0..ticks {
            self.host.step();
            let tick = self.host.session.tick;
            self.sounds.extend(self.host.session.sounds.drain(..).map(|cue| (tick, cue.sound)));
            self.rumbles.extend(self.host.session.rumbles.drain(..).map(|rumble| (tick, rumble)));
            self.host.session.stingers.clear();
        }
        self
    }
    /// Step until it is so. Returns after how many ticks, or a fault after `most` that names the line of the test.
    #[track_caller]
    pub fn until(&mut self, most: u64, is_so: impl Fn(&G) -> bool) -> Result<u64> {
        for tick in 0..=most {
            if is_so(self.game()) {
                return Ok(tick);
            }
            if tick < most {
                self.step(1);
            }
        }
        let place = std::panic::Location::caller();
        Err(Fault::new(format!("it did not happen within {most} ticks, now at tick {}", self.tick().0))
            .at(place.file(), place.line())
            .fix("look at the game there: `value` of a path, `ui` or `shot`"))
    }

    pub fn game(&self) -> &G {
        &self.host.session.state.game
    }
    /// To prepare something. A recording starts again after it.
    pub fn game_mut(&mut self) -> &mut G {
        self.host.session.edited();
        &mut self.host.session.state.game
    }
    pub fn tick(&self) -> Tick {
        self.host.session.tick
    }
    /// A part of the state as JSON, by its path: `world/player/transform/position`.
    pub fn value(&self, path: &str) -> Result<Value> {
        let mut found = find(self.game(), path)?;
        match found.len() {
            1 => Ok(found.remove(0).1),
            0 => Err(Fault::new(format!("there is nothing at `{path}`"))),
            n => Err(Fault::new(format!("`{path}` names {n} parts")).fix("use a path without `*`, or `find`")),
        }
    }
    /// A number of the state. `true` is 1.
    pub fn get(&self, path: &str) -> Result<f64> {
        let value = self.value(path)?;
        value
            .as_f64()
            .or_else(|| value.as_bool().map(|b| f64::from(u8::from(b))))
            .ok_or_else(|| Fault::new(format!("`{path}` is no number but {value}")).fix("use `value`"))
    }
    /// Change a part of the state.
    pub fn set(&mut self, path: &str, value: impl Into<Value>) -> Result<()> {
        let value: Value = value.into();
        write(&mut self.host.session.state.game, path, &value.to_string())?;
        self.host.session.edited();
        Ok(())
    }
    pub fn hash(&self) -> u64 {
        self.host.session.hash()
    }

    /// All that is wrong in the scene files and prefabs, and everything that they name and nobody has, such as a model, a
    /// graph, a material or a sound: what `agentengine check` tells. It makes each scene once, which takes a moment.
    pub fn mistakes(&self) -> Vec<Fault> {
        crate::absent::mistakes::<G>(self.host.session.base()).0
    }
    /// What `step.log` has told, and the faults, as text.
    pub fn log(&self) -> Vec<String> {
        let events = self.host.session.log(Tick(0)).into_iter().map(|(_, event)| event);
        let text = |event: Value| match (event["level"].as_str(), event["text"].as_str(), event.as_str()) {
            (Some(level), Some(text), _) => format!("{level}: {text}"),
            (_, _, Some(text)) => text.to_owned(),
            _ => event.to_string(),
        };
        events.filter(|event| event["level"] != "debug").map(text).collect()
    }
    /// The names of all sounds so far. Those that go on are in `inspect`.
    pub fn sounds(&self) -> Vec<&str> {
        self.sounds.iter().map(|(_, sound)| sound.name.as_str()).collect()
    }
    /// The same with their moments, places and volumes.
    pub fn heard(&self) -> &[(Tick, Sound)] {
        &self.sounds
    }

    /// Play on, and measure how everything moves meanwhile: whether the camera or a figure trembles between the pictures
    /// of a fast screen, whether feet slide, how a jump goes, and how soon a key is answered. See
    /// [`Motion`](crate::motion::Motion).
    pub fn motion(&mut self, act: impl FnOnce(&mut Self)) -> Result<crate::motion::Motion> {
        self.host.watch(crate::motion::Watching::default())?;
        act(self);
        self.host.watched()
    }
    /// Play on, and then tell what came of each input: whether the interface has taken it, which command came of it and
    /// what that has changed. See [`Trace`](crate::trace::Trace).
    #[cfg(not(feature = "packaged"))]
    pub fn trace(&mut self, act: impl FnOnce(&mut Self)) -> Result<crate::trace::Trace> {
        self.host.begin_trace();
        act(self);
        self.host.traced()
    }
    /// Play on, and then judge all of it: art, texts, sounds, animations, cameras, menus and times. See
    /// [`Critique`](crate::critic::Critique).
    pub fn critic(&mut self, act: impl FnOnce(&mut Self)) -> Result<crate::critic::Critique> {
        self.critic_of(&crate::critic::Part::ALL, act)
    }
    pub(crate) fn critic_of(
        &mut self,
        parts: &[crate::critic::Part],
        act: impl FnOnce(&mut Self),
    ) -> Result<crate::critic::Critique> {
        self.host.tape = Some(Box::new(crate::tape::Tape::new()));
        act(self);
        self.host.judge(parts)
    }
    /// Write a PNG with pictures of what was judged last, and a number at each place that has a flaw.
    pub fn critic_sheet(
        &mut self,
        critique: &crate::critic::Critique,
        file: impl AsRef<std::path::Path>,
    ) -> Result<()> {
        with_folder(&file)?;
        self.host.critic_sheet(critique, file.as_ref())
    }
    /// Measure how the game looks now against `assets/lookdev.toml`. See [`Lookdev`](crate::critic::Lookdev).
    #[cfg(not(feature = "packaged"))]
    pub fn lookdev(&mut self) -> Result<crate::critic::Lookdev> {
        self.host.lookdev(None)
    }
    /// Write the curves of it into a PNG, to look at them.
    pub fn plot(&mut self, motion: &crate::motion::Motion, file: impl AsRef<std::path::Path>) -> Result<()> {
        with_folder(&file)?;
        self.host.plot(motion, file.as_ref())
    }

    /// All [`Step::rumble`](crate::Step::rumble) so far, with their moments.
    pub fn rumbles(&self) -> &[(Tick, Rumble)] {
        &self.rumbles
    }

    /// What [`Step::keep`](crate::Step::keep) has kept for the player: `play.kept::<u32>("levels")?`.
    pub fn kept<T: Reflect>(&self, name: &str) -> Result<Option<T>> {
        self.host.session.state.kept.read(name)
    }
    /// The same player ends the game and starts it again: with [`keep`](Self::keep) before it, one who has come far.
    pub fn restart(&mut self) -> Result<&mut Self> {
        self.host.session.restart(None)?;
        Ok(self)
    }
    /// Let the player have kept this before.
    pub fn keep(&mut self, name: &str, value: impl Into<Value>) -> &mut Self {
        if let Err(fault) = self.host.session.change_player(&format!("kept/{name}"), &value.into()) {
            panic!("{fault}");
        }
        self
    }
    /// How the player wants it, with what the game says itself.
    pub fn preferences(&self) -> Preferences {
        self.host.session.preferences()
    }
    /// The keys, as [`Game::controls`] sees them.
    pub fn controls(&self) -> &Controls {
        &self.host.session.controls
    }

    /// The picture of the player as data: which entity is where, what hides it, and all texts. See the README.
    pub fn inspect(&mut self) -> Result<Value> {
        let size = self.host.size;
        self.host.inspect(&Shot::new(size), usize::MAX)
    }
    /// Whether this text can be read in the picture. A paragraph can break into lines anywhere.
    pub fn shows(&mut self, text: &str) -> Result<bool> {
        let seen = self.inspect()?;
        let texts = seen["texts"].as_array().cloned().unwrap_or_default();
        if texts.iter().any(|one| one["text"].as_str().is_some_and(|one| one.contains(text))) {
            return Ok(true);
        }
        self.host.describe_ui(self.host.size, true)?;
        let tree = self.host.menu.ui()?.tree();
        let read = |one: &Widget| one.role == Role::Label && !one.state.contains(&Seen::Hidden);
        Ok(tree.0.iter().any(|one| read(one) && one.text.contains(text)))
    }
    /// Write what the player sees as a PNG, to look at. `agentengine sheet "shots/*.png"` puts several on one.
    pub fn shot(&mut self, file: impl AsRef<Path>) -> Result<()> {
        self.shot_of(file, "game")
    }
    /// From a side, `iso`, `top` and so on, or near an entity.
    pub fn shot_of(&mut self, file: impl AsRef<Path>, view: &str) -> Result<()> {
        let sight = Sight::parse(&view.into(), self.host.session.world())?;
        let shot = Shot { sight, ..Shot::new(self.host.size) };
        with_folder(&file)?;
        self.host.take(&shot)?.write_png(file)
    }

    /// The numbers behind a picture: of what color its solid surfaces are, where they face, the light on them, how far
    /// away they are, and which entity each pixel shows.
    ///
    /// ```no_run
    /// # use agentengine_game::Asked;
    /// # fn lit<G: agentengine_game::Game>(play: &mut agentengine_game::Play<G>) -> agentengine_core::Result<()> {
    /// let seen = play.measure("game", Asked { light: true, ..Asked::default() })?;
    /// let middle = seen.values.light.len() / 2;
    /// assert!(seen.values.light[middle][1] > 0.1, "it is dark at {:?}", seen.place(middle));
    /// # Ok(())
    /// # }
    /// ```
    #[cfg(not(feature = "packaged"))]
    pub fn measure(&mut self, view: &str, asked: crate::Asked) -> Result<crate::Measured> {
        let sight = Sight::parse(&view.into(), self.host.session.world())?;
        self.host.values(&Shot { sight, ..Shot::new(self.host.size) }, asked)
    }

    /// Write what was played since the start as a recording. In `tests/` it is a test: `agentengine test` plays it, tells
    /// how it ends and fails when the game does anything else. An older file is replaced.
    ///
    /// ```no_run
    /// # fn way<G: agentengine_game::Game>() -> agentengine_core::Result<()> {
    /// let mut play = agentengine_game::Play::<G>::scene(1, "temple")?;
    /// play.hold("right").step(90).press("jump").step(40);
    /// play.record_win("tests/temple.replay")?; // Or `record`, wherever it ends.
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// What [`set`](Self::set), [`game_mut`](Self::game_mut) and `back` do is no command, so a recording begins after the
    /// last of them.
    pub fn record(&self, file: impl AsRef<Path>) -> Result<()> {
        let replay = self.host.session.recorded().filter(|replay| replay.until > replay.from);
        let replay = replay.ok_or_else(|| {
            Fault::new("nothing was played since the start or the last change of the state").fix("`step` first")
        })?;
        with_folder(&file)?;
        Ok(std::fs::write(file, replay.to_bytes())?)
    }
    /// The same for a game that is won now, and a fault for any other. [`Game::playtest`] has to say what won is. From then
    /// on `agentengine test` fails when this is not won any more.
    pub fn record_win(&self, file: impl AsRef<Path>) -> Result<()> {
        let now = self.tick().0;
        match Standing::of(self.game()) {
            Some(Standing::Won) => self.record(file),
            Some(Standing::Lost) => Err(Fault::new(format!("the game is lost at tick {now}"))),
            Some(Standing::Running) => {
                Err(Fault::new(format!("the game is not won at tick {now}"))
                    .fix("play on: `play.until(600, |game| ..)?`"))
            }
            None => Err(Fault::new("the game does not say when it is won")
                .fix("say it in `Game::playtest`: `bot.won(self.won)`, and `bot.lost(..)`")),
        }
    }

    /// Everything since the start gives the same result once more, and a saved state goes on in the same way.
    /// If this fails, the game has used something that is not in its state: a `static`, a clock, the order of a
    /// `HashMap`, or a field with `#[reflect(skip)]`.
    pub fn check(&mut self) -> Result<()> {
        let Some(replay) = self.host.session.recorded() else { return Ok(()) };
        let result = check::<State<G>>(&replay)?;
        if let Some(difference) = result.difference {
            return Err(Fault::new(format!(
                "the same commands gave another state between tick {} and {}",
                difference.agreed.unwrap_or(replay.from).0,
                difference.tick.0
            ))
            .fix("look for what is not part of the state: a static, a clock, a HashMap, a skipped field"));
        }
        let mut copy = self.host.session.copy()?;
        // One that was saved and loaded twice, and one that goes on.
        let mut same = self.host.session.saved()?;
        same = same.saved()?;
        for _ in 0..60 {
            copy.step();
            same.step();
        }
        if copy.hash() != same.hash() {
            return Err(Fault::new("a loaded state goes on in another way")
                .fix("look for a field with `#[reflect(skip)]` or `#[reflect(transient)]` that a step reads"));
        }
        Ok(())
    }
}

/// The folder of a picture is made, as the command line does it.
fn with_folder(file: &impl AsRef<Path>) -> Result<()> {
    file.as_ref().parent().map_or(Ok(()), |folder| Ok(std::fs::create_dir_all(folder)?))
}
