# How do I find out why my game is slow?

<!-- words: slow, runs slowly, slow game, fps, frame rate, framerate, performance, profiler, Profiler, lag, stutter, optimise, optimize, optimization, draw calls, batching, frame time, stat unit, monitor, ms, speed, GPU, CPU, too many objects -->

First ask whether it is the step or the picture. `stats 30` draws this moment thirty times and prints how long each pass
of the picture took and how many triangles and draw calls it has; `last .. ticks` is the time of your `step`.

```sh
agentengine run "step 300" --release
agentengine stats 30
agentengine motion "hold w; step 120"
agentengine critic --release
```

Measure with `--release`, because a build for work is several times slower in the step. `motion` names the pictures that
came too late and who was to blame, `critic` says why ticks and pictures take long.

- **The step** is slow: a loop over all with a loop over all inside. Ask the physics instead, with `overlap` or `ray`.
  Many bodies that never rest cost too: `can_sleep` is on unless you took it off, and scenery needs no `body`.
- **`shadow`** is high: `shadow = false` for the material of small and far things, and for lamps, which need six times
  the work of a spotlight.
- **Many draw calls**: a hundred things alike should be one `scatter`, or share a prefab, a model and a material.
- **`solid`** is high: too many triangles in models, or `lens` and `reflection` switched on. `agentengine describe sky` tells
  what each effect costs, and the settings page lets a player choose the `Preference::Quality`.
- **A stutter now and then**: something is loaded in that tick. Prefabs that the scene names are ready, so name in a scene
  what is spawned later.

A game that stands still in the window takes no time from the computer; numbers of a window on a screen of 60 pictures a
second never go below its rhythm, so ask `stats`.
