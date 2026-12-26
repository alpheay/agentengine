//! `recipes`: how games do what they need, from `docs/recipes` of the engine. All of them, those that answer some words,
//! or one. Whoever comes from another engine finds them by the words that are used there.
use crate::compile::many;
use crate::engine;
use crate::kits::whole;
use crate::out::Context;
use crate::problem::{Problem, Result, closest};
use crate::recipe::{self, Recipe, Row, TABLE};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;

/// How many recipes an answer names at most. What comes after them has hardly to do with the words.
const MOST: usize = 6;
/// So many have a line each also without `--all`.
const FEW: usize = 12;
/// Who asks for one of these alone wants the whole table.
const OTHERS: &[&str] = &["unity", "godot", "unreal"];
/// They are in every question and say nothing.
const EMPTY: &[&str] = &[
    "a",
    "about",
    "after",
    "agentengine",
    "all",
    "am",
    "an",
    "and",
    "another",
    "any",
    "are",
    "as",
    "at",
    "be",
    "best",
    "but",
    "by",
    "can",
    "could",
    "do",
    "does",
    "engine",
    "for",
    "from",
    "game",
    "get",
    "give",
    "has",
    "have",
    "help",
    "how",
    "i",
    "if",
    "in",
    "into",
    "is",
    "it",
    "its",
    "let",
    "like",
    "make",
    "me",
    "my",
    "need",
    "of",
    "off",
    "on",
    "one",
    "or",
    "own",
    "some",
    "something",
    "that",
    "the",
    "their",
    "them",
    "then",
    "there",
    "they",
    "thing",
    "this",
    "to",
    "up",
    "use",
    "using",
    "want",
    "way",
    "we",
    "what",
    "when",
    "where",
    "which",
    "while",
    "who",
    "why",
    "will",
    "with",
    "without",
    "would",
    "you",
    "your",
];

/// Stands before the first lines to copy, for who makes the other kind of game.
const FLAT: &str = "The lines are for a flat game. In space the same names have no 2 (`Transform`, `Body`, `Character`, \
`Filter`, `self.physics`), places are `vec3(x, y, z)`, and a `shape2` is a `mesh`.\n\n";
const SPACE: &str = "The lines are for a game in space.\n\n";

/// All that is written down, as it is searched.
struct Book {
    recipes: Vec<Recipe>,
    rows: Vec<Row>,
    /// The words of each recipe, with how much each says about it.
    index: Vec<Vec<(String, f64)>>,
}

pub fn run(context: &mut Context, words: &[String]) -> Result<()> {
    let (engine, game) = engine::find(context)?;
    let folder = engine.recipes()?;
    let world = game.ok().and_then(|game| world(&fs::read_to_string(game.root.join("src/state.rs")).ok()?));
    let book = Book::new(recipe::all(&folder).0);
    let file = |recipe: &Recipe| folder.join(format!("{}.md", recipe.name));
    let value = |recipe: &Recipe, text: bool| {
        let mut value = json!({"name": recipe.name, "title": recipe.title, "world": recipe.world, "words": recipe.words,
            "adds": recipe.adds, "file": file(recipe)});
        if text {
            value["text"] = json!(recipe.text);
        }
        value
    };
    let is_all = context.most == usize::MAX;
    if words.is_empty() {
        let few = is_all || book.recipes.len() <= FEW;
        let mut text = if few { book.lines(&book.recipes.iter().collect::<Vec<_>>()) } else { book.names() };
        text.push(format!(
            "{}. `agentengine recipes a door needs a key` finds what answers a question and prints the best, `recipes NAME` \
             one, `recipes unity` is for who knows Unity, Godot or Unreal.{} `kits` has finished pieces",
            many(book.recipes.len(), "recipe"),
            if few { "" } else { " `--all` has the question of each." }
        ));
        let all: Vec<Value> = book.recipes.iter().map(|recipe| value(recipe, false)).collect();
        whole(context, text, &json!({"recipes": all}));
        return Ok(());
    }
    if let Some(recipe) = book.named(words) {
        // `ten-things` has another one with the lines of the other world.
        let other = format!("{}-in-space", recipe.name);
        let other = book.recipes.iter().find(|recipe| world == Some("space") && recipe.name == other);
        let recipe = other.unwrap_or(recipe);
        if recipe.name == TABLE && !is_all && !book.rows.is_empty() {
            whole(context, book.theirs(), &json!({"recipes": [value(recipe, true)]}));
            return Ok(());
        }
        whole(context, vec![printed(recipe, world)], &json!({"recipes": [value(recipe, true)]}));
        return Ok(());
    }
    let found = book.search(words);
    let rows = book.rows_of(words);
    let Some((most, best)) = found.first().copied() else {
        return Err(book.nothing(words));
    };
    // One that is ahead of the others is the answer, and to ask again for it would be a round for nothing.
    let clear = found.get(1).is_none_or(|(next, _)| most > next * 1.25);
    let shown: Vec<&Recipe> = found.iter().take(MOST).map(|(_, recipe)| *recipe).collect();
    let mut text: Vec<String> = rows.iter().map(|row| said(row)).collect();
    text.extend(book.lines(&shown));
    if clear {
        text.push(String::new());
        text.push(printed(best, world));
    } else {
        text.push("`agentengine recipes NAME` prints one".into());
    }
    let values: Vec<Value> = shown.iter().map(|recipe| value(recipe, clear && recipe.name == best.name)).collect();
    let rows: Vec<Value> = rows
        .iter()
        .map(|row| json!({"what": row.what, "unity": row.unity, "godot": row.godot, "here": row.here, "recipes": row.recipes}))
        .collect();
    whole(context, text, &json!({"recipes": values, "table": rows}));
    Ok(())
}

/// Whether this is the code of a flat game or of one in space.
fn world(code: &str) -> Option<&'static str> {
    let has = |name: &str| code.contains(name);
    match (has("Transform2") || has("Physics2"), has("Transform>") || has("Physics,")) {
        (true, false) => Some("flat"),
        (false, true) => Some("space"),
        _ => None,
    }
}

/// `world` is the one of the game, which needs to be told only of another.
fn printed(recipe: &Recipe, world: Option<&str>) -> String {
    let note = match recipe.world.as_str() {
        own if Some(own) == world => return recipe.text.clone(),
        "flat" => FLAT,
        "space" => SPACE,
        _ => return recipe.text.clone(),
    };
    recipe.text.replacen("```", &format!("{note}```"), 1)
}

/// A line of the table for somebody who asked with a word of it.
fn said(row: &Row) -> String {
    format!("{}. Unity: {}. Godot: {}. Here: {}", row.what, row.unity, row.godot, row.here)
}

impl Book {
    fn new(recipes: Vec<Recipe>) -> Self {
        let rows = recipes.iter().find(|recipe| recipe.name == TABLE).map(|table| Row::all(&table.text));
        let mut book = Self { rows: rows.unwrap_or_default(), index: Vec::new(), recipes };
        book.index = book.recipes.iter().map(|recipe| book.words(recipe)).collect();
        book
    }

    /// What a recipe is found by: its name and what others call it, its question, what it says, and least its code.
    fn words(&self, recipe: &Recipe) -> Vec<(String, f64)> {
        let mut all: Vec<(String, f64)> = Vec::new();
        let mut take = |text: &str, weight: f64| {
            for word in parts(text) {
                match all.iter_mut().find(|(known, _)| *known == word) {
                    Some((_, old)) => *old = old.max(weight),
                    None => all.push((word, weight)),
                }
            }
        };
        take(&recipe.name, 9.);
        take(&recipe.title, 7.);
        recipe.words.iter().for_each(|words| take(words, 7.));
        for row in self.rows.iter().filter(|row| row.recipes.first() == Some(&recipe.name)) {
            [&row.what, &row.unity, &row.godot].iter().for_each(|text| take(text, 5.));
        }
        // The table has all words, and is asked for by its name.
        if recipe.name != TABLE {
            let mut code = false;
            for line in recipe.text.lines().skip(1) {
                if line.starts_with("```") {
                    code = !code;
                } else {
                    take(line, if code { 0.4 } else { 1.5 });
                }
            }
        }
        all
    }

    /// The one that somebody names: `locked-door`, `locked door`, or another engine for the table.
    fn named(&self, words: &[String]) -> Option<&Recipe> {
        let asked = words.join("-").to_lowercase().replace([' ', '_'], "-");
        let asked = asked.trim_end_matches(".md");
        let table = asked.split('-').all(|word| OTHERS.contains(&word) || ["and", "or", "table"].contains(&word));
        let name = if table { TABLE } else { asked };
        self.recipes.iter().find(|recipe| recipe.name == name)
    }

    /// Those that answer the words, best first, with how well.
    fn search(&self, words: &[String]) -> Vec<(f64, &Recipe)> {
        let asked = asked(words);
        let count = self.recipes.len() as f64;
        // A word that few recipes have says more than one that is everywhere.
        let rare = |word: &str| {
            let having = self.index.iter().filter(|index| weight(index, word) > 1.).count() as f64;
            (1. + count / (1. + having)).ln()
        };
        let asked: Vec<(&str, f64)> = asked.iter().map(|word| (word.as_str(), rare(word))).collect();
        let phrase = parts(&words.join(" ")).join(" ");
        let score = |(recipe, index): (&'_ Recipe, &Vec<(String, f64)>)| {
            let hits: Vec<(f64, f64)> = asked.iter().map(|(word, rare)| (weight(index, word), *rare)).collect();
            let sum: f64 = hits.iter().map(|(weight, rare)| weight * rare).sum();
            // Two of three words are worth more than one of them, however well that one fits.
            let all: f64 = hits.iter().map(|(_, rare)| rare).sum();
            let have: f64 = hits.iter().filter(|(weight, _)| *weight > 1.).map(|(_, rare)| rare).sum();
            // The words of others are often two: `health bar`, `nav mesh agent`.
            let called = |name: &str| {
                let name = parts(name).join(" ");
                !name.is_empty() && format!(" {phrase} ").contains(&format!(" {name} "))
            };
            let named = recipe.words.iter().chain([&recipe.name]).filter(|name| called(name));
            let named = named.map(|name| parts(name).len() as f64).fold(0., f64::max);
            sum * (0.4 + 0.6 * have / all.max(1e-9)) + if sum > 0. { 8. * named } else { 0. }
        };
        let mut found: Vec<(f64, &Recipe)> =
            self.recipes.iter().zip(&self.index).map(|(recipe, index)| (score((recipe, index)), recipe)).collect();
        found.sort_by(|(a, _), (b, _)| b.total_cmp(a));
        let most = found.first().map_or(0., |(score, _)| *score);
        found.retain(|(score, _)| *score > 0. && *score >= most * 0.4);
        found
    }

    /// The lines of the table that are about a word of another engine.
    fn rows_of(&self, words: &[String]) -> Vec<&Row> {
        let has = |text: &str, word: &str| parts(text).iter().any(|known| known == word);
        let asked = asked(words);
        let theirs = |row: &&Row| {
            // `Camera` is a word of everybody, `CinemachineBrain` is not.
            let names =
                |text: &str| text.split('`').skip(1).step_by(2).map(str::to_owned).collect::<Vec<_>>().join(" ");
            let names = [names(&row.unity), names(&row.godot)].join(" ");
            !asked.is_empty() && asked.iter().all(|word| has(&names, word))
        };
        self.rows.iter().filter(theirs).take(3).collect()
    }

    /// Only what they are called, by their world.
    fn names(&self) -> Vec<String> {
        let kinds = [("", "in both worlds"), ("space", "in space"), ("flat", "in flat games")];
        let of = |(world, head): (&str, &str)| {
            let own = self.recipes.iter().filter(|recipe| recipe.world == world);
            format!("{head}: {}", own.map(|recipe| recipe.name.as_str()).collect::<Vec<_>>().join(", "))
        };
        kinds.into_iter().map(of).collect()
    }

    /// The words of the other engines that the table knows.
    fn theirs(&self) -> Vec<String> {
        let of = |text: &str| text.split('`').skip(1).step_by(2).map(str::to_owned).collect::<Vec<_>>();
        let names = |column: fn(&Row) -> &str| {
            let mut seen = BTreeSet::new();
            let all = self.rows.iter().flat_map(|row| of(column(row)));
            all.filter(|name| seen.insert(name.clone())).collect::<Vec<_>>().join(", ")
        };
        vec![
            "`agentengine recipes WORD`, such as `recipes Rigidbody`, tells what one of these is here, with its lines. "
                .to_owned()
                + "`recipes thinking` tells what is different at all, `--all` shows the whole table.",
            format!("Unity: {}", names(|row| &row.unity)),
            format!("Godot: {}", names(|row| &row.godot)),
        ]
    }

    fn lines(&self, recipes: &[&Recipe]) -> Vec<String> {
        let wide = recipes.iter().map(|recipe| recipe.name.len()).max().unwrap_or(0);
        let kind = |recipe: &Recipe| if recipe.is_page() { "page".to_owned() } else { recipe.world.clone() };
        recipes.iter().map(|recipe| format!("{:wide$}  {:5}  {}", recipe.name, kind(recipe), recipe.title)).collect()
    }

    fn nothing(&self, words: &[String]) -> Problem {
        let words = words.join(" ");
        let known: BTreeSet<&str> = self
            .recipes
            .iter()
            .flat_map(|recipe| recipe.name.split('-').chain(recipe.words.iter().map(String::as_str)))
            .chain(self.recipes.iter().map(|recipe| recipe.name.as_str()))
            .collect();
        let near = closest(&words.to_lowercase(), &known.into_iter().collect::<Vec<_>>());
        let near = if near.starts_with("did you mean") { near + " " } else { String::new() };
        Problem::no(format!("no recipe is about `{words}`")).fix(format!(
            "{near}`agentengine recipes` lists all, `agentengine kits {words}` looks among the finished pieces, and \
             `agentengine describe` in a game that runs lists what needs no code"
        ))
    }
}

/// How much a recipe has to do with a word.
fn weight(index: &[(String, f64)], word: &str) -> f64 {
    let near = |known: &str| {
        let (short, long) = if known.len() < word.len() { (known, word) } else { (word, known) };
        short.len() >= 4 && long.starts_with(short) && long.len() - short.len() <= 3
    };
    let one = |(known, weight): &(String, f64)| match () {
        () if known == word => *weight,
        () if near(known) => *weight * 0.6,
        () => 0.,
    };
    index.iter().map(one).fold(0., f64::max)
}

/// The words of a question that say something, or all if none does.
fn asked(words: &[String]) -> Vec<String> {
    let words = words.join(" ");
    let some: Vec<String> = parts(&words);
    let empty: Vec<String> = EMPTY.iter().map(|word| stem(word)).collect();
    let mut told: Vec<String> = some.iter().filter(|word| !empty.contains(word)).cloned().collect();
    if told.is_empty() {
        told = some;
    }
    let mut seen = BTreeSet::new();
    told.retain(|word| seen.insert(word.clone()));
    told
}

/// The words of a text, small and without their endings. Two that others write as one, such as `after-image`, are also
/// there as one.
fn parts(text: &str) -> Vec<String> {
    let words = text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
    words.map(|word| stem(&word.to_lowercase())).collect()
}

/// `patrolling`, `patrols` and `patrol` are one word.
fn stem(word: &str) -> String {
    let cut = |ending: &str, least: usize| word.strip_suffix(ending).filter(|rest| rest.len() >= least);
    let twice = |rest: &str| {
        let mut last = rest.chars().rev();
        let (a, b) = (last.next(), last.next());
        a == b && !matches!(a, Some('s' | 'l' | 'e' | 'o')) || a == b && a == Some('l') && rest.len() > 5
    };
    let rest = if let Some(rest) = cut("ies", 2) {
        return format!("{rest}y");
    } else if let Some(rest) = cut("ing", 3).or_else(|| cut("ed", 3)) {
        if twice(rest) { &rest[..rest.len() - 1] } else { rest }
    } else if word.ends_with("ss") || word.ends_with("us") || word.ends_with("is") {
        word
    } else {
        cut("ly", 4).or_else(|| cut("s", 3)).unwrap_or(word)
    };
    // `move` and `moving`.
    rest.strip_suffix('e').filter(|rest| rest.len() >= 3).unwrap_or(rest).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn book() -> Book {
        let (recipes, flaws) = recipe::all(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/recipes"));
        assert!(flaws.is_empty(), "{flaws:?}");
        Book::new(recipes)
    }

    fn first(book: &Book, question: &str) -> String {
        let words: Vec<String> = question.split(' ').map(str::to_owned).collect();
        let found = book.search(&words);
        found.first().map(|(_, recipe)| recipe.name.clone()).unwrap_or_default()
    }

    /// Questions as somebody asks them, and the words of other engines.
    #[test]
    fn a_question_finds_its_answer_first() {
        let book = book();
        let mut wrong = Vec::new();
        for (question, name) in [
            ("how do I make a door that needs a key", "locked-door"),
            ("prefab", "prefab"),
            ("Instantiate", "prefab"),
            ("blueprint", "prefab"),
            ("coroutine", "coroutine"),
            ("WaitForSeconds", "coroutine"),
            ("signal", "events"),
            ("Rigidbody", "move-a-character"),
            ("CharacterBody2D", "move-a-character"),
            ("OnTriggerEnter", "trigger"),
            ("raycast", "raycast"),
            ("LineTraceByChannel", "raycast"),
            ("tween", "tween"),
            ("NavMeshAgent", "click-to-move"),
            ("ScriptableObject", "data-table"),
            ("autoload", "keep-between-levels"),
            ("DontDestroyOnLoad", "keep-between-levels"),
            ("Time.timeScale", "slow-motion"),
            ("Cinemachine", "follow-with-the-camera"),
            ("AnimatedSprite2D", "sprite-animation"),
            ("Debug.DrawLine", "see-what-the-code-thinks"),
            ("PlayerPrefs", "high-scores"),
            ("the screen should shake when I hit somebody", "screen-shake"),
            ("two players on one keyboard", "two-players"),
            ("enemy drops random items", "loot-table"),
            ("undo the last move", "undo"),
            ("how can an enemy walk between two points and chase the player when it sees him", "patrol"),
            ("my game runs slowly", "slow-frame"),
            ("how do I export my game for windows", "export"),
            ("player blinks after getting hurt", "spikes"),
            ("jump feels floaty", "double-jump"),
            ("make it night with lamps", "day-and-night"),
            ("PostProcessVolume", "film-look"),
            ("how do I load a LUT for color grading", "film-look"),
            ("walls the player can destroy", "break-blocks"),
            ("show damage numbers", "pop-up-text"),
            ("pick up a crate and throw it", "carry-things"),
            ("what is different here", "thinking"),
            ("BeginPlay", "thinking"),
            ("how do I add my own 3d model", "own-files"),
            ("import a png", "own-files"),
            ("lock the mouse", "first-person"),
            ("OnCollisionEnter2D", "play-a-sound"),
            ("main menu with level select and credits", "menus"),
            ("how do I pause the game", "pause-menu"),
            ("show lives and score on the screen", "hud"),
            ("dialogue with an npc", "dialogue"),
            ("show a message when you press E near a sign", "dialogue"),
            ("how do I open a treasure chest", "treasure-chest"),
            ("inventory with slots and items", "inventory"),
            ("let the player equip a helmet", "inventory"),
            ("npc that sells potions", "merchant"),
            ("buy upgrades with coins", "shop"),
            ("quest log with objectives", "quest"),
            ("give the player a mission", "quest"),
            ("enemies spawn faster over time", "waves"),
            ("draw a line behind a moving object", "trail"),
            ("TrailRenderer", "trail"),
            ("fade to black between scenes", "next-level"),
            ("let the camera orbit around an object", "follow-with-the-camera"),
            ("give the npc a quest", "quest"),
            ("typewriter text effect", "dialogue"),
            ("make an object follow the mouse", "aim-with-mouse"),
            ("how do I make a loading screen", "menus"),
            ("snake game on a grid", "turn-based"),
            ("make the enemy drop a key", "loot-table"),
            ("enemy that attacks the player when it sees him", "enemy"),
            ("AI Perception", "enemy"),
            ("show on the ground where the boss will hit", "boss-fight"),
            ("jump on enemies to kill them like in mario", "stomp"),
            ("play a sound when I pick up a coin", "play-a-sound"),
            ("the camera should not go through walls", "follow-with-the-camera"),
            ("save the position of the player", "save-and-load"),
            ("my player gets stuck on walls when jumping", "move-a-character"),
            ("my enemy should walk back and forth and chase me", "patrol"),
            ("show the health over the enemy", "health-bar"),
            ("rotate an object continuously", "spin"),
            ("get the distance between two entities", "find-by-tag"),
            ("detect collision between bullet and enemy", "shoot-bullets"),
            ("make a platform go up and down", "moving-platform"),
            ("camera zoom with mouse wheel", "follow-with-the-camera"),
            ("how do I make a game like zelda", "seen-from-above"),
            ("explosive barrel", "explosive-barrel"),
            ("a barrel that explodes when I shoot it", "explosive-barrel"),
        ] {
            let found = first(&book, question);
            if found != name {
                wrong.push(format!("`{question}` finds `{found}`, not `{name}`"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        // There is one for each world, and whoever says one word sees both.
        for word in ["barrel", "explode", "blast", "explosion"] {
            let found = book.search(&[word.to_owned()]);
            assert!(found.iter().take(3).any(|(_, recipe)| recipe.name == "explosive-barrel"), "{word}");
        }
    }

    /// The table of what others call it says nothing that is not there.
    #[test]
    fn the_table_leads_to_recipes() {
        let book = book();
        assert!(book.rows.len() >= 60, "{} rows", book.rows.len());
        for row in &book.rows {
            assert!(!row.unity.is_empty() && !row.godot.is_empty() && !row.here.is_empty(), "{row:?}");
            for name in &row.recipes {
                assert!(book.recipes.iter().any(|recipe| recipe.name == *name), "`{}`: no recipe `{name}`", row.what);
            }
        }
        let rows =
            |words: &str| book.rows_of(&[words.to_owned()]).into_iter().map(|row| row.what.clone()).collect::<Vec<_>>();
        assert_eq!(rows("NavMeshAgent"), ["A way around walls"]);
        assert_eq!(rows("how does somebody walk"), Vec::<String>::new());
        for table in ["unity", "Godot", "unreal and unity"] {
            assert_eq!(book.named(&[table.into()]).unwrap().name, TABLE);
        }
    }

    /// What a page tells somebody to type can be typed.
    #[test]
    fn pages_name_commands_that_exist() {
        let book = book();
        let mut lines = 0;
        for recipe in book.recipes.iter().filter(|recipe| recipe.is_page()) {
            let mut kind = "";
            for line in recipe.text.lines() {
                if let Some(next) = line.strip_prefix("```") {
                    kind = next;
                } else if let Some(call) = line.trim().strip_prefix("agentengine ").filter(|_| kind != "text") {
                    lines += 1;
                    let call = call.split(" #").next().unwrap_or(call);
                    let command = call.split_whitespace().next().unwrap_or_default();
                    let known = crate::COMMANDS.contains(&command) || crate::step::NAMES.contains(&command);
                    assert!(known, "{}: {line}", recipe.name);
                    let script = call.split_once(" \"").and_then(|(_, rest)| rest.split('"').next());
                    if let Some(script) = script.filter(|_| ["run", "restart", "try", "record"].contains(&command)) {
                        crate::step::script(script, 1)
                            .unwrap_or_else(|problem| panic!("{}: {line}: {problem}", recipe.name));
                    } else if crate::step::NAMES.contains(&command) {
                        crate::step::script(call, 1)
                            .unwrap_or_else(|problem| panic!("{}: {line}: {problem}", recipe.name));
                    }
                }
            }
        }
        assert!(lines > 20, "{lines}");
    }

    #[test]
    fn one_word_has_many_endings() {
        for (one, other) in [("patrolling", "patrols"), ("move", "moving"), ("dropped", "drops"), ("enemies", "enemy")]
        {
            assert_eq!(stem(one), stem(other), "{one} {other}");
        }
        assert_eq!(asked(&["how do I make a door?".into()]), ["door"]);
        assert_eq!(asked(&["what is it".into()]), parts("what is it"));
    }
}
