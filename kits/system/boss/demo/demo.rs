//! The hall of a king. One fights him by hand, or watches somebody of three skills.
use crate::kit::boss::{self, Boss, Doing, What};
use crate::kit::enemy::{self, Enemy, Level};
use crate::kit::fight::{self, Fighter, Wish};
use crate::kit::health::{self, Health, Hit};
use crate::kit::{doors, hit, numbers, shoot};
use agentengine_game::physics::Character;
use agentengine_game::prelude::*;
use agentengine_game::{Rig, Toward, Turns, View};

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
    pub hits: Vec<Hit>,
    pub paused: bool,
    pub events: Vec<boss::Event>,
    pub bot: Option<Bot>,
    /// Ticks since somebody fell.
    pub over: u32,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Metres per second.
    Walk(Vec3),
    Fight(Wish),
    /// Somebody else plays: `easy`, `normal` or `hard` is how well.
    Watch(Level),
    Again,
    /// Everything stands still, or goes on.
    Pause,
}

impl Game for Demo {
    const NAME: &str = "boss";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "The hall of the king".into();
        settings.bindings.axis("side", ["a/d", "pad left x"]).axis("ahead", ["s/w", "pad left y"]);
        settings.bindings.action("again", ["r", "pad select"]).label("again", "Again");
        settings.bindings.action("pause", ["escape", "pad start"]).label("pause", "Pause");
        Wish::keys(&mut settings.bindings);
    }
    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.load("system/boss")?;
        let seed = start.random.bits();
        world.each::<&mut enemy::Battle>(|_, own| own.seed = seed);
        Ok(Self {
            world,
            physics: Physics::default(),
            navigation: Navigation::default(),
            hits: Vec::new(),
            paused: false,
            events: Vec::new(),
            bot: None,
            over: 0,
        })
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.pressed("again") {
            send.push(Command::Again);
        }
        if input.pressed("pause") {
            send.push(Command::Pause);
        }
        if self.bot.is_none() {
            send.push(Command::Walk(View::of(&self.world).along(input.vector("side", "ahead")) * 4.));
            send.extend(Wish::read(&self.world, input).map(Command::Fight));
        }
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Walk(way) => self.walk(*way),
                Command::Fight(wish) => wish.give(&mut self.world),
                Command::Watch(skill) => self.bot = Some(Bot { skill: *skill, ..Bot::default() }),
                Command::Pause => self.paused = !self.paused,
                Command::Again => {
                    if let Ok(new) = Self::new(&mut step.start(step.tick.0, None)) {
                        *self = Self { bot: self.bot.clone(), ..new };
                        // They are put where they began, and do not fly there.
                        self.world.entities().for_each(|one| step.cut(one));
                    }
                    return;
                }
            }
        }
        if self.paused {
            return;
        }
        if let Some(mut bot) = self.bot.take() {
            bot.play(self);
            self.bot = Some(bot);
        }
        doors::step(&mut self.world, step, &self.physics);
        let news = boss::step(&mut self.world, step, &self.physics);
        let told = enemy::step(&mut self.world, step, &self.physics);
        self.look_at_him();
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        step.physics(&mut self.world, &mut self.physics);
        let mut hits = fight::step(&mut self.world, step, &self.physics);
        hits.extend(shoot::step(&mut self.world, step, &self.physics));
        hits.extend(health::step(&mut self.world));
        enemy::show(&mut self.world, step, &told);
        hits.extend(told.hits);
        if news.has(&What::Falls) {
            step.stinger("won");
        }
        self.events.extend(news.events);
        hits.extend(news.hits);
        hit::show(&mut self.world, step, &hits);
        numbers::show(&mut self.world, step.tick, &hits);
        self.hits.extend(hits);
        step.heat(enemy::heat(&self.world).max(if self.king().is_some_and(|(_, own)| own.now.doing != Doing::Waits) {
            0.8
        } else {
            0.
        }));
        if self.is_lost() || self.is_won() {
            self.over += 1;
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn draw(&self, frame: &mut Frame) {
        numbers::draw(&self.world, frame);
        enemy::draw(&self.world, frame);
        if self.paused {
            return frame.title("Pause", "Escape to go on, R to begin again");
        }
        boss::draw(&self.world, frame);
        if self.over > 90 {
            let says = if self.is_won() {
                ("The king has fallen", "R to begin again")
            } else {
                ("You fell", "R to try again")
            };
            frame.title(says.0, says.1);
        }
    }
}

impl Demo {
    fn king(&self) -> Option<(Entity, &Boss)> {
        self.world.first::<Boss>()
    }
    pub fn is_won(&self) -> bool {
        self.king().is_some_and(|(_, own)| own.now.doing == Doing::Down)
    }
    pub fn is_lost(&self) -> bool {
        self.world.find("hero").and_then(|hero| self.world.get::<Health>(hero)).is_none_or(Health::is_down)
    }
    /// The camera turns softly behind the hero, so that the king is always in the picture, and never in front of him.
    fn look_at_him(&mut self) {
        let Some((king, _)) = self.king().filter(|(_, own)| own.now.doing != Doing::Waits) else { return };
        let Some(hero) = self.world.find("hero") else { return };
        let way = self.world.global(king).origin - self.world.global(hero).origin;
        let near = (way.length() / 4.).min(1.) as f32;
        self.world.each::<&mut Rig>(|_, rig| {
            let now = rig.yaw.unwrap_or(0.);
            let to = Vec3::FORWARD.signed_angle_to(Vec3::new(way.x, 0., way.z), Vec3::UP).to_degrees() as f32;
            let left = (to - now + 540.).rem_euclid(360.) - 180.;
            rig.yaw = Some(now + (left * 0.05).clamp(-2.5, 2.5) * near);
        });
    }
    fn walk(&mut self, way: Vec3) {
        let hero = self.world.find("hero");
        if let Some(own) = hero.and_then(|hero| self.world.get_mut::<Character>(hero)) {
            own.walk = way;
        }
    }
}

/// Somebody who plays: out of the marks, and to the king when he stands open. It sees them late or soon, by its skill.
#[derive(Clone, Default, Reflect)]
pub struct Bot {
    pub skill: Level,
    waits: u32,
    /// Ticks for which it goes back, and strikes until then.
    back: u32,
    more: u32,
    /// Ticks since the weapon of the king went up, and for which the shield still stays up.
    raised: u32,
    guards: u32,
}

impl Bot {
    fn play(&mut self, game: &mut Demo) {
        let Some(hero) = game.world.find("hero").filter(|_| !game.is_lost()) else { return game.walk(Vec3::ZERO) };
        let world = &game.world;
        let level = |way: Vec3| Vec3::new(way.x, 0., way.z);
        let here = level(world.global(hero).origin);
        // How long it takes to understand a sign, how near it dares to stay, and how long it waits between two strikes.
        let [late, margin, patience] = match self.skill {
            Level::Easy => [34, 0, 36],
            Level::Normal => [22, 1, 22],
            Level::Hard => [12, 2, 14],
        };
        (self.waits, self.back) = (self.waits.saturating_sub(1), self.back.saturating_sub(1));
        let plans = world.files::<boss::Plan>();
        let mut marks = Vec::new();
        for (_, own) in world.all::<Boss>() {
            let Some(attack) = plans.get(&own.file).and_then(|plan| plan.attacks.get(&own.now.attack)) else {
                continue;
            };
            for blow in own.now.blows.iter().filter(|blow| blow.waits == 0 && blow.ticks > late) {
                marks.push((
                    attack.areas[blow.area as usize].shape,
                    level(blow.at),
                    blow.front,
                    blow.warns - blow.ticks,
                ));
            }
        }
        let hurts = |at: Vec3| {
            marks.iter().any(|(shape, from, front, _)| shape.holds(at - *from, *front, 0.3 + margin as f32 * 0.2))
        };
        let soon = marks
            .iter()
            .filter(|(shape, from, front, _)| shape.holds(here - *from, *front, 0.3))
            .map(|(.., left)| *left)
            .min();
        let mut wish = Wish::Nothing;
        let mut walk = Vec3::ZERO;
        let mut look = Toward::Walk;
        let foes = world.all::<Enemy>().filter(|(who, _)| world.get::<Health>(*who).is_some_and(|own| !own.is_down()));
        let far = |who: Entity| level(world.global(who).origin) - here;
        let foe = foes.map(|(who, _)| who).min_by(|one, other| far(*one).length().total_cmp(&far(*other).length()));
        if hurts(here) {
            // The shortest way out that no wall is in.
            let mut best = (f64::MAX, Vec3::ZERO);
            for angle in 0..16 {
                let way =
                    Quat::from_axis_angle(Vec3::UP, f64::from(angle) * std::f64::consts::TAU / 16.) * Vec3::FORWARD;
                let out = (1..16).map(|part| f64::from(part) * 0.5).find(|far| !hurts(here + way * *far)).unwrap_or(9.);
                let filter = agentengine_game::physics::Filter::all().still().without(hero);
                let wall = game.physics.ray(here + Vec3::UP, way, out as f32 + 0.5, &filter).is_some();
                if !wall && out < best.0 {
                    best = (out, way);
                }
            }
            walk = best.1 * 4.;
            // Too far to walk there in time.
            if soon.is_some_and(|left| best.0 * 15. + 4. > f64::from(left)) && self.skill != Level::Easy {
                wish = Wish::Dodge(best.1);
            }
        } else if let Some(foe) = foe {
            let to = far(foe);
            let thick = if world.has::<Boss>(foe) { 0.5 } else { 0. };
            let raises = world.get::<Fighter>(foe).is_some_and(|own| own.is_striking() && !own.act.open);
            let ahead = here + to.normalized() * 1.2;
            look = if to.length() < 5. { Toward::Entity(foe) } else { Toward::Walk };
            self.raised = if raises && to.length() < 4. { self.raised + 1 } else { 0 };
            // The shield stays until the blow has come.
            self.guards = if self.raised > late { 14 } else { self.guards.saturating_sub(1) };
            if self.guards > 0 {
                wish = Wish::Block;
            } else if self.back > 0 {
                walk = -to.normalized() * 2.5;
            } else if to.length() > 1.9 + thick {
                walk = if hurts(ahead) { Vec3::ZERO } else { to.normalized() * 4. };
            } else if self.waits == 0 {
                wish = Wish::Strike;
                self.waits = patience;
                self.more = if self.more == 0 { 2 } else { self.more - 1 };
                // It strikes a few times and goes, unless the king is out of breath.
                let open = game.king().is_some_and(|(_, own)| own.now.doing == Doing::Open);
                if self.more == 0 && !open && self.skill != Level::Easy {
                    self.back = 40;
                }
            }
        }
        game.walk(walk);
        if let Some(turns) = game.world.get_mut::<Turns>(hero) {
            turns.at = look;
        }
        if wish != Wish::Nothing {
            wish.give(&mut game.world);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::boss::Shape;
    use agentengine_game::land::Decal;

    fn king(game: &Demo) -> Entity {
        game.king().expect("the hall has a king").0
    }
    fn wound(game: &mut Demo, share: f32) {
        let king = king(game);
        let own = game.world.get_mut::<Health>(king).expect("he can be hurt");
        own.lost = own.most * share;
    }
    /// The king has seen a hero who cannot die, and who does nothing.
    fn before_him() -> Result<Play<Demo>> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(1);
        let hero = play.game().world.find("hero").expect("somebody is there");
        play.game_mut().world.get_mut::<Health>(hero).expect("he can be hurt").most = 1e6;
        play.until(400, |game| game.events.iter().any(|event| event.what == What::Begins))?;
        Ok(play)
    }

    #[test]
    fn a_shape_holds_what_its_mark_shows() {
        let front = Vec3::FORWARD;
        let holds = |shape: Shape, x: f32, z: f32| shape.holds(Vec3::new(x, 0., z), front, 0.);
        let circle = Shape::Circle { radius: 3. };
        assert!(holds(circle, 2.9, 0.) && !holds(circle, 2.2, 2.2));
        let ring = Shape::Ring { inner: 3., radius: 6. };
        assert!(!holds(ring, 2.9, 0.) && holds(ring, 0., 5.) && !holds(ring, 0., 6.1));
        let cone = Shape::Cone { radius: 4., angle: 90. };
        assert!(holds(cone, 1., -2.) && !holds(cone, 2., -1.) && !holds(cone, 0., 2.) && !holds(cone, 0., -4.1));
        let line = Shape::Line { length: 8., width: 2. };
        assert!(holds(line, 0.9, -7.9) && !holds(line, 1.1, -4.) && !holds(line, 0., 1.));
        // Whoever is thick is in it sooner.
        assert!(circle.holds(Vec3::new(3.2, 0., 0.), front, 0.3));
    }

    /// Every attack of the plan is seen for a while before it hurts, and it hurts who stays.
    #[test]
    fn a_mark_is_seen_before_each_blow() -> Result<()> {
        let mut play = before_him()?;
        let king = king(play.game());
        let (mut warned, mut seen, mut struck) =
            (0, std::collections::BTreeMap::new(), std::collections::BTreeSet::new());
        for share in [0., 0.4, 0.75] {
            wound(play.game_mut(), share);
            let mut last = String::new();
            for _ in 0..60 * 60 {
                let (events, hits) = (play.game().events.len(), play.game().hits.len());
                play.step(1);
                let (tick, game) = (play.tick().0, play.game());
                for event in game.events[events..].iter().filter(|event| event.who == king) {
                    match &event.what {
                        What::Warns(name) => (warned, last) = (tick, name.clone()),
                        What::Strikes(name) => {
                            let ticks: &mut u64 = seen.entry(name.clone()).or_insert(u64::MAX);
                            *ticks = (*ticks).min(tick - warned);
                        }
                        _ => {}
                    }
                }
                let by_him = |hit: &&Hit| hit.blow.by == Some(king) && hit.taken > 0.;
                if game.king().is_some_and(|(_, own)| own.now.doing == Doing::Attacks)
                    && game.hits[hits..].iter().any(|hit| by_him(&hit))
                {
                    struck.insert(last.clone());
                }
                let marks = game.world.all::<Decal>().count();
                assert!(
                    marks == 0 || game.king().is_some_and(|(_, own)| own.now.doing == Doing::Attacks),
                    "marks without an attack"
                );
            }
        }
        assert_eq!(
            struck.iter().map(String::as_str).collect::<Vec<_>>(),
            ["bones", "charge", "leap", "slam", "sweep", "waves"]
        );
        assert!(seen.values().all(|ticks| *ticks >= 42), "{seen:?}");
        let bad: Vec<_> = play.log().into_iter().filter(|line| line.starts_with("error")).collect();
        assert!(bad.is_empty(), "all its effects are there: {bad:?}");
        Ok(())
    }

    #[test]
    fn its_phases_follow_each_other_and_then_it_falls() -> Result<()> {
        let mut play = before_him()?;
        let king = king(play.game());
        for (phase, share) in [(1, 0.35), (2, 0.7)] {
            wound(play.game_mut(), share);
            play.step(2);
            assert!(play.game().events.iter().any(|event| event.what == What::Phase(phase)));
            let own = play.game().world.get::<Health>(king).expect("he can be hurt");
            assert!(own.safe > 0, "nobody ends it in the moment in which it changes");
            play.step(200);
        }
        let called = play.game().world.all::<Enemy>().count();
        assert!(called >= 2, "his guard has come: {called}");
        // In the middle of an attack.
        play.until(900, |game| game.world.all::<Decal>().next().is_some())?;
        wound(play.game_mut(), 1.);
        play.step(2);
        assert_eq!(play.game().events.last().map(|event| &event.what), Some(&What::Falls));
        assert_eq!(play.game().world.all::<Decal>().count(), 0, "his marks are gone");
        play.step(100);
        let shows = |(_, own): (_, &Animator)| !own.state.is_empty();
        assert!(play.game().world.all::<Animator>().all(shows), "somebody slides after it came out of the ground");
        Ok(())
    }

    /// Whoever is held up on the way must not make good for it all at once.
    #[test]
    fn a_wall_stops_a_charge() -> Result<()> {
        let mut play = before_him()?;
        let king = king(play.game());
        let world = &mut play.game_mut().world;
        let hero = world.find("hero").expect("somebody is there");
        let to = world.global(hero).origin;
        let middle = to + (world.global(king).origin - to) * 0.5;
        let wall = world.spawn("wall");
        // He slides along it, and is free again at the end of his time.
        let shape = agentengine_game::physics::Shape::Box { size: Vec3::new(1.4, 6., 0.3) };
        let turned = Transform { rotation: Quat::from_axis_angle(Vec3::UP, 0.35), ..Transform::at(middle) };
        world.insert(wall, turned);
        world.insert(wall, Collider { shape, ..Collider::default() });
        boss::attack(world, king, "charge");
        let (mut last, mut fastest) = (world.global(king).origin, 0.);
        for _ in 0..400 {
            let now = play.step(1).game().world.global(king).origin;
            (last, fastest) = (now, now.distance_to(last).max(fastest));
        }
        assert!(fastest > 0.2 && fastest < 0.7, "{fastest} metres in one tick");
        Ok(())
    }

    #[test]
    fn the_log_names_an_attack_or_a_file_that_is_missing() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(1);
        let king = king(play.game());
        play.game_mut().world.get_mut::<Boss>(king).expect("he is one").file = "bone-kind".into();
        play.step(60);
        assert!(
            play.log().iter().any(|line| line.contains("bone-kind") && line.contains("bone-king")),
            "{:?}",
            play.log()
        );
        Ok(())
    }

    #[test]
    fn a_fight_goes_the_same_way_again() -> Result<()> {
        let fight = || -> Result<_> {
            let mut play = Play::<Demo>::new(4)?;
            Ok(play.send(Command::Watch(Level::Normal)).step(1500).hash())
        };
        assert_eq!(fight()?, fight()?);
        Ok(())
    }

    #[test]
    #[ignore = "takes a while: cargo test --release -p kits king_against -- --ignored --nocapture"]
    fn the_king_against_three_skills() -> Result<()> {
        let count = std::env::var("SEEDS").ok().and_then(|count| count.parse().ok()).unwrap_or(40_u64);
        for skill in [Level::Easy, Level::Normal, Level::Hard] {
            let fight = |seed: u64| -> Result<(bool, u64, f32)> {
                let mut play = Play::<Demo>::new(seed)?;
                play.send(Command::Watch(skill)).step(1);
                play.until(60 * 60 * 6, |game| game.is_lost() || game.is_won())?;
                let game = play.game();
                Ok((game.is_won(), play.tick().0, game.world.get::<Health>(king(game)).map_or(0., Health::share)))
            };
            let fights: Vec<Result<_>> = std::thread::scope(|scope| {
                let part = |part: u64| {
                    scope.spawn(move || (0..count).filter(|seed| seed % 4 == part).map(fight).collect::<Vec<_>>())
                };
                let parts: Vec<_> = (0..4).map(part).collect();
                parts.into_iter().flat_map(|part| part.join().expect("no game panics")).collect()
            });
            let stuck = fights.iter().filter(|fight| fight.is_err()).count();
            let fights: Vec<_> = fights.into_iter().flatten().collect();
            let won: Vec<_> = fights.iter().filter(|fight| fight.0).collect();
            let seconds = won.iter().map(|fight| fight.1 as f64 / 60.).sum::<f64>() / won.len().max(1) as f64;
            let left = fights.iter().filter(|fight| !fight.0).map(|fight| fight.2).sum::<f32>();
            let left = left / (fights.len() - won.len()).max(1) as f32;
            println!(
                "{skill:?}: wins {} of {}, in {seconds:.0} s; when it loses the king has {:.0} % left; stuck {stuck}",
                won.len(),
                fights.len(),
                left * 100.
            );
            assert_eq!(stuck, 0);
        }
        Ok(())
    }
}
