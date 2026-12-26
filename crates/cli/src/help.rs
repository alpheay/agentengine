//! What `help` prints. It has to be enough: whoever reads it has no other page.

/// Everything on one screen.
pub const ALL: &str = "\
agentengine: build, run, inspect and test a game. Call it in its folder. All about a command or step: help NAME
A round is one call: agentengine restart \"until player/on_floor; send jump; step 20; state player; shot\"

  new NAME [--start NAME]      a game that runs: a whole one (kits start shows which), or a bare one (or --flat)
  kits [WORDS]                 finished pieces for games: characters, cameras, levels, systems. Look here before
                               you make one. kits NAME tells all about it, kits --sheet shows their pictures
  add NAME ..                  copy pieces into the game with what they need; without a NAME bring them up to date
  recipes [WORDS]              how games do it, with lines to copy: ten things, door key, or in words of Unity
  run [SCRIPT]                 build, start without a window, held at its first tick; replaces the old one
  restart [SCRIPT]             build again and go on from the present state; the old game stays if that fails
  do SCRIPT | FILE | -         steps separated by ; or lines, up to the first that fails. --sheet: all shots in one
  try SCRIPT [--diff PATH]     the same, tell what changed that matters (--all: everything), put all back
  check [--types]              compiler errors, mistakes in scenes, data and models; --model FILE: all about one
  test [NAME]                  tests of cargo, tests/*.play (scripts) and tests/*.replay (recordings)
  record FILE SCRIPT           play a script and keep its commands and hashes; replay FILE checks them;
                               record --again [FILE ..] tells what is different now, and accepts it
  compare A B [--out PNG]      two recordings, pictures or saves: where they differ
  critic [SCRIPT | FILE]       before you call it finished: play it and tell what players would criticise, with
                               places and fixes. Then `motion` for what moves, playtest, and `tune` with a person
  playtest [--time 30s]        bots play the game: crashes, traps, dead ends, what nobody comes to, how hard it is
  watch [--scene NAME]         a bot plays once and tells what happened, with pictures; --games 8 how often it wins
  wait                         blocks until a call that was not done yet has ended, and prints its answer
  list, log, quit [--all]      what runs here; what happened and was printed; end it
  turn [--long] -- COMMAND     cargo typed by hand, sharing the processors with all who build on this computer
  worktree NAME, doctor, mcp   a git worktree with all that is built here; check this computer; server for MCP

Steps, alone as commands or in a SCRIPT:
  step [N] [--watch PATH,..] [--every K] [--diff [PATH]]     let ticks pass (60 a second); table or changes
  until PATH [OP VALUE] [--unless ..] [--max N]     step until it is so. OP: == != < <= > >= in gone there
  state [PATH ..] [--depth N] [--full]     values; * within one key; --full with those at their default
  set PATH VALUE                     change the state itself (a recording is then no proof any more)
  send jump | send move x=1 y=0 | send {move: {x: 1}} [--for N]     give a command; it counts in the next step
  expect PATH [OP VALUE] [--within X]     fail unless every match is so. let NAME PATH; ... $NAME keeps a value
  repeat N { STEPS }, if PATH [OP VALUE] { STEPS } [else { STEPS }], while PATH [OP VALUE] [--max N] { STEPS }
  shot [FILE] [--view NAME | --eye X,Y,Z --target X,Y,Z] [--size WxH] [--overlay NAME,..]     prints the path.
       [--around PATH | --crop X,Y,W,H] [--zoom N] [--fine N]  a part, large. --frame NAME finds a good place
  passes [FILE] ..                   what a picture is made of, normals, light, overdraw, and what is wrong with it
  sheet VIEW,VIEW | A.png B.png ..   views, orbit: four sides, pictures that exist; effect:, prefab:NAME alone
  film { STEPS } [FILE] [--around PATH | --whole] [--frames N | --every K | --at TICK,..]     play them: one strip
  film --last 10s [--clip]           of pictures of what moves, or of what just happened, whoever played; a video
  motion { STEPS } [--plot] [--check]     measure what no picture shows: trembling, sliding feet, late answers
  trace { STEPS } | --ticks 90..150  why does this key do nothing: what came of each, step by step
  press KEY [--for N], hold KEY, release KEY, axis NAME VALUE, click X Y, type TEXT, input ..     as a player does
  ui [WIDGET], act WIDGET ACTION [VALUE]     the widgets as text; use one
  inspect [--view NAME] [--at X,Y]   what is visible in the picture, as data; what is at one of its pixels
  describe [NAME [PART]]             commands and state, a component, a type of the code; describe Step sound
  scenes, scene NAME, scenarios, scenario NAME, controls, reload, call VERB [name=x ..] of the game itself
  save [NAME], load [NAME], back 5s     keep the whole state, go back to it, or by 5 seconds
  bot 10s [--skill NAME]             a bot plays on from here and tells what happened: film { bot 10s }
  tune [PATH]                        a panel with sliders in the window, for a person who tries out values
  tune PATH VALUE, --save, --changes     the same without a hand; it writes files, and `set` does not
  player [PATH VALUE]                volume, keys and progress of the player, which are in no saved game
  record start|stop [FILE], hash, stats, log [--since TICK] [--level warn], pause, resume, wait 0.5s

Everywhere: --json, --all or --lines N (longer answers), --timeout S (default 100), -C FOLDER,
  --game NAME|PROCESS (only when several run; or AGENTENGINE_GAME)
A PATH is world/player/health or distance(player, door). JSON may lack its quotes. Numbers have 7 digits.
A game ends by itself 15 minutes after the last call (--keep 2h), and never because a call ended.
Exit codes: 0 good, 1 the answer is no (refused, failed, different), 2 wrong usage, 3 no game runs,
  4 the game crashed, ended or is stuck, 5 it does not compile, 6 not done yet, and nothing is wrong: wait";

/// Details, by the name of a command or a step.
const DETAILS: &[(&str, &str)] = &[
    ("new", "\
new NAME [--flat | --space] [--start START] [--engine FROM] [--no-build]
  Makes the folder NAME with a game in two (--flat) or three dimensions, its AGENTS.md and a first test.
  --start START   begin with a finished small game of some kind: `agentengine kits start` lists them
  --engine FROM   where the engine comes from. Without it: the one in this repository, or else the one that
                  this program was built from.
                  PATH            a folder with the engine
                  git             the public repository at the commit of this program
                  submodule       the same as a git submodule in NAME/engine (submodule=URL for another)
                   URL[#COMMIT]    another repository
  The first game on a computer compiles the engine: 1 to 3 minutes, and up to 10 when others work there too. It
  begins at once in the background, unless --no-build says no, and `run` waits for the rest. The next games begin
  with a copy of that, also for `cargo run` typed by hand, and only compile themselves. `doctor` says where it is.
  AGENTENGINE_CACHE=FOLDER puts them elsewhere, AGENTENGINE_CACHE=off keeps none."),
    ("kits", "\
kits [WORDS]              the best that fit the words, one line each; without words the names of all. The name of a
                          group is all of it, and --all shows whatever fits
kits NAME                 what it is, how to use it, the path of its picture. --all: its files, costs and needs
kits --sheet [WORDS | NAMES] [FILE.png]     the pictures of these pieces in one
  Finished pieces that belong to the engine of this game, so they fit it and nothing is downloaded. A NAME is
  character/knight, or knight if no other piece is called so."),
    ("recipes", "\
recipes [WORDS]           those that answer the words, best first, and the best one whole if it is clearly ahead.
                          Ask as you like: `recipes how does an enemy patrol`, `recipes NavMeshAgent`.
                          Without words the names of all
recipes ten things        the lines that almost every game needs, in one example. `ten-things-in-space` in 3D
recipes NAME              one: the question, the lines for the scene and the code with their places, and how to
                          see that it works. The lines fit a new game as `new` makes it
recipes unity --all       a table: how Unity, Godot and Unreal say it, how it is said here, and the recipe
recipes thinking          what differs from them in how one thinks: state, step, commands, ui, playback
  They belong to the engine of this game, so they fit it. All of them are built and played by a test."),
    ("add", "\
add NAME .. [--force]     copy pieces into this game, and what they need
add                       bring all pieces of the game up to date with its engine
  Files go to assets/.. and src/kit/NAME.rs. The answer says how to use the piece, and names what is left to do
  by hand. From then on all of it belongs to the game: change what you want. A file that the game has changed, or
  had before, is left alone and named; --force takes the new one for the pieces that are named, and keeps the old
  one in .x/kits. To take a piece out, delete its files and call `add`. kits.toml lists the pieces, and CREDITS.md
  who made the files of others."),
    ("run", "\
run [SCRIPT] [OPTIONS]
  Builds the game, starts it in the background, waits until it answers and plays the SCRIPT. A game of the
  same program that this tool started before is ended once the new one answers. Compiler errors are short
  and end with the fix that rustc suggests; the old game then goes on.
  --window          with a window, not held (--hold holds it). It ends 2 h after the last call
  --scene NAME, --seed N, --state FILE (from `save`), --speed X    how the game starts
  --player FILE     settings, keys and progress of a player, and what comes to it. Without a window everybody is
                    new without it, and what was won in one run is forgotten in the next
  --no-gpu          for many games at once: the graphics card stays closed, and `shot` is refused as all that needs
                    a picture. `inspect` tells what would be in it. All else is the same, bit for bit, but
                    the file of a saved game has no picture beside it
  --keep 2h         when a forgotten game ends: 90s, 15m, 2h or forever
  --beside          leave the old game running next to the new one
  -p PACKAGE, --bin NAME, --example NAME, --release, --features A,B    what cargo builds
  The first build of a game compiles the engine. A call says after 12 s how far it is and ends with exit code 6.
  All of it goes on, script too, and `agentengine wait` brings the answer. So does any call that takes longer than
  its --timeout (100 s). After an edit there is nothing to wait for: the same call brings the answer.
  The output of the game is in .x/log, and `log` shows its end."),
    ("restart", "\
restart [SCRIPT]
  For a change in the code without losing the situation: builds, saves the state of the running game,
  starts the new program with the options of `run` and this state, then ends the old one. When the build,
  the start or the loading fails, the old game goes on as it was. New fields get their defaults."),
    ("do", "\
do SCRIPT | do FILE | do -  [--sheet [FILE.png]]
  Runs steps in the running game: `do \"send jump; step 20; state player\"`. A file or stdin (-) has one
  step in each line; # starts a comment. A mistake in any step is found before the first one runs. The
  first step that fails ends the script and says which steps have not run.
  Brackets and quotes keep `;` and spaces together. Without `do`, one step is a command of its own.
  --sheet puts all pictures that `shot` takes in the script into one, each with its tick."),
    ("try", "\
try SCRIPT [--diff PATH]
  Saves the state, runs the script, and goes back to the state before, also after a failed step. A script
  that only sends, sets and steps is followed by what it has changed; --diff PATH asks for a part. Changes
  too small to matter and what the engine notes for itself are named in the last line; --all shows them."),
    ("check", "\
check [--types | --model FILE]
  Compiles everything including tests and shows errors and warnings, parses every .toml file, then starts
  the game for a moment and lets it read its scenes and tables: all mistakes at once. It does not touch the
  running game. --types leaves out the start of the game. What it compiles, `run` and `test` need not compile.
  A model that a scene shows a hundred times too large or on its back, or whose picture has no UVs, is told too.
  --model FILE  only one model, also a .glb that is not in the game yet. Ask before you use it: size, where it
                looks, its origin, triangles near and far, draws, pictures and memory, mistakes with fixes."),
    ("critic", "\
critic [SCRIPT | FILE] [--ticks N] [--sheet FILE.png] [--check] [--scene NAME] [--seed N] [--release]
  Judges the game as somebody would who plays it for the first time. Without a script the game plays itself for
  900 ticks (--ticks) with keys and clicks that lead somewhere, and keeps what it did in .x/critic/alone.play: name
  that file to judge the same run again. FILE is such a script or a .replay recording. A script of your own that
  shows the fights, the menus and the end sees more. It plays in games of its own, several at once, and never
  touches the one that runs, but begins in the scene that this is in. It looks for:
    art        boxes, the mannequin and files of a new game, plain ground, no icon, no title
    text       too small, too faint before what is really behind it, cut off, over other text or outside; also in
               a small, a wide and a 4:3 window, and in a language with longer words
    sound      jumps, blows, steps, pick-ups, keys and buttons that are silent; no music
    animation  figures that slide in their rest pose, clips and states that never play, no answer to a blow
    motion, camera, keys     what `motion` finds, a camera inside a thing, a player who is hidden, dead keys
    picture    nothing moves for long, too dark, burnt out, surfaces that flicker
    world      what floats, sinks, or can be walked through
    speed      ticks and pictures that take too long, and why. `--release` measures it as players have it
    menu       no title, no pause, a world that goes on behind the pause, settings that are forgotten
  BAD is what hurts the game and is at least likely, a note is small or can be meant so. Each has the file with its
  line, the tick, the place in the picture and a fix, with a finished piece (`kits`) where one fits. The picture
  (.x/critic/critic.png) has the marks of all. The questions at the end are for you: look at the picture and
  answer them. --check fails when something is BAD, --json has all. In a test of cargo:
  `play.critic(|play| ..)?.check()?`, see `describe Critique`. It cannot tell whether a game is fun.
critic --look [SCRIPT | FILE] [--from STILL.png] [--sheet FILE.png] [--check] [--scene NAME]
  Whether it looks as you want it: measures one picture against assets/lookdev.toml, which has least and most for
  brightness, what is only black or white, light against shadow, colors by name, and how much the player stands
  out. Each FAIL has the number, the limit and what to change. A new `sky.exposure` or `sky.ambient` was tried
  before it is told. The picture (.x/critic/look.png) has your stills beside the game: judge it by eye. It
  plays SCRIPT, or the `script` of that file, and begins where that says, or in --scene. --from writes a first file
  from a picture that looks right, with the script and the scene. Without --scene that is the one of the game that
  runs. `describe lookdev` has all fields. In a test: `play.lookdev()?.check()?`."),
    ("test", "\
test [NAME] [--jobs N]
  Runs `cargo test`, every tests/**/*.play and every tests/**/*.replay, the last two each in a game of its
  own, several at once. NAME runs only what contains it, and shows all that the tests print. A .play file is a
  script with `expect`:
      start --scene arena --seed 5     # optional first line: options of `run`
      let before = player/health
      until player/hit
      expect player/health < $before
  A .replay file comes from `record FILE SCRIPT` and fails when a hash differs."),
    ("record", "\
record FILE SCRIPT [--won] [--replace] [--scene NAME]
                                   play a script in the running game and keep it as a recording. It goes on from
                                   where the game is, or begins anew in a scene. A script with a line `start ..`
                                   gets a new game with these options
record --again [FILE ..]           play the commands of recordings again, in the game as it is now
record start [FILE] | record stop [FILE]     the same as steps
  A recording holds the first state, every command and a hash of the state after the ticks. Written to
  tests/NAME.replay it becomes a test. What `set`, `load` or `scenario` change is no command, so a
  recording across them is only true up to there, and the answer says so.
  When the game says in `Game::playtest` whether it is won or lost, `record` and `test` tell how each recording
  ends: `won at tick 812`, `LOST at tick 300`. --won writes only a game that is won at its end, for a test that a
  level can be won. What was won once has to be won always: `test` fails when it is not, and --again refuses it.
  A test of cargo writes the same file from its own keys: `play.record_win(\"tests/way.replay\")?`.
  --again is for a change that is wanted: it takes the present behaviour as the right one, for all recordings
  in tests/ or for those that are named. It tells what each has at its end that it had not before, so read
  that before you keep it. The old files go to .x/recordings. A recording that began in a new game begins
  again from the scene files of now, any other from the state that it holds."),
    ("inspect", "\
inspect [--view NAME | --frame NAME ..] [--at X,Y]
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
mcp [--setup]
  A server for the Model Context Protocol on stdin and stdout, for the game in this folder. `new` writes the
  files with which agents start it by themselves: .mcp.json for Claude Code, .cursor/mcp.json for Cursor and
  .codex/config.toml for Codex, which reads it only in a folder that it trusts. They may ask once.
  --setup   write these files into this folder, or add the server to those that are there. A program that has
            moved is named again"),
    ("step", "\
step [N] [--watch PATH,..] [--every K] [--diff [PATH]]
  Computes N ticks (one without a number) as fast as it can and holds the world after them.
  --watch PATH   a table of the values over time, about 20 looks or one every K ticks. Looks that find the
                 same are one row, `3-60`, and values that never change stand below in one line.
  --diff [PATH]  what has changed: `path: old -> new`, + for a new part and - for one that is gone. What is
                 too small to matter, and the notes of the engine, are named in the last line. --all or a
                 PATH to one value shows them"),
    ("until", "\
until PATH [OP VALUE] [--unless PATH [OP VALUE]] [--max N] [--watch PATH,..] [--every K]
  Steps until the value at PATH fits, at most N ticks (3600), and fails if it never does. Without OP the
  value has to be true. A command that was just sent counts first: `send jump; until on_floor` is the floor
  after the jump. With a * one match is enough. `gone` waits until nothing is there any more, and `there`
  until something is. --unless ends it at once when something else comes first, such as `until page == won
  --unless page == lost`: that is a failure, and the game stands at that tick to be looked at.
  In a shell without quotes: eq ne lt le gt ge."),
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
  Keeps one value of the state. In the values of later steps of the same script $NAME stands for it. A script
  that has it stands in single quotes, because a shell takes $NAME for its own between double ones."),
    ("repeat", "repeat N { STEPS }\n  `repeat 5 { send jump; until player/on_floor }`. The steps in it can be on lines of their own."),
    ("if", "\
if PATH [OP VALUE] { STEPS } [else { STEPS }] | while PATH [OP VALUE] [--max N] { STEPS }
  Steps that depend on the state. OP as in `until`, and with a * one match is enough. `else if` goes on, and
  `else` stands on the line of the `}`. `while` looks before each round, and fails when it still goes on after
  N of them (1000). What was there before in the script and is gone now fits nothing; `gone` and `there` ask
  for that.
    while boss/health > 0 --max 200 {
      if distance(player, boss) < 3 { press strike } else { hold forward }
      step 10
    }
  distance(A, B) stands for a path in every step that reads one, `--watch` too. A and B are names of entities,
  paths to a position, or [x, y, z]; with a * it is the nearest one: `state distance(player, enemy*)`. It goes
  from position to position, not from skin to skin. In a shell it needs quotes.
  A rule of the game belongs in its code, and a plan to play it in `Game::playtest`."),
    ("shot", "\
shot [FILE] [--view V] [--eye X,Y,Z --target X,Y,Z] [--size WxH] [--overlay NAME,..]
     [--around PATH | --crop X,Y,W,H] [--zoom N] [--fine N] [--pass NAME,..]
shot --frame NAME [--size close|medium|full|wide] [--thirds left|right] [--lens 35]
  Draws the present state and prints the path of the PNG, .x/shots/t<TICK>.png without a FILE. `shot before` is
  .x/shots/before.png, and a FILE with an ending or a folder is what it says, also for `film` and `sheet`. A view
  is a place to look from: `front`, `iso`, `top`, `all`, the name of an entity, `plan` for the rooms around the
  player from above without their ceilings (`plan:door` around another), or in a flat game a part of it,
  --view '{\"center\": [40, 8], \"height\": 20}', which shows a level well with `--size 1600x400`. An overlay
  draws on top what is else invisible, such as `physics` or `names`.
  A part of the picture is drawn anew as large as it is useful, or N times, and not blown up: `--around hero` is
  an entity with all that hangs on it, `--crop 400,200,320,180` a rectangle in the pixels of the whole picture, as
  `inspect` gives them in `rect`. Such a part has hardly any `occlusion`: judge that with `--size 2560x1440`.
  Behind the path is the size, and about how many tokens it costs to look at it.
  `--pass normal,lighting` shows what the picture is made of, and tells what is wrong with it: `help passes`.
  --fine 16 is for one picture to show, not to work with: the mean of 16 pictures of the same moment, up to 64,
  each a part of a pixel beside the others, so that no edge has steps. It takes 16 times as long, and goes well
  with `--size 3840x2160`. Only for games in space, and not with `--pass` or in a `sheet`.
  --frame finds a place from which a camera sees an entity well, with all that hangs on it, as it stands now: the
  front of it first, where nothing hides it and no wall is in the way. It prints the `camera` and `transform` of
  that place, for an entity of a scene; they give the same picture. A person is shown `close` with head and
  shoulders, `medium` from the waist, `full` as a whole (without --size) and `wide` in the surroundings. A thing
  without a head is always whole and only gets smaller. --thirds puts it on that third of the picture, and it looks
  into the rest. --lens is in millimetres (`describe camera`); without it they are 85, 50, 35 and 24, or less where
  there is no room. With --size 1920x1080 as a second one the picture has that shape, and the place is for it.
  `film` and `inspect` know --frame too. A film finds the place at its start, and stays there."),
    ("passes", "\
passes [FILE] [--view V] [--around PATH | --crop X,Y,W,H] [--size WxH]     all ten on one sheet
shot [FILE] --pass NAME ..     sheet VIEW,.. --pass NAME,NAME     only these
  What a picture is made of, and first in words what is wrong with it: the entity, its share, the fix. On a sheet
  each has the shape of `--size`, and is not larger.
    beauty       the picture itself
    albedo       colors without light. Told: darker than coal or brighter than snow
    normal       where surfaces face: +X red, +Y green, +Z blue. Told: a mesh that is inside out
    roughness    black is a mirror, white chalk. Told: everything alike
    metallic     white is metal
    lighting     all light that arrives, as on white. Told: a lamp that shines through a wall
    occlusion    how much of the light from everywhere arrives
    depth        near is white. Told: two surfaces in one plane, which flicker
    overdraw     how often a pixel is drawn. Told: 8 layers and more on a tenth of the picture
    wireframe    the triangles that are drawn
  Glass is in them as in the picture; what is told is about solid things. Particles, the sky, the lens and the
  interface are not in them. A shader of the game is, if it ends in `lit()` or `surface_exit` and does not change
  that color; if not, the answer names it. A flat game has only `beauty`. The first call compiles for a moment; a
  game that nobody asks pays nothing."),
    ("film", "\
film { STEPS } [FILE] [--around PATH | --whole] [--frames 12 | --every K | --at TICK,..] [--view V] [--overlay ..]
     [--clip [FILE.mp4]]     alone: agentengine film \"send attack; step 40\"
film --last 10s [FILE] ..     what has already happened
  What happens while the steps are played, as one strip of pictures, each with its tick and the time since the
  start: a blow, a jump, an effect, a door, a menu. One `shot` misses it. The moments are those with the most
  change between them; what shows nothing new is left out.
  It shows large what moves, or whom a moving camera follows. A clock or a health bar does not count.
    --around PATH      this entity, with all that hangs on it. --whole: all of the picture
    --frames N         so many pictures at most. --every K: one each K ticks. --at 1362,+8: these ticks, +8 is
                       8 after the start
    --clip             also a video of all of it, 60 pictures a second in at most 1280x720, without sound. A Mac
                       makes it by itself, another system needs `ffmpeg`. It is for a person, the strip for you
  --view, --eye with --target, --frame and --overlay are those of `shot`. The game goes on where the steps end.
  --last shows the last seconds of the running game without touching it, and tells what was pressed: a person who
  plays in the window says \"look at what just happened\". The game remembers at least 30 seconds, a very large one
  too. `--last 600` is in ticks. If somebody has changed the game meanwhile, the answer says when. A window stands
  still while the pictures are made, for some seconds.
  To film the same again, `back 5s` and play once more. `motion` measures what no picture shows.
  A game that was not made with `agentengine new` may not film itself. Then its pictures are at even distances and
  show all of it, a video has 30 a second, and there is no --last."),
    ("back", "\
back TIME
  Brings the running game back to where it was: `back 5s`, or `back 300` in ticks. It goes on from there, and what
  came after is gone; `save` before keeps it. For a state of your own choice there are `save` and `load`."),
    ("bot", "\
bot TIME [--skill beginner|average|good] [--seed N]
  A bot plays the running game on for so long, `bot 10s` or `bot 600` in ticks, and tells what happened. What a
  player would do says `Game::playtest`. As a step of a script it leads to a real fight, or shows one:
    film { bot 10s } --around hero
    while distance(player, boss) > 6 { bot 1s }; shot; repeat 5 { bot 2s; shot }
  It ends early when the game is won or lost. The same seed (1) in the same state plays the same, and another one
  another game. The next `bot` goes on with what it has learned. The keys are free after it.
  `watch` tells a whole game from its start, `playtest` looks for what is broken."),
    ("sheet", "\
sheet VIEW,VIEW,.. [FILE | --out FILE] [--around PATH | --crop X,Y,W,H] [--overlay NAME,..] [--pass NAME,..]
sheet A.png B.png .. [--out FILE]     as a command: pictures that exist, each with its name, without a game
  A pattern in quotes takes all that fit, such as those that a test has written with `play.shot(\"shots/a.png\")`:
  `agentengine sheet \"shots/*.png\"`. A name is looked for here and in .x/shots.
  Several views side by side in one picture, each with its name. `game+30` is 30 ticks later. `orbit` is the scene
  from four sides, and `orbit:hero` or `orbit --around hero` an entity. `--around` cuts it out of each other view.
  Without the game around them, which stays as it is:
    effect:NAME      an effect in 8 moments of its life; effect:NAME+30 is only the one after 30 ticks
    prefab:NAME      a prefab, and model:NAME a model from both sides
    material:NAME    a file of assets/materials on a ball, a box, a floor and a wall
  All are views of `shot` too. `describe assets` lists the names."),
    ("motion", "\
motion { STEPS } [--plot [FILE]] [--check] [--rate 144]     alone: agentengine motion \"hold right; step 90\"
  Single pictures hide a stutter. This plays the steps and looks at every picture that screens of 60 and of 144
  (--rate) pictures a second would show, also between two ticks. Use it after a change of the camera, of how
  something moves, or of an animation. Walk, turn and jump in the steps, at least a second each. They play in the
  game that runs and go on from where it is (`critic` starts games of its own). It tells, with
  the entity, the tick, the size, the reason and what to do (BAD, a note, or ok):
    camera     it trembles, leaps without a `step.cut`, or depends on how many pictures are drawn
    figures    what trembles, leaps, or turns at once
    feet       how far a foot slides while it stands, in each state of the animator; soles in or above the ground
    jump       its height, times and curve; whether it floats; how soon after the key it leaves the ground
    answer     ticks from a key, a stick or a command to the first change that can be seen
    pictures   which ones would come late at 60 and at 120 a second, and whether the step, the scene or the
               graphics card took the time. `run --release` first shows it as players have it
  Pixels are those of the size of the game. A shaking that fades, cuts and stairs are no faults. --plot draws the
  curves into a PNG, --json has all numbers, and with --check it fails when something is bad, late pictures aside:
  a line for tests/NAME.play. In a test of cargo: `play.motion(|play| ..)?.check()?`, see `describe Motion`."),
    ("trace", "\
trace { STEPS }                alone: agentengine trace \"press jump; step 30\"
trace --ticks 120..180         the same for ticks that have passed already, also when a person has played them
trace --last 5s
  For an input that does nothing, or something else than it should. For each key, stick, click and command it tells
  its way in a few lines, up to where that ends:
    space, tick 31: free -> jump -> asked for -> command jump
      refused: cooldown, 12 ticks left
  Taken by which widget, or free. The actions that have the key. Whether the game has asked for it in that tick.
  The commands that came of it. The first parts of the state that are others because of it, what it has touched and
  what was heard, and what is left of it at the end. Then the verdict, and what else explains it:
    eaten by PATH                 the interface has used it; `ui` shows what is open
    PATH is disabled              a click on a widget that cannot be used
    no action has this key        with the keys that there are
    the game never asked for ..   `Game::controls` has not come to it: a pause, an `if` before it, a misspelt name
    it was down already           a press is only the moment in which a key goes down
    .. is within the dead zone    a stick that was moved too little
    asked for it, sent no command     look in `Game::controls`
    refused: ..                   the game says why, with `step.refuse(\"jump\", \"cooldown, 12 ticks left\")`
    command sent, nothing changed     look in `Game::step`. Perhaps the same works some ticks later
    works after N ticks           1 is the tick that has seen it, which is as soon as possible
  What moves by itself is not in it: the same ticks are computed twice aside, with the input and without it, and
  `A -> B` is what differs. It follows each input for 60 to 120 ticks, also beyond the end of the steps. The game
  itself only plays the steps.
  An action pressed by its name goes past the interface, and it says so when a page would take the key of a player.
  Only the last 24 inputs are looked at. --json has everything. In a test of cargo: `play.trace(|play| ..)?`, see
  `describe Trace`."),
    ("playtest", "\
playtest [--time 30s] [--scene NAME] [--seed N] [--jobs N] [--check]
         [--won \"page == Won\"] [--lost RULE] [--deaths PATH] [--score PATH] [--progress PATH] [--limit 2m]
         [--games N] [--compare KEY=10,14 | --values] [--keep tests/win.replay]
  Bots play the game without a window, many times faster than a person. They need nothing from it: they press what
  it listens to, click its buttons, go back to a moment that promises something new, and go on from there. It tells
    findings      crashes, errors, ticks that never end or are slow, places and menus without a way out, falls
                  without an end, a game that cannot be won, commands without an effect, a state that grows
                  forever, runs that are not deterministic. Each with a script, .x/playtest/1-crash.play, as
                  short as possible: `agentengine run` it and look
    seen          what they never came to: things, scenes, pages, commands
    played        games of a beginner, an average and a good player: how often won, how long, deaths, score
    map           .x/playtest/map.png: where they were, where they died, where the findings are
    best game     .x/playtest/best.play: won, or who came farthest. `agentengine run` it and look
  What counts as won comes from `Game::playtest` (see `describe playtest`), from the options, a PATH of the state
  with OP and VALUE as for `until`, or is guessed from names. There a game can also tell a bot what to do.
  --games     only how hard it is: up to N games of each skill, which get most of the time. No looking for mistakes
  --compare   the same games with other values of a table of the game, such as tune.toml:foe/harm=10,14 (without
              the file if there is only one) or grades/hard.toml:harm=.., and whether it is more than luck
  --values    which numbers of the tables matter most for how hard it is
  --keep      write the best game that was won as a test: a recording, or a script with a name such as win.play
  --limit     game time after which a game is not won any more
  --jobs      bots at the same time. Without it half of the processor, so that others can work
  --no-pictures   or --no-gpu: no picture behind the map and none of a finding, so the graphics card stays closed
  --check     fail when there is a finding, for a script of your own before a release"),
    ("watch", "\
watch [--scene NAME] [--skill good|average|beginner] [--seed N] [--set PATH=VALUE] [--limit 5m]
      [--games N] [--time 30s] [--state FILE] [--won RULE] [--lost RULE] [--no-pictures]
  A bot plays one game, in seconds, and tells it line by line: who is hurt, falls or is beaten, what is taken,
  doors, waves, pages, what `step.log` says, no way on for some seconds, and the numbers of `Game::playtest`.
  Each line has its tick, the place, and which numbers have changed. Then
    play it again   .x/watch/SCENE-SKILL-SEED.play, a script for `run`. Beside it lies the same as a .replay
    worth a look    the ticks of deaths, hard hits, the end and the like, all in one picture
  The same seed is the same game again. What to do and what counts the game says in `Game::playtest`, see
  `describe playtest`: `bot.tell(\"the boss is awake\")` is a line of its own. Without a plan the bot looks
  around first.
  --games N   no diary, but how N such games end, for each scene, skill and value: `--scene crypt,halls
              --skill all --set choice/hero=mage,knight`. With where they die, and the seeds that are worth a diary
  --set       the state at the first tick, as with the step `set`
  --time      how long the bots may think: 30s for one game, and for --games what they need, 10m at most
  --limit     the longest game, in game time
  --no-pictures   or --no-gpu: only the ticks of what is worth a look, so the graphics card stays closed
  `playtest` looks for mistakes instead, and its `--compare` tells whether a value makes a difference."),
    ("press", "\
press KEY [--for N] | hold KEY | release KEY | axis NAME [VALUE] | click X Y [--button right] | type TEXT
input key NAME down|up | input button NAME down|up | input pointer X Y | input motion X Y | input wheel X Y |
input text TEXT
  What a player does. `press` holds the key for N ticks (1) and `click` for one, and these ticks pass here:
  `press jump; step 20` is 21 ticks. In a test of cargo `play.press(\"jump\")` lets none pass, only the `step`
  after it does. So write no script from a test by hand: `play.record(\"tests/way.replay\")?` keeps what was
  played. KEY is an action of the game or a key or button: `press jump`, `hold shift`, `press pad south`.
  `axis right 1` moves an axis until another VALUE from -1 to 1, or none, comes. What is held stays so in
  `until` and after `load`, and `restart` lets go. `input motion 40 0` moves the mouse 40 points to the right,
  which turns the camera of a `rig` in a game that has captured it. `controls` lists what this game uses,
  `describe keys` all names.
  Commands (`send`) are more exact; use these to test the input itself."),
    ("act", "\
ui [WIDGET] | act WIDGET ACTION [VALUE]
  `ui` shows the widgets as text with their paths, `ui menu` only those in `menu`.
  `act menu/start click`, `act settings/volume set 0.5`."),
    ("describe", "describe [NAME [PART]] [--all]\n  The commands and the state in a line for each part. NAME asks for a component, or for a type of the code, such
  as Step, Frame, World or Physics. `describe Step sound` tells every word about one part, `--all` about each. A
  word that is no type, such as `jump`, finds the parts with that name. While no game runs, as during the first
  build, it answers from the source of the engine, the pieces and the game. Also pages: `describe code` (rarer
  calls, as a program), `scenes`, `surfaces`, `assets`, `sheets`, `effects`, `keys`, `dials` and `playtest`."),
    ("save", "\
save [NAME] | load [NAME]
  The whole state in .x/saves/NAME.state (`quick` without a name), or in a file when NAME is a path."),
    ("tune", "\
tune [PATH]                opens a panel with sliders over the game, at an entity, a file or a value
tune PATH VALUE [--every | --only]     changes a value at once. Nothing is in a file yet
tune PATH --every | --only             whom it is for, if several entities get it from the same place
tune --list [PATH]         what can be changed, with limits and comments; without a PATH the dials and the files
tune --save [--every | --only]         writes each value to where it comes from, and tells file and line
tune --changes             what was changed, by a person too, and what is not saved. It also answers after the game
                           has ended (--json: as data, also in .x/tune/changes.json)
tune --undo [PATH], --redo, --compare (as before, and back), --forget (all), --close
  A PATH is hero/health/most, tune.toml/jump, effects/dust.toml/emitters/puff/rate, or a prefab for all of it.
  As a command, `tune` is for a person: a game without a window goes on in one, and it starts one if none runs.
  In a script it only opens the panel, and `ui tune` and `act tune/...` use it like any page.
  In the window F1 opens it, or both sticks of a gamepad. F2 gives it the keys, F4 shows how it was before.
  To ask a person: write the few values worth trying out into dials.toml, call `tune`, and read `tune --changes`:
      ask = \"Does the jump feel right?\"
      [[dial]]
      name = \"Jump height\"
      path = \"hero/jumper/height\"
      min = 1
      max = 6
  Values that only the code has are named with their line and how it would read. docs/Tuning.md has the rest."),
    ("player", "\
player [PATH VALUE]
  What belongs to the player and not to the state: `player preferences/music 0.5`, `player keys/jump [\"j\"]`,
  `player kept/level 3`, and null for what it was. The game finds what is kept when it starts, so `scenario
  start` comes after. In a window it is written into .x/saves/player.profile.json; without one it is forgotten
  at the end, unless the game runs with --player FILE. `describe profile` tells how a game uses it."),
    ("reload", "reload\n  Reads shaders, tables and scenes again. What has a mistake keeps its old contents, and the mistake is told."),
    ("stats", "\
stats [PICTURES] [--size WxH]
  How long the last ticks took, and each pass of a picture, in ms. It draws 8 pictures of this moment, or as many
  as you say, and tells the median and the worst: one alone is slower, as the card has rested. `stats 0` draws none
  and tells of the last one, as it does for a game in a window. `whole` is the time on the graphics card. Measure
  a build with `run --release`."),
    ("wait", "\
wait                      as a command: blocks until the call that was not done yet has ended, however long that
                          takes, and prints its whole answer, with its exit code. Let it run in the background, and
                          do something else. Nobody needs a loop. --timeout S says how far it is after that time
wait 0.5s                 as a step: lets real time pass, for a game that runs in a window
  run, restart, check, test, critic, playtest, replay, worktree and `record --again` can be not done yet, with exit
  code 6: during a first build, or on a busy computer. What they do goes on. Ctrl-C ends it."),
    ("turn", "\
turn [--long] -- COMMAND ..     run any command in the line of this computer, and pass its exit code on
turn                            who builds and tests now, and who waits
  Many builds at once slow each other down. In a turn all of them together have as many jobs and test threads as
  there are processors, and what is short stays fast. All commands of this program do so by themselves. Use it for
  cargo typed by hand: `agentengine turn -- cargo test -p NAME`.
  --long    for what takes minutes, such as `cargo test --workspace` or clippy. Two of them run at a time, in the
            order in which they came, and who waits says for whom. A process that is killed is not waited for
  --spare   for what nobody waits for: it begins at once, and only gets the processors that all others leave
  AGENTENGINE_TURNS=off ends all this for whoever sets it, AGENTENGINE_TURNS=FOLDER makes another line."),
    ("worktree", "\
worktree NAME [--branch B]      a git worktree in ../NAME, on the branch B or NAME. If there is none, also
                                not at `origin`, it begins at the commit of here. A NAME with a / is a path
worktree --remove NAME          remove ../NAME, or else the only one that is called so. The branch stays
  The new worktree begins with a copy of every `target`, so cargo compiles there only what is different. The copy
  takes a few seconds, and no space until something changes. Each one has a build folder of its own, so none waits
  for another. Submodules are filled from here, and files that cargo reads and git ignores come along: Cargo.lock,
  .cargo and rust-toolchain. Work that is not committed stays here.
  A file that says the same as here is as old as here, and all others are new. So what cargo would build again
  here, such as an edit that was taken back, it builds again there. What holds the path of this folder is left out
  and built again too: code that reads CARGO_MANIFEST_DIR, and build scripts that write a path. The answer names
  it.
  Before it makes anything it waits for a build that runs here. Until a program is built again there, the lines of
  its backtrace come from the objects of this folder. On a disk whose copies share no space, such as NTFS, the
  worktree is a plain one.
  --remove refuses while there is work that would be lost: files that are not committed, commits that are on no
  branch, and in submodules commits that are on no remote and in no other worktree. It says which. What git ignores
  goes with the folder."),
    ("call", "call VERB [name=value ..] | call VERB {name: value}\n  Any verb of the socket or of the game itself, with its arguments."),
];

/// The same page serves for words that belong together.
const ALIASES: &[(&str, &str)] = &[
    ("click", "press"),
    ("type", "press"),
    ("input", "press"),
    ("while", "if"),
    ("distance", "if"),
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
