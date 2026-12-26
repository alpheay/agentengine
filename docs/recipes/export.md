# How do I give my game to somebody else?

<!-- words: export, build, publish, ship, release, package, distribute, executable, exe, app, dmg, installer, icon, Steam, itch, download, notarize, sign, build settings, export template, standalone -->

One command builds the program with all its files in it, without the socket and everything else that is for agents. On a
Mac it is an application, on Windows and Linux a folder.

```text
cargo run -- --export dist
```

- `assets/icon.png`, a square of 1024 pixels, is its icon. For a first one, while the game runs:
  `agentengine shot assets/icon.png --view player --size 512x512`.
- The `title` of the settings is its name, and `identifier` in `Cargo.toml` says to the Mac who it is: write a name of your
  own before the first player gets it.
- `NOTICES.txt` has the licences of others and belongs to the game, and so does `CREDITS.md` if there is one.
- Light of `probes` goes with it: each scene is drawn once for that. Take a `shot` of what comes later, such as an open door.
- Before others can open it without a warning its owner signs it: on a Mac with `codesign --options runtime` and
  `notarytool`, on Windows with `signtool`.
- It is built for the kind of computer that builds it. For Windows build it on Windows.
- Saves and settings of a player lie in the folder that their system has for that, under the `NAME` of the game: keep that
  name for ever, or they are gone.

Before you send it, start it as a player does, and let it be judged:

```sh
agentengine critic --release
agentengine test
```
