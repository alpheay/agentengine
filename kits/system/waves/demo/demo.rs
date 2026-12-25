//! A crypt where the dead come in waves. One plays it by hand, or watches somebody of three skills.
use crate::kit::enemy::{self, Enemy, Level};
use crate::kit::fight::{self, Deed, Fighter, Wish};
use crate::kit::health::{self, Guard, Health, Hit};
use crate::kit::waves::{self, Event, Waves};
use crate::kit::{doors, hit, numbers, shoot};
use agentengine_game::physics::Character;
use agentengine_game::prelude::*;
use agentengine_game::{Toward, Turns, View};

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
    pub events: Vec<Event>,
    /// What the hero took and gave.
    pub hits: Vec<Hit>,
    pub paused: bool,
    pub bot: Option<Bot>,
    /// Ticks since the hero fell.
    pub over: u32,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Metres per second.
    Walk(Vec3),
    Fight(Wish),
    /// The next wave at once.
    Next,
    /// Somebody else plays: `easy`, `normal` or `hard` is how well.
    Watch(Level),
    /// From the beginning.
    Again,
    /// Everything stands still, or goes on.
    Pause,
}

impl Game for Demo {
    const NAME: &str = "waves";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "Four arches".into();
        settings.bindings.axis("side", ["a/d", "pad left x"]).axis("ahead", ["s/w", "pad left y"]);
        settings.bindings.action("again", ["r", "pad select"]).label("again", "Again");
        settings.bindings.action("pause", ["escape", "pad start"]).label("pause", "Pause");
        settings.bindings.action("next", ["n", "pad north"]).label("next", "The next wave now");
        Wish::keys(&mut settings.bindings);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.load("system/waves")?;
        let seed = start.random.bits();
        world.each::<&mut enemy::Battle>(|_, own| own.seed = seed);
        world.each::<&mut Waves>(|_, own| own.seed = seed);
        Ok(Self {
            world,
            physics: Physics::default(),
            navigation: Navigation::default(),
            events: Vec::new(),
            hits: Vec::new(),
            paused: false,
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
        if input.pressed("next") {
            send.push(Command::Next);
        }
        if self.bot.is_some() {
            return;
        }
        send.push(Command::Walk(View::of(&self.world).along(input.vector("side", "ahead")) * 4.));
        send.extend(Wish::read(&self.world, input).map(Command::Fight));
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Walk(way) => self.walk(*way),
                Command::Fight(wish) => wish.give(&mut self.world),
                Command::Next => drop(waves::next(&mut self.world)),
                Command::Watch(skill) => self.bot = Some(Bot::new(*skill)),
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
            bot.play(self, step.tick);
            self.bot = Some(bot);
        }
        doors::step(&mut self.world, step, &self.physics);
        let news = waves::step(&mut self.world, step);
        let told = enemy::step(&mut self.world, step, &self.physics);
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        step.physics(&mut self.world, &mut self.physics);
        let mut hits = fight::step(&mut self.world, step, &self.physics);
        hits.extend(shoot::step(&mut self.world, step, &self.physics));
        hits.extend(health::step(&mut self.world));
        enemy::show(&mut self.world, step, &told);
        hits.extend(told.hits);
        hit::show(&mut self.world, step, &hits);
        numbers::show(&mut self.world, step.tick, &hits);
        self.hits.extend(hits);
        for event in news {
            match &event {
                Event::Begins { .. } => step.stinger("found"),
                // Some breath after each wave.
                Event::Over { .. } => {
                    let hero = self.world.find("hero").and_then(|hero| self.world.get_mut::<Health>(hero));
                    hero.map(|own| own.heal(70.));
                    step.stinger("won");
                }
                _ => {}
            }
            self.events.push(event);
        }
        step.heat(enemy::heat(&self.world));
        if self.is_lost() {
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
        if self.over > 30 {
            let wave = self.world.first::<Waves>().map_or(0, |(_, own)| own.now.wave);
            return frame.title("You fell", &format!("In wave {wave}. R to try again"));
        }
        waves::draw(&self.world, frame);
        if let Some((_, own)) = self.world.first::<Waves>().filter(|(_, own)| own.is_on()) {
            let at = Vec2::new(frame.size.x - 24., 20.);
            frame.text_right(&format!("{} left", own.left()), at, 24., Color::hex(0xf6ecd8d0));
        }
    }
}

impl Demo {
    pub fn is_lost(&self) -> bool {
        self.world.find("hero").and_then(|hero| self.world.get::<Health>(hero)).is_none_or(Health::is_down)
    }
    fn walk(&mut self, way: Vec3) {
        let hero = self.world.find("hero");
        if let Some(own) = hero.and_then(|hero| self.world.get_mut::<Character>(hero)) {
            own.walk = way;
        }
    }
}

/// Somebody who plays, as a person would: sees a little late, strikes when it seems safe, and does not always get it
/// right. It knows only what is seen.
#[derive(Clone, Reflect)]
pub struct Bot {
    pub skill: Level,
    random: Random,
    foe: Option<Entity>,
    /// Ticks until it does something about a threat, and which it has thought about.
    reacts: u32,
    thought: Vec<Entity>,
    blocks: u32,
    waits: u32,
    /// Strikes that still follow, and ticks for which it goes back.
    more: u32,
    back: u32,
    side: f64,
}

impl Bot {
    fn new(skill: Level) -> Self {
        let random = Random::new(7 + skill as u64);
        Self {
            skill,
            random,
            foe: None,
            reacts: 0,
            thought: Vec::new(),
            blocks: 0,
            waits: 0,
            more: 0,
            back: 0,
            side: 1.,
        }
    }

    fn play(&mut self, game: &mut Demo, tick: Tick) {
        let Some(hero) = game.world.find("hero") else { return };
        if game.world.get::<Health>(hero).is_none_or(Health::is_down) {
            return game.walk(Vec3::ZERO);
        }
        if tick.0 <= 1 {
            self.random = Random::new(self.random.bits() ^ game.world.first::<Waves>().map_or(0, |(_, own)| own.seed));
        }
        let level = |way: Vec3| Vec3::new(way.x, 0., way.z);
        let world = &game.world;
        let here = world.global(hero).origin;
        let [late, sees, strikes, waits] = match self.skill {
            Level::Easy => [24., 0.35, 2., 34.],
            Level::Normal => [15., 0.65, 3., 20.],
            Level::Hard => [8., 0.92, 3., 9.],
        };
        for ticks in [&mut self.blocks, &mut self.waits, &mut self.back] {
            *ticks = ticks.saturating_sub(1);
        }
        let foes: Vec<(Entity, Vec3)> = (world.all::<Enemy>())
            .filter(|(who, _)| world.get::<Health>(*who).is_some_and(|own| !own.is_down()))
            .map(|(who, _)| (who, level(world.global(who).origin - here)))
            .collect();
        // Who raises a weapon, or carries a bomb that hisses.
        let raises = |who: Entity| {
            world.get::<Fighter>(who).is_some_and(|own| own.is_striking() && !own.act.open && own.act.foe == Some(hero))
        };
        let threats: Vec<(Entity, Vec3, bool)> = foes
            .iter()
            .filter(|(who, to)| to.length() < 3.2 && raises(*who))
            .map(|(who, to)| (*who, *to, world.get::<Fighter>(*who).is_some_and(|own| own.act.deed == Deed::Heavy)))
            .collect();
        // Whoever aims from far away does not turn any more in the last moment. That is the time to be somewhere else.
        let aims = |who: Entity| world.get::<Enemy>(who).is_some_and(|own| own.now.fixed);
        let shots = foes.iter().filter(|(who, to)| (3.2..14.).contains(&to.length()) && aims(*who));
        let threats: Vec<_> = threats.into_iter().chain(shots.map(|(who, to)| (*who, *to, true))).collect();
        let bomb = foes
            .iter()
            .find(|(who, to)| to.length() < 4.2 && world.get::<Enemy>(*who).is_some_and(|own| own.now.fuse > 12));
        let bomb = bomb.map(|(_, to)| *to);
        self.thought.retain(|who| threats.iter().any(|(other, ..)| other == who));
        let mut wish = Wish::Nothing;
        // A shield that is nearly broken helps nobody.
        let worn = world.get::<Guard>(hero).is_some_and(|own| own.share() < 0.55) && self.skill != Level::Easy;
        for (who, to, heavy) in &threats {
            let heavy = &(*heavy || worn);
            if !self.thought.contains(who) {
                self.thought.push(*who);
                if self.random.chance(sees) && self.reacts == 0 {
                    self.reacts = 1 + (late * self.random.range(0.8, 1.3)) as u32;
                }
            }
            // Out of the way of a heavy one goes who waits until the weapon is at the top.
            let raised = world.get::<Enemy>(*who).is_none_or(|own| own.now.locked || own.now.fixed);
            if self.reacts > 0 && (raised || !*heavy) {
                self.reacts -= 1;
                if self.reacts == 0 {
                    if *heavy {
                        let side = to.normalized().cross(Vec3::UP) * self.side - to.normalized() * 0.6;
                        wish = Wish::Dodge(side);
                        self.side = -self.side;
                    } else {
                        self.blocks = 12;
                    }
                }
            }
        }
        // The shield stays up until the blow has come.
        if self.blocks > 0 && !threats.is_empty() {
            self.blocks = 12;
        }
        // Whoever shoots is worth a longer way.
        let shoots = |who: Entity| world.children(who).iter().any(|part| world.has::<shoot::Gun>(*part));
        let value =
            |(who, to): &(Entity, Vec3)| to.length() - if self.skill != Level::Easy && shoots(*who) { 5. } else { 0. };
        let nearest = foes.iter().min_by(|one, other| value(one).total_cmp(&value(other)));
        if self.foe.is_none_or(|foe| !foes.iter().any(|(who, to)| *who == foe && to.length() < 3.)) {
            self.foe = nearest.map(|(who, _)| *who);
        }
        let foe = self.foe.and_then(|foe| foes.iter().find(|(who, _)| *who == foe)).copied();
        let busy = world.get::<Fighter>(hero).is_some_and(|own| own.is_striking() && !own.act.open);
        let mut walk = Vec3::ZERO;
        let mut look = Toward::Walk;
        if let (Some(to), true) = (bomb, self.skill != Level::Easy) {
            walk = -to.normalized() * 4.;
        } else if let Some((who, to)) = foe {
            let far = to.length();
            look = if far < 5. { Toward::Entity(who) } else { Toward::Walk };
            if self.blocks > 0 {
                (wish, look) = (Wish::Block, Toward::Entity(who));
            } else if wish != Wish::Nothing {
            } else if self.back > 0 {
                walk = -to.normalized() * 2.5 + to.normalized().cross(Vec3::UP) * self.side;
            } else if far > 1.9 {
                walk = to.normalized() * 4.;
            } else if !busy && self.waits == 0 {
                if self.more == 0 {
                    self.more = self.random.range(1., strikes + 1.) as u32;
                }
                self.more -= 1;
                wish = Wish::Strike;
                self.waits = if self.more > 0 { 20 } else { (waits * self.random.range(0.7, 1.6)) as u32 + 24 };
                if self.more == 0 && self.skill != Level::Easy {
                    self.back = 16;
                }
            }
        }
        // Around the pillars and through the arches.
        if walk != Vec3::ZERO {
            let from = here + Vec3::UP;
            let filter = agentengine_game::physics::Filter::all().still().without(hero);
            for angle in [0_f64, 35., -35., 70., -70., 110., -110.] {
                let way = Quat::from_axis_angle(Vec3::UP, (angle * self.side).to_radians()) * walk;
                if game.physics.ray(from, way, 1.3, &filter).is_none() {
                    walk = way;
                    break;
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

/// What came of a game that somebody of this skill played for a few waves.
#[cfg(test)]
#[derive(Debug)]
struct Played {
    won: bool,
    ticks: u64,
    left: f32,
    wave: u32,
}

#[cfg(test)]
fn play_waves(seed: u64, skill: Level, waves: u32) -> Result<Played> {
    let mut play = Play::<Demo>::new(seed)?;
    play.send(Command::Watch(skill)).step(1);
    let done =
        |game: &Demo| game.events.iter().any(|event| matches!(event, Event::Over { wave, .. } if *wave == waves));
    if let Err(fault) = play.until(60 * 60 * 2 * u64::from(waves), |game| game.is_lost() || done(game)) {
        let world = &play.game().world;
        for (who, own) in world.all::<Enemy>() {
            let state = world.get::<Walker>(who).map(|own| own.state.clone());
            println!("{seed}: {:?} {:?} {state:?} {:?}", world.global(who).origin, own.mind, own.now);
        }
        println!("{:?} hero {:?}", world.first::<Waves>(), world.global(world.find("hero").unwrap()).origin);
        return Err(fault);
    }
    let game = play.game();
    let hero = game.world.find("hero").and_then(|hero| game.world.get::<Health>(hero));
    Ok(Played {
        won: done(game),
        ticks: play.tick().0,
        left: hero.map_or(0., Health::left),
        wave: game.world.first::<Waves>().map_or(0, |(_, own)| own.now.wave),
    })
}

/// Every foe that comes falls after two seconds. What happens, for so many waves?
#[cfg(test)]
fn mow(play: &mut Play<Demo>, waves: u32) -> (usize, Vec<Event>) {
    let mut most = 0;
    let is_over =
        |game: &Demo| game.events.iter().any(|event| matches!(event, Event::Over { wave, .. } if *wave == waves));
    for turn in 0..60 * 30 {
        play.step(20);
        let game = play.game_mut();
        if is_over(game) {
            break;
        }
        let hero = game.world.find("hero").and_then(|hero| game.world.get_mut::<Health>(hero));
        hero.expect("the hero is there").most = 1e6;
        let here = game.world.first::<Waves>().map(|(_, own)| own.now.here.clone()).unwrap_or_default();
        most = most.max(here.len());
        if turn % 3 == 0
            && let Some(own) = here.first().and_then(|foe| game.world.get_mut::<Health>(*foe))
        {
            own.lost = own.most;
        }
    }
    (most, play.game().events.clone())
}

#[test]
fn waves_come_as_the_file_says() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    let (most, events) = mow(&mut play, 9);
    let begins: Vec<(u32, &str)> = events
        .iter()
        .filter_map(
            |event| if let Event::Begins { wave, name, .. } = event { Some((*wave, name.as_str())) } else { None },
        )
        .collect();
    assert_eq!(begins.len(), 9, "{begins:?}");
    assert_eq!((begins[0], begins[4]), ((1, "Something stirs"), (5, "The champion")));
    let count = |is: fn(&Event) -> bool| events.iter().filter(|event| is(event)).count();
    let came = count(|event| matches!(event, Event::Came(_)));
    assert!(came > 3 + 4 + 5 + 5 + 3 + 4 + 7 + 3 + 4, "{came} with those of the endless wave");
    assert_eq!(count(|event| matches!(event, Event::Fell(_))), came);
    assert_eq!(count(|event| matches!(event, Event::Over { .. })), 9);
    assert!(most <= 6, "{most} at once");
    // Whoever fell is gone after a while.
    play.step(400);
    let game = play.game();
    let left = game.world.all::<Enemy>().filter(|(who, _)| game.world.get::<Health>(*who).is_some_and(Health::is_down));
    assert_eq!(left.count(), 0);
    assert!(game.world.all::<Animator>().all(|(_, own)| !own.state.is_empty()), "somebody slides after it has come");
    Ok(())
}

#[test]
fn the_first_wave_can_wait_for_a_call_and_all_can_stop() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.game_mut().world.each::<&mut Waves>(|_, own| own.begins = None);
    play.step(600);
    assert_eq!(play.game().events, []);
    assert_eq!(waves::rests(&play.game().world), Some(0.), "it can be called");
    play.send(Command::Next).step(60);
    assert!(play.game().events.len() >= 2, "it begins at once: {:?}", play.game().events);
    assert_eq!(waves::rests(&play.game().world), None, "there is one already");
    waves::stop(&mut play.game_mut().world);
    let before = play.game().events.len();
    play.step(1200);
    assert_eq!(play.game().events.len(), before, "nobody comes any more");
    Ok(())
}

#[test]
fn the_last_one_that_nobody_finds_comes_again() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    let world = &mut play.game_mut().world;
    world.each::<&mut waves::Waves>(|_, own| own.begins = Some(0.));
    let hero = world.find("hero").expect("the hero is there");
    world.get_mut::<Health>(hero).expect("he can be hurt").most = 1e6;
    let last = |game: &Demo| game.world.first::<Waves>().map(|(_, own)| own.now.clone()).filter(|now| now.wave == 1);
    play.until(1200, |game| last(game).is_some_and(|now| now.coming.is_empty()))?;
    let here = last(play.game()).expect("the first wave is on").here;
    let world = &mut play.game_mut().world;
    let names: Vec<String> = here.iter().map(|who| world.label(*who)).collect();
    assert_eq!(names, ["skeleton", "skeleton-2", "skeleton-3"], "a script can name them");
    for who in &here[1..] {
        world.despawn(*who);
    }
    // It has lost its mind, and stands on a ledge that no way leads to.
    let (who, ledge) = (here[0], Vec3::new(0., 9., 0.));
    world.remove::<Enemy>(who);
    world.remove::<Walker>(who);
    let character = world.remove::<Character>(who);
    world.get_mut::<Transform>(who).expect("it is somewhere").position = ledge;
    play.step(60 * 19);
    assert!(play.game().world.global(who).origin.distance_to(ledge) < 0.1, "not before the time");
    play.step(120);
    let now = play.game().world.global(who).origin;
    let gates = (1..5).filter_map(|at| play.game().world.find(&format!("gate-{at}")));
    let near = gates.map(|gate| play.game().world.global(gate).origin.distance_to(now)).fold(f64::MAX, f64::min);
    assert!(near < 0.5 && character.is_some(), "it stands at {now:?}, {near} m from a gate");
    play.check()
}

#[test]
fn the_log_names_a_place_or_a_file_that_is_missing() -> Result<()> {
    for (name, says) in [("gate", "nothing in the world is called `gate`"), ("waves", "crypd")] {
        let mut play = Play::<Demo>::new(1)?;
        let world = &mut play.game_mut().world;
        if name == "gate" {
            for at in 1..5 {
                world.despawn(world.find(&format!("gate-{at}")).expect("there are four"));
            }
        } else {
            world.each::<&mut Waves>(|_, own| own.file = "crypd".into());
        }
        play.step(400);
        assert!(play.log().iter().any(|line| line.contains(says)), "{:?}", play.log());
    }
    Ok(())
}

#[test]
fn endless_waves_grow_as_their_numbers_say() {
    let foe = |prefab: &str, costs, from, most| waves::Choice {
        prefab: prefab.into(),
        costs,
        from,
        most,
        ..waves::Choice::default()
    };
    let endless = waves::Endless {
        begin: 5.,
        grow: 3.,
        factor: 1.,
        more: 0.5,
        limit: 6,
        tougher: 1.1,
        foes: vec![foe("small", 1., 1, 99), foe("large", 4., 3, 2)],
        special: vec![waves::Special {
            every: 4,
            name: "A king".into(),
            foes: vec![waves::Group { prefab: "king".into(), ..Default::default() }],
        }],
    };
    let mut random = Random::new(3);
    let mut large = 0;
    for number in 1..=12 {
        assert_eq!(endless.points(number), 5. + 3. * (number - 1) as f32);
        let (wave, tougher) = endless.wave(number, 3, &mut random);
        let count = |prefab: &str| {
            wave.foes.iter().filter(|group| group.prefab == prefab).map(|group| group.count).sum::<u32>()
        };
        assert_eq!(count("small") as f32 + 4. * count("large") as f32, endless.points(number), "it spends all it has");
        assert!(count("large") <= if number < 3 { 0 } else { 2 });
        large += count("large");
        assert_eq!((wave.special, count("king")), (number % 4 == 0, u32::from(number % 4 == 0)));
        assert_eq!(wave.most, Some((3. + 0.5 * (number - 1) as f32).min(6.) as u32));
        assert!((tougher - 1.1_f32.powi(number as i32 - 1)).abs() < 1e-3);
    }
    assert!(large > 5);
}

/// One fight for each skill. The numbers of a hundred are in `a_hundred_fights_of_three_skills`.
#[test]
fn somebody_can_play_it() -> Result<()> {
    let played: Vec<Played> = [Level::Easy, Level::Normal, Level::Hard]
        .into_iter()
        .map(|skill| play_waves(2, skill, 1))
        .collect::<Result<_>>()?;
    assert!(played.iter().any(|played| played.won), "{played:?}");
    assert!(played.iter().all(|played| (60 * 5..60 * 90).contains(&played.ticks)), "{played:?}");
    Ok(())
}

#[test]
#[ignore = "takes minutes: cargo test --release -p kits hundred -- --ignored --nocapture"]
fn a_hundred_fights_of_three_skills() -> Result<()> {
    let count = std::env::var("SEEDS").ok().and_then(|count| count.parse().ok()).unwrap_or(100_u64);
    let waves = std::env::var("WAVES").ok().and_then(|count| count.parse().ok()).unwrap_or(3_u32);
    for skill in [Level::Easy, Level::Normal, Level::Hard] {
        let results: Vec<Result<Played>> = std::thread::scope(|scope| {
            let part = |part: u64| {
                scope.spawn(move || {
                    (0..count)
                        .filter(|seed| seed % 4 == part)
                        .map(|seed| play_waves(seed + 1, skill, waves))
                        .collect::<Vec<_>>()
                })
            };
            let parts: Vec<_> = (0..4).map(part).collect();
            parts.into_iter().flat_map(|part| part.join().expect("no game panics")).collect()
        });
        let stuck = results.iter().filter(|result| result.is_err()).count();
        for wrong in results.iter().filter_map(|result| result.as_ref().err()).take(3) {
            println!("{wrong}");
        }
        let good: Vec<&Played> = results.iter().filter_map(|result| result.as_ref().ok()).collect();
        let won: Vec<&&Played> = good.iter().filter(|result| result.won).collect();
        let mut times: Vec<f64> = won.iter().map(|result| result.ticks as f64 / 60.).collect();
        times.sort_by(f64::total_cmp);
        let mut ends = std::collections::BTreeMap::new();
        good.iter().filter(|result| !result.won).for_each(|result| *ends.entry(result.wave).or_insert(0) += 1);
        println!("  fell in wave {ends:?}");
        let left = won.iter().map(|result| result.left).sum::<f32>() / won.len().max(1) as f32;
        let time = |at: usize| times.get(at * times.len().saturating_sub(1) / 10).copied().unwrap_or(0.);
        println!(
            "{skill:?}: won {} of {count}, stuck {stuck}, seconds {:.0} .. {:.0} .. {:.0}, health left {left:.0}",
            won.len(),
            time(0),
            time(5),
            time(10)
        );
    }
    Ok(())
}
