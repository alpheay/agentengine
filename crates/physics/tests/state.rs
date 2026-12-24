//! The physics is a part of the state: the same steps give the same hashes, also after a save.
#![cfg(feature = "space")]
use agentengine_core::{Quat, Vec3};
use agentengine_physics::{Body, Character, Collider, Event, Filter, Joint, JointKind, Motor, Physics, Shape, types};
use agentengine_reflect::{Reader, Reflect, find, load_with, parse, save, state_hash};
use agentengine_world::{Entity, Transform, Types, World};
use std::sync::Arc;

#[derive(Clone, Reflect)]
struct Game {
    world: World,
    physics: Physics,
    tick: u32,
}

fn at(x: f32, y: f32, z: f32) -> Transform {
    Transform::at(Vec3::new(x, y, z))
}

impl Game {
    fn add(&mut self, name: &str, place: Transform, body: Option<Body>, collider: Collider) -> Entity {
        let entity = self.world.spawn(name);
        self.world.with(entity, place).with(entity, collider);
        if let Some(body) = body {
            self.world.insert(entity, body);
        }
        entity
    }

    /// Stacks, joints of all kinds, characters, scenery and moving platforms.
    fn new() -> Self {
        let mut game = Self { world: World::new(), physics: Physics::new(), tick: 0 };
        let cube = Collider::cuboid(Vec3::ONE);
        let dynamic = || Some(Body::dynamic());
        game.add("floor", at(0., -0.5, 0.), None, Collider::cuboid(Vec3::new(60., 1., 60.)));
        let hills = (0..81).map(|i| ((i % 9) as f32 * 0.9).sin() * 0.6 + (i / 9) as f32 * 0.1).collect();
        let hills = Shape::Heights { size: agentengine_core::Vec2::new(16., 16.), columns: 9, heights: hills };
        game.add("hills", at(-20., 0.6, 0.), None, hills.into());
        for (x, y) in (0..6).flat_map(|y| (0..6 - y).map(move |x| (x, y))) {
            let place = at(x as f32 * 1.05 + y as f32 * 0.52, 0.5 + y as f32, -8.);
            game.add("brick", place, dynamic(), cube.clone());
        }
        for y in 0..8 {
            game.add("tower", at(8., 0.5 + y as f32, 0.), dynamic(), cube.clone());
        }
        // A chain with a weight.
        let mut last = None;
        for i in 0..6 {
            let link = game.add("link", at(0.5 + i as f32, 8., 6.), dynamic(), Collider::capsule(0.1, 0.8));
            let joint = last.map_or(Joint::to_world(JointKind::Ball), |last| Joint::new(JointKind::Ball, last));
            game.world.insert(link, joint.at(Vec3::new(-0.5, 0., 0.)));
            last = Some(link);
        }
        // A car, a door, a spring and a rope.
        let car = game.add("car", at(-4., 1., 8.), dynamic(), Collider::cuboid(Vec3::new(3., 0.4, 1.4)));
        game.world.get_mut::<Body>(car).unwrap().mass = 50.;
        for (x, z) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
            let wheel = game.add("wheel", at(x - 4., 0.6, z + 8.), dynamic(), Collider::ball(0.4));
            let kind = JointKind::Hinge { axis: Vec3::new(0., 0., 1.), limits: None, motor: Some(Motor::speed(200.)) };
            game.world.insert(wheel, Joint::new(kind, car));
        }
        let door = game.add("door", at(4., 1., 12.), dynamic(), Collider::cuboid(Vec3::new(1., 2., 0.1)));
        let motor = Some(Motor { speed: 40., ..Motor::to(80.) });
        let kind = JointKind::Hinge { axis: Vec3::UP, limits: Some([-90., 90.]), motor };
        game.world.insert(door, Joint::to_world(kind).at(Vec3::new(-0.5, 0., 0.)));
        let bob = game.add("bob", at(8., 6., 8.), dynamic(), Collider::ball(0.3));
        let spring = JointKind::Spring { length: Some(2.), stiffness: 40., damping: 0.3 };
        game.world.insert(bob, Joint { to_anchor: Some(Vec3::new(8., 9., 8.)), ..Joint::to_world(spring) });
        let bucket = game.add("bucket", at(9., 4., 8.), dynamic(), Collider::cuboid(Vec3::new(0.5, 0.5, 0.5)));
        game.world.insert(bucket, Joint::new(JointKind::Rope { length: Some(2.5) }, bob));
        // A lift, a sensor, a body of two colliders and a board to jump through.
        game.add("lift", at(0., 0.4, 3.), Some(Body::kinematic()), Collider::cuboid(Vec3::new(3., 0.2, 3.)));
        game.add("zone", at(0., 1., -5.), None, Collider::ball(1.5).sensor());
        game.add("board", at(-9., 1.2, 4.), None, Collider::cuboid(Vec3::new(4., 0.1, 4.)).one_way());
        let hammer = game.add("hammer", at(12., 3., -4.), dynamic(), Collider::capsule(0.1, 1.4));
        let head = game.add("head", at(0., 0.8, 0.), None, Collider::cuboid(Vec3::new(0.8, 0.4, 0.4)));
        game.world.attach(head, Some(hammer)).unwrap();
        for (i, (x, z)) in [(0., 3.), (-9., 4.), (5., -8.), (-20., 0.)].into_iter().enumerate() {
            let hero = game.world.spawn(&format!("hero{i}"));
            game.world.with(hero, at(x, 2.5, z)).with(hero, Character::default());
        }
        game
    }

    /// What players and scripts do, by the number of the step alone.
    fn step(&mut self) {
        let tick = self.tick;
        self.tick += 1;
        let Self { world, physics, .. } = self;
        for i in 0..4 {
            let hero = world.find(&format!("hero{i}")).unwrap();
            let turn = Quat::from_euler(Vec3::new(0., (tick / 45 * (i + 1)) as f32 * 1.3, 0.));
            let hero = world.get_mut::<Character>(hero).unwrap();
            hero.walk = turn * Vec3::new(3., 0., 0.);
            hero.jump = if tick.is_multiple_of(50 + i) { 5. } else { 0. };
            hero.drop = tick % 200 == 150;
        }
        let lift = world.find("lift").unwrap();
        world.get_mut::<Body>(lift).unwrap().velocity = Vec3::new(0., if tick % 240 < 120 { 1. } else { -1. }, 0.);
        if tick % 12 == 5 {
            let ball = world.spawn("ball");
            let across = (tick % 7) as f32 - 3.;
            world.with(ball, at(across, 9., -8.)).with(ball, Body::dynamic()).with(ball, Collider::ball(0.4));
        }
        if tick % 60 == 59
            && let Some(ball) = world.find("ball").or_else(|| world.find("tower"))
        {
            world.despawn(ball);
        }
        if tick % 170 == 100 {
            physics.explode(Vec3::new(8., 0.5, 0.5), 6., 12.);
        }
        if tick == 130 || tick == 420 {
            let link = world.having::<&Joint>()[2];
            world.get_mut::<Joint>(link).unwrap().strength = Some(1.);
        }
        if let Some(bucket) = world.find("bucket").filter(|_| tick % 90 < 30) {
            physics.push(bucket, Vec3::new(4., 0., 2.));
        }
        if tick == 210 {
            let brick = world.find("brick").unwrap();
            *world.get_mut::<Transform>(brick).unwrap() = at(-9., 6., 4.);
            world.get_mut::<Body>(brick).unwrap().mass = 5.;
        }
        physics.step(world);
    }

    fn again(&self) -> Self {
        let mut all = Types::new();
        types(all.add::<Transform>());
        let (game, notes) = load_with::<Self>(&save(self), Reader::tolerant().give(Arc::new(all))).unwrap();
        assert_eq!(notes, [""; 0]);
        game
    }
}

#[test]
fn a_loaded_game_goes_on_in_the_same_way() {
    let mut game = Game::new();
    for _ in 0..200 {
        game.step();
    }
    let mut loaded = game.again();
    assert_eq!(state_hash(&loaded), state_hash(&game));
    let mut broke = 0;
    for _ in 0..600 {
        game.step();
        loaded.step();
        assert_eq!(state_hash(&loaded), state_hash(&game), "step {}", game.tick);
        broke += game.physics.events().iter().filter(|event| matches!(event, Event::Broke { .. })).count();
    }
    assert!(broke > 0 && game.physics.problems().is_empty(), "{:?}", game.physics.problems());
    // It was not a dull one.
    let counts = find(&game, "physics/counts").unwrap()[0].1.clone();
    assert!(counts["asleep"].as_u64() > Some(5) && counts["moving"].as_u64() > Some(5), "{counts}");
    assert_eq!(save(&game), save(&loaded));
}

#[test]
fn a_save_can_be_made_at_any_step() {
    let mut game = Game::new();
    let mut hashes = Vec::new();
    let mut saves = Vec::new();
    // Around the explosion, the joint that breaks, and what is made and removed.
    for tick in 0..175 {
        if tick < 12 || (98..150).contains(&tick) {
            saves.push(game.again());
        }
        game.step();
        hashes.push(state_hash(&game));
    }
    for mut loaded in saves {
        let start = loaded.tick;
        for hash in &hashes[start as usize..(start as usize + 25)] {
            loaded.step();
            assert_eq!(state_hash(&loaded), *hash, "saved at {start}, differs after step {}", loaded.tick);
        }
    }
}

#[test]
fn nothing_else_decides() {
    let (mut one, mut two) = (Game::new(), Game::new());
    for tick in 0..260 {
        one.step();
        // Questions, looking and `sync` change nothing, and a copy is as good.
        if tick % 20 == 3 {
            two.world.spawn("nothing");
            let world = &mut two.world;
            world.despawn(world.find("nothing").unwrap());
            two.physics.sync(world);
            two.physics.ray(Vec3::new(0., 20., 0.), Vec3::DOWN, 50., &Filter::default());
            find(&two, "**").unwrap();
            two = if tick % 40 == 3 { two.clone() } else { two.again() };
            let world = &mut one.world;
            world.spawn("nothing");
            world.despawn(world.find("nothing").unwrap());
        }
        two.step();
        assert_eq!(state_hash(&one), state_hash(&two), "step {tick}");
    }
}

#[test]
fn a_sync_before_a_save_loses_nothing() {
    let mut game = Game::new();
    for _ in 0..60 {
        game.step();
    }
    // Everything that Rapier would forget: joints that go, that come and whose body goes.
    let world = &mut game.world;
    let joints = world.having::<&Joint>();
    world.remove::<Joint>(joints[1]);
    world.despawn(joints[3]);
    let kind = JointKind::Rope { length: None };
    let (a, b) = (world.find("bob").unwrap(), world.find("tower").unwrap());
    world.insert(b, Joint::new(kind, a));
    game.physics.sync(world);
    let mut loaded = game.again();
    for _ in 0..120 {
        game.step();
        loaded.step();
        assert_eq!(state_hash(&loaded), state_hash(&game), "step {}", game.tick);
    }
}

#[test]
fn a_save_that_does_not_fit_starts_again() {
    let mut game = Game::new();
    for _ in 0..50 {
        game.step();
    }
    let whole = game.physics.to_save();
    let load = |change: &dyn Fn(&mut agentengine_reflect::Value)| {
        let mut value = whole.clone();
        change(&mut value);
        load_with::<Physics>(value.to_string().as_bytes(), Reader::tolerant()).unwrap()
    };
    assert!(load(&|_| {}).1.is_empty());
    let cases: [(&dyn Fn(&mut agentengine_reflect::Value), &str); 4] = [
        (&|value| value["state"]["format"] = "0".into(), "saved by another version"),
        (&|value| value["state"]["data"] = "AAAA".into(), "is damaged"),
        (&|value| value["state"]["sum"] = "0".into(), "is damaged"),
        (&|value| value["state"] = 5.into(), "saved by another version"),
    ];
    for (change, text) in cases {
        let (mut physics, notes) = load(change);
        assert!(notes.len() == 1 && notes[0].contains(text), "{notes:?}");
        // Everything is still where it was.
        let mut world = game.world.clone();
        physics.step(&mut world);
        let tower = world.find("tower").unwrap();
        let place = |world: &World| world.get::<Transform>(tower).unwrap().position;
        assert!(place(&world).distance_to(place(&game.world)) < 0.05);
        assert!(physics.problems().is_empty());
    }
}

#[test]
fn what_an_agent_sees() {
    let mut game = Game::new();
    for _ in 0..100 {
        game.step();
    }
    let look = |game: &Game, path: &str| {
        let found = find(game, path).unwrap_or_else(|fault| panic!("{path}: {fault}"));
        assert_eq!(found.len(), 1, "{path}");
        found[0].1.clone()
    };
    let all = look(&game, "physics");
    let text = all.to_string();
    assert!(!text.contains("state") && !text.contains("format"), "{text}");
    assert_eq!(look(&game, "physics/counts/characters"), 4);
    let contact = &look(&game, "physics/contacts")[0];
    assert!(contact["a"].is_string() && contact["impulse"].is_number(), "{contact}");
    let tower = look(&game, "physics/bodies/tower");
    assert!(tower["kind"] == "dynamic" && tower["touching"][0]["b"] == "floor", "{tower}");
    let door = look(&game, "physics/bodies/door");
    assert!(door["joint_position"].as_f64() > Some(20.), "{door}");

    assert_eq!(look(&game, "physics/bodies/tower/mass"), 1.);

    // Settings can be changed. The rest says where to change it.
    let mut physics = game.physics.clone();
    let mut set = |path: &[&str], value: agentengine_reflect::Value| {
        let mut reader = Reader::strict();
        physics.set_at(path, &value, &mut reader);
        reader.finish().map(|()| physics.gravity)
    };
    assert_eq!(set(&["gravity", "y"], (-1.6).into()).unwrap().y, -1.6);
    let fault = set(&["counts"], 5.into()).unwrap_err().to_string();
    assert!(fault.contains("only shows") && fault.contains("change the components"), "{fault}");
    assert!(set(&["gravty"], 5.into()).unwrap_err().to_string().contains("gravity"));
    // A scene can leave everything out.
    let moon: Physics = parse(&agentengine_reflect::json!({ "gravity": [0, -1.6, 0] })).unwrap();
    assert_eq!((moon.gravity.y, moon.unit), (-1.6, 1.));
}

/// Run this on each kind of computer. If a change of the rules or of Rapier moves the bodies in another
/// way, put the new number here. If the numbers of two computers differ, a replay of one is wrong
/// on the other.
#[test]
fn every_computer_gets_the_same() {
    let mut game = Game::new();
    for _ in 0..300 {
        game.step();
    }
    let places: Vec<_> = game.world.all::<Transform>().map(|(_, place)| *place).collect();
    assert_eq!(format!("{:016x}", state_hash(&places)), "a9bc8e3a96174708");
}
