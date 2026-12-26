# agentengine-turns

A line for builds and tests on one computer. When many agents build at once, each cargo starts as many jobs as
there are processors. All of them get slow, and what is short waits longest. Here they share the processors, from
all folders and programs of one user.

```rust
let line = Line::here();                                    // None: switched off, or its folder cannot be locked
let turn = line.short("cargo build")?;                      // begins at once
let turn = line.long("cargo test --workspace", |before| {   // when it is its turn; `before` are those it waits for
    true                                                    // false gives up
})?;
let turn = line.spare("cargo build --all-targets")?;        // at once, with what nobody else wants
turn.equip(&mut cargo);                                     // the environment that tells cargo its share
cargo.status()?;                                            // while `turn` lives, a thread changes the share
```

`agentengine turn [--long | --spare] -- COMMAND` does this for any command, and `agentengine turn` alone shows who
works and who waits. `Line::places` is for a program that does several things at once by itself: it takes a place for
each.

## How it works

The folder has a file for each processor (`places/3`) and for each job (`jobs/<time>-<process>-<n>`). Whoever has
one keeps it locked. The system gives the locks of a process back when it ends, so nobody cleans up after
`kill -9`, and there is no process in the background.

- **Cargo gets its jobs one by one**, as tokens in a pipe with a name (`CARGO_MAKEFLAGS`, the protocol of `make`).
  Each build has a pipe of its own. A thread looks at it 50 times a second: when it is empty it takes free places
  and puts as many tokens in, and when tokens lie there it takes them out and frees the places. So a build that
  links has one processor, and the others have the rest. A pipe for all builds would lose the tokens of every
  process that is killed.
- **A short job never waits.** It has its first job in any case, and a sixth of the places is only for jobs that
  began less than 10 s ago.
- **Long jobs run two at a time**, in the order in which they came. The next one begins too when half of the
  processors have been free for 2 s, up to four.
- **One that rests is not waited for**: nothing below it has used a processor for a minute, as with a test that
  hangs, or it was stopped and has said nothing for 40 s.
- **What nobody waits for** (`spare`), such as the build ahead for a new game, holds no places. Ten times a second it
  counts those that nobody has, and has as many tokens. So nobody finds less because of it, and no long job waits for
  it. What its jobs have begun they finish: start it with a low priority.
- **What runs inside of a turn** (`AGENTENGINE_TURN` is set) never waits, and shares the tokens of that turn.

`AGENTENGINE_TURNS=off` switches it off, and `AGENTENGINE_TURNS=FOLDER` makes another line. An explicit
`CARGO_BUILD_JOBS` is the most that a job gets.

## Limits

- The threads of a test program cannot change while it runs. `agentengine turn` lets cargo start each of them
  through itself, so every program gets what is free at its start, and at least a third of the processors in a long
  job. Once a second it looks how many processors these threads use, and gives back the other places: often one test
  goes on for minutes when all others are done. Windows has no `ps`, so there it keeps them until the end.
- When only the owner of a turn is killed, its cargo goes on with the tokens that it has, and nobody counts them.
- Windows has no such pipes. There a build keeps the places that were free when it began.
- Whoever types plain `cargo` takes no part and is not seen.
- Do not read all files in `jobs` with one command. Some are the pipes, and each byte read from one is a job less for
  that build. `agentengine turn` shows who is there.

## Tests

`cargo test -p agentengine-turns`: the order, sharing, a holder that is killed, one that rests or only waits, one that
gets what is left.
