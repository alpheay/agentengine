# How would I do it in Unity or Godot, and what is it here?

<!-- words: Unity, Godot, Unreal, Unreal Engine, equivalent, translate, table, compare, coming from, migrate, port -->

Find your word, then `agentengine recipes NAME` with the last column prints the lines. In Unreal most of it is called as
in Unity, apart from what stands below the table. `agentengine recipes thinking` tells why some rows look so different.

| What | Unity | Godot | Here | Recipe |
| --- | --- | --- | --- | --- |
| A thing in the world | `GameObject` | `Node` | An entity: `[entities.door]` in a scene, `world.find("door")` in the code | `prefab` |
| What a thing has | `Component`, `MonoBehaviour` | A node with a script | `#[derive(Clone, Reflect, Component)] struct Door { .. }`, only data | `thinking` |
| Its code | `Update`, `FixedUpdate` | `_process`, `_physics_process` | One `fn step` for the whole game, 60 times a second, in the order that you write | `thinking` |
| How it begins | `Awake`, `Start` | `_ready` | `fn new`, or the numbers in the scene | `thinking` |
| Time since the last frame | `Time.deltaTime` | `delta` | `step.seconds`, always 1/60; pictures between are made by the engine | `thinking` |
| Fields in the editor | `[SerializeField]`, Inspector | `@export` | Every field of a component, in the scene file, with `agentengine describe NAME` | `data-table` |
| A scene | Scene | Scene | `assets/scenes/NAME.toml` | `next-level` |
| Change the scene | `SceneManager.LoadScene` | `change_scene_to_file` | `step.start(..)` and `load`, or the piece `feel/transition` | `next-level` |
| A scene in several files | `LoadSceneMode.Additive`, sub-scene | Instanced scenes | `include = ["town/base", "town/props/*"]` at the top of a scene | `split-a-scene` |
| A prefab | Prefab | `PackedScene` | `assets/prefabs/NAME.toml`, `prefab = "NAME"` | `prefab` |
| Make one while it runs | `Instantiate` | `instantiate`, `add_child` | `step.spawn(&mut self.world, "NAME", "", at)` | `prefab` |
| Take it away | `Destroy` | `queue_free` | `world.despawn(entity)` | `prefab` |
| Find something | `Find`, `GetComponent` | `get_node`, `$Player` | `world.find("player")`, `world.get::<Door>(entity)` | `find-by-tag` |
| All of a kind | `FindGameObjectsWithTag`, tag | `get_nodes_in_group`, group | `world.all::<Enemy>()`, `world.each::<(&mut Transform, &Enemy)>(..)` | `find-by-tag` |
| Survive a new scene | `DontDestroyOnLoad`, Singleton | Autoload | A field of the state beside `world` | `keep-between-levels` |
| Numbers in a file | `ScriptableObject` | `Resource` | `Tuning<T>`, read again while the game runs | `data-table` |
| Tell others | `UnityEvent`, C# event | `signal`, `emit_signal`, `connect` | A function returns what happened, and `step` hands it on | `events` |
| One thing after another | Coroutine, `yield`, `StartCoroutine` | `await` | A number of ticks in the state and a `match` | `coroutine` |
| Wait, repeat | `Invoke`, `InvokeRepeating`, `WaitForSeconds` | `Timer`, `create_timer` | A count of ticks that goes down | `every-few-seconds` |
| Move softly to a place | DOTween, `Lerp` | `create_tween`, `Tween` | A component with the way and the time | `tween` |
| Turn something all the time | `Transform.Rotate` | `rotate_y` | `transform.rotation`, computed from the tick; `body.spin` | `spin` |
| Keys | Input System, `Input.GetAxis`, `GetKeyDown` | Input Map, `Input.is_action_pressed` | `settings.bindings`, and `fn controls` makes commands | `gamepad` |
| Keys that a player changes | `InputActionRebinding` | `InputMap.action_add_event` | `ui.keys()` | `settings-page` |
| A walking character | `CharacterController` | `CharacterBody3D`, `move_and_slide` | `character = {}`, and `character.walk` in each step | `move-a-character` |
| Walk without gravity, from above | `Rigidbody2D` with `gravityScale = 0` | `CharacterBody2D`, `Input.get_vector` | `character2` with `physics.gravity = Vec2::ZERO`, or the piece `move/flat-top-down` | `seen-from-above` |
| Stands on the ground | `isGrounded` | `is_on_floor` | `character.on_ground` | `double-jump` |
| A body | `Rigidbody` | `RigidBody3D` | `body = { mass = 20 }` with `solid = {}` | `explosion` |
| Push it | `AddForce`, `AddExplosionForce` | `apply_force`, `apply_impulse` | `physics.push`, `physics.hit`, `physics.explode` | `explosion` |
| A shape that stops | `BoxCollider`, `MeshCollider` | `CollisionShape3D`, `StaticBody3D` | `solid = {}` for what is drawn, or `collider.shape` | `prefab` |
| An area that notices | `OnTriggerEnter`, `isTrigger` | `Area2D`, `body_entered` | `collider.sensor = true`, and `physics.entered(area)` | `trigger` |
| Two things hit | `OnCollisionEnter` | `body_entered`, `get_slide_collision` | `physics.events()`, `physics.contacts()` | `play-a-sound` |
| Who hits whom | Layer, Layer Collision Matrix | `collision_layer`, `collision_mask` | `layers` and `hits` of a collider, `Filter` for a question | `raycast` |
| A ray | `Physics.Raycast` | `RayCast3D`, `intersect_ray` | `physics.ray(from, way, length, &filter)` | `raycast` |
| Joints | `HingeJoint`, `SpringJoint` | `HingeJoint3D`, `PinJoint2D` | `joint = { kind.hinge.axis = [0, 1, 0], to = "post" }` | `hanging-lamp` |
| Slippery or rubber | `PhysicMaterial` | `PhysicsMaterial` | `friction` and `restitution` of a collider | `conveyor-belt` |
| Gravity | `Physics.gravity`, `gravityScale` | `gravity_scale` | `physics.gravity`, `gravity_scale` | `gravity` |
| A way around walls | `NavMeshAgent`, `SetDestination` | `NavigationAgent3D`, `target_position` | `walker = { speed = 3 }`, `walker.go(place)`; nothing to bake | `click-to-move` |
| An enemy that thinks | Animator as a state machine, behaviour tree | State machine by hand | An `enum` in a component and a `match` | `state-machine` |
| An enemy that sees and fights | A behaviour tree by hand or from the store | A state machine by hand | `enemy = {}` of the piece `system/enemy`, `enemy_flat` for a flat game | `enemy` |
| The camera follows | Cinemachine | `Camera2D`, `SpringArm3D` | `camera2.follow`, `rig = { kind = "behind" }` | `follow-with-the-camera` |
| The camera shakes | `CinemachineImpulse` | By hand, with `offset` | `step.shake(&mut world, 0.5, at)` | `screen-shake` |
| A scripted scene | Timeline, `PlayableDirector` | `AnimationPlayer` | Cameras in the scene, `step.camera`, a count of ticks | `cut-scene` |
| Figures move | Animator Controller, Mecanim, `SetTrigger` | `AnimationTree`, `AnimationPlayer` | `animator = { model, graph }`; `animator.play("strike", 0.1)` | `play-an-animation` |
| Moving pictures | Sprite Renderer, Sprite Library | `AnimatedSprite2D`, `SpriteFrames` | `sprite` and `sprite_animation`, with a file beside the picture | `sprite-animation` |
| A level of tiles | `Tilemap`, Rule Tile | `TileMapLayer`, terrain | `tilemap` with rows of letters | `level-from-text` |
| Dig into the tiles | `SetTile` | `set_cell` | `tilemap.set(0, [x, y], tile)` | `break-blocks` |
| Depth in the background | Several cameras, or a script | `Parallax2D`, `ParallaxBackground` | `parallax.factor = [0.3, 0.3]` | `parallax` |
| Lamps in two dimensions | `Light2D`, URP | `PointLight2D`, `CanvasModulate` | `light2` and `ambient2` | `dark-cave` |
| Light and sky | Directional Light, Skybox | `DirectionalLight3D`, `WorldEnvironment` | `sky = { mood, sun, fog }`, or the pieces `light/..` | `day-and-night` |
| Light from wall to wall, dark rooms | Light Probes, Adaptive Probe Volumes, lightmaps | `LightmapGI`, `VoxelGI`, `SDFGI` | `probes = { size, spacing }` around a house, worked out by itself | `light-in-rooms` |
| Bloom, grading, grain | Post-processing Volume | `WorldEnvironment`: glow, adjustments | `sky = { tone, bloom, lut, grain }` | `film-look` |
| Blur before and behind | Depth of Field | `CameraAttributes`: DOF | `camera = { lens = 85, focus = "player", aperture = 1.4 }` | `blurred-background` |
| Mist and beams of light | Local Volumetric Fog | Volumetric fog, `FogVolume` | `sky.air = {}`, and `air = {}` for one place | `beams-of-light` |
| Particles | `ParticleSystem`, VFX Graph | `GPUParticles3D` | `emitter.effect = "fire"`, `step.effect(..)` | `weather` |
| A trail behind something | `TrailRenderer` | `Line2D`, or a plugin | `trail = {}` beside the mesh | `trail` |
| Land | `Terrain` | A plugin | `terrain` and `terrain_look` | `landscape` |
| Water | A shader | A shader | `water = { size, kind }`, `step.water(..)` | `float-on-water` |
| Sounds | `AudioSource.PlayOneShot`, `AudioClip` | `AudioStreamPlayer` | `step.sound("coin", at)`, `sound = { file }` | `play-a-sound` |
| Music that changes | Audio Mixer snapshots | `AudioStreamInteractive` | `step.music("fight")`, `step.heat(0.7)` | `danger-music` |
| Widgets | Canvas, uGUI, UI Toolkit | `Control`, `Container` | `fn ui`: `if ui.button("Play").clicked() { .. }` in each picture | `title-screen` |
| All menus of a game | A canvas for each | A scene for each | `menus: Menus` of the piece `system/menus` | `menus` |
| Hearts, points, a clock | Screen Space Canvas | `CanvasLayer` | `hud.hearts(2.5, 5.)` of the piece `ui/hud` | `hud` |
| A bar over a head | World Space Canvas, `WorldToScreenPoint` | `unproject_position` | `frame.at(place)` in `draw` | `health-bar` |
| Talks with answers | Yarn Spinner, Ink | Dialogue Manager | `assets/dialogues/NAME.txt` with the piece `system/dialogue` | `dialogue` |
| Tasks for the player | By hand, or from the store | By hand | `assets/quests/NAME.toml` with the piece `system/quest` | `quest` |
| Enemies in waves | A coroutine with `Instantiate` | `Timer`, `instantiate()` | A list in the code, or `assets/waves/NAME.toml` with the piece `system/waves` | `waves` |
| Use what is near | `IInteractable`, `OnTriggerStay` | `Area2D` and a list | `usable = { text = "Open" }` with the piece `system/pickup` | `treasure-chest` |
| A bag with things | A `ScriptableObject` for each thing, a grid of slots | A `Resource` for each thing | `assets/items/NAME.toml` and `bag = {}` of the piece `system/inventory` | `inventory` |
| A merchant | By hand | By hand | `shop = {}` beside a `bag`, of the piece `system/shop` | `merchant` |
| A small map | `RenderTexture`, second camera | `SubViewport` | Drawn by hand in `draw` | `minimap` |
| Pause, slow motion | `Time.timeScale` | `get_tree().paused`, `Engine.time_scale` | A `bool` that `step` asks; `fn speed` | `slow-motion` |
| Save | `JsonUtility`, a file | `FileAccess`, `ConfigFile` | `step.save("slot")`: the whole state, without code | `save-and-load` |
| Keep settings and records | `PlayerPrefs` | `ConfigFile` | `step.keep("best", 3)`, `start.kept("best")` | `high-scores` |
| Chance | `Random.Range` | `randf_range`, `RandomNumberGenerator` | `Random` in the state, the same game for the same seed | `random` |
| Noise for a land | `Mathf.PerlinNoise` | `FastNoiseLite` | `terrain.seed`, `Random`, or the piece `level/plan` | `procedural-level` |
| Languages | Localization, String Table | `tr()`, CSV | A table in a file of your own | `localised-texts` |
| Print something | `Debug.Log` | `print` | `step.log(json!({"hits": 3}))`, read by `agentengine log` | `see-what-the-code-thinks` |
| Find out why a key does nothing | Input Debugger, breakpoints | `print` in `_input` | `agentengine trace "press space; step 30"` | `key-does-nothing` |
| Draw to find a mistake | `Gizmos`, `Debug.DrawLine` | Visible Collision Shapes | `step.line`, `shot --overlay physics` | `see-what-the-code-thinks` |
| See normals, light and overdraw alone | Rendering Debugger, Scene view modes | Debug Draw modes, `Viewport.debug_draw` | `agentengine run "step 60; passes"`, `sheet orbit` | `why-it-looks-wrong` |
| Look into a running game | Inspector, Play Mode | Remote scene tree | `agentengine state world/player`, `set`, `try` | `thinking` |
| Why is it slow | Profiler | Monitors, Profiler | `agentengine stats 30`, `motion` | `slow-frame` |
| Try out values while it runs | Inspector in Play Mode | Remote inspector | F1 in the window, `agentengine tune` | `tune` |
| Whether it can be won | ML-Agents, or testers | Testers | Bots: `agentengine playtest` | `playtest` |
| Tests | Test Framework | GUT | `tests/*.play`, `Play::<State>::new(1)` | `test-with-a-picture` |
| A file of your own | Import Settings, `Resources.Load` | Import dock, `preload` | Put it into `assets` and write its name | `own-files` |
| Begin with a whole game | A template of the Hub | A template project | `agentengine new NAME --start shooter` | `new-game-from-a-start` |
| Packages | Asset Store, Package Manager | Asset Library, addons | `agentengine kits`, `agentengine add NAME`: copied, and yours | `sword-fight` |
| Give it to players | Build Settings | Export templates | `cargo run -- --export dist` | `export` |
| Several players on one screen | `PlayerInputManager` | Input Map per player | Two axes and two entities; one gamepad only | `two-players` |
| Several players over a network | Netcode, Mirror | `MultiplayerSpawner`, RPC | Not there | |

Unreal: a Blueprint class is a prefab with a component, `BeginPlay` is `fn new`, `Tick` is `step`, a Data Asset is
`Tuning<T>`, the Game Instance is the state, an Event Dispatcher is a returned list, Enhanced Input is
`settings.bindings`, `LineTrace` is `physics.ray`, a Behavior Tree is an `enum` or the piece `system/enemy`, the Sequencer is a count of ticks with
cameras, a Spring Arm is `rig`, Niagara is `emitter`, UMG is `fn ui`, and `AIMoveTo` is `walker.go`.
