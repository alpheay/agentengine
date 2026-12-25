//! A small dungeon to play: skeletons, spikes, a key upstairs, a lever in the cellar, treasure, and a way out.
use crate::kit::doors::{self, Touch};
use crate::kit::fight::{self, Wish};
use crate::kit::health::{self, Health};
use crate::kit::{hit, numbers, pickup, plan};
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
    /// Names of the keys that the hero has.
    pub keys: Vec<String>,
    /// Chests that were opened.
    pub treasure: u32,
    /// What the player reads for a while, and until which tick.
    pub told: (String, u64),
    pub won: bool,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// `x` to the right and `y` away from the camera, up to 1.
    Walk {
        x: f32,
        y: f32,
    },
    Look(Gaze),
    Fight(Wish),
    /// Open what is near.
    Use,
    Again,
}

impl Game for Demo {
    const NAME: &str = "dungeon";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Dungeon".into();
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "pad left x"]).axis("ahead", ["s/w", "pad left y"]);
        keys.axis("turn", ["left/right", "pad right x"]).axis("tilt", ["down/up", "pad right y"]);
        pickup::keys(keys);
        Wish::keys(keys);
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.load("level/dungeon")?;
        for place in plan::find(&world, '!') {
            let foe = json!({
                "transform": { "position": place.at }, "surface": "bone", "voice": "bones",
                "health": { "most": 36, "team": "bones" }, "fighter": { "harm": 8 }, "rival": { "sight": 6 },
            });
            start.spawn(&mut world, "skeleton-warrior", "foe", foe)?;
        }
        Ok(Self {
            world,
            physics: Physics::new(),
            navigation: Navigation::default(),
            keys: Vec::new(),
            treasure: 0,
            told: (String::new(), 0),
            won: false,
        })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let mut walk = Vec2::ZERO;
        for command in step.commands {
            match command {
                Command::Walk { x, y } => walk = Vec2::new(*x, *y).limit_length(1.),
                Command::Look(look) => look.turn(&mut self.world),
                Command::Fight(wish) => wish.give(&mut self.world),
                Command::Use => {
                    if let Some(hero) = self.world.find("hero") {
                        pickup::touch(&mut self.world, hero);
                    }
                }
                Command::Again => {
                    if let Ok(new) = Self::new(&mut step.start(0, None)) {
                        *self = new;
                    }
                    return;
                }
            }
        }
        let way = View::of(&self.world).along(walk) * 3.6;
        let Some(hero) = self.world.find("hero") else { return };
        let is_down = self.is_down();
        if let Some(character) = self.world.get_mut::<Character>(hero) {
            character.walk = if is_down || self.won { Vec3::ZERO } else { way };
        }
        let done = doors::step(&mut self.world, step, &self.physics);
        self.unlock(step, &done.locked);
        let lids = done.opened.iter().filter(|it| self.world.name(**it).is_some_and(|name| name.ends_with("lid")));
        self.treasure += lids.count() as u32;
        self.take_keys(step, hero);
        self.won |=
            plan::find(&self.world, 'X').iter().any(|end| (self.world.global(hero).origin - end.at).length() < 1.5);
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        step.physics(&mut self.world, &mut self.physics);
        let mut hits = fight::step(&mut self.world, step, &self.physics);
        hits.extend(done.hits);
        hits.extend(health::step(&mut self.world));
        hit::show(&mut self.world, step, &hits);
        numbers::show(&mut self.world, step.tick, &hits);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        let walk = input.vector("right", "ahead");
        if walk != Vec2::ZERO {
            send.push(Command::Walk { x: walk.x, y: walk.y });
        }
        send.extend(Wish::read(&self.world, input).map(Command::Fight));
        if input.pressed("use") {
            send.push(Command::Use);
        }
        if input.pressed("r") {
            send.push(Command::Again);
        }
    }

    fn draw(&self, frame: &mut Frame) {
        numbers::draw(&self.world, frame);
    }

    fn ui(&self, ui: &mut Ui, _: &mut Vec<Command>) {
        let text = if self.is_down() {
            "Press R to begin again".to_owned()
        } else if self.won {
            format!("You are out, with {} of 4 treasures", self.treasure)
        } else if !self.told.0.is_empty() {
            self.told.0.clone()
        } else {
            if let Some(hero) = self.world.find("hero") {
                pickup::prompt(&self.world, hero, ui);
            }
            return;
        };
        ui.anchor(Anchor::Bottom).id("told").panel(|ui| {
            ui.label(text);
        });
    }
}

impl Demo {
    fn is_down(&self) -> bool {
        self.world.find("hero").and_then(|hero| self.world.get::<Health>(hero)).is_some_and(Health::is_down)
    }

    fn tell(&mut self, now: Tick, text: &str) {
        self.told = (text.into(), now.0 + 150);
    }

    /// Try the keys on what is locked.
    fn unlock(&mut self, step: &mut Step<Command>, locked: &[(Entity, Entity)]) {
        let keys: Vec<&str> = self.keys.iter().map(String::as_str).collect();
        let shut = |(_, what): &(Entity, Entity)| {
            matches!(doors::touch(&mut self.world, step, *what, &keys), Touch::Locked(_))
        };
        if locked.iter().any(shut) {
            self.tell(step.tick, "It is locked. The key is upstairs");
        }
    }

    fn take_keys(&mut self, step: &mut Step<Command>, hero: Entity) {
        if self.told.1 < step.tick.0 {
            self.told.0.clear();
        }
        let from = self.world.global(hero).origin;
        let Some(key) = self.world.find("level.key") else { return };
        let at = self.world.global(key).origin;
        if (at - from).length() < 1.2 {
            self.world.despawn(key);
            self.keys.push("key".into());
            step.sound("keys", at);
            step.effect(&mut self.world, "sparks", at + Vec3::UP);
            self.tell(step.tick, "A key");
        }
    }
}

#[cfg(test)]
use agentengine_game::nav::WalkerState;

/// The hero without foes, who goes to a place by itself.
#[cfg(test)]
fn alone() -> Result<Play<Demo>> {
    let mut play = Play::<Demo>::new(1)?;
    for foe in ["foe", "foe-2", "foe-3", "foe-4", "foe-5"] {
        let game = play.game_mut();
        if let Some(foe) = game.world.find(foe) {
            game.world.despawn(foe);
        }
    }
    play.set("world/hero/health", json!({"most": 1000, "team": "us"}))?;
    play.step(5);
    Ok(play)
}
/// Whether the hero gets there, or only as near as it can.
#[cfg(test)]
fn goes(play: &mut Play<Demo>, to: Vec3) -> Result<bool> {
    let hero = play.game().world.find("hero").unwrap();
    let walker = Walker { goal: Some(to.into()), speed: 5., approach: true, ..Walker::default() };
    play.game_mut().world.insert(hero, walker);
    let state = |game: &Demo| game.world.get::<Walker>(hero).unwrap().state.clone();
    play.until(3000, |game| matches!(state(game), WalkerState::Arrived | WalkerState::Stuck(_)))?;
    let has = state(play.game()) == WalkerState::Arrived;
    play.game_mut().world.remove::<Walker>(hero);
    Ok(has)
}
#[cfg(test)]
fn place(play: &Play<Demo>, letter: char) -> Vec3 {
    plan::find(&play.game().world, letter)[0].at
}

#[test]
fn the_way_out_needs_the_key_from_upstairs() -> Result<()> {
    let mut play = alone()?;
    let end = place(&play, 'X');
    // The last gate is shut.
    assert!(!goes(&mut play, end)?);
    play.send(Command::Use).step(90);
    assert!(play.game().told.0.contains("locked"), "{:?}", play.game().told);
    // Up the stairs, over the gallery and into the room above the library.
    let key = place(&play, 'k');
    assert!(key.y == 3. && goes(&mut play, key)?);
    assert_eq!(play.game().keys, ["key"]);
    assert!(!goes(&mut play, end)?);
    play.send(Command::Use).step(150);
    assert!(goes(&mut play, end)? && play.game().won);
    play.check()
}

#[test]
fn the_lever_opens_the_vault_and_a_chest_counts() -> Result<()> {
    let mut play = alone()?;
    let gold = place(&play, '$');
    assert!(!goes(&mut play, gold + Vec3::new(0., 0., -1.5))?);
    let lever = place(&play, 'I');
    assert!(goes(&mut play, lever + Vec3::RIGHT * 1.2)?);
    play.send(Command::Use).step(150);
    assert!(goes(&mut play, gold + Vec3::new(0., 0., -1.4))?);
    play.send(Command::Use).step(60);
    assert_eq!(play.game().treasure, 1);
    play.check()
}

#[test]
fn skeletons_fight_and_can_be_beaten() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    let foe = play.game().world.find("foe").unwrap();
    let at = play.game().world.global(foe).origin;
    play.set("world/hero/transform/position", json!([at.x, at.y, at.z + 2.]))?;
    play.step(600);
    let lost = play.get("world/hero/health/lost")?;
    assert!(lost > 0., "nobody has struck");
    play.set("world/hero/health", json!({"most": 1000, "team": "us"}))?;
    for _ in 0..60 {
        play.press("strike").step(30);
    }
    assert!(play.game().world.get::<Health>(foe).is_none_or(Health::is_down));
    play.check()
}
