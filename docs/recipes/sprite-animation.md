# How do I show a picture that moves, from a sprite sheet?

<!-- world: flat -->
<!-- words: sprite, sprite sheet, spritesheet, sprite animation, AnimatedSprite2D, SpriteFrames, SpriteRenderer, Animator, flipbook, Paper2D, frames, animation, walk cycle, texture atlas, pixel art, clip, flip -->

First `agentengine add flat/hero`. A picture with several frames has a file of the same name beside it that says how
large a frame is and which ones are a clip: `sprites/hero/pink.webp` and `pink.toml`. The entity shows it with `sprite`
and plays it with `sprite_animation`.

```toml
# In place of the old one, all of it:
[entities.player]
prefab = "hero"                             # `sprite`, `sprite_animation`, a collider and a `character2`.
at = { letter = "P", rows = "$plan" }
sprite.image = "sprites/hero/pink.webp"
player = { speed = 7, jump = 3.3 }
```

```rust
// In `step`, after the physics:
if let Some(player) = self.world.find("player") {
    let character = self.world.get::<Character2>(player).expect("it walks").clone();
    let speed = character.velocity.x();
    let clip = match () {
        () if !character.on_ground && character.velocity.y() < 0. => "fall",
        () if !character.on_ground => "jump",
        () if speed.abs() > 0.5 => "run",
        () => "idle",
    };
    let animation = self.world.get_mut::<SpriteAnimation>(player).expect("the scene gives it");
    animation.play(clip); // Goes on, if it runs already.
    animation.speed = if clip == "run" { (speed.abs() / 4.7) as f32 } else { 1. };
    if speed.abs() > 0.5 {
        self.world.get_mut::<Sprite>(player).expect("the scene gives it").flip_x = speed < 0.;
    }
}
for event in step.sprite_events {
    if event.name == "footstep" {
        step.log("a foot is on the ground");
    }
}
```

`agentengine describe sheets` tells how the file beside your own picture is written, such as
`grid = { size = [16, 16] }` and `clips.run = { frames = "0-5", fps = 12 }`.

```sh
agentengine run "step 20; expect world/player/sprite_animation/clip == idle; hold d; step 30; expect world/player/sprite_animation/clip == run; shot; press space --for 12; expect world/player/sprite_animation/clip == jump"
```
