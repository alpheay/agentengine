//! A small scene in space for the tests.
#![allow(dead_code)]
use agentengine_core::Vec3;
use agentengine_physics::{Body, Collider, Physics};
use agentengine_world::{Entity, Transform, World};

pub struct Scene {
    pub world: World,
    pub physics: Physics,
}

impl Scene {
    pub fn new() -> Self {
        Self { world: World::new(), physics: Physics::new() }
    }
    /// Ground with its top at 0.
    pub fn with_floor() -> Self {
        let mut scene = Self::new();
        scene.add("floor", at(0., -0.5, 0.), None, Collider::cuboid(Vec3::new(40., 1., 40.)));
        scene
    }
    pub fn add(&mut self, name: &str, place: Transform, body: Option<Body>, collider: Collider) -> Entity {
        let entity = self.world.spawn(name);
        self.world.with(entity, place).with(entity, collider);
        if let Some(body) = body {
            self.world.insert(entity, body);
        }
        entity
    }
    pub fn crate_at(&mut self, x: f32, y: f32, z: f32) -> Entity {
        self.add("crate", at(x, y, z), Some(Body::dynamic()), Collider::cuboid(Vec3::ONE))
    }
    pub fn run(&mut self, steps: usize) {
        for _ in 0..steps {
            self.physics.step(&mut self.world);
            assert_eq!(self.physics.problems(), []);
        }
    }
    pub fn place(&self, entity: Entity) -> Vec3 {
        self.world.get::<Transform>(entity).unwrap().position
    }
    pub fn body(&mut self, entity: Entity) -> &mut Body {
        self.world.get_mut(entity).unwrap()
    }
    pub fn problem(&mut self, text: &str) {
        self.physics.step(&mut self.world);
        let problems = self.physics.problems();
        assert!(problems.iter().any(|problem| problem.cause.contains(text)), "no `{text}` in {problems:?}");
    }
}

pub fn at(x: f32, y: f32, z: f32) -> Transform {
    Transform::at(Vec3::new(x, y, z))
}
pub fn near(a: f32, b: f32, tolerance: f32) {
    assert!((a - b).abs() <= tolerance, "{a} is not {b} (within {tolerance})");
}
