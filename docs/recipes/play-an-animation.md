# How do I play an animation, and put a sword into a hand?

<!-- world: space -->
<!-- words: animation, Animator, AnimatorController, AnimationPlayer, AnimationTree, Mecanim, SetTrigger, SetBool, CrossFade, play animation, montage, AnimMontage, blend tree, animation event, bone, socket, BoneAttachment3D, AttachToComponent, hand, attach weapon, hold item, skeletal mesh, model, glb, FBX, import model -->

First `agentengine add character/knight prop/tools`. The graph of the figure chooses standing, walking, running and
jumping by itself, from how its `character` moves. The game only says what is done on purpose, once, by the name of a
state.

```toml
# In place of the old one, all of it:
[entities.player]
prefab = "knight"
at = [0, 0, 6]
player = { speed = 4, jump = 1 }
parts.torch = { attached = { bone = "handslot.l" }, prefab = "tools/torch" }
```

```rust
// In `enum Command`:
Wave,
// In `settings`:
settings.bindings.action("wave", ["g", "pad west"]);
// In `controls`:
if input.pressed("wave") {
    send.push(Command::Wave);
}
// In `step`, with the other commands:
Command::Wave => {
    if let Some(animator) = self.world.find("player").and_then(|who| self.world.get_mut::<Animator>(who)) {
        // With the arms alone, so the legs go on walking. `play` takes the whole body.
        animator.play_once_on("arms", "strike", 0.1);
    }
}
// In `step`, after the physics:
if let Some(player) = self.world.find("player")
    && self.world.get::<Animator>(player).is_some_and(|animator| animator.has_fired("swing"))
{
    step.sound("whoosh", self.world.global(player).origin);
}
```

`agentengine describe knight` lists the states, clips and bones of a model, also of your own `assets/models/fox.glb`,
and `agentengine sheet model:knight` shows it. A graph is a file in `assets/animations`.

```sh
agentengine run "step 5; hold w; step 20; press g; step 9; shot; expect world/player/animator/layers/arms/state == strike; step 90; release w; expect world/player/animator/layers/arms/state != strike"
```
