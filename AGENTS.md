# Instructions for coding agents

Agent Engine is a game engine in Rust for desktop games. Its users are coding agents like you.
[docs/Design.md](docs/Design.md) has the principles and the layers. Read the README of a crate before you change
it: it holds the interface, the invariants and how to test. To make a game with the engine, do not work here:
use `agentengine new` and follow the AGENTS.md of that game.

## This repository is public

Everything here can be read by anybody, and stays in the history. Write nothing about the games that
use the engine: no names, story, assets, file paths, plans, saves or keys. If a test needs an asset,
make a small one in the test.

## Work

1. Keep the engine general. A rule that only one game has belongs in that game. Give the engine the
   hook, and let the game pass a value, a shader or a closure.
2. No crate here may depend on a crate outside this repository, other than those on crates.io.
3. The state layer (`core`, `sim`, `reflect`, `world`, `scene`, `physics`, `nav`, `land`, `animation`) never
   reaches the GPU, the window or a clock. The same commands give the same state on every computer. Use
   `math::real`, never `f64::sin`.
4. Report a problem as a `Fault` with a cause and a fix that the reader can act on, and with the closest
   name that exists. Do not panic on the content of a file.
5. After `finish_loading` nothing compiles a shader. Prepare a new pipeline while loading.
6. Test behaviour with small tests, next to those that exist. A test that draws must also work
   without a window.
7. A finished thing for games, such as a character, a camera or a system, is a piece in [kits](kits) and no
   crate. The README there has the rules.

## Before a commit

```sh
cargo fmt --all --check                    # for the code of pieces: rustfmt --edition 2024 --check kits/*/*/*/*.rs
turn() { cargo run -q -p agentengine-cli -- turn "$@"; }    # on Windows an installed `agentengine turn`
turn --long -- cargo clippy --workspace --all-targets -- -D warnings
turn --long -- cargo test --workspace
turn --long -- cargo test -p agentengine-cli --test all -- --ignored   # before a merge: a game from every start
cargo run --release -p agentengine-game --example pace -- --against FILE   # is it slower? `--write FILE` before the change
```

Others may build on this computer too. In a [turn](crates/turns) all share its processors: `--long` for what takes
minutes, and `turn -- cargo test -p NAME` for the rest, which never waits. Do not write loops that wait: run it in the
background.

For work beside other work, `agentengine worktree NAME` makes a git worktree with all that is built here: cargo compiles
there only what is different.

While you work on `crates/game`, name the module: `cargo test -p agentengine-game --lib sky::`. Without a name the bots of
`playtest` and the pictures of `critic` take longer than the build.

Type check the other platform when you touch `gpu`, `platform`, `audio` or `cli`: `sh tools/check-windows.sh` on a Mac.
[docs/Windows.md](docs/Windows.md) proves the rest on a PC. The tests need a graphics card with Metal or Direct3D 12.
`AGENTENGINE_GPU=software` uses WARP on Windows.

The version of Rust is pinned in `rust-toolchain.toml`. Keep a crate README below 100 lines.

## Pull requests

- Every pull request is squashed: one pull request is one commit on `main`. The repository allows no other way.
- The title becomes the subject of that commit, so write it as a conventional commit: `feat: add water`,
  `fix(audio): stop the click at the end of a loop`. Types: `feat`, `fix`, `docs`, `refactor`, `perf`, `test`,
  `build`, `chore`. Lower case after the colon, no full stop. The description becomes the body.
- Merge with `gh pr merge --squash`, and give the noreply address of the account with `--author-email`.

## Change something for a game

A game can hold this repository as a submodule. Change the engine there, test it with the game, then:

1. Commit on a branch in the submodule, push it and open a pull request here.
2. After the merge, move the submodule of the game to the squashed commit on `main` in a pull request there.

Never let a game point to a commit that only exists on one computer.
