# agentengine-cli

`agentengine` makes, builds, runs, inspects and tests a game. It is made for coding agents: a whole round is
one call, answers are short and exact, and an error says what to do about it.

```sh
cargo install --path crates/cli      # or: cargo install --git <address of this repository> agentengine-cli
agentengine new comet --flat && cd comet
agentengine run "until player/on_floor; send jump; step 20; state player; shot"
# change the code, then see the same situation again with the new code:
agentengine restart "step 20; state player; shot"
agentengine test
```

`agentengine help` is the page to read: every command and step on one screen, and `help NAME` has the details.
A step such as `step 60 --watch player/position` is also a command of its own.

## As tools of an agent

`agentengine mcp` has the same abilities as six tools (`game`, `play`, `look`, `picture`, `check`, `test`).
Pictures come back as pictures, and the commands of the game with its start. It ends the games that it started,
except those in a window, when the client goes. Start it in the folder of the game, or name that in `folder`.

| Client | Configuration |
| --- | --- |
| Claude Code | `claude mcp add game -- agentengine mcp` |
| Codex, `~/.codex/config.toml` | `[mcp_servers.game]`, `command = "agentengine"`, `args = ["mcp"]`, each on its line |
| Cursor, `.cursor/mcp.json` | `{"mcpServers": {"game": {"command": "agentengine", "args": ["mcp"]}}}` |

## Exit codes

0 good. 1 the answer is no: refused, failed or different. 2 wrong usage. 3 no game runs, or it is not clear which.
4 the game crashed, ended or is stuck. 5 it does not compile. 6 the time was over: the same call again goes on.

## What a game has to do

A program that serves `agentengine-remote` and knows these options: `--headless` (held at its first tick),
`--window`, `--hold`, `--seed N`, `--state FILE`, `--scene NAME`, `--speed X`, `--root FOLDER` for `.x/run`, and
`--replay FILE`, which ends with 0 or 1 and a line of JSON, and with `--again NEW` writes what the same commands do
now. `tests/ball` is a small one. Beyond the verbs of `remote` this program knows `ui`, `act`, `scenes`, `scene`,
`reload_scenes`, `inspect`, `log` with `level`, `marks` and `controls`. `describe` with `about: commands` should return
the commands alone. A game can lack any of them.

## Invariants

- A game outlives the call that started it, and ends 15 minutes after the last question (`--keep`), 2 hours in a
  window. One whose start was interrupted before it answered is ended by the next `run` or `quit`.
- Force only ends a process that this program has started (`.x/tool/<pid>.json`) and that is still the same
  program. Everything else is asked, or left alone and named.
- Every wait has an end: 100 s for a call (50 s in `mcp`), 12 s for one answer. `--timeout` changes both. A build
  that takes longer goes on, and the next call waits for it.
- What an answer leaves out is said in its last line, with the option that shows it. `--json` leaves out nothing.
- A script is read as a whole before its first step runs, and stops at the first step that fails. It goes on when
  nobody reads its answers any more, as in `| head`.
- `run` and `restart` end the old game only when the new one answers. `test` and `check` start games of their own
  in `.x/aside` and never touch the one that is played.
- Nothing is written outside of `.x`, the build folder and files that somebody names, except the output of cargo
  in the folder for temporary files. `.x` ignores itself in git.
- `try` puts the state back also after a failed step, and after Ctrl-C with the next call. While a recording runs it
  refuses, because the recording would prove nothing any more.
- A copy of the folder has no part in the game of the first one, although `.x` was copied too.
- `mcp` writes nothing but messages to stdout, and refuses an argument that a tool does not know. The protocol, with
  `initialize` (2024-11-05 to 2025-11-25) and without (2026-07-28), is written by hand in `src/mcp.rs`, because a
  library for it would bring an async runtime.
- Few dependencies: the program does not contain the engine. So `src/compare.rs` reads recordings by itself, and
  a test holds it to the format of `agentengine-sim`.

## Templates

`new` writes `templates/common`, then `templates/flat` or `templates/space` over it. A file put there is part of
every new game, with nothing else to change. The ending `.template` is removed, and `{{name}}`, `{{title}}`,
`{{engine}}`, `{{physics}}`, `{{freetype}}` and others are filled in, see `src/new.rs`. The game stands on
`agentengine-game`, which brings the loop, the pictures and every verb above.

## Speed

Apple M5 Pro, release, against `tests/ball`, whole processes from outside; starting `/usr/bin/true` takes 2.2 ms.

| | Median |
| --- | --- |
| `--version`, `help` | 3.6 ms |
| `hash`, `state ball`, `step 60`, each with its connection | 3.6 ms |
| one more question in a script | 0.05 ms |
| `restart` without a change, most of it cargo | 280 ms |
| build of this program from nothing | 7.7 s |

## Limits

- On Windows it is only type checked. A game there inherits the pipes of the caller, so a harness that waits for
  the end of the output, and not of the process, waits for the game.
- Where a stuck game is busy is only told on macOS with the developer mode (`DevToolsSecurity -status`): without
  it the system would ask for a password. Its last requests are always told.

## Test

`cargo test -p agentengine-cli` starts real games, about 20 s. The first time it builds their dependencies.
