//! The game as an agent sees it through the socket.
use crate::closeup::Closeup;
use crate::describe::describe;
use crate::distance::between;
use crate::game::Game;
use crate::host::Host;
use crate::picture::{Shot, encode};
use crate::view::Sight;
use agentengine_core::{Fault, Result, Tick, Vec2};
use agentengine_platform::Input as Event;
use agentengine_reflect::{Reader, Reflect, Shapes, Value, find, meant, outline, write};
use agentengine_remote::{Brief, Compare, Input, Meant, Picture, RenderSide, SimSide};
use std::fs::File;
use std::time::{Duration, Instant};

/// Starts the game again as it was at first. A scene of the game can take the name.
const START: &str = "start";

impl<G: Game> SimSide for Host<G> {
    fn tick(&self) -> Tick {
        self.asked.set(Instant::now());
        self.session.tick
    }
    fn step(&mut self) {
        Host::step(self);
    }
    fn stopped(&self) -> Option<Fault> {
        self.session.broken.clone()
    }
    fn publish(&mut self) {
        self.session.edited();
    }
    fn hash(&self) -> u64 {
        self.session.hash()
    }
    fn state(&self, path: &str) -> Result<Vec<(String, Value)>> {
        let game = &self.session.state.game;
        between(game, path).unwrap_or_else(|| find(game, path))
    }
    fn brief(&self, path: &str, depth: Option<usize>) -> Result<Brief> {
        if let Some(parts) = between(&self.session.state.game, path) {
            return Ok(Brief { parts: parts?, defaults: 0, memory: Vec::new() });
        }
        let (parts, left) = crate::brief::brief(&self.session.state.game, path, depth)?;
        Ok(Brief { parts, defaults: left.defaults, memory: left.memory })
    }
    fn outline(&self, path: &str, depth: usize) -> Result<Vec<(String, Value)>> {
        let game = &self.session.state.game;
        between(game, path).unwrap_or_else(|| outline(game, path, depth))
    }
    fn meant(&self, path: &str, compare: Compare, text: &str) -> Result<Meant> {
        // A distance is a number.
        if agentengine_remote::distance(path).is_some() {
            return Ok(Meant { text: text.to_owned(), variant: false });
        }
        let name = meant(&self.session.state.game, path, text, compare == Compare::In)?;
        Ok(Meant { variant: name.is_some(), text: name.unwrap_or_else(|| text.to_owned()) })
    }
    fn describe(&self, about: &str) -> Result<String> {
        describe::<G>(self.session.base(), about)
    }
    fn save(&self) -> Result<Vec<u8>> {
        Ok(self.session.save())
    }
    fn load(&mut self, state: &[u8]) -> Result<()> {
        self.session.load(state)
    }
    fn set(&mut self, path: &str, text: &str) -> Result<()> {
        write(&mut self.session.state.game, path, text)
    }
    fn send(&mut self, command: &Value) -> Result<()> {
        let mut reader = Reader::strict();
        // `send take crate-3` is what somebody writes who does not know its id.
        if let Some(world) = self.session.state.game.world() {
            reader = reader.give(world.names());
        }
        let made = G::Command::from_value(command, &mut reader);
        let problem = reader.finish().err();
        match (made, problem) {
            (Some(command), None) => {
                self.session.send(command);
                Ok(())
            }
            (_, problem) => {
                let mut shapes = Shapes::default();
                let shape = G::Command::describe(&mut shapes);
                let examples = crate::describe::examples(&shape, &shapes);
                let examples = examples.iter().map(Value::to_string).collect::<Vec<_>>().join(" or ");
                let fault = problem.unwrap_or_else(|| Fault::new("this is no command"));
                let fix = match (fault.fix.is_empty(), examples.is_empty()) {
                    (_, true) => "this game has no commands; press keys, see the verb `controls`".into(),
                    (true, false) => format!("send for example {examples}"),
                    (false, false) => {
                        let end = if fault.fix.ends_with(['.', '?']) { "" } else { "." };
                        format!("{}{end} Examples: {examples}", fault.fix)
                    }
                };
                Err(fault.fix(fix))
            }
        }
    }
    fn record(&mut self) -> Result<()> {
        self.session.record()?;
        self.tune.recorded = None;
        Ok(())
    }
    fn astray(&self) -> Option<String> {
        self.tune.astray()
    }
    fn standing(&self) -> Value {
        let mut out = Value::Null;
        if let Some(course) = self.session.course() {
            course.tell(&mut out);
        }
        out
    }
    fn finish(&mut self) -> Result<Vec<u8>> {
        self.session.finish().map(|replay| replay.to_bytes())
    }
    fn log(&mut self, since: Tick) -> Vec<(Tick, Value)> {
        self.session.look_at_saves(true);
        self.session.log(since)
    }
    fn times(&self) -> Vec<Duration> {
        self.session.times()
    }
    fn scenarios(&self) -> Vec<String> {
        let mut all = self.session.base().names::<G>();
        if !all.iter().any(|name| name == START) {
            all.insert(0, START.into());
        }
        all
    }
    fn scenario(&mut self, name: &str) -> Result<()> {
        let own = self.session.base().names::<G>();
        if name == START && !own.iter().any(|own| own == name) {
            return self.session.restart(None);
        }
        self.session.restart(Some(name))
    }
    fn quit(&mut self) -> Result<()> {
        self.session.quit = true;
        Ok(())
    }
    fn other(&mut self, verb: &str, args: &Value) -> Option<Result<Value>> {
        Host::other(self, verb, args)
    }
}

impl<G: Game> RenderSide for Host<G> {
    fn tick(&self) -> Tick {
        self.asked.set(Instant::now());
        self.session.tick
    }
    fn shot(&mut self, file: &mut File, size: Option<[u32; 2]>) -> Result<()> {
        self.picture(file, &Picture { size, ..Picture::default() })
    }
    fn picture(&mut self, file: &mut File, picture: &Picture) -> Result<()> {
        let sight = Sight::parse_optional(picture.view.as_ref().unwrap_or(&Value::Null), self.session.world())?;
        let size = picture.size.unwrap_or(self.size);
        let fine = picture.fine.unwrap_or(1);
        let shot = Shot { sight, overlays: picture.overlays.clone(), fine, ..Shot::new(size) };
        let closeup = Closeup { around: picture.around.clone(), crop: picture.crop, zoom: picture.zoom };
        let shot = self.close_up(shot, &closeup)?;
        self.framed = None;
        encode(&self.take(&shot)?, file)
    }
    fn framed(&mut self) -> Value {
        self.framed.take().unwrap_or_default()
    }
    fn sheet(&mut self, file: &mut File, views: &[String]) -> Result<()> {
        encode(&Host::sheet(self, views)?, file)
    }
    fn reload(&mut self) -> Vec<Fault> {
        Host::reload(self)
    }
    fn frame(&self) -> Vec<(String, Duration)> {
        self.spent.clone()
    }
    fn input(&mut self, input: Input) -> Result<()> {
        match input {
            Input::Key { name, down } => self.key(&name, down, None).map(drop),
            Input::Button { name, down } => {
                // `left` alone is a key.
                let name = if name.contains(' ') { name } else { format!("mouse {name}") };
                self.key(&name, down, None).map(drop)
            }
            Input::Pointer { x, y } => self.pointer(Vec2::new(x as f32, y as f32)),
            Input::Motion { x, y } => self.turn(Vec2::new(x as f32, y as f32)),
            Input::Wheel { x, y } => {
                let delta = Vec2::new(x as f32, y as f32);
                if !self.event(agentengine_ui::Event::Wheel(delta))? {
                    self.session.controls.input(&Event::Wheel { delta, at: Vec2::ZERO });
                }
                Ok(())
            }
            Input::Text(text) => {
                if !self.event(agentengine_ui::Event::Text(text.clone()))? {
                    self.session.controls.input(&Event::Text(text));
                }
                Ok(())
            }
        }
    }
}
