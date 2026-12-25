//! The state of the game, what changes it, and the order in which a tick goes.
use super::maps::Trip;
use super::{fight, folk, guardian, look, maps, works};
use crate::kit::dialogue::{self, Dialogue, Show};
use crate::kit::inventory::{self, Bag, Wish as Hand};
use crate::kit::menus::{self, Menus, Outcome};
use crate::kit::quest::{self, News, Quests};
use crate::kit::shop::{self, Wish as Trade};
use crate::kit::{enemy_flat, flat_top_down, health, hud, pickup, story};
use agentengine_game::prelude::*;

/// Everything that a later tick depends on. Agents see it and set it by path.
#[derive(Clone, Reflect)]
pub struct State {
    /// The map that is seen: `assets/scenes`.
    pub world: World,
    pub physics: Physics2,
    pub menus: Menus,
    pub hud: hud::Hud,
    /// Talks, and what they remember: `assets/dialogues`.
    pub dialogue: Dialogue,
    /// Tasks: `assets/quests`.
    pub quests: Quests,
    /// Where the hero is, what was done there, and how late it is.
    pub trip: Trip,
    /// One of `assets/effort.toml`: `light`, `usual` or `heavy`.
    pub effort: String,
    /// How often the hero had to begin again.
    pub falls: u32,
}

/// What the player, a talk, a test or an agent can do. A talk does it with `[send rest]`.
#[derive(Clone, Reflect)]
pub enum Command {
    Menu(menus::Command),
    Move(flat_top_down::Wish),
    Strike,
    Shoot,
    /// The next blow goes to this place, where the mouse is.
    Aim(Vec2),
    /// Whatever is in front of the hero: talk, open, read, pick up.
    Use,
    Talk(dialogue::Wish),
    Task(quest::Wish),
    Bag(Hand),
    Trade(Trade),
    /// Whoever has a `shop` here shows what there is.
    Shop,
    /// To another map: `inn/door`, by scene and entity.
    Go(String),
    /// At a shrine: well again, and saved.
    Rest,
    /// Until this hour of the day. At night the hero gets well.
    Sleep(f32),
    /// Another weight of the bag, by its name in `assets/effort.toml`.
    Effort(String),
    /// The voice from below.
    Broom,
    /// The great frog is awake.
    Fight,
    /// It is all told.
    Finish,
}

impl Game for State {
    const NAME: &str = "adventure";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "The Late Letter".into();
        settings.theme = Some(&look::THEME);
        settings.cursors = Some(&look::CURSORS);
        settings.tables.push(&maps::DAY);
        settings.tables.push(&fight::EFFORTS);
        let keys = &mut settings.bindings;
        keys.group("Moving");
        // The cross of a gamepad belongs to the belt and the journal.
        keys.axis("right", ["a/d", "left/right", "pad left x"]).label("right", "Left/Right");
        keys.axis("up", ["s/w", "down/up", "pad left y"]).label("up", "Down/Up");
        keys.action("dash", ["space", "shift", "pad south"]).label("dash", "Roll");
        flat_top_down::keys(keys);
        keys.group("Doing");
        keys.action("use", ["e", "pad north"]).label("use", "Talk, open, take");
        keys.action("strike", ["mouse left", "k", "pad west"]).label("strike", "Sword");
        keys.action("shoot", ["mouse right", "l", "pad east", "pad right trigger"]).label("shoot", "Bow");
        Hand::keys(keys);
        keys.action("journal", ["j", "pad down"]).label("journal", "Journal");
        keys.group("Talks");
        keys.action("talk_next", ["e", "space", "enter", "mouse left", "pad south", "pad north"])
            .label("talk_next", "Go on");
        dialogue::keys(keys);
        menus::settings(settings);
    }

    fn types(types: &mut Types) {
        crate::kit::types(types);
        types.add::<maps::Place>().add::<maps::Door>().add::<maps::Chamber>().add::<maps::Lamp>().add::<maps::Only>();
        types.add::<maps::Moved>().add::<maps::Begins>().add::<maps::Tip>().add::<works::Bridge>();
        types.add::<fight::Hero>().add::<fight::Arrow>().add::<fight::Breakable>().add::<fight::Brief>();
        types.add::<works::Trigger>().add::<works::Gate>().add::<works::Chest>().add::<works::Stone>();
        types.add::<folk::Stroll>().add::<folk::Hen>().add::<folk::Coop>().add::<guardian::Guardian>();
        types.add::<guardian::Rock>().add::<folk::Bob>().add::<folk::Breeze>();
    }

    fn new(start: &mut Start) -> Result<Self> {
        // `--scene wood` goes there at once, for whoever builds it.
        let map = start.scene.take().filter(|name| name != "title");
        let mut dialogue = Dialogue::new(start);
        dialogue.show = Show::Box;
        let mut state = Self {
            world: start.load("title")?,
            physics: maps::still(),
            menus: Menus::new(start),
            hud: hud::Hud::default(),
            dialogue,
            quests: Quests::default(),
            trip: Trip::default(),
            effort: "usual".into(),
            falls: 0,
        };
        if let Some(map) = map {
            start.scene = Some("village".into());
            state.menus = Menus::new(start);
            start.scene = None;
            state.trip.hour = maps::DAY.get().starts;
            state.go(&map);
        }
        Ok(state)
    }

    /// Compute one tick, a sixtieth of a second.
    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            self.obey(command, step);
        }
        if self.menus.step(&mut self.world, step) {
            self.begin(step);
        }
        self.sky(step);
        folk::drift(&mut self.world, step);
        crate::kit::ambience::step(&mut self.world, step);
        if self.menus.is_paused() || self.menus.playing.is_empty() {
            return step.waits();
        }
        let falls = step.kept("falls").unwrap_or(0);
        if falls > self.falls {
            self.again(falls);
        }
        self.hud.step(step.seconds);
        self.travel(step);
        if inventory::is_paused(&self.world) || shop::is_paused(&self.world) || self.quests.holds() {
            step.freeze(&mut self.world, 1);
        } else {
            self.act(step);
        }
        self.hold(step);
        self.tell(step);
        self.show(step);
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
        if !self.menus.controls(input, send, Command::Menu) || shop::is_open(&self.world) {
            return;
        }
        send.extend(self.dialogue.read(&self.world, input).into_iter().map(Command::Talk));
        if self.dialogue.holds() {
            return;
        }
        send.extend(self.quests.read(input).into_iter().map(Command::Task));
        if self.quests.holds() {
            return;
        }
        send.extend(Hand::read(&self.world, input).into_iter().map(Command::Bag));
        if inventory::is_open(&self.world) {
            return;
        }
        if input.pressed("mouse left") || input.pressed("mouse right") {
            send.push(Command::Aim(input.pointer2()));
        }
        for (key, command) in [("use", Command::Use), ("strike", Command::Strike), ("shoot", Command::Shoot)] {
            if input.pressed(key) {
                send.push(command);
            }
        }
        send.extend(flat_top_down::Wish::read(&self.world, input).map(Command::Move));
    }

    /// Whoever plays with keys alone does not see the pointer in the world.
    fn mouse(&self) -> Mouse {
        let page =
            self.menus.is_open() || self.menus.is_over() || self.menus.playing.is_empty() || self.dialogue.holds();
        let page = page || self.quests.holds() || inventory::is_open(&self.world) || shop::is_open(&self.world);
        if page || self.trip.knows.contains("mouse") { Mouse::Visible } else { Mouse::Hidden }
    }

    fn playtest(&self, bot: &mut Bot) {
        super::bot::playtest(self, bot);
    }
    fn draw(&self, frame: &mut Frame) {
        look::draw(self, frame);
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        look::ui(self, ui, send);
    }
}

impl State {
    pub fn player(&self) -> Option<Entity> {
        self.world.find("player")
    }
    /// Somebody talks, or the picture changes. The hero and the foes wait.
    pub fn waits(&self) -> bool {
        self.dialogue.holds() || self.trip.cover.is_running() && self.trip.goes.is_some() || self.menus.is_over()
    }

    /// The player has used this key, and needs no word about it any more.
    fn knows(&mut self, key: &str) {
        if !self.trip.knows.contains(key) {
            self.trip.knows.insert(key.into());
        }
    }

    fn obey(&mut self, command: &Command, step: &mut Step<Command>) {
        let player = self.player();
        match command {
            Command::Menu(command) => self.menus.obey(command, step),
            Command::Talk(wish) => self.dialogue.wish(wish),
            Command::Task(wish) => {
                self.knows("journal");
                self.quests.wish(wish);
            }
            Command::Bag(wish) => {
                self.knows(if matches!(wish, Hand::Quick(_)) { "quick" } else { "bag" });
                wish.give(&mut self.world);
            }
            Command::Trade(wish) => wish.give(&mut self.world),
            Command::Shop => {
                if let Some(it) = self.world.first::<shop::Shop>().map(|(it, _)| it) {
                    Trade::Open(it).give(&mut self.world);
                }
            }
            Command::Go(to) => self.go(to),
            Command::Rest => self.rest(step),
            Command::Sleep(hour) => self.sleep(*hour, step),
            Command::Effort(name) => self.set_effort(name, step),
            Command::Broom => self.broom(step),
            Command::Fight => self.wake(step),
            Command::Finish => {
                let done = self.quests.all.values().filter(|own| own.state == quest::State::Done).count() as f64;
                let coins = player.and_then(|who| self.world.get::<Bag>(who)).map_or(0, |bag| bag.count("coin"));
                let stars = 1 + u32::from(done >= 6.) + u32::from(self.falls == 0);
                let end = Outcome::new().title("Delivered").text("Sixty years late, and just in time for the cake.");
                let end = end.count_of("Tasks", done, 6.).count("Coins", coins).stars(stars);
                self.menus.win(step, end.time(self.menus.played));
            }
            _ if self.waits() => {}
            Command::Move(wish) => {
                self.knows(if wish.dash { "dash" } else { "right+up" });
                wish.give(&mut self.world);
            }
            Command::Aim(to) => {
                self.knows("mouse");
                self.aim(*to);
            }
            Command::Strike => {
                self.knows("strike");
                self.wish(fight::Act::Strike);
            }
            Command::Shoot => {
                self.knows("shoot");
                self.wish(fight::Act::Shoot);
            }
            Command::Use => {
                self.knows("use");
                if !self.let_go(step) {
                    player.and_then(|who| pickup::touch(&mut self.world, who));
                }
            }
        }
    }

    /// Everything from the beginning, in a world that `menus` has just loaded.
    fn begin(&mut self, step: &mut Step<Command>) {
        let mut start = step.start(step.tick.0, None);
        self.physics = maps::still();
        self.dialogue = Dialogue { show: Show::Box, ..Dialogue::new(&mut start) };
        self.quests = Quests::default();
        (self.hud, self.trip, self.falls) = (hud::Hud::default(), Trip::default(), 0);
        step.keep("falls", 0u32);
        if !self.menus.playing.is_empty() {
            self.arrive(step, "village/start");
            self.dialogue.begin("village/begins");
        }
    }

    /// All that moves, and all that hurts.
    fn act(&mut self, step: &mut Step<Command>) {
        let mut hits = self.hands(step);
        self.stroll(step);
        let told = flat_top_down::step(&mut self.world, step);
        flat_top_down::show(&mut self.world, step, &told);
        if !self.waits() {
            let told = enemy_flat::step(&mut self.world, step, &self.physics);
            enemy_flat::show(&mut self.world, step, &told);
            hits.extend(told.hits);
            hits.extend(self.guardian(step));
        } else {
            self.world.each::<(&mut Character2, &enemy_flat::EnemyFlat)>(|_, (body, _)| body.walk = Vec2::ZERO);
        }
        hits.extend(self.ground(step));
        hits.extend(health::step(&mut self.world));
        self.feel(step, &hits);
        step.physics2(&mut self.world, &mut self.physics);
        self.work(step);
    }

    /// The bag and the shop.
    fn hold(&mut self, step: &mut Step<Command>) {
        for deal in shop::step(&mut self.world, step) {
            step.log(json!({"shop": format!("{:?} {} {}", deal.what, deal.count, deal.item)}));
        }
        for done in inventory::step(&mut self.world, step) {
            if done.what == inventory::Deed::Got {
                self.got(step, &done.item, done.count);
            }
        }
        let Some((who, bag)) = inventory::player(&self.world) else { return };
        let names = bag.things.iter().chain(bag.worn.values()).map(|thing| &thing.item).chain(bag.purse.keys());
        let all = names.map(|name| (name.clone(), json!(bag.count(name) + u32::from(bag.wears_at(name).is_some()))));
        let all = all.filter(|(name, _)| !name.is_empty()).collect::<Value>();
        let left = self.world.get::<health::Health>(who).map_or(0., health::Health::share);
        self.dialogue.story.tell("bag", all);
        self.dialogue.story.tell("health", left);
        self.dialogue.story.tell("hour", self.trip.hour);
        self.dialogue.story.tell("effort", self.effort.as_str());
    }

    /// Talks and tasks.
    fn tell(&mut self, step: &mut Step<Command>) {
        let told = self.dialogue.step(&mut self.world, step);
        for command in told.iter().filter_map(story::command::<Command>) {
            match command {
                Ok(command) => self.obey(&command, step),
                Err(fault) => step.fault(fault),
            }
        }
        let Some(who) = self.player() else { return };
        for news in self.quests.step(&mut self.world, step, &mut self.dialogue, &told) {
            match news {
                News::Give { item, count } => {
                    inventory::give(&mut self.world, step, who, &item, count);
                    self.got(step, &item, count);
                }
                News::Take { item, count } => {
                    let bag = self.world.get_mut::<Bag>(who);
                    let _ = bag.map(|bag| bag.take(&item, count));
                }
                News::Done(name) => step.log(json!({"done": name})),
                _ => {}
            }
        }
        self.signposts();
    }
}
