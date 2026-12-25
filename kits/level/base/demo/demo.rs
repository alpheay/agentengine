//! A small station to walk through: sliding doors, beams that burn until a switch upstairs turns them off, a card, and
//! the door to the bridge.
use crate::kit::doors::{self, Touch};
use crate::kit::health::{self, Health};
use crate::kit::{pickup, plan};
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
    /// Names of the keys that the hero has.
    pub keys: Vec<String>,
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
    /// Open what is near.
    Use,
    Again,
}

impl Game for Demo {
    const NAME: &str = "base";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Station".into();
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "pad left x"]).axis("ahead", ["s/w", "pad left y"]);
        keys.axis("turn", ["left/right", "pad right x"]).axis("tilt", ["down/up", "pad right y"]);
        pickup::keys(keys);
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self {
            world: start.load("level/base")?,
            physics: Physics::new(),
            navigation: Navigation::default(),
            keys: Vec::new(),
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
        let is_down = self.world.get::<Health>(hero).is_some_and(Health::is_down);
        if let Some(character) = self.world.get_mut::<Character>(hero) {
            character.walk = if is_down || self.won { Vec3::ZERO } else { way };
        }
        health::step(&mut self.world);
        let done = doors::step(&mut self.world, step, &self.physics);
        self.unlock(step, &done.locked);
        for hit in done.hits.iter().filter(|hit| hit.blow.to == Some(hero)) {
            step.shake(&mut self.world, 0.4, ());
            step.sound("hurt", hit.blow.at);
            self.tell(
                step.tick,
                if hit.is_death() {
                    "Press R to begin again"
                } else {
                    "The switch for these beams is above the reactor"
                },
            );
        }
        self.take_keys(step, hero);
        self.won |=
            plan::find(&self.world, 'X').iter().any(|end| (self.world.global(hero).origin - end.at).length() < 1.5);
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        step.physics(&mut self.world, &mut self.physics);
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
        if input.pressed("use") {
            send.push(Command::Use);
        }
        if input.pressed("r") {
            send.push(Command::Again);
        }
    }

    fn ui(&self, ui: &mut Ui, _: &mut Vec<Command>) {
        let text = if self.won {
            "The bridge is yours".to_owned()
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
            self.tell(step.tick, "It wants a card. There is one in the store");
        }
    }

    fn take_keys(&mut self, step: &mut Step<Command>, hero: Entity) {
        if self.told.1 < step.tick.0 {
            self.told.0.clear();
        }
        let from = self.world.global(hero).origin;
        let Some(key) = self.world.find("level.card") else { return };
        let at = self.world.global(key).origin;
        if (at - from).length() < 1.2 {
            self.world.despawn(key);
            self.keys.push("card".into());
            step.sound("pick-up", at);
            step.effect(&mut self.world, "sparks", at + Vec3::UP);
            self.tell(step.tick, "A card for the bridge");
        }
    }
}

#[cfg(test)]
use agentengine_game::nav::WalkerState;

/// Whether the hero gets there by itself, or only as near as it can.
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
fn the_switch_upstairs_the_card_and_the_bridge() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.set("world/hero/health", json!({"most": 10_000, "team": "us"}))?;
    let (bridge, card, switch) = (place(&play, 'X'), place(&play, 'k'), place(&play, 'I'));
    // Through three sliding doors, but not through the one that wants a card.
    assert!(!goes(&mut play, bridge)?);
    play.send(Command::Use).step(5);
    assert!(play.game().told.0.contains("card"), "{:?}", play.game().told);
    assert_eq!(play.get("world/hero/health/lost")?, 0.);
    // The beams burn.
    assert!(goes(&mut play, card)?);
    assert_eq!(play.game().keys, ["card"]);
    assert!(play.get("world/hero/health/lost")? >= 30.);
    // The switch is up the stairs, and turns them off.
    assert!(switch.y == 3. && goes(&mut play, switch + Vec3::BACK * 1.4)?);
    play.send(Command::Use).step(60);
    assert_eq!(play.get("world/level.switch.lever/opens/open")?, 1.);
    assert_eq!(play.get("world/level.lasers.beams/opens/open")?, 1.);
    play.set("world/hero/health/lost", 0.)?;
    assert!(goes(&mut play, card)? && !play.game().won);
    assert!(!goes(&mut play, bridge)?);
    assert_eq!(play.get("world/hero/health/lost")?, 0.);
    play.send(Command::Use).step(90);
    assert_eq!(play.get("world/level.door-heavy.left/opens/open")?, 1.);
    let has = goes(&mut play, bridge)?;
    assert!(has && play.game().won, "{has} {:?} {bridge:?}", play.value("world/hero/transform/position")?);
    assert!(play.sounds().contains(&"slide-open"), "{:?}", play.sounds());
    play.check()
}
