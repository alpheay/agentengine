//! Physics in the plane. Most of its source is that of space, so this looks at what is different
//! and once at everything together.
#![cfg(feature = "flat")]
use agentengine_core::Vec2;
use agentengine_physics::{
    Axis2, Body2, Character2, Collider2, Event2, Filter2, Joint2, JointKind2, Motor, Physics2, Piece2, Shape2, types,
};
use agentengine_reflect::{Reader, Reflect, find, load_with, save, state_hash};
use agentengine_world::{Entity, Transform2, Types, World};
use std::sync::Arc;

#[derive(Clone, Reflect)]
struct Game {
    world: World,
    physics: Physics2,
    tick: u32,
}

fn at(x: f32, y: f32) -> Transform2 {
    Transform2::at(Vec2::new(x, y))
}
fn near(a: f32, b: f32, tolerance: f32) {
    assert!((a - b).abs() <= tolerance, "{a} is not {b} (within {tolerance})");
}

impl Game {
    fn new(unit: f32) -> Self {
        let mut game = Self { world: World::new(), physics: Physics2::with_unit(unit), tick: 0 };
        game.add("floor", at(0., -0.5 * unit), None, Collider2::rect(Vec2::new(60. * unit, unit)));
        game
    }
    fn add(&mut self, name: &str, place: Transform2, body: Option<Body2>, collider: Collider2) -> Entity {
        let entity = self.world.spawn(name);
        self.world.with(entity, place).with(entity, collider);
        if let Some(body) = body {
            self.world.insert(entity, body);
        }
        entity
    }
    fn ball(&mut self, x: f32, y: f32, radius: f32) -> Entity {
        self.add("ball", at(x, y), Some(Body2::dynamic()), Collider2::ball(radius))
    }
    fn hero(&mut self, x: f32, y: f32) -> Entity {
        let hero = self.world.spawn("hero");
        self.world.with(hero, at(x, y)).with(hero, Character2::with_unit(self.physics.unit));
        hero
    }
    fn run(&mut self, steps: usize) {
        for _ in 0..steps {
            self.physics.step(&mut self.world);
            assert_eq!(self.physics.problems(), []);
        }
    }
    fn place(&self, entity: Entity) -> Vec2 {
        self.world.get::<Transform2>(entity).unwrap().position
    }
    fn character(&mut self, hero: Entity) -> &mut Character2 {
        self.world.get_mut(hero).unwrap()
    }
}

#[test]
fn it_is_the_same_in_metres_and_in_pixels() {
    let mut ways = Vec::new();
    for unit in [1., 100.] {
        let mut game = Game::new(unit);
        let ball = game.ball(0., 5. * unit, 0.5 * unit);
        let hero = game.hero(-6. * unit, unit);
        game.character(hero).walk = Vec2::new(4. * unit, 0.);
        let (mut way, mut top) = (Vec::new(), 0f32);
        for tick in 0..240 {
            game.character(hero).jump = if tick == 100 { 5. * unit } else { 0. };
            game.run(1);
            top = top.max(game.place(hero).y / unit);
            if tick % 20 == 0 {
                way.extend([game.place(ball), game.place(hero)].map(|place| (place.x / unit, place.y / unit)));
            }
        }
        assert!(game.physics.is_asleep(ball) || game.place(ball).x > 0.);
        near(top, 0.91 + 1.27, 0.03);
        ways.push(way);
    }
    for (a, b) in ways[0].iter().zip(&ways[1]) {
        near(a.0, b.0, 0.05);
        near(a.1, b.1, 0.05);
    }
}

#[test]
fn turning_is_against_the_clock() {
    let mut game = Game::new(1.);
    game.physics.gravity = Vec2::ZERO;
    let bar = game
        .add("bar", at(0., 5.), Some(Body2 { spin: 90., ..Body2::dynamic() }), { Collider2::rect(Vec2::new(2., 0.2)) });
    game.world.get_mut::<Body2>(bar).unwrap().spin_damping = 0.;
    game.run(30);
    near(game.world.get::<Transform2>(bar).unwrap().degrees, 45., 0.1);
    let hit = game.physics.ray(Vec2::new(0.5, 9.), Vec2::new(0., -1.), 9., &Filter2::default()).unwrap();
    assert_eq!(hit.entity, bar);
    near(hit.point.y, 5.5 + 0.1 * 2f32.sqrt(), 0.01);
    near(hit.normal.x, -(0.5f32.sqrt()), 0.01);
    game.physics.hit_at(bar, Vec2::new(0., -1.), game.place(bar) + Vec2::new(-0.5, -0.5));
    game.run(1);
    assert!(game.world.get::<Body2>(bar).unwrap().spin > 90.);
    // A lock holds it upright.
    game.world.get_mut::<Body2>(bar).unwrap().lock.insert(Axis2::Turn);
    game.run(1);
    let before = game.world.get::<Transform2>(bar).unwrap().degrees;
    game.run(30);
    near(game.world.get::<Transform2>(bar).unwrap().degrees, before, 1e-3);
}

#[test]
fn every_shape_holds() {
    let square = [(-1., -0.5), (1., -0.5), (1., 0.5), (-1., 0.5)].map(|(x, y)| Vec2::new(x, y)).to_vec();
    let triangles = vec![[0, 1, 2], [0, 2, 3]];
    let part = |x| Piece2 { shape: Shape2::Box { size: Vec2::ONE }, offset: Vec2::new(x, 0.), degrees: 0. };
    let mut game = Game::new(1.);
    game.physics.add_model("rock", square.clone(), triangles.clone());
    let shapes = [
        (Shape2::Box { size: Vec2::new(2., 1.) }, 0.5, true),
        (Shape2::Ball { radius: 0.5 }, 0.5, true),
        (Shape2::Capsule { radius: 0.4, height: 1. }, 0.5, true),
        (Shape2::Hull { points: square.clone() }, 0.5, true),
        (Shape2::Compound { parts: vec![part(-0.5), part(0.5)] }, 0.5, true),
        (Shape2::Model { name: "rock".into(), hull: true }, 0.5, true),
        (Shape2::Mesh { points: square, triangles }, 0.5, false),
        (Shape2::Model { name: "rock".into(), hull: false }, 0.5, false),
        (Shape2::Line { points: vec![Vec2::new(-1., 0.2), Vec2::new(0., 0.2), Vec2::new(1., 0.2)] }, 0.2, false),
        (Shape2::Heights { width: 2., heights: vec![0.3, 0.3, 0.3] }, 0.3, false),
    ];
    let mut balls = Vec::new();
    for (i, (shape, top, moves)) in shapes.into_iter().enumerate() {
        let x = i as f32 * 5. - 22.;
        // Light ones that fall, or scenery. A ball lies on each.
        let mut body = Body2 { mass: 10., ..Body2::dynamic() };
        body.lock.insert(Axis2::Turn);
        let base = if moves { 0.55 } else { 2. };
        let thing = game.add("thing", at(x, base), moves.then_some(body), shape.into());
        balls.push((thing, game.ball(x, base + 2., 0.25), top, moves));
    }
    game.run(120);
    for (thing, ball, top, moves) in balls {
        let shape = &game.world.get::<Collider2>(thing).unwrap().shape;
        assert!(!moves || (game.place(thing).y - 0.5).abs() < 0.02, "{shape:?}: {:?}", game.place(thing));
        let seen = game.place(ball).y - game.place(thing).y;
        assert!((seen - top - 0.25).abs() < 0.02 || game.place(ball).y < 0.3, "{shape:?}: {seen}");
    }
}

#[test]
fn a_small_platformer() {
    let mut game = Game::new(1.);
    let coin = game.add("coin", at(3., 0.8), None, Collider2::ball(0.3).sensor());
    game.add("board", at(0., 1.5), None, Collider2::rect(Vec2::new(3., 0.1)).one_way());
    let slope = vec![Vec2::new(6., 0.), Vec2::new(10., 2.), Vec2::new(14., 2.), Vec2::new(14., 0.)];
    game.add("hill", at(0., 0.), None, Collider2::line(slope));
    let crate_ = game.add("crate", at(12., 2.5), Some(Body2::dynamic()), Collider2::rect(Vec2::ONE));
    let hero = game.hero(0., 0.95);
    game.run(10);
    // Up through the board, and down again.
    game.character(hero).jump = 7.;
    game.run(90);
    near(game.place(hero).y, 1.55 + 0.91, 0.02);
    game.character(hero).drop = true;
    game.run(60);
    near(game.place(hero).y, 0.91, 0.02);
    // The coin, the hill and the crate on it.
    game.character(hero).walk = Vec2::new(4., 0.);
    let (mut got, mut air) = (0, 0);
    for _ in 0..200 {
        game.run(1);
        got += game.physics.entered(coin).filter(|touch| touch.b == hero && touch.sensor).count();
        air += usize::from(!game.character(hero).on_ground);
    }
    assert!(got == 1 && air == 0, "{got} {air}");
    near(game.place(hero).y, 2.91, 0.03);
    assert!(game.place(crate_).x > 12.2, "{:?}", game.place(crate_));
    // A body falls on a one-way board and comes through from below.
    let ball = game.ball(0.5, 4., 0.2);
    let other = game.ball(-0.5, 0.5, 0.2);
    game.world.get_mut::<Body2>(other).unwrap().velocity = Vec2::new(0., 7.);
    game.run(200);
    near(game.place(ball).y, 1.75, 0.02);
    near(game.place(other).y, 1.75, 0.02);
}

#[test]
fn joints_of_the_plane() {
    let mut game = Game::new(1.);
    let bar = |game: &mut Game, x: f32, kind: JointKind2| {
        let collider = Collider2::rect(Vec2::new(1., 0.1));
        let bar = game.add("bar", at(x + 0.5, 8.), Some(Body2::dynamic()), collider);
        game.world.insert(bar, Joint2::to_world(kind).at(Vec2::new(-0.5, 0.)));
        bar
    };
    let fixed = bar(&mut game, -10., JointKind2::Fixed);
    let limited = bar(&mut game, -6., JointKind2::Hinge { limits: Some([-30., 30.]), motor: None });
    let motor = Some(Motor { speed: 60., ..Motor::to(90.) });
    let arm = bar(&mut game, -2., JointKind2::Hinge { limits: None, motor });
    let across = Vec2::new(1., 0.);
    let motor = Some(Motor { speed: 1., ..Motor::to(1.) });
    let slider = bar(&mut game, 2., JointKind2::Slider { axis: across, limits: Some([0., 2.]), motor });
    let rope = game.ball(8., 8., 0.2);
    let tie = Joint2 { to_anchor: Some(Vec2::new(8., 9.)), ..Joint2::to_world(JointKind2::Rope { length: Some(2.) }) };
    game.world.insert(rope, tie);
    game.run(240);
    near(game.place(fixed).y, 8., 0.01);
    near(game.physics.joint_position(limited).unwrap(), -30., 1.);
    near(game.physics.joint_position(arm).unwrap(), 90., 1.);
    near(game.world.get::<Transform2>(arm).unwrap().degrees, 90., 1.);
    near(game.place(slider).x, 3.5, 0.02);
    near(game.place(slider).y, 8., 0.02);
    near(game.place(rope).y, 7., 0.02);
    game.world.get_mut::<Joint2>(rope).unwrap().strength = Some(2.);
    game.run(1);
    assert!(matches!(game.physics.events(), [Event2::Broke { joint }] if *joint == rope));
}

/// As in space: stacks, joints, characters and what comes and goes in play.
fn busy() -> Game {
    let mut game = Game::new(1.);
    let dynamic = || Some(Body2::dynamic());
    for (x, y) in (0..7).flat_map(|y| (0..7 - y).map(move |x| (x, y))) {
        let place = at(x as f32 * 1.05 + y as f32 * 0.52, 0.5 + y as f32);
        game.add("brick", place, dynamic(), Collider2::rect(Vec2::ONE));
    }
    let mut last = None;
    for i in 0..8 {
        let link = game.add("link", at(-12.5 + i as f32, 10.), dynamic(), Collider2::capsule(0.1, 0.9));
        game.world.get_mut::<Transform2>(link).unwrap().degrees = 90.;
        let kind = JointKind2::Hinge { limits: None, motor: None };
        let joint = last.map_or(Joint2::to_world(kind.clone()), |last| Joint2::new(kind, last));
        game.world.insert(link, joint.at(Vec2::new(0., 0.5)));
        last = Some(link);
    }
    game.add("lift", at(-8., 0.3), Some(Body2::kinematic()), Collider2::rect(Vec2::new(3., 0.2)));
    game.add("board", at(-3., 1.5), None, Collider2::rect(Vec2::new(3., 0.1)).one_way());
    for (i, x) in [-8., -3., 9.].into_iter().enumerate() {
        let hero = game.hero(x, 2.5);
        game.world.rename(hero, &format!("hero{i}"));
    }
    game
}

fn play(game: &mut Game) {
    let tick = game.tick;
    game.tick += 1;
    for i in 0..3 {
        let hero = game.world.find(&format!("hero{i}")).unwrap();
        let hero = game.character(hero);
        hero.walk = Vec2::new(if (tick / 40 + i).is_multiple_of(2) { 3. } else { -3. }, 0.);
        hero.jump = if tick.is_multiple_of(35 + i) { 6. } else { 0. };
        hero.drop = tick % 100 == 70;
    }
    let lift = game.world.find("lift").unwrap();
    let speed = if tick % 200 < 100 { 1. } else { -1. };
    game.world.get_mut::<Body2>(lift).unwrap().velocity = Vec2::new(0., speed);
    if tick % 15 == 5 {
        game.ball((tick % 11) as f32 - 3., 12., 0.4);
    }
    if tick % 50 == 49 {
        let ball = game.world.find("ball").unwrap();
        game.world.despawn(ball);
    }
    if tick == 220 {
        let links = game.world.having::<&Joint2>();
        game.world.get_mut::<Joint2>(links[3]).unwrap().strength = Some(1.);
        game.physics.explode(Vec2::new(3., 0.), 5., 20.);
    }
    game.physics.step(&mut game.world);
}

#[test]
fn a_loaded_game_goes_on_in_the_same_way() {
    let again = |game: &Game| {
        let mut all = Types::new();
        types(all.add::<Transform2>());
        let (game, notes) = load_with::<Game>(&save(game), Reader::tolerant().give(Arc::new(all))).unwrap();
        assert_eq!(notes, [""; 0]);
        game
    };
    let mut game = busy();
    for _ in 0..200 {
        play(&mut game);
    }
    let mut loaded = again(&game);
    for tick in 0..600 {
        play(&mut game);
        play(&mut loaded);
        if tick % 25 == 20 {
            loaded = again(&loaded);
        }
        assert_eq!(state_hash(&loaded), state_hash(&game), "step {}", game.tick);
    }
    let counts = find(&game, "physics/counts").unwrap()[0].1.clone();
    assert!(counts["asleep"].as_u64() > Some(5) && counts["characters"] == 3, "{counts}");
    assert!(game.physics.problems().is_empty());
}

#[test]
fn wrong_numbers_are_told_of() {
    let mut game = Game::new(1.);
    let ball = game.ball(0., 2., 0.5);
    let check = |game: &mut Game, text: &str| {
        game.physics.step(&mut game.world);
        let problems = game.physics.problems();
        assert!(problems.iter().any(|problem| problem.cause.contains(text)), "no `{text}` in {problems:?}");
    };
    game.world.get_mut::<Collider2>(ball).unwrap().shape = Shape2::Ball { radius: -1. };
    check(&mut game, "radius");
    game.world.get_mut::<Collider2>(ball).unwrap().shape = Shape2::Line { points: vec![Vec2::ZERO] };
    check(&mut game, "points");
    game.world.get_mut::<Collider2>(ball).unwrap().shape = Shape2::Hull { points: vec![Vec2::ZERO; 5] };
    check(&mut game, "no convex shape");
    game.world.get_mut::<Collider2>(ball).unwrap().shape = Shape2::Ball { radius: 0.5 };
    game.world.get_mut::<Transform2>(ball).unwrap().degrees = f32::NAN;
    check(&mut game, "not a number");
    game.world.get_mut::<Transform2>(ball).unwrap().degrees = 0.;
    game.run(60);
    near(game.place(ball).y, 0.5, 0.02);
}

#[test]
fn what_stands_still_and_what_moves_is_known_without_a_step() {
    use agentengine_core::Rect2;
    use agentengine_physics::{block2, moving2, scenery2};
    let mut game = Game::new(1.);
    let crate_ = game.add("crate", at(3., 4.), Some(Body2::dynamic()), Collider2::rect(Vec2::new(4., 1.)));
    game.world.get_mut::<Transform2>(crate_).unwrap().degrees = 90.;
    game.add("coin", at(0., 4.), None, Collider2::ball(1.).sensor());
    let hero = game.hero(-5., 0.9);
    let still = |world: &World| -> Vec<Entity> { scenery2(world, &|_| true).iter().map(|one| one.entity).collect() };
    let floor = game.world.find("floor").unwrap();
    assert_eq!(still(&game.world), [floor, crate_]);
    let block = block2(&game.world, crate_).unwrap();
    let square = |x: f32, y: f32| Rect2::new(Vec2::new(x - 0.1, y - 0.1), Vec2::splat(0.2));
    assert!(block.covers(square(3., 5.8)) && block.covers(square(3., 4.)) && !block.covers(square(4., 4.)));
    near(block.bounds().size.y, 4., 1e-3);
    let before = scenery2(&game.world, &|entity| entity == crate_);
    // It falls: a row of posts along its longer side.
    game.run(5);
    assert_eq!(still(&game.world), [floor]);
    let posts = moving2(&game.world, 100.);
    let own: Vec<_> = posts.iter().filter(|post| post.entity == crate_).collect();
    assert!(own.len() > 3 && own.iter().all(|post| (post.radius - 0.5).abs() < 1e-3 && post.velocity.y < 0.));
    let ends = own.iter().map(|post| post.at.y).fold((9f32, 0f32), |(low, high), y| (low.min(y), high.max(y)));
    near(ends.1 - ends.0, 3., 1e-3);
    assert!(posts.iter().any(|post| post.entity == hero), "characters count even if they stand");
    assert!(moving2(&game.world, 0.1).iter().all(|post| post.entity == hero), "nobody can step aside for a bullet");
    game.run(600);
    assert_eq!(still(&game.world), [floor, crate_]);
    assert_ne!(scenery2(&game.world, &|entity| entity == crate_), before);
}

#[test]
fn a_wall_takes_sound_whatever_the_unit_is() {
    use agentengine_core::Vec3;
    for unit in [1., 100.] {
        let mut game = Game::new(unit);
        game.add("wall", at(0., 2. * unit), None, Collider2::rect(Vec2::new(unit, 4. * unit)));
        game.ball(3. * unit, 0.3 * unit, 0.3 * unit);
        game.physics.step(&mut game.world);
        let [left, right] = [-4., 5.].map(|x| Vec3::new(x * unit, 0.3 * unit, 0.));
        let found = game.physics.wall_between(left, right, true).unwrap();
        near(found.near / unit, 3.5, 1e-3);
        near(found.far / unit, 4.5, 1e-3);
        assert!(game.physics.wall_between(Vec3::new(unit, 0.3 * unit, 0.), right, true).is_none());
        assert!(game.physics.wall_between(left, right, false).is_none());
    }
}

#[test]
fn its_own_gravity_makes_a_jump_as_high_as_was_said() {
    let mut game = Game::new(1.);
    game.physics.gravity = Vec2::new(0., -100.);
    let hero = game.hero(0., 1.);
    game.run(60);
    let ground = game.place(hero).y;
    // Up by 3 in half a second.
    let character = game.character(hero);
    (character.gravity, character.jump) = (Some(24.), 12.);
    game.run(30);
    near(game.place(hero).y - ground, 3., 0.01);
    game.run(32);
    assert!(game.character(hero).on_ground);
}

/// Head and feet slip past an edge that they have only just hit, and not past one that is really in the way.
#[test]
fn in_the_air_it_slips_past_edges() {
    let jump = |corner: f32, x: f32, walk: f32| {
        let mut game = Game::new(1.);
        game.add("ceiling", at(-2.5, 3.), None, Collider2::rect(Vec2::new(5., 1.)));
        let hero = game.hero(x, 0.91);
        game.world.insert(hero, Collider2::rect(Vec2::new(0.6, 1.8)));
        game.character(hero).corner = corner;
        game.character(hero).walk.x = walk;
        game.run(1);
        game.character(hero).jump = 7.;
        let mut top = 0f32;
        for _ in 0..40 {
            game.run(1);
            top = top.max(game.place(hero).y);
        }
        (top, game.place(hero).x)
    };
    let (stopped, _) = jump(0., 0.1, 0.);
    near(stopped, 1.6, 0.02);
    let (free, x) = jump(0.25, 0.1, 0.);
    near(free, 0.91 + 2.5, 0.05);
    assert!(x < 0.35, "no farther than needed: {x}");
    near(jump(0.25, 0., 0.).0, 1.6, 0.02);
    // Whoever goes under the ceiling wants to go there.
    near(jump(0.25, 0.1, -0.2).0, 1.6, 0.02);

    let leap = |corner: f32| {
        let mut game = Game::new(1.);
        game.add("ledge", at(3., 1.), None, Collider2::rect(Vec2::new(4., 2.)));
        let hero = game.hero(0.5, 2.75);
        game.world.insert(hero, Collider2::rect(Vec2::new(0.6, 1.8)));
        let character = game.character(hero);
        (character.corner, character.walk, character.velocity) = (corner, Vec2::new(5., 0.), Vec2::new(5., 0.));
        game.run(40);
        game.place(hero)
    };
    assert!(leap(0.).y < 1.);
    assert!(leap(0.2).y > 2.8 && leap(0.2).x > 1.5, "{:?}", leap(0.2));
}

#[test]
fn in_the_air_it_feels_a_wall_beside_it() {
    let mut game = Game::new(1.);
    game.add("wall", at(2., 5.), None, Collider2::rect(Vec2::new(1., 10.)));
    let hero = game.hero(1., 6.);
    game.run(2);
    assert_eq!(game.character(hero).wall, None);
    game.character(hero).reach = 0.3;
    game.run(2);
    assert_eq!(game.character(hero).wall, Some(Vec2::new(-1., 0.)));
    near(game.place(hero).x, 1., 1e-6);
    game.run(120);
    assert!(game.character(hero).on_ground && game.character(hero).wall.is_none());
}

/// Seen from above it gets around a tree and pushes a box in the same way, wherever it goes.
#[test]
fn seen_from_above_all_directions_are_alike() {
    let go = |ahead: Vec2, top_down: bool| {
        let side = Vec2::new(-ahead.y, ahead.x);
        let mut game = Game::new(1.);
        game.physics.gravity = Vec2::ZERO;
        let middle = Vec2::new(0., 40.); // Far from the floor.
        let tree = middle + ahead * 2. + side * 0.1;
        game.add("tree", at(tree.x, tree.y), None, Collider2::ball(0.5));
        let crate_ = middle + side * 4. + ahead * 1.5;
        let mud = Body2 { mass: 40., damping: 8., ..Body2::dynamic() };
        let crate_ = game.add("crate", at(crate_.x, crate_.y), Some(mud), Collider2::rect(Vec2::ONE));
        let mut walk = |name: &str, from: Vec2| {
            let hero = game.add(name, at(from.x, from.y), None, Collider2::ball(0.3));
            let one = Character2 { top_down, gravity_scale: 0., walk: ahead * 4., ..Character2::default() };
            game.world.insert(hero, one);
            game.run(90);
            game.place(hero)
        };
        let ends = [walk("around", middle), walk("pushes", middle + side * 4.)];
        let crate_ = game.place(crate_);
        let seen = |place: Vec2| [(place - middle).dot(ahead) as f32, (place - middle).dot(side) as f32];
        [ends[0], ends[1], crate_].map(seen)
    };
    let right = go(Vec2::new(1., 0.), true);
    assert!(right[0][0] > 4. && right[0][1] < -0.5, "around the tree: {right:?}");
    assert!(right[2][0] > 2.5 && right[1][0] > 1.5, "with the box: {right:?}");
    for ahead in [Vec2::new(0., 1.), Vec2::new(-1., 0.), Vec2::new(0., -1.)] {
        for (one, other) in go(ahead, true).into_iter().flatten().zip(right.into_iter().flatten()) {
            near(one, other, 0.02);
        }
    }
    // Without it a tree beside it is a wall, and a box above it one too.
    assert!(go(Vec2::new(1., 0.), false)[0][0] < 1.5);
}
