//! The state of the game, what changes it, and the order of a step. What belongs to the days is in `nights.rs`, what the
//! ranger can do in `ranger.rs`, fire and fence in `camp.rs`, animals and finds in `wild.rs`, and the pages in `pages.rs`.
use super::nights::{Phase, Run};
use super::{camp, nights, ranger, wild};
use crate::kit::hud::{self, Hud};
use crate::kit::menus::{self, Menus};
use crate::kit::top_down::{self, Wish};
use crate::kit::{ambience, boss, clock, enemy, fight, health, hit, moves, numbers, pickup, shoot};
use agentengine_game::Cursors;
use agentengine_game::prelude::*;

static CURSORS: Tuning<Cursors> =
    Tuning::new("assets/ui/cursors.toml", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ui/cursors.toml")));
/// The look of all pages. `assets/ui` has others: iron, royal and frost.
static THEME: Tuning<Theme> =
    Tuning::new("assets/ui/wood.toml", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ui/wood.toml")));

#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
    pub menus: Menus,
    pub hud: Hud,
    /// Everything about this game that is not in the world: the night, the wood, the gifts.
    pub run: Run,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
    Menu(menus::Command),
    /// The bow is drawn for as long as this comes, and shoots by itself.
    Shoot,
    Ember,
    Storm,
    Use,
    Drink,
    /// One of the cards that lie there.
    Pick(u32),
}

impl Game for State {
    const NAME: &str = "top-down";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "The Seventh Night".into();
        settings.theme = Some(&THEME);
        settings.cursors = Some(&CURSORS);
        let keys = &mut settings.bindings;
        for (name, sources, label) in [
            ("shoot", ["mouse left", "pad right trigger"], "Bow"),
            ("ember", ["mouse right", "pad left trigger"], "Throw embers"),
            ("storm", ["q", "pad right shoulder"], "Storm of arrows"),
            ("dodge", ["space", "pad south"], "Dodge"),
            ("use", ["e", "pad west"], "Use"),
            ("drink", ["f", "pad north"], "Eat a herb"),
        ] {
            keys.action(name, sources).label(name, label);
        }
        // The ranger neither jumps nor sneaks, and nothing walks to where one clicks.
        for unused in ["jump", "sprint", "slow", "crouch", "go"] {
            keys.action(unused, [] as [&str; 0]);
        }
        top_down::keys(keys);
        menus::settings(settings);
        settings.tables.push(&hud::TABLE);
        settings.tables.push(&camp::TUNE);
        settings.tables.push(&nights::TABLE);
        settings.tables.push(&nights::LEVELS);
        settings.tables.push(&ranger::GIFTS);
    }

    fn types(types: &mut Types) {
        crate::kit::types(types);
        camp::types(types);
        wild::types(types);
        nights::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let menus = Menus::new(start);
        Ok(Self {
            world: start.load(if menus.playing.is_empty() { &menus::TABLE.scene } else { "valley" })?,
            physics: Physics::new(),
            navigation: Navigation::default(),
            menus,
            hud: Hud::default(),
            run: Run::new(start.random.bits()),
        })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let pilot = if self.run.pilot > 0 && !self.menus.is_paused() { self.pilot(step.tick) } else { Vec::new() };
        for command in step.commands.iter().chain(&pilot) {
            match command {
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Look(look) => look.turn(&mut self.world),
                Command::Menu(command) => self.menus.obey(command, step),
                Command::Shoot => self.run.shoots = true,
                Command::Ember => self.throw_ember(step),
                Command::Storm => self.call_storm(step),
                Command::Use => self.use_it(step),
                Command::Drink => self.eat_herb(step),
                Command::Pick(card) => self.pick(step, *card as usize),
            }
        }
        // The first world is of `new`, all others are of the menu.
        if self.menus.step(&mut self.world, step) || !self.run.begun {
            self.begin(step);
        }
        clock::step(&mut self.world, step);
        self.weather(step);
        ambience::step(&mut self.world, step);
        if self.menus.is_paused() {
            return;
        }
        if !self.run.cards.is_empty() {
            // The world waits until one is taken.
            self.run.lie += 1;
            step.waits();
            return step.freeze(&mut self.world, 2);
        }
        self.hud.step(step.seconds);
        self.hud.lift(boss::room(&self.world));
        if !self.menus.is_over() {
            self.go_on(step);
            self.camp(step);
        }
        self.wild(step);
        self.ranger(step);

        let mut told = boss::step(&mut self.world, step, &self.physics);
        let foes = enemy::step(&mut self.world, step, &self.physics);
        self.break_things(step);
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        let walks = top_down::step(&mut self.world, step);
        step.physics(&mut self.world, &mut self.physics);
        top_down::show(&mut self.world, step, &walks);
        enemy::show(&mut self.world, step, &foes);

        let mut hits = shoot::step(&mut self.world, step, &self.physics);
        hits.extend(fight::step(&mut self.world, step, &self.physics));
        hits.extend(foes.hits);
        hits.append(&mut told.hits);
        hits.extend(health::step(&mut self.world));
        hits.append(&mut self.run.blows);
        self.after_hits(step, &hits);
        hit::show(&mut self.world, step, &hits);
        numbers::show(&mut self.world, step.tick, &hits);
        self.show(step);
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
        if !self.run.cards.is_empty() {
            let keys = ["1", "2", "3"].iter().position(|key| input.pressed(key));
            return send.extend(keys.map(|card| Command::Pick(card as u32)));
        }
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(Wish::read(&self.world, input).map(Command::Move));
        if input.held("shoot") {
            send.push(Command::Shoot);
        }
        for (key, command) in
            [("ember", Command::Ember), ("storm", Command::Storm), ("use", Command::Use), ("drink", Command::Drink)]
        {
            // Whoever holds the key goes on chopping.
            if input.pressed(key) || key == "use" && input.held(key) && self.is_at_tree() {
                send.push(command);
            }
        }
    }
    fn mouse(&self) -> Mouse {
        Mouse::Visible
    }
    fn preferences(&self) -> Preferences {
        self.menus.preferences()
    }

    fn draw(&self, frame: &mut Frame) {
        if self.menus.is_open() {
            return;
        }
        numbers::draw(&self.world, frame);
        enemy::draw(&self.world, frame);
        boss::draw(&self.world, frame);
        self.draw_far_foes(frame);
        self.hud.draw(frame);
        if self.run.cards.is_empty() {
            frame.cursor("aim");
        }
        self.draw_page(frame);
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        if !self.menus.is_open() {
            self.cards(ui, send);
        }
        self.menus.ui(ui, send, Command::Menu);
    }

    fn playtest(&self, bot: &mut Bot) {
        self.watch(bot);
    }
}

impl State {
    pub fn player(&self) -> Option<Entity> {
        self.world.find("player")
    }
    /// Where somebody or something stands. The middle of the valley if it is gone.
    pub fn at(&self, who: Option<Entity>) -> Vec3 {
        who.map_or(Vec3::ZERO, |who| self.world.global(who).origin)
    }
    pub fn is_at_tree(&self) -> bool {
        let next = self.player().and_then(|who| pickup::nearest(&self.world, who));
        next.is_some_and(|it| self.world.has::<wild::Deadwood>(it))
    }
    pub fn is_night(&self) -> bool {
        matches!(self.run.phase, Phase::Dusk | Phase::Night)
    }
    /// The ranger shows something, if he has the time for it.
    pub fn plays<C>(&mut self, step: &Step<C>, name: &str) {
        if let Some(who) = self.player() {
            moves::play_over(&mut self.world, step, who, &[name], 0.1);
        }
    }
    /// Somebody new on the ground, with what is different from the prefab.
    pub fn put<C>(&mut self, step: &mut Step<C>, prefab: &str, name: &str, at: Vec3, more: Value) -> Option<Entity> {
        let mut changes = json!({"at": [at.x, at.y, at.z], "on_ground": {}});
        if let (Some(all), Some(more)) = (changes.as_object_mut(), more.as_object()) {
            all.extend(more.clone());
        }
        step.spawn(&mut self.world, prefab, name, changes)
    }
}
