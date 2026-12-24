//! A session with everything around it that can show it. The window, the socket and the tests share it.
use crate::alone::Alone;
use crate::game::Game;
use crate::inspect::inspect;
use crate::menu::{Menu, act_of};
use crate::picture::{Composed, Composer, Painter, Pixels, Shot, only_drawn};
use crate::session::Session;
use crate::sound::Ear;
use crate::view::{Sight, moment};
use agentengine_core::{Fault, Result, Vec2};
use agentengine_gpu::Gpu;
use agentengine_reflect::{Value, closest, json};
use std::cell::Cell;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Opening the graphics card takes longer than everything else together, so it happens beside it.
enum Graphics {
    Closed,
    Opening(JoinHandle<Result<Painter>>),
    Open(Box<Painter>),
}

pub struct Host<G: Game> {
    pub session: Session<G>,
    pub composer: Composer,
    pub menu: Menu,
    /// The session is a copy that looks into the future.
    ahead: bool,
    graphics: Graphics,
    /// Of the window, or of a picture that names no size.
    pub size: [u32; 2],
    /// From where the last picture for the player is heard.
    pub ear: Ear,
    /// How long the last picture took, on the processor and on the graphics card.
    pub spent: Vec<(String, Duration)>,
    /// When somebody last got an answer.
    pub asked: Cell<Instant>,
}

impl<G: Game> Host<G> {
    pub fn new(session: Session<G>) -> Self {
        let composer = Composer::new(session.base().library.clone());
        let size = session.settings.size;
        Self {
            session,
            composer,
            menu: Menu::default(),
            ahead: false,
            graphics: Graphics::Closed,
            size,
            ear: Ear::Nowhere,
            spent: Vec::new(),
            asked: Cell::new(Instant::now()),
        }
    }

    /// Begin to open the graphics card, and compile what the first picture will need.
    pub fn warm(&mut self) {
        let Graphics::Closed = self.graphics else { return };
        let (folder, fine) = (self.session.base().folder.clone(), self.session.settings.fine);
        let world = self.session.state.game.world();
        let flat = world.is_none_or(crate::plane::has_plane);
        let open = move || {
            let mut painter = Painter::new(Arc::new(Gpu::headless()?), &folder, fine)?;
            painter.warm(flat)?;
            Ok(painter)
        };
        if let Ok(thread) = std::thread::Builder::new().name("graphics".into()).spawn(open) {
            self.graphics = Graphics::Opening(thread);
        }
    }
    /// The one of a window.
    pub fn open(&mut self, gpu: Gpu) -> Result<()> {
        let painter = Painter::new(Arc::new(gpu), &self.session.base().folder, self.session.settings.fine)?;
        self.graphics = Graphics::Open(Box::new(painter));
        Ok(())
    }
    pub fn painter(&mut self) -> Result<&mut Painter> {
        if !matches!(self.graphics, Graphics::Open(_)) {
            match std::mem::replace(&mut self.graphics, Graphics::Closed) {
                Graphics::Opening(thread) => {
                    let failed = |_| Err(Fault::new("the graphics card could not be opened"));
                    self.graphics = Graphics::Open(Box::new(thread.join().unwrap_or_else(failed)?));
                }
                _ => self.open(Gpu::headless()?)?,
            }
        }
        match &mut self.graphics {
            Graphics::Open(painter) => Ok(painter),
            _ => Err(Fault::new("there is no graphics card")),
        }
    }
    /// Tell what went wrong with files, once.
    fn tell(&mut self, faults: Vec<Fault>) {
        for fault in faults {
            self.session.once(&fault);
        }
    }

    /// Describe the interface, so that it is as the state wants it. Returns the commands that came of it.
    pub fn describe_ui(&mut self, size: [u32; 2], still: bool) -> Result<Vec<Value>> {
        self.menu.frame(&mut self.session, self.composer.fonts()?, size, still, !self.ahead)
    }

    /// Everything of a picture that needs no graphics card.
    pub fn compose(&mut self, shot: &Shot) -> Result<Composed> {
        if let Sight::Alone(what) = &shot.sight {
            return Err(only_drawn(what));
        }
        if !self.ahead {
            self.session.look_at_files();
        }
        if shot.sight != Sight::Game {
            return self.composer.compose(&self.session, shot, None);
        }
        // A smaller picture shows the same interface, only smaller.
        let part = |i: usize| f64::from(self.size[i]) / f64::from(shot.size[i].max(1));
        let more = part(0).max(part(1));
        let size = shot.size.map(|side| (f64::from(side) * more).round() as u32);
        self.describe_ui(size, shot.exact)?;
        self.composer.compose(&self.session, shot, Some((&self.menu, size)))
    }

    /// Take a picture and bring it into main memory.
    pub fn take(&mut self, shot: &Shot) -> Result<Pixels> {
        if let Sight::Alone(what) = &shot.sight {
            let count = what.count() as u32;
            let (columns, rows) = (count.min(4), count.div_ceil(4));
            let size = [(shot.size[0] / columns).max(1), (shot.size[1] / rows).max(1)];
            self.session.look_at_files();
            return Pixels::contact_sheet(&self.alone(what, size)?, columns);
        }
        let began = Instant::now();
        let mut picture = self.compose(shot)?;
        let composed = began.elapsed();
        self.tell(std::mem::take(&mut picture.faults));
        if shot.sight == Sight::Game {
            (self.session.controls.eye, self.session.controls.flat) = (picture.eye, picture.flat);
        }
        self.painter()?;
        let Graphics::Open(painter) = &mut self.graphics else { return Err(Fault::new("there is no graphics card")) };
        let painted = painter.paint(picture, &mut self.composer, self.session.live(), false)?;
        let recorded = began.elapsed() - composed;
        let pixels = painter.read(&painted, shot.size)?;
        self.spent = vec![("compose (processor)".into(), composed), ("record (processor)".into(), recorded)];
        self.spent.extend(painter.times());
        let faults = self.composer.library.take_faults();
        self.tell(faults);
        Ok(pixels)
    }

    /// Draw another world than the one of the game.
    pub fn draw<T: Game>(&mut self, other: &Session<T>, shot: &Shot) -> Result<Pixels> {
        let mut picture = self.composer.compose(other, shot, None)?;
        self.tell(std::mem::take(&mut picture.faults));
        self.painter()?;
        let Graphics::Open(painter) = &mut self.graphics else { return Err(Fault::new("there is no graphics card")) };
        let painted = painter.paint(picture, &mut self.composer, other.live(), false)?;
        let pixels = painter.read(&painted, shot.size)?;
        let faults = self.composer.library.take_faults();
        self.tell(faults);
        Ok(pixels)
    }

    /// What a window would show, without drawing it. From here the player also hears, and points into the scene.
    pub fn prepare(&mut self, shot: &Shot) -> Result<Composed> {
        let mut picture = self.compose(shot)?;
        self.tell(std::mem::take(&mut picture.faults));
        (self.session.controls.eye, self.session.controls.flat) = (picture.eye, picture.flat);
        self.ear = picture.ear();
        Ok(picture)
    }

    /// Draw for a window, whose size this is, and leave the picture on the graphics card.
    pub fn show(&mut self, shot: &Shot) -> Result<wgpu::TextureView> {
        let picture = self.prepare(shot)?;
        self.painter()?;
        let Graphics::Open(painter) = &mut self.graphics else { return Err(Fault::new("there is no graphics card")) };
        let painted = painter.paint(picture, &mut self.composer, self.session.live(), true)?;
        self.spent = painter.latest().to_vec();
        painter.output(&painted)
    }

    /// Several views or moments side by side, each with its name.
    pub fn sheet(&mut self, views: &[String]) -> Result<Pixels> {
        let alone: Vec<_> = views.iter().map(|view| Alone::parse(view)).collect();
        let count = alone.iter().map(|view| view.as_ref().map_or(1, Alone::count)).sum();
        let columns = match count {
            0..=3 => count.max(1),
            _ if count > views.len() => 4,
            4 => 2,
            5..=9 => 3,
            _ => 4,
        };
        // Four large pictures side by side are as much as anybody can look at.
        let width = (1920 / columns).min(960) as u32;
        let height = (f64::from(width) * f64::from(self.size[1]) / f64::from(self.size[0].max(1))).round();
        let mut size = [width, (height as u32).max(1)];
        if alone.iter().all(Option::is_some) {
            // Nothing says that these are as wide as the window.
            size = [width.min(640); 2];
        }
        let mut jobs = Vec::new();
        for (i, name) in views.iter().enumerate() {
            if alone[i].is_some() {
                continue;
            }
            let (view, ticks) = moment(name);
            jobs.push((ticks.unwrap_or(0), i, view.to_owned()));
        }
        // From the present into the future, so that nothing is computed twice.
        jobs.sort();
        let mut cells = vec![Vec::new(); views.len()];
        let named = |i: usize, f: Fault| Fault { cause: format!("view `{}`: {}", views[i], f.cause), ..f };
        let mut ahead: Option<Session<G>> = None;
        for (ticks, i, view) in jobs {
            if ticks > 0 {
                if ahead.is_none() {
                    ahead = Some(self.session.copy()?);
                }
                if let Some(copy) = &mut ahead {
                    while copy.tick.0 < self.session.tick.0 + ticks && copy.broken.is_none() {
                        copy.step();
                    }
                    std::mem::swap(copy, &mut self.session);
                    self.ahead = true;
                }
            }
            let picture = Sight::parse(&Value::from(view), self.session.world()).and_then(|sight| {
                let shot = Shot { sight, caption: views[i].clone(), ..Shot::new(size) };
                self.take(&shot)
            });
            if ticks > 0
                && let Some(copy) = &mut ahead
            {
                std::mem::swap(copy, &mut self.session);
                self.ahead = false;
            }
            cells[i] = vec![picture.map_err(|f| named(i, f))?];
        }
        self.session.look_at_files();
        for (i, what) in alone.iter().enumerate() {
            if let Some(what) = what {
                cells[i] = self.alone(what, size).map_err(|f| named(i, f))?;
            }
        }
        Pixels::contact_sheet(&cells.into_iter().flatten().collect::<Vec<_>>(), columns as u32)
    }

    /// What is in a picture, without drawing it. In that of the player also what is heard there.
    pub fn inspect(&mut self, shot: &Shot, most: usize) -> Result<Value> {
        let picture = self.compose(shot)?;
        let session = &self.session;
        let mut seen = inspect(&mut self.composer, &picture, session.live(), &session.places, most);
        if shot.sight == Sight::Game {
            let loudness = session.state.game.preferences().loudness();
            let heard = session.now.list(session.world(), session.tick, &picture.ear(), loudness, most);
            if !heard.is_empty() {
                seen["sounds"] = heard.into();
            }
        }
        Ok(seen)
    }

    /// Read tables, shaders, models and pictures again.
    pub fn reload(&mut self) -> Vec<Fault> {
        let mut faults = self.session.files.read(true);
        self.session.read_bindings();
        self.composer.library.reload();
        if let Graphics::Open(painter) = &mut self.graphics
            && let Err(fault) = painter.reload(&self.composer.stage.scene)
        {
            faults.push(fault);
        }
        if let Some(world) = self.session.world() {
            self.composer.library.prepare(world);
        }
        faults.extend(self.session.problems(true));
        faults.extend(crate::effects::mistakes(&self.composer.library));
        faults.extend(self.composer.library.take_faults());
        faults
    }

    /// Of the window, or of the picture that an agent sees, to the canvas.
    pub fn to_canvas(&self, at: Vec2) -> Vec2 {
        at * (1. / crate::frame::scale(self.size, self.session.settings.canvas.into()))
    }

    /// The verbs that belong to games made with this crate. `None` if it is none of them.
    pub fn other(&mut self, verb: &str, args: &Value) -> Option<Result<Value>> {
        Some(match verb {
            "press" => self.press(args),
            "hold" => named(args, "hold", &["name"]).and_then(|name| self.key(name, true, None)),
            "release" => named(args, "release", &["name"]).and_then(|name| self.key(name, false, None)),
            "axis" => named(args, "axis", &["name", "value"]).and_then(|name| {
                let value = match &args["value"] {
                    Value::Null => None,
                    value => Some(value.as_f64().ok_or_else(|| Fault::new("`value` is no number from -1 to 1"))?),
                };
                self.session.controls.push(name, value).map(done)
            }),
            "point" => self.point(args),
            "controls" => Ok(self.session.controls.to_value()),
            "inspect" => self.look(args),
            "marks" => Ok(crate::brief::marks(&self.session.state.game, &self.session.base().types)),
            "particles" => self.particles(args),
            "ui" => self.tree(args),
            "act" => self.act_verb(args),
            "restart" => self.restart(args),
            _ => return self.scene_verb(verb, args),
        })
    }

    /// For one tick or some. The next `step` sees it.
    fn press(&mut self, args: &Value) -> Result<Value> {
        let name = named(args, "press", &["name", "ticks"])?;
        let ticks = whole(args, "ticks", 1)?;
        self.key(name, true, Some(ticks as u32))
    }

    /// Press or release an action or a key. The interface gets a key first, as in a window. An action goes to the
    /// game at once.
    pub fn key(&mut self, name: &str, down: bool, ticks: Option<u32>) -> Result<Value> {
        let is_action = self.session.controls.bindings().actions().contains_key(name);
        if !is_action && let Some(event) = Menu::named(name, down) {
            let mut commands = self.describe_ui(self.size, false)?;
            if self.menu.input(event) {
                commands.extend(self.describe_ui(self.size, false)?);
                if ticks.is_some()
                    && let Some(up) = Menu::named(name, false)
                {
                    self.menu.input(up);
                    commands.extend(self.describe_ui(self.size, false)?);
                }
                return Ok(json!({"used_by": "ui", "commands": commands}));
            }
        }
        match down {
            true => self.session.controls.hold(name, ticks).map(done),
            false => self.session.controls.release(name).map(done),
        }
    }

    /// Something for the interface that has no name. `true` if it was used there.
    pub fn event(&mut self, event: agentengine_ui::Event) -> Result<bool> {
        self.describe_ui(self.size, false)?;
        let used = self.menu.input(event);
        self.describe_ui(self.size, false)?;
        Ok(used)
    }

    /// Do something to a widget, as a player would. Returns the commands that came of it.
    pub fn act(&mut self, path: &str, act: agentengine_ui::Act) -> Result<Vec<Value>> {
        let mut commands = self.describe_ui(self.size, true)?;
        self.menu.ui()?.act(path, act)?;
        // A button that was pressed comes up again, and a row that was out of view is there.
        for _ in 0..2 {
            commands.extend(self.describe_ui(self.size, true)?);
            if let Some(fault) = self.menu.ui()?.take_refused().into_iter().next() {
                return Err(fault);
            }
        }
        Ok(commands)
    }

    fn act_verb(&mut self, args: &Value) -> Result<Value> {
        known(args, "act", &["path", "act", "value"])?;
        let path = args["path"].as_str().ok_or_else(|| {
            Fault::new("`act` needs the `path` of a widget")
                .fix("`ui` shows them, and {\"path\": \"menu/play\"} clicks one")
        })?;
        let act = act_of(args["act"].as_str().unwrap_or("click"), &args["value"])?;
        Ok(json!({"commands": self.act(path, act)?}))
    }

    fn tree(&mut self, args: &Value) -> Result<Value> {
        known(args, "ui", &["path"])?;
        self.describe_ui(self.size, true)?;
        self.menu.text(args["path"].as_str().unwrap_or_default()).map(Value::from)
    }

    fn point(&mut self, args: &Value) -> Result<Value> {
        known(args, "point", &["x", "y", "entity"])?;
        let at = match (args["x"].as_f64(), args["y"].as_f64(), args["entity"].as_str()) {
            (Some(x), Some(y), None) => Vec2::new(x as f32, y as f32),
            (None, None, Some(name)) => self.find(name)?,
            _ => return Err(Fault::new("`point` needs `x` and `y` in pixels, or an `entity`")),
        };
        self.pointer(at)?;
        Ok(json!([at.x.round() as i32, at.y.round() as i32]))
    }

    /// Move the pointer to a pixel.
    pub fn pointer(&mut self, at: Vec2) -> Result<()> {
        if !self.event(agentengine_ui::Event::Pointer(at))? {
            self.session.controls.point(self.to_canvas(at));
        }
        Ok(())
    }

    /// The middle of an entity in the picture of the player.
    fn find(&mut self, name: &str) -> Result<Vec2> {
        let seen = self.inspect(&Shot::new(self.size), usize::MAX)?;
        for list in ["entities", "hidden"] {
            let entry = seen[list].as_array().into_iter().flatten().find(|entry| entry["entity"] == name);
            if let Some(entry) = entry {
                let n = |v: &Value| v.as_f64().unwrap_or(0.);
                let (rect, at) = (&entry["rect"], &entry["at"]);
                let (x, y) = if at.is_array() {
                    (n(&at[0]), n(&at[1]))
                } else {
                    (n(&rect[0]) + n(&rect[2]) * 0.5, n(&rect[1]) + n(&rect[3]) * 0.5)
                };
                return Ok(Vec2::new(x as f32, y as f32));
            }
        }
        Err(Fault::new(format!("`{name}` is not in the picture")).fix("ask `inspect` for what is"))
    }

    /// What the particles do, from the graphics card. This takes a picture first.
    fn particles(&mut self, args: &Value) -> Result<Value> {
        known(args, "particles", &["view"])?;
        let sight = Sight::parse_optional(&args["view"], self.session.world())?;
        if let Sight::Alone(what) = &sight {
            return Err(only_drawn(what));
        }
        self.take(&Shot { sight, ..Shot::new(self.size) })?;
        let Graphics::Open(painter) = &mut self.graphics else { return Err(Fault::new("there is no graphics card")) };
        let Some(particles) = painter.effects.particles.as_mut() else { return Ok(json!([])) };
        let world = self.session.world();
        let number = |v: f64| crate::inspect::round(v, 3);
        let reports = particles.report(&painter.gpu)?.into_iter().map(|one| {
            let bounds =
                one.bounds.map(|all| [all.position, all.end()].map(|p| [number(p.x()), number(p.y()), number(p.z())]));
            let mut entry = json!({
                "entity": world.map(|world| world.label(one.entity)),
                "effect": one.effect,
                "emitter": one.emitter,
                "alive": one.alive,
                "spawned": one.spawned,
                "in_picture": one.in_picture,
                "share": number(one.coverage.into()),
                "overdraw": number(one.overdraw.into()),
                "bounds": bounds,
            });
            if let Some(warning) = one.warning {
                entry["warning"] = warning.into();
            }
            entry
        });
        Ok(reports.collect())
    }

    /// What lies at a pixel, from front to back.
    fn pick(&mut self, shot: &Shot, at: Vec2) -> Result<Value> {
        let picture = self.compose(shot)?;
        let live = self.session.live();
        let art = self.composer.library.art();
        let mut found = picture.plane(live, &art).map(|shot| crate::plane::pick(&shot, at)).unwrap_or_default();
        if let (Some(eye), Some(world)) = (&picture.eye, live.world) {
            found.extend(crate::inspect::pick(&self.composer.stage, world, eye, picture.size, at));
        }
        Ok(found.into())
    }

    fn look(&mut self, args: &Value) -> Result<Value> {
        known(args, "inspect", &["view", "size", "most", "at"])?;
        let size = match args["size"].as_array().map(Vec::as_slice) {
            Some([w, h]) => match (w.as_u64(), h.as_u64()) {
                (Some(w @ 1..=16_384), Some(h @ 1..=16_384)) => [w as u32, h as u32],
                _ => return Err(Fault::new("`size` is a list of two whole numbers")),
            },
            _ => self.size,
        };
        let most = whole(args, "most", 40)? as usize;
        let shot = Shot { sight: Sight::parse_optional(&args["view"], self.session.world())?, ..Shot::new(size) };
        match args["at"].as_array().map(|at| at.iter().filter_map(Value::as_f64).collect::<Vec<_>>()) {
            Some(at) if at.len() == 2 => self.pick(&shot, Vec2::new(at[0] as f32, at[1] as f32)),
            _ if !args["at"].is_null() => Err(Fault::new("`at` is no pixel").fix("use a list such as [640, 360]")),
            _ => self.inspect(&shot, most),
        }
    }

    fn restart(&mut self, args: &Value) -> Result<Value> {
        known(args, "restart", &["seed", "scene"])?;
        self.session.seed = whole(args, "seed", self.session.seed)?;
        self.session.restart(args["scene"].as_str()).map(done)
    }
}

fn done((): ()) -> Value {
    Value::Null
}

/// A misspelt argument would otherwise be ignored without a word.
pub fn known(args: &Value, verb: &str, names: &[&str]) -> Result<()> {
    let keys = args.as_object().into_iter().flatten().map(|(key, _)| key);
    match keys.into_iter().find(|key| !names.contains(&key.as_str())) {
        Some(key) => {
            Err(Fault::new(format!("`{verb}` has no argument `{key}`")).fix(closest(key, names.iter().copied())))
        }
        None => Ok(()),
    }
}

pub fn named<'a>(args: &'a Value, verb: &str, names: &[&str]) -> Result<&'a str> {
    known(args, verb, names)?;
    args["name"].as_str().ok_or_else(|| {
        let list = if verb.starts_with("scene") {
            "`scenes` lists them"
        } else {
            "`controls` lists them; a key such as `space` works too"
        };
        Fault::new(format!("`{verb}` needs a `name`")).fix(list)
    })
}

pub fn whole(args: &Value, key: &str, usual: u64) -> Result<u64> {
    match &args[key] {
        Value::Null => Ok(usual),
        value => value.as_u64().ok_or_else(|| Fault::new(format!("`{key}` is no whole number: {value}"))),
    }
}
