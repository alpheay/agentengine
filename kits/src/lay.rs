//! Brings the files of all pieces to the places that they would have in a game: `kits/assets` for the game that shows
//! them, and a folder of its own for each starting point. The build does it, and the running game does it again
//! whenever it looks for changes, so a file that was edited in a piece is seen at once.
use crate::reader::kit::{Kit, START, files_in, with_needs};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Error, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

/// This package.
pub const KITS: &str = env!("CARGO_MANIFEST_DIR");
/// Tells Git to leave the folder alone, and this code that everything in it is a copy.
const MARK: &str = ".gitignore";

/// A folder of a piece, and where its files go.
pub struct Source {
    folder: PathBuf,
    /// The name of the piece, if this is its folder `demo`. Its scenes get that name, and what lies in folders there is
    /// laid as it is: `demo/dialogues/inn.txt` is `assets/dialogues/inn.txt`.
    scenes: Option<String>,
}

/// Every folder with a `kit.toml`, as `<group>/<name>`, by name.
pub fn pieces() -> Vec<String> {
    let folders = |folder: &Path| -> Vec<String> {
        let items = fs::read_dir(folder).into_iter().flatten().flatten();
        items.filter(|item| item.path().is_dir()).map(|item| item.file_name().to_string_lossy().into_owned()).collect()
    };
    let kits = Path::new(KITS);
    let mut all: Vec<String> = Vec::new();
    for group in folders(kits).into_iter().filter(|group| !["src", "assets"].contains(&group.as_str())) {
        let names = folders(&kits.join(&group)).into_iter().map(|name| format!("{group}/{name}"));
        all.extend(names.filter(|name| kits.join(name).join("kit.toml").is_file()));
    }
    all.sort();
    all
}

fn is_start(name: &str) -> bool {
    name.split('/').next() == Some(START)
}

fn assets(name: &str) -> Source {
    Source { folder: Path::new(KITS).join(name).join("assets"), scenes: None }
}
fn demo(name: &str) -> Source {
    let folder = Path::new(KITS).join(name).join("demo");
    Source { folder, scenes: Some(name.into()) }
}

/// For the game that shows all pieces. A starting point is a game of its own, whose scenes need its own code.
pub fn of_all() -> Vec<Source> {
    let names = pieces().into_iter().filter(|name| !is_start(name));
    names.flat_map(|name| [assets(&name), demo(&name)]).collect()
}

/// What a new game gets when somebody adds only this piece.
pub fn of_one(kits: &[Kit], name: &str) -> Vec<Source> {
    with_needs(kits, &[name.to_owned()]).iter().map(|kit| assets(&kit.name)).collect()
}

/// For one starting point: what a new game would get.
pub fn of_start(kits: &[Kit], name: &str) -> Vec<Source> {
    let mut all = of_one(kits, name);
    let folder = Path::new(KITS).join(name).join("game").join("assets");
    all.push(Source { folder, scenes: None });
    all
}

/// The scene of a piece that a file of its folder `demo` is, without `.toml`.
pub fn scene_name(piece: &str, file: &str) -> String {
    if file == "demo" { piece.to_owned() } else { format!("{piece}-{file}") }
}

/// The folder with `assets` for a starting point.
pub fn folder_of_start(name: &str) -> PathBuf {
    Path::new(KITS).join(".x").join(name)
}

/// The code of a starting point beside the files of all pieces that it needs, so that `include_str!("../assets/..")` finds
/// there what it finds in a new game. They are links: the compiler names them, and whoever opens one has the real file.
pub fn code_of_start(name: &str) -> Result<PathBuf> {
    let to = folder_of_start(name).join("src");
    let mut known = BTreeSet::new();
    for (path, from) in files_in(&Path::new(KITS).join(name).join("game").join("src")) {
        let link = to.join(path);
        if fs::read_link(&link).ok().as_ref() != Some(&from) {
            fs::create_dir_all(link.parent().unwrap_or(&to))?;
            let _ = fs::remove_file(&link);
            #[cfg(unix)]
            std::os::unix::fs::symlink(&from, &link)?;
            // A link needs special rights there.
            #[cfg(not(unix))]
            copy(&from, &link)?;
        }
        known.insert(link);
    }
    for (_, link) in files_in(&to) {
        if !known.contains(&link) {
            let _ = fs::remove_file(&link);
        }
    }
    Ok(to)
}

/// The demo scenes of a piece by the names that they have here.
pub fn scenes(piece: &str) -> Vec<String> {
    let files = files_in(&demo(piece).folder).into_iter().filter(|(path, _)| !path.contains('/'));
    files.filter_map(|(path, _)| Some(scene_name(piece, path.strip_suffix(".toml")?))).collect()
}

/// Make `folder/assets` exactly what these sources are. Only what differs is written.
pub fn lay(folder: &Path, sources: &[Source]) -> Result<()> {
    let assets = folder.join("assets");
    let mark = assets.join(MARK);
    if !mark.is_file() {
        if fs::read_dir(&assets).is_ok_and(|mut files| files.next().is_some()) {
            let cause =
                format!("{} has files that no piece brings. Move them away: it is made of copies", assets.display());
            return Err(Error::other(cause));
        }
        fs::create_dir_all(&assets)?;
        // Old, because the build runs again when this file is newer than the last one, or gone.
        write(&mark, SystemTime::UNIX_EPOCH + Duration::from_hours(24 * 365 * 40), |file| fs::write(file, "*\n"))?;
    }
    // A start brings some files in place of those of its pieces. Each is written once, for somebody can be reading it.
    let mut wanted = BTreeMap::new();
    for source in sources {
        for (path, from) in files_in(&source.folder) {
            let path = match &source.scenes {
                None => path,
                Some(_) if path.contains('/') => path,
                Some(piece) => match path.strip_suffix(".toml") {
                    Some(scene) => format!("scenes/{}.toml", scene_name(piece, scene)),
                    None => continue,
                },
            };
            wanted.insert(assets.join(path), from);
        }
    }
    for (to, from) in &wanted {
        copy(from, to)?;
    }
    let known: BTreeSet<_> = wanted.into_keys().chain([mark]).collect();
    for (_, file) in files_in(&assets) {
        if !known.contains(&file) && !unfinished(&file) {
            // Another process can have been faster.
            let _ = fs::remove_file(&file);
        }
    }
    Ok(())
}

/// The copy has the time of its source, so that equal times and lengths mean equal files.
fn copy(from: &Path, to: &Path) -> Result<()> {
    let source = fs::metadata(from)?;
    let time = source.modified()?;
    let same = |copy: fs::Metadata| copy.len() == source.len() && copy.modified().is_ok_and(|own| own == time);
    if fs::metadata(to).is_ok_and(same) {
        return Ok(());
    }
    write(to, time, |file| fs::copy(from, file).map(drop))
}

/// Somebody else may read at any time, so a file appears whole or not at all.
fn write(to: &Path, time: SystemTime, make: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let parent = to.parent().unwrap_or(to);
    fs::create_dir_all(parent)?;
    let part = parent.join(format!(".{}-{}~", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    let done = make(&part).and_then(|()| {
        let file = fs::File::options().write(true).open(&part)?;
        file.set_modified(time)?;
        fs::rename(&part, to)
    });
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done
}

fn unfinished(file: &Path) -> bool {
    file.file_name().is_some_and(|name| name.to_string_lossy().ends_with('~'))
}
