# Which lines does almost every flat game need?

<!-- world: flat -->
<!-- words: ten things, basics, first steps, begin, beginner, getting started, quick start, tutorial, cheat sheet, example, my first game, how do I start, Update, Start, _ready, _process, 2D -->

A foe that hunts, a key, a hit, chance and time, a sign, lost, the next level, and what is kept. Each line stands at its
place in `src/state.rs`, and most other things are written like one of these.

```toml
# In `assets/prefabs/bat.toml`:
bat = { speed = 1.5 }                       # Its own component, see the code.
shape2 = { form.circle.radius = 0.35, fill = "#7b4fd0", layer = 1 }
# In `assets/scenes/main.toml`:
[entities.bat]                              # A list of places makes bat-1 and bat-2.
prefab = "bat"
at = [[10, 3.5], [30, 5]]
[entities.flag]                             # A sensor stops nobody, and tells who comes and goes.
at = [13.5, 3.5]
shape2 = { form.rect.size = [0.2, 3], fill = "#ffd257" }
collider2 = { shape.box.size = [0.5, 3], sensor = true }
```

```rust
// At the end of `src/state.rs`:
/// Flies to the player. What one thing knows is a component, what the game knows is a field of `State`.
#[derive(Clone, Reflect, Component)]
pub struct Bat {
    /// In tiles per second.
    pub speed: f64,
}
// In `types`:
types.add::<Bat>();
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
/// Throw a crate up.
Throw,
// In `step`, with the other commands:
Command::Throw => {
    let at = self.world.find("player").and_then(|player| self.world.get::<Transform2>(player)).map(|it| it.position);
    let at = at.unwrap_or_default() + Vec2::new(0., 1.5);
    // The prefab, a name or "", and a place or anything that a scene can say.
    if let Some(new) = step.spawn(&mut self.world, "crate", "", at) {
        self.world.get_mut::<Body2>(new).expect("the prefab has one").velocity = Vec2::new(5., 12.);
    }
}
// In `step`, after the physics:
let Some(player) = self.world.find("player") else { return }; // By its name in the scene.
let here = self.world.get::<Transform2>(player).expect("the scene gives it").position;
let mut hit = None;
self.world.each::<(&mut Transform2, &Bat)>(|bat, (place, it)| {
    place.position = place.position.move_toward(here, it.speed * step.seconds);
    hit = hit.or((place.position.distance_to(here) < 0.8).then_some(bat));
});
self.safe = self.safe.saturating_sub(1);
if let Some(bat) = hit.filter(|_| self.safe == 0) {
    (self.lives, self.safe) = (self.lives - 1, 60);
    self.world.despawn(bat);
    step.sound("hurt", here);
    step.effect(&mut self.world, "sparks", here);
    step.shake(&mut self.world, 0.4, here);
}
if step.tick.0.is_multiple_of(300) {
    let x = self.random.range(5., 38.); // Every five seconds, somewhere.
    step.spawn(&mut self.world, "bat", "", vec2(x, 14.));
}
let arrived = self.physics.entered(self.world.find("flag").unwrap_or(player)).any(|touch| touch.b == player);
if self.lives == 0 || arrived {
    self.best = self.best.max(self.taken);
    step.keep("best", self.best); // For the player, in no saved game.
    let mut world = step.start(0, None).world();
    // Or "two", for `assets/scenes/two.toml`. What is not in `world` stays.
    if step.load_scene(&mut world, "main") {
        (self.world, self.physics) = (world, Physics2::new());
        (self.lives, self.taken) = (if arrived { self.lives } else { 3 }, 0);
        step.cut_all(); // The camera jumps there too.
    }
}
// In `ui`:
ui.anchor(Anchor::TopRight).id("lives").panel(|ui| ui.heading(format!("Lives {}   Best {}", self.lives, self.best)));
```

```sh
agentengine run "press x; step 12; shot; hold d; until lives == 2 --max 200; until best > 0 --max 300; step 2; expect taken == 0; expect lives == 2"
```
