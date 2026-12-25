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
