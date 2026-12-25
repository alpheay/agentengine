# Ember

![Ember](picture.jpg)

Six waves of husks come out of the gates of a yard at night, and you keep them from the great fire with a caster that
jams when it gets too hot. A 3D game over the shoulder, made by an agent with nothing but the documentation of the
engine. Begin with [`src/state.rs`](src/state.rs), the state and the order of a tick.

```sh
cargo run                                                     # play: WASD, mouse, Space, Shift dashes, or a gamepad
agentengine run "act title/begin click; step 700; shot"       # look, in this folder
agentengine test                                              # the numbers of the fight, and tests/moves.play
```

What to look up here:

- A camera behind the player: the `View` of the engine, which here stays out of walls and shakes
  ([`src/keeper.rs`](src/keeper.rs), [`src/show.rs`](src/show.rs)).
- Foes that find their way, wind up before they strike, throw, and give way to each other ([`src/foes.rs`](src/foes.rs)).
- Shots, blasts, barrels, loose stones, and what a hit looks and sounds like ([`src/fight.rs`](src/fight.rs)).
- A yard from [scenes](assets/scenes) and [prefabs](assets/prefabs): lamps with shadows, bumpy walls, fire and smoke.
- An animated person that holds something in its hand, and changes color with what it is.
- A bot that plays the whole game, so that every wave can be tried without a player ([`src/bot.rs`](src/bot.rs)).
- Models, textures and music that a program makes: `python3 art/make.py`.
