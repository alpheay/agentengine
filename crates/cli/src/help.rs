//! What `help` prints. It has to be enough: whoever reads it has no other page.

/// Everything on one screen.
pub const ALL: &str = "\
agentengine: build, run, inspect and test a game. Call it in the folder of the game.
A round is one call: agentengine restart \"until player/on_floor; send jump; step 20; state player; shot\"

  new NAME [--flat]            make a small game that runs (--engine PATH|git|submodule|URL)
  run [SCRIPT]                 build, start without a window, held at its first tick; replaces the old one
  restart [SCRIPT]             build again and go on from the present state; the old game stays if that fails
  do SCRIPT | FILE | -         steps separated by ; or lines, up to the first that fails
  try SCRIPT [--diff PATH]     the same, tell what changed that matters (--all: everything), put all back
  check [--types]              compiler errors, warnings, and mistakes in scene and data files
  test [NAME]                  tests of cargo, tests/*.play (scripts) and tests/*.replay (recordings)
  record FILE SCRIPT           play a script and keep its commands and hashes; replay FILE checks them;
                               record --again [FILE ..] tells what is different now, and accepts it
  compare A B [--out PNG]      two recordings, pictures or saves: where they differ
  list, log, quit [--all]      what runs here; what happened and was printed; end it
  doctor, mcp, help NAME       check this computer; server for MCP; details of a command or step

Steps, alone as commands or in a SCRIPT:
  step [N] [--watch PATH,..] [--every K] [--diff [PATH]]     let ticks pass (60 a second); table or changes
  until PATH [OP VALUE] [--max N] [--watch PATH,..]          step until it is so. OP: == != < <= > >= in gone there
  state [PATH ..] [--depth N] [--full]     values; * within one key; --full with those at their default
  set PATH VALUE                     change the state itself (a recording is then no proof any more)
  send jump | send move x=1 y=0 | send {move: {x: 1}} [--for N]     give a command; it counts in the next step
  expect PATH [OP VALUE] [--within X]     fail unless every match is so
  let NAME PATH; ... $NAME           keep a value, to compare with it later
  repeat N { STEPS }
  shot [FILE] [--view NAME | --eye X,Y,Z --target X,Y,Z] [--size WxH] [--overlay NAME,..]     prints the path
  sheet VIEW,VIEW [FILE]             several views in one picture; effect:NAME, prefab:NAME, model:NAME alone
  press KEY [--for N], hold KEY, release KEY, axis NAME VALUE, click X Y, type TEXT, input ..     as a player does
  ui [WIDGET], act WIDGET ACTION [VALUE]     the widgets as text; use one
  inspect [--view NAME] [--at X,Y]   what is visible in the picture, as data; what is at one of its pixels
  describe [NAME]                    commands and state with their comments and limits
  scenes, scene NAME, scenarios, scenario NAME, controls, reload
  save [NAME], load [NAME]           keep the whole state, go back to it
  record start|stop [FILE], hash, stats, log [--since TICK] [--level warn], pause, resume, wait 0.5s
  call VERB [name=x ..]              a verb of the game itself

Everywhere: --json, --all or --lines N (longer answers), --timeout S (default 100), -C FOLDER,
  --game NAME|PROCESS (only when several run; or AGENTENGINE_GAME)
A PATH is world/player/health. JSON may lack its quotes. Numbers are shown with 7 digits, --json has all.
A game ends by itself 15 minutes after the last call (--keep 2h), and never because a call ended.
Exit codes: 0 good, 1 the answer is no (refused, failed, different), 2 wrong usage, 3 no game runs,
  4 the game crashed, ended or is stuck, 5 it does not compile, 6 the time was over: call again to go on";

/// Details, by the name of a command or a step.
const DETAILS: &[(&str, &str)] = &[
    ("new", "\
new NAME [--flat | --space] [--engine FROM]
  Makes the folder NAME with a game in two (--flat) or three dimensions, its AGENTS.md and a first test.
  --engine FROM   where the engine comes from. Without it: the one in this repository, or else the one that
                  this program was built from.
                  PATH            a folder with the engine
                  git             the public repository at the commit of this program
                  submodule       the same as a git submodule in NAME/engine (submodule=URL for another)
                  URL[#COMMIT]    another repository"),
    ("run", "\
run [SCRIPT] [OPTIONS]
  Builds the game, starts it in the background, waits until it answers and plays the SCRIPT. A game of the
  same program that this tool started before is ended once the new one answers. Compiler errors are short
  and end with the fix that rustc suggests; the old game then goes on.
  --window          with a window, not held (--hold holds it). It ends 2 h after the last call
  --scene NAME, --seed N, --state FILE (from `save`), --speed X    how the game starts
  --keep 2h         when a forgotten game ends: 90s, 15m, 2h or forever
  --beside          leave the old game running next to the new one
  -p PACKAGE, --bin NAME, --example NAME, --release, --features A,B    what cargo builds
  When the time is over during a long build, it goes on in the background: call the same again.
  The output of the game is in .x/log, and `log` shows its end."),
    ("restart", "\
restart [SCRIPT]
  For a change in the code without losing the situation: builds, saves the state of the running game,
  starts the new program with the options of `run` and this state, then ends the old one. When the build,
  the start or the loading fails, the old game goes on as it was. New fields get their defaults."),
    ("do", "\
do SCRIPT | do FILE | do -
  Runs steps in the running game: `do \"send jump; step 20; state player\"`. A file or stdin (-) has one
  step in each line; # starts a comment. A mistake in any step is found before the first one runs. The
  first step that fails ends the script and says which steps have not run.
  Brackets and quotes keep `;` and spaces together. Without `do`, one step is a command of its own."),
    ("try", "\
try SCRIPT [--diff PATH]
  Saves the state, runs the script, and goes back to the state before, also after a failed step. A script
  that only sends, sets and steps is followed by what it has changed; --diff PATH asks for a part. Changes
  too small to matter and what the engine notes for itself are named in the last line; --all shows them."),
    ("check", "\
check [--types]
  Compiles everything including tests and shows errors and warnings, parses every .toml file, then starts
  the game for a moment and lets it read its scenes and tables: all mistakes at once. It does not touch the
  running game. --types leaves out the start of the game."),
    ("test", "\
test [NAME] [--jobs N]
  Runs `cargo test`, every tests/**/*.play and every tests/**/*.replay, the last two each in a game of its
  own, several at once. NAME runs only what contains it. A .play file is a script with `expect`:
      start --scene arena --seed 5     # optional first line: options of `run`
      let before = player/health
      until player/hit
      expect player/health < $before
  A .replay file comes from `record FILE SCRIPT` and fails when a hash differs."),
    ("record", "\
record FILE SCRIPT [--replace]     play a script in the running game and keep it as a recording
record --again [FILE ..]           play the commands of recordings again, in the game as it is now
record start [FILE] | record stop [FILE]     the same as steps
  A recording holds the first state, every command and a hash of the state after the ticks. Written to
  tests/NAME.replay it becomes a test. What `set`, `load` or `scenario` change is no command, so a
  recording across them is only true up to there, and the answer says so.
  --again is for a change that is wanted: it takes the present behaviour as the right one, for all recordings
  in tests/ or for those that are named. It tells what each has at its end that it had not before, so read
  that before you keep it. The old files go to .x/recordings. A recording that began in a new game begins
  again from the scene files of now, any other from the state that it holds."),
    ("inspect", "\
inspect [--view NAME] [--at X,Y]
  What a picture of `shot` would show, without looking at it. `rect` is x, y, width and height in pixels from the
  upper left corner, `share` the part of the picture that is this, `seen` the part of the thing that nothing
  covers (all of it if there is no number), and `distance` is from the camera. Then the texts, and the names of
  what is behind something or outside. --at tells only what is at this pixel, the nearest first."),
    ("replay", "\
replay FILE
  Builds the game, plays the recording in it and compares the hashes: exit code 0 when all agree, or 1 and
  the first tick that differs. So it tells whether a change of the code changed the behaviour."),
    ("compare", "\
compare A B [--out FILE.png]
  Two recordings: the first tick whose hashes differ. Two PNG pictures: how many pixels differ, by how much
  and where; --out writes a picture with them in red. Two saves: every value that differs."),
    ("log", "\
log [--since TICK] [--level debug|info|warn|error]
  Sounds are events of the level debug, and only shown with it.
  The events of the game and the last lines that it printed, or without a running game why the last one
  ended. --since leaves out what is older, and the output."),
    ("quit", "\
quit [--all]
  Ends the game as a player would, also as the last step of a script. One that is stuck is ended by force, but
  only if this tool started it."),
    ("mcp", "\
mcp
  A server for the Model Context Protocol on stdin and stdout. Start it in the folder of the game.
    Claude Code   claude mcp add game -- agentengine mcp
    Codex         in ~/.codex/config.toml:  [mcp_servers.game]  command = \"agentengine\"  args = [\"mcp\"]
    Cursor        in .cursor/mcp.json:  {\"mcpServers\": {\"game\": {\"command\": \"agentengine\", \"args\": [\"mcp\"]}}}"),
    ("step", "\
step [N] [--watch PATH,..] [--every K] [--diff [PATH]]
  Computes N ticks (one without a number) as fast as it can and holds the world after them.
  --watch PATH   a table of the values over time, about 20 looks or one every K ticks. Looks that find the
                 same are one row, `3-60`, and values that never change stand below in one line.
  --diff [PATH]  what has changed: `path: old -> new`, + for a new part and - for one that is gone. What is
                 too small to matter, and the notes of the engine, are named in the last line. --all or a
                 PATH to one value shows them"),
    ("until", "\
until PATH [OP VALUE] [--max N] [--watch PATH,..] [--every K]
  Steps until the value at PATH fits, at most N ticks (3600), and fails if it never does. Without OP the
  value has to be true. A command that was just sent counts first: `send jump; until on_floor` is the floor
  after the jump. With a * one match is enough. `gone` waits until nothing is there any more, and `there`
  until something is. In a shell without quotes: eq ne lt le gt ge."),
    ("state", "\
state [PATH ..] [--depth N] [--full]
  `path = value`, one line for each part of what is long. * stands for any characters within one key:
  `state \"enemy*/health\"`. --depth 1 shows only the next level, with {12} for a part that has 12 parts.
  Without a path it is an outline of the whole state. Settings of the engine's components that have their
  default are counted, not shown; --full (or --defaults) shows them, and so does a path to one of them.
  Position, velocity and what else moves by itself is always shown."),
    ("set", "\
set PATH VALUE
  VALUE is JSON or plain text. An object changes only the fields that it names. The answer is the value as
  the state has it now."),
    ("send", "\
send COMMAND [--for N]
  Queues a command as if the player had given it. The next step takes it. `send jump` is \"jump\",
  `send jump 1.5` is {\"jump\": 1.5}, `send move x=1 y=0` is {\"move\": {\"x\": 1, \"y\": 0}}; or write the JSON.
  --for N sends it before each of N ticks and computes them, such as for a stick that is held.
  `describe` lists the commands of the game."),
    ("expect", "\
expect PATH [OP VALUE] [--within X]
  Fails unless there is a match and every match fits. OP as in `until`. --within X allows a number, or each
  number of a list, to be X away: `expect player/position == [0, 1, 0] --within 0.01`."),
    ("let", "\
let NAME PATH
  Keeps one value of the state. In the values of later steps of the same script $NAME stands for it."),
    ("repeat", "repeat N { STEPS }\n  `repeat 5 { send jump; until player/on_floor }`. The steps in it can be on lines of their own."),
    ("shot", "\
shot [FILE] [--view V] [--eye X,Y,Z --target X,Y,Z] [--size WxH] [--overlay NAME,..]
  Draws the present state and prints the path of the PNG, .x/shots/t<TICK>.png without a FILE. A view is a
  place to look from: `front`, `iso`, `top`, `all`, the name of an entity, or in a flat game a part of it,
  --view '{\"center\": [40, 8], \"height\": 20}', which shows a level well with `--size 1600x400`. An overlay
  draws on top what is else invisible, such as `physics` or `names`."),
    ("sheet", "\
sheet VIEW,VIEW,.. [FILE]
  Several views side by side in one picture, each with its name. `game+30` is 30 ticks later. Without the
  game around them, which stays as it is:
    effect:NAME      an effect in 8 moments of its life; effect:NAME+30 is only the one after 30 ticks
    prefab:NAME      a prefab, and model:NAME a model from both sides
  Both are views of `shot` too. `describe assets` lists the names."),
    ("press", "\
press KEY [--for N] | hold KEY | release KEY | axis NAME [VALUE] | click X Y [--button right] | type TEXT
input key NAME down|up | input button NAME down|up | input pointer X Y | input wheel X Y | input text TEXT
  What a player does. `press` holds the key for N ticks (1), `click` for one. KEY is an action of the game or
  a key or button: `press jump`, `hold shift`, `press pad south`. `axis right 1` moves an axis until another
  VALUE from -1 to 1, or none, comes. What is held stays so in `until` and after `load`. `controls`
  lists what this game uses, `describe keys` all names.
  Commands (`send`) are more exact; use these to test the input itself."),
    ("act", "\
ui [WIDGET] | act WIDGET ACTION [VALUE]
  `ui` shows the widgets as text with their paths, `ui menu` only those in `menu`.
  `act menu/start click`, `act settings/volume set 0.5`."),
    ("describe", "describe [NAME]\n  The commands and the state as types with their comments, limits and defaults. NAME asks for one of them,
  or for a type of the code, such as Step, Frame, World or Physics: its functions with their comments. Also
  `describe code` (the calls that most games need, as a program), `describe scenes`, `assets`, `sheets`,
  `effects` and `keys`."),
    ("save", "\
save [NAME] | load [NAME]
  The whole state in .x/saves/NAME.state (`quick` without a name), or in a file when NAME is a path."),
    ("reload", "reload\n  Reads shaders, tables and scenes again. What has a mistake keeps its old contents, and the mistake is told."),
    ("stats", "\
stats [PICTURES] [--size WxH]
  How long the last ticks took, and each pass of the last picture, in ms. With a number it first draws so many
  pictures of this moment, and tells the median and the worst: one alone is slower, as the card has rested.
  `whole` is the time on the graphics card. Measure a build with `run --release`."),
    ("wait", "wait 0.5s\n  Lets real time pass, for a game that runs in a window."),
    ("call", "call VERB [name=value ..] | call VERB {name: value}\n  Any verb of the socket or of the game itself, with its arguments."),
];

/// The same page serves for words that belong together.
const ALIASES: &[(&str, &str)] = &[
    ("click", "press"),
    ("type", "press"),
    ("input", "press"),
    ("ui", "act"),
    ("hold", "press"),
    ("release", "press"),
    ("axis", "press"),
    ("load", "save"),
    ("controls", "press"),
];

pub fn about(name: &str) -> Option<&'static str> {
    let name = ALIASES.iter().find(|(alias, _)| *alias == name).map_or(name, |(_, name)| name);
    DETAILS.iter().find(|(known, _)| *known == name).map(|(_, text)| *text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_fits_on_one_page_and_knows_every_step() {
        assert!(ALL.lines().count() <= 60, "{}", ALL.lines().count());
        for line in ALL.lines().chain(DETAILS.iter().flat_map(|(_, text)| text.lines())) {
            assert!(line.chars().count() <= 115, "{line}");
        }
        for step in crate::step::NAMES {
            assert!(ALL.contains(step), "{step}");
        }
        for name in crate::COMMANDS {
            assert!(ALL.contains(name), "{name}");
        }
    }
}
