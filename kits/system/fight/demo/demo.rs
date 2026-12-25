//! An arena in which a knight fights skeletons, by hand or by itself.
use crate::kit::fight::{self, Fighter, Rival, Wish};
#[cfg(test)]
use crate::kit::health::Outcome;
use crate::kit::health::{self, Health, Hit, Voice};
#[cfg(test)]
use crate::kit::third_person::ThirdPerson;
use crate::kit::{hit, moves, numbers};
use agentengine_game::physics::{Character, Physics};
use agentengine_game::prelude::*;
#[cfg(test)]
use agentengine_game::{Rig, RigHold, RigKind};
use agentengine_game::{Surface, View};

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// What came of the blows, newest last.
    pub hits: Vec<Hit>,
    /// From 1. Each one has one skeleton more, up to four.
    pub round: u32,
    /// Ticks since this round was decided, one way or the other.
    pub over: u32,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Metres per second.
    Walk(Vec3),
    Fight(Wish),
    /// The hero fights by itself, as the others do.
    Watch,
    /// From the beginning.
    Again,
}

/// Who comes in a round, and how strong each of them is.
const FOES: [(&str, f32, f32, f32); 4] = [
    ("skeleton-warrior", 60., 8., 0.4),
    ("skeleton", 45., 7., 0.),
    ("skeleton-burnt", 45., 7., 0.),
    ("skeleton-champion", 110., 12., 0.5),
];

impl Game for Demo {
    const NAME: &str = "fight";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "Below the hall".into();
        settings.bindings.axis("side", ["a/d", "pad left x"]).axis("ahead", ["s/w", "pad left y"]);
        settings.bindings.action("again", ["r", "pad start"]).label("again", "Again");
        Wish::keys(&mut settings.bindings);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self {
            world: start.load("system/fight")?,
            physics: Physics::default(),
            hits: Vec::new(),
            round: 1,
            over: 0,
        })
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.pressed("again") {
            send.push(Command::Again);
        }
        if self.world.find("hero").is_none_or(|hero| self.world.has::<Rival>(hero)) {
            return;
        }
        let way = View::of(&self.world).along(input.vector("side", "ahead"));
        send.push(Command::Walk(way * 3.6));
        send.extend(Wish::read(&self.world, input).map(Command::Fight));
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Walk(way) => {
                    let hero = self.world.find("hero");
                    if let Some(own) = hero.and_then(|hero| self.world.get_mut::<Character>(hero)) {
                        own.walk = *way;
                    }
                }
                Command::Fight(wish) => wish.give(&mut self.world),
                Command::Watch => {
                    if let Some(hero) = self.world.find("hero") {
                        self.world.insert(hero, Rival { waits: [5, 25], strikes: 3, guards: 0.7, ..Rival::default() });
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
        step.physics(&mut self.world, &mut self.physics);
        let mut hits = fight::step(&mut self.world, step, &self.physics);
        hits.extend(health::step(&mut self.world));
        hit::show(&mut self.world, step, &hits);
        numbers::show(&mut self.world, step.tick, &hits);
        self.hits.extend(hits);
        self.go_on(step);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn draw(&self, frame: &mut Frame) {
        numbers::draw(&self.world, frame);
        let say = |frame: &mut Frame, large: &str, small: &str, color: u32, ticks: u32| {
            let (soft, at) = (f64::from(ticks.min(20)) / 20., Vec2::new(frame.size.x * 0.5, frame.size.y * 0.1));
            let high = if small.is_empty() { 76. } else { 112. };
            let panel = Rect2::new(at - Vec2::new(210., 14.), Vec2::new(420., high));
            frame.rounded(panel, 12., Color::hex(0x14100cd0).with_alpha(soft * 0.8));
            frame.text_centered(large, at, 44., Color::hex(color).with_alpha(soft));
            frame.text_centered(small, at + Vec2::new(0., 58.), 22., Color::hex(0xf6ecd8ff).with_alpha(soft));
        };
        if self.is_lost() {
            say(frame, "You fell", "R to try again", 0xff6a58ff, self.over);
        } else if self.over > 40 {
            say(frame, &format!("Round {} is won", self.round), "", 0xffe2a8ff, self.over - 40);
        }
    }
}

impl Demo {
    fn is_lost(&self) -> bool {
        self.world.find("hero").and_then(|hero| self.world.get::<Health>(hero)).is_some_and(Health::is_down)
    }

    /// The next round begins three seconds after the last enemy fell.
    fn go_on(&mut self, step: &mut Step<Command>) {
        let foes = || self.world.all::<Health>().filter(|(_, own)| own.team == "bones");
        if !self.is_lost() && (foes().count() == 0 || foes().any(|(_, own)| !own.is_down())) {
            self.over = 0;
            return;
        }
        self.over += 1;
        let gone: Vec<Entity> = foes().map(|(foe, _)| foe).collect();
        if self.is_lost() || self.over < 200 {
            // What is left of them sinks into the ground before the next ones come.
            let sinks = self.over > 130 && !self.is_lost();
            for foe in gone.into_iter().filter(|_| sinks) {
                self.world.remove::<Character>(foe);
                if let Some(place) = self.world.get_mut::<Transform>(foe) {
                    place.position.y -= 0.012;
                }
            }
            return;
        }
        for foe in gone {
            self.world.despawn(foe);
        }
        self.round += 1;
        let Some(hero) = self.world.find("hero") else { return };
        let here = self.world.global(hero).origin;
        if let Some(health) = self.world.get_mut::<Health>(hero) {
            health.heal(60.);
        }
        let count = (self.round as usize + 1).min(FOES.len());
        // They come out of the ground, on the far side of the hall.
        let side = if here.x < 13.5 { 1. } else { -1. };
        for (at, (prefab, most, harm, guards)) in FOES.into_iter().take(count).enumerate() {
            let place = Vec3::new(13.5 + side * (3. + at as f32 % 2. * 2.4), 0., -12. + (at as f32 - 1.5) * 2.6);
            let place = Transform::at(place).look_at(Vec3::new(here.x, 0., here.z));
            let Some(foe) = step.spawn(&mut self.world, prefab, "", place) else { continue };
            self.world
                .with(foe, Health { most, team: "bones".into(), safe: 60, ..Health::default() })
                .with(foe, Fighter { harm, ..Fighter::default() })
                .with(foe, Rival { guards, rest: 90, ..Rival::default() })
                .with(foe, Surface("bone".into()))
                .with(foe, Voice("bones".into()));
            moves::play(&mut self.world, step, foe, &["spawn"], 0.);
        }
    }
}

#[cfg(test)]
fn duel() -> Result<Play<Demo>> {
    let mut play = Play::<Demo>::scene(1, "system/fight-duel")?;
    play.step(20);
    Ok(play)
}
#[cfg(test)]
fn taken(play: &Play<Demo>) -> Vec<f32> {
    play.game().hits.iter().map(|hit| hit.taken).collect()
}

#[test]
fn a_chain_of_three_strikes_hits_three_times_and_the_last_one_hardest() -> Result<()> {
    let mut play = duel()?;
    for _ in 0..3 {
        play.press("strike").step(1);
        play.until(80, |game| {
            game.world.find("hero").and_then(|hero| game.world.get::<Fighter>(hero)).is_some_and(|own| own.act.open)
        })?;
        play.step(8);
    }
    play.step(90);
    assert_eq!(taken(&play), [12., 12., 18.]);
    // Nobody slides on: both stand again.
    assert!(play.get("world/hero/character/velocity/z")?.abs() < 0.01);
    play.check()
}

/// A camera behind the hero knows with whom he fights, but only while they do.
#[test]
fn the_camera_behind_the_hero_shows_whom_he_fights() -> Result<()> {
    let mut play = duel()?;
    let world = &mut play.game_mut().world;
    let hero = world.find("hero");
    let camera = world.find("camera").expect("there is one");
    world.insert(camera, Rig { kind: RigKind::Behind, target: hero, ..Rig::default() });
    let shown = |play: &Play<Demo>| play.game().world.get::<Rig>(camera).and_then(|rig| rig.foe);
    play.set("world/bones/health/team", "us")?;
    play.step(30);
    assert_eq!(shown(&play), None, "he is a friend");
    play.set("world/bones/health/team", "bones")?;
    play.step(2);
    let foe = shown(&play).expect("he comes at him");
    assert!(Some(foe) != hero && play.game().world.has::<Character>(foe));
    // Too far away to be about to strike, but still near enough to be shown.
    play.set("world/bones/transform/position", json!([0, 0, -4]))?;
    play.step(300);
    assert_eq!(shown(&play), None, "it is over");
    play.set("world/bones/transform/position", json!([0, 0, -4]))?;
    play.press("strike").step(4);
    assert_eq!(shown(&play), Some(foe), "one has raised a weapon");

    // Whoever is locked on by `move/third-person` counts, also from farther away.
    let world = &mut play.game_mut().world;
    let far = world.spawn("far");
    world.with(far, Transform::at(Vec3::new(9., 0., 0.)));
    world.insert(hero.unwrap(), ThirdPerson { foe: Some(far), ..ThirdPerson::default() });
    play.step(2);
    let hold = play.game().world.get::<Rig>(camera).map(|rig| rig.hold);
    assert_eq!((shown(&play), hold), (Some(far), Some(RigHold::Beside)));
    play.check()
}

#[test]
fn a_friend_is_not_hurt_and_neither_is_who_is_too_far_away() -> Result<()> {
    let mut play = duel()?;
    play.set("world/bones/health/team", "us")?;
    play.press("strike").step(80);
    play.set("world/bones/health/team", "bones")?;
    play.set("world/bones/transform/position", json!([0, 0, -4]))?;
    play.press("strike").step(80);
    assert_eq!(taken(&play), [0.; 0]);
    play.check()
}

#[test]
fn a_shield_stops_what_comes_from_the_front_until_it_breaks() -> Result<()> {
    let mut play = duel()?;
    let strike = |play: &mut Play<Demo>| -> Result<Outcome> {
        let before = play.game().hits.len();
        play.set("world/bones/fighter/wish", "strike")?;
        play.until(80, |game| game.hits.len() > before)?;
        let outcome = play.game().hits[before].outcome;
        play.step(90);
        Ok(outcome)
    };
    play.hold("block").step(30);
    assert_eq!(strike(&mut play)?, Outcome::Blocked);
    play.set("world/hero/guard/heals", 0)?;
    play.set("world/hero/guard/worn", 35)?;
    // Then it stands open, and the next blow hurts more.
    play.set("world/hero/fighter/dazed", 400)?;
    assert_eq!(strike(&mut play)?, Outcome::Broken);
    assert_eq!(strike(&mut play)?, Outcome::Hurt);
    assert_eq!(taken(&play), [0., 0., 12.]);
    play.check()
}

#[test]
fn who_is_struck_from_behind_has_no_shield() -> Result<()> {
    let mut play = duel()?;
    play.hold("block").step(30);
    play.set("world/hero/transform/rotation", json!([0, 1, 0, 0]))?;
    play.set("world/bones/fighter/wish", "strike")?;
    play.step(60);
    assert_eq!(taken(&play), [8.]);
    play.check()
}

#[test]
fn a_shield_at_the_last_moment_parries_and_the_answer_hurts_more() -> Result<()> {
    let mut play = duel()?;
    play.set("world/bones/fighter/wish", "strike")?;
    play.step(13).hold("block");
    play.until(20, |game| !game.hits.is_empty())?;
    assert_eq!(play.game().hits[0].outcome, Outcome::Parried);
    play.release("block").step(14).press("strike").step(40);
    assert_eq!(taken(&play)[1..], [18.]);
    play.check()
}

#[test]
fn a_dodge_in_time_is_safe() -> Result<()> {
    let mut play = duel()?;
    play.set("world/bones/fighter/lunge", 0)?;
    play.set("world/bones/fighter/wish", "strike")?;
    play.step(8);
    let from = play.get("world/hero/transform/position/z")?;
    play.press("dodge").step(50);
    assert_eq!(taken(&play), [0.; 0]);
    assert!(play.get("world/hero/transform/position/z")? > from + 1.2, "it went backwards");
    play.check()
}

#[test]
fn whoever_pounces_leaves_the_ground_until_it_is_there() -> Result<()> {
    let mut play = duel()?;
    play.set("world/bones/transform/position", json!([0, 0, -1.2]))?;
    play.set("world/hero/fighter/leap", 0.2)?;
    play.press("strike");
    let (mut high, mut down) = (0_f64, 0);
    for tick in 1..50 {
        play.step(1);
        let height = play.get("world/hero/transform/position/y")?;
        (high, down) = (high.max(height), if height > 0.03 { tick } else { down });
    }
    assert!((0.15..0.22).contains(&high) && (18..34).contains(&down), "{high:.2} m, {down} ticks");
    assert_eq!(taken(&play), [12.]);
    play.check()
}

#[test]
fn without_a_figure_it_still_strikes_and_dies() -> Result<()> {
    let mut play = duel()?;
    for name in ["hero", "bones"] {
        play.set(&format!("world/{name}/animator"), Value::Null)?;
    }
    play.press("strike").step(60).press("heavy").step(80);
    assert_eq!(taken(&play), [12., 12. * 2.2]);
    play.set("world/bones/health/lost", 85)?;
    play.press("strike").step(60);
    assert!(play.game().hits.last().is_some_and(Hit::is_death));
    play.check()
}

#[test]
fn the_arena_fights_itself_to_the_end() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.send(Command::Watch);
    let won = |game: &Demo| {
        let is_down =
            |name| game.world.find(name).and_then(|one| game.world.get::<Health>(one)).is_none_or(Health::is_down);
        is_down("hero") || is_down("bones") && is_down("rattle")
    };
    play.until(60 * 60, won)?;
    play.step(120);
    assert!(play.game().hits.len() > 8);
    play.check()
}
