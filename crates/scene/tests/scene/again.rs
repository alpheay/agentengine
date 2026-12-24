//! Random files that become other random files while the game runs.
use super::write::same_content;
use super::*;

/// The path and the text of each file.
type Files = Vec<(String, String)>;

struct Dice(Random);

impl Dice {
    fn upto(&mut self, n: usize) -> usize {
        self.0.whole(0, n as i64 - 1) as usize
    }
    fn one<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.upto(list.len())]
    }
    fn chance(&mut self, chance: f64) -> bool {
        self.0.chance(chance)
    }

    /// Lines for an entity. `before` stands in front of each key, and `based` tells that a prefab is below it.
    fn entity(&mut self, all: &[&str], before: &str, based: bool, lines: &mut Vec<String>) {
        let mut add = |line: String| lines.push(format!("{before}{line}"));
        if based && self.chance(0.15) {
            add(format!("remove = [\"{}\"]", self.one(&["health", "gun", "solid"])));
        }
        if self.chance(0.5) {
            add(match self.upto(3) {
                0 => format!("health = {{ now = {}, most = {} }}", self.upto(9), self.upto(5)),
                _ => format!("health.now = {}", self.upto(9)),
            });
        }
        if self.chance(0.5) {
            let mut gun = vec![format!("damage = {}", self.upto(5))];
            if self.chance(0.4) {
                gun.push(format!("owner = \"{}\"", self.one(all)));
            }
            if self.chance(0.3) {
                gun.push(format!("aims = [\"{}\", \"{}\"]", self.one(all), self.one(all)));
            }
            if self.chance(0.3) {
                gun.push(format!("ammo = {{ a = {}, k{} = 1 }}", self.upto(4), self.upto(3)));
            }
            if self.chance(0.4) {
                let guards = format!("{{ guards = \"{}\" }}", self.one(all));
                let burst = "{ burst = { count = 4, delay = 1 } }";
                gun.push(format!("mode = {}", self.one(&["\"single\"", "{ burst = { count = 3 } }", burst, &guards])));
            }
            add(format!("gun = {{ {} }}", gun.join(", ")));
        }
        if self.chance(0.2) {
            add(format!("hunts = \"{}\"", self.one(all)));
        }
        if self.chance(0.2) {
            add(format!("likes = {{ \"{}\" = {} }}", self.one(all), self.upto(3)));
        }
        if self.chance(0.2) {
            add("solid = {}".into());
        }
        if self.chance(0.4) {
            add(format!("at = [{}, 0, {}]", self.upto(4), self.upto(4)));
        }
    }

    fn prefab(&mut self, i: usize) -> String {
        let mut lines = Vec::new();
        let based = i > 0 && self.chance(0.4);
        if based {
            lines.push(format!("extends = \"p{}\"", self.upto(i)));
        }
        self.entity(&["."], "", based, &mut lines);
        for part in ["x", "y"] {
            if self.chance(0.4) {
                let based = i > 0 && self.chance(0.5);
                lines.push(match based {
                    true => format!("parts.{part}.prefab = \"p{}\"", self.upto(i)),
                    false => format!("parts.{part}.transform = {{}}"),
                });
                let from = lines.len();
                self.entity(&[".", ".."], &format!("parts.{part}."), based, &mut lines);
                // It has a place already.
                if !based {
                    let rest = lines.split_off(from).into_iter().filter(|line| !line.contains(".at = "));
                    lines.extend(rest);
                }
            }
        }
        lines.join("\n")
    }

    fn level(&mut self) -> String {
        let mut names: Vec<&str> = ["a", "b", "c", "d", "e"].into_iter().filter(|_| self.chance(0.8)).collect();
        if self.chance(0.3) {
            names.reverse();
        }
        let mut lines = Vec::new();
        for (i, name) in names.iter().enumerate() {
            lines.push(format!("[entities.{name}]"));
            let based = self.chance(0.7);
            if based {
                lines.push(format!("prefab = \"p{}\"", self.upto(4)));
            }
            if i > 0 && self.chance(0.3) {
                lines.push(format!("parent = \"{}\"", self.one(&names[..i])));
            }
            self.entity(&names, "", based, &mut lines);
            if based && self.chance(0.3) {
                let part = self.one(&["parts.x.", "parts.y."]);
                self.entity(&names, part, true, &mut lines);
            }
        }
        if self.chance(0.4) {
            let (prefab, count) = (self.upto(4), 1 + self.upto(4));
            lines.push(format!("[entities.many]\nprefab = \"p{prefab}\"\nat = {{ line = {count}, step = [1, 0, 0] }}"));
        }
        lines.join("\n")
    }

    /// Without a mistake, so some are thrown away. A part of the files is as it was.
    fn files(&mut self, old: &Files) -> Files {
        loop {
            let mut files: Files = (0..4).map(|i| (format!("prefabs/p{i}.toml"), self.prefab(i))).collect();
            files.push(("scenes/level.toml".into(), self.level()));
            files.iter_mut().zip(old).filter(|_| self.chance(0.5)).for_each(|(new, old)| new.clone_from(old));
            if Scenes::from_texts(files.clone()).check(&types()).iter().all(is_warning) {
                return files;
            }
        }
    }
}

fn edits(files: &Files) -> Edits {
    files.iter().fold(Edits::new(), |edits, (path, text)| edits.write(path, text))
}

#[test]
fn a_reload_gives_what_a_load_gives() {
    for seed in random::seeds(0..60) {
        let mut dice = Dice(Random::new(seed));
        let mut now = dice.files(&Files::new());
        let mut scenes = Scenes::from_texts(now.clone());
        let mut world = loads(&scenes);
        for round in 0..4 {
            let next = dice.files(&now);
            let hint = format!("seed {seed}, round {round}: {now:#?} becomes {next:#?}");
            scenes.reload(&mut world, &edits(&next)).unwrap();
            same_content(&world, &loads(&Scenes::from_texts(next.clone())), &hint);
            // Once more changes nothing.
            let hash = state_hash(&world);
            assert_eq!(scenes.reload(&mut world, &edits(&next)), Ok(vec![]), "{hint}");
            assert_eq!(state_hash(&world), hash, "{hint}");
            if dice.chance(0.5) {
                let reader = Reader::tolerant().give(std::sync::Arc::new(types()));
                world = load_with(&save(&world), reader).unwrap().0;
            }
            now = next;
        }
    }
}

#[test]
fn a_reload_of_a_changed_world_harms_nobody() {
    for seed in random::seeds(0..60) {
        let mut dice = Dice(Random::new(seed));
        let mut now = dice.files(&Files::new());
        let mut scenes = Scenes::from_texts(now.clone());
        let mut world = loads(&scenes);
        for _ in 0..4 {
            for _ in 0..dice.upto(6) {
                let all: Vec<Entity> = world.entities().collect();
                let (Some(&one), Some(&two)) = (dice.0.pick(&all), dice.0.pick(&all)) else { break };
                match dice.upto(7) {
                    0 | 1 => drop(world.despawn(one)),
                    2 => drop(world.attach(one, Some(two))),
                    3 => drop(world.rename(one, "a")),
                    4 => drop(world.remove::<Gun>(one)),
                    5 => drop(world.insert(one, Hunts(two))),
                    _ => drop(world.spawn("b")),
                }
            }
            now = dice.files(&now);
            let before = (state_hash(&world), scenes.hash());
            let broken = edits(&now).write("prefabs/p1.toml", "health = { nw = 3 }");
            assert!(scenes.reload(&mut world, &broken).is_err());
            assert_eq!((state_hash(&world), scenes.hash()), before, "seed {seed}");
            scenes.reload(&mut world, &edits(&now)).unwrap();
        }
    }
}
