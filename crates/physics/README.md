# agentengine-physics

Bodies, colliders, joints and characters in space and in the plane. They are components of a
[`World`](../world), and `Physics` is a part of the state of the game: it is saved, hashed and replayed
like the rest, and the same steps give the same bits.

```rust
use agentengine_core::{Vec2, Vec3};
use agentengine_physics::*;
use agentengine_world::{Transform, Transform2, World};

let (mut world, mut physics) = (World::new(), Physics::new());
// A collider without a body is scenery. Sizes are whole edges.
let floor = world.spawn("floor");
world.with(floor, Transform::at(Vec3::new(0., -0.5, 0.))).with(floor, Collider::cuboid(Vec3::new(40., 1., 40.)));
let crate_ = world.spawn("crate");
world.with(crate_, Transform::at(Vec3::new(4., 2., 0.))).with(crate_, Collider::cuboid(Vec3::ONE).on("prop"));
world.with(crate_, Body { mass: 20., ..Body::dynamic() });
let coin = world.spawn("coin");
world.with(coin, Transform::at(Vec3::new(2., 1., 0.))).with(coin, Collider::ball(0.4).sensor());
let player = world.spawn("player"); // Without a collider it gets a capsule 1.8 metres high.
world.with(player, Transform::at(Vec3::new(0., 1., 0.))).with(player, Character::default());
let lamp = world.spawn("lamp"); // It hangs from a point one metre above its middle.
world.with(lamp, Transform::at(Vec3::new(-4., 3., 0.))).with(lamp, Collider::ball(0.2)).with(lamp, Body::dynamic());
world.insert(lamp, Joint::to_world(JointKind::Ball).at(Vec3::UP));

let mut coins = 0;
for _ in 0..120 {
    let character = world.get_mut::<Character>(player).unwrap();
    character.walk = Vec3::new(3., 0., 0.); // Set `jump = 5.` to jump.
    physics.step(&mut world); // Once in each step of the game.
    coins += physics.entered(coin).filter(|touch| touch.b == player).count();
}
assert_eq!(coins, 1);
assert_eq!(world.get::<Character>(player).unwrap().ground, Some(floor));
assert_eq!(physics.problems(), []); // What could not be done, with a fix. Look here first.

let hit = physics.ray(Vec3::new(0., 5., 9.), Vec3::DOWN, 100., &Filter::all().without(player)).unwrap();
assert_eq!((hit.entity, hit.distance), (floor, 5.));
physics.hit(crate_, Vec3::new(0., 100., 0.)); // Works in the next step, as do `push`, `turn` and `explode`.
for line in physics.overlay(&Show::default()) {
    let _ = (line.from, line.to, line.color); // Give these to whatever draws lines.
}

// A flat game: the same names with a 2, Y up, angles in degrees. Here 100 units are a metre.
let (mut world, mut physics) = (World::new(), Physics2::with_unit(100.));
let ball = world.spawn("ball");
world.with(ball, Transform2::at(Vec2::new(0., 200.))).with(ball, Collider2::ball(30.)).with(ball, Body2::dynamic());
physics.step(&mut world);
```

| Component | What it does |
|---|---|
| `Body` | `dynamic()`, `kinematic()` or `fixed()`; velocity, mass or density, damping, locked axes |
| `Collider` | `cuboid`, `rect`, `ball`, `capsule`, `hull`, `line`, `model`, or any `Shape`: also cylinder, cone, mesh, heights, compound. `.sensor()`, `.one_way()`, `.on(layer)`, `.hitting(layers)` |
| `Joint` | Fixed, hinge, slider, ball, spring, rope; limits, motors, a strength at which it breaks |
| `Character` | Walks, jumps, crouches, slopes, steps, corners, lifts, a pull of its own; pushes bodies |

- Questions: `ray`, `ray_all`, `cast`, `overlap`, `closest`. Contacts: `events`, `entered`, `left`, `contacts`,
  `touching`. Also `is_asleep`, `mass`, `joint_position`, `joint_force`, and `wall` for sound. For ways around things: `scenery` with `surface`
  is what stands still, `moving` what does not. In the plane: `scenery2`, `block2`, `moving2`.
- `types(&mut types)` registers the components. Agents read `physics/counts`, `physics/contacts`,
  `physics/problems` and `physics/bodies/<name>`, and write `physics/gravity`.

## Rules

- The components decide. What the game or an agent changes between two steps counts: a place, a velocity, a
  mass, a shape. Then the step writes places and velocities back. `sync` takes changes over without a step, for
  a question about something that was just made.
- A collider attached below a body belongs to it, however deep. A body stays where it is in the world when an
  entity above it moves. The scale counts for shapes. A round shape takes the largest one.
- `Physics` is all that is needed to go on in the same way, so save it with the world. A save of another
  version of the format starts again from the components, with a note. Threads do not change the results.
- Events are sorted: first what ended, then what began, by entity.

## What goes wrong

- **Units.** In pixels use `Physics2::with_unit` and `Character2::with_unit`, or everything floats and sinks.
  `Vec2::UP` is up on a screen: here up is `Vec2::new(0., 1.)`. Sizes and places go up to 10,000,000.
- **Mass** is 1 kg unless given. Something 100 times heavier on top of something light sinks in a little, 1,000 times heavier squeezes it out.
- **Moving scenery** by its transform carries nobody. Give it `Body::kinematic()` and a velocity or a place in each step.
- **Hollow shapes** (mesh, heights, line) are for scenery, bodies need a hull. Cut up triangles as long as a kilometre.
- **Speed.** Scenery stops fast bodies. Other bodies only do with `continuous`, and 400 metres per second is the
  most: use `ray` for bullets. Characters never go through.
- **A ray** hits what it starts in: leave out who asks. A layer has to be wanted by both sides.
- **A pile on steep ground** can creep for a long time, and one body that moves keeps awake all that it touches.

## How fast

Milliseconds on an Apple M5 Pro with one thread, from `cargo run --release -p agentengine-physics --example physics_times`:
| | |
|---|---|
| 1,000 / 5,000 active boxes in a heap | 1.0 / 6.9 (3.0 with the feature `threads`) |
| 5,000 boxes in a settled pile, asleep / kept awake | 0.24 / 6.8 |
| 100 characters on a floor / on hills | 0.7 / 2.8 |
| 10,000 rays into the pile | 2.5 |
| Hash / save / load of the pile | 7 / 41 / 35, 9.4 MB |

The features `space` and `flat` build one dimension each. Test with `cargo test -p agentengine-physics`.
