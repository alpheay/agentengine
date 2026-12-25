//! The game: its state, the commands that change it, one tick, and what is seen over the picture. What happens in a level
//! stands in `assets/scenes`, and the numbers in `assets/prefabs/{weapons,machines}` and `assets/grades`.
use super::arms::{self, Arms, Carried, Draw};
use super::foes::{self, Foe, Grade};
use super::{bot, cues};
use crate::kit::first_person::{self, FirstPerson};
use crate::kit::health::{self, Health, Hit};
use crate::kit::hud::{self, Hud};
use crate::kit::menus::{self, Menus, Outcome, Page};
use crate::kit::saves::{self, Progress, Reached};
use crate::kit::waves::{self, Waves};
use crate::kit::{ambience, boss, doors, enemy, fight, hit, numbers, pickup, shoot};
use agentengine_game::prelude::*;
use agentengine_game::ui::{Align, Anchor};
use std::collections::BTreeMap;

/// Everything that a later tick depends on. Agents see it and set it by path.
#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
    pub menus: Menus,
    pub hud: Hud,
    pub run: Run,
    /// The grade of difficulty: a file of `assets/grades`.
    pub grade: String,
    pub random: Random,
    /// It plays by itself, to look at it and for tests.
    pub pilot: bool,
}

/// What counts in this level.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Run {
    /// The first tick is over.
    pub begun: bool,
    pub score: u32,
    /// Machines that fell, and how many times the next one counts, for so many seconds.
    pub fallen: u32,
    pub times: u32,
    pub left: f32,
    /// What cues have counted, such as `crew`.
    pub found: BTreeMap<String, u32>,
    pub task: String,
    /// The letter of the map to which the task leads.
    pub goal: String,
    /// Actions that the player learns now, what stands beside their keys, and for how many seconds more.
    pub teaches: BTreeMap<String, String>,
    pub learns: f32,
    /// Ticks of slow motion that are left, after the last blow of a fight.
    pub slow: u32,
    pub wave: u32,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Look(Gaze),
    Move(first_person::Wish),
    Shoot(shoot::Wish),
    /// Another weapon.
    Draw(Draw),
    /// Use what is in front: a station, a switch, somebody.
    Use,
    Grade(String),
    Menu(menus::Command),
}

/// The endless mode: a scene with `waves` that no list of levels has.
const ENDLESS: &str = "holdout";
/// The keys of the weapons, by their `place`.
const PLACES: [&str; 5] = ["weapon-1", "weapon-2", "weapon-3", "weapon-4", "weapon-5"];

impl Game for State {
    const NAME: &str = "shooter";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Silent Station".into();
        settings.quick_effects = true;
        let keys = &mut settings.bindings;
        first_person::keys(keys);
        shoot::Wish::keys(keys);
        keys.action("use", ["e", "pad west"]).label("use", "Use");
        keys.action("next", ["pad north"]).label("next", "Next weapon");
        keys.action("last", ["q", "pad down"]).label("last", "Last weapon");
        for (place, name) in (1..).zip(PLACES) {
            keys.action(name, [&place.to_string()]).label(name, &format!("Weapon {place}"));
        }
        keys.axis("turn", ["pad right x"]).axis("tilt", ["pad right y"]);
        menus::settings(settings);
        settings.tables.push(&hud::TABLE);
    }

    fn types(types: &mut Types) {
        crate::kit::types(types);
        arms::types(types);
        cues::types(types);
        foes::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut menus = Menus::new(start);
        // The sign of a saved game stands above the shots.
        menus.saves.offset = Vec2::new(0., 74.);
        Ok(Self {
            world: start.load("title")?,
            physics: Physics::new(),
            navigation: Navigation::default(),
            menus,
            hud: Hud::default(),
            run: Run::default(),
            grade: start.kept("grade").unwrap_or_else(|| "normal".into()),
            random: start.random.clone(),
            pilot: false,
        })
    }

    /// Compute one tick, a sixtieth of a second.
    fn step(&mut self, step: &mut Step<Command>) {
        let player = self.player();
        let mut used = None;
        let own = if self.pilot && !self.menus.is_paused() { bot::fly(self) } else { Vec::new() };
        for command in step.commands.iter().chain(&own) {
            self.run.teaches.retain(|action, _| !does(command, action));
            match command {
                Command::Look(look) => look.turn(&mut self.world),
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Shoot(wish) => wish.give(&mut self.world),
                Command::Draw(wish) => {
                    if let Some(player) = player {
                        arms::draw(&mut self.world, step, player, *wish);
                    }
                }
                Command::Use => used = player.and_then(|who| self.reach(step, who)),
                Command::Grade(name) => {
                    step.keep("grade", name.clone());
                    self.grade.clone_from(name);
                }
                Command::Menu(command) => self.menus.obey(command, step),
            }
        }
        if self.menus.step(&mut self.world, step) {
            (self.physics, self.navigation) = (Physics::new(), Navigation::default());
            (self.hud, self.run) = (Hud::default(), Run::default());
        }
        ambience::step(&mut self.world, step);
        let Some(player) = self.player().filter(|_| !self.menus.is_paused()) else { return };
        let grade = self.world.files::<Grade>().get(&self.grade).cloned().unwrap_or_default();
        if !self.run.begun {
            self.run.begun = true;
            let carried: Vec<Carried> = step.kept(&format!("arms-{}", self.menus.playing)).unwrap_or_default();
            arms::begin(&mut self.world, step, player, carried);
            foes::grade(&mut self.world, player, &grade);
        }
        self.hud.step(step.seconds);
        // What is said stands above the bar of the large one.
        self.hud.lift(boss::room(&self.world));
        self.run.slow = self.run.slow.saturating_sub(1);
        self.run.learns -= step.seconds as f32;

        // What everybody wants.
        let legs = first_person::step(&mut self.world, step);
        let opened = doors::step(&mut self.world, step, &self.physics);
        let chief = boss::step(&mut self.world, step, &self.physics);
        let foes = enemy::step(&mut self.world, step, &self.physics);
        foes::step(&mut self.world, step, &self.physics, &self.navigation.mesh, player, &grade, &mut self.random);
        self.play_waves(step);
        // What comes of it.
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        step.physics(&mut self.world, &mut self.physics);
        let mut hits = shoot::step(&mut self.world, step, &self.physics);
        hits.extend(fight::step(&mut self.world, step, &self.physics));
        hits.extend(first_person::hurt_by_falls(&mut self.world, &legs, 16., 8.));
        hits.extend(health::step(&mut self.world));
        // Whoever gets out of the station somehow does not fall for ever.
        if self.world.global(player).origin.y < -12.
            && let Some(health) = self.world.get_mut::<Health>(player)
        {
            health.lost = health.most;
        }
        enemy::show(&mut self.world, step, &foes);
        first_person::show(&mut self.world, step, &legs);
        hits.extend(opened.hits.into_iter().chain(chief.hits).chain(foes.hits));
        arms::step(&mut self.world, step, player);
        for (icon, text) in arms::collect(&mut self.world, step, player, grade.ammo) {
            self.hud.say(&icon, &text);
        }
        self.count(step, player, &hits, grade.drops);
        self.tell(step, player, used);
        hit::show(&mut self.world, step, &hits);
        numbers::show(&mut self.world, step.tick, &hits);
        step.heat(enemy::heat(&self.world));
        self.end(step, player);
        self.show(player);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    /// What the player does becomes commands, so that agents, bots and recordings can do the same.
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if !self.menus.controls(input, send, Command::Menu) {
            return;
        }
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(first_person::Wish::read(&self.world, input).map(Command::Move));
        let near = self.player().and_then(|who| pickup::nearest(&self.world, who));
        let mut shoots = shoot::Wish::read(&self.world, input);
        if input.pressed("use") && near.is_some() {
            send.push(Command::Use);
            // On a gamepad both are on one button.
            shoots = shoots.map(|wish| shoot::Wish { reload: false, ..wish });
        }
        send.extend(shoots.map(Command::Shoot));
        let turned = input.wheel().y;
        let mut draw = |wish| send.push(Command::Draw(wish));
        (1..).zip(PLACES).filter(|(_, name)| input.pressed(name)).for_each(|(place, _)| draw(Draw::Place(place)));
        if input.pressed("next") || turned < 0. {
            draw(Draw::Next);
        } else if turned > 0. {
            draw(Draw::Before);
        } else if input.pressed("last") {
            draw(Draw::Last);
        }
    }

    fn mouse(&self) -> Mouse {
        if self.menus.is_open() { Mouse::Visible } else { Mouse::Captured }
    }
    fn preferences(&self) -> Preferences {
        self.menus.preferences()
    }
    /// The last blow of a fight is seen in slow motion.
    fn speed(&self) -> f64 {
        if self.run.slow > 0 && !self.menus.is_open() { 0.35 } else { 1. }
    }

    fn draw(&self, frame: &mut Frame) {
        if self.menus.is_open() {
            return;
        }
        numbers::draw(&self.world, frame);
        enemy::draw(&self.world, frame);
        boss::draw(&self.world, frame);
        waves::draw(&self.world, frame);
        self.hud.draw(frame);
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        self.menus.ui(ui, send, Command::Menu);
        if self.menus.page == Page::Title && self.menus.asks.is_none() {
            self.choose(ui, send);
        }
    }

    fn playtest(&self, bot: &mut Bot) {
        bot::play(self, bot);
    }
}

impl State {
    pub fn player(&self) -> Option<Entity> {
        self.world.all::<FirstPerson>().find(|(_, own)| own.player).map(|(one, _)| one)
    }

    /// The player uses what is nearest. What is no station and no door is an affair of the cues.
    fn reach(&mut self, step: &mut Step<Command>, who: Entity) -> Option<Entity> {
        let it = pickup::touch(&mut self.world, who)?;
        if let Some(words) = arms::serve(&mut self.world, step, who, it) {
            self.hud.say("", words);
        }
        for part in std::iter::once(it).chain(self.world.children(it).to_vec()) {
            doors::touch(&mut self.world, step, part, &[]);
        }
        Some(it)
    }

    /// Points for whoever has fallen, and signs for whoever was hit.
    fn count(&mut self, step: &mut Step<Command>, player: Entity, hits: &[Hit], drops: f32) {
        for hit in hits.iter().filter(|hit| hit.is_hurt()) {
            if hit.blow.to == Some(player) {
                let from = hit.blow.by.map_or(hit.blow.at, |by| self.world.global(by).origin);
                self.hud.hurt((hit.taken / 30.).min(1.), Some(from.into()));
            } else if hit.blow.by == Some(player) {
                self.hud.hit(hit.is_death());
            }
        }
        let (points, fallen) = foes::fallen(&mut self.world, hits, drops);
        self.run.left = (self.run.left - step.seconds as f32 / 4.).max(0.);
        if self.run.left == 0. {
            self.run.times = 0;
        }
        if fallen > 0 {
            self.run.fallen += fallen;
            (self.run.times, self.run.left) = ((self.run.times + fallen).min(5), 1.);
            self.run.score += points * self.run.times;
        }
    }

    /// The story goes on.
    fn tell(&mut self, step: &mut Step<Command>, player: Entity, used: Option<Entity>) {
        let things = self.world.get::<Arms>(player).map(|own| own.things.clone()).unwrap_or_default();
        let news = cues::step(&mut self.world, step, player, &things, used);
        for line in &news.says {
            let (who, text) = line.split_once(": ").unwrap_or(("", line));
            self.hud.speaks(who, text, 0.);
        }
        if !news.says.is_empty() {
            step.sound("beep", ()).volume = 0.5;
        }
        if let Some((task, goal)) = news.task {
            (self.run.task, self.run.goal) = (task, goal);
        }
        if !news.teaches.is_empty() {
            (self.run.teaches, self.run.learns) = (news.teaches, 14.);
        }
        for what in news.counts {
            *self.run.found.entry(what.clone()).or_default() += 1;
            step.sound("secret", ());
            let of = cues::count(&self.world, &what);
            self.hud.say("star", &format!("{} {} of {of}", capital(&what), self.run.found[&what]));
            self.run.score += 500;
        }
        if news.cleared {
            self.run.slow = 40;
            step.stinger("found");
        }
        if news.saves {
            self.menus.saves.checkpoint(step);
        }
        if let Some(words) = news.wins {
            self.win(step, &words);
        }
    }

    fn play_waves(&mut self, step: &mut Step<Command>) {
        for event in waves::step(&mut self.world, step) {
            if let waves::Event::Over { wave, .. } = event {
                self.run.wave = wave;
                self.run.score += 250 * wave;
                self.run.slow = 40;
            }
        }
    }

    fn outcome(&self) -> Outcome {
        let mut outcome = Outcome::new().count("Machines", self.run.fallen);
        for what in ["crew", "secrets"] {
            let of = cues::count(&self.world, what);
            if of > 0 {
                let found = self.run.found.get(what).copied().unwrap_or(0);
                outcome = outcome.count_of(capital(what), found, of as f64);
            }
        }
        if self.run.wave > 0 {
            outcome = outcome.count("Waves", self.run.wave);
        }
        outcome.time(self.menus.played).score(self.run.score)
    }

    /// One star for the end of the level, one for the crew, and one for all secrets.
    fn win(&mut self, step: &mut Step<Command>, words: &str) {
        let all = |what| self.run.found.get(what).copied().unwrap_or(0) as usize >= cues::count(&self.world, what);
        let stars = 1 + u32::from(all("crew")) + u32::from(all("secrets"));
        if let Some(next) = self.menus.next() {
            step.keep(&format!("arms-{}", next.key()), arms::carry(&self.world));
        }
        step.stinger("won");
        let (title, text) = words.split_once(": ").unwrap_or(("", words));
        let outcome = self.outcome().stars(stars).title(title).text(text);
        self.menus.win(step, outcome);
    }

    fn end(&mut self, step: &mut Step<Command>, player: Entity) {
        if self.menus.is_over() || !self.world.get::<Health>(player).is_some_and(Health::is_down) {
            // Nobody dies after the end.
            if let Some(health) = self.world.get_mut::<Health>(player).filter(|_| self.menus.is_over()) {
                health.safe = health.safe.max(2);
            }
            return;
        }
        // He sinks to the ground.
        if let Some(own) = self.world.get_mut::<FirstPerson>(player) {
            own.eyes = 0.4;
        }
        step.stinger("lost");
        let outcome = self.outcome();
        if self.menus.playing == ENDLESS {
            let now = Reached { score: Some(f64::from(self.run.score)), ..Reached::default() };
            let record = saves::won(step, ENDLESS, &now);
            let outcome = Outcome { record, ..outcome };
            self.menus.finish(step, outcome.title("They got you"));
        } else {
            self.menus.lose(step, outcome);
        }
    }

    /// Name everything that is shown over the game.
    fn show(&mut self, player: Entity) {
        let (world, hud, run) = (&self.world, &mut self.hud, &self.run);
        if let Some(health) = world.get::<Health>(player) {
            hud.bar("health", health.share());
        }
        if let Some((_, own, gun)) = arms::in_hand(world) {
            if gun.magazine > 0 {
                hud.shots(gun.shots, gun.magazine, gun.spare).text(&own.name);
            }
            let loads = (gun.now.loading > 0).then(|| 1. - f64::from(gun.now.loading) / f64::from(gun.loads.max(1)));
            hud.crosshair(gun.spread + gun.now.heat).loads(loads);
        }
        if run.score > 0 {
            hud.score(f64::from(run.score));
            hud.times(run.times, run.left);
        }
        if let Some((at, why)) = cues::locked(world, player) {
            hud.mark("lock", at + Vec3::UP * 1.7).text(&why).point();
        }
        let near = pickup::nearest(world, player);
        if let Some(it) = near
            && let Some(own) = world.get::<pickup::Usable>(it)
        {
            hud.sign(pickup::middle(world, it) + Vec3::UP * 0.35, "use", format!("{} {}", own.text, own.name).trim());
        }
        if run.learns > 0. {
            run.teaches.iter().for_each(|(action, text)| _ = hud.hint(action, text));
        }
        let goal = run.goal.chars().next().and_then(|letter| crate::kit::plan::find(world, letter).into_iter().next());
        // Whoever stands before it sees its key instead.
        if let Some(goal) = goal.filter(|_| near.is_none()) {
            hud.mark("goal", goal.at + Vec3::UP * 1.6).text(&run.task).point();
        }
        if let Some((_, own)) = world.first::<Waves>().filter(|(_, own)| own.now.wave > 0) {
            hud.count("foe", own.left() as u32, None);
        }
    }

    /// On the title, beside the entries of the menu: the grade, and the way into the endless mode.
    fn choose(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let grades = self.world.files::<Grade>();
        let mut all: Vec<(&String, &Grade)> = grades.iter().collect();
        all.sort_by_key(|(_, grade)| grade.place);
        let best = Progress::of(ui).levels.get(ENDLESS).and_then(|reached| reached.score);
        ui.anchor(Anchor::BottomRight).id("choice").width(370).gap(8).align(Align::Stretch).panel(|ui| {
            ui.caption("How hard");
            ui.gap(6).row(|ui| {
                for (name, grade) in &all {
                    let mine = **name == self.grade;
                    if ui.id(name).grow(1).selectable(&grade.name, mine).clicked() && !mine {
                        send.push(Command::Grade((*name).clone()));
                    }
                }
            });
            if let Some((_, grade)) = all.iter().find(|(name, _)| **name == self.grade) {
                ui.caption(&grade.about);
            }
            if ui.id("holdout").button("Hold out: endless waves").clicked() {
                send.push(Command::Menu(menus::Command::Play(ENDLESS.into())));
            }
            if let Some(best) = best {
                ui.caption(format!("Your best: {best:.0}"));
            }
        });
    }
}

/// Whether this is what the key of an action does, for whoever has just learnt it.
fn does(command: &Command, action: &str) -> bool {
    match (command, action) {
        (Command::Move(wish), "ahead") => wish.way != Vec3::ZERO,
        (Command::Move(wish), "jump") => wish.jump,
        (Command::Move(wish), "sprint") => wish.sprint,
        (Command::Move(wish), "aim") => wish.aim,
        (Command::Shoot(wish), "shoot") => wish.shoot,
        (Command::Shoot(wish), "reload") => wish.reload,
        (Command::Draw(_), "last" | "next") => true,
        _ => false,
    }
}

fn capital(text: &str) -> String {
    text[..1].to_uppercase() + &text[1..]
}

/// Machines that still stand, for the bots and the tests.
pub fn machines(world: &World) -> impl Iterator<Item = (Entity, Vec3)> + '_ {
    let up = |one: Entity| world.get::<Health>(one).is_some_and(|health| !health.is_down());
    world.all::<Foe>().map(|(one, _)| one).filter(move |one| up(*one)).map(|one| (one, world.global(one).origin))
}
