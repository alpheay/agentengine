//! `kits`: the finished pieces of the engine. All of them, those that fit some words, one with all that is known of
//! it, and their pictures in one.
use crate::add::{self, List};
use crate::brief::clip;
use crate::compile::many;
use crate::engine::{self, Engine};
use crate::games;
use crate::kit::{self, Kit, World};
use crate::out::Context;
use crate::problem::{Problem, Result, closest};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// How wide a line of the list is.
const LINE: usize = 104;
/// So many pieces that fit some words get a line. The others fit less well, and `--all` shows them too.
const FIT: usize = 10;
/// So many lines of what a piece says about its use come before `add`, which prints all of them.
const USE: usize = 24;
/// The most pictures of a sheet. More would be too small to tell anything, and too large a file for some clients.
const CELLS: usize = 20;

/// The kits of the engine that is used here, and what the game here has of them.
struct Shelf {
    engine: Engine,
    folder: PathBuf,
    kits: Vec<Kit>,
    /// Nothing outside of a game.
    root: Option<PathBuf>,
    list: List,
}

fn shelf(context: &Context) -> Result<Shelf> {
    let (engine, game) = engine::find(context)?;
    let folder = engine.kits()?;
    let root = game.ok().map(|game| game.root);
    let list = root.as_deref().map(List::read).transpose()?.unwrap_or_default();
    Ok(Shelf { engine, kits: kit::all(&folder).0, folder, root, list })
}

pub fn run(context: &mut Context, words: &[String]) -> Result<()> {
    let shelf = shelf(context)?;
    if let [word] = words
        && !shelf.kits.iter().any(|kit| kit.group() == word)
        && (word.contains('/') || shelf.kits.iter().any(|kit| kit.short() == word))
    {
        let kit = one(&shelf.kits, word)?;
        return details(context, &shelf, kit);
    }
    if let [word] = words
        && word == kit::START
    {
        return starts(context, &shelf);
    }
    let found = search(&shelf.kits, words)?;
    let (is_all, count) = (context.most == usize::MAX, found.len());
    let values: Vec<Value> = found.iter().map(|kit| value(&shelf, kit)).collect();
    let values = json!({"engine": shelf.engine.folder, "kits": values});
    let is_group = found.windows(2).all(|pair| pair[0].group() == pair[1].group());
    if words.is_empty() && !is_all && !is_group {
        whole(context, groups(&found), &values);
        return Ok(());
    }
    let shown = if is_all || is_group { count } else { count.min(FIT) };
    let found = &found[..shown];
    let wide = found.iter().map(|kit| kit.name.len()).max().unwrap_or(0);
    let line = |kit: &&Kit| {
        let world = if kit.world == World::Any { "" } else { kit.world.name() };
        let own = if shelf.list.0.contains_key(&kit.name) { "[in the game] " } else { "" };
        let line = format!("{:wide$}  {world:5}  {own}{}", kit.name, kit.about.replace('\n', " "));
        clip(line.trim_end(), LINE)
    };
    let mut text: Vec<String> = found.iter().map(line).collect();
    text.push(format!(
        "{}{}. `kits NAME` tells about one, `kits --sheet{}` shows their pictures, `add NAME` copies one",
        many(count, "piece"),
        if shown < count { format!(", the {shown} that fit best (`--all`)") } else { String::new() },
        words.iter().map(|word| format!(" {word}")).collect::<String>(),
    ));
    whole(context, text, &values);
    Ok(())
}

/// Only the names, by group and world.
fn groups(kits: &[&Kit]) -> Vec<String> {
    let names: BTreeSet<&str> = kits.iter().map(|kit| kit.group()).collect();
    let wide = names.iter().map(|name| name.len()).max().unwrap_or(0);
    let line = |group: &&str| {
        let of = |world: World| {
            let own = kits.iter().filter(|kit| kit.group() == *group && kit.world == world);
            let own: Vec<&str> = own.map(|kit| kit.short()).collect();
            let head = if world == World::Any { String::new() } else { format!("{}: ", world.name()) };
            (!own.is_empty()).then(|| head + &own.join(" "))
        };
        let parts: Vec<String> = [World::Any, World::Space, World::Flat].into_iter().filter_map(of).collect();
        format!("{group:wide$}  {}", parts.join("; "))
    };
    let mut text: Vec<String> = names.iter().map(line).collect();
    text.push(format!(
        "{}. `kits WORDS`, such as `kits sword fight`, finds those that fit, and `kits GROUP` has a line for each of a \
         group. `kits NAME` tells about one, `kits --sheet GROUP` shows their pictures, `add NAME` copies one. `kits \
         start` has whole games to begin with",
        many(kits.len(), "piece")
    ));
    text
}

/// The whole games, each with its picture and the call that takes it.
fn starts(context: &mut Context, shelf: &Shelf) -> Result<()> {
    let all: Vec<&Kit> = shelf.kits.iter().filter(|kit| kit.is_start()).collect();
    if all.is_empty() {
        return Err(
            Problem::no("this engine has no whole game to begin with").fix("`agentengine kits` lists its pieces")
        );
    }
    let mut text = Vec::new();
    let most = if context.most == usize::MAX { usize::MAX } else { 2 * LINE };
    let line =
        |kit: &&Kit| clip(&format!("{} ({}): {}", kit.name, kit.world.name(), kit.about.replace('\n', " ")), most);
    text.extend(all.iter().map(line));
    let names: Vec<&str> = all.iter().map(|kit| kit.short()).collect();
    text.push(format!("take it: agentengine new NAME --start {}", names.join("|")));
    let shown = pictures(&all);
    let sheet =
        (!shown.is_empty()).then(|| draw(context, shelf, &shown[..shown.len().min(CELLS)], None)).transpose()?;
    text.extend(sheet.as_ref().map(|file| format!("{}  their pictures", crate::pictures::named(file))));
    context.pictures.extend(sheet.clone());
    let values: Vec<Value> = all.iter().map(|kit| value(shelf, kit)).collect();
    whole(context, text, &json!({"engine": shelf.engine.folder, "kits": values, "picture": sheet}));
    Ok(())
}

/// The starting points in which this piece can be seen at work, also when another piece brings it there.
pub fn seen_in<'a>(kits: &'a [Kit], name: &str) -> Vec<&'a str> {
    let has = |start: &&Kit| {
        let all = kit::with_needs(kits, std::slice::from_ref(&start.name));
        start.name != name && all.iter().any(|kit| kit.name == name)
    };
    kits.iter().filter(|kit| kit.is_start()).filter(has).map(Kit::short).collect()
}

/// Say all of it. Whoever asks for one piece needs every line.
pub fn whole(context: &mut Context, text: Vec<String>, value: &Value) {
    let most = std::mem::replace(&mut context.most, usize::MAX);
    context.answer(text, value, "");
    context.most = most;
}

/// The piece with this name, which can lack its group when nobody else has the same.
pub fn one<'a>(kits: &'a [Kit], name: &str) -> Result<&'a Kit> {
    let name = name.trim_end_matches('/');
    let found: Vec<&Kit> = match kits.iter().find(|kit| kit.name == name) {
        Some(kit) => return Ok(kit),
        None => kits.iter().filter(|kit| kit.short() == name || kit.module() == name).collect(),
    };
    match &found[..] {
        [one] => Ok(one),
        [] => {
            // With the group when it was given, because then the mistake can be in it.
            let whole = name.contains('/');
            let known: Vec<&str> = kits.iter().map(|kit| if whole { kit.name.as_str() } else { kit.short() }).collect();
            let near = closest(name, &known);
            let fix = if near.starts_with("did you mean") {
                near
            } else {
                "`agentengine kits` lists all, `agentengine kits WORD ..` those that fit".to_owned()
            };
            Err(Problem::no(format!("there is no piece `{name}`")).fix(fix))
        }
        _ => {
            let names: Vec<&str> = found.iter().map(|kit| kit.name.as_str()).collect();
            Err(Problem::usage(format!("`{name}` is the name of {} pieces", names.len()))
                .fix(format!("use one of: {}", names.join(", "))))
        }
    }
}

/// Those that fit the words best, first. The name of a group alone is all of that group.
fn search<'a>(kits: &'a [Kit], words: &[String]) -> Result<Vec<&'a Kit>> {
    let words: Vec<String> = words.iter().flat_map(|word| word.split([' ', ',', '/'])).map(str::to_lowercase).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).filter(|word| !word.is_empty()).collect();
    if let [group] = &words[..]
        && kits.iter().any(|kit| kit.group() == *group)
    {
        return Ok(kits.iter().filter(|kit| kit.group() == *group).collect());
    }
    if words.is_empty() {
        return Ok(kits.iter().collect());
    }
    let mut found: Vec<((usize, u32), &Kit)> = kits.iter().map(|kit| (fits(kit, &words), kit)).collect();
    let most = found.iter().map(|((count, _), _)| *count).max().unwrap_or(0);
    if most == 0 {
        let known: BTreeSet<&str> =
            kits.iter().flat_map(|kit| kit.tags.iter().map(String::as_str).chain(kit.name.split(['/', '-']))).collect();
        let near = closest(words[0], &known.into_iter().collect::<Vec<_>>());
        let words = words.join(" ");
        let fix = if near.starts_with("did you mean") { near } else { "`agentengine kits` lists all".into() };
        let fix = format!("{fix}, and `agentengine recipes {words}` tells how something is done");
        return Err(Problem::no(format!("no piece fits `{words}`")).fix(fix));
    }
    found.retain(|((count, _), _)| *count == most);
    found.sort_by(|(a, _), (b, _)| b.cmp(a));
    Ok(found.into_iter().map(|(_, kit)| kit).collect())
}

/// Finds pieces for somebody who has only words, and says nothing when none fits.
pub struct Finder(Shelf);
impl Finder {
    pub fn new(context: &Context) -> Result<Self> {
        shelf(context).map(Self)
    }
    /// Names of pieces that are about all of the words, or all but one of several, and do not only mention them. Those
    /// that the game has are no news.
    pub fn fitting(&self, words: &str, flat: bool) -> Vec<&str> {
        let other = if flat { World::Space } else { World::Flat };
        let parts: Vec<&str> = words.split(' ').filter(|word| !word.is_empty()).collect();
        let found = search(&self.0.kits, &[words.to_owned()]).unwrap_or_default();
        let about = |kit: &Kit| weights(kit, &parts).into_iter().filter(|weight| *weight >= TAG).count();
        let fit = found.into_iter().filter(|kit| about(kit) + usize::from(parts.len() > 2) >= parts.len());
        let new = fit.filter(|kit| kit.world != other && !self.0.list.0.contains_key(&kit.name) && !kit.is_start());
        new.map(|kit| kit.name.as_str()).collect()
    }
}

/// How many of the words a piece has, and how much they say about it.
fn fits(kit: &Kit, words: &[&str]) -> (usize, u32) {
    let weights: Vec<u32> = weights(kit, words).into_iter().filter(|weight| *weight > 0).collect();
    (weights.len(), weights.iter().sum())
}

/// What a tag counts.
const TAG: u32 = 6;

/// How much each of the words says about a piece.
fn weights(kit: &Kit, words: &[&str]) -> Vec<u32> {
    let parts = |text: &str| -> Vec<String> {
        let words = text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
        words.map(str::to_lowercase).collect()
    };
    let tags: Vec<String> = kit.tags.iter().flat_map(|tag| parts(tag)).collect();
    let places = [(parts(&kit.name), 8), (tags, TAG), (parts(&kit.about), 2), (parts(&kit.usage), 1)];
    let weight = |word: &str| {
        let one = |(all, weight): &(Vec<String>, u32)| {
            let same = all.iter().any(|one| one == word);
            let near = same || all.iter().any(|one| alike(one, word));
            if same { *weight * 2 } else { u32::from(near) * *weight }
        };
        places.iter().map(one).max().unwrap_or(0)
    };
    words.iter().map(|word| weight(word)).collect()
}

/// `fight` and `fighter`, `door` and `doors`.
fn alike(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    short.len() >= 3 && long.starts_with(short) && long.len() - short.len() <= 3
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1000 => format!("{bytes} bytes"),
        1000..1_000_000 => format!("{} KB", bytes.div_ceil(1000)),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

pub fn bytes<'a>(files: impl Iterator<Item = &'a Path>) -> u64 {
    files.filter_map(|file| file.metadata().ok()).map(|file| file.len()).sum()
}

/// `assets/prefabs (2), src/kit/knight.rs, 1.4 MB`: where files go, without a line for each of them.
pub fn short<'a>(files: impl Iterator<Item = &'a str>, bytes: u64) -> String {
    let mut folders: Vec<(&str, Vec<&str>)> = Vec::new();
    for file in files {
        let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
        match folders.iter_mut().find(|(known, _)| *known == folder) {
            Some((_, files)) => files.push(file),
            None => folders.push((folder, vec![file])),
        }
    }
    let one = |(folder, files): &(&str, Vec<&str>)| match &files[..] {
        [file] => (*file).to_owned(),
        files => format!("{} ({} files)", if folder.is_empty() { "." } else { folder }, files.len()),
    };
    format!("{}, {}", folders.iter().map(one).collect::<Vec<_>>().join(", "), size(bytes))
}

fn details(context: &mut Context, shelf: &Shelf, kit: &Kit) -> Result<()> {
    let picture = Some(kit.picture_file()).filter(|file| file.is_file());
    let is_all = context.most == usize::MAX;
    let mut text = vec![format!("{}: {}", kit.name, kit.about)];
    let mut line = |name: &str, what: String| {
        // How somebody finds it, what it weighs and whose it is matters to few who ask.
        if !what.is_empty() && (is_all || !["tags", "files", "drawn", "features", "from"].contains(&name)) {
            text.push(format!("  {:10}{what}", format!("{name}:")));
        }
    };
    if let (Some(root), Some(entry)) = (&shelf.root, shelf.list.0.get(&kit.name)) {
        let changed = entry.files.iter().filter(|(file, hash)| add::hash_of(&root.join(file)).as_ref() != Some(hash));
        let changed = match changed.count() {
            0 => String::new(),
            count => format!(", {} changed since", many(count, "file")),
        };
        line("here", format!("in this game, from {}{changed}", entry.engine));
    }
    line("tags", kit.tags.join(", "));
    line("world", kit.world.name().to_owned());
    line("picture", picture.as_ref().map(|file| file.display().to_string()).unwrap_or_default());
    let files = [kit.files(), kit.game()].concat();
    let whole_size = bytes(files.iter().map(|file| file.from.as_path()));
    line(
        "files",
        if files.is_empty() { String::new() } else { short(files.iter().map(|file| file.to.as_str()), whole_size) },
    );
    if let Some(cost) = &kit.cost {
        let count = |count: Option<u64>, what: &str| count.map(|count| format!("{}, ", many(count as usize, what)));
        let (triangles, draws) = (count(cost.triangles, "triangle"), count(cost.draws, "draw call"));
        let parts = [triangles, draws].into_iter().flatten().collect::<String>();
        line("drawn", format!("{parts}{} ms on {} for its picture", cost.draw, cost.on));
    }
    line("needs", kit.needs.join(", "));
    // Each of them is a whole game: `new NAME --start action`.
    line(
        "starts",
        match seen_in(&shelf.kits, &kit.name) {
            starts if starts.is_empty() => String::new(),
            starts => format!("agentengine new NAME --start {}", starts.join("|")),
        },
    );
    line("features", kit.features.join(", "));
    for from in &kit.from {
        let changed = if from.changed.is_empty() { String::new() } else { format!(" ({})", from.changed) };
        line("from", format!("\"{}\" by {}, {}, {}{changed}", from.title, from.author, from.licence, from.source));
    }
    let take = if kit.is_start() {
        format!("agentengine new NAME --start {}", kit.short())
    } else {
        format!("agentengine add {}", kit.name)
    };
    line("take it", take);
    let lines: Vec<&str> = kit.usage.trim_end().lines().collect();
    // A start is no piece that `add` could copy, and says less.
    let shown = if is_all || kit.is_start() || lines.len() <= USE + 6 { lines.len() } else { USE };
    text.push(format!("use:\n{}", indented(&lines[..shown].join("\n"))));
    if shown < lines.len() {
        text.push(format!("  .. {} more lines, which `add` prints too. `--all` shows them now", lines.len() - shown));
    }
    context.pictures.extend(picture);
    whole(context, text, &value(shelf, kit));
    Ok(())
}

pub fn indented(text: &str) -> String {
    let line = |line: &str| if line.is_empty() { String::new() } else { format!("  {line}") };
    text.lines().map(line).collect::<Vec<_>>().join("\n")
}

fn value(shelf: &Shelf, kit: &Kit) -> Value {
    let files = [kit.files(), kit.game()].concat();
    let picture = Some(kit.picture_file()).filter(|file| file.is_file());
    let from = |from: &kit::From| {
        json!({"files": from.files, "title": from.title, "author": from.author, "licence": from.licence,
            "source": from.source, "date": from.date, "changed": from.changed})
    };
    json!({
        "name": kit.name, "about": kit.about, "tags": kit.tags, "world": kit.world.name(), "needs": kit.needs,
        "features": kit.features, "use": kit.usage, "picture": picture, "starts": seen_in(&shelf.kits, &kit.name),
        "files": files.iter().map(|file| file.to.as_str()).collect::<Vec<_>>(),
        "bytes": bytes(files.iter().map(|file| file.from.as_path())),
        "cost": kit.cost.as_ref().map(|cost| json!({"triangles": cost.triangles, "draws": cost.draws,
            "draw_ms": cost.draw, "on": cost.on})),
        "from": kit.from.iter().map(from).collect::<Vec<_>>(),
        "here": shelf.list.0.get(&kit.name).map(|entry| entry.engine.clone()),
    })
}

fn pictures<'a>(kits: &[&'a Kit]) -> Vec<(&'a str, PathBuf)> {
    kits.iter().map(|kit| (kit.name.as_str(), kit.picture_file())).filter(|(_, file)| file.is_file()).collect()
}

/// Several pictures in one, and the file that it is in.
fn draw(context: &Context, shelf: &Shelf, shown: &[(&str, PathBuf)], out: Option<&str>) -> Result<PathBuf> {
    let picture = crate::pictures::sheet(shown, false)?;
    let file = match (out, &shelf.root) {
        (Some(file), _) => context.folder.join(file),
        (None, Some(root)) => games::folder(root, "shots")?.join("kits.png"),
        (None, None) => {
            let folder = std::env::temp_dir().join("agentengine");
            std::fs::create_dir_all(&folder).map_err(|e| Problem::file(&folder, &e))?;
            folder.join("kits.png")
        }
    };
    picture.write(&file)?;
    Ok(file)
}

/// The pictures of a group, or of what fits the words, in one.
pub fn sheet(context: &mut Context, words: &[String], out: Option<&str>) -> Result<()> {
    let shelf = shelf(context)?;
    let named = |word: &String| shelf.kits.iter().find(|kit| kit.name == *word);
    // Some names, or words as for the list.
    let all = if !words.is_empty() && words.iter().all(|word| named(word).is_some()) {
        words.iter().filter_map(named).collect()
    } else {
        search(&shelf.kits, words)?
    };
    let shown = pictures(&all);
    if shown.is_empty() {
        return Err(Problem::no(format!("no picture lies in {}", shelf.folder.display())));
    }
    let more = shown.len().saturating_sub(CELLS);
    let file = draw(context, &shelf, &shown[..shown.len() - more], out)?;
    let mut text = vec![format!(
        "{}  {} of {}",
        crate::pictures::named(&file),
        many(shown.len() - more, "picture"),
        many(all.len(), "piece")
    )];
    if more > 0 {
        let names: Vec<&str> = shown[CELLS..].iter().map(|(name, _)| *name).collect();
        text.push(format!("not on it: {}. A group or words show fewer at once", names.join(", ")));
    }
    let names: Vec<&str> = shown[..shown.len() - more].iter().map(|(name, _)| *name).collect();
    context.pictures.push(file.clone());
    whole(context, text, &json!({"picture": file, "shown": names, "more": more}));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kits() -> Vec<Kit> {
        let kit = |name: &str, about: &str, tags: &[&str]| Kit {
            name: name.into(),
            about: about.into(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            ..Kit::default()
        };
        vec![
            kit("character/knight", "A knight in plate with a sword.", &["person", "melee"]),
            kit("system/melee", "Strikes that hit once, for swords and axes.", &["fight"]),
            kit("weapon/sword", "A long blade.", &["melee"]),
            kit("weapon/knight", "A figure of chess.", &["board"]),
        ]
    }

    #[test]
    fn words_find_what_fits_best() {
        let kits = kits();
        let find = |words: &str| {
            let words: Vec<String> = words.split(' ').map(str::to_owned).collect();
            search(&kits, &words).map(|found| found.iter().map(|kit| kit.name.clone()).collect::<Vec<_>>())
        };
        assert_eq!(find("weapon").unwrap(), ["weapon/sword", "weapon/knight"]);
        assert_eq!(find("sword").unwrap(), ["weapon/sword", "character/knight", "system/melee"]);
        assert_eq!(find("melee swords").unwrap(), ["system/melee", "weapon/sword", "character/knight"]);
        assert_eq!(find("fighting").unwrap(), ["system/melee"]);
        assert!(find("mele").is_ok());
        let problem = find("perosn").unwrap_err();
        assert!(problem.fix.contains("`person`"), "{problem}");
    }

    #[test]
    fn a_short_name_is_enough_for_one() {
        let kits = kits();
        assert_eq!(one(&kits, "sword").unwrap().name, "weapon/sword");
        assert!(one(&kits, "knight").unwrap_err().fix.contains("character/knight, weapon/knight"));
        assert!(one(&kits, "sowrd").unwrap_err().fix.contains("`sword`"));
        assert!(one(&kits, "waepon/sword").unwrap_err().fix.contains("`weapon/sword`"));
    }

    #[test]
    fn files_are_told_by_their_folders() {
        let files = ["assets/a/x.png", "assets/a/y.png", "src/kit/a.rs"];
        assert_eq!(short(files.into_iter(), 1_440_000), "assets/a (2 files), src/kit/a.rs, 1.4 MB");
        assert_eq!(clip("one two, three", 11), "one two ..");
    }

    // What reads a piece, `kit.rs`, is also a part of the folder `kits`, and its tests are only here.

    fn write(folder: &Path, files: &[(&str, &str)]) {
        for (path, text) in files {
            let file = folder.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
    }

    const KNIGHT: &str = "about = \"A knight.\"\nuse = \"prefab\"\nneeds = [\"rig/person\"]\n\
        made = \"by hand\"\nworld = \"space\"\n[picture]\nscript = \"step 5\"\n";

    #[test]
    fn a_piece_knows_its_files_and_what_it_needs() {
        let folder = tempfile::tempdir().unwrap();
        write(
            folder.path(),
            &[
                ("person/iron-knight/kit.toml", KNIGHT),
                ("person/iron-knight/assets/prefabs/iron-knight.toml", "character = {}\nparts.a.body2 = {}"),
                ("person/iron-knight/src/iron-knight.rs", "// Physics2\npub fn types(types: &mut Types) {}\n"),
                ("person/iron-knight/demo/demo.toml", ""),
                ("rig/person/kit.toml", "about = \"Bones.\"\nuse = \"x\"\n"),
                ("rig/person/src/person.rs", "pub fn body(turns: u32) {} // A Body.\n"),
                ("rig/person/demo/demo.toml", ""),
            ],
        );
        let (kits, flaws) = kit::all(folder.path());
        assert!(flaws.is_empty(), "{flaws:?}");
        let knight = &kits[0];
        assert_eq!((knight.name.as_str(), knight.module().as_str()), ("person/iron-knight", "iron_knight"));
        let files: Vec<String> = knight.files().into_iter().map(|file| file.to).collect();
        assert_eq!(files, ["assets/prefabs/iron-knight.toml", "src/kit/iron_knight.rs"]);
        assert_eq!(knight.features, ["physics"], "it is a piece in space");
        assert!(kits[1].features.is_empty(), "code can call its own things like a component");
        let names: Vec<&str> =
            kit::with_needs(&kits, &["person/iron-knight".into()]).iter().map(|kit| kit.name.as_str()).collect();
        assert_eq!(names, ["rig/person", "person/iron-knight"]);
        assert!(kit::has_types("use a;\npub fn types(types: &mut Types) {") && !kit::has_types("    pub fn types("));
    }

    #[test]
    fn every_mistake_has_a_place_and_advice() {
        let folder = tempfile::tempdir().unwrap();
        let from = "\n[[from]]\nfiles = [\"assets/a.glb\", \"assets/b.glb\"]\ntitle = \"T\"\nauthor = \"A\"\n\
            licence = \"CC-BY-4.0\"\nsource = \"a page\"\ndate = \"today\"\n";
        write(
            folder.path(),
            &[
                ("a/one/kit.toml", &format!("about = \"x\"\ntagz = []\nworld = \"spice\"\nneeds = [\"a/tow\"]{from}")),
                ("a/one/assets/a.glb", "x"),
                ("a/one/assets/c.glb", "x"),
                ("a/one/src/other.rs", ""),
                ("a/one/game/x", ""),
                ("a/two/kit.toml", "about = \"x\"\nuse = \"y\"\nmade = \"z\"\n"),
                ("a/two/assets/A.glb", "x"),
                ("a/three/kit.toml", "about = \"x\nuse ="),
            ],
        );
        let (_, flaws) = kit::all(folder.path());
        let told: Vec<String> = flaws.iter().map(ToString::to_string).collect();
        for part in [
            "kits/a/one/kit.toml:2: there is no key `tagz`\n  fix: did you mean `tags`?",
            "kits/a/one/kit.toml:3: there is no world `spice`\n  fix: did you mean `space`?",
            "kit.toml: `use` is missing",
            "there is no file assets/b.glb",
            "`CC-BY-4.0` is no licence for a piece",
            "`a page` is no address",
            "`today` is no date",
            "nobody uses src/other.rs\n  fix: the code of a piece is one file: src/one.rs",
            "nobody uses game/x",
            "nobody knows the origin of assets/c.glb\n",
            "it needs `a/tow`, and there is no such piece\n  fix: did you mean `a/two`?",
            "assets/A.glb belongs to a/one too",
            "kits/a/three/kit.toml:1: ",
        ] {
            assert!(told.iter().any(|told| told.contains(part)), "{part}\n{told:#?}");
        }
        assert_eq!(told.len(), 13, "{told:#?}");
    }
}
