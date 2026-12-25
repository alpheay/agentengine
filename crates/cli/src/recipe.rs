//! What a recipe is: a file of `docs/recipes`, how it is read, and which words it has.
//!
//! The program in `docs/recipes/proof`, which builds and plays every recipe, takes this file too, so that nothing is
//! valid here and wrong there. It needs nothing but the standard library.
use std::fs;
use std::path::Path;

/// A page about one question. `docs/recipes/README.md` tells how one is written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recipe {
    /// Of its file: `locked-door`.
    pub name: String,
    /// The question.
    pub title: String,
    /// `space`, `flat`, or empty for both.
    pub world: String,
    /// What somebody could call it who does not know our words.
    pub words: Vec<String>,
    /// The pieces that it takes, as `agentengine add` wants them.
    pub adds: Vec<String>,
    /// All that somebody reads, from the title on, without the notes for us.
    pub text: String,
    /// The line of the file where `text` begins.
    pub line: usize,
}

/// A line of the table of what others call it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub what: String,
    pub unity: String,
    pub godot: String,
    pub here: String,
    pub recipes: Vec<String>,
}

impl Row {
    /// The lines of the first table of a page: what, Unity, Godot, here, and the recipes in backticks.
    pub fn all(text: &str) -> Vec<Self> {
        let lines = text.lines().skip_while(|line| !line.starts_with("| --")).skip(1);
        let row = |line: &str| {
            let mut cells = line.trim().trim_matches('|').split(" | ").map(|cell| cell.trim().to_owned());
            let mut cell = || cells.next().unwrap_or_default();
            let (what, unity, godot, here) = (cell(), cell(), cell(), cell());
            let recipes = cell().split('`').skip(1).step_by(2).map(str::to_owned).collect();
            Self { what, unity, godot, here, recipes }
        };
        lines.take_while(|line| line.starts_with('|')).map(row).collect()
    }
}

/// The page with the table.
pub const TABLE: &str = "unity-and-godot";

impl Recipe {
    /// Read what a file says. The error is the line and the cause.
    pub fn read(name: &str, text: &str) -> Result<Self, (usize, String)> {
        let mut recipe = Self { name: name.to_owned(), ..Self::default() };
        let mut lines = text.lines().enumerate().skip_while(|(_, line)| line.trim().is_empty());
        let title = lines.next().and_then(|(_, line)| line.strip_prefix("# "));
        recipe.title = title.ok_or((1, "it begins with its question: `# How does a door open?`".into()))?.to_owned();
        let mut shown = vec![format!("# {}", recipe.title)];
        for (i, line) in lines {
            let note = line.strip_prefix("<!--").and_then(|line| line.strip_suffix("-->"));
            match note.map(|note| note.trim().split_once(':').unwrap_or((note.trim(), ""))) {
                None => {
                    if recipe.line == 0 && !line.trim().is_empty() {
                        recipe.line = i + 1;
                    }
                    if recipe.line > 0 {
                        shown.push(line.to_owned());
                    }
                }
                Some(("world", world)) if ["space", "flat"].contains(&world.trim()) => {
                    world.trim().clone_into(&mut recipe.world);
                }
                Some(("words", words)) => {
                    recipe.words.extend(words.split(',').map(|word| word.trim().to_owned()));
                }
                Some((other, _)) => {
                    return Err((
                        i + 1,
                        format!("a note is `world: space`, `world: flat` or `words: ..`, not `{other}`"),
                    ));
                }
            }
        }
        recipe.text = shown.join("\n").trim_end().to_owned();
        // "First" makes the difference to a piece that is only worth a look.
        for part in recipe.text.split("First `agentengine add ").skip(1) {
            let end = part.find(['`', '\n', '#', '"']).unwrap_or(part.len());
            recipe.adds.extend(part[..end].split_whitespace().map(str::to_owned));
        }
        Ok(recipe)
    }

    /// Whether it is about how to think, and has nothing to build.
    pub fn is_page(&self) -> bool {
        !["\n```rust", "\n```toml"].iter().any(|part| self.text.contains(part))
    }
}

/// All of a folder, by name, and what is wrong with the others.
pub fn all(folder: &Path) -> (Vec<Recipe>, Vec<String>) {
    let (mut found, mut flaws) = (Vec::new(), Vec::new());
    let files = fs::read_dir(folder).into_iter().flatten().flatten().map(|item| item.path());
    let mut files: Vec<_> = files.filter(|file| file.extension().is_some_and(|ending| ending == "md")).collect();
    files.sort();
    for file in files {
        let name = file.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        if name == "README" {
            continue;
        }
        let read =
            fs::read_to_string(&file).map_err(|e| (1, e.to_string())).and_then(|text| Recipe::read(&name, &text));
        match read {
            Ok(recipe) => found.push(recipe),
            Err((line, cause)) => flaws.push(format!("docs/recipes/{name}.md:{line}: {cause}")),
        }
    }
    (found, flaws)
}
