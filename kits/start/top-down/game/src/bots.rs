//! What a player would do: for `agentengine playtest`, for the tests, and for whoever only wants to look on:
//! `set run/pilot 15` plays well, and 60 like somebody who is new to it.
use super::camp::TUNE;
use super::nights::Phase;
use super::state::{Command, State};
use super::wild::Deadwood;
use crate::kit::enemy::Enemy;
use crate::kit::fight::Fighter;
use crate::kit::health::Health;
use crate::kit::menus::End;
use crate::kit::top_down::Wish;
use agentengine_game::Bot;
use agentengine_game::prelude::*;

/// What somebody wants to do now: where to go, where to aim, and the keys.
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Plan {
    pub way: Vec3,
    pub aim: Option<Vec3>,
    pub keys: Vec<String>,
}
impl Plan {
    fn press(&mut self, key: &str) {
        self.keys.push(key.into());
    }
}

impl State {
    /// How the game stands.
    pub fn watch(&self, bot: &mut Bot) {
        let has_won = self.menus.outcome.as_ref().is_some_and(|own| own.end == End::Won);
        bot.won(self.menus.is_over() && has_won);
        bot.lost(self.menus.is_over() && !has_won);
        bot.progress(f64::from(self.run.night) + if self.run.phase == Phase::Night { 0.5 } else { 0. });
        bot.score(self.run.felled);
        bot.value("fire", self.fuel() * 100.);
        let Some(who) = self.player().filter(|_| !self.menus.is_paused()) else { return };
        bot.player(who, &self.world);
        bot.value("health", self.world.get::<Health>(who).map_or(0., Health::share) * 100.);
        bot.plan(|bot| {
            let chance = bot.random().unit();
            let plan = self.plan(chance);
            plan.keys.iter().for_each(|key| bot.press(key));
            plan.aim.into_iter().for_each(|aim| bot.aim(aim));
            // The camera looks to the north, so the keys are the axes of the world.
            bot.push("right", plan.way.x());
            bot.push("ahead", -plan.way.z());
        });
    }

    /// What the pilot sends in this tick.
    pub fn pilot(&mut self, tick: Tick) -> Vec<Command> {
        let thinks = tick.0.is_multiple_of(self.run.pilot.into());
        if thinks {
            let chance = self.run.random.unit();
            self.run.plan = self.plan(chance);
            // Whoever is slow does not aim well either.
            let off = self.run.random.direction2() * f64::from(self.run.pilot) / 40.;
            self.run.plan.aim = self.run.plan.aim.map(|aim| aim + Vec3::new(off.x, 0., off.y));
        }
        let plan = &self.run.plan;
        let has = |key: &str| plan.keys.iter().any(|own| own == key);
        let mut all = vec![Command::Move(Wish { way: plan.way, at: plan.aim, dodge: has("dodge"), ..Wish::default() })];
        all.extend(has("shoot").then_some(Command::Shoot));
        let once = [
            ("ember", Command::Ember),
            ("storm", Command::Storm),
            ("use", Command::Use),
            ("drink", Command::Drink),
            ("1", Command::Pick(0)),
            ("2", Command::Pick(1)),
            ("3", Command::Pick(2)),
        ];
        all.extend(once.into_iter().filter(|(key, _)| thinks && has(key)).map(|(_, command)| command));
        all
    }

    /// `chance` is from 0 to 1, for the cards.
    pub fn plan(&self, chance: f64) -> Plan {
        let (run, mut plan) = (&self.run, Plan::default());
        let Some(who) = self.player() else { return plan };
        if !run.cards.is_empty() {
            // Of the levels the one in the middle, of the gifts any one.
            let card = if run.level.is_empty() { 1 } else { (chance * run.cards.len() as f64) as usize };
            plan.press(["1", "2", "3"][card.min(run.cards.len() - 1)]);
            return plan;
        }
        let (at, fuel) = (self.at(Some(who)), self.fuel());
        if run.herbs > 0 && self.world.get::<Health>(who).is_some_and(|own| own.share() < 0.5) {
            plan.press("drink");
        }
        let far = |one: &Entity| (self.at(Some(*one)) - at).length();
        let next = |all: Vec<Entity>| all.into_iter().min_by(|one, other| far(one).total_cmp(&far(other)));
        let living =
            |foe: &Entity| self.world.get::<Health>(*foe).is_some_and(|own| !own.is_down() && own.team != "us");
        let foe = next(self.world.all::<Enemy>().map(|(foe, _)| foe).filter(living).collect());
        let hungry = run.wood > 0 && fuel < 0.45;
        if let Some(foe) = foe.filter(|foe| far(foe) < 17.) {
            let place = self.at(Some(foe));
            plan.aim = Some(place + Vec3::UP);
            plan.press("shoot");
            let ready = [("ember", run.ember == 0 && far(&foe) < 11.), ("storm", run.storm >= 1.)];
            ready.into_iter().filter(|(_, is_time)| *is_time).for_each(|(key, _)| plan.press(key));
            let strikes = self.world.get::<Fighter>(foe).is_some_and(|own| own.is_striking());
            if far(&foe) < 3. && strikes {
                plan.press("dodge");
            }
            // Around the fire, and away from who is near.
            let away = (at - place).normalized() * if far(&foe) < 7. { 1. } else { 0. };
            let round = Vec3::new(-at.z, 0., at.x).normalized() * 0.6;
            let back = if at.length() > 9. { -at.normalized() * 1.2 } else { Vec3::ZERO };
            plan.way = away + round + back;
        }
        let fire = self.world.find("fire");
        let find = self.find();
        let tree = || next(self.world.all::<Deadwood>().map(|(tree, _)| tree).collect());
        let is_late = f64::from(run.ticks) * Tick::DT > f64::from(TUNE.get().day.lasts) - 12.;
        let wants = match run.phase {
            _ if hungry => fire,
            _ if run.wood == 0 && fuel < 0.5 => tree(),
            // Out to the archers, who do not come nearer, but not into the woods.
            Phase::Night if foe.is_some_and(|foe| self.at(Some(foe)).length() < 24.) && fuel > 0.6 => foe,
            Phase::Day if is_late => fire,
            Phase::Day if find.is_some() && run.wood > 4 => find,
            Phase::Day if run.wood < 8 => tree(),
            _ => fire,
        };
        if let Some(wants) = wants.filter(|_| plan.way == Vec3::ZERO || hungry) {
            if far(&wants) < 2. {
                plan.press("use");
            } else {
                let path = self.navigation.mesh.path(at, self.at(Some(wants)));
                let next =
                    path.ok().and_then(|path| path.points().into_iter().find(|point| (*point - at).length() > 1.));
                plan.way = next.unwrap_or(self.at(Some(wants))) - at;
            }
        }
        plan.way = Vec3::new(plan.way.x, 0., plan.way.z).normalized();
        plan
    }
}

#[cfg(test)]
mod tests {
    use super::super::nights::{Run, TABLE};
    use super::super::ranger::GIFTS;
    use super::*;
    use crate::kit::{enemy::Mind, menus, saves};
    use agentengine_game::Play;

    /// A game before the evening of a night, as if the ranger had come through all before with the usual gifts.
    fn before(night: u32, level: u32, seed: u64) -> Result<Play<State>> {
        let mut play = Play::<State>::scene(seed, "valley")?;
        play.step(20).send(Command::Pick(level)).step(1);
        let run = &mut play.game_mut().run;
        (run.night, run.phase, run.ticks, run.wood) = (night, Phase::Day, 60 * 69, 8);
        (run.power.harm, run.power.haste) = (0.2 * (night - 1) as f32, 0.1 * (night - 1) as f32);
        Ok(play)
    }
    /// So that all games of a test run at once.
    fn each<T: Send + 'static>(
        all: impl IntoIterator<Item = T>,
        act: impl Fn(T) -> Result<()> + Send + Copy + 'static,
    ) {
        let all: Vec<_> = all.into_iter().map(|one| std::thread::spawn(move || act(one))).collect();
        all.into_iter().for_each(|one| one.join().expect("no panic").expect("no fault"));
    }

    #[test]
    fn each_night_can_be_survived() {
        each(1..=TABLE.get().nights.len() as u32, |night| {
            // Not every try has to be lucky.
            for seed in 4..9 {
                let mut play = before(night, 0, seed)?;
                play.game_mut().run.pilot = 15;
                play.until(60 * 240, |game| game.run.phase == Phase::Dawn || game.menus.is_over())?;
                let game = play.game();
                if game.run.phase == Phase::Dawn {
                    play.step(60 * 8);
                    let is_last = night as usize == TABLE.get().nights.len();
                    assert_eq!(play.game().menus.is_over(), is_last, "the last one is the end");
                    // The later ones have every kind of foe, and playing twice takes time.
                    return if night > 4 { play.check() } else { Ok(()) };
                }
                eprintln!("night {night}, seed {seed}: {} foes were left", game.foes_left());
            }
            panic!("nobody survives night {night}")
        });
    }

    #[test]
    fn whoever_waits_at_the_fire_has_a_short_day() -> Result<()> {
        let mut play = before(2, 1, 1)?;
        (play.game_mut().run.ticks, play.game_mut().run.wood) = (0, 0);
        let (who, fire) = (play.game().player().expect("he is there"), play.game().at(play.game().world.find("fire")));
        play.game_mut().world.get_mut::<Transform>(who).expect("he stands").position = fire + Vec3::new(1.6, 0.1, 0.6);
        play.step(100).send(Command::Use).step(60 * 12);
        assert_eq!(play.game().run.phase, Phase::Dusk);
        Ok(())
    }

    #[test]
    fn whoever_does_nothing_loses_and_tries_again() -> Result<()> {
        let mut play = before(2, 1, 1)?;
        play.until(60 * 120, |game| game.menus.is_over())?;
        assert!(play.game().fuel() < 0.5, "the thieves were at the fire");
        play.step(120).send(Command::Menu(menus::Command::Retry)).step(60);
        assert!(!play.game().menus.is_over() && play.game().run.cards.len() == 3, "it begins again");
        play.check()
    }

    #[test]
    fn whoever_is_hit_leaves_the_fire_alone() -> Result<()> {
        use super::super::camp::Raids;
        let mut play = before(2, 1, 1)?;
        let has_come = |game: &State| game.world.all::<Raids>().any(|(_, own)| own.swings > 40);
        play.until(60 * 60, has_come)?;
        let game = play.game_mut();
        for thief in game.world.having::<&Raids>() {
            game.world.get_mut::<Health>(thief).expect("he lives").lost = 5.;
        }
        play.step(2);
        assert!(play.game().world.all::<Raids>().all(|(_, own)| own.done));
        Ok(())
    }

    #[test]
    fn a_saved_night_goes_on_the_same() -> Result<()> {
        let mut play = before(1, 1, 5)?;
        play.game_mut().run.pilot = 15;
        play.step(60 * 25);
        let saves = |command| Command::Menu(menus::Command::Saves(command));
        let now = |game: &State| (game.run.felled, game.foes_left(), game.run.wood, game.run.herbs);
        let (told, ticks) = (now(play.game()), play.game().run.ticks);
        play.send(saves(saves::Command::Save("1".into()))).step(300);
        assert!(play.game().run.ticks > ticks + 200, "the night goes on");
        play.send(saves(saves::Command::Load("1".into())));
        play.until(200, |game| game.run.ticks < ticks + 100)?;
        assert_eq!(now(play.game()), told);
        Ok(())
    }

    #[test]
    fn the_long_night_brings_gifts() -> Result<()> {
        let mut play = Play::<State>::new(1)?;
        play.step(30).send(Command::Menu(menus::Command::Entry("endless".into()))).step(60);
        play.send(Command::Pick(0)).step(1);
        play.game_mut().run.pilot = 15;
        play.until(60 * 200, |game| !game.run.gifts.is_empty() || game.menus.is_over())?;
        assert!(play.game().run.endless && !play.game().menus.is_over(), "two waves are no end");
        play.check()
    }

    #[test]
    fn each_gift_adds_something_and_no_card_comes_too_often() -> Result<()> {
        let mut play = before(1, 1, 1)?;
        let most: u32 = GIFTS.get().gifts.iter().filter(|gift| gift.needs.is_empty()).map(|gift| gift.most).sum();
        for _ in 0..most {
            let was = play.game().run.power;
            play.game_mut().deal();
            assert!(!play.game().run.cards.is_empty());
            play.step(20).send(Command::Pick(0)).step(1);
            assert!(play.game().run.power != was, "{:?}", play.game().run.gifts.last());
        }
        play.game_mut().deal();
        assert!(play.game().run.cards.is_empty(), "the ranger has everything");
        play.step(20).check()
    }

    /// How whole games go: `cargo test --release diary -- --ignored --nocapture`. `LEVEL=0` is the easy one, `GAMES=20`
    /// plays more of them, `NIGHT=5` begins on the fifth day. `SHOTS=folder EVERY=10` takes pictures of the first one.
    #[test]
    #[ignore]
    fn diary() {
        fn number(name: &str, or: u32) -> u32 {
            std::env::var(name).ok().and_then(|own| own.parse().ok()).unwrap_or(or)
        }
        each(1..=u64::from(number("GAMES", 8)), |seed| {
            let mut play = before(number("NIGHT", 1), number("LEVEL", 1), seed)?;
            play.game_mut().run.ticks = 0;
            let (mut last, mut tries) = (String::new(), 1);
            for tick in 0..60 * 60 * 30 {
                if play.game().menus.is_over() && play.game().run.phase != Phase::Dawn && tries < 9 {
                    tries += 1;
                    play.step(90).send(Command::Menu(menus::Command::Retry)).step(60);
                    play.game_mut().run.pilot = 0;
                    if play.game().run.level.is_empty() {
                        play.send(Command::Pick(number("LEVEL", 1)));
                    }
                }
                let skill = number("SKILL", 15);
                if play.game().run.pilot != skill {
                    // Another try is not the same again, as with a person.
                    (play.game_mut().run.pilot, play.game_mut().run.random) = (skill, Random::new(seed * 100 + tries));
                }
                play.step(1);
                let (game, run) = (play.game(), &play.game().run);
                let left = game.player().and_then(|who| game.world.get::<Health>(who)).map_or(0., Health::left);
                let (now, is_over) = (format!("night {} {:?}", run.night, run.phase), game.menus.is_over());
                if now != last || is_over {
                    let (fire, fence, seconds) = (game.fuel() * 100., game.whole_fences(), tick / 60);
                    let Run { wood, herbs, felled, .. } = run;
                    print!("{seed} {seconds:>5} s  {now:<14} health {left:>4.0}  fire {fire:>3.0}  wood {wood}  ");
                    let end = if is_over { format!("END of try {tries} {:?}", run.gifts) } else { String::new() };
                    println!("herbs {herbs}  felled {felled}  fence {fence:.2} {end}");
                    last = now;
                }
                if run.phase == Phase::Night && run.ticks > 60 * 120 && tick % 1200 == 0 {
                    // Something is wrong when a night takes so long.
                    for (foe, own) in game.world.all::<Enemy>().filter(|(_, own)| own.mind != Mind::Down) {
                        println!("  {seed} waits for {:.1?} {:?}", game.at(Some(foe)), own.mind);
                    }
                }
                let is_end = is_over && (tries == 9 || run.phase == Phase::Dawn);
                if let Some(folder) = std::env::var_os("SHOTS")
                    .filter(|_| seed == 1 && (tick % (number("EVERY", 10) * 60) == 0 || is_over))
                {
                    play.shot(std::path::Path::new(&folder).join(format!("{tick:05}.png")))?;
                }
                if is_end {
                    println!("{seed} is over after {tries} tries and {} s", tick / 60);
                    break;
                }
            }
            Ok(())
        });
    }
}
