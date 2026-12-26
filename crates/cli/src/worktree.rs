//! `worktree`: another git worktree, that begins with all that is built here.
//!
//! Cargo asks only whether a file is younger than what was built from it. So a file of the new worktree that says the
//! same as the one here gets its time too, and cargo answers there as it would answer here. Nobody has to know from
//! which commit something was built: an edit that was built and then taken back is stale in both places. Every other
//! file gets the time of now.
//!
//! Cargo does not see that something was built in another place. What holds the old one is left out and built again,
//! and the lists in which cargo names files by their whole path are written anew.
use crate::kept::{self, names, real};
use crate::out::Context;
use crate::problem::{Kind, Problem, Result, closest};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

/// What cargo reads and git often ignores.
const SETTINGS: [&str; 4] = ["Cargo.lock", ".cargo", "rust-toolchain.toml", "rust-toolchain"];
/// What only a linker or a loader reads. It names the place for debuggers alone.
const OBJECTS: [&str; 9] = ["o", "a", "obj", "lib", "rlib", "dylib", "so", "dll", "pdb"];

/// One way to build a package: the folder `build/NAME/HASH` of a profile.
struct Unit {
    /// From the top of the worktree.
    folder: PathBuf,
    package: String,
    /// The place that cargo had when it wrote it. A copy of a copy has another one than the folder where it lies.
    was: String,
    /// The files that it was compiled from, as cargo writes them. Those of a workspace are named from its folder, the
    /// one with `target`.
    sources: Vec<PathBuf>,
    /// The variables that its code has read, as `NAME=VALUE`.
    read: Vec<String>,
}

/// What was copied, and what is left to build.
#[derive(Default)]
struct Warm {
    bytes: u64,
    /// Such as `debug` or `windows/x86_64-pc-windows-msvc/debug`: the one that was built last.
    profile: String,
    /// The packages, those that take longest first.
    again: Vec<String>,
    seconds: f64,
}

impl Warm {
    fn first(&self) -> String {
        // As long as here: a busy computer needs longer, and the next small change is quicker.
        format!("The first build takes about {:.0} s ({})", self.seconds.ceil(), self.profile)
    }
}

pub fn make(context: &mut Context, name: &str, branch: Option<String>) -> Result<()> {
    let here = top(&context.folder)?;
    let place = if name.contains(['/', '\\']) { context.folder.join(name) } else { here.with_file_name(name) };
    if place.exists() {
        let fix = format!("take another name, or first `agentengine worktree --remove {name}`");
        return Err(Problem::usage(format!("{} is there already", place.display())).fix(fix));
    }
    let last = place.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let branch = branch.unwrap_or(last);
    let is_there = |name: &str| git(&here, &["show-ref", "--verify", "--quiet", &format!("refs/{name}")]).is_ok();
    let (to, remote) = (place.to_string_lossy(), format!("origin/{branch}"));
    let words: &[&str] = if is_there(&format!("heads/{branch}")) {
        &[&to, &branch]
    } else if is_there(&format!("remotes/{remote}")) {
        &["-b", &branch, &to, &remote]
    } else {
        &["-b", &branch, &to]
    };
    git(&here, &[&["worktree", "add", "-q"], words].concat())?;
    let place = real(&place).ok_or_else(|| Problem::no(format!("{} is gone", place.display())))?;
    let mut notes = Vec::new();
    fill(&here, &place, &mut notes)?;
    settings(&here, &place).map_err(|e| Problem::file(&place, &e))?;
    let warm = warm(context, &here, &place, &mut notes)?;
    let mut text = format!("{} is there, on the branch `{branch}`", place.display());
    let mut value = json!({"folder": place, "branch": branch, "notes": notes});
    if let Some(warm) = warm {
        let bytes = warm.bytes as f64;
        let size = if bytes < 1e9 { format!("{:.0} MB", bytes / 1e6) } else { format!("{:.1} GB", bytes / 1e9) };
        text += &format!(", with {size} of builds, which take no space of their own until they change. ");
        let names = warm.again.iter().take(6).map(String::as_str).collect::<Vec<_>>().join(", ");
        text += &match warm.again.len() {
            0 => "Nothing is left to build".to_owned(),
            count if count > 6 => format!("{}, for {names} and {} more", warm.first(), count - 6),
            _ => format!("{}, for {names}", warm.first()),
        };
        value["built"] =
            json!({"bytes": warm.bytes, "profile": warm.profile, "seconds": warm.seconds, "again": warm.again});
    }
    let lines = [text].into_iter().chain(notes).collect();
    context.answer(lines, &value, "");
    Ok(())
}

pub fn remove(context: &mut Context, name: &str) -> Result<()> {
    let here = top(&context.folder)?;
    let list = git(&here, &["worktree", "list", "--porcelain"])?;
    let mut all = list.split("\n\n").filter_map(|part| {
        let of = |key: &str| part.lines().find_map(|line| line.strip_prefix(key)).map(str::to_owned);
        Some((PathBuf::from(of("worktree ")?), of("HEAD ")?, of("branch refs/heads/")))
    });
    // The first one has the repository.
    let (main, ..) = all.next().unwrap_or_default();
    let all: Vec<_> = all.collect();
    let last = |place: &Path| place.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let meant = context.folder.join(name);
    let same =
        |place: &Path| if name.contains(['/', '\\']) { real(place) == real(&meant) } else { last(place) == name };
    let Some((place, commit, branch)) = all.iter().find(|(place, ..)| same(place)) else {
        let known: Vec<String> = all.iter().map(|(place, ..)| last(place)).collect();
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        let fix = if known.is_empty() { "there is none to remove".to_owned() } else { closest(name, &known) };
        return Err(Problem::usage(format!("there is no worktree `{name}` beside {}", main.display())).fix(fix));
    };
    if real(place).is_some_and(|place| here.starts_with(place)) {
        let fix = format!("call it in {}", main.display());
        return Err(Problem::usage(format!("this is {} itself", place.display())).fix(fix));
    }
    // Somebody can have deleted the folder by hand.
    let own = if place.exists() { modules(place) } else { Vec::new() };
    let folders = own.iter().map(|module| place.join(module));
    for folder in [place.clone()].into_iter().chain(folders).filter(|folder| folder.exists()) {
        // Somebody can have told git to keep quiet about new files.
        let ask = ["status", "--porcelain", "--ignore-submodules=none", "--untracked-files=normal"];
        let files = git(&folder, &ask)?;
        let first: Vec<_> = files.lines().take(3).map(|line| line.get(3..).unwrap_or(line)).collect();
        if !first.is_empty() {
            let more = files.lines().count() - first.len();
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            return Err(lost(&folder, &format!("work that is not committed: {}{more}", first.join(", ")), "commit it"));
        }
    }
    let count = git(&main, &["rev-list", "--count", commit, "--not", "--branches", "--tags", "--remotes"])?;
    if count != "0" {
        return Err(lost(place, &format!("{} on no branch", are(&count)), "give them one: git switch -c NAME"));
    }
    // The repository of a submodule goes away too, with its branches.
    for module in own.iter().map(|module| place.join(module)) {
        let count = git(&module, &["rev-list", "--count", "HEAD", "--branches", "--tags", "--not", "--remotes"])?;
        if count != "0" {
            return Err(lost(&module, &format!("{} on no remote", are(&count)), "push them"));
        }
        if !git(&module, &["stash", "list"])?.is_empty() {
            return Err(lost(&module, "changes in its stash", "commit and push them"));
        }
    }
    let to = place.to_string_lossy();
    // Git looks for lost files once more, except where there are submodules: there it wants to be forced.
    let force: &[&str] = if own.is_empty() { &[] } else { &["--force"] };
    git(&main, &[&["worktree", "remove"], force, &[&*to]].concat())?;
    let mut text = format!("{} is gone", place.display());
    if let Some(branch) = branch {
        let count = git(&main, &["rev-list", "--count", branch, "--not", "--remotes"]).unwrap_or_default();
        let only = if count == "0" { String::new() } else { format!(", with {} on no remote", are(&count)) };
        text += &format!(". The branch `{branch}` stays{only}; `git branch -D {branch}` deletes it");
    }
    context.answer(vec![text], &json!({"removed": place, "branch": branch}), "");
    Ok(())
}

fn lost(place: &Path, what: &str, fix: &str) -> Problem {
    let fix = format!("{fix}. Or delete it with all that is in it: git worktree remove --force FOLDER");
    Problem::no(format!("{} has {what}", place.display())).fix(fix)
}
fn are(count: &str) -> String {
    if count == "1" { "1 commit that is".into() } else { format!("{count} commits that are") }
}
/// The output of a command of git.
fn git(folder: &Path, words: &[&str]) -> Result<String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder).args(words);
    // A hook of git that calls this program is in another repository than the one that is meant.
    ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"].iter().for_each(|name| _ = command.env_remove(name));
    let out = command.output().map_err(|e| Problem::no(format!("git does not start: {e}")).fix("install git"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        let said = said.trim().trim_start_matches("fatal: ");
        return Err(Problem::no(if said.is_empty() { format!("git {} has failed", words[0]) } else { said.into() }));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_owned())
}
fn top(folder: &Path) -> Result<PathBuf> {
    let top = git(folder, &["rev-parse", "--show-toplevel"])
        .map_err(|problem| problem.fix("a worktree belongs to a git repository with a commit: git init"))?;
    real(Path::new(&top)).ok_or_else(|| Problem::no(format!("{top} is gone")))
}

/// The submodules of a worktree that are filled, and those in them, from its top.
fn modules(place: &Path) -> Vec<PathBuf> {
    let mut all = Vec::new();
    for (_, path) in listed(place) {
        let module = place.join(&path);
        if module.join(".git").exists() {
            all.extend(modules(&module).into_iter().map(|inner| Path::new(&path).join(inner)));
            all.push(path.into());
        }
    }
    all
}
/// The names of all submodules and their folders.
fn listed(place: &Path) -> Vec<(String, String)> {
    if !place.join(".gitmodules").is_file() {
        return Vec::new();
    }
    let all =
        git(place, &["config", "-f", ".gitmodules", "--get-regexp", r"^submodule\..*\.path$"]).unwrap_or_default();
    let one = |line: &str| {
        let (key, path) = line.split_once(' ')?;
        Some((key.strip_prefix("submodule.")?.strip_suffix(".path")?.to_owned(), path.to_owned()))
    };
    all.lines().filter_map(one).collect()
}
/// Git leaves the submodules of a new worktree empty. What they need is here already, so it comes from here.
fn fill(here: &Path, place: &Path, notes: &mut Vec<String>) -> Result<()> {
    for (name, path) in listed(place) {
        let (from, to) = (here.join(&path), place.join(&path));
        if !from.join(".git").exists() {
            notes.push(format!("the submodule {path} is empty, as it is here"));
            continue;
        }
        let own = git(&from, &["rev-parse", "--absolute-git-dir"])?;
        let update = ["submodule", "update", "-q", "--init", "--", &path];
        let near = [&["-c", "protocol.file.allow=always", "-c", &format!("submodule.{name}.url={own}")], &update[..]];
        // This commit of the branch can be one that nobody has fetched here.
        if git(place, &near.concat()).or_else(|_| git(place, &update)).is_err() {
            notes.push(format!("the submodule {path} is empty, because its commit is not here: git submodule update"));
            continue;
        }
        if let Ok(url) = git(&from, &["remote", "get-url", "origin"]) {
            git(&to, &["remote", "set-url", "origin", &url])?;
            // Until now `origin` meant the copy here, with its branches.
            git(&to, &["fetch", "-q", "--prune", &own, "+refs/remotes/origin/*:refs/remotes/origin/*"])?;
        }
        fill(&from, &to, notes)?;
    }
    Ok(())
}

/// All files and folders of a worktree, from its top, without what belongs to git.
fn tree(place: &Path) -> io::Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    let (mut files, mut folders, mut open) = (Vec::new(), Vec::new(), vec![PathBuf::new()]);
    while let Some(inside) = open.pop() {
        for entry in fs::read_dir(place.join(&inside))? {
            let entry = entry?;
            let (path, kind) = (inside.join(entry.file_name()), entry.file_type()?);
            if entry.file_name() == ".git" {
            } else if kind.is_dir() {
                open.push(path);
            } else if kind.is_file() {
                // A link keeps its time, which is new.
                files.push(path);
            }
        }
        folders.push(inside);
    }
    Ok((files, folders))
}

/// Copy what cargo reads and git ignores. Without it cargo would choose other versions or other options.
fn settings(here: &Path, place: &Path) -> io::Result<()> {
    let (files, folders) = tree(place)?;
    let packages = files.iter().filter(|file| file.ends_with("Cargo.toml")).filter_map(|file| file.parent());
    for folder in packages.chain(folders.first().map(PathBuf::as_path)) {
        for name in SETTINGS {
            let file = folder.join(name);
            let (from, to) = (here.join(&file), place.join(&file));
            // Work that is not committed yet stays here.
            let ignored = || git(from.parent().unwrap_or(here), &["check-ignore", "-q", name]).is_ok();
            if !from.exists() || to.exists() || !ignored() {
            } else if from.is_dir() {
                for inner in kept::files(&from)? {
                    fs::create_dir_all(to.join(&inner).parent().unwrap_or(&to))?;
                    fs::copy(from.join(&inner), to.join(&inner))?;
                }
            } else {
                fs::copy(from, to)?;
            }
        }
    }
    Ok(())
}

/// Take over what is built here. `None` when there is nothing, or when this disk cannot do it.
fn warm(context: &mut Context, here: &Path, place: &Path, notes: &mut Vec<String>) -> Result<Option<Warm>> {
    if !cfg!(any(target_os = "macos", target_os = "linux")) {
        notes.push("on this system files cannot be shared between folders, so nothing was copied".into());
        return Ok(None);
    }
    let failed = |e: io::Error| Problem::file(place, &e);
    let (files, folders) = tree(place).map_err(failed)?;
    let packages = folders.iter().filter(|folder| here.join(folder).join("Cargo.toml").is_file());
    let (away, packages): (Vec<_>, Vec<_>) = packages.partition(|folder| kept::is_elsewhere(&here.join(folder)));
    let targets = packages.into_iter().map(|folder| folder.join("target")).filter(|t| here.join(t).is_dir());
    let targets: Vec<PathBuf> = targets.filter(|target| !profiles(here, target).is_empty()).collect();
    if targets.is_empty() {
        let why = if away.is_empty() { "nothing is built here" } else { "cargo does not build in `target` here" };
        notes.push(format!("{why}, so nothing was copied"));
        return Ok(None);
    }
    let profiles: Vec<PathBuf> = targets.iter().flat_map(|target| profiles(here, target)).collect();
    // From here on no cargo changes what is built.
    let _held = hold(context, here, &profiles)?;
    let now = SystemTime::now();
    mirror(here, place, &files, &folders, now).map_err(failed)?;
    let found: Vec<PathBuf> = profiles.iter().flat_map(|profile| units(here, profile)).collect();
    let all: Vec<Unit> = each(&found, |folder| Unit::read(here, folder)).into_iter().flatten().collect();
    let root = here.to_string_lossy();
    let own: HashSet<&str> = all.iter().filter(|u| u.is_own(here)).map(|u| u.package.as_str()).collect();
    // Of another worktree this is a folder elsewhere, with its commit in it.
    let repository = git(here, &["rev-parse", "--absolute-git-dir"])?;
    let lays = lays(here, place, &files, &all);
    let copied = each(&all, |unit| {
        let package = unit.package.as_str();
        let is_script = here.join(&unit.folder).join("run").is_dir();
        if unit.is_tied(here, &repository, own.contains(package)) || is_script && lays.contains(package) {
            return Ok(None);
        }
        let to = place.join(&unit.folder);
        fs::create_dir_all(to.parent().unwrap_or(&to))?;
        clone(&here.join(&unit.folder), &to)?;
        unit.lists(here).iter().try_for_each(|file| {
            let time = here.join(file).metadata()?.modified()?;
            let list = moved(&fs::read(here.join(file))?, &root, &place.to_string_lossy());
            fs::write(place.join(file), list.ok_or(io::ErrorKind::InvalidData)?)?;
            File::open(place.join(file))?.set_modified(time)
        })?;
        Ok(Some(kept::weight(&to)))
    });
    let copied: io::Result<Vec<Option<u64>>> = copied.into_iter().collect();
    let copied = match copied {
        Ok(copied) => copied,
        Err(e) => {
            // Half of it would be right too, but nobody could say how long the first build takes.
            for target in targets.iter().map(|target| place.join(target)).filter(|target| target.exists()) {
                fs::remove_dir_all(target).map_err(failed)?;
            }
            notes.push(match e.kind() {
                io::ErrorKind::Unsupported | io::ErrorKind::CrossesDevices => {
                    "this disk cannot share files between folders, so nothing was copied and the first build is long"
                        .into()
                }
                _ => format!("nothing was copied, and the first build is long: {e}"),
            });
            return Ok(None);
        }
    };
    for target in targets.iter().map(|target| place.join(target)).filter(|target| target.exists()) {
        // Backups and searches leave out a folder that has it.
        fs::write(target.join("CACHEDIR.TAG"), kept::TAG).map_err(failed)?;
    }
    // A new `target` has changed the folder where it lies.
    times(here, place, &folders, now).map_err(failed)?;
    let mut warm = Warm { bytes: copied.iter().flatten().sum(), ..Warm::default() };
    let steps: Vec<(&Unit, bool)> = all.iter().zip(copied.iter().map(Option::is_some)).collect();
    let steps = each(&steps, |(unit, is_copied)| Step::read(here, place, unit, *is_copied));
    estimate(steps.into_iter().flatten().collect(), &mut warm);
    Ok(Some(warm))
}

/// The packages with files here that git has not put into the new worktree. Their build scripts can have laid them.
fn lays<'a>(here: &Path, place: &Path, files: &[PathBuf], all: &'a [Unit]) -> HashSet<&'a str> {
    let manifests = files.iter().filter(|file| file.ends_with("Cargo.toml"));
    let folders: HashSet<&Path> = manifests.filter_map(|file| file.parent()).collect();
    let owner = |file: &Path| file.ancestors().skip(1).find(|folder| folders.contains(folder)).map(Path::to_owned);
    let mut owners = HashSet::new();
    for module in [PathBuf::new()].into_iter().chain(modules(here)) {
        let ask = ["-c", "core.quotePath=false", "status", "--porcelain", "--ignored"];
        let new = git(&here.join(&module), &ask).unwrap_or_default();
        let new = new.lines().filter_map(|line| line.strip_prefix("!! ").or(line.strip_prefix("?? ")));
        let new = new.map(|file| module.join(file.trim_matches('"').trim_end_matches('/')));
        let tools = [".DS_Store", ".x", "target"];
        let is_left = |file: &PathBuf| !tools.iter().any(|tool| file.ends_with(tool)) && !place.join(file).exists();
        owners.extend(new.filter(is_left).filter_map(|file| owner(&file)));
    }
    let is_one = |unit: &&Unit| unit.files().filter_map(|file| owner(&file)).any(|owner| owners.contains(&owner));
    all.iter().filter(is_one).map(|unit| unit.package.as_str()).collect()
}

/// The folders in which cargo builds, such as `target/debug` and `target/windows/x86_64-pc-windows-msvc/debug`.
fn profiles(here: &Path, target: &Path) -> Vec<PathBuf> {
    let (mut found, mut open) = (Vec::new(), vec![target.to_owned()]);
    while let Some(folder) = open.pop() {
        if here.join(&folder).join(".cargo-build-lock").is_file() {
            found.push(folder);
            continue;
        }
        // Tests build in `tmp` what belongs to nobody else.
        let inner = names(&here.join(&folder)).filter(|name| name != "tmp").map(|name| folder.join(name));
        open.extend(inner.filter(|inner| here.join(inner).is_dir()));
    }
    found
}
fn units(here: &Path, profile: &Path) -> Vec<PathBuf> {
    let build = profile.join("build");
    let all = names(&here.join(&build)).map(|name| build.join(name));
    let of = |package: PathBuf| names(&here.join(&package)).map(|unit| package.join(unit)).collect::<Vec<_>>();
    all.flat_map(of).filter(|unit| here.join(unit).join("fingerprint").is_dir()).collect()
}

/// Wait for a build that runs here, and keep the next one out while these live.
fn hold(context: &mut Context, here: &Path, profiles: &[PathBuf]) -> Result<Vec<File>> {
    context.be_patient();
    let mut held = Vec::new();
    for profile in profiles {
        for name in [".cargo-build-lock", ".cargo-lock"] {
            let path = here.join(profile).join(name);
            let Ok(file) = File::open(&path) else { continue };
            let mut told = false;
            while file.try_lock_shared().is_err() {
                if !std::mem::replace(&mut told, true) {
                    eprintln!("waits for the build that runs in {}", here.display());
                }
                context.go_on()?;
                if Instant::now() > context.until {
                    let fix = "call `worktree --remove` with this name, and `worktree` again after that build";
                    return Err(Problem::new(Kind::Late, "a build runs here, so nothing was copied").fix(fix));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            held.push(file);
        }
    }
    Ok(held)
}

/// Do something with each, on several threads.
fn each<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let turn = || next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        std::iter::repeat_with(turn).map_while(|i| all.get(i).map(|one| (i, work(one)))).collect::<Vec<_>>()
    };
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..8).map(|_| scope.spawn(work)).collect();
        threads.into_iter().flat_map(|thread| thread.join().expect("this work does not panic")).collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, result)| result).collect()
}

/// Give every file that says the same as the one here its time, and every other one the time of now.
fn mirror(here: &Path, place: &Path, files: &[PathBuf], folders: &[PathBuf], now: SystemTime) -> io::Result<()> {
    let time = |file: &Path| fs::symlink_metadata(file).ok().filter(fs::Metadata::is_file)?.modified().ok();
    let one = |file: &PathBuf| {
        let (from, to) = (here.join(file), place.join(file));
        // Somebody can write it while it is read.
        let before = time(&from);
        let same = before.is_some() && is_same(&from, &to).unwrap_or(false) && time(&from) == before;
        File::open(to)?.set_modified(before.filter(|_| same).unwrap_or(now))
    };
    each(files, one).into_iter().collect::<io::Result<()>>()?;
    times(here, place, folders, now)
}
/// The same for folders. Cargo looks at them for build scripts that want to know of every new file.
fn times(here: &Path, place: &Path, folders: &[PathBuf], now: SystemTime) -> io::Result<()> {
    let inside = |folder: &Path| -> BTreeSet<String> {
        names(folder).filter(|name| ![".DS_Store", ".git", "target"].contains(&name.as_str())).collect()
    };
    for folder in folders {
        let (from, to) = (here.join(folder), place.join(folder));
        let old = from.metadata().and_then(|data| data.modified()).ok();
        File::open(&to)?.set_modified(old.filter(|_| inside(&from) == inside(&to)).unwrap_or(now))?;
    }
    Ok(())
}
fn is_same(a: &Path, b: &Path) -> io::Result<bool> {
    Ok(a.metadata()?.len() == b.metadata()?.len() && fs::read(a)? == fs::read(b)?)
}
/// The list of cargo for files of another place. It names a file outside of its package by the whole path: four bytes
/// with the length, and the text. `None` when it does not look like that.
fn moved(list: &[u8], from: &str, to: &str) -> Option<Vec<u8>> {
    let (mut new, mut at) = (Vec::with_capacity(list.len()), 0);
    let find = |at: usize| list[at..].windows(from.len()).position(|part| part == from.as_bytes()).map(|i| at + i);
    while let Some(start) = find(at) {
        let length = list.get(start.checked_sub(4).filter(|start| *start >= at)?..start)?;
        let end = start + u32::from_le_bytes(length.try_into().ok()?) as usize;
        let text = std::str::from_utf8(list.get(start..end)?).ok().filter(|text| !text.contains(char::is_control))?;
        let text = text
            .strip_prefix(from)
            .filter(|rest| rest.starts_with('/'))
            .map_or(text.into(), |rest| format!("{to}{rest}"));
        new.extend(&list[at..start - 4]);
        new.extend(u32::try_from(text.len()).ok()?.to_le_bytes());
        new.extend(text.as_bytes());
        at = end;
    }
    new.extend(&list[at..]);
    Some(new)
}
/// Whether one of these folders is named in it. `/games/ball-2` is not `/games/ball`.
fn holds(bytes: &[u8], places: &[&str]) -> bool {
    let ends = |next: Option<&u8>| next.is_none_or(|next| !next.is_ascii_alphanumeric() && !b"-_".contains(next));
    let is_in = |place: &str| {
        let mut parts = bytes.windows(place.len()).enumerate();
        parts.any(|(at, part)| part == place.as_bytes() && ends(bytes.get(at + place.len())))
    };
    places.iter().any(|place| is_in(place))
}

impl Unit {
    /// What the list of its sources says, the file `out/NAME.d`. The output of a build script has none.
    fn read(here: &Path, folder: &Path) -> Option<Self> {
        let package = folder.parent()?.file_name()?.to_string_lossy().into_owned();
        let root = here.join(folder);
        let mut unit =
            Self { folder: folder.to_owned(), package, was: String::new(), sources: Vec::new(), read: Vec::new() };
        let inside = format!("/{}/", folder.to_str()?);
        for name in names(&root.join("out")).filter(|name| name.ends_with(".d")) {
            let text = fs::read_to_string(root.join("out").join(name)).ok()?.replace("\\ ", " ");
            for line in text.lines() {
                if let Some(read) = line.strip_prefix("# env-dep:") {
                    unit.read.push(read.to_owned());
                } else if let Some((was, _)) = line.split_once(&inside) {
                    unit.was = was.to_owned();
                } else if let Some(source) = line.strip_suffix(':') {
                    unit.sources.push(source.into());
                }
            }
        }
        if let Ok(text) = fs::read_to_string(root.join("run/root-output")) {
            unit.was = text.split_once(&inside).map(|(was, _)| was.to_owned()).unwrap_or_default();
        }
        Some(unit)
    }
    /// Whether its source is in this worktree, and not in the registry or beside it.
    fn is_own(&self, here: &Path) -> bool {
        // What a build script has written is named by its whole path, also that of a crate from the registry.
        let build = self.folder.ancestors().nth(2).unwrap_or(&self.folder);
        let inside = |place: &Path, source: &Path| source.starts_with(place) && !source.starts_with(place.join(build));
        let places = [here, Path::new(&self.was)];
        let places = places.into_iter().filter(|place| place.is_absolute());
        self.sources.iter().any(|source| source.is_relative() || places.clone().any(|place| inside(place, source)))
    }
    /// Its own sources, from the top of the worktree.
    fn files(&self) -> impl Iterator<Item = PathBuf> {
        let root = self.folder.ancestors().skip(3).find(|folder| folder.ends_with("target")).and_then(Path::parent);
        let root = root.unwrap_or(Path::new("")).to_owned();
        self.sources.iter().filter(|source| source.is_relative()).map(move |source| root.join(source))
    }
    /// The files in which cargo has noted what it was compiled from.
    fn lists(&self, here: &Path) -> Vec<PathBuf> {
        let notes = self.folder.join("fingerprint");
        names(&here.join(&notes)).filter(|name| name.starts_with("dep-")).map(|name| notes.join(name)).collect()
    }
    /// Whether it holds the place where it was built, so that it would be wrong in another one.
    fn is_tied(&self, here: &Path, repository: &str, own: bool) -> bool {
        let folder = here.join(&self.folder);
        let place = here.to_string_lossy();
        let places = [&*place, &self.was, repository].into_iter().filter(|place| !place.is_empty());
        let places: Vec<&str> = places.collect();
        // Crates of others take their own output into their code, and do not ask where it was.
        if self.read.iter().any(|read| holds(read.as_bytes(), &places) && (own || !read.starts_with("OUT_DIR="))) {
            return true;
        }
        let reads = |file: &Path, places: &[&str]| fs::read(file).is_ok_and(|bytes| holds(&bytes, places));
        // Cargo would look for changes in the old place, except for what `moved` puts right.
        let notes = names(&folder.join("fingerprint")).filter(|name| !name.starts_with("dep-"));
        if notes.map(|name| folder.join("fingerprint").join(name)).any(|file| reads(&file, &places)) {
            return true;
        }
        let elsewhere: Vec<&str> = places.iter().copied().filter(|other| *other != place).collect();
        let is_known = |file: &PathBuf| fs::read(here.join(file)).is_ok_and(|list| moved(&list, &place, "/").is_some());
        if self.lists(here).iter().any(|file| reads(&here.join(file), &elsewhere) || !is_known(file)) {
            return true;
        }
        if !folder.join("run").is_dir() {
            return false;
        }
        // What a build script has said and written. Cargo itself changes the folder of its output in what it said, and
        // knows from the files above for what it has to run again.
        let said = fs::read_to_string(folder.join("run/stdout")).unwrap_or_default();
        let out = places.iter().map(|place| format!("{place}/{}/out", self.folder.display()));
        let said = out.fold(said, |said, out| said.replace(&out, ""));
        let asks = |line: &&str| !line.starts_with("cargo:rerun-if") && !line.starts_with("cargo::rerun-if");
        if said.lines().filter(asks).any(|line| holds(line.as_bytes(), &places)) {
            return true;
        }
        let written = kept::files(&folder.join("out")).unwrap_or_default();
        written.iter().any(|file| {
            let kind = file.extension().unwrap_or_default().to_string_lossy();
            (if own { !OBJECTS.contains(&&*kind) } else { kind == "rs" })
                && reads(&folder.join("out").join(file), &places)
        })
    }
}

/// One crate that cargo compiles or runs.
struct Step {
    /// The folder of the profile, the package, and what is made of it, such as `lib-ball`.
    what: (PathBuf, String, String),
    /// By which others name it.
    number: u64,
    needs: Vec<u64>,
    began: SystemTime,
    seconds: f64,
    /// Whether the new worktree has it, and none of its sources is younger.
    is_ready: bool,
}

impl Step {
    /// From what cargo has noted beside it.
    fn read(here: &Path, place: &Path, unit: &Unit, is_copied: bool) -> Option<Self> {
        let folder = here.join(&unit.folder);
        let notes = folder.join("fingerprint");
        let name = names(&notes).find_map(|name| Some(name.strip_suffix(".json")?.to_owned()))?;
        let facts: Value = serde_json::from_slice(&fs::read(notes.join(format!("{name}.json"))).ok()?).ok()?;
        // The number is written as bytes, the lowest first.
        let number = u64::from_str_radix(fs::read_to_string(notes.join(&name)).ok()?.trim(), 16).ok()?.swap_bytes();
        let (out, start) = if folder.join("run").is_dir() { ("run", "run") } else { ("out", "fingerprint") };
        // A check leaves no code. The first build is one that does.
        if out == "out" && names(&folder.join(out)).all(|name| name.ends_with(".d") || name.ends_with(".rmeta")) {
            return None;
        }
        let time = |file: PathBuf| file.metadata().and_then(|data| data.modified()).ok();
        let began = time(folder.join(start).join("invoked.timestamp"))?;
        let ended = names(&folder.join(out)).filter_map(|name| time(folder.join(out).join(name))).max()?;
        let is_young = |source: PathBuf| time(place.join(source)).is_none_or(|time| time > began);
        Some(Self {
            what: (unit.folder.ancestors().nth(3)?.to_owned(), unit.package.clone(), name),
            number,
            needs: facts["deps"].as_array()?.iter().filter_map(|need| need[3].as_u64()).collect(),
            began,
            seconds: ended.duration_since(began).unwrap_or_default().as_secs_f64(),
            is_ready: is_copied && !unit.files().any(is_young),
        })
    }
    /// When it is done if only what it needs holds it up, and `None` when that is all ready.
    fn end(&self, all: &HashMap<u64, &Self>, ends: &mut HashMap<u64, Option<f64>>) -> Option<f64> {
        if let Some(end) = ends.get(&self.number) {
            return *end;
        }
        let needs = self.needs.iter().filter_map(|need| all.get(need)?.end(all, ends)).reduce(f64::max);
        let end = (!self.is_ready || needs.is_some()).then(|| needs.unwrap_or(0.) + self.seconds);
        ends.insert(self.number, end);
        end
    }
}

/// What the first build has to do, and for how long, if it is one like the last.
fn estimate(mut steps: Vec<Step>, warm: &mut Warm) {
    // A check for another system builds nothing but the scripts of packages.
    let code = steps.iter().filter(|step| !step.what.2.contains("build-script"));
    let Some(profile) = code.max_by_key(|step| step.began).map(|step| step.what.0.clone()) else { return };
    steps.retain(|step| step.what.0 == profile);
    steps.sort_by_key(|step| step.began);
    // Of several ways to make the same the last one counts, and the longest time: cargo is faster after a small change.
    let (mut last, mut longest) = (HashMap::new(), HashMap::<_, f64>::new());
    for (i, step) in steps.iter().enumerate() {
        last.insert(step.what.clone(), i);
        let seconds = longest.entry(step.what.clone()).or_default();
        *seconds = seconds.max(step.seconds);
    }
    steps.iter_mut().for_each(|step| step.seconds = longest[&step.what]);
    let all: HashMap<u64, &Step> = steps.iter().map(|step| (step.number, step)).collect();
    let (mut ends, mut work) = (HashMap::new(), HashMap::<_, f64>::new());
    for step in last.values().map(|i| &steps[*i]) {
        if let Some(end) = step.end(&all, &mut ends) {
            warm.seconds = warm.seconds.max(end);
            *work.entry(step.what.1.clone()).or_default() += step.seconds;
        }
    }
    let threads = std::thread::available_parallelism().map_or(1., |count| count.get() as f64);
    warm.seconds = warm.seconds.max(work.values().sum::<f64>() / threads);
    let mut again: Vec<_> = work.into_iter().collect();
    again.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    warm.again = again.into_iter().map(|(package, _)| package).collect();
    let inside: PathBuf = profile.iter().skip_while(|name| *name != "target").skip(1).collect();
    warm.profile = inside.to_string_lossy().into_owned();
}

/// A copy of a folder that takes no space until one of both changes, and an error where the disk cannot do that.
#[cfg(target_os = "macos")]
fn clone(from: &Path, to: &Path) -> io::Result<()> {
    use std::ffi::{CString, c_char, c_int};
    use std::os::unix::ffi::OsStrExt;
    #[allow(unsafe_code)]
    unsafe extern "C" {
        fn clonefile(from: *const c_char, to: *const c_char, options: u32) -> c_int;
    }
    let text = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other);
    let (from, to) = (text(from)?, text(to)?);
    // SAFETY: both are strings with a zero at their end, and live until it returns.
    #[allow(unsafe_code)]
    let done = unsafe { clonefile(from.as_ptr(), to.as_ptr(), 0) };
    if done == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}
#[cfg(target_os = "linux")]
fn clone(from: &Path, to: &Path) -> io::Result<()> {
    let out = Command::new("cp").args(["-a", "--reflink=always", "--"]).args([from, to]).output()?;
    if out.status.success() { Ok(()) } else { Err(io::ErrorKind::Unsupported.into()) }
}
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn clone(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_cargo_gets_another_place() {
        let list = |place: &str| {
            let texts = ["src/lib.rs", &format!("{place}/note.txt"), "/a/ball-2/note.txt"];
            let one = |text: &&str| [&[0], &(text.len() as u32).to_le_bytes()[..], text.as_bytes(), &[0]].concat();
            [b"\x01head".to_vec(), texts.iter().flat_map(one).collect(), vec![0; 4]].concat()
        };
        assert_eq!(moved(&list("/a/ball"), "/a/ball", "/a/another"), Some(list("/a/another")));
        // Another version of cargo can write them in another way. Then the crate is built again.
        assert_eq!(moved(b"file:/a/ball/note.txt", "/a/ball", "/a/another"), None);
        assert_eq!(moved(b"/a/ball/note.txt", "/a/ball", "/a/another"), None);
        assert!(holds(b"X=/a/ball", &["/b", "/a/ball"]) && holds(b"/a/ball/x", &["/a/ball"]));
        assert!(!holds(b"X=/a/ball-2/x", &["/a/ball"]));
    }
}
