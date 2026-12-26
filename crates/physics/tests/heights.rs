//! Ground that is a list of heights.
#![cfg(feature = "space")]
mod common;
use agentengine_core::{Vec2, Vec3};
use agentengine_physics::{Body, Character, Collider, Filter, Shape};
use agentengine_world::Entity;
use common::{Scene, at, near};

const SIDE: u32 = 33;

/// 64 x 64 metres with a cell of two metres.
fn hills() -> (Scene, Entity) {
    let mut scene = Scene::new();
    let height = |i: u32| ((i % SIDE * 7 + i / SIDE * 5) % 9) as f32 * 0.15 + (i % SIDE) as f32 * 0.2;
    let heights: Vec<f32> = (0..SIDE * SIDE).map(height).collect();
    scene.physics.add_heights("hills", Vec2::splat(64.), SIDE, &heights);
    let shape = Shape::Model { name: "hills".into(), hull: false };
    let land = scene.add("land", at(0., 1., 0.), None, Collider { shape, ..Collider::default() });
    (scene, land)
}

#[test]
fn heights_are_rows_from_north_to_south() {
    let (mut scene, land) = hills();
    scene.run(1);
    // The fourth from the west in the third row from the north.
    let hit = scene.physics.ray(Vec3::new(-26., 50., -28.), Vec3::DOWN, 100., &Filter::default()).unwrap();
    assert_eq!(hit.entity, land);
    near(hit.point.y, 1. + ((3 * 7 + 2 * 5) % 9) as f32 * 0.15 + 0.6, 1e-3);
    // They come back in the same order, for a mesh to walk on.
    let found = scene.physics.heights(land).unwrap();
    assert_eq!((found.columns, found.size, found.place.origin), (SIDE, Vec2::splat(64.), Vec3::new(0., 1., 0.)));
    near(found.heights[2 * SIDE as usize + 3], hit.point.y - 1., 1e-3);
}

#[test]
fn the_nearest_place_is_found_from_near_and_far() {
    let (mut scene, land) = hills();
    let post = scene.add("post", at(3., 9., 3.), None, Collider::ball(0.5));
    scene.run(1);
    let (physics, all) = (&scene.physics, Filter::default());
    let ground = physics.surface(land).unwrap();
    let flat = |place: Vec3| Vec3::new(place.x, 0., place.z);
    let places = [[5., 3., 5.], [-20.3, 14., 7.7], [30., 60., -40.], [3., 11., 3.4], [-8., 2., 0.1]];
    for (i, from) in places.map(Vec3::from).into_iter().enumerate() {
        let hit = physics.closest(from, 200., &all).unwrap();
        // None of the corners is nearer, and the place is on the ground.
        let corner =
            ground.points.iter().map(|point| f64::from(point.distance_to(from) as f32)).fold(f64::MAX, f64::min);
        assert!(f64::from(hit.distance) <= corner + 1e-3, "{i}: {hit:?}, {corner}");
        assert_eq!(hit.entity, if i == 3 { post } else { land }, "{i}");
        if hit.entity == land {
            let below =
                physics.ray(flat(hit.point) + Vec3::UP * 80., Vec3::DOWN, 100., &all.clone().without(post)).unwrap();
            near(below.point.y, hit.point.y, 2e-2);
        }
        // What is out of reach does not count.
        assert_eq!(physics.closest(from, hit.distance + 0.01, &all), Some(hit), "{i}");
        assert_eq!(physics.closest(from, hit.distance - 0.01, &all), None, "{i}");
    }
    assert_eq!(physics.closest(Vec3::UP * 30., f32::INFINITY, &all.without(post)).unwrap().entity, land);
}

#[test]
fn bodies_and_characters_stay_on_top_of_it() {
    let (mut scene, _) = hills();
    let ball = scene.add("ball", at(5., 12., 5.), Some(Body::dynamic()), Collider::ball(0.4));
    let heroes: Vec<Entity> = (0..16)
        .map(|i| {
            let hero = scene.world.spawn(&format!("hero-{i}"));
            let (x, z) = ((i % 4) as f32 * 9. - 13.5, (i / 4) as f32 * 9. - 13.5);
            scene.world.with(hero, at(x, 12., z)).with(hero, Character::default());
            hero
        })
        .collect();
    for step in 0..600 {
        for (i, hero) in heroes.iter().enumerate() {
            let turn = i as f32 + (step / 120) as f32 * 1.9;
            scene.world.get_mut::<Character>(*hero).unwrap().walk = Vec3::new(turn.cos() * 2., 0., turn.sin() * 2.);
        }
        scene.run(1);
    }
    let physics = scene.physics.clone();
    for hero in heroes {
        let character = scene.world.get::<Character>(hero).unwrap();
        assert!(character.on_ground, "{:?}", scene.place(hero));
    }
    assert!(scene.place(ball).y > 0.);
    // A shape that nobody names any more goes, and a copy still has it.
    scene.physics.keep_models(|name| name != "hills");
    assert!(!scene.physics.has_model("hills") && physics.has_model("hills"));
}

/// The next level brings a world with as many colliders as the last one had.
#[test]
fn the_ground_of_another_world_is_taken_over() {
    let ground = |bump: f32| {
        let mut heights = vec![0.; 33 * 33];
        // Between those that are looked at in every step.
        heights[16 * 33 + 17] = bump;
        let mut scene = Scene::new();
        let shape = agentengine_physics::Shape::Heights { size: Vec2::splat(64.), columns: 33, heights };
        scene.add("land", at(0., 0., 0.), None, shape.into());
        scene
    };
    let (mut scene, next) = (ground(0.), ground(5.));
    scene.run(1);
    scene.world = next.world;
    scene.run(1);
    let hit = scene.physics.ray(Vec3::new(2., 50., 0.), Vec3::DOWN, 100., &Filter::default()).unwrap();
    near(hit.point.y, 5., 1e-3);
}
