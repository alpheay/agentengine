# How do I play a sound, and let it come from a place?

<!-- world: space -->
<!-- words: sound, OnCollisionEnter2D, collision sound, impact, sounds, audio, AudioSource, PlayOneShot, AudioClip, AudioStreamPlayer, AudioStreamPlayer3D, PlaySound, PlaySoundAtLocation, sfx, sound effect, 3D sound, spatial, footsteps, volume, pitch, wav, ogg, loop, mute, play a sound when -->

A sound that happens is one line in the step, with a place or `()` for everywhere. One that goes on belongs to an entity
in the scene. A name without an ending is one of the engine, or your file `assets/thud.ogg`, or `thud-1.ogg`,
`thud-2.ogg` which take turns.

```toml
[entities.fire]
at = [2, 0, 3]
emitter.effect = "fire"
sound = { file = "fire", range = 12, volume = 0.8 }

[entities.ground]
surface = "wood"                             # The steps of everybody on it sound like that.
```

```rust
// At the top of `src/state.rs`:
use agentengine_game::physics::Event;
// In `step`, after the physics:
for event in self.physics.events() {
    // Two things have hit each other, hard enough to be heard. The harder, the louder.
    if let Event::Enter(touch) = event
        && touch.impulse > 2.
    {
        let sound = step.sound("thud", touch.point);
        (sound.volume, sound.pitch) = ((touch.impulse * 0.1).min(1.), 1.1);
    }
}
```

`agentengine inspect` tells what is heard and how loud, `log` when it began. `agentengine kits sound` has steps, doors,
weapons, voices of places and an interface; `music/..` has music.

```sh
agentengine run "step 5; set world/crate-3/transform/position [0, 4, 2]; step 80; shot; expect world/crate-3/transform/position/y < 1; expect world/fire/sound/on"
```
