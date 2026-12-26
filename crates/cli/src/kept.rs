//! What one game has built of the engine is kept, and the next game begins with a copy of it.
//!
//! Each game has a build folder of its own, so none waits for another, and `cargo run` or `cargo test` typed by hand
//! find the same. Cargo could also share one folder between all games. But it tells their programs apart only by the
//! name of the package, and of two games with the same name it would start the wrong one.
use crate::compile::program_of;
use crate::doctor::free;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// So many builds stay, those that were used last, and not longer than this.
const MOST: usize = 4;
const DAYS: u64 = 30;
/// Bytes of one build. A larger one starts again with what is needed now.
const LARGEST: u64 = 4 << 30;
/// For `Kept::free`.
const FREE: f64 = 10.;
/// After so many compiled crates another copy is worth its time.
const MANY: usize = 10;
/// In the folder of a profile: what this program has done there.
const MARK: &str = ".agentengine";
/// The file with which backups and searches know a folder that can be made again.
pub const TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# Made by cargo and agentengine.\n";

/// The builds on this computer.
pub struct Kept {
    pub folder: PathBuf,
    /// Gigabytes that stay free on the disk.
    free: f64,
}

/// What cargo has compiled: the name of a package, and the folder of one way to build it.
type Units = BTreeSet<(String, String)>;

/// Where the engine of a game comes from.
enum Engine {
    /// A folder beside the game. Cargo sees by the times of the files what has changed there.
    Beside(PathBuf),
    /// In the folder of the game, as a submodule, and what its files say. Each game has its own, which is as good as
    /// that of another game if both have the same files.
    Inside(PathBuf, String),
    Git(String),
}

/// What decides which build fits a game.
struct Site {
    root: PathBuf,
    profile: String,
    engine: Engine,
    /// What the `Cargo.toml` of the game says about its profiles. Cargo builds the engine anew for others.
    settings: String,
    /// The features of the engine that the game has chosen. Others need other crates.
    features: String,
}

impl Kept {
    /// `None` when somebody has switched it off, or builds elsewhere.
    pub fn here() -> Option<Self> {
        if is_set() {
            return None;
        }
        Self::place().map(|folder| Self { folder, free: FREE })
    }
    /// Where they are, whoever uses them.
    pub fn place() -> Option<PathBuf> {
        let folder = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
        match folder("AGENTENGINE_CACHE") {
            Some(own) if own == Path::new("off") => return None,
            Some(own) => return Some(own),
            None => {}
        }
        let base = if cfg!(target_os = "macos") {
            std::env::home_dir()?.join("Library/Caches")
        } else if cfg!(windows) {
            folder("LOCALAPPDATA")?
        } else {
            folder("XDG_CACHE_HOME").or_else(|| Some(std::env::home_dir()?.join(".cache")))?
        };
        Some(base.join("agentengine"))
    }

    /// Before a build: give a game that has built nothing yet the best build that there is.
    /// `Some(true)` when nothing but the game is left to compile.
    pub fn plant(&self, folder: &Path, words: &[&str]) -> Option<bool> {
        // Most calls end here.
        let root = root(folder)?;
        let profile = root.join("target").join(profile(words));
        if profile.join("build").exists() || !self.folder.is_dir() {
            return None;
        }
        let site = Site::of(folder, &root, words)?;
        let rust = rust(&root)?;
        let same = |seed: &Value| seed["engine"] == site.engine.name();
        let fits = |seed: &Value| {
            seed["rust"] == *rust && seed["profile"] == *site.profile && seed["settings"] == *site.settings
        };
        let seeds = self.all().into_iter().filter(|(_, _, seed)| fits(seed));
        let (_, from, seed) = seeds.max_by_key(|(used, _, seed)| (same(seed), *used))?;
        // Of another engine only the crates that it did not write are of use.
        let whole = same(&seed);
        let own = texts(&seed["own"]);
        let units = units(&from.join("build")).into_iter().filter(|(name, _)| whole || !own.contains(name)).collect();
        let place = profile.join(format!("{MARK}-{}", std::process::id()));
        // The files of an engine inside came later than the build, and cargo would take them for changed.
        let now = matches!(site.engine, Engine::Inside(..)).then(SystemTime::now);
        let done = copy(&from.join("build"), &place, &units, now).and_then(|_| {
            fs::rename(&place, profile.join("build"))?;
            let tag = root.join("target/CACHEDIR.TAG");
            if !tag.exists() {
                fs::write(tag, TAG)?;
            }
            if !root.join("Cargo.lock").exists() {
                // Newer versions of the same crates would have to be compiled.
                fs::copy(from.join("Cargo.lock"), root.join("Cargo.lock"))?;
            }
            Ok(())
        });
        if done.is_err() {
            let _ = fs::remove_dir_all(&place);
            return None;
        }
        touch(&from.join("seed.json"));
        let ready = texts(&seed["features"]).contains(&site.features);
        Some(whole && ready)
    }

    /// After a build that has worked: keep it if there is none like it.
    pub fn keep(&self, folder: &Path, words: &[&str], messages: &[Value]) {
        let Some(root) = root(folder) else { return };
        let mark = root.join("target").join(profile(words)).join(MARK);
        let built = messages.iter().filter(|m| m["reason"] == "compiler-artifact" && m["fresh"] == false).count();
        // Without the file the first build was long, and perhaps the call before this one did not wait for its end.
        if mark.exists() && built < MANY {
            return;
        }
        if let Some(site) = Site::of(folder, &root, words) {
            // It is only about time, so the build is as good without it. But somebody who has called while the first
            // build went on has his turn right after it, and then the next one keeps it.
            let taken = self.take(&site, messages, built >= MANY);
            if taken.is_err_and(|e| e.kind() == io::ErrorKind::WouldBlock) {
                return;
            }
        }
        let _ = fs::write(mark, "");
    }

    fn take(&self, site: &Site, messages: &[Value], again: bool) -> io::Result<()> {
        let Some(rust) = rust(&site.root) else { return Ok(()) };
        let mut seed =
            json!({"engine": site.engine.name(), "profile": site.profile, "settings": site.settings, "rust": rust});
        let place = self.folder.join(format!("{:016x}", hash(&seed.to_string())));
        if place.join("seed.json").exists() && !again {
            return Ok(());
        }
        let profile = site.root.join("target").join(&site.profile);
        // Another cargo could be in the middle of something here.
        let lock = File::open(profile.join(".cargo-build-lock"))?;
        lock.try_lock_shared()?;
        // Only what cargo has named, and nothing old that lies beside it.
        let (from, mut fresh, mut own) = (profile.join("build"), Units::new(), BTreeSet::new());
        for message in messages {
            let Some(id) = message["package_id"].as_str() else { continue };
            // The output of a build script comes without its manifest.
            let manifest = message["manifest_path"].as_str().map(Path::new);
            let name = package(id);
            if site.is_engine(id, manifest) {
                own.insert(name);
            }
            if id.starts_with("path+") && !own.contains(name) {
                continue;
            }
            let files = message["filenames"].as_array().into_iter().flatten().chain(message.get("out_dir"));
            for file in files.filter_map(|file| Path::new(file.as_str()?).strip_prefix(&from).ok()) {
                let mut parts = file.iter().map(|part| part.to_string_lossy().into_owned());
                fresh.extend(parts.next().zip(parts.next()));
            }
        }
        let old: Units = units(&place.join("build")).difference(&fresh).cloned().collect();
        let sizes = [size(&from, &fresh), size(&place.join("build"), &old)];
        fs::create_dir_all(&self.folder)?;
        if fresh.is_empty() || free(&self.folder).is_some_and(|free| free < self.free + sizes[0] as f64 / 1e9) {
            return Ok(());
        }
        let rest = |what: &str| self.folder.join(format!(".{what}-{}", std::process::id()));
        let new = rest("new");
        let _ = fs::remove_dir_all(&new);
        let mut features = BTreeSet::from([site.features.clone()]);
        let done = (|| {
            copy(&from, &new.join("build"), &fresh, None)?;
            // Two games that need different parts of the engine both find theirs.
            if sizes[0] + sizes[1] < LARGEST {
                copy(&place.join("build"), &new.join("build"), &old, None)?;
                features.extend(read(&place).into_iter().flat_map(|seed| texts(&seed["features"])));
            }
            (seed["own"], seed["features"]) = (json!(own), json!(features));
            fs::write(new.join("Cargo.lock"), public(&fs::read_to_string(site.root.join("Cargo.lock"))?))?;
            fs::write(new.join("seed.json"), seed.to_string())?;
            if place.exists() {
                fs::rename(&place, rest("old"))?;
            }
            fs::rename(&new, &place)
        })();
        let _ = fs::remove_dir_all(new);
        let _ = fs::remove_dir_all(rest("old"));
        self.prune();
        done
    }

    /// All builds with the time of their last use.
    fn all(&self) -> Vec<(SystemTime, PathBuf, Value)> {
        let folders = fs::read_dir(&self.folder).into_iter().flatten().flatten().map(|entry| entry.path());
        let build = |folder: PathBuf| {
            let used = folder.join("seed.json").metadata().ok()?.modified().ok()?;
            let seed = read(&folder)?;
            Some((used, folder, seed))
        };
        let hidden = |path: &PathBuf| path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.'));
        folders.filter(|path| !hidden(path)).filter_map(build).collect()
    }
    fn prune(&self) {
        let old = |time: SystemTime, limit: Duration| time.elapsed().is_ok_and(|age| age > limit);
        let mut all = self.all();
        all.sort_by_key(|(used, ..)| std::cmp::Reverse(*used));
        for (i, (used, folder, _)) in all.iter().enumerate() {
            if i >= MOST || old(*used, Duration::from_hours(24 * DAYS)) {
                let _ = fs::remove_dir_all(folder);
            }
        }
        // What an interrupted call has left.
        for entry in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let rest = entry.file_name().to_string_lossy().starts_with('.');
            let time = entry.metadata().and_then(|data| data.modified());
            if rest && time.is_ok_and(|time| old(time, Duration::from_hours(1))) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
    /// How many there are, and how to be rid of them.
    pub fn told(place: &Path) -> String {
        let all = Self { folder: place.to_owned(), free: FREE }.all();
        if all.is_empty() {
            return format!("none yet; the first game leaves one in {} for the next", place.display());
        }
        let bytes: u64 = all.iter().map(|(_, folder, _)| weight(folder)).sum();
        let count = crate::compile::many(all.len(), "build");
        let place = place.display();
        format!("{count} of the engine for new games, {:.1} GB in {place}, which can be deleted", bytes as f64 / 1e9)
    }
}

impl Engine {
    fn name(&self) -> String {
        match self {
            Self::Beside(folder) => format!("folder {}", folder.display()),
            Self::Inside(_, files) => format!("inside {files}"),
            Self::Git(address) => format!("git {address}"),
        }
    }
}

impl Site {
    fn of(folder: &Path, root: &Path, words: &[&str]) -> Option<Self> {
        // The game itself or its workspace names the engine.
        let game = folder.ancestors().find(|folder| folder.join("Cargo.toml").is_file())?;
        let (place, from) = [game, root].into_iter().find_map(|place| Some((place, engine(&manifest(place)?)?)))?;
        let text = |key: &str| from.get(key).and_then(toml::Value::as_str);
        let engine = match (text("path"), text("git")) {
            (Some(path), _) => {
                // `crates/game` below the engine.
                let folder = real(&place.join(path))?.ancestors().nth(2)?.to_owned();
                if folder == root {
                    // The games in the repository of the engine share a folder already.
                    return None;
                }
                match folder.strip_prefix(root) {
                    // Cargo also counts where in the game it lies.
                    Ok(place) => {
                        Engine::Inside(folder.clone(), format!("{} {:016x}", place.display(), content(&folder)))
                    }
                    Err(_) => Engine::Beside(folder),
                }
            }
            (_, Some(url)) => Engine::Git(format!(
                "{url}#{}",
                ["rev", "tag", "branch"].iter().find_map(|key| text(key)).unwrap_or("")
            )),
            _ => return None,
        };
        let features = format!("{:?} {:?}", from.get("default-features"), from.get("features"));
        let settings = manifest(root)?.get("profile").map(toml::Value::to_string).unwrap_or_default();
        (!elsewhere(root)).then(|| Self { root: root.to_owned(), profile: profile(words), engine, settings, features })
    }
    /// Whether a package is a part of the engine, and not of the game or from the registry.
    fn is_engine(&self, id: &str, manifest: Option<&Path>) -> bool {
        match &self.engine {
            Engine::Beside(folder) | Engine::Inside(folder, _) => manifest.is_some_and(|file| file.starts_with(folder)),
            Engine::Git(address) => {
                id.strip_prefix("git+").is_some_and(|id| id.starts_with(address.split('#').next().unwrap_or_default()))
            }
        }
    }
}

fn manifest(folder: &Path) -> Option<toml::Table> {
    fs::read_to_string(folder.join("Cargo.toml")).ok()?.parse().ok()
}
/// The dependency on the engine that says where it is.
fn engine(manifest: &toml::Table) -> Option<toml::Value> {
    let lists = [manifest.get("dependencies"), manifest.get("workspace").and_then(|all| all.get("dependencies"))];
    let mut all = lists.into_iter().flatten().filter_map(toml::Value::as_table).flatten();
    let placed = |from: &toml::Value| from.get("path").or(from.get("git")).is_some();
    all.find(|(name, from)| name.starts_with("agentengine") && placed(from)).map(|(_, from)| from.clone())
}
/// The folder of the workspace, where cargo builds.
pub fn root(folder: &Path) -> Option<PathBuf> {
    let game = folder.ancestors().find(|folder| folder.join("Cargo.toml").is_file())?;
    let top = |above: &&Path| {
        let Some(table) = manifest(above) else { return false };
        let Some(workspace) = table.get("workspace") else { return false };
        let out = workspace.get("exclude").and_then(toml::Value::as_array).into_iter().flatten();
        !out.filter_map(toml::Value::as_str).any(|path| game.starts_with(above.join(path)))
    };
    real(game.ancestors().find(top).unwrap_or(game))
}
/// Whether a variable names another folder or another computer to build for.
fn is_set() -> bool {
    let all = ["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR", "CARGO_BUILD_TARGET"];
    all.iter().any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}
/// Whether cargo builds a workspace in another folder than its `target`.
pub fn is_elsewhere(root: &Path) -> bool {
    is_set() || elsewhere(root)
}
/// Whether a file of cargo names one.
fn elsewhere(root: &Path) -> bool {
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| Some(std::env::home_dir()?.join(".cargo")));
    let folders = root.ancestors().map(|folder| folder.join(".cargo")).chain(home);
    folders.flat_map(|folder| [folder.join("config.toml"), folder.join("config")]).any(|file| {
        let table = fs::read_to_string(file).ok().and_then(|text| text.parse::<toml::Table>().ok());
        let build = table.as_ref().and_then(|table| table.get("build"));
        build.is_some_and(|build| ["target-dir", "build-dir", "target"].iter().any(|key| build.get(key).is_some()))
    })
}
/// Whether cargo has never finished a program here. It writes a file with this ending beside each one.
pub fn is_first(folder: &Path, words: &[&str]) -> bool {
    let set = std::env::var_os("CARGO_TARGET_DIR").filter(|value| !value.is_empty());
    let Some(target) = set.map(|own| folder.join(own)).or_else(|| Some(root(folder)?.join("target"))) else {
        return false;
    };
    let files = fs::read_dir(target.join(profile(words))).into_iter().flatten().flatten();
    !files.map(|file| file.path()).any(|file| file.extension().is_some_and(|ending| ending == "d"))
}
/// The name that cargo gives the folder of a profile.
fn profile(words: &[&str]) -> String {
    let named = words.iter().position(|word| *word == "--profile").and_then(|i| words.get(i + 1));
    match named {
        Some(&"dev" | &"test") => "debug".into(),
        Some(&"bench") => "release".into(),
        Some(name) => (*name).into(),
        None if words.contains(&"--release") => "release".into(),
        None => "debug".into(),
    }
}
fn rust(root: &Path) -> Option<String> {
    let out = std::process::Command::new(program_of("rustc")).arg("-vV").current_dir(root).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}
/// The name in `registry+https://..#name@1.0.0` or `path+file:///..name#1.0.0`.
fn package(id: &str) -> &str {
    let (place, end) = id.rsplit_once('#').unwrap_or((id, ""));
    match end.split_once('@') {
        Some((name, _)) => name,
        None => place.split('?').next().unwrap_or(place).rsplit('/').next().unwrap_or(place),
    }
}
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}
fn touch(file: &Path) {
    let _ = File::options().append(true).open(file).and_then(|file| file.set_modified(SystemTime::now()));
}

/// A `Cargo.lock` without the packages of the game, which cargo adds by itself.
fn public(lock: &str) -> String {
    let parts = lock.replace("\r\n", "\n");
    let mut parts = parts.split("\n[[package]]\n");
    let head = parts.next().unwrap_or_default().to_owned();
    parts.filter(|part| part.contains("\nsource = ")).fold(head, |all, part| all + "\n[[package]]\n" + part)
}

fn read(kept: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(kept.join("seed.json")).ok()?).ok()
}
fn texts(list: &Value) -> Vec<String> {
    list.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}
/// The real path, as cargo writes it.
pub fn real(path: &Path) -> Option<PathBuf> {
    Some(plain(path.canonicalize().ok()?))
}
/// Windows puts `\\?\` before a real path. No manifest can say that, and it is never equal to a path of cargo.
fn plain(path: PathBuf) -> PathBuf {
    let short = path.to_str().and_then(|text| text.strip_prefix(r"\\?\"));
    // A place in the network, `\\?\UNC\server`, has no shorter name that is as good.
    short.filter(|short| short.as_bytes().get(1) == Some(&b':')).map(PathBuf::from).unwrap_or(path)
}
pub fn names(folder: &Path) -> impl Iterator<Item = String> + use<> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.file_name().to_string_lossy().into_owned())
}
fn units(build: &Path) -> Units {
    let of = |name: String| names(&build.join(&name)).map(move |unit| (name.clone(), unit)).collect::<Vec<_>>();
    names(build).flat_map(of).collect()
}
/// All files below a folder, by their way from there.
pub fn files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let (mut found, mut open) = (Vec::new(), vec![PathBuf::new()]);
    while let Some(inside) = open.pop() {
        for entry in fs::read_dir(folder.join(&inside))? {
            let entry = entry?;
            let path = inside.join(entry.file_name());
            if entry.file_type()?.is_dir() { open.push(path) } else { found.push(path) }
        }
    }
    Ok(found)
}
/// A number for all that is compiled of an engine.
fn content(engine: &Path) -> u64 {
    let mut all = vec![PathBuf::from("Cargo.toml")];
    for part in ["crates", "vendor"] {
        all.extend(files(&engine.join(part)).unwrap_or_default().into_iter().map(|file| Path::new(part).join(file)));
    }
    all.sort();
    all.iter().fold(0, |sum, file| {
        let bytes = fs::read(engine.join(file)).unwrap_or_default();
        let words = bytes.chunks(8).map(|part| part.iter().fold(0, |word, byte| word << 8 | u64::from(*byte)));
        words.fold(sum ^ hash(&file.to_string_lossy()), |sum, word| {
            (sum ^ word).wrapping_mul(0x0100_0000_01b3).rotate_left(23)
        })
    })
}
/// The bytes of all files in a folder.
pub fn weight(folder: &Path) -> u64 {
    let files = files(folder).unwrap_or_default();
    files.iter().filter_map(|file| folder.join(file).metadata().ok()).map(|data| data.len()).sum()
}
fn size(build: &Path, units: &Units) -> u64 {
    units.iter().map(|(name, unit)| weight(&build.join(name).join(unit))).sum()
}
/// On a Mac, and on Linux with some file systems, a copy takes no space until one of both changes. Cargo compares the
/// times of files, so they stay as they are, or all are `now`: what is built needs to be younger than its parts.
fn copy(from: &Path, to: &Path, units: &Units, now: Option<SystemTime>) -> io::Result<()> {
    let one = |(name, unit): &(String, String)| -> io::Result<()> {
        let unit = Path::new(name).join(unit);
        for file in files(&from.join(&unit))? {
            let (from, to) = (from.join(&unit).join(&file), to.join(&unit).join(&file));
            fs::create_dir_all(to.parent().unwrap_or(&to))?;
            fs::copy(&from, &to)?;
            let time = now.map_or_else(|| from.metadata()?.modified(), Ok)?;
            // A file that can only be read cannot be opened for more, and nobody asks for its time.
            match File::options().append(true).open(&to) {
                Ok(file) => file.set_modified(time)?,
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    };
    let units: Vec<_> = units.iter().collect();
    std::thread::scope(|scope| {
        let part = |part| scope.spawn(move || <[&(String, String)]>::iter(part).try_for_each(|unit| one(unit)));
        let parts: Vec<_> = units.chunks(units.len().div_ceil(8).max(1)).map(part).collect();
        parts.into_iter().try_for_each(|part| part.join().unwrap_or_else(|_| Err(io::ErrorKind::Other.into())))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game and the folder that cargo would have left there: two crates of its own, `serde` and the engine.
    fn game(folder: &Path, name: &str, engine: &str) -> (PathBuf, Vec<Value>) {
        let root = folder.join(name);
        let write = |file: PathBuf, text: &str| {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        };
        write(root.join("Cargo.toml"), &format!("[workspace]\n[dependencies]\nagentengine-game = {{ {engine} }}\n"));
        let root = real(&root).unwrap();
        (root.clone(), messages(&root, engine))
    }
    fn messages(root: &Path, engine: &str) -> Vec<Value> {
        let place = engine.split('"').nth(1).unwrap();
        let place = real(&root.join(place)).unwrap().display().to_string();
        let own = root.display();
        let all = [
            ("serde", "registry+https://index#serde@1.0.0".to_owned(), "/registry/serde".to_owned()),
            ("agentengine-game", format!("path+file://{place}#agentengine-game@0.1.0"), place),
            ("ball", format!("path+file://{own}#ball@0.1.0"), own.to_string()),
        ];
        let message = |(name, id, place): &(&str, String, String)| {
            let file = root.join("target/debug/build").join(name).join("0a1b/out/lib.rlib");
            json!({"reason": "compiler-artifact", "fresh": false, "package_id": id, "filenames": [file],
                "manifest_path": format!("{place}/Cargo.toml")})
        };
        all.iter().map(message).collect()
    }
    fn build(root: &Path, messages: &[Value]) {
        for file in messages.iter().map(|message| Path::new(message["filenames"][0].as_str().unwrap())) {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, root.display().to_string()).unwrap();
            File::options().append(true).open(file).unwrap().set_modified(old()).unwrap();
        }
        fs::create_dir_all(root.join("target/debug/build/serde/rest/out")).unwrap();
        fs::write(root.join("target/debug/.cargo-build-lock"), "").unwrap();
        let own = "[[package]]\nname = \"ball\"\n";
        let lock = format!("version = 4\n\n{own}\n[[package]]\nname = \"serde\"\nsource = \"registry\"\n");
        fs::write(root.join("Cargo.lock"), lock).unwrap();
    }
    fn old() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)
    }
    fn built(root: &Path) -> Vec<String> {
        units(&root.join("target/debug/build")).into_iter().map(|(name, unit)| format!("{name}/{unit}")).collect()
    }

    #[test]
    fn a_game_begins_with_what_another_has_built() {
        let folder = tempfile::tempdir().unwrap();
        for place in ["engine", "other", "third/engine", "fourth/engine", "fifth/engine"] {
            fs::create_dir_all(folder.path().join(place).join("crates/game")).unwrap();
        }
        fs::write(folder.path().join("fifth/engine/crates/game/lib.rs"), "newer").unwrap();
        let kept = Kept { folder: folder.path().join("kept"), free: 0. };
        let beside = "path = \"../engine/crates/game\"";
        let (first, messages) = game(folder.path(), "first", beside);
        assert_eq!(kept.plant(&first, &["build"]), None);
        build(&first, &messages);
        // While another cargo is at work here, nothing is kept, and the next build does it.
        let other = File::open(first.join("target/debug/.cargo-build-lock")).unwrap();
        other.lock().unwrap();
        kept.keep(&first, &["build"], &messages);
        assert!(!kept.folder.exists());
        drop(other);
        kept.keep(&first, &["build"], &messages);
        assert!(Kept::told(&kept.folder).starts_with("1 build of the engine"));

        // The rest of an older build and the game itself stay where they are.
        let (second, _) = game(folder.path(), "second", beside);
        assert_eq!(kept.plant(&second, &["build", "--release"]), None);
        assert_eq!(kept.plant(&second, &["build"]), Some(true));
        assert_eq!(built(&second), ["agentengine-game/0a1b", "serde/0a1b"]);
        let file = second.join("target/debug/build/serde/0a1b/out/lib.rlib");
        assert_eq!(file.metadata().unwrap().modified().unwrap(), old());
        let lock = fs::read_to_string(second.join("Cargo.lock")).unwrap();
        assert_eq!(lock, "version = 4\n\n[[package]]\nname = \"serde\"\nsource = \"registry\"\n");
        // For cargo the engine is another one with other settings.
        let (fast, _) = game(folder.path(), "fast", beside);
        let own = fs::read_to_string(fast.join("Cargo.toml")).unwrap() + "[profile.dev]\nopt-level = 3\n";
        fs::write(fast.join("Cargo.toml"), own).unwrap();
        assert_eq!(kept.plant(&fast, &["build"]), None);
        // The other parts of the engine still have to be compiled.
        let (flat, _) = game(folder.path(), "flat", &format!("{beside}, features = [\"physics-flat\"]"));
        assert_eq!(kept.plant(&flat, &["build"]), Some(false));
        // What is there already stays.
        assert_eq!(kept.plant(&second, &["build"]), None);

        // Another engine, and one of which each game has its own files.
        let inside = "path = \"engine/crates/game\"";
        let (third, messages) = game(folder.path(), "third", inside);
        assert_eq!(kept.plant(&third, &["build"]), Some(false));
        assert_eq!(built(&third), ["serde/0a1b"]);
        build(&third, &messages);
        kept.keep(&third, &["build"], &messages);
        let (fourth, _) = game(folder.path(), "fourth", inside);
        assert_eq!(kept.plant(&fourth, &["build"]), Some(true));
        assert_eq!(built(&fourth), ["agentengine-game/0a1b", "serde/0a1b"]);
        // For cargo it was built after the files of this engine came.
        let time = |name: &str| {
            let file = fourth.join("target/debug/build").join(name).join("0a1b/out/lib.rlib");
            file.metadata().unwrap().modified().unwrap()
        };
        assert!(time("agentengine-game") > old() && time("serde") == time("agentengine-game"));
        let (fifth, _) = game(folder.path(), "fifth", inside);
        assert_eq!(kept.plant(&fifth, &["build"]), Some(false));
        assert_eq!(built(&fifth), ["serde/0a1b"]);
    }

    #[test]
    fn somebody_who_builds_elsewhere_is_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir_all(folder.path().join("engine/crates/game")).unwrap();
        let kept = Kept { folder: folder.path().join("kept"), free: 0. };
        let (root, messages) = game(folder.path(), "ball", "path = \"../engine/crates/game\"");
        build(&root, &messages);
        fs::create_dir(root.join(".cargo")).unwrap();
        fs::write(root.join(".cargo/config.toml"), "[build]\ntarget-dir = \"/builds\"\n").unwrap();
        kept.keep(&root, &["build"], &messages);
        assert!(!kept.folder.exists());
    }

    #[test]
    fn only_the_builds_that_are_used_stay() {
        let folder = tempfile::tempdir().unwrap();
        let kept = Kept { folder: folder.path().to_owned(), free: 0. };
        let day = Duration::from_hours(24);
        for age in [0, 1, 2, 3, 4, 40] {
            let place = folder.path().join(age.to_string());
            fs::create_dir(&place).unwrap();
            fs::write(place.join("seed.json"), "{}").unwrap();
            let file = File::options().append(true).open(place.join("seed.json")).unwrap();
            file.set_modified(SystemTime::now() - day * age).unwrap();
        }
        kept.prune();
        let mut left: Vec<_> = names(folder.path()).collect();
        left.sort();
        assert_eq!(left, ["0", "1", "2", "3"]);
    }

    #[test]
    fn names_of_packages_and_profiles() {
        assert_eq!(package("registry+https://github.com/rust-lang/crates.io-index#serde@1.0.0"), "serde");
        assert_eq!(package("path+file:///games/ball#0.1.0"), "ball");
        assert_eq!(package("git+https://a/b?rev=12#agentengine-game@0.1.0"), "agentengine-game");
        assert_eq!(profile(&["build", "--profile", "dev"]), "debug");
        assert_eq!(profile(&["build", "--bin", "a", "--release"]), "release");
    }

    #[test]
    fn paths_are_those_of_cargo() {
        let same = |path: &str, now: &str| assert_eq!(plain(path.into()), Path::new(now));
        same(r"\\?\C:\games\ball", r"C:\games\ball");
        same(r"\\?\UNC\server\games", r"\\?\UNC\server\games");
        same("/games/ball", "/games/ball");
    }

    #[test]
    fn the_workspace_is_where_cargo_builds() {
        let folder = tempfile::tempdir().unwrap();
        let top = real(folder.path()).unwrap();
        for (file, text) in [
            ("Cargo.toml", "[workspace]\nmembers = [\"a\"]\nexclude = [\"b\"]\n"),
            ("a/Cargo.toml", "[package]\nname = \"a\"\n"),
            ("b/Cargo.toml", "[package]\nname = \"b\"\n"),
        ] {
            fs::create_dir_all(top.join(file).parent().unwrap()).unwrap();
            fs::write(top.join(file), text).unwrap();
        }
        assert_eq!([root(&top.join("a")), root(&top.join("b"))], [Some(top.clone()), Some(top.join("b"))]);
    }
}
