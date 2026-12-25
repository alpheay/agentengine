//! Characters in space.
#![cfg(feature = "space")]
mod common;
use agentengine_core::{Quat, Vec3};
use agentengine_physics::{Body, Character, Collider, Shape};
use agentengine_world::{Entity, Transform};
use common::{Scene, at, near};

fn character(scene: &mut Scene, x: f32, y: f32, z: f32) -> Entity {
    let hero = scene.world.spawn("hero");
    scene.world.with(hero, at(x, y, z)).with(hero, Character::default());
    hero
}
fn of(scene: &mut Scene, hero: Entity) -> &mut Character {
    scene.world.get_mut::<Character>(hero).unwrap()
}
fn walk(scene: &mut Scene, hero: Entity, x: f32, z: f32) {
    of(scene, hero).walk = Vec3::new(x, 0., z);
}
/// Ground that rises towards positive X, through the origin.
fn slope(scene: &mut Scene, degrees: f32) {
    let angle = degrees.to_radians();
    let turn = Quat::from_euler(Vec3::new(0., 0., angle));
    let place = Transform { position: turn * Vec3::new(0., -0.5, 0.), rotation: turn, scale: Vec3::ONE };
    scene.add("slope", place, None, Collider::cuboid(Vec3::new(60., 1., 10.)));
}

#[test]
fn it_stands_walks_and_jumps() {
    let mut scene = Scene::with_floor();
    let hero = character(&mut scene, 0., 1.5, 0.);
    scene.run(60);
    // It has got a capsule, and stands a centimetre above the ground.
    assert_eq!(scene.world.get::<Collider>(hero).unwrap().shape, Shape::Capsule { radius: 0.35, height: 1.8 });
    near(scene.place(hero).y, 0.91, 2e-3);
    let floor = scene.world.find("floor").unwrap();
    assert!(of(&mut scene, hero).on_ground && of(&mut scene, hero).ground == Some(floor));

    walk(&mut scene, hero, 3., 4.);
    scene.run(60);
    let place = scene.place(hero);
    near(place.length() as f32, (25. * 0.96 + 0.9f32 * 0.9).sqrt(), 0.3);
    near(of(&mut scene, hero).velocity.length() as f32, 5., 1e-3);
    walk(&mut scene, hero, 0., 0.);
    scene.run(20);
    let stop = scene.place(hero);
    scene.run(20);
    assert_eq!(scene.place(hero), stop);

    of(&mut scene, hero).jump = 5.;
    let mut highest = 0f32;
    let mut air = 0;
    for _ in 0..80 {
        scene.run(1);
        highest = highest.max(scene.place(hero).y - stop.y);
        air += usize::from(!of(&mut scene, hero).on_ground);
        // Holding the key does not fly.
        of(&mut scene, hero).jump = if air < 30 { 5. } else { 0. };
    }
    near(highest, 1.27, 0.02);
    near(air as f32, 61., 2.);
    assert!(of(&mut scene, hero).on_ground);
}

#[test]
fn slopes_up_to_the_steepest() {
    for (degrees, climbs) in [(30., true), (48., true), (55., false), (75., false)] {
        let mut scene = Scene::new();
        slope(&mut scene, degrees);
        // The slope starts from flat ground.
        scene.add("floor", at(-20., -0.5, 0.), None, Collider::cuboid(Vec3::new(40., 1., 10.)));
        let hero = character(&mut scene, -2., 0.92, 0.);
        scene.run(5);
        walk(&mut scene, hero, 4., 0.);
        scene.run(120);
        let place = scene.place(hero);
        assert_eq!(place.y > 2., climbs, "{degrees}: {place:?}");
        if climbs {
            // As fast on the slope as on the flat: 8 metres in all.
            let way = 2. + place.x / degrees.to_radians().cos();
            near(way, 8., 0.5);
            // It does not slide down.
            walk(&mut scene, hero, 0., 0.);
            scene.run(20);
            let stop = scene.place(hero);
            scene.run(60);
            near(scene.place(hero).x, stop.x, 1e-3);
            // It follows the ground down without leaving it.
            walk(&mut scene, hero, -4., 0.);
            for _ in 0..40 {
                scene.run(1);
                assert!(of(&mut scene, hero).on_ground);
            }
        } else {
            assert!(place.y < 1.3, "{degrees}: {place:?}");
        }
    }
    // On something too steep it slides down.
    let mut scene = Scene::new();
    slope(&mut scene, 60.);
    let hero = character(&mut scene, 2., 6., 0.);
    scene.run(90);
    assert!(!of(&mut scene, hero).on_ground && scene.place(hero).x < 0., "{:?}", scene.place(hero));
}

#[test]
fn steps_and_edges() {
    // Stairs of 0.25 metres.
    let mut scene = Scene::with_floor();
    for i in 0..8 {
        let top = 0.25 * (i + 1) as f32;
        let size = Vec3::new(0.4, top, 4.);
        scene.add("stair", at(2. + 0.4 * i as f32, top / 2., 0.), None, Collider::cuboid(size));
    }
    scene.add("landing", at(7., 1., 0.), None, Collider::cuboid(Vec3::new(4., 2., 4.)));
    let hero = character(&mut scene, 0., 0.92, 0.);
    scene.run(5);
    walk(&mut scene, hero, 3., 0.);
    for _ in 0..115 {
        scene.run(1);
        assert!(of(&mut scene, hero).on_ground, "{:?}", scene.place(hero));
    }
    let top = scene.place(hero);
    near(top.y, 2.91, 0.01);
    near(top.x, 5.4, 0.3);
    // And down again, without flying off.
    walk(&mut scene, hero, -3., 0.);
    for _ in 0..115 {
        scene.run(1);
        let place = scene.place(hero);
        assert!(of(&mut scene, hero).on_ground || place.y < 1., "{place:?}");
    }
    near(scene.place(hero).y, 0.91, 0.01);

    // A step of half a metre is a wall, for a capsule and for a box.
    for collider in [Collider::capsule(0.35, 1.8), Collider::cuboid(Vec3::new(0.7, 1.8, 0.7))] {
        for (height, climbs) in [(0.28, true), (0.5, false)] {
            let mut scene = Scene::with_floor();
            scene.add("step", at(4., height / 2., 0.), None, Collider::cuboid(Vec3::new(4., height, 4.)));
            let hero = character(&mut scene, 0., 0.92, 0.);
            scene.world.insert(hero, collider.clone());
            scene.run(5);
            walk(&mut scene, hero, 3., 0.);
            scene.run(80);
            let place = scene.place(hero);
            assert_eq!(place.y > 0.92, climbs, "{height} {collider:?}: {place:?}");
            assert_eq!(of(&mut scene, hero).wall.is_some(), !climbs);
            if climbs {
                near(place.x, 4., 0.3);
                near(place.y, 0.91 + height, 0.01);
            }
        }
    }
}

#[test]
fn walls_turn_it_aside() {
    let mut scene = Scene::with_floor();
    scene.add("wall", at(2., 1., 0.), None, Collider::cuboid(Vec3::new(1., 3., 20.)));
    scene.add("wall", at(0., 1., 6.), None, Collider::cuboid(Vec3::new(20., 3., 1.)));
    let hero = character(&mut scene, 0., 0.91, 0.);
    walk(&mut scene, hero, 3., 3.);
    scene.run(70);
    // Along the first wall, at half of the way.
    near(scene.place(hero).x, 1.14, 0.01);
    near(scene.place(hero).z, 3.5, 0.2);
    assert_eq!(of(&mut scene, hero).wall, Some(Vec3::LEFT));
    near(of(&mut scene, hero).velocity.x, 0., 1e-3);
    scene.run(60);
    let corner = scene.place(hero);
    near(corner.z, 5.14, 0.01);
    scene.run(60);
    // It does not tremble in the corner.
    assert!(scene.place(hero).distance_to(corner) < 1e-3);
    // Fast ones do not go through.
    walk(&mut scene, hero, 0., 0.);
    of(&mut scene, hero).velocity = Vec3::new(400., 0., 0.);
    scene.run(5);
    near(scene.place(hero).x, 1.14, 0.01);
}

#[test]
fn moving_ground_takes_it_along() {
    let mut scene = Scene::with_floor();
    let lift = scene.add("lift", at(0., 1., 0.), Some(Body::kinematic()), Collider::cuboid(Vec3::new(4., 0.2, 4.)));
    let hero = character(&mut scene, 1., 2.01, 0.);
    scene.run(10);
    assert_eq!(of(&mut scene, hero).ground, Some(lift));
    scene.body(lift).velocity = Vec3::new(2., 1., 0.);
    for _ in 0..60 {
        scene.run(1);
        assert!(of(&mut scene, hero).on_ground);
    }
    near(scene.place(hero).x, 3., 0.02);
    near(scene.place(hero).y, 3.01, 0.02);
    let (under, floor) = (scene.place(hero), scene.world.find("floor").unwrap());
    near((scene.physics.velocity_at(lift, under) - Vec3::new(2., 1., 0.)).length() as f32, 0., 1e-3);
    assert_eq!(scene.physics.velocity_at(floor, under), Vec3::ZERO);
    near(of(&mut scene, hero).velocity.length() as f32, 0., 1e-3);
    // Down faster than it falls.
    scene.body(lift).velocity = Vec3::new(0., -3., 0.);
    for _ in 0..30 {
        scene.run(1);
        assert!(of(&mut scene, hero).on_ground);
    }
    // It turns with the ground about its middle.
    scene.body(lift).velocity = Vec3::ZERO;
    scene.body(lift).spin = Vec3::new(0., 90., 0.);
    let middle = scene.place(lift);
    scene.run(60);
    let seen = scene.place(hero) - middle;
    near(seen.x, 0., 0.03);
    near(seen.z, -1., 0.03);
    // A jump keeps the speed of the ground.
    scene.body(lift).spin = Vec3::ZERO;
    scene.body(lift).velocity = Vec3::new(4., 0., 0.);
    scene.run(1);
    of(&mut scene, hero).jump = 5.;
    of(&mut scene, hero).air_acceleration = 0.;
    scene.run(30);
    let seen = scene.place(hero) - scene.place(lift);
    near(seen.x, 0., 0.1);
    near(of(&mut scene, hero).velocity.x, 4., 1e-3);
    scene.run(40);
    assert!(of(&mut scene, hero).on_ground);
    near(of(&mut scene, hero).velocity.x, 0., 1e-3);
    // Something that moves into it pushes it aside.
    let mut scene = Scene::with_floor();
    let hero = character(&mut scene, 0., 0.91, 0.);
    let press = scene.add("press", at(-3., 1., 0.), Some(Body::kinematic()), Collider::cuboid(Vec3::new(1., 2., 4.)));
    scene.body(press).velocity = Vec3::new(3., 0., 0.);
    scene.run(90);
    near(scene.place(hero).x, scene.place(press).x + 0.85, 0.06);
}

#[test]
fn it_pushes_and_weighs() {
    let mut scene = Scene::with_floor();
    let light = scene.crate_at(2., 0.5, 0.);
    let heavy = scene.crate_at(2., 0.5, 5.);
    scene.body(light).mass = 10.;
    scene.body(heavy).mass = 2000.;
    let hero = character(&mut scene, 0., 0.91, 0.);
    let other = character(&mut scene, 0., 0.91, 5.);
    walk(&mut scene, hero, 3., 0.);
    walk(&mut scene, other, 3., 0.);
    scene.run(120);
    assert!(scene.place(light).x > 3.5, "{:?}", scene.place(light));
    assert!(scene.place(hero).x < scene.place(light).x - 0.8);
    near(scene.place(heavy).x, 2., 0.01);
    near(scene.place(other).x, 1.14, 0.02);
    // It stands on bodies, and they can come to rest below it.
    let mut scene = Scene::with_floor();
    let crate_ = scene.crate_at(0., 0.5, 0.);
    let hero = character(&mut scene, 0., 2.5, 0.);
    scene.run(200);
    assert_eq!(of(&mut scene, hero).ground, Some(crate_));
    near(scene.place(hero).y, 1.91, 0.02);
    assert!(scene.physics.is_asleep(crate_));
    // A blow throws it.
    scene.physics.hit(hero, Vec3::new(400., 400., 0.));
    scene.run(2);
    assert!(!of(&mut scene, hero).on_ground && of(&mut scene, hero).velocity.y > 4.);
}

#[test]
fn the_size_of_a_ground_or_a_wall_does_not_matter() {
    let ground = |side: f32| {
        let half = side / 2.;
        let corners = [(-half, -half), (half, -half), (half, half), (-half, half)].map(|(x, z)| Vec3::new(x, 0., z));
        let below = corners.map(|corner| corner - Vec3::UP);
        let mesh = Shape::Mesh { points: corners.to_vec(), triangles: vec![[0, 2, 1], [0, 3, 2]] };
        [
            (Collider::cuboid(Vec3::new(side, 1., side)), -0.5),
            (Collider::cuboid(Vec3::ONE * f64::from(side)), -half),
            (Collider::hull(corners.into_iter().chain(below).collect()), 0.),
            (mesh.into(), 0.),
        ]
    };
    for (collider, y) in [20., 60., 200.].into_iter().flat_map(ground).chain([ground(4000.)[0].clone()]) {
        for speed in [0.4, 1.7, 3.35, 5.] {
            for (x, z) in [(1., 0.), (0.6, 0.8), (-0.28, 0.96)] {
                let mut scene = Scene::new();
                scene.add("ground", at(0., y, 0.), None, collider.clone());
                let hero = character(&mut scene, 0., 0.92, 0.);
                scene.run(5);
                walk(&mut scene, hero, x * speed, z * speed);
                for _ in 0..90 {
                    scene.run(1);
                    let place = scene.place(hero);
                    assert!(
                        of(&mut scene, hero).on_ground && (0.88..0.93).contains(&place.y),
                        "{place:?} {:?} at {speed} on {collider:?}",
                        of(&mut scene, hero)
                    );
                }
                let gone = scene.place(hero).dot(Vec3::new(x, 0., z)) as f32;
                assert!(gone > speed * 1.35, "{gone} at {speed} on {collider:?}");
            }
        }
    }
    // Along a wall, and down beside it.
    for side in [20., 200., 1000.] {
        for speed in [1.7, 3.35, 5.] {
            let mut scene = Scene::with_floor();
            scene.add("wall", at(0.9, 0., 0.), None, Collider::cuboid(Vec3::new(1., side, side)));
            let hero = character(&mut scene, 0., 3., 0.);
            walk(&mut scene, hero, speed, speed);
            scene.run(120);
            let place = scene.place(hero);
            near(place.x, 0.04, 0.011);
            near(place.y, 0.91, 0.02);
            assert!(place.z > speed * 1.6, "{place:?} at {speed} beside {side}");
        }
    }
}

#[test]
fn it_crouches_under_things_and_slides_down_what_is_steep() {
    let mut scene = Scene::with_floor();
    scene.add("beam", at(3., 1.8, 0.), None, Collider::cuboid(Vec3::new(2., 1., 4.)));
    scene.add("board", at(7., 1.5, 0.), None, Collider::cuboid(Vec3::new(2., 0.1, 4.)).one_way());
    let hero = character(&mut scene, 0., 0.92, 0.);
    scene.run(5);
    walk(&mut scene, hero, 3., 0.);
    scene.run(60);
    near(scene.place(hero).x, 1.64, 0.02);
    let height = |scene: &Scene| match scene.world.get::<Collider>(hero).unwrap().shape {
        Shape::Capsule { height, .. } => height,
        _ => 0.,
    };
    // Its feet stay where they are, and below the beam it cannot get up.
    of(&mut scene, hero).crouch = Some(1.1);
    let feet = scene.place(hero).y;
    scene.run(20);
    assert_eq!((height(&scene), of(&mut scene, hero).on_ground), (1.1, true));
    near(scene.place(hero).y, feet, 1e-3);
    of(&mut scene, hero).crouch = None;
    scene.run(10);
    assert_eq!(height(&scene), 1.1);
    for _ in 0..60 {
        scene.run(1);
        let (x, height) = (scene.place(hero).x, height(&scene));
        assert!(height == 1.1 || x > 4.3, "it stands up inside the beam at {x}");
        assert!(height == 1.8 || x < 4.45, "it does not stand up at {x}");
    }
    let hero_now = of(&mut scene, hero).clone();
    assert_eq!((hero_now.tall, hero_now.on_ground), (None, true));
    assert_eq!(scene.world.get::<Collider>(hero).unwrap().offset, Vec3::ZERO);
    // A platform from below is no roof.
    walk(&mut scene, hero, 0., 0.);
    *scene.world.get_mut::<Transform>(hero).unwrap() = at(7., 0.91, 0.);
    of(&mut scene, hero).crouch = Some(0.8);
    scene.run(5);
    of(&mut scene, hero).crouch = None;
    scene.run(5);
    assert_eq!(height(&scene), 1.8);

    // Too steep: it slides, knows on what, and stands again below.
    let mut scene = Scene::with_floor();
    slope(&mut scene, 60.);
    let hero = character(&mut scene, 2., 5., 0.);
    scene.run(20);
    let normal = of(&mut scene, hero).steep.unwrap();
    near(normal.y, 0.5, 0.01);
    assert!(normal.x < -0.8 && !of(&mut scene, hero).on_ground);
    scene.run(130);
    assert!(of(&mut scene, hero).on_ground && of(&mut scene, hero).steep.is_none());
}

#[test]
fn others_and_one_way_platforms() {
    let mut scene = Scene::with_floor();
    let a = character(&mut scene, -2., 0.91, 0.);
    let b = character(&mut scene, 2., 0.91, 0.);
    walk(&mut scene, a, 3., 0.);
    walk(&mut scene, b, -3., 0.);
    scene.run(90);
    let gap = scene.place(b).x - scene.place(a).x;
    near(gap, 0.71, 0.01);

    let mut scene = Scene::with_floor();
    let board = scene.add("board", at(0., 1.2, 0.), None, Collider::cuboid(Vec3::new(4., 0.1, 4.)).one_way());
    let hero = character(&mut scene, 0., 0.91, 0.);
    scene.run(5);
    of(&mut scene, hero).jump = 7.;
    scene.run(90);
    assert_eq!(of(&mut scene, hero).ground, Some(board));
    near(scene.place(hero).y, 1.25 + 0.91, 0.01);
    walk(&mut scene, hero, 1., 0.);
    scene.run(30);
    assert!(of(&mut scene, hero).on_ground);
    of(&mut scene, hero).drop = true;
    scene.run(60);
    near(scene.place(hero).y, 0.91, 0.01);
}

#[test]
fn flying_and_sensors() {
    let mut scene = Scene::with_floor();
    let hero = character(&mut scene, 0., 3., 0.);
    of(&mut scene, hero).gravity_scale = 0.;
    let zone = scene.add("zone", at(3., 4., 0.), None, Collider::ball(0.5).sensor());
    of(&mut scene, hero).walk = Vec3::new(3., 1., 0.);
    let mut entered = 0;
    for _ in 0..60 {
        scene.run(1);
        entered += scene.physics.entered(zone).filter(|touch| touch.b == hero).count();
    }
    assert!(scene.place(hero).distance_to(Vec3::new(3., 4., 0.)) < 0.2);
    assert_eq!(entered, 1);
    // Bodies hit it like anything else, and the game is told.
    let ball = scene.add("ball", at(3., 7., 0.), Some(Body::dynamic()), Collider::ball(0.3));
    of(&mut scene, hero).walk = Vec3::ZERO;
    let mut hits = 0;
    for _ in 0..90 {
        scene.run(1);
        hits += scene.physics.entered(ball).filter(|touch| touch.b == hero).count();
    }
    assert!(hits >= 1);
    // A character can take a place that the game gives it, and has no body of its own.
    *scene.world.get_mut::<Transform>(hero).unwrap() = at(-5., 6., 0.);
    scene.run(1);
    near(scene.place(hero).x, -5., 0.05);
    scene.world.insert(hero, Body::dynamic());
    scene.problem("a character and a body");
}
