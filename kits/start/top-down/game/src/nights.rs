//! Day, dusk, night and dawn: how one leads to the next, what `assets/nights.toml` says about them, and the weather.
use super::bots::Plan;
use super::camp::TUNE;
use super::ranger::Power;
use super::state::{Command, State};
use crate::kit::clock::Clock;
use crate::kit::enemy::{Battle, Enemy, Level as Battles};
use crate::kit::health::{Health, Hit};
use crate::kit::hud::Hud;
use crate::kit::menus::{self, Outcome};
use crate::kit::shoot::Gun;
use crate::kit::waves::{self, Event, Waves};
use crate::kit::{enemy, fight::Fighter};
use agentengine_game::land::{Grass, TerrainLook, Theme};
use agentengine_game::prelude::*;

pub static TABLE: Tuning<Table> = Tuning::new("assets/nights.toml", include_str!("../assets/nights.toml"));
pub static LEVELS: Tuning<Levels> = Tuning::new("assets/levels.toml", include_str!("../assets/levels.toml"));

#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Table {
    pub nights: Vec<Night>,
}
/// One day and the night after it.
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Night {
    pub name: String,
    pub day: String,
    pub dusk: String,
    /// What the ranger thinks of shortly before dusk.
    pub evening: String,
    /// A file of `assets/waves`.
    pub waves: String,
    /// A prefab with the `sky` of this night. Empty is `valley/night`.
    pub light: String,
    /// The season that comes over the valley with the special wave.
    pub turns: Option<Season>,
    /// A prefab: `rain`, `fog` or `snow`. Empty is a clear sky.
    pub weather: String,
    #[reflect(min = 0)]
    pub burns: Option<f32>,
    pub find: Option<Find>,
    pub herds: Vec<(String, String, u32)>,
}
/// Another look for all that grows, for the ground and for the roofs.
#[derive(Clone, Debug, Default, Reflect)]
pub struct Season {
    /// One of `assets/textures/nature`.
    pub picture: String,
    pub ground: Theme,
    /// One of `assets/materials`.
    pub roofs: String,
    /// Of the grass, at its root and at its tips.
    pub grass: [Color; 2],
}
#[derive(Clone, Debug, Default, Reflect)]
pub struct Find {
    pub at: String,
    pub what: String,
    pub hint: String,
}

#[derive(Clone, Debug, Default, Reflect)]
pub struct Levels {
    pub levels: Vec<Level>,
}
/// How hard it is.
#[derive(Clone, Debug, Reflect)]
#[reflect(default)]
pub struct Level {
    pub name: String,
    pub text: String,
    pub icon: String,
    pub foes: f32,
    pub harm: f32,
    pub burns: f32,
    pub rest: f32,
    pub battle: Battles,
}
impl Default for Level {
    fn default() -> Self {
        let [name, text, icon] = [const { String::new() }; 3];
        Self { name, text, icon, foes: 1., harm: 1., burns: 1., rest: 0., battle: Battles::Normal }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Phase {
    #[default]
    Day,
    Dusk,
    Night,
    Dawn,
}

/// Seconds before dusk in which the ranger thinks of the way back.
pub const EVENING: f32 = 18.;
/// Ticks that a gust of snow takes, and how far the eye is from the ranger: `rig.distance` of the valley.
pub const GUST: u32 = 150;
const FAR: f32 = 19.;

/// One game from the first morning on.
#[derive(Clone, Debug, Reflect)]
pub struct Run {
    /// The world is ready for it.
    pub begun: bool,
    /// The name in `assets/levels.toml`. Empty until the player has chosen.
    pub level: String,
    /// The long night, which has no morning.
    pub endless: bool,
    /// The first one is 1.
    pub night: u32,
    pub phase: Phase,
    /// Ticks since the phase began.
    pub ticks: u32,
    /// Somebody waits at the fire for the evening, until he walks away.
    pub hurries: bool,
    /// The tick of the phase in which the last log was used.
    pub fed: u32,
    /// How many things the first day has taught, and for how many ticks the next one was tried.
    pub lesson: u32,
    pub tried: u32,
    /// Ticks since a gust of snow took the sight, and brings another season. 0 is none.
    pub gust: u32,
    /// The tree that is chopped, and for how many ticks.
    pub chops: Option<(Entity, u32)>,
    /// Ticks in which no foe of this night was near.
    pub quiet: u32,
    pub wood: u32,
    pub herbs: u32,
    /// Names of the cards that lie on the table: levels before the first day, else gifts.
    pub cards: Vec<String>,
    /// Ticks since they were dealt.
    pub lie: u32,
    pub gifts: Vec<String>,
    pub power: Power,
    pub shoots: bool,
    /// Ticks until the next pot of embers is ready.
    pub ember: u32,
    /// How far the storm is loaded, from 0 to 1, and one that falls.
    pub storm: f32,
    pub falls: Option<(Vec3, u32)>,
    pub felled: u32,
    /// Blows of the game itself, such as the cold. They are shown like all others.
    pub blows: Vec<Hit>,
    pub random: Random,
    /// The game plays itself and thinks every so many ticks, or 0. Then what it wants now.
    pub pilot: u32,
    pub plan: Plan,
}
impl Run {
    pub fn new(seed: u64) -> Self {
        Self {
            begun: false,
            level: String::new(),
            endless: false,
            night: 1,
            phase: Phase::Day,
            ticks: 0,
            hurries: false,
            fed: 0,
            lesson: 0,
            tried: 0,
            gust: 0,
            chops: None,
            quiet: 0,
            wood: TUNE.get().ranger.wood,
            herbs: TUNE.get().ranger.herbs,
            cards: Vec::new(),
            lie: 0,
            gifts: Vec::new(),
            power: Power::default(),
            shoots: false,
            ember: 0,
            storm: 0.,
            falls: None,
            felled: 0,
            blows: Vec::new(),
            random: Random::new(seed),
            pilot: 0,
            plan: Plan::default(),
        }
    }
    pub fn level(&self) -> Level {
        LEVELS.get().levels.iter().find(|level| level.name == self.level).cloned().unwrap_or_default()
    }
    pub fn night(&self) -> Night {
        TABLE.get().nights.get(self.night as usize - 1).cloned().unwrap_or_default()
    }
    /// After it there is no other one.
    pub fn is_last(&self) -> bool {
        !self.endless && self.night as usize >= TABLE.get().nights.len()
    }
}

/// On the entity that brings the weather and hangs under the eye.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Weather {
    /// How far one sees, in metres.
    pub fog: f32,
}

pub fn types(types: &mut Types) {
    types.add::<Weather>();
}

fn mix(from: f32, to: f32, part: f32) -> f64 {
    f64::from(from + (to - from) * part.clamp(0., 1.))
}

impl State {
    /// The menu has made another world: a new game, or the scene behind the title.
    pub fn begin(&mut self, step: &mut Step<Command>) {
        self.physics = Physics::new();
        self.navigation = Navigation::default();
        self.hud = Hud::default();
        self.run = Run { begun: true, ..Run::new(self.run.random.bits()) };
        if ["", menus::TABLE.scene.as_str()].contains(&self.menus.playing.as_str()) {
            return;
        }
        self.run.endless = self.menus.playing != "valley";
        if self.run.endless {
            match step.start(0, None).load("valley") {
                Ok(world) => self.world = world,
                Err(fault) => step.fault(fault),
            }
        }
        self.set_hour(if self.run.endless { 21.5 } else { f64::from(TUNE.get().day.begins) });
        self.run.cards = LEVELS.get().levels.iter().map(|level| level.name.clone()).collect();
    }

    pub fn set_hour(&mut self, hour: f64) {
        self.world.each::<&mut Clock>(|_, clock| clock.hour = hour.rem_euclid(24.));
    }

    /// The first card was taken: now it begins.
    pub fn start_level(&mut self, step: &mut Step<Command>) {
        let level = self.run.level();
        let entity = self.world.spawn_unnamed();
        self.world.insert(entity, Battle { level: level.battle, seed: self.run.random.bits(), ..Battle::default() });
        if self.run.endless {
            self.run.wood += 4;
            self.hud.speaks("", "It ends when you do.", 0.);
            self.nightfall(step, "long-night");
        } else {
            self.morning(step);
        }
    }

    fn enter(&mut self, phase: Phase) {
        (self.run.phase, self.run.ticks, self.run.hurries, self.run.fed) = (phase, 0, false, 0);
    }

    fn morning(&mut self, step: &mut Step<Command>) {
        self.enter(Phase::Day);
        // Whoever fell in the night is gone with it.
        let fallen = |(who, own): (Entity, &Health)| {
            (own.is_down() && self.world.has::<Enemy>(who) && own.team != "us").then_some(who)
        };
        let fallen: Vec<Entity> = self.world.all::<Health>().filter_map(fallen).collect();
        for who in fallen {
            self.world.despawn(who);
        }
        let night = self.run.night();
        self.run.herbs = (self.run.herbs + self.run.power.herbs as u32).min(TUNE.get().ranger.most_herbs);
        self.set_weather(step, "");
        let light = if night.light.is_empty() { "valley/night" } else { &night.light };
        self.world.each::<&mut Clock>(|_, clock| {
            clock.lights.last_mut().into_iter().for_each(|last| last.light = light.into());
        });
        self.set_out(step, &night);
        self.hud.silence();
        self.hud.speaks("", &night.day, 0.);
        if let Some(find) = &night.find {
            self.hud.speaks("", &find.hint, 0.);
        }
        if self.run.night > 1 {
            self.heal(step, TUNE.get().ranger.morning);
            self.menus.saves.checkpoint(step);
        }
    }

    fn nightfall(&mut self, step: &mut Step<Command>, file: &str) {
        self.enter(Phase::Night);
        let seed = self.run.random.bits();
        if let Some(old) = self.world.find("waves") {
            self.world.despawn(old);
        }
        let waves = self.world.spawn("waves");
        self.world.insert(waves, Waves { file: file.into(), seed, begins: Some(0.5), ..Waves::default() });
        step.stinger("found");
    }

    /// The time goes on: called in each tick in which the game is neither won nor lost.
    pub fn go_on(&mut self, step: &mut Step<Command>) {
        let day = &TUNE.get().day;
        self.run.hurries &= (self.at(self.player()) - self.at(self.world.find("fire"))).length() < 3.5;
        let evening = ((day.lasts - EVENING) * 60.) as u32;
        let is_before = self.run.ticks < evening;
        self.run.ticks += if self.run.hurries { 9 } else { 1 };
        let seconds = self.run.ticks as f32 * Tick::DT as f32;
        self.turn_season();
        match self.run.phase {
            Phase::Day => {
                self.set_hour(mix(day.begins, day.ends, seconds / day.lasts));
                step.music("explore");
                step.heat((seconds / day.lasts - 0.5).clamp(0., 0.5));
                if is_before && self.run.ticks >= evening && !self.run.hurries {
                    self.hud.silence();
                    self.hud.speaks("", &self.run.night().evening, 0.);
                }
                if seconds >= day.lasts {
                    self.enter(Phase::Dusk);
                    let night = self.run.night();
                    self.hud.silence();
                    self.hud.speaks("", &night.dusk, 0.);
                    self.set_weather(step, &night.weather);
                    step.sound("howl", ());
                }
            }
            Phase::Dusk => {
                self.set_hour(mix(day.ends, 21.5, seconds / day.dusk));
                if seconds >= day.dusk {
                    let night = self.run.night();
                    self.nightfall(step, &night.waves);
                }
            }
            Phase::Night => self.fight(step),
            Phase::Dawn => {
                self.set_hour(mix(28.5, day.begins + 24., seconds / day.dawn));
                if self.run.is_last() {
                    // Time to look at it, before the page of the end comes.
                    self.come_near(1. - 0.42 * (seconds / day.dawn).min(1.));
                    if seconds >= day.dawn {
                        self.win(step);
                    }
                    return;
                }
                step.music("explore");
                step.heat(0.1);
                if seconds >= day.dawn {
                    self.run.night += 1;
                    self.morning(step);
                    self.deal();
                }
            }
        }
    }

    fn fight(&mut self, step: &mut Step<Command>) {
        step.music(if self.run.is_last() || self.run.endless { "fight-dark" } else { "fight" });
        step.heat(enemy::heat(&self.world).max(0.25));
        self.call_lost();
        for event in waves::step(&mut self.world, step) {
            match event {
                Event::Begins { name, wave, special } => {
                    self.hud.say(if special { "crown" } else { "skull" }, &name);
                    step.sound(if special { "howl" } else { "warning" }, ());
                    step.log(json!({"wave": wave, "night": self.run.night}));
                    if special && self.run.night().turns.is_some() {
                        self.run.gust = 1;
                    }
                }
                Event::Came(who) => self.harden(who),
                Event::Fell(who) => self.drop_something(step, who),
                Event::Over { .. } => {
                    self.heal(step, self.run.level().rest);
                    if self.run.endless {
                        self.deal();
                    }
                }
                Event::Won => self.survived(step),
            }
        }
        // The night passes with those who fall.
        let part = self.world.first::<Waves>().map_or(0., |(_, own)| {
            let all = if self.run.endless { 40. } else { 3. };
            (own.now.wave as f32 - own.left() as f32 / 8.).max(0.) / all
        });
        let hour = self.world.first::<Clock>().map_or(0., |(_, clock)| clock.hour);
        let now = if hour < 12. { hour + 24. } else { hour };
        let to = mix(21.5, 28., part);
        self.set_hour(now + (to - now).clamp(0., 0.4 * step.seconds));
    }

    /// Nobody has to search the woods for the last wolf, who is stuck somewhere: he comes again from where all come.
    fn call_lost(&mut self) {
        let at = self.at(self.player());
        let living =
            |who: &Entity| self.world.get::<Health>(*who).is_some_and(|own| !own.is_down() && own.team != "us");
        let foes: Vec<Entity> = self.world.all::<Enemy>().map(|(who, _)| who).filter(living).collect();
        let is_quiet = !foes.is_empty() && foes.iter().all(|who| (self.at(Some(*who)) - at).length() > 20.);
        self.run.quiet = if is_quiet { self.run.quiet + 1 } else { 0 };
        if self.run.quiet < 60 * 20 {
            return;
        }
        self.run.quiet = 0;
        let mut places: Vec<Vec3> =
            ["north", "east", "south", "west"].iter().flat_map(|name| self.places(name)).collect();
        places.retain(|place| (*place - at).length() > 18.);
        places.sort_by(|one, other| (*one - at).length().total_cmp(&(*other - at).length()));
        for (who, place) in foes.into_iter().zip(places.into_iter().cycle()) {
            if let Some(transform) = self.world.get_mut::<Transform>(who) {
                transform.position = place + Vec3::UP * 0.1;
            }
        }
    }

    /// Whoever comes is as strong as the level says, and on the side of all others.
    fn harden(&mut self, who: Entity) {
        let level = self.run.level();
        if let Some(health) = self.world.get_mut::<Health>(who) {
            health.most *= level.foes;
            // Else wolves and thieves fight each other out there, and the night has no end.
            health.team = "night".into();
        }
        if let Some(fighter) = self.world.get_mut::<Fighter>(who) {
            fighter.harm *= level.harm;
        }
        for part in self.world.children(who).to_vec() {
            if let Some(gun) = self.world.get_mut::<Gun>(part) {
                gun.harm *= level.harm;
            }
        }
        if let Some(own) = self.world.get_mut::<Enemy>(who) {
            own.calls = 0.;
        }
    }

    fn survived(&mut self, step: &mut Step<Command>) {
        step.stinger("won");
        self.enter(Phase::Dawn);
        if self.run.is_last() {
            step.music("victory");
            self.plays(step, "cheer");
        } else {
            self.set_weather(step, "");
        }
    }

    /// The eye from above, at this part of its usual distance.
    fn come_near(&mut self, part: f32) {
        self.world.each::<&mut Rig>(|_, rig| rig.distance = Some(FAR * part));
    }

    /// In the middle of the gust, when nothing can be seen, the valley gets its other season.
    fn turn_season(&mut self) {
        if self.run.gust == 0 {
            return;
        }
        self.run.gust = (self.run.gust + 1) % GUST;
        let Some(season) = self.run.night().turns.filter(|_| self.run.gust == GUST / 3) else { return };
        let picture = format!("textures/nature/{}.webp", season.picture);
        self.world.each::<&mut Look>(|_, look| {
            if look.texture.as_ref().is_some_and(|own| own.starts_with("textures/nature/")) {
                look.texture = Some(picture.clone());
            }
        });
        self.world
            .each::<&mut TerrainLook>(|_, look| *look = TerrainLook { theme: season.ground, ..Default::default() });
        self.world.each::<&mut Grass>(|_, grass| {
            (grass.color, grass.tips) = (Some(season.grass[0]), Some(season.grass[1]));
            (grass.dry, grass.flowers) = (0., 0.);
        });
        self.world.each::<&mut Material>(|_, roof| {
            if roof.like.as_ref().is_some_and(|own| own.starts_with("roof")) {
                (roof.like, roof.color) = (Some(season.roofs.clone()), Color::WHITE);
            }
        });
    }

    fn win(&mut self, step: &mut Step<Command>) {
        let table = &TABLE.get().nights;
        let chests = table.iter().filter(|night| night.find.as_ref().is_some_and(|find| find.what.contains("chest")));
        let gifts = table.len() - 1 + chests.count();
        let fence = self.whole_fences();
        let stars = 1 + u32::from(fence > 0.6) + u32::from(self.run.level != "Hunter" && fence > 0.3);
        let outcome = Outcome::new()
            .title("The first snow")
            .text("The pass is safe, and the fire still burns.")
            .count("Foes", self.run.felled)
            .count_of("Gifts", self.run.gifts.len() as f64, gifts as f64)
            .count_of("Fence", (fence * 100.).round(), 100.)
            .time(self.menus.played)
            .stars(stars);
        self.menus.win(step, outcome);
    }

    /// The ranger is down.
    pub fn lose(&mut self, step: &mut Step<Command>) {
        if self.run.endless {
            let waves = self.world.first::<Waves>().map_or(0, |(_, own)| own.now.wave);
            let outcome = Outcome::new()
                .title("The long night")
                .text("The fire was seen from far away.")
                .count("Waves", waves)
                .count("Foes", self.run.felled)
                .score(f64::from(self.run.felled) * 10. + f64::from(waves) * 50.);
            return self.menus.finish(step, outcome);
        }
        let outcome = Outcome::new()
            .title("The fire goes out")
            .text("Try again from this morning.")
            .count_of("Nights", self.run.night - 1, TABLE.get().nights.len() as f64)
            .count("Foes", self.run.felled);
        self.menus.lose(step, outcome);
    }

    fn set_weather(&mut self, step: &mut Step<Command>, name: &str) {
        for old in self.world.having::<&Weather>() {
            self.world.despawn(old);
        }
        if !name.is_empty() {
            step.spawn(&mut self.world, &format!("valley/{name}"), "weather", ());
        }
    }

    /// Rain and snow fall where the eye looks, and the sky gets nearer.
    pub fn weather(&mut self, step: &mut Step<Command>) {
        let Some((who, fog)) = self.world.first::<Weather>().map(|(who, own)| (who, own.fog)) else { return };
        let at = self.at(self.player());
        if let Some(place) = self.world.get_mut::<Transform>(who) {
            place.position = at;
        }
        step.cut(who);
        self.world.each::<&mut Sky>(|_, sky| sky.fog = Some(fog));
    }
}
