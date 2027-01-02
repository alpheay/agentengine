//! `check`: a pull request as it will be on `main`, or with `--full` all of `main`.
//!
//! Both work on a commit in a folder of their own beside the main worktree. So the one who asks can go on editing, a
//! branch need not be rebased, and what was built stays warm for the next check, from whichever worktree it comes.
use crate::plan::{Plan, When, Workspace};
use agentengine_core::{Fault, Result};
use agentengine_turns::{Line, Turn, free, inside};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Instant;

/// The last commit of `main` that has passed everything. All worktrees of this computer see it.
const PASSED: &str = "refs/agentengine/full";
const MAIN: &str = "refs/remotes/origin/main";
/// After so many commits on `main` it is time for a full check.
const BATCH: usize = 8;
/// Gigabytes that have to be free. A full check builds a game from every start.
const SPACE: [f64; 2] = [15.0, 50.0];

struct Step {
    name: &'static str,
    words: Vec<String>,
}

/// The checkout of a check. Only one check at a time uses it.
struct Tree {
    folder: PathBuf,
    full: bool,
    turn: Option<Turn>,
    _lock: File,
}

impl Drop for Tree {
    fn drop(&mut self) {
        let target = self.folder.join("target");
        let _ = fs::remove_dir_all(if self.full { target } else { target.join("tmp") });
    }
}

pub fn run(full: bool) -> Result<i32> {
    let began = Instant::now();
    let here = PathBuf::from(git(Path::new("."), &["rev-parse", "--show-toplevel"])?);
    // Capture the requested commit before the gate lock or a quiet measurement can delay us.
    let head = git(&here, &["rev-parse", "HEAD"])?;
    let _active = agentengine_turns::using(&here)?;
    let common = PathBuf::from(git(&here, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?);
    let tree = Tree::take(&common, full)?;
    git(&here, &["fetch", "--quiet", "origin", "+refs/heads/main:refs/remotes/origin/main"])
        .map_err(|fault| fault.fix("a check needs `main` of `origin`"))?;
    let main = git(&here, &["rev-parse", MAIN])?;
    let passed = git(&here, &["rev-parse", "--verify", "--quiet", PASSED]).ok();
    if full && passed.as_ref() == Some(&main) {
        println!("{} has passed the full check already", short(&main));
        return Ok(0);
    }
    let commit = if full { main.clone() } else { joined(&here, &main, &head)? };
    let changed = git(&here, &["diff", "--name-only", "--no-renames", &main, &commit])?;
    let changed: Vec<String> = changed.lines().map(str::to_owned).collect();
    if !full {
        let left = git(&here, &["status", "--porcelain"])?.lines().count();
        if left > 0 {
            eprintln!("Not in this check: {left} files with changes that are not committed");
        }
        if changed.is_empty() {
            println!("Nothing differs from `main`");
            return Ok(0);
        }
    }
    tree.enough_space(full)?;
    tree.take_commit(&here, &commit)?;
    let logs = here.join("target/check");
    let _ = fs::remove_dir_all(&logs);
    fs::create_dir_all(&logs)?;
    // The one who asks may build this program again while it runs.
    let gate = tree.folder.join("target").join(format!("check-gate{}", std::env::consts::EXE_SUFFIX));
    fs::create_dir_all(tree.folder.join("target"))?;
    let _ = fs::remove_file(&gate);
    fs::copy(std::env::current_exe()?, &gate)?;

    let plan = if full { None } else { Some(tree.plan(&changed)?) };
    let lanes = match &plan {
        None => everything(&gate, &tree.folder),
        Some(plan) => some(plan, &gate, &tree.folder),
    };
    if let Some(plan) = &plan {
        println!("{}", told(plan));
    }
    let failed = steps(&lanes, &tree.folder, &logs, tree.turn.as_ref())?;
    let seconds = began.elapsed().as_secs();
    if !failed.is_empty() {
        println!("Failed after {seconds} s: {}", failed.join(", "));
        if full {
            println!("{}", since(&here, passed.as_deref(), &main));
        }
        return Ok(1);
    }
    if full {
        git(&here, &["update-ref", PASSED, &main])?;
        println!("`main` at {} passed the full check in {seconds} s", short(&main));
    } else {
        println!("{} on `main` at {} passed in {seconds} s", short(&head), short(&main));
        if let Some(passed) = &passed {
            let count = git(&here, &["rev-list", "--count", "--first-parent", &format!("{passed}..{main}")])?;
            if count.parse::<usize>().is_ok_and(|count| count + 1 >= BATCH) {
                println!("{count} commits on `main` wait for a full check: run `check --full` after the merge");
            }
        } else {
            println!("`main` has had no full check here: run `check --full` after the merge");
        }
    }
    Ok(0)
}

impl Tree {
    fn take(common: &Path, full: bool) -> Result<Self> {
        let suffix = if full { "full" } else { "check" };
        let home = if common.ends_with(".git") { common.parent().unwrap_or(common) } else { common };
        let name = home.file_name().unwrap_or_default().to_string_lossy();
        let folder = home.with_file_name(format!("{name}-{suffix}"));
        let path = common.join(format!("agentengine-{suffix}.lock"));
        let lock = File::options().read(true).append(true).create(true).open(&path)?;
        let turn = if let Some(line) = Line::here().filter(|_| !inside()) {
            Some(line.gate(full, &path, &lock).map_err(|e| {
                Fault::new(format!("cannot take a turn for {}: {e}", path.display()))
                    .fix("check the gate lock and the folder of agentengine-turns")
            })?)
        } else {
            lock.lock()?;
            None
        };
        Ok(Self { folder, full, turn, _lock: lock })
    }

    fn enough_space(&self, full: bool) -> Result<()> {
        if full {
            // What a check that was stopped has left.
            let _ = fs::remove_dir_all(self.folder.join("target"));
        }
        let near = self.folder.parent().unwrap_or(&self.folder);
        let needed = SPACE[usize::from(full)];
        match free(near) {
            Some(free) if free < needed => Err(Fault::new(format!("{free:.0} GB are free and this needs {needed:.0}"))
                .fix("delete `target` in worktrees that are finished, see `git worktree list`")),
            _ => Ok(()),
        }
    }

    /// Git writes only the files that differ, so cargo builds only what differs from the check before.
    fn take_commit(&self, here: &Path, commit: &str) -> Result<()> {
        let folder = self.folder.to_string_lossy();
        if !self.folder.join(".git").exists() {
            git(here, &["worktree", "prune"])?;
            git(here, &["worktree", "add", "--quiet", "--detach", &folder, commit])?;
            return Ok(());
        }
        git(&self.folder, &["checkout", "--quiet", "--force", "--detach", commit])
            .and_then(|_| git(&self.folder, &["clean", "-fdq"]))
            .map_err(|fault| {
                fault.fix(format!("remove it with `git worktree remove --force {folder}` and try again"))
            })?;
        Ok(())
    }

    fn plan(&self, changed: &[String]) -> Result<Plan> {
        plan(&self.folder, changed, true)
    }
}

/// Before a push: the mistakes that most often cost a round on GitHub, in the folder as it is and with its warm build.
pub fn quick() -> Result<i32> {
    let began = Instant::now();
    let here = PathBuf::from(git(Path::new("."), &["rev-parse", "--show-toplevel"])?);
    let base = git(&here, &["merge-base", "HEAD", MAIN]).map_err(|fault| fault.fix("`git fetch origin main`"))?;
    let changed = git(&here, &["diff", "--name-only", "--no-renames", &base])?;
    let new = git(&here, &["ls-files", "--others", "--exclude-standard"])?;
    let changed: Vec<String> = changed.lines().chain(new.lines()).map(str::to_owned).collect();
    let words =
        plan(&here, &changed, false)?.quick(&changed, |file| fs::read_to_string(here.join(file)).unwrap_or_default());
    let build = words.into_iter().map(|(name, words)| cargo(name, &words)).collect();
    let _active = agentengine_turns::using(&here)?;
    let turn = Line::here().filter(|_| !inside()).map(|line| line.short("agentengine-gate quick"));
    let turn = turn.transpose().map_err(|e| Fault::new(format!("cannot take a turn: {e}")))?;
    let logs = here.join("target/check");
    fs::create_dir_all(&logs)?;
    let failed = steps(&[format(&here), build], &here, &logs, turn.as_ref())?;
    let seconds = began.elapsed().as_secs();
    if failed.is_empty() {
        println!("Ready to push after {seconds} s. GitHub runs the tests");
    } else {
        println!("Failed after {seconds} s: {}", failed.join(", "));
    }
    Ok(i32::from(!failed.is_empty()))
}

/// What GitHub has to run for the last commit of this folder. `tested` is the commit that has passed as a pull request.
pub fn jobs(before: &str, when: When, tested: Option<&str>) -> Result<i32> {
    let here = PathBuf::from(git(Path::new("."), &["rev-parse", "--show-toplevel"])?);
    let since = |commit: &str| -> Result<Vec<String>> {
        let changed = git(&here, &["diff", "--name-only", "--no-renames", commit, "HEAD"])?;
        Ok(changed.lines().map(str::to_owned).collect())
    };
    let changed = since(before)?;
    let mut all = plan(&here, &changed, false)?;
    // A pull request that changes the checks has checked itself by its own rules.
    let own = |file: &String| [".github/", "crates/gate/", "tools/plan-checks"].iter().any(|at| file.starts_with(at));
    // `main` builds everything for the next runs, whatever it has to test.
    let keep = if when == When::Main && all.builds() {
        plan(&here, &["Cargo.lock".into()], false)?.keep()
    } else {
        "[]".into()
    };
    if when == When::Queue {
        all = all.queue();
    }
    if let Some(tested) = tested.filter(|_| !changed.iter().any(own)) {
        all = all.both(&plan(&here, &since(tested)?, false)?);
    }
    println!("{}keep={keep}", all.jobs(when));
    Ok(0)
}

/// With `fixed` for a folder that keeps what it has built, see [`Workspace::plan`].
fn plan(folder: &Path, changed: &[String], fixed: bool) -> Result<Plan> {
    let listed = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version=1"])
        .current_dir(folder)
        .env_remove("CARGO_TARGET_DIR")
        .stderr(Stdio::inherit())
        .output()?;
    if !listed.status.success() {
        return Err(Fault::new("cargo cannot read the packages of this commit"));
    }
    let read = |file: &str| fs::read_to_string(folder.join(file)).unwrap_or_default();
    Ok(Workspace::read(&folder.canonicalize()?, &listed.stdout)?.plan(changed, fixed, read))
}

/// The branch and `main` in one commit, without touching a file.
fn joined(here: &Path, main: &str, head: &str) -> Result<String> {
    let tree = git(here, &["merge-tree", "--write-tree", "--name-only", "--no-messages", main, head]);
    let tree = tree.map_err(|fault| {
        // The name of the tree, and then the files with a conflict.
        let files = fault.cause.lines().skip(1).collect::<Vec<_>>().join(", ");
        let cause = if files.is_empty() { fault.cause } else { format!("both sides changed {files}") };
        Fault::new(format!("this branch and `main` do not merge: {cause}")).fix("`git rebase origin/main`")
    })?;
    let who = ["-c", "user.name=check", "-c", "user.email=check@localhost"];
    git(here, &[&who[..], &["commit-tree", &tree, "-p", main, "-m", "check"]].concat())
}

fn cargo(name: &'static str, words: &str) -> Step {
    Step { name, words: ["cargo"].into_iter().chain(words.split(' ')).map(str::to_owned).collect() }
}

fn format(tree: &Path) -> Vec<Step> {
    let mut steps = vec![cargo("fmt", "fmt --all --check")];
    // Cargo does not know the files of the pieces.
    let kits = tree.join("kits");
    let mut words: Vec<String> = ["rustfmt", "--edition", "2024", "--check"].map(str::to_owned).into();
    let before = words.len();
    let folders = |at: &Path| {
        let mut all: Vec<_> = fs::read_dir(at).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        all.sort();
        all
    };
    for part in folders(&kits).iter().flat_map(|group| folders(group)).flat_map(|piece| folders(&piece)) {
        let code = folders(&part).into_iter().filter(|file| file.extension().is_some_and(|end| end == "rs"));
        words.extend(code.map(|file| file.to_string_lossy().into_owned()));
    }
    if words.len() > before {
        steps.push(Step { name: "fmt-kits", words });
    }
    steps
}

fn clippy() -> Step {
    cargo("clippy", "clippy --workspace --all-targets -- -D warnings")
}

fn systems() -> [Vec<Step>; 2] {
    ["windows", "linux"].map(|name| vec![Step { name, words: ["sh".into(), format!("tools/check-{name}.sh")].into() }])
}

/// The physics takes several threads unless a build leaves that out. The other tests are with them, so this is without.
fn threads() -> Step {
    cargo("threads", "test -p agentengine-physics --no-default-features --features space,flat")
}

/// The tests of mods, which the others leave out. Some load thousands of pipelines, for which GitHub's computers have too
/// little memory, so nothing else draws them.
fn mods() -> Step {
    cargo("mods", "test -p agentengine-game --lib --features mods,voice,p2p -- mods::")
}

/// Each lane stops at its first failure. They run at the same time, and share the processors.
fn everything(gate: &Path, tree: &Path) -> Vec<Vec<Step>> {
    let tests = Step { name: "tests", words: vec![gate.to_string_lossy().into_owned()] };
    let starts = cargo("starts", "test -p agentengine-cli --test all -- --ignored");
    let mut lanes = vec![format(tree), vec![clippy(), tests, threads(), mods(), starts]];
    lanes.extend(systems());
    lanes
}

fn some(plan: &Plan, gate: &Path, tree: &Path) -> Vec<Vec<Step>> {
    let mut build = Vec::new();
    if plan.code {
        build.push(clippy());
    }
    if !plan.tests.is_empty() {
        let packages = plan.tests.iter().flat_map(|name| ["-p".to_owned(), name.clone()]);
        let words = [gate.to_string_lossy().into_owned()].into_iter().chain(packages).collect();
        build.push(Step { name: "tests", words });
    }
    if !plan.docs.is_empty() {
        let mut docs = cargo("docs", "test --doc");
        docs.words.extend(plan.docs.iter().flat_map(|name| ["-p".to_owned(), name.clone()]));
        build.push(docs);
    }
    if !plan.pieces.is_empty() {
        let mut pieces = cargo("kits", "test -p kits -- tests::");
        pieces.words.extend(plan.pieces.iter().map(|piece| format!("pieces::{piece}")));
        build.push(pieces);
    }
    if plan.threads {
        build.push(threads());
    }
    let mut lanes = vec![format(tree), build];
    if plan.systems {
        lanes.extend(systems());
    }
    lanes
}

fn told(plan: &Plan) -> String {
    let short = |names: &std::collections::BTreeSet<String>| {
        names.iter().map(|name| name.trim_start_matches("agentengine-")).collect::<Vec<_>>().join(", ")
    };
    let mut parts = Vec::new();
    for (what, names) in [("tests of", &plan.tests), ("documentation of", &plan.docs), ("pieces", &plan.pieces)] {
        if !names.is_empty() {
            parts.push(format!("{what} {}", short(names)));
        }
    }
    if parts.is_empty() {
        "Only the format: no test uses these files".into()
    } else {
        format!("Runs the {}", parts.join(", the "))
    }
}

fn steps(lanes: &[Vec<Step>], tree: &Path, logs: &Path, turn: Option<&Turn>) -> Result<Vec<&'static str>> {
    let lane = |steps: &[Step]| -> Result<Option<&'static str>> {
        for step in steps {
            let (began, file) = (Instant::now(), logs.join(format!("{}.log", step.name)));
            let log = File::create(&file)?;
            let mut command = Command::new(&step.words[0]);
            command.args(&step.words[1..]).current_dir(tree).stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
            // `cargo run` and the settings of the one who asks belong to another folder.
            ["CARGO_TARGET_DIR", "CARGO_BUILD_BUILD_DIR", "CARGO_MANIFEST_DIR", "RUSTUP_TOOLCHAIN"]
                .iter()
                .for_each(|name| _ = command.env_remove(name));
            if let Some(turn) = turn {
                turn.equip(&mut command);
            }
            let status = command.status().map_err(|e| {
                Fault::new(format!("could not run {}: {e}", step.words[0])).fix("check that it is on PATH")
            })?;
            let seconds = began.elapsed().as_secs_f64();
            if status.success() {
                println!("ok      {} ({seconds:.0} s)", step.name);
                continue;
            }
            let said = String::from_utf8_lossy(&fs::read(&file)?).into_owned();
            let lines: Vec<&str> = said.lines().collect();
            let end = lines[lines.len().saturating_sub(60)..].join("\n");
            println!("FAILED  {} ({seconds:.0} s)\n{end}\nAll of it is in {}", step.name, file.display());
            return Ok(Some(step.name));
        }
        Ok(None)
    };
    thread::scope(|scope| {
        let lanes: Vec<_> = lanes.iter().map(|steps| scope.spawn(|| lane(steps))).collect();
        let mut failed = Vec::new();
        for lane in lanes {
            failed.extend(lane.join().map_err(|_| Fault::new("a check panicked"))??);
        }
        Ok(failed)
    })
}

/// Who may have broken it.
fn since(here: &Path, passed: Option<&str>, main: &str) -> String {
    let Some(passed) = passed else { return "No commit of `main` has passed here before".into() };
    let list = git(here, &["log", "--first-parent", "--format=%h %s", &format!("{passed}..{main}")]);
    format!("Merged since {} passed:\n{}", short(passed), list.unwrap_or_default())
}

fn short(commit: &str) -> &str {
    commit.get(..8).unwrap_or(commit)
}

fn git(folder: &Path, words: &[&str]) -> Result<String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder).args(words);
    // A hook of git that calls this program names another worktree.
    ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"].iter().for_each(|name| _ = command.env_remove(name));
    let out = command.output().map_err(|e| Fault::new(format!("git does not start: {e}")).fix("install git"))?;
    let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    if !out.status.success() {
        let (error, text) = (said(&out.stderr), said(&out.stdout));
        let cause = if error.is_empty() { text } else { error };
        let cause = cause.trim_start_matches("fatal: ").to_owned();
        return Err(Fault::new(if cause.is_empty() { format!("git {} has failed", words[0]) } else { cause }));
    }
    let mut text = String::from_utf8(out.stdout)
        .map_err(|_| Fault::new("git returned non-UTF-8 text").fix("check the repository and its path names"))?;
    if text.ends_with('\n') {
        text.pop();
    }
    Ok(text)
}
