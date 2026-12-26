//! Where pictures go and are found, and `sheet A.png B.png ..`: pictures that exist on one sheet, such as those that tests
//! have written. No game has to run for it.
use crate::args::Args;
use crate::compile::many;
use crate::games::folder;
use crate::kept;
use crate::out::Context;
use crate::problem::{Problem, Result};
use crate::wish::is_picture;
use crate::words::Word;
use serde_json::json;
use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};

/// The most pictures of a sheet. In more nobody sees anything.
const MOST: usize = 40;

/// Where a picture of this name goes. `before` is `.x/shots/before.png`, and a name with an ending or a folder is what it
/// says, from the folder of whoever has called.
pub fn place(here: &Path, root: &Path, name: &str) -> Result<PathBuf> {
    let file = Path::new(name);
    if file.extension().is_none() && file.file_name().is_some_and(|own| own == name) {
        return Ok(folder(root, "shots")?.join(format!("{name}.png")));
    }
    let file = here.join(file);
    let file = if file.extension().is_none() { file.with_extension("png") } else { file };
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder).map_err(|e| Problem::file(folder, &e))?;
    }
    Ok(file)
}

/// A file as somebody names it who has called here. `before` can also be what `shot before` has drawn.
pub fn find(here: &Path, name: &str) -> PathBuf {
    let shots = kept::root(here).unwrap_or_else(|| here.to_owned()).join(".x").join("shots");
    let places = [here.join(name), shots.join(name), shots.join(format!("{name}.png"))];
    places.into_iter().find(|file| file.is_file()).unwrap_or_else(|| here.join(name))
}

/// Whether a picture has got its name from this program, `t120-game.png`, so that it can go when there are too many.
pub fn is_numbered(file: &Path) -> bool {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    name.strip_prefix('t').is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

/// Whether these words name pictures, and not the views of a game.
pub fn are_pictures(words: &[Word]) -> bool {
    let is_out = |at: usize| words.get(at).is_some_and(|word| !word.quoted && word.text == "--out");
    let is_name = |(at, word): &(usize, &Word)| !word.text.starts_with("--") && (*at == 0 || !is_out(at - 1));
    words.iter().enumerate().find(is_name).is_some_and(|(_, word)| is_picture(&word.text))
}

/// `sheet FILE|PATTERN .. [--out FILE]`.
pub fn run(context: &mut Context, words: Vec<Word>) -> Result<()> {
    let mut args = Args::new("sheet", words);
    let out = args.text("--out")?;
    let words: Vec<String> = args.rest()?.into_iter().map(|word| word.text).collect();
    let root = kept::root(&context.folder).unwrap_or_else(|| context.folder.clone());
    let file = place(&context.folder, &root, out.as_deref().unwrap_or("sheet"))?;
    let mut files: Vec<PathBuf> = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let found: Vec<PathBuf> = if word.contains('*') {
            // Not the sheet of the last time.
            fitting(&context.folder, word).into_iter().filter(|found| *found != file).collect()
        } else {
            // Without an ending it is more likely the name of the sheet.
            [find(&context.folder, word)].into_iter().filter(|file| is_picture(word) && file.is_file()).collect()
        };
        if found.is_empty() {
            let problem = Problem::no(format!("there is no picture `{word}`"));
            return Err(if at > 0 && at + 1 == words.len() {
                problem.fix(format!("if that is where the sheet goes: `--out {word}`"))
            } else {
                problem.fix("name files here or in .x/shots, or a pattern in quotes, such as \"shots/*.png\"")
            });
        }
        files.extend(found);
    }
    let left = files.split_off(files.len().min(MOST));
    let named = named(&files);
    let sheet =
        crate::pictures::sheet(&named.iter().map(|(name, file)| (&**name, file.clone())).collect::<Vec<_>>(), true)?;
    sheet.write(&file)?;
    let mut text = vec![format!("{} in {}", many(files.len(), "picture"), crate::pictures::named(&file))];
    if let Some(first) = left.first() {
        text.push(format!("not on it: {}, from {} on", many(left.len(), "more picture"), first.display()));
    }
    let names: Vec<&String> = named.iter().map(|(name, _)| name).collect();
    let value = json!({"sheet": file, "pictures": names, "more": left.len()});
    context.pictures.push(file);
    context.answer(text, &value, "");
    Ok(())
}

/// The pictures that a pattern fits, in the order of their names. A * stands for any part of one name in the path.
fn fitting(here: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut found = vec![PathBuf::new()];
    for part in Path::new(pattern).components() {
        let part = part.as_os_str().to_string_lossy();
        let mut next = Vec::new();
        for place in found {
            if !part.contains('*') {
                next.push(place.join(&*part));
                continue;
            }
            let names = fs::read_dir(here.join(&place)).into_iter().flatten().flatten().map(|entry| entry.file_name());
            let mut names: Vec<String> = names.map(|name| name.to_string_lossy().into_owned()).collect();
            // As in a shell, those with a dot only if somebody asks for them.
            names.retain(|name| fits(&part, name) && (!name.starts_with('.') || part.starts_with('.')));
            names.sort_by(|a, b| in_order(a, b));
            next.extend(names.into_iter().map(|name| place.join(name)));
        }
        found = next;
    }
    let picture = |file: &PathBuf| is_picture(&file.to_string_lossy()) && file.is_file();
    found.into_iter().map(|file| here.join(file)).filter(picture).collect()
}

fn fits(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == name,
        Some((start, rest)) => name.strip_prefix(start).is_some_and(|name| {
            name.char_indices().map(|(at, _)| at).chain([name.len()]).any(|at| fits(rest, &name[at..]))
        }),
    }
}

/// `t9` comes before `t10`.
fn in_order(a: &str, b: &str) -> Ordering {
    let number = |text: &str| {
        let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        text[..digits].parse::<u64>().ok().map(|number| (number, digits))
    };
    let (mut a, mut b) = (a, b);
    loop {
        if let (Some((one, long)), Some((other, wide))) = (number(a), number(b)) {
            if one != other {
                return one.cmp(&other);
            }
            (a, b) = (&a[long..], &b[wide..]);
        }
        match (a.chars().next(), b.chars().next()) {
            (Some(one), Some(other)) if one == other => (a, b) = (&a[one.len_utf8()..], &b[other.len_utf8()..]),
            (one, other) => return one.cmp(&other),
        }
    }
}

/// Each with what stands below it: its name, and its folder too when several have the same.
fn named(files: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let stem = |file: &Path| file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let name = |file: &PathBuf| {
        let own = stem(file);
        let above = file.parent().and_then(Path::file_name).map(|above| above.to_string_lossy().into_owned());
        match above {
            Some(above) if files.iter().filter(|other| stem(other) == own).count() > 1 => format!("{above}/{own}"),
            _ => own,
        }
    };
    files.iter().map(|file| (name(file), file.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_name_goes_to_the_shots_and_any_other_is_what_it_says() {
        let place = |name: &str| {
            let root = tempfile::tempdir().unwrap();
            let here = root.path().join("sub");
            let file = super::place(&here, root.path(), name).unwrap();
            assert!(file.parent().unwrap().is_dir(), "{}", file.display());
            file.strip_prefix(root.path()).unwrap().to_string_lossy().replace('\\', "/")
        };
        assert_eq!(place("before"), ".x/shots/before.png");
        assert_eq!(place("before.png"), "sub/before.png");
        assert_eq!(place("art/before"), "sub/art/before.png");
        assert!(is_numbered(Path::new("a/t120-game.png")) && !is_numbered(Path::new("a/top.png")));
    }

    #[test]
    fn a_pattern_finds_pictures_in_the_order_of_their_numbers() {
        let folder = tempfile::tempdir().unwrap();
        for file in ["a/t10.png", "a/t9.png", "a/notes.txt", "b/t9.png", "b/.t1.png", "c.png"] {
            let file = folder.path().join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        let found = |pattern: &str| -> Vec<String> {
            let files = fitting(folder.path(), pattern);
            named(&files).into_iter().map(|(name, _)| name).collect()
        };
        assert_eq!(found("a/*.png"), ["t9", "t10"]);
        assert_eq!(found("*/*"), ["a/t9", "t10", "b/t9"]);
        assert_eq!(found("*/t1*.png"), ["t10"]);
        assert_eq!(found("*.png"), ["c"]);
        assert!(found("d/*.png").is_empty());
    }

    #[test]
    fn views_are_no_pictures() {
        let read = |words: &[&str]| are_pictures(&words.iter().map(|word| Word::from(*word)).collect::<Vec<_>>());
        assert!(read(&["a.png", "b.PNG"]) && read(&["shots/*"]) && read(&["--out", "a", "b.jpg"]));
        assert!(!read(&["front,top", "a.png"]) && !read(&["prefab:crate"]) && !read(&[]));
        assert!(!read(&["front,top", "--out", "a.png"]) && !read(&["--out", "a.png", "front,top"]));
    }
}
