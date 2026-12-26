//! Scene files as a game uses them, with small components of its own.
mod again;
mod also;
mod check;
mod load;
mod look;
mod maker;
mod put;
mod random;
mod reload;
mod speed;
mod text;
mod write;

use agentengine_core::{Color, Fault, Vec3};
use agentengine_reflect::*;
use agentengine_scene::*;
use agentengine_world::*;
use std::collections::BTreeMap;

/// Can be hurt.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
struct Health {
    #[reflect(min = 0, max = 1000)]
    now: i32,
    #[reflect(default = 100)]
    most: i32,
}

/// Shoots.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
struct Gun {
    damage: f32,
    paint: Color,
    offset: Vec3,
    mode: Mode,
    owner: Option<Entity>,
    aims: Vec<Entity>,
    ammo: BTreeMap<String, u32>,
    label: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
enum Mode {
    #[default]
    Single,
    Burst {
        count: u32,
        #[reflect(default = 0.5)]
        delay: f32,
    },
    Guards(Entity),
}

#[derive(Clone, Debug, PartialEq, Reflect, Component)]
struct Hunts(Entity);
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
struct Likes(BTreeMap<Entity, i32>);
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
struct Solid;

fn types() -> Types {
    let mut types = Types::new();
    agentengine_scene::types(&mut types);
    types.add::<Health>().add::<Gun>().add::<Hunts>().add::<Likes>().add::<Solid>();
    types
}
fn empty() -> World {
    World::with_types(types())
}

const BOX: &str = "[solid]\n";
const GUN: &str = "gun = { damage = 5, paint = \"red\" }\n[parts.sight.transform]\nposition = [0, 0.1, 0]\n";
const HERO: &str = r#"
health = { now = 80 }
[transform]
position = [0, 1, 0]
[parts.gun]
prefab = "gun"
at = [0.5, 0, 0]
gun = { owner = ".." }
"#;

/// A scene called `level`, with some prefabs that all tests can use.
fn scenes(level: &str) -> Scenes {
    more(&[("scenes/level.toml", level)])
}
fn more(files: &[(&str, &str)]) -> Scenes {
    let usual = [("prefabs/box.toml", BOX), ("prefabs/gun.toml", GUN), ("prefabs/hero.toml", HERO)];
    Scenes::from_texts(usual.iter().chain(files).copied())
}
fn load(level: &str) -> World {
    loads(&scenes(level))
}
fn loads(scenes: &Scenes) -> World {
    let mut world = empty();
    scenes.load(&mut world, "level").unwrap();
    world
}

/// All faults, or all warnings, one in a line.
fn told(scenes: &Scenes, warnings: bool) -> String {
    let faults = scenes.check(&types());
    let faults = faults.iter().filter(|fault| is_warning(fault) == warnings).map(|fault| fault.to_string());
    faults.collect::<Vec<_>>().join("\n")
}

fn get<T: Component>(world: &World, name: &str) -> T {
    let entity = world.find(name).unwrap_or_else(|| panic!("no {name}"));
    world.get::<T>(entity).unwrap_or_else(|| panic!("{name} has no {}", T::NAME)).clone()
}
fn place(world: &World, name: &str) -> [f32; 3] {
    let Vec3 { x, y, z } = get::<Transform>(world, name).position;
    [x, y, z]
}
fn names(world: &World) -> String {
    let names = world.all::<Origin>().map(|(entity, _)| world.label(entity)).filter(|name| !name.starts_with("scene."));
    names.collect::<Vec<_>>().join(" ")
}
