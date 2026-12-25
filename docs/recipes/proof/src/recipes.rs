//! How a recipe becomes a game: its lines go to the places of a new game that they name.
#[path = "../../../../crates/cli/src/recipe.rs"]
pub mod recipe;

use recipe::Recipe;
use std::path::Path;

/// The engine around this package.
pub const ENGINE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");

/// The lines of one place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub place: String,
    /// In the file of the recipe.
    pub line: usize,
    pub text: String,
}

/// What a recipe wants of a game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// For `src/state.rs`, by the place that a comment names.
    pub code: Vec<Part>,
    /// For files below `assets`, by their path.
    pub files: Vec<Part>,
    /// The scripts of `agentengine run`. The place is the scene, or empty.
    pub scripts: Vec<Part>,
}

/// The files where lines without a name of their own belong.
const SCENE: &str = "assets/scenes/main.toml";

impl Parts {
    pub fn of(recipe: &Recipe) -> Result<Self, String> {
        let mut parts = Self::default();
        let mut block: Option<(&str, usize, Vec<&str>)> = None;
        for (i, line) in recipe.text.lines().enumerate().skip(1) {
            // The title is the first line of the text, and the rest begins at `line`.
            let at = recipe.line + i.saturating_sub(1);
            match (line.strip_prefix("```"), &mut block) {
                (Some(kind), None) => block = Some((kind, at + 1, Vec::new())),
                (Some(_), Some(_)) => {
                    if let Some((kind, at, lines)) = block.take() {
                        parts.block(kind, at, &lines)?;
                    }
                }
                (None, Some((_, _, lines))) => lines.push(line),
                (None, None) => {}
            }
        }
        if parts.scripts.is_empty() {
            return Err("nothing shows that it works: it needs a line `agentengine run \"..\"`".into());
        }
        Ok(parts)
    }

    fn block(&mut self, kind: &str, at: usize, lines: &[&str]) -> Result<(), String> {
        let mut add = |into: fn(&mut Self) -> &mut Vec<Part>, place: String, line: usize, lines: &[&str]| {
            let text = lines.join("\n");
            if !text.trim().is_empty() {
                into(self).push(Part { place, line, text });
            }
        };
        // From one line that names a place to the next.
        let apart = |begin: &str, first: &str| {
            let mut all: Vec<(String, usize)> = vec![(first.to_owned(), 0)];
            for (i, line) in lines.iter().enumerate() {
                let place = line.strip_prefix(begin).and_then(|line| line.trim().strip_suffix(':'));
                if let Some(place) = place.filter(|place| place.starts_with(['A', 'I'])) {
                    all.push((place.to_owned(), i + 1));
                }
            }
            all
        };
        match kind {
            "rust" => {
                let places = apart("// ", "");
                for (i, (place, from)) in places.iter().enumerate() {
                    let to = places.get(i + 1).map_or(lines.len(), |(_, next)| next - 1);
                    if place.is_empty() && to > *from {
                        return Err(format!(
                            "line {at}: the first line of the code names its place, such as `// In `step`:`"
                        ));
                    }
                    add(|parts| &mut parts.code, place.clone(), at + from, &lines[*from..to]);
                }
            }
            "toml" => {
                let named = |line: &str| {
                    let path = line.strip_prefix("# In `")?.split_once('`')?.0;
                    path.starts_with("assets/").then(|| path.to_owned())
                };
                let mut file = (SCENE.to_owned(), 0);
                for (i, line) in lines.iter().enumerate() {
                    if let Some(path) = named(line) {
                        add(|parts| &mut parts.files, file.0, at + file.1, &lines[file.1..i]);
                        file = (path, i + 1);
                    }
                }
                add(|parts| &mut parts.files, file.0, at + file.1, &lines[file.1..]);
            }
            "sh" => {
                let text = lines.join("\n");
                for part in text.split("agentengine run").skip(1) {
                    // Between double quotes a shell takes `$x` for its own.
                    let script = part.find(['"', '\'']).and_then(|from| {
                        let quote = &part[from..=from];
                        Some((&part[..from], quote, part[from + 1..].split_once(quote)?.0))
                    });
                    let (how, quote, script) =
                        script.ok_or(format!("line {at}: `agentengine run` has its script in quotes"))?;
                    if quote == "\"" && script.contains('$') {
                        return Err(format!(
                            "line {at}: a script with `$` stands in single quotes, or a shell takes it"
                        ));
                    }
                    let scene = how.trim().strip_prefix("--scene ").unwrap_or_default().trim();
                    if scene.is_empty() && !how.trim().is_empty() {
                        return Err(format!(
                            "line {at}: of the options of `agentengine run` the proof knows `--scene NAME`"
                        ));
                    }
                    add(|parts| &mut parts.scripts, scene.to_owned(), at, &[script]);
                }
            }
            // A file that is no TOML: a talk, a table.
            "text" => {
                let place = lines.first().and_then(|line| line.strip_prefix("# In `")?.strip_suffix("`:"));
                if let Some(place) = place.filter(|place| place.starts_with("assets/")) {
                    add(|parts| &mut parts.files, place.to_owned(), at + 1, &lines[1..]);
                }
            }
            "" => {}
            other => return Err(format!("line {at}: a block is rust, toml, sh or text, not `{other}`")),
        }
        Ok(())
    }
}

/// The world in which a recipe is tried. What fits both is tried in the flat one, which is quicker.
pub fn template(recipe: &Recipe) -> &'static str {
    if recipe.world == "space" { "space" } else { "flat" }
}

/// A file of a new game.
pub fn new_game(recipe: &Recipe, path: &str) -> std::path::PathBuf {
    Path::new(ENGINE).join("crates/cli/templates").join(template(recipe)).join(path)
}

/// Put the code of a recipe into that of a new game, as somebody would who does what it says.
pub fn assemble(new: &str, name: &str, parts: &[Part]) -> Result<String, String> {
    // Its own tests are played elsewhere.
    let mut code =
        new.split("\n#[cfg(test)]").next().unwrap_or(new).replace("{{name}}", name).replace("{{title}}", name);
    for part in parts {
        let wrong = |what: &str| format!("line {}: {what}", part.line);
        let end_of = |code: &str, begins: &str, ends: &str| {
            let from = code.find(begins)?;
            Some(from + code[from..].find(ends)? + 1)
        };
        // Where it goes, how far it is indented there, and what stands around it.
        let (at, indent, before, after) = match part.place.as_str() {
            "At the top of `src/state.rs`" => (end_of(&code, "use agentengine_game::prelude::*;", "\n"), 0, "", ""),
            "At the end of `src/state.rs`" => (Some(code.len()), 0, "\n", ""),
            "In `struct State`" => (end_of(&code, "pub struct State {", "\n}\n"), 4, "", ""),
            "In `enum Command`" => (end_of(&code, "pub enum Command {", "\n}\n"), 4, "", ""),
            "In `settings`" => (end_of(&code, "    fn settings(", "\n    }\n"), 8, "", ""),
            "In `types`" => (end_of(&code, "    fn types(", "\n    }\n"), 8, "", ""),
            "In `new`, before `Ok(..)`" => (end_of(&code, "    fn new(", "\n        Ok("), 8, "", ""),
            "In `Ok(Self { .. })` of `new`" => (code.find(" })\n    }"), 0, ", ", ""),
            "In `controls`" => (end_of(&code, "    fn controls(", "\n    }\n"), 8, "", ""),
            "In `ui`" => (end_of(&code, "    fn ui(", "\n    }\n"), 8, "", ""),
            "In `step`, with the other commands" => (end_of(&code, "match command {", "\n"), 16, "", ""),
            "In `step`, before the physics" => {
                let calls = ["\n        step.navigate(", "\n        step.physics2(", "\n        step.physics("];
                (calls.iter().find_map(|call| code.find(call)).map(|at| at + 1), 8, "", "")
            }
            "In `step`, after the physics" => (end_of(&code, "    fn step(", "\n    }\n"), 8, "", ""),
            "In `impl Game for State`" => (end_of(&code, "impl Game for State {", "\n    fn world("), 4, "", "\n"),
            other => match other.strip_prefix("In place of `").and_then(|old| old.strip_suffix('`')) {
                Some(old) => {
                    let at = code.find(old).ok_or_else(|| wrong(&format!("a new game has no `{old}`")))?;
                    // The whole line, or the whole block that begins with it.
                    let from = code[..at].rfind('\n').map_or(0, |at| at + 1);
                    let line = code[from..].split('\n').next().unwrap_or_default();
                    let to = if line.ends_with('{') {
                        let indent = &line[..line.len() - line.trim_start().len()];
                        from + code[from..]
                            .find(&format!("\n{indent}}}"))
                            .map_or(line.len(), |at| at + 1 + indent.len() + 1)
                    } else {
                        from + line.len()
                    };
                    let end = code[to..].find('\n').map_or(code.len(), |at| to + at + 1);
                    let indent = line.len() - line.trim_start().len();
                    code.replace_range(from..end, "");
                    (Some(from), indent, "", "")
                }
                None => {
                    let known = "At the top of `src/state.rs`, At the end of `src/state.rs`, In `struct State`, In `enum \
                                 Command`, In `settings`, In `types`, In `new`, before `Ok(..)`, In `Ok(Self { .. })` of \
                                 `new`, In `controls`, In `ui`, In `step`, with the other commands, In `step`, before the \
                                 physics, In `step`, after the physics, In `impl Game for State`, In place of `..`";
                    return Err(wrong(&format!("there is no place `{other}`. Use one of: {known}")));
                }
            },
        };
        let at = at.ok_or_else(|| wrong(&format!("a new game has no place `{}`", part.place)))?;
        let text = part.text.trim_matches('\n');
        // A text over several lines in quotes would get the spaces too. A recipe does without.
        let text =
            text.lines().map(|line| if line.is_empty() { String::new() } else { format!("{:indent$}{line}", "") });
        let text = text.collect::<Vec<_>>().join("\n");
        let text = if before == ", " { text.trim().trim_end_matches(',').to_owned() } else { format!("{text}\n") };
        code.insert_str(at, &format!("{before}{text}{after}"));
    }
    Ok(code)
}
