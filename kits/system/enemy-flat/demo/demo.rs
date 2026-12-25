//! A meadow to run through, a dungeon to fight through and an arena with waves, with every enemy that
//! `foe/flat-platformer` and `foe/flat-dungeon` have.
use crate::kit::enemy_flat::{self, EnemyFlat};
use crate::kit::flat_top_down::{self, FlatTopDown};
use crate::kit::health::{self, Blow, Health, Hit};
use crate::kit::platformer::{self, Respawn};
use crate::kit::waves;
use agentengine_game::math::real;
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics2,
    pub scene: String,
    pub coins: u32,
    /// Ticks since the knight began to strike, and since the end.
    pub swing: Option<u32>,
    pub over: Option<u32>,
    pub paused: bool,
    /// What has happened so far, for the tests.
    pub events: Vec<enemy_flat::Event>,
    pub hits: Vec<Hit>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Run(platformer::Wish),
    Walk(flat_top_down::Wish),
    Strike,
    Again,
    /// Everything stands still, or goes on.
    Pause,
}

/// How long one strike of the knight takes, in ticks.
const SWING: u32 = 17;

impl Demo {
    fn at(&self, who: Entity) -> Vec2 {
        self.world.get::<Transform2>(who).map_or(Vec2::ZERO, |place| place.position)
    }
    fn named(&self, name: &str) -> Vec<Entity> {
        let all = self.world.all::<Transform2>().map(|(entity, _)| entity);
        all.filter(|entity| self.world.label(*entity).starts_with(name)).collect()
    }

    /// The knight strikes at all that is before it.
    fn strike(&mut self, hero: Entity, step: &mut Step<Command>) -> Vec<Hit> {
        let mut hits = Vec::new();
        let Some(ticks) = self.swing else { return hits };
        self.swing = (ticks < SWING).then_some(ticks + 1);
        let looks = self.world.get::<FlatTopDown>(hero).map_or(Vec2::RIGHT, |own| own.looks);
        let middle = self.at(hero) + Vec2::new(0., 0.35);
        if ticks == 1 {
            step.sound("swing", middle);
            let slash = self.world.spawn_unnamed();
            let degrees = real::atan2(looks.y.into(), looks.x.into()).to_degrees() as f32;
            let place = Transform2 { position: middle + looks * 0.75, degrees, ..Transform2::default() };
            let sprite = Sprite { image: "sprites/dungeon/things.webp".into(), layer: 3, ..Sprite::default() };
            self.world.with(slash, place).with(slash, sprite).with(slash, SpriteAnimation::new("slash"));
        }
        if ticks == 3 {
            for foe in self.world.having::<&EnemyFlat>() {
                let way = self.at(foe) + Vec2::new(0., 0.35) - middle;
                if way.length() > 1.7 || way.normalized().dot(looks) < 0.2 && way.length() > 0.5 {
                    continue;
                }
                let (at, push) = (middle + way * 0.7, way.normalized() * 7.);
                let blow = Blow {
                    to: Some(foe),
                    by: Some(hero),
                    harm: 12.,
                    at: Vec3::new(at.x, at.y, 0.),
                    push: Vec3::new(push.x, push.y, 0.),
                    ..Blow::default()
                };
                hits.push(health::hurt(&mut self.world, blow));
            }
        }
        // The sword goes around with it.
        let left = looks.x < 0.;
        if let Some(sword) = self.world.find("hero.weapon") {
            let turn = 80. - 190. * (ticks as f32 / 6.).min(1.);
            let turn = if ticks > 11 { turn * (1. - (ticks - 11) as f32 / 6.) } else { turn };
            if let Some(place) = self.world.get_mut::<Transform2>(sword) {
                place.degrees = (turn - 28.) * if left { -1. } else { 1. };
            }
        }
        hits
    }

    /// Hearts, coins, doors, the sword on its side and the end: what makes a game of it.
    fn rules(&mut self, hero: Entity, step: &mut Step<Command>) {
        let (share, is_down) = self.world.get::<Health>(hero).map_or((0., true), |own| (own.share(), own.is_down()));
        let hearts = self.named("life");
        let count = hearts.len() as f32;
        let names = if self.is_dungeon() { ["heart-full", "heart-empty"] } else { ["hud-heart", "hud-heart-empty"] };
        for (number, life) in hearts.into_iter().enumerate() {
            if let Some(sprite) = self.world.get_mut::<Sprite>(life) {
                let full = share * count > number as f32 + 0.01;
                sprite.frame = names[usize::from(!full)].into();
            }
        }
        let middle = self.at(hero) + Vec2::new(0., 0.6);
        for coin in self.named("coin") {
            let at = self.at(coin);
            if at.distance_to(middle) < 0.95 {
                self.world.despawn(coin);
                self.coins += 1;
                step.sound("coin", at);
            }
        }
        if let Some(text) = self.world.find("purse.count").and_then(|text| self.world.get_mut::<Text2>(text)) {
            text.text = self.coins.to_string();
        }
        // A door opens when nobody below it is left.
        for gate in self.named("gate").into_iter().filter(|gate| self.world.has::<Collider2>(*gate)).collect::<Vec<_>>()
        {
            let at = self.at(gate);
            let waits = self.world.having::<&EnemyFlat>().into_iter().any(|foe| self.at(foe).y < at.y);
            if !waits {
                self.world.remove::<Collider2>(gate);
                if let Some(animation) = self.world.get_mut::<SpriteAnimation>(gate) {
                    animation.restart("door-opens");
                }
                step.sound("door-open", at);
            }
        }
        let left = self.world.get::<FlatTopDown>(hero).is_some_and(|own| own.looks.x < 0.);
        if let Some(sword) = self.world.find("hero.weapon") {
            let rests = self.swing.is_none();
            if let Some(place) = self.world.get_mut::<Transform2>(sword) {
                place.position.x = if left { -0.42 } else { 0.42 };
                place.degrees = if rests { if left { 28. } else { -28. } } else { place.degrees };
            }
            if let Some(sprite) = self.world.get_mut::<Sprite>(sword) {
                (sprite.flip_x, sprite.visible) = (left, !is_down);
            }
        }
        let goal = self.world.find("door").or_else(|| self.world.find("chest"));
        let ends = goal.is_some_and(|goal| self.at(goal).distance_to(self.at(hero)) < 1.1);
        // In the meadow it comes back at the last flag by itself.
        let falls = is_down && self.is_dungeon();
        match &mut self.over {
            Some(ticks) => *ticks += 1,
            None if ends || falls => {
                self.over = Some(0);
                step.stinger(if ends { "won" } else { "lost" });
                if let Some(animation) =
                    goal.filter(|_| ends).and_then(|goal| self.world.get_mut::<SpriteAnimation>(goal))
                {
                    let clip = if animation.clip == "chest" { "chest-full" } else { "door" };
                    animation.restart(clip);
                }
            }
            None => {}
        }
    }
    fn is_dungeon(&self) -> bool {
        self.world.first::<FlatTopDown>().is_some()
    }

    fn again(&mut self, step: &mut Step<Command>) {
        let scene = self.scene.clone();
        if let Ok(new) = Self::new(&mut step.start(0, Some(&scene))) {
            *self = new;
            // They are put where they began, and do not fly there.
            self.world.entities().for_each(|one| step.cut(one));
        }
    }
}

impl Game for Demo {
    const NAME: &str = "enemy-flat";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "Everybody in the meadow".into();
        platformer::keys(&mut settings.bindings);
        flat_top_down::keys(&mut settings.bindings);
        settings.bindings.action("strike", ["j", "mouse left", "pad west"]).label("strike", "Strike");
        settings.bindings.action("again", ["r", "pad select"]).label("again", "Again");
        settings.bindings.action("pause", ["escape", "pad start"]).label("pause", "Pause");
    }
    fn new(start: &mut Start) -> Result<Self> {
        let scene = start.scene.clone().unwrap_or("system/enemy-flat".into());
        let world = if scene == "empty" { start.world() } else { start.load(&scene)? };
        let mut physics = Physics2::new();
        if world.first::<FlatTopDown>().is_some() {
            physics.gravity = Vec2::ZERO;
        }
        let (events, hits) = (Vec::new(), Vec::new());
        Ok(Self { world, physics, scene, coins: 0, swing: None, over: None, paused: false, events, hits })
    }
    /// For the tests.
    fn scenes() -> Vec<String> {
        vec!["empty".into()]
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.pressed("again") {
            send.push(Command::Again);
        }
        if input.pressed("pause") {
            send.push(Command::Pause);
        }
        if input.pressed("strike") {
            send.push(Command::Strike);
        }
        send.extend(platformer::Wish::read(&self.world, input).map(Command::Run));
        send.extend(flat_top_down::Wish::read(&self.world, input).map(Command::Walk));
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Run(wish) if self.over.is_none() => wish.give(&mut self.world),
                Command::Walk(wish) if self.over.is_none() => wish.give(&mut self.world),
                Command::Strike if self.swing.is_none() && self.over.is_none() => self.swing = Some(0),
                Command::Again => return self.again(step),
                Command::Pause => self.paused = !self.paused,
                _ => {}
            }
        }
        if self.paused {
            return;
        }
        if self.over.is_some_and(|ticks| ticks > 200) {
            return self.again(step);
        }
        let ran = platformer::step(&mut self.world, step);
        platformer::show(&mut self.world, step, &ran);
        let walked = flat_top_down::step(&mut self.world, step);
        flat_top_down::show(&mut self.world, step, &walked);
        let news = waves::step(&mut self.world, step);
        if news.contains(&waves::Event::Won) {
            self.over = Some(0);
            step.stinger("won");
        }
        for _ in news.iter().filter(|event| matches!(event, waves::Event::Over { .. })) {
            // Some breath after each wave.
            let hero = self.world.find("hero").and_then(|hero| self.world.get_mut::<Health>(hero));
            hero.map(|own| own.heal(40.));
        }
        let told = enemy_flat::step(&mut self.world, step, &self.physics);
        for who in told.stomped() {
            platformer::bounce(&mut self.world, who, 2.2);
        }
        step.physics2(&mut self.world, &mut self.physics);
        if ran.has(platformer::What::Respawn) {
            self.world.each::<(&Respawn, &mut SpriteAnimation)>(|_, (flag, animation)| {
                animation.play(if flag.on { "flag-green" } else { "flag-red" });
            });
        }
        let mut hits = told.hits.clone();
        let hero = self.world.find("hero");
        if let Some(hero) = hero {
            hits.extend(self.strike(hero, step));
        }
        hits.extend(health::step(&mut self.world));
        platformer::knock(&mut self.world, &hits);
        flat_top_down::knock(&mut self.world, &hits);
        enemy_flat::knock(&mut self.world, &hits);
        enemy_flat::show(&mut self.world, step, &told);
        for hit in hits.iter().filter(|hit| hit.is_hurt()) {
            step.sound(if hit.blow.to == hero { "hit-heavy" } else { "hit" }, hit.blow.at);
        }
        if let Some(hero) = hero {
            self.rules(hero, step);
        }
        self.events.extend(&told.events);
        self.hits.extend(hits);
        step.heat(enemy_flat::heat(&self.world));
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn draw(&self, frame: &mut Frame) {
        enemy_flat::draw(&self.world, frame);
        waves::draw(&self.world, frame);
        if self.paused {
            frame.title("Pause", "Escape to go on, R to begin again");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::enemy_flat::{Does, Doing, EnemyShot, Shot, Shunned, What};
    use crate::kit::health::Outcome;
    use crate::kit::waves::Waves;
    use agentengine_game::physics::{Body2, BodyKind};

    /// A world with ground whose top is at 0, from -10 to 10, and what the test adds.
    fn world<R>(add: impl FnOnce(&mut World) -> R) -> Result<(Play<Demo>, R)> {
        let mut play = Play::<Demo>::scene(1, "empty")?;
        let world = &mut play.game_mut().world;
        block(world, [-10., -1., 10., 0.]);
        let added = add(world);
        Ok((play, added))
    }
    /// From its left and lower to its right and upper side.
    fn block(world: &mut World, [left, low, right, high]: [f32; 4]) {
        let block = world.spawn("block");
        world.with(block, Transform2::at(Vec2::new((left + right) / 2., (low + high) / 2.)));
        world.with(block, Collider2::rect(Vec2::new(right - left, high - low)));
    }
    fn foe(world: &mut World, name: &str, at: Vec2, own: EnemyFlat) -> Entity {
        let foe = world.spawn(name);
        world.with(foe, Transform2::at(at)).with(foe, Health { most: 10., team: "foes".into(), ..Health::default() });
        world.with(foe, Character2 { gravity: Some(40.), ..Character2::default() }).with(foe, own);
        world.with(foe, Collider2 { friction: 0., ..Collider2::rect(Vec2::new(0.8, 0.6)).at(Vec2::new(0., 0.3)) });
        foe
    }
    /// Somebody who only stands there.
    fn hero(world: &mut World, at: Vec2) -> Entity {
        let hero = world.spawn("somebody");
        world.with(hero, Transform2::at(at)).with(hero, Health { mercy: 60, team: "us".into(), ..Health::default() });
        world.with(hero, Character2 { gravity: Some(40.), ..Character2::default() });
        world.with(hero, Collider2 { friction: 0., ..Collider2::capsule(0.35, 1.3).at(Vec2::new(0., 0.65)) });
        hero
    }
    /// The same world seen from above.
    fn from_above(play: &mut Play<Demo>) {
        play.game_mut().physics.gravity = Vec2::ZERO;
        play.game_mut().world.each::<&mut Character2>(|_, body| (body.top_down, body.gravity) = (true, None));
    }
    fn at(play: &Play<Demo>, who: Entity) -> Vec2 {
        play.game().at(who)
    }
    fn does(does: Does) -> EnemyFlat {
        EnemyFlat { does, ..EnemyFlat::default() }
    }
    fn lost(game: &Demo, who: Entity) -> f32 {
        game.world.get::<Health>(who).map_or(-1., |own| own.lost)
    }
    fn count(game: &Demo, what: What) -> usize {
        game.events.iter().filter(|event| event.what == what).count()
    }

    /// Those of `foe/flat-pixel` have their own colours in the dark too, and a light line around them. By day the darker
    /// body does it before a bright sky.
    #[test]
    fn the_pixel_ones_are_seen_in_front_of_everything() -> Result<()> {
        type Color = [f64; 3];
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/flat/pixel-platformer/assets");
        let read = |file: &str| std::fs::read_to_string(format!("{folder}/{file}")).unwrap();
        let picture = |name: &str| image::open(format!("{folder}/sprites/pixel/{name}.webp")).unwrap().into_rgba8();
        let mean = |all: &[[u8; 4]]| -> Color {
            let sum = |i: usize| all.iter().map(|pixel| f64::from(pixel[i]) / 255.).sum::<f64>();
            std::array::from_fn(|i| sum(i) / all.len() as f64)
        };
        let bright = |color: Color| {
            let linear = color.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
            0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
        };
        let contrast = |a: Color, b: Color| {
            let (a, b) = (bright(a), bright(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        // The backgrounds, in squares of a cell: jungle, then the sky and the sea. And bricks in the light of the moon.
        let squares = |name: &str, [left, top, wide, high]: [u32; 4]| {
            let from = picture(name);
            let cells = (0..high / 16).flat_map(|y| (0..wide / 16).map(move |x| (left + x * 16, top + y * 16)));
            let seen = cells.map(|(x, y)| {
                let pixels = (0..256).map(|i| from.get_pixel(x + i % 16, y + i / 16).0).filter(|pixel| pixel[3] > 0);
                pixels.collect::<Vec<_>>()
            });
            seen.filter(|pixels| pixels.len() > 200).map(|pixels| mean(&pixels)).collect::<Vec<_>>()
        };
        let bricks = squares("tiles", [160, 176, 16, 16])[0];
        let by_moonlight = [bricks[0] * 0.31, bricks[1] * 0.35, bricks[2] * 0.55];
        let night =
            [squares("night", [0, 0, 176, 240]), squares("night", [0, 241, 384, 200]), vec![by_moonlight]].concat();
        let day = [squares("back", [0, 200, 176, 240]), squares("back", [0, 0, 384, 200]), vec![bricks]].concat();
        for name in ["opossum", "frog", "eagle"] {
            assert!(read(&format!("prefabs/pixel/{name}.toml")).contains("lighting = \"unlit\""), "{name}");
            let sheet: toml::Table = read(&format!("sprites/pixel/{name}.toml")).parse().unwrap();
            let picture = picture(name);
            let (mut line, mut body) = (Vec::new(), Vec::new());
            for (_, place) in sheet["frames"].as_table().unwrap().iter().filter(|(name, _)| !name.starts_with("puff")) {
                let [x, y, wide, high] = std::array::from_fn(|i| place[i].as_integer().unwrap());
                let at = |u: i64, v: i64| {
                    let is_in = (0..wide).contains(&u) && (0..high).contains(&v);
                    let pixel = is_in.then(|| picture.get_pixel((x + u) as u32, (y + v) as u32).0);
                    pixel.filter(|pixel| pixel[3] > 0)
                };
                for (u, v) in (0..wide * high).map(|i| (i % wide, i / wide)) {
                    let Some(pixel) = at(u, v) else { continue };
                    let is_line = [(1, 0), (-1, 0), (0, -1)].iter().any(|(a, b)| at(u + a, v + b).is_none());
                    if is_line { &mut line } else { &mut body }.push(pixel);
                }
            }
            let (line, body) = (mean(&line), mean(&body));
            let by_night = night.iter().map(|behind| contrast(line, *behind)).fold(f64::MAX, f64::min);
            let by_day = day.iter().map(|behind| contrast(line, *behind).max(contrast(body, *behind)));
            assert!(by_night > 2.5, "the {name} by night: {by_night:.2}");
            assert!(by_day.fold(f64::MAX, f64::min) > 1.5, "the {name} by day");
        }
        Ok(())
    }

    #[test]
    fn who_walks_turns_at_edges_and_walls() -> Result<()> {
        let (mut play, walker) = world(|world| {
            block(world, [4., 0., 5., 2.]);
            foe(world, "walker", Vec2::new(0., 0.1), does(Does::Walks))
        })?;
        let mut ends = (f32::MAX, f32::MIN);
        for _ in 0..1500 {
            play.step(1);
            let x = at(&play, walker).x;
            ends = (ends.0.min(x), ends.1.max(x));
        }
        assert!(ends.0 > -10. && ends.0 < -9., "it goes as far as {}", ends.0);
        assert!(ends.1 > 3. && ends.1 < 4., "and to {}", ends.1);
        Ok(())
    }

    /// Also when the scene gives him no layer.
    #[test]
    fn who_is_in_the_way_is_hurt_and_does_not_stop_it() -> Result<()> {
        let (mut play, (walker, one)) = world(|world| {
            let walker = foe(world, "walker", Vec2::new(-4., 0.1), does(Does::Walks));
            let body = world.get_mut::<Collider2>(walker).unwrap();
            (body.layers, body.hits) = ("foe".into(), "!hero".into());
            (walker, hero(world, Vec2::new(0., 0.1)))
        })?;
        let mut far = f32::MIN;
        for _ in 0..900 {
            play.step(1);
            far = far.max(at(&play, walker).x);
        }
        assert!(lost(play.game(), one) > 0., "it hurts whom it touches");
        assert!(far > 2., "and goes on: {far}");
        assert!(at(&play, one).x.abs() < 1., "without pushing him: {}", at(&play, one).x);
        Ok(())
    }

    #[test]
    fn a_jump_on_it_ends_it_and_spikes_do_not() -> Result<()> {
        for (stomp, dies) in [(1000., true), (0., false)] {
            let (mut play, (slime, one)) = world(|world| {
                let own = EnemyFlat { speed: 0., stomp, ..does(Does::Walks) };
                (foe(world, "slime", Vec2::new(0., 0.1), own), hero(world, Vec2::new(0., 3.)))
            })?;
            let mut top = 0.;
            for _ in 0..60 {
                play.step(1);
                top = f32::max(top, if count(play.game(), What::Stomped) > 0 { at(&play, one).y } else { 0. });
            }
            assert_eq!(count(play.game(), What::Stomped) > 0, dies);
            assert_eq!(lost(play.game(), one) == 0., dies, "the one who jumped has lost {}", lost(play.game(), one));
            assert!(!dies || top > 1.5, "it goes up again to {top}");
            play.step(60);
            assert_eq!(play.game().world.contains(slime), !dies);
        }
        Ok(())
    }

    /// What charges can be seen before it comes, and a wall ends it.
    #[test]
    fn a_charge_warns_runs_and_is_stunned_by_a_wall() -> Result<()> {
        let (mut play, (mouse, one)) = world(|world| {
            block(world, [7., 0., 8., 2.]);
            (foe(world, "mouse", Vec2::new(0., 0.1), does(Does::Charges)), hero(world, Vec2::new(4., 0.1)))
        })?;
        play.until(200, |game| count(game, What::Warns) > 0)?;
        let warned = play.tick().0;
        // It jumps up in time.
        play.until(200, |game| count(game, What::Acts) > 0)?;
        assert!(play.tick().0 - warned >= 28, "only {} ticks to see it", play.tick().0 - warned);
        play.game_mut().world.despawn(one);
        play.until(200, |game| count(game, What::Bumps) > 0)?;
        assert!(at(&play, mouse).x > 5.5);
        play.step(20);
        assert_eq!(play.game().world.get::<EnemyFlat>(mouse).unwrap().doing, Doing::Rests);
        Ok(())
    }

    #[test]
    fn a_shell_slides_and_knocks_over_others() -> Result<()> {
        let (mut play, (others, one)) = world(|world| {
            block(world, [8., 0., 9., 2.]);
            let stands = EnemyFlat { speed: 0., ..does(Does::Walks) };
            foe(world, "snail", Vec2::new(0., 0.1), EnemyFlat { shell: true, ..stands.clone() });
            let others = [3., 5.].map(|x| foe(world, "slime", Vec2::new(x, 0.1), stands.clone()));
            (others, hero(world, Vec2::new(-0.3, 2.)))
        })?;
        play.until(60, |game| count(game, What::Stomped) == 1)?;
        // It comes down beside it, and walks against it.
        play.step(4);
        play.game_mut().world.get_mut::<Transform2>(one).unwrap().position = Vec2::new(-2., 0.1);
        play.game_mut().world.get_mut::<Character2>(one).unwrap().velocity = Vec2::ZERO;
        play.step(20);
        play.game_mut().world.get_mut::<Character2>(one).unwrap().walk = Vec2::new(3., 0.);
        play.until(90, |game| count(game, What::Kicked) > 0)?;
        play.game_mut().world.get_mut::<Character2>(one).unwrap().walk = Vec2::ZERO;
        play.step(150);
        assert!(others.iter().all(|other| !play.game().world.contains(*other)));
        assert!(lost(play.game(), one) > 0., "and it comes back from the wall");
        Ok(())
    }

    #[test]
    fn who_hops_stays_on_its_ledge() -> Result<()> {
        let (mut play, frog) = world(|world| foe(world, "frog", Vec2::new(8., 0.1), does(Does::Hops)))?;
        let mut hops = 0;
        for _ in 0..3000 {
            play.step(1);
            hops = hops.max(count(play.game(), What::Acts));
            assert!(at(&play, frog).y > -0.1, "it has fallen at tick {}", play.tick().0);
        }
        assert!(hops > 12, "only {hops} hops");
        Ok(())
    }

    /// As the sheets of `flat/town` have them.
    /// None of them wanders off through the level while it sees nobody, from the side and from above.
    #[test]
    fn whoever_has_a_range_keeps_to_it() -> Result<()> {
        let all = [Does::Walks, Does::Charges, Does::Hops, Does::Waves, Does::Swoops, Does::Shoots, Does::Hunts];
        for (does, above) in all.into_iter().flat_map(|does| [(does, false), (does, true)]) {
            for edges in [true, false] {
                let own = EnemyFlat { does, edges, range: 2., ..EnemyFlat::default() };
                let (mut play, one) = world(|world| foe(world, "one", Vec2::new(1., 0.1), own))?;
                if above {
                    from_above(&mut play);
                }
                let (mut far, mut way, mut last) = (0_f64, 0., at(&play, one));
                for _ in 0..1800 {
                    play.step(1);
                    let now = at(&play, one);
                    far = far.max((now - Vec2::new(1., 0.1)).length());
                    way += (now - last).length();
                    last = now;
                }
                assert!(far < 2.7, "{does:?} (above: {above}, edges: {edges}) goes {far} from where it began");
                let goes = matches!(does, Does::Walks | Does::Charges | Does::Hops | Does::Waves);
                assert!(way > 4. || !goes, "{does:?} (above: {above}, edges: {edges}) only stands there: {way}");
            }
        }
        Ok(())
    }

    #[test]
    fn a_sheet_with_sides_shows_the_side_to_which_it_looks() -> Result<()> {
        let (mut play, who) = world(|world| {
            let who = foe(world, "racoon", Vec2::ZERO, does(Does::Hunts));
            world.with(who, Sprite::default()).with(who, SpriteAnimation::new("idle-down"));
            hero(world, Vec2::new(0., 5.));
            who
        })?;
        from_above(&mut play);
        let clip = |play: &Play<Demo>| play.game().world.get::<SpriteAnimation>(who).unwrap().clip.clone();
        play.step(60);
        assert_eq!(clip(&play), "walk-up");
        Ok(())
    }

    /// Islands from -3 to 3, one above the other, and at both sides what kills: nothing at all, spikes one cell deep,
    /// spikes on the ground, those of a tile map, water, or a thin ledge. Every kind of foe is there for a minute, alone
    /// and with somebody on the other side whom it wants to reach.
    #[test]
    fn nobody_kills_himself_in_a_minute() -> Result<()> {
        use crate::kit::platformer::{Pool, Spikes};
        const ALL: [Does; 6] = [Does::Walks, Does::Charges, Does::Hops, Does::Shoots, Does::Bites, Does::Hunts];
        const BESIDE: [&str; 6] = ["pit", "low spikes", "spikes", "tiles", "pool", "ledge"];
        struct One {
            foe: Entity,
            what: String,
            base: f32,
            half: f32,
            goes: bool,
            /// The height of what kills, from 3 to 8 at both sides.
            kills: Option<f32>,
            way: f64,
            last: Vec2,
        }
        for lured in [false, true] {
            let (mut play, mut all) = world(|world| {
                let mut all = Vec::new();
                for (does, wide) in ALL.into_iter().flat_map(|does| [(does, 0.8), (does, 1.3)]) {
                    for beside in BESIDE {
                        let base = 40. * (all.len() + 1) as f32;
                        let low = if beside == "ledge" { -0.4 } else { -4. };
                        block(world, [-3., base + low, 3., base]);
                        let kills = match beside {
                            "low spikes" => Some((-1., -0.4)),
                            "spikes" | "tiles" => Some((0., 0.6)),
                            "pool" => Some((-1.1, -0.1)),
                            _ => None,
                        };
                        for left in [-8_f32, 3.] {
                            let Some((floor, high)) = kills else { continue };
                            block(world, [left, base - 4., left + 5., base + floor]);
                            let size = Vec2::new(5., high - floor);
                            let area = world.spawn("area");
                            let at = Transform2::at(Vec2::new(left + 2.5, base + (floor + high) * 0.5));
                            if beside == "tiles" {
                                let mut map = Tilemap::new("sprites/pixel/tiles.webp");
                                map.fill(0, [left as i32, base as i32, 5, 1], "spikes");
                                world.with(area, Transform2::default()).with(area, map);
                            } else if beside == "pool" {
                                world.with(area, at).with(area, Pool { size, ..Pool::default() });
                            } else {
                                world.with(area, at).with(area, Spikes { size, ..Spikes::default() });
                            }
                        }
                        let last = Vec2::new(0.3, base + 0.1);
                        let own = EnemyFlat { does, sight: 9., ..EnemyFlat::default() };
                        let foe = foe(world, "one", last, own);
                        let body = world.get_mut::<Collider2>(foe).unwrap();
                        body.shape = agentengine_game::physics::Shape2::Box { size: Vec2::new(wide, 0.6) };
                        (body.layers, body.hits) = ("foe".into(), "!hero".into());
                        if lured {
                            block(world, [8., base - 1., 9., base]);
                            hero(world, Vec2::new(8.5, base + 0.1));
                        }
                        all.push(One {
                            foe,
                            what: format!("{does:?}, {wide} wide, beside {beside}, lured: {lured}"),
                            base,
                            half: wide * 0.5,
                            goes: matches!(does, Does::Walks | Does::Charges | Does::Hops),
                            kills: kills.map(|(_, high)| high),
                            way: 0.,
                            last,
                        });
                    }
                }
                all
            })?;
            for tick in 0..3600 {
                play.step(1);
                for one in &mut all {
                    let now = at(&play, one.foe);
                    one.way += (now - one.last).length();
                    one.last = now;
                    let high = now.y - one.base;
                    assert!(high > -0.3, "it has fallen: {}, tick {tick}, at {}, {high}", one.what, now.x);
                    let beside = now.x.abs() + one.half > 3.02;
                    let is_in = beside && one.kills.is_some_and(|top| high < top);
                    assert!(!is_in, "it is in what kills: {}, tick {tick}, at {}, {high}", one.what, now.x);
                }
            }
            for one in all.iter().filter(|one| one.goes && !lured) {
                assert!(one.way > 5., "it only stands there: {}, {}", one.what, one.way);
            }
        }
        Ok(())
    }

    /// Whoever comes back at a checkpoint is left alone until he has gone a step, and whoever was after him goes home.
    #[test]
    fn who_comes_back_is_left_alone() -> Result<()> {
        for does in [Does::Walks, Does::Charges, Does::Hops, Does::Shoots, Does::Swoops, Does::Hunts] {
            let own = EnemyFlat { range: 3., touch: Some(true), ..EnemyFlat { does, ..EnemyFlat::default() } };
            let (mut play, (foe, one)) = world(|world| {
                let high = if does == Does::Swoops { 3. } else { 0.1 };
                let foe = foe(world, "one", Vec2::new(2., high), own);
                let body = world.get_mut::<Collider2>(foe).unwrap();
                (body.layers, body.hits) = ("foe".into(), "!hero".into());
                (foe, hero(world, Vec2::new(0., 0.1)))
            })?;
            play.until(1800, |game| lost(game, one) > 0.)?;
            let health = |play: &mut Play<Demo>, lost: f32| {
                let own = play.game_mut().world.get_mut::<Health>(one).unwrap();
                (own.lost, own.safe) = (lost, 0);
            };
            health(&mut play, 100.);
            play.step(30);
            health(&mut play, 0.);
            for _ in 0..1200 {
                play.step(1);
                assert_eq!(lost(play.game(), one), 0., "{does:?} hurts him at tick {}", play.tick().0);
            }
            assert!((at(&play, foe).x - 2.).abs() < 4., "{does:?} is home again: {:?}", at(&play, foe));
            // Then he goes on, and so do they.
            play.game_mut().world.get_mut::<Transform2>(one).unwrap().position.x = 1.6;
            play.until(1800, |game| lost(game, one) > 0.)?;
        }
        Ok(())
    }

    /// Far from its own place it gives up, and is home soon.
    #[test]
    fn who_goes_too_far_gives_up() -> Result<()> {
        for (does, above) in [(Does::Hunts, true), (Does::Swoops, false)] {
            let own = EnemyFlat { does, sight: 4., leash: 5., range: 1., ..EnemyFlat::default() };
            let (mut play, (foe, one)) =
                world(|world| (foe(world, "one", Vec2::new(-6., 2.5), own), hero(world, Vec2::new(-4., 0.1))))?;
            if above {
                from_above(&mut play);
            }
            // He runs away with it behind him.
            for _ in 0..420 {
                play.step(1);
                let place = play.game_mut().world.get_mut::<Transform2>(one).unwrap();
                place.position.x = (place.position.x + 0.05).min(9.);
            }
            let mut far = 0_f64;
            for _ in 0..600 {
                play.step(1);
                far = far.max(at(&play, foe).x.into());
            }
            assert!(far < 3., "{does:?} has followed him to {far}");
            let home = Vec2::new(-6., 2.5);
            assert!(at(&play, foe).distance_to(home) < 2.5, "{does:?} is at {:?}", at(&play, foe));
        }
        Ok(())
    }

    /// A pool in the ground: who cannot swim turns back at its shore, and who hops does not hop into it.
    #[test]
    fn nobody_goes_where_it_is_wet() -> Result<()> {
        for how in [Does::Walks, Does::Hops] {
            let (mut play, who) = world(|world| {
                let pool = world.spawn("pool");
                world.with(pool, Transform2::at(Vec2::new(4., 0.5)));
                world.with(pool, Shunned { size: Vec2::new(3., 1.), ..Shunned::default() });
                foe(world, "somebody", Vec2::new(0., 0.1), does(how))
            })?;
            let mut far = f32::MIN;
            for _ in 0..2400 {
                play.step(1);
                far = far.max(at(&play, who).x);
            }
            assert!((1.0..2.5).contains(&far), "{how:?} goes as far as {far}");
        }
        Ok(())
    }

    /// Somebody waits at the edge for a lift, and nobody who walks comes near him.
    #[test]
    fn nobody_goes_where_people_wait_for_a_lift() -> Result<()> {
        use crate::kit::platformer::Lift;
        for (how, by) in [(Does::Walks, [6., 0.]), (Does::Hops, [0., 5.]), (Does::Walks, [0., 5.])] {
            let (mut play, (who, waits)) = world(|world| {
                let lift = world.spawn("lift");
                world.with(lift, Transform2::at(Vec2::new(11., -0.2))).with(lift, Collider2::rect(Vec2::new(2., 0.4)));
                world.with(lift, Lift { by: Vec2::new(by[0], by[1]), ..Lift::default() });
                (foe(world, "somebody", Vec2::new(0., 0.1), does(how)), hero(world, Vec2::new(9.5, 0.1)))
            })?;
            let mut far = f32::MIN;
            for _ in 0..2400 {
                play.step(1);
                far = far.max(at(&play, who).x);
            }
            assert!((5.0..8.0).contains(&far), "{how:?} goes as far as {far}");
            assert_eq!(lost(play.game(), waits), 0.);
        }
        Ok(())
    }

    #[test]
    fn who_swoops_comes_down_and_goes_back() -> Result<()> {
        let (mut play, (wasp, one)) = world(|world| {
            (foe(world, "wasp", Vec2::new(0., 5.), does(Does::Swoops)), hero(world, Vec2::new(2., 0.1)))
        })?;
        play.until(400, |game| lost(game, one) > 0.)?;
        play.game_mut().world.despawn(one);
        play.step(400);
        assert!(at(&play, wasp).distance_to(Vec2::new(0., 5.)) < 2.5, "it is at {:?}", at(&play, wasp));
        Ok(())
    }

    #[test]
    fn a_block_falls_on_who_is_below_and_climbs_back() -> Result<()> {
        let (mut play, (crusher, one)) = world(|world| {
            let crusher = world.spawn("crusher");
            world.with(crusher, Transform2::at(Vec2::new(0., 5.))).with(crusher, Health::new(100., "foes"));
            world.with(crusher, Collider2::rect(Vec2::ONE)).with(crusher, does(Does::Falls));
            world.with(crusher, Body2 { kind: BodyKind::Kinematic, ..Body2::default() });
            (crusher, hero(world, Vec2::new(5., 0.1)))
        })?;
        play.step(100);
        assert_eq!(count(play.game(), What::Warns), 0);
        play.game_mut().world.get_mut::<Character2>(one).unwrap().walk = Vec2::new(-1., 0.);
        play.until(400, |game| count(game, What::Acts) > 0)?;
        play.until(60, |game| count(game, What::Bumps) > 0)?;
        let low = at(&play, crusher).y;
        assert!(low < 2., "it lies at {low}");
        play.game_mut().world.despawn(one);
        play.step(400);
        assert_eq!(at(&play, crusher), Vec2::new(0., 5.));
        Ok(())
    }

    /// Straight, and in a curve over a wall.
    #[test]
    fn shots_hit_who_stands_there() -> Result<()> {
        for gravity in [0., 20.] {
            let (mut play, one) = world(|world| {
                let shot = Shot { gravity, ..Shot::default() };
                foe(world, "cannon", Vec2::new(-3., 0.1), EnemyFlat { speed: 0., shot, ..does(Does::Shoots) });
                hero(world, Vec2::new(3., 0.1))
            })?;
            play.until(300, |game| lost(game, one) > 0.)?;
            assert_eq!(lost(play.game(), one), 15.);
            play.game_mut().world.despawn(one);
            play.step(400);
            assert!(play.game().world.first::<EnemyShot>().is_none());
        }
        Ok(())
    }

    /// An arrow of the player hits enemies, and not the player.
    #[test]
    fn a_shot_of_a_team_hits_all_others() -> Result<()> {
        let (mut play, (slime, one)) = world(|world| {
            let slime = foe(world, "slime", Vec2::new(3., 0.1), EnemyFlat { speed: 0., ..EnemyFlat::default() });
            let one = hero(world, Vec2::new(-3., 0.1));
            let arrow = world.spawn("arrow");
            let velocity = Vec2::new(12., 0.);
            let shot = EnemyShot { velocity, harm: 4., team: "us".into(), by: Some(one), ..EnemyShot::default() };
            world.with(arrow, Transform2::at(Vec2::new(-4., 0.4))).with(arrow, shot);
            (slime, one)
        })?;
        play.step(60);
        assert_eq!((lost(play.game(), slime), lost(play.game(), one)), (4., 0.));
        assert!(play.game().world.first::<EnemyShot>().is_none());
        Ok(())
    }

    /// From above: around a wall, only two at once, and with a warning before each strike.
    #[test]
    fn hunters_find_their_way_and_take_turns() -> Result<()> {
        let (mut play, one) = world(|world| {
            for (number, y) in [2., 3., 4., 5., 6.].into_iter().enumerate() {
                foe(world, &format!("goblin-{number}"), Vec2::new(-5., y), does(Does::Hunts));
            }
            let one = hero(world, Vec2::new(-1., 4.));
            world.get_mut::<Health>(one).unwrap().most = 10000.;
            one
        })?;
        from_above(&mut play);
        play.step(20);
        block(&mut play.game_mut().world, [1., 1.5, 1.4, 7.]);
        play.game_mut().world.get_mut::<Transform2>(one).unwrap().position = Vec2::new(-1., 8.2);
        play.step(10);
        for (walk, ticks) in [(Vec2::new(3., 0.), 70), (Vec2::new(0., -3.), 80), (Vec2::ZERO, 900)] {
            play.game_mut().world.get_mut::<Character2>(one).unwrap().walk = walk;
            for _ in 0..ticks {
                play.step(1);
                let busy = |own: &EnemyFlat| matches!(own.doing, Doing::Warns | Doing::Acts);
                let all = play.game().world.all::<EnemyFlat>().filter(|(_, own)| busy(own)).count();
                assert!(all <= 2, "{all} at once");
            }
        }
        let blows = play.game().hits.iter().filter(|hit| hit.blow.to == Some(one)).count();
        assert!(blows >= 5, "only {blows} blows behind the wall");
        Ok(())
    }

    /// Whoever is struck again and again strikes back nevertheless.
    #[test]
    fn quick_strikes_do_not_hold_anybody_for_ever() -> Result<()> {
        let (mut play, (orc, one)) = world(|world| {
            let orc = foe(world, "orc", Vec2::new(0., 3.), does(Does::Hunts));
            world.get_mut::<Health>(orc).unwrap().most = 100000.;
            (orc, hero(world, Vec2::new(1.2, 3.)))
        })?;
        from_above(&mut play);
        for _ in 0..40 {
            play.step(15);
            let blow = Blow { to: Some(orc), by: Some(one), harm: 5., ..Blow::default() };
            health::hurt(&mut play.game_mut().world, blow);
        }
        assert!(lost(play.game(), one) > 0., "it never came to a strike in ten seconds");
        Ok(())
    }

    #[test]
    fn both_scenes_run_and_nobody_falls_out_of_them() -> Result<()> {
        for scene in ["system/enemy-flat", "system/enemy-flat-dungeon"] {
            let mut play = Play::<Demo>::scene(1, scene)?;
            let before = play.game().world.all::<EnemyFlat>().count();
            assert!(before > 9, "{before} enemies in {scene}");
            play.step(1800);
            // Whoever is pushed onto the head of one ends it.
            let died = play
                .game()
                .hits
                .iter()
                .filter(|hit| hit.outcome == Outcome::Died && hit.blow.by == play.game().world.find("hero"));
            assert_eq!(play.game().world.all::<EnemyFlat>().count() + died.count(), before);
            assert!(play.game().world.all::<EnemyFlat>().all(|(foe, _)| at(&play, foe).y > 0.));
        }
        Ok(())
    }

    /// Waves of enemies in a flat world, from the first to the last.
    #[test]
    fn an_arena_is_won_after_its_last_wave() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, "system/enemy-flat-arena")?;
        play.step(1);
        let hero = play.game().world.find("hero").expect("somebody is there");
        play.game_mut().world.get_mut::<Health>(hero).expect("it can be hurt").most = 1e6;
        let (mut most, mut felled) = (0, 0);
        while play.game().over.is_none() {
            play.step(20);
            assert!(play.tick().0 < 60 * 120, "it does not end: {:?}", play.game().world.first::<Waves>());
            let world = &mut play.game_mut().world;
            let here: Vec<Entity> = world.first::<Waves>().map(|(_, own)| own.now.here.clone()).unwrap_or_default();
            most = most.max(here.len());
            // Somebody ends the first of them, twice in a second.
            if let Some(foe) = here.first() {
                felled += 1;
                health::hurt(world, Blow { to: Some(*foe), by: Some(hero), harm: 1e6, ..Blow::default() });
            }
        }
        assert!(most <= 7 && felled >= 5 + 7 + 8 + 6, "{most} at once, {felled} fell");
        Ok(())
    }
}
