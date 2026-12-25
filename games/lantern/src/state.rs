//! The state of the game, what changes it, and what the player sees.
use agentengine_game::physics::Filter2;
use agentengine_game::prelude::*;
use agentengine_game::sprite::Occluder2;
use agentengine_game::ui::Align;

/// The scene files of the levels, in their order.
const LEVELS: [&str; 2] = ["one", "two"];
const NAMES: [&str; 2] = ["The garden", "The tower"];
/// Ticks from the death of the hero until it stands at the last lamp again.
const DYING: u32 = 45;
/// Ticks from a burning beacon to the next level.
const LEAVING: u32 = 150;
/// Half of the size of the hero.
const HERO: Vec2 = Vec2::new(0.25, 0.4);

/// How it feels, in `tune.toml`.
#[derive(Reflect)]
struct Tune {
    gravity: f32,
    fall: f32,
    run: f32,
    jump: f32,
    #[reflect(min = 0, max = 1)]
    cut: f32,
    coyote: u32,
    buffer: u32,
    dash: f32,
    #[reflect(min = 1)]
    dash_ticks: u32,
    dash_rest: u32,
    bounce: f32,
}
static TUNE: Tuning<Tune> = Tuning::new("tune.toml", include_str!("../tune.toml"));

/// Everything that a later tick depends on. Agents see it and set it by path.
#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub physics: Physics2,
    pub page: Page,
    /// From 0.
    pub level: u32,
    /// Ticks that were played, without menus.
    pub played: u32,
    pub deaths: u32,
    pub embers: u32,
    /// All that have been in the levels so far.
    pub embers_of: u32,
    /// How many there were at the start of this level.
    pub embers_before: u32,
    /// Where the hero comes back.
    pub back: Vec2,
    /// The fewest ticks for both levels.
    pub best: Option<u32>,
    /// Counts from the beacon to the next level.
    pub leaving: u32,
    /// Counts from the start of a level, for the picture.
    pub since: u32,
}

#[derive(Clone, Copy, PartialEq, Reflect, Debug)]
pub enum Page {
    Title,
    Playing,
    Paused,
    Won,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Run during this tick: 1 to the right, -1 to the left.
    Walk(f32),
    Jump,
    /// The button is let go: the jump ends lower.
    Release,
    /// To where the hero looks.
    Dash,
    /// From the title: begin with the first level.
    Play,
    Pause,
    Resume,
    /// This level again from its start.
    Again,
    Title,
    Quit,
}

/// Whom the player moves.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Hero {
    /// 1 to the right, -1 to the left.
    pub looks: f32,
    /// Ticks in which a jump still counts.
    pub coyote: u32,
    /// Ticks for which a jump is remembered.
    pub buffer: u32,
    /// Ticks of the dash that are left.
    pub dash: u32,
    pub dash_rest: u32,
    /// One dash until the ground.
    pub can_dash: bool,
    /// How fast it fell in the last tick.
    pub fell: f32,
    pub has_key: bool,
    /// Ticks until it is back, or 0.
    pub dying: u32,
}

/// An enemy on the ground: goes to and fro, and runs at a hero in front of it.
#[derive(Clone, Reflect, Component)]
#[reflect(default)]
pub struct Shade {
    pub looks: f32,
    pub speed: f32,
    /// How far it sees.
    pub sees: f32,
    pub charges: bool,
}
impl Default for Shade {
    fn default() -> Self {
        Self { looks: -1., speed: 1.6, sees: 5., charges: false }
    }
}

/// An enemy in the air: a light wakes it, and it flies there. It loses interest far from home.
#[derive(Clone, Reflect, Component)]
#[reflect(default)]
pub struct Moth {
    pub sees: f32,
    /// How far from its home it follows.
    pub range: f32,
    pub speed: f32,
    pub awake: bool,
    pub home: Option<Vec2>,
    pub velocity: Vec2,
}
impl Default for Moth {
    fn default() -> Self {
        Self { sees: 5., range: 5.5, speed: 3.4, awake: false, home: None, velocity: Vec2::ZERO }
    }
}

/// Moves from its place to `by` and back.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Lift {
    pub by: Vec2,
    /// For one way.
    pub seconds: f32,
    pub home: Option<Vec2>,
    pub time: f32,
}

#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Spikes {}

#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Key {}

#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Door {
    pub open: bool,
}

/// A place to come back to, once it burns.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Lamp {
    pub lit: bool,
}

#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Beacon {
    pub lit: bool,
}

#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Ember {}

/// Swings around its place.
#[derive(Clone, Reflect, Component)]
pub struct Sway {
    pub degrees: f32,
    pub seconds: f32,
}

/// A flame: its light goes to `energy` and flickers.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Glow {
    pub energy: f32,
    pub now: f32,
}

impl Game for State {
    const NAME: &str = "lantern";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Lantern".into();
        settings.background = Color::html("#0b1030");
        settings.pauses = true;
        settings.tables.push(&TUNE);
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "left/right", "pad left x", "pad left/pad right"])
            .action("jump", ["space", "w", "up", "pad south"])
            .action("dash", ["shift", "x", "k", "pad west", "pad right shoulder"])
            .action("pause", ["escape", "p", "pad start"]);
    }

    fn types(types: &mut Types) {
        types.add::<Hero>().add::<Shade>().add::<Moth>().add::<Lift>().add::<Spikes>().add::<Key>().add::<Door>();
        types.add::<Lamp>().add::<Beacon>().add::<Ember>().add::<Sway>().add::<Glow>();
    }

    fn new(start: &mut Start) -> Result<Self> {
        let asked = start.scene.as_deref().and_then(|name| LEVELS.iter().position(|level| *level == name));
        let level = asked.unwrap_or(0);
        let world = start.load(LEVELS[level])?;
        let mut physics = Physics2::new();
        physics.gravity = Vec2::new(0., -TUNE.gravity);
        let back = world.first::<Hero>().and_then(|(hero, _)| world.get::<Transform2>(hero)).map(|at| at.position);
        Ok(Self {
            embers_of: world.all::<Ember>().count() as u32,
            back: back.ok_or_else(|| Fault::new("the level has no entity with `hero`"))?,
            world,
            physics,
            page: if asked.is_some() { Page::Playing } else { Page::Title },
            level: level as u32,
            played: 0,
            deaths: 0,
            embers: 0,
            embers_before: 0,
            best: None,
            leaving: 0,
            since: 0,
        })
    }

    /// Compute one tick, a sixtieth of a second.
    fn step(&mut self, step: &mut Step<Command>) {
        let (mut walk, mut jump, mut release, mut dash) = (0., false, false, false);
        for command in step.commands {
            match (command, self.page) {
                (Command::Walk(by), _) => walk = by.clamp(-1., 1.),
                (Command::Jump, _) => jump = true,
                (Command::Release, _) => release = true,
                (Command::Dash, _) => dash = true,
                (Command::Play, _) => {
                    self.enter(step, 0);
                    (self.played, self.deaths) = (0, 0);
                    self.page = Page::Playing;
                }
                (Command::Pause, Page::Playing) => self.page = Page::Paused,
                (Command::Resume, Page::Paused) => self.page = Page::Playing,
                (Command::Again, Page::Paused) => {
                    self.enter(step, self.level);
                    self.page = Page::Playing;
                }
                (Command::Title, _) => {
                    self.enter(step, 0);
                    self.page = Page::Title;
                }
                (Command::Quit, _) => step.quit(),
                (Command::Pause | Command::Resume | Command::Again, _) => {}
            }
        }
        self.since += 1;
        self.shine(step);
        // Nothing moves behind a menu, but on the title the wind goes on.
        let rests = matches!(self.page, Page::Paused);
        self.world.each::<&mut SpriteAnimation>(|_, animation| animation.speed = if rests { 0. } else { 1. });
        if self.page != Page::Playing {
            return;
        }
        if self.leaving == 0 {
            self.played += 1;
        } else {
            (walk, jump, dash) = (0., false, false);
        }
        self.ride(step);
        self.steer(step, walk, jump, release, dash);
        self.shades(step);
        step.physics2(&mut self.world, &mut self.physics);
        self.moths(step);
        self.land(step);
        self.touch(step);
        self.look();
        self.leave(step);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    /// What the player does becomes commands, so that agents and recordings can do the same.
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if self.page != Page::Playing {
            return;
        }
        let walk = input.axis("right");
        if walk != 0. {
            send.push(Command::Walk(walk));
        }
        if input.pressed("jump") {
            send.push(Command::Jump);
        }
        if input.released("jump") {
            send.push(Command::Release);
        }
        if input.pressed("dash") {
            send.push(Command::Dash);
        }
        if input.pressed("pause") {
            send.push(Command::Pause);
        }
    }

    /// For the bots of `agentengine playtest`.
    fn playtest(&self, bot: &mut Bot) {
        bot.won(self.page == Page::Won);
        bot.deaths(self.deaths);
        // A key is half of the way through a level.
        let has_key = self.world.first::<Hero>().is_some_and(|(_, hero)| hero.has_key);
        bot.progress(f64::from(self.level) + if has_key { 0.5 } else { 0. });
        bot.value("embers", self.embers);
    }

    fn draw(&self, frame: &mut Frame) {
        // Dark at both ends of a level.
        let out = (self.leaving as f32 / LEAVING as f32 * 3. - 2.).max(0.);
        let into = 1. - self.since as f32 / 30.;
        let dark = if self.page == Page::Won { 0.55 } else { out.max(into) };
        if dark > 0. {
            let all = Rect2::new(Vec2::ZERO, frame.size);
            frame.rect(all, Color::html("#070a1c").with_alpha(dark.into()));
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        match self.page {
            Page::Title => {
                ui.anchor(Anchor::Center).width(420).align(Align::Center).id("title").panel(|ui| {
                    ui.title("Lantern");
                    ui.caption("Carry the light to the beacons");
                    ui.space(8);
                    if ui.primary().autofocus().button("Play").clicked() {
                        send.push(Command::Play);
                    }
                    if ui.button("Quit").clicked() {
                        send.push(Command::Quit);
                    }
                    ui.space(4);
                    ui.caption("Run: A D or arrows    Jump: Space    Dash: Shift");
                    if let Some(best) = self.best {
                        ui.caption(format!("Best time {}", time(best)));
                    }
                });
                return;
            }
            Page::Paused => {
                ui.anchor(Anchor::Center).width(320).id("paused").panel(|ui| {
                    ui.heading("Paused");
                    if ui.primary().autofocus().button("Resume").clicked() || ui.back() {
                        send.push(Command::Resume);
                    }
                    if ui.button("Level again").clicked() {
                        send.push(Command::Again);
                    }
                    if ui.button("To the title").clicked() {
                        send.push(Command::Title);
                    }
                });
            }
            Page::Won => {
                ui.anchor(Anchor::Center).width(580).align(Align::Center).id("won").panel(|ui| {
                    ui.title("Both beacons burn");
                    ui.heading(time(self.played));
                    if self.best == Some(self.played) {
                        ui.badge("Best time");
                    }
                    ui.label(format!("{} of {} embers, {} deaths", self.embers, self.embers_of, self.deaths));
                    ui.space(8);
                    if ui.primary().autofocus().button("Play again").clicked() {
                        send.push(Command::Play);
                    }
                    if ui.button("To the title").clicked() || ui.back() {
                        send.push(Command::Title);
                    }
                });
                return;
            }
            Page::Playing => {}
        }
        ui.id("hud").hud(|ui| {
            let (score, time) = (format!("{} / {} embers", self.embers, self.embers_of), time(self.played));
            ui.anchor(Anchor::TopLeft).id("score").column(|ui| ui.strong().text_size(24).label(&score));
            ui.anchor(Anchor::TopRight).id("time").column(|ui| ui.strong().text_size(24).label(&time));
            if self.since < 150 {
                let name = NAMES[self.level as usize % NAMES.len()];
                ui.anchor(Anchor::Top).offset(0, 90).id("name").column(|ui| ui.title(name));
            }
        });
    }
}

impl State {
    /// Put the entities of a level in the place of those that are there.
    fn enter(&mut self, step: &mut Step<Command>, level: u32) {
        let name = LEVELS[level as usize];
        match Self::new(&mut step.start(0, Some(name))) {
            Ok(new) => {
                let again = level == self.level;
                let (embers, of) = match (level, again) {
                    (0, _) => (0, 0),
                    (_, true) => (self.embers_before, self.embers_of - new.embers_of),
                    _ => (self.embers, self.embers_of),
                };
                let old = std::mem::replace(self, new);
                (self.played, self.deaths, self.best) = (old.played, old.deaths, old.best);
                (self.embers, self.embers_before) = (embers, embers);
                self.embers_of += of;
                step.log(json!({"level": name}));
            }
            Err(fault) => step.log(fault.to_string()),
        }
    }

    fn hero(&self) -> Option<(Entity, Vec2)> {
        let (hero, _) = self.world.first::<Hero>()?;
        Some((hero, self.world.get::<Transform2>(hero)?.position))
    }

    /// Flames and what hangs.
    fn shine(&mut self, step: &Step<Command>) {
        let time = step.time;
        self.world.each::<(&mut Glow, &mut Light2)>(|entity, (glow, light)| {
            glow.now += (glow.energy - glow.now) * 0.08;
            let own = entity.index() as f64 * 1.7;
            light.energy = glow.now * (1. + 0.05 * wave(time * 9. + own) + 0.03 * wave(time * 23. + own)) as f32;
        });
        self.world.each::<(&Sway, &mut Transform2)>(|entity, (sway, place)| {
            let turn = time / f64::from(sway.seconds) * std::f64::consts::TAU;
            place.degrees = sway.degrees * wave(turn + entity.index() as f64) as f32;
        });
    }

    /// Lifts get the velocity that brings them to their place in the next tick, so that they carry the hero.
    fn ride(&mut self, step: &Step<Command>) {
        self.world.each::<(&mut Lift, &Transform2, &mut Body2)>(|_, (lift, place, body)| {
            let home = *lift.home.get_or_insert(place.position);
            lift.time += step.seconds as f32;
            let turn = f64::from(lift.time / lift.seconds.max(0.1)) * std::f64::consts::PI;
            let part = 0.5 - 0.5 * wave(turn + std::f64::consts::FRAC_PI_2);
            body.velocity = (home + lift.by * part - place.position) / step.seconds;
        });
    }

    fn steer(&mut self, step: &mut Step<Command>, walk: f32, jump: bool, release: bool, dash: bool) {
        let Some((entity, at)) = self.hero() else { return };
        let mut hero = self.world.get::<Hero>(entity).cloned().unwrap_or_default();
        let Some(body) = self.world.get_mut::<Character2>(entity) else { return };
        let mut effect = None;
        if hero.dying > 0 {
            body.walk = Vec2::ZERO;
            body.velocity = Vec2::ZERO;
            body.gravity_scale = 0.;
        } else {
            body.gravity_scale = 1.;
            if hero.looks == 0. {
                hero.looks = 1.;
            }
            if walk != 0. && hero.dash == 0 {
                hero.looks = walk.signum();
            }
            if body.on_ground {
                hero.coyote = TUNE.coyote;
                hero.can_dash = true;
            }
            hero.buffer = if jump { TUNE.buffer } else { hero.buffer };
            if dash && hero.can_dash && hero.dash_rest == 0 {
                hero.dash = TUNE.dash_ticks;
                hero.dash_rest = TUNE.dash_ticks + TUNE.dash_rest;
                hero.can_dash = false;
                step.sound("whoosh", ()).pitch = 1.3;
            }
            body.walk = Vec2::new(walk * TUNE.run, 0.);
            if hero.dash > 0 {
                hero.dash -= 1;
                let speed = if hero.dash == 0 { TUNE.run } else { TUNE.dash };
                body.walk = Vec2::new(hero.looks * speed, 0.);
                body.velocity = body.walk;
            } else if hero.buffer > 0 && hero.coyote > 0 {
                (hero.buffer, hero.coyote) = (0, 0);
                // In the air, shortly after an edge, the physics would not let it jump.
                match body.on_ground {
                    true => body.jump = TUNE.jump,
                    false => body.velocity.y = TUNE.jump,
                }
                step.sound("jump", ()).volume = 0.6;
                effect = Some(("land", at - Vec2::new(0., HERO.y)));
            } else if release && body.velocity.y > 0. {
                body.velocity.y *= TUNE.cut;
            }
            body.velocity.y = body.velocity.y.max(-TUNE.fall);
            hero.fell = -body.velocity.y;
            hero.coyote = hero.coyote.saturating_sub(1);
            hero.buffer = hero.buffer.saturating_sub(1);
            hero.dash_rest = hero.dash_rest.saturating_sub(1);
        }
        let trail = hero.dash > 0;
        self.world.insert(entity, hero);
        for part in self.world.children(entity).to_vec() {
            if let Some(emitter) = self.world.get_mut::<Emitter>(part) {
                emitter.on = trail;
            }
        }
        if let Some((name, at)) = effect {
            step.effect(&mut self.world, name, at);
        }
    }

    fn shades(&mut self, step: &mut Step<Command>) {
        let Some((_, hero)) = self.hero() else { return };
        for entity in self.world.having::<(&Shade, &Character2, &Transform2)>() {
            let Some(at) = self.world.get::<Transform2>(entity).map(|place| place.position) else { continue };
            let Some(mut shade) = self.world.get::<Shade>(entity).cloned() else { continue };
            let ahead = at + Vec2::new(shade.looks * 0.5, 0.);
            let floor = self.physics.ray(ahead, Vec2::new(0., -1.), 0.9, &Filter2::on("default"));
            let Some(body) = self.world.get_mut::<Character2>(entity) else { continue };
            let wall = body.wall.is_some_and(|away| away.x * shade.looks < 0.);
            if body.on_ground && (floor.is_none() || wall) {
                shade.looks = -shade.looks;
                shade.charges = false;
            }
            let to = hero - at;
            let sees = to.y.abs() < 1.2 && to.x * shade.looks > 0. && to.x.abs() < shade.sees;
            if sees && !shade.charges {
                step.sound("blip", ()).pitch = 0.6;
            }
            shade.charges = sees;
            let speed = shade.speed * if sees { 2.6 } else { 1. };
            body.walk = Vec2::new(shade.looks * speed, 0.);
            if let Some(sprite) = self.world.get_mut::<Sprite>(entity) {
                sprite.flip_x = shade.looks > 0.;
            }
            if let Some(animation) = self.world.get_mut::<SpriteAnimation>(entity) {
                animation.play(if sees { "charge" } else { "walk" });
            }
            self.world.insert(entity, shade);
        }
    }

    fn moths(&mut self, step: &mut Step<Command>) {
        let Some((entity, hero)) = self.hero() else { return };
        let dying = self.world.get::<Hero>(entity).is_some_and(|hero| hero.dying > 0);
        let mut woke = false;
        self.world.each::<(&mut Moth, &mut Transform2, &mut Sprite, &mut SpriteAnimation)>(
            |entity, (moth, place, sprite, animation)| {
                let home = *moth.home.get_or_insert(place.position);
                let far = (hero - home).length() > f64::from(moth.range) || dying;
                if !moth.awake && !far && (hero - place.position).length() < f64::from(moth.sees) {
                    moth.awake = true;
                    woke = true;
                } else if moth.awake && far {
                    moth.awake = false;
                }
                let goal = if moth.awake { hero } else { home };
                let to = goal - place.position;
                let own = entity.index() as f64;
                let flutter =
                    Vec2::new(wave(step.time * 5. + own) as f32, wave(step.time * 7.3 + own * 2.) as f32) * 1.6;
                let still = !moth.awake && to.length() < 0.1;
                let wanted = if still { Vec2::ZERO } else { to.limit_length(1.) * f64::from(moth.speed) + flutter };
                moth.velocity = moth.velocity.move_toward(wanted, 9. * step.seconds);
                place.position += moth.velocity * step.seconds;
                if to.x.abs() > 0.1 {
                    sprite.flip_x = to.x < 0.;
                }
                animation.play(if still { "sleep" } else { "fly" });
            },
        );
        if woke {
            step.sound("blip", ()).pitch = 1.7;
        }
    }

    /// Dust, and the sound of feet.
    fn land(&mut self, step: &mut Step<Command>) {
        let Some((entity, at)) = self.hero() else { return };
        let fell = self.world.get::<Hero>(entity).map_or(0., |hero| hero.fell);
        let ground = self.world.get::<Character2>(entity).is_some_and(|body| body.on_ground);
        if ground && fell > 6. {
            step.sound("land", ()).volume = (fell / 17.).min(1.);
            step.effect(&mut self.world, "land", at - Vec2::new(0., HERO.y));
        }
        if ground && step.sprite_events.iter().any(|event| event.entity == entity && event.name == "step") {
            step.sound("step", ()).volume = 0.35;
        }
    }

    /// Everything that happens when the hero meets something.
    fn touch(&mut self, step: &mut Step<Command>) {
        let Some((entity, at)) = self.hero() else { return };
        let mut hero = self.world.get::<Hero>(entity).cloned().unwrap_or_default();
        if hero.dying > 0 {
            hero.dying -= 1;
            let back = hero.dying == 0;
            self.world.insert(entity, hero);
            if back {
                self.world.with(entity, Transform2::at(self.back));
                step.cut(entity);
                step.sound("blip", ()).pitch = 1.2;
            }
            return;
        }
        if self.leaving > 0 {
            return;
        }
        let touches = |world: &World, other: Entity, offset: Vec2, half: Vec2| {
            let Some(place) = world.get::<Transform2>(other) else { return false };
            let off = (place.position + offset - at).abs();
            off.x < half.x + HERO.x && off.y < half.y + HERO.y
        };
        let mut dies = at.y < -1.;
        for spikes in self.world.having::<&Spikes>() {
            dies |= touches(&self.world, spikes, Vec2::new(0., -0.25), Vec2::new(0.3, 0.15));
        }
        for (enemy, half) in self.enemies() {
            if !touches(&self.world, enemy, Vec2::ZERO, half) {
                continue;
            }
            let below = self.world.get::<Transform2>(enemy).is_some_and(|place| place.position.y < at.y - 0.25);
            if hero.dash > 0 || (below && hero.fell > 0.5) {
                let place = self.world.get::<Transform2>(enemy).map_or(at, |place| place.position);
                self.world.despawn(enemy);
                step.effect(&mut self.world, "poof", place);
                step.sound("hit", ());
                step.log(json!({"beaten": enemy.index()}));
                if hero.dash == 0
                    && let Some(body) = self.world.get_mut::<Character2>(entity)
                {
                    body.velocity.y = TUNE.bounce;
                }
                hero.can_dash = true;
                self.shake(0.35);
            } else {
                dies = true;
            }
        }
        if dies {
            hero = Hero { dying: DYING, looks: hero.looks, has_key: hero.has_key, ..Hero::default() };
            self.world.insert(entity, hero);
            self.deaths += 1;
            step.sound("hurt", ());
            step.effect(&mut self.world, "death", at);
            step.log(json!({"died": self.deaths, "at": [at.x, at.y]}));
            self.shake(0.8);
            return;
        }
        for ember in self.world.having::<&Ember>() {
            if touches(&self.world, ember, Vec2::ZERO, Vec2::splat(0.3)) {
                let place = self.world.get::<Transform2>(ember).map_or(at, |place| place.position);
                self.world.despawn(ember);
                self.embers += 1;
                step.sound("coin", ()).volume = 0.6;
                step.effect(&mut self.world, "light", place);
            }
        }
        for lamp in self.world.having::<&Lamp>() {
            let lit = self.world.get::<Lamp>(lamp).is_some_and(|lamp| lamp.lit);
            if !lit && touches(&self.world, lamp, Vec2::new(0., 1.), Vec2::new(0.4, 1.)) {
                self.world.insert(lamp, Lamp { lit: true });
                self.back = self.world.get::<Transform2>(lamp).map_or(at, |place| place.position) + Vec2::new(0., 0.44);
                self.kindle(step, lamp, 1.4);
                step.sound("power", ()).volume = 0.7;
            }
        }
        for key in self.world.having::<&Key>() {
            if !hero.has_key && touches(&self.world, key, Vec2::ZERO, Vec2::splat(0.4)) {
                hero.has_key = true;
                step.sound("power", ()).pitch = 1.4;
                step.effect(&mut self.world, "light", at);
                step.log("has the key");
            }
            if hero.has_key {
                // It floats behind the hero.
                let goal = at + Vec2::new(-0.9 * hero.looks, 0.5 + 0.1 * wave(step.time * 4.) as f32);
                if let Some(place) = self.world.get_mut::<Transform2>(key) {
                    place.position = place.position.lerp(goal, 0.12);
                }
            }
        }
        for door in self.world.having::<&Door>() {
            let shut = self.world.get::<Door>(door).is_some_and(|door| !door.open);
            if shut && hero.has_key && touches(&self.world, door, Vec2::ZERO, Vec2::new(1.2, 1.)) {
                hero.has_key = false;
                for key in self.world.having::<&Key>() {
                    self.world.despawn(key);
                }
                self.world.insert(door, Door { open: true });
                self.world.remove::<Collider2>(door);
                self.world.remove::<Occluder2>(door);
                if let Some(animation) = self.world.get_mut::<SpriteAnimation>(door) {
                    animation.play("open");
                }
                step.sound("explosion", ()).volume = 0.3;
                step.log("the door opens");
                self.shake(0.4);
            }
        }
        for beacon in self.world.having::<&Beacon>() {
            if touches(&self.world, beacon, Vec2::new(0., 1.), Vec2::new(0.6, 1.)) {
                self.world.insert(beacon, Beacon { lit: true });
                self.kindle(step, beacon, 2.2);
                self.leaving = 1;
                step.sound("win", ());
                step.log(json!({"beacon": self.level, "ticks": self.played}));
                self.shake(0.5);
            }
        }
        self.world.insert(entity, hero);
    }

    fn enemies(&mut self) -> Vec<(Entity, Vec2)> {
        let shades = self.world.having::<&Shade>().into_iter().map(|entity| (entity, Vec2::new(0.32, 0.28)));
        let shades: Vec<_> = shades.collect();
        let moths = self.world.having::<&Moth>().into_iter().map(|entity| (entity, Vec2::new(0.28, 0.22)));
        shades.into_iter().chain(moths).collect()
    }

    /// A lamp or a beacon begins to burn.
    fn kindle(&mut self, step: &mut Step<Command>, entity: Entity, energy: f32) {
        if let Some(animation) = self.world.get_mut::<SpriteAnimation>(entity) {
            animation.play("lit");
        }
        if let Some(sprite) = self.world.get_mut::<Sprite>(entity) {
            sprite.tint = Color::WHITE;
        }
        let foot = self.world.get::<Transform2>(entity).map_or(Vec2::ZERO, |place| place.position);
        for part in self.world.children(entity).to_vec() {
            if let Some(glow) = self.world.get_mut::<Glow>(part) {
                glow.energy = energy;
                let up = self.world.get::<Transform2>(part).map_or(Vec2::ZERO, |place| place.position);
                step.effect(&mut self.world, "light", foot + up);
            }
            if let Some(emitter) = self.world.get_mut::<Emitter>(part) {
                emitter.on = true;
            }
        }
    }

    fn shake(&mut self, by: f32) {
        self.world.each::<&mut Camera2>(|_, camera| camera.shake(by));
    }

    /// The hero as it moves.
    fn look(&mut self) {
        let Some((entity, _)) = self.hero() else { return };
        let Some(hero) = self.world.get::<Hero>(entity).cloned() else { return };
        let Some(body) = self.world.get::<Character2>(entity).cloned() else { return };
        let clip = match () {
            () if hero.dash > 0 => "dash",
            () if !body.on_ground && body.velocity.y > 0. => "jump",
            () if !body.on_ground => "fall",
            () if body.velocity.x.abs() > 0.6 => "run",
            () => "idle",
        };
        if let Some(animation) = self.world.get_mut::<SpriteAnimation>(entity) {
            animation.play(clip);
        }
        if let Some(sprite) = self.world.get_mut::<Sprite>(entity) {
            sprite.flip_x = hero.looks < 0.;
            sprite.dissolve = if hero.dying > 0 { 1. - hero.dying as f32 / DYING as f32 } else { 0. };
        }
        for part in self.world.children(entity).to_vec() {
            if self.world.has::<Light2>(part) {
                let energy = if hero.dying > 0 { 0. } else { 1.5 };
                self.world.get_mut::<Glow>(part).into_iter().for_each(|glow| glow.energy = energy);
                self.world.with(part, Transform2::at(Vec2::new(0.2 * hero.looks.signum(), -0.02)));
            }
        }
    }

    /// From the beacon to the next level, or to the end.
    fn leave(&mut self, step: &mut Step<Command>) {
        if self.leaving == 0 {
            return;
        }
        self.leaving += 1;
        if self.leaving < LEAVING {
            return;
        }
        if self.level as usize + 1 < LEVELS.len() {
            self.enter(step, self.level + 1);
        } else {
            self.page = Page::Won;
            self.best = Some(self.best.map_or(self.played, |best| best.min(self.played)));
            step.log(json!({"won": self.played, "embers": self.embers, "deaths": self.deaths}));
        }
    }
}

/// A sine that is the same on every computer.
fn wave(angle: f64) -> f64 {
    Vec2::from_angle(angle).y()
}

/// Minutes, seconds and hundredths.
fn time(ticks: u32) -> String {
    format!("{}:{:02}.{:02}", ticks / 3600, ticks / 60 % 60, ticks % 60 * 100 / 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game that runs in the first level, with the hero on the ground.
    fn play() -> Result<Play<State>> {
        let mut play = Play::<State>::new(1)?;
        play.send(Command::Play).step(30);
        Ok(play)
    }

    fn at(state: &State) -> Vec2 {
        state.hero().map_or(Vec2::ZERO, |(_, place)| place)
    }

    fn ground(state: &State) -> bool {
        state.hero().is_some_and(|(hero, _)| state.world.get::<Character2>(hero).unwrap().on_ground)
    }

    fn lift(state: &State) -> f32 {
        let lift = state.world.find("lift").unwrap();
        state.world.get::<Transform2>(lift).unwrap().position.x
    }

    #[test]
    fn a_jump_shortly_after_the_edge_still_counts() -> Result<()> {
        for (late, jumps) in [(3, true), (12, false)] {
            let mut play = play()?;
            play.set("world/player/transform2/position", json!([13, 5]))?;
            play.step(2).until(200, ground)?;
            play.axis("right", 1.);
            play.until(200, |state| !ground(state))?;
            play.step(late);
            let before = at(play.game()).y;
            play.press("jump").step(4);
            assert_eq!(at(play.game()).y > before, jumps, "a jump {late} ticks after the edge");
        }
        Ok(())
    }

    #[test]
    fn the_first_level_can_be_won_without_a_death() -> Result<()> {
        let mut play = Play::<State>::new(1)?;
        play.send(Command::Play).step(1).axis("right", 1.);
        for edge in [8.6, 15.9, 20.3] {
            play.until(200, |state| at(state).x > edge)?;
            play.send(Command::Jump).step(1);
        }
        // Onto the lift, and off again at its other end.
        play.until(300, |state| at(state).x > 34.4)?;
        play.axis("right", 0.);
        play.until(400, |state| lift(state) < 36.75)?;
        play.axis("right", 1.).step(3).send(Command::Jump).step(14).axis("right", 0.);
        play.until(60, ground)?;
        play.until(300, |state| lift(state) > 41.1)?;
        play.axis("right", 1.).step(2).send(Command::Jump);
        play.until(100, |state| at(state).x > 44.)?;
        // Up to the key, and back.
        play.axis("right", 0.).step(20).axis("right", 1.);
        for edge in [45.6, 48.6] {
            play.until(100, |state| at(state).x > edge)?;
            play.send(Command::Jump).step(1);
        }
        play.until(100, |state| at(state).x > 51.6)?;
        play.axis("right", 0.).until(100, ground)?;
        play.axis("right", -1.).step(1).send(Command::Jump);
        play.until(200, |state| state.hero().is_some_and(|(hero, _)| state.world.get::<Hero>(hero).unwrap().has_key))?;
        play.axis("right", 1.);
        play.until(200, |state| at(state).x > 48.4)?;
        play.send(Command::Jump).step(1);
        // Over the wide gap with a dash, through the door to the beacon.
        play.until(300, |state| at(state).x > 58.6)?;
        play.send(Command::Jump).step(20).send(Command::Dash);
        play.until(600, |state| state.leaving > 0)?;
        play.check()?;
        assert_eq!(play.game().deaths, 0);
        play.axis("right", 0.);
        play.until(300, |state| state.level == 1 && state.leaving == 0)?;
        play.step(30);
        assert!(play.shows("The tower")?);
        Ok(())
    }

    #[test]
    fn the_end_page_shows_the_time() -> Result<()> {
        let mut play = play()?;
        play.game_mut().page = Page::Won;
        play.game_mut().played = 3050;
        play.step(2);
        assert!(play.shows("0:50.83")?);
        play.check()?;
        play.press("enter").step(2);
        assert_eq!(play.game().page, Page::Playing);
        Ok(())
    }
}
