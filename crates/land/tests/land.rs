//! The land of a small world, without a game around it.
use agentengine_core::{Transform3D, Vec2, Vec3};
use agentengine_land::*;
use agentengine_reflect::StateHash;
use agentengine_world::{Entity, Transform, Types, World};
use std::sync::Arc;

/// Floors are 40 x 40 metres here, and there is one picture.
struct Files;
impl Around for Files {
    fn picture(&self, file: &str) -> Option<(Arc<Picture>, u64)> {
        (file == "slope").then(|| (Arc::new(Picture { columns: 2, values: vec![0., 1., 0., 1.] }), 5))
    }
    fn top(&self, world: &World, entity: Entity) -> Option<(Vec2, f32)> {
        (world.name(entity)? == "floor").then_some((Vec2::splat(40.), 0.5))
    }
}

fn world() -> World {
    let mut types = Types::new();
    agentengine_land::types(&mut types);
    World::with_types(types)
}
fn add(world: &mut World, name: &str, at: Vec3) -> Entity {
    let entity = world.spawn(name);
    world.insert(entity, Transform::at(at));
    entity
}
fn land(kind: Landform) -> Terrain {
    Terrain { kind, size: Vec2::splat(128.), height: 30., seed: 4, ..Terrain::default() }
}
fn bits(numbers: impl IntoIterator<Item = f32>) -> u64 {
    let mut hash = StateHash::new();
    numbers.into_iter().for_each(|v| hash.float32(v));
    hash.finish()
}

/// Bodies stand on these heights, so another number is another game. They are those of the first computer.
#[test]
fn every_computer_makes_the_same_land() {
    let of = |kind| bits(Field::new(&land(kind), None).unwrap().heights);
    let kinds = [
        Landform::Flat,
        Landform::Hills,
        Landform::Mountains,
        Landform::Islands,
        Landform::Canyon,
        Landform::Plateaus,
        Landform::Dunes,
    ];
    assert_eq!(
        kinds.map(of).map(|hash| format!("{hash:016x}")),
        [
            "dfb38c40777046d0",
            "69ee9aefbb59abd9",
            "8fecae36cdc184fd",
            "5e0e3fd44e1b752d",
            "19932199fba43a11",
            "3c047e17a8c1506b",
            "38020bca9cfdbb9e",
        ]
    );
}

#[test]
fn a_height_lies_on_the_triangle_that_is_drawn() {
    let field = Field::new(&land(Landform::Hills), None).unwrap();
    let wide = field.columns as usize + 1;
    let at = |i: usize, j: usize| f64::from(field.heights[j * wide + i]);
    let (x, z) = (17.25, -30.5);
    let (i, j) = (81, 33);
    // On the triangle of the south-east corner.
    let (u, v) = (0.25, 0.5);
    let upper = at(i, j) * (1. - u - v) + at(i + 1, j) * u + at(i, j + 1) * v;
    assert!((field.height(x, z).unwrap() - upper).abs() < 1e-9);
    let lower = at(i + 1, j + 1) * 0.7 + at(i, j + 1) * 0.1 + at(i + 1, j) * 0.2;
    assert!((field.height(17.9, -30.2).unwrap() - lower).abs() < 1e-6);
    // The normal is that of the slope around it.
    let spot = field.spot(x, z).unwrap();
    let rise = |dx: f64, dz: f64| (field.height(x + dx, z + dz).unwrap() - field.height(x, z).unwrap()) / 1e-3;
    let slope = Vec3::new(-rise(1e-3, 0.) as f32, 1., -rise(0., 1e-3) as f32).normalized();
    assert!((slope - spot.normal).length() < 1e-3, "{slope:?} {:?}", spot.normal);
    assert_eq!(field.height(64.1, 0.), None);
}

#[test]
fn stamps_shape_the_land_in_their_order() {
    let mut world = world();
    let ground = add(&mut world, "land", Vec3::new(100., 5., 0.));
    let stamps = vec![
        Stamp::Raise { at: Vec2::new(-30., 0.), radius: 20., height: 12. },
        Stamp::Dig { at: Vec2::new(30., 0.), radius: 8., depth: 3., soft: 6., level: None },
        Stamp::Path {
            points: vec![Vec2::new(-60., 40.), Vec2::new(0., 45.), Vec2::new(60., 40.)],
            width: 3.,
            soft: 3.,
            depth: 0.,
            paint: Paint::Path,
        },
    ];
    world.insert(ground, Terrain { stamps, ..land(Landform::Flat) });
    let mut store = Store::default();
    let at = |grounds: &Grounds, x: f32, z: f32| grounds.at(Vec3::new(100. + x, 0., z)).unwrap();
    let grounds = store.grounds(&world, &Files);
    assert!(at(&grounds, -30., 0.).at.y - at(&grounds, 0., 0.).at.y > 10.);
    let bed = at(&grounds, 30., 0.);
    assert!(bed.at.y < 5. - 2.5 && bed.paint[Paint::Shore as usize] > 0.9, "{bed:?}");
    assert!(at(&grounds, 0., 45.).paint[Paint::Path as usize] > 0.9);
    assert!(at(&grounds, 0., 30.).paint[Paint::Path as usize] < 0.01);
    assert!(grounds.at(Vec3::new(0., 0., 0.)).is_none());

    // An entity with a stamp does the same where it is, and it can move.
    let house = add(&mut world, "house", Vec3::new(70., 0., 0.));
    let size = Some(Vec2::new(10., 6.));
    world.insert(house, Stamp::Flatten { at: Vec2::ZERO, radius: 0., size, height: Some(0.), soft: 2. });
    let grounds = store.grounds(&world, &Files);
    for (x, z) in [(-30., 0.), (-26., 2.5), (-34., -2.5)] {
        assert!(at(&grounds, x, z).at.y.abs() < 1e-3, "{:?}", at(&grounds, x, z));
    }
    world.get_mut::<Transform>(house).unwrap().position.x = 180.;
    assert!(at(&store.grounds(&world, &Files), -30., 0.).at.y > 15.);
}

#[test]
fn things_keep_their_distance_and_their_limits() {
    let mut world = world();
    let ground = add(&mut world, "land", Vec3::ZERO);
    world.insert(ground, land(Landform::Hills));
    let wood = add(&mut world, "wood", Vec3::new(9., 2., 9.));
    world.attach(wood, Some(ground)).unwrap();
    let limits = Limits { slope: [0., 15.], ..Limits::default() };
    world.insert(wood, Scatter { density: 6., spacing: 2.5, limits, ..Scatter::default() });
    let camp = add(&mut world, "camp", Vec3::new(-20., 0., 10.));
    world.insert(camp, Clearing { radius: 12., size: None, soft: 0., of: vec!["wood".into()] });
    let mut store = Store::default();
    let mut grown = |world: &World| {
        let grounds = store.grounds(world, &Files);
        (store.things(world, wood, &grounds, &Files).unwrap().what, grounds, store.problems(world, &Files))
    };
    let (things, grounds, faults) = grown(&world);
    assert!(things.len() > 200 && faults.is_empty(), "{} {faults:?}", things.len());
    let kinds: std::collections::BTreeSet<u32> = things.iter().map(|thing| thing.kind).collect();
    assert_eq!(kinds.len() as u32, FORMS);
    for (i, one) in things.iter().enumerate() {
        let below = grounds.at(one.at).unwrap();
        assert!((below.at.y - one.at.y).abs() < 1e-3 && below.slope() <= 15.01);
        assert!((one.at - Vec3::new(-20., one.at.y, 10.)).length() > 11.99);
        let near = things[..i].iter().map(|other| other.at - one.at).any(|way| way.x.hypot(way.z) < 2.499);
        assert!(!near);
    }
    // They do not go anywhere when the look changes, and another seed is another wood.
    world.get_mut::<Scatter>(wood).unwrap().variety = 1.;
    assert_eq!(grown(&world).0, things);
    world.get_mut::<Scatter>(wood).unwrap().seed = 1;
    assert_ne!(grown(&world).0, things);
    world.get_mut::<Clearing>(camp).unwrap().of = vec!["wodo".into()];
    let faults = grown(&world).2;
    assert!(faults.len() == 1 && faults[0].cause.contains("`wodo`") && faults[0].fix.contains("wood"), "{faults:?}");
}

#[test]
fn grass_and_things_grow_on_a_floor_without_terrain() {
    let mut world = world();
    let floor = add(&mut world, "floor", Vec3::new(0., 3., 0.));
    let area = Some(Vec2::new(10., 40.));
    world.insert(floor, Scatter { density: 20., spacing: 1., area, ..Scatter::default() });
    world.insert(floor, Grass::default());
    let nowhere = add(&mut world, "nowhere", Vec3::ZERO);
    world.insert(nowhere, Grass::default());
    let mut store = Store::default();
    let grounds = store.grounds(&world, &Files);
    let grown = store.things(&world, floor, &grounds, &Files).unwrap();
    assert!(grown.what.len() > 30 && grown.what.iter().all(|thing| thing.at.x.abs() <= 5.));
    assert!((grown.place * grown.what[0].at).y == 3.5);
    let cover = store.cover(&world, floor, &grounds, &Files).unwrap().what;
    assert_eq!((cover.columns, cover.bytes.len()), (40, 1600));
    let faults = store.problems(&world, &Files);
    assert!(faults.len() == 1 && faults[0].cause.contains("`nowhere`"), "{faults:?}");
}

#[test]
fn entities_stand_on_the_land_and_prefabs_grow_once() {
    let mut world = world();
    let ground = add(&mut world, "land", Vec3::ZERO);
    let picture = Some("slope".to_owned());
    world.insert(ground, Terrain { picture, size: Vec2::splat(64.), height: 16., ..Terrain::default() });
    let post = add(&mut world, "post", Vec3::new(16., -50., 3.));
    world.insert(post, OnGround { offset: 0.5, ..OnGround::default() });
    let leaning = add(&mut world, "leaning", Vec3::new(0., 0., 3.));
    world.insert(leaning, OnGround { lean: 1., ..OnGround::default() });
    let mut store = Store::default();
    let settle = |world: &mut World, store: &mut Store| {
        let grounds = store.grounds(world, &Files);
        stand(world, &grounds, |_, _| 0.25, |world, entity| world.name(entity) == Some("post"));
    };
    settle(&mut world, &mut store);
    let place = |world: &World, entity| world.global(entity);
    let high = store.grounds(&world, &Files).at(Vec3::new(16., 0., 3.)).unwrap();
    assert!((place(&world, post).origin.y - high.at.y - 0.75).abs() < 1e-4);
    let slope = store.grounds(&world, &Files).at(Vec3::new(0., 0., 3.)).unwrap();
    assert!((place(&world, leaning).basis * Vec3::UP - slope.normal).length() < 1e-3 && slope.slope() > 10.);
    // What moves by itself is only put there once, all else follows.
    for entity in [post, leaning] {
        world.get_mut::<Transform>(entity).unwrap().position.x = -8.;
    }
    settle(&mut world, &mut store);
    assert!(place(&world, post).origin.y > 10. && place(&world, leaning).origin.y < 8.);

    let grove = add(&mut world, "grove", Vec3::new(2., 1., 0.));
    world.attach(grove, Some(ground)).unwrap();
    world.insert(grove, Scatter { prefabs: vec!["oak".into()], density: 0.5, ..Scatter::default() });
    let plant = |world: &mut World, store: &mut Store| {
        agentengine_land::plant(world, store, &Files, |world, name, place| {
            let entity = world.spawn(name);
            world.insert(entity, place);
            Some(entity)
        });
        world.children(grove).to_vec()
    };
    let trees = plant(&mut world, &mut store);
    assert!(trees.len() > 5);
    let grounds = store.grounds(&world, &Files);
    for tree in &trees {
        let at: Transform3D = place(&world, *tree);
        assert!((grounds.at(at.origin).unwrap().at - at.origin).length() < 1e-3);
    }
    // One that was cut stays away until the scatter is another one.
    world.despawn(trees[0]);
    assert_eq!(plant(&mut world, &mut store), trees[1..]);
    world.get_mut::<Scatter>(grove).unwrap().prefabs.clear();
    assert!(plant(&mut world, &mut store).is_empty());
}

#[test]
fn decals_fade_and_are_never_too_many() {
    let mut world = world();
    let look = Decal { life: 1., fade: 0.5, ..Decal::named("scorch").unwrap() };
    let one = play(&mut world, look, Vec3::ZERO, Vec3::RIGHT, 2., 10);
    // It looks at the wall, and up stays up.
    let place = world.global(one);
    assert!((place.basis * Vec3::UP - Vec3::RIGHT).length() < 1e-6);
    assert!((place.basis * Vec3::FORWARD - Vec3::UP).length() < 1e-6);
    let strength = |world: &World, tick: f64| world.get::<Decal>(one).unwrap().strength(tick);
    assert_eq!([strength(&world, 70.), strength(&world, 85.), strength(&world, 100.)], [1., 0.5, 0.]);
    sweep(&mut world, 99);
    assert!(world.contains(one));
    sweep(&mut world, 100);
    assert!(!world.contains(one));
    // A decal of a scene begins when it is first seen.
    let sign = add(&mut world, "sign", Vec3::ZERO);
    world.insert(sign, Decal { life: 1., ..Decal::default() });
    sweep(&mut world, 200);
    sweep(&mut world, 259);
    assert!(world.has::<Decal>(sign));
    sweep(&mut world, 261);
    assert!(!world.has::<Decal>(sign) && world.contains(sign));
    for i in 0..MOST_PLAYED as u64 + 20 {
        play(&mut world, Decal::default(), Vec3::ZERO, Vec3::UP, 1., i);
    }
    let since: Vec<u64> = world.all::<Decal>().map(|(_, decal)| decal.since.unwrap()).collect();
    assert_eq!((since.len(), since.iter().min()), (MOST_PLAYED, Some(&20)));
    assert!(DECALS.iter().all(|name| Decal::named(name).is_some()));
}
