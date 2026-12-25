//! The game: what it knows, what changes it, and in which order a tick goes.
use super::{bots, foes, places};
use crate::kit::health::{self, Health};
use crate::kit::hud::Hud;
use crate::kit::menus::{self, Menus, Outcome, Page};
use crate::kit::platforms::{self, Done, Jumper};
use crate::kit::saves::{PROGRESS, Progress};
use crate::kit::third_person::{self, ThirdPerson, Wish};
use crate::kit::{ambience, doors, hit};
use agentengine_game::prelude::*;

/// The numbers of `assets/tune.toml`, which says what they are.
#[derive(Clone, Debug, Reflect)]
pub struct Tune {
    pub hearts: f32,
    pub help: u32,
    pub hop: f32,
    pub high_hop: f32,
    pub coins: u32,
    pub rush: Rush,
}
#[derive(Clone, Debug, Reflect)]
pub struct Rush {
    pub begin: f64,
    pub island: f64,
    pub coin: f64,
    pub star: f64,
    pub foe: f64,
    pub wound: f64,
}
pub static TUNE: Tuning<Tune> = Tuning::new("assets/tune.toml", include_str!("../assets/tune.toml"));

#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub physics: Physics,
    pub menus: Menus,
    pub hud: Hud,
    /// How many foes were jumped on in this level, and how often the hero was hurt or has fallen.
    pub squashed: u32,
    pub wounds: u32,
    /// The run against the clock: seconds that are left, and points. `None` in the usual game.
    pub rush: Option<Run>,
}
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Run {
    pub left: f64,
    pub score: f64,
    /// Seconds since the goal of this island, until the next one comes.
    pub goal: f64,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
    Menu(menus::Command),
}

const RUSH: &str = "rush";
/// How often the player has lost since the last island that was won.
const LOST: &str = "lost";
impl Game for State {
    const NAME: &str = "islands";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Cloudhop".into();
        settings.quick_effects = true;
        settings.tables.push(&TUNE);
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "left/right", "pad left x"]).label("right", "Left/Right");
        keys.axis("ahead", ["s/w", "down/up", "pad left y"]).label("ahead", "Back/Ahead");
        keys.axis("turn", ["q/e", "pad right x"]).label("turn", "Turn the view");
        keys.axis("tilt", ["pad right y"]).label("tilt", "Tilt the view");
        keys.action("jump", ["space", "mouse left", "pad south"]).label("jump", "Jump");
        menus::settings(settings);
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
        types.add::<foes::Foe>();
        types.add::<places::Above>();
        types.add::<places::Aside>();
        types.add::<places::Tip>();
        types.add::<bots::Guide>();
    }

    fn new(start: &mut Start) -> Result<Self> {
        let menus = Menus::new(start);
        let scene = start.scene.clone().unwrap_or_else(|| menus::TABLE.scene.clone());
        let world = start.load(&scene)?;
        let (physics, hud) = (Physics::new(), Hud::default());
        let mut own = Self { world, physics, menus, hud, squashed: 0, wounds: 0, rush: None };
        own.arrive();
        Ok(own)
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Look(look) => look.turn(&mut self.world),
                // Against the clock it always begins with the first island.
                Command::Menu(menus::Command::Again | menus::Command::Retry) if self.rush.is_some() => {
                    self.rush = None;
                    self.menus.obey(&menus::Command::Entry(RUSH.into()), step);
                }
                Command::Menu(command) => self.menus.obey(command, step),
            }
        }
        if self.menus.step(&mut self.world, step) {
            self.arrive();
        }
        // The world behind the title lives, and so does whoever has won.
        if self.menus.is_paused() && !self.menus.playing.is_empty() && self.menus.page != Page::End {
            return;
        }
        self.hud.step(step.seconds);
        self.play(step);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn preferences(&self) -> Preferences {
        self.menus.preferences()
    }

    /// What the player does becomes commands, so that agents and recordings can do the same.
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if !self.menus.controls(input, send, Command::Menu) {
            return;
        }
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        let way = View::of(&self.world).along(input.vector("right", "ahead"));
        let wish = Wish { way, jump: input.held("jump"), ..Wish::default() };
        send.extend((wish != Wish::default()).then_some(Command::Move(wish)));
    }
    fn mouse(&self) -> Mouse {
        if self.menus.is_open() { Mouse::Visible } else { Mouse::Captured }
    }
    fn draw(&self, frame: &mut Frame) {
        if !self.menus.is_open() && !self.menus.playing.is_empty() {
            self.hud.draw(frame);
        }
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        self.menus.ui(ui, send, Command::Menu);
    }

    fn playtest(&self, bot: &mut Bot) {
        bots::playtest(self, bot);
    }
}

impl State {
    /// Another scene is there.
    fn arrive(&mut self) {
        (self.physics, self.hud, self.squashed, self.wounds) = (Physics::new(), Hud::default(), 0, 0);
        let run = self.rush.take().filter(|run| run.goal > 0.);
        let left = run.as_ref().map_or(TUNE.rush.begin, |run| run.left + TUNE.rush.island);
        let races = self.menus.mode == RUSH && !self.menus.playing.is_empty();
        self.rush = races.then(|| Run { left, goal: 0., ..run.unwrap_or_default() });
    }

    pub fn has_won(&self) -> bool {
        self.menus.outcome.as_ref().is_some_and(|outcome| outcome.end != menus::End::Lost)
    }
    /// The one whom the player moves.
    pub fn hero(&self) -> Option<Entity> {
        self.world.all::<ThirdPerson>().find(|(_, own)| own.player).map(|(entity, _)| entity)
    }
    /// How much of a kind the hero has taken: `coin`, `star`.
    pub fn has(&self, kind: &str) -> u32 {
        let jumper = self.hero().and_then(|hero| self.world.get::<Jumper>(hero));
        jumper.and_then(|jumper| jumper.has.get(kind)).copied().unwrap_or_default()
    }

    /// A tick of the world. The order matters: first what everybody wants, then what moves, then what one sees of it.
    fn play(&mut self, step: &mut Step<Command>) {
        let Some(hero) = self.hero() else { return };
        places::lead(&mut self.world, hero);
        places::watch(&mut self.world, &self.physics, hero);
        let told = third_person::step(&mut self.world, step);
        let squashed = foes::step(&mut self.world, step, hero);
        let mut hits = health::step(&mut self.world);
        hits.extend(doors::step(&mut self.world, step, &self.physics).hits);
        let done = platforms::step(&mut self.world, step, &self.physics);
        hits.extend(done.hits.clone());
        bots::follow(&mut self.world, hero, !done.returned.is_empty());
        if !done.returned.is_empty() {
            places::look_ahead(&mut self.world);
        }
        step.physics(&mut self.world, &mut self.physics);
        third_person::show(&mut self.world, step, &told);
        hit::show(&mut self.world, step, &hits);
        ambience::step(&mut self.world, step);
        self.show(step, hero, &done, &squashed);
        if self.menus.playing.is_empty() {
            return;
        }
        let mine: Vec<_> = hits.iter().filter(|hit| hit.is_hurt() && hit.blow.to == Some(hero)).collect();
        self.squashed += squashed.len() as u32;
        self.wounds += mine.len() as u32;
        if self.rush.is_none() && !self.menus.is_over() && mine.iter().any(|hit| hit.is_death()) {
            step.stinger("lost");
            let lost = step.kept::<u32>(LOST).unwrap_or(0) + 1;
            step.keep(LOST, lost);
            let more = if lost > TUNE.help { "" } else { " One more heart for you!" };
            self.menus.lose(step, Outcome::new().text(format!("The last flag still stands.{more}")));
        }
        self.count(step, hero, &done, squashed.len(), mine.len());
        self.signs(hero);
    }

    /// Coins and hearts, and what comes of the goal.
    fn count(&mut self, step: &mut Step<Command>, hero: Entity, done: &Done, squashed: usize, wounds: usize) {
        let (coins, tune) = (self.has("coin"), TUNE.get());
        let Some(health) = self.world.get_mut::<Health>(hero) else { return };
        health.most = tune.hearts + step.kept::<u32>(LOST).unwrap_or(0).min(tune.help) as f32;
        for prize in &done.taken {
            let is_round = prize.kind == "coin" && coins.is_multiple_of(tune.coins);
            if prize.kind == "heart" || is_round {
                health.heal(1.);
                self.hud.say("heart", if is_round { "Coins for a heart" } else { "A heart" });
            }
        }
        if self.rush.is_some() && !self.menus.is_over() {
            // Here the clock is what one can lose.
            health.lost = 0.;
            return self.race(step, done, squashed as f64, wounds as f64);
        }
        if done.won.is_some() {
            let stars = self.has("star").min(3);
            let text = if stars == 3 { "All three stars!" } else { "Some stars are still hidden." };
            let mut outcome = Outcome::new().stars(stars).text(text).count("Coins", coins).time(self.menus.played);
            if self.menus.next().is_none() {
                // The end of the journey, with the best of each island.
                let mut best = step.kept::<Progress>(PROGRESS).unwrap_or_default();
                let here = best.levels.entry(self.menus.playing.clone()).or_default();
                here.stars = here.stars.max(stars);
                let (own, all) = (best.stars(), self.menus.all().len() * 3);
                let rest = if own as usize == all { "The whole sky is yours!" } else { "The others still hide." };
                outcome = outcome.title("Journey's end").text(format!("{own} of {all} stars. {rest}"));
            }
            step.keep(LOST, 0_u32);
            self.menus.win(step, outcome);
        }
    }

    /// The same against the clock.
    fn race(&mut self, step: &mut Step<Command>, done: &Done, squashed: f64, wounds: f64) {
        let (Some(run), tune) = (&mut self.rush, &TUNE.rush) else { return };
        let taken = |kind: &str| done.taken.iter().filter(|prize| prize.kind == kind).count() as f64;
        let (coins, stars) = (taken("coin"), taken("star"));
        run.score += coins * 10. + stars * 250. + squashed * 50.;
        run.left += coins * tune.coin + stars * tune.star + squashed * tune.foe - wounds * tune.wound;
        if done.won.is_some() {
            // Whoever is quick has more of it.
            run.score += (run.left * 10.).round();
            run.goal = step.seconds;
        } else if run.goal > 0. {
            run.goal += step.seconds;
        } else {
            run.left -= step.seconds;
        }
        let (score, is_late, goes_on) = (run.score, run.left <= 0., self.menus.next().is_some());
        if run.goal > 1.4 && goes_on {
            return self.menus.obey(&menus::Command::Next, step);
        } else if run.goal <= 1.4 && !is_late {
            return;
        }
        let mut outcome = Outcome::new().title(if is_late { "Time is up" } else { "Over all islands" }).score(score);
        // The best run stays with the player.
        outcome.record.score = score > step.kept::<f64>(RUSH).unwrap_or(0.);
        if outcome.record.score {
            step.keep(RUSH, score);
        }
        if !is_late {
            return self.menus.finish(step, outcome);
        }
        step.stinger("lost");
        self.menus.lose(step, outcome);
    }
}
