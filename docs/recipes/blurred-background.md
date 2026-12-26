# How do I blur the background, so that one thing is sharp?

<!-- world: space -->
<!-- words: depth of field, DOF, DepthOfField, CameraAttributes, dof_blur_far, bokeh, focus, focus distance, focal length, aperture, f-stop, autofocus, rack focus, blur, portrait, cinematic, close-up, lens, 85mm -->

A camera with a `focus` is sharp at one distance: metres, or an entity, wherever it goes. A small `aperture` blurs much and
16 almost nothing. So does a long `lens`, in millimetres: 85 is for a face, 24 shows a whole place and hardly blurs it.
With a `tone` lamps are brighter than white, and only then they become bright discs.

```toml
# In place of the old one:
[entities.sky]
sky = { mood = "night", tone = "agx", bloom = 0.2 }

# In place of the old one:
[entities.camera]
at = [0, 1.5, 4]
camera = { lens = 85, focus = "guard", aperture = 1.4 }

[entities.guard]
at = [0.4, 0, 0]
transform.rotation = [0, 200, 0]
animator = { model = "mannequin", graph = "person" }

[entities.key]
at = [0.6, 2.2, 1.5]
light = { color = "#ffe2c0", energy = 4, range = 6 }

[entities.lamp]                             # A street of them behind.
at = { line = 9, from = [-6, 2.5, -14], step = [1.5, 0.2, -1] }
mesh.ball.radius = 0.08
material = { color = "#fff0d0", emission = "#ffc27a", energy = 16 }
```

The focus is where the entity is in this picture, so a change of it is a cut. For a slow one the game moves a number of
metres in its `step` and says `camera.focus = Some(agentengine::game::Focus::At(metres))`.

Text and the interface stay sharp. For play a `lens` of 35 to 50 with an `aperture` of 2.8 is enough: whoever has to see
what comes from behind does not want it blurred.

```sh
agentengine run "step 60; expect world/camera/camera/aperture == 1.4; shot"
```
