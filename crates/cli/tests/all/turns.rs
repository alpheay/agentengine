//! `turn`, with a line of its own for each test.
use crate::helper::{Project, finish, says, wait_until};
use std::process::Stdio;

fn project() -> Project {
    let mut project = Project::empty();
    let line = project.root.with_file_name("line").display().to_string();
    // These tests can run in a turn themselves.
    project.more = vec![("AGENTENGINE_TURNS", line)];
    project
}

#[test]
fn a_command_has_its_own_answer() {
    let project = project();
    let mut turn = project.command(&["turn", "--", "sh", "-c", "echo $RUST_TEST_THREADS $CARGO_MAKEFLAGS; exit 7"]);
    let turn =
        turn.env_remove("AGENTENGINE_TURN").env_remove("CARGO_MAKEFLAGS").stdout(Stdio::piped()).spawn().unwrap();
    let out = finish(turn, &["turn"]);
    assert_eq!(out.status.code(), Some(7));
    says(&String::from_utf8(out.stdout).unwrap(), &["--jobserver-auth=fifo:"]);
    // What nobody waits for outlives the turn in which it was started, and has one of its own.
    let mut spare = project.command(&["turn", "--spare", "--", "sh", "-c", "echo $AGENTENGINE_TURN $CARGO_MAKEFLAGS"]);
    let spare = spare.env("AGENTENGINE_TURN", "long").env_remove("CARGO_MAKEFLAGS").stdout(Stdio::piped()).spawn();
    let out = finish(spare.unwrap(), &["turn"]);
    says(&String::from_utf8(out.stdout).unwrap(), &["spare -j --jobserver-fds=fifo:"]);
    // Its words are its own, also those that this program knows.
    for words in [&["turn", "--", "echo"][..], &["turn", "echo"], &["-C", ".", "turn", "--long", "echo"]] {
        let said = project.good(&[words, &["fmt", "--all", "--json", "-C", "there", "--lines", "5"]].concat());
        assert!(said.ends_with("fmt --all --json -C there --lines 5\n"), "{words:?}: {said}");
    }
    says(&project.bad(2, &["turn", "--lng", "ls"]), &["no option `--lng`", "`agentengine turn --long -- cargo test"]);
    says(&project.bad(2, &["turn", "there-is-no-such-program"]), &["there is no `there-is-no-such-program`"]);
    says(&project.good(&["turn"]), &["nobody builds or tests in turns"]);
}

#[test]
fn who_waits_says_for_whom_and_comes_when_that_one_is_killed() {
    let project = project();
    let long = |script: &str| {
        let mut command = project.command(&["turn", "--long", "--", "sh", "-c", script]);
        command.env_remove("AGENTENGINE_TURN").stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
    };
    let jobs = || project.good(&["turn"]);
    let running = |count| jobs().matches(": long, ").count() == count;
    // They end by themselves when this test does not come to its end. The second starts later, or it can come first.
    let first = long("read a; sleep 60");
    wait_until("the first runs", || running(1));
    let mut held = [first, long("sleep 60")];
    wait_until("both run", || running(2));
    // The processors are not free, so nobody else may begin.
    let all = std::thread::available_parallelism().unwrap().get();
    let mut places = agentengine_turns::Line::at(&project.root.with_file_name("line"), all).unwrap().places();
    places.take(usize::MAX, true, 0);
    let next = long("echo it runs");
    wait_until("the third waits", || jobs().contains(": long, waits"));
    held[1].kill().unwrap();
    held[1].wait().unwrap();
    let out = finish(next, &["turn"]);
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "it runs\n");
    says(
        &String::from_utf8(out.stderr).unwrap(),
        &["waits for its turn", "`sh -c read a; sleep 60` in ball", "`sh -c sleep 60`"],
    );
    held[0].kill().unwrap();
    held[0].wait().unwrap();
}
