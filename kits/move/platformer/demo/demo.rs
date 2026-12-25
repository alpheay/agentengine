//! A level with everything that somebody who runs and jumps meets, and with slimes that run in the same way.
use crate::kit::health::{self, Blow, Health, Hit};
use crate::kit::platformer::{self, Doing, Platformer, Respawn, What, Wish};
use agentengine_game::physics::Filter2;
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics2,
    pub coins: u32,
    /// Ticks since the door has opened.
    pub won: Option<u32>,
    /// What its head hit last, for a game with bricks.
    pub bumped: Option<Vec2>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
}

impl Demo {
    fn named(&self, name: &str) -> Vec<Entity> {
        let all = self.world.all::<Transform2>().map(|(entity, _)| entity);
        all.filter(|entity| self.world.label(*entity).starts_with(name)).collect()
    }
    fn at(&self, who: Entity) -> Vec2 {
        self.world.get::<Transform2>(who).map_or(Vec2::ZERO, |place| place.position)
    }

    /// Slimes go to and fro, hurt whoever they touch, and are flat when somebody jumps on them.
    fn slimes(&mut self, hero: Entity) -> Vec<Hit> {
        let mut hits = Vec::new();
        for slime in self.named("slime") {
            let (at, to) = (self.at(slime), self.at(hero));
            let Some(way) = self.world.get::<Platformer>(slime).map(|one| one.looks) else { continue };
            // Is there ground ahead, and no wall?
            let ahead = at + Vec2::new(way * 0.6, 0.3);
            let sees = |to: Vec2, far: f32| self.physics.ray(ahead, to, far, &Filter2::all().without(slime));
            let turns = sees(Vec2::new(0., -1.), 0.6).is_none() || sees(Vec2::RIGHT * f64::from(way), 0.1).is_some();
            if let Some(one) = self.world.get_mut::<Platformer>(slime) {
                one.wish.walk.x = if turns { -way } else { way };
            }
            let off = to - at;
            let is_alive = self.world.get::<Health>(slime).is_some_and(|health| !health.is_down());
            if !is_alive && self.world.get::<SpriteAnimation>(slime).is_none_or(|animation| animation.finished) {
                self.world.despawn(slime);
                continue;
            }
            if !is_alive || off.x.abs() > 0.86 || !(-1.4..0.7).contains(&off.y) {
                continue;
            }
            let falls = self.world.get::<Platformer>(hero).is_some_and(|hero| hero.doing == Doing::Fall);
            let place = Vec3::new(at.x, at.y + 0.4, 0.);
            if falls && off.y > 0.2 {
                let blow = Blow { to: Some(slime), by: Some(hero), harm: 10., at: place, ..Blow::default() };
                hits.push(health::hurt(&mut self.world, blow));
                platformer::bounce(&mut self.world, hero, 2.2);
            } else {
                let push = Vec3::new(if off.x < 0. { -7. } else { 7. }, 8., 0.);
                let blow = Blow { to: Some(hero), by: Some(slime), harm: 25., at: place, push, ..Blow::default() };
                hits.push(health::hurt(&mut self.world, blow));
            }
        }
        hits
    }

    fn coins(&mut self, hero: Entity, step: &mut Step<Command>) {
        let middle = self.at(hero) + Vec2::new(0., 0.7);
        for coin in self.named("coin") {
            let at = self.at(coin);
            if (at - middle).length() < 0.95 {
                self.world.despawn(coin);
                self.coins += 1;
                step.sound("coin", at);
                step.effect(&mut self.world, "platformer-taken", at);
            }
        }
    }

    /// Hearts and coins in the picture.
    fn purse(&mut self, hero: Entity) {
        let left = self.world.get::<Health>(hero).map_or(0., |health| health.left());
        for (number, life) in self.named("life").into_iter().enumerate() {
            if let Some(sprite) = self.world.get_mut::<Sprite>(life) {
                let full = left > number as f32 * 25.;
                sprite.frame = if full { "hud-heart" } else { "hud-heart-empty" }.into();
            }
        }
        if let Some(text) = self.world.find("purse.count").and_then(|text| self.world.get_mut::<Text2>(text)) {
            text.text = self.coins.to_string();
        }
    }

    fn door(&mut self, hero: Entity, step: &mut Step<Command>) {
        let Some(door) = self.world.find("door") else { return };
        let at = self.at(door);
        let is_there = (self.at(hero) - at).length() < 0.8;
        match &mut self.won {
            Some(ticks) => *ticks += 1,
            None if is_there => {
                self.won = Some(0);
                self.world.insert(door, SpriteAnimation::new("door"));
                step.sound("win", at);
                step.effect(&mut self.world, "confetti", at + Vec2::new(0., 2.));
            }
            None => {}
        }
    }
}

impl Game for Demo {
    const NAME: &str = "move-platformer";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Run and jump".into();
        platformer::keys(&mut settings.bindings);
    }

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let world =
            if start.scene.as_deref() == Some("empty") { start.world() } else { start.load("move/platformer")? };
        Ok(Self { world, physics: Physics2::new(), coins: 0, won: None, bumped: None })
    }
    /// For the tests.
    fn scenes() -> Vec<String> {
        vec!["empty".into()]
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Move(wish) if self.won.is_none() => wish.give(&mut self.world),
                Command::Move(_) => {}
            }
        }
        if self.won == Some(180)
            && let Ok(new) = Self::new(&mut step.start(0, None))
        {
            *self = new;
        }
        let told = platformer::step(&mut self.world, step);
        platformer::show(&mut self.world, step, &told);
        self.bumped = told.events.iter().find(|event| event.what == What::Bump).map(|event| event.at);
        if told.has(What::Respawn) {
            // The flag that counts is green.
            self.world.each::<(&Respawn, &mut SpriteAnimation)>(|_, (flag, animation)| {
                animation.play(if flag.on { "flag-green" } else { "flag-red" });
            });
        }
        step.physics2(&mut self.world, &mut self.physics);
        if let Some(hero) = self.world.find("hero") {
            let hits = self.slimes(hero);
            platformer::knock(&mut self.world, &hits);
            for hit in hits.iter().filter(|hit| hit.is_hurt()) {
                let at = Vec2::new(hit.blow.at.x, hit.blow.at.y);
                step.sound(if hit.blow.to == Some(hero) { "hurt" } else { "thud" }, at);
                step.effect(&mut self.world, "platformer-land", at);
            }
            self.coins(hero, step);
            self.door(hero, step);
            self.purse(hero);
        }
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
    use crate::kit::platformer::pilot::Pilot;
    use crate::kit::platformer::{Ladder, Lift, Looks, Pool, Spikes, Spring, Watch};
    use agentengine_game::physics::{Body2, Shape2 as Solid};

    const LOW: f32 = 0.7;

    /// A world with a floor whose top is at 0 and a hero 1.4 high at `x`, and what the test adds.
    fn world(x: f32, one: Platformer, add: impl FnOnce(&mut World)) -> Result<Play<Demo>> {
        let mut play = Play::<Demo>::scene(1, "empty")?;
        let world = &mut play.game_mut().world;
        block(world, "floor", [-20., -1., 60., 0.]);
        let hero = world.spawn("hero");
        world.with(hero, Transform2::at(Vec2::new(x, LOW + 0.02))).with(hero, Character2::default());
        world.with(hero, Collider2::capsule(0.35, 1.4)).with(hero, Platformer { player: true, ..one });
        add(world);
        play.step(10);
        Ok(play)
    }
    /// From its left and lower to its right and upper side.
    fn block(world: &mut World, name: &str, [left, low, right, high]: [f32; 4]) -> Entity {
        let block = world.spawn(name);
        world.with(block, Transform2::at(Vec2::new((left + right) / 2., (low + high) / 2.)));
        world.with(block, Collider2::rect(Vec2::new(right - left, high - low)));
        block
    }
    fn hero(play: &Play<Demo>) -> Entity {
        play.game().world.find("hero").unwrap()
    }
    fn feet(play: &Play<Demo>) -> Vec2 {
        play.game().world.get::<Transform2>(hero(play)).unwrap().position - Vec2::new(0., LOW)
    }
    fn body(play: &Play<Demo>) -> &Character2 {
        play.game().world.get(hero(play)).unwrap()
    }
    fn me(play: &Play<Demo>) -> &Platformer {
        play.game().world.get(hero(play)).unwrap()
    }
    fn go(play: &mut Play<Demo>, x: f32, y: f32, jump: bool, ticks: u64) -> f32 {
        let mut top = f32::MIN;
        for _ in 0..ticks {
            play.send(Command::Move(Wish { walk: Vec2::new(x, y), jump, dash: false })).step(1);
            top = top.max(feet(play).y);
        }
        top
    }
    #[track_caller]
    fn near(is: f32, wanted: f32, by: f32) {
        assert!((is - wanted).abs() <= by, "{is} is not {wanted} (within {by})");
    }

    /// What the fields say is what somebody measures.
    #[test]
    fn a_jump_is_as_high_and_as_long_as_it_says() -> Result<()> {
        for (height, rise, fall, light) in [(3.3, 0.4, 0.33, 0.5), (2., 0.3, 0.3, 1.), (5., 0.6, 0.45, 0.3)] {
            let one = Platformer { height, rise, fall, light, fastest: 90., ..Platformer::default() };
            let mut play = world(0., one, |_| {})?;
            let mut ways = vec![feet(&play).y];
            for _ in 0..90 {
                go(&mut play, 0., 0., true, 1);
                ways.push(feet(&play).y);
                if body(&play).on_ground {
                    break;
                }
            }
            let (top, high) = ways.iter().enumerate().fold((0, 0.), |a, (i, y)| if *y > a.1 { (i, *y) } else { a });
            near(high - ways[0], height, 0.03);
            near(top as f32 / 60., rise, 0.02);
            near((ways.len() - 1 - top) as f32 / 60., fall, 0.035);
        }
        Ok(())
    }

    #[test]
    fn a_tap_jumps_low_and_an_early_press_counts() -> Result<()> {
        let mut play = world(0., Platformer::default(), |_| {})?;
        go(&mut play, 0., 0., true, 1);
        near(go(&mut play, 0., 0., false, 60), 1.1, 0.2);
        assert!(body(&play).on_ground);
        // Held until just before the ground, and pressed again some ticks before it.
        go(&mut play, 0., 0., true, 30);
        while feet(&play).y > 0.9 {
            go(&mut play, 0., 0., false, 1);
        }
        assert!(go(&mut play, 0., 0., true, 30) > 2.5);
        Ok(())
    }

    #[test]
    fn it_still_jumps_shortly_after_an_edge() -> Result<()> {
        for (late, jumps) in [(3, true), (9, false)] {
            let mut play = world(-1., Platformer::default(), |world| {
                world.despawn(world.find("floor").unwrap());
                block(world, "ledge", [-9., -1., 0., 0.]);
            })?;
            while body(&play).on_ground {
                go(&mut play, 1., 0., false, 1);
            }
            go(&mut play, 1., 0., false, late);
            let from = feet(&play).y;
            assert_eq!(go(&mut play, 1., 0., true, 20) > from + 2., jumps, "{late} ticks late");
        }
        Ok(())
    }

    #[test]
    fn it_runs_turns_and_stops_in_the_time_that_it_says() -> Result<()> {
        let one = Platformer { speed: 8., start: 0.2, stop: 0.1, turn: 0.1, ..Platformer::default() };
        let mut play = world(0., one, |_| {})?;
        go(&mut play, 1., 0., false, 6);
        near(body(&play).velocity.x, 4., 0.01);
        go(&mut play, 1., 0., false, 7);
        assert_eq!((body(&play).velocity.x, me(&play).doing), (8., Doing::Run));
        go(&mut play, -1., 0., false, 1);
        assert_eq!((me(&play).doing, me(&play).looks), (Doing::Turn, -1.));
        go(&mut play, -1., 0., false, 17);
        near(body(&play).velocity.x, -8., 0.7);
        go(&mut play, 0., 0., false, 7);
        assert_eq!((body(&play).velocity.x, me(&play).doing), (0., Doing::Stand));
        // Half of the stick is half of the speed.
        go(&mut play, 0.5, 0., false, 30);
        near(body(&play).velocity.x, 4., 0.01);
        Ok(())
    }

    /// Up, over the top and down again it never leaves the ground.
    #[test]
    fn it_does_not_hop_on_slopes() -> Result<()> {
        let mut play = world(-3., Platformer::default(), |world| {
            let hill = world.spawn("hill");
            let points = [[0., 0.], [3., 1.5], [6., 1.5], [8., 3.5], [9., 3.5], [13., -0.5]];
            let points = points.map(|[x, y]| Vec2::new(x, y)).to_vec();
            world.with(hill, Transform2::default()).with(hill, Collider2::from(Solid::Line { points }));
        })?;
        for way in [1., -1.] {
            for _ in 0..150 {
                go(&mut play, way, 0., false, 1);
                assert!(body(&play).on_ground, "in the air at {:?}", feet(&play));
            }
        }
        // And it does not creep down when nobody moves it.
        while feet(&play).x < 1.5 {
            go(&mut play, 1., 0., false, 1);
        }
        go(&mut play, 0., 0., false, 20);
        let place = feet(&play);
        go(&mut play, 0., 0., false, 120);
        assert_eq!(feet(&play), place);
        Ok(())
    }

    #[test]
    fn it_jumps_up_through_a_platform_and_falls_through_when_it_wants() -> Result<()> {
        let mut play = world(0., Platformer::default(), |world| {
            let board = block(world, "board", [-2., 2., 2., 2.2]);
            world.get_mut::<Collider2>(board).unwrap().one_way = true;
        })?;
        go(&mut play, 0., 0., true, 50);
        near(feet(&play).y, 2.2, 0.03);
        go(&mut play, 0., -1., false, 5);
        assert!(body(&play).on_ground);
        go(&mut play, 0., -1., true, 60);
        near(feet(&play).y, 0., 0.03);
        Ok(())
    }

    #[test]
    fn a_lift_carries_it() -> Result<()> {
        let mut play = world(0., Platformer::default(), |world| {
            let lift = block(world, "lift", [-1., 0.02, 1., 0.3]);
            world.insert(lift, Lift { by: Vec2::new(4., 3.), seconds: 1.5, wait: 0.5, ..Lift::default() });
            let hero = world.find("hero").unwrap();
            world.with(hero, Transform2::at(Vec2::new(0., 1.02)));
        })?;
        let mut high = 0f32;
        for _ in 0..230 {
            go(&mut play, 0., 0., false, 1);
            assert!(body(&play).on_ground);
            high = high.max(feet(&play).y);
            let lift = play.game().world.find("lift").unwrap();
            let lift = play.game().world.get::<Transform2>(lift).unwrap().position;
            near(feet(&play).x, lift.x, 0.02);
            // The physics takes the height of the ground at the start of the tick.
            near(feet(&play).y, lift.y + 0.14, 0.065);
        }
        near(high, 3.3, 0.05);
        Ok(())
    }

    /// With one foot too: at its left and its right end, up, down and to the side.
    #[test]
    fn a_lift_carries_whoever_has_a_foot_on_it() -> Result<()> {
        for by in [Vec2::new(0., 6.), Vec2::new(0., -6.), Vec2::new(5., 0.), Vec2::new(-4., 5.)] {
            for (x, one_way) in [(1.2, true), (-1.2, true), (1.22, false), (-1.2, false), (1.05, true), (0.4, true)] {
                let mut play = world(x, Platformer::default(), |world| {
                    world.despawn(world.find("floor").unwrap());
                    let lift = block(world, "lift", [-1., -0.3, 1., 0.]);
                    // It waits at first.
                    world.insert(lift, Lift { by, seconds: 1.2, wait: 0.3, time: 2.75, ..Lift::default() });
                    world.get_mut::<Collider2>(lift).unwrap().one_way = one_way;
                })?;
                // One that is only there from above, and goes fast to the side, takes him a little more to its middle.
                let slips = one_way && by.x != 0. && x.abs() > 1.;
                for tick in 0..240 {
                    go(&mut play, 0., 0., false, 1);
                    let world = &play.game().world;
                    let lift = world.get::<Transform2>(world.find("lift").unwrap()).unwrap().position;
                    let is = feet(&play) - lift;
                    let on = if slips { is.y > -0.1 } else { body(&play).on_ground };
                    let on = on && (is.x - x).abs() < if slips { 0.2 } else { 0.03 };
                    assert!(on, "by {by:?}, {one_way}: from {x} he comes to {is:?} after {tick} ticks");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn walls_and_the_air_only_help_whoever_may() -> Result<()> {
        let climbs = |one: Platformer| -> Result<f32> {
            let mut play = world(0., one, |world| {
                block(world, "right", [1.5, 0., 2.5, 12.]);
                block(world, "left", [-2.5, 0., -1.5, 12.]);
            })?;
            let (mut way, mut top) = (1., 0f32);
            for _ in 0..6 {
                go(&mut play, way, 0., false, 8);
                top = top.max(go(&mut play, way, 0., true, 14));
                way = -way;
            }
            Ok(top)
        };
        let plain = Platformer::default();
        assert!(climbs(plain.clone())? < 3.5);
        assert!(climbs(Platformer { walls: true, ..plain.clone() })? > 7.);
        let twice = climbs(Platformer { air_jumps: 1, ..plain.clone() })?;
        assert!((4.0..6.5).contains(&twice), "{twice}");

        let mut play = world(0., Platformer { walls: true, ..plain }, |world| {
            block(world, "right", [1.5, 0., 2.5, 30.]);
            let hero = world.find("hero").unwrap();
            world.with(hero, Transform2::at(Vec2::new(1.1, 20.)));
        })?;
        go(&mut play, 1., 0., false, 40);
        assert_eq!((me(&play).doing, body(&play).velocity.y), (Doing::Slide, -me(&play).slide));
        Ok(())
    }

    #[test]
    fn a_dash_goes_as_far_as_it_says_and_once_in_the_air() -> Result<()> {
        let one = Platformer { dash: true, dash_length: 4., ..Platformer::default() };
        let mut play = world(0., one, |_| {})?;
        let dash = |play: &mut Play<Demo>, x: f32, y: f32| {
            let from = feet(play);
            play.send(Command::Move(Wish { walk: Vec2::new(x, y), jump: false, dash: true })).step(1);
            while me(play).notes.dashing > 1 {
                play.step(1);
            }
            feet(play) - from
        };
        near(dash(&mut play, 0., 0.).x, 4., 0.05);
        play.step(60);
        go(&mut play, 0., 0., true, 20);
        let way = dash(&mut play, -1., 1.);
        let slant = 4. / 2_f32.sqrt();
        near(way.x, -slant, 0.05);
        near(way.y, slant, 0.05);
        play.step(14);
        assert!(!body(&play).on_ground && dash(&mut play, 1., 0.).x.abs() < 1.);
        play.step(90);
        near(dash(&mut play, 1., 0.).x, 4., 0.05);
        Ok(())
    }

    #[test]
    fn it_climbs_to_the_end_of_a_ladder_and_down_again() -> Result<()> {
        let mut play = world(1.2, Platformer::default(), |world| {
            block(world, "ledge", [2., 0., 6., 4.]);
            for y in 0..4 {
                let ladder = world.spawn("ladder");
                world.with(ladder, Transform2::at(Vec2::new(1.5, y as f32 + 0.5))).with(ladder, Ladder::default());
            }
        })?;
        go(&mut play, 0., 1., false, 20);
        assert_eq!(me(&play).doing, Doing::Climb);
        near(feet(&play).x, 1.5, 0.02);
        let height = feet(&play).y;
        go(&mut play, 0., 0., false, 30);
        assert_eq!(feet(&play).y, height);
        near(go(&mut play, 0., 1., false, 90), 4., 0.06);
        assert!(body(&play).on_ground && me(&play).doing == Doing::Stand);
        // Over its upper end it walks as over any ground.
        go(&mut play, 1., 0., false, 20);
        assert!(feet(&play).x > 3. && body(&play).on_ground);
        while feet(&play).x > 1.6 {
            go(&mut play, -1., 0., false, 1);
        }
        go(&mut play, 0., 0., false, 20);
        go(&mut play, 0., -1., false, 90);
        near(feet(&play).y, 0., 0.03);
        assert_eq!(me(&play).doing, Doing::Stand);
        // Up for a moment only, and away to the side: at its foot nobody holds on.
        go(&mut play, 0., 1., false, 2);
        go(&mut play, -1., 0., false, 20);
        assert!(feet(&play).x < 0.5 && me(&play).doing == Doing::Run, "{:?} {:?}", feet(&play), me(&play).doing);
        go(&mut play, 1., 0., false, 12);
        // Off it by a jump.
        go(&mut play, 0., 1., false, 25);
        go(&mut play, -1., 0., true, 25);
        assert!(feet(&play).x < 0. && me(&play).doing != Doing::Climb);
        Ok(())
    }

    /// A shaft in the ground, and its ladder is one cell higher: on the corner of the hole somebody only seems to stand.
    #[test]
    fn it_climbs_down_from_the_corner_of_a_shaft() -> Result<()> {
        for x in [1.2, 1.3, 1.7, 1.8] {
            let mut play = world(x, Platformer::default(), |world| {
                let ground = world.find("floor").unwrap();
                world.despawn(ground);
                block(world, "left", [-9., -4., 1., 0.]);
                block(world, "right", [2., -4., 9., 0.]);
                block(world, "bottom", [-9., -5., 9., -4.]);
                for y in -4..1 {
                    let ladder = world.spawn("ladder");
                    world.with(ladder, Transform2::at(Vec2::new(1.5, y as f32 + 0.5))).with(ladder, Ladder::default());
                }
            })?;
            go(&mut play, 0., -1., false, 100);
            near(feet(&play).y, -4., 0.04);
        }
        Ok(())
    }

    /// The brick above its head is told, once for each jump.
    #[test]
    fn it_tells_what_its_head_has_hit() -> Result<()> {
        let mut play = world(0., Platformer::default(), |world| {
            block(world, "brick", [-0.5, 2.5, 0.5, 3.5]);
        })?;
        let mut bumps = Vec::new();
        for tick in 0..80 {
            go(&mut play, 0., 0., tick % 40 < 20, 1);
            bumps.extend(play.game().bumped);
        }
        assert!(bumps.len() == 2 && bumps.iter().all(|at| (2.5..2.7).contains(&at.y)), "{bumps:?}");
        Ok(())
    }

    #[test]
    fn it_floats_dives_and_leaps_out_of_the_water() -> Result<()> {
        let mut play = world(0., Platformer::default(), |world| {
            let pool = world.spawn("pool");
            world.with(pool, Transform2::at(Vec2::new(0., 3.)));
            world.with(pool, Pool { size: Vec2::new(12., 6.), ..Pool::default() });
            let hero = world.find("hero").unwrap();
            world.with(hero, Transform2::at(Vec2::new(0., 9.)));
        })?;
        go(&mut play, 0., 0., false, 240);
        assert_eq!(me(&play).doing, Doing::Swim);
        near(feet(&play).y + LOW, 6. - 0.12, 0.05);
        go(&mut play, 0., -1., false, 40);
        assert!(feet(&play).y < 3.6);
        go(&mut play, 0., 1., false, 90);
        near(feet(&play).y + LOW, 6., 0.12);
        assert!(go(&mut play, 1., 0., true, 25) > 7.);
        Ok(())
    }

    #[test]
    fn springs_throw_as_high_as_they_say() -> Result<()> {
        let mut play = world(0., Platformer::default(), |world| {
            let spring = world.spawn("spring");
            let height = Spring { height: 7., ..Spring::default() };
            world.with(spring, Transform2::at(Vec2::new(2., 0.5))).with(spring, height);
        })?;
        while me(&play).doing != Doing::Jump {
            go(&mut play, 1., 0., false, 1);
        }
        near(go(&mut play, 0., 0., false, 60), 7., 0.1);
        Ok(())
    }

    #[test]
    fn spikes_hurt_and_the_end_leads_back_to_the_last_flag() -> Result<()> {
        let mut play = world(0., Platformer::default(), |world| {
            let hero = world.find("hero").unwrap();
            world.insert(hero, Health { mercy: 60, most: 50., ..Health::default() });
            let flag = world.spawn("flag");
            world.with(flag, Transform2::at(Vec2::new(2., 1.))).with(flag, Respawn::default());
            for x in 0..40 {
                let spikes = world.spawn("spikes");
                world.with(spikes, Transform2::at(Vec2::new(6.5 + x as f32, 0.5))).with(spikes, Spikes::default());
            }
        })?;
        let left = |play: &Play<Demo>| play.game().world.get::<Health>(hero(play)).unwrap().left();
        while left(&play) == 50. {
            go(&mut play, 1., 0., false, 1);
        }
        assert_eq!((left(&play), me(&play).doing), (25., Doing::Hurt));
        assert!(body(&play).velocity.x < 0. && body(&play).velocity.y > 5.);
        // In again and again, until nothing is left. Then it stands at the flag and is whole.
        while me(&play).doing != Doing::Down {
            go(&mut play, 1., 0., false, 1);
        }
        play.step(120);
        near(feet(&play).x, 2., 0.6);
        assert_eq!(left(&play), 50.);
        play.check()
    }

    /// Whoever falls into a pit, onto spikes or into water loses a heart and stands where it was safe before.
    #[test]
    fn a_setback_costs_a_heart_and_not_the_way() -> Result<()> {
        let one = || Platformer { setback: Some(1.), lost: -4., ..Platformer::default() };
        let hearts = |world: &mut World| {
            let hero = world.find("hero").unwrap();
            world.insert(hero, Health { mercy: 60, team: "us".into(), ..Health::new(3., "us") });
        };
        let left = |play: &Play<Demo>| play.game().world.get::<Health>(hero(play)).unwrap().left();
        /// To the right until it is hurt, and then nothing until it stands again.
        fn falls(play: &mut Play<Demo>) -> Result<()> {
            for _ in 0..200 {
                if me(play).doing == Doing::Hurt {
                    break;
                }
                go(play, 1., 0., false, 1);
            }
            assert_eq!(me(play).doing, Doing::Hurt, "at {:?}", feet(play));
            play.step(30);
            Ok(())
        }
        // A pit behind the floor, on whose way somebody walks.
        let pit = |world: &mut World| {
            hearts(world);
            world.despawn(world.find("floor").unwrap());
            block(world, "floor", [-20., -1., 9., 0.]);
        };
        let mut play = world(-3., one(), pit)?;
        falls(&mut play)?;
        assert_eq!((left(&play), body(&play).on_ground, me(&play).doing), (2., true, Doing::Stand));
        assert!((7.3..8.4).contains(&feet(&play).x), "{:?}", feet(&play));
        assert!(play.game().world.get::<Health>(hero(&play)).unwrap().safe > 0);
        // An enemy that has come there meanwhile, above its head: farther away from it.
        play.step(60);
        let foe = play.game_mut().world.spawn("foe");
        let world_now = &mut play.game_mut().world;
        world_now.with(foe, Transform2::at(Vec2::new(8., 2.8))).with(foe, Health::new(1., "foes"));
        world_now.with(foe, Character2 { gravity_scale: 0., ..Character2::default() });
        world_now.with(foe, Collider2 { sensor: true, ..Collider2::ball(0.2) });
        falls(&mut play)?;
        assert!(left(&play) == 1. && feet(&play).x < 4.2, "{:?}", feet(&play));
        // The last heart is the end as ever, and it begins at its first place again.
        play.step(60);
        while me(&play).doing != Doing::Down {
            go(&mut play, 1., 0., false, 1);
        }
        play.step(60);
        assert_eq!(left(&play), 3.);
        near(feet(&play).x, -3., 0.05);

        // Tiles say by their tags what they are, and a lift is no safe ground.
        for (tile, near_it) in [("spikes", true), ("water-top", true), ("water-top", false)] {
            let mut play = world(0., one(), |world| {
                hearts(world);
                world.despawn(world.find("floor").unwrap());
                block(world, "floor", [-9., -1., 5., 0.]);
                block(world, "bottom", [5., -3., 30., -1.]);
                let mut map = Tilemap::new("sprites/pixel/tiles.webp");
                map.fill(0, [5, -1, 20, 1], tile);
                let tiles = world.spawn("tiles");
                world.with(tiles, Transform2::default()).with(tiles, map);
                if near_it {
                    let lift = block(world, "lift", [5.1, -0.4, 9., 0.]);
                    world.insert(lift, Lift { by: Vec2::new(4., 0.), ..Lift::default() });
                } else {
                    let pool = world.spawn("pool");
                    let area = Pool { size: Vec2::new(20., 1.2), ..Pool::default() };
                    world.with(pool, Transform2::at(Vec2::new(15., -0.4))).with(pool, area);
                }
            })?;
            if !near_it {
                // With a pool there it swims.
                go(&mut play, 1., 0., false, 90);
                assert_eq!((left(&play), me(&play).doing), (3., Doing::Swim));
                continue;
            }
            falls(&mut play)?;
            assert!(left(&play) == 2. && (2.4..4.3).contains(&feet(&play).x), "{tile}: {:?}", feet(&play));
            play.check()?;
        }
        Ok(())
    }

    /// Two that meet in the same tick: nothing panics without the parts that a game may leave out.
    #[test]
    fn whoever_has_fallen_out_comes_back_at_once() -> Result<()> {
        let mut play = world(0., Platformer { lost: -5., ..Platformer::default() }, |world| {
            world.despawn(world.find("floor").unwrap());
            block(world, "ledge", [-1., -1., 1., 0.]);
        })?;
        go(&mut play, 1., 0., false, 90);
        play.step(60);
        near(feet(&play).x, 0., 0.05);
        assert!(body(&play).on_ground);
        Ok(())
    }

    #[test]
    fn off_an_enemy_it_bounces_as_high_as_wanted() -> Result<()> {
        let mut play = world(0., Platformer { air_jumps: 1, ..Platformer::default() }, |_| {})?;
        for height in [1., 2.5, 5.] {
            let hero = hero(&play);
            platformer::bounce(&mut play.game_mut().world, hero, height);
            let mut top = 0f32;
            for _ in 0..120 {
                play.step(1);
                top = top.max(feet(&play).y);
            }
            near(top, height, 0.08);
        }
        Ok(())
    }

    #[test]
    fn the_camera_looks_ahead_and_stays_calm_in_a_jump() -> Result<()> {
        let mut play = world(0., Platformer { height: 3., ..Platformer::default() }, |world| {
            let camera = world.spawn("camera");
            let look = Camera2 { follow: world.find("hero"), ..Camera2::new(10.) };
            world.with(camera, Transform2::default()).with(camera, look).with(camera, Watch::default());
        })?;
        let camera = |play: &Play<Demo>| {
            let world = &play.game().world;
            world.get::<Transform2>(world.find("camera").unwrap()).unwrap().position
        };
        play.step(60);
        let still = camera(&play);
        for _ in 0..45 {
            go(&mut play, 0., 0., true, 1);
            near(camera(&play).y, still.y, 0.05);
        }
        go(&mut play, 1., 0., false, 90);
        // Behind that it is by its own `smoothing`.
        assert!(camera(&play).x > feet(&play).x + 1.);
        // Higher than its calm it goes along.
        let hero = hero(&play);
        platformer::bounce(&mut play.game_mut().world, hero, 9.);
        play.step(35);
        assert!(camera(&play).y > still.y + 2.);
        Ok(())
    }

    /// A sheet with three clips shows everything with these.
    #[test]
    fn missing_clips_are_shown_by_others() -> Result<()> {
        let mut play = world(0., Platformer { dash: true, ..Platformer::default() }, |world| {
            let hero = world.find("hero").unwrap();
            let clips = ["idle", "run", "jump"].map(String::from).to_vec();
            world.with(hero, Sprite::new("sprites/hero/green.webp")).with(hero, SpriteAnimation::new("idle"));
            world.with(hero, Looks { clips, ..Looks::default() });
        })?;
        let clip = |play: &Play<Demo>| play.game().world.get::<SpriteAnimation>(hero(play)).unwrap().clip.clone();
        go(&mut play, 1., 0., false, 3);
        assert_eq!(clip(&play), "run");
        go(&mut play, 1., 0., false, 20);
        go(&mut play, -1., 0., false, 2);
        assert_eq!((me(&play).doing, clip(&play).as_str()), (Doing::Turn, "run"));
        go(&mut play, 0., 0., true, 35);
        assert_eq!((me(&play).doing, clip(&play).as_str()), (Doing::Fall, "jump"));
        play.step(60);
        assert_eq!(clip(&play), "idle");
        Ok(())
    }

    /// What stands in the level as letters is where its pictures are.
    #[test]
    fn the_level_is_wet_and_sharp_where_it_looks_so() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(2);
        let put = |play: &mut Play<Demo>, x: f32, y: f32| {
            let hero = hero(play);
            play.game_mut().world.get_mut::<Transform2>(hero).unwrap().position = Vec2::new(x, y);
            play.step(10);
            (me(play).doing, play.game().world.get::<Health>(hero).unwrap().lost)
        };
        assert_eq!(put(&mut play, 20., 2.), (Doing::Swim, 0.));
        play.hold("w");
        assert_eq!(put(&mut play, 30.5, 4.2), (Doing::Climb, 0.));
        play.release("w");
        assert_eq!(put(&mut play, 53., 4.6), (Doing::Hurt, 25.));
        Ok(())
    }

    /// Somebody plays the whole level: over the hill, through the water, past the slimes, up between the walls, over the
    /// spikes with a dash, and up with the lift.
    #[test]
    fn the_level_leads_to_its_door() -> Result<()> {
        let mut pilot = Pilot::new(Play::<Demo>::new(1)?, |game| game.won.is_some())?;
        pilot.go(59.5)?.ride("lift")?.go(75.)?;
        assert!(pilot.has_won(), "{}", pilot.trace());
        if let Ok(file) = std::env::var("PILOT") {
            std::fs::write(file, pilot.script("--seed 1", "won"))?;
        }
        pilot.play.check()
    }

    /// A pit without a bottom, a high step, spikes and somebody who walks to and fro. And it says where it came to when
    /// there is no way.
    #[test]
    fn the_pilot_finds_a_way_or_says_where_it_ended() -> Result<()> {
        for (high, wins) in [(2.5, true), (9., false)] {
            let play = world(0., Platformer { lost: -8., ..Platformer::default() }, |world| {
                world.despawn(world.find("floor").unwrap());
                block(world, "one", [-9., -1., 6., 0.]);
                block(world, "two", [10., -1., 40., 0.]);
                block(world, "step", [16., 0., 18., 2.5]);
                block(world, "end", [32., 0., 34., high]);
                let hero = world.find("hero").unwrap();
                world.insert(hero, Health::default());
                for x in [21.5, 22.5] {
                    let spikes = world.spawn("spikes");
                    world.with(spikes, Transform2::at(Vec2::new(x, 0.5))).with(spikes, Spikes::default());
                }
                let saw = world.spawn("saw");
                world.with(saw, Transform2::at(Vec2::new(26., 0.4))).with(saw, Body2::kinematic());
                world.with(saw, Spikes::default()).with(saw, Lift { by: Vec2::new(3., 0.), ..Lift::default() });
            })?;
            let mut pilot = Pilot::new(play, |_| false)?;
            let end = pilot.go(38.).map(|_| ());
            assert_eq!(end.is_ok(), wins, "{end:?}\n{}", pilot.trace());
            let game = pilot.play.game();
            assert_eq!(game.world.get::<Health>(hero(&pilot.play)).unwrap().lost, 0.);
            if let Err(fault) = end {
                let told = fault.to_string();
                assert!(told.contains("no way to go to 38") && told.contains("the best try ended at 31."), "{told}");
            }
        }
        Ok(())
    }
}
