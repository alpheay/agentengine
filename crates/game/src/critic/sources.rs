//! The files of the game, to say from which line something comes.
use crate::game::Game;
use crate::host::Host;
use agentengine_scene::Origin;
use agentengine_world::World;
use std::collections::BTreeMap;
use std::path::Path;

/// So many bytes are more than somebody has written by hand.
const LARGE: u64 = 2_000_000;

#[derive(Default)]
pub struct Sources {
    /// Scenes and prefabs, with their paths below the game.
    scenes: Vec<(String, String)>,
    /// Those in Rust.
    code: Vec<(String, String)>,
    /// Graphs, tables and everything else that is a text.
    others: Vec<(String, String)>,
    /// From which file entities have come, and what they are called there.
    origins: BTreeMap<String, (String, String)>,
    /// Whether the game has a picture of its own as its icon.
    pub icon: bool,
    /// The list of finished pieces, with all of their files.
    pieces: String,
}

fn collect(folder: &Path, below: &str, ending: &str, depth: usize, to: &mut Vec<(String, String)>) {
    let mut all: Vec<_> = std::fs::read_dir(folder.join(below)).into_iter().flatten().flatten().collect();
    // The order of a folder differs from disk to disk.
    all.sort_by_key(std::fs::DirEntry::file_name);
    for item in all {
        let (path, Ok(data)) = (item.path(), item.metadata()) else { continue };
        let name = format!("{below}/{}", item.file_name().to_string_lossy());
        if data.is_dir() && depth > 0 {
            collect(folder, &name, ending, depth - 1, to);
        } else if path.extension().is_some_and(|own| own == ending) && data.len() < LARGE {
            to.extend(std::fs::read_to_string(&path).ok().map(|text| (name, text)));
        }
    }
}

/// The folders in a folder of the game, with their paths below it.
fn below(folder: &Path, name: &str) -> Vec<String> {
    let all = std::fs::read_dir(folder.join(name)).into_iter().flatten().flatten();
    let folders = all.filter(|item| item.file_type().is_ok_and(|kind| kind.is_dir()));
    let mut names: Vec<String> = folders.map(|item| item.file_name().to_string_lossy().into_owned()).collect();
    names.retain(|own| !own.starts_with('.') && own != "target");
    names.sort();
    names.into_iter().map(|own| if name.is_empty() { own } else { format!("{name}/{own}") }).collect()
}

/// With a gap before each capital letter: `FlashOver` is two words.
fn apart(line: &str) -> String {
    let gap = |c: char| [c.is_uppercase().then_some(' '), Some(c)];
    line.chars().flat_map(gap).flatten().collect()
}

fn line_of(text: &str, at: usize) -> usize {
    1 + text[..at].matches('\n').count()
}

impl Sources {
    pub fn read<G: Game>(host: &Host<G>) -> Self {
        let folder = &host.session.base().folder;
        let mut all = Self {
            icon: ["icon.png", "assets/icon.png"].iter().any(|file| folder.join(file).is_file()),
            pieces: std::fs::read_to_string(folder.join("kits.toml")).unwrap_or_default(),
            ..Self::default()
        };
        collect(folder, "src", "rs", 6, &mut all.code);
        // Where finished pieces are made, their code and what shows them lies beside their files.
        for piece in below(folder, "").iter().flat_map(|group| below(folder, group)) {
            if folder.join(&piece).join("kit.toml").is_file() {
                collect(folder, &piece, "rs", 3, &mut all.code);
            }
        }
        collect(folder, "assets", "toml", 6, &mut all.others);
        all.others.retain(|(path, _)| !path.starts_with("assets/scenes/") && !path.starts_with("assets/prefabs/"));
        // As the game knows them: a test has them in itself.
        let scenes = &host.session.base().scenes;
        let names = scenes.scenes().map(|name| format!("scenes/{name}.toml"));
        for path in names.chain(scenes.prefabs().map(|name| format!("prefabs/{name}.toml"))) {
            all.scenes.extend(scenes.text(&path).map(|text| (format!("assets/{path}"), text.to_owned())));
        }
        all
    }

    /// Remember where the entities of a world have come from.
    pub fn learn(&mut self, world: &World) {
        for (entity, origin) in world.all::<Origin>() {
            let (label, from) = (world.label(entity), (format!("assets/{}", origin.file), origin.name.clone()));
            // `#12` has no name, and `#13` is nothing like it.
            if !label.starts_with('#') {
                self.origins.entry(super::kind(&label).to_owned()).or_insert_with(|| from.clone());
            }
            self.origins.insert(label, from);
        }
    }

    /// Where an entity is written down: `assets/scenes/main.toml:14`. Empty when nobody knows.
    pub fn entity(&self, name: &str) -> String {
        if name.is_empty() {
            return String::new();
        }
        // `coin-3` is the third of `coin`, and `cart/wheel` a part of the prefab that `cart` is.
        let whole = name.split('/').next().unwrap_or(name);
        let known = [name, whole, super::kind(whole)].into_iter().find_map(|name| self.origins.get(name));
        if let Some((file, own)) = known {
            if own.is_empty() {
                return format!("{file}:1");
            }
            let text = self.scenes.iter().find(|(path, _)| path == file).map_or("", |(_, text)| text);
            let found =
                [own.as_str(), super::kind(own)].into_iter().find_map(|name| text.find(&format!("[entities.{name}]")));
            if let Some(at) = found {
                return format!("{file}:{}", line_of(text, at));
            }
        }
        for wanted in [name, whole, super::kind(whole)] {
            for (path, text) in &self.scenes {
                let heads = [format!("[entities.{wanted}]"), format!("[entities.\"{wanted}\"]")];
                if let Some(at) = heads.iter().find_map(|head| text.find(head)) {
                    return format!("{path}:{}", line_of(text, at));
                }
            }
        }
        for wanted in [name, super::kind(name)] {
            let place = self.literal(wanted);
            if !place.is_empty() {
                return place;
            }
        }
        String::new()
    }
    /// The first place in the code or in a table with exactly this text.
    pub fn literal(&self, text: &str) -> String {
        let quoted = format!("\"{text}\"");
        let found = self
            .code
            .iter()
            .chain(&self.others)
            .find_map(|(path, all)| all.find(&quoted).map(|at| format!("{path}:{}", line_of(all, at))));
        found.unwrap_or_default()
    }
    /// The place of a text that is shown, whose numbers the code puts in: `Score 12` is `"Score {}"`.
    pub fn shown(&self, text: &str) -> String {
        let own = self.literal(text);
        if !own.is_empty() {
            return own;
        }
        let words = text.split(|c: char| c.is_ascii_digit() || c == '\n').map(str::trim);
        let longest = words.max_by_key(|part| part.len()).unwrap_or_default();
        if longest.len() < 4 {
            return String::new();
        }
        let found = self.code.iter().chain(&self.others).chain(&self.scenes).find_map(|(path, all)| {
            // Between quotes, or else it is a word of a comment.
            let at = all.match_indices(longest).find(|(at, _)| {
                let line = all[..*at].rfind('\n').map_or(0, |end| end + 1);
                all[line..*at].contains('"') && !all[line..*at].trim_start().starts_with("//")
            });
            at.map(|(at, _)| format!("{path}:{}", line_of(all, at)))
        });
        found.unwrap_or_default()
    }
    /// How often a name stands in the files, not counting the lines that only give an action its keys: a list of keys
    /// follows there, and `input.axis("right")` ends with the name.
    pub fn uses(&self, name: &str) -> usize {
        let quoted = format!("\"{name}\"");
        // One of several is asked for with `format!("quick-{n}")`.
        let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
        let made = (stem.len() > 1 && stem != name).then(|| format!("\"{stem}{{"));
        let has = |line: &str| line.contains(&quoted) || made.as_ref().is_some_and(|made| line.contains(made));
        let texts = self.code.iter().chain(&self.others).chain(&self.scenes);
        let lines = texts.flat_map(|(_, text)| text.lines()).filter(|line| has(line));
        // Settings are a chain of `.action("jump", [..]).label("jump", ..)`.
        let gives = |line: &str| {
            [".action(", ".axis(", ".label("].iter().any(|call| line.contains(&format!("{call}{quoted},")))
        };
        lines.filter(|line| !gives(line)).count()
    }
    /// Whether the code has one of these words, in a name or a text.
    pub fn tells(&self, words: &[&str]) -> bool {
        let lines = self.code.iter().flat_map(|(_, text)| text.lines()).map(str::trim_start);
        lines.filter(|line| !line.starts_with("//")).any(|line| super::events::says(&apart(line), words))
    }
    pub fn has_code(&self) -> bool {
        !self.code.is_empty()
    }
    /// The path of the file of a graph of the game. Empty for one of the engine and of a finished piece, which has more
    /// states than any single game needs.
    pub fn graph(&self, name: &str) -> String {
        let name = name.trim_end_matches(".toml");
        let own = |path: &str| {
            let plain = path.trim_end_matches(".toml");
            plain.ends_with(&format!("/{name}")) && path.contains("animations/")
        };
        let finished = |path: &str| self.pieces.contains(&format!("\"{path}\""));
        let found = self.others.iter().find(|(path, _)| own(path) && !finished(path));
        found.map(|(path, _)| path.clone()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_of_several_is_asked_for_by_its_number() {
        let line = |text: &str| Sources { code: vec![("src/state.rs".into(), text.into())], ..Sources::default() };
        assert_eq!(line("input.pressed(&format!(\"quick-{n}\"))").uses("quick-1"), 1);
        assert_eq!(line("input.pressed(\"jump\"); keys(\"{\")").uses("quick-1"), 0);
        assert_eq!(line("keys.action(\"dash\", [\"space\"]);").uses("dash"), 0);
    }
}
