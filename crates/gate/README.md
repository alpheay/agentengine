# agentengine-gate

Check a pull request before the merge, and all of `main` after several of them.
GitHub does this for each pull request, see [AGENTS.md](../../AGENTS.md). This is for when it cannot.

```sh
target/debug/agentengine-gate check          # the last commit of this branch, joined with `main`
target/debug/agentengine-gate check --full   # all of `main`
target/debug/agentengine-gate quick          # before a push: format, clippy and the tests that most often fail
target/debug/agentengine-gate jobs HEAD^1    # what GitHub has to run for the last commit
```

- **What a file reaches** is in [plan.rs](src/plan.rs). A changed crate brings the tests of all that use it. What
  reaches `game` runs one fixed set, so cargo does not build the libraries again for each other set of features.
  `cli`, `kits` and the recipes only run when they are changed. A document runs the examples of the crates that include
  it. Clippy compiles the whole workspace whenever code changes. For GitHub, `jobs` names only the crates that a file
  really reaches, because nothing there stays built, and `cli` for any code, because its tests read the sources.
  Those that use `game` are five jobs, four for its own large program and the rest, and those that draw are
  another. In the merge queue `--queue` keeps the tests of what was changed itself, and `--main` runs the others after
  the merge, for all files since the last commit of `main` that has passed. `--tested COMMIT` names what has passed as a
  pull request. A test runs again only if files changed since `main` and files changed since that commit both reach it.
  [plan-checks.sh](../../tools/plan-checks.sh) finds these commits.
- **`main` keeps its builds for all.** The jobs `keep` save them, and the others go on from there, so a pull request
  builds only what it changes and what uses that. [kept-crates.sh](../../tools/kept-crates.sh) tells cargo which files
  differ.
- **The commit, not the folder, is checked.** It lies in a worktree beside the main one, `NAME-check` or `NAME-full`, which
  the program makes and keeps. One check at a time uses it. What it has built stays warm for the next one.
- **Run a check directly.** It remembers the requested commit and registers a [turn](../turns)
  before waiting for its worktree lock. A waiter uses no processors. A small check needs 15 GB free
  and takes a short turn, which can wait for quiet.
  A full check takes a long turn. `agentengine turn --json` lists gate locks, holders and waiters.
- **Format, build with tests, and each other system run at the same time.** Each goes on until its first failure. The logs
  are in `target/check` of your worktree.
- **A full check** needs 50 GB free, starts from nothing and deletes what it has built. It also draws what mods bring to
  the picture, which GitHub cannot. `refs/agentengine/full` keeps the last
  commit that has passed. After a failure it lists what was merged since then.

## The tests of the workspace

It runs the test programs side by side, with the same tests as `cargo test --workspace`.
Run these commands from the workspace root with [turn](../turns) as in [AGENTS.md](../../AGENTS.md).

```sh
turn -- cargo build -p agentengine-gate
turn --long -- target/debug/agentengine-gate
turn -- target/debug/agentengine-gate -p agentengine-gate -p agentengine-turns
turn --long -- target/debug/agentengine-gate --list
```

- `-p PACKAGE` selects a package and may be repeated. The default is the whole workspace.
- `--list` forwards `--list` as in `cargo test --workspace -- --list`. A custom harness that ignores that
  argument still runs. The list includes ignored tests and doc tests.
- The times on stderr are in order of completion. The programs' full output follows in Cargo's order.
  All programs run even after a failure. The first failure in Cargo's order sets the exit code.

## How the tests run

1. `cargo test --workspace --no-run` builds the programs. A second Cargo invocation with `--tests` starts
   a runner in place of each program. It tells the gate the command, folder and environment through a pipe.
   The lists of built and recorded programs must agree. The runner setting stays out of nested builds.
2. The gate starts the longest programs first. On a first run the CLI suite and kits lead. Later runs
   use elapsed milliseconds from `target/gate-times.json`. Only names and times go there.
3. At most two programs that can draw run together. New packages count as drawing until checked.
   Each program gets threads from the available [places](../turns) up to `RUST_TEST_THREADS`, if set.
   The first always starts. Extra places come back as test threads finish. On Windows the turn holds
   a fixed share and the programs divide it among themselves.
4. Cargo runs the documentation tests separately with `--doc`. Its metadata tells which packages have
   disabled these tests. An explicit `--doc` would otherwise run them too.

## Tests

`turn -- cargo test -p agentengine-gate` checks scheduling, the program lists, the environment, the exit codes
and what a check runs for which files. It tries `check` in a small repository. It also compares a small temporary
workspace with plain Cargo, including a test in an example, a doc test and two custom test programs that fail in
the opposite order to the one Cargo reports.
