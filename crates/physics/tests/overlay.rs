//! What the overlay shows, drawn without a renderer. `PICTURES=<folder>` keeps the pictures.
#![cfg(all(feature = "space", feature = "flat"))]
use agentengine_core::{Color, Vec2, Vec3};
use agentengine_physics::*;
use agentengine_testkit::Image;
use agentengine_world::{Entity, Transform, Transform2, World};

const WIDTH: u32 = 900;
const HEIGHT: u32 = 560;

/// Lines from pixel to pixel on dark ground.
fn draw(name: &str, lines: impl Iterator<Item = (Vec2, Vec2, Color)>) -> Image {
    let mut pixels = [24u8, 26, 32, 255].repeat((WIDTH * HEIGHT) as usize);
    for (from, to, color) in lines {
        let steps = ((to.x - from.x).abs().max((to.y - from.y).abs()).ceil() as usize).clamp(1, 4000);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let (x, y) = (from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            if x >= 0. && y >= 0. && (x as u32) < WIDTH && (y as u32) < HEIGHT {
                let at = (y as u32 * WIDTH + x as u32) as usize * 4;
                let bytes = [color.r, color.g, color.b].map(|part| (part * 255.) as u8);
                pixels[at..at + 3].copy_from_slice(&bytes);
            }
        }
    }
    let image = Image { width: WIDTH, height: HEIGHT, rgba: pixels };
    if let Some(folder) = std::env::var_os("PICTURES") {
        image.write_png(std::path::Path::new(&folder).join(name)).unwrap();
    }
    image
}
fn count(lines: impl Iterator<Item = Color>, color: [f32; 3]) -> usize {
    lines.filter(|line| [line.r, line.g, line.b] == color).count()
}
const RED: [f32; 3] = [1., 0.2, 0.2];
const PINK: [f32; 3] = [0.95, 0.35, 0.95];
const YELLOW: [f32; 3] = [1., 0.9, 0.2];

#[test]
fn a_picture_of_space() {
    let (mut world, mut physics) = (World::new(), Physics::new());
    let mut add = |name: &str, place: [f32; 3], body: Option<Body>, collider: Collider| -> Entity {
        let entity = world.spawn(name);
        world.with(entity, Transform::at(Vec3::new(place[0], place[1], place[2]))).with(entity, collider);
        if let Some(body) = body {
            world.insert(entity, body);
        }
        entity
    };
    let dynamic = || Some(Body::dynamic());
    add("floor", [0., -0.25, 0.], None, Collider::cuboid(Vec3::new(14., 0.5, 8.)));
    let hills = (0..49).map(|i| ((i % 7) as f32 * 1.1).sin() * 0.4 + 0.5 + (i / 7) as f32 * 0.1).collect();
    add("hills", [-4.5, 0., -1.5], None, Shape::Heights { size: Vec2::new(4., 4.), columns: 7, heights: hills }.into());
    for (x, y) in (0..4).flat_map(|y| (0..4 - y).map(move |x| (x, y))) {
        add(
            "brick",
            [x as f32 * 1.02 - 1. + y as f32 * 0.5, 0.5 + y as f32, -2.],
            dynamic(),
            Collider::cuboid(Vec3::ONE),
        );
    }
    let simple = [
        Shape::Capsule { radius: 0.3, height: 1.4 },
        Shape::Cylinder { radius: 0.5, height: 1. },
        Shape::Cone { radius: 0.5, height: 1. },
        Shape::Ball { radius: 0.5 },
        Shape::Hull { points: vec![Vec3::ZERO, Vec3::RIGHT, Vec3::UP, Vec3::new(0., 0., 1.), Vec3::ONE] },
    ];
    for (i, shape) in simple.into_iter().enumerate() {
        add("thing", [i as f32 * 1.4 - 1., 1.2, 1.8], dynamic(), shape.into());
    }
    add("zone", [5.5, 1., 1.8], None, Collider::ball(0.9).sensor());
    let lift = add("lift", [-4.5, 1.5, 2.], Some(Body::kinematic()), Collider::cuboid(Vec3::new(2., 0.2, 2.)));
    let mut last = None;
    let mut links = Vec::new();
    for i in 0..4 {
        let link = add("link", [4. + i as f32 * 0.8, 4.5, -1.], dynamic(), Collider::capsule(0.12, 0.7));
        links.push((link, last.replace(link)));
    }
    for (link, before) in links {
        let joint = before.map_or(Joint::to_world(JointKind::Ball), |before| Joint::new(JointKind::Ball, before));
        world.insert(link, joint.at(Vec3::new(-0.4, 0., 0.)));
    }
    world.get_mut::<Body>(lift).unwrap().velocity = Vec3::new(0., 1., 0.);
    let hero = world.spawn("hero");
    world.with(hero, Transform::at(Vec3::new(-2.4, 1., 1.8))).with(hero, Character::default());
    world.get_mut::<Character>(hero).unwrap().walk = Vec3::new(0.5, 0., 0.);
    for _ in 0..45 {
        physics.step(&mut world);
    }
    assert_eq!(physics.problems(), []);

    let lines = physics.overlay(&Show::default());
    let colors = || lines.iter().map(|line| line.color);
    assert!(count(colors(), RED) > 20 && count(colors(), PINK) >= 8 && count(colors(), YELLOW) >= 4);
    // From above and in front, a little from the side.
    let eye = |p: Vec3| {
        let (x, z) = (p.x * 0.94 - p.z * 0.34, p.x * 0.34 + p.z * 0.94);
        let (y, depth) = (p.y * 0.9 - z * 0.42, 16. - (z * 0.9 + p.y * 0.42));
        Vec2::new(450. + x * 900. / depth, 330. - y * 900. / depth)
    };
    draw("space.png", lines.iter().map(|line| (eye(line.from), eye(line.to), line.color)));

    let shapes = physics.overlay(&Show::shapes());
    assert_eq!(count(shapes.iter().map(|line| line.color), RED), 0);
    let near = physics.overlay(&Show::shapes().around(Vec3::new(5.5, 1., 1.8), 0.1));
    assert!(!near.is_empty() && near.len() < shapes.len() / 3, "{} of {}", near.len(), shapes.len());
}

#[test]
fn a_picture_of_the_plane() {
    let (mut world, mut physics) = (World::new(), Physics2::new());
    let mut add = |name: &str, x: f32, y: f32, body: Option<Body2>, collider: Collider2| -> Entity {
        let entity = world.spawn(name);
        world.with(entity, Transform2::at(Vec2::new(x, y))).with(entity, collider);
        if let Some(body) = body {
            world.insert(entity, body);
        }
        entity
    };
    let dynamic = || Some(Body2::dynamic());
    let ground = [(-8., 1.5), (-5., 0.), (2., 0.), (5., 1.5), (8., 1.5)].map(|(x, y)| Vec2::new(x, y)).to_vec();
    add("ground", 0., 0., None, Collider2::line(ground));
    add("board", -3., 1.4, None, Collider2::rect(Vec2::new(2.5, 0.15)).one_way());
    for (x, y) in (0..4).flat_map(|y| (0..4 - y).map(move |x| (x, y))) {
        add("brick", x as f32 * 0.82 - 1.5 + y as f32 * 0.4, 0.4 + y as f32 * 0.8, dynamic(), {
            Collider2::rect(Vec2::splat(0.8))
        });
    }
    add("ball", 4., 3., dynamic(), Collider2::ball(0.4));
    add("pill", 6., 3., dynamic(), Collider2::capsule(0.3, 1.2));
    add("coin", 6.8, 2.4, None, Collider2::ball(0.3).sensor());
    let bob = add("bob", 3., 5., dynamic(), Collider2::ball(0.3));
    world.insert(
        bob,
        Joint2 { to_anchor: Some(Vec2::new(1.5, 5.)), ..Joint2::to_world(JointKind2::Rope { length: None }) },
    );
    let hero = world.spawn("hero");
    world.with(hero, Transform2::at(Vec2::new(-3., 2.6))).with(hero, Character2::default());
    for _ in 0..40 {
        physics.step(&mut world);
    }
    let lines = physics.overlay(&Show2::default());
    let colors = || lines.iter().map(|line| line.color);
    assert!(count(colors(), RED) > 10 && count(colors(), PINK) >= 2 && count(colors(), YELLOW) >= 2);
    let eye = |p: Vec2| Vec2::new(450. + p.x * 54., 420. - p.y * 54.);
    draw("plane.png", lines.iter().map(|line| (eye(line.from), eye(line.to), line.color)));
}
