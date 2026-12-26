//! `worktree`, in small workspaces that need nothing but cargo and git. Every Mac has a disk that shares files between
//! folders, and not every other computer.
use crate::helper::{real, says};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tempfile::TempDir;

struct Repository {
    _folder: TempDir,
    root: PathBuf,
}

/// The exit code and all that it said.
fn call(folder: &Path, program: &str, words: &[&str]) -> (i32, String) {
    let mut command = Command::new(program);
    // The settings of whoever runs this test change nothing, and builds stay in the folder of each worktree.
    for name in ["CARGO_TARGET_DIR", "CARGO_BUILD_BUILD_DIR", "RUSTC_WRAPPER", "RUSTFLAGS", "GIT_DIR"] {
        command.env_remove(name);
    }
    for who in ["AUTHOR", "COMMITTER"] {
        command.env(format!("GIT_{who}_NAME"), "test").env(format!("GIT_{who}_EMAIL"), "test@localhost");
    }
    command.env("GIT_CONFIG_GLOBAL", "/dev/null").env("CARGO_TERM_COLOR", "never").env("CARGO_NET_OFFLINE", "true");
    let out = command.current_dir(folder).args(words).output().unwrap();
    let text = [out.stdout, out.stderr].map(|bytes| String::from_utf8(bytes).unwrap()).concat();
    (out.status.code().unwrap_or(-1), text)
}
#[track_caller]
fn good(folder: &Path, program: &str, words: &[&str]) -> String {
    let (code, text) = call(folder, program, words);
    assert_eq!(code, 0, "{program} {words:?}\n{text}");
    text.trim().to_owned()
}
#[track_caller]
fn tool(folder: &Path, words: &[&str]) -> String {
    good(folder, env!("CARGO_BIN_EXE_agentengine"), words)
}
#[track_caller]
fn refused(folder: &Path, words: &[&str]) -> String {
    let (code, text) = call(folder, env!("CARGO_BIN_EXE_agentengine"), words);
    assert!([1, 2].contains(&code), "{words:?}: {code}\n{text}");
    text
}
/// Build all and tell which packages cargo has compiled.
#[track_caller]
fn built(folder: &Path) -> Vec<String> {
    let text = good(folder, "cargo", &["build"]);
    let mut names: Vec<_> = text.lines().filter_map(|line| line.trim().strip_prefix("Compiling ")).collect();
    names.sort_unstable();
    names.iter().map(|name| name.split(' ').next().unwrap().to_owned()).collect()
}
#[track_caller]
fn says_now(folder: &Path) -> String {
    good(&folder.join("target/debug"), "./top", &[])
}
fn write(folder: &Path, file: &str, text: &str) {
    let file = folder.join(file);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}
fn commit(folder: &Path) {
    good(folder, "git", &["add", "-A"]);
    good(folder, "git", &["commit", "-qm", "more"]);
}

impl Repository {
    /// `top` needs `low`, and `near`, which reads a file outside of its package. All of them can be believed in another
    /// place.
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let root = real(folder.path()).join("one");
        write(&root, "Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"parts/*\"]\n");
        write(&root, ".gitignore", "target\nCargo.lock\n");
        write(&root, "note.txt", "note");
        let repository = Self { _folder: folder, root };
        repository.package("low", "", "pub fn n() -> u32 { 1 }");
        repository.package("near", "", "pub const NOTE: &str = include_str!(\"../../../note.txt\");");
        let needs = "low = { path = \"../low\" }\nnear = { path = \"../near\" }\n";
        repository.package("top", needs, "fn main() { println!(\"{} {}\", low::n(), near::NOTE) }");
        fs::rename(repository.root.join("parts/top/src/lib.rs"), repository.root.join("parts/top/src/main.rs"))
            .unwrap();
        good(&repository.root, "git", &["init", "-q", "-b", "main"]);
        commit(&repository.root);
        repository
    }
    fn package(&self, name: &str, needs: &str, code: &str) {
        let head = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
        write(&self.root, &format!("parts/{name}/Cargo.toml"), &format!("{head}[dependencies]\n{needs}"));
        write(&self.root, &format!("parts/{name}/src/lib.rs"), code);
    }
    #[track_caller]
    fn worktree(&self, name: &str) -> PathBuf {
        says(&tool(&self.root, &["worktree", name]), &[name, "MB of builds"]);
        self.root.with_file_name(name)
    }
}

#[test]
fn a_new_worktree_compiles_only_what_is_different() {
    let one = Repository::new();
    let root = &one.root;
    assert_eq!(built(root), ["low", "near", "top"]);
    let two = one.worktree("two");
    assert_eq!(built(&two), [""; 0]);
    assert_eq!(says_now(&two), "1 note");
    // It is no part of the first one any more, also where a file lies outside of its package.
    write(&two, "note.txt", "other");
    assert_eq!(built(&two), ["near", "top"]);
    assert_eq!((says_now(&two), says_now(root)), ("1 other".into(), "1 note".into()));
    fs::remove_dir_all(root.join("target")).unwrap();
    write(&two, "parts/top/src/main.rs", "fn main() { println!(\"{} new\", low::n()) }");
    assert_eq!(built(&two), ["top"]);
    assert_eq!(says_now(&two), "1 new");

    // The branch has another state than the one that is built here, and this one has work that is not committed.
    write(&two, "note.txt", "note");
    commit(&two);
    assert_eq!(built(root), ["low", "near", "top"]);
    write(root, "parts/low/src/lib.rs", "pub fn n() -> u32 { 2 }");
    assert_eq!(built(root), ["low", "top"]);
    tool(root, &["worktree", "--remove", "two"]);
    says(&tool(root, &["worktree", "two"]), &["The first build takes about ", " s (debug), for", "low"]);
    assert_eq!(built(&two), ["low", "top"]);
    assert_eq!(says_now(&two), "1 new");

    // An edit that was built and then taken back: the file is as in the new worktree, and what is built is not.
    good(root, "git", &["checkout", "-q", "parts/low/src/lib.rs"]);
    let three = one.worktree("three");
    assert_eq!(built(&three), ["low", "top"]);
    assert_eq!(says_now(&three), "1 note");
    // A copy of a copy, while a build runs there: it waits for the end of that.
    let build = fs::File::open(three.join("target/debug/.cargo-build-lock")).unwrap();
    build.lock().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_agentengine"));
    let mut four = command.args(["worktree", "three-b"]).current_dir(&three).stderr(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(four.stderr.take().unwrap()).read_line(&mut line).unwrap();
    says(&line, &["waits for the build that runs in", "three"]);
    let folder = root.with_file_name("three-b");
    assert!(!folder.join("target").exists());
    build.unlock().unwrap();
    assert!(four.wait().unwrap().success());
    assert_eq!(built(&folder), [""; 0]);
}

/// What holds the place where it was built is wrong anywhere else, and cargo does not see it.
#[test]
fn what_holds_the_old_place_is_built_again() {
    let one = Repository::new();
    let root = &one.root;
    one.package("here", "", "pub const HERE: &str = env!(\"CARGO_MANIFEST_DIR\");");
    one.package("made", "", "pub const TEXT: &str = include!(concat!(env!(\"OUT_DIR\"), \"/text.rs\"));");
    write(root, "parts/made/text.txt", "made");
    let script = r#"fn main() {
        let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo::rerun-if-changed=text.txt");
        let to = std::env::var("OUT_DIR").unwrap() + "/text.rs";
        std::fs::write(to, format!("include_str!({:?})", here + "/text.txt")).unwrap();
    }"#;
    write(root, "parts/made/build.rs", script);
    // It lays a file into its package, which git ignores.
    one.package("lays", "", "pub const LAID: &str = include_str!(\"../laid.txt\");");
    let script = "fn main() { println!(\"cargo::rerun-if-changed=build.rs\"); std::fs::write(\"laid.txt\", \"laid\").unwrap(); }";
    write(root, "parts/lays/build.rs", script);
    write(root, "parts/lays/.gitignore", "laid.txt\n");
    one.package(
        "last",
        "here = { path = \"../here\" }\nmade = { path = \"../made\" }\nlays = { path = \"../lays\" }\n",
        "",
    );
    write(root, "parts/last/src/main.rs", "fn main() { println!(\"{} {} {}\", here::HERE, lays::LAID, made::TEXT) }");
    commit(root);
    assert_eq!(built(root), ["here", "last", "lays", "low", "made", "near", "top"]);
    // A check that builds in another folder is no build, though it runs the scripts of packages.
    good(root, "cargo", &["check", "--target-dir", "target/other"]);
    let said = tool(root, &["worktree", "two", "--json"]);
    says(&said, &["\"profile\":\"debug\""]);
    let mut left: Vec<_> = said.split_once("\"again\":[").unwrap().1.split(']').next().unwrap().split(',').collect();
    left.sort_unstable();
    assert_eq!(left, ["\"here\"", "\"last\"", "\"lays\"", "\"made\""], "{said}");
    let two = root.with_file_name("two");
    assert_eq!(built(&two), ["here", "last", "lays", "made"]);
    let last = |folder: &Path| good(&folder.join("target/debug"), "./last", &[]);
    assert_eq!(last(&two), format!("{} laid made", two.join("parts/here").display()));
    write(&two, "parts/made/text.txt", "new");
    built(&two);
    assert_eq!((last(&two).ends_with(" new"), last(root).ends_with(" made")), (true, true));
}

#[test]
fn a_worktree_with_work_that_would_be_lost_is_not_removed() {
    let one = Repository::new();
    let root = &one.root;
    // Without a build it is a worktree as git makes it.
    says(&tool(root, &["worktree", "two", "--branch", "work"]), &["on the branch `work`", "nothing is built here"]);
    let two = root.with_file_name("two");
    says(&refused(root, &["worktree", "two"]), &["is there already"]);
    says(&refused(root, &["worktree", "three", "--branch", "work"]), &["work"]);
    says(&refused(root, &["worktree", "--remove", "tow"]), &["no worktree `tow`", "did you mean `two`?"]);
    says(&refused(&two, &["worktree", "--remove", "two"]), &["itself", "call it in"]);
    says(&refused(root, &["worktree", "--remove", "one"]), &["no worktree `one`"]);

    write(&two, "new.txt", "work");
    good(root, "git", &["config", "status.showUntrackedFiles", "no"]);
    says(&refused(root, &["worktree", "--remove", "two"]), &["not committed: new.txt", "commit it"]);
    // Without a branch nobody would find this commit again.
    good(&two, "git", &["checkout", "-q", "--detach"]);
    commit(&two);
    says(&refused(root, &["worktree", "--remove", "two"]), &["1 commit that is on no branch", "git switch -c NAME"]);
    good(&two, "git", &["checkout", "-q", "-B", "work"]);
    says(&tool(root, &["worktree", "--remove", "two"]), &["is gone", "`work` stays", "git branch -D work"]);
    assert!(!two.exists());
    assert_eq!(good(root, "git", &["show", "work:new.txt"]), "work");
    // A branch that only others have begun goes on where they are.
    good(root, "git", &["update-ref", "refs/remotes/origin/far", "work"]);
    tool(root, &["worktree", "far"]);
    assert!(root.with_file_name("far").join("new.txt").is_file());
    // Git still knows one that somebody has deleted by hand.
    tool(root, &["worktree", "two", "--branch", "work"]);
    fs::remove_dir_all(&two).unwrap();
    says(&tool(root, &["worktree", "--remove", "two"]), &["is gone"]);
    tool(root, &["worktree", "two", "--branch", "work"]);
}

/// A game with the engine in a submodule, and with files that git ignores and cargo reads.
#[test]
fn a_submodule_is_filled_from_here() {
    let one = Repository::new();
    let wheel = Repository::new();
    let (root, url) = (&one.root, wheel.root.to_string_lossy().into_owned());
    let add = ["-c", "protocol.file.allow=always", "submodule", "add", "-q", &url, "wheel"];
    good(root, "git", &add);
    let manifest = "[workspace]\nresolver = \"3\"\nmembers = [\"parts/*\"]\nexclude = [\"wheel\"]\n";
    write(root, "Cargo.toml", manifest);
    one.package("turns", "low = { path = \"../../wheel/parts/low\" }\n", "pub fn n() -> u32 { low::n() }");
    fs::remove_dir_all(root.join("parts/top")).unwrap();
    fs::remove_dir_all(root.join("parts/low")).unwrap();
    commit(root);
    write(root, ".cargo/config.toml", "[env]\nWORD = \"word\"\n");
    write(root, ".git/info/exclude", ".cargo\n");
    assert_eq!(built(root), ["low", "near", "turns"]);

    // Nothing asks the address of the submodule.
    let gone = wheel.root.with_file_name("gone");
    fs::rename(&wheel.root, &gone).unwrap();
    tool(root, &["worktree", "two"]);
    let two = root.with_file_name("two");
    assert!(two.join(".cargo/config.toml").is_file() && two.join("Cargo.lock").is_file());
    assert_eq!(good(&two, "git", &["status", "--porcelain"]), "");
    assert_eq!(good(&two.join("wheel"), "git", &["remote", "get-url", "origin"]), url);
    assert_eq!(built(&two), [""; 0]);

    // A commit in the submodule, on a branch of its own, goes away with it.
    write(&two.join("wheel"), "new.txt", "work");
    says(&refused(root, &["worktree", "--remove", "two"]), &["not committed: wheel"]);
    good(&two.join("wheel"), "git", &["config", "status.showUntrackedFiles", "no"]);
    says(&refused(root, &["worktree", "--remove", "two"]), &["two/wheel has work", "not committed: new.txt"]);
    good(&two.join("wheel"), "git", &["checkout", "-q", "-b", "fix"]);
    commit(&two.join("wheel"));
    commit(&two);
    says(&refused(root, &["worktree", "--remove", "two"]), &["two/wheel has 1 commit that is on no remote", "push"]);
    fs::rename(&gone, &wheel.root).unwrap();
    good(&two.join("wheel"), "git", &["push", "-q", "origin", "fix"]);
    tool(root, &["worktree", "--remove", "two"]);
    assert!(!two.exists());
}
