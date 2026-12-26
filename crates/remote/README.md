# agentengine-remote

Looks into a running game and steers it, for coding agents and other tools. The game
listens on a local socket. `Client` is the other end.

## In the game

```rust
// Only with a feature that packaged builds do not have; it turns on `agentengine-remote/server`.
let options = Options { root: worktree, build: commit };
let (server, sim_port, render_port) = Server::start(options, "my-game")?;

// The simulation thread, before every tick. The render thread the same, before every frame.
if sim_port.serve(&mut game) == Flow::Hold {
    continue; // Compute nothing, look for own orders, call again. This time is not caught up.
}
render_port.serve(&mut screen);
```

`SimSide` and `RenderSide` are what the game supplies. A game without a renderer drops the second port.
`sim_port.hold()` before the first `serve` begins held. `tests/game/mod.rs` is a small complete example.
Drop the server before the program ends: that removes its file, and `std::process::exit` would skip it.

## In a tool

```rust
for entry in entries(&worktree) {
    let Some(mut client) = entry.connect()? else { continue }; // The game is gone.
    let answer = client.call("state", json!({"paths": ["rules/*"]}))?; // answer.tick, answer.value
}
```

After a failure `client.lost` tells a game that has ended from one that is silent, and `client.crash` is the panic
behind it, as `crashes(&worktree)` has it later: message, tick, functions of the game, last requests.

## Protocol

`.x/run/<name>-<pid>.json` has `name`, `pid`, `port`, `token`, `started` and `build`. Only the user can read it.
It appears and disappears under a lock on `.x/run.lock`, a file that stays. A panic writes `<name>-<pid>.crash`
beside it. A line is one JSON object:

| Line | Content |
| --- | --- |
| first request | `{"id": 1, "token": "...", "protocol": 1}`; anything else closes the connection |
| its answer | `{"id": 1, "ok": {"name", "pid", "build", "started", "protocol", "held"}}` |
| request | `{"id": 2, "verb": "step", "args": {"count": 5}}` |
| answer | `{"id": 2, "tick": 105, "ok": {"steps": 5}}` |
| error | `{"id": 2, "tick": 100, "error": {"file", "line", "cause", "fix"}}`, and `crash` after a panic; `id` is null when it could not be read |

| Verb | Arguments | Answer |
| --- | --- | --- |
| `state` | `paths`; `*` matches within one key, `""` is everything. With `depth`, `{12}` stands for what is deeper | value by path, all of one tick. With `brief` it is `values` and `left_out`: `defaults`, a number, and `memory`, names |
| `meant` | `path`, `compare`, `value` | `text`, the value as the state writes it, `you` for `You`, and `variant`. An error if it can never be there |
| `describe` | `about`, or nothing | the types of commands and state as text |
| `save`, `load` | `file` | the whole state, to go back to it or to go on after a rebuild |
| `set` | `path`, `text` | the new value |
| `hash`, `pause`, `resume` | | the hash: 16 hex digits |
| `step` | `count`; after `ms` it answers with what is done | `steps`, and `unfinished` |
| `until` | `path`, `compare` (`eq ne lt le gt ge there gone` or signs), `value`, `max`, `ms`; `soft` | `steps`, `path`, `value`; after `max` steps an error, or `unfinished` with `soft` |
| `send` | `command`, as the game defines it | |
| `scenarios`, `scenario` | `name` for the second | names |
| `record` | `action` (`start`, `stop` or `ask`), `file` | `file`, `bytes`, `edited`; for `ask` `running` |
| `log` | `since`, a tick | list of `tick`, `event` |
| `stats` | | `ticks`, and `median`, `p99`, `worst` in ms |
| `quit` | | comes before the game ends |
| `alive`, `kill` | also when the simulation is stuck | `tick`, `moves`, `requests`; the end of the process |
| `shot` | `file`; if wanted `size`, `view`, `overlays`, and for a part `around` or `crop`, `zoom` | `file` |
| `sheet` | `file`, `views` | `file` |
| `reload` | | `errors`: what failed and keeps its old contents |
| `frame` | | list of `pass`, `ms` |
| `input` | `kind`: `key`, `button` (`name`, `down`), `pointer`, `motion`, `wheel` (`x`, `y`), `text` (`text`) | |

The verbs from `shot` on belong to the renderer, the others to the simulation. Every other verb goes to the
game: first to its simulation, then to its renderer (`other` in the traits).

## Invariants

- A connection never touches the game. It queues a request, and the thread that owns the state answers between
  two ticks or frames. Without a request `serve` is an atomic load and two stores.
- A connection has one request at a time and a thread of its own, so a client that is slow, silent or gone costs
  the game nothing. When a client closes its connection, or sends more than 1 MiB ahead, its unfinished steps are
  given up within 100 ms.
- `step` and `until` hold the world and leave it held, also after the client is gone, until `resume`. They run in
  slices of 20 ms, so the loop of the game still sees its own orders and other clients are answered in between.
- With the variable `AGENTENGINE_KEEP=<seconds>` a game to which nobody was connected for so long ends itself. With
  `AGENTENGINE_LATE_CARD=1` it opens the graphics card only for the first picture: `test` has none in most scripts.
- The hook for panics comes after the one of the game, never waits for a lock and ends nothing.
- `set`, `load` and `scenario` are no commands. A replay recorded across one is true
  only up to there, so `record` writes `<file>.edited` beside it.
- `record` replaces no file, `shot` and `sheet` only a `.png`, and never what a link leads to.
- A request has at most 1 MiB, an answer 256 MiB, a path 64 steps. After a longer line the next one is read again.
- It does not speak HTTP, and the first line must be right, so a web page cannot reach it.
- On Windows `icacls` gives the file to the user alone. Nobody has tried it yet.
- Without the feature `server` the crate needs only `serde_json`. Keep it so,
  because command line tools contain it. The binary `hashes` does what needs `agentengine-sim`.

## Test

`cargo test -p agentengine-remote`.
