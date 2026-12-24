//! How long the physics takes. Run it in release:
//! `cargo run --release -p agentengine-physics --example physics_times`
use agentengine_core::{Vec2, Vec3};
use agentengine_physics::{Body, Character, Collider, Filter, Physics, Shape};
use agentengine_reflect::{Reflect, StateHash};
use agentengine_world::{Transform, World};
use std::time::Instant;

struct Scene {
    world: World,
    physics: Physics,
}

impl Scene {
    fn new(ground: Collider) -> Self {
        let mut scene = Self { world: World::new(), physics: Physics::new() };
        let entity = scene.world.spawn("ground");
        scene.world.with(entity, ground).with(entity, Transform::default());
        scene
    }
    fn on_a_floor() -> Self {
        Self::new(Collider::cuboid(Vec3::new(160., 1., 160.)))
    }
    fn on_hills() -> Self {
        let side = 161;
        let height = |i: usize| ((i % side) as f32 * 0.7).sin() * 0.4 + ((i / side) as f32 * 0.9).cos() * 0.4;
        let heights = (0..side * side).map(height).collect();
        Self::new(Shape::Heights { size: Vec2::splat(160.), columns: side as u32, heights }.into())
    }
    fn boxes(&mut self, side: usize, layers: usize, body: &Body) {
        for i in 0..side * side * layers {
            let (x, z, y) = (i % side, i / side % side, i / side / side);
            let shift = (y % 2) as f32 * 0.3;
            let at = |n: usize| (n as f32 - side as f32 / 2.) * 1.2 + shift;
            let entity = self.world.spawn_unnamed();
            let place = Transform::at(Vec3::new(at(x), 1.5 + y as f32 * 1.1, at(z)));
            self.world.with(entity, place).with(entity, body.clone()).with(entity, Collider::cuboid(Vec3::ONE));
        }
    }
    /// The middle and the slowest of some steps, in milliseconds.
    fn time(&mut self, steps: usize) -> String {
        let mut times: Vec<f64> = (0..steps)
            .map(|_| {
                let start = Instant::now();
                self.physics.step(&mut self.world);
                start.elapsed().as_secs_f64() * 1000.
            })
            .collect();
        times.sort_by(f64::total_cmp);
        format!("{:7.2} ms, at most {:7.2} ms", times[steps / 2], times[steps - 1])
    }
    fn counts(&self) -> String {
        let counts = agentengine_reflect::find(&self.physics, "counts").expect("it has counts")[0].1.clone();
        format!("{} moving, {} asleep, {} contacts", counts["moving"], counts["asleep"], counts["contacts"])
    }
    fn hash(&self) -> u64 {
        let mut hash = StateHash::new();
        self.physics.hash_state(&mut hash);
        hash.finish()
    }
}

fn once<T>(work: impl FnOnce() -> T) -> (f64, T) {
    let start = Instant::now();
    let result = work();
    (start.elapsed().as_secs_f64() * 1000., result)
}

fn main() {
    for (side, layers) in [(10, 10), (25, 8)] {
        let mut scene = Scene::on_hills();
        scene.boxes(side, layers, &Body { can_sleep: false, ..Body::dynamic() });
        scene.time(60);
        let time = scene.time(120);
        println!("{:5} active boxes: {time} ({})", side * side * layers, scene.counts());
        println!("      hash after 180 steps: {:016x}", scene.hash());
    }

    let mut pile = Scene::on_a_floor();
    pile.boxes(25, 8, &Body::dynamic());
    let mut steps = 0;
    while steps < 1200 && (steps == 0 || !pile.counts().starts_with("0 ")) {
        pile.time(20);
        steps += 20;
    }
    println!(" 5000 boxes in a pile, at rest after {steps} steps: {} ({})", pile.time(120), pile.counts());
    let (time, _) = once(|| (0..10).map(|_| pile.hash()).fold(0, u64::wrapping_add));
    println!("      its hash {:.2} ms", time / 10.);
    let (time, save) = once(|| pile.physics.to_save().to_string());
    println!("      its save {time:.1} ms, {:.1} MB", save.len() as f64 / 1e6);
    let (time, _) = once(|| agentengine_reflect::load::<Physics>(save.as_bytes()).expect("it was just saved"));
    println!("      loading it {time:.1} ms");
    let (time, hits) = once(|| {
        let ray = |i: usize| {
            let from = Vec3::new((i % 100) as f32 * 0.35 - 17., 30., (i / 100) as f32 * 0.35 - 17.);
            pile.physics.ray(from, Vec3::new(0.2, -1., 0.1), 100., &Filter::default()).is_some()
        };
        (0..10_000).filter(|i| ray(*i)).count()
    });
    println!("      10000 rays into it {time:.2} ms ({hits} hit)");
    let boxes = pile.world.having::<&Body>();
    for entity in boxes {
        pile.world.get_mut::<Body>(entity).expect("it has one").can_sleep = false;
    }
    pile.time(5);
    println!("      the same pile when nothing may sleep: {}", pile.time(60));

    for (name, mut crowd) in [("a floor", Scene::on_a_floor()), ("hills", Scene::on_hills())] {
        crowd.boxes(10, 3, &Body::dynamic());
        for i in 0..100 {
            let hero = crowd.world.spawn_unnamed();
            let place = Transform::at(Vec3::new((i % 10) as f32 * 2.5 - 12., 6., (i / 10) as f32 * 2.5 - 12.));
            let walk = Vec3::new((i as f32).sin() * 3., 0., (i as f32).cos() * 3.);
            crowd.world.with(hero, place).with(hero, Character { walk, ..Character::default() });
        }
        crowd.time(60);
        println!("  100 characters among 300 boxes on {name}: {} ({})", crowd.time(120), crowd.counts());
        for hero in crowd.world.having::<&Character>() {
            crowd.world.despawn(hero);
        }
        println!("      the same without them: {}", crowd.time(120));
    }
}
