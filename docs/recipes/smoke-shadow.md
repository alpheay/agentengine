# How does smoke cast a shadow?

<!-- world: space -->
<!-- words: smoke shadow, particle shadow, particles cast shadows, translucent shadow, transparent shadow, volumetric shadow, self shadowing, ParticleSystem cast shadows, cast_shadow, dust cloud, leaves, steam, plume, chimney -->

`shadow = 0.7` in an emitter of an effect: what its particles hide of the light is missing behind them, before the sun and
before every lamp with `shadow = true`. The effects of the engine have none, so copy one: `agentengine describe smoke`
prints its file.

```toml
# In `assets/effects/plume.toml`:
warm_up = 5

[emitters.smoke]
rate = 14
shape = { disc = { radius = 0.25 } }
spread = 7
lifetime = [4, 5.5]
speed = [0.9, 1.3]
size = { value = [1.3, 1.8], over_life = [[0, 0.35], [0.4, 1], [1, 1.75]] }
color = ["#a5a29e", "#7e7b79"]
alpha = { value = 0.68, over_life = [[0, 0], [0.08, 1], [0.45, 0.7], [1, 0]] }
angle = [0, 360]
gravity = -0.55
texture = "smoke"
lit = true          # Then it is also darker on the side away from the light.
shadow = 0.7        # 1 for thick smoke, less for dust. Leave it out for what shines.
```

```toml
[entities.chimney]
at = [2, 0, 2]
emitter.effect = "plume"
```

The shadow is soft and shows no grain, however thin the smoke is. It costs 0.1 to 0.3 ms for all smoke before the sun or
in the light of a lamp, and the maps of the lamps stay as they are. Fire and sparks shine and need none, but the smoke
over a fire does: `shadow` belongs to one emitter and not to the whole effect. In a flat game it does nothing.

```sh
agentengine run "step 60; expect world/chimney/emitter/effect == plume; shot"
```
