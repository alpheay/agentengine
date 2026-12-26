//! A session with everything around it that can show it. The window, the socket and the tests share it.
use crate::alone::Alone;
use crate::fine;
use crate::game::{Game, Mouse};
use crate::inspect::inspect;
use crate::menu::{Menu, act_of};
use crate::picture::{Composed, Composer, Painter, Pixels, Shot, only_drawn};
use crate::saves;
use crate::session::Session;
use crate::sound::{Ear, Now};
use crate::tune::{Panel, Tune};
use crate::view::{Sight, moment, orbits};
use agentengine_core::sheet::Grid;
use agentengine_core::{Fault, Result, Vec2};
use agentengine_gpu::Gpu;
#[cfg(not(feature = "packaged"))]
use agentengine_reflect::variant;
use agentengine_reflect::{Value, closest, json};
use std::cell::Cell;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Opening the graphics card takes longer than everything else together, so it happens beside it.
enum Graphics {
    /// The first picture opens it. That of a saved game is no reason: tests save too.
    Closed,
    /// The first picture opens it, whatever it is for.
    Later,
    /// Nobody gets a picture, see [`Host::without_card`].
    Never,
    Opening(JoinHandle<Result<Painter>>),
    Open(Box<Painter>),
}

pub struct Host<G: Game> {
    pub session: Session<G>,
    pub composer: Composer,
    pub menu: Menu,
    /// Values that a person or an agent tries out, and the panel with their sliders.
    pub tune: Tune,
    pub panel: Panel,
    /// The session is a copy that looks into the future, or for another reason nothing may come of a look.
    ahead: bool,
    /// Looks at how everything moves, see [`step`](Self::step).
    pub watch: Option<Box<crate::motion::Watch<G>>>,
    /// Keeps the moments of a strip of pictures, see [`Host::film`].
    pub film: Option<Box<crate::film::Film<G>>>,
    /// Writes down what the player does, for the critic.
    pub tape: Option<Box<crate::tape::Tape<G>>>,
    /// The last ticks, so that they can be seen again, see [`Host::remember`].
    pub history: Option<Box<crate::tape::Tape<G>>>,
    /// Writes down what the hands do, to tell what came of it.
    #[cfg(not(feature = "packaged"))]
    pub trace: Option<Box<crate::trace::Tracing<G>>>,
    /// The bot that plays for a while when a script says so.
    #[cfg(not(feature = "packaged"))]
    pub guest: Option<Box<crate::playtest::guest::Guest<G>>>,
    graphics: Graphics,
    /// Of the window, or of a picture that names no size.
    pub size: [u32; 2],
    /// Where the camera stands in the last picture that had to find a place for one, for people and for programs.
    pub framed: Option<Value>,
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
            tune: Tune::default(),
            panel: Panel::default(),
            ahead: false,
            watch: None,
            film: None,
            tape: None,
            history: None,
            #[cfg(not(feature = "packaged"))]
            trace: None,
            #[cfg(not(feature = "packaged"))]
            guest: None,
            graphics: Graphics::Closed,
            size,
            framed: None,
            ear: Ear::Nowhere,
            spent: Vec::new(),
            asked: Cell::new(Instant::now()),
        }
    }

    /// Begin to open the graphics card, and compile what the first picture will need.
    pub fn warm(&mut self) {
        let Graphics::Closed = self.graphics else { return };
        let folder = self.session.base().folder.clone();
        let (fine, quick) = (self.session.settings.fine, self.session.settings.quick_effects);
        let world = self.session.state.game.world();
        let flat = world.is_none_or(crate::plane::has_plane);
        let open = move || {
            let mut painter = Painter::new(Arc::new(Gpu::headless()?), &folder, fine)?;
            painter.effects.quick = quick;
            painter.warm(flat)?;
            Ok(painter)
        };
        if let Ok(thread) = std::thread::Builder::new().name("graphics".into()).spawn(open) {
            self.graphics = Graphics::Opening(thread);
        }
    }
    /// As whoever has started this program wants it. `said` reads the variables of the process.
    #[cfg(all(feature = "remote", not(feature = "packaged")))]
    pub fn warm_as(&mut self, said: impl Fn(&str) -> Option<std::ffi::OsString>) {
        match said(agentengine_remote::LATE_CARD) {
            Some(_) => self.warm_later(),
            None => self.warm(),
        }
    }
    /// The same, but not before somebody wants a picture. The answers are the same.
    pub fn warm_later(&mut self) {
        if let Graphics::Closed = self.graphics {
            self.graphics = Graphics::Later;
        }
    }
    /// Never open the graphics card. Whoever wants a picture gets a fault, and all else is as it is with one.
    pub fn without_card(&mut self) {
        self.graphics = Graphics::Never;
    }
    /// Asked before anything that ends in a picture and takes its time.
    pub(crate) fn can_draw(&self) -> Result<()> {
        if !matches!(self.graphics, Graphics::Never) {
            return Ok(());
        }
        Err(Fault::new("this game was started with `--no-gpu`, so it draws nothing").fix(
            "`inspect` tells what is in the picture. To see it, `save now`, and go on from that file in a game without \
             `--no-gpu`: `run --state FILE`",
        ))
    }
    /// The one of a window.
    pub fn open(&mut self, gpu: Gpu) -> Result<()> {
        let mut painter = Painter::new(Arc::new(gpu), &self.session.base().folder, self.session.settings.fine)?;
        painter.effects.quick = self.session.settings.quick_effects;
        self.graphics = Graphics::Open(Box::new(painter));
        Ok(())
    }
    pub fn painter(&mut self) -> Result<&mut Painter> {
        self.can_draw()?;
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
    /// The painter, and what it draws from.
    #[cfg(not(feature = "packaged"))]
    pub(crate) fn studio(&mut self) -> Result<(&mut Painter, &mut Composer)> {
        self.painter()?;
        let Graphics::Open(painter) = &mut self.graphics else { return Err(Fault::new("there is no graphics card")) };
        Ok((painter, &mut self.composer))
    }
    /// One tick of the session, and all pictures up to the next one if somebody wants to know how things move.
    pub fn step(&mut self) {
        #[cfg(not(feature = "packaged"))]
        {
            self.note_aside();
            if let Some(trace) = &mut self.trace {
                trace.tape.before(&self.session);
            }
        }
        if let Some(tape) = &mut self.tape {
            tape.before(&self.session);
        }
        if let Some(history) = &mut self.history {
            // A film can ask for a video of all its ticks.
            history.needs(self.film.as_ref().map_or(0, |film| film.ticks as usize + 1));
            history.before(&self.session);
        }
        if let Some(mut watch) = self.watch.take() {
            watch.before(&mut self.session);
            let began = Instant::now();
            self.session.step();
            watch.after(self, began.elapsed());
            self.watch = Some(watch);
        } else {
            self.session.step();
        }
        self.tune.stepped(&mut self.session);
        self.film_now();
        self.take_unseen();
    }
    /// The pictures of the games that were just saved. A test without any picture opens no graphics card for them.
    pub fn take_unseen(&mut self) {
        let names = std::mem::take(&mut self.session.unseen);
        if names.is_empty() || self.ahead || matches!(self.graphics, Graphics::Closed) {
            return;
        }
        let picture = match self.graphics {
            Graphics::Never => Ok(None),
            _ => self.take_later(&Shot { bare: true, ..Shot::new(saves::PICTURE) }).map(Some),
        };
        match picture {
            Ok(picture) => {
                let mut saves = self.session.saves.borrow_mut();
                names.iter().for_each(|name| saves.write_picture(name, picture.as_ref()));
            }
            Err(fault) => self.session.once(&fault),
        }
    }
    /// Do something that shall not send a command to the game.
    pub fn look_only<T>(&mut self, look: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.ahead, true);
        let seen = look(self);
        self.ahead = before;
        seen
    }

    /// Tell what went wrong with files, once.
    pub(crate) fn tell(&mut self, faults: Vec<Fault>) {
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
        if shot.sight != Sight::Game || shot.bare {
            let picture = self.composer.compose(&self.session, shot, &[])?;
            self.framed = picture.framed.as_ref().map(|framed| framed.told.clone());
            return Ok(picture);
        }
        // A smaller picture shows the same interface, only smaller.
        let part = |i: usize| f64::from(self.size[i]) / f64::from(shot.size[i].max(1));
        let more = part(0).max(part(1));
        let size = shot.size.map(|side| (f64::from(side) * more).round() as u32);
        self.describe_ui(size, shot.exact)?;
        if !self.panel.open || self.ahead {
            return self.composer.compose(&self.session, shot, &[(&self.menu, size)]);
        }
        self.describe_panel(size, shot.exact)?;
        self.composer.compose(&self.session, shot, &[(&self.menu, size), (&self.panel.menu, size)])
    }

    /// Take a picture and bring it into main memory.
    pub fn take(&mut self, shot: &Shot) -> Result<Pixels> {
        self.can_draw()?;
        if let Sight::Alone(what) = &shot.sight {
            if shot.fine != 1 {
                return Err(
                    Fault::new(format!("`{what}` alone has no `--fine`")).fix("take it larger: `--size 1920x1080`")
                );
            }
            let count = what.count() as u32;
            let (columns, rows) = (count.min(4), count.div_ceil(4));
            let size = [(shot.size[0] / columns).max(1), (shot.size[1] / rows).max(1)];
            self.session.look_at_files();
            return Pixels::contact_sheet(&self.alone(what, size)?, columns);
        }
        if shot.fine == 1 {
            self.take_shifted(shot, [0.; 2])
        } else {
            fine::mean(shot.fine, |by| self.take_shifted(shot, by))
        }
    }
    fn take_shifted(&mut self, shot: &Shot, shift: [f64; 2]) -> Result<Pixels> {
        let began = Instant::now();
        let mut picture = self.compose(shot)?;
        if shot.fine > 1 && picture.eye.is_none() {
            return Err(Fault::new("a flat game is as sharp as it gets").fix("leave out `--fine`"));
        }
        picture.shift = shift;
        let (composed, size) = (began.elapsed(), picture.kept());
        self.tell(std::mem::take(&mut picture.faults));
        if shot.sight == Sight::Game && !shot.bare && shot.part.is_none() {
            (self.session.controls.eye, self.session.controls.flat) = (picture.eye, picture.flat);
        }
        self.painter()?;
        let Graphics::Open(painter) = &mut self.graphics else { return Err(Fault::new("there is no graphics card")) };
        let painted = painter.paint(picture, &mut self.composer, self.session.live(), false)?;
        let recorded = began.elapsed() - composed;
        let pixels = painter.read(&painted, size)?;
        self.spent = vec![("compose (processor)".into(), composed), ("record (processor)".into(), recorded)];
        self.spent.extend(painter.times());
        let faults = self.composer.library.take_faults();
        self.tell(faults);
        Ok(pixels)
    }

    /// The same for somebody who does not wait until the graphics card has drawn it.
    fn take_later(&mut self, shot: &Shot) -> Result<saves::Coming> {
        let mut picture = self.compose(shot)?;
        self.tell(std::mem::take(&mut picture.faults));
        let [width, height] = picture.kept();
        let coming = self.develop_ahead(picture)?;
        let faults = self.composer.library.take_faults();
        self.tell(faults);
        let gpu = self.painter()?.gpu.clone();
        let arrive = move || {
            let mut rgba = gpu.arrived(coming)?;
            rgba.iter_mut().skip(3).step_by(4).for_each(|alpha| *alpha = 255);
            Ok(Pixels { width, height, rgba })
        };
        Ok(Arc::new(std::sync::LazyLock::new(Box::new(arrive))))
    }

    /// Draw, but bring nothing back. Returns how long the processor had to do with it.
    pub fn paint(&mut self, picture: Composed) -> Result<Duration> {
        self.painter()?;
        let Graphics::Open(painter) = &mut self.graphics else { return Err(Fault::new("there is no graphics card")) };
        let began = Instant::now();
        painter.paint(picture, &mut self.composer, self.session.live(), false)?;
        Ok(began.elapsed())
    }

    /// Draw what was described before, and bring it into main memory.
    pub fn develop(&mut self, picture: Composed) -> Result<Pixels> {
        crate::works();
        let size = picture.kept();
        self.painter()?;
        let Graphics::Open(painter) = &mut self.graphics else { return Err(Fault::new("there is no graphics card")) };
        let painted = painter.paint(picture, &mut self.composer, self.session.live(), false)?;
        painter.read(&painted, size)
    }

    /// The same, but the picture comes later, see [`arrived`](Self::arrived).
    pub(crate) fn develop_ahead(&mut self, picture: Composed) -> Result<agentengine_gpu::Coming> {
        crate::works();
        self.painter()?;
        let Graphics::Open(painter) = &mut self.graphics else { return Err(Fault::new("there is no graphics card")) };
        let painted = painter.paint(picture, &mut self.composer, self.session.live(), false)?;
        painter.bring(&painted)
    }
    pub(crate) fn arrived(&mut self, coming: agentengine_gpu::Coming) -> Result<Vec<u8>> {
        self.painter()?.arrived(coming)
    }

    /// Draw another world than the one of the game.
    pub fn draw<T: Game>(&mut self, other: &Session<T>, shot: &Shot) -> Result<Pixels> {
        let mut picture = self.composer.compose(other, shot, &[])?;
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
        let views = &views.iter().flat_map(|name| orbits(name)).collect::<Vec<_>>();
        let alone: Vec<_> = views.iter().map(|view| Alone::parse(view)).collect();
        let count: usize = alone.iter().map(|view| view.as_ref().map_or(1, Alone::count)).sum();
        // Nothing says that things alone are as wide as the window.
        let shape = if alone.iter().all(Option::is_some) { [640.; 2] } else { self.size.map(f64::from) };
        // The moments of one thing stay in a row.
        let Grid { columns, cell: size } = match count > views.len() {
            true => Grid::in_columns(count.min(4), count, shape, 1., 0, 0),
            false => Grid::new(count, shape, 1., 0, 0),
        };
        let mut cells = vec![Vec::new(); views.len()];
        let of_the_game = views.iter().enumerate().filter(|(i, _)| alone[*i].is_none());
        let pictures = self.each_view(of_the_game, |host, name, sight| {
            host.take(&Shot { sight, caption: name.to_owned(), ..Shot::new(size) })
        })?;
        for (i, picture) in pictures {
            cells[i] = vec![picture];
        }
        self.session.look_at_files();
        for (i, what) in alone.iter().enumerate() {
            if let Some(what) = what {
                cells[i] = self.alone(what, size).map_err(|fault| in_view(&views[i], fault))?;
            }
        }
        Pixels::contact_sheet(&cells.into_iter().flatten().collect::<Vec<_>>(), columns as u32)
    }

    /// Look from each of these views, of which some can lie ticks ahead, see [`moment`]. With each answer comes the number
    /// that the view had. The session is as before.
    pub(crate) fn each_view<'a, T>(
        &mut self,
        views: impl Iterator<Item = (usize, &'a String)>,
        mut take: impl FnMut(&mut Self, &str, Sight) -> Result<T>,
    ) -> Result<Vec<(usize, T)>> {
        self.can_draw()?;
        let mut jobs: Vec<_> = views
            .map(|(i, name)| {
                let (view, ticks) = moment(name);
                (ticks.unwrap_or(0), i, view, name)
            })
            .collect();
        // From the present into the future, so that nothing is computed twice.
        jobs.sort();
        let mut taken = Vec::with_capacity(jobs.len());
        let mut ahead: Option<Session<G>> = None;
        for (ticks, i, view, name) in jobs {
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
            let one = Sight::parse(&Value::from(view), self.session.world()).and_then(|sight| take(self, name, sight));
            if ticks > 0
                && let Some(copy) = &mut ahead
            {
                std::mem::swap(copy, &mut self.session);
                self.ahead = false;
            }
            taken.push((i, one.map_err(|fault| in_view(name, fault))?));
        }
        Ok(taken)
    }

    /// What is in a picture, without drawing it. In that of the player also what is heard there.
    pub fn inspect(&mut self, shot: &Shot, most: usize) -> Result<Value> {
        let picture = self.compose(shot)?;
        let session = &self.session;
        let mut seen = inspect(&mut self.composer, &picture, session.live(), &session.places, most);
        if shot.sight == Sight::Game {
            let loudness = session.preferences().loudness();
            let library = &self.composer.library;
            let (heard, echo) = session.heard_from(picture.ear(), |around| {
                (session.now.list(around, session.tick, library, loudness, most), Now::echo(around))
            });
            for (key, list) in [("sounds", heard), ("echo", echo)] {
                if !list.is_empty() {
                    seen[key] = list.into();
                }
            }
        }
        if let Some(framed) = picture.framed {
            seen["frame"] = framed.told;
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
        faults.extend(crate::sound::mistakes(&self.composer.library));
        faults.extend(crate::ground::mistakes(&self.composer.library));
        faults.extend(crate::materials::mistakes(&self.composer.library));
        faults.extend(self.session.base().read_files());
        faults.extend(self.composer.library.take_faults());
        faults
    }

    /// Of the window, or of the picture that an agent sees, to the canvas.
    pub fn to_canvas(&self, at: Vec2) -> Vec2 {
        at * (1. / crate::frame::scale(self.size, self.session.settings.canvas.into()))
    }

    /// Where the pointer is, in pixels.
    pub fn pixels_of_pointer(&self) -> Vec2 {
        self.session.controls.pointer() * crate::frame::scale(self.size, self.session.settings.canvas.into())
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
            "pace" => self.pace_verb(args),
            "drawn" => known(args, verb, &[]).and_then(|()| match &self.graphics {
                Graphics::Open(painter) => Ok(painter.drawn()),
                _ => self.can_draw().and(Err(Fault::new("no picture was taken yet").fix("ask for `shot` first"))),
            }),
            "ui" => self.tree(args),
            "act" => self.act_verb(args),
            "restart" => self.restart(args),
            "motion" => self.motion_verb(args),
            "film" => self.film_verb(args),
            #[cfg(not(feature = "packaged"))]
            "trace" => self.trace_verb(args),
            "back" => self.back_verb(args),
            #[cfg(not(feature = "packaged"))]
            "bot" => self.bot_verb(args),
            #[cfg(not(feature = "packaged"))]
            "passes" => self.passes_verb(args),
            "critic" => self.critic_verb(args),
            "player" => self.player(args),
            "tune" => self.tune_verb(args),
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
        if !is_action {
            self.session.controls.notice_name(name);
        }
        if !is_action && let Some(event) = Menu::named(name, down) {
            if self.panel_event(event.clone()) {
                if ticks.is_some()
                    && let Some(up) = Menu::named(name, false)
                {
                    self.panel_event(up);
                }
                self.describe_panel(self.size, false)?;
                return Ok(json!({"used_by": "tune"}));
            }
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
        #[cfg(not(feature = "packaged"))]
        if is_action && down && self.trace.is_some() {
            self.note_keys(name)?;
        }
        match down {
            true => self.session.controls.hold(name, ticks).map(done),
            false => self.session.controls.release(name).map(done),
        }
    }

    /// Something for the interface that has no name. `true` if it was used there.
    pub fn event(&mut self, event: agentengine_ui::Event) -> Result<bool> {
        self.describe_panel(self.size, false)?;
        if self.panel_event(event.clone()) {
            self.describe_panel(self.size, false)?;
            return Ok(true);
        }
        self.describe_ui(self.size, false)?;
        let used = self.menu.input(event);
        self.describe_ui(self.size, false)?;
        Ok(used)
    }

    /// Do something to a widget, as a player would. Returns the commands that came of it.
    pub fn act(&mut self, path: &str, act: agentengine_ui::Act) -> Result<Vec<Value>> {
        if self.panel.open && (path == "tune" || path.starts_with("tune/")) {
            self.describe_panel(self.size, true)?;
            self.panel.menu.ui()?.act(path, act)?;
            for _ in 0..2 {
                self.describe_panel(self.size, true)?;
                if let Some(fault) = self.panel.menu.ui()?.take_refused().into_iter().next() {
                    return Err(fault);
                }
            }
            self.tune.looked = None;
            self.tend();
            self.look_at_panel();
            return Ok(Vec::new());
        }
        let mut commands = self.describe_ui(self.size, true)?;
        #[cfg(not(feature = "packaged"))]
        let name = format!("{} {path}", variant(&act).unwrap_or_default());
        self.menu.ui()?.act(path, act)?;
        #[cfg(not(feature = "packaged"))]
        self.menu.notes.act(name, path);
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
        let path = args["path"].as_str().unwrap_or_default();
        self.describe_ui(self.size, true)?;
        self.describe_panel(self.size, true)?;
        if !self.panel.open {
            return self.menu.text(path).map(Value::from);
        }
        match path {
            "" => Ok((self.menu.text("")? + &self.panel.menu.text("")?).into()),
            path if path == "tune" || path.starts_with("tune/") => self.panel.menu.text(path).map(Value::from),
            path => self.menu.text(path).map(Value::from),
        }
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

    /// Move the pointer to a place of the canvas, for a test: the interface has it first, as in a window.
    pub fn aim(&mut self, at: Vec2) -> Result<()> {
        let scale = crate::frame::scale(self.size, self.session.settings.canvas.into());
        self.describe_ui(self.size, false)?;
        if !self.menu.input(agentengine_ui::Event::Pointer(at * scale)) {
            self.session.controls.point(at);
        }
        Ok(())
    }

    /// Move the pointer to a pixel.
    pub fn pointer(&mut self, at: Vec2) -> Result<()> {
        // No window tells it if there is none, and whoever looks around by hand asks for it.
        let captured = self.session.state.game.mouse() == Mouse::Captured;
        self.session.controls.capture(captured);
        if !self.session.smooth && !captured {
            // Nobody has drawn this state, and the game wants to know what is under the pointer.
            let shot = Shot::new(self.size);
            self.look_only(|host| host.prepare(&shot).map(drop))?;
        }
        if !self.event(agentengine_ui::Event::Pointer(at))? {
            self.session.controls.point(self.to_canvas(at));
        }
        Ok(())
    }

    /// Move the mouse by so many points. While the game has captured it, that turns the view, and otherwise it moves the
    /// pointer.
    pub fn turn(&mut self, by: Vec2) -> Result<()> {
        let captured = self.session.state.game.mouse() == Mouse::Captured;
        if captured {
            self.session.controls.capture(true);
            self.session.controls.turn(by);
            return Ok(());
        }
        let scale = crate::frame::scale(self.size, self.session.settings.canvas.into());
        self.pointer((self.session.controls.pointer() + by) * scale)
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
    pub fn pick(&mut self, shot: &Shot, at: Vec2) -> Result<Value> {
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
        let size = size(args)?.unwrap_or(self.size);
        let most = whole(args, "most", 40)? as usize;
        let shot = Shot { sight: Sight::parse_optional(&args["view"], self.session.world())?, ..Shot::new(size) };
        match args["at"].as_array().map(|at| at.iter().filter_map(Value::as_f64).collect::<Vec<_>>()) {
            Some(at) if at.len() == 2 => self.pick(&shot, Vec2::new(at[0] as f32, at[1] as f32)),
            _ if !args["at"].is_null() => Err(Fault::new("`at` is no pixel").fix("use a list such as [640, 360]")),
            _ => self.inspect(&shot, most),
        }
    }

    /// The settings and the progress of the player. With a path one of them is changed.
    fn player(&mut self, args: &Value) -> Result<Value> {
        known(args, "player", &["path", "value"])?;
        match args["path"].as_str() {
            Some(path) => self.session.change_player(path, &args["value"])?,
            None if args["path"].is_null() && args["value"].is_null() => {}
            None => {
                return Err(Fault::new("`player` needs a `path`")
                    .fix("give one such as `preferences/volume`, `kept/levels` or `keys/jump`"));
            }
        }
        Ok(self.session.show_player())
    }

    fn restart(&mut self, args: &Value) -> Result<Value> {
        known(args, "restart", &["seed", "scene"])?;
        self.session.seed = whole(args, "seed", self.session.seed)?;
        self.session.restart(args["scene"].as_str()).map(done)
    }
}

fn in_view(name: &str, fault: Fault) -> Fault {
    Fault { cause: format!("view `{name}`: {}", fault.cause), ..fault }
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

/// Of a picture, if somebody asked for one.
pub fn size(args: &Value) -> Result<Option<[u32; 2]>> {
    match args["size"].as_array().map(Vec::as_slice) {
        Some([w, h]) => match (w.as_u64(), h.as_u64()) {
            (Some(w @ 1..=16_384), Some(h @ 1..=16_384)) => Ok(Some([w as u32, h as u32])),
            _ => Err(Fault::new("`size` is a list of two whole numbers")),
        },
        _ => Ok(None),
    }
}

pub fn whole(args: &Value, key: &str, usual: u64) -> Result<u64> {
    match &args[key] {
        Value::Null => Ok(usual),
        value => value.as_u64().ok_or_else(|| Fault::new(format!("`{key}` is no whole number: {value}"))),
    }
}

#[cfg(all(test, feature = "remote", not(feature = "packaged")))]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[derive(Clone, Reflect)]
    struct Counter(u32);
    impl Game for Counter {
        const NAME: &str = "counter";
        type Command = ();
        fn new(_: &mut Start) -> Result<Self> {
            Ok(Self(0))
        }
        fn step(&mut self, _: &mut Step<()>) {
            self.0 += 1;
        }
    }

    /// All answers are the same if it is opened too early. Only the time is gone that this was made for.
    #[test]
    fn the_graphics_card_stays_closed_until_somebody_wants_a_picture() {
        let folder = tempfile::tempdir().unwrap();
        let host = || Host::new(Session::<Counter>::new(1, None, folder.path().into()).unwrap());
        let play = |host: &mut Host<Counter>| {
            for _ in 0..3 {
                host.step();
            }
            for verb in ["inspect", "ui", "controls"] {
                host.other(verb, &json!({})).unwrap().unwrap();
            }
        };
        let picture = Shot::new([64, 36]);
        let mut late = host();
        late.warm_as(|name| (name == agentengine_remote::LATE_CARD).then(|| "1".into()));
        play(&mut late);
        assert!(matches!(late.graphics, Graphics::Later));
        late.take(&picture).unwrap();
        assert!(matches!(late.graphics, Graphics::Open(_)));

        let mut never = host();
        never.without_card();
        never.warm();
        play(&mut never);
        assert!(never.take(&picture).is_err() && matches!(never.graphics, Graphics::Never));

        let mut usual = host();
        usual.warm_as(|_| None);
        assert!(matches!(usual.graphics, Graphics::Opening(_)));
        usual.take(&picture).unwrap();
    }
}
