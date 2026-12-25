//! The state of the game, what changes it, and what the player sees.
use super::hero::{self, Choice, Player, RULES, Run};
use super::things::{self, Begins, Exit, Fire, Holds, Loot};
use crate::kit::boss::{self, Boss, Doing};
use crate::kit::doors::{self, Opens, Touch};
use crate::kit::enemy::{self, Battle, Enemy};
use crate::kit::health::{self, Guard, Health, Hit};
use crate::kit::hud::Hud;
use crate::kit::menus::{self, End, Menus, Outcome};
use crate::kit::pickup::Pickup;
use crate::kit::third_person::{self, ThirdPerson};
use crate::kit::{ambience, fight, hit, legs, moves, numbers, pickup, shoot};
use agentengine_game::prelude::*;
use agentengine_game::{Device, View};

/// Everything that a later tick depends on. Agents see it and set it by path.
#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
    pub menus: Menus,
    pub hud: Hud,
    /// Who goes down, and what he has with him.
    pub run: Run,
    /// What the player has chosen on the title page.
    pub choice: Choice,
    /// The page of a fire is open, and nothing moves.
    pub rests: bool,
    /// Of this level: chests that are open and that there are, and foes who are beaten.
    pub found: [u32; 2],
    pub beaten: u32,
    /// Ticks for which the music of a fight still goes on.
    pub fights: u32,
    /// The hero is in the level.
    pub entered: bool,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Menu(menus::Command),
    /// Turn the camera by so many degrees.
    Look(Gaze),
    Walk(third_person::Wish),
    Fight(fight::Wish),
    /// The trigger of a staff is held.
    Shoot,
    /// Look at the nearest foe and go around him, or stop that.
    Lock,
    Drink,
    /// Open, take, rest: whatever is in front of the hero.
    Use,
    /// On the title page.
    Choose(Choice),
    /// Something that a fire sells.
    Buy(String),
    /// Go on from the fire.
    Rise,
}

impl Command {
    /// The key for it, for the hints of a level.
    fn action(&self) -> Option<&'static str> {
        Some(match self {
            Self::Fight(fight::Wish::Strike) => "strike",
            Self::Fight(fight::Wish::Heavy) => "heavy",
            Self::Fight(fight::Wish::Block) => "block",
            Self::Walk(wish) if wish.dodge => "dodge",
            Self::Lock => "lock",
            _ => return None,
        })
    }
}

impl Game for State {
    const NAME: &str = "action";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Keep".into();
        settings.quick_effects = true;
        settings.tables.push(&RULES);
        menus::settings(settings);
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "left/right", "pad left x"]).label("right", "Left/Right");
        keys.axis("ahead", ["s/w", "down/up", "pad left y"]).label("ahead", "Back/Ahead");
        keys.axis("turn", ["pad right x"]).axis("tilt", ["pad right y"]);
        keys.action("strike", ["mouse left", "pad west"]).label("strike", "Strike");
        keys.action("heavy", ["q", "pad right trigger"]).label("heavy", "Strike hard");
        keys.action("block", ["mouse right", "pad left shoulder"]).label("block", "Block");
        keys.action("dodge", ["space", "alt", "pad east"]).label("dodge", "Dodge");
        keys.action("sprint", ["shift", "pad left stick"]).label("sprint", "Run");
        keys.action("lock", ["tab", "mouse middle", "pad right stick"]).label("lock", "Look at a foe");
        keys.action("use", ["e", "pad south"]).label("use", "Use");
        keys.action("drink", ["r", "pad north"]).label("drink", "Drink");
    }

    fn types(types: &mut Types) {
        types.files::<hero::Hero>("heroes").add::<Player>();
        things::types(types);
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let menus = Menus::new(start);
        let title = menus::TABLE.scene.clone();
        let world = start.load(&title)?;
        let choice: Choice = start.kept("choice").unwrap_or_default();
        Ok(Self {
            world,
            physics: Physics::new(),
            navigation: Navigation::default(),
            menus,
            hud: Hud::default(),
            run: Run::default(),
            choice,
            rests: false,
            found: [0, 0],
            beaten: 0,
            fights: 0,
            entered: false,
        })
    }

    /// Compute one tick, a sixtieth of a second.
    fn step(&mut self, step: &mut Step<Command>) {
        let mut hits = Vec::new();
        for command in step.commands {
            self.obey(command, step, &mut hits);
        }
        if self.menus.step(&mut self.world, step) || !self.entered {
            self.enter(step);
        }
        if self.menus.is_paused() {
            return;
        }
        if self.rests {
            step.waits();
            step.freeze(&mut self.world, 2);
            return;
        }
        let Some(hero) = self.world.find("hero") else { return };
        let world = &mut self.world;
        self.hud.step(step.seconds);
        hero::step(world, step, &mut self.run, hero);
        if !self.menus.is_over() {
            hero::follow(world, step, &self.physics, hero);
        }
        let walked = third_person::step(world, step);
        let tried: Vec<&str> = step.commands.iter().filter_map(Command::action).collect();
        things::step(world, step, hero, &mut self.hud, &tried);
        let news = boss::step(world, step, &self.physics);
        let told = enemy::step(world, step, &self.physics);
        things::drop_loot(world, step);
        let done = doors::step(world, step, &self.physics);
        step.navigate(world, &mut self.navigation, &mut self.physics);
        step.physics(world, &mut self.physics);
        for (_, door) in done.locked {
            self.unlock(step, door);
        }
        for lid in done.opened {
            self.open(step, lid);
        }
        let world = &mut self.world;
        hits.extend(fight::step(world, step, &self.physics));
        hits.extend(shoot::step(world, step, &self.physics));
        hits.extend(health::step(world));
        enemy::show(world, step, &told);
        for more in [done.hits, told.hits, news.hits, third_person::hurt_by_falls(world, &walked, 14., 6.)] {
            hits.extend(more);
        }
        things::fall_with_him(world, &mut hits);
        for taken in pickup::step(world, step) {
            self.take(step, &taken.what, taken.count);
        }
        let world = &mut self.world;
        hit::show(world, step, &hits);
        numbers::show(world, step.tick, &hits);
        third_person::show(world, step, &walked);
        ambience::step(world, step);
        self.count(step, hero, &hits);
        self.play_music(step);
        self.show(hero);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    /// What the player does becomes commands, so that agents and recordings can do the same.
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if self.rests || !self.menus.controls(input, send, Command::Menu) {
            return;
        }
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        let blocks = input.held("block");
        let walk = third_person::Wish {
            way: View::of(&self.world).along(input.vector("right", "ahead")),
            sprint: input.held("sprint"),
            dodge: input.held("dodge"),
            // Behind the shield one looks where the camera looks, and so does somebody who throws magic.
            aim: blocks || hero::shoots(&self.world) && input.held("strike"),
            // Nobody holds a stick down for long.
            stays: input.device() == Device::Pad,
            ..Default::default()
        };
        if walk != Default::default() {
            send.push(Command::Walk(walk));
        }
        send.extend(fight::Wish::read(&self.world, input).map(Command::Fight));
        if hero::shoots(&self.world) {
            if input.held("strike") {
                send.push(Command::Shoot);
            }
            if input.pressed("heavy") {
                send.push(Command::Fight(fight::Wish::Heavy));
            }
        }
        for (key, command) in [("lock", Command::Lock), ("use", Command::Use), ("drink", Command::Drink)] {
            if input.pressed(key) {
                send.push(command);
            }
        }
    }

    /// The mouse turns the camera, but not while there is something to click.
    fn mouse(&self) -> Mouse {
        if self.menus.is_open() || self.rests { Mouse::Visible } else { Mouse::Captured }
    }
    fn preferences(&self) -> Preferences {
        self.menus.preferences()
    }

    fn draw(&self, frame: &mut Frame) {
        let is_won = self.menus.outcome.as_ref().is_some_and(|outcome| outcome.end == End::Won);
        if self.menus.is_open() || self.rests || is_won && self.menus.is_over() {
            return;
        }
        numbers::draw(&self.world, frame);
        enemy::draw(&self.world, frame);
        shoot::draw(&self.world, frame);
        boss::draw(&self.world, frame);
        self.draw_lock(frame);
        self.hud.draw(frame);
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        self.pages(ui, send);
    }

    fn playtest(&self, bot: &mut Bot) {
        self.play(bot);
    }
}

impl State {
    fn obey(&mut self, command: &Command, step: &mut Step<Command>, hits: &mut Vec<Hit>) {
        if let Command::Menu(command) = command {
            return self.menus.obey(command, step);
        }
        if let Command::Choose(choice) = command {
            self.choice = choice.clone();
            step.keep("choice", choice.clone());
            return self.show_choice(step);
        }
        let Some(hero) = self.world.find("hero").filter(|_| !self.menus.is_paused()) else { return };
        if self.rests {
            match command {
                Command::Buy(name) => self.buy(step, hero, name),
                Command::Rise => {
                    self.rests = false;
                    self.menus.saves.checkpoint(step);
                }
                _ => {}
            }
            return;
        }
        let world = &mut self.world;
        if !hero::is_up(world, hero) || self.menus.is_over() || things::glances(world) {
            return;
        }
        match command {
            Command::Look(look) => look.turn(world),
            Command::Walk(wish) => wish.give(world),
            Command::Fight(fight::Wish::Heavy) if hero::shoots(world) => {
                if let Some(burst) = hero::of(world, &self.run.choice.hero).burst {
                    hits.extend(hero::burst(world, step, &self.physics, hero, &burst));
                }
            }
            Command::Fight(wish) => wish.give(world),
            Command::Shoot => shoot::Wish { shoot: true, reload: false }.give(world),
            Command::Lock => hero::lock(world, &self.physics, hero),
            Command::Drink => {
                if let Some(why) = hero::drink(world, step, &mut self.run, hero) {
                    self.hud.say("potion", why);
                }
            }
            Command::Use => self.touch(step, hero),
            Command::Menu(_) | Command::Choose(_) | Command::Buy(_) | Command::Rise => {}
        }
    }

    /// There is another world now: a level from its beginning, or the scene behind the title.
    fn enter(&mut self, step: &mut Step<Command>) {
        self.entered = true;
        (self.physics, self.navigation, self.hud) = (Physics::new(), Navigation::default(), Hud::default());
        (self.rests, self.beaten, self.fights) = (false, 0, 0);
        let scene = self.menus.playing.clone();
        if scene.is_empty() {
            return self.show_choice(step);
        }
        let first = self.menus.all().first().is_none_or(|level| level.key() == scene);
        // As he came from the floor above. Whoever begins further down has what one would have there.
        let kept: Option<Run> = if first { None } else { step.kept(&format!("run-{scene}")) };
        let depth = self.menus.all().iter().position(|level| level.key() == scene).unwrap_or(0) as u32;
        let fresh =
            Run { choice: self.choice.clone(), weapon: depth.saturating_sub(1), gold: depth * 110, ..Run::default() };
        self.run = kept.unwrap_or(fresh);
        self.run.choice.level = self.choice.level;
        self.run.keys.clear();
        self.run.flasks = self.run.flasks.max(self.run.most_flasks());
        step.keep(&format!("falls-{scene}"), 0);
        self.found = [0, self.world.all::<Holds>().filter(|(_, own)| own.counts).count() as u32];
        let battle =
            Battle { level: self.choice.level, attackers: Some(self.choice.ease().attackers), ..Battle::default() };
        let rules = self.world.spawn_unnamed();
        self.world.insert(rules, battle);
        let place = self.world.first::<Begins>().map(|(it, _)| self.world.global(it));
        let place = place.map_or(Transform::default(), |place| Transform {
            position: place.origin,
            rotation: place.basis.get_rotation_quaternion(),
            scale: Vec3::ONE,
        });
        hero::enter(&mut self.world, step, &self.run, place);
    }

    /// The key for whatever is in front of the hero.
    fn touch(&mut self, step: &mut Step<Command>, hero: Entity) {
        let Some(it) = pickup::touch(&mut self.world, hero) else { return };
        if self.world.has::<Fire>(it) {
            self.rest(step, hero, it);
        } else if self.world.has::<Exit>(it) {
            self.leave(step);
        } else if self.world.has::<Opens>(it) && !moves::is_busy(&self.world, hero) {
            moves::play_over(&mut self.world, step, hero, &["interact"], 0.1);
        }
    }

    /// A lock opens for whoever has the key.
    fn unlock(&mut self, step: &mut Step<Command>, door: Entity) {
        let keys: Vec<&str> = self.run.keys.iter().map(String::as_str).collect();
        if let Touch::Locked(key) = doors::touch(&mut self.world, step, door, &keys) {
            let name = self.world.files::<Loot>().values().find(|loot| loot.key == key).map(|loot| loot.name.clone());
            self.hud.say("lock", &format!("It needs: {}", name.unwrap_or(key)));
        }
    }

    /// Sit down at a fire: whole again, full flasks, and time to buy something.
    fn rest(&mut self, step: &mut Step<Command>, hero: Entity, fire: Entity) {
        let at = self.world.global(fire).origin;
        let hunts = |(foe, own): (Entity, &Enemy)| {
            own.is_after() && hero::is_up(&self.world, foe) && (self.world.global(foe).origin - at).length() < 14.
        };
        if self.world.all::<Enemy>().any(hunts) {
            self.hud.say("skull", "Not while somebody is after you");
            step.sound("refuse", ());
            return;
        }
        hero::heal(&mut self.world, step, hero, 1.);
        self.run.flasks = self.run.flasks.max(self.run.most_flasks());
        self.rests = true;
        self.fights = 0;
        step.sound("fireball", at).volume = 0.5;
    }

    fn buy(&mut self, step: &mut Step<Command>, hero: Entity, name: &str) {
        if !self.run.buy(name) {
            step.sound("refuse", ());
            return;
        }
        self.run.flasks = self.run.flasks.max(self.run.most_flasks());
        hero::arm(&mut self.world, step, &self.run, hero);
        step.sound("buy", ());
    }

    /// Something begins to open. A chest gives what it holds, and a lever shows its gate.
    fn open(&mut self, step: &mut Step<Command>, lid: Entity) {
        if let Some(hero) = self.world.find("hero") {
            things::glance(&mut self.world, step, hero, lid);
        }
        let chest = self.world.parent(lid).unwrap_or(lid);
        let Some(holds) = self.world.get::<Holds>(chest) else { return };
        self.found[0] += u32::from(holds.counts);
        let ahead = self.world.global(chest);
        let at = ahead.origin - ahead.basis.z() * 1.1;
        step.effect(&mut self.world, "chest-open", ahead.origin + Vec3::UP * 0.6);
        things::spill(&mut self.world, step, chest, at);
        step.log(json!({"chests": self.found[0]}));
    }

    /// He has it.
    fn take(&mut self, step: &mut Step<Command>, what: &str, count: u32) {
        let Some(loot) = self.world.files::<Loot>().get(what).cloned() else { return };
        let Some(hero) = self.world.find("hero") else { return };
        self.run.gold += loot.gold * count;
        self.run.flasks += loot.flasks * count;
        if loot.heal > 0. {
            hero::heal(&mut self.world, step, hero, loot.heal);
        }
        if !loot.key.is_empty() {
            self.run.keys.push(loot.key.clone());
        }
        let mut text = loot.text.clone();
        if loot.better {
            self.run.weapon += 1;
            hero::arm(&mut self.world, step, &self.run, hero);
            let weapons = hero::of(&self.world, &self.run.choice.hero).weapons;
            text = match weapons.get(self.run.weapon as usize) {
                Some(weapon) => weapon.name.clone(),
                None => "There is no better one".into(),
            };
            step.stinger("found");
        }
        if !text.is_empty() {
            self.hud.say(&loot.icon, &text);
        }
        if loot.ends {
            hero::triumph(&mut self.world, step, hero, &loot.look);
            self.leave(step);
        }
    }

    /// The level is done.
    fn leave(&mut self, step: &mut Step<Command>) {
        let Some(level) = self.menus.level().cloned() else { return };
        let [found, of] = self.found;
        let next = self.menus.next().map(|next| next.key().to_owned());
        if let Some(next) = &next {
            step.keep(&format!("run-{next}"), self.run.clone());
        }
        let falls: u32 = step.kept(&format!("falls-{}", self.menus.playing)).unwrap_or(0);
        let stars = 1 + u32::from(found == of) + u32::from(falls == 0);
        let title = if next.is_some() { level.name } else { "The king is dead".into() };
        let text = if next.is_some() { "" } else { "Above, for the first time in a hundred years, a bell rings." };
        let outcome = Outcome::new()
            .title(title)
            .text(text)
            .count_of("Chests", found, of)
            .count("Foes", self.beaten)
            .count("Gold", self.run.gold)
            .time(self.menus.played)
            .stars(stars);
        self.menus.win(step, outcome);
        if next.is_none() {
            step.stinger("won");
            // He has earned a moment without a page.
            self.menus.ends = Some(3.5);
        }
    }

    /// Who has fallen in this tick, and what the hero has felt.
    fn count(&mut self, step: &mut Step<Command>, hero: Entity, hits: &[Hit]) {
        for hit in hits {
            let Some(to) = hit.blow.to else { continue };
            if to == hero && hit.is_hurt() && !hit.slow {
                let from = hit.blow.by.filter(|by| self.world.contains(*by)).map(|by| self.world.global(by).origin);
                self.hud.hurt((hit.taken / 40.).min(1.), from.map(Into::into));
            }
            if hit.is_death() && self.world.has::<Enemy>(to) {
                self.beaten += 1;
                step.log(json!({"beaten": self.beaten}));
            }
        }
        if !hero::is_up(&self.world, hero) && !self.menus.is_over() {
            // What a saved game does not know: it is loaded now.
            let name = format!("falls-{}", self.menus.playing);
            let falls: u32 = step.kept(&name).unwrap_or(0);
            step.keep(&name, falls + 1);
            step.stinger("lost");
            self.menus
                .lose(step, Outcome::new().title("You fell").text("The fire still burns.").time(self.menus.played));
        }
    }

    /// Quiet and dark, a fight when there is one, and the boss has his own.
    fn play_music(&mut self, step: &mut Step<Command>) {
        let heat = enemy::heat(&self.world);
        self.fights = if heat > 0.25 { 300 } else { self.fights.saturating_sub(1) };
        let is_on = |own: &Boss| !matches!(own.now.doing, Doing::Waits | Doing::Down);
        let boss = self.world.all::<Boss>().any(|(_, own)| is_on(own));
        if boss {
            step.music("fight-dark");
            step.heat(1.);
        } else if self.fights > 0 {
            step.music("fight");
            step.heat(heat.max(0.4));
        } else {
            step.music("horror");
        }
    }

    /// What stands at the edges of the picture.
    fn show(&mut self, hero: Entity) {
        let world = &self.world;
        // Hints and subtitles stand above the bar of a boss.
        self.hud.lift(boss::room(world));
        if let Some(own) = world.get::<Health>(hero) {
            self.hud.bar("health", own.share());
            if own.share() < 0.4 && self.run.flasks > 0 && !self.menus.is_over() {
                self.hud.hint("drink", "Drink");
            }
        }
        if let Some(own) = world.get::<Guard>(hero) {
            self.hud.bar("guard", own.share());
        } else if let Some(burst) = hero::of(world, &self.run.choice.hero).burst {
            let waits = world.get::<Player>(hero).map_or(0, |own| own.waits);
            self.hud.bar("mana", 1. - waits as f32 / (burst.every * 60.));
        }
        self.hud.count("potion", self.run.flasks, None);
        self.hud.count("coin", self.run.gold, None);
        if !self.run.keys.is_empty() {
            self.hud.count("key", self.run.keys.len() as u32, None);
        }
        if self.menus.is_over() {
            return;
        }
        if let Some(it) = pickup::nearest(world, hero) {
            let text = world.get::<pickup::Usable>(it).map_or(String::new(), |own| own.text.clone());
            self.hud.sign(pickup::middle(world, it) + Vec3::UP * 0.5, "use", &text);
        }
        // What the way on needs has its name above it.
        for (it, own) in world.all::<Pickup>().filter(|(_, own)| own.state == pickup::State::Lies) {
            if let Some(loot) = world.files::<Loot>().get(&own.what).filter(|loot| loot.ends || !loot.key.is_empty()) {
                self.hud.sign(world.global(it).origin + Vec3::UP * 1.2, "", &loot.name);
            }
        }
    }

    /// Whom he looks at.
    fn draw_lock(&self, frame: &mut Frame) {
        let hero = self.world.find("hero").and_then(|hero| self.world.get::<ThirdPerson>(hero));
        let Some(foe) = hero.and_then(|own| own.foe).filter(|foe| self.world.contains(*foe)) else { return };
        let Some(at) = frame.at(frame.place(foe).origin + Vec3::UP * 1.05) else { return };
        frame.circle(at, 7., Color::hex(0x100c0cb0));
        frame.circle(at, 4.5, Color::hex(0xffe7c4ff));
    }

    /// The feet of the hero.
    pub fn here(&self) -> Option<Vec3> {
        self.world.find("hero").map(|hero| legs::feet(&self.world, hero))
    }
}
