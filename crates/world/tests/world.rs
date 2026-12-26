use agentengine_core::{Quat, Transform3D, Vec3};
use agentengine_reflect::*;
use agentengine_world::*;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Reflect, Component)]
struct Health(i32);
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
struct Target {
    who: Option<Entity>,
}
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
struct Dead;

fn types() -> Types {
    let mut types = Types::new();
    types.add::<Health>().add::<Target>().add::<Dead>().add::<Transform>();
    types
}

fn sample() -> World {
    let mut world = World::with_types(types());
    let gone = world.spawn("gone");
    let ship = world.spawn("ship");
    let gun = world.spawn("gun");
    let bullet = world.spawn_unnamed();
    world.with(ship, Health(9)).with(ship, Transform::at(Vec3::new(1., 2., 3.)));
    world.with(gun, Transform::at(Vec3::UP)).with(gun, Target { who: Some(ship) });
    world.with(bullet, Dead);
    world.attach(gun, Some(ship)).unwrap();
    world.despawn(gone);
    world
}

fn reload(world: &World) -> World {
    load_with(&save(world), Reader::tolerant().give(Arc::new(types()))).unwrap().0
}

#[test]
fn a_save_gives_the_same_world_and_the_same_future() {
    let mut before = sample();
    let mut after = reload(&before);
    assert_eq!(state_hash(&before), state_hash(&after));
    // The free place is known too.
    assert_eq!(before.spawn("next"), after.spawn("next"));
    assert_eq!(before.spawn("more"), after.spawn("more"));
    assert_eq!(state_hash(&before), state_hash(&after));
    assert_eq!(before.to_value(), after.to_value());
}

#[test]
fn a_type_that_nobody_has_does_not_count() {
    let (mut a, b) = (sample(), sample());
    let e = a.find("ship").unwrap();
    a.insert(e, Dead);
    a.remove::<Dead>(e);
    assert_eq!(state_hash(&a), state_hash(&b));
}

#[test]
fn an_old_handle_is_noticed() {
    let mut world = sample();
    let ship = world.find("ship").unwrap();
    assert!(world.despawn(ship));
    // The gun was attached to it.
    assert_eq!((world.len(), world.find("gun")), (1, None));
    let new = world.spawn("ship");
    assert_ne!(new, ship);
    assert!(world.get::<Health>(ship).is_none() && !world.despawn(ship));
}

#[test]
fn queries_take_what_they_name() {
    let mut world = sample();
    let mut seen = Vec::new();
    world.each::<(&Transform, Option<&mut Health>)>(|entity, (_, health)| {
        if let Some(health) = health {
            health.0 += 1;
        }
        seen.push(entity.index());
    });
    assert_eq!(seen, [1, 2]);
    assert_eq!(world.first::<Health>().unwrap().1, &Health(10));
    assert_eq!(world.having::<(&Transform, Without<Health>)>(), [world.find("gun").unwrap()]);
    assert_eq!(world.having::<(&Health, &Dead)>(), []);
    assert_eq!(world.all::<Transform>().count(), 2);
}

#[test]
#[should_panic(expected = "takes `health` twice")]
fn a_query_cannot_take_a_type_twice() {
    sample().each::<(&mut Health, &Health)>(|_, _| {});
}

#[test]
fn names_are_unique() {
    let mut world = World::new();
    let names: Vec<_> = ["box", "box", "a/b*"].map(|n| world.spawn(n)).iter().map(|e| world.label(*e)).collect();
    assert_eq!(names, ["box", "box-2", "a_b_"]);
}

#[test]
fn a_new_name_takes_the_lowest_free_number() {
    let mut world = World::new();
    let boxes: Vec<_> = (0..5).map(|_| world.spawn("box")).collect();
    world.despawn(boxes[2]);
    world.despawn(boxes[1]);
    // The same after a load, which has to search again.
    let mut again: World = load(&save(&world)).unwrap().0;
    for world in [&mut world, &mut again] {
        let new = [(); 3].map(|()| world.spawn("box"));
        assert_eq!(new.map(|e| world.label(e)), ["box-2", "box-3", "box-6"]);
    }
}

#[test]
fn a_component_can_be_known_by_name_alone() {
    let mut world = sample();
    let (ship, gun) = (world.find("ship").unwrap(), world.find("gun").unwrap());
    let mut reader = Reader::strict();
    let mut health = types().read("health", &json!(4), &mut reader).unwrap();
    health.item_mut().set_at(&[], &json!(6), &mut reader);
    world.put(gun, &health);
    assert_eq!(world.get::<Health>(gun), Some(&Health(6)));
    assert_eq!(world.component(ship, "health").unwrap().to_value(), 9);
    assert_eq!(world.copy_component(ship, "health").unwrap().get(), Some(&Health(9)));
    assert_eq!(world.component_names(gun), ["health", "target", "transform"]);
    assert!(types().read("helth", &json!(4), &mut reader).is_none());
    assert_eq!(reader.problems()[0].fix, "did you mean `health`?");
}

#[test]
fn a_file_can_name_entities_before_they_exist() {
    let later = Arc::new(Later::default());
    let mut reader = Reader::strict().give(later.clone());
    let target = types().read("target", &json!({"who": "ship"}), &mut reader).unwrap();
    let who = target.get::<Target>().unwrap().who.unwrap();
    assert_eq!((later.name(who).as_deref(), later.handle("ship")), (Some("ship"), who));
    assert_eq!(later.name(sample().find("ship").unwrap()), None);
    let friends: std::collections::BTreeSet<Entity> = Reflect::from_value(&json!(["ship"]), &mut reader).unwrap();
    assert!(friends.contains(&who) && reader.problems().is_empty());
}

#[test]
fn agents_can_change_everything() {
    let mut world = sample();
    write(&mut world, "ship/health", "5").unwrap();
    write(&mut world, "gun/parent", "null").unwrap();
    write(&mut world, "#0", r#"{"health": 1}"#).unwrap_err();
    write(&mut world, "rock", r#"{"health": 1, "transform": {"position": [1, 0, 0]}, "parent": "ship"}"#).unwrap();
    assert_eq!(find(&world, "*/health").unwrap().len(), 2);
    assert_eq!(world.parent(world.find("rock").unwrap()), world.find("ship"));
    write(&mut world, "rock/health", "null").unwrap();
    write(&mut world, "gun", "null").unwrap();
    assert_eq!((world.all::<Health>().count(), world.find("gun")), (1, None));
}

#[test]
fn what_cannot_be_set_is_told() {
    let mut world = sample();
    let (ship, rock) = (world.find("ship").unwrap(), world.spawn("rock"));
    let mut reader = Reader::tolerant();
    let zero = json!(0.);
    let mut set = |who, path: &[&str]| world.set_component(who, "transform", path, &zero, &mut reader);
    assert_eq!((set(ship, &["position", "x"]), set(rock, &["position", "x"])), (true, false));
    let problems = reader.take_problems();
    assert!(problems.len() == 1 && problems[0].cause.contains("does not have it"), "{problems:?}");
}

#[test]
fn a_mistake_leaves_the_world_as_it_was() {
    let mut world = sample();
    let before = state_hash(&world);
    for (path, text, fix) in [
        ("shp/health", "1", "did you mean `ship`?"),
        ("ship/helth", "1", "did you mean `health`?"),
        ("rock", r#"{"health": "many"}"#, ""),
        ("ship", r#"{"health": 3, "dad": {}}"#, "did you mean `dead`?"),
        ("ship/transform/who", "3", "it is a field of target: write `target = { who = 3 }`"),
        ("ship/transform", r#"{"who": 3}"#, "it is a field of target: write `target = { who = 3 }`"),
        ("ship/who", "3", "it is a field of target: write `target = { who = 3 }`"),
    ] {
        let fault = write(&mut world, path, text).unwrap_err();
        assert_eq!(fault.fix, fix, "{fault}");
        assert_eq!(state_hash(&world), before, "{path}");
    }
}

#[test]
fn a_child_moves_with_its_parent() {
    let mut world = sample();
    let (ship, gun) = (world.find("ship").unwrap(), world.find("gun").unwrap());
    world.get_mut::<Transform>(ship).unwrap().rotation = Quat::from_euler(Vec3::new(0., 0., std::f32::consts::PI));
    let global: Transform3D = world.global(gun);
    assert!((global.origin - Vec3::new(1., 1., 3.)).length() < 1e-5, "{:?}", global.origin);
    assert!(world.attach(ship, Some(gun)).is_err());
}

#[test]
fn a_damaged_save_is_a_fault() {
    for bad in [r#"{"entities": [{"id": "9v0"}]}"#, r#"{"entities": [{"id": "0v0"}, {"id": "0v0"}]}"#, "3"] {
        assert!(load::<World>(bad.as_bytes()).is_err(), "{bad}");
    }
}

#[test]
fn random_numbers_never_change() {
    let mut random = Random::new(1234567);
    assert_eq!([random.bits(), random.bits()], [6457827717110365317, 3203168211198807973]);
    let rolls: Vec<i64> = (0..1000).map(|_| random.whole(1, 6)).collect();
    assert!((1..=6).all(|n| rolls.contains(&n)) && rolls.iter().all(|n| (1..=6).contains(n)));
    assert!((random.direction().length() - 1.).abs() < 1e-6);
}

#[test]
fn an_agent_names_an_entity_in_a_component() {
    let mut world = sample();
    let gone = world.spawn("wolf");
    for (path, text) in
        [("gun/target/who", "wolf"), ("gun/target", r#"{"who": "wolf"}"#), ("gun", r#"{"target": {"who": "wolf"}}"#)]
    {
        world.insert(world.find("gun").unwrap(), Target { who: None });
        write(&mut world, path, text).unwrap();
        assert_eq!(world.get::<Target>(world.find("gun").unwrap()).unwrap().who, Some(gone), "{path}");
    }
    assert!(write(&mut world, "gun/target/who", "wulf").is_err());
}

/// It would hide the parent that every entity can have.
#[test]
#[should_panic(expected = "`parent`")]
fn a_component_cannot_be_called_like_a_part_of_every_entity() {
    #[derive(Clone, Reflect, Component)]
    struct Parent(u8);
    Types::new().add::<Parent>();
}

/// Whoever reads it has to know which two.
#[test]
#[should_panic(expected = "called `dead`: world::Dead and world::two_types_cannot_have_one_name::own::Dead")]
fn two_types_cannot_have_one_name() {
    mod own {
        #[derive(Clone, super::Reflect, super::Component)]
        pub struct Dead(pub u8);
    }
    types().add::<own::Dead>();
}

/// A game from before the library had one.
#[test]
fn a_type_that_is_offered_leaves_its_name_to_another() {
    mod own {
        #[derive(Clone, Debug, PartialEq, super::Reflect, super::Component)]
        pub struct Dead(pub u8);
    }
    let (mut before, mut after, mut alone) = (Types::new(), Types::new(), Types::new());
    before.add::<own::Dead>().offer::<Dead>();
    after.offer::<Dead>().add::<own::Dead>();
    alone.offer::<Dead>().offer::<Dead>();
    assert!(before.agree(&after, "dead") && !before.agree(&alone, "dead") && !before.agree(&alone, "health"));
    // Whoever did it by mistake is told which two they are.
    let taken = |types: &Types| types.taken().collect::<Vec<_>>();
    assert_eq!((taken(&before), taken(&alone)), (taken(&after), Vec::new()));
    let (name, [offered, own]) = taken(&after)[0];
    assert!(name == "dead" && own.ends_with("own::Dead") && !offered.contains("own"), "{offered} {own}");
    let mut world = World::with_types(after);
    let one = world.spawn("one");
    write(&mut world, "one/dead", "3").unwrap();
    assert_eq!(world.get(one), Some(&own::Dead(3)));
    assert_eq!(world.get::<Dead>(one), None);
}

#[test]
fn a_component_of_a_game_takes_the_name_of_one_that_came_later() {
    #[derive(Clone, Reflect, Component)]
    #[component(name = "wind")]
    struct New(u8);
    #[derive(Clone, Reflect, Component)]
    struct Wind(String);
    let made = |list: fn(&mut Types)| {
        let mut types = Types::new();
        list(&mut types);
        let mut world = World::with_types(types);
        let one = world.spawn("one");
        (world, one)
    };
    let both: [fn(&mut Types); 2] = [
        |types| {
            types.offer::<New>().add::<Wind>();
        },
        |types| {
            types.add::<Wind>().offer::<New>();
        },
    ];
    for list in both {
        let (mut world, one) = made(list);
        write(&mut world, "one/wind", "\"north\"").unwrap();
        assert_eq!(world.get::<Wind>(one).unwrap().0, "north");
    }
    let (mut world, one) = made(|types| {
        types.offer::<New>();
    });
    write(&mut world, "one/wind", "3").unwrap();
    assert_eq!(world.get::<New>(one).unwrap().0, 3);
}

#[test]
fn random_histories_go_on_the_same_after_a_load_or_a_copy() {
    for seed in 0..60 {
        let mut random = Random::new(seed);
        let (mut world, mut other) = (sample(), sample());
        for step in 0..150 {
            let mut same = random.clone();
            change(&mut world, &mut random);
            change(&mut other, &mut same);
            if random.chance(0.1) {
                let reader = Reader::tolerant().give(Arc::new(types()));
                other = if random.chance(0.5) { copy_with(&other, reader).unwrap().0 } else { reload(&other) };
            }
            assert_eq!(state_hash(&world), state_hash(&other), "seed {seed}, step {step}");
        }
        assert_eq!(save(&world), save(&other), "seed {seed}");
    }
}

fn change(world: &mut World, random: &mut Random) {
    let all: Vec<Entity> = world.entities().collect();
    let mut one = || random.pick(&all).copied().unwrap_or(Entity::from_bits(3));
    let (one, two) = (one(), one());
    let name = *random.pick(&["a", "a-2", "a-3", "a-02", "a-", "x/y", "#3", "", "a-4294967295"]).unwrap();
    match random.whole(0, 9) {
        0 | 1 => drop(world.spawn(name)),
        2 => drop(world.spawn_unnamed()),
        3 => drop(world.despawn(one)),
        4 => drop(world.rename(one, name)),
        5 => drop(world.attach(one, Some(two))),
        6 => drop(world.attach(one, None)),
        7 => drop(world.insert(one, Target { who: Some(two) })),
        8 => drop(world.remove::<Target>(one)),
        _ => {
            let before = state_hash(world);
            let path =
                *random.pick(&["", "a", "a/target", "a/target/who", "a/parent", "a/id", "*/health", "#0"]).unwrap();
            let text =
                *random.pick(&["null", "3", "{}", "a", r#"{"health": 1, "helth": 2}"#, r#"{"parent": "a"}"#]).unwrap();
            if write(world, path, text).is_err() {
                assert_eq!(state_hash(world), before, "{path} = {text}");
            }
        }
    }
}

#[test]
fn two_worlds_with_the_same_version_have_the_same_components() {
    let make = |health| {
        let mut world = World::new();
        let one = world.spawn("one");
        world.with(one, Health(health));
        (world, one)
    };
    let ((mut world, one), (other, _)) = (make(1), make(2));
    let version = |world: &World| world.version::<Health>();
    assert_ne!(version(&world), version(&other));
    // A copy has it too, until somebody changes one of the two.
    let (mut copy, before) = (world.clone(), version(&world));
    assert_eq!(version(&copy), before);
    world.with(one, Health(3));
    copy.with(one, Health(4));
    assert!(version(&world) != before && version(&copy) != before && version(&world) != version(&copy));
}
