//! Far from Home: the state of the game, its rules, and what the player sees.
use super::boss::{self, King};
use super::camp::{self, Act};
use super::level::Stage;
use super::pilot;
use super::things::{self, Crumbles, Gift};
use crate::kit::enemy_flat::{self, EnemyFlat, Level};
use crate::kit::health::{self, Health};
use crate::kit::hud::{self, Hud};
use crate::kit::menus::{self, Menus, Outcome, Page, Question};
use crate::kit::platformer::{self, Looks, Platformer, Respawn, Watch, What, Wish};
use crate::kit::saves::{PROGRESS, Progress};
use crate::kit::{ambience, hit};
use agentengine_game::prelude::*;
use std::collections::BTreeMap;

/// One heart, in points of a `health`. Everything that hurts takes a multiple of it.
const HEART: f32 = 20.;
/// The scene with the ship and the doors.
pub const CAMP: &str = "camp";

/// Everything that a later tick depends on. Agents see it and set it by path.
#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub physics: Physics2,
    pub menus: Menus,
    pub hud: Hud,
    pub run: Run,
    pub trip: Trip,
}

/// What counts since this level has begun.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Run {
    pub coins: u32,
    pub of: u32,
    /// A bit for each star that was found.
    pub stars: u32,
    pub keys: u32,
    /// So often the hero may still come back.
    pub tries: u32,
    pub deaths: u32,
    pub won: bool,
}

/// What stays with the player for good, beside the progress that `kit/saves.rs` keeps.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Trip {
    pub mode: Mode,
    /// A bit for each star, by level.
    pub stars: BTreeMap<String, u32>,
    pub coins: u32,
    /// What the hero wears: a file of `sprites/hero`. Empty until the first level, which takes that of `player.toml`.
    pub suit: String,
    /// The level that he came home from, and that if its part of the ship is new.
    pub last: Option<String>,
    pub news: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Mode {
    Easy,
    #[default]
    Normal,
    Hard,
}

/// `assets/modes.toml`.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Modes {
    pub easy: Numbers,
    pub normal: Numbers,
    pub hard: Numbers,
}
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Numbers {
    pub name: String,
    #[reflect(min = 1, max = 20)]
    pub hearts: u32,
    #[reflect(min = 1)]
    pub tries: u32,
    /// So many coins are one more try.
    #[reflect(min = 1)]
    pub coins: u32,
    pub foes: Level,
    #[reflect(min = 0, max = 3)]
    pub wind: f32,
    #[reflect(min = 0)]
    pub planks: f32,
    #[reflect(min = 1)]
    pub boss: u32,
}
static MODES: Tuning<Modes> = Tuning::new("assets/modes.toml", include_str!("../assets/modes.toml"));

impl Trip {
    /// All stars that were ever found.
    pub fn count(&self) -> u32 {
        self.stars.values().map(|stars| stars.count_ones()).sum()
    }
    pub fn numbers(&self) -> Numbers {
        let all = MODES.clone();
        match self.mode {
            Mode::Easy => all.easy,
            Mode::Normal => all.normal,
            Mode::Hard => all.hard,
        }
    }
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    /// Through a door, or what else is there.
    Use,
    Menu(menus::Command),
}

impl State {
    fn hero(&self) -> Option<Entity> {
        things::hero(&self.world).map(|(hero, _)| hero)
    }

    /// Another scene is there: set back what else there is, and make it as hard as the player wants it.
    fn arrive(&mut self, progress: &Progress) {
        let numbers = self.trip.numbers();
        (self.physics, self.hud) = (Physics2::new(), Hud::default());
        let plan = self.world.first::<Stage>().map(|(_, stage)| stage.plan.concat()).unwrap_or_default();
        self.run = Run { tries: numbers.tries, of: plan.matches(['o', '?']).count() as u32, ..Run::default() };
        self.world.each::<&mut EnemyFlat>(|_, foe| foe.level = numbers.foes);
        self.world.each::<&mut Crumbles>(|_, plank| plank.after = numbers.planks);
        if let Some(health) = self.hero().and_then(|hero| self.world.get_mut::<Health>(hero)) {
            health.most = numbers.hearts as f32 * HEART;
        }
        self.dress();
        if self.menus.playing == CAMP {
            camp::arrive(&mut self.world, &self.menus, progress, &self.trip);
        }
        // Stars that somebody has already are only shadows.
        let had = self.trip.stars.get(&self.menus.playing).copied().unwrap_or(0);
        let stars = self.world.all::<Gift>().filter(|(_, gift)| **gift == Gift::Star);
        let old: Vec<Entity> = stars.map(|(star, _)| star).filter(|star| had & bit(&self.world, *star) != 0).collect();
        for star in old {
            if let Some(sprite) = self.world.get_mut::<Sprite>(star) {
                sprite.tint = Color::hex(0x9fb4d8a0);
            }
        }
    }

    fn dress(&mut self) {
        if let Some(sprite) = self.hero().and_then(|hero| self.world.get_mut::<Sprite>(hero)) {
            if self.trip.suit.is_empty() {
                let name = sprite.image.rsplit('/').next().unwrap_or_default();
                self.trip.suit = name.trim_end_matches(".webp").to_owned();
            }
            sprite.image = format!("sprites/hero/{}.webp", self.trip.suit);
        }
    }

    /// What a page has sent. The way from level to level leads through the camp, as soon as there is something to see.
    fn menu(&mut self, command: &menus::Command, step: &mut Step<Command>) {
        use menus::Command as Send;
        let is_home = self.menus.playing == CAMP;
        let won = progress(step);
        let has_won = self.menus.all().iter().any(|level| won.is_won(level.key()));
        let leaves = *command == Send::Title || *command == Send::Yes && self.menus.asks == Some(Question::Leave);
        let to_camp = match command {
            Send::Next => true,
            Send::Play(_) => self.menus.page == Page::Title,
            _ => leaves && !is_home,
        };
        let command = if to_camp && has_won { &Send::Play(CAMP.into()) } else { command };
        if to_camp && !is_home {
            self.trip.last = Some(self.menus.playing.clone()).filter(|scene| !scene.is_empty());
        }
        self.menus.obey(command, step);
    }

    /// Do what one can do at this place of the camp.
    fn use_place(&mut self, step: &mut Step<Command>) {
        match camp::act(&self.world, &self.menus) {
            Some(Act::Play(scene)) => {
                step.sound("door-open", ());
                self.menus.obey(&menus::Command::Play(scene), step);
            }
            Some(Act::Wear(suit)) => {
                self.trip.suit = suit;
                step.sound("cloth", ());
                if let Some((_, at)) = things::hero(&self.world) {
                    step.effect(&mut self.world, "platformer-puff", at);
                }
                self.dress();
            }
            Some(Act::Lever) => {
                self.trip.mode = match self.trip.mode {
                    Mode::Easy => Mode::Normal,
                    Mode::Normal => Mode::Hard,
                    Mode::Hard => Mode::Easy,
                };
                step.sound("lever", ());
                camp::set_lever(&mut self.world, &self.trip);
            }
            Some(Act::Fly) => {
                step.stinger("won");
                step.sound("rocket", ());
                camp::fly(&mut self.world);
            }
            None => return,
        }
        step.keep("trip", self.trip.clone());
    }

    fn give(&mut self, gift: Gift, star: u32, at: Vec2, step: &mut Step<Command>) {
        let for_a_try = self.trip.numbers().coins.max(1);
        let run = &mut self.run;
        match gift {
            Gift::Coin => {
                run.coins += 1;
                if run.coins.is_multiple_of(for_a_try) {
                    run.tries += 1;
                    step.sound("power", at);
                    step.effect(&mut self.world, "heart-taken", at);
                    self.hud.say("try", &format!("{for_a_try} coins: one more try"));
                }
                step.sound("coin", at).pitch = 1. + (run.coins % 5) as f32 * 0.04;
                step.effect(&mut self.world, "coin-taken", at);
            }
            Gift::Star => {
                run.stars |= star;
                step.sound("secret", ());
                step.stinger("found");
                step.effect(&mut self.world, "star-taken", at);
                self.hud.say("star", &format!("Star {} of 3", run.stars.count_ones()));
            }
            Gift::Key => {
                run.keys += 1;
                step.sound("keys", at);
                step.effect(&mut self.world, "coin-taken", at);
                self.hud.say("key", "A key. Somewhere there is a lock.");
            }
            Gift::Heart => {
                step.sound("power", at);
                step.effect(&mut self.world, "heart-taken", at);
                if let Some(health) = self.hero().and_then(|hero| self.world.get_mut::<Health>(hero)) {
                    health.heal(HEART);
                }
            }
            Gift::Gloves | Gift::Booster => {
                step.sound("level-up", ());
                step.effect(&mut self.world, "star-taken", at);
                if let Some(me) = self.hero().and_then(|hero| self.world.get_mut::<Platformer>(hero)) {
                    me.walls |= gift == Gift::Gloves;
                    me.dash |= gift == Gift::Booster;
                }
            }
            Gift::Part => self.win(at, step),
        }
    }

    fn win(&mut self, at: Vec2, step: &mut Step<Command>) {
        self.run.won = true;
        step.effect(&mut self.world, "confetti", at);
        step.stinger("won");
        step.shake(&mut self.world, 0.3, at);
        let level = self.menus.playing.clone();
        self.trip.news = Some(level.clone()).filter(|level| !progress(step).is_won(level));
        *self.trip.stars.entry(level).or_default() |= self.run.stars;
        self.trip.coins += self.run.coins;
        step.keep("trip", self.trip.clone());
        let Run { coins, of, stars, .. } = self.run;
        let mut outcome = Outcome::new().count_of("Coins", coins, of).time(self.menus.played).stars(stars.count_ones());
        if self.menus.next().is_none() {
            outcome = outcome.text("That was the last one. The ship can fly!").next("To the ship");
        }
        self.menus.win(step, outcome);
        if let Some(hero) = self.hero() {
            // It stands there and is glad.
            self.world.remove::<Looks>(hero);
        }
        // The page stands in the middle of the picture, and he beside it.
        for camera in self.world.having::<(&Watch, &Camera2)>() {
            self.world.remove::<Watch>(camera);
            if let Some(look) = self.world.get_mut::<Camera2>(camera) {
                (look.offset.x, look.smoothing) = (-6.4, 0.35);
            }
        }
    }

    /// The hero's end: back to the flag, or it is over.
    fn down(&mut self, step: &mut Step<Command>) {
        if self.menus.is_over() {
            return;
        }
        self.run.deaths += 1;
        self.run.tries = self.run.tries.saturating_sub(1);
        if self.run.tries > 0 || self.run.won {
            return;
        }
        step.stinger("lost");
        if let Some(me) = self.hero().and_then(|hero| self.world.get_mut::<Platformer>(hero)) {
            me.back_after = 0.;
            me.notes.down = 0;
        }
        let Run { coins, of, .. } = self.run;
        let text = "Even stars need a rest. The level is still there.";
        self.menus.lose(step, Outcome::new().text(text).count_of("Coins", coins, of));
    }

    /// What happens in the camp by itself.
    fn home(&mut self, step: &mut Step<Command>) {
        if camp::comes(&mut self.world, step) {
            self.trip.news = None;
            step.keep("trip", self.trip.clone());
        }
        if camp::flies(&mut self.world, step) {
            let (stars, all) = (self.trip.count(), 3 * self.menus.all().len() as u32);
            let text = if stars < all {
                "Home at last. Some stars are still down there."
            } else {
                "Home at last, with every star."
            };
            let time: f64 = progress(step).levels.values().filter_map(|level| level.seconds).sum();
            let outcome = Outcome::new().title("Home").text(text).count_of("Stars", stars, all);
            self.menus.finish(step, outcome.count("Coins", self.trip.coins).time(time));
        }
    }

    /// What is over the game while it is played.
    fn show(&mut self) {
        if self.menus.playing == CAMP {
            self.hud.count("star", self.trip.count(), Some(3 * self.menus.all().len() as u32)).at(Anchor::TopRight);
            self.hud.count("coin", self.trip.coins, None).at(Anchor::TopRight);
            return;
        }
        let Some(health) = self.hero().and_then(|hero| self.world.get::<Health>(hero)) else { return };
        let (now, most) = (health.left() / HEART, health.most / HEART);
        let run = &self.run;
        self.hud.hearts(now, most);
        self.hud.count("try", run.tries, None);
        self.hud.count("coin", run.coins, None).at(Anchor::TopRight);
        self.hud.count("star", run.stars.count_ones(), Some(3)).at(Anchor::TopRight);
        if run.keys > 0 {
            self.hud.count("key", run.keys, None);
        }
        if let Some((_, king)) = self.world.first::<King>().filter(|(_, king)| king.does != boss::Does::Waits) {
            let most = self.trip.numbers().boss.max(1);
            self.hud.boss("The Slime King", 1. - king.lost as f32 / most as f32);
        }
    }
}

/// The bit of a star. `star-2` is the second one from the left.
fn bit(world: &World, star: Entity) -> u32 {
    1 << (camp::number(world, star).clamp(1, 3) - 1)
}
fn progress(step: &mut Step<Command>) -> Progress {
    step.kept(PROGRESS).unwrap_or_default()
}

impl Game for State {
    const NAME: &str = "platformer";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Far from Home".into();
        let keys = &mut settings.bindings;
        platformer::keys(keys);
        keys.action("use", ["e", "w", "up", "pad north"]);
        keys.label("right", "Left/Right").label("up", "Up/Down").label("jump", "Jump").label("dash", "Dash");
        keys.label("use", "Go in, use");
        menus::settings(settings);
        settings.tables.push(&hud::TABLE);
        settings.tables.push(&MODES);
    }

    fn types(types: &mut Types) {
        types.add_maker::<Stage>();
        types.add::<King>();
        things::types(types);
        camp::types(types);
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let menus = Menus::new(start);
        let scene = start.scene.clone().unwrap_or_else(|| "title".into());
        let world = start.load(&scene)?;
        let trip: Trip = start.kept("trip").unwrap_or_default();
        let (physics, hud, run) = (Physics2::new(), Hud::default(), Run::default());
        let mut new = Self { world, physics, menus, hud, run, trip };
        new.arrive(&start.kept(PROGRESS).unwrap_or_default());
        Ok(new)
    }

    /// Compute one tick, a sixtieth of a second.
    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Menu(command) => self.menu(command, step),
                Command::Move(wish) if !self.menus.is_over() => wish.give(&mut self.world),
                Command::Use if self.menus.playing == CAMP && !self.menus.is_over() => self.use_place(step),
                Command::Move(_) | Command::Use => {}
            }
        }
        if self.menus.step(&mut self.world, step) {
            self.arrive(&progress(step));
        }
        if self.menus.is_paused() {
            return;
        }
        self.hud.step(step.seconds);
        if self.menus.playing == CAMP {
            self.home(step);
        }
        let mut told = platformer::step(&mut self.world, step);
        things::step(&mut self.world, step, self.menus.played, self.trip.numbers().wind);
        let foes = enemy_flat::step(&mut self.world, step, &self.physics);
        for who in foes.stomped() {
            platformer::bounce(&mut self.world, who, 2.4);
        }
        platformer::show(&mut self.world, step, &told);
        step.physics2(&mut self.world, &mut self.physics);

        let mut hits = std::mem::take(&mut told.hits);
        hits.extend(foes.hits.iter().cloned());
        hits.extend(health::step(&mut self.world));
        let boss = boss::step(&mut self.world, step, self.trip.numbers().boss, &mut hits);
        platformer::knock(&mut self.world, &hits);
        enemy_flat::knock(&mut self.world, &hits);
        enemy_flat::show(&mut self.world, step, &foes);
        hit::show(&mut self.world, step, &hits);
        ambience::step(&mut self.world, step);
        let is_boss = self.world.first::<King>().is_some_and(|(_, king)| king.does != boss::Does::Waits);
        step.heat(if is_boss { 1. } else { enemy_flat::heat(&self.world) });
        match boss {
            Some(boss::What::Wakes) => self.hud.say("crown", "The Slime King has your engine!"),
            Some(boss::What::Gone) => step.stinger("found"),
            _ => {}
        }

        for event in &told.events {
            match event.what {
                What::Down => self.down(step),
                What::Respawn => {
                    // The flag that counts is green.
                    self.world.each::<(&Respawn, &mut SpriteAnimation)>(|_, (flag, animation)| {
                        animation.play(if flag.on { "flag-green" } else { "flag-red" });
                    });
                }
                _ => {}
            }
        }
        let gave = things::bump(&mut self.world, step, told.events.iter().any(|event| event.what == What::Bump));
        for (gift, at) in gave {
            self.give(gift, 0, at, step);
        }
        if !self.menus.is_over() {
            for (gift, at, star) in things::take(&mut self.world, bit) {
                self.give(gift, star, at, step);
            }
        }
        if things::unlock(&mut self.world, step, self.run.keys > 0) {
            self.run.keys -= 1;
        }
        if let Some(hero) = self.hero().filter(|_| self.run.won)
            && let Some(animation) = self.world.get_mut::<SpriteAnimation>(hero)
        {
            animation.play("cheer");
        }
        self.show();
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if !self.menus.controls(input, send, Command::Menu) {
            return;
        }
        send.extend(Wish::read(&self.world, input).map(Command::Move));
        if input.pressed("use") {
            send.push(Command::Use);
        }
    }
    fn preferences(&self) -> Preferences {
        self.menus.preferences()
    }

    fn draw(&self, frame: &mut Frame) {
        if !self.menus.is_open() {
            enemy_flat::draw(&self.world, frame);
            things::draw(&self.world, frame);
            camp::draw(&self.world, frame);
            boss::draw(&self.world, frame);
            self.hud.draw(frame);
        }
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        self.menus.ui(ui, send, Command::Menu);
    }

    fn playtest(&self, bot: &mut Bot) {
        let is_over = self.menus.page == Page::End;
        bot.won(is_over && self.run.won);
        bot.lost(is_over && !self.run.won);
        bot.deaths(self.run.deaths);
        bot.score(self.run.coins);
        bot.value("stars", self.run.stars.count_ones());
        if let Some((hero, at)) = things::hero(&self.world) {
            bot.player(hero, &self.world);
            bot.progress(at.x);
        }
        bot.plan(|bot| pilot::advise(self, bot));
    }
}
