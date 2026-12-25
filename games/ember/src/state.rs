//! The state of the game, what changes it, and the order of a tick.
use crate::foes::{Foe, Kind};
use crate::keeper::{Player, Wish};
use agentengine_game::prelude::*;

/// Everything that a later tick depends on. Agents see it and set it by path.
#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
    pub random: Random,
    pub phase: Phase,
    /// Ticks since the phase began.
    pub since: u32,
    /// From 1. The last one is [`LAST`].
    pub wave: u32,
    /// Who still has to come in this wave.
    pub queue: Vec<Kind>,
    pub next_in: u32,
    pub score: u32,
    pub best: u32,
    pub kills: u32,
    /// How many were beaten in a row, and how long that still counts.
    pub combo: u32,
    pub combo_left: u32,
    /// Where the player last stood on ground that foes can reach.
    pub stood: Vec3,
    pub view: View,
    /// Of the camera, from an explosion or a blow. It goes back to zero.
    pub shake: f32,
    pub paused: bool,
    /// The game plays itself, see `bot.rs`.
    pub autopilot: bool,
    /// Ticks for which the marks of a hit and of a wound are still shown.
    pub hit_mark: u32,
    pub hurt_mark: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Phase {
    Title,
    /// Between two waves. The great fire heals.
    Lull,
    Fight,
    Dead,
    Won,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Walk during this tick: `x` to the right and `y` away from the camera, up to 1.
    Walk {
        x: f32,
        y: f32,
    },
    /// Turn the camera by so many degrees, to the left and up.
    Look {
        yaw: f32,
        pitch: f32,
    },
    Jump,
    Dash,
    /// Shoot in this tick, if the caster is ready. Send it in each tick to go on.
    Fire,
    /// Push everything in front away.
    Pulse,
    /// From the title, or once more.
    Begin,
    Pause,
    Quit,
}

/// Goes up and down between open and shut.
#[derive(Clone, Reflect, Component)]
#[reflect(default)]
#[derive(Default)]
pub struct Door {
    /// How far it goes to be open.
    pub travel: Vec3,
    /// Only foes open it.
    pub gate: bool,
    /// From 0, shut, to 1.
    pub open: f32,
    pub wanted: bool,
    pub home: Option<Vec3>,
}

/// A lamp that burns unevenly.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Flicker {
    pub energy: f32,
    pub seed: u32,
}

/// The light of something that bursts.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Flash {
    pub left: u32,
    pub of: u32,
    pub energy: f32,
}

/// Goes by itself after so many ticks, and gets smaller before.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Fading {
    pub left: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Gift {
    #[default]
    Heart,
    /// Three shots at once, and no heat.
    Charge,
}
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Pickup {
    pub kind: Gift,
    pub age: u32,
}

pub const LAST: u32 = 6;
const LULL: u32 = 300;

/// Who comes in a wave.
pub fn wave(number: u32) -> Vec<Kind> {
    let [husks, spitters, brutes] = match number {
        1 => [5, 0, 0],
        2 => [6, 2, 0],
        3 => [8, 3, 1],
        4 => [9, 5, 2],
        5 => [14, 7, 3],
        _ => [4, 2, 0],
    };
    [(Kind::Husk, husks), (Kind::Spitter, spitters), (Kind::Brute, brutes)]
        .into_iter()
        .flat_map(|(kind, count)| std::iter::repeat_n(kind, count))
        .collect()
}

impl Game for State {
    const NAME: &str = "ember";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Ember".into();
        settings.pauses = true;
        settings.background = Color::rgb(0.02, 0.03, 0.05);
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "pad left x"]).axis("ahead", ["s/w", "pad left y"]);
        keys.axis("turn", ["left/right", "pad right x"]).axis("tilt", ["down/up", "pad right y"]);
        keys.action("jump", ["space", "pad south"]).action("dash", ["shift", "pad east"]);
        keys.action("fire", ["mouse left", "j", "pad right trigger"]);
        keys.action("pulse", ["mouse right", "e", "pad left trigger"]);
        keys.action("pause", ["escape", "p", "pad start"]);
    }

    fn types(types: &mut Types) {
        types.add::<Player>().add::<crate::keeper::Weapon>().add::<Foe>().add::<Door>().add::<Flicker>();
        types.add::<Flash>().add::<Fading>().add::<Pickup>();
        types.add::<crate::fight::Bolt>().add::<crate::fight::Barrel>().add::<crate::fight::Urn>();
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.load("main")?;
        start.spawn(&mut world, "caster", "caster", ())?;
        let view = View { pitch: -8., arm: 3.6, side: 0.6, limits: [-60., 55.], ..View::default() };
        Ok(Self {
            world,
            physics: Physics::new(),
            navigation: Navigation::default(),
            random: start.random.clone(),
            phase: Phase::Title,
            since: 0,
            wave: 0,
            queue: Vec::new(),
            next_in: 0,
            score: 0,
            best: 0,
            kills: 0,
            combo: 0,
            combo_left: 0,
            stood: Vec3::new(0., 0., 5.),
            view,
            shake: 0.,
            paused: false,
            autopilot: false,
            hit_mark: 0,
            hurt_mark: 0,
        })
    }

    /// Compute one tick, a sixtieth of a second.
    fn step(&mut self, step: &mut Step<Command>) {
        let own = if self.autopilot { crate::bot::play(self) } else { Vec::new() };
        let mut wish = Wish::default();
        for command in step.commands.iter().chain(&own) {
            match command {
                Command::Walk { x, y } => wish.walk = Vec2::new(*x, *y).limit_length(1.),
                Command::Look { yaw, pitch } => self.view.turn(*yaw, *pitch),
                Command::Jump => wish.jump = true,
                Command::Dash => wish.dash = true,
                Command::Fire => wish.fire = true,
                Command::Pulse => wish.pulse = true,
                Command::Pause => self.paused = !self.paused && self.is_played(),
                Command::Quit => step.quit(),
                Command::Begin => {
                    let mut start = step.start(self.random.bits(), None);
                    match Self::new(&mut start) {
                        Ok(new) => *self = Self { best: self.best, autopilot: self.autopilot, ..new },
                        Err(fault) => return step.log(fault.to_string()),
                    }
                    self.enter(Phase::Lull);
                    step.sound("power", ()).pitch = 0.6;
                    step.music("music/night.wav");
                    return;
                }
            }
        }
        if self.paused {
            return;
        }
        self.since += 1;
        self.hit_mark = self.hit_mark.saturating_sub(1);
        self.hurt_mark = self.hurt_mark.saturating_sub(1);
        self.combo_left = self.combo_left.saturating_sub(1);
        if self.combo_left == 0 {
            self.combo = 0;
        }
        self.waves(step);
        self.steer(step, wish);
        self.foes(step);
        self.doors(step);
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        step.physics(&mut self.world, &mut self.physics);
        self.bolts(step);
        self.barrels(step);
        self.pickups(step);
        self.small_things(step);
        self.hold_weapon(step);
        self.follow();
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn mouse(&self) -> Mouse {
        if self.is_played() && !self.paused { Mouse::Captured } else { Mouse::Visible }
    }

    fn view(&self) -> Option<View> {
        Some(self.view)
    }

    /// What the player does becomes commands, so that agents and recordings can do the same.
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if !self.is_played() {
            return;
        }
        if input.pressed("pause") {
            send.push(Command::Pause);
        }
        if self.paused {
            return;
        }
        let walk = input.vector("right", "ahead");
        if walk != Vec2::ZERO {
            send.push(Command::Walk { x: walk.x, y: walk.y });
        }
        let stick = input.vector("turn", "tilt") * 2.6;
        let [yaw, pitch] = self.view.turned(input).unwrap_or_default();
        let (yaw, pitch) = (yaw - stick.x, pitch + stick.y * 0.7);
        if yaw != 0. || pitch != 0. {
            send.push(Command::Look { yaw, pitch });
        }
        for (name, command) in [("jump", Command::Jump), ("dash", Command::Dash), ("pulse", Command::Pulse)] {
            if input.pressed(name) {
                send.push(command);
            }
        }
        if input.held("fire") {
            send.push(Command::Fire);
        }
    }

    /// For the bots of `agentengine playtest`.
    fn playtest(&self, bot: &mut Bot) {
        bot.won(self.phase == Phase::Won);
        bot.lost(self.phase == Phase::Dead);
        bot.score(self.score);
        bot.progress(self.wave);
        if let Some((entity, _, own)) = self.player() {
            bot.player(entity, &self.world);
            bot.value("health", own.health);
        }
        bot.plan(|bot| crate::bot::advise(self, bot));
    }

    fn draw(&self, frame: &mut Frame) {
        self.show(frame);
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        self.menus(ui, send);
    }
}

impl State {
    pub fn is_played(&self) -> bool {
        matches!(self.phase, Phase::Lull | Phase::Fight)
    }
    pub fn enter(&mut self, phase: Phase) {
        (self.phase, self.since) = (phase, 0);
    }

    /// Who comes when, and when it is over.
    fn waves(&mut self, step: &mut Step<Command>) {
        match self.phase {
            Phase::Lull if self.since >= LULL => {
                self.enter(Phase::Fight);
                self.wave += 1;
                self.queue = wave(self.wave);
                self.random.shuffle(&mut self.queue);
                self.next_in = 30;
                step.sound("whoosh", ()).pitch = 0.5;
                step.log(json!({"wave": self.wave, "foes": self.queue.len()}));
                if self.wave == LAST {
                    self.last_wave(step);
                }
            }
            Phase::Fight => {
                self.next_in = self.next_in.saturating_sub(1);
                // They come in packs, each member through some gate. The next pack does not wait for the end of the
                // last one, but it comes early when nobody is left.
                let left = self.world.all::<Foe>().count();
                if self.next_in == 0 || (left == 0 && self.next_in > 45) {
                    let pack = if self.wave == LAST { 2 } else { 2 + (self.wave as usize * 3).div_ceil(2) };
                    for kind in self.queue.split_off(self.queue.len().saturating_sub(pack)) {
                        self.arrive(step, kind);
                    }
                    self.next_in = if self.wave == LAST { 330 } else { 300 - self.wave * 20 };
                }
                if self.queue.is_empty() && self.world.first::<Foe>().is_none() {
                    step.sound("win", ());
                    step.log(json!({"beaten": self.wave, "score": self.score, "health": self.player().map(|(_, _, own)| own.health.round())}));
                    self.enter(if self.wave == LAST { Phase::Won } else { Phase::Lull });
                    if self.phase == Phase::Won {
                        self.best = self.best.max(self.score);
                        self.dawn();
                    } else {
                        self.refill(step);
                    }
                }
            }
            _ => {}
        }
    }

    /// Before the next wave there is something to find, and new barrels.
    fn refill(&mut self, step: &mut Step<Command>) {
        for at in [Vec3::new(12., 1.6, 13.4), Vec3::new(-17., 5., -17.5)] {
            let taken = self.world.having::<(&Pickup, &Transform)>().into_iter().any(|entity| {
                self.world.get::<Transform>(entity).is_some_and(|place| place.position.distance_to(at) < 1.)
            });
            if !taken {
                step.spawn(&mut self.world, if at.y > 4. { "charge" } else { "heart" }, "", at);
            }
        }
        let left = self.world.all::<crate::fight::Barrel>().count();
        let places = [[-9.5, 0.6, -1.5], [9.2, 0.6, 3.6], [-2.6, 0.6, 12.5], [3.4, 0.6, -6.2], [-8., 0.6, 15.]];
        for [x, y, z] in places.into_iter().take(7_usize.saturating_sub(left)) {
            step.spawn(&mut self.world, "barrel", "", Vec3::new(x, y, z));
        }
    }

    /// The great fire turns cold.
    fn last_wave(&mut self, step: &mut Step<Command>) {
        let cold = Color::html("#58ffd6");
        self.kindle("cold_fire", cold);
        let at = Vec3::new(0., 2.4, -16.);
        step.spawn(&mut self.world, "abbot", "abbot", at);
        self.burst(step, at + Vec3::UP * 1.5, cold, 18.);
        step.sound("explosion", at).pitch = 0.5;
        self.shake = 1.;
    }

    /// Give the great fire in the middle another flame.
    fn kindle(&mut self, effect: &str, color: Color) {
        for name in ["great_fire", "great_fire.glow", "basin_coals"] {
            let Some(entity) = self.world.find(name) else { continue };
            if let Some(light) = self.world.get_mut::<Light>(entity) {
                light.color = color;
            }
            if let Some(emitter) = self.world.get_mut::<Emitter>(entity) {
                emitter.effect = effect.into();
            }
            if let Some(material) = self.world.get_mut::<Material>(entity) {
                material.emission = color;
            }
        }
    }

    /// The night is over.
    fn dawn(&mut self) {
        self.kindle("fire", Color::html("#ff8a3a"));
        self.world.each::<&mut Sky>(|_, sky| {
            *sky = Sky { mood: Mood::Dusk, sun: Some([7., 60.]), fog: Some(110.), exposure: 0.1, ..Sky::default() };
        });
    }

    fn doors(&mut self, step: &mut Step<Command>) {
        let mut who: Vec<(Vec3, bool)> = Vec::new();
        self.world.each::<(&Transform, &Foe)>(|_, (place, _)| who.push((place.position, true)));
        self.world.each::<(&Transform, &Player)>(|_, (place, _)| who.push((place.position, false)));
        let coming = self.phase == Phase::Fight && !self.queue.is_empty() && self.wave != LAST;
        self.world.each::<(&mut Transform, &mut Door)>(|_, (place, door)| {
            let home = *door.home.get_or_insert(place.position);
            let foot = Vec3::new(home.x, home.y - 1.4, home.z);
            let near =
                |reach: f64, foes: bool| who.iter().any(|(at, foe)| (*foe || !foes) && at.distance_to(foot) < reach);
            let wanted = if door.gate {
                coming || near(5.5, true) || (door.open > 0. && near(2.4, false))
            } else {
                near(3., false)
            };
            if wanted != door.wanted {
                door.wanted = wanted;
                step.sound("whoosh", home).pitch = if door.gate { 0.45 } else { 0.6 };
            }
            let speed = if door.gate { 0.02 } else { 0.055 };
            door.open = (door.open + if wanted { speed } else { -speed }).clamp(0., 1.);
            let eased = f64::from(door.open * door.open * (3. - 2. * door.open));
            place.position = home + door.travel * eased;
        });
    }

    fn pickups(&mut self, step: &mut Step<Command>) {
        let Some((player, _)) = self.world.first::<Player>() else { return };
        let middle = self.world.global(player).origin + Vec3::UP * 0.9;
        let mut near = Vec::new();
        self.world.each::<(&mut Transform, &mut Pickup)>(|entity, (place, pickup)| {
            pickup.age += 1;
            *place = place.turned(Vec3::UP, 3.);
            if pickup.age > 20 && place.position.distance_to(middle) < 1.4 {
                near.push((entity, place.position, pickup.kind));
            }
        });
        if !self.is_played() {
            return;
        }
        for (entity, at, kind) in near {
            let Some(own) = self.world.get_mut::<Player>(player) else { return };
            match kind {
                Gift::Heart if own.health >= 100. => continue,
                Gift::Heart => own.health = (own.health + 35.).min(100.),
                Gift::Charge => (own.charge, own.heat, own.jammed) = (480, 0., 0),
            }
            self.world.despawn(entity);
            step.sound(if kind == Gift::Heart { "coin" } else { "power" }, at);
            step.effect_for(&mut self.world, "healing", at - Vec3::UP * 0.6, 0.6);
        }
    }

    /// Lamps flicker, flashes end, shards go.
    fn small_things(&mut self, step: &mut Step<Command>) {
        let time = step.time;
        self.world.each::<(&mut Light, &Flicker)>(|entity, (light, flicker)| {
            let own = f64::from(flicker.seed) + entity.index() as f64 * 1.7;
            let wave = agentengine_game::math::real::sin(time * 9.1 + own)
                + agentengine_game::math::real::sin(time * 14.3 + own * 2.3) * 0.7
                + agentengine_game::math::real::sin(time * 3.7 + own * 0.7);
            light.energy = flicker.energy * (1. + wave as f32 * 0.07);
        });
        let mut over = Vec::new();
        self.world.each::<(&mut Light, &mut Flash)>(|entity, (light, flash)| {
            flash.left = flash.left.saturating_sub(1);
            let part = flash.left as f32 / flash.of.max(1) as f32;
            light.energy = flash.energy * part * part;
            if flash.left == 0 {
                over.push(entity);
            }
        });
        self.world.each::<(&mut Transform, &mut Fading)>(|entity, (place, fading)| {
            fading.left = fading.left.saturating_sub(1);
            if fading.left < 30 {
                place.scale = Vec3::ONE * f64::from(fading.left.max(1) as f32 / 30.);
            }
            if fading.left == 0 {
                over.push(entity);
            }
        });
        for entity in over {
            self.world.despawn(entity);
        }
    }
}
