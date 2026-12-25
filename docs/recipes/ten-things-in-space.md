# Which lines does almost every game in space need?

<!-- world: space -->
<!-- words: ten things, basics, first steps, begin, beginner, getting started, quick start, tutorial, cheat sheet, example, my first game, how do I start, Update, Start, _ready, _process, 3D -->

A foe that hunts, a key, a hit, chance and time, a sign, lost, the next level, and what is kept. Each line stands at its
place in `src/state.rs`, and most other things are written like one of these.

```toml
# In `assets/prefabs/ghost.toml`:
ghost = { speed = 1.5 }                     # Its own component, see the code.
mesh.ball.radius = 0.4
material = { color = "#7b4fd0", emission = "#7b4fd0", energy = 0.6 }
# In `assets/scenes/main.toml`:
[entities.ghost]                            # A list of places makes ghost-1 and ghost-2.
prefab = "ghost"
at = [[0, 1.2, -2], [9, 1.2, 0]]
[entities.gate]                             # A sensor stops nobody, and tells who comes and goes.
at = [0, 1.5, -4]
mesh.box.size = [3, 3, 0.1]
material.color = "#ffd257"
collider = { shape.box.size = [3, 3, 0.5], sensor = true }
```

```rust
// At the end of `src/state.rs`:
/// Flies to the player. What one thing knows is a component, what the game knows is a field of `State`.
#[derive(Clone, Reflect, Component)]
pub struct Ghost {
    /// In metres per second.
    pub speed: f64,
}
// In `types`:
types.add::<Ghost>();
// In `struct State`:
pub lives: u32,
/// Ticks until the next hit counts.
pub safe: u32,
pub random: Random,
pub best: u32,
// In `Ok(Self { .. })` of `new`:
lives: 3, safe: 0, random: start.random.clone(), best: start.kept("best").unwrap_or(0),
// In `settings`:
settings.bindings.action("throw", ["x", "mouse left", "pad west"]);
// In `controls`:
if input.pressed("throw") {
    send.push(Command::Throw);
}
// In `enum Command`:
/// Throw a crate where the camera looks.
Throw,
// In `step`, with the other commands:
Command::Throw => {
    let ahead = View::of(&self.world).along(Vec2::new(0., 1.));
    let at = self.world.find("player").map(|player| self.world.global(player).origin).unwrap_or_default();
    // The prefab, a name or "", and a place or anything that a scene can say.
    if let Some(new) = step.spawn(&mut self.world, "crate", "", at + ahead * 1.2 + Vec3::UP * 1.5) {
        self.world.get_mut::<Body>(new).expect("the prefab has one").velocity = ahead * 9. + Vec3::UP * 4.;
    }
}
// In `step`, after the physics:
let Some(player) = self.world.find("player") else { return }; // By its name in the scene.
let here = self.world.global(player).origin + Vec3::UP;
let mut hit = None;
self.world.each::<(&mut Transform, &Ghost)>(|ghost, (place, it)| {
    place.position = place.position.move_toward(here, it.speed * step.seconds);
    hit = hit.or((place.position.distance_to(here) < 0.9).then_some(ghost));
});
self.safe = self.safe.saturating_sub(1);
if let Some(ghost) = hit.filter(|_| self.safe == 0) {
    (self.lives, self.safe) = (self.lives - 1, 60);
    self.world.despawn(ghost);
    step.sound("hurt", here);
    step.effect(&mut self.world, "sparks", here);
    step.shake(&mut self.world, 0.4, here);
}
if step.tick.0.is_multiple_of(300) {
    let x = self.random.range(-9., 9.); // Every five seconds, somewhere.
    step.spawn(&mut self.world, "ghost", "", vec3(x, 1.2, -12.));
}
let arrived = self.physics.entered(self.world.find("gate").unwrap_or(player)).any(|touch| touch.b == player);
if self.lives == 0 || arrived {
    self.best = self.best.max(self.taken);
    step.keep("best", self.best); // For the player, in no saved game.
    let mut world = step.start(0, None).world();
    // Or "two", for `assets/scenes/two.toml`. What is not in `world` stays.
    if step.load_scene(&mut world, "main") {
        (self.world, self.physics, self.navigation) = (world, Physics::new(), Navigation::default());
        (self.lives, self.taken) = (if arrived { self.lives } else { 3 }, 0);
        step.cut_all(); // The camera jumps there too.
    }
}
// In `ui`:
ui.anchor(Anchor::TopRight).id("lives").panel(|ui| ui.heading(format!("Lives {}   Best {}", self.lives, self.best)));
```

```sh
agentengine run "press x; step 12; shot; hold w; until lives == 2 --max 200; until best > 0 --max 300; step 2; expect taken == 0; expect lives == 2"
```
