//! A garden seen from above: crates to push, slimes that throw one back, and a rover that turns.
use crate::kit::flat_top_down::{self, Doing, FlatTopDown, Wish};
use crate::kit::health::{self, Blow};
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics2,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
}

/// The way of the rover, around the garden.
const ROUND: [Vec2; 6] = [
    Vec2::new(-7., -2.),
    Vec2::new(-3.6, -0.5),
    Vec2::new(3.4, -1.3),
    Vec2::new(8., -1.6),
    Vec2::new(6.8, -3.4),
    Vec2::new(-3., -3.),
];

impl Demo {
    /// Everybody else writes the same wish as the player.
    fn think(&mut self, tick: Tick) {
        let Some(hero) = self.world.find("hero") else { return };
        let is_down = self.world.get::<FlatTopDown>(hero).is_none_or(|one| one.doing == Doing::Down);
        let place = |world: &World, who| world.get::<Transform2>(who).map_or(Vec2::ZERO, |place| place.position);
        let goal = place(&self.world, hero);
        for who in self.world.having::<&FlatTopDown>() {
            let at = place(&self.world, who);
            let name = self.world.label(who);
            let walk = if name.starts_with("slime") {
                // Hop by hop, and only towards somebody near.
                let rests = (tick.0 + who.index() as u64 * 17) % 96 > 60;
                if rests || is_down || at.distance_to(goal) > 5. { Vec2::ZERO } else { (goal - at).normalized() }
            } else if name == "rover" {
                let next =
                    (0..ROUND.len()).find(|next| (tick.0 / 210 + 1) as usize % ROUND.len() == *next).unwrap_or(0);
                let way = ROUND[next] - at;
                if way.length() < 0.3 { Vec2::ZERO } else { way.normalized() }
            } else {
                continue;
            };
            if let Some(one) = self.world.get_mut::<FlatTopDown>(who) {
                one.wish.walk = walk;
            }
        }
    }

    /// Whoever comes against a slime is thrown back.
    fn bump(&mut self, step: &mut Step<Command>) {
        let Some(hero) = self.world.find("hero") else { return };
        let Some(at) = self.world.get::<Transform2>(hero).map(|place| place.position) else { return };
        for who in self.world.having::<&FlatTopDown>().into_iter().filter(|who| *who != hero) {
            let from = self.world.get::<Transform2>(who).map_or(Vec2::INF, |place| place.position);
            if !self.world.label(who).starts_with("slime") || from.distance_to(at) > 0.8 {
                continue;
            }
            let push = (at - from).normalized() * 9.;
            let push = Vec3::new(push.x, push.y, 0.);
            let hit = health::hurt(
                &mut self.world,
                Blow { to: Some(hero), by: Some(who), harm: 10., push, ..Blow::default() },
            );
            if hit.is_hurt() {
                flat_top_down::knock(&mut self.world, &[hit]);
                step.sound("hurt", at);
                step.shake(&mut self.world, 0.4, at);
            }
        }
    }
}

impl Game for Demo {
    const NAME: &str = "flat-top-down";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Seen from above".into();
        flat_top_down::keys(&mut settings.bindings);
    }

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let empty = start.scene.as_deref() == Some("empty");
        let world = if empty { start.world() } else { start.load("move/flat-top-down")? };
        let mut physics = Physics2::new();
        physics.gravity = Vec2::ZERO;
        Ok(Self { world, physics })
    }
    /// For the tests.
    fn scenes() -> Vec<String> {
        vec!["empty".into()]
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for Command::Move(wish) in step.commands {
            wish.give(&mut self.world);
        }
        self.think(step.tick);
        let told = flat_top_down::step(&mut self.world, step);
        flat_top_down::show(&mut self.world, step, &told);
        step.physics2(&mut self.world, &mut self.physics);
        self.bump(step);
        health::step(&mut self.world);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(Wish::read(&self.world, input).map(Command::Move));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::flat_top_down::{Faces, Side, Walks, Ways};
    use crate::kit::health::Health;

    /// A meadow with a hero in its middle, and what the test adds.
    fn world(one: FlatTopDown, add: impl FnOnce(&mut World)) -> Result<Play<Demo>> {
        let mut play = Play::<Demo>::scene(1, "empty")?;
        let world = &mut play.game_mut().world;
        let hero = world.spawn("hero");
        world.with(hero, Transform2::default()).with(hero, Character2::default());
        world.with(hero, Collider2::ball(0.3)).with(hero, FlatTopDown { player: true, ..one });
        add(world);
        play.step(2);
        Ok(play)
    }
    fn hero(play: &Play<Demo>) -> Entity {
        play.game().world.find("hero").unwrap()
    }
    fn at(play: &Play<Demo>) -> Vec2 {
        play.game().world.get::<Transform2>(hero(play)).unwrap().position
    }
    fn speed(play: &Play<Demo>) -> f32 {
        play.game().world.get::<Character2>(hero(play)).unwrap().velocity.length() as f32
    }
    fn me(play: &Play<Demo>) -> &FlatTopDown {
        play.game().world.get(hero(play)).unwrap()
    }
    fn go(play: &mut Play<Demo>, x: f32, y: f32, dash: bool, ticks: u64) {
        for _ in 0..ticks {
            play.send(Command::Move(Wish { walk: Vec2::new(x, y), dash, ..Wish::default() })).step(1);
        }
    }
    fn near(a: f32, b: f32, by: f32) {
        assert!((a - b).abs() <= by, "{a} is not {b} (within {by})");
    }

    #[test]
    fn it_is_as_fast_as_it_says_in_every_direction() -> Result<()> {
        for (x, y) in [(1., 0.), (0., -1.), (1., 1.), (-0.8, 0.8)] {
            let mut play = world(FlatTopDown::default(), |_| {})?;
            go(&mut play, x, y, false, 6);
            near(speed(&play), 4.6, 0.01);
            assert!(me(&play).looks.dot(Vec2::new(x, y)) > 0.9 && me(&play).doing == Doing::Walk);
            go(&mut play, 0., 0., false, 5);
            near(speed(&play), 0., 0.01);
            assert_eq!(me(&play).doing, Doing::Stand);
        }
        // Half a stick is half as fast, and so is mud.
        let mut play = world(FlatTopDown { pace: 0.5, ..FlatTopDown::default() }, |_| {})?;
        go(&mut play, 0.5, 0., false, 10);
        near(speed(&play), 4.6 / 4., 0.01);
        Ok(())
    }

    #[test]
    fn it_goes_four_or_eight_ways_and_the_last_key_counts() -> Result<()> {
        let mut play = world(FlatTopDown { ways: Ways::Four, ..FlatTopDown::default() }, |_| {})?;
        go(&mut play, 1., 0., false, 10);
        let y = at(&play).y;
        assert!((y, me(&play).side) == (0., Side::Right));
        // Up comes to it, and then right again after up was let go and pressed.
        go(&mut play, 1., 1., false, 20);
        let x = at(&play).x;
        assert_eq!(me(&play).side, Side::Up);
        go(&mut play, 1., 1., false, 10);
        near(at(&play).x, x, 1e-4);
        go(&mut play, 0., 1., false, 1);
        go(&mut play, 1., 1., false, 10);
        assert!(at(&play).x > x + 0.3 && me(&play).side == Side::Right);

        let mut play = world(FlatTopDown { ways: Ways::Eight, ..FlatTopDown::default() }, |_| {})?;
        go(&mut play, 1., 0.25, false, 30);
        near(at(&play).y, 0., 1e-4);
        go(&mut play, 0.6, 0.8, false, 30);
        near(me(&play).looks.x, me(&play).looks.y, 1e-4);
        Ok(())
    }

    #[test]
    fn at_a_slant_the_side_does_not_flicker() -> Result<()> {
        let mut play = world(FlatTopDown::default(), |_| {})?;
        go(&mut play, 1., 0.2, false, 5);
        for y in [0.95, 1.05, 0.9, 1.1] {
            go(&mut play, 1., y, false, 1);
            assert_eq!(me(&play).side, Side::Right);
        }
        go(&mut play, 1., 1.5, false, 1);
        assert_eq!(me(&play).side, Side::Up);
        go(&mut play, 1., 1.1, false, 1);
        assert_eq!(me(&play).side, Side::Up);
        go(&mut play, -1., -0.1, false, 1);
        assert_eq!(me(&play).side, Side::Left);
        Ok(())
    }

    #[test]
    fn a_dash_is_as_long_as_it_says_and_nothing_hurts_meanwhile() -> Result<()> {
        let one = FlatTopDown { dash: true, ..FlatTopDown::default() };
        let mut play = world(one, |world| {
            let hero = world.find("hero").unwrap();
            world.insert(hero, Health::default());
        })?;
        // Without a direction it goes where it looks, which is down.
        go(&mut play, 0., 0., true, 1);
        let blow = Blow { to: Some(hero(&play)), harm: 10., ..Blow::default() };
        assert!(!health::hurt(&mut play.game_mut().world, blow.clone()).is_hurt());
        go(&mut play, 0., 0., true, 40);
        let y = at(&play).y;
        assert!((-3.0..=-2.55).contains(&y), "{y}");
        assert!(health::hurt(&mut play.game_mut().world, blow).is_hurt());
        // Held is not pressed again, and pressed a little too early still counts.
        go(&mut play, 1., 0., false, 1);
        go(&mut play, 1., 0., true, 11);
        assert_ne!(me(&play).doing, Doing::Dash);
        go(&mut play, 1., 0., false, 11);
        go(&mut play, 1., 0., true, 2);
        go(&mut play, 1., 0., false, 7);
        assert_eq!(me(&play).doing, Doing::Dash);
        Ok(())
    }

    #[test]
    fn it_pushes_crates_to_every_side_and_not_the_wall() -> Result<()> {
        for way in [Vec2::new(1., 0.), Vec2::new(0., 1.), Vec2::new(0., -1.)] {
            let mut play = world(FlatTopDown::default(), |world| {
                let [crate_, wall] = ["crate", "wall"].map(|name| world.spawn(name));
                let mud = Body2 { mass: 40., damping: 9., ..Body2::dynamic() };
                world.with(crate_, Transform2::at(way)).with(crate_, mud);
                world.with(crate_, Collider2::rect(Vec2::ONE));
                world.with(wall, Transform2::at(way * 4.)).with(wall, Collider2::rect(Vec2::ONE));
            })?;
            go(&mut play, way.x, way.y, false, 40);
            assert_eq!(me(&play).doing, Doing::Push);
            assert!((0.5..3.5).contains(&speed(&play)), "{}", speed(&play));
            go(&mut play, way.x, way.y, false, 200);
            let crate_ = play.game().world.find("crate").unwrap();
            let end = play.game().world.get::<Transform2>(crate_).unwrap().position;
            near(end.dot(way) as f32, 3., 0.05);
            assert_eq!(me(&play).doing, Doing::Push);
            play.check()?;
        }
        Ok(())
    }

    #[test]
    fn a_blow_throws_it_back_and_then_it_walks_again() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.hold("d").step(50).release("d");
        play.until(400, |game| {
            let hero = game.world.find("hero").unwrap();
            game.world.get::<FlatTopDown>(hero).unwrap().doing == Doing::Hurt
        })?;
        assert_eq!(play.game().world.get::<Health>(hero(&play)).unwrap().lost, 10.);
        let from = at(&play);
        play.step(12);
        assert!(at(&play).distance_to(from) > 0.6);
        play.step(20);
        assert_ne!(me(&play).doing, Doing::Hurt);
        play.check()
    }

    #[test]
    fn its_picture_hops_or_plays_the_clips_that_there_are() -> Result<()> {
        let mut play = world(FlatTopDown::default(), |world| {
            let hero = world.find("hero").unwrap();
            for name in ["hops", "plays", "turns"] {
                let part = world.spawn(name);
                world.with(part, Transform2::default());
                world.attach(part, Some(hero)).unwrap();
            }
            let [hops, plays, turns] = ["hops", "plays", "turns"].map(|name| world.find(name).unwrap());
            world.insert(hops, Walks::default());
            world.insert(turns, Walks { faces: Faces::All, ..Walks::default() });
            let clips = ["idle", "walk"].map(String::from).to_vec();
            world.insert(plays, Walks { faces: Faces::Four, clips, ..Walks::default() });
            world.with(plays, Sprite::default()).with(plays, SpriteAnimation::default());
        })?;
        let place = |play: &Play<Demo>, name: &str| {
            let world = &play.game().world;
            *world.get::<Transform2>(world.find(name).unwrap()).unwrap()
        };
        let (mut high, mut steps) = (0f32, 0);
        for _ in 0..60 {
            let before = place(&play, "hops").position.y;
            go(&mut play, -1., 0., false, 1);
            let now = place(&play, "hops").position.y;
            high = high.max(now);
            steps += u32::from(before > 0.05 && now < 0.05);
        }
        near(high, 0.1, 0.01);
        assert!((5..=7).contains(&steps), "4.6 units in steps of 0.75: {steps}");
        assert_eq!(place(&play, "hops").scale.x, -1.);
        near(place(&play, "turns").degrees.abs(), 180., 1.);
        let clip = |play: &Play<Demo>| {
            let world = &play.game().world;
            let part = world.find("plays").unwrap();
            (world.get::<SpriteAnimation>(part).unwrap().clip.clone(), world.get::<Sprite>(part).unwrap().flip_x)
        };
        assert_eq!(clip(&play), ("walk-side".into(), true));
        go(&mut play, 0., 1., false, 3);
        assert_eq!(clip(&play).0, "walk-up");
        go(&mut play, 0., 0., false, 20);
        assert_eq!(clip(&play).0, "idle-up");
        assert_eq!(place(&play, "hops").position.y, 0.);
        Ok(())
    }
}
