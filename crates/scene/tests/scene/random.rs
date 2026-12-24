//! Random changes of random scenes: what is written has to give the same world again.
use super::write::same_content;
use super::*;
use agentengine_core::{Quat, Vec2};

const LEVELS: [&str; 3] = [
    r#"
# A comment.
include = "lights"
[values]
tall = 3
[entities.hero]
prefab = "hero"
at = [1, "$tall", 3]
health = { most = "$tall" } # Few.
[entities.crate]
prefab = "box"
at = { ring = 5, radius = 2.5, face = "in" }
parts.lid.gun = { owner = "..", aims = [".", "/hero.gun"] }
[entities.crate-2]
gun.damage = 3
[entities.wolf]
hunts = "hero"
likes = { hero = 1, "crate-3.lid" = 2 }
parent = "crate-1"
"#,
    r#"
[entities.boss]
prefab = "boss"
remove = ["parts.hat"]
parts.gun.gun = { ammo = { big = 2 }, mode = { guards = "wolf" } }
[entities.post]
at = [[0, 0, 0], [1, 0, 0], [2, 0, 0]]
transform = { scale = [2, 2, 2], rotation = [0, 45, 0] }
[entities.flat]
at = [3, 4]
[entities.wolf]
[entities.wolf.gun]
paint = "orange"
mode = { burst = { count = 3 } }
[entities.wolf.gun.ammo]
small = 1
[entities.wolf.transform]
position = [1, 2, 3]
"#,
    "",
];

fn files(level: &str) -> Scenes {
    more(&[
        ("scenes/level.toml", level),
        (
            "scenes/lights.toml",
            "[entities.sun]\nat = [0, 9, 0]\n[entities.lamp]\nprefab = \"box\"\nat = [[0, 0, 0], [5, 0, 0]]",
        ),
        (
            "prefabs/boss.toml",
            "extends = \"hero\"\nhealth.now = 500\ngun = { label = \"x\", ammo = { small = 1, big = 5 } }\nparts.hat.prefab = \"box\"",
        ),
    ])
}

/// `SEEDS=300..9000` looks for longer.
pub fn seeds(usual: std::ops::Range<u64>) -> std::ops::Range<u64> {
    let given = std::env::var("SEEDS").ok();
    let range = given.as_deref().and_then(|text| text.split_once(".."));
    range.map_or(usual, |(from, to)| from.parse().unwrap()..to.parse().unwrap())
}

struct Dice(Random);

impl Dice {
    fn upto(&mut self, n: usize) -> usize {
        self.0.whole(0, n as i64 - 1) as usize
    }
    fn one<T: Clone>(&mut self, list: &[T]) -> T {
        list[self.upto(list.len())].clone()
    }
    fn number(&mut self) -> f32 {
        let odd = [0., -0., 1., -1., 0.1, 1e-20, 3e20, 16_777_216., 1e-7, 0.30000001];
        match self.upto(4) {
            0 => self.one(&odd),
            1 => self.upto(40) as f32 - 20.,
            2 => self.upto(4000) as f32 / 100.,
            _ => self.0.range(-50., 50.) as f32,
        }
    }
    fn vector(&mut self) -> Vec3 {
        Vec3::new(self.number(), self.number(), self.number())
    }
    fn turn(&mut self) -> Quat {
        match self.upto(3) {
            0 => Quat::IDENTITY,
            1 => Quat::from_euler(Vec3::new(0., (self.upto(24) as f32 * 15.).to_radians(), 0.)),
            _ => Quat::from_euler(self.vector() * 0.05),
        }
    }
    fn text(&mut self) -> String {
        self.one(&["", "plain", "$tall", "$$", "two words", "a.b", "\"quoted\" 'text'", "line\nbreak \\ é", "7", "#"])
            .into()
    }
    fn color(&mut self) -> Color {
        match self.upto(3) {
            0 => Color::html(self.one(&["#ff8000", "#00000000", "#12345678", "#ffffff"])),
            1 => Color::rgb(0.25, 0.5, 1.0),
            _ => Color::new(self.number(), 0.3, 0.7, 1.),
        }
    }
    fn gun(&mut self, gun: &mut Gun, all: &[Entity]) {
        for _ in 0..=self.upto(3) {
            match self.upto(8) {
                0 => gun.damage = self.number(),
                1 => gun.paint = self.color(),
                2 => gun.offset = self.vector(),
                3 => {
                    gun.mode = match self.upto(3) {
                        0 => Mode::Single,
                        1 => Mode::Burst { count: self.upto(9) as u32, delay: self.one(&[0.5, 0.7]) },
                        _ => Mode::Guards(self.one(all)),
                    }
                }
                4 => gun.owner = (self.upto(3) > 0).then_some(self.one(all)),
                5 => gun.aims = (0..self.upto(4)).map(|_| self.one(all)).collect(),
                6 => match self.upto(3) {
                    0 => gun.ammo.clear(),
                    1 => drop(gun.ammo.insert(self.text(), self.upto(100) as u32)),
                    _ => drop(gun.ammo.pop_first()),
                },
                _ => gun.label = (self.upto(3) > 0).then_some(self.text()),
            }
        }
    }
    /// Change what an entity has, but not which ones there are.
    fn change(&mut self, world: &mut World, all: &[Entity]) {
        let entity = self.one(all);
        match self.upto(9) {
            0..=2 => {
                let mut transform = world.get::<Transform>(entity).copied().unwrap_or_default();
                match self.upto(4) {
                    0 => transform.rotation = self.turn(),
                    1 => transform.scale = self.vector(),
                    _ => transform.position = self.vector(),
                }
                world.insert(entity, transform);
            }
            3 => {
                let flat = Transform2 { degrees: self.number(), ..Transform2::at(Vec2::new(self.number(), 2.)) };
                world.insert(entity, flat);
            }
            4 => drop(world.insert(entity, Health { now: self.upto(1000) as i32, most: self.one(&[100, 200]) })),
            5 | 6 => {
                let mut gun = world.get::<Gun>(entity).cloned().unwrap_or_default();
                self.gun(&mut gun, all);
                world.insert(entity, gun);
            }
            7 => match self.upto(3) {
                0 => drop(world.insert(entity, Hunts(self.one(all)))),
                1 => {
                    let likes = (0..self.upto(3)).map(|_| (self.one(all), self.upto(5) as i32)).collect();
                    world.insert(entity, Likes(likes));
                }
                _ => drop(world.insert(entity, Solid)),
            },
            _ => match self.upto(5) {
                0 => drop(world.remove::<Transform>(entity)),
                1 => drop(world.remove::<Gun>(entity)),
                2 => drop(world.remove::<Health>(entity)),
                3 => drop(world.remove::<Hunts>(entity)),
                _ => drop(world.remove::<Solid>(entity)),
            },
        }
    }
}

fn all(world: &World) -> Vec<Entity> {
    world.all::<Origin>().filter(|(_, origin)| !origin.name.is_empty()).map(|(entity, _)| entity).collect()
}

#[test]
fn written_and_loaded_the_world_has_the_same_hash() {
    for seed in seeds(0..300) {
        let mut dice = Dice(Random::new(seed));
        let mut scenes = files(dice.one(&LEVELS[..2]));
        let mut world = loads(&scenes);
        let entities = all(&world);
        for _ in 0..=dice.upto(8) {
            dice.change(&mut world, &entities);
        }
        let done = scenes.to_text(&world, "level").unwrap();
        assert_eq!(done.notes, [""; 0], "seed {seed}\n{done}");
        let before = state_hash(&world);
        // What lives already has it all.
        let changes = scenes.reload(&mut world, &Edits::new().write(&done.path, &done.text));
        assert_eq!(changes, Ok(Vec::new()), "seed {seed}\n{done}");
        assert_eq!(state_hash(&world), before, "seed {seed}\n{done}");
        let again = loads(&scenes);
        same_content(&again, &world, &format!("seed {seed}\n{done}"));
        assert_eq!(state_hash(&again), before, "seed {seed}\n{done}");
        // And there is nothing more to say.
        assert_eq!(scenes.to_text(&again, "level").unwrap(), done, "seed {seed}");
        assert!(done.text.contains("# ") == scenes.text("scenes/level.toml").unwrap().contains("# "));
    }
}

#[test]
fn entities_that_come_and_go_are_written_too() {
    for seed in seeds(0..300) {
        let mut dice = Dice(Random::new(seed));
        let mut scenes = files(dice.one(&LEVELS));
        let mut world = loads(&scenes);
        for _ in 0..=dice.upto(8) {
            let entities = all(&world);
            match dice.upto(6) {
                0 if !entities.is_empty() => drop(world.despawn(dice.one(&entities))),
                1 | 2 => {
                    let prefab = dice.one(&["box", "hero", "boss", ""]);
                    let name = dice.one(&["", "hero", "new", "crate", "a.b"]);
                    let new = match prefab {
                        "" => world.spawn(name),
                        _ => scenes.spawn(&mut world, prefab, name, Vec3::new(dice.number(), 0., 0.)).unwrap(),
                    };
                    if let Some(parent) = entities.first().filter(|_| dice.upto(2) == 0) {
                        world.attach(new, Some(*parent)).unwrap();
                    }
                    adopt(&mut world, new, "level").unwrap();
                }
                3 if !entities.is_empty() => {
                    // Parts stay where they are.
                    let whole = |entity: &Entity| !world.get::<Origin>(*entity).unwrap().name.contains('.');
                    let tops: Vec<Entity> = entities.iter().copied().filter(whole).collect();
                    let (a, b) = (dice.one(&tops), dice.one(&entities));
                    let _ = world.attach(a, (dice.upto(3) > 0).then_some(b));
                }
                _ if !entities.is_empty() => dice.change(&mut world, &entities),
                _ => {}
            }
        }
        let done = scenes.to_text(&world, "level").unwrap();
        // References to entities that are gone, and a parent that an included scene gives.
        if done.notes.iter().any(|note| !note.contains("that is gone")) {
            assert!(
                done.notes.iter().all(|note| note.contains("gone") || note.contains("no parent any more")),
                "seed {seed}: {:?}\n{}",
                done.notes,
                done
            );
            continue;
        }
        let edits = Edits::new().write(&done.path, &done.text);
        let changes = scenes.reload(&mut world, &edits);
        let again = loads(&scenes);
        if done.notes.is_empty() {
            assert_eq!(changes, Ok(Vec::new()), "seed {seed}\n{done}");
            same_content(&again, &world, &format!("seed {seed}\n{done}"));
        }
        let twice = scenes.to_text(&again, "level").unwrap();
        assert_eq!((&twice.text, twice.notes.len()), (&done.text, 0), "seed {seed}");
    }
}

/// An entity and all that is attached to it, without the name of the root.
fn whole(world: &World, root: Entity) -> Vec<String> {
    let mut lines = Vec::new();
    let mut next = vec![root];
    while let Some(entity) = next.pop() {
        next.extend(world.children(entity));
        for name in world.component_names(entity).into_iter().filter(|name| *name != "origin") {
            let mut text = world.component(entity, name).unwrap().to_save().to_string();
            for (other, _) in world.all::<Origin>() {
                text = text.replace(&format!("\"{other}\""), &world.label(other));
            }
            lines.push(format!("{}/{name} = {text}", world.label(entity)).replace(&world.label(root), "it"));
        }
    }
    lines.sort();
    lines
}

#[test]
fn a_prefab_of_an_entity_gives_the_same_one_again() {
    for seed in seeds(0..300) {
        let mut dice = Dice(Random::new(seed));
        let mut scenes = files(LEVELS[1]);
        let mut world = empty();
        let old = scenes.spawn(&mut world, dice.one(&["boss", "hero"]), "old", ()).unwrap();
        let hat = scenes.spawn(&mut world, "box", "cap", ()).unwrap();
        world.attach(hat, Some(old)).unwrap();
        let entities: Vec<Entity> = world.all::<Origin>().map(|(entity, _)| entity).collect();
        for _ in 0..dice.upto(8) {
            // The place of the whole is not a part of it.
            dice.change(&mut world, &entities);
        }
        world.remove::<Transform2>(old);
        world.insert(old, Transform::default());
        let done = scenes.to_prefab(&world, old, "fresh").unwrap();
        assert_eq!(done.notes, [""; 0], "seed {seed}\n{done}");
        scenes.reload(&mut world, &Edits::new().write(&done.path, &done.text)).unwrap();
        let new = scenes.spawn(&mut world, "fresh", "new", Transform::default()).unwrap();
        let rename = |world: &World, root| {
            let lines = whole(world, root);
            lines.into_iter().map(|line| line.replace("it.cap", "cap")).collect::<Vec<_>>()
        };
        assert_eq!(rename(&world, new), rename(&world, old), "seed {seed}\n{done}");
    }
}

#[test]
fn damaged_files_give_faults_and_nothing_worse() {
    let words = [
        "\"",
        "[",
        "]",
        "{",
        "}",
        "=",
        ".",
        ",",
        "$",
        "-1",
        "1e999",
        "nan",
        "..",
        "at",
        "parts",
        "prefab = \"boss\"",
        "remove",
        "entities",
        "extends = \"hero\"",
        "\n",
        "true",
        "99999999999999999999",
        "{ grid = [9, 9] }",
        "\"/\"",
        "é",
        "null",
        "#",
    ];
    let paths = ["scenes/level.toml", "scenes/lights.toml", "prefabs/boss.toml", "prefabs/hero.toml", "values.toml"];
    for seed in seeds(0..300) {
        let mut dice = Dice(Random::new(seed));
        let scenes = files(dice.one(&LEVELS));
        let path = dice.one(&paths);
        let mut text: Vec<char> = scenes.text(path).unwrap_or("tall = 3\n").chars().collect();
        for _ in 0..=dice.upto(3) {
            let at = dice.upto(text.len() + 1);
            let end = (at + dice.upto(9)).min(text.len());
            let new = if dice.upto(3) > 0 { dice.one(&words) } else { "" };
            text.splice(at..end, new.chars());
        }
        let text: String = text.into_iter().collect();
        let (mut world, mut after) = (loads(&scenes), scenes.clone());
        let before = state_hash(&world);
        match after.reload(&mut world, &Edits::new().write(path, &text)) {
            Ok(_) => {
                let mut fresh = empty();
                // Only a name that has to be there already can be missing now.
                let loaded = after.load(&mut fresh, "level");
                assert!(loaded.is_ok_and(|_| after.to_text(&fresh, "level").is_ok()), "seed {seed}\n{text}");
            }
            Err(faults) => {
                assert_eq!(state_hash(&world), before, "seed {seed}");
                let place = |fault: &agentengine_core::Fault| !fault.file.is_empty() && !fault.cause.is_empty();
                assert!(faults.iter().all(place), "seed {seed}\n{faults:?}\n{text}");
            }
        }
    }
}
