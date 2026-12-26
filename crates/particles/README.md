# agentengine-particles

Particle effects as data, simulated on the graphics card, drawn inside a scene or a flat game.
A tick always gives the same picture, whether the game was played until there or jumped to it.

```rust
use agentengine_core::{Result, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_particles::{Emitter, Particles, play, sweep};
use agentengine_render::{Renderer, Scene, View};
use agentengine_world::{Transform, World};

/// The state: which effect runs where, and since when. It never needs a graphics card.
fn step(world: &mut World, tick: u64) {
    if tick == 0 {
        let torch = world.spawn("torch");
        world.insert(torch, Transform::at(Vec3::new(0., 1., 0.)));
        world.insert(torch, Emitter::new("fire", tick).scale(0.5));
    }
    if tick == 90 {
        // Once, at a place. `sweep` takes the entity away when it was asked to live long enough.
        play(world, "explosion", Vec3::new(4., 0., 0.), tick);
    }
    sweep(world, tick);
}
/// Once, while loading.
fn load(gpu: &Gpu, renderer: &Renderer) -> Result<Particles> {
    let mut particles = Particles::new(gpu, 60)?;
    particles.set_halves(true);
    particles.for_scene(gpu, renderer, 4)?; // `for_light` with a tone, `for_air` with air, `for_focus` with a focus.
    let geyser = "[emitters.water]\nrate = 300\nspeed = [6, 8]\nspread = 5\ngravity = 9.8\nlifetime = 1.5";
    if let Err(mistakes) = particles.read("geyser", "effects/geyser.toml", geyser) {
        mistakes.iter().for_each(|mistake| eprintln!("{mistake}"));
    }
    particles.finish_loading();
    Ok(particles)
}
fn picture(
    gpu: &Gpu, renderer: &mut Renderer, graph: &mut Graph, scene: &Scene, view: &View,
    particles: &mut Particles, world: &World, tick: u64, weight: f32,
) -> Result<()> {
    particles.follow(world, tick);
    particles.set_weight(weight);
    renderer.record_with(gpu, graph, scene, view, particles)?;
    graph.submit(gpu)?;
    Ok(())
}
```

## Effects

Names that work at once: `fire`, `smoke`, `sparks`, `explosion`, `dust`, `rain`, `snow`, `magic`, `muzzle_flash`, `blood`,
`splash`, `leaves`, `confetti`, `healing`, `exhaust`, `waterfall_mist`. `source("fire")` is the file of one, to copy and
change. Every key is explained at [`Effect`] and [`Source`], and `describe` of `agentengine-reflect` lists them.
A number can be `0.5`, a range `[0.2, 0.5]` or a curve over life `[[0, 1], [1, 0]]`.

- `read` or `add` with a known name is the hot reload. Emitters go on as if the new file had always been there. A file
  with mistakes changes nothing.
- `Emitter` has `restart`, `stop`, `burst`, `floor` for the height of the ground, and `layer` between those of a flat
  world. Each entity needs its own `seed` to look different: `play` chooses one.
- Look at an effect: `cargo run -p agentengine-particles --example sheets -- FOLDER fire my/geyser.toml` draws eight
  pictures from birth to death, and prints what `report` says.
- `report(gpu)` counts living, spawned, aged and killed particles of each emitter, with their box, the part of the
  picture that they cover, their overdraw, and a `warning` when something cannot be seen. It waits for the card.
- Flat games: entities with a `transform2`. `prepare_flat` comes before the pass, `draw_flat` for each item in it.

## Invariants

- The state of a particle depends only on the effect, the seed, the tick and the way of its entity. After `seek` that way
  is the present place. Only `collide.depth` breaks this, because it asks the last picture.
- One tick is one step on the card. `follow` costs no work there: `update`, or the next picture, catches up.
- The box of an emitter holds all its particles, so what lies outside of the picture costs no drawing.
- `lit` particles get the light of every lamp of the scene, and the shadows of lamps with `Node::casts`, with one
  look at the map per pixel. A `Spot { shadow: true }` without `Node::casts` lights them without its shadow.
- Particles live on when their entity goes or its emitter is off, and their memory is free after the last one.
- Everything blends in the encoded colours of the scene. Emitters with `shadow` darken it, see [Shadows](Shadows.md).
- After `finish_loading` nothing compiles a shader. A number of samples that was not prepared is a fault.

## Speed

`cargo run --release -p agentengine-particles --example particle_times`, on an Apple M5 Pro at 1920x1080 with 4 samples,
with other work on the computer. The particles are 3 to 5 pixels large, with swirls and a collision plane.

| particles | blend | one step | order | draw | processor |
|---|---|---|---|---|---|
| 100,000 | add | 0.37 ms | 0.55 ms | 1.19 ms | 0.32 ms |
| 1,000,000 | alpha, sorted | 0.48 ms | 0.85 ms | 5.19 ms | 0.36 ms |
| 41,277 | 100 of the library | 0.07 ms | 0.15 ms | 1.25 ms | 1.06 ms |

What takes time in a fight is smoke: large, soft and many layers deep. `set_halves(true)` draws such emitters with half
the pixels each way where that saves time, and all that is sharp in full. It is off at first, because the picture is not
the same bit for bit: colours are 0.13 of 255 steps apart on average, and 0.003% of them more than 8. In `--example fight`,
with 20 fires, 40 smokes and 10 explosions, 4.58 ms become 2.11 (4 samples) and 2.67 become 1.36 (1 sample).
`lit` costs per pixel and lamp: each layer over the whole picture takes 0.01 ms for every lamp that reaches it, 0.014 ms
with a shadow. A hundred layers under 33 lamps are 37 ms, so give smoke few large particles, or leave it unlit.

## Test

`cargo test -p agentengine-particles` draws without a window. The shaders are in `shaders`, put together by `layout.rs`.
