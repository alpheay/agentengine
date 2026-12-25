# Let bots play it

`agentengine playtest` lets bots play a game for half a minute. That is some hours of play or more, because they need
no window and no pictures. They look for what is broken, and tell how hard the game is.

```text
$ agentengine playtest
Pit: 9 bots have played 13 h 44 min of it in 25 s, 2,008 times as fast as a person

1 finding
  no way out        there is no way out of a place at 25.4, 1.5, 2.3 wide
                    tried 24 times, 16 s each: jump, right
                    agentengine run .x/playtest/1-no-way-out.play
                    .x/playtest/1-no-way-out.png

Seen
  11,893 situations, 589 places of `player`, from 765 states a second; nothing new in the last 0 % of the moves

Played to win, 0:42 at most: 55 games, 7.6 a second
               games     won    lost   time to win    deaths     score       way
  beginner        18    28 %     0 %          0:19       0.0       4.6      82 %
  average         18    61 %     0 %          0:22       0.0       5.6      93 %
  good            19    95 %     0 %          0:11       0.0       5.9      99 %
```

This is a new flat game with a hole in its ground that is too deep to jump out of. The game tells the bots only when
it is won. They read what it listens to, press that, click its buttons, and find by themselves whom they move.

## What it finds

- **Crashes, errors, and ticks that never end.** Each has a script that was made as short as possible. Give it to
  `agentengine run` to see the same again. A crash also leaves the state right before it.
- **Dead ends.** A place or a menu that nobody gets out of, a fall without an end, a thing that is needed and that no
  way leads to. A bot goes there again and tries for a while before it is told.
- **A state that grows forever, runs that are not deterministic, slow ticks.**
- **What nobody came to**: things of the scene, scenes, pages, commands without an effect. These are notes and no
  findings, because half a minute may not have been enough: `--time 2m`.

`map.png` shows where the bots were (blue), where they died (red) and where the findings are:

![A level with red dots at its spikes and in its two gaps](playtest.jpg)

`--check` fails when there is a finding, for a script of your own. `--json` has everything, for a program. A game that
passes is not proven to be good: bots do not see a picture that is wrong, and do not know what is fun.

## Tell them what counts

Without a word the bots guess from names such as `won`, `score` or `deaths`, and say what they have guessed. Some
lines in the game are better. New games have them.

```rust,ignore
impl Game for State {
    fn playtest(&self, bot: &mut Bot) {
        bot.won(self.page == Page::Won);
        bot.deaths(self.deaths);         // The game goes on after these. After `bot.lost(..)` it does not.
        bot.progress(self.level);        // The bots prefer what brings this up. There is `score` too.
        bot.value("coins", self.coins);  // Only for the table.
    }
}
```

Or on the command line, with the paths that `state` shows: `--won "page == Won" --deaths deaths --progress level`.

## Tell them what to do

Without a plan the bots learn from those who have explored the game. In a level that is walked through this works
well. In a fight it does not, so tell them what a player would do. This is from
[yard.rs](../crates/game/examples/yard.rs), a small game that is seen from above: walk to the nearest foe, around the
walls, and strike when it is near. While it swings and the own strike is not ready, step back.

```rust
use agentengine_game::{Bot, nav::Grid, prelude::*};

#[derive(Clone, Reflect, Component)]
struct Foe {
    /// Ticks until its blow falls, while it swings.
    blow: Option<u32>,
}
struct Yard {
    world: World,
    grid: Grid,
    health: f64,
    /// Ticks until the next strike.
    rest: u32,
}

impl Yard {
    // In the game this one is in `impl Game for Yard`.
    fn playtest(&self, bot: &mut Bot) {
        bot.won(self.world.first::<Foe>().is_none());
        bot.lost(self.health <= 0.);
        bot.value("health", self.health);
        let Some((entity, foe)) = bot.nearest::<Foe>(&self.world) else { return };
        if bot.distance(foe) < 1.5 {
            bot.press("strike");
        }
        let swings = self.world.get::<Foe>(entity).is_some_and(|foe| foe.blow.is_some());
        // Looking for a way costs time, so only when somebody is about to act.
        bot.plan(|bot| {
            let Some(at) = bot.at() else { return };
            if swings && self.rest > 0 {
                bot.go(at + (at - foe));
            } else {
                bot.follow(self.way(Vec2::new(at.x, at.y), Vec2::new(foe.x, foe.y)));
            }
        });
    }

    /// The corners of the way around the walls.
    fn way(&self, from: Vec2, to: Vec2) -> Vec<Vec2> {
        let cells = self.grid.path(self.grid.cell_at(from), self.grid.cell_at(to)).unwrap_or_default();
        self.grid.smooth(&cells).into_iter().map(|cell| self.grid.center(cell)).collect()
    }
}
```

In space the scene has a mesh to walk on: `self.navigation.mesh.path_near(at, to)?.points()` is what `follow` takes. It
ends as close to the goal as one can get, so that may be the middle of a fire.

| | |
|---|---|
| `go(place)`, `follow(way)` | Be there. The bot finds out which keys bring it nearer |
| `aim(place)` | The pointer goes there, or the view turns there. Bots aim beside, each as well as it can |
| `press("strike")`, `push("right", 1)` | A key or an action, and an axis, for as long as it is said |
| `click("menu/start")` | A button, by its path as `ui` shows it |
| `wait()` | Nothing, for example while it is the turn of somebody else |

A plan says what is to be done now, and not how well. Bots are late, press something else by mistake and aim beside: a
beginner answers after 14 ticks, a good player after 4. All of them know that and begin earlier: the plan is asked for
the moment in which the hands follow. So the plan of a good player is enough for all three.
`agentengine describe Bot` has all functions.

## Watch one game

`playtest` tells what is broken and how hard it is. How a level goes, one bot tells that plays it once. This is the first
level of `agentengine new NAME --start platformer`, after 3 s:

```text
$ agentengine watch --scene one
one, a bot that is `good`, seed 1: won in 0:37

    tick   time  place        what                                   numbers
       0   0:00  2.5, 3.0     begins                                 stars 0, score 0, deaths 0, progress 2.5
     121   0:02  16.8, 4.7    score 0 -> 4                           progress 20.8
     449   0:07  52.3, 3.7    level.slime-1 is beaten                progress 52.3
     655   0:11  68.8, 4.2    hurt by 20                             progress 68.8
     825   0:14  80.7, 3.0    level.flag-1/respawn/on no -> yes      progress 80.7
     ..
    2193   0:37  186.6, 3.0   menus/page game -> end; won            progress 187

Play it again  agentengine run --scene one .x/watch/one-good-1.play
Worth a look   ticks 449, 655, 825, 1436, 1546, 2193
               .x/watch/one-good-1.png
```

The picture shows these ticks side by side, as `film --whole --at` does. The same seed is the same game again, `--skill beginner` plays worse. What a
line tells comes from `Game::playtest`, from what the game writes with `step.log`, and from the state: health, doors,
pages, things that come and go, a player who comes no further. What else counts the game says itself:

```rust,ignore
if self.boss.is_awake() {
    bot.tell("the boss is awake"); // One line, for as long as it goes on to say so.
}
```

`--games 4` tells no diary, but how so many games end, for each scene, skill and value that is named. It says which games
the time was not enough for, and which value makes no difference:

```sh
agentengine watch --scene crypt,throne --skill all --set choice/hero=knight,mage --games 4 --time 3m
```

For something late in the game, go there once and keep it: `run "..; save .x/late.state"`, then `watch --state
.x/late.state`. Without a plan (see above) the bot looks around first, which takes longer and may not lead to the end.

### Let a bot play in a script

`bot 10s` is a step: the same bot plays the running game on from where it is, and tells in a few lines what happened. So a
picture of a real fight needs no script that fights:

```sh
agentengine run --scene arena "bot 20s; film { bot 5s } fight.png"
agentengine do "while distance(hero, king) > 8 --max 60 { bot 1s }; repeat 4 { bot 2s; shot }"
```

It stops when the game is won or lost, `--skill beginner` and `--seed 2` play another game, and the same seed from the
same state plays the same one. The keys are free again afterwards, and the settings of the player are as they were. `try
"bot 30s"` puts all of it back.

### By hand

To try one thing by hand a script can look before it acts, and `distance(A, B)` stands where a path does. This one runs
to the first slime, and jumps where a wall is in the way:

```sh
agentengine run --scene one '
axis right 1; step 10
while distance(level.hero, level.slime-1) > 4 --max 400 {
  if world/level.hero/platformer/doing = push { press jump --for 16 }
  step 4
}'
```

## How hard is it

```text
$ agentengine playtest --example yard
               games     won    lost   time to win    deaths      health
  beginner      1721    92 %     8 %          0:10       0.1        49.9
  average       1721    96 %     4 %          0:09       0.0        41.7
  good          1721    98 %     2 %          0:07       0.0        56.3
  most die at 1.0, 4.2 (55 %), 4.6, 4.3 (19 %), 5.3, 0.7 (14 %), 2.5, 2.0 (5 %)
```

In 30 s only half of the time is left for these games, and a long one is cut. `--games 4 --time 3m` asks only how hard it
is: up to four games of each skill get nearly all of it.

`--compare` plays the same games with other values of a table of the game, also of one in a folder of its own, such as
`grades/hard.toml:harm=1,1.4`, and says whether the difference is more than luck:

```text
$ agentengine playtest --example yard --compare foe/harm=14,25
  25 is harder than 14: 89 % instead of 96 %
    on average, and more than by luck: seconds 9.7 instead of 9.3
```

`--values` changes each number of the tables, less and more, and puts those first that matter most:

```text
$ agentengine playtest --example yard --values
                                               value                 won         time to win            deaths
  hero/rest                                 24 18 32         94% 94% 76%      0:10 0:09 0:11       0.1 0.1 0.2
  foe/wind                                  34 25 46         94% 81% 96%      0:10 0:10 0:10       0.1 0.2 0.0
  hero/reach                             1.5 1.125 2         94% 84% 94%      0:10 0:11 0:09       0.1 0.2 0.1
  foe/harm                            14 10.5 18.667         94% 95% 88%      0:10 0:10 0:10       0.1 0.1 0.1
```

Take these numbers to compare one setting with another, and not as those of people. Whether a jump feels too hard, a
person has to say. Two more things to know:

- `way` tells how much of the shortest way to the end they came, that somebody has found. In a long level with narrow
  jumps the bots may not win in the time that they have, and then this says more than `won`.
- Without a plan the result depends on the way that was found, and is a little different each time. To compare two
  values is still fair, since both get the same way and the same games.

## How it works

The state of a game can be copied and goes on in the same way each time. So a bot does not begin anew: it goes back to
a moment that promises something, tries some moves from there, and keeps what is new. New is another place, another
page or scene, and another value of a component that seldom changes, such as a door that is open. Each such moment
knows how it was reached, and that is the script of a finding.

Three things follow for the game. All that matters has to be in the state. Chance has to come from a `Random` in it.
And a `step` has to be fast, since bots make thousands of them.

| Apple M5 Pro, 9 bots beside other builds, dev build | Times as fast as a person |
|---|---|
| A new flat game; `yard` | 2,000 to 4,400; 4,000 to 5,400 |
| [Lantern](../games/lantern), a platformer | 700 to 1,500 |
| [Skirmish](../games/skirmish), a board with cards | 450 |
| [Ember](../games/ember), a fight in space with physics and 20 foes | 80 to 150 |

Half of the processor is left to others. `--jobs 4` leaves more. A stack overflow or a lack of memory ends the
program, and then there is no script.
