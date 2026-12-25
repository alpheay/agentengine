//! A cellar with guards, to sneak through or to fight through.
use crate::kit::enemy::{self, Enemy};
use crate::kit::fight::{self, Wish};
use crate::kit::health::{self, Hit};
use crate::kit::{doors, hit, numbers, shoot};
use agentengine_game::View;
use agentengine_game::physics::Character;
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
    pub hits: Vec<Hit>,
    pub paused: bool,
    pub events: Vec<enemy::Event>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Metres per second.
    Walk(Vec3),
    Fight(Wish),
    /// One more of them, who looks along +Z: `{"Bring": {"prefab": "foes/wolf", "at": [0, 0, -8]}}`.
    Bring {
        prefab: String,
        at: Vec3,
    },
    Again,
    /// Everything stands still, or goes on.
    Pause,
}

impl Game for Demo {
    const NAME: &str = "enemy";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "The guards of the cellar".into();
        settings.bindings.axis("side", ["a/d", "pad left x"]).axis("ahead", ["s/w", "pad left y"]);
        settings.bindings.action("again", ["r", "pad select"]).label("again", "Again");
        settings.bindings.action("pause", ["escape", "pad start"]).label("pause", "Pause");
        settings.bindings.action("creep", ["shift", "pad left trigger"]).label("creep", "Go slowly");
        Wish::keys(&mut settings.bindings);
    }
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self {
            world: start.load("system/enemy")?,
            physics: Physics::default(),
            navigation: Navigation::default(),
            hits: Vec::new(),
            paused: false,
            events: Vec::new(),
        })
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.pressed("again") {
            send.push(Command::Again);
        }
        if input.pressed("pause") {
            send.push(Command::Pause);
        }
        let speed = if input.held("creep") { 1.5 } else { 4. };
        send.push(Command::Walk(View::of(&self.world).along(input.vector("side", "ahead")) * speed));
        send.extend(Wish::read(&self.world, input).map(Command::Fight));
    }
    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Walk(way) => {
                    let hero = self.world.find("hero").filter(|hero| !self.world.has::<Enemy>(*hero));
                    if let Some(own) = hero.and_then(|hero| self.world.get_mut::<Character>(hero)) {
                        own.walk = *way;
                    }
                }
                Command::Fight(wish) => wish.give(&mut self.world),
                Command::Bring { prefab, at } => {
                    let turn = Quat::from_axis_angle(Vec3::UP, std::f64::consts::PI);
                    let name = prefab.rsplit('/').next().unwrap_or(prefab);
                    step.spawn(&mut self.world, prefab, name, Transform { rotation: turn, ..Transform::at(*at) });
                }
                Command::Pause => self.paused = !self.paused,
                Command::Again => {
                    if let Ok(new) = Self::new(&mut step.start(0, None)) {
                        *self = new;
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
        doors::step(&mut self.world, step, &self.physics);
        let told = enemy::step(&mut self.world, step, &self.physics);
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        step.physics(&mut self.world, &mut self.physics);
        let mut hits = fight::step(&mut self.world, step, &self.physics);
        hits.extend(shoot::step(&mut self.world, step, &self.physics));
        hits.extend(health::step(&mut self.world));
        enemy::show(&mut self.world, step, &told);
        self.events.extend(&told.events);
        hits.extend(told.hits);
        hit::show(&mut self.world, step, &hits);
        numbers::show(&mut self.world, step.tick, &hits);
        self.hits.extend(hits);
        step.heat(enemy::heat(&self.world));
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
            frame.title("Pause", "Escape to go on, R to begin again");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::enemy::{Battle, Mind, What};
    use crate::kit::fight::Fighter;
    use crate::kit::health::{Health, Outcome};
    use agentengine_game::physics::{Collider, Shape};

    /// The yard with only these in it.
    fn yard(foes: &[(&str, Vec3)]) -> Result<Play<Demo>> {
        let mut play = Play::<Demo>::scene(1, "system/enemy-yard")?;
        play.step(1);
        let world = &mut play.game_mut().world;
        for who in world.having::<&Enemy>() {
            world.despawn(who);
        }
        for (name, at) in foes {
            play.send(Command::Bring { prefab: format!("foes/{name}"), at: *at });
        }
        play.step(2);
        play.game_mut().events.clear();
        Ok(play)
    }
    fn at(x: f32, z: f32) -> Vec3 {
        Vec3::new(x, 0., z)
    }
    fn the(game: &Demo, name: &str) -> Entity {
        game.world.find(name).unwrap_or_else(|| panic!("nobody is called {name}"))
    }
    fn place(game: &Demo, name: &str) -> Vec3 {
        game.world.global(the(game, name)).origin
    }
    fn own<'a>(game: &'a mut Demo, name: &str) -> &'a mut Enemy {
        let who = the(game, name);
        game.world.get_mut(who).expect("it is an enemy")
    }
    fn mind(game: &Demo, name: &str) -> Mind {
        game.world.get::<Enemy>(the(game, name)).expect("it is an enemy").mind
    }
    fn put(game: &mut Demo, name: &str, at: Vec3) {
        let who = the(game, name);
        game.world.get_mut::<Transform>(who).expect("it has a place").position = at;
    }
    fn turn_away(game: &mut Demo, name: &str) {
        let who = the(game, name);
        game.world.get_mut::<Transform>(who).expect("it has a place").rotation = Quat::IDENTITY;
        own(game, name).now = enemy::Now::default();
    }
    fn wall(game: &mut Demo, at: Vec3, size: [f32; 3]) {
        let wall = game.world.spawn("wall");
        game.world.insert(wall, Transform::at(at));
        let [x, y, z] = size;
        game.world.insert(wall, Collider { shape: Shape::Box { size: Vec3::new(x, y, z) }, ..Collider::default() });
    }
    /// Blows that came through to the hero.
    fn blows(game: &Demo) -> usize {
        let hero = Some(the(game, "hero"));
        game.hits.iter().filter(|hit| hit.blow.to == hero && hit.taken > 0.).count()
    }
    fn says(game: &Demo, what: What) -> usize {
        game.events.iter().filter(|event| event.what == what).count()
    }

    #[test]
    fn it_sees_who_is_before_it_and_nobody_behind_it_or_a_wall() -> Result<()> {
        let mut play = yard(&[("skeleton", at(0., -9.))])?;
        let ticks = play.until(120, |game| says(game, What::Notices) == 1)?;
        assert!(ticks > 6, "it takes a moment");
        play.until(60, |game| mind(game, "skeleton") == Mind::Hunts)?;

        let mut play = yard(&[("skeleton", at(0., -9.))])?;
        turn_away(play.game_mut(), "skeleton");
        play.step(400);
        assert_eq!(play.game().events, [], "the hero stands still behind it");

        let mut play = yard(&[])?;
        wall(play.game_mut(), Vec3::new(0., 1.5, -5.), [30., 3., 0.4]);
        play.step(2).send(Command::Bring { prefab: "foes/skeleton".into(), at: at(0., -9.) }).step(400);
        assert_eq!(play.game().events, [], "a wall is between them");
        Ok(())
    }

    #[test]
    fn it_hears_who_runs_and_not_who_goes_slowly() -> Result<()> {
        for creeps in [false, true] {
            let mut play = yard(&[("skeleton", at(0., -4.5))])?;
            turn_away(play.game_mut(), "skeleton");
            if creeps {
                play.hold("creep");
            }
            for side in [1., -1., 1., -1.] {
                play.axis("side", side).step(40);
            }
            let heard = says(play.game(), What::Wonders) + says(play.game(), What::Notices) > 0;
            assert_ne!(heard, creeps);
        }
        // A stone that somebody throws.
        let mut play = yard(&[("skeleton", at(0., -9.))])?;
        turn_away(play.game_mut(), "skeleton");
        enemy::noise(&mut play.game_mut().world, at(6., -9.), 10.);
        play.until(30, |game| says(game, What::Wonders) == 1)?;
        play.until(400, |game| place(game, "skeleton").x > 3.)?;
        Ok(())
    }

    #[test]
    fn who_hunts_only_one_leaves_the_others_alone() -> Result<()> {
        for only in [false, true] {
            let mut play = yard(&[("skeleton", at(0., -9.))])?;
            let world = &mut play.game_mut().world;
            let own = world.find("skeleton").and_then(|who| world.get_mut::<Enemy>(who)).expect("it is there");
            (own.hunts, own.only) = ("somebody".into(), only);
            play.step(240);
            assert_eq!(mind(play.game(), "skeleton") == Mind::Calm, only, "nobody has this name, and the hero is near");
        }
        Ok(())
    }

    #[test]
    fn whoever_is_called_comes_too() -> Result<()> {
        let mut play = yard(&[("skeleton", at(0., -9.)), ("skeleton-warrior", at(5., -11.))])?;
        turn_away(play.game_mut(), "skeleton-warrior");
        play.until(240, |game| mind(game, "skeleton-warrior") == Mind::Hunts)?;
        assert_eq!(says(play.game(), What::Calls), 2, "and it tells the others too");
        Ok(())
    }

    /// Nobody strikes without a sign, whoever it is. The later strikes of a chain are expected, and come sooner.
    #[test]
    fn a_blow_can_be_seen_coming() -> Result<()> {
        for name in ["skeleton", "skeleton-warrior", "skeleton-champion", "barbarian", "rogue", "wolf", "crab", "robot"]
        {
            let mut play = yard(&[(name, at(0., -5.))])?;
            let (mut began, mut least, mut blows) = (0, [u64::MAX; 2], 0);
            for _ in 0..1500 {
                let (events, hits) = (play.game().events.len(), play.game().hits.len());
                play.step(1);
                let (tick, game) = (play.tick().0, play.game());
                if game.events[events..].iter().any(|event| event.what == What::Winds) {
                    began = tick;
                }
                if game.hits[hits..].iter().any(|hit| hit.taken > 0.) {
                    let later = game.world.get::<Fighter>(the(game, name)).is_some_and(|own| own.act.link > 0);
                    let least = &mut least[usize::from(later)];
                    (*least, blows) = ((*least).min(tick - began), blows + 1);
                }
            }
            assert!(blows >= 3, "{name} hits only {blows} times in 25 seconds");
            assert!(least[0] >= 28 && least[1] >= 18, "{name} strikes after {least:?} ticks");
        }
        Ok(())
    }

    #[test]
    fn only_a_few_attack_at_the_same_time() -> Result<()> {
        for most in [1, 2] {
            let ring = |at: u32| Quat::from_axis_angle(Vec3::UP, f64::from(at)) * Vec3::new(0., 0., -5.);
            let foes: Vec<_> = (0..6).map(|foe| ("skeleton", ring(foe))).collect();
            let mut play = yard(&foes)?;
            let game = play.game_mut();
            let battle = game.world.find("battle").expect("the yard has one");
            game.world.get_mut::<Battle>(battle).expect("it is there").attackers = Some(most);
            let (mut busy, mut near) = (0, f64::MAX);
            for tick in 0..1800 {
                play.step(1);
                let world = &play.game().world;
                let up = world
                    .all::<Fighter>()
                    .filter(|(who, own)| world.has::<Enemy>(*who) && own.is_striking() && !own.act.open);
                busy = busy.max(up.count());
                if tick > 600 && tick % 20 == 0 {
                    let all: Vec<Vec3> = world.all::<Enemy>().map(|(who, _)| world.global(who).origin).collect();
                    let pairs = all
                        .iter()
                        .enumerate()
                        .flat_map(|(at, one)| all[..at].iter().map(|other| one.distance_to(*other)));
                    near = pairs.fold(near, f64::min);
                }
            }
            assert_eq!(busy, most as usize, "of 6 with `attackers = {most}`");
            assert!(blows(play.game()) > 8, "they do attack");
            assert!(near > 0.4, "they stand in each other at {near} m");
        }
        Ok(())
    }

    /// The hero strikes as fast as he can, and never stops.
    #[test]
    fn quick_strikes_do_not_hold_anybody_for_ever() -> Result<()> {
        for name in ["skeleton", "skeleton-warrior", "barbarian", "rogue", "wolf", "crab"] {
            let mut play = yard(&[(name, at(0., -3.))])?;
            let who = the(play.game(), name);
            play.game_mut().world.get_mut::<Health>(who).expect("it has some").most = 1e6;
            for _ in 0..1200 {
                play.send(Command::Fight(Wish::Strike)).step(1);
            }
            let given =
                play.game().hits.iter().filter(|hit| hit.blow.to == Some(who) && hit.outcome == Outcome::Hurt).count();
            assert!(blows(play.game()) >= 3, "{name} strikes back {} times and takes {given}", blows(play.game()));
            assert!(given >= 5, "{name} can be hurt: {given}");
        }
        Ok(())
    }

    #[test]
    fn it_searches_gives_up_and_goes_home() -> Result<()> {
        let mut play = yard(&[("skeleton", at(0., -9.))])?;
        play.until(200, |game| mind(game, "skeleton") == Mind::Fights)?;
        put(play.game_mut(), "hero", at(0., 14.));
        wall(play.game_mut(), Vec3::new(0., 1.5, 8.), [62., 3., 0.4]);
        play.until(600, |game| mind(game, "skeleton") == Mind::Searches)?;
        play.until(1200, |game| says(game, What::GivesUp) == 1)?;
        play.until(900, |game| mind(game, "skeleton") == Mind::Calm)?;
        assert!(place(play.game(), "skeleton").distance_to(at(0., -9.)) < 1.);
        Ok(())
    }

    #[test]
    fn it_walks_from_place_to_place() -> Result<()> {
        let mut play = yard(&[("skeleton", at(-10., -20.))])?;
        let guard = own(play.game_mut(), "skeleton");
        (guard.patrol, guard.pause) = (vec![at(-4., -20.), at(-10., -20.)], 0.5);
        for goal in [-4., -10., -4.] {
            play.until(500, |game| (place(game, "skeleton").x - goal).abs() < 0.7)?;
        }
        Ok(())
    }

    /// It cannot stand in a wall, and strolls on.
    #[test]
    fn a_place_in_a_wall_holds_nobody() -> Result<()> {
        let mut play = yard(&[("skeleton", at(-10., -20.))])?;
        wall(play.game_mut(), Vec3::new(-6., 1.5, -20.), [3., 3., 3.]);
        let goal = Some(at(-6., -20.));
        let guard = own(play.game_mut(), "skeleton");
        (guard.roams, guard.pause, guard.now.goal) = (3., 0.5, goal);
        play.until(600, |game| game.world.get::<Enemy>(the(game, "skeleton")).expect("it is one").now.goal != goal)?;
        Ok(())
    }

    /// The chest of the hero can be seen over the fence, and each arrow ends in it.
    #[test]
    fn an_archer_goes_round_a_fence_that_takes_all_arrows() -> Result<()> {
        let mut play = yard(&[("skeleton-archer", at(0., -9.))])?;
        wall(play.game_mut(), Vec3::new(0., 0.55, -1.2), [5., 1.1, 0.2]);
        let took = play.until(3000, |game| blows(game) > 1);
        assert!(took.is_ok(), "{} from {:?}", blows(play.game()), place(play.game(), "skeleton-archer"));
        Ok(())
    }

    #[test]
    fn without_courage_it_runs_when_it_is_nearly_dead() -> Result<()> {
        let mut play = yard(&[("skeleton", at(0., -5.))])?;
        let guard = own(play.game_mut(), "skeleton");
        (guard.flees, guard.courage) = (0.5, Some(0.));
        play.until(300, |game| mind(game, "skeleton") == Mind::Fights)?;
        for _ in 0..600 {
            play.send(Command::Fight(Wish::Strike)).step(1);
            if says(play.game(), What::Flees) > 0 {
                break;
            }
        }
        let near = place(play.game(), "skeleton").length();
        play.step(200);
        assert!(place(play.game(), "skeleton").length() > near + 4., "{:?}", mind(play.game(), "skeleton"));
        Ok(())
    }

    #[test]
    fn a_bomber_bursts_unless_it_falls_first() -> Result<()> {
        let mut play = yard(&[("bomber", at(0., -7.))])?;
        let hiss = play.until(400, |game| says(game, What::Hisses) == 1)?;
        let bang = play.until(200, |game| says(game, What::Bursts) == 1)?;
        assert!(hiss > 60 && bang > 40, "one hears it for {bang} ticks");
        assert_eq!(blows(play.game()), 1);

        let mut play = yard(&[("bomber", at(0., -7.))])?;
        play.until(400, |game| says(game, What::Hisses) == 1)?;
        let who = the(play.game(), "bomber");
        play.game_mut().world.get_mut::<Health>(who).expect("it has some").lost = 1e6;
        play.step(200);
        assert_eq!((says(play.game(), What::Bursts), blows(play.game())), (0, 0));
        Ok(())
    }

    /// It aims at a place shortly before it shoots. Whoever is somewhere else by then is not hit.
    #[test]
    fn whoever_shoots_keeps_away_and_can_be_dodged() -> Result<()> {
        for name in ["skeleton-archer", "skeleton-mage", "ranger", "drone"] {
            let mut hit = [0, 0];
            for dodges in [false, true] {
                let mut play = yard(&[(name, at(0., -7.))])?;
                let mut near = f64::MAX;
                for _ in 0..1500 {
                    let before = play.game().events.len();
                    play.step(1);
                    let aims = play.game().events[before..].iter().any(|event| event.what == What::Aims);
                    if aims && dodges {
                        play.send(Command::Fight(Wish::Dodge(Vec3::RIGHT)));
                    }
                    let away = place(play.game(), name) - place(play.game(), "hero");
                    near = near.min(Vec3::new(away.x, 0., away.z).length());
                }
                hit[usize::from(dodges)] = blows(play.game());
                assert!(near > 2.5, "{name} comes as near as {near} m");
            }
            assert!(hit[0] >= 3, "{name} hits who stands still only {} times in 25 seconds", hit[0]);
            assert!(
                hit[1] * 3 <= hit[0],
                "{name} hits {} times who stands still and {} times who dodges",
                hit[0],
                hit[1]
            );
        }
        Ok(())
    }

    /// It hunts straight ahead, and between the bars of a rail there is no room for it.
    #[test]
    fn what_flies_gets_over_a_rail() -> Result<()> {
        let mut play = yard(&[("drone", at(0., -20.))])?;
        for high in [1.5, 2.3] {
            wall(play.game_mut(), Vec3::new(0., high, -13.), [50., 0.14, 0.1]);
        }
        let game = play.game_mut();
        let (drone, hero) = (the(game, "drone"), the(game, "hero"));
        enemy::hunt(&mut game.world, drone, hero);
        play.until(600, |game| place(game, "drone").z > -10.)?;
        Ok(())
    }

    #[test]
    fn a_fight_goes_the_same_way_again() -> Result<()> {
        let fight = || -> Result<_> {
            let mut play = Play::<Demo>::scene(5, "system/enemy-yard")?;
            Ok(play.step(900).hash())
        };
        assert_eq!(fight()?, fight()?);
        Ok(())
    }

    #[test]
    #[ignore = "measures time: cargo test --release -p kits forty -- --ignored --nocapture"]
    fn forty_enemies_take_little_time() -> Result<()> {
        let kinds =
            ["skeleton", "skeleton-warrior", "skeleton-archer", "wolf", "barbarian", "skeleton-mage", "crab", "rogue"];
        let foes: Vec<_> =
            (0..40).map(|foe| (kinds[foe % 8], at(foe as f32 % 10. * 2. - 9., -6. - (foe / 10) as f32 * 2.))).collect();
        let mut play = yard(&foes)?;
        play.step(120);
        let mut times: Vec<f64> = Vec::new();
        for _ in 0..600 {
            let began = std::time::Instant::now();
            play.step(1);
            times.push(began.elapsed().as_secs_f64() * 1000.);
        }
        times.sort_by(f64::total_cmp);
        let minds = play.game().world.all::<Enemy>().filter(|(_, own)| own.is_after()).count();
        println!(
            "a tick with 40 enemies, {minds} of them after the hero: {:.2} ms, one of four below {:.2} ms, one of a hundred \
             above {:.2} ms",
            times[300], times[150], times[594]
        );
        // Other programs only make it slower, so the faster ones say what it costs.
        assert!(times[150] < 1.5);
        Ok(())
    }
}
