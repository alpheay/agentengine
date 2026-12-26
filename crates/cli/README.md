# agentengine-cli

`agentengine` makes, builds, runs, inspects and tests a game. It is made for coding agents: a whole round is
one call, answers are short and exact, and an error says what to do about it.

```sh
cargo install --path crates/cli      # or: cargo install --git <address of this repository> agentengine-cli
agentengine new comet --flat && cd comet
agentengine run "until player/on_floor; send jump; step 20; state player; shot"
agentengine restart "step 20; state player; shot"   # after a change of the code: the same situation again
agentengine film "send jump; step 60"               # what moves, large, as one strip of pictures
agentengine film --last 10s --clip                  # what has just happened, whoever played, and a video of it
agentengine trace "press space; step 30"            # why a key does nothing: menu, binding, command or rule
agentengine test && agentengine playtest            # its tests; bots play it, and `watch` tells how one has fared
```

`agentengine help` is the page to read, and `help NAME` has the details. A step such as `step 60` is a command too.

## As tools of an agent

`agentengine mcp` has the same abilities as nine tools. Pictures come back as pictures, and the commands of the game
with its start. It ends the games that it started, except those in a window, when the client goes.

`new` writes `.mcp.json` (Claude Code), `.cursor/mcp.json` and `.codex/config.toml` (read in a folder that Codex trusts),
and `agentengine mcp --setup` does it elsewhere, such as at the top of a larger repository. What others have written into
them stays. They call `agentengine` by its name, or by its path when it is not in the PATH. `doctor` tells if it is gone.

## Exit codes

0 good. 1 the answer is no: refused, failed or different. 2 wrong usage. 3 no game runs, or it is not clear which.
4 the game crashed, ended or is stuck. 5 it does not compile. 6 not done yet, and nothing is wrong: `agentengine wait`.

## What a game has to do

A program that serves `agentengine-remote` and knows these options: `--headless` (held at its first tick), `--no-gpu`,
`--window`, `--hold`, `--seed N`, `--state FILE`, `--scene NAME`, `--speed X`, `--root FOLDER` for `.x/run`, and
`--replay FILE`, which ends with 0 or 1 and a line of JSON, and with `--again NEW` writes what the same commands do
now. `tests/ball` is a small one. Beyond the verbs of `remote` this program knows `ui`, `act`, `scenes`, `scene`,
`reload_scenes`, `inspect`, `log` with `level`, `marks`, `controls`, `motion`, `trace`, `film`, `back` and `critic`. A
game can lack any of them. `describe` with `about: commands` should return the commands alone.

## Invariants

- A game outlives the call that started it, and ends 15 minutes after the last question (`--keep`), 2 hours in a
  window. One whose start was interrupted before it answered is ended by the next `run` or `quit`.
- Force only ends a process that this program has started (`.x/tool/<pid>.json`) and that is still the same
  program. Everything else is asked, or left alone and named.
- Every wait has an end: 100 s for a call (50 s in `mcp`, 12 s while a first build goes on), 12 s for one answer, or
  `--timeout`. A call that builds goes on by itself (`src/calls.rs`), in its [turn](../turns). `wait` brings its answer.
- What an answer leaves out is said in its last line, with the option that shows it. `--json` leaves out nothing.
- A script is read as a whole before its first step runs, and stops at the first step that fails. It goes on when
  nobody reads its answers any more, as in `| head`.
- `run` and `restart` end the old game only when the new one answers. `test`, `check` and `critic` start games of
  their own in `.x/aside` and never touch the one that is played.
- Nothing is written outside of `.x`, the build folder and files that somebody names, except what cargo and calls
  say, in the folder for temporary files, the line of `turns` and the kept builds below. Git ignores `.x`.
- `try` puts the state back also after a failed step, and after Ctrl-C with the next call. While a recording runs it
  refuses, because the recording would prove nothing any more.
- `mcp` writes nothing but messages to stdout, and refuses an argument that a tool does not know. The protocol, with
  `initialize` (2024-11-05 to 2025-11-25) and without (2026-07-28), is written by hand: a library is async.
- Few dependencies: the program does not contain the engine. So `src/compare.rs` reads recordings by itself, and
  a test holds it to the format of `agentengine-sim`.

## Templates and pieces

`new` writes `templates/common`, then `templates/flat` or `templates/space` over it: a file put there is in every new
game. The ending `.template` is removed, and `{{name}}`, `{{engine}}` and others are filled in, see `src/new.rs`.
`AGENTS.md` is the one page to begin with, at most 12,000 characters: what is general is in `common`, the map of the game
in `map.md` or in the `AGENTS.md` of a starting point, and the lines are the recipes `ten-things`, which a test plays.
`kits`, `add`, `new --start` and `recipes` find their files beside the engine of the game, by `cargo metadata`.
A folder keeps what a repository has at its beginning: names with a dot, texts, a license.
[kits](../../kits) and [docs/recipes](../../docs/recipes) have the rules, and share `src/kit.rs` and `src/recipe.rs`.

## Speed

Apple M5 Pro, release, against `tests/ball`, whole processes from outside; starting `/usr/bin/true` takes 2.2 ms.

| | Median |
| --- | --- |
| `help`, or `hash`, `state ball`, `step 60` with a connection; one more question in a script | 3.6 ms, 0.05 ms |
| `restart` without a change, and `kits` or `add` in a game, most of it cargo | 280 ms, 200 ms |
| build of this program from nothing; first game on a computer, from `new` to a picture | 7.7 s, 51 to 99 s |
| the next ones, with the engine in a folder, from Git or as a submodule | 3.1 to 8.8 s |

The last two are ranges, with 8 jobs beside other builds (load 8 to 38 on 18 cores). `src/kept.rs` copies what the first
game has compiled to `~/Library/Caches/agentengine` (`%LOCALAPPDATA%`, `~/.cache`), and the next one begins with it,
also when somebody types `cargo run`. `doctor` tells its size and place, `AGENTENGINE_CACHE` changes that. Every new
game has the physics of both kinds, so one build fits all. After the first `run` of a new game `src/ahead.rs` builds
what the first `check` and `test` need, with what no other build wants. Every later one ends it. `worktree` copies all
of `target`, 16 GB in 3 s for this repository, so far as cargo judges it there as it would here: `src/worktree.rs`.

## Limits and tests

- As a submodule the engine has to say the same in both games, to the last letter.
- `worktree` copies on APFS, and on Linux with `cp --reflink`, which nobody has tried. It does not see a macro that asks
  for the place without `env!`, and small changes begin without their cache: that holds the place too.
- A cargo typed by hand waits for the build that runs ahead, unless it is typed after `agentengine turn --`.
- On Windows it is only type checked: [docs/Windows.md](../../docs/Windows.md) has the way to prove it.
- Where a stuck game is busy is only told on macOS with the developer mode (`DevToolsSecurity -status`).
