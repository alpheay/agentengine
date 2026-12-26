//! From `main` to the end: arguments, the loops with and without a window, and what is left behind.
use crate::args::{Args, HELP};
use crate::base::Base;
use crate::crash::{UNFINISHED, guard};
use crate::files::Files;
use crate::game::{Game, Mouse, Settings};
use crate::host::Host;
use crate::picture::{Pixels, Shot};
use crate::player::{self, Player};
use crate::proof::Proof;
use crate::recording::{again, play, same_scenes, was_won};
use crate::rumble::Shaker;
use crate::saves::{Saves, shared};
use crate::session::Session;
use crate::sound::{Cue, Speaker};
use agentengine_core::{Fault, Result};
use agentengine_gpu::Gpu;
use agentengine_platform::{App, Beat, Clipboard, Desktop, GameFolders, Input, MouseMode, Window, WindowAttributes};
use agentengine_reflect::{Reflect, Shapes, Value, json};
use agentengine_sim::{Clock, Replay};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The whole program of a game. `--help` lists the arguments, see also [`Args`].
///
/// It returns when the game ends well. A failure is printed and ends the program with the code 1, a wrong
/// argument with 2.
pub fn run<G: Game>() {
    program::<G>(None, || ());
}

/// The same for a game whose files, such as `assets`, are in `folder` and not beside its `Cargo.toml`. A program that
/// holds several games gives each its own.
///
/// `prepare` runs each time before the files are read: at the start, several times a second while the game runs, and
/// for `reload`. It can bring `folder` up to date with the files that it is made of, and has to be quick when there is
/// nothing to do.
pub fn run_in<G: Game>(folder: impl Into<PathBuf>, prepare: fn()) {
    program::<G>(Some(folder.into()), prepare);
}

fn program<G: Game>(files: Option<PathBuf>, prepare: fn()) {
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(args) => Args { files, ..args },
        Err(fault) => {
            eprintln!("{fault}");
            std::process::exit(2);
        }
    };
    if args.help {
        println!("{}\n\n{HELP}\n{}", G::NAME, keys::<G>(&args.folder()));
        return;
    }
    // Everything is gone before the program ends, such as the file of the socket.
    match start::<G>(&args, prepare) {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(fault) => {
            eprintln!("{fault}");
            #[cfg(all(feature = "packaged", any(windows, target_os = "macos")))]
            agentengine_platform::error_dialog(G::NAME, &fault.to_string());
            std::process::exit(1);
        }
    }
}

fn keys<G: Game>(folder: &Path) -> String {
    let bindings = crate::game::Settings::of::<G>().bindings;
    let all = bindings.actions().iter().chain(bindings.axes());
    let lines: Vec<String> = all.map(|(name, sources)| format!("  {name:<14} {}", sources.join(", "))).collect();
    let shapes = &mut Shapes::default();
    let commands = crate::describe::examples(&G::Command::describe(shapes), shapes);
    let mut out = String::new();
    if !lines.is_empty() {
        out += &format!("\nkeys:\n{}\n", lines.join("\n"));
    }
    if !commands.is_empty() {
        out += &format!("\ncommands:\n  {}\n", commands.iter().map(Value::to_string).collect::<Vec<_>>().join("\n  "));
    }
    let scenes = Base::open::<G>(folder).map_or_else(|_| G::scenes(), |base| base.names::<G>());
    if !scenes.is_empty() {
        out += &format!("\nscenes: {}\n", scenes.join(", "));
    }
    out
}

/// `false` is a failure that was already told.
fn start<G: Game>(args: &Args, prepare: fn()) -> Result<bool> {
    prepare();
    #[cfg(not(feature = "packaged"))]
    if let Some(out) = &args.export {
        println!("{}", crate::export::export::<G>(&args.folder(), &std::path::absolute(out)?)?);
        return Ok(true);
    }
    #[cfg(not(feature = "packaged"))]
    if let Some(options) = &args.playtest {
        let answer = crate::playtest::program::<G>(&args.folder(), options, !args.no_gpu);
        println!("{answer}");
        return Ok(answer["fault"].is_null());
    }
    let replay = args.replay.as_deref().map(read_replay).transpose()?;
    if let (Some(replay), Some(out)) = (&replay, &args.again) {
        let answer = again::<G>(replay, &args.folder(), out);
        println!("{}", answer.as_ref().map_or_else(|fault| json!({"fault": fault.to_string()}), Value::clone));
        return Ok(answer.is_ok());
    }
    if let Some(replay) = &replay
        && !args.hold
        && !args.window
    {
        return verify::<G>(replay, &args.folder());
    }
    let root = args.root.as_ref().map(std::path::absolute).transpose()?;
    // Players have their own folder, and nobody else may write into it.
    let profile =
        if cfg!(feature = "packaged") { Some(GameFolders { name: G::NAME, old: None }.open_game()?) } else { None };
    // Who plays is known before the first state, which may depend on it.
    let player = match (&args.player, &profile) {
        (Some(file), _) => Player::open(std::path::absolute(file)?),
        (None, Some(profile)) => Player::open(profile.path().join(player::FILE)),
        (None, None) if args.headless => Player::default(),
        (None, None) => Player::open(root.clone().unwrap_or_else(|| args.folder()).join(".x/saves").join(player::FILE)),
    };
    let mut session = guard(|| Session::<G>::begin(args.seed, args.scene.as_deref(), args.folder(), player))
        .map_err(|fault| Fault { cause: format!("{} in `Game::new`", fault.cause), ..fault })??;
    session.files.prepare = prepare;
    session.talk();
    if let Some(root) = root {
        session.write_to(root);
    }
    if let Some(profile) = &profile {
        session.saves = shared(Saves::folder(profile.path().to_owned()));
    }
    if let Some(file) = &args.state {
        let bytes = std::fs::read(file).map_err(|e| Fault::from(e).at(file.display().to_string(), 0))?;
        session.load(&bytes)?;
    }
    if let Some(replay) = replay {
        session.play(replay)?;
    }
    let mut host = Host::new(session);
    if args.no_gpu {
        host.without_card();
    }
    if cfg!(all(feature = "remote", not(feature = "packaged"))) && args.ticks.is_none() {
        host.remember();
    }
    match (args.headless, args.ticks) {
        (true, Some(ticks)) => Ok(sprint(host, ticks)),
        (true, None) => headless(host, args),
        _ => window(host, args),
    }
}

fn read_replay(file: &Path) -> Result<Replay> {
    let named = |fault: Fault| fault.at(file.display().to_string(), 0);
    let bytes = std::fs::read(file).map_err(|e| named(e.into()))?;
    Replay::from_bytes(&bytes).map_err(named)
}

/// Play a recording as fast as possible and compare. One line of JSON tells the result.
fn verify<G: Game>(replay: &Replay, folder: &Path) -> Result<bool> {
    let base = Base::open::<G>(folder)?;
    // As at any other start.
    Files::new(folder, &Settings::of::<G>().tables).read(true);
    let began = Instant::now();
    let (played, course) = play::<G>(replay);
    let ticks = replay.until.0 - replay.from.0;
    let mut out = json!({"game": G::NAME, "ticks": ticks, "from": replay.from.0, "until": replay.until.0});
    let mut ok = match played {
        Err(fault) => {
            out["fault"] = fault.to_string().into();
            false
        }
        Ok(difference) => match difference {
            None => true,
            // It was left by a panic, which did not come back.
            Some(difference) if difference.expected == UNFINISHED => {
                out["note"] = "the last tick had panicked and does not any more".into();
                true
            }
            Some(difference) => {
                out["same_until"] = json!(difference.agreed.map(|tick| tick.0));
                out["differs_at"] = json!(difference.tick.0);
                out["fix"] = if same_scenes(replay, &base) {
                    "the game has changed since the recording, or its step uses something that is not in its state"
                } else {
                    "the scene files have changed since the recording"
                }
                .into();
                false
            }
        },
    };
    course.tell(&mut out);
    if was_won(replay) {
        out["was_won"] = true.into();
        ok &= course.is_won();
    }
    out["ok"] = ok.into();
    out["seconds"] = json!(began.elapsed().as_secs_f64());
    println!("{out}");
    Ok(ok)
}

/// Some ticks as fast as possible, without a window or a socket.
fn sprint<G: Game>(mut host: Host<G>, ticks: u64) -> bool {
    let began = Instant::now();
    let first = host.session.tick.0;
    while host.session.tick.0 - first < ticks && host.session.broken.is_none() && !host.session.quit {
        host.session.step();
        host.session.forget_told();
    }
    let (seconds, done) = (began.elapsed().as_secs_f64(), host.session.tick.0 - first);
    let mut out = json!({
        "game": G::NAME,
        "seed": host.session.seed,
        "tick": host.session.tick.0,
        "hash": format!("{:016x}", host.session.hash()),
        "seconds": seconds,
        "ticks_per_second": (done as f64 / seconds.max(1e-9)).round(),
    });
    let ok = host.session.broken.is_none();
    if let Some(fault) = &host.session.broken {
        out["fault"] = fault.to_string().into();
    }
    out["ok"] = ok.into();
    println!("{out}");
    ok
}

#[cfg(all(feature = "remote", not(feature = "packaged")))]
mod socket {
    use super::*;
    use agentengine_remote::{Flow, Options, RenderPort, Server, SimPort};

    /// A headless game that nobody has asked anything for so long was forgotten.
    const FORGOTTEN: Duration = Duration::from_secs(2 * 60 * 60);

    /// The socket, for as long as this lives.
    pub struct Socket {
        sim: SimPort,
        render: RenderPort,
        _server: Server,
    }

    impl Socket {
        pub fn open<G: Game>(host: &Host<G>, hold: bool) -> Result<Self> {
            // Tells a client whether the program is older than the code.
            let built = std::env::current_exe().and_then(|exe| exe.metadata()?.modified());
            let built = built.ok().and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok());
            let build = built.map_or_else(String::new, |time| time.as_secs().to_string());
            let options = Options { root: host.session.root.clone(), build };
            let (server, mut sim, render) = Server::start(options, G::NAME)?;
            if hold {
                sim.hold();
            }
            Ok(Self { sim, render, _server: server })
        }
        /// Answer everybody. `true` if the world has to stand still.
        pub fn serve<G: Game>(&mut self, host: &mut Host<G>) -> bool {
            let flow = self.sim.serve(host);
            self.render.serve(host);
            flow == Flow::Hold
        }
        pub fn hold(&mut self, held: bool) {
            if held { self.sim.hold() } else { self.sim.release() }
        }
        pub fn is_held(&self) -> bool {
            self.sim.is_held()
        }
    }

    pub fn headless<G: Game>(mut host: Host<G>, args: &Args) -> Result<bool> {
        let mut socket = Socket::open(&host, true)?;
        // The tool that has started the game says itself when it ends.
        let kept = std::env::var_os(agentengine_remote::KEEP).is_some();
        match std::env::var_os(agentengine_remote::LATE_CARD) {
            Some(_) => host.warm_later(),
            None => host.warm(),
        }
        let mut clock = Clock::default();
        let mut last = Instant::now();
        while !host.session.quit {
            let held = socket.serve(&mut host);
            host.session.forget_told();
            host.menu.sounds.clear();
            if held {
                (clock, last) = (Clock::default(), Instant::now());
                if !kept && host.asked.get().elapsed() > FORGOTTEN {
                    eprintln!("nobody asked for anything in two hours");
                    break;
                }
                continue;
            }
            let now = Instant::now();
            let speed = args.speed * pace(&host.session.state.game);
            for _ in 0..clock.advance((now - last).mul_f64(speed)).steps {
                host.step();
            }
            last = now;
            // Short, so that nobody waits long for an answer.
            std::thread::sleep(clock.wait().div_f64(speed).min(Duration::from_millis(2)));
        }
        // A panic was told to whoever has asked for the tick.
        Ok(true)
    }
}
#[cfg(all(feature = "remote", not(feature = "packaged")))]
use socket::{Socket, headless};

#[cfg(not(all(feature = "remote", not(feature = "packaged"))))]
mod no_socket {
    use super::*;

    /// This build has none.
    pub struct Socket {
        held: bool,
    }
    impl Socket {
        pub fn open<G: Game>(_: &Host<G>, held: bool) -> Result<Self> {
            Ok(Self { held })
        }
        pub fn serve<G: Game>(&mut self, _: &mut Host<G>) -> bool {
            self.held
        }
        pub fn hold(&mut self, held: bool) {
            self.held = held;
        }
        pub fn is_held(&self) -> bool {
            self.held
        }
    }
    pub fn headless<G: Game>(_: Host<G>, _: &Args) -> Result<bool> {
        Err(Fault::new("this build has no socket, so nobody could steer a game without a window")
            .fix("build it with the feature `remote` and without `packaged`, or give --ticks"))
    }
}
#[cfg(not(all(feature = "remote", not(feature = "packaged"))))]
use no_socket::{Socket, headless};

/// How fast the game lets its time go. It never stands still, or no step could start it again.
fn pace(game: &impl Game) -> f64 {
    let speed = game.speed();
    if speed.is_finite() { speed.clamp(0.01, 10.) } else { 1. }
}

fn window<G: Game>(host: Host<G>, args: &Args) -> Result<bool> {
    let settings = &host.session.settings;
    let [width, height] = settings.size.map(f64::from);
    // In points: twice as many pixels on a screen with a high density.
    let attrs = WindowAttributes::default()
        .with_title(settings.title.clone())
        .with_inner_size(winit::dpi::LogicalSize::new(width, height));
    // `--export` has linked it in.
    #[cfg(all(windows, feature = "packaged"))]
    let attrs = {
        use winit::platform::windows::IconExtWindows;
        attrs.with_window_icon(winit::window::Icon::from_resource(1, None).ok())
    };
    let mut screen = Screen {
        socket: Socket::open(&host, args.hold)?,
        speaker: (!args.mute).then(Speaker::new),
        host,
        shaker: Shaker::default(),
        surface: None,
        clock: Clock::default(),
        last: Instant::now(),
        beat: Beat::default(),
        screen: None,
        speed: args.speed,
        slow: false,
        once: false,
        overlays: 0,
        photo: false,
        end: args.ticks,
        proof: args.proof.clone().map(Proof::new).transpose()?,
        failed: false,
    };
    screen.host.session.smooth = true;
    // A tick comes with every picture, and an agent waits longer than one.
    screen.host.session.files.pause = Duration::from_millis(25);
    if let Some(ticks) = screen.end {
        screen.end = Some(screen.host.session.tick.0 + ticks);
    }
    let failed = std::rc::Rc::new(std::cell::Cell::new(false));
    agentengine_platform::run(attrs, Outer { screen, failed: failed.clone() })?;
    Ok(!failed.get())
}

struct Output {
    /// The next picture of the window, which it has given already. It goes before the surface.
    next: Option<wgpu::SurfaceTexture>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    blitter: wgpu::util::TextureBlitter,
    gpu: Arc<Gpu>,
    stale: bool,
    /// How long the window let the last picture wait.
    waited: Duration,
}

impl Output {
    /// Wait until the window takes a picture. There is none while other windows cover it.
    fn acquire(&mut self, size: [u32; 2]) -> Result<()> {
        use wgpu::CurrentSurfaceTexture as Current;
        self.next = None;
        let size = self.gpu.frame_size(size);
        if std::mem::take(&mut self.stale) || [self.config.width, self.config.height] != size {
            [self.config.width, self.config.height] = size;
            self.surface.configure(&self.gpu.device, &self.config);
        }
        let asked = Instant::now();
        let found = self.surface.get_current_texture();
        self.waited = asked.elapsed();
        match found {
            Current::Success(frame) => self.next = Some(frame),
            Current::Suboptimal(frame) => (self.next, self.stale) = (Some(frame), true),
            Current::Outdated | Current::Lost => self.stale = true,
            // The loop would run as fast as it can.
            Current::Occluded | Current::Timeout => std::thread::sleep(Duration::from_millis(8)),
            Current::Validation => self.gpu.check()?,
        }
        Ok(())
    }
}

/// A game in its window. Everything happens on this thread, one after the other: wait until the window takes a
/// picture, read the input, answer agents, compute the ticks that are due, draw. So a key that goes down is in the
/// very next picture.
struct Screen<G: Game> {
    socket: Socket,
    speaker: Option<Speaker>,
    shaker: Shaker,
    host: Host<G>,
    surface: Option<Output>,
    clock: Clock,
    /// The moment that the last picture was drawn for.
    last: Instant,
    beat: Beat,
    /// When somebody has asked last how long the screen shows a picture, and the answer in seconds.
    screen: Option<(Instant, Option<f64>)>,
    speed: f64,
    slow: bool,
    once: bool,
    /// Which of the stages, from 1. 0 is none.
    overlays: usize,
    photo: bool,
    end: Option<u64>,
    proof: Option<Proof>,
    failed: bool,
}

/// Tells the end to whoever has started the window.
struct Outer<G: Game> {
    screen: Screen<G>,
    failed: std::rc::Rc<std::cell::Cell<bool>>,
}

impl<G: Game> App for Outer<G> {
    fn ready(&mut self, desktop: &mut Desktop) -> Result<()> {
        self.screen.open(&desktop.window)
    }
    fn wait(&mut self, desktop: &mut Desktop) -> Result<()> {
        self.screen.wait(desktop)
    }
    fn input(&mut self, event: Input) {
        self.screen.input(event);
    }
    fn draw(&mut self, desktop: &mut Desktop) -> Result<bool> {
        let goes_on = self.screen.draw(desktop)?;
        self.failed.set(self.screen.failed);
        Ok(goes_on)
    }
}

impl<G: Game> Screen<G> {
    fn open(&mut self, window: &Arc<Window>) -> Result<()> {
        let (gpu, surface) = Gpu::for_window(window.clone())?;
        self.host.open(gpu)?;
        let gpu = self.host.painter()?.gpu.clone();
        let able = surface.get_capabilities(&gpu.adapter);
        // The picture already has the curve of the screen.
        let format = able.formats.iter().copied().find(|f| !f.has_srgb_suffix()).or(able.formats.first().copied());
        let format = format.ok_or_else(|| Fault::new("the window has no format that can be drawn"))?;
        let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        if self.proof.is_some() {
            usage |= wgpu::TextureUsages::COPY_SRC;
            if !able.usages.contains(usage) {
                return Err(Fault::new("this system does not let a program read its own window"));
            }
        }
        let config = wgpu::SurfaceConfiguration {
            usage,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: 0,
            height: 0,
            present_mode: wgpu::PresentMode::AutoVsync,
            // One picture in advance instead of two: a key is seen earlier.
            desired_maximum_frame_latency: 1,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: Vec::new(),
        };
        let blitter = gpu.blitter(format);
        self.surface = Some(Output { next: None, surface, config, blitter, gpu, stale: true, waited: Duration::ZERO });
        self.last = Instant::now();
        Ok(())
    }

    /// The window lets a picture wait for the screen. What the player does meanwhile is in that picture if it waits
    /// before the input, and not after the drawing.
    fn wait(&mut self, desktop: &Desktop) -> Result<()> {
        // A window that moves to another screen tells nothing.
        if self.screen.is_none_or(|(asked, _)| asked.elapsed() > Duration::from_secs(1)) {
            self.screen = Some((Instant::now(), desktop.refresh()));
        }
        let refresh = self.screen.and_then(|(_, refresh)| refresh).unwrap_or(1. / 60.);
        let Some(output) = self.surface.as_mut().filter(|_| !self.host.size.contains(&0)) else { return Ok(()) };
        let ahead = self.beat.ahead(refresh, output.waited);
        if std::mem::replace(&mut output.config.desired_maximum_frame_latency, ahead) != ahead {
            output.stale = true;
        }
        output.acquire(self.host.size)
    }

    fn input(&mut self, mut event: Input) {
        if let Input::Move { delta, .. } = &mut event
            && self.socket.is_held()
        {
            // Or the view would jump when the game goes on.
            *delta = Default::default();
        }
        let event = &event;
        self.host.session.controls.notice(event);
        // The panel for whoever makes the game comes first, then the interface. What the window is like concerns all.
        let used = self.host.panel_window(event) || self.host.menu.window(event);
        if used && !matches!(event, Input::Focus(_) | Input::Resize { .. } | Input::Quit) {
            return;
        }
        match event {
            Input::Quit => self.host.session.quit = true,
            Input::Resize { width, height, .. } if *width > 0 && *height > 0 => {
                self.host.size = [*width, *height];
                let canvas = self.host.session.settings.canvas;
                self.host.session.controls.resize(self.host.size, canvas.into());
                if let Some(output) = &mut self.surface {
                    output.stale = true;
                }
            }
            Input::Key { code, down: true, repeat: false, .. } if !self.host.session.controls.uses(*code) => {
                self.shortcut(*code);
            }
            _ => {}
        }
        self.host.session.controls.input(event);
    }

    /// For people who make a game. Those that the game uses belong to it.
    fn shortcut(&mut self, code: u32) {
        use agentengine_platform::*;
        if code == KEY_F11 {
            let session = &mut self.host.session;
            let full = !session.preferences().is_full();
            session.player.change(|profile| profile.preferences.full = Some(full));
        }
        if cfg!(feature = "packaged") {
            return;
        }
        match code {
            KEY_F3 => self.overlays = (self.overlays + 1) % (crate::picture::STAGES.len() + 1),
            KEY_F8 => self.slow = !self.slow,
            KEY_F9 => {
                let held = self.socket.is_held();
                self.socket.hold(!held);
            }
            KEY_F10 => {
                self.socket.hold(true);
                self.once = true;
            }
            KEY_F12 => self.photo = true,
            _ => {}
        }
    }

    fn draw(&mut self, desktop: &mut Desktop) -> Result<bool> {
        if let Some(held) = self.host.panel.hold.take() {
            self.socket.hold(held);
        }
        let held = self.socket.serve(&mut self.host);
        self.host.panel.held = held;
        self.host.tend();
        // Pictures begin at uneven moments, and the screen shows them at even ones.
        let now = self.beat.picture(Instant::now());
        let elapsed = now.saturating_duration_since(std::mem::replace(&mut self.last, now));
        // Animations go on while the game stands still.
        self.host.menu.clock += elapsed.as_secs_f64();
        if self.host.menu.waits && self.host.session.broken.is_none() {
            // What was clicked belongs to the next tick.
            let size = self.host.size;
            if let Err(fault) = self.host.describe_ui(size, false) {
                self.host.session.fault(&fault);
                self.host.session.broken = Some(fault);
            }
        }
        self.advance(held, elapsed);
        if std::mem::take(&mut self.host.session.played) {
            self.socket.hold(true);
        }
        let session = &mut self.host.session;
        let mut ends = session.quit;
        if let Some(proof) = &mut self.proof {
            self.failed = ends || !proof.ok;
            ends |= !proof.goes_on(&desktop.window)?;
        } else if ends || self.end.is_some_and(|end| session.tick.0 >= end) {
            self.failed = session.broken.is_some();
            ends = true;
        }
        if ends {
            return Ok(false);
        }
        let mouse = if held || session.broken.is_some() { Mouse::Visible } else { session.state.game.mouse() };
        let mouse = self.host.panel.mouse(mouse);
        self.host.session.controls.capture(mouse == Mouse::Captured);
        let menu = if self.host.panel.is_used() { &mut self.host.panel.menu } else { &mut self.host.menu };
        desktop.cursor(menu.cursor());
        desktop.text_field(menu.caret());
        if let Some(text) = menu.take_clipboard()
            && let Err(fault) = Clipboard::new().and_then(|mut clipboard| clipboard.set(&text))
        {
            self.host.session.once(&fault);
        }
        let is_drawn = self.host.session.settings.cursors.is_some() && self.host.session.broken.is_none();
        desktop.mouse_mode(match mouse {
            Mouse::Visible if is_drawn => MouseMode::Hidden,
            Mouse::Visible => MouseMode::Visible,
            Mouse::Hidden => MouseMode::Hidden,
            Mouse::Captured => MouseMode::Captured,
        });
        let full = self.host.session.preferences().is_full();
        if self.proof.is_none() && full != desktop.window.fullscreen().is_some() {
            desktop.fullscreen(full);
        }
        self.host.session.gamepad = crate::Gamepad::of(desktop.gamepad);
        self.rumble(held, elapsed, desktop);
        self.present(held, &desktop.window)?;
        if let Some(speaker) = &mut self.speaker {
            let session = &self.host.session;
            let wanted = session.preferences();
            session.heard_from(self.host.ear, |around| speaker.update(around, &wanted, &self.host.composer.library));
        }
        Ok(true)
    }

    /// Let the gamepads shake as the ticks have asked. A game that stands still lets them rest.
    fn rumble(&mut self, held: bool, elapsed: Duration, desktop: &mut Desktop) {
        let session = &mut self.host.session;
        let new = std::mem::take(&mut session.rumbles);
        if held || session.broken.is_some() {
            self.shaker.stop();
        }
        let share = session.preferences().rumble;
        let [strong, weak] = self.shaker.go_on(new, elapsed.as_secs_f64()).map(|motor| motor * share);
        desktop.rumble(strong, weak);
    }

    /// The ticks that are due.
    fn advance(&mut self, held: bool, elapsed: Duration) {
        let host = &mut self.host;
        let waits = host.session.settings.pauses && !host.session.controls.focused();
        if self.proof.is_some() {
            // The same picture all the time, whenever somebody looks.
            while self.end.is_some_and(|end| host.session.tick.0 < end) && host.session.broken.is_none() {
                host.step();
            }
        } else if held || waits {
            // This time is not caught up, and the picture is the last tick and not one between two.
            self.clock = Clock::default();
            if std::mem::take(&mut self.once) {
                host.step();
            }
        } else {
            let speed = self.speed * if self.slow { 0.25 } else { 1. } * pace(&host.session.state.game);
            for _ in 0..self.clock.advance(elapsed.mul_f64(speed)).steps {
                if host.session.quit || self.end.is_some_and(|end| host.session.tick.0 >= end) {
                    break;
                }
                host.step();
            }
        }
        let session = &mut self.host.session;
        let library = &self.host.composer.library;
        let (mut sounds, stingers) = (std::mem::take(&mut session.sounds), std::mem::take(&mut session.stingers));
        sounds.extend(self.host.menu.sounds.drain(..).map(|sound| Cue::plain(sound, library)));
        if let Some(speaker) = &mut self.speaker {
            session.heard_from(self.host.ear, |around| speaker.play(sounds, around, library));
            speaker.music(session.now.tune.as_ref(), stingers, library);
        }
    }

    fn shot(&self, held: bool) -> Shot {
        let session = &self.host.session;
        let mut shot = Shot::new(self.host.size);
        shot.exact = false;
        let waits = session.settings.pauses && !session.controls.focused();
        if !held && self.proof.is_none() {
            shot.weight = self.clock.fraction();
            if !waits && session.broken.is_none() && !session.is_played() {
                shot.motion = session.controls.unseen(shot.weight);
            }
        }
        if let Some(stage) = self.overlays.checked_sub(1).and_then(|n| crate::picture::STAGES.get(n)) {
            shot.overlays = stage.iter().map(|name| (*name).to_owned()).collect();
            shot.overlays.extend(session.settings.overlays.iter().cloned());
        }
        let speed = self.speed * if self.slow { 0.25 } else { 1. };
        match &session.broken {
            Some(fault) if cfg!(feature = "packaged") => {
                shot.notice = format!("Something went wrong, and the game cannot go on.\n\n{}", fault.cause);
            }
            Some(fault) => shot.notice = fault.to_string(),
            None if held => shot.caption = format!("held at tick {} (F9 goes on, F10 one tick)", session.tick.0),
            None if speed != 1. => shot.caption = format!("speed {speed}"),
            None => {}
        }
        shot
    }

    fn present(&mut self, held: bool, window: &Window) -> Result<()> {
        let Some(output) = &mut self.surface else { return Ok(()) };
        let size = output.gpu.frame_size(self.host.size);
        if output.next.as_ref().is_some_and(|frame| [frame.texture.width(), frame.texture.height()] != size) {
            // The size has changed meanwhile.
            output.acquire(self.host.size)?;
        }
        let next = output.next.take();
        let mut shot = self.shot(held);
        shot.size = size;
        let shown =
            if next.is_some() { self.host.show(&shot).map(Some) } else { self.host.prepare(&shot).map(|_| None) };
        let shown = match shown {
            Ok(shown) => shown,
            Err(fault) => {
                // The state can still be looked at with overlays, or be repaired.
                self.host.session.once(&fault);
                self.host.session.broken.get_or_insert(fault);
                return Ok(());
            }
        };
        if std::mem::take(&mut self.photo) {
            self.photograph(&shot);
        }
        let (Some(output), Some(shown), Some(frame)) = (&mut self.surface, shown, next) else { return Ok(()) };
        let mut encoder = output.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let target = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        output.blitter.copy(&output.gpu.device, &mut encoder, &shown, &target);
        output.gpu.submit(encoder)?;
        let wanted = self.proof.as_mut().is_some_and(|proof| proof.wants(size));
        let shown = wanted.then(|| output.gpu.arrived(output.gpu.bring(&frame.texture)?)).transpose()?;
        output.gpu.queue.present(frame);
        if let (Some(mut rgba), Some(proof)) = (shown, &mut self.proof) {
            if matches!(output.config.format, wgpu::TextureFormat::Bgra8Unorm) {
                rgba.chunks_exact_mut(4).for_each(|pixel| pixel.swap(0, 2));
            }
            let told = self.host.take(&Shot::new(self.host.size))?;
            proof.compare(window, &Pixels { width: size[0], height: size[1], rgba }, &told)?;
        }
        Ok(())
    }

    /// What the player sees, as a file.
    fn photograph(&mut self, shot: &Shot) {
        let folder = self.host.session.root.join(".x/shots");
        let file = folder.join(format!("{}-{}.png", G::NAME, self.host.session.tick.0));
        let done = std::fs::create_dir_all(&folder).map_err(Fault::from).and_then(|()| self.host.take(shot));
        match done.and_then(|picture| picture.write_png(&file)) {
            Ok(()) => println!("{}", file.display()),
            Err(fault) => self.host.session.fault(&fault),
        }
    }
}
